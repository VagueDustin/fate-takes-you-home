// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Impossible to eyeball, so worth pinning: the failures are a panel a few pixels under the
//! taskbar or off the edge of a second monitor, and both look like "it mostly works".

use super::*;

const FHD: Monitor = Monitor {
    bounds: Rect::new(0, 0, 1920, 1080),
    work_area: Rect::new(0, 0, 1920, 1032),
    dpi: 96,
};

const PANEL: LogicalSize = LogicalSize::new(368.0, 400.0);

fn bar(edge: TaskbarEdge) -> Taskbar {
    let bounds = match edge {
        TaskbarEdge::Bottom => Rect::new(0, 1032, 1920, 48),
        TaskbarEdge::Top => Rect::new(0, 0, 1920, 48),
        TaskbarEdge::Left => Rect::new(0, 0, 48, 1080),
        TaskbarEdge::Right => Rect::new(1872, 0, 48, 1080),
    };

    Taskbar {
        edge,
        bounds,
        auto_hide: false,
    }
}

fn request(anchor: Rect, edge: TaskbarEdge) -> PlacementRequest {
    PlacementRequest {
        anchor,
        taskbar: bar(edge),
        monitor: FHD,
        panel: PANEL,
        margin: 12.0,
        shadow: 0.0,
    }
}

fn with_work_area(work_area: Rect) -> Monitor {
    Monitor { work_area, ..FHD }
}

#[test]
fn a_bottom_taskbar_puts_the_panel_above_it() {
    let placement = place(&request(Rect::new(1700, 1040, 24, 24), TaskbarEdge::Bottom));

    assert_eq!(placement.panel.y, 1032 - 12 - 400);
    assert_eq!(placement.edge.slide(), (0.0, 1.0));
}

#[test]
fn the_panel_is_centred_on_the_tray_icon() {
    let panel = place(&request(Rect::new(1000, 1040, 24, 24), TaskbarEdge::Bottom)).panel;

    assert_eq!(panel.x + panel.width / 2, 1000 + 12);
}

#[test]
fn a_top_taskbar_puts_the_panel_below_it_and_reverses_the_travel() {
    let placement = place(&PlacementRequest {
        monitor: with_work_area(Rect::new(0, 48, 1920, 1032)),
        ..request(Rect::new(1700, 10, 24, 24), TaskbarEdge::Top)
    });

    assert_eq!(placement.panel.y, 48 + 12);
    assert_eq!(placement.edge.slide(), (0.0, -1.0));
}

#[test]
fn a_left_taskbar_puts_the_panel_beside_it_and_travels_sideways() {
    let placement = place(&PlacementRequest {
        monitor: with_work_area(Rect::new(48, 0, 1872, 1080)),
        ..request(Rect::new(10, 900, 24, 24), TaskbarEdge::Left)
    });

    assert_eq!(placement.panel.x, 48 + 12);
    assert_eq!(placement.edge.slide(), (-1.0, 0.0));
}

#[test]
fn a_right_taskbar_puts_the_panel_against_the_right_edge() {
    let placement = place(&PlacementRequest {
        monitor: with_work_area(Rect::new(0, 0, 1872, 1080)),
        ..request(Rect::new(1880, 900, 24, 24), TaskbarEdge::Right)
    });

    assert_eq!(placement.panel.x, 1872 - 12 - 368);
    assert_eq!(placement.edge.slide(), (1.0, 0.0));
}

#[test]
fn the_panel_is_clamped_inside_the_work_area() {
    let panel = place(&request(Rect::new(1910, 1040, 10, 24), TaskbarEdge::Bottom)).panel;

    assert!(panel.right() <= 1920 - 12, "{panel:?} is off the right");
    assert!(panel.x >= 12, "{panel:?} is off the left");
}

#[test]
fn a_panel_taller_than_the_screen_is_pinned_to_the_top_rather_than_scrolled_off() {
    let placement = place(&PlacementRequest {
        panel: LogicalSize::new(368.0, 5000.0),
        ..request(Rect::new(1700, 1040, 24, 24), TaskbarEdge::Bottom)
    });

    assert_eq!(placement.panel.y, 12);
}

