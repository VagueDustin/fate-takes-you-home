// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The layout being edited, which reaches the settings only when it is saved.

use super::{
    GridCell, MAX_ROWS, Surface, WidgetKind, WidgetSpec, arrange, deepest_row, first_free_slot,
    has_overlap, in_reading_order,
};
use crate::settings::{AppSettings, PinnedEntity};

/// What a widget's stand-in card says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetTitle {
    /// The name on the live widget: its own, or the default.
    pub title: String,
    /// The name without one of its own.
    pub default_title: String,
    /// What it is.
    pub subtitle: String,
}

/// Which way an arrow key points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Up.
    Up,
    /// Down.
    Down,
}

impl Direction {
    const fn step(self) -> (i32, i32) {
        match self {
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::Up => (0, -1),
            Self::Down => (0, 1),
        }
    }
}

/// How many steps can be taken back.
const REMEMBERED: usize = 40;

/// Everything about an arrangement that one step can change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Arrangement {
    widgets: Vec<WidgetSpec>,
    /// Whether this is the standard layout, which is saved as none at all so that it keeps
    /// following the pins.
    is_standard: bool,
    shows_summary: bool,
}

/// An arrangement in progress.
#[derive(Debug, Clone)]
pub struct LayoutEditor {
    surface: Surface,
    now: Arrangement,
    /// As it is in the settings.
    saved: Arrangement,
    /// Earlier arrangements, the latest last.
    past: Vec<Arrangement>,
}

impl LayoutEditor {
    /// Starts from the saved layout, or from the standard one.
    #[must_use]
    pub fn open(surface: Surface, settings: &AppSettings) -> Self {
        let mut widgets = surface.layout(settings);
        for widget in &mut widgets {
            widget.label = widget.label.as_deref().and_then(non_blank);
        }
        let now = Arrangement {
            widgets,
            is_standard: surface.saved(settings).is_none(),
            shows_summary: settings.show_home_summary,
        };
        Self {
            surface,
            saved: now.clone(),
            now,
            past: Vec::new(),
        }
    }

    /// What is being arranged.
    #[must_use]
    pub const fn surface(&self) -> Surface {
        self.surface
    }

    /// The widgets.
    #[must_use]
    pub fn widgets(&self) -> &[WidgetSpec] {
        &self.now.widgets
    }

