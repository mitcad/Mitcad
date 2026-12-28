// SPDX-License-Identifier: MIT
//! A mount edited later from its features (mitcad#4533, item 22), with the
//! mock kernel: Mount Component's panel opens on any feature a mount made
//! and loads the mount from `build_mounts`, previews the change and runs
//! `build_mount_edit` with what it holds.
//!
//! - `build_mounts` names what the mount made: the component's occurrence
//!   in the Build host, its joint, its points and holes;
//! - its `mount` loads back what the mount wrote (from, offset, the side
//!   frame, the holes' kind and depth);
//! - `build_mount_preview` of the mounted component with those fields and
//!   another offset previews it there (not refused as mounted already),
//!   while `build_mount` still refuses it;
//! - `build_mount_edit` with the panel's fields moves it, its points and
//!   holes edited in place (the same uids).
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, the
//! face frame `base` there, as in the Mount Component tests of mitcad#4345.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::BuildItem;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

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

/// The lowest of a mount's points along the profile (its z), in the
/// profile's coordinates: the bracket's near face is 8 below it.
fn lowest(doc: &Document<MockKernel>, points: &[String]) -> f64 {
    points
        .iter()
        .map(|p| {
            let uid: FeatureUid = p.parse().unwrap();
            match doc.datum(uid) {
                Some(mitcad_model::datum::Datum::Point(point)) => point.point[2],
                other => panic!("{p} is no point: {other:?}"),
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// The entry of `build_mounts` for `component`.
fn mount_entry(doc: &Document<MockKernel>, component: ComponentUid) -> Value {
    query(doc, json!({"query": "build_mounts"}))["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["component"] == json!(component.to_string()))
        .cloned()
        .expect("the mounted component is listed")
}

/// The fields Mount Component's panel sends when it edits the mount: the
/// record's `at` (its occurrence and side) with the offset changed, the
/// side frame, the rest of the record as loaded.
fn panel_fields(record: &Value, offset: f64) -> Value {
    let mut at = record["at"].clone();
    at["offset"] = json!(offset);
    json!({
        "at": at,
        "side": record["side"],
        "across": record.get("across").cloned().unwrap_or(Value::Null),
        "rotate": record.get("rotate").cloned().unwrap_or(Value::Null),
        "flip": record.get("flip").cloned().unwrap_or(json!(false)),
        "hole": record["hole"],
        "hardware": record.get("hardware").cloned().unwrap_or(Value::Null),
    })
}

#[test]
fn a_mount_loads_back_from_its_record_and_is_edited_in_place() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    let mounted = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 100.0, "from": "a"},
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    all_ok(&doc);
    let points = texts(&mounted["points"]);
    let holes = texts(&mounted["holes"]);
    assert_eq!(points.len(), 4, "{mounted}");
    assert_eq!(holes.len(), 4, "{mounted}");
    assert!(
        (lowest(&doc, &points) - 8.0 - 100.0).abs() < EPS,
        "mounted 100 from end A"
    );

    // What the mount made, as the panel finds a double-clicked feature's
    // mount: the joint, every point and hole, the occurrence.
    let entry = mount_entry(&doc, made);
    assert_eq!(entry["joint"], mounted["joint"], "{entry}");
    assert!(entry["occurrence"].is_string(), "{entry}");
    let adds = texts(&entry["adds"]);
    for feature in points.iter().chain(&holes) {
        assert!(adds.contains(feature), "{feature} in {entry}");
    }
    let record = doc
        .assembly()
        .component(made)
        .and_then(|c| c.build.clone())
        .unwrap();
    let recorded: Vec<String> = record
        .adds
        .iter()
        .filter_map(|i| match i {
            BuildItem::Feature(f) => Some(f.to_string()),
            BuildItem::Component(_) => None,
        })
        .collect();
    assert_eq!(adds, recorded, "the record's adds");

    // The record loads back what the mount wrote.
    let mount = &entry["mount"];
    assert_eq!(mount["at"]["from"], "a", "{mount}");
    assert_eq!(mount["at"]["offset"].as_f64(), Some(100.0), "{mount}");
    assert!(mount["side"].is_string(), "the side frame kept: {mount}");
    assert_eq!(mount["hole"]["kind"], "drill", "{mount}");
    assert_eq!(mount["hole"]["depth"], "through", "{mount}");
    assert!(mount.get("component").is_none(), "{mount}");

    // The panel's preview of the change: not refused as mounted already.
    let mut preview_query = panel_fields(mount, 250.0);
    preview_query["query"] = json!("build_mount_preview");
    preview_query["component"] = json!(made.to_string());
    for key in ["across", "rotate", "hardware"] {
        if preview_query[key].is_null() {
            preview_query.as_object_mut().unwrap().remove(key);
        }
    }
    let preview = query(&doc, preview_query);
    assert_eq!(
        preview["holes"].as_array().map(Vec::len),
        Some(4),
        "{preview}"
    );
    assert!(
        (preview["offset"].as_f64().unwrap() - 250.0).abs() < EPS,
        "{preview}"
    );
    assert!(preview["moved"].is_array(), "{preview}");
    // build_mount still refuses it.
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 300.0, "from": "a"}}),
    )
    .unwrap_err();
    assert!(err.contains("mounted already"), "{err}");

    // OK: the panel's fields as one build_mount_edit, the points and holes
    // edited in place.
    let mut edit = panel_fields(mount, 250.0);
    edit["cmd"] = json!("build_mount_edit");
    edit["component"] = json!(made.to_string());
    let edited = command(&mut doc, edit).unwrap();
    all_ok(&doc);
    assert_eq!(texts(&edited["points"]), points, "{edited}");
    assert_eq!(texts(&edited["holes"]), holes, "{edited}");
    assert!(
        (lowest(&doc, &points) - 8.0 - 250.0).abs() < EPS,
        "moved to 250 from end A"
    );
    let again = mount_entry(&doc, made);
    assert_eq!(
        again["mount"]["at"]["offset"].as_f64(),
        Some(250.0),
        "{again}"
    );
    assert_eq!(again["mount"]["side"], mount["side"], "{again}");
    assert_eq!(again["joint"], entry["joint"], "the same joint: {again}");

    // Screws in, then Screws off in the panel: its `hardware` null takes
    // them out (a field left out would keep them).
    let screwed = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "hardware": {"screw_part": {"library": "test-fasteners", "url": URL,
                                           "rev": "v1.0.0", "component": "screw6-seat"},
                            "length": 16}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&screwed["hardware"]).len(), 4, "{screwed}");
    let record = mount_entry(&doc, made)["mount"].clone();
    assert!(record["hardware"].is_object(), "{record}");
    let mut edit = panel_fields(&record, 250.0);
    edit["cmd"] = json!("build_mount_edit");
    edit["component"] = json!(made.to_string());
    edit["hardware"] = Value::Null;
    let unscrewed = command(&mut doc, edit).unwrap();
    all_ok(&doc);
    assert!(texts(&unscrewed["hardware"]).is_empty(), "{unscrewed}");
    let record = mount_entry(&doc, made)["mount"].clone();
    assert!(record.get("hardware").is_none(), "{record}");
    assert_eq!(texts(&unscrewed["holes"]), holes, "{unscrewed}");
}

