// SPDX-License-Identifier: MIT
//! The three-way merge of settings by key, the values on their way in and
//! out, and a profile's document (mitcad#1959).

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::settings::catalogue::{Kind, default_categories, default_of, defaults, synced_rule};
use crate::settings::merge::{Merge, Unknown, Values, is_locked, merge, same};
use crate::settings::profile::{Effective, Profile, Writing, edited, resolve, summary};
use crate::settings::values::{Likeness, decode, encode, for_platform, from_app, is_shared_source};

fn values(value: Value) -> Values {
    value
        .as_object()
        .expect("an object")
        .clone()
        .into_iter()
        .collect()
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().expect("an object").clone()
}

fn merged(base: Value, mine: Value, theirs: Value, locks: &[&str]) -> Merge {
    let locks: Vec<String> = locks.iter().map(|l| (*l).to_owned()).collect();
    merge(
        &values(base),
        &values(mine),
        &values(theirs),
        |_, a, b| same(a, b),
        |key| is_locked(key, &locks),
        |_| Unknown::Default,
    )
}

#[test]
fn a_change_on_one_side_reaches_the_other() {
    let out = merged(
        json!({"a": 1, "b": 1, "c": 1}),
        json!({"a": 2, "b": 1, "c": 1}),
        json!({"a": 1, "b": 3, "c": 1}),
        &[],
    );
    assert_eq!(out.push, values(json!({"a": 2})));
    assert_eq!(out.take, values(json!({"b": 3})));
    assert_eq!(out.merged, values(json!({"a": 2, "b": 3, "c": 1})));
    assert!(out.both.is_empty() && out.refused.is_empty());
}

#[test]
fn this_computers_fresh_change_wins_on_the_same_key() {
    let out = merged(json!({"a": 1}), json!({"a": 2}), json!({"a": 3}), &[]);
    assert_eq!(out.push, values(json!({"a": 2})));
    assert!(out.take.is_empty());
    assert_eq!(out.both, ["a"]);
    // The same change on both sides is no conflict.
    let out = merged(json!({"a": 1}), json!({"a": 2}), json!({"a": 2}), &[]);
    assert_eq!(
        out,
        Merge {
            merged: values(json!({"a": 2})),
            ..Merge::default()
        }
    );
}

#[test]
fn a_setting_back_at_its_default_is_a_change() {
    let out = merged(
        json!({"a": 1, "b": 1}),
        json!({"b": 1}),
        json!({"a": 1}),
        &[],
    );
    assert_eq!(out.push, values(json!({"a": null})));
    assert_eq!(out.take, values(json!({"b": null})));
}

#[test]
fn a_locked_key_takes_the_profiles_value() {
    let out = merged(
        json!({"units/a": 1, "units/b": 1, "view/a": 1}),
        json!({"units/a": 2, "units/b": 1, "view/a": 2}),
        json!({"units/a": 1, "units/b": 5, "view/a": 1}),
        &["units/*"],
    );
    assert_eq!(out.take, values(json!({"units/a": 1, "units/b": 5})));
    assert_eq!(out.refused, ["units/a"]);
    assert_eq!(out.push, values(json!({"view/a": 2})));
    assert!(is_locked(
        "units/newDesigns",
        &["units/newDesigns".to_owned()]
    ));
    assert!(!is_locked("unitsx/a", &["units/*".to_owned()]));
}

#[test]
fn a_key_never_synced_here_follows_the_rule_for_it() {
    let settle = |unknown: Unknown, mine: Value, theirs: Value| {
        merge(
            &Values::new(),
            &values(mine),
            &values(theirs),
            |_, a, b| same(a, b),
            |_| false,
            |_| unknown,
        )
    };
    // A new setting: the profile's value when it has one.
    let out = settle(
        Unknown::TheirsIfSet,
        json!({"a": 1, "b": 1}),
        json!({"a": 2}),
    );
    assert_eq!(out.take, values(json!({"a": 2})));
    assert_eq!(out.push, values(json!({"b": 1})));
    // A category just turned on that the profile has already.
    let out = settle(Unknown::Theirs, json!({"b": 1}), json!({"a": 2}));
    assert_eq!(out.take, values(json!({"a": 2, "b": null})));
    // An open set: what is here was added here, what is there was added
    // there.
    let out = settle(Unknown::Default, json!({"a": 1}), json!({"b": 2}));
    assert_eq!(out.push, values(json!({"a": 1})));
    assert_eq!(out.take, values(json!({"b": 2})));
}

