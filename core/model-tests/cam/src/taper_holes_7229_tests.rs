// SPDX-License-Identifier: MIT
//! Holes tapped with a cosmetic taper pipe thread (mitcad#7229): two
//! 1/2-14 NPT holes with *Tapered*, at x 20 and x 50 of a plate whose top is
//! at work Z 0. The thread's cone takes the drilled wall from the face down
//! to where it is as narrow as the tap drill, 13.56 mm: in a plate 25 mm
//! thick the cylinder is left under it, in one 10 mm thick nothing is. Both
//! are found from the face to the bottom, as wide as they were drilled, and
//! drilled so by Make Hole Operations. A real countersink stays one.
//!
//! The mock's cone is a name only: each test gives it the shape the
//! geometry kernel does (`tools/cli/tests/cam_taper_pipe_holes.json` runs
//! the same plates on that).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::kernel::{ConeFace, Plane};
use mitcad_model::testing::MockKernel;

use super::{command, query, router, wall};

/// The tap drill of 1/2-14 NPT, and the thread's minor diameter where it
/// starts (ASME B1.20.1: 0.68793 and 0.72129 in).
const DRILL: f64 = 17.4734;
const MINOR: f64 = 18.3208;
/// How deep the cone goes: 1:16 on the diameter.
const TAPER: f64 = (MINOR - DRILL) * 16.0;
/// A tenth of the pitch: how far the cone runs out of a free end.
const RUN: f64 = 0.181_43;
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const X: [f64; 2] = [20.0, 50.0];
const Y: f64 = 20.0;

/// The face `face` as the thread's cone in the hole at `x`: the thread
/// starts at z `start`, the cone runs from `RUN` over it when `run` down to
/// `length` under it.
fn cone(doc: &Document<MockKernel>, face: &str, x: f64, start: f64, length: f64, run: bool) {
    let kernel = doc.kernel();
    let half_angle = (1.0_f64 / 32.0).atan();
    let over = if run { RUN } else { 0.0 };
    let (low, high) = ((MINOR - length / 16.0) / 2.0, (MINOR + over / 16.0) / 2.0);
    let bottom = [x, Y, start - length];
    kernel.surfaces.borrow_mut().insert(
        face.into(),
        SurfaceGeometry::Cone {
            origin: bottom,
            axis: UP,
            radius: low,
            half_angle,
        },
    );
    kernel.face_cones.borrow_mut().insert(
        face.into(),
        ConeFace {
            apex: [x, Y, start - 16.0 * MINOR],
            axis: UP,
            half_angle,
            internal: true,
        },
    );
    // From the apex, where the cone is no width.
    kernel
        .spans_along
        .borrow_mut()
        .insert(face.into(), [32.0 * low, 32.0 * high]);
    kernel.face_areas.borrow_mut().insert(
        face.into(),
        std::f64::consts::PI * (low + high) * (length + over) / half_angle.cos(),
    );
}

/// The plate (F1), `thick`, and its holes (F2), `deep`, tapped 1/2-14 NPT
/// with Tapered; the machine has a 17.5 mm drill (T3) and a 20 mm spot drill
/// of 90 degrees (T4).
fn tapped(thick: f64, deep: f64) -> Document<MockKernel> {
    let whole = deep < TAPER;
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.taper_takes_whole_face.set(whole);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        Plane {
            origin: [0.0, 0.0, thick],
            normal: UP,
        },
    );
    // The walls as drilled: what the Hole feature threads.
    let drilled = |kernel: &MockKernel, length: f64| {
        for (i, x) in X.into_iter().enumerate() {
            let face = format!("F2:hole{i}.wall");
            let low = [x, Y, thick - deep];
            wall(kernel, &face, low, UP, DRILL, length, true, 1.0);
        }
    };
    drilled(&kernel, deep);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 70, "width": 40, "height": thick, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "hole",
             "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                           "points": [[X[0], Y, thick], [X[1], Y, thick]]},
             "diameter": DRILL, "extent": {"type": "distance", "depth": deep},
             "thread": {"standard": "npt", "designation": "1/2-14 NPT", "taper": true}}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": 3, "name": "17.5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
                "diameter": 17.5, "flute_length": 60, "length": 80,
                "cutting": {"spindle_rpm": 8000, "feed": 300, "plunge_feed": 300}}},
            {"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": 4, "name": "20 mm spot drill", "shape": {"kind": "spot_drill", "point_angle": 90},
                "diameter": 20, "flute_length": 12, "length": 50,
                "cutting": {"spindle_rpm": 8000, "feed": 300, "plunge_feed": 300}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "router"}},
        ]),
    );
    // What the cone leaves of them, and the cone.
    if !whole {
        drilled(doc.kernel(), deep - TAPER);
    }
    for (i, x) in X.into_iter().enumerate() {
        // (The kernel numbers the cone's face when it takes the whole wall.)
        let piece = if whole { "#1" } else { "" };
        let face = format!("F2:thread_taper(F2:hole{i}.wall){piece}");
        cone(&doc, &face, x, thick, deep.min(TAPER), false);
    }
    doc
}

fn holes(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_holes", "setup": 1}))
}

/// The holes found: x, diameter, top, bottom, end, countersunk, partial,
/// open and the number of steps.
#[allow(clippy::type_complexity)]
fn found(answer: &Value) -> Vec<(f64, f64, f64, f64, String, [bool; 3], usize)> {
    let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            assert_eq!(h["thread"]["designation"], json!("1/2-14 NPT"), "{h:#}");
            (
                number(&h["center"][0]),
                number(&h["diameter"]),
                number(&h["top"]),
                number(&h["bottom"]),
                h["end"].as_str().unwrap_or("-").to_owned(),
                ["countersink", "partial", "open"].map(|key| h[key] == json!(true)),
                h["steps"].as_array().unwrap().len(),
            )
        })
        .collect()
}

