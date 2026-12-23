// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One controllable thing, ready to draw.
//!
//! A tile is optimistic where it can afford to be: it shows the state a tap asked for until the
//! server confirms it, and snaps back and says why if the call fails. Slider changes go the other
//! way round and wait for the drag to stop, because a drag makes one change per frame.

mod actions;
mod glyph;
mod state_text;

use std::time::{Duration, Instant};

use fate_ha::{EntityState, ServiceCall, domains, humanise};

pub use actions::{ActionGroup, ActionInput, NumberRange, TileAction};
pub use glyph::Glyph;

use crate::control;

/// How long a slider must be still before its value is sent.
const SLIDER_DEBOUNCE: Duration = Duration::from_millis(140);

/// How long after sending a slider's value to ignore the server's.
///
/// Home Assistant echoes intermediate values back while a light ramps, and the thumb would jump
/// backwards under the finger.
const ECHO_SUPPRESSION: Duration = Duration::from_millis(1200);

/// How long a tap's guess stands without the server saying anything.
const OPTIMISM: Duration = Duration::from_secs(3);

/// The least change to a slider that counts as one, in percent.
const SLIDER_NOISE: f64 = 0.5;

/// What kind of control an entity needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileKind {
    /// Has an on and an off.
    Toggle,
    /// Firing it is the whole interaction.
    Momentary,
    /// Opens and closes over time.
    Positional,
    /// Nothing to press.
    Readout,
}

impl TileKind {
    /// The control for a domain.
    #[must_use]
    pub fn of(domain: &str) -> Self {
        match domain {
            // A tap runs an automation now. Enabling one is left to Home Assistant.
            domains::SCRIPT | domains::AUTOMATION => Self::Momentary,
            domains::COVER | domains::VALVE => Self::Positional,
            _ if domains::is_momentary(domain) => Self::Momentary,
            _ if !control::has_primary_action(domain) => Self::Readout,
            _ => Self::Toggle,
        }
    }
}

/// What a tile's slider moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SliderRole {
    /// A light's brightness.
    Brightness,
    /// A fan's speed.
    Speed,
    /// How far open a cover or valve is.
    Position,
    /// A media player's volume.
    Volume,
}

impl SliderRole {
    /// The slider for an entity, if it reports a level worth one.
    fn of(entity: &EntityState) -> Option<Self> {
        let (role, supported) = match entity.domain() {
            domains::LIGHT => (
                Self::Brightness,
                entity
                    .attr_strings("supported_color_modes")
                    .iter()
                    .any(|mode| domains::mode_has_brightness(mode)),
            ),
            domains::FAN => (Self::Speed, entity.supports(domains::fan::SET_SPEED)),
            domains::COVER => (
                Self::Position,
                entity.supports(domains::cover::SET_POSITION),
            ),
            domains::VALVE => (
                Self::Position,
                entity.supports(domains::valve::SET_POSITION),
            ),
            domains::MEDIA_PLAYER => (
                Self::Volume,
                entity.supports(domains::media_player::VOLUME_SET),
            ),
            _ => return None,
        };
        supported.then_some(role)
    }

    /// The level the server reports, 0-100.
    fn read(self, entity: &EntityState) -> f64 {
        let level = |name| entity.attr_f64(name).unwrap_or(0.0);
        match self {
            Self::Brightness => level("brightness") / 255.0 * 100.0,
            Self::Speed => level("percentage"),
            Self::Position => level("current_position"),
            Self::Volume => level("volume_level") * 100.0,
        }
    }

    fn set(self, entity: &EntityState, value: f64) -> ServiceCall {
        let id = entity.entity_id.as_str();
        match self {
            Self::Brightness => control::set_brightness_percent(id, value),
            Self::Speed => control::set_fan_percent(id, value),
            Self::Position if entity.domain() == domains::VALVE => {
                control::set_valve_position(id, value)
            }
            Self::Position => control::set_cover_position(id, value),
            Self::Volume => control::set_volume(id, value),
        }
    }
}

/// What to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct TileView {
    /// The entity.
    pub entity_id: String,
    /// Its domain.
    pub domain: String,
    /// The user's name for it, or the server's.
    pub name: String,
    /// The room it is in, or the kind of thing it is when it is in none.
    pub area: String,
    /// The state in words.
    pub state_text: String,
    /// Its icon.
    pub glyph: Glyph,
    /// Whether it is on, or has just been asked to be.
    pub is_on: bool,
    /// Whether it cannot be used.
    pub is_unavailable: bool,
    /// Whether a command is on its way.
    pub is_busy: bool,
    /// What kind of control it needs.
    pub kind: TileKind,
    /// The slider and its value, 0-100, when it has one.
    pub slider: Option<(SliderRole, f64)>,
    /// Whether a tap would unlock a door, and should be asked about first.
    pub needs_confirmation: bool,
    /// Why the last command failed.
    pub error: Option<String>,
}

