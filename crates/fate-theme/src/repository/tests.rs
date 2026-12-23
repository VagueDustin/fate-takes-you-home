// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use tempfile::TempDir;

use super::*;
use crate::Colour;
use crate::colours::{ColourRole, ColoursDocument};

const BRASS: &str = r##"{ "id": "brass", "name": "Brass", "basedOn": "fate",
    "colors": { "accentDefault": "#B08D57" } }"##;

/// A repository over a folder holding the given files.
fn repository(themes: &[(&str, &str)]) -> (TempDir, ThemeRepository) {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in themes {
        fs::write(folder.path().join(name), text).unwrap();
    }
    let repository = ThemeRepository::new(folder.path());
    (folder, repository)
}

fn document(id: &str) -> ThemeDocument {
    ThemeDocument {
        id: Some(id.to_owned()),
        ..ThemeDocument::default()
    }
}

fn files_in(folder: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder.path())
        .unwrap()
        .map(|item| item.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn all_shipped_themes_are_there_with_no_files_on_disk() {
    let repository = ThemeRepository::new("a/folder/that/is/not/there");
    assert_eq!(repository.list().len(), 13);
    assert!(repository.unreadable().is_empty());
    assert!(repository.list().iter().all(|entry| !entry.is_editable()));
    assert!(repository.resolve("nord").built_in);
}

#[test]
fn shipped_themes_are_listed_first_and_each_group_is_alphabetical() {
    let (_folder, repository) = repository(&[
        ("z.json", r#"{ "id": "z", "name": "aardvark" }"#),
        ("a.json", r#"{ "id": "a", "name": "Zebra" }"#),
        ("m.json", r#"{ "id": "m", "name": "Badger" }"#),
    ]);
    let names: Vec<&str> = repository.list().iter().map(|e| e.display_name()).collect();
    assert_eq!(names[..3], ["Crimson", "Cyberpunk", "Daybreak"]);
    assert_eq!(names[13..], ["aardvark", "Badger", "Zebra"]);
}

#[test]
fn shipped_themes_are_visibly_distinct() {
    let repository = ThemeRepository::new("nowhere");
    let accent = |id: &str| repository.resolve(id).colours.accent_default;
    assert_ne!(accent("fate"), accent("midnight"));
    assert_ne!(accent("fate"), accent("mono"));
    assert_ne!(accent("midnight"), accent("mono"));
    let daybreak = repository.resolve("daybreak").colours.surface_base;
    assert!(daybreak.relative_luminance() > 0.5);
}

#[test]
fn a_user_theme_inherits_from_a_shipped_one() {
    let (folder, repository) = repository(&[("brass.json", BRASS)]);
    let theme = repository.resolve("BRASS");
    assert_eq!(theme.colours.accent_default, Colour::rgb(0xB0, 0x8D, 0x57));
    assert_eq!(theme.inheritance_chain, ["fate"]);
    assert_eq!(theme.source_path, Some(folder.path().join("brass.json")));
    assert!(!theme.built_in);
}

#[test]
fn an_unknown_theme_resolves_to_fate() {
    let (_folder, repository) = repository(&[]);
    assert_eq!(repository.resolve("long-gone").id, FATE_THEME_ID);
}

#[test]
fn a_theme_with_errors_is_listed_and_an_unreadable_file_is_reported() {
    let (_folder, repository) = repository(&[
        (
            "wrong.json",
            r#"{ "id": "wrong", "colors": { "textPrimary": "ink" } }"#,
        ),
        ("broken.json", "{ \"id\": "),
        ("theme.schema.json", "{}"),
        ("notes.txt", "not a theme"),
    ]);
    let wrong = repository.find("wrong").unwrap();
    assert_eq!(wrong.validation.errors().count(), 1);
    assert_eq!(repository.list().len(), 14);

    let [broken] = repository.unreadable() else {
        panic!("{:?}", repository.unreadable());
    };
    assert!(broken.path.ends_with("broken.json"));
    assert!(broken.problem.message.starts_with("Line 1,"));
}

#[test]
fn deleting_a_theme_that_hides_a_shipped_one_brings_the_original_back() {
    let mine = r#"{ "id": "fate", "name": "My FATE" }"#;
    let (folder, mut repository) = repository(&[("fate.json", mine)]);
    assert_eq!(repository.resolve("fate").name, "My FATE");
    assert_eq!(repository.list().len(), 13);

    repository.delete("fate").unwrap();
    assert_eq!(repository.resolve("fate").name, "FATE");
    assert!(files_in(&folder).is_empty());
}

#[test]
fn a_shipped_theme_can_be_neither_saved_over_nor_deleted() {
    let (folder, mut repository) = repository(&[]);
    let saved = repository.save(document("fate"));
    assert!(matches!(saved, Err(RepositoryError::BuiltIn(_))));
    let deleted = repository.delete("nord");
    assert!(matches!(deleted, Err(RepositoryError::BuiltIn(_))));
    assert!(files_in(&folder).is_empty());
}

#[test]
fn an_id_cannot_lead_out_of_the_themes_folder() {
    let parent = tempfile::tempdir().unwrap();
    let mut repository = ThemeRepository::new(parent.path().join("Themes"));
    for id in [
        "../escape",
        "..\\escape",
        "C:\\escape",
        "a/b",
        "nul:",
        "Upper",
    ] {
        let saved = repository.save(document(id));
        assert!(matches!(saved, Err(RepositoryError::InvalidId(_))), "{id}");
    }
    assert!(matches!(
        repository.save(ThemeDocument::default()),
        Err(RepositoryError::MissingId)
    ));
    assert!(files_in(&parent).is_empty());
}

#[test]
fn saving_goes_back_to_the_file_the_theme_came_from() {
    let (folder, mut repository) = repository(&[("My brass.json", BRASS)]);
    let mut draft = repository.find("brass").unwrap().document.clone();
    let colours = draft.colours.get_or_insert_with(ColoursDocument::default);
    colours.set(ColourRole::AccentDefault, Some("#C09D67".to_owned()));

    let path = repository.save(draft).unwrap();
    assert!(path.ends_with("My brass.json"));
    assert_eq!(files_in(&folder), ["My brass.json"]);

    let live = repository.resolve("brass");
    repository.reload();
    assert_eq!(repository.resolve("brass"), live);
    assert_eq!(live.colours.accent_default, Colour::rgb(0xC0, 0x9D, 0x67));
}

#[test]
fn a_new_theme_never_lands_on_a_file_that_holds_something_else() {
    let (folder, mut repository) = repository(&[
        ("brass.json", "{ half a theme"),
        ("fate-copy.json", r#"{ "id": "other" }"#),
    ]);
    let saved = repository.save(document("brass"));
    assert!(matches!(saved, Err(RepositoryError::FileTaken(_))));
    assert_eq!(
        repository.duplicate("fate", "Somebody").unwrap(),
        "fate-copy-2"
    );
    let untouched = fs::read_to_string(folder.path().join("brass.json")).unwrap();
    assert_eq!(untouched, "{ half a theme");
}

#[test]
fn a_duplicate_is_a_patch_and_not_a_copy() {
    let (folder, mut repository) = repository(&[]);
    let id = repository.duplicate("nord", "Somebody").unwrap();
    assert_eq!(id, "nord-copy");

    let text = fs::read_to_string(folder.path().join("nord-copy.json")).unwrap();
    assert!(!text.contains("\"colors\""));
    let copy = repository.find(&id).unwrap();
    assert_eq!(copy.display_name(), "Nord (copy)");
    assert_eq!(copy.document.based_on.as_deref(), Some("nord"));
    assert_eq!(copy.document.author.as_deref(), Some("Somebody"));
    assert!(copy.is_editable());
    assert_eq!(
        repository.resolve(&id).colours,
        repository.resolve("nord").colours
    );

    assert_eq!(
        repository.duplicate("nord", "Somebody").unwrap(),
        "nord-copy-2"
    );
    assert!(repository.duplicate("nobody", "Somebody").is_err());
}

#[test]
fn a_new_theme_starts_from_fate() {
    let (_folder, mut repository) = repository(&[]);
    let id = repository.create("Somebody").unwrap();
    let theme = repository.resolve(&id);
    assert_eq!((id.as_str(), theme.name.as_str()), ("my-theme", "My Theme"));
    assert_eq!(theme.colours, repository.resolve("fate").colours);
}

#[test]
fn an_exported_theme_can_be_imported_beside_the_original() {
    let (_folder, mut repository) = repository(&[("brass.json", BRASS)]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("shared.json");
    repository.export("brass", &file).unwrap();

    let id = repository.import(&file).unwrap();
    assert_eq!(id, "brass-2");
    assert_eq!(
        repository.resolve(&id).colours,
        repository.resolve("brass").colours
    );
    assert!(repository.export("nobody", &file).is_err());
}

#[test]
fn importing_something_that_is_not_a_theme_says_why_and_adds_nothing() {
    let (folder, mut repository) = repository(&[]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("bad.json");
    fs::write(
        &file,
        r##"{ "id": "bad", "colors": { "textPrimary": "#12345" } }"##,
    )
    .unwrap();

    let error = repository.import(&file).unwrap_err().to_string();
    assert_eq!(
        error,
        "That file is not a valid theme: '#12345' has 5 hex digits. Expected 3, 4, 6 or 8."
    );
    assert!(
        repository
            .import(&elsewhere.path().join("missing.json"))
            .is_err()
    );
    assert!(files_in(&folder).is_empty());
}

#[test]
fn the_folder_is_prepared_once_and_the_schema_kept_current() {
    let parent = tempfile::tempdir().unwrap();
    let mut repository = ThemeRepository::new(parent.path().join("Themes"));
    repository.prepare_user_folder().unwrap();
    let readme = repository.user_folder().join("README.txt");
    let schema = repository.user_folder().join(SCHEMA_FILE);
    fs::write(&readme, "my notes").unwrap();
    fs::write(&schema, "{}").unwrap();

    repository.prepare_user_folder().unwrap();
    assert_eq!(fs::read_to_string(&readme).unwrap(), "my notes");
    assert_eq!(fs::read_to_string(&schema).unwrap(), built_in::SCHEMA);
    repository.reload();
    assert_eq!(repository.list().len(), 13);
}

#[test]
fn a_draft_is_checked_both_as_written_and_as_it_would_look() {
    let (_folder, repository) = repository(&[]);
    let mut draft = document("Bad Id");
    let colours = draft.colours.get_or_insert_with(ColoursDocument::default);
    colours.set(ColourRole::TextPrimary, Some("#070B1A".to_owned()));
    let found = repository.validate_draft(&draft);
    let fields: Vec<&str> = found.errors().map(|d| d.field.as_str()).collect();
    assert_eq!(fields, ["id", "colors.textPrimary", "colors.textPrimary"]);
}

#[test]
fn sanitising_produces_a_valid_id() {
    for (text, expected) in [
        ("Midnight Brass", "midnight-brass"),
        ("  Leading and trailing  ", "leading-and-trailing"),
        ("Odd!!!Characters", "odd-characters"),
        ("ALLCAPS", "allcaps"),
        ("Grün", "gr-n"),
        ("", "theme"),
        ("!!!", "theme"),
    ] {
        assert_eq!(sanitise_id(text), expected);
        assert!(is_valid_id(expected));
    }
    let long = sanitise_id(&"ab ".repeat(60));
    assert!(long.len() <= 64 && is_valid_id(&long), "{long}");
}

#[test]
fn a_file_for_import_says_what_it_would_replace_before_it_does() {
    let (folder, mut repository) = repository(&[("brass.json", BRASS)]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("newer.json");
    fs::write(
        &file,
        r##"{ "id": "brass", "name": "Newer Brass", "basedOn": "nobody",
             "colors": { "accentDefault": "#C0A060", "textMuted": "#101020" } }"##,
    )
    .unwrap();

    let incoming = repository.read_import(&file).unwrap();
    assert_eq!(incoming.display_name(), "Newer Brass");
    assert_eq!(incoming.replaces.as_deref(), Some("Brass"));
    assert_eq!(incoming.missing_parent.as_deref(), Some("nobody"));
    assert!(incoming.hard_to_read);
    assert_eq!(repository.resolve("brass").name, "Brass", "nothing yet");

    let beside = repository.take_in(incoming.clone(), false).unwrap();
    assert_eq!(beside, "brass-2");
    let over = repository.take_in(incoming, true).unwrap();
    assert_eq!(over, "brass");
    assert_eq!(repository.resolve("brass").name, "Newer Brass");
    assert_eq!(files_in(&folder), ["brass-2.json", "brass.json"]);
}

#[test]
fn keeping_both_of_two_themes_with_one_name_tells_them_apart() {
    let brass = r#"{ "id": "brass", "name": "Brass", "basedOn": "nord" }"#;
    let (_folder, mut repository) = repository(&[("brass.json", brass)]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("brass.json");
    fs::write(&file, brass).unwrap();
    let id = repository.import(&file).unwrap();
    assert_eq!(repository.resolve(&id).name, "Brass (new)");
    assert_eq!(repository.resolve("brass").name, "Brass");
}

#[test]
fn an_import_with_a_shipped_themes_id_is_given_another() {
    let (_folder, mut repository) = repository(&[]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("nord.json");
    fs::write(
        &file,
        r#"{ "id": "nord", "name": "My Nord", "tier": "utility" }"#,
    )
    .unwrap();
    let incoming = repository.read_import(&file).unwrap();
    assert_eq!(incoming.replaces, None);
    assert_eq!(repository.take_in(incoming, true).unwrap(), "nord-2");
}

#[test]
fn an_exported_theme_carries_what_it_took_from_the_users_other_themes() {
    let (_folder, repository) = repository(&[
        (
            "root.json",
            r##"{ "id": "root", "basedOn": "nord", "shape": { "radiusMd": 3 },
                 "colors": { "accentDefault": "#112233", "textPrimary": "#FFFFFF" } }"##,
        ),
        (
            "leaf.json",
            r##"{ "id": "leaf", "name": "Leaf", "basedOn": "root",
                 "colors": { "accentDefault": "#C0A060" } }"##,
        ),
    ]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("leaf.json");
    repository.export("leaf", &file).unwrap();

    let mut other = ThemeRepository::new(elsewhere.path().join("Themes"));
    let id = other.import(&file).unwrap();
    let (there, here) = (other.resolve(&id), repository.resolve("leaf"));
    assert_eq!(there.colours, here.colours);
    assert_eq!(there.shape, here.shape);
    let entry = other.find(&id).unwrap();
    assert_eq!(entry.document.based_on.as_deref(), Some("nord"));
    assert_eq!(entry.document.name.as_deref(), Some("Leaf"));
}

#[test]
fn a_draft_saved_as_new_is_named_after_itself() {
    let (_folder, mut repository) = repository(&[("brass.json", BRASS)]);
    let mut draft = repository.find("brass").unwrap().document.clone();
    draft.name = Some("Evening Brass".to_owned());
    let id = repository.save_as_new(draft, "Somebody").unwrap();
    assert_eq!(id, "evening-brass");
    assert_eq!(repository.resolve("brass").name, "Brass");
}

#[test]
fn renaming_keeps_the_id_and_the_file() {
    let (folder, mut repository) = repository(&[("brass.json", BRASS)]);
    repository.rename("brass", " Bronze ").unwrap();
    assert_eq!(repository.resolve("brass").name, "Bronze");
    assert_eq!(files_in(&folder), ["brass.json"]);
    assert!(matches!(
        repository.rename("nord", "Mine"),
        Err(RepositoryError::BuiltIn(_))
    ));
}

#[test]
fn a_theme_just_made_is_the_same_as_its_file() {
    let (_folder, mut repository) = repository(&[("brass.json", BRASS)]);
    let id = repository.duplicate("nord", "Somebody").unwrap();
    repository.rename("brass", "Bronze").unwrap();
    let made = [&id, "brass"].map(|id| repository.find(id).unwrap().clone());
    repository.reload();
    for entry in made {
        assert_eq!(repository.find(&entry.id), Some(&entry));
    }
}

#[test]
fn notes_in_a_file_are_kept_beside_it_when_it_is_written_over() {
    let noted = r#"{ // Warm, for the evenings.
        "id": "mine", "basedOn": "fate", "futureThing": 3 }"#;
    let (folder, mut repository) = repository(&[("mine.json", noted), ("brass.json", BRASS)]);
    let kept = |name: &str| fs::read_to_string(folder.path().join(name)).unwrap();

    repository.rename("brass", "Bronze").unwrap();
    repository.rename("mine", "Mine").unwrap();
    assert_eq!(
        files_in(&folder),
        ["brass.json", "mine.json", "mine.json.bak"]
    );
    assert_eq!(kept("mine.json.bak"), noted);

    // The app's own file has no notes in it.
    repository.rename("mine", "Still mine").unwrap();
    assert_eq!(files_in(&folder).len(), 3);

    fs::write(folder.path().join("mine.json"), "{ // again").unwrap();
    repository.rename("mine", "Mine again").unwrap();
    assert_eq!(kept("mine.json.bak"), noted);
    assert_eq!(kept("mine.json.2.bak"), "{ // again");
    repository.reload();
    assert_eq!(repository.list().len(), 15);
}

#[test]
fn json_that_says_nothing_about_looks_is_not_taken_for_a_theme() {
    let (folder, mut repository) = repository(&[("begun.json", r#"{ "name": "Begun" }"#)]);
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("package.json");
    for text in [
        r#"{ "name": "left-pad", "version": "1.3.0", "description": "Pads.", "homepage": "x",
             "author": "Somebody", "license": "WTFPL", "scripts": { "test": "node test" } }"#,
        r#"{ "$schema": "https://json.schemastore.org/package.json", "basedOn": "", "colors": {} }"#,
        "{}",
    ] {
        fs::write(&file, text).unwrap();
        let refused = repository.import(&file).unwrap_err();
        assert_eq!(refused.to_string(), "That file does not look like a theme.");
    }
    assert_eq!(files_in(&folder), ["begun.json"]);

    // One of the app's own always comes back in, even with nothing changed in it.
    assert!(repository.find("begun").is_some());
    repository.export("begun", &file).unwrap();
    assert_eq!(repository.import(&file).unwrap(), "begun-2");
}

#[test]
fn a_theme_whose_file_would_not_go_is_still_there() {
    let (folder, mut repository) = repository(&[("brass.json", BRASS)]);
    let refused = repository.delete_with("brass", |_| Err(io::Error::other("in use")));
    assert!(matches!(refused, Err(RepositoryError::Delete(_))));
    assert!(repository.find("brass").is_some());
    assert_eq!(files_in(&folder), ["brass.json"]);
}

/// Checks a value against the parts of JSON Schema that `theme.schema.json` uses.
fn check(
    schema: &serde_json::Value,
    rule: &serde_json::Value,
    value: &serde_json::Value,
    at: &str,
) {
    let rule = match rule["$ref"].as_str() {
        Some(name) => &schema["definitions"][name.rsplit('/').next().unwrap()],
        None => rule,
    };
    if let Some(choices) = rule["enum"].as_array() {
        assert!(choices.contains(value), "{at}: {value}");
    }
    let kind = match value {
        serde_json::Value::Number(number) => {
            let number = number.as_f64().unwrap();
            for (key, holds) in [
                (
                    "minimum",
                    number >= rule["minimum"].as_f64().unwrap_or(f64::MIN),
                ),
                (
                    "maximum",
                    number <= rule["maximum"].as_f64().unwrap_or(f64::MAX),
                ),
                (
                    "exclusiveMinimum",
                    number > rule["exclusiveMinimum"].as_f64().unwrap_or(f64::MIN),
                ),
            ] {
                assert!(holds, "{at}: {number} breaks {key}");
            }
            if rule["type"] == "integer" {
                "integer"
            } else {
                "number"
            }
        }
        serde_json::Value::String(_) => "string",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Array(items) => {
            for item in items {
                check(schema, &rule["items"], item, at);
            }
            "array"
        }
        serde_json::Value::Object(fields) => {
            for (key, field) in fields {
                let rule = &rule["properties"][key];
                assert!(!rule.is_null(), "{at}.{key} is not in the schema");
                check(schema, rule, field, &format!("{at}.{key}"));
            }
            "object"
        }
        serde_json::Value::Null => "null",
    };
    assert!(
        rule["type"].is_null() || rule["type"] == kind,
        "{at}: {value}"
    );
}

/// The C# app reads the same files, so nothing the editor can write may be outside the format.
#[test]
fn a_theme_with_everything_the_editor_offers_changed_passes_the_schema() {
    use crate::knobs::{Knob, KnobKind, KnobValue};
    use crate::{Easing, RoleGroup};

    let schema: serde_json::Value = serde_json::from_str(built_in::SCHEMA).unwrap();
    for end in [0.0, 1.0] {
        let (folder, mut repository) = repository(&[]);
        let mut document = ThemeDocument {
            name: Some("Everything".to_owned()),
            description: Some("All of it.".to_owned()),
            based_on: Some("nord".to_owned()),
            ..ThemeDocument::default()
        };
        for knob in Knob::ALL {
            let value = match knob.kind() {
                KnobKind::Range {
                    minimum, maximum, ..
                } => KnobValue::Number(minimum + (maximum - minimum) * end),
                KnobKind::Choice(names) if end > 0.0 => KnobValue::Choice(names.len() - 1),
                KnobKind::Choice(_) => KnobValue::Choice(0),
                KnobKind::Curve => KnobValue::Curve(Easing::new(0.1, 1.3, 0.4, end)),
                KnobKind::Switch => KnobValue::Switch(end > 0.0),
            };
            knob.write(&mut document, value);
        }
        let colours = document.colours.get_or_insert_default();
        for role in RoleGroup::ALL.into_iter().flat_map(RoleGroup::roles) {
            colours.set(role, Some(Colour::rgba(1, 2, 3, 40).to_css()));
        }
        let layers = repository.resolve("fate").colours.depth_wash;
        colours.set_wash_colour(&layers, 1, Colour::rgb(9, 8, 7));

        let id = repository.save_as_new(document, "Somebody").unwrap();
        let text = fs::read_to_string(folder.path().join(format!("{id}.json"))).unwrap();
        check(
            &schema,
            &schema,
            &serde_json::from_str(&text).unwrap(),
            "theme",
        );
        let washes = repository.resolve(&id).colours.depth_wash;
        assert_eq!(washes[1].colour, Colour::rgb(9, 8, 7));
        assert_eq!(washes[0], layers[0]);
    }
}
