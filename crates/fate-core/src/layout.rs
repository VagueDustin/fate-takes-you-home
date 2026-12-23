// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Widgets on a grid: what they are, where they sit, and how they make way for one another.

mod drag;
mod editor;
mod grid;
mod reflow;

use serde::Serialize;

pub use drag::{Drag, DragFrame, DragMode, Point, auto_scroll_step};
pub use editor::{Direction, LayoutEditor, WidgetTitle};
pub use grid::{GridMetrics, PixelRect};
pub use reflow::{GridCell, arrange, deepest_row, first_free_slot, fit, has_overlap};

use crate::named::named_enum;
use crate::settings::{AppSettings, Choice, Fields, PinnedEntity};

/// The built-in action that turns every light off.
pub const ALL_LIGHTS_OFF: &str = "allLightsOff";

/// The tallest a widget may be, in rows.
pub const MAX_ROWS: i32 = 6;

/// Far beyond any layout, and near enough that adding heights to it cannot overflow.
const LOWEST_ROW: i32 = 9_999;

named_enum! {
    /// What a widget is.
    #[derive(Default)]
    pub enum WidgetKind {
        /// One entity, with its full tile.
        #[default]
        Tile,
        /// A single button that does one thing.
        QuickAction,
        /// Every room with lights, lit first.
        Rooms,
        /// The whole-house counts.
        Activity,
        /// A history graph of one numeric entity.
        Sparkline,
    }
}

impl WidgetKind {
    /// Whether the widget shows a name, so that renaming it means something.
    #[must_use]
    pub const fn can_rename(self) -> bool {
        matches!(self, Self::Tile | Self::QuickAction | Self::Sparkline)
    }

    /// Whether it needs the whole-house tallies, which only the home screen has.
    #[must_use]
    pub const fn is_summary(self) -> bool {
        matches!(self, Self::Rooms | Self::Activity)
    }
}

/// One widget placed on a grid, in cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSpec {
    /// What it is.
    pub kind: WidgetKind,
    /// The entity it points at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    /// A quick action's built-in action, currently only [`ALL_LIGHTS_OFF`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The name shown instead of the entity's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Column of its left edge.
    pub x: i32,
    /// Row of its top edge.
    pub y: i32,
    /// Columns covered.
    pub w: i32,
    /// Rows covered.
    pub h: i32,
    /// How far back a graph looks.
    pub hours: i32,
}

impl WidgetSpec {
    /// A widget of this kind and size at the top left.
    #[must_use]
    pub fn new(kind: WidgetKind, w: i32, h: i32) -> Self {
        Self {
            kind,
            entity_id: None,
            action: None,
            label: None,
            x: 0,
            y: 0,
            w,
            h,
            hours: 24,
        }
    }

    /// The button that turns every light off.
    #[must_use]
    pub fn all_lights_off() -> Self {
        Self {
            action: Some(ALL_LIGHTS_OFF.to_owned()),
            ..Self::new(WidgetKind::QuickAction, 2, 1)
        }
    }

    /// A widget at the size the editor first gives its kind.
    #[must_use]
    pub fn for_surface(kind: WidgetKind, entity_id: Option<&str>, surface: Surface) -> Self {
        let columns = surface.columns();
        let (w, h) = match (kind, surface) {
            (WidgetKind::Tile, Surface::Home) => (2, 1),
            (WidgetKind::Tile, Surface::Flyout) | (WidgetKind::Activity, _) => (columns, 1),
            (WidgetKind::QuickAction, _) => (2, 1),
            (WidgetKind::Sparkline, _) => (3, 2),
            (WidgetKind::Rooms, _) => (columns, 2),
        };
        Self {
            entity_id: entity_id.map(str::to_owned),
            ..Self::new(kind, w, h)
        }
    }

    /// The cells it covers.
    #[must_use]
    pub const fn cell(&self) -> GridCell {
        GridCell {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        }
    }

    /// Moves it to these cells.
    pub const fn place(&mut self, cell: GridCell) {
        self.x = cell.x;
        self.y = cell.y;
        self.w = cell.w;
        self.h = cell.h;
    }

