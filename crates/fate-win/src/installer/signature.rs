// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Who signed a file.

use std::path::Path;

use windows::Win32::Foundation::{HWND, TRUST_E_NOSIGNATURE, TRUST_E_SUBJECT_FORM_UNKNOWN};
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::core::{HRESULT, HSTRING, PCWSTR};

/// What Windows makes of a file's signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    /// There is none.
    Missing,
    /// It is good, and this is who signed it.
    By(String),
    /// There is one, and it does not hold: the file was changed, or its certificate is not
    /// trusted here. The reason is Windows' own.
    Broken(String),
}

impl Signature {
    /// Reads a file's signature. Nothing is asked of the network, so a certificate withdrawn since
    /// is noticed only if Windows knows already.
    #[must_use]
    pub fn of(path: &Path) -> Self {
        let path = HSTRING::from(path.as_os_str());
        let mut file = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(path.as_ptr()),
            ..Default::default()
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &raw mut file,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
            ..Default::default()
        };
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;

        // SAFETY: the structures say how long they are and outlive both calls. What the first call
        // keeps is read before the second one, which is always made, lets go of it.
        unsafe {
            let mut verify = |data: &mut WINTRUST_DATA| {
                HRESULT(WinVerifyTrust(
                    HWND::default(),
                    &raw mut action,
                    (&raw mut *data).cast(),
                ))
            };
            let result = verify(&mut data);
            let signature = match result {
                TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN => Self::Missing,
                failed if failed.is_err() => Self::Broken(failed.message()),
                _ => signer(&data).map_or_else(
                    || Self::Broken("Windows did not say who signed it".to_owned()),
                    Self::By,
                ),
            };
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            let _ = verify(&mut data);
            signature
        }
    }
}

/// The name on the certificate that signed it.
///
/// # Safety
///
/// `data` has to be from a verification that succeeded and has not been closed.
unsafe fn signer(data: &WINTRUST_DATA) -> Option<String> {
    // SAFETY: each pointer belongs to the state the caller vouches for, and is checked before it
    // is followed.
    unsafe {
        let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
        if signer.is_null() {
            return None;
        }
        let certificate = WTHelperGetProvCertFromChain(signer, 0).as_ref()?.pCert;
        let mut name = [0; 256];
        let length = CertGetNameStringW(
            certificate,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            None,
            Some(&mut name),
        ) as usize;
        // The length counts the null at the end, and one alone means no name.
        let name = name.get(..length.checked_sub(1)?)?;
        (!name.is_empty()).then(|| String::from_utf16_lossy(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explorer() -> std::path::PathBuf {
        Path::new(&std::env::var_os("SystemRoot").unwrap()).join("explorer.exe")
    }

    #[test]
    fn a_signed_program_names_its_publisher() {
        assert_eq!(
            Signature::of(&explorer()),
            Signature::By("Microsoft Windows".to_owned())
        );
    }

    #[test]
    fn a_signed_program_that_was_changed_is_not_taken_for_an_unsigned_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("changed.exe");
        let mut bytes = std::fs::read(explorer()).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xFF;
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(Signature::of(&path), Signature::Broken(_)));
    }

    #[test]
    fn a_file_without_a_signature_says_so() {
        let own = std::env::current_exe().unwrap();
        assert_eq!(Signature::of(&own), Signature::Missing);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notes.txt");
        std::fs::write(&path, "Feast at eight.").unwrap();
        assert_eq!(Signature::of(&path), Signature::Missing);
    }
}
