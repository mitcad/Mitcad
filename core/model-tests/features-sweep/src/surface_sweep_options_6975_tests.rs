// SPDX-License-Identifier: MIT
//! A surface sweep of sketch curves with the solid sweep's options
//! (mitcad#6975, GitHub mitcad/Mitcad#1956) in documents with the mock
//! kernel: a guide rail, a second rail, guide surfaces, a twist and a taper
//! reach the kernel's `sweep_sheet` for an open and a closed chain and for a
//! profile of curves, the walls named after their curves; the rules between
//! the options are the solid sweep's, fixed curves still take none of them,
//! and a frame is still not taken with curves. The geometry is checked in
//! `geometry.surface_sweep_options` and `cli.surface_sweep_options_6975`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) {
    doc.command(&value.to_string()).unwrap();
}

/// The block (F1 its sketch, F2 its body), the report's path (F3: a line
/// along X), its rail and a second one across the path (F4, F5), its section
/// (F6) on YZ, an open spline, and a closed one there (F7), a circle.
fn design() -> Document<MockKernel> {
    let mut doc = block().doc;
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create", "plane": "xz"},
            {"cmd": "sketch.add_line", "sketch": "F3", "start": [0, 0], "end": [100, 0]},
            {"cmd": "sketch.create", "plane": "xy"},
            {"cmd": "sketch.spline", "sketch": "F4", "points": [[0, 10], [50, 25], [100, 10]]},
            {"cmd": "sketch.create", "plane": "xy"},
            {"cmd": "sketch.spline", "sketch": "F5", "points": [[0, -10], [50, -25], [100, -10]]},
            {"cmd": "sketch.create", "plane": "yz"},
            {"cmd": "sketch.spline", "sketch": "F6", "points": [[-10, 0], [0, -8], [10, 0]]},
            {"cmd": "sketch.create", "plane": "yz"},
            {"cmd": "sketch.add_circle", "sketch": "F7", "center": [0, 0], "diameter": 10},
        ]),
    );
    doc
}

fn curves(sketch: &str) -> Value {
    json!({"sketch": sketch, "curves": ["c1"]})
}

/// The report's sweep with `extra` in its definition.
fn sweep(extra: Value) -> Value {
    let mut value = json!({"type": "sweep", "surface": true, "curves": curves("F6"),
        "path": curves("F3"), "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

/// Adds the sweep, which is computed, and gives the kernel's line of it.
fn swept(doc: &mut Document<MockKernel>, value: Value) -> (FeatureUid, String) {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok));
    let spec = doc.kernel().specs.borrow().last().cloned().unwrap();
    assert!(spec.starts_with(&format!("sweep_sheet({uid}: ")), "{spec}");
    (uid, spec)
}

fn refused(doc: &mut Document<MockKernel>, value: Value, expected: &str) {
    match doc.add_feature(&def(value), None) {
        Err(e) => assert!(e.to_string().contains(expected), "{e}"),
        Ok(_) => panic!("accepted; expected {expected}"),
    }
}

#[test]
fn a_surface_sweep_of_curves_takes_the_solid_sweeps_options() {
    let mut doc = design();
    // The block's top, by the name its kernel gives it.
    let cap = doc
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|face| face.starts_with("F2:end("))
        .unwrap();
    // The open spline, then the circle.
    for section in ["F6", "F7"] {
        let with = |extra: Value| {
            let mut value = sweep(extra);
            value["curves"] = curves(section);
            value
        };
        for (extra, ending) in [
            (
                json!({"guide_rail": curves("F4")}),
                " end scale 1) rail c1 Scale".to_owned(),
            ),
            (
                json!({"guide_rail": curves("F4"), "profile_scaling": "stretch",
                       "rail_point": "plane"}),
                " end scale 1) rail c1 Stretch rail point plane".to_owned(),
            ),
            (
                json!({"guide_rail": curves("F4"), "guide_rail2": curves("F5")}),
                " end scale 1) rail c1 Scale rail2 c1".to_owned(),
            ),
            (
                json!({"guide_surfaces": [{"body": "F2.b0", "face": cap}]}),
                format!(" end scale 1) surfaces {cap}"),
            ),
        ] {
            let (uid, spec) = swept(&mut doc, with(extra));
            assert!(spec.ends_with(&ending), "{spec}");
            let shape = doc.body_shape(BodyUid::new(uid, 0)).unwrap();
            let faces: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
            assert_eq!(faces, [format!("{uid}:side(c1)")]);
            doc.undo();
        }
        let (_, spec) = swept(&mut doc, with(json!({"twist_angle": 1.5})));
        assert!(spec.ends_with(" end scale 1) twist 1.5"), "{spec}");
        doc.undo();
        let (_, spec) = swept(&mut doc, with(json!({"taper_angle": 0.25})));
        assert!(spec.ends_with(" end scale 1) taper 0.25"), "{spec}");
        doc.undo();
        // Without them the kernel is asked as before.
        let (_, spec) = swept(&mut doc, with(json!({})));
        assert!(spec.ends_with(" Perpendicular end scale 1)"), "{spec}");
        doc.undo();
    }
}