    /// Forces it inside a grid this wide, so a hand-edited file cannot put it off the edge of
    /// the world.
    pub fn clamp_to(&mut self, columns: i32) {
        self.w = self.w.clamp(1, columns.max(1));
        self.h = self.h.clamp(1, MAX_ROWS);
        self.x = self.x.clamp(0, (columns - self.w).max(0));
        self.y = self.y.clamp(0, LOWEST_ROW);
        self.hours = self.hours.clamp(1, 168);
    }

    /// Whether it is the button that turns every light off.
    #[must_use]
    pub fn is_all_lights_off(&self) -> bool {
        self.action.as_deref() == Some(ALL_LIGHTS_OFF)
    }

    /// The name given to it, or to its entity's pin.
    ///
    /// A name given in the layout editor is meant for this one widget, so it beats the pin's.
    #[must_use]
    pub fn display_label<'a>(&'a self, settings: &'a AppSettings) -> Option<&'a str> {
        self.label
            .as_deref()
            .filter(|label| !label.trim().is_empty())
            .or_else(|| settings.pin_label(self.entity_id.as_deref()?))
    }

    /// Whether the surface can draw it, given whether its entity is there.
    #[must_use]
    pub fn can_show(&self, surface: Surface, entity_exists: bool) -> bool {
        match self.kind {
            WidgetKind::Tile => self.entity_id.is_some() && entity_exists,
            WidgetKind::QuickAction => {
                (self.entity_id.is_some() && entity_exists) || self.is_all_lights_off()
            }
            WidgetKind::Rooms | WidgetKind::Activity => surface == Surface::Home,
            WidgetKind::Sparkline => self.entity_id.is_some(),
        }
    }

    /// Reads one from the settings file. `None` when this version does not know its kind: it
    /// cannot be drawn, and turning it into something else would be a guess.
    pub(crate) fn from_fields(fields: &mut Fields<'_>) -> Option<Self> {
        let kind = match fields.choice("kind") {
            Choice::Known(kind) => kind,
            Choice::Missing => WidgetKind::default(),
            Choice::Unrecognised => return None,
        };
        Some(Self {
            kind,
            entity_id: fields.text("entityId"),
            action: fields.text("action"),
            label: fields.text("label"),
            x: fields.whole("x", 0),
            y: fields.whole("y", 0),
            w: fields.whole("w", 2),
            h: fields.whole("h", 1),
            hours: fields.whole("hours", 24),
        })
    }
}

/// Whether a surface showing `specs` changes shape when this entity appears or disappears.
///
/// Graphs also name an entity but are drawn whether or not it exists, and they point at sensors
/// that report constantly; counting them would rebuild the surface on every reading.
#[must_use]
pub fn needs_entity(specs: &[WidgetSpec], entity_id: &str) -> bool {
    specs.iter().any(|spec| {
        matches!(spec.kind, WidgetKind::Tile | WidgetKind::QuickAction)
            && spec
                .entity_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(entity_id))
    })
}

/// A place widgets are arranged on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The home screen of the full window.
    Home,
    /// The tray panel.
    Flyout,
}

impl Surface {
    /// Columns in its grid. The editor and the surface itself must agree.
    #[must_use]
    pub const fn columns(self) -> i32 {
        match self {
            Self::Home => 6,
            Self::Flyout => 4,
        }
    }

    /// The height of one row, in pixels.
    #[must_use]
    pub const fn row_height(self) -> f64 {
        match self {
            Self::Home => 84.0,
            Self::Flyout => 72.0,
        }
    }

    /// The space between two widgets, in pixels.
    #[must_use]
    pub const fn gap(self) -> f64 {
        match self {
            Self::Home => 12.0,
            Self::Flyout => 8.0,
        }
    }

    /// Columns to draw it in at this width. A narrow window would squeeze six until nothing in
    /// them could be read, and a wide one would stretch a lamp across half a metre of screen. The
    /// numbers divide so that what fills a row in one fills it in the others.
    ///
    /// Six begin where a tile two of them wide has the 190 pixels it needs for its slider and its
    /// menu. Any sooner and there would be a band of widths in which every tile lost both.
    ///
    /// Only for drawing: arranging is always done on the [saved grid](Self::columns).
    #[must_use]
    pub fn columns_at(self, width: f64) -> i32 {
        match self {
            Self::Home if width < 594.0 => 4,
            Self::Home if width >= 1500.0 => 12,
            Self::Home | Self::Flyout => self.columns(),
        }
    }

