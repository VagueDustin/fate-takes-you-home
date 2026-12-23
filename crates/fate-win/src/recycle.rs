// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deleting a file the way Explorer does, so that it can be brought back.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_NO_UI, FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
    IShellItem, SHCreateItemFromParsingName,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result as WinResult, implement};

use crate::com::Apartment;

/// Where a file went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gone {
    /// To the Recycle Bin, from where it can be brought back.
    Recycled,
    /// For good. There was no Recycle Bin for it, and somebody told Windows to go on without.
    ForGood,
}

/// Sends a file to the Recycle Bin, on a thread of its own, and tells `done` from there.
///
/// On a drive that has none, Windows asks before it deletes the file for good. It asks in front of
/// `owner`, whose thread must be free to draw: that window is held until the answer.
///
/// `done` hears of an error when the file is not there, is in use or is not the user's to delete,
/// or when they said no.
///
/// # Errors
///
/// When there is no thread to be had. Nothing has been deleted then, and `done` is not called.
pub fn recycle(
    path: PathBuf,
    owner: isize,
    done: impl FnOnce(io::Result<Gone>) + Send + 'static,
) -> io::Result<()> {
    std::thread::Builder::new()
        .name("recycle".to_owned())
        .spawn(move || {
            let flags = FOF_NO_UI | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE;
            done(delete(&path, owner, flags));
        })?;
    Ok(())
}

/// Deletes a file from a thread that has no apartment yet.
fn delete(path: &Path, owner: isize, flags: FILEOPERATION_FLAGS) -> io::Result<Gone> {
    // Told apart here because the caller may count this as done, and the shell's own code for it
    // is not one Rust recognises.
    if !path.try_exists()? {
        return Err(io::ErrorKind::NotFound.into());
    }

    let _apartment = Apartment::enter();
    let gone = Arc::new(OnceLock::new());
    let witness: IFileOperationProgressSink = Witness { gone: gone.clone() }.into();
    // SAFETY: this thread is in an apartment, and the path and the witness outlive the calls. An
    // owner that has gone is refused by Windows.
    let aborted = unsafe {
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        operation.SetOperationFlags(flags)?;
        if owner != 0 {
            operation.SetOwnerWindow(HWND(owner as *mut _))?;
        }
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        operation.DeleteItem(&item, &witness)?;
        operation.PerformOperations()?;
        operation.GetAnyOperationsAborted()?.as_bool()
    };
    gone.get()
        .copied()
        .filter(|_| !aborted)
        .ok_or_else(|| io::Error::other("Windows left the file where it was."))
}

/// Hears from the shell what became of the file. Nothing else says whether it was recycled.
#[implement(IFileOperationProgressSink)]
struct Witness {
    gone: Arc<OnceLock<Gone>>,
}

#[allow(
    non_snake_case,
    reason = "the names are Windows' own, and only one of them matters here"
)]
impl IFileOperationProgressSink_Impl for Witness_Impl {
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        in_the_bin: Ref<IShellItem>,
    ) -> WinResult<()> {
        if result.is_ok() {
            // There is one file, so it is told once.
            let _ = self.gone.set(if in_the_bin.is_some() {
                Gone::Recycled
            } else {
                Gone::ForGood
            });
        }
        Ok(())
    }

    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows::Win32::Foundation::{E_FAIL, S_OK};

    use super::*;

    /// Recycles a file and waits for the answer.
    fn recycled(path: &Path) -> io::Result<Gone> {
        let (tell, told) = mpsc::channel();
        recycle(path.to_owned(), 0, move |answer| {
            let _ = tell.send(answer);
        })?;
        told.recv().unwrap()
    }

    #[test]
    fn a_file_that_is_not_there_is_said_to_be_missing() {
        let missing = std::env::temp_dir().join("long-table-does-not-exist.json");
        let error = recycled(&missing).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    /// Deleted outright, so that nothing is left in the Recycle Bin of whoever runs this. All but
    /// the flags is as it is for a theme.
    #[test]
    fn a_file_that_missed_the_bin_is_said_to_be_gone_for_good() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("brass.json");
        std::fs::write(&path, "{}").unwrap();
        let gone = std::thread::scope(|scope| {
            scope
                .spawn(|| delete(&path, 0, FOF_NO_UI | FOFX_EARLYFAILURE))
                .join()
                .unwrap()
        });
        assert_eq!(gone.unwrap(), Gone::ForGood);
        assert!(!path.exists());
    }

    #[test]
    fn a_file_is_recycled_only_when_the_shell_says_what_it_became() {
        std::thread::spawn(|| {
            let _apartment = Apartment::enter();
            let gone = Arc::new(OnceLock::new());
            let witness: IFileOperationProgressSink = Witness { gone: gone.clone() }.into();
            let here = HSTRING::from(std::env::temp_dir().as_os_str());
            // SAFETY: this thread is in an apartment and owns everything passed.
            unsafe {
                let item: IShellItem = SHCreateItemFromParsingName(&here, None).unwrap();
                witness.PostDeleteItem(0, &item, E_FAIL, None).unwrap();
                assert_eq!(gone.get(), None);
                witness.PostDeleteItem(0, &item, S_OK, &item).unwrap();
                assert_eq!(gone.get(), Some(&Gone::Recycled));
            }
        })
        .join()
        .unwrap();
    }

    /// Run by hand, because it leaves a file in the Recycle Bin of whoever runs it.
    #[test]
    #[ignore = "puts a file in your Recycle Bin"]
    fn a_file_goes_from_where_it_was() {
        let path = std::env::temp_dir().join("fate-recycle-test.json");
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(recycled(&path).unwrap(), Gone::Recycled);
        assert!(!path.exists());
    }
}
