// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};

use super::*;
use crate::layout::ALL_LIGHTS_OFF;
use crate::shortcuts::DeviceAction;

/// A file holding what somebody would be sorry to lose, with the values under test in the middle,
/// so whatever they do to the reader, what comes after them has to survive it.
fn file(values: &str) -> String {
    format!(
        r#"{{
          "serverUrl": "http://homeassistant.local:8123",
          {values},
          "protectedToken": "stands-in-for-a-dpapi-blob",
          "themeId": "nord",
          "pinned": [
            {{ "entityId": "light.long_table", "label": "Long Table", "isDefaultAction": true }},
            {{ "entityId": "lock.cellar", "confirmBeforeRunning": true }}
          ]
        }}"#
    )
}

/// Reads a file and checks that everything around the values under test was kept.
fn read(values: &str) -> AppSettings {
    let read = parse(&file(values)).expect("the file was given up on");
    let settings = read.settings;
    assert_eq!(
        settings.server_url.as_deref(),
        Some("http://homeassistant.local:8123")
    );
    assert_eq!(
        settings.protected_token.as_deref(),
        Some("stands-in-for-a-dpapi-blob")
    );
    assert_eq!(settings.theme_id, "nord");
    assert_eq!(settings.pinned.len(), 2);
    assert_eq!(settings.pin_label("LIGHT.long_table"), Some("Long Table"));
    assert!(settings.pinned[0].is_default_action);
    assert!(settings.pinned[1].confirm_before_running);
    settings
}

