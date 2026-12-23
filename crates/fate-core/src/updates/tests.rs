// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::json;

use super::*;

const PAGE: &str = "https://github.com/VagueDustin/fate-takes-you-home/releases";

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn asset(name: &str) -> Value {
    json!({
        "name": name, "size": 1234, "state": "uploaded",
        "digest": format!("sha256:{}", "aB".repeat(32)),
        "browser_download_url": format!("{PAGE}/download/v1/{name}"),
    })
}

fn release(assets: &[Value]) -> Value {
    json!({ "html_url": format!("{PAGE}/tag/v1"), "body": "- New", "assets": assets })
}

fn ours(version: &str) -> Value {
    release(&[asset(&format!("FateTakesYouHome-{version}-win-x64.msi"))])
}

fn offer(releases: &[Value], current: &str) -> Option<Release> {
    offered(&json!(releases).to_string(), &version(current)).unwrap()
}

#[test]
fn the_newest_release_is_offered_wherever_it_is_in_the_list() {
    let list = [ours("0.8.0"), ours("0.10.0"), ours("0.9.0")];
    let found = offer(&list, "0.7.0-dev").unwrap();
    assert_eq!(found.version, version("0.10.0"));
    assert_eq!(found.installer.size, 1234);
    assert_eq!(found.installer.sha256, [0xAB; 32]);
    assert_eq!(found.page, format!("{PAGE}/tag/v1"));
}

#[test]
fn only_an_installer_is_taken_for_one() {
    let other = release(&[
        asset("FateTakesYouHome-9.0.0-portable-win-x64.zip"),
        asset("FateTakesYouHome-9.0.0-SHA256SUMS.txt"),
        asset("FateTakesYouHome-latest-win-x64.msi"),
        asset("FateTakesYouHome-9.0.0-win-x64.msi.exe"),
    ]);
    assert_eq!(offer(std::slice::from_ref(&other), "0.7.0"), None);
    let found = offer(&[other, ours("0.8.0")], "0.7.0").unwrap();
    assert_eq!(found.version, version("0.8.0"));
}

#[test]
fn nothing_goes_backwards_or_sideways() {
    assert_eq!(offer(&[ours("0.7.0"), ours("0.6.0")], "0.7.0"), None);
    assert_eq!(offer(&[ours("0.7.0")], "0.8.0-dev"), None);
    assert!(offer(&[ours("0.7.0")], "0.7.0-dev").is_some());
}

#[test]
fn drafts_and_versions_still_in_development_are_not_offered() {
    let mut draft = ours("0.8.0");
    draft["draft"] = json!(true);
    let mut early = ours("0.8.0");
    early["prerelease"] = json!(true);
    assert_eq!(offer(&[draft, early, ours("0.8.0-dev")], "0.7.0"), None);
}

#[test]
fn an_installer_that_could_not_be_checked_is_not_offered() {
    let with = |field: &str, value: Value| {
        let mut asset = asset("FateTakesYouHome-Rust-0.8.0-x64.msi");
        asset[field] = value;
        release(&[asset])
    };
    for refused in [
        with("digest", Value::Null),
        with("digest", json!("sha256:abc")),
        with("digest", json!(format!("sha256:{}", "g".repeat(64)))),
        with("digest", json!(format!("md5:{}", "a".repeat(64)))),
        with("size", json!(0)),
        with("size", json!(u64::MAX)),
        with("state", json!("new")),
        with(
            "browser_download_url",
            json!("https://example.invalid/x.msi"),
        ),
        with(
            "browser_download_url",
            json!(format!("{PAGE}@example.invalid/x.msi")),
        ),
        with(
            "browser_download_url",
            json!(format!("{PAGE}/../../../other/x.msi")),
        ),
    ] {
        assert_eq!(
            offer(std::slice::from_ref(&refused), "0.7.0"),
            None,
            "{refused}"
        );
    }
}

#[test]
fn a_page_that_is_somewhere_else_is_not_opened() {
    let mut odd = ours("0.8.0");
    odd["html_url"] = json!("https://example.invalid/");
    assert_eq!(offer(&[odd], "0.7.0").unwrap().page, RELEASES_PAGE);
}

#[test]
fn one_release_that_makes_no_sense_does_not_hide_the_others() {
    let list = [json!(null), json!({ "assets": 3 }), ours("0.8.0")];
    assert!(offer(&list, "0.7.0").is_some());
    let refusal = r#"{ "message": "API rate limit exceeded" }"#;
    assert!(offered(refusal, &version("0.7.0")).is_err());
}

#[test]
fn how_to_install_it_is_left_out_of_what_is_new() {
    let mut listed = ours("0.8.0");
    listed["body"] = json!("### Added\r\n- A thing\r\n\r\n## Install\r\n\r\nRun the MSI.");
    let notes = offer(&[listed], "0.7.0").unwrap().notes();
    let words: Vec<_> = notes.iter().map(Note::plain).collect();
    assert_eq!(words, ["Added", "A thing"]);
}

#[test]
fn a_day_passes_between_checks_however_often_the_app_starts() {
    let hour = Duration::from_secs(3600);
    let now = SystemTime::UNIX_EPOCH + 1000 * hour;
    assert_eq!(next_check(None, now), SETTLE);
    assert_eq!(next_check(Some(now - 2 * hour), now), 22 * hour);
    assert_eq!(next_check(Some(now - 30 * hour), now), SETTLE);
    assert_eq!(next_check(Some(now + hour), now), SETTLE);
    assert!(is_fresh(now - 23 * hour, now));
    assert!(!is_fresh(now - 24 * hour, now));
    assert!(!is_fresh(now + hour, now));
}

#[test]
fn only_an_update_has_news() {
    let current = version("0.7.0");
    assert!(is_updated(Some("0.6.1"), &current));
    assert!(is_updated(Some("0.7.0-dev"), &current));
    for last in [None, Some("0.7.0"), Some("0.8.0"), Some("?")] {
        assert!(!is_updated(last, &current), "{last:?}");
    }
}

#[test]
fn the_changelog_is_read_one_version_at_a_time() {
    let changelog = "# Changelog\n\n## [Unreleased]\n\n## [0.7.0] (2026-12-24)\n\nIt is here.\n\n\
        ### Added\n\n- **One** thing\n\n## [0.6.1] (2026-11-12)\n\nOlder.\n\n\
        [0.6.1]: https://example.invalid\n";
    let words = |text: &str| -> Vec<_> {
        let changes = changes(changelog, &version(text));
        changes.iter().map(Note::plain).collect()
    };
    assert_eq!(words("0.7.0"), ["It is here.", "Added", "One thing"]);
    assert_eq!(words("0.7.0-dev"), ["It is here.", "Added", "One thing"]);
    assert_eq!(words("0.6.1"), ["Older."]);
    assert!(words("0.5.0").is_empty());
}
