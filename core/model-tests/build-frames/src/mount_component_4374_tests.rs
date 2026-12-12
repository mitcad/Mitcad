// SPDX-License-Identifier: MIT
//! Mount Component's follow-up (mitcad#4374), with the mock kernel:
//!
//! - a Slot nut hole with screws gets the slot nut of the profile's system
//!   from the component libraries, as a connector's library names its nut:
//!   a bracket with two 6.6 mm holes (M6's clearance) over the x+ slot of
//!   a B8 profile gets the test library's B8 T-nut in M6 under each, and
//!   on an I8 profile, for which the library has no nut, a warning in
//!   words and the screws alone;
//! - a repeated set is edited as one set (`build_mount_edit` with
//!   `repeat`): three brackets 100 apart become four 120 apart (the copies
//!   edited in place, one more made), then two (the others removed with
//!   their holes and points), and a copy's edit of the distance moves the
//!   whole set; the first mount keeps the count and distance.
//!
//! The brackets are plates 40 x 40 x 4 on XY lying on their underside,
//! the face frame `base` there (z out of it), as in the Mount Component
//! tests of mitcad#4345.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::BuildItem;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A bracket in the active component with hole frames of `diameter` at
/// `holes` (its x along the profile, its y across the side); the active
/// component again after.
fn bracket(doc: &mut Document<MockKernel>, diameter: f64, holes: &[(f64, f64)]) -> ComponentUid {
    named_bracket(doc, "Bracket", diameter, holes)
}

