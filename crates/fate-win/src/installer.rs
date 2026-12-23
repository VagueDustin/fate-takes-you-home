// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Making sure an installer is the one that was promised, and handing over to it.

mod signature;

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsRawHandle as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, NTSTATUS};
use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess};

pub use signature::Signature;

/// Why an installer will not be run.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// It could not be read.
    #[error("The installer could not be read: {0}")]
    Unreadable(#[from] io::Error),
    /// It is not the file that was promised.
    #[error("The installer is not the file the release describes.")]
    WrongFile,
    /// It has a signature that Windows does not accept.
    #[error("The installer's signature is not valid ({0}).")]
    BrokenSignature(String),
    /// It was not signed by whoever signed the copy that is running.
    #[error("The installer should be signed by {wanted}, but is {found}.")]
    WrongPublisher {
        /// Who signed this copy.
        wanted: String,
        /// Who signed the installer, in words.
        found: String,
    },
    /// The copy that is running has a signature that Windows does not accept, so there is nobody
    /// to compare the installer's publisher with.
    #[error("The signature of the app itself is not valid ({0}).")]
    OwnSignature(String),
}

/// An installer that has been checked. Nobody can change or replace it for as long as this is
/// kept, so what runs is what was checked.
#[derive(Debug)]
pub struct Checked {
    path: PathBuf,
    held: File,
}

impl Checked {
    /// Has another process hold the file too, for as long as it runs. This one is about to close,
    /// and the installer may wait for minutes while Windows asks for permission.
    fn hold_in(&self, process: &Child) -> io::Result<()> {
        // SAFETY: all three handles are open for the whole call. The new one belongs to the other
        // process, which closes it by ending.
        unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                HANDLE(self.held.as_raw_handle()),
                HANDLE(process.as_raw_handle()),
                &mut HANDLE::default(),
                0,
                false,
                DUPLICATE_SAME_ACCESS,
            )?;
        }
        Ok(())
    }
}

/// Checks an installer against the SHA-256 it should have, and its signature against `running`,
/// the program asking.
///
/// A copy that is itself signed accepts only an installer signed by the same publisher. One that
/// is not signed accepts an unsigned installer too, since it has nothing to compare it with, but
/// never one whose signature is wrong. A copy whose own signature is wrong accepts none: it was
/// meant to be particular, and cannot tell about whom.
///
/// # Errors
///
/// When the installer cannot be read or is not the one that was promised.
pub fn check(path: &Path, sha256: &[u8; 32], running: &Path) -> Result<Checked, CheckError> {
    let mut held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(path)?;
    if hash(&mut held)? != *sha256 {
        return Err(CheckError::WrongFile);
    }
    accept(&Signature::of(running), Signature::of(path))?;
    Ok(Checked {
        path: path.to_owned(),
        held,
    })
}

fn accept(running: &Signature, installer: Signature) -> Result<(), CheckError> {
    match (running, installer) {
        (_, Signature::Broken(reason)) => Err(CheckError::BrokenSignature(reason)),
        (Signature::Broken(reason), _) => Err(CheckError::OwnSignature(reason.clone())),
        (Signature::By(wanted), Signature::By(found)) if *wanted == found => Ok(()),
        (Signature::By(wanted), found) => Err(CheckError::WrongPublisher {
            wanted: wanted.clone(),
            found: match found {
                Signature::By(found) => format!("signed by {found}"),
                _ => "not signed".to_owned(),
            },
        }),
        (Signature::Missing, _) => Ok(()),
    }
}

