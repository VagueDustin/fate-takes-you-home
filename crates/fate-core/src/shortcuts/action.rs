// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One action on a set of entities, as the service calls that carry it out.
//!
//! A group behaves as one device. Toggling each member would leave a half-on group half on
//! forever, with the halves swapping on every press; deciding once for all of them converges.

use std::collections::HashSet;

use fate_ha::{EntityState, ServiceCall, domains};

use crate::control::{self, Service};
use crate::named::named_enum;
use crate::numbers::json_number;

named_enum! {
    /// What a device shortcut does.
    #[derive(Default)]
    pub enum DeviceAction {
        /// If any device is on, turn them all off; otherwise turn them all on.
        #[default]
        Toggle,
        /// Turn on.
        TurnOn,
        /// Turn off, or lock.
        TurnOff,
        /// Raise brightness by a step.
        BrightnessUp,
        /// Lower brightness by a step.
        BrightnessDown,
        /// Set brightness to a level. 0 turns the lights off.
        SetBrightness,
        /// Play, or pause.
        PlayPause,
        /// Pause.
        Pause,
        /// Skip forward.
        NextTrack,
        /// Skip back.
        PreviousTrack,
        /// Raise the volume by the player's own step.
        VolumeUp,
        /// Lower the volume by the player's own step.
        VolumeDown,
        /// If any player is audible, mute them all; otherwise unmute them all.
        ToggleMute,
    }
}

/// The features behind "on" and "off", for the domains whose services require one.
///
/// These mirror what Home Assistant itself checks. It refuses the service for an entity that
/// lacks the feature, and with it every other entity in the call.
fn switching_features(domain: &str) -> Option<(i64, i64)> {
    use domains::{cover, media_player, vacuum};
    match domain {
        domains::CLIMATE => Some((256, 128)),
        domains::FAN => Some((32, 16)),
        domains::MEDIA_PLAYER => Some((media_player::TURN_ON, media_player::TURN_OFF)),
        domains::COVER => Some((cover::OPEN, cover::CLOSE)),
        domains::VALVE | domains::SIREN => Some((1, 2)),
        domains::VACUUM => Some((vacuum::START, vacuum::RETURN_HOME)),
        _ => None,
    }
}