    /// Whether anything is different from what is saved.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.now != self.saved
    }

    /// Whether this is the standard layout, untouched.
    #[must_use]
    pub const fn is_standard(&self) -> bool {
        self.now.is_standard
    }

    /// Whether the home screen opens with the summary.
    #[must_use]
    pub const fn shows_summary(&self) -> bool {
        self.now.shows_summary
    }

    /// Changes the arrangement as one step that can be taken back. Returns whether it did.
    fn step(&mut self, change: impl FnOnce(&mut Arrangement)) -> bool {
        let mut next = self.now.clone();
        change(&mut next);
        if next.widgets != self.now.widgets {
            next.is_standard = false;
        }
        self.replace(next)
    }

    fn replace(&mut self, next: Arrangement) -> bool {
        if next == self.now {
            return false;
        }
        if self.past.len() == REMEMBERED {
            self.past.remove(0);
        }
        self.past.push(std::mem::replace(&mut self.now, next));
        true
    }

    /// Whether there is a step to take back.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Takes the last step back. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.past.pop() else {
            return false;
        };
        self.now = before;
        true
    }

    /// Chooses whether the home screen opens with the summary.
    pub fn set_shows_summary(&mut self, shows: bool) {
        self.step(|now| now.shows_summary = shows);
    }

    /// Where every widget sits, index for index with [`widgets`](Self::widgets).
    #[must_use]
    pub fn cells(&self) -> Vec<GridCell> {
        self.widgets().iter().map(WidgetSpec::cell).collect()
    }

    /// Moves every widget to these cells, as a finished drag does. Cells for some other number of
    /// widgets are from before one came or went, and would give each the place of its neighbour.
    pub fn apply(&mut self, cells: &[GridCell]) -> bool {
        cells.len() == self.widgets().len()
            && self.step(|now| {
                for (widget, cell) in now.widgets.iter_mut().zip(cells) {
                    widget.place(*cell);
                }
            })
    }

    /// Moves a widget one place in a direction, as an arrow key does. Returns whether it moved.
    ///
    /// Widgets float up, so one step down past a wider neighbour can put everything back where it
    /// was. It goes on to the first row at which it really is lower, or the key would seem dead.
    pub fn nudge(&mut self, index: usize, direction: Direction) -> bool {
        let start = self.cells();
        let Some(&cell) = start.get(index) else {
            return false;
        };
        let (across, down) = direction.step();
        let right = (self.surface.columns() - cell.w).max(0);
        let floor = deepest_row(&start, index);
        let mut target = cell;
        loop {
            target.x += across;
            target.y += down;
            if !(0..=right).contains(&target.x) || !(0..=floor).contains(&target.y) {
                return false;
            }
            let cells = arrange(&start, index, target, true);
            let landed = cells[index];
            let went = (landed.x - cell.x) * across + (landed.y - cell.y) * down;
            if went > 0 && !has_overlap(&cells) {
                return self.apply(&cells);
            }
        }
    }

    /// Makes a widget one column or row bigger or smaller, by its bottom right corner. Returns
    /// whether it changed.
    pub fn stretch(&mut self, index: usize, direction: Direction) -> bool {
        let start = self.cells();
        let Some(&cell) = start.get(index) else {
            return false;
        };
        let (across, down) = direction.step();
        let widest = (self.surface.columns() - cell.x).max(1);
        let target = GridCell {
            w: (cell.w + across).clamp(1, widest),
            h: (cell.h + down).clamp(1, MAX_ROWS),
            ..cell
        };
        let cells = arrange(&start, index, target, false);
        target != cell && !has_overlap(&cells) && self.apply(&cells)
    }

    /// Adds a widget in the first gap it fits, and returns its index.
    pub fn add(&mut self, mut widget: WidgetSpec) -> usize {
        let columns = self.surface.columns();
        widget.clamp_to(columns);
        widget.place(first_free_slot(&self.cells(), widget.w, widget.h, columns));
        self.step(|now| now.widgets.push(widget));
        self.widgets().len() - 1
    }

    /// Takes a widget away, leaving the others where they are.
    pub fn remove(&mut self, index: usize) -> bool {
        index < self.widgets().len()
            && self.step(|now| {
                now.widgets.remove(index);
            })
    }

    /// Names one widget. Returns whether that changed anything.
    ///
    /// Clearing the name, or typing the default back, goes back to the default rather than
    /// keeping a copy of it, so an entity renamed in Home Assistant still shows through.
    pub fn rename(&mut self, index: usize, typed: &str, default_title: &str) -> bool {
        let label = non_blank(typed).filter(|label| label != default_title);
        self.step(|now| {
            if let Some(widget) = now.widgets.get_mut(index) {
                widget.label = label;
            }
        })
    }

    /// Chooses how far back a graph looks.
    pub fn set_hours(&mut self, index: usize, hours: i32) -> bool {
        self.step(|now| {
            if let Some(widget) = now.widgets.get_mut(index) {
                widget.hours = hours;
            }
        })
    }

    /// Goes back to the standard layout. Like every other change it can be taken back, and is
    /// not saved until asked.
    pub fn reset(&mut self, pins: &[PinnedEntity]) -> bool {
        self.replace(Arrangement {
            widgets: self.surface.standard(pins),
            is_standard: true,
            shows_summary: self.now.shows_summary,
        })
    }

    /// What a widget's card says. `entity_name` is the server's name for an entity it knows.
    #[must_use]
    pub fn title(
        &self,
        index: usize,
        settings: &AppSettings,
        entity_name: impl Fn(&str) -> Option<String>,
    ) -> Option<WidgetTitle> {
        let widget = self.widgets().get(index)?;
        let entity_title = || match widget.entity_id.as_deref() {
            None => "Entity".to_owned(),
            Some(id) => settings
                .pin_label(id)
                .map(str::to_owned)
                .or_else(|| entity_name(id))
                .unwrap_or_else(|| id.to_owned()),
        };
        let (default_title, subtitle) = match widget.kind {
            WidgetKind::Tile => (entity_title(), "Entity tile".to_owned()),
            WidgetKind::Sparkline => (entity_title(), format!("History · {} h", widget.hours)),
            WidgetKind::QuickAction if widget.is_all_lights_off() => {
                ("All lights off".to_owned(), "Quick action".to_owned())
            }
            WidgetKind::QuickAction => (entity_title(), "Quick action".to_owned()),
            WidgetKind::Rooms => ("Rooms".to_owned(), "Every area with lights".to_owned()),
            WidgetKind::Activity => ("Activity".to_owned(), "Whole-house counts".to_owned()),
        };
        Some(WidgetTitle {
            title: widget
                .label
                .clone()
                .unwrap_or_else(|| default_title.clone()),
            default_title,
            subtitle,
        })
    }

    /// Writes the arrangement into the settings.
    pub fn save(&mut self, settings: &mut AppSettings) {
        for widget in &mut self.now.widgets {
            widget.clamp_to(self.surface.columns());
        }
        in_reading_order(&mut self.now.widgets);
        let widgets = (!self.now.is_standard && !self.now.widgets.is_empty())
            .then(|| self.now.widgets.clone());
        match self.surface {
            Surface::Home => {
                settings.home_widgets = widgets;
                settings.show_home_summary = self.now.shows_summary;
            }
            Surface::Flyout => settings.flyout_widgets = widgets,
        }
        self.saved = self.now.clone();
    }
}

