// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Win32 handle behind a Slint window.

use slint::Window;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The window's `HWND`, or zero before Windows has given it one.
pub(crate) fn of(window: &Window) -> isize {
    window
        .with_winit_window(
            |window| match window.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
                _ => 0,
            },
        )
        .unwrap_or(0)
}
