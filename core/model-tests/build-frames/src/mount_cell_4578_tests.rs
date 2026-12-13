// SPDX-License-Identifier: MIT
//! What a mount's timeline cell holds besides the mount's own features
//! (mitcad#4578), with the mock kernel: `build_mounts` names per mount
//!
//! - `setup`: the mounted component's `mount:<frame>` joint origins, made
//!   before the mount (none of them left out, none of another component);
//! - `component_features` and `copied`: for a copy the mount made
//!   (`build_mount`'s `copy`, a repeat's further copies), the copy's own
//!   features, its setup apart; nothing for a component mounted itself;
//! - no feature in two mounts' lists, none of a mount's own features
//!   (joint, points, holes) among them; a setup with no mount in none;
//! - `build_mount_remove` of a copy's mount leaves the copy, its features
//!   and its setup in the design, in no mount's lists.
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, the
//! face frame `base` there and four hole frames, as in the Mount Component
//! tests of mitcad#4345.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A component with a plate and its mount setup (a face frame and four
/// hole frames of 5.5 mm); the active component again after.
fn bracket(doc: &mut Document<MockKernel>, name: &str) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    doc.add_feature(
        &def(json!({"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": "base", "kind": "face"}})),
        Some("mount:base"),
    )
    .unwrap();
    for (k, (x, y)) in [(-12.0, -12.0), (12.0, -12.0), (12.0, 12.0), (-12.0, 12.0)]
        .iter()
        .enumerate()
    {
        let hole = format!("hole_{}", k + 1);
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": 5.5}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

fn texts(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The uids of the features of `component` in timeline order, those named
/// `mount:…` (its setup) and the others.
fn features_of(doc: &Document<MockKernel>, component: &str) -> (Vec<String>, Vec<String>) {
    let component: ComponentUid = component.parse().unwrap();
    let mut setup = Vec::new();
    let mut other = Vec::new();
    for entry in &doc.state().features {
        if entry.component != component {
            continue;
        }
        if entry.name.starts_with("mount:") {
            setup.push(entry.uid.to_string());
        } else {
            other.push(entry.uid.to_string());
        }
    }
    (setup, other)
}

/// `build_mount`'s fields: the component `offset` from end A of the
/// profile's x+ side, drilled through.
fn mount_at(profile: &Value, component: &str, offset: f64) -> Value {
    json!({"cmd": "build_mount", "component": component,
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": "a"},
        "hole": {"kind": "drill", "depth": "through"}})
}

/// The `build_mounts` entry of `component`.
fn entry_of(mounts: &Value, component: &str) -> Value {
    mounts["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["component"] == json!(component))
        .cloned()
        .unwrap_or_else(|| panic!("{component} is listed: {mounts}"))
}

/// No feature in two mounts' cells, and none of a mount's own features
/// (joint, points, holes) among another's setup or copy features.
fn no_feature_twice(mounts: &Value) {
    let mut seen = BTreeSet::new();
    for entry in mounts["mounts"].as_array().unwrap() {
        let adds = texts(&entry["adds"]);
        let own = entry["joint"].as_str().map(str::to_owned);
        for feature in own
            .into_iter()
            .chain(adds.into_iter().filter(|a| a.starts_with('F')))
            .chain(texts(&entry["setup"]))
            .chain(texts(&entry["component_features"]))
        {
            assert!(seen.insert(feature.clone()), "{feature} once: {mounts}");
        }
    }
}

#[test]
fn a_mounts_cell_holds_its_components_setup_and_no_one_elses() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, "Bracket");
    // A second bracket with its setup, never mounted.
    let loose = bracket(&mut doc, "Spare");
    command(&mut doc, mount_at(&profile, &made.to_string(), 100.0)).unwrap();
    all_ok(&doc);

    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 1, "{mounts}");
    let entry = entry_of(&mounts, &made.to_string());
    let (setup, own) = features_of(&doc, &made.to_string());
    assert_eq!(setup.len(), 5, "the face frame and four hole frames");
    assert_eq!(texts(&entry["setup"]), setup, "its whole setup: {entry}");
    // Mounted itself: its plate is its own, not the mount's.
    assert!(
        texts(&entry["component_features"]).is_empty(),
        "no copy's features: {entry}"
    );
    assert_eq!(entry["copied"], json!(false), "{entry}");
    for feature in &own {
        assert!(!texts(&entry["setup"]).contains(feature), "{feature}");
    }
    // A setup with no mount is in no cell.
    let (spare_setup, _) = features_of(&doc, &loose.to_string());
    for feature in &spare_setup {
        assert!(!texts(&entry["setup"]).contains(feature), "{feature}");
    }
    no_feature_twice(&mounts);
}