/// Starts the installer, and something that waits for it and then starts the app again. The caller
/// has to leave at once afterwards, so that the installer can replace its files.
///
/// `installed` is where the installer puts the app and `running` the copy that is asking, which is
/// started instead when there is nothing there.
///
/// # Errors
///
/// When Windows would not start the installer, which a policy may forbid. The app carries on then.
pub fn hand_over(checked: &Checked, installed: &Path, running: &Path) -> io::Result<()> {
    let system = system_folder()?;
    // Anywhere but the app's own folder, which must not be held open while it is replaced.
    let folder = checked.path.parent().unwrap_or(&system);
    // A progress bar and nothing else to answer. The installer asks for permission by itself.
    let installer = Command::new(system.join("msiexec.exe"))
        .arg("/i")
        .arg(&checked.path)
        .arg("/passive")
        .current_dir(folder)
        .spawn()?;
    // Without this the file is still the right one now, and only stops being held when we close.
    if let Err(error) = checked.hold_in(&installer) {
        log::warn!("The installer could not be kept from being changed: {error}");
    }

    // The installer runs with more rights than the app should have, so it cannot start the app
    // itself, and the app cannot wait for its own replacement. This goes between the two.
    let script = relaunch_script(installer.id(), installed, running);
    let script: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let watcher = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden"])
        .args(["-EncodedCommand", &STANDARD.encode(script)])
        .current_dir(folder)
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
    // Without it the update still goes ahead, and only has to be followed by a click.
    if let Err(error) = watcher {
        log::warn!("The app will not start again by itself after the update: {error}");
    }
    Ok(())
}

/// Starts whichever copy is there once the installer is done, whether or not it worked, so that
/// nobody who cancels is left without the app.
fn relaunch_script(installer: u32, installed: &Path, running: &Path) -> String {
    let (installed, running) = (quote(installed), quote(running));
    format!(
        "Wait-Process -Id {installer} -ErrorAction SilentlyContinue; \
         $app = if (Test-Path -LiteralPath {installed}) {{ {installed} }} else {{ {running} }}; \
         Start-Process -FilePath $app"
    )
}

/// Text PowerShell takes as it is. It accepts typographic quotes as quotes too.
fn quote(path: &Path) -> String {
    let mut quoted = String::from("'");
    for c in path.to_string_lossy().chars() {
        if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    quoted
}

/// Programs are started from here by their whole path, so that nothing left lying in another
/// folder can be started in their place.
fn system_folder() -> io::Result<PathBuf> {
    let mut buffer = [0; 260];
    // SAFETY: Windows writes no more than the buffer holds.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    match buffer.get(..length) {
        Some(path) if length > 0 => Ok(PathBuf::from(String::from_utf16_lossy(path))),
        _ => Err(io::Error::last_os_error()),
    }
}

/// The SHA-256 of everything in a file.
fn hash(file: &mut File) -> io::Result<[u8; 32]> {
    let mut hasher = Hasher(BCRYPT_HASH_HANDLE::default());
    let worked = |status: NTSTATUS| status.ok().map_err(io::Error::from);
    // SAFETY: every buffer outlives its call, and the hash is destroyed by its owner.
    unsafe {
        worked(BCryptCreateHash(
            BCRYPT_SHA256_ALG_HANDLE,
            &raw mut hasher.0,
            None,
            None,
            0,
        ))?;
        let mut chunk = vec![0; 64 * 1024];
        loop {
            let read = file.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            worked(BCryptHashData(hasher.0, &chunk[..read], 0))?;
        }
        let mut sha256 = [0; 32];
        worked(BCryptFinishHash(hasher.0, &mut sha256, 0))?;
        Ok(sha256)
    }
}

struct Hasher(BCRYPT_HASH_HANDLE);