/// [`bracket`] named `name` (a design's components have names of their own).
fn named_bracket(
    doc: &mut Document<MockKernel>,
    name: &str,
    diameter: f64,
    holes: &[(f64, f64)],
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
    doc.add_feature(
        &def(json!({"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": "base", "kind": "face"}})),
        Some("mount:base"),
    )
    .unwrap();
    for (k, (x, y)) in holes.iter().enumerate() {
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
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

/// The fields of a mount on `profile`'s x+ side (at x = `side`), `offset`
/// from end A, with more fields over them.
fn mount_fields(profile: &Value, side: f64, made: ComponentUid, offset: f64, more: Value) -> Value {
    let mut fields = json!({
        "cmd": "build_mount",
        "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [side, 0.0, 500.0],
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

/// The screw every hole gets: the test fasteners' seated screw, 16 long.
fn screws() -> Value {
    json!({"screw_part": {"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                          "component": "screw6-seat"},
           "length": 16})
}

/// A definition's value: a number, or its parameter's value (a Hole keeps
/// its diameter as a parameter).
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

fn components(value: &Value) -> Vec<ComponentUid> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().parse().unwrap())
        .collect()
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

/// The Slot nut mount of a bracket with two 6.6 mm holes over the x+ slot
/// of the profile `id` (half its width `side`): the preview and the mount.
fn slot_nut_mount(id: &str, side: f64) -> (Document<MockKernel>, Value, Value) {
    let mut doc = design();
    let profile = first(&mut doc, id, [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc, 6.6, &[(-12.0, 0.0), (12.0, 0.0)]);
    let mut fields = mount_fields(
        &profile,
        side,
        made,
        100.0,
        json!({"hole": {"kind": "slot_nut"}, "hardware": screws()}),
    );
    fields.as_object_mut().unwrap().remove("cmd");
    let mut preview_query = fields.clone();
    preview_query["query"] = json!("build_mount_preview");
    let preview = query(&doc, preview_query);
    let mut mount = fields;
    mount["cmd"] = json!("build_mount");
    let answer = command(&mut doc, mount).unwrap();
    all_ok(&doc);
    (doc, preview, answer)
}

#[test]
fn a_slot_nut_hole_gets_the_slot_nut_of_the_profiles_system() {
    let (_doc, preview, answer) = slot_nut_mount("p30", 15.0);
    let holes = preview["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 2, "{preview}");
    for hole in holes {
        assert_eq!(hole["kind"], "slot_nut", "{hole}");
        assert_eq!(hole["size"], "M6", "{hole}");
        assert_eq!(hole["over_slot"], true, "{hole}");
        let hardware = texts(&hole["hardware"]);
        assert_eq!(hardware.len(), 2, "{hole}");
        assert!(
            hardware.iter().any(|h| h.contains("T-nut B8 M6")),
            "the B8 T-nut in M6: {hole}"
        );
    }
    assert!(
        !texts(&answer["warnings"])
            .iter()
            .any(|w| w.contains("slot nut")),
        "{answer}"
    );
    // A nut and a screw in each hole, no hole in the profile.
    assert_eq!(components(&answer["hardware"]).len(), 4, "{answer}");
    assert!(answer["holes"].as_array().unwrap().is_empty(), "{answer}");
}

#[test]
fn a_profile_whose_system_has_no_slot_nut_here_gets_the_screws_and_a_warning() {
    let (_doc, preview, answer) = slot_nut_mount("p40", 20.0);
    for hole in preview["holes"].as_array().unwrap() {
        assert_eq!(texts(&hole["hardware"]).len(), 1, "the screw alone: {hole}");
    }
    let warnings = texts(&answer["warnings"]);
    assert!(
        warnings.iter().any(|w| w.contains(
            "no slot nut of the profile's system in M6 is in the component libraries on this \
             computer"
        )),
        "{answer}"
    );
    assert_eq!(components(&answer["hardware"]).len(), 2, "{answer}");
}

/// A mounted component's linked points (the construction points it added).
fn points_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<FeatureUid> {
    let record = doc
        .assembly()
        .component(component)
        .and_then(|c| c.build.clone())
        .unwrap();
    record
        .adds
        .iter()
        .filter_map(|i| match i {
            BuildItem::Feature(f)
                if query(doc, json!({"query": "feature", "uid": f.to_string()}))["def"]["type"]
                    == "construction_point" =>
            {
                Some(*f)
            }
            _ => None,
        })
        .collect()
}

/// The lowest of a mount's points along the profile (its z), in the
/// profile's coordinates: the bracket's near face is 8 below it.
fn lowest(doc: &Document<MockKernel>, points: &[FeatureUid]) -> f64 {
    points
        .iter()
        .map(|p| match doc.datum(*p) {
            Some(mitcad_model::datum::Datum::Point(point)) => point.point[2],
            other => panic!("{p} is no point: {other:?}"),
        })
        .fold(f64::INFINITY, f64::min)
}

/// The features a mount added.
fn features_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<FeatureUid> {
    doc.assembly()
        .component(component)
        .and_then(|c| c.build.clone())
        .unwrap()
        .adds
        .iter()
        .filter_map(|i| match i {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .collect()
}

/// Each member of a set at its place: its near face `first` + k `step`
/// from end A, its own four points and holes.
fn assert_set(doc: &Document<MockKernel>, copies: &[ComponentUid], first: f64, step: f64) {
    let mut seen = BTreeSet::new();
    for (k, c) in copies.iter().enumerate() {
        let points = points_of(doc, *c);
        assert_eq!(points.len(), 4, "copy {k}");
        let near = lowest(doc, &points) - 8.0;
        assert!(
            (near - (first + step * k as f64)).abs() < EPS,
            "copy {k} at {near}"
        );
        for f in features_of(doc, *c) {
            assert!(seen.insert(f), "{f} is shared");
        }
    }
}

#[test]
fn a_repeated_set_is_edited_as_one_set() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(
        &mut doc,
        5.5,
        &[(-12.0, -12.0), (12.0, -12.0), (12.0, 12.0), (-12.0, 12.0)],
    );
    let answer = command(
        &mut doc,
        mount_fields(
            &profile,
            20.0,
            made,
            100.0,
            json!({"repeat": {"count": 3, "distance": 100}}),
        ),
    )
    .unwrap();
    all_ok(&doc);
    let three = components(&answer["copies"]);
    assert_eq!(three.len(), 3, "{answer}");
    assert_set(&doc, &three, 100.0, 100.0);
    // The first mount keeps the repeat.
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    let lead = mounts["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["component"] == json!(made.to_string()))
        .cloned()
        .unwrap();
    assert_eq!(lead["mount"]["repeat"]["count"], 3, "{lead}");

    // Four, 120 apart: the copies edited in place, one more.
    let kept: Vec<FeatureUid> = three.iter().flat_map(|c| features_of(&doc, *c)).collect();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 4, "distance": 120}}),
    )
    .unwrap();
    all_ok(&doc);
    let four = components(&answer["copies"]);
    assert_eq!(four.len(), 4, "{answer}");
    assert_eq!(&four[..3], &three[..], "the copies stay");
    assert_set(&doc, &four, 100.0, 120.0);
    for f in &kept {
        assert!(doc.state().position(*f).is_some(), "{f} kept");
    }

    // Two: the last two go with their holes and points.
    let gone: Vec<FeatureUid> = four[2..]
        .iter()
        .flat_map(|c| features_of(&doc, *c))
        .collect();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 2}}),
    )
    .unwrap();
    all_ok(&doc);
    let two = components(&answer["copies"]);
    assert_eq!(two, four[..2].to_vec(), "{answer}");
    assert_set(&doc, &two, 100.0, 120.0);
    for c in &four[2..] {
        assert!(!doc.assembly().exists(*c), "{c} removed");
    }
    for f in &gone {
        assert!(doc.state().position(*f).is_none(), "{f} removed");
    }

    // A copy's edit of the distance moves the whole set.
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": two[1].to_string(),
               "repeat": {"distance": 150}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(components(&answer["copies"]), two, "{answer}");
    assert_set(&doc, &two, 100.0, 150.0);
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    let lead = mounts["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["component"] == json!(made.to_string()))
        .cloned()
        .unwrap();
    assert_eq!(lead["mount"]["repeat"]["count"], 2, "{lead}");
    assert_eq!(
        lead["mount"]["repeat"]["distance"].as_f64(),
        Some(150.0),
        "{lead}"
    );

    // Refused in words, nothing changed.
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 0}}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("1 or more"), "{err}");
    assert_set(&doc, &two, 100.0, 150.0);
}