/// Shift+Mount (mitcad#4533, item 27): Mount Component's panel stays open
/// on the component it mounted, and the next side mounts a new copy of it
/// (`copy`), with its mount setup and the same fields, each one undo step.
/// Without `copy` a mounted component is still refused.
#[test]
fn shift_mount_mounts_a_new_copy_on_each_next_side() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let made = bracket(&mut doc);
    let at = |offset: f64| {
        json!({"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": "a"})
    };
    let fields = |offset: f64| {
        json!({"cmd": "build_mount", "component": made.to_string(), "at": at(offset),
               "hole": {"kind": "drill", "depth": "through"}, "copy": true})
    };
    // The first Mount: the component itself, not mounted yet.
    let first_mount = command(&mut doc, fields(100.0)).unwrap();
    assert_eq!(
        first_mount["component"],
        json!(made.to_string()),
        "{first_mount}"
    );
    // The next sides: two new copies, each with its four holes.
    let mut mounted = vec![made.to_string()];
    for offset in [300.0, 500.0] {
        let answer = command(&mut doc, fields(offset)).unwrap();
        all_ok(&doc);
        let copy = answer["component"].as_str().unwrap().to_owned();
        assert!(!mounted.contains(&copy), "a new copy: {answer}");
        assert_eq!(texts(&answer["holes"]).len(), 4, "{answer}");
        assert!(
            (lowest(&doc, &texts(&answer["points"])) - 8.0 - offset).abs() < EPS,
            "the copy mounted {offset} from end A"
        );
        mounted.push(copy);
    }
    let listed = query(&doc, json!({"query": "build_mounts"}))["mounts"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(listed, 3, "three mounted brackets");
    // Without `copy`, the mounted component is refused as before.
    let mut again = fields(700.0);
    again.as_object_mut().unwrap().remove("copy");
    let refused = command(&mut doc, again).unwrap_err().to_string();
    assert!(refused.contains("mounted already"), "{refused}");
    // One undo takes back the last copy only, its paste and its mount.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    let listed = query(&doc, json!({"query": "build_mounts"}))["mounts"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(listed, 2, "the last copy undone in one step");
}

