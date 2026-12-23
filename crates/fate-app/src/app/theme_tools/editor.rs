// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The theme editor. While it is open the whole app wears the draft, so what it looks like is
//! never a guess, and nothing is written until Save.

use std::rc::Rc;
use std::time::Duration;

use fate_theme::{
    Advice, CURVE_NAMES, Colour, Draft, Easing, Hsv, Knob, KnobSection, KnobValue, Theme,
    ThemeDocument, advise,
};
use slint::{
    ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, SharedString, TimerMode,
};

use super::rows::{self, Swatch};
use super::{App, Leave, Message, News, Surface, renew};
use crate::paint::{colour, px};
use crate::sky::{self, SkyOf};
use crate::ui;

/// Less than a frame, and longer than the time between two reports from a fast mouse.
const NEXT_FRAME: Duration = Duration::from_millis(8);
/// How long a drag has to stop for before the sky behind it is painted again.
const SKY_WAITS: Duration = Duration::from_millis(140);
/// Enough for the themes somebody goes back and forth between. Each is four megabytes.
const SKIES_KEPT: usize = 4;

const COLOURS: i32 = 0;
const TYPE: i32 = 2;
const CHECKS: i32 = 5;

/// A theme being edited.
pub(super) struct Editor {
    draft: Draft<Changed>,
    /// The theme it began as, and the file it had then.
    id: String,
    source: ThemeDocument,
    /// Whether Save can go over the theme it began as. A shipped one is never written to.
    own: bool,
    parent: SharedString,
    tab: i32,
    selected: Option<Swatch>,
    hsv: Hsv,
    /// The curve being written out by hand, which would otherwise jump back to being called by the
    /// name of a preset whenever it matched one.
    writing: Option<Knob>,
    advice: Vec<Advice>,
    /// Whether the example of movement should play once the change is on screen.
    play: bool,
}

/// What an edit was made to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Changed {
    Name,
    Description,
    Colour(Swatch),
    /// The same colour as a code, which is a step of its own: a drag may follow without the field
    /// being left first.
    Code(Swatch),
    Knob(Knob),
    /// A press that does one thing, and is always a step of its own.
    Press,
}

impl App {
    pub(super) fn wire_editor(self: &Rc<Self>) {
        let tools = self.main.global::<ui::ThemeTools>();
        tools.on_edit(self.weakly(|app| app.edit_theme()));
        tools.on_cancel(self.weakly(|app| app.cancel_editing()));
        tools.on_leave(self.weakly(|app| {
            if !app.is_held_by_editor(Leave::Editor) {
                app.settle_focus(Surface::Main);
            }
        }));
        tools.on_save(self.weakly(|app| {
            app.save_theme(false);
        }));
        tools.on_save_as_new(self.weakly(|app| {
            app.save_theme(true);
        }));
        tools.on_undo(self.weakly(|app| app.step_draft(Draft::undo)));
        tools.on_redo(self.weakly(|app| app.step_draft(Draft::redo)));
        tools.on_settled(self.weakly(|app| {
            if let Some(editor) = &mut *app.theme_tools.editor.borrow_mut() {
                editor.draft.settle();
            }
            app.repaint_draft_soon();
        }));
        tools.on_show_tab(self.weakly_with(|app, tab| {
            app.choose_font_slot(-1);
            app.with_editor(|editor| {
                editor.tab = tab;
                editor.selected = None;
                editor.writing = None;
            });
            app.show_draft();
            app.show_edited();
        }));
        tools.on_titled(self.weakly_with(|app, title: SharedString| {
            app.change_theme(Changed::Name, |document| document.name = Some(title.into()));
        }));
        tools.on_described(self.weakly_with(|app, text: SharedString| {
            app.change_theme(Changed::Description, |document| {
                document.description = Some(text.into());
            });
        }));

        self.wire_picker(&tools);
        self.wire_knobs(&tools);

        tools.on_fix(self.weakly_with(|app, index| app.fix(Some(index))));
        tools.on_fix_all(self.weakly(|app| app.fix(None)));
        tools.on_play(self.weakly(|app| app.play_motion()));
    }

