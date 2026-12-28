// SPDX-License-Identifier: MIT
//! Mount Component with holes past an end of the profile (mitcad#7311), with
//! the mock kernel: refused in words that say so and what helps, for a
//! repeat's copy with its number, the same from the preview, the mount and
//! the set's edit; a hole beside the profile keeps its own words.
//!
//! The component is a plate 69.85 x 40 x 4 on XY lying on its underside, its
//! face frame `base` there and two 5.5 mm hole frames 25 mm from its middle
//! along it. The profile is the test library's 40 x 40 tube, 1000 long along
//! +Z, its walls 2 mm thick; the plate lies along its side `face_xp`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_tests_support::test_library::*;

const FIRST_PAST_END: &str =
    "a hole of the component lies past an end of the profile: choose another Offset";

/// What helps a copy past an end.
const COPY_HELP: &str = "lies past an end of the profile: choose a lower Count, a smaller Spacing \
                         or another Offset";

/// The words of copy `k` of `count` past an end.
fn copy_past_end(k: u32, count: u32) -> String {
    format!("a hole of copy {k} of {count} {COPY_HELP}")
}

/// The design with the tube and the plate: the tube's answer and the plate.
fn setup() -> (Document<MockKernel>, Value, ComponentUid) {
    let mut doc = design();
    let tube = first(&mut doc, "tube40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let parent = doc.active_component();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    )
    .unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(
            json!({"type": "box", "plane": "xy", "corner": [-34.925, -20],
                    "length": 69.85, "width": 40, "height": 4, "operation": "new_body"}),
        ),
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
    for (hole, x) in [("hole_1", -25), ("hole_2", 25)] {
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, 0, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": 5.5}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    doc.kernel().square_tube_walls.set(Some(2.0));
    // The holes leave the tube its box, whose walls the next copy reads.
    doc.kernel().cuts_keep_bounds.set(true);
    (doc, tube, made)
}

/// A mount's fields on the tube's x+ side, tapped through the first wall.
fn fields(tube: &Value, made: ComponentUid, from: &str, offset: f64) -> Value {
    json!({
        "component": made.to_string(),
        "at": {"occurrence": tube["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": from},
        "hole": {"kind": "tapped", "depth": "first_wall"},
    })
}

fn repeated(mut fields: Value, count: u32, spacing: f64) -> Value {
    fields["repeat"] = json!({"count": count, "distance": spacing});
    fields
}

/// What the preview refuses the fields with.
fn preview_refusal(doc: &Document<MockKernel>, fields: &Value) -> String {
    let mut asked = fields.clone();
    asked["query"] = json!("build_mount_preview");
    doc.query(&asked.to_string()).unwrap_err().to_string()
}

/// What the mount refuses the fields with, nothing changed by it.
fn mount_refusal(doc: &mut Document<MockKernel>, fields: &Value) -> String {
    let before = doc.to_json();
    let mut asked = fields.clone();
    asked["cmd"] = json!("build_mount");
    let refused = command(doc, asked).unwrap_err();
    assert_eq!(doc.to_json(), before, "changed by a refused mount");
    refused
}

#[test]
fn a_copy_past_an_end_is_refused_with_its_number_and_what_helps() {
    let (mut doc, tube, made) = setup();
    // As reported: from End A at 50, ten 100 apart: the tenth at 950, one
    // of its holes past End B.
    let ten = repeated(fields(&tube, made, "a", 50.0), 10, 100.0);
    assert_eq!(preview_refusal(&doc, &ten), copy_past_end(10, 10));
    assert_eq!(mount_refusal(&mut doc, &ten), copy_past_end(10, 10));
    // As reported: from the middle, five 200 apart: the fourth is the first
    // one past End B.
    let five = repeated(fields(&tube, made, "middle", 0.0), 5, 200.0);
    assert_eq!(preview_refusal(&doc, &five), copy_past_end(4, 5));
    assert_eq!(mount_refusal(&mut doc, &five), copy_past_end(4, 5));
    // Past End A too, a negative distance towards it: the tenth at -50.
    let back = repeated(fields(&tube, made, "a", 850.0), 10, -100.0);
    assert_eq!(preview_refusal(&doc, &back), copy_past_end(10, 10));
    // Holes through the profile past its end cut nothing: the same words.
    let mut through = ten.clone();
    through["hole"] = json!({"kind": "drill", "depth": "through"});
    assert_eq!(preview_refusal(&doc, &through), copy_past_end(10, 10));

    // Nine fit; the set's edit to ten says the same and changes nothing.
    let mut nine = repeated(fields(&tube, made, "a", 50.0), 9, 100.0);
    nine["cmd"] = json!("build_mount");
    let mounted = command(&mut doc, nine).unwrap();
    all_ok(&doc);
    assert_eq!(mounted["copies"].as_array().unwrap().len(), 9, "{mounted}");
    let edit = |count: u32, spacing: f64| {
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "repeat": {"count": count, "distance": spacing}})
    };
    let before = doc.to_json();
    // A new copy past the end, and one the set has moved past it.
    for (count, spacing, k) in [(10, 100.0, 10), (9, 120.0, 9)] {
        let refused = command(&mut doc, edit(count, spacing)).unwrap_err();
        assert_eq!(refused, copy_past_end(k, count));
        assert_eq!(doc.to_json(), before, "changed by a refused edit");
    }
    // What the words say helps: a smaller spacing.
    let edited = command(&mut doc, edit(10, 90.0)).unwrap();
    all_ok(&doc);
    assert_eq!(edited["copies"].as_array().unwrap().len(), 10, "{edited}");
}

#[test]
fn the_first_mount_past_an_end_says_so_and_a_hole_beside_the_profile_its_own_words() {
    let (mut doc, tube, made) = setup();
    // The first past an end by its own offset, alone and as a set's first.
    for past in [
        fields(&tube, made, "a", 950.0),
        fields(&tube, made, "a", -50.0),
        repeated(fields(&tube, made, "a", 950.0), 3, 100.0),
    ] {
        assert_eq!(preview_refusal(&doc, &past), FIRST_PAST_END, "{past}");
        assert_eq!(mount_refusal(&mut doc, &past), FIRST_PAST_END, "{past}");
    }
    let mut rivet = fields(&tube, made, "a", 950.0);
    rivet["hole"] = json!({"kind": "rivet_nut"});
    assert_eq!(preview_refusal(&doc, &rivet), FIRST_PAST_END);

    // Beside the profile, within its length: the wall is what is missing.
    let mut beside = fields(&tube, made, "a", 100.0);
    beside["across"] = json!(100.0);
    for refused in [
        preview_refusal(&doc, &beside),
        mount_refusal(&mut doc, &beside),
    ] {
        assert!(
            refused.starts_with("the hole meets no wall of ")
                && refused.ends_with(" there: choose Through Profile or a distance"),
            "{refused}"
        );
    }
}