#[test]
fn an_auto_hidden_taskbar_still_gets_its_space_reserved() {
    let pinned = PlacementRequest {
        monitor: with_work_area(FHD.bounds),
        ..request(Rect::new(1700, 1070, 24, 10), TaskbarEdge::Bottom)
    };
    let hidden = PlacementRequest {
        taskbar: Taskbar {
            auto_hide: true,
            ..pinned.taskbar
        },
        ..pinned
    };

    assert_eq!(place(&hidden).panel.y, place(&pinned).panel.y - 48);
}

#[test]
fn a_hidden_bar_reporting_a_sliver_or_a_slab_is_held_to_a_sane_reserve() {
    let hidden = |height| {
        Taskbar {
            edge: TaskbarEdge::Bottom,
            bounds: Rect::new(0, 0, 1920, height),
            auto_hide: true,
        }
        .reserve()
    };

    assert_eq!(hidden(0), 2);
    assert_eq!(hidden(48), 48);
    assert_eq!(hidden(400), 80);
}

#[test]
fn placement_is_relative_to_the_given_monitor_not_the_origin() {
    let second = Monitor {
        bounds: Rect::new(1920, 0, 2560, 1440),
        work_area: Rect::new(1920, 0, 2560, 1392),
        dpi: 144,
    };

    let placement = place(&PlacementRequest {
        anchor: Rect::new(4400, 1400, 24, 24),
        monitor: second,
        taskbar: Taskbar {
            edge: TaskbarEdge::Bottom,
            bounds: Rect::new(1920, 1392, 2560, 48),
            auto_hide: false,
        },
        ..request(Rect::default(), TaskbarEdge::Bottom)
    });

    assert!(placement.panel.x >= 1920, "landed on the wrong monitor");
    // The destination's 150% is applied to the size and the margin alike.
    assert_eq!(placement.panel.y, 1392 - 18 - 600);
}

#[test]
fn the_shadow_overhangs_the_panel_without_moving_it() {
    let plain = request(Rect::new(1700, 1040, 24, 24), TaskbarEdge::Bottom);
    let shadowed = place(&PlacementRequest {
        shadow: 16.0,
        ..plain
    });

    assert_eq!(shadowed.panel, place(&plain).panel);
    assert_eq!(shadowed.window, shadowed.panel.inflated(16));
}

#[test]
fn absurd_lengths_from_a_hand_written_theme_are_survived() {
    for length in [f64::INFINITY, 1e300, f64::from(i32::MAX), -1e300, f64::NAN] {
        let placement = place(&PlacementRequest {
            panel: LogicalSize::new(length, length),
            margin: length,
            shadow: length,
            ..request(Rect::new(1700, 1040, 24, 24), TaskbarEdge::Bottom)
        });

        assert!(placement.panel.width >= 0, "{length}: {placement:?}");
        assert!(placement.panel.height >= 0, "{length}: {placement:?}");
    }
}

#[test]
fn physical_conversion_rounds_up_to_whole_pixels() {
    assert_eq!(to_physical(100.0, 1.0), 100);
    assert_eq!(to_physical(100.0, 1.5), 150);
    assert_eq!(to_physical(12.4, 1.0), 13);
}

#[test]
fn without_an_icon_to_point_at_the_panel_opens_at_the_end_of_the_bar() {
    let taskbar = bar(TaskbarEdge::Bottom);
    let panel = place(&request(taskbar.fallback_anchor(), TaskbarEdge::Bottom)).panel;

    assert_eq!(panel.right(), 1920 - 12);
}

#[test]
fn windows_describes_the_displays_in_a_way_that_adds_up() {
    let monitors = monitors();
    assert!(!monitors.is_empty());

    for monitor in monitors {
        assert!(!monitor.bounds.is_empty());
        assert!(monitor.work_area.width <= monitor.bounds.width);
        assert!(monitor.dpi >= 96);
        assert_eq!(monitor_for(monitor.bounds), monitor);
    }
}