    fn wire_picker(self: &Rc<Self>, tools: &ui::ThemeTools<'_>) {
        tools.on_select(self.weakly_with(|app, id| {
            app.with_editor(|editor| {
                editor.draft.settle();
                editor.selected = Swatch::from_id(id);
            });
            app.show_edited();
        }));
        let app = Rc::downgrade(self);
        tools.on_pick(move |hue, saturation, value, alpha| {
            if let Some(app) = app.upgrade() {
                let hsv = Hsv {
                    hue: hue.into(),
                    saturation: saturation.into(),
                    value: value.into(),
                };
                app.with_editor(|editor| editor.hsv = hsv);
                app.paint_selected(Changed::Colour, hsv.to_colour(alpha.into()));
                app.show_picked(None);
            }
        });
        tools.on_type_hex(self.weakly_with(|app, text: SharedString| {
            let parsed = Colour::parse(text.trim());
            app.main
                .global::<ui::ThemeTools>()
                .set_hex_bad(parsed.is_err());
            if let Ok(colour) = parsed {
                app.with_editor(|editor| editor.hsv.follow(colour));
                app.paint_selected(Changed::Code, colour);
                app.show_picked(Some(text));
            }
        }));
        tools.on_finish_hex(self.weakly(|app| {
            app.with_editor(|editor| editor.draft.settle());
            app.show_edited();
        }));
        tools.on_reset_role(self.weakly_with(|app, id| match Swatch::from_id(id) {
            Some(Swatch::Role(role)) => app.press(|document| {
                if let Some(colours) = &mut document.colours {
                    colours.set(role, None);
                }
            }),
            Some(Swatch::Wash(layer)) => app.reset_wash(layer),
            None => {}
        }));
    }

    fn wire_knobs(self: &Rc<Self>, tools: &ui::ThemeTools<'_>) {
        let app = Rc::downgrade(self);
        tools.on_turn(move |id, value| {
            if let (Some(app), Some(knob)) = (app.upgrade(), rows::knob(id)) {
                app.change_theme(Changed::Knob(knob), |document| {
                    knob.write(document, KnobValue::Number(value.into()));
                });
            }
        });
        let app = Rc::downgrade(self);
        tools.on_choose(move |id, index| {
            if let (Some(app), Some(knob), Ok(index)) =
                (app.upgrade(), rows::knob(id), usize::try_from(index))
            {
                app.choose_for_knob(knob, index);
            }
        });
        let app = Rc::downgrade(self);
        tools.on_switch(move |id, on| {
            if let (Some(app), Some(knob)) = (app.upgrade(), rows::knob(id)) {
                app.press(|document| knob.write(document, KnobValue::Switch(on)));
            }
        });
        let app = Rc::downgrade(self);
        tools.on_write_curve(move |id, text| {
            let (Some(app), Some(knob)) = (app.upgrade(), rows::knob(id)) else {
                return;
            };
            match Easing::parse(&text) {
                Some(curve) => {
                    app.with_editor(|editor| editor.play = true);
                    app.press(|document| knob.write(document, KnobValue::Curve(curve)));
                }
                None => app.toast(
                    "That is not a curve",
                    "Try cubic-bezier(0.2, 0.7, 0.3, 1). The first and third numbers go from 0 to 1.",
                    true,
                ),
            }
        });
        tools.on_reset_knob(self.weakly_with(|app, id| {
            if let Some(knob) = rows::knob(id) {
                app.with_editor(|editor| {
                    editor.play = knob.section() == KnobSection::Motion;
                    editor.writing = None;
                });
                app.press(|document| knob.clear(document));
            }
        }));
    }

    // ---------------------------------------------------------------- opening and closing

