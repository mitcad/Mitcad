// SPDX-License-Identifier: MIT
//! A mount dissolved into separate features (mitcad#4578), with the mock
//! kernel: the timeline's mount cell asks first and then runs
//! `build_mount_dissolve` before a feature of the mount is edited on its
//! own.
//!
//! - `build_mounts` names what the timeline's cell stands for: the joint,
//!   the points and holes, and the hardware with each part's derived part
//!   and joint;
//! - the dissolve drops the record: `build_mounts` lists nothing, every
//!   feature the mount made is still there and builds, the screws keep
//!   their own records, no longer added by the mount;
//! - a later `build_mount_edit` of the component is refused in words, and
//!   so is a second dissolve;
//! - one undo brings the mount back;
//! - a mount of a repeated set dissolves the whole set;
//! - `build_mount_remove` (the cell's Delete) removes the joint, points,
//!   holes and screws in one undo step and keeps the component where it
//!   was, unmounted.
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, the
//! face frame `base` there, as in the Mount Component tests of mitcad#4345.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A bracket with four hole frames of 5.5 mm (M5's clearance) 24 apart;
/// the active component again after.
fn bracket(doc: &mut Document<MockKernel>) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": "Bracket"})).unwrap();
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

/// The uids of the timeline's features.
fn timeline(doc: &Document<MockKernel>) -> Vec<String> {
    doc.state()
        .features
        .iter()
        .map(|f| f.uid.to_string())
        .collect()
}

/// `build_mount` of the bracket 100 from end A of the profile's x+ side,
/// drilled through, with `more` fields over it.
fn mount_fields(profile: &Value, made: ComponentUid, more: Value) -> Value {
    let mut fields = json!({"cmd": "build_mount", "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": 100.0, "from": "a"},
        "hole": {"kind": "drill", "depth": "through"}});
    if let (Some(into), Some(over)) = (fields.as_object_mut(), more.as_object()) {
        for (key, value) in over {
            into.insert(key.clone(), value.clone());
        }
    }
    fields
}

#[test]
fn a_dissolved_mount_keeps_its_features_and_is_no_longer_edited_as_a_mount() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    let screw = json!({"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                       "component": "screw6-seat"});
    let mounted = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            json!({"hardware": {"screw_part": screw, "length": 16}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let points = texts(&mounted["points"]);
    let holes = texts(&mounted["holes"]);
    let hardware = texts(&mounted["hardware"]);
    assert_eq!(points.len(), 4, "{mounted}");
    assert_eq!(holes.len(), 4, "{mounted}");
    assert_eq!(hardware.len(), 4, "{mounted}");
    let joint = mounted["joint"].as_str().unwrap().to_owned();

    // What the timeline's cell stands for: the hardware with its parts and
    // joints, besides the joint, points and holes.
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 1, "{mounts}");
    let entry = &mounts["mounts"][0];
    assert_eq!(entry["joint"], json!(joint), "{entry}");
    let listed = entry["hardware"].as_array().unwrap();
    assert_eq!(listed.len(), 4, "{entry}");
    let mut hardware_features: Vec<String> = Vec::new();
    for item in listed {
        assert!(
            hardware.contains(&item["component"].as_str().unwrap().to_owned()),
            "{item}"
        );
        assert!(item["name"].is_string(), "{item}");
        hardware_features.push(item["part"].as_str().expect("its derived part").to_owned());
        hardware_features.push(item["joint"].as_str().expect("its joint").to_owned());
    }
    assert!(entry["set"].is_null(), "no repeated set: {entry}");

    let before = timeline(&doc);
    let adds = texts(&entry["adds"]);
    let depth = doc.undo_depth();

    // Dissolved: the record gone, every feature kept.
    let dissolved = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": made.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        texts(&dissolved["dissolved"]),
        vec![made.to_string()],
        "{dissolved}"
    );
    let kept = texts(&dissolved["features"]);
    for feature in std::iter::once(&joint)
        .chain(&points)
        .chain(&holes)
        .chain(&hardware_features)
    {
        assert!(kept.contains(feature), "{feature} kept: {dissolved}");
    }
    assert_eq!(texts(&dissolved["hardware"]).len(), 4, "{dissolved}");
    assert_eq!(timeline(&doc), before, "the timeline is as it was");
    assert_eq!(
        query(&doc, json!({"query": "build_mounts"}))["count"],
        0,
        "no mount is listed"
    );
    assert!(
        doc.assembly()
            .component(made)
            .is_some_and(|c| c.build.is_none()),
        "the record is dropped"
    );
    for h in &hardware {
        let uid: ComponentUid = h.parse().unwrap();
        let record = doc
            .assembly()
            .component(uid)
            .and_then(|c| c.build.clone())
            .expect("the screw keeps its own record");
        assert!(record.added_by.is_none(), "{h} no longer the mount's");
    }
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");

    // Mount Component no longer edits it, in words; nor is it dissolved
    // twice.
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "at": {"offset": 250.0}}),
    )
    .unwrap_err();
    assert!(err.contains("no mounted component"), "{err}");
    assert!(
        !err.contains('{') && !err.contains("F1:"),
        "in words: {err}"
    );
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": made.to_string()}),
    )
    .unwrap_err();
    // One whole message per command, no verb as a value (mitcad#4616).
    assert!(
        err.contains("is not mounted by Mount Component: there is no mount to dissolve"),
        "{err}"
    );

    // One undo brings the mount back.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    let back = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(back["count"], 1, "{back}");
    assert_eq!(back["mounts"][0]["joint"], json!(joint), "{back}");
    assert_eq!(texts(&back["mounts"][0]["adds"]), adds, "{back}");
}

