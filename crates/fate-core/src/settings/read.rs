// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reading the settings file one field at a time.
//!
//! A derived reader fails the whole file over one wrong value, and a failed file means starting
//! over from defaults: the server, the token, every pin and both layouts. Here a wrong value
//! costs only itself.

use std::cell::Cell;
use std::collections::BTreeMap;

use serde::de::Error as _;
use serde_json::{Map, Value};

use super::{AppSettings, FontOverrides, PinnedEntity, relaxed_json};
use crate::layout::WidgetSpec;
use crate::named::Named;
use crate::shortcuts::DeviceShortcut;

/// Settings as read, and whether any of the file had to be given up on.
pub(crate) struct Read {
    pub(crate) settings: AppSettings,
    /// Something had the wrong shape, so the next save loses what it said.
    pub(crate) misread: bool,
}

/// What an enum field held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice<T> {
    /// The field is not there.
    Missing,
    /// A value this version has.
    Known(T),
    /// A typo, a newer version's value, or not a name at all.
    Unrecognised,
}

impl<T> Choice<T> {
    fn or(self, default: T) -> T {
        match self {
            Self::Known(value) => value,
            Self::Missing | Self::Unrecognised => default,
        }
    }
}

/// The fields of one JSON object, each taken once.
pub(crate) struct Fields<'a> {
    map: Map<String, Value>,
    misread: &'a Cell<bool>,
}

impl<'a> Fields<'a> {
    /// `None` when the value is not an object.
    pub(crate) fn of(value: Value, misread: &'a Cell<bool>) -> Option<Self> {
        match value {
            Value::Object(map) => Some(Self { map, misread }),
            Value::Null => None,
            _ => {
                misread.set(true);
                None
            }
        }
    }

    /// Takes a field, whatever the case of its name.
    fn raw(&mut self, name: &str) -> Option<Value> {
        self.map.remove(name).or_else(|| {
            let spelled = self
                .map
                .keys()
                .find(|key| key.eq_ignore_ascii_case(name))?
                .clone();
            self.map.remove(&spelled)
        })
    }

    /// Takes a field that `read` can make sense of. A null is the same as a missing field.
    fn read<T>(&mut self, name: &str, read: impl FnOnce(Value) -> Option<T>) -> Option<T> {
        let value = self.raw(name).filter(|value| !value.is_null())?;
        let read = read(value);
        if read.is_none() {
            self.misread.set(true);
        }
        read
    }

    pub(crate) fn text(&mut self, name: &str) -> Option<String> {
        self.read(name, |value| match value {
            Value::String(text) => Some(text),
            _ => None,
        })
    }

    pub(crate) fn number(&mut self, name: &str) -> Option<f64> {
        self.read(name, |value| value.as_f64())
    }

    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    pub(crate) fn whole(&mut self, name: &str, default: i32) -> i32 {
        self.number(name).map_or(default, |number| number as i32)
    }

    pub(crate) fn flag(&mut self, name: &str, default: bool) -> bool {
        self.read(name, |value| value.as_bool()).unwrap_or(default)
    }

    pub(crate) fn choice<T: Named>(&mut self, name: &str) -> Choice<T> {
        match self.raw(name) {
            None => Choice::Missing,
            Some(value) => T::read(&value).map_or(Choice::Unrecognised, Choice::Known),
        }
    }

    pub(crate) fn texts(&mut self, name: &str) -> Vec<String> {
        self.list(name, |value, misread| match value {
            Value::String(text) => Some(text),
            other => {
                misread.set(misread.get() || !other.is_null());
                None
            }
        })
        .unwrap_or_default()
    }