impl TileView {
    /// Whether a tap would do anything.
    #[must_use]
    pub fn is_interactive(&self) -> bool {
        !self.is_unavailable && !self.is_busy && self.kind != TileKind::Readout
    }
}

/// A state shown before the server has confirmed it.
#[derive(Debug, Clone, Copy)]
struct Guess {
    is_on: bool,
    until: Instant,
}

/// Where the thumb is while it belongs to the finger rather than the server.
#[derive(Debug, Clone, Copy)]
struct Thumb {
    value: f64,
    phase: ThumbPhase,
}

#[derive(Debug, Clone, Copy)]
enum ThumbPhase {
    /// Moved, and to be sent once it has been still until then.
    Moving { send_at: Instant },
    /// Sent, and the server's echoes are ignored until then.
    Sent { until: Instant },
}

/// One entity's tile. Told the time rather than asking for it.
#[derive(Debug, Clone)]
pub struct Tile {
    entity: EntityState,
    label: Option<String>,
    area: Option<String>,
    guess: Option<Guess>,
    thumb: Option<Thumb>,
    is_busy: bool,
    error: Option<String>,
}

impl Tile {
    /// A tile for an entity, with the user's own name for it and the room it is in.
    #[must_use]
    pub fn new(entity: EntityState, label: Option<String>, area: Option<String>) -> Self {
        Self {
            entity,
            label: label.filter(|label| !label.is_empty()),
            area,
            guess: None,
            thumb: None,
            is_busy: false,
            error: None,
        }
    }

    /// The entity as the server last reported it.
    #[must_use]
    pub const fn entity(&self) -> &EntityState {
        &self.entity
    }

    /// Takes in a new state.
    ///
    /// It is the confirmation the guess was standing in for, so it wins whichever way it went.
    pub fn update(&mut self, entity: EntityState) {
        self.entity = entity;
        self.guess = None;
    }

    /// Changes the user's own name for it.
    pub fn set_label(&mut self, label: Option<String>) {
        self.label = label.filter(|label| !label.is_empty());
    }

    /// Changes the room it is in.
    pub fn set_area(&mut self, area: Option<String>) {
        self.area = area;
    }

    fn kind(&self) -> TileKind {
        TileKind::of(self.entity.domain())
    }

    fn guessed(&self, now: Instant) -> Option<bool> {
        let guess = self.guess.filter(|guess| now < guess.until)?;
        Some(guess.is_on)
    }

    fn is_on(&self, now: Instant) -> bool {
        self.guessed(now).unwrap_or_else(|| self.entity.is_on())
    }

    /// Which way a tap goes from here.
    fn is_switched_on(&self, now: Instant) -> bool {
        self.guessed(now)
            .unwrap_or_else(|| control::is_switched_on(&self.entity))
    }

    fn slider_value(&self, role: SliderRole, now: Instant) -> f64 {
        match self.thumb {
            Some(Thumb {
                phase: ThumbPhase::Sent { until },
                ..
            }) if now >= until => role.read(&self.entity),
            Some(thumb) => thumb.value,
            None => role.read(&self.entity),
        }
    }

    /// What to draw now.
    #[must_use]
    pub fn view(&self, now: Instant) -> TileView {
        let is_on = self.is_on(now);
        TileView {
            entity_id: self.entity.entity_id.clone(),
            domain: self.entity.domain().to_owned(),
            name: self
                .label
                .clone()
                .unwrap_or_else(|| self.entity.friendly_name()),
            area: self
                .area
                .clone()
                .unwrap_or_else(|| humanise(self.entity.domain())),
            state_text: state_text::state_text(&self.entity, is_on),
            glyph: Glyph::for_entity(&self.entity),
            is_on,
            is_unavailable: self.entity.is_unavailable(),
            is_busy: self.is_busy,
            kind: self.kind(),
            slider: SliderRole::of(&self.entity).map(|role| (role, self.slider_value(role, now))),
            needs_confirmation: self.entity.domain() == domains::LOCK && !is_on,
            error: self.error.clone(),
        }
    }

    /// What it can do beyond a tap and a drag. All disabled while it is away or busy.
    ///
    /// Call [`command_started`](Self::command_started) when sending one.
    #[must_use]
    pub fn secondary(&self) -> Vec<TileAction> {
        let usable = !self.is_busy && !self.entity.is_unavailable();
        let mut actions = actions::secondary(&self.entity);
        for action in &mut actions {
            action.enabled &= usable;
        }
        actions
    }

