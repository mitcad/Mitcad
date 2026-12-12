// SPDX-License-Identifier: MIT
//! The notes of the releases since the installed version (mitcad#4362):
//! the range between the installed and the offered version, drafts,
//! pre-releases per channel, tags that are not versions, the stop at the
//! installed version across pages, the cap of [`MAX_NOTES`] and the pages'
//! limit, and the `Link` header's next page.

use serde_json::{Value, json};

use super::super::*;
use super::{MAX_NOTES, MAX_NOTES_PAGES, NotesRange, next_page_url};

/// A release of GitHub's list as the API answers it (a few of its fields).
fn release(tag: &str, prerelease: bool, draft: bool) -> Value {
    json!({
        "tag_name": tag,
        "draft": draft,
        "prerelease": prerelease,
        "published_at": "2026-12-01T08:30:00Z",
        "html_url": format!("https://github.com/mitcad/Mitcad/releases/tag/{tag}"),
        "body": format!("## What's new in {tag}\n\n- a change"),
        "assets": [],
    })
}

fn page(releases: &[Value]) -> Vec<u8> {
    serde_json::to_vec(&Value::Array(releases.to_vec())).unwrap()
}

fn versions(range: &NotesRange) -> Vec<String> {
    range
        .releases()
        .iter()
        .map(|notes| notes.version.clone())
        .collect()
}

#[test]
fn the_releases_above_the_installed_up_to_the_offered_newest_first() {
    let mut range = NotesRange::new("0.82.0", "0.86.0", Channel::Stable).unwrap();
    let list = page(&[
        release("v0.87.0", false, false),
        release("v0.86.0", false, false),
        release("v0.85.0", false, false),
        release("v0.84.0", false, false),
        release("v0.83.0", false, false),
        release("v0.82.0", false, false),
        release("v0.81.0", false, false),
    ]);
    assert!(
        !range.read_page(&list).unwrap(),
        "the installed release ends the list"
    );
    assert!(range.reached());
    assert!(!range.more());
    assert_eq!(versions(&range), ["0.86.0", "0.85.0", "0.84.0", "0.83.0"]);
    let first = range.releases()[0].clone();
    assert_eq!(first.date, "2026-12-01");
    assert_eq!(
        first.page,
        "https://github.com/mitcad/Mitcad/releases/tag/v0.86.0"
    );
    assert_eq!(first.body, "## What's new in v0.86.0\n\n- a change");
}

#[test]
fn the_next_release_alone() {
    let mut range = NotesRange::new("0.85.0", "0.86.0", Channel::Stable).unwrap();
    let list = page(&[
        release("v0.86.0", false, false),
        release("v0.85.0", false, false),
    ]);
    assert!(!range.read_page(&list).unwrap());
    assert_eq!(versions(&range), ["0.86.0"]);
}

#[test]
fn drafts_and_tags_that_are_not_versions_are_left_out() {
    let mut range = NotesRange::new("0.82.0", "0.86.0", Channel::Prerelease).unwrap();
    let list = page(&[
        release("v0.86.0", false, false),
        release("v0.85.5", false, true),
        release("nightly", false, false),
        release("v0.84.0", false, false),
        // A draft at the installed version does not end the range.
        release("v0.82.0", false, true),
        release("v0.83.0", false, false),
        release("v0.82.0", false, false),
    ]);
    assert!(!range.read_page(&list).unwrap());
    assert_eq!(versions(&range), ["0.86.0", "0.84.0", "0.83.0"]);
}