fn non_blank(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG_NAME: &str = "A Very Long Scene Name";

    fn editor(label: Option<&str>) -> (LayoutEditor, AppSettings) {
        let settings = AppSettings {
            flyout_widgets: Some(vec![WidgetSpec {
                label: label.map(str::to_owned),
                entity_id: Some("scene.great_hall".to_owned()),
                ..WidgetSpec::new(WidgetKind::QuickAction, 2, 1)
            }]),
            ..AppSettings::default()
        };
        (LayoutEditor::open(Surface::Flyout, &settings), settings)
    }

    fn title(editor: &LayoutEditor, settings: &AppSettings) -> String {
        editor
            .title(0, settings, |_| Some(LONG_NAME.to_owned()))
            .unwrap()
            .title
    }

    #[test]
    fn a_new_name_is_saved_with_the_layout() {
        let (mut editor, mut settings) = editor(None);
        assert_eq!(title(&editor, &settings), LONG_NAME);

        editor.rename(0, "  Bright  ", LONG_NAME);
        assert!(editor.is_dirty());
        assert_eq!(title(&editor, &settings), "Bright");
        editor.save(&mut settings);
        assert!(!editor.is_dirty());
        assert_eq!(
            settings.flyout_widgets.unwrap()[0].label.as_deref(),
            Some("Bright")
        );
    }

    #[test]
    fn clearing_the_name_or_typing_the_default_goes_back_to_the_entitys_own() {
        for typed in ["", "   ", LONG_NAME] {
            let (mut editor, settings) = editor(Some("Bright"));
            editor.rename(0, typed, LONG_NAME);
            assert_eq!(title(&editor, &settings), LONG_NAME);
            assert_eq!(editor.widgets()[0].label, None);
        }
    }

    #[test]
    fn a_name_left_as_it_was_is_not_a_change() {
        let (mut editor, _) = editor(Some("Bright"));
        editor.rename(0, "Bright", LONG_NAME);
        editor.apply(&editor.cells());
        editor.set_shows_summary(false);
        assert!(!editor.is_dirty());
    }

    #[test]
    fn a_new_widget_goes_beside_the_last_and_nothing_is_saved_until_asked() {
        let (mut editor, mut settings) = editor(None);
        let before = settings.clone();
        assert_eq!(editor.add(WidgetSpec::all_lights_off()), 1);
        assert_eq!(editor.cells()[1], GridCell::new(2, 0, 2, 1));
        assert_eq!(settings, before);

        editor.remove(0);
        editor.save(&mut settings);
        assert_eq!(settings.flyout_widgets.as_ref().unwrap().len(), 1);
        editor.reset(&settings.pinned);
        assert!(editor.is_dirty());
        editor.save(&mut settings);
        assert_eq!(settings.flyout_widgets, None);
        assert!(!editor.is_dirty());
    }

    fn pins(count: usize) -> Vec<PinnedEntity> {
        (0..count)
            .map(|index| PinnedEntity {
                entity_id: format!("light.lamp_{index}"),
                ..PinnedEntity::default()
            })
            .collect()
    }

    /// The home screen with these cells, one tile in each.
    fn home(cells: &[(i32, i32, i32, i32)]) -> LayoutEditor {
        let widgets = cells.iter().enumerate().map(|(index, &(x, y, w, h))| {
            let id = format!("light.lamp_{index}");
            let mut spec = WidgetSpec::for_surface(WidgetKind::Tile, Some(&id), Surface::Home);
            spec.place(GridCell::new(x, y, w, h));
            spec
        });
        let settings = AppSettings {
            home_widgets: Some(widgets.collect()),
            ..AppSettings::default()
        };
        LayoutEditor::open(Surface::Home, &settings)
    }

    fn cells(editor: &LayoutEditor) -> Vec<(i32, i32, i32, i32)> {
        let cells = editor.cells();
        cells.iter().map(|c| (c.x, c.y, c.w, c.h)).collect()
    }

    #[test]
    fn looking_at_the_standard_layout_does_not_stop_it_following_the_pins() {
        let mut settings = AppSettings {
            pinned: pins(2),
            ..AppSettings::default()
        };
        let mut editor = LayoutEditor::open(Surface::Home, &settings);
        editor.set_shows_summary(true);
        assert!(editor.is_dirty());
        editor.save(&mut settings);
        assert!(settings.show_home_summary);
        assert_eq!(settings.home_widgets, None);

        assert!(editor.nudge(1, Direction::Right));
        editor.save(&mut settings);
        assert!(settings.home_widgets.is_some());
    }

    #[test]
    fn every_kind_of_step_can_be_taken_back_until_nothing_is_different() {
        let mut settings = AppSettings {
            home_widgets: Some(home(&[(0, 0, 2, 1), (2, 0, 2, 1)]).widgets().to_vec()),
            pinned: pins(5),
            ..AppSettings::default()
        };
        let mut editor = LayoutEditor::open(Surface::Home, &settings);
        let start = editor.widgets().to_vec();
        assert!(!editor.can_undo());

        assert!(editor.nudge(0, Direction::Right));
        assert!(editor.stretch(0, Direction::Down));
        assert!(editor.rename(0, "Lamp", "Default"));
        editor.add(WidgetSpec::all_lights_off());
        assert!(editor.remove(1));
        editor.set_shows_summary(true);
        assert!(editor.set_hours(0, 72));
        assert!(editor.reset(&settings.pinned));
        assert!(editor.is_standard());
        for _ in 0..8 {
            assert!(editor.is_dirty());
            assert!(editor.undo());
        }
        assert!(!editor.undo());
        assert!(!editor.is_dirty());
        assert_eq!(editor.widgets(), start);
        editor.save(&mut settings);
        assert_eq!(settings.home_widgets.unwrap(), start);
    }

    #[test]
    fn a_step_that_changes_nothing_is_not_one_to_take_back() {
        let mut editor = home(&[(0, 0, 6, 1)]);
        assert!(!editor.nudge(0, Direction::Left));
        assert!(!editor.nudge(0, Direction::Up));
        assert!(!editor.nudge(0, Direction::Down));
        assert!(!editor.stretch(0, Direction::Up));
        assert!(!editor.stretch(0, Direction::Right));
        assert!(!editor.remove(4));
        assert!(!editor.nudge(4, Direction::Down));
        assert!(!editor.can_undo());
    }

    #[test]
    fn an_arrow_key_carries_a_widget_past_a_wider_neighbour() {
        // One row further down would only float back up.
        let mut editor = home(&[(0, 0, 2, 1), (0, 1, 6, 1)]);
        assert!(editor.nudge(0, Direction::Down));
        assert_eq!(cells(&editor), [(0, 1, 2, 1), (0, 0, 6, 1)]);
        assert!(editor.nudge(0, Direction::Up));
        assert_eq!(cells(&editor), [(0, 0, 2, 1), (0, 1, 6, 1)]);
    }

    #[test]
    fn a_widget_made_bigger_pushes_the_one_beneath_it_down() {
        let mut editor = home(&[(0, 0, 2, 1), (0, 1, 2, 1)]);
        assert!(editor.stretch(0, Direction::Down));
        assert_eq!(cells(&editor), [(0, 0, 2, 2), (0, 2, 2, 1)]);
        assert!(editor.stretch(0, Direction::Up));
        assert_eq!(cells(&editor), [(0, 0, 2, 1), (0, 1, 2, 1)]);
    }

    #[test]
    fn cells_from_before_a_widget_went_are_not_given_to_the_others() {
        let mut editor = home(&[(0, 0, 2, 1), (2, 0, 2, 2), (4, 0, 1, 1)]);
        let before = editor.cells();
        assert!(editor.remove(0));
        let after = editor.cells();
        assert!(!editor.apply(&before));
        assert_eq!(editor.cells(), after);
    }

    #[test]
    fn a_layout_with_nothing_on_it_is_saved_as_the_standard_one() {
        let mut settings = AppSettings {
            home_widgets: Some(home(&[(0, 0, 2, 1)]).widgets().to_vec()),
            ..AppSettings::default()
        };
        let mut editor = LayoutEditor::open(Surface::Home, &settings);
        editor.remove(0);
        editor.save(&mut settings);
        assert_eq!(settings.home_widgets, None);
    }
}
