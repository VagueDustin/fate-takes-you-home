// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What Windows offers a window beyond what a UI toolkit does.
//!
//! The effects return whether Windows applied them rather than an error. They are niceties whose
//! availability varies by build, and none is worth failing a window over: the caller paints the
//! surface itself instead.

use std::ffi::c_void;
use std::sync::LazyLock;

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW, DWMSBT_NONE,
    DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    DWMWCP_ROUNDSMALL, DWMWINDOWATTRIBUTE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetActiveWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, s, w};

use crate::dpi::PhysicalPixels;
use crate::{Rect, Rgb};

/// Windows 11 21H2. Before it, corner preferences are ignored.
const WINDOWS_11: u32 = 22000;

/// Windows 11 22H2, where the system backdrop became documented.
const WINDOWS_11_22H2: u32 = 22621;

static WINDOWS_BUILD: LazyLock<u32> = LazyLock::new(|| {
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };

    // `GetVersionEx` tells an application without the right manifest that it is on Windows 8.
    // SAFETY: the structure is live and its size field is set.
    let status = unsafe { RtlGetVersion(&raw mut version) };
    if status.is_ok() {
        version.dwBuildNumber
    } else {
        0
    }
});

/// The Windows build number, or zero when it cannot be read.
pub(crate) fn windows_build() -> u32 {
    *WINDOWS_BUILD
}

/// Where a window sits among the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stacking {
    /// Above everything that is not itself topmost.
    Topmost,
    /// Wherever it already is.
    Unchanged,
}

/// Whether moving a window also activates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// Whatever has the focus keeps it.
    Keep,
    /// The moved window becomes the active one.
    Take,
}

/// How a window's corners are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Corners {
    /// Whatever Windows would do on its own.
    #[default]
    System,
    /// Square.
    Square,
    /// Rounded, as Windows 11 draws a window.
    Round,
    /// Rounded less, as Windows 11 draws a menu.
    RoundSmall,
}

/// What Windows draws behind a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backdrop {
    /// Nothing.
    #[default]
    None,
    /// Mica: the wallpaper, heavily softened. Meant for long-lived windows.
    Mica,
    /// Acrylic: a blur of whatever is behind. Meant for transient ones.
    Acrylic,
}

const fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// Moves and sizes a window, in physical pixels. Does not show it.
///
/// Returns whether the window ended up where it was put.
pub fn set_bounds(hwnd: isize, bounds: Rect, stacking: Stacking, activation: Activation) -> bool {
    let _pixels = PhysicalPixels::enter();

    let (after, mut flags) = match stacking {
        Stacking::Topmost => (Some(HWND_TOPMOST), Default::default()),
        Stacking::Unchanged => (None, SWP_NOZORDER),
    };
    if activation == Activation::Keep {
        flags |= SWP_NOACTIVATE;
    }

    // Twice at most. Landing on a display with another scale sends the window a suggested size on
    // the way, which toolkits obey, undoing the size just asked for.
    (0..2).any(|_| {
        let mut landed = RECT::default();

        // SAFETY: a stale handle makes either call fail, and `landed` is live for the second.
        unsafe {
            SetWindowPos(
                handle(hwnd),
                after,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                flags,
            )
            .and_then(|()| GetWindowRect(handle(hwnd), &raw mut landed))
        }
        .is_ok()
            && Rect::from(landed) == bounds
    })
}

/// Keeps a window off the taskbar and out of Alt+Tab. Call it before the window is first shown.
pub fn make_tool_window(hwnd: isize) {
    // SAFETY: only the style bits change. A stale handle makes both calls do nothing.
    unsafe {
        let style = GetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE);
        let style = (style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE, style);
    }
}

/// Whether a window has the foreground.
#[must_use]
pub fn is_foreground(hwnd: isize) -> bool {
    // SAFETY: takes nothing and returns a handle that is only compared.
    hwnd != 0 && unsafe { GetForegroundWindow() } == handle(hwnd)
}

