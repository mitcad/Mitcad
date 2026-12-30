// SPDX-License-Identifier: MIT
//! Mount Component's default face and holes belong together (mitcad#6095),
//! with the mock kernel. The component is a plate 40 x 40 x 4 on XY whose
//! first face frame `side` is on its +X side, as the cylinder's side of a
//! foot mounting, its second one `base` on its underside with four hole
//! frames at (±12, ±12), and a pin's hole frame with a diameter along X in
//! between. On the x+ side of a 40 x 40 profile along +Z, 100 mm from end A,
//! the base's holes are at z = 108 and 132, y = ±12:
//!
//! - without `face` and `holes` the plate lies on `base` with its four
//!   holes, in the preview, the mount, its edit and a Replace alike; the pin
//!   is no screw hole;
//! - `face` and `holes` given win; a face given without holes on it is
//!   refused in words when another face has them;
//! - a component with one face is mounted as before: by the holes in the
//!   face's plane whichever way their z points, and by every hole when none
//!   is in it;
//! - of two parts that a joint turns against each other (a hinge's leaves,
//!   mitcad#7928) with their holes in one plane, only the holes on the
//!   face's own part are its holes; of the same parts held together, all.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A mount frame of the plate: its name, kind, origin, z and diameter.
type Frame<'a> = (&'a str, &'a str, [f64; 3], [f64; 3], Option<f64>);

const SIDE: Frame = ("side", "face", [20.0, 0.0, 2.0], [1.0, 0.0, 0.0], None);
const BASE: Frame = ("base", "face", [0.0; 3], [0.0, 0.0, -1.0], None);
const PIN: Frame = ("pin", "hole", [0.0, 0.0, 2.0], [1.0, 0.0, 0.0], Some(10.0));

/// The hole frames `hole_1` to `hole_4` at (±12, ±12, `height`), z along
/// `z`.
fn four(diameter: f64, height: f64, z: f64) -> [Frame<'static>; 4] {
    [
        ("hole_1", -12.0, -12.0),
        ("hole_2", 12.0, -12.0),
        ("hole_3", 12.0, 12.0),
        ("hole_4", -12.0, 12.0),
    ]
    .map(|(name, x, y)| (name, "hole", [x, y, height], [0.0, 0.0, z], Some(diameter)))
}

/// A plate component in the active component with `frames` in their order;
/// the active component again after.
fn plate(doc: &mut Document<MockKernel>, name: &str, frames: &[Frame]) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    for (frame, kind, origin, z, diameter) in frames {
        let mut mount = json!({"name": frame, "kind": kind});
        if let Some(d) = diameter {
            mount["diameter"] = json!(d);
        }
        // Across z: X, for a frame along X the component's Z.
        let x = if z[0].abs() > 0.5 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": origin, "normal": z, "x_axis": x},
                        "mount": mount})),
            Some(&format!("mount:{frame}")),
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

/// The two-faced plate: `side`, the pin, `base` and its four holes.
fn two_faced(doc: &mut Document<MockKernel>, name: &str, diameter: f64) -> ComponentUid {
    let mut frames = vec![SIDE, PIN, BASE];
    frames.extend(four(diameter, 0.0, -1.0));
    plate(doc, name, &frames)
}

/// A design with a 40 mm profile along +Z from the origin, 1000 long.
fn setup() -> (Document<MockKernel>, Value) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    (doc, profile)
}

/// The fields of a mount 100 mm from end A on the profile's x+ side, with
/// more fields over them.
fn fields(profile: &Value, made: ComponentUid, more: Value) -> Value {
    let mut fields = json!({
        "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": 100.0, "from": "a"},
        "hole": {"kind": "drill", "depth": "through"},
    });
    for (k, v) in more.as_object().unwrap() {
        fields[k] = v.clone();
    }
    fields
}

fn preview_fields(profile: &Value, made: ComponentUid, more: Value) -> Value {
    let mut fields = fields(profile, made, more);
    fields["query"] = json!("build_mount_preview");
    fields
}