#[test]
fn values_are_compared_as_settings_not_as_texts() {
    let rule = synced_rule("view/orbitSpeed").expect("a number");
    assert!(same(
        &encode(rule, &json!("1.50")).expect("a value"),
        &json!(1.5)
    ));
    assert_eq!(decode(rule, &json!(1.5), &Value::Null), Some(json!("1.5")));
    assert_eq!(decode(rule, &json!(12), &Value::Null), Some(json!("12")));
    let switch = synced_rule("view/grid").expect("a switch");
    assert_eq!(encode(switch, &json!("false")), Some(json!(false)));
    assert_eq!(
        decode(switch, &json!(false), &Value::Null),
        Some(json!("false"))
    );
    // Another value than the kind's stays as it is.
    assert_eq!(encode(switch, &json!("auto")), Some(json!("auto")));
    // No setting holds an object: left alone.
    assert_eq!(decode(switch, &json!({"a": 1}), &Value::Null), None);
    let list = synced_rule("suppliers/shops").expect("a list");
    assert_eq!(encode(list, &json!("one")), Some(json!(["one"])));
    assert_eq!(
        encode(list, &json!(["one", "two"])),
        Some(json!(["one", "two"]))
    );
}

/// Preferences' OK stores the settings of its pages also when the user
/// changed none of them: a stored default is as good as none (mitcad#6355).
#[test]
fn a_setting_stored_at_its_default_is_no_change() {
    let base = values(json!({"autosave/minutes": null, "view/grid": null, "view/orbitSpeed": 2}));
    let mine = values(json!({"autosave/minutes": 5, "view/grid": true, "view/orbitSpeed": 1}));
    let theirs = values(json!({"autosave/minutes": 10, "view/orbitSpeed": 2}));
    let alike = Likeness::new("linux", &[&base, &mine, &theirs]);
    let out = merge(
        &base,
        &mine,
        &theirs,
        |key, a, b| alike.same(key, a, b),
        |_| false,
        |_| Unknown::Default,
    );
    assert_eq!(out.take, values(json!({"autosave/minutes": 10})));
    // Back at the default from another value is the user's change, sent as
    // it is.
    assert_eq!(out.push, values(json!({"view/orbitSpeed": 1})));
    assert!(out.both.is_empty(), "{out:?}");
}