#[test]
fn a_mount_of_a_repeated_set_dissolves_the_whole_set() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    let answer = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            json!({"repeat": {"count": 3, "distance": 100}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let copies = texts(&answer["copies"]);
    assert_eq!(copies.len(), 3, "{answer}");
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 3, "{mounts}");
    // The copies name the set's lead.
    let second = mounts["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["component"] == json!(copies[1]))
        .cloned()
        .unwrap();
    assert_eq!(second["set"], json!(made.to_string()), "{second}");

    // A copy dissolved: the whole set.
    let dissolved = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": copies[1]}),
    )
    .unwrap();
    all_ok(&doc);
    let mut gone = texts(&dissolved["dissolved"]);
    gone.sort();
    let mut all = copies.clone();
    all.sort();
    assert_eq!(gone, all, "{dissolved}");
    assert_eq!(
        query(&doc, json!({"query": "build_mounts"}))["count"],
        0,
        "no mount is listed"
    );
}

/// Where the occurrences of `component` stand in the design: the
/// `components` query's `world` matrices, flattened, in the tree's order.
fn placed(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<f64> {
    fn walk(level: &Value, component: &str, out: &mut Vec<f64>) {
        for occurrence in level.as_array().into_iter().flatten() {
            if occurrence["component"] == json!(component) {
                flatten(&occurrence["world"], out);
            }
            walk(&occurrence["children"], component, out);
        }
    }
    fn flatten(value: &Value, out: &mut Vec<f64>) {
        match value {
            Value::Array(items) => items.iter().for_each(|v| flatten(v, out)),
            Value::Number(n) => out.push(n.as_f64().unwrap_or(f64::NAN)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(
        &query(doc, json!({"query": "components"}))["occurrences"],
        &component.to_string(),
        &mut out,
    );
    out
}

#[test]
fn a_removed_mount_takes_what_it_made_and_keeps_its_component_where_it_was() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    let before_mount = timeline(&doc);
    let screw = json!({"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                       "component": "screw6-seat"});
    let mounted = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            json!({"hardware": {"screw_part": screw, "length": 16}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let joint = mounted["joint"].as_str().unwrap().to_owned();
    let points = texts(&mounted["points"]);
    let holes = texts(&mounted["holes"]);
    let hardware = texts(&mounted["hardware"]);
    assert_eq!(hardware.len(), 4, "{mounted}");
    let at = placed(&doc, made);
    assert!(!at.is_empty(), "the bracket is placed");
    let depth = doc.undo_depth();

    let removed = command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": made.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        texts(&removed["unmounted"]),
        vec![made.to_string()],
        "{removed}"
    );
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    // The joint, the points, the holes cut into the profile and the
    // screws' features are gone; the timeline is as before the mount.
    let now = timeline(&doc);
    for feature in std::iter::once(&joint).chain(&points).chain(&holes) {
        assert!(!now.contains(feature), "{feature} removed: {removed}");
        assert!(
            texts(&removed["removed"]["features"]).contains(feature),
            "{feature} listed: {removed}"
        );
    }
    assert_eq!(now, before_mount, "nothing of the mount is left");
    for h in &hardware {
        let uid: ComponentUid = h.parse().unwrap();
        assert!(!doc.assembly().exists(uid), "the screw {h} is gone");
    }
    // The bracket stays where the mount put it, unmounted.
    assert!(doc.assembly().exists(made), "the bracket stays");
    assert!(
        doc.assembly()
            .component(made)
            .is_some_and(|c| c.build.is_none()),
        "no longer mounted"
    );
    let now_at = placed(&doc, made);
    assert_eq!(now_at.len(), at.len(), "its occurrences");
    for (now, was) in now_at.iter().zip(&at) {
        assert!((now - was).abs() < 1e-6, "where it was: {now_at:?} {at:?}");
    }
    assert_eq!(
        query(&doc, json!({"query": "build_mounts"}))["count"],
        0,
        "no mount is listed"
    );
    // Not removed twice, in words.
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": made.to_string()}),
    )
    .unwrap_err();
    // One whole message per command, no verb as a value (mitcad#4616).
    assert!(
        err.contains("is not mounted by Mount Component: there is no mount to remove"),
        "{err}"
    );

    // One undo brings the mount back with all it made.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    let back = query(&doc, json!({"query": "build_mounts"}));
    assert_eq!(back["count"], 1, "{back}");
    assert_eq!(back["mounts"][0]["joint"], json!(joint), "{back}");
    for h in &hardware {
        let uid: ComponentUid = h.parse().unwrap();
        assert!(doc.assembly().exists(uid), "the screw {h} is back");
    }
}