fn mount(
    doc: &mut Document<MockKernel>,
    profile: &Value,
    made: ComponentUid,
    more: Value,
) -> Result<Value, String> {
    let mut fields = fields(profile, made, more);
    fields["cmd"] = json!("build_mount");
    command(doc, fields)
}

/// The names of a preview's holes.
fn hole_names(preview: &Value) -> Vec<&str> {
    preview["holes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["frame"].as_str().unwrap())
        .collect()
}

const FOUR: [&str; 4] = ["hole_1", "hole_2", "hole_3", "hole_4"];

/// The answer's linked points are where the base's four holes are with the
/// plate's near side `near` from end A.
fn assert_on_base(doc: &Document<MockKernel>, answer: &Value, near: f64) {
    let points = answer["points"].as_array().unwrap();
    assert_eq!(points.len(), 4, "{answer}");
    assert_eq!(answer["holes"].as_array().unwrap().len(), 4, "{answer}");
    let places: Vec<[f64; 3]> = points
        .iter()
        .map(|p| {
            let uid: FeatureUid = p.as_str().unwrap().parse().unwrap();
            match doc.datum(uid) {
                Some(mitcad_model::datum::Datum::Point(point)) => point.point,
                other => panic!("{uid} is no point: {other:?}"),
            }
        })
        .collect();
    for y in [-12.0, 12.0] {
        for z in [near + 8.0, near + 32.0] {
            let wanted = [20.0, y, z];
            assert!(
                places
                    .iter()
                    .any(|p| (0..3).all(|i| (p[i] - wanted[i]).abs() < EPS)),
                "{wanted:?} is not among {places:?}"
            );
        }
    }
}

#[test]
fn a_component_with_two_faces_is_mounted_by_the_one_with_the_holes() {
    let (mut doc, profile) = setup();
    let made = two_faced(&mut doc, "Foot", 5.5);
    let setup = query(
        &doc,
        json!({"query": "build_mount_holes", "component": made.to_string()}),
    );
    assert_eq!(setup["setup"], true, "{setup}");
    let preview = query(&doc, preview_fields(&profile, made, json!({})));
    assert_eq!(preview["face"], "base", "{preview}");
    assert_eq!(hole_names(&preview), FOUR, "{preview}");
    let answer = mount(&mut doc, &profile, made, json!({})).unwrap();
    all_ok(&doc);
    assert_on_base(&doc, &answer, 100.0);
    // Edited: the same face and holes, moved along.
    let edited = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "at": {"offset": 200.0, "from": "a"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(edited["holes"], answer["holes"], "{edited}");
    assert_on_base(&doc, &edited, 200.0);
}

#[test]
fn the_face_and_the_holes_given_win() {
    let (mut doc, profile) = setup();
    let made = two_faced(&mut doc, "Foot", 5.5);
    let both = json!({"face": "side", "holes": ["pin"]});
    let preview = query(&doc, preview_fields(&profile, made, both));
    assert_eq!(preview["face"], "side", "{preview}");
    assert_eq!(hole_names(&preview), ["pin"], "{preview}");
    // Holes alone: on the face they are in.
    let some = json!({"holes": ["hole_1", "hole_3"]});
    let preview = query(&doc, preview_fields(&profile, made, some));
    assert_eq!(preview["face"], "base", "{preview}");
    assert_eq!(hole_names(&preview), ["hole_1", "hole_3"], "{preview}");
    // The face alone: its own holes, none here.
    let before = doc.to_json();
    let error = mount(&mut doc, &profile, made, json!({"face": "side"})).unwrap_err();
    assert!(
        error.contains("the chosen mount face has no mount holes"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
}

#[test]
fn a_component_with_one_face_is_mounted_as_before() {
    let (mut doc, profile) = setup();
    // The holes' z into the component: still in the face's plane.
    let mut turned = vec![BASE];
    turned.extend(four(5.5, 0.0, 1.0));
    let turned = plate(&mut doc, "Turned", &turned);
    // The holes' frames at the plate's top: none in the face's plane.
    let mut above = vec![BASE];
    above.extend(four(5.5, 4.0, -1.0));
    let above = plate(&mut doc, "Above", &above);
    for made in [turned, above] {
        let preview = query(&doc, preview_fields(&profile, made, json!({})));
        assert_eq!(preview["face"], "base", "{preview}");
        assert_eq!(hole_names(&preview), FOUR, "{preview}");
    }
}

/// A leaf of a hinge in the active component: a plate on XY with a face
/// frame on its underside and two hole frames at y = `side` 12.
fn leaf(doc: &mut Document<MockKernel>, hinge: &str, letter: &str, side: f64) {
    let holes = [
        (format!("{letter}_hole_1"), -12.0),
        (format!("{letter}_hole_2"), 12.0),
    ];
    let mut frames: Vec<Frame> = vec![(letter, "face", [0.0; 3], [0.0, 0.0, -1.0], None)];
    for (name, x) in &holes {
        frames.push((
            name.as_str(),
            "hole",
            [*x, side * 12.0, 0.0],
            [0.0, 0.0, -1.0],
            Some(4.5),
        ));
    }
    plate(doc, &format!("{hinge} leaf {letter}"), &frames);
}

/// A hinge lying flat: two leaves, `a` grounded, `b` joined to it by a
/// joint of `kind` about X, their backs in one plane.
fn hinge(doc: &mut Document<MockKernel>, name: &str, joint: Value) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    leaf(doc, name, "a", 1.0);
    leaf(doc, name, "b", -1.0);
    let [a, b] = ["a", "b"].map(|letter| format!("{name} leaf {letter}:1"));
    command(doc, json!({"cmd": "ground_occurrence", "occurrence": a})).unwrap();
    let axis = json!({"origin": [0, 0, 0], "normal": [1, 0, 0], "x_axis": [0, 1, 0]});
    let mut fields = json!({"cmd": "add_joint",
        "a": {"occurrence": b, "geometry": axis},
        "b": {"occurrence": a, "geometry": axis}});
    for (k, v) in joint.as_object().unwrap() {
        fields[k] = v.clone();
    }
    command(doc, fields).unwrap();
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

#[test]
fn a_hinge_is_mounted_by_the_holes_of_one_leaf() {
    let (mut doc, profile) = setup();
    let turning =
        json!({"kind": "revolute", "limits": {"rz": {"min": 0, "max": "180 deg", "rest": 0}}});
    let turning = hinge(&mut doc, "Turning", turning);
    all_ok(&doc);
    // The first leaf, by its own holes; the second when it is named.
    let preview = query(&doc, preview_fields(&profile, turning, json!({})));
    assert_eq!(preview["face"], "a", "{preview}");
    assert_eq!(hole_names(&preview), ["a_hole_1", "a_hole_2"], "{preview}");
    let preview = query(
        &doc,
        preview_fields(&profile, turning, json!({"face": "b"})),
    );
    assert_eq!(preview["face"], "b", "{preview}");
    assert_eq!(hole_names(&preview), ["b_hole_1", "b_hole_2"], "{preview}");
    // Holes named on both leaves are all used: the names win.
    let both = json!({"holes": ["a_hole_1", "b_hole_1"]});
    let preview = query(&doc, preview_fields(&profile, turning, both));
    assert_eq!(hole_names(&preview), ["a_hole_1", "b_hole_1"], "{preview}");
    // Held together (a rigid joint, a turn without travel): one part.
    let still = json!({"kind": "revolute", "limits": {"rz": {"min": 0, "max": 0}}});
    for (name, joint) in [("Rigid", json!({"kind": "rigid"})), ("Still", still)] {
        let held = hinge(&mut doc, name, joint);
        let preview = query(&doc, preview_fields(&profile, held, json!({})));
        assert_eq!(preview["face"], "a", "{name}: {preview}");
        assert_eq!(
            hole_names(&preview),
            ["a_hole_1", "a_hole_2", "b_hole_1", "b_hole_2"],
            "{name}: {preview}"
        );
    }
}
