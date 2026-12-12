// SPDX-License-Identifier: MIT
//! Build's Mount Component (mitcad#4345), with the mock kernel: any
//! component of the design put on a profile's side by its mount setup (a
//! `face` frame and `hole` frames with their diameters), its holes cut
//! into the profile at linked points, optionally with screws.
//!
//! The component here is a bracket of its own: a plate 40 x 40 x 4 on XY
//! lying on its underside, its face frame `base` there (z out of it) and
//! four hole frames of 5.5 mm (M5's ISO 273 clearance) 12 mm from its
//! middle each way. The profile is a 40 x 40 one along +Z from the origin
//! (end A at z = 0), its side x+ at x = 20. Mounted 100 mm from end A, the
//! bracket's near face is at z = 100 and its holes at z = 108 and 132,
//! y = ±12 on the side's plane:
//!
//! - the mount makes the joint, a linked point and a Hole per hole in the
//!   profile's component (after the joint), a record of role `mounted`
//!   that owns them, and the Cut List lists the four holes on the side;
//! - a Tapped mount cuts M5 holes at M5's tap drill;
//! - an edit of its offset moves the points and keeps the holes' uids;
//! - Remove takes its holes and points with it and keeps the profile;
//! - a repeat makes each copy its own component with its own holes, and
//!   removing one copy removes only its holes;
//! - Replace with a bracket of 6.6 mm holes edits the holes in place (same
//!   uids, M6's clearance); with a component without a mount setup it is
//!   refused and nothing changes;
//! - screws of a given part go in every hole, added by the bracket;
//! - the screw size and length rules, and a component without bodies or a
//!   mount setup refused in words.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::{screw_length, screw_size_for};
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A bracket component in the active component: a plate 40 x 40 x 4 on
/// XY, its face frame `base` on its underside (z -Z) and hole frames of
/// `diameter` at (±12, ±12); without `frames` no mount setup. The active
/// component again after.
fn bracket(
    doc: &mut Document<MockKernel>,
    name: &str,
    diameter: f64,
    frames: bool,
) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    if frames {
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                        "mount": {"name": "base", "kind": "face"}})),
            Some("mount:base"),
        )
        .unwrap();
        for (k, (x, y)) in [(-12, -12), (12, -12), (12, 12), (-12, 12)]
            .into_iter()
            .enumerate()
        {
            let hole = format!("hole_{}", k + 1);
            doc.add_feature(
                &def(json!({"type": "joint_origin",
                            "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1],
                                         "x_axis": [1, 0, 0]},
                            "mount": {"name": hole, "kind": "hole", "diameter": diameter}})),
                Some(&format!("mount:{hole}")),
            )
            .unwrap();
        }
    }
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

/// A design with a 40 mm profile along +Z from the origin, 1000 long, and
/// a bracket: the profile's answer and the bracket.
fn setup(diameter: f64) -> (Document<MockKernel>, Value, ComponentUid) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, "Bracket", diameter, true);
    (doc, profile, made)
}

/// The mount's fields: the bracket on the profile's x+ side, `offset`
/// from end A, with `hole` and more fields.
fn mount_fields(profile: &Value, made: ComponentUid, offset: f64, more: Value) -> Value {
    let mut fields = json!({
        "cmd": "build_mount",
        "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": "a"},
        "hole": {"kind": "drill", "depth": "through"},
    });
    if let (Some(into), Some(over)) = (fields.as_object_mut(), more.as_object()) {
        for (k, v) in over {
            into.insert(k.clone(), v.clone());
        }
    }
    fields
}

fn uid(value: &Value) -> FeatureUid {
    value.as_str().unwrap().parse().unwrap()
}

fn uids(value: &Value) -> Vec<FeatureUid> {
    value.as_array().unwrap().iter().map(uid).collect()
}

/// A feature's definition as the api gives it.
fn feature_def(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    let answer = query(doc, json!({"query": "feature", "uid": feature.to_string()}));
    answer["def"].clone()
}

/// A definition's value: a number, or its parameter's value.
fn number(doc: &Document<MockKernel>, value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(name) => {
            let id = doc.parameters().find(name).unwrap();
            doc.parameters().value(id).unwrap()
        }
        other => panic!("no value: {other}"),
    }
}

