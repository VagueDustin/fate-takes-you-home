// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Open and Save dialogs of Windows.
//!
//! Each runs on a thread of its own and answers through a callback. Shown on the caller's thread
//! it would run a message loop inside whatever callback the button press came from, and the window
//! behind it would be drawn from there.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FILEOPENDIALOGOPTIONS, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
    FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FileOpenDialog, FileSaveDialog, IFileDialog,
    SIGDN_FILESYSPATH,
};
use windows::core::{GUID, HSTRING, PCWSTR, w};

use crate::com::Apartment;

/// Why there was no dialog, or no answer from it. Pressing Cancel is an answer.
#[derive(Debug, thiserror::Error)]
pub enum DialogError {
    /// The thread it runs on could not be started.
    #[error("Windows could not start the dialog.")]
    Thread(#[from] io::Error),
    /// Windows refused.
    #[error("Windows could not show the dialog.")]
    Failed(#[from] windows::core::Error),
}

/// What a dialog says and accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDialog {
    /// The words in its title bar.
    pub title: String,
    /// The kind of file, such as "Theme files".
    pub kind: String,
    /// Its extension, without the dot.
    pub extension: String,
}

impl FileDialog {
    /// Asks for a file that exists. `done` is called from another thread, with nothing when the
    /// user pressed Cancel.
    ///
    /// # Errors
    ///
    /// When there is no thread to be had. Everything later is told to `done`.
    pub fn open(
        self,
        owner: isize,
        done: impl FnOnce(Result<Option<PathBuf>, DialogError>) + Send + 'static,
    ) -> Result<(), DialogError> {
        self.start(&FileOpenDialog, None, owner, done)
    }

    /// Asks where to write a file, and about writing over one. `done` is as for
    /// [`open`](Self::open).
    ///
    /// # Errors
    ///
    /// When there is no thread to be had.
    pub fn save(
        self,
        owner: isize,
        suggested: &str,
        done: impl FnOnce(Result<Option<PathBuf>, DialogError>) + Send + 'static,
    ) -> Result<(), DialogError> {
        self.start(&FileSaveDialog, Some(suggested.to_owned()), owner, done)
    }

    fn start(
        self,
        class: &'static GUID,
        suggested: Option<String>,
        owner: isize,
        done: impl FnOnce(Result<Option<PathBuf>, DialogError>) + Send + 'static,
    ) -> Result<(), DialogError> {
        std::thread::Builder::new()
            .name("file dialog".to_owned())
            .spawn(move || {
                let _apartment = Apartment::enter();
                let answer = self
                    .prepare(class, suggested.as_deref())
                    .and_then(|dialog| show(&dialog, owner));
                done(answer.map_err(DialogError::Failed));
            })?;
        Ok(())
    }

    /// Makes the dialog, ready to be shown.
    fn prepare(&self, class: &GUID, suggested: Option<&str>) -> windows::core::Result<IFileDialog> {
        let (title, kind) = (HSTRING::from(&self.title), HSTRING::from(&self.kind));
        let extension = HSTRING::from(&self.extension);
        let pattern = HSTRING::from(format!("*.{}", self.extension));
        let types = [
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(kind.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("All files"),
                pszSpec: w!("*.*"),
            },
        ];

        // SAFETY: the caller is in an apartment, and the dialog copies every string it is given
        // before the call returns.
        unsafe {
            let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)?;
            let asks = if suggested.is_some() {
                FOS_OVERWRITEPROMPT
            } else {
                FOS_FILEMUSTEXIST
            };
            // A theme is not a document somebody will want in their recent files, and changing the
            // process's folder would change where every relative path leads.
            let options: FILEOPENDIALOGOPTIONS = dialog.GetOptions()?
                | asks
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT;
            dialog.SetOptions(options)?;
            dialog.SetTitle(&title)?;
            dialog.SetFileTypes(&types)?;
            dialog.SetDefaultExtension(&extension)?;
            if let Some(name) = suggested {
                dialog.SetFileName(&HSTRING::from(name))?;
            }
            Ok(dialog)
        }
    }
}

fn show(dialog: &IFileDialog, owner: isize) -> windows::core::Result<Option<PathBuf>> {
    let owner = (owner != 0).then_some(HWND(owner as *mut _));

    // SAFETY: the dialog belongs to this thread. An owner that has gone is refused by Windows.
    unsafe {
        match dialog.Show(owner) {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            answer => answer?,
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(OsString::from_wide(name.as_wide()));
        CoTaskMemFree(Some(name.as_ptr().cast_const().cast()));
        Ok(Some(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As far as a test can go: showing one would put it on somebody's screen.
    #[test]
    fn both_dialogs_can_be_made_ready() {
        std::thread::spawn(|| {
            let _apartment = Apartment::enter();
            let themes = FileDialog {
                title: "Import a theme".to_owned(),
                kind: "Theme files".to_owned(),
                extension: "json".to_owned(),
            };
            themes.prepare(&FileOpenDialog, None).unwrap();
            let save = themes.prepare(&FileSaveDialog, Some("brass.json")).unwrap();
            // SAFETY: the dialog is this thread's, and the name is freed once.
            unsafe {
                let name = save.GetFileName().unwrap();
                assert_eq!(name.to_string().unwrap(), "brass.json");
                CoTaskMemFree(Some(name.as_ptr().cast_const().cast()));
            }
        })
        .join()
        .unwrap();
    }
}