/// Takes the foreground, working around the rule that normally forbids it. Call it on the thread
/// that owns the window.
///
/// Windows grants the foreground only to a process that has it or received the last input. After a
/// click on a tray icon that is Explorer, so the plain call is refused, the panel opens without
/// focus and closes again at once. Attaching to the foreground window's input queue for the length
/// of the call makes the two threads count as one.
pub fn force_foreground(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }

    let window = handle(hwnd);

    // SAFETY: every handle is either ours or only asked about, and a stale one makes a call fail.
    // The attachment is undone before returning, so no other thread keeps our input queue.
    unsafe {
        if SetForegroundWindow(window).as_bool() {
            return true;
        }

        let current = GetForegroundWindow();
        if current.is_invalid() {
            return false;
        }

        let theirs = GetWindowThreadProcessId(current, None);
        let ours = GetCurrentThreadId();
        if theirs == 0 || theirs == ours {
            return false;
        }

        let attached = AttachThreadInput(ours, theirs, true).as_bool();

        // Each of these helps on some builds and is refused on others; only the foreground counts.
        let _ = BringWindowToTop(window);
        let taken = SetForegroundWindow(window).as_bool();
        let _ = SetActiveWindow(window);
        let _ = SetFocus(Some(window));

        if attached {
            let _ = AttachThreadInput(ours, theirs, false);
        }

        taken
    }
}

/// Draws the title bar and border dark, so that a dark window does not get a white caption.
pub fn set_dark_frame(hwnd: isize, dark: bool) -> bool {
    // Windows 10 before 2004 knew the same attribute by another number.
    const BEFORE_2004: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(19);

    let dark = BOOL::from(dark);
    set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark)
        || set_attribute(hwnd, BEFORE_2004, dark)
}

/// Rounds or squares a window's corners. Windows 11 only.
pub fn set_corners(hwnd: isize, corners: Corners) -> bool {
    let preference: DWM_WINDOW_CORNER_PREFERENCE = match corners {
        Corners::System => DWMWCP_DEFAULT,
        Corners::Square => DWMWCP_DONOTROUND,
        Corners::Round => DWMWCP_ROUND,
        Corners::RoundSmall => DWMWCP_ROUNDSMALL,
    };

    windows_build() >= WINDOWS_11 && set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, preference)
}

/// Asks for a system backdrop. Windows 11 22H2 and later.
///
/// Nothing shows on a layered window, which Windows does not draw behind. [`set_acrylic`] is the
/// only blur there.
pub fn set_backdrop(hwnd: isize, backdrop: Backdrop) -> bool {
    let kind: DWM_SYSTEMBACKDROP_TYPE = match backdrop {
        Backdrop::None => DWMSBT_NONE,
        Backdrop::Mica => DWMSBT_MAINWINDOW,
        Backdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
    };

    if windows_build() < WINDOWS_11_22H2 || !set_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, kind) {
        return false;
    }

    // The backdrop only shows where the frame reaches into the client area.
    let everywhere = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };

    // SAFETY: the margins outlive the call.
    if let Err(error) = unsafe { DwmExtendFrameIntoClientArea(handle(hwnd), &raw const everywhere) }
    {
        log::debug!("Could not extend the frame under the backdrop: {error}");
    }

    true
}

/// Hides a window from the screen while everything else treats it as visible, so that it can be
/// laid out and painted before anybody sees it.
pub fn cloak(hwnd: isize, cloaked: bool) -> bool {
    set_attribute(hwnd, DWMWA_CLOAK, BOOL::from(cloaked))
}

fn set_attribute<T>(hwnd: isize, attribute: DWMWINDOWATTRIBUTE, value: T) -> bool {
    // SAFETY: the pointer and size describe `value`, which outlives the call. A size that does not
    // match the attribute is refused.
    hwnd != 0
        && unsafe {
            DwmSetWindowAttribute(
                handle(hwnd),
                attribute,
                (&raw const value).cast(),
                size_of::<T>() as u32,
            )
        }
        .is_ok()
}

/// Blurs whatever is behind a layered window, tinted. It covers the window's whole rectangle,
/// transparent parts included, so a window using it must not have a shadow frame.
///
/// Uses `SetWindowCompositionAttribute`, undocumented but unchanged since Windows 10 1803. Failure
/// is expected and looks deliberate: the theme's own translucent tint stays.
pub fn set_acrylic(hwnd: isize, tint: Rgb, opacity: f64) -> bool {
    const ENABLE_ACRYLIC: i32 = 4;
    /// Tints the whole client area rather than only the border.
    const TINT_EVERYWHERE: i32 = 2;

    set_accent(
        hwnd,
        AccentPolicy {
            state: ENABLE_ACRYLIC,
            flags: TINT_EVERYWHERE,
            gradient: to_abgr(tint, opacity),
            animation: 0,
        },
    )
}

/// Removes what [`set_acrylic`] applied.
pub fn clear_acrylic(hwnd: isize) {
    set_accent(hwnd, AccentPolicy::default());
}