    /// What the editor says about it.
    #[must_use]
    pub const fn explainer(self) -> &'static str {
        match self {
            Self::Home => {
                "Six columns that stretch with the window. Once you change it, new pins are no \
                 longer added to Home by themselves."
            }
            Self::Flyout => {
                "Four columns, as wide as the panel itself. This is what a click on the tray \
                 icon opens."
            }
        }
    }

    /// The layout saved for it, if any. An empty one counts as none.
    #[must_use]
    pub fn saved(self, settings: &AppSettings) -> Option<&[WidgetSpec]> {
        match self {
            Self::Home => settings.home_widgets.as_deref(),
            Self::Flyout => settings.flyout_widgets.as_deref(),
        }
        .filter(|widgets| !widgets.is_empty())
    }

    /// The widgets to draw: the saved layout held to the grid, or the standard one.
    #[must_use]
    pub fn layout(self, settings: &AppSettings) -> Vec<WidgetSpec> {
        let mut specs = self
            .saved(settings)
            .map_or_else(|| self.standard(&settings.pinned), <[WidgetSpec]>::to_vec);
        for spec in &mut specs {
            spec.clamp_to(self.columns());
        }
        in_reading_order(&mut specs);
        specs
    }

    /// The standard view expressed as widgets, as somewhere to start arranging from. The rooms and
    /// the button that turns every light off are not in it: both surfaces draw them anyway.
    #[must_use]
    pub fn standard(self, pins: &[PinnedEntity]) -> Vec<WidgetSpec> {
        let columns = self.columns();
        let (top, across) = match self {
            Self::Home => (1, 3),
            Self::Flyout => (0, 1),
        };
        let width = columns / across;

        let mut specs = Vec::with_capacity(pins.len() + 1);
        if self == Self::Home {
            specs.push(WidgetSpec::new(WidgetKind::Activity, columns, 1));
        }

        for (slot, pin) in (0..).zip(pins) {
            specs.push(WidgetSpec {
                entity_id: Some(pin.entity_id.clone()),
                x: slot % across * width,
                y: top + slot / across,
                ..WidgetSpec::new(WidgetKind::Tile, width, 1)
            });
        }
        specs
    }
}

