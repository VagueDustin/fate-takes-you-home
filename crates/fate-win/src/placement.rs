// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Where the tray panel belongs.
//!
//! Everything is in physical pixels. Logical coordinates are read against a window's *current*
//! monitor, so using them to move a window *onto* another monitor lands it half off the screen on
//! a mixed-scale desktop.

use windows::Win32::Foundation::{LPARAM, POINT, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA,
    SHAppBarMessage,
};
use windows::core::BOOL;

use crate::dpi::PhysicalPixels;
use crate::{LogicalSize, Rect};

/// The screen edge the taskbar is docked to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskbarEdge {
    /// The left edge.
    Left,
    /// The top edge.
    Top,
    /// The right edge.
    Right,
    /// The bottom edge, where Windows puts it by default.
    Bottom,
}

impl TaskbarEdge {
    /// The direction from the panel towards the bar, as a unit vector. The panel starts displaced
    /// this way and travels back, so that it reads as coming out of the bar.
    #[must_use]
    pub const fn slide(self) -> (f64, f64) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Top => (0.0, -1.0),
            Self::Right => (1.0, 0.0),
            Self::Bottom => (0.0, 1.0),
        }
    }

    /// The point of the panel, in fractions of its size, that it should grow from: the middle of
    /// the side nearest the bar.
    #[must_use]
    pub const fn growth_origin(self) -> (f64, f64) {
        match self {
            Self::Left => (0.0, 0.5),
            Self::Top => (0.5, 0.0),
            Self::Right => (1.0, 0.5),
            Self::Bottom => (0.5, 1.0),
        }
    }
}

/// Where the taskbar is and how it behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taskbar {
    /// The edge it is docked to.
    pub edge: TaskbarEdge,
    /// Its rectangle. Empty when the shell would not say.
    pub bounds: Rect,
    /// Whether it hides itself until the pointer reaches the edge.
    pub auto_hide: bool,
}

impl Taskbar {
    /// The guess for when the shell will not answer.
    pub const UNKNOWN: Self = Self {
        edge: TaskbarEdge::Bottom,
        bounds: Rect::new(0, 0, 0, 0),
        auto_hide: false,
    };

    /// What to anchor the panel to when the tray icon's own place is not known: the end of the
    /// bar, which is where the notification area is.
    #[must_use]
    pub const fn fallback_anchor(self) -> Rect {
        Rect::new(self.bounds.right(), self.bounds.y, 1, self.bounds.height)
    }

    /// The thickness to keep clear while the bar is hidden.
    ///
    /// Some builds report the bar's full size while it is hidden and some a sliver, so the figure
    /// is held to a range that looks right for both.
    const fn reserve(self) -> i32 {
        if !self.auto_hide {
            return 0;
        }

        let thickness = match self.edge {
            TaskbarEdge::Left | TaskbarEdge::Right => self.bounds.width,
            TaskbarEdge::Top | TaskbarEdge::Bottom => self.bounds.height,
        };

        if thickness < 2 {
            2
        } else if thickness > 80 {
            80
        } else {
            thickness
        }
    }
}

/// A display's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    /// The whole display.
    pub bounds: Rect,
    /// The part not taken by the taskbar and other docked bars.
    pub work_area: Rect,
    /// The effective dots per inch; 96 is 100% scaling.
    pub dpi: u32,
}

impl Monitor {
    /// What to assume when Windows will not describe a display.
    const FALLBACK: Self = Self {
        bounds: Rect::new(0, 0, 1920, 1080),
        work_area: Rect::new(0, 0, 1920, 1040),
        dpi: 96,
    };

    /// Physical pixels per logical pixel.
    #[must_use]
    pub fn scale(&self) -> f64 {
        f64::from(self.dpi) / 96.0
    }
}

/// Everything that decides where the panel goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacementRequest {
    /// The tray icon, or whatever stands in for it.
    pub anchor: Rect,
    /// The taskbar.
    pub taskbar: Taskbar,
    /// The display the panel should appear on. Its scale is the one used, not the window's.
    pub monitor: Monitor,
    /// The visible panel's size, without its shadow.
    pub panel: LogicalSize,
    /// The gap to leave between the panel and the bar, in logical pixels.
    pub margin: f64,
    /// The empty frame around the panel that its shadow is drawn in, in logical pixels.
    pub shadow: f64,
}

/// Where the panel goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The visible panel.
    pub panel: Rect,
    /// The window: the panel plus its shadow frame.
    pub window: Rect,
    /// The edge the panel comes out of.
    pub edge: TaskbarEdge,
}