    /// Toggles or fires the entity. Report the result to
    /// [`command_finished`](Self::command_finished).
    pub fn tap(&mut self, now: Instant) -> Option<ServiceCall> {
        if self.is_busy {
            return None;
        }
        // From the state on show, not the last one heard. A second tap before the event for the
        // first would otherwise unlock the door again rather than lock it.
        let is_on = self.is_switched_on(now);
        let call = control::primary_action_from(&self.entity, is_on)?;
        self.command_started();
        if self.kind() != TileKind::Momentary {
            self.guess = Some(Guess {
                is_on: !is_on,
                until: now + OPTIMISM,
            });
        }
        Some(call)
    }

    /// What a tap would do now, on or off and never just the other way round. Nothing is sent and
    /// nothing changes: it is for asking about.
    #[must_use]
    pub fn tap_outright(&self, now: Instant) -> Option<ServiceCall> {
        if self.is_busy {
            return None;
        }
        control::primary_action_outright(&self.entity, self.is_switched_on(now))
    }

    /// A command other than a tap or a drag is on its way.
    pub fn command_started(&mut self) {
        self.is_busy = true;
        self.error = None;
    }

    /// The command came back, with why it failed if it did.
    pub fn command_finished(&mut self, result: Result<(), String>) {
        self.is_busy = false;
        if let Err(reason) = result {
            self.error = Some(reason);
            // The guess was wrong, so the truth goes back up at once.
            self.guess = None;
        }
    }

    /// Moves the slider. The value goes out from [`poll`](Self::poll) once the drag stops.
    ///
    /// Returns a call only when an earlier drag had stopped and nobody had polled for it yet. A
    /// device that is away keeps its slider, but moving it does nothing.
    pub fn drag_slider(&mut self, value: f64, now: Instant) -> Option<ServiceCall> {
        let role = SliderRole::of(&self.entity)?;
        let overdue = self.poll(now);
        if self.entity.is_unavailable() {
            return overdue;
        }
        let value = value.clamp(0.0, 100.0);
        // The comparison is false for a value that is not a number, which leaves it out too.
        if (value - self.slider_value(role, now)).abs() >= SLIDER_NOISE {
            self.thumb = Some(Thumb {
                value,
                phase: ThumbPhase::Moving {
                    send_at: now + SLIDER_DEBOUNCE,
                },
            });
        }
        overdue
    }

    /// Whether the slider has settled at this value, so that hearing it again is no news.
    #[must_use]
    pub fn has_settled_at(&self, value: f64) -> bool {
        self.thumb.is_some_and(|thumb| {
            matches!(thumb.phase, ThumbPhase::Sent { .. })
                && (thumb.value - value).abs() < SLIDER_NOISE
        })
    }

    /// Sends the slider's value if it has settled. Report the result to
    /// [`slider_finished`](Self::slider_finished).
    pub fn poll(&mut self, now: Instant) -> Option<ServiceCall> {
        let thumb = self.thumb.as_mut()?;
        let ThumbPhase::Moving { send_at } = thumb.phase else {
            return None;
        };
        if now < send_at {
            return None;
        }
        thumb.phase = ThumbPhase::Sent {
            until: now + ECHO_SUPPRESSION,
        };
        let value = thumb.value;
        SliderRole::of(&self.entity).map(|role| role.set(&self.entity, value))
    }

    /// The slider's command came back, with why it failed if it did.
    pub fn slider_finished(&mut self, result: Result<(), String>) {
        if let Err(reason) = result {
            self.error = Some(reason);
            // The thumb goes back to the truth, unless it is already being dragged again.
            self.thumb = self
                .thumb
                .filter(|thumb| matches!(thumb.phase, ThumbPhase::Moving { .. }));
        }
    }

    /// When the tile next changes by itself, and is worth polling and drawing again.
    #[must_use]
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        let guess = self.guess.map(|guess| guess.until);
        let thumb = self.thumb.map(|thumb| match thumb.phase {
            // Due however late it is: nothing is sent until somebody polls.
            ThumbPhase::Moving { send_at } => send_at.max(now),
            ThumbPhase::Sent { until } => until,
        });
        let sending = matches!(
            self.thumb,
            Some(Thumb {
                phase: ThumbPhase::Moving { .. },
                ..
            })
        );
        [
            guess.filter(|at| *at > now),
            thumb.filter(|at| sending || *at > now),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

#[cfg(test)]
mod tests;