impl DeviceAction {
    /// How it reads in the editor's list.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Toggle => "Toggle",
            Self::TurnOn => "Turn on",
            Self::TurnOff => "Turn off",
            Self::BrightnessUp => "Brightness up",
            Self::BrightnessDown => "Brightness down",
            Self::SetBrightness => "Set brightness",
            Self::PlayPause => "Play or pause",
            Self::Pause => "Pause",
            Self::NextTrack => "Next track",
            Self::PreviousTrack => "Previous track",
            Self::VolumeUp => "Volume up",
            Self::VolumeDown => "Volume down",
            Self::ToggleMute => "Mute or unmute",
        }
    }

    /// Whether it does anything at all to entities of this domain.
    ///
    /// Locks only ever go one way. A system-wide key is easy to press by accident, from any
    /// application, by anybody at the keyboard; one that can unlock a door is a hazard nobody
    /// would choose.
    #[must_use]
    pub fn applies_to(self, domain: &str) -> bool {
        let switchable = matches!(
            domain,
            domains::LIGHT
                | domains::SWITCH
                | domains::INPUT_BOOLEAN
                | domains::FAN
                | domains::SIREN
                | domains::HUMIDIFIER
                | domains::AUTOMATION
                | domains::SCRIPT
                | domains::COVER
                | domains::VALVE
                | domains::VACUUM
                | domains::MEDIA_PLAYER
                | domains::CLIMATE
        );
        let lock = domain == domains::LOCK;
        match self {
            Self::Toggle => switchable || domains::is_momentary(domain) || lock,
            Self::TurnOn => switchable || domains::is_momentary(domain),
            Self::TurnOff => switchable || lock,
            Self::BrightnessUp | Self::BrightnessDown | Self::SetBrightness => {
                domain == domains::LIGHT
            }
            Self::PlayPause
            | Self::Pause
            | Self::NextTrack
            | Self::PreviousTrack
            | Self::VolumeUp
            | Self::VolumeDown
            | Self::ToggleMute => domain == domains::MEDIA_PLAYER,
        }
    }

    /// Whether it would act on this entity: its domain takes the action, and it reports the
    /// features the action needs. Whether it can be reached is a separate question.
    #[must_use]
    pub fn can_take(self, target: &EntityState) -> bool {
        use domains::media_player as media;
        let domain = target.domain();
        if !self.applies_to(domain) {
            return false;
        }
        let any = |flags: [i64; 2]| flags.into_iter().any(|flag| target.supports(flag));
        match self {
            Self::BrightnessUp | Self::BrightnessDown | Self::SetBrightness => can_dim(target),
            Self::Toggle | Self::TurnOn | Self::TurnOff => {
                switching_features(domain).is_none_or(|(on, off)| {
                    (self == Self::TurnOff || target.supports(on))
                        && (self == Self::TurnOn || target.supports(off))
                })
            }
            Self::PlayPause => any([media::PAUSE, media::PLAY]),
            Self::Pause => target.supports(media::PAUSE),
            Self::NextTrack => target.supports(media::NEXT_TRACK),
            Self::PreviousTrack => target.supports(media::PREVIOUS_TRACK),
            Self::VolumeUp | Self::VolumeDown => any([media::VOLUME_STEP, media::VOLUME_SET]),
            Self::ToggleMute => target.supports(media::VOLUME_MUTE),
        }
    }

    /// Whether a press would leave this device out: by what it reports once Home Assistant has
    /// said, and until then by what its kind of device can do.
    #[must_use]
    pub fn skips(self, entity_id: &str, state: Option<&EntityState>) -> bool {
        !state.map_or_else(
            || self.applies_to(control::domain_of(entity_id)),
            |state| self.can_take(state),
        )
    }

    /// Whether it takes a percentage.
    #[must_use]
    pub const fn takes_value(self) -> bool {
        matches!(
            self,
            Self::BrightnessUp | Self::BrightnessDown | Self::SetBrightness
        )
    }

    /// Whether it moves something a step at a time, so that a held key should repeat it.
    #[must_use]
    pub const fn is_step(self) -> bool {
        matches!(
            self,
            Self::BrightnessUp | Self::BrightnessDown | Self::VolumeUp | Self::VolumeDown
        )
    }

    /// The percentage used when a shortcut does not give one.
    #[must_use]
    pub const fn default_value(self) -> f64 {
        if matches!(self, Self::SetBrightness) {
            50.0
        } else {
            10.0
        }
    }

    /// A percentage held to its useful range: a step of 0 would do nothing, but a level of 0 is a
    /// legitimate way to say "off".
    #[must_use]
    pub fn clamp_value(self, value: f64) -> f64 {
        let least = if self == Self::SetBrightness {
            0.0
        } else {
            1.0
        };
        value.clamp(least, 100.0).round()
    }
}

/// Whether any action applies to the domain, so that it is worth offering as a device.
#[must_use]
pub fn is_targetable(domain: &str) -> bool {
    DeviceAction::ALL
        .iter()
        .any(|action| action.applies_to(domain))
}