    /// Takes a list, leaving out the items `item` cannot read.
    fn list<T>(
        &mut self,
        name: &str,
        item: impl Fn(Value, &'a Cell<bool>) -> Option<T>,
    ) -> Option<Vec<T>> {
        let misread = self.misread;
        self.read(name, |value| match value {
            Value::Array(items) => Some(
                items
                    .into_iter()
                    .filter_map(|value| item(value, misread))
                    .collect(),
            ),
            _ => None,
        })
    }

    fn objects<T>(
        &mut self,
        name: &str,
        item: impl Fn(&mut Fields<'a>) -> Option<T>,
    ) -> Option<Vec<T>> {
        self.list(name, |value, misread| {
            Fields::of(value, misread).and_then(|mut fields| item(&mut fields))
        })
    }
}

/// Reads the whole file.
pub(crate) fn parse(text: &str) -> Result<Read, serde_json::Error> {
    let value: Value = serde_json::from_str(text)
        .or_else(|_| serde_json::from_str(&relaxed_json::to_strict(text)))?;
    let misread = Cell::new(false);

    let map = match value {
        Value::Object(map) => map,
        // What an older version wrote for "no settings".
        Value::Null => Map::new(),
        _ => return Err(serde_json::Error::custom("the settings are not an object")),
    };

    let mut settings = read_settings(Fields {
        map,
        misread: &misread,
    });
    settings.normalise();
    Ok(Read {
        settings,
        misread: misread.get(),
    })
}

fn read_settings(mut fields: Fields<'_>) -> AppSettings {
    let defaults = AppSettings::default();
    AppSettings {
        version: fields.whole("version", defaults.version),
        server_url: fields.text("serverUrl"),
        protected_token: fields.text("protectedToken"),
        allow_invalid_certificate: fields.flag("allowInvalidCertificate", false),
        theme_id: fields.text("themeId").unwrap_or_default(),
        disable_animations: fields.flag("disableAnimations", false),
        motion: fields.text("motion"),
        start_with_windows: fields.flag("startWithWindows", false),
        // The two gestures have different defaults, so an unknown name cannot become one value.
        tray_double_click_action: fields
            .choice("trayDoubleClickAction")
            .or(defaults.tray_double_click_action),
        tray_middle_click_action: fields
            .choice("trayMiddleClickAction")
            .or(defaults.tray_middle_click_action),
        close_to_tray: fields.flag("closeToTray", defaults.close_to_tray),
        pin_flyout_open: fields.flag("pinFlyoutOpen", false),
        pinned: fields.objects("pinned", read_pin).unwrap_or_default(),
        ask_first: fields.texts("askFirst"),
        grouping: fields.choice("grouping").or(defaults.grouping),
        tile_size: fields.choice("tileSize").or(defaults.tile_size),
        show_unavailable: fields.flag("showUnavailable", defaults.show_unavailable),
        show_auxiliary_entities: fields.flag("showAuxiliaryEntities", false),
        has_completed_onboarding: fields.flag("hasCompletedOnboarding", false),
        last_run_version: fields.text("lastRunVersion"),
        verbose_logging: fields.flag("verboseLogging", false),
        check_for_updates: fields.flag("checkForUpdates", defaults.check_for_updates),
        shortcuts: read_shortcuts(&mut fields),
        device_shortcuts: fields
            .objects("deviceShortcuts", |fields| {
                Some(DeviceShortcut::from_fields(fields))
            })
            .unwrap_or_default(),
        font_overrides: read_fonts(&mut fields),
        home_widgets: fields.objects("homeWidgets", WidgetSpec::from_fields),
        show_home_summary: fields.flag("showHomeSummary", false),
        flyout_widgets: fields.objects("flyoutWidgets", WidgetSpec::from_fields),
        other: fields.map,
    }
}

// Always `Some`: a pin without an entity is dropped by the repair, with the duplicates.
#[expect(clippy::unnecessary_wraps, reason = "the shape `objects` takes")]
fn read_pin(fields: &mut Fields<'_>) -> Option<PinnedEntity> {
    Some(PinnedEntity {
        entity_id: fields.text("entityId").unwrap_or_default(),
        label: fields.text("label"),
        is_default_action: fields.flag("isDefaultAction", false),
        confirm_before_running: fields.flag("confirmBeforeRunning", false),
    })
}

fn read_fonts(fields: &mut Fields<'_>) -> FontOverrides {
    let misread = fields.misread;
    fields
        .raw("fontOverrides")
        .and_then(|value| Fields::of(value, misread))
        .map(|mut fonts| FontOverrides {
            display: fonts.text("display"),
            body: fonts.text("body"),
            mono: fonts.text("mono"),
        })
        .unwrap_or_default()
}

fn read_shortcuts(fields: &mut Fields<'_>) -> BTreeMap<String, Option<String>> {
    let misread = fields.misread;
    let Some(shortcuts) = fields
        .raw("shortcuts")
        .and_then(|value| Fields::of(value, misread))
    else {
        return BTreeMap::new();
    };
    shortcuts
        .map
        .into_iter()
        .map(|(action, keys)| match keys {
            Value::String(keys) => (action, Some(keys)),
            other => {
                misread.set(misread.get() || !other.is_null());
                (action, None)
            }
        })
        .collect()
}