#[test]
fn replace_with_a_component_without_setup_can_be_set_up_afterwards() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(
        &mut doc,
        5.5,
        &[(-12.0, -12.0), (12.0, -12.0), (12.0, 12.0), (-12.0, 12.0)],
    );
    let mounted = command(
        &mut doc,
        mount_fields(&profile, 20.0, made, 100.0, json!({})),
    )
    .unwrap();
    all_ok(&doc);
    let holes: Vec<String> = texts(&mounted["holes"]);
    assert_eq!(holes.len(), 4, "{mounted}");
    // A plate with its face frame and no holes yet: no mount setup.
    let plain = named_bracket(&mut doc, "Plain", 6.6, &[]);
    let occurrence = doc
        .assembly()
        .occurrences_of(made)
        .next()
        .map(|o| o.uid)
        .unwrap();
    let answer = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": plain.to_string(), "all": true, "mount_setup": "later"}),
    )
    .unwrap();
    assert_eq!(answer["mount_setup_needed"], true, "{answer}");
    assert!(
        texts(&answer["warnings"])
            .iter()
            .any(|w| w.contains("has no mount setup yet")),
        "{answer}"
    );
    let record = doc
        .assembly()
        .component(plain)
        .and_then(|c| c.build.clone())
        .expect("the record moved to the replacement");
    assert_eq!(record.role.as_str(), "mounted");
    // Its holes picked afterwards, then mounted again: the same holes
    // edited in place at M6's clearance.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": plain.to_string()}),
    )
    .unwrap();
    for (k, (x, y)) in [(-12, -12), (12, -12), (12, 12), (-12, 12)]
        .into_iter()
        .enumerate()
    {
        let hole = format!("hole_{}", k + 1);
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": 6.6}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    )
    .unwrap();
    let again = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": plain.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&again["holes"]), holes, "the same holes, in place");
    for hole in &holes {
        let def = query(&doc, json!({"query": "feature", "uid": hole}))["def"].clone();
        assert!((number(&doc, &def["diameter"]) - 6.6).abs() < EPS, "{def}");
    }
    // Without `later` such a replacement is still refused.
    let other = named_bracket(&mut doc, "Other", 6.6, &[]);
    let occurrence = doc
        .assembly()
        .occurrences_of(plain)
        .next()
        .map(|o| o.uid)
        .unwrap();
    let error = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": other.to_string(), "all": true}),
    )
    .unwrap_err();
    assert!(error.contains("no mount setup"), "{error}");
}