#[test]
fn pre_releases_only_on_the_pre_release_channel() {
    let list = page(&[
        release("v0.86.0", false, false),
        release("v0.86.0-beta.1", true, false),
        // Marked a pre-release with a release's version, and the other way.
        release("v0.85.0", true, false),
        release("v0.84.0-rc.1", false, false),
        release("v0.83.0", false, false),
        release("v0.82.0", false, false),
    ]);
    let mut stable = NotesRange::new("0.82.0", "0.86.0", Channel::Stable).unwrap();
    stable.read_page(&list).unwrap();
    assert_eq!(versions(&stable), ["0.86.0", "0.83.0"]);
    let mut pre = NotesRange::new("0.82.0", "0.86.0", Channel::Prerelease).unwrap();
    pre.read_page(&list).unwrap();
    assert_eq!(
        versions(&pre),
        ["0.86.0", "0.86.0-beta.1", "0.85.0", "0.84.0-rc.1", "0.83.0"]
    );
}

#[test]
fn the_offered_version_bounds_the_range() {
    // A pre-release offered: nothing above it, and the list's order is
    // not the versions' (sorted).
    let mut range = NotesRange::new("0.82.0", "0.84.0-beta.2", Channel::Prerelease).unwrap();
    let list = page(&[
        release("v0.84.0-beta.1", true, false),
        release("v0.84.0", false, false),
        release("v0.84.0-beta.2", true, false),
        release("v0.83.0", false, false),
        release("v0.82.0", false, false),
    ]);
    range.read_page(&list).unwrap();
    assert_eq!(
        versions(&range),
        ["0.84.0-beta.2", "0.84.0-beta.1", "0.83.0"]
    );
}

#[test]
fn the_pages_are_read_until_the_installed_version() {
    let mut range = NotesRange::new("0.80.0", "0.86.0", Channel::Stable).unwrap();
    let first = page(&[
        release("v0.86.0", false, false),
        release("v0.85.0", false, false),
        release("v0.84.0", false, false),
    ]);
    assert!(
        range.read_page(&first).unwrap(),
        "the installed version is not on the first page"
    );
    assert!(!range.reached());
    let second = page(&[
        release("v0.83.0", false, false),
        // Listed twice (a page shifted by a new release): once.
        release("v0.84.0", false, false),
        release("v0.82.0", false, false),
    ]);
    assert!(range.read_page(&second).unwrap());
    let third = page(&[
        release("v0.81.0", false, false),
        release("v0.80.0", false, false),
        release("v0.79.0", false, false),
    ]);
    assert!(
        !range.read_page(&third).unwrap(),
        "the installed version reached"
    );
    assert!(range.reached());
    assert!(!range.more());
    assert_eq!(
        versions(&range),
        ["0.86.0", "0.85.0", "0.84.0", "0.83.0", "0.82.0", "0.81.0"]
    );
}

#[test]
fn an_empty_page_ends_the_list() {
    let mut range = NotesRange::new("0.0.0", "0.86.0", Channel::Stable).unwrap();
    assert!(
        range
            .read_page(&page(&[release("v0.86.0", false, false)]))
            .unwrap()
    );
    assert!(!range.read_page(b"[]").unwrap());
    assert!(!range.reached());
    assert!(!range.more(), "the whole list was read");
    assert_eq!(versions(&range), ["0.86.0"]);
}

#[test]
fn at_most_a_hundred_releases() {
    let mut range = NotesRange::new("0.0.0", "1.200.0", Channel::Stable).unwrap();
    let mut minor = 200;
    let mut pages = 0;
    loop {
        let releases: Vec<Value> = (0..30)
            .map(|i| release(&format!("v1.{}.0", minor - i), false, false))
            .collect();
        minor -= 30;
        pages += 1;
        if !range.read_page(&page(&releases)).unwrap() {
            break;
        }
    }
    assert_eq!(pages, 4, "the 101st release ends the reading");
    assert!(range.more());
    let shown = versions(&range);
    assert_eq!(shown.len(), MAX_NOTES);
    assert_eq!(shown.first().unwrap(), "1.200.0");
    assert_eq!(shown.last().unwrap(), "1.101.0");
    let answer: Value = serde_json::from_str(&range.to_json()).unwrap();
    assert_eq!(answer["releases"].as_array().unwrap().len(), MAX_NOTES);
    assert_eq!(answer["more"], json!(true));
    assert_eq!(answer["reached"], json!(false));
}

