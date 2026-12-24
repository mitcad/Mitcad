// SPDX-License-Identifier: MIT
//! Where the End A and End B a From choice names are (`from_ends`,
//! mitcad#6293), for the marks the Build panels draw there, with the mock
//! kernel:
//!
//! - `build_mount_preview`: a profile 1000 long along +Z from the origin has
//!   end A at z = 0 and end B at z = 1000 on its axis, whichever of them the
//!   mount is from; from the marked end with no offset the bracket (40 long)
//!   lies flush with it. The same of a mount already made, previewed again
//!   for its edit. In a component turned and moved in the design the points
//!   are the design's, with that component active and with the root active;
//! - `build_parts`: a component on a side has the ends of the profile it is
//!   on, a mounted one too; the profile on the ground none;
//! - `build_preview` of a wall started on another wall's side: that wall's
//!   end faces on its centre line; on another body's face: the face's ends
//!   at the new wall's base; none on a thin end face and without a start on
//!   another wall. The preview refused later keeps them.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

const LENGTH: f64 = 1000.0;

/// A plate 40 x 40 x 4 with its face frame on its underside and one hole
/// frame, in the active component.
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
    for (name, mount) in [
        ("base", json!({"name": "base", "kind": "face"})),
        (
            "hole_1",
            json!({"name": "hole_1", "kind": "hole", "diameter": 5.5}),
        ),
    ] {
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": mount})),
            Some(&format!("mount:{name}")),
        )
        .unwrap();
    }
    activate(doc, parent);
    doc.recompute();
    made
}

fn activate(doc: &mut Document<MockKernel>, component: ComponentUid) {
    command(
        doc,
        json!({"cmd": "activate_component", "component": component.to_string()}),
    )
    .unwrap();
}

/// A component whose Z runs along the design's X, moved to (100, 50, 10);
/// it is the active one after.
fn turned_component(doc: &mut Document<MockKernel>) -> ComponentUid {
    command(
        doc,
        json!({"cmd": "create_component", "name": "Frame",
               "transform": [[0, 0, 1, 100], [0, 1, 0, 50], [-1, 0, 0, 10]]}),
    )
    .unwrap();
    doc.active_component()
}

fn mount_preview(doc: &Document<MockKernel>, made: ComponentUid, at: Value) -> Value {
    query(
        doc,
        json!({"query": "build_mount_preview", "component": made.to_string(), "at": at,
               "hole": {"kind": "drill", "depth": "through"}}),
    )
}

fn point(value: &Value) -> [f64; 3] {
    let xyz = value
        .as_array()
        .unwrap_or_else(|| panic!("no point: {value}"));
    std::array::from_fn(|i| xyz[i].as_f64().unwrap())
}

/// `answer`'s `from_ends` are `a` and `b`.
fn assert_ends(answer: &Value, a: [f64; 3], b: [f64; 3]) {
    let ends = &answer["from_ends"];
    assert!(close(point(&ends["a"]), a), "end A not at {a:?}: {answer}");
    assert!(close(point(&ends["b"]), b), "end B not at {b:?}: {answer}");
}

fn build_part(doc: &Document<MockKernel>, component: &str) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == component)
        .cloned()
        .unwrap_or_else(|| panic!("no Build part {component}"))
}

#[test]
fn a_mounts_preview_has_the_profiles_ends_and_lies_at_the_one_it_is_from() {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0; 3], LENGTH);
    let made = bracket(&mut doc, "Bracket");
    all_ok(&doc);
    // The bracket's middle is 20 from its near side.
    for (from, middle) in [("a", 20.0), ("b", LENGTH - 20.0), ("middle", LENGTH / 2.0)] {
        let preview = mount_preview(
            &doc,
            made,
            json!({"occurrence": profile["occurrence"], "point": [20, 0, 500],
                   "offset": 0, "from": from}),
        );
        assert_ends(&preview, [0.0; 3], [0.0, 0.0, LENGTH]);
        let origin = point(&preview["placement"]["origin"]);
        assert!(
            (origin[2] - middle).abs() < 1e-6,
            "from {from} at {origin:?}: {preview}"
        );
    }

    // Mounted, and previewed again as its edit does: the record's side.
    command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20, 0, 500],
                      "offset": 100, "from": "b"},
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    all_ok(&doc);
    let edit = query(
        &doc,
        json!({"query": "build_mount_preview", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "offset": 50, "from": "a"},
               "side": "slot_x+_1", "hole": {"kind": "drill", "depth": "through"}}),
    );
    assert_ends(&edit, [0.0; 3], [0.0, 0.0, LENGTH]);
    assert_ends(
        &build_part(&doc, &made.to_string()),
        [0.0; 3],
        [0.0, 0.0, LENGTH],
    );
}

#[test]
fn the_ends_of_a_profile_in_a_turned_component_are_the_designs_points() {
    let (a, b) = ([100.0, 50.0, 10.0], [100.0 + LENGTH, 50.0, 10.0]);
    let mut doc = design();
    let root = doc.active_component();
    let frame = turned_component(&mut doc);
    let profile = first(&mut doc, "p40", [0.0; 3], LENGTH);
    let made = bracket(&mut doc, "Bracket");
    all_ok(&doc);
    // The component active: the paths and the click are in it.
    let preview = mount_preview(
        &doc,
        made,
        json!({"occurrence": profile["occurrence"], "point": [20, 0, 500],
               "offset": 0, "from": "a"}),
    );
    assert_ends(&preview, a, b);

    // The root active, the profile inside the component's occurrence.
    activate(&mut doc, root);
    let other = bracket(&mut doc, "Second bracket");
    let outer = doc
        .assembly()
        .occurrences_of(frame)
        .next()
        .map(|o| o.uid)
        .unwrap();
    let path = format!("{outer}/{}", occurrence(&profile));
    let preview = mount_preview(
        &doc,
        other,
        json!({"occurrence": path, "point": [600, 50, -10], "offset": 0, "from": "b"}),
    );
    assert_ends(&preview, a, b);
}