    pub(super) fn edit_theme(self: &Rc<Self>) {
        let Some(entry) = self.chosen_theme() else {
            self.toast_unreadable();
            return;
        };
        let own = entry.is_editable();
        let name = entry.display_name();
        // Nothing is written for a shipped theme until Save, so that a look around the editor does
        // not leave a file behind.
        let document = if own {
            ThemeDocument {
                // Shown and edited, so it has to be there.
                name: Some(name.to_owned()),
                ..entry.document.clone()
            }
        } else {
            ThemeDocument {
                name: Some(format!("{name} (copy)")),
                description: Some(format!("Based on {name}.")),
                based_on: Some(entry.id.clone()),
                ..ThemeDocument::default()
            }
        };
        let parent = {
            let themes = self.themes.borrow();
            document
                .based_on
                .as_deref()
                .and_then(|id| themes.find(id))
                .map_or("FATE", |entry| entry.display_name())
                .into()
        };
        self.choose_font_slot(-1);
        self.theme_tools.editor.replace(Some(Editor {
            draft: Draft::new(document),
            id: entry.id.clone(),
            source: entry.document.clone(),
            own,
            parent,
            tab: COLOURS,
            selected: None,
            hsv: Hsv::default(),
            writing: None,
            advice: Vec::new(),
            play: false,
        }));
        let tools = self.main.global::<ui::ThemeTools>();
        tools.set_renaming(false);
        tools.set_saves_over(own);
        // Whatever it said is dealt with by now, and it lies over the Save button.
        self.main.global::<ui::Toasts>().set_showing(false);
        self.show_draft();
        self.show_edited();
        tools.set_editing(true);
        self.settle_focus(Surface::Main);
    }

    /// Puts the editor away without a word. The caller paints what comes after it.
    pub(super) fn close_editor(&self) {
        if self.theme_tools.editor.take().is_none() {
            return;
        }
        self.theme_tools.paint_timer.stop();
        self.theme_tools.sky_timer.stop();
        self.choose_font_slot(-1);
        self.main.global::<ui::ThemeTools>().set_editing(false);
        self.theme_tools.roles.clear();
        self.theme_tools.knobs.clear();
        self.theme_tools.advice.clear();
    }

    /// Puts everything back as it was.
    pub(super) fn cancel_editing(&self) {
        self.close_editor();
        self.repaint();
        self.settle_focus(Surface::Main);
    }

    pub(super) fn has_unsaved_theme(&self) -> bool {
        self.theme_tools
            .editor
            .borrow()
            .as_ref()
            .is_some_and(|editor| editor.draft.is_changed())
    }

    /// Writes the draft, over the user's own theme or as another, and closes the editor. Returns
    /// whether it was written. When it was not, the editor stays and nothing is lost.
    pub(super) fn save_theme(&self, as_new: bool) -> bool {
        let Some((mut document, own, before)) =
            self.theme_tools.editor.borrow().as_ref().map(|editor| {
                (
                    editor.draft.document().clone(),
                    editor.own,
                    editor.draft.original().name.clone(),
                )
            })
        else {
            return false;
        };
        let mut name = document
            .name
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if name.is_empty() {
            self.toast("Give the theme a name first", "Then save it again.", true);
            return false;
        }
        if own && as_new && before.as_deref() == Some(name.as_str()) {
            // Two by the same name could not be told apart in the list.
            name.push_str(" (copy)");
        }
        document.name = Some(name.clone());
        self.prepare_themes_folder();
        let saved = if own && !as_new {
            let id = document.id.clone().unwrap_or_default();
            self.themes.borrow_mut().save(document).map(|_| id)
        } else {
            document.id = None;
            self.themes
                .borrow_mut()
                .save_as_new(document, &self.author())
        };
        match saved {
            Ok(id) => {
                self.close_editor();
                self.use_theme(&id);
                self.toast(&format!("Saved {name}"), "", false);
                self.settle_focus(Surface::Main);
                true
            }
            Err(error) => {
                self.toast("The theme was not saved", &error.to_string(), true);
                false
            }
        }
    }

    /// The draft as a theme, while there is one. It goes by the id of what it began as, so that the
    /// list still knows which that is.
    pub(in crate::app) fn drafted_theme(&self) -> Option<Theme> {
        let editor = self.theme_tools.editor.borrow();
        let editor = editor.as_ref()?;
        let mut theme = self.themes.borrow().resolve_draft(editor.draft.document());
        theme.id.clone_from(&editor.id);
        Some(theme)
    }