#[test]
fn the_pages_limit_leaves_the_older_releases() {
    // Pre-releases on the stable channel fill the pages: few found, the
    // installed version never listed.
    let mut range = NotesRange::new("0.1.0", "0.90.0", Channel::Stable).unwrap();
    let mut read = 0;
    loop {
        read += 1;
        let releases: Vec<Value> = (0..30)
            .map(|i| release(&format!("v0.90.0-beta.{}", read * 100 + i), true, false))
            .collect();
        if !range.read_page(&page(&releases)).unwrap() {
            break;
        }
    }
    assert_eq!(read, MAX_NOTES_PAGES);
    assert!(range.more());
    assert!(versions(&range).is_empty());
}

#[test]
fn a_list_that_is_not_github_s_is_an_error() {
    let mut range = NotesRange::new("0.82.0", "0.86.0", Channel::Stable).unwrap();
    assert!(
        range
            .read_page(b"{\"message\": \"API rate limit exceeded\"}")
            .is_err()
    );
    assert!(NotesRange::new("not a version", "0.86.0", Channel::Stable).is_err());
}

#[test]
fn missing_fields_and_an_address_that_is_not_https() {
    let mut range = NotesRange::new("0.82.0", "0.86.0", Channel::Stable).unwrap();
    let list = br#"[{"tag_name": "v0.86.0", "html_url": "http://example.org/v0.86.0",
                     "published_at": "yesterday", "body": null},
                    {"tag_name": "v0.82.0"}]"#;
    range.read_page(list).unwrap();
    let notes = range.releases()[0].clone();
    assert_eq!(notes.version, "0.86.0");
    assert_eq!(notes.date, "");
    assert_eq!(notes.page, "");
    assert_eq!(notes.body, "");
}

#[test]
fn a_code_fence_left_open_is_closed() {
    let mut range = NotesRange::new("0.82.0", "0.86.0", Channel::Stable).unwrap();
    let list = br#"[{"tag_name": "v0.86.0", "body": "Fixed:\r\n```text\r\nlog"},
                    {"tag_name": "v0.85.0", "body": "~~~~\nA\n~~~\n~~~~\n```\nopen"},
                    {"tag_name": "v0.84.0", "body": "```\ncode\n```\nafter"},
                    {"tag_name": "v0.83.0", "body": "    ```\nindented"},
                    {"tag_name": "v0.82.0"}]"#;
    range.read_page(list).unwrap();
    let bodies: Vec<String> = range
        .releases()
        .iter()
        .map(|notes| notes.body.clone())
        .collect();
    assert_eq!(
        bodies,
        [
            "Fixed:\r\n```text\r\nlog\n```\n",
            "~~~~\nA\n~~~\n~~~~\n```\nopen\n```\n",
            "```\ncode\n```\nafter",
            "    ```\nindented",
        ]
    );
}

#[test]
fn the_link_header_s_next_page() {
    let link = r#"<https://api.github.com/repositories/1/releases?per_page=30&page=2>; rel="next", <https://api.github.com/repositories/1/releases?per_page=30&page=9>; rel="last""#;
    assert_eq!(
        next_page_url(link).as_deref(),
        Some("https://api.github.com/repositories/1/releases?per_page=30&page=2")
    );
    let last = r#"<https://api.github.com/repositories/1/releases?page=1>; rel="first", <https://api.github.com/repositories/1/releases?page=8>; rel="prev""#;
    assert_eq!(next_page_url(last), None);
    assert_eq!(next_page_url(""), None);
    assert_eq!(
        next_page_url(r#"<http://example.org/?page=2>; rel="next""#),
        None
    );
    assert_eq!(
        next_page_url(r#"<https://example.org/?page=2>; REL=next"#).as_deref(),
        Some("https://example.org/?page=2")
    );
}