#[test]
fn a_copys_cell_holds_the_copy_its_setup_and_a_delete_leaves_them_loose() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, "Bracket");
    command(&mut doc, mount_at(&profile, &made.to_string(), 100.0)).unwrap();
    // Shift+Mount's next side: a copy pasted and mounted.
    let mut fields = mount_at(&profile, &made.to_string(), 300.0);
    fields["copy"] = json!(true);
    let answer = command(&mut doc, fields).unwrap();
    all_ok(&doc);
    let copy = answer["component"].as_str().unwrap().to_owned();
    let lead = made.to_string();
    assert_ne!(copy, lead, "a new component: {answer}");

    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 2, "{mounts}");
    let original = entry_of(&mounts, &made.to_string());
    let (bracket_setup, _) = features_of(&doc, &made.to_string());
    assert_eq!(texts(&original["setup"]), bracket_setup, "{original}");
    assert_eq!(original["copied"], json!(false), "{original}");

    let entry = entry_of(&mounts, &copy);
    assert_eq!(entry["copied"], json!(true), "{entry}");
    let (copy_setup, copy_own) = features_of(&doc, &copy);
    assert_eq!(copy_setup.len(), 5, "the copy carries the setup");
    assert_eq!(
        texts(&entry["setup"]),
        copy_setup,
        "the copy's setup: {entry}"
    );
    assert!(!copy_own.is_empty(), "the copy's plate");
    assert_eq!(
        texts(&entry["component_features"]),
        copy_own,
        "the copy's own features: {entry}"
    );
    no_feature_twice(&mounts);

    // The cell's Delete: the copy and everything it carries stay, in no
    // mount's lists.
    command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": copy}),
    )
    .unwrap();
    all_ok(&doc);
    let copy_uid: ComponentUid = copy.parse().unwrap();
    assert!(doc.assembly().exists(copy_uid), "the copy stays");
    assert_eq!(
        features_of(&doc, &copy),
        (copy_setup, copy_own),
        "its features and setup stay"
    );
    let after = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(after["count"], 1, "{after}");
    assert!(
        texts(&after["mounts"][0]["component_features"]).is_empty(),
        "{after}"
    );
    assert_eq!(texts(&after["mounts"][0]["setup"]), bracket_setup);
}

#[test]
fn a_repeats_copies_hold_their_own_features_and_setup() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, "Bracket");
    let mut fields = mount_at(&profile, &made.to_string(), 100.0);
    fields["repeat"] = json!({"count": 3, "distance": 100});
    let answer = command(&mut doc, fields).unwrap();
    all_ok(&doc);
    let copies = texts(&answer["copies"]);
    assert_eq!(copies.len(), 3, "{answer}");
    let lead = made.to_string();

    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 3, "{mounts}");
    for component in &copies {
        let entry = entry_of(&mounts, component);
        let (setup, own) = features_of(&doc, component);
        assert_eq!(texts(&entry["setup"]), setup, "{entry}");
        if *component == lead {
            assert_eq!(entry["copied"], json!(false), "the lead: {entry}");
            assert!(texts(&entry["component_features"]).is_empty(), "{entry}");
        } else {
            assert_eq!(entry["copied"], json!(true), "a copy: {entry}");
            assert_eq!(texts(&entry["component_features"]), own, "{entry}");
        }
    }
    no_feature_twice(&mounts);
}
