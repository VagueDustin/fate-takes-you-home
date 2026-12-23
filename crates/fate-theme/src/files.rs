// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reading and writing small text files safely.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

/// The most a theme may weigh, in bytes. One with everything in it is a few thousand.
const LARGEST: u64 = 1 << 20;

/// Reads a text file in UTF-8, or in UTF-16 when its byte order mark says so.
///
/// Windows PowerShell writes UTF-16 for a plain `>`, so somebody's theme will arrive that way.
///
/// It stops at [`LARGEST`]. Anything can be dropped on the window, and reading a film into memory
/// would hold the app up for as long as that takes.
pub(crate) fn read_text(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    // One more than is allowed, to tell a file that is just small enough from one that is not. Its
    // length is not asked for, because a file can grow while it is being read.
    File::open(path)?
        .take(LARGEST + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        return Err(io::Error::other("it is too big to be a theme"));
    }
    let utf16 = |body: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, _) = body.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| unit(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    Ok(match bytes.as_slice() {
        [0xFF, 0xFE, body @ ..] => utf16(body, u16::from_le_bytes),
        [0xFE, 0xFF, body @ ..] => utf16(body, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, body @ ..] => String::from_utf8_lossy(body).into_owned(),
        body => String::from_utf8_lossy(body).into_owned(),
    })
}

/// Replaces a file in one step, so a crash cannot leave half of one behind.
pub(crate) fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }

    // Beside the destination, because a rename is only atomic within one volume. The extension
    // also keeps it out of sight of anything looking for .json files.
    let mut temporary = OsString::from(path);
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);

    let written = File::create(temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(temporary, path));
    if written.is_err() {
        // The first failure is the one worth reporting.
        let _ = fs::remove_file(temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_whatever_windows_encoded_it_as() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("theme.json");
        let le: Vec<u8> = "\u{FEFF}Grün"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let be: Vec<u8> = "\u{FEFF}Grün"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        for bytes in [&le, &be, "Grün".as_bytes(), "\u{FEFF}Grün".as_bytes()] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(read_text(&path).unwrap(), "Grün");
        }
    }

    #[test]
    fn a_file_too_big_to_be_a_theme_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("film.mkv");
        fs::write(&path, vec![b' '; LARGEST as usize]).unwrap();
        assert_eq!(read_text(&path).unwrap().len() as u64, LARGEST);

        fs::write(&path, vec![b' '; LARGEST as usize + 1]).unwrap();
        let error = read_text(&path).unwrap_err();
        assert_eq!(error.to_string(), "it is too big to be a theme");
    }

    #[test]
    fn writing_replaces_the_file_and_leaves_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new/theme.json");
        write_atomically(&path, "one").unwrap();
        write_atomically(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_cleans_up_after_itself() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("taken.json");
        fs::create_dir(&path).unwrap();
        assert!(write_atomically(&path, "text").is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