impl Drop for Hasher {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: made by `hash` and destroyed only here.
            let _ = unsafe { BCryptDestroyHash(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use super::*;

    /// Of the three letters `abc`, from the standard itself.
    const ABC: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];

    fn by(name: &str) -> Signature {
        Signature::By(name.to_owned())
    }

    #[test]
    fn a_file_is_accepted_only_when_it_is_the_one_that_was_promised() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("update.msi");
        let running = std::env::current_exe().unwrap();
        fs::write(&path, "abc").unwrap();
        let checked = check(&path, &ABC, &running).unwrap();
        // Nor can it be swapped for another between being checked and being run.
        assert!(fs::write(&path, "abd").is_err());
        assert!(fs::remove_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        drop(checked);

        fs::write(&path, "abd").unwrap();
        assert!(matches!(
            check(&path, &ABC, &running),
            Err(CheckError::WrongFile)
        ));
        assert!(matches!(
            check(&folder.path().join("missing"), &ABC, &running),
            Err(CheckError::Unreadable(_))
        ));
    }

    #[test]
    fn the_file_stays_held_until_the_installer_ends_and_not_only_until_the_app_does() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("update.msi");
        fs::write(&path, "abc").unwrap();
        let checked = check(&path, &ABC, &std::env::current_exe().unwrap()).unwrap();
        // Stands in for the installer: it runs until it has read everything there is to sort.
        let mut installer = Command::new(system_folder().unwrap().join("sort.exe"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .unwrap();
        checked.hold_in(&installer).unwrap();
        // The app closes.
        drop(checked);
        assert!(fs::write(&path, "abd").is_err());
        assert!(fs::remove_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        drop(installer.stdin.take());
        installer.wait().unwrap();
        fs::write(&path, "abd").unwrap();
    }

    #[test]
    fn a_copy_whose_own_signature_is_broken_takes_no_installer() {
        let running = Signature::Broken("not trusted here".to_owned());
        for installer in [Signature::Missing, by("The Long Table")] {
            assert!(matches!(
                accept(&running, installer),
                Err(CheckError::OwnSignature(_))
            ));
        }
        // One that is bad in itself is still said to be.
        assert!(matches!(
            accept(&running, Signature::Broken("changed".to_owned())),
            Err(CheckError::BrokenSignature(_))
        ));
    }

    #[test]
    fn a_signed_copy_takes_an_installer_only_from_the_same_publisher() {
        let ours = by("The Long Table");
        assert!(accept(&ours, by("The Long Table")).is_ok());
        for other in [by("Somebody Else"), Signature::Missing] {
            assert!(matches!(
                accept(&ours, other),
                Err(CheckError::WrongPublisher { .. })
            ));
        }
    }

    #[test]
    fn an_unsigned_copy_takes_an_unsigned_installer_but_never_a_broken_signature() {
        assert!(accept(&Signature::Missing, Signature::Missing).is_ok());
        assert!(accept(&Signature::Missing, by("The Long Table")).is_ok());
        for running in [Signature::Missing, by("The Long Table")] {
            assert!(matches!(
                accept(&running, Signature::Broken("changed".to_owned())),
                Err(CheckError::BrokenSignature(_))
            ));
        }
    }

    #[test]
    fn a_path_cannot_break_out_of_its_quotes() {
        let odd = quote(Path::new(r"C:\Dustin's ‘app’; exit\a.exe"));
        assert_eq!(odd, r"'C:\Dustin''s ‘‘app’’; exit\a.exe'");
    }

    /// Runs the script itself, on a command file that leaves a mark.
    #[test]
    fn the_app_is_started_again_whichever_copy_there_is() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("it's here");
        fs::create_dir(&place).unwrap();
        let app = place.join("app.cmd");
        fs::write(&app, "@echo started> \"%~dp0mark.txt\"\r\n").unwrap();
        let script = relaunch_script(0, &place.join("not installed.exe"), &app)
            // The windows of a command file would otherwise flash up on a desktop.
            + " -WindowStyle Hidden";
        let powershell = system_folder()
            .unwrap()
            .join(r"WindowsPowerShell\v1.0\powershell.exe");
        let status = Command::new(powershell)
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW.0)
            .status()
            .unwrap();
        assert!(status.success());
        let started = Instant::now();
        while !place.join("mark.txt").exists() {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(50));
        }
        // It may not have let go of its own folder yet.
        std::thread::sleep(Duration::from_millis(200));
    }
}