/// The points' places in the profile's coordinates, sorted.
fn point_places(doc: &Document<MockKernel>, points: &[FeatureUid]) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = points
        .iter()
        .map(|p| match doc.datum(*p) {
            Some(mitcad_model::datum::Datum::Point(point)) => point.point,
            other => panic!("{p} is no point: {other:?}"),
        })
        .collect();
    out.sort_by(|a, b| {
        a.iter()
            .zip(b)
            .map(|(x, y)| x.total_cmp(y))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// The places the four holes go at with the bracket's near face `near`
/// from end A, sorted as [`point_places`] sorts.
fn expected_places(near: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for y in [-12.0, 12.0] {
        for z in [near + 8.0, near + 32.0] {
            out.push([20.0, y, z]);
        }
    }
    out.sort_by(|a, b| {
        a.iter()
            .zip(b)
            .map(|(x, y)| x.total_cmp(y))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn same_places(a: &[[f64; 3]], b: &[[f64; 3]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (0..3).all(|i| (p[i] - q[i]).abs() < EPS))
}

#[test]
fn a_bracket_mounted_on_a_side_gets_four_linked_holes_in_the_profile() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    all_ok(&doc);
    let points = uids(&answer["points"]);
    let holes = uids(&answer["holes"]);
    assert_eq!(points.len(), 4, "{answer}");
    assert_eq!(holes.len(), 4, "{answer}");
    // In the profile's component, after the joint: joint, points, holes.
    let profile_component = component(&profile);
    let joint = uid(&answer["joint"]);
    let position = |f: FeatureUid| doc.state().position(f).unwrap();
    for f in points.iter().chain(&holes) {
        assert_eq!(doc.feature(*f).unwrap().component, profile_component);
        assert!(position(*f) > position(joint));
    }
    assert!(
        points
            .iter()
            .all(|p| holes.iter().all(|h| position(*p) < position(*h)))
    );
    // The points read the bracket's hole frames where it is.
    assert!(
        same_places(&point_places(&doc, &points), &expected_places(100.0)),
        "{:?}",
        point_places(&doc, &points)
    );
    // Each hole: at its point on the profile's side frame, M5's clearance,
    // through the profile.
    for h in &holes {
        let d = feature_def(&doc, *h);
        assert_eq!(d["type"], "hole", "{d}");
        assert_eq!(d["placement"]["type"], "at", "{d}");
        let plane = d["placement"]["at"]["plane"]["mount"].as_str().unwrap();
        assert!(plane.contains("mount(slot_x+_1)"), "{d}");
        assert!((number(&doc, &d["diameter"]) - 5.5).abs() < EPS, "{d}");
        assert_eq!(d["extent"]["type"], "through_all", "{d}");
    }
    // The record owns them.
    let record = doc
        .assembly()
        .component(made)
        .and_then(|c| c.build.clone())
        .unwrap();
    assert_eq!(record.role.as_str(), "mounted");
    assert_eq!(record.adds.len(), 8);
    assert_eq!(record.joint, Some(joint));
    let mount = record.mount.unwrap();
    assert_eq!(mount["side"], "slot_x+_1", "{mount}");
    assert_eq!(mount["at"]["from"], "a", "{mount}");
    // The Cut List lists the four holes on the side, the points are no
    // features of the profile's own.
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let row = &list["rows"][0];
    let machining = row["machining"].as_array().unwrap();
    assert_eq!(machining.len(), 4, "{list}");
    assert!(
        machining
            .iter()
            .all(|m| m["at"] == "slot_x+_1" && (m["diameter"].as_f64().unwrap() - 5.5).abs() < EPS),
        "{list}"
    );
    assert_eq!(row["features"], 0, "{list}");
}

#[test]
fn a_tapped_mount_cuts_the_screw_size_at_its_tap_drill() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            100.0,
            json!({"hole": {"kind": "tapped", "depth": "distance", "distance": 10}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let bore = mitcad_model::features::hole_sizes::thread_bore(
        mitcad_model::features::thread_table::ThreadStandard::IsoMetric,
        "M5",
    )
    .unwrap();
    for h in uids(&answer["holes"]) {
        let d = feature_def(&doc, h);
        assert_eq!(d["thread"]["designation"], "M5", "{d}");
        assert!((number(&doc, &d["diameter"]) - bore).abs() < EPS, "{d}");
        assert_eq!(d["extent"]["type"], "distance", "{d}");
    }
}

#[test]
fn the_preview_names_the_side_the_holes_and_their_kind() {
    let (doc, profile, made) = setup(5.5);
    let mut fields = mount_fields(&profile, made, 100.0, json!({}));
    fields.as_object_mut().unwrap().remove("cmd");
    fields["query"] = json!("build_mount_preview");
    let preview = query(&doc, fields);
    assert_eq!(preview["side"], "slot_x+_1", "{preview}");
    let holes = preview["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 4, "{preview}");
    assert!(
        holes
            .iter()
            .all(|h| h["kind"] == "drill" && h["size"] == "M5"),
        "{preview}"
    );
    // Nothing changed.
    assert!(doc.assembly().component(made).unwrap().build.is_none());
}

#[test]
fn an_edit_of_the_offset_moves_the_holes_and_keeps_them() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let holes = uids(&answer["holes"]);
    let points = uids(&answer["points"]);
    let edited = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": made.to_string(),
               "at": {"offset": 200.0, "from": "a"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(uids(&edited["holes"]), holes, "{edited}");
    assert_eq!(uids(&edited["points"]), points, "{edited}");
    assert!(
        same_places(&point_places(&doc, &points), &expected_places(200.0)),
        "{:?}",
        point_places(&doc, &points)
    );
}

#[test]
fn remove_takes_the_holes_and_points_and_keeps_the_profile() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let mine: Vec<FeatureUid> = uids(&answer["points"])
        .into_iter()
        .chain(uids(&answer["holes"]))
        .collect();
    command(
        &mut doc,
        json!({"cmd": "build_remove", "component": made.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    for f in mine {
        assert!(doc.state().position(f).is_none(), "{f} stays");
    }
    assert!(doc.assembly().exists(component(&profile)));
    assert!(!doc.assembly().exists(made));
}

#[test]
fn a_repeat_gives_each_copy_its_own_holes() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            100.0,
            json!({"repeat": {"count": 3, "distance": 100}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let copies: Vec<ComponentUid> = answer["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(copies.len(), 3, "{answer}");
    assert_eq!(copies.iter().collect::<BTreeSet<_>>().len(), 3);
    let mut all_holes = BTreeSet::new();
    for (k, c) in copies.iter().enumerate() {
        let record = doc
            .assembly()
            .component(*c)
            .and_then(|d| d.build.clone())
            .unwrap();
        assert_eq!(record.role.as_str(), "mounted");
        assert_eq!(record.adds.len(), 8, "copy {k}");
        let points: Vec<FeatureUid> = record
            .adds
            .iter()
            .filter_map(|i| match i {
                mitcad_model_build::BuildItem::Feature(f)
                    if feature_def(&doc, *f)["type"] == "construction_point" =>
                {
                    Some(*f)
                }
                _ => None,
            })
            .collect();
        assert!(
            same_places(
                &point_places(&doc, &points),
                &expected_places(100.0 + 100.0 * k as f64)
            ),
            "copy {k}: {:?}",
            point_places(&doc, &points)
        );
        for item in &record.adds {
            if let mitcad_model_build::BuildItem::Feature(f) = item {
                assert!(all_holes.insert(*f), "{f} is shared");
            }
        }
    }
    // Removing the middle copy removes its holes only.
    let middle = copies[1];
    let its: Vec<FeatureUid> = doc
        .assembly()
        .component(middle)
        .and_then(|d| d.build.clone())
        .unwrap()
        .adds
        .iter()
        .filter_map(|i| match i {
            mitcad_model_build::BuildItem::Feature(f) => Some(*f),
            mitcad_model_build::BuildItem::Component(_) => None,
        })
        .collect();
    command(
        &mut doc,
        json!({"cmd": "build_remove", "component": middle.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    for f in &all_holes {
        assert_eq!(doc.state().position(*f).is_some(), !its.contains(f), "{f}");
    }
}

#[test]
fn replace_with_another_hole_size_edits_the_holes_in_place() {
    let (mut doc, profile, made) = setup(5.5);
    let answer = command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let holes = uids(&answer["holes"]);
    let bigger = bracket(&mut doc, "Bracket M6", 6.6, true);
    let occurrence = doc
        .assembly()
        .occurrences_of(made)
        .next()
        .map(|o| o.uid)
        .unwrap();
    let replaced = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": bigger.to_string(), "all": true}),
    )
    .unwrap();
    all_ok(&doc);
    let record = doc
        .assembly()
        .component(bigger)
        .and_then(|c| c.build.clone())
        .unwrap_or_else(|| panic!("the record moved: {replaced}"));
    assert_eq!(record.role.as_str(), "mounted");
    let now: Vec<FeatureUid> = record
        .adds
        .iter()
        .filter_map(|i| match i {
            mitcad_model_build::BuildItem::Feature(f)
                if feature_def(&doc, *f)["type"] == "hole" =>
            {
                Some(*f)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        now.iter().collect::<BTreeSet<_>>(),
        holes.iter().collect::<BTreeSet<_>>()
    );
    for h in &holes {
        let d = feature_def(&doc, *h);
        assert!((number(&doc, &d["diameter"]) - 6.6).abs() < EPS, "{d}");
    }
}

#[test]
fn replace_with_a_component_without_setup_is_refused() {
    let (mut doc, profile, made) = setup(5.5);
    command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let plain = bracket(&mut doc, "Plain", 5.5, false);
    let occurrence = doc
        .assembly()
        .occurrences_of(made)
        .next()
        .map(|o| o.uid)
        .unwrap();
    let before = doc.to_json();
    let error = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": plain.to_string(), "all": true}),
    )
    .unwrap_err();
    assert!(error.contains("no mount setup"), "{error}");
    assert_eq!(doc.to_json(), before);
}

#[test]
fn screws_of_a_given_part_go_in_every_hole() {
    let (mut doc, profile, made) = setup(5.5);
    let screw = json!({"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                       "component": "screw6-seat"});
    let answer = command(
        &mut doc,
        mount_fields(
            &profile,
            made,
            100.0,
            json!({"hardware": {"screw_part": screw, "length": 16}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let hardware = answer["hardware"].as_array().unwrap();
    assert_eq!(hardware.len(), 4, "{answer}");
    for c in hardware {
        let c: ComponentUid = c.as_str().unwrap().parse().unwrap();
        let record = doc
            .assembly()
            .component(c)
            .and_then(|d| d.build.clone())
            .unwrap();
        assert_eq!(record.added_by, Some(made));
    }
}

#[test]
fn a_component_without_bodies_or_setup_is_refused_in_words() {
    let (mut doc, profile, made) = setup(5.5);
    let _ = made;
    let plain = bracket(&mut doc, "Plain", 5.5, false);
    let error = command(&mut doc, mount_fields(&profile, plain, 100.0, json!({}))).unwrap_err();
    assert!(error.contains("no mount setup"), "{error}");
    let host = doc.active_component();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Empty"}),
    )
    .unwrap();
    let empty = doc.active_component();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": host.to_string()}),
    )
    .unwrap();
    let error = command(&mut doc, mount_fields(&profile, empty, 100.0, json!({}))).unwrap_err();
    assert!(error.contains("no bodies"), "{error}");
}

#[test]
fn the_screw_size_and_length_follow_the_hole() {
    assert_eq!(screw_size_for(5.5).unwrap().size, "M5");
    assert_eq!(screw_size_for(6.6).unwrap().size, "M6");
    assert_eq!(screw_size_for(9.0).unwrap().size, "M8");
    // A 4 mm plate, a 1 mm washer and 1.5 d of an M5 thread: 12.5, so 16.
    assert_eq!(screw_length(4.0 + 1.0 + 7.5), Some(16.0));
    assert_eq!(screw_length(20.0), Some(20.0));
}