/// Shift+Mount in the edit of a repeated set (mitcad#7314): the panel's
/// fields as the set's record loads them mount a copy on another profile
/// (`copy`), then its own repeat with the screws, as a new mount does. The
/// source set keeps its record, features and screws through the copy, an
/// edit of the copy and the undo of both.
#[test]
fn a_repeated_set_is_copied_to_another_profile_and_the_source_stays() {
    let mut doc = design();
    let source = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let target = first(&mut doc, "p40", [300.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": source["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 100, "from": "a"},
               "rotate": "90 deg",
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 3, "distance": 120},
               "hardware": {"screw_part": {"library": "test-fasteners", "url": URL,
                                           "rev": "v1.0.0", "component": "screw6-seat"},
                            "length": 16}}),
    )
    .unwrap();
    all_ok(&doc);
    let entries = |doc: &Document<MockKernel>| -> Vec<Value> {
        query(doc, json!({"query": "build_mounts"}))["mounts"]
            .as_array()
            .unwrap()
            .clone()
    };
    // What a mount is made of: its record, joint, points, holes and screws.
    let kept = |entry: &Value| {
        ["component", "mount", "joint", "adds", "hardware", "set"].map(|k| entry[k].clone())
    };
    let before: Vec<_> = entries(&doc).iter().map(kept).collect();
    assert_eq!(before.len(), 3, "the source set");
    let unchanged = |doc: &Document<MockKernel>, when: &str| {
        let now: Vec<_> = entries(doc).iter().map(kept).collect();
        for entry in &before {
            assert!(now.contains(entry), "{when}: {entry:?} changed");
        }
    };

    // The copy: the record's fields on the other profile's side.
    let record = mount_entry(&doc, made)["mount"].clone();
    let copied = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(), "copy": true,
               "at": {"occurrence": target["occurrence"], "point": [320.0, 0.0, 500.0],
                      "offset": record["at"]["offset"], "from": "a"},
               "rotate": record["rotate"], "hole": record["hole"]}),
    )
    .unwrap();
    let lead: ComponentUid = copied["component"].as_str().unwrap().parse().unwrap();
    assert_ne!(lead, made, "{copied}");
    // The pasted component brings no set and no screws of the source's.
    let alone = mount_entry(&doc, lead);
    assert!(alone["set"].is_null(), "{alone}");
    assert!(alone["mount"].get("repeat").is_none(), "{alone}");
    let repeated = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": lead.to_string(),
               "repeat": record["repeat"], "hardware": record["hardware"]}),
    )
    .unwrap();
    all_ok(&doc);
    let set = texts(&repeated["copies"]);
    assert_eq!(set.len(), 3, "{repeated}");
    assert_eq!(set[0], lead.to_string(), "{repeated}");
    unchanged(&doc, "after the copy");
    assert_eq!(entries(&doc).len(), 6, "both sets");
    for (k, member) in set.iter().enumerate() {
        let entry = mount_entry(&doc, member.parse().unwrap());
        assert_eq!(
            entry["mount"]["at"]["offset"].as_f64(),
            Some(100.0 + 120.0 * k as f64),
            "{entry}"
        );
        assert_eq!(entry["mount"]["rotate"], record["rotate"], "{entry}");
        assert_eq!(entry["mount"]["hole"], record["hole"], "{entry}");
        assert!(entry["joint"].is_string(), "its own joint: {entry}");
        assert_eq!(
            entry["hardware"].as_array().unwrap().len(),
            4,
            "a screw in each hole: {entry}"
        );
        if k > 0 {
            assert_eq!(entry["set"], json!(lead.to_string()), "{entry}");
        }
    }

    // The copy edited, then all of it undone.
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": lead.to_string(),
               "repeat": {"count": 2, "distance": 200}}),
    )
    .unwrap();
    all_ok(&doc);
    unchanged(&doc, "after the copy's edit");
    assert_eq!(entries(&doc).len(), 5, "the copy's set of two");
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"})).unwrap();
    }
    all_ok(&doc);
    unchanged(&doc, "after the undo");
    assert_eq!(entries(&doc).len(), 3, "the source set alone");
}