#[test]
fn a_component_on_a_side_has_the_ends_of_the_profile_it_is_on() {
    let mut doc = design();
    turned_component(&mut doc);
    let profile = first(&mut doc, "p40", [0.0; 3], LENGTH);
    let on = derived(&doc, component(&profile));
    for from in ["a", "b", "middle"] {
        let arm = place(
            &mut doc,
            json!({"part": part("p40"), "length": 200,
                   "at": {"occurrence": profile["occurrence"],
                          "geometry": {"mount": format!("{on}:mount(slot_x+_1)")},
                          "offset": 100, "from": from}}),
        );
        all_ok(&doc);
        let arm = build_part(&doc, arm["component"].as_str().unwrap());
        assert_eq!(arm["from"], from, "{arm}");
        assert_ends(&arm, [100.0, 50.0, 10.0], [100.0 + LENGTH, 50.0, 10.0]);
    }
    let alone = build_part(&doc, profile["component"].as_str().unwrap());
    assert!(alone["from_ends"].is_null(), "{alone}");
}

/// The preview of a wall of 48 x 98 timber started at `click`, with the
/// fields of `extra`.
fn wall_preview(doc: &Document<MockKernel>, click: [f64; 3], extra: Value) -> Value {
    let mut fields = json!({"kind": "wall", "part": part("rows98"), "start": click,
                            "height": 2400, "spacing": 600, "length": 2000,
                            "auto_end": false, "corner": "butt"});
    for (k, v) in extra.as_object().unwrap() {
        fields[k] = v.clone();
    }
    query(doc, json!({"query": "build_preview", "frame": fields}))
}

#[test]
fn a_wall_started_on_a_walls_side_has_that_walls_ends() {
    let mut doc = design();
    let wall = command(
        &mut doc,
        json!({"cmd": "build_frame", "kind": "wall", "part": part("rows98"),
               "start": [0, 0, 0], "end": [3600, 0, 0], "height": 2400, "spacing": 600}),
    )
    .unwrap();
    all_ok(&doc);
    let on = json!({"joins": {"start": wall["frame"]}, "square": true});
    let (a, b) = ([0.0; 3], [3600.0, 0.0, 0.0]);
    let click = [1000.0, 49.0, 1000.0];
    let preview = wall_preview(&doc, click, on.clone());
    assert_eq!(preview["junction"]["kind"], "side", "{preview}");
    assert_ends(&preview, a, b);
    // From typed: the wall goes there, the ends stay.
    let mut typed = on.clone();
    typed["from"] = json!("b");
    typed["offset"] = json!(0);
    let preview = wall_preview(&doc, click, typed);
    assert_eq!(preview["junction"]["at"], 3551.0, "{preview}");
    assert_ends(&preview, a, b);
    // Studs longer than their timber comes refuse the preview.
    let mut high = on;
    high["height"] = json!(7000);
    let preview = wall_preview(&doc, click, high);
    assert_eq!(preview["count"], 0, "{preview}");
    assert_ends(&preview, a, b);
    // Not started on another wall.
    let free = wall_preview(&doc, [0.0, 5000.0, 0.0], json!({"end": [2000, 5000, 0]}));
    assert!(free["from_ends"].is_null(), "{free}");
}

#[test]
fn a_wall_started_on_a_bodys_face_has_the_faces_ends() {
    let mut doc = design();
    doc.kernel().box_faces.set(true);
    let mut solid = |corner: [f64; 2], size: [f64; 3]| {
        let added = doc
            .add_feature(
                &def(
                    json!({"type": "box", "plane": "xy", "corner": corner, "length": size[0],
                            "width": size[1], "height": size[2], "operation": "new_body"}),
                ),
                None,
            )
            .unwrap();
        added.uid.to_string()
    };
    solid([-500.0, -500.0], [5000.0, 5000.0, 200.0]);
    let west = solid([0.0, 0.0], [200.0, 4000.0, 2700.0]);
    all_ok(&doc);
    let face = |role: &str| {
        json!({"square": true,
               "face": {"body": format!("{west}.b0"), "face": format!("{west}:{role}")}})
    };
    // Its +X side: end A its left end seen from in front, on the slab.
    let preview = wall_preview(&doc, [200.0, 1000.0, 1200.0], face("side1"));
    assert_eq!(preview["junction"]["kind"], "face", "{preview}");
    assert_ends(&preview, [200.0, 0.0, 200.0], [200.0, 4000.0, 200.0]);
    // Its thin +Y end: a corner there, at no offset.
    let preview = wall_preview(&doc, [150.0, 4000.0, 1200.0], face("side2"));
    assert_eq!(preview["junction"]["kind"], "face_end", "{preview}");
    assert!(preview["from_ends"].is_null(), "{preview}");
}