/// Places the panel against the taskbar, centred on the anchor and kept on the display.
///
/// The *panel* is what gets placed and the window is grown around it afterwards. Placing the window
/// would count its empty shadow frame as part of the panel, and a theme asking for a 12px gap would
/// silently get 28.
#[must_use]
pub fn place(request: &PlacementRequest) -> Placement {
    let scale = request.monitor.scale();
    let width = to_physical(request.panel.width.max(0.0), scale);
    let height = to_physical(request.panel.height.max(0.0), scale);
    let margin = to_physical(request.margin, scale);
    let shadow = to_physical(request.shadow, scale);

    let anchor = request.anchor;
    let work = request.monitor.work_area;
    let edge = request.taskbar.edge;

    // An auto-hidden bar leaves the work area covering the whole screen, so the panel would sit
    // underneath the bar the moment it slides out.
    let inset = request.taskbar.reserve() + margin;

    let along_x = anchor.x + anchor.width / 2 - width / 2;
    let along_y = anchor.y + anchor.height / 2 - height / 2;

    let (x, y) = match edge {
        TaskbarEdge::Bottom => (along_x, work.bottom() - inset - height),
        TaskbarEdge::Top => (along_x, work.y + inset),
        TaskbarEdge::Left => (work.x + inset, along_y),
        TaskbarEdge::Right => (work.right() - inset - width, along_y),
    };

    // The far edge first and the near edge second, so that a panel taller than the display is
    // pinned to its top rather than scrolled off it.
    let x = x.min(work.right() - margin - width).max(work.x + margin);
    let y = y.min(work.bottom() - margin - height).max(work.y + margin);

    let panel = Rect::new(x, y, width, height);

    Placement {
        panel,
        window: panel.inflated(shadow),
        edge,
    }
}

/// Far beyond any desktop, and small enough that adding several together cannot overflow.
const LONGEST: f64 = 1_000_000.0;

/// Rounds a logical length up to whole physical pixels. A length no display could hold, which only
/// a mistake in a theme asks for, is cut to one that can still be calculated with.
#[must_use]
pub fn to_physical(logical: f64, scale: f64) -> i32 {
    (logical * scale).ceil().clamp(-LONGEST, LONGEST) as i32
}

/// Asks the shell where the taskbar is.
#[must_use]
pub fn taskbar() -> Taskbar {
    let _pixels = PhysicalPixels::enter();
    let mut data = app_bar_data();

    // SAFETY: `data` is a live structure whose size field is set.
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &raw mut data) } == 0 {
        return Taskbar::UNKNOWN;
    }

    let edge = match data.uEdge {
        ABE_LEFT => TaskbarEdge::Left,
        ABE_TOP => TaskbarEdge::Top,
        ABE_RIGHT => TaskbarEdge::Right,
        _ => TaskbarEdge::Bottom,
    };

    let mut state = app_bar_data();
    // SAFETY: as above.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &raw mut state) };

    Taskbar {
        edge,
        bounds: data.rc.into(),
        auto_hide: state & ABS_AUTOHIDE as usize != 0,
    }
}

fn app_bar_data() -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    }
}

/// The display to open the panel on for an anchor.
#[must_use]
pub fn monitor_for(anchor: Rect) -> Monitor {
    let _pixels = PhysicalPixels::enter();

    // An empty rectangle is not on any display, but its corner still is.
    // SAFETY: the rectangle outlives the call, and neither call keeps it.
    let handle = unsafe {
        if anchor.is_empty() {
            let corner = POINT {
                x: anchor.x,
                y: anchor.y,
            };
            MonitorFromPoint(corner, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromRect(&RECT::from(anchor), MONITOR_DEFAULTTONEAREST)
        }
    };

    describe(handle).unwrap_or(Monitor::FALLBACK)
}

/// Every display attached now.
#[must_use]
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(
        handle: HMONITOR,
        _: HDC,
        _: *mut RECT,
        found: LPARAM,
    ) -> BOOL {
        // SAFETY: `found` is the vector below, borrowed for the whole of the enumeration, which
        // calls this on the same thread and never re-enters it.
        let found = unsafe { &mut *(found.0 as *mut Vec<Monitor>) };
        found.extend(describe(handle));
        TRUE
    }

    let _pixels = PhysicalPixels::enter();
    let mut found: Vec<Monitor> = Vec::new();

    // SAFETY: `found` outlives the call, and nothing else touches it meanwhile.
    let complete =
        unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut found as isize)) };

    if !complete.as_bool() {
        log::warn!("Could not list every display.");
    }

    found
}

fn describe(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };

    // SAFETY: `info` is live and its size field is set. A stale handle makes the call fail.
    if !unsafe { GetMonitorInfoW(handle, &raw mut info) }.as_bool() {
        return None;
    }

    let (mut dpi, mut vertical) = (0, 0);
    // SAFETY: both out parameters are live for the call.
    let answered =
        unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut vertical) };

    Some(Monitor {
        bounds: info.rcMonitor.into(),
        work_area: info.rcWork.into(),
        dpi: if answered.is_ok() && dpi > 0 { dpi } else { 96 },
    })
}

#[cfg(test)]
mod tests;