#[test]
fn stored_values_are_told_from_a_default_as_settings() {
    let plain = Likeness::new("linux", &[]);
    for (key, stored) in [
        ("autosave/minutes", json!("5")),
        ("import/geometricTolerance", json!("0.01")),
        ("autosave/enabled", json!("true")),
        ("view/spaceMouse", json!("true")),
        ("view/spaceMouseAxesOff", json!([])),
        (
            "view/spaceMouseAxesAction",
            json!("pan-x,pan-y,zoom,tilt,spin,roll"),
        ),
        (
            "view/spaceMouseButtons",
            json!(r#"["view.fit","view.home"]"#),
        ),
        ("view/lights/main/horizontal", json!("-45")),
        ("view/navigationScheme", json!("middle-pan")),
        ("view/spaceMouseLockHorizon", json!("false")),
    ] {
        assert!(plain.is_default(key, &stored), "{key} {stored}");
    }
    for (key, stored) in [
        ("autosave/minutes", json!("6")),
        ("autosave/enabled", json!("false")),
        ("view/spaceMouse", json!("false")),
        ("view/spaceMouseAxesOff", json!("tx")),
        ("view/navigationScheme", json!("trackpad")),
        // Neither has a default of its own.
        ("shortcuts/inspect.measure", json!("")),
        ("suppliers/region", json!("")),
    ] {
        assert!(!plain.is_default(key, &stored), "{key} {stored}");
    }
    let mac = Likeness::new("macos", &[]);
    assert!(mac.is_default("view/navigationScheme", &json!("trackpad")));
    assert!(!mac.is_default("view/navigationScheme", &json!("middle-pan")));
    // Lock horizon follows Constrained orbit while it has no value: off is
    // then a choice.
    let turning = values(json!({"view/constrainedOrbit": true}));
    let turning = Likeness::new("linux", &[&turning]);
    assert!(!turning.is_default("view/spaceMouseLockHorizon", &json!("false")));
}

#[test]
fn a_yes_or_no_is_a_switch() {
    for key in [
        "assembly/jointNamesByType",
        "assembly/motionLinkNamesByType",
        "sketch/pointAlignment",
        "view/windowMenuBar",
        "view/pointerWarnings/on",
        "view/lights/main/on",
        "view/spaceMouse",
        "view/spaceMouseLockRotation",
        "mouseGestures/enabled",
        "print_analysis/overhang",
    ] {
        let rule = synced_rule(key).expect(key);
        assert_eq!(encode(rule, &json!("false")), Some(json!(false)), "{key}");
        assert_eq!(encode(rule, &json!("true")), Some(json!(true)), "{key}");
        assert_eq!(
            decode(rule, &json!(true), &Value::Null),
            Some(json!("true"))
        );
    }
    // A text an earlier MitCad wrote for one is the same switch.
    let categories = default_categories();
    let earlier = map(json!({"assembly/jointNamesByType": "false"}));
    let read = for_platform(&earlier, &categories, "linux", &[]);
    assert_eq!(
        read.values,
        values(json!({"assembly/jointNamesByType": false}))
    );
    // What a group holds besides goes and comes back as it was written.
    let rule = synced_rule("view/lights/main/color").expect("a group");
    for text in ["#ffffff", "-45", "0.5", "1e3", "007", "1.50", "auto", ""] {
        let sent = encode(rule, &json!(text)).expect("a value");
        assert_eq!(decode(rule, &sent, &Value::Null), Some(json!(text)));
    }
    // A list of one entry reads back as a text.
    assert_eq!(encode(rule, &json!(["tx"])), encode(rule, &json!("tx")));
}

#[test]
fn the_table_of_defaults_is_sound() {
    let mut seen = BTreeSet::new();
    for (key, value, platform) in defaults() {
        assert!(seen.insert((key, platform)), "{key} stands twice");
        assert!(["", "linux", "windows", "macos"].contains(&platform));
        let rule = synced_rule(key).unwrap_or_else(|| panic!("{key} is not synced"));
        let read = encode(rule, &json!(value)).expect("a value");
        if rule.kind == Kind::Switch {
            assert!(read.is_boolean(), "{key}: {value} is no switch");
        }
        let on = if platform.is_empty() {
            "linux"
        } else {
            platform
        };
        assert_eq!(default_of(key, on), Some(value), "{key}");
    }
    assert!(seen.len() > 200, "only {} defaults", seen.len());
}

#[test]
fn only_synced_settings_of_the_chosen_categories_leave_the_computer() {
    let stored = map(json!({
        "appearance/theme": "dark", "sketch/fitOnEdit": "true",
        "mainWindow/geometry": "bytes", "chat/api/codex/url": "https://key@host",
        "live/brokers/1/address": "mqtt://user:word@host", "textures/folders": ["/home/me"],
        "projects/panel": "true", "some/newKey": "1",
    }));
    let sent = from_app(&stored, &default_categories());
    assert_eq!(
        sent,
        values(json!({"appearance/theme": "dark", "sketch/fitOnEdit": true}))
    );
    let sent = from_app(&stored, &["sketch".to_owned(), "layout".to_owned()]);
    assert_eq!(
        sent,
        values(json!({"sketch/fitOnEdit": true, "projects/panel": true}))
    );
}

#[test]
fn library_sources_are_shared_without_folders_and_signed_addresses() {
    for shared in [
        "https://example.org/parts.git",
        "ssh://git@example.org/parts",
        "git@example.org:parts.git",
    ] {
        assert!(is_shared_source(shared), "{shared}");
    }
    for own in [
        "/home/ada/parts",
        "C:\\parts",
        "C:/parts",
        "../parts",
        "file:///home/ada/parts",
        "https://ada:word@example.org/parts",
        "https://token@example.org/parts",
        "https://example.org/parts?token=1",
        "ssh://ada:word@example.org/parts",
        "",
    ] {
        assert!(!is_shared_source(own), "{own}");
    }
    let rule = synced_rule("libraries/sources").expect("the sources");
    let here = json!(
        r#"[{"url":"https://example.org/parts.git","enabled":true,"note":"mine"},{"url":"/home/ada/parts"}]"#
    );
    let sent = encode(rule, &here).expect("a value");
    let read = |value: &Value| -> Value {
        serde_json::from_str(value.as_str().expect("a text")).expect("a list")
    };
    assert_eq!(
        read(&sent),
        json!([{"url": "https://example.org/parts.git", "enabled": true}])
    );
    // The profile's come, this computer's own folder stays.
    let taken = decode(
        rule,
        &json!(r#"[{"url":"https://example.org/more"}]"#),
        &here,
    )
    .expect("a value");
    assert_eq!(
        taken,
        json!(r#"[{"url":"https://example.org/more"},{"url":"/home/ada/parts"}]"#)
    );
    assert_eq!(encode(rule, &Value::Null), Some(Value::Null));
}

#[test]
fn a_platform_uses_its_own_shortcut_and_leaves_what_it_cannot() {
    let effective = map(json!({
        "shortcuts/a": "Ctrl+M", "shortcuts/b": "Meta+B", "shortcuts/c": "C",
        "platform/macos/shortcuts/a": "Ctrl+Shift+M", "platform/linux/shortcuts/c": "L",
        "some/newKey": 1, "chat/agent": "codex",
    }));
    let categories = default_categories();
    let on = |platform: &str| for_platform(&effective, &categories, platform, &[]);
    let mac = on("macos");
    assert_eq!(
        mac.values,
        values(json!({"shortcuts/a": "Ctrl+Shift+M", "shortcuts/b": "Meta+B", "shortcuts/c": "C"}))
    );
    let windows = on("windows");
    assert_eq!(
        windows.values,
        values(json!({"shortcuts/a": "Ctrl+M", "shortcuts/c": "C"}))
    );
    assert_eq!(windows.not_here, BTreeSet::from(["shortcuts/b".to_owned()]));
    assert_eq!(on("linux").values["shortcuts/c"], "L");
    // No override of a locked key.
    let locked = for_platform(
        &effective,
        &categories,
        "linux",
        &["shortcuts/*".to_owned()],
    );
    assert_eq!(locked.values["shortcuts/c"], "C");
}

#[test]
fn a_document_keeps_what_this_mitcad_does_not_know() {
    let categories = vec!["view".to_owned(), "shortcuts".to_owned()];
    let document = json!({
        "note": "kept",
        "values": {"view/grid": true, "some/newKey": 7, "sketch/fitOnEdit": true,
                   "chat/agent": "codex", "units/temperature": "c"},
        "meta": {"some/newKey": {"label": "A newer setting"}},
        "files": [{"path": "materials/pla.json", "sha256": "0", "size": 1}],
    });
    let writing = Writing {
        platform: "windows",
        categories: &categories,
        for_platform: BTreeSet::from(["shortcuts/b".to_owned()]),
        ..Writing::default()
    };
    let push = values(json!({
        "view/grid": null, "view/orbitSpeed": 2, "shortcuts/b": "B",
        // Whatever a caller asks, these never get in.
        "chat/agent": "claude", "mainWindow/geometry": "bytes",
    }));
    let out = edited(document, &push, &Values::new(), &writing);
    assert_eq!(
        out["values"],
        json!({"some/newKey": 7, "view/orbitSpeed": 2, "platform/windows/shortcuts/b": "B"})
    );
    assert_eq!(out["note"], "kept");
    assert_eq!(out["meta"]["some/newKey"]["label"], "A newer setting");
    assert_eq!(out["meta"]["view/orbitSpeed"]["label"], "Orbit speed");
    // Its category is off.
    assert_eq!(out["files"], json!([]));
    // Over an organization's profile the default is said.
    let based = Writing {
        based: true,
        ..writing
    };
    let out = edited(
        json!({}),
        &values(json!({"view/grid": null})),
        &Values::new(),
        &based,
    );
    assert_eq!(out["values"], json!({"view/grid": null}));
}

#[test]
fn the_history_says_what_changed() {
    let one = values(json!({"appearance/theme": "dark"}));
    assert_eq!(summary(&one, &Values::new(), None), "Theme changed");
    let labels = map(json!({"shortcuts/inspect.measure": "Shortcut for Measure"}));
    let shortcut = values(json!({"shortcuts/inspect.measure": "M"}));
    assert_eq!(
        summary(&shortcut, &Values::new(), Some(&labels)),
        "Shortcut for Measure changed"
    );
    let two = values(json!({"appearance/theme": "dark", "view/grid": true}));
    assert_eq!(summary(&two, &Values::new(), None), "2 settings changed");
}

#[test]
fn an_organizations_values_stand_under_ones_own_and_its_locks_over_them() {
    let under = Effective {
        profile: Profile {
            id: "org".to_owned(),
            name: "Example standard".to_owned(),
            locked_keys: vec!["units/*".to_owned()],
            ..Profile::default()
        },
        values: map(json!({"units/newDesigns": "mm", "view/grid": true})),
        ..Effective::default()
    };
    let own = json!({"values": {"units/newDesigns": "in", "view/grid": false}});
    let out = resolve(&own, "mine", Some(&under));
    assert_eq!(
        out.values,
        map(json!({"units/newDesigns": "mm", "view/grid": false}))
    );
    assert_eq!(out.locked_keys, ["units/*"]);
    let alone = resolve(&own, "mine", None);
    assert_eq!(alone.values["units/newDesigns"], "in");
    assert!(alone.locked_keys.is_empty());
}
