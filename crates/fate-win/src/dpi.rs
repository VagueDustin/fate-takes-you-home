// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Making this thread see real pixels.

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};

/// While alive, this thread reads and writes physical pixels.
///
/// Windows scales coordinates for a thread that is not per-monitor aware. The application's
/// manifest makes it aware, but a test or a preview host has no such manifest and would place
/// everything by the wrong amount.
pub(crate) struct PhysicalPixels {
    previous: DPI_AWARENESS_CONTEXT,
}

impl PhysicalPixels {
    pub(crate) fn enter() -> Self {
        // SAFETY: changes only this thread's own setting, with a constant Windows defines.
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

        Self { previous }
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        // Null means the change was refused, so there is nothing to put back.
        if !self.previous.0.is_null() {
            // SAFETY: the value came from the matching call in `enter`, on this same thread.
            unsafe { SetThreadDpiAwarenessContext(self.previous) };
        }
    }
}
