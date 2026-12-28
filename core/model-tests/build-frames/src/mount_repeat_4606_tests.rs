// SPDX-License-Identifier: MIT
//! Mount Component's Count and Spacing (mitcad#4606), with the mock kernel:
//! `build_mount_preview` with `repeat` answers where each copy goes (its
//! offset and its move from where the component is now), so that the panel
//! draws the copies; the mount made with the same fields puts them there.
//! From end B the copies go towards end A (mitcad#7306: they ran off end B),
//! however the set is made: by the mount, by the set's edit (as the panel
//! makes it) or by a pattern; a set stored the old way stays where it is.
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, the
//! face frame `base` there, as in the Mount Component tests of mitcad#4345.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A bracket with four 5.5 mm hole frames; the active component again after.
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

/// The fields of a mount on the standing p40's x+ side, `offset` from
/// `from`, repeated `count` times `distance` apart.
fn fields(profile: &Value, made: ComponentUid, from: &str, offset: f64, count: u32) -> Value {
    json!({
        "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": from},
        "hole": {"kind": "drill", "depth": "through"},
        "repeat": {"count": count, "distance": 100},
    })
}

/// A move's translation (the last column of its rows).
fn translation(moved: &Value) -> [f64; 3] {
    let rows = moved.as_array().unwrap();
    std::array::from_fn(|r| rows[r][3].as_f64().unwrap())
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn offsets(preview: &Value) -> Vec<f64> {
    preview["copies"]
        .as_array()
        .map(|c| c.iter().map(|e| e["offset"].as_f64().unwrap()).collect())
        .unwrap_or_default()
}

#[test]
fn the_preview_of_a_repeat_says_where_each_copy_goes_and_the_mount_puts_them_there() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);

    // Three from end A, 100 apart: the copies at 200 and 300, each moved
    // 100 further along the profile than the one before.
    let mut asked = fields(&profile, made, "a", 100.0, 3);
    asked["query"] = json!("build_mount_preview");
    let preview = query(&doc, asked);
    assert_eq!(offsets(&preview), vec![200.0, 300.0], "{preview}");
    let first_at = translation(&preview["moved"]);
    for (k, copy) in preview["copies"].as_array().unwrap().iter().enumerate() {
        let at = translation(&copy["moved"]);
        assert!(
            (distance(at, first_at) - 100.0 * (k + 1) as f64).abs() < EPS,
            "copy {} moved to {at:?}, the first to {first_at:?}",
            k + 1
        );
        assert_eq!(copy["side"], preview["side"], "{copy}");
    }

    // From end B the copies go towards end A: farther from end B, each
    // moved 100 further down the standing profile than the one before.
    let mut asked = fields(&profile, made, "b", 300.0, 3);
    asked["query"] = json!("build_mount_preview");
    let preview = query(&doc, asked);
    assert_eq!(offsets(&preview), vec![400.0, 500.0], "{preview}");
    let first_at = translation(&preview["moved"]);
    for (k, copy) in preview["copies"].as_array().unwrap().iter().enumerate() {
        let at = translation(&copy["moved"]);
        let expected = [
            first_at[0],
            first_at[1],
            first_at[2] - 100.0 * (k + 1) as f64,
        ];
        assert!(
            distance(at, expected) < EPS,
            "copy {} from end B moved to {at:?}, not {expected:?}",
            k + 1
        );
    }

    // Count 1: no copies to show.
    let mut asked = fields(&profile, made, "a", 100.0, 1);
    asked["query"] = json!("build_mount_preview");
    assert!(query(&doc, asked).get("copies").is_none());

    // The preview changed nothing; the mount puts the copies where it said.
    assert!(
        query(&doc, json!({"query": "build_mounts"}))["mounts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mut mount = fields(&profile, made, "a", 100.0, 3);
    mount["cmd"] = json!("build_mount");
    let answer = command(&mut doc, mount).unwrap();
    all_ok(&doc);
    assert_eq!(answer["copies"].as_array().unwrap().len(), 3, "{answer}");
    let mounts = query(&doc, json!({"query": "build_mounts"}));
    let mut placed: Vec<f64> = mounts["mounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["mount"]["at"]["offset"].as_f64().unwrap())
        .collect();
    placed.sort_by(f64::total_cmp);
    assert_eq!(placed, vec![100.0, 200.0, 300.0], "{mounts}");

    // A repeat of more than 1000 is refused in words.
    let mut asked = fields(&profile, made, "a", 100.0, 1001);
    asked["query"] = json!("build_mount_preview");
    let refused = doc.query(&asked.to_string()).unwrap_err().to_string();
    assert!(refused.contains("at most 1000 copies"), "{refused}");
}

/// The standing p40, 1000 long, with the bracket mounted `offset` from end
/// B on its x+ side, its copies still to make: the design, the bracket and
/// its occurrence.
fn mounted_from_end_b(offset: f64) -> (Document<MockKernel>, ComponentUid, Value) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let made = bracket(&mut doc);
    let mut mount = fields(&profile, made, "b", offset, 1);
    mount["cmd"] = json!("build_mount");
    let answer = command(&mut doc, mount).unwrap();
    all_ok(&doc);
    let occurrence = answer["occurrence"].clone();
    (doc, made, occurrence)
}

/// Each mount's offset from end B, the first's then its copies' in their
/// order, and the distance the first's `repeat` lists.
fn set_from_end_b(doc: &Document<MockKernel>) -> (Vec<f64>, Option<f64>) {
    let answer = query(doc, json!({"query": "build_mounts"}));
    let mounts = answer["mounts"].as_array().unwrap();
    let placed = mounts
        .iter()
        .map(|m| {
            assert_eq!(m["mount"]["at"]["from"], "b", "{m}");
            m["mount"]["at"]["offset"].as_f64().unwrap()
        })
        .collect();
    (placed, mounts[0]["mount"]["repeat"]["distance"].as_f64())
}

#[test]
fn a_set_from_end_b_made_as_the_panel_makes_it_stays_on_the_profile() {
    // The report's values (mitcad#7306): 50 from end B, 9 of them 100 apart
    // on a profile 1000 long; the mount first, its copies as the set's edit.
    let (mut doc, made, _) = mounted_from_end_b(50.0);
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 9, "distance": 100}}),
    )
    .unwrap();
    all_ok(&doc);
    let nine: Vec<f64> = (0..9).map(|k| 50.0 + 100.0 * f64::from(k)).collect();
    assert_eq!(set_from_end_b(&doc), (nine, Some(100.0)));

    // Fewer, further apart: the same way.
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 3, "distance": 150}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        set_from_end_b(&doc),
        (vec![50.0, 200.0, 350.0], Some(150.0))
    );
}