/// The calls that perform `action` on `targets`. Empty when none of them can take it.
#[must_use]
pub fn plan<'a>(
    action: DeviceAction,
    targets: impl IntoIterator<Item = &'a EntityState>,
    value: Option<f64>,
) -> Vec<ServiceCall> {
    let mut seen = HashSet::new();
    let usable: Vec<&EntityState> = targets
        .into_iter()
        .filter(|target| {
            !target.is_unavailable()
                && action.can_take(target)
                && seen.insert(target.entity_id.to_ascii_lowercase())
        })
        .collect();
    if usable.is_empty() {
        return Vec::new();
    }

    let percent = action.clamp_value(value.unwrap_or_else(|| action.default_value()));
    let all = |domain: &str, service: &str| {
        ServiceCall::new(domain, service)
            .on_all(usable.iter().map(|target| target.entity_id.as_str()))
    };
    let light = |service| all(domains::LIGHT, service);
    let media = |service| all(domains::MEDIA_PLAYER, service);

    let call = match action {
        DeviceAction::Toggle => {
            return if usable.iter().any(|target| is_active(target)) {
                switch_all(&usable, control::turn_off_service)
            } else {
                turn_on_all(&usable)
            };
        }
        DeviceAction::TurnOn => return turn_on_all(&usable),
        DeviceAction::TurnOff => return switch_all(&usable, control::turn_off_service),

        // A step rather than a level: Home Assistant does the arithmetic against the light's real
        // brightness, where a level worked out from the last state heard would race it on every
        // quick second press.
        DeviceAction::BrightnessUp => {
            light("turn_on").with("brightness_step_pct", json_number(percent))
        }
        DeviceAction::BrightnessDown => {
            light("turn_on").with("brightness_step_pct", json_number(-percent))
        }
        DeviceAction::SetBrightness if percent <= 0.0 => light("turn_off"),
        DeviceAction::SetBrightness => {
            light("turn_on").with("brightness_pct", json_number(percent))
        }

        DeviceAction::PlayPause => media("media_play_pause"),
        DeviceAction::Pause => media("media_pause"),
        DeviceAction::NextTrack => media("media_next_track"),
        DeviceAction::PreviousTrack => media("media_previous_track"),
        DeviceAction::VolumeUp => media("volume_up"),
        DeviceAction::VolumeDown => media("volume_down"),
        DeviceAction::ToggleMute => {
            media("volume_mute").with("is_volume_muted", should_mute(&usable))
        }
    };
    vec![call]
}

/// Decided by the players that say whether they are muted. One that is switched off says nothing,
/// and counting that silence as audible would leave its group mutable but never unmutable.
fn should_mute(players: &[&EntityState]) -> bool {
    let mut said = players
        .iter()
        .filter_map(|player| player.attr_bool("is_volume_muted"))
        .peekable();
    said.peek().is_none() || said.any(|muted| !muted)
}

/// Whether a light can dim. One that reports no colour modes at all gets the benefit of the
/// doubt.
fn can_dim(light: &EntityState) -> bool {
    let modes = light.attr_strings("supported_color_modes");
    modes.is_empty() || modes.iter().any(|mode| domains::mode_has_brightness(mode))
}

/// "On" for the purpose of a group toggle.
///
/// A scene or button has no state worth asking about. A paused player is still switched on, which
/// reading "playing" as on would get backwards.
fn is_active(target: &EntityState) -> bool {
    match target.domain() {
        domain if domains::is_momentary(domain) => false,
        domains::MEDIA_PLAYER => !matches!(target.state.as_str(), "off" | "standby" | "unknown"),
        _ => target.is_on(),
    }
}

/// Turns everything on but the locks, which stay as they are.
fn turn_on_all(targets: &[&EntityState]) -> Vec<ServiceCall> {
    switch_all(targets, |domain| {
        (domain != domains::LOCK).then(|| control::turn_on_service(domain))
    })
}

/// One call for each distinct service, in the order they first come up, so that a group of
/// twelve lights is one round trip rather than twelve.
fn switch_all(
    targets: &[&EntityState],
    service_for: impl Fn(&str) -> Option<Service>,
) -> Vec<ServiceCall> {
    let mut calls: Vec<ServiceCall> = Vec::new();
    for target in targets {
        let Some(service) = service_for(target.domain()) else {
            continue;
        };
        let id = &target.entity_id;
        match calls
            .iter_mut()
            .find(|call| call.domain == service.domain && call.service == service.name)
        {
            Some(call) => call.entity_ids.push(id.clone()),
            None => calls.push(service.call().on(id)),
        }
    }
    calls
}

#[cfg(test)]
mod tests;