/// Both holes from the face to `bottom`, ending as `end` says.
fn assert_found(answer: &Value, bottom: f64, end: &str) {
    let hole = |x: f64| {
        let flags = [false, false, true];
        (x, 17.473, 0.0, bottom, end.to_owned(), flags, 1)
    };
    assert_eq!(found(answer), X.map(hole), "{answer:#}");
    assert_eq!(answer["groups"].as_array().unwrap().len(), 1, "{answer:#}");
    assert_eq!(answer["groups"][0]["count"], json!(2), "{answer:#}");
}

/// Make Hole Operations with a Spot as wide as the 17.5 mm drill: 8.75 mm
/// deep from the face, and one Drill of both holes to their `bottom`; added
/// as planned, they generate.
fn assert_drilled(doc: &mut Document<MockKernel>, bottom: f64) {
    let plan = query(
        doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot_diameter": 17.5,
               "tools": [{"group": 0, "tool": 3}], "spot_tool": 4}),
    );
    let row = &plan["rows"][0];
    assert_eq!(row["ticked"], json!(true), "{plan:#}");
    assert_eq!(row["depth"], json!(-bottom), "{plan:#}");
    assert!(
        !row["note"].as_str().unwrap().contains("Stepped"),
        "{plan:#}"
    );
    let operations = plan["operations"].as_array().unwrap().clone();
    assert_eq!(operations.len(), 2, "{plan:#}");
    let (spot, drill) = (&operations[0], &operations[1]);
    assert_eq!(spot["kind"]["cycle"], json!("spot"), "{plan:#}");
    assert_eq!(spot["depths"]["bottom"], json!(-8.75), "{plan:#}");
    assert_eq!(drill["depths"]["bottom"], json!(bottom), "{plan:#}");
    assert_eq!(drill["kind"]["tip_through"], json!(true), "{plan:#}");
    for key in ["same_depth", "same_top"] {
        assert_eq!(drill["kind"]["holes"][key], json!(true), "{plan:#}");
    }
    for operation in operations {
        let id = command(
            doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        )["operation"]
            .clone();
        // Picked by one hole, its rule adds the other.
        let answer = query(
            doc,
            json!({"query": "cam_holes", "setup": 1, "operation": id}),
        );
        assert_eq!(
            answer["drilled"],
            json!({"picked": [0], "added": [1]}),
            "{answer:#}"
        );
    }
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    for operation in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(operation["state"], json!("up_to_date"), "{generated:#}");
    }
}

#[test]
fn a_taper_ending_in_the_plate_is_a_part_of_its_hole() {
    let mut doc = tapped(25.0, 25.0);
    let answer = holes(&doc);
    assert_found(&answer, -25.0, "through");
    // The wall's cylinder first: what a drilling picks.
    assert_eq!(
        answer["holes"][0]["faces"],
        json!(["F2:hole0.wall", "F2:thread_taper(F2:hole0.wall)"]),
        "{answer:#}"
    );
    assert_drilled(&mut doc, -25.0);
}

#[test]
fn a_taper_through_the_whole_plate_is_found() {
    let mut doc = tapped(10.0, 10.0);
    assert_found(&holes(&doc), -10.0, "through");
    assert_drilled(&mut doc, -10.0);
}

/// A blind hole less deep than its taper, over a drill's point: the point
/// is as wide as the drill, narrower than the cone over it.
#[test]
fn a_taper_down_to_a_drill_point_is_a_blind_hole() {
    let doc = tapped(25.0, 10.0);
    for (i, x) in X.into_iter().enumerate() {
        doc.kernel().surfaces.borrow_mut().insert(
            format!("F2:hole{i}.tip"),
            SurfaceGeometry::Cone {
                origin: [x, Y, 15.0],
                axis: UP,
                radius: DRILL / 2.0,
                half_angle: 59f64.to_radians(),
            },
        );
    }
    assert_found(&holes(&doc), -10.0, "drill_point");
}

/// A 22 mm countersink of 90 degrees over the first hole: still one, the
/// hole's top where it is as wide as the drill, as with any other thread.
/// (The thread's cone runs a little into it.)
#[test]
fn a_real_countersink_over_a_taper_stays_one() {
    let mut doc = tapped(25.0, 25.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "cylinder",
            "plane": {"origin": [0, 0, 24], "normal": [0, 0, 1]}, "center": [X[0], Y],
            "diameter": 22, "height": 1, "operation": "cut"}}),
    );
    let sunk = (22.0 - DRILL) / 2.0;
    let start = 25.0 - sunk;
    doc.kernel().surfaces.borrow_mut().insert(
        "F3:bottom".into(),
        SurfaceGeometry::Cone {
            origin: [X[0], Y, start],
            axis: UP,
            radius: DRILL / 2.0,
            half_angle: 45f64.to_radians(),
        },
    );
    let left = start - TAPER;
    let low = [X[0], Y, 0.0];
    wall(
        doc.kernel(),
        "F2:hole0.wall",
        low,
        UP,
        DRILL,
        left,
        true,
        1.0,
    );
    let face = "F2:thread_taper(F2:hole0.wall)";
    cone(&doc, face, X[0], start, TAPER, true);
    let answer = holes(&doc);
    let found = found(&answer);
    let through = |x: f64, top: f64, sunk: bool| {
        let flags = [sunk, false, true];
        (x, 17.473, top, -25.0, "through".to_owned(), flags, 1)
    };
    assert_eq!(found.len(), 2, "{answer:#}");
    for hole in [through(X[0], -2.263, true), through(X[1], 0.0, false)] {
        assert!(found.contains(&hole), "{hole:?}: {answer:#}");
    }
}