    /// The themes were read again. Says so when the file behind the draft is not what it was.
    pub(in crate::app) fn check_edited_file(&self) {
        let changed = self.with_editor(|editor| {
            let themes = self.themes.borrow();
            let now = themes.find(&editor.id).map(|entry| &entry.document);
            let changed = editor.own && now.is_some_and(|now| *now != editor.source);
            if let Some(now) = now {
                editor.source.clone_from(now);
            }
            changed
        });
        if changed == Some(true) {
            self.toast(
                "This theme's file was changed by something else",
                "Save writes over that. Cancel keeps it.",
                true,
            );
        }
    }

    // ---------------------------------------------------------------- changing it

    fn with_editor<T>(&self, act: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        self.theme_tools.editor.borrow_mut().as_mut().map(act)
    }

    pub(super) fn with_document<T>(&self, read: impl FnOnce(&ThemeDocument) -> T) -> Option<T> {
        self.with_editor(|editor| read(editor.draft.document()))
    }

    /// Makes a change and shows it within a frame.
    pub(super) fn change_theme(
        self: &Rc<Self>,
        what: Changed,
        change: impl FnOnce(&mut ThemeDocument),
    ) {
        self.with_editor(|editor| editor.draft.edit(what, change));
        self.repaint_draft_soon();
    }

    /// Makes a change that is over as soon as it is made, and may have moved the open colour.
    pub(super) fn press(self: &Rc<Self>, change: impl FnOnce(&mut ThemeDocument)) {
        self.with_editor(|editor| {
            editor.draft.settle();
            editor.draft.edit(Changed::Press, change);
            editor.draft.settle();
        });
        self.show_edited();
        self.repaint_draft_soon();
    }

    fn step_draft(self: &Rc<Self>, step: impl FnOnce(&mut Draft<Changed>) -> bool) {
        if self.with_editor(|editor| step(&mut editor.draft)) == Some(true) {
            self.show_edited();
            self.repaint_draft_soon();
        }
    }

    fn choose_for_knob(self: &Rc<Self>, knob: Knob, index: usize) {
        if knob.section() == KnobSection::Motion {
            let by_hand = index + 1 == CURVE_NAMES.len();
            self.with_editor(|editor| {
                editor.writing = by_hand.then_some(knob);
                editor.play = true;
            });
            // Written out from where it is, so there is nothing to change yet.
            if by_hand {
                self.show_draft();
                return;
            }
            let curve = Easing::PRESETS
                .get(index)
                .and_then(|name| Easing::parse(name));
            if let Some(curve) = curve {
                self.press(|document| knob.write(document, KnobValue::Curve(curve)));
            }
            return;
        }
        self.press(|document| knob.write(document, KnobValue::Choice(index)));
    }

    /// Puts one light behind the page back to what the parent has.
    fn reset_wash(self: &Rc<Self>, layer: usize) {
        let inherited =
            self.with_document(|document| self.themes.borrow().inherited_wash(document));
        let (Some(theme), Some(inherited)) = (self.drafted_theme(), inherited) else {
            return;
        };
        self.press(|document| {
            if let Some(colours) = &mut document.colours {
                colours.reset_wash(&theme.colours.depth_wash, &inherited, layer);
            }
        });
    }

    /// Gives the open colour a new value. `how` says whether it was typed or picked.
    fn paint_selected(self: &Rc<Self>, how: fn(Swatch) -> Changed, to: Colour) {
        let Some(swatch) = self.with_editor(|editor| editor.selected).flatten() else {
            return;
        };
        let theme = self.drafted_theme();
        self.change_theme(how(swatch), |document| {
            let colours = document.colours.get_or_insert_default();
            match (swatch, theme) {
                (Swatch::Role(role), _) => colours.set(role, Some(to.to_css())),
                (Swatch::Wash(layer), Some(theme)) => {
                    colours.set_wash_colour(&theme.colours.depth_wash, layer, to);
                }
                (Swatch::Wash(_), None) => {}
            }
        });
    }