/// Puts widgets in the order they are read, which is the order the keyboard visits them in.
fn in_reading_order(widgets: &mut [WidgetSpec]) {
    widgets.sort_by_key(|widget| (widget.y, widget.x));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pins(count: usize) -> Vec<PinnedEntity> {
        (0..count)
            .map(|index| PinnedEntity {
                entity_id: format!("light.lamp_{index}"),
                ..PinnedEntity::default()
            })
            .collect()
    }

    fn cells(specs: &[WidgetSpec]) -> Vec<(i32, i32, i32, i32)> {
        specs.iter().map(|s| (s.x, s.y, s.w, s.h)).collect()
    }

    #[test]
    fn the_standard_home_is_activity_then_pins_in_threes() {
        let layout = Surface::Home.standard(&pins(4));
        assert_eq!(
            cells(&layout),
            [
                (0, 0, 6, 1),
                (0, 1, 2, 1),
                (2, 1, 2, 1),
                (4, 1, 2, 1),
                (0, 2, 2, 1)
            ]
        );
        assert_eq!(layout[0].kind, WidgetKind::Activity);
        assert_eq!(Surface::Home.standard(&[]).len(), 1);
    }

    #[test]
    fn the_standard_panel_is_full_width_pins() {
        let layout = Surface::Flyout.standard(&pins(2));
        assert_eq!(cells(&layout), [(0, 0, 4, 1), (0, 1, 4, 1)]);
    }

    #[test]
    fn a_wider_window_gets_more_columns_and_the_panel_never_does() {
        let widths = [
            (472.0, 4),
            (593.0, 4),
            (594.0, 6),
            (832.0, 6),
            (1499.0, 6),
            (1760.0, 12),
        ];
        for (width, columns) in widths {
            assert_eq!(Surface::Home.columns_at(width), columns);
            assert_eq!(Surface::Flyout.columns_at(width), 4);
        }
    }

    #[test]
    fn a_tile_never_becomes_too_narrow_for_its_slider_on_the_way_to_more_columns() {
        for width in 472..1500 {
            let width = f64::from(width);
            let columns = Surface::Home.columns_at(width);
            let grid = GridMetrics::new(columns, width, 84.0, Surface::Home.gap());
            assert!(
                grid.rect(GridCell::new(0, 0, 2, 1)).w >= 190.0,
                "at {width}"
            );
        }
    }

    #[test]
    fn a_widget_edited_off_the_grid_is_brought_back() {
        let mut spec = WidgetSpec {
            x: 40,
            y: -3,
            w: 0,
            h: 99,
            hours: 10_000,
            ..WidgetSpec::new(WidgetKind::Sparkline, 1, 1)
        };
        spec.clamp_to(6);
        assert_eq!(
            (spec.x, spec.y, spec.w, spec.h, spec.hours),
            (5, 0, 1, 6, 168)
        );

        spec.y = i32::MAX;
        spec.w = i32::MAX;
        spec.clamp_to(6);
        assert_eq!((spec.x, spec.w), (0, 6));
        assert!(spec.y + spec.h > 0);
    }

    #[test]
    fn an_empty_saved_layout_means_the_standard_one() {
        let mut settings = AppSettings {
            home_widgets: Some(Vec::new()),
            pinned: pins(1),
            ..AppSettings::default()
        };
        assert!(Surface::Home.saved(&settings).is_none());
        assert_eq!(Surface::Home.layout(&settings).len(), 2);

        settings.home_widgets = Some(vec![WidgetSpec::new(WidgetKind::Rooms, 50, 1)]);
        assert_eq!(cells(&Surface::Home.layout(&settings)), [(0, 0, 6, 1)]);
    }

    #[test]
    fn a_widgets_own_name_beats_its_pins() {
        let settings = AppSettings {
            pinned: vec![PinnedEntity {
                entity_id: "light.long_table".to_owned(),
                label: Some("Table".to_owned()),
                ..PinnedEntity::default()
            }],
            ..AppSettings::default()
        };
        let mut spec =
            WidgetSpec::for_surface(WidgetKind::Tile, Some("light.LONG_table"), Surface::Home);
        assert_eq!(spec.display_label(&settings), Some("Table"));
        spec.label = Some("  ".to_owned());
        assert_eq!(spec.display_label(&settings), Some("Table"));
        spec.label = Some("Feast".to_owned());
        assert_eq!(spec.display_label(&settings), Some("Feast"));
    }

    #[test]
    fn a_surface_draws_only_what_it_has_the_data_for() {
        let tile = WidgetSpec::for_surface(WidgetKind::Tile, Some("light.a"), Surface::Flyout);
        assert!(tile.can_show(Surface::Flyout, true));
        assert!(!tile.can_show(Surface::Flyout, false));
        let rooms = WidgetSpec::for_surface(WidgetKind::Rooms, None, Surface::Home);
        assert!(rooms.can_show(Surface::Home, false));
        assert!(!rooms.can_show(Surface::Flyout, false));
        assert!(WidgetSpec::all_lights_off().can_show(Surface::Flyout, false));
        let button = WidgetSpec::new(WidgetKind::QuickAction, 2, 1);
        assert!(!button.can_show(Surface::Home, true));
    }

    #[test]
    fn a_graph_does_not_rebuild_its_surface_on_every_reading() {
        let specs = [
            WidgetSpec::for_surface(WidgetKind::Sparkline, Some("sensor.cellar"), Surface::Home),
            WidgetSpec::for_surface(WidgetKind::Tile, Some("lock.cellar"), Surface::Home),
        ];
        assert!(!needs_entity(&specs, "sensor.cellar"));
        assert!(needs_entity(&specs, "LOCK.cellar"));
    }

    #[test]
    fn widgets_are_visited_in_the_order_they_are_read() {
        let mut lower = WidgetSpec::new(WidgetKind::Rooms, 6, 1);
        lower.y = 1;
        let mut right = WidgetSpec::new(WidgetKind::Activity, 2, 1);
        right.x = 3;
        let left = WidgetSpec::all_lights_off();
        let settings = AppSettings {
            home_widgets: Some(vec![lower.clone(), right.clone(), left.clone()]),
            ..AppSettings::default()
        };
        assert_eq!(Surface::Home.layout(&settings), [left, right, lower]);
    }
}