/// The panel names a library screw that the design holds already by its
/// source, not by its library (mitcad#7314): the preview and the edit of
/// its mount, and a copy's screws, take it though its library gives the
/// screw no `build` block. A source the design has not is still refused.
#[test]
fn a_mount_takes_the_screw_the_design_holds_by_its_source() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let made = bracket(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 100, "from": "a"},
               "hole": {"kind": "drill", "depth": "through"},
               "hardware": {"screw_part": {"library": "test-fasteners", "url": URL,
                                           "rev": "v1.0.0", "component": "screw6-seat"},
                            "length": 16}}),
    )
    .unwrap();
    all_ok(&doc);
    // The design's sources, as the panel reads them.
    let screws = |doc: &Document<MockKernel>| -> Vec<Value> {
        query(doc, json!({"query": "library_parts"}))["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["source"].is_string() && p["library"]["component"] == "screw6-seat")
            .cloned()
            .collect()
    };
    let held = screws(&doc);
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0]["build"].is_null(), "no build block: {held:?}");
    let hardware = json!({"screw_part": {"source": held[0]["source"]}, "length": 16});

    // The preview of the edit, then the edit.
    let record = mount_entry(&doc, made)["mount"].clone();
    let fields = json!({"component": made.to_string(), "at": record["at"], "side": record["side"],
                        "hole": record["hole"], "hardware": hardware});
    let mut preview = fields.clone();
    preview["query"] = json!("build_mount_preview");
    let shown = query(&doc, preview);
    let shown_holes = shown["holes"].as_array().expect("a preview").clone();
    assert_eq!(shown_holes.len(), 4, "{shown}");
    for hole in &shown_holes {
        // The screw comes in one size, 12 long.
        assert_eq!(hole["screw_length"].as_f64(), Some(12.0), "{shown}");
    }
    let mut edit = fields;
    edit["cmd"] = json!("build_mount_edit");
    let edited = command(&mut doc, edit).unwrap();
    all_ok(&doc);
    assert_eq!(texts(&edited["hardware"]).len(), 4, "{edited}");

    // A copy with the same screws: one source for all of them.
    let copied = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(), "copy": true,
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 400, "from": "a"},
               "hole": record["hole"], "hardware": hardware}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&copied["hardware"]).len(), 4, "{copied}");
    assert_eq!(screws(&doc).len(), 1, "the one source used again");

    // A source that is not in the design.
    let refused = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "hardware": {"screw_part": {"source": "S99"}}}),
    )
    .unwrap_err();
    assert!(refused.contains("is not in the design"), "{refused}");
}
