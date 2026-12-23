// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Keeps the access token out of the settings file as plain text.
//!
//! The data protection API ties the result to the user's Windows account, so it is useless on
//! another account or another machine. That is no defence against malware already running as the
//! user; it is one against a synced profile, a stray backup or a settings file in a bug report.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;
use zeroize::{Zeroize as _, Zeroizing};

/// Binds the result to this one use, so that something another program protected cannot be swapped
/// in. It is not a key, and not the application's identity either: it is part of the format of
/// every token already stored, and changing it would lose them all.
const ENTROPY: &[u8] = b"VagueDustin Enterprises/Fate Takes You Home/token/v1";

/// Encrypts a secret for this Windows account, as Base64.
///
/// `None` for an empty secret, and when Windows will not encrypt, as happens in some sandboxes:
/// not storing the token is the right outcome there, and storing it readable is not.
#[must_use]
pub fn protect(plaintext: &str) -> Option<String> {
    if plaintext.is_empty() {
        return None;
    }

    let input = blob(plaintext.as_bytes());
    let entropy = blob(ENTROPY);
    let mut output = Output::default();

    // SAFETY: both inputs outlive the call and are only read. The output is freed by its owner.
    let result = unsafe {
        CryptProtectData(
            &raw const input,
            PCWSTR::null(),
            Some(&raw const entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    };

    result
        .inspect_err(|error| log::error!("Windows would not protect the token: {error}"))
        .ok()?;

    Some(STANDARD.encode(output.bytes()))
}

/// Decrypts what [`protect`] produced. The result is wiped from memory when dropped.
///
/// `None` when there is nothing stored, it is malformed, or another Windows account made it. All
/// of them mean the same to the caller: there is no usable token.
#[must_use]
pub fn unprotect(protected: &str) -> Option<Zeroizing<String>> {
    // .NET, which wrote the tokens already out there, reads Base64 past any white space.
    let compact: String = protected.split_whitespace().collect();
    if compact.is_empty() {
        return None;
    }

    let cipher = STANDARD.decode(compact).ok()?;
    let input = blob(&cipher);
    let entropy = blob(ENTROPY);
    let mut output = Output::default();

    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(
            &raw const input,
            None,
            Some(&raw const entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    }
    .ok()?;

    let text = std::str::from_utf8(output.bytes()).ok()?;
    Some(Zeroizing::new(text.to_owned()))
}

/// Describes a token without revealing it: enough to tell which of several is stored, and safe to
/// have on screen while sharing it.
#[must_use]
pub fn describe(token: Option<&str>) -> String {
    let token = token.unwrap_or_default().trim();
    if token.is_empty() {
        return "No token stored".to_owned();
    }

    match token.char_indices().rev().nth(3) {
        Some((start, _)) if start > 0 => format!("Stored · ends in {}", &token[start..]),
        _ => "Stored".to_owned(),
    }
}

/// Points Windows at bytes it will only read; the structure is shared with output, hence `*mut`.
const fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// What Windows allocated for a result: wiped, then freed.
#[derive(Default)]
struct Output(CRYPT_INTEGER_BLOB);

impl Output {
    fn bytes(&self) -> &[u8] {
        if self.0.pbData.is_null() {
            return &[];
        }

        // SAFETY: Windows allocated this many bytes here, and they live until `self` is dropped.
        unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if self.0.pbData.is_null() {
            return;
        }

        // SAFETY: as in `bytes`, with nothing else borrowing them; freed once, here.
        unsafe {
            std::slice::from_raw_parts_mut(self.0.pbData, self.0.cbData as usize).zeroize();
            LocalFree(Some(HLOCAL(self.0.pbData.cast())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_round_trips_and_is_not_readable_in_between() {
        let stored = protect("great-hall-token-é").unwrap();

        assert!(!stored.contains("great-hall"));
        assert_eq!(unprotect(&stored).unwrap().as_str(), "great-hall-token-é");
    }

    #[test]
    fn white_space_a_hand_edit_left_behind_does_not_lose_the_token() {
        let stored = protect("library").unwrap();
        let (start, end) = stored.split_at(20);

        assert_eq!(
            unprotect(&format!(" {start}\r\n{end} ")).unwrap().as_str(),
            "library"
        );
    }

    #[test]
    fn nothing_stored_and_nothing_usable_read_the_same() {
        assert_eq!(protect(""), None);
        assert_eq!(unprotect(""), None);
        assert_eq!(unprotect("   "), None);
        assert_eq!(unprotect("not base64!"), None);
        assert_eq!(unprotect("bm90IGEgcHJvdGVjdGVkIGJsb2I="), None);
    }

    #[test]
    fn a_description_gives_away_only_the_last_four_characters() {
        assert_eq!(describe(None), "No token stored");
        assert_eq!(describe(Some("  ")), "No token stored");
        assert_eq!(describe(Some("abcd")), "Stored");
        assert_eq!(describe(Some(" secret-wxyz ")), "Stored · ends in wxyz");
    }
}