#[test]
fn a_surface_sweep_of_a_profile_of_curves_takes_them_too() {
    let mut doc = design();
    let of = |extra: Value| {
        let mut value = sweep(extra);
        value.as_object_mut().unwrap().remove("curves");
        value["profile_curves"] = json!([curves("F6")]);
        value
    };
    let (_, spec) = swept(&mut doc, of(json!({"guide_rail": curves("F4")})));
    assert!(spec.ends_with(" rail c1 Scale"), "{spec}");
    let (_, spec) = swept(&mut doc, of(json!({"taper_angle": 0.25})));
    assert!(spec.ends_with(" taper 0.25"), "{spec}");
    let (_, spec) = swept(&mut doc, of(json!({"twist_angle": 0.5})));
    assert!(spec.ends_with(" twist 0.5"), "{spec}");
}

#[test]
fn a_surface_sweep_of_curves_keeps_the_solid_sweeps_rules() {
    let mut doc = design();
    let surfaces = json!([{"body": "F2.b0", "face": "F2:side(c1)"}]);
    for (extra, expected) in [
        (
            json!({"guide_rail2": curves("F5")}),
            "a second guide rail needs a first one",
        ),
        (
            json!({"rail_point": "plane"}),
            "a rail point is only taken with a guide rail",
        ),
        (
            json!({"guide_rail": curves("F4"), "end_scale": 2}),
            "an end scale is not taken with a guide rail or guide surfaces",
        ),
        (
            json!({"guide_rail": curves("F4"), "guide_surfaces": surfaces}),
            "a sweep takes a guide rail or guide surfaces, not both",
        ),
        (
            json!({"guide_surfaces": surfaces, "orientation": "parallel"}),
            "guide surfaces need the perpendicular orientation",
        ),
        // Unchanged: no frame with curves.
        (json!({"frame": {"type": "frenet"}}), "or curves"),
    ] {
        refused(&mut doc, sweep(extra), expected);
    }
    // Unchanged: fixed curves take none of them (mitcad#548).
    for extra in [
        json!({"guide_rail": curves("F4")}),
        json!({"twist_angle": 0.5}),
        json!({"taper_angle": 0.25}),
    ] {
        let mut value = sweep(extra);
        value.as_object_mut().unwrap().remove("curves");
        value["fixed_curves"] = json!([{"type": "line", "start": [0, 0, 0], "end": [0, 10, 0]}]);
        refused(
            &mut doc,
            value,
            "a surface sweep of fixed curves takes no twist, taper",
        );
    }
}

#[test]
fn walls_kept_although_they_pass_through_themselves_warn() {
    // (mitcad#7065) A closed curve sweeps the walls of a solid; where that
    // passes through itself in a bend the geometry notes it, and the feature
    // warns with the path's curve named, as a solid sweep's.
    let bend = "the sweep passes through itself: the profile reaches 25\u{a0}mm towards the \
                center of a bend of the path with radius 20\u{a0}mm";
    let mut doc = design();
    doc.kernel()
        .notes
        .borrow_mut()
        .insert("sweep_sheet", bend.to_owned());
    let mut value = sweep(json!({"twist_angle": 0.5}));
    value["curves"] = curves("F7");
    let (uid, _) = swept(&mut doc, value);
    assert_eq!(
        doc.warnings(uid),
        [format!("{bend}, at a curve of Sketch2")]
    );
}