#[test]
fn an_unknown_tray_action_falls_back_to_that_gestures_own_default() {
    let settings =
        read(r#""trayDoubleClickAction": "OpenMainWindw", "trayMiddleClickAction": "ToggleMute""#);
    assert_eq!(
        settings.tray_double_click_action,
        TrayAction::OpenMainWindow
    );
    assert_eq!(
        settings.tray_middle_click_action,
        TrayAction::RunDefaultAction
    );
}

#[test]
fn a_tile_size_is_small_until_somebody_picks_another() {
    assert_eq!(AppSettings::default().tile_size, TileSize::Small);
    assert_eq!(read(r#""tileSize": "Large""#).tile_size, TileSize::Large);
    assert_eq!(read(r#""tileSize": "Huge""#).tile_size, TileSize::Small);
}

#[test]
fn an_unknown_grouping_falls_back_to_area() {
    assert_eq!(read(r#""grouping": "Room""#).grouping, EntityGrouping::Area);
}

#[test]
fn a_widget_of_an_unknown_kind_is_dropped_and_the_rest_of_its_layout_kept() {
    let settings = read(
        r#""homeWidgets": [
              { "kind": "Activity", "x": 0, "y": 0, "w": 6, "h": 1 },
              { "kind": "Clock", "x": 0, "y": 1, "w": 2, "h": 1 },
              { "kind": "Tile", "entityId": "light.library", "x": 2, "y": 1, "w": 4, "h": 1 }
            ],
            "flyoutWidgets": [
              { "kind": "Camera", "entityId": "camera.cellar", "x": 0, "y": 0, "w": 2, "h": 2 },
              { "kind": "QuickAction", "action": "allLightsOff", "x": 0, "y": 2, "w": 2, "h": 1 }
            ]"#,
    );

    let home = settings.home_widgets.unwrap();
    assert_eq!(home.len(), 2);
    assert_eq!(home[0].kind, WidgetKind::Activity);
    assert_eq!(home[1].entity_id.as_deref(), Some("light.library"));
    assert_eq!((home[1].x, home[1].y, home[1].w, home[1].h), (2, 1, 4, 1));

    let flyout = settings.flyout_widgets.unwrap();
    assert_eq!(flyout.len(), 1);
    assert_eq!(flyout[0].action.as_deref(), Some(ALL_LIGHTS_OFF));
    assert_eq!((flyout[0].x, flyout[0].y), (0, 2));
}

#[test]
fn a_null_where_a_widget_should_be_is_dropped_too() {
    let home = read(r#""homeWidgets": [ null, { "kind": "Activity", "w": 6 } ]"#).home_widgets;
    assert_eq!(home.unwrap()[0].kind, WidgetKind::Activity);
}

#[test]
fn nulls_where_a_pin_fonts_or_shortcuts_should_be_are_repaired() {
    let read = parse(
        r#"{
          "serverUrl": "http://homeassistant.local:8123",
          "pinned": [ null, { "entityId": "light.library" }, null ],
          "fontOverrides": null, "shortcuts": null, "deviceShortcuts": null, "homeWidgets": null
        }"#,
    )
    .unwrap();
    assert!(!read.misread);
    assert_eq!(read.settings.pinned.len(), 1);
    assert!(!read.settings.font_overrides.any());
    assert!(read.settings.shortcuts.is_empty());
    assert_eq!(read.settings.home_widgets, None);
}

#[test]
fn a_value_of_the_wrong_shape_is_repaired_without_losing_what_follows_it() {
    for value in [
        "null",
        "true",
        r#""""#,
        "3.5",
        "99",
        "-1",
        r#"{ "name": "OpenMainWindow", "nested": [1, { "deeper": true }] }"#,
        r#"["Floor", "Area"]"#,
    ] {
        let settings = read(&format!(
            r#""trayDoubleClickAction": {value},
               "grouping": {value},
               "homeWidgets": [
                 {{ "kind": {value}, "entityId": "light.library", "x": 0, "y": 0, "w": 3 }},
                 {{ "kind": "Rooms", "x": 0, "y": 1, "w": 6, "h": 2 }}
               ]"#
        ));
        assert_eq!(
            settings.tray_double_click_action,
            TrayAction::OpenMainWindow
        );
        assert_eq!(settings.grouping, EntityGrouping::Area);
        let home = settings.home_widgets.unwrap();
        assert_eq!(home.len(), 1, "{value}");
        assert_eq!(home[0].kind, WidgetKind::Rooms);
    }
}

#[test]
fn a_known_value_still_reads_whatever_its_case_or_as_a_number() {
    let settings = read(
        r#""trayDoubleClickAction": "toggleflyout", "trayMiddleClickAction": 0,
           "grouping": "FLOOR",
           "homeWidgets": [ { "kind": "sparkline", "entityId": "sensor.library_temperature" } ]"#,
    );
    assert_eq!(settings.tray_double_click_action, TrayAction::ToggleFlyout);
    assert_eq!(settings.tray_middle_click_action, TrayAction::None);
    assert_eq!(settings.grouping, EntityGrouping::Floor);
    let home = settings.home_widgets.unwrap();
    assert_eq!(home[0].kind, WidgetKind::Sparkline);
    assert_eq!((home[0].w, home[0].h, home[0].hours), (2, 1, 24));
}

#[test]
fn a_field_that_cannot_be_read_costs_only_itself() {
    let read = parse(
        r#"{ "closeToTray": "yes", "version": "one", "themeId": 7, "shortcuts": { "OpenPanel": 5 },
             "serverUrl": "http://homeassistant.local:8123" }"#,
    )
    .unwrap();
    assert!(read.misread);
    assert!(read.settings.close_to_tray);
    assert_eq!(read.settings.theme_id, "fate");
    assert_eq!(read.settings.shortcuts["OpenPanel"], None);
    assert!(read.settings.server_url.is_some());
}

#[test]
fn names_are_read_whatever_their_case() {
    let settings =
        AppSettings::from_json(r#"{ "ServerUrl": " http://a ", "THEMEID": "nord" }"#).unwrap();
    assert_eq!(settings.server_url.as_deref(), Some("http://a"));
    assert_eq!(settings.theme_id, "nord");
    assert!(settings.other.is_empty());
}

#[test]
fn only_the_first_default_pin_stays_the_default_and_duplicates_go() {
    let settings = AppSettings::from_json(
        r#"{ "pinned": [
              { "entityId": "light.a", "label": "First" }, { "entityId": "LIGHT.A" },
              { "entityId": " " },
              { "entityId": "light.b", "isDefaultAction": true },
              { "entityId": "light.c", "isDefaultAction": true } ] }"#,
    )
    .unwrap();
    assert_eq!(settings.pinned.len(), 3);
    assert_eq!(settings.pinned[0].label.as_deref(), Some("First"));
    assert_eq!(settings.default_pin().unwrap().entity_id, "light.b");
    assert!(!settings.pinned[2].is_default_action);
}

#[test]
fn an_action_this_version_does_not_know_does_not_cost_the_rest_of_the_settings() {
    let settings = read(
        r#""deviceShortcuts": [
            { "id": "a", "label": "Library", "gesture": "Ctrl+Alt+S", "action": "Dim",
              "entityIds": ["light.library"] },
            { "id": "b", "gesture": "Ctrl+Alt+P", "action": "playPause",
              "entityIds": ["media_player.great_hall"] }
          ]"#,
    );
    let [unknown, known] = settings.device_shortcuts.as_slice() else {
        panic!("a shortcut was lost");
    };
    assert_eq!(unknown.label.as_deref(), Some("Library"));
    assert_eq!(unknown.entity_ids, ["light.library"]);
    // A key that quietly did something other than what was chosen would be worse than none.
    assert_eq!(unknown.gesture, None);
    assert_eq!(known.action, DeviceAction::PlayPause);
    assert_eq!(known.gesture.as_deref(), Some("Ctrl+Alt+P"));
}

#[test]
fn a_shortcut_action_of_the_wrong_shape_is_read_past() {
    for action in [
        "null",
        "3.5",
        "true",
        r#"{ "nested": [1, 2] }"#,
        r#"["Toggle"]"#,
    ] {
        let settings = AppSettings::from_json(&format!(
            r#"{{ "deviceShortcuts": [ {{ "action": {action}, "gesture": "Alt+1", "entityIds": ["light.a"] }} ] }}"#
        ))
        .unwrap();
        assert_eq!(settings.device_shortcuts[0].gesture, None);
        assert_eq!(settings.device_shortcuts[0].entity_ids, ["light.a"]);
    }
}

#[test]
fn the_file_keeps_the_names_and_spellings_other_versions_read() {
    let settings = AppSettings {
        shortcuts: [("OpenPanel".to_owned(), None)].into(),
        device_shortcuts: vec![DeviceShortcut {
            id: "a".to_owned(),
            label: Some("Great Hall".to_owned()),
            gesture: Some("Ctrl+Alt+Up".to_owned()),
            action: DeviceAction::BrightnessUp,
            entity_ids: vec!["light.great_hall".to_owned()],
            value: Some(20.0),
        }],
        flyout_widgets: Some(vec![WidgetSpec::all_lights_off()]),
        ..AppSettings::default()
    };
    let saved: Value = serde_json::from_str(&settings.to_json().unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({
            "version": 1, "allowInvalidCertificate": false, "themeId": "fate",
            "disableAnimations": false, "startWithWindows": false,
            "trayDoubleClickAction": "OpenMainWindow", "trayMiddleClickAction": "RunDefaultAction",
            "closeToTray": true, "pinFlyoutOpen": false, "pinned": [], "grouping": "Area", "tileSize": "Small",
            "showUnavailable": true, "showAuxiliaryEntities": false,
            "hasCompletedOnboarding": false, "verboseLogging": false, "checkForUpdates": true,
            "shortcuts": { "OpenPanel": null },
            "deviceShortcuts": [{
                "id": "a", "label": "Great Hall", "gesture": "Ctrl+Alt+Up",
                "action": "BrightnessUp", "entityIds": ["light.great_hall"], "value": 20,
            }],
            "fontOverrides": {}, "showHomeSummary": false,
            "flyoutWidgets": [{
                "kind": "QuickAction", "action": "allLightsOff",
                "x": 0, "y": 0, "w": 2, "h": 1, "hours": 24,
            }],
        })
    );
    assert_eq!(
        AppSettings::from_json(&settings.to_json().unwrap()).unwrap(),
        settings
    );
}

#[test]
fn fields_from_another_version_survive_a_save() {
    let settings = read(r#""fromTheFuture": { "deep": [1, 2] }"#);
    let saved: Value = serde_json::from_str(&settings.to_json().unwrap()).unwrap();
    assert_eq!(saved["fromTheFuture"], json!({ "deep": [1, 2] }));
}

#[test]
fn a_connection_needs_an_address_and_a_token() {
    let mut settings = AppSettings {
        server_url: Some("http://homeassistant.local:8123".to_owned()),
        ..AppSettings::default()
    };
    assert!(!settings.is_configured());
    settings.protected_token = Some("  ".to_owned());
    assert!(!settings.is_configured());
    settings.protected_token = Some("blob".to_owned());
    assert!(settings.is_configured());
}

#[test]
fn a_token_is_only_for_the_server_it_was_saved_with() {
    let mut settings = AppSettings {
        protected_token: Some("blob".to_owned()),
        ..AppSettings::default()
    };
    // Whose it is cannot be told, so nobody gets it.
    assert_eq!(settings.token_for("http://homeassistant.local:8123"), None);
    settings.server_url = Some("http://homeassistant.local:8123".to_owned());
    assert_eq!(
        settings.token_for("homeassistant.local:8123/"),
        Some("blob")
    );
    assert_eq!(settings.token_for("http://192.0.2.10:8123"), None);
    settings.protected_token = None;
    assert_eq!(settings.token_for("http://homeassistant.local:8123"), None);
}

#[test]
fn pinning_twice_pins_once() {
    let mut settings = AppSettings::default();
    settings.set_pinned("light.library", true);
    settings.set_pinned("LIGHT.library", true);
    assert_eq!(settings.pinned.len(), 1);
    settings.set_pinned("Light.Library", false);
    assert!(settings.pinned.is_empty());
}
