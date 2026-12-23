// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The single-threaded apartment the shell's own dialogs and file operations insist on.

use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};

/// Membership of an apartment, given up when dropped. It belongs to the thread that made it.
pub(crate) struct Apartment {
    joined: bool,
    _here: std::marker::PhantomData<*const ()>,
}

impl Apartment {
    pub(crate) fn enter() -> Self {
        // SAFETY: nothing is passed. The count is evened out in `drop`, on this same thread.
        let joined =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                .is_ok();
        Self {
            joined,
            _here: std::marker::PhantomData,
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: evens out the call in `enter`.
            unsafe { CoUninitialize() };
        }
    }
}