#[test]
fn a_pattern_from_end_b_towards_end_a_is_a_repeat_of_that_distance() {
    let (mut doc, made, occurrence) = mounted_from_end_b(300.0);
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "pattern": {"type": "path_pattern",
                           "objects": {"type": "components", "occurrences": [occurrence]},
                           "path": {"type": "line", "start": [20.0, 0.0, 1000.0],
                                    "end": [20.0, 0.0, 0.0]},
                           "quantity": 3, "distance": 200, "distance_type": "extent"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        set_from_end_b(&doc),
        (vec![300.0, 400.0, 500.0], Some(100.0))
    );
}

#[test]
fn a_set_stored_with_its_copies_towards_end_b_stays_there_when_edited() {
    // As a design made before mitcad#7306 has it: 100 apart from end B, the
    // copies at 200 and 100 from it.
    let (mut doc, made, _) = mounted_from_end_b(300.0);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 3, "distance": 100}}),
    )
    .unwrap();
    for (copy, offset) in answer["copies"].as_array().unwrap()[1..]
        .iter()
        .zip([200, 100])
    {
        command(
            &mut doc,
            json!({"cmd": "build_mount_edit", "component": copy,
                   "at": {"offset": offset, "from": "b"}}),
        )
        .unwrap();
    }
    all_ok(&doc);

    // Listed the way it lies, and one more of it goes on that way.
    assert_eq!(
        set_from_end_b(&doc),
        (vec![300.0, 200.0, 100.0], Some(-100.0))
    );
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": 4}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        set_from_end_b(&doc),
        (vec![300.0, 200.0, 100.0, 0.0], Some(-100.0))
    );
}