    fn fix(self: &Rc<Self>, index: Option<i32>) {
        let remedies: Vec<_> = self
            .with_editor(|editor| {
                let index = index.and_then(|index| usize::try_from(index).ok());
                editor
                    .advice
                    .iter()
                    .enumerate()
                    .filter(|(place, _)| index.is_none_or(|index| index == *place))
                    .filter_map(|(_, advice)| advice.remedy)
                    .collect()
            })
            .unwrap_or_default();
        self.press(|document| {
            for remedy in remedies {
                remedy.apply(document);
            }
        });
        // The button that was pressed has gone with what it was about.
        self.paint_draft();
        self.settle_focus(Surface::Main);
    }

    fn play_motion(&self) {
        let tools = self.main.global::<ui::ThemeTools>();
        tools.set_plays(tools.get_plays().wrapping_add(1));
    }

    // ---------------------------------------------------------------- showing it

    fn repaint_draft_soon(self: &Rc<Self>) {
        let timer = &self.theme_tools.paint_timer;
        if timer.running() || self.theme_tools.editor.borrow().is_none() {
            return;
        }
        let app = Rc::downgrade(self);
        timer.start(TimerMode::SingleShot, NEXT_FRAME, move || {
            if let Some(app) = app.upgrade() {
                app.paint_draft();
            }
        });
    }

    fn paint_draft(self: &Rc<Self>) {
        self.paint();
        self.show_draft();
        let play = self.with_editor(|editor| std::mem::take(&mut editor.play));
        if play == Some(true) {
            self.play_motion();
        }
        self.renew_sky_later();
    }

    /// Brings the editor's lists up to date with the draft.
    fn show_draft(&self) {
        let Some(theme) = self.drafted_theme() else {
            return;
        };
        let tools = self.main.global::<ui::ThemeTools>();
        self.with_editor(|editor| {
            let document = editor.draft.document();
            editor.advice = advise(document, &theme);
            renew(&self.theme_tools.advice, rows::advice(&editor.advice));
            tools.set_verdict(verdict(&editor.advice).into());

            if editor.tab == COLOURS {
                renew(
                    &self.theme_tools.roles,
                    rows::roles(
                        document,
                        &theme,
                        &self.themes.borrow().inherited_wash(document),
                        &editor.advice,
                    ),
                );
            }
            let section = match editor.tab {
                COLOURS | CHECKS => None,
                1 => Some(KnobSection::Shape),
                TYPE => Some(KnobSection::Type),
                3 => Some(KnobSection::Motion),
                _ => Some(KnobSection::Ornament),
            };
            if let Some(section) = section {
                let before: Vec<_> = self.theme_tools.knobs.iter().collect();
                let mut knobs = rows::knobs(section, document, &theme, &before);
                if let Some(writing) = editor.writing {
                    rows::write_out(&mut knobs, writing);
                }
                renew(&self.theme_tools.knobs, knobs);
            }

            tools.set_tab(editor.tab);
            tools.set_parent(editor.parent.clone());
            tools.set_title(document.name.as_deref().unwrap_or_default().into());
            tools.set_description(document.description.as_deref().unwrap_or_default().into());
            tools.set_unsaved(editor.draft.is_changed());
            tools.set_can_undo(editor.draft.can_undo());
            tools.set_can_redo(editor.draft.can_redo());
            tools.set_live(colour(theme.colours.status_live));
        });
        self.show_theme_fonts();
    }

    /// Opens the picker on the selected colour as it is now, or shuts it.
    fn show_edited(&self) {
        let theme = self.drafted_theme();
        let found = self
            .with_editor(|editor| {
                let swatch = editor.selected?;
                let colour = swatch.colour(theme.as_ref()?)?;
                // Following it anyway would nudge a hue that came out of a rounded colour.
                if editor.hsv.to_colour(f64::from(colour.a) / 255.0) != colour {
                    editor.hsv.follow(colour);
                }
                Some(swatch)
            })
            .flatten();
        self.main
            .global::<ui::ThemeTools>()
            .set_selected(found.map_or(-1, Swatch::id));
        if found.is_some() {
            self.show_picked(None);
        }
    }