/// Alpha, blue, green, red: neither of the orders used elsewhere in Win32.
fn to_abgr(tint: Rgb, opacity: f64) -> u32 {
    let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
    u32::from_be_bytes([alpha, tint.b, tint.g, tint.r])
}

#[repr(C)]
#[derive(Default)]
struct AccentPolicy {
    state: i32,
    flags: i32,
    gradient: u32,
    animation: i32,
}

#[repr(C)]
struct CompositionAttribute {
    attribute: i32,
    data: *mut c_void,
    size: usize,
}

type SetCompositionAttribute = unsafe extern "system" fn(HWND, *mut CompositionAttribute) -> BOOL;

fn set_accent(hwnd: isize, mut policy: AccentPolicy) -> bool {
    const ACCENT_POLICY: i32 = 19;

    let Some(set) = *SET_COMPOSITION_ATTRIBUTE else {
        return false;
    };

    let mut data = CompositionAttribute {
        attribute: ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: size_of::<AccentPolicy>(),
    };

    // SAFETY: both structures have the layout the export has always taken and outlive the call.
    hwnd != 0 && unsafe { set(handle(hwnd), &raw mut data) }.as_bool()
}

/// Looked up rather than linked, so that a Windows release without it degrades the look instead of
/// stopping the application from starting.
static SET_COMPOSITION_ATTRIBUTE: LazyLock<Option<SetCompositionAttribute>> = LazyLock::new(|| {
    // SAFETY: user32 is loaded for the life of the process, and the export has this signature.
    unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).ok()?;
        let export = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SetCompositionAttribute,
        >(export))
    }
});

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
    };

    use super::*;

    /// A window that is never shown.
    struct Hidden(isize);

    impl Hidden {
        fn new() -> Self {
            let window = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("Library"),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    None,
                    None,
                )
            };
            Self(window.unwrap().0 as isize)
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            unsafe { DestroyWindow(handle(self.0)) }.unwrap();
        }
    }

    #[test]
    fn a_window_lands_exactly_where_it_is_put() {
        let window = Hidden::new();

        assert!(set_bounds(
            window.0,
            Rect::new(40, 50, 368, 400),
            Stacking::Unchanged,
            Activation::Keep
        ));
    }

    #[test]
    fn a_tool_window_keeps_its_other_styles() {
        let window = Hidden::new();
        let style = || unsafe { GetWindowLongPtrW(handle(window.0), GWL_EXSTYLE) };
        let before = style();

        make_tool_window(window.0);

        assert_eq!(style(), before | WS_EX_TOOLWINDOW.0 as isize);
    }

    #[test]
    fn effects_this_windows_supports_are_applied() {
        let window = Hidden::new();
        let tint = Rgb { r: 1, g: 2, b: 3 };

        assert!(cloak(window.0, true));
        assert!(cloak(window.0, false));
        assert!(set_dark_frame(window.0, true));
        assert_eq!(
            set_corners(window.0, Corners::Round),
            windows_build() >= WINDOWS_11
        );
        assert_eq!(
            set_backdrop(window.0, Backdrop::Mica),
            windows_build() >= WINDOWS_11_22H2
        );
        assert!(set_acrylic(window.0, tint, 0.5));
        assert!(!is_foreground(window.0));
    }

    #[test]
    fn effects_on_no_window_are_refused_rather_than_fatal() {
        let tint = Rgb { r: 1, g: 2, b: 3 };

        assert!(!force_foreground(0));
        assert!(!is_foreground(0));
        assert!(!set_dark_frame(0, true));
        assert!(!set_corners(0, Corners::Round));
        assert!(!set_backdrop(0, Backdrop::Mica));
        assert!(!set_acrylic(0, tint, 0.5));
        assert!(!cloak(0, true));
        assert!(!set_bounds(
            0,
            Rect::new(0, 0, 1, 1),
            Stacking::Unchanged,
            Activation::Keep
        ));
    }

    #[test]
    fn the_acrylic_tint_is_alpha_blue_green_red() {
        let tint = Rgb {
            r: 0x11,
            g: 0x22,
            b: 0x33,
        };

        assert_eq!(to_abgr(tint, 1.0), 0xFF33_2211);
        assert_eq!(to_abgr(tint, 7.0), 0xFF33_2211);
        assert_eq!(to_abgr(tint, 0.0), 0x0033_2211);
    }

    #[test]
    fn this_windows_has_a_build_number() {
        assert!(windows_build() >= 10240);
    }
}