    /// Shows the open colour in the picker. `typed` is what is in the field, when that is where it
    /// came from: rewriting it would move the caret.
    fn show_picked(&self, typed: Option<SharedString>) {
        let Some(theme) = self.drafted_theme() else {
            return;
        };
        let tools = self.main.global::<ui::ThemeTools>();
        self.with_editor(|editor| {
            let Some(now) = editor.selected.and_then(|swatch| swatch.colour(&theme)) else {
                return;
            };
            tools.set_hue(px(editor.hsv.hue));
            tools.set_saturation(px(editor.hsv.saturation));
            tools.set_value(px(editor.hsv.value));
            tools.set_alpha(f32::from(now.a) / 255.0);
            tools.set_colour(colour(now));
            tools.set_hex(typed.unwrap_or_else(|| now.to_css().into()));
            tools.set_hex_bad(false);
        });
    }

    // ---------------------------------------------------------------- the sky

    /// The sky for a theme. While a colour is being dragged this is the last one painted, because
    /// a sky takes many frames to paint.
    pub(in crate::app) fn sky_for(&self, theme: &Theme) -> Image {
        let wanted = SkyOf::of(theme);
        let mut skies = self.theme_tools.skies.borrow_mut();
        if let Some(found) = skies.iter().position(|(of, _)| *of == wanted) {
            // Last in, last out.
            let sky = skies.remove(found);
            skies.push(sky);
        } else if self.theme_tools.editor.borrow().is_none() || skies.is_empty() {
            keep(&mut skies, wanted.clone(), sky::paint(&wanted));
        }
        skies
            .last()
            .map(|(_, image)| image.clone())
            .unwrap_or_default()
    }

    /// Has the sky painted on another thread once the draft has held still for a moment.
    fn renew_sky_later(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        let is_painted = |app: &App, of: &SkyOf| {
            app.theme_tools
                .skies
                .borrow()
                .iter()
                .any(|(known, _)| known == of)
        };
        let timer = &self.theme_tools.sky_timer;
        match self.drafted_theme() {
            Some(theme) if !is_painted(self, &SkyOf::of(&theme)) => {}
            _ => {
                timer.stop();
                return;
            }
        }
        timer.start(TimerMode::SingleShot, SKY_WAITS, move || {
            let Some((app, theme)) = app
                .upgrade()
                .and_then(|app| Some((app.clone(), app.drafted_theme()?)))
            else {
                return;
            };
            let of = SkyOf::of(&theme);
            if is_painted(&app, &of) {
                return;
            }
            let outbox = app.outbox();
            let started = std::thread::Builder::new()
                .name("sky".to_owned())
                .spawn(move || {
                    let pixels = sky::paint(&of);
                    let _ = outbox.send(Message::ThemeTools(News::Sky(of, pixels)));
                });
            if let Err(error) = started {
                log::warn!("The background stays as it was: {error}");
            }
        });
    }

    pub(super) fn sky_painted(self: &Rc<Self>, of: SkyOf, pixels: SharedPixelBuffer<Rgba8Pixel>) {
        // One the user has moved on from is dropped: another is on its way.
        let is_wanted = self
            .drafted_theme()
            .is_some_and(|theme| SkyOf::of(&theme) == of);
        if !is_wanted {
            return;
        }
        keep(&mut self.theme_tools.skies.borrow_mut(), of, pixels);
        self.paint();
    }
}

fn keep(skies: &mut Vec<(SkyOf, Image)>, of: SkyOf, pixels: SharedPixelBuffer<Rgba8Pixel>) {
    if skies.len() >= SKIES_KEPT {
        skies.remove(0);
    }
    skies.push((of, Image::from_rgba8_premultiplied(pixels)));
}

fn verdict(advice: &[Advice]) -> String {
    match advice.len() {
        0 => "Easy to read".to_owned(),
        1 => "One thing to check".to_owned(),
        count => format!("{count} things to check"),
    }
}
