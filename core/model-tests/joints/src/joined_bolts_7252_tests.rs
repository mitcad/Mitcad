// SPDX-License-Identifier: MIT
//! The bolts a simulation finds by modelled threads on bodies that were
//! joined to others, or copied, after the thread (mitcad#7252): a shank 8
//! across and 24 long with an M8 thread, joined to a head that is the
//! Combine's target, through two plates. Each is found where the
//! moves and scales of the body it was on put it before the join and those of
//! the joined body after it, at the size its thread has there.
//!
//! The mock kernel is told what fills the head's body and the plates. The
//! real kernel's: `cli.simulation_bolts_thread`.

use serde_json::{Value, json};

use mitcad_model::kernel::{Axis, BoundingBox, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

use super::holes_6920::run;

/// Adds a feature, which must be built; its uid.
#[track_caller]
fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let answer = run(doc, json!({"cmd": "add_feature", "def": def}));
    let uid = answer["uid"].as_str().unwrap().to_owned();
    let status = doc.status(uid.parse().unwrap());
    assert_eq!(status, Some(&FeatureStatus::Ok), "{uid}: {def}");
    uid
}

/// The head (F1), 14 across and 5 high.
fn head() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 14, "height": 5,
               "operation": "new_body"}),
    );
    doc
}

/// A shank 24 long up from the height `low` at (`x`, 0) with a modelled M8
/// thread, joined to `body` or a body of its own; the uids of the two
/// features.
fn shank(doc: &mut Document<MockKernel>, x: f64, low: f64, body: Option<&str>) -> [String; 2] {
    let operation = body.map_or("new_body", |_| "join");
    let bar = add(
        doc,
        json!({"type": "cylinder",
               "plane": {"origin": [0, 0, low], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "center": [x, 0], "diameter": 8, "height": 24, "operation": operation}),
    );
    let side = format!("{bar}:side0");
    let round = Cylinder {
        axis: Axis {
            origin: [x, 0.0, low],
            direction: [0.0, 0.0, 1.0],
        },
        radius: 4.0,
        length: 24.0,
        internal: false,
    };
    let kernel = doc.kernel();
    kernel
        .face_cylinders
        .borrow_mut()
        .insert(side.clone(), round);
    let body = body.map_or_else(|| format!("{bar}.b0"), str::to_owned);
    let thread = add(
        doc,
        json!({"type": "thread", "faces": [{"body": body, "face": side}],
               "thread": {"designation": "M8"}, "modeled": true}),
    );
    [bar, thread]
}

/// The head, and beside it the threaded shank (F2.b0) up from z = 0 at
/// x = 100.
fn head_and_shank() -> Document<MockKernel> {
    let mut doc = head();
    let [bar, _] = shank(&mut doc, 100.0, 0.0, None);
    assert_eq!(bar, "F2");
    doc
}

fn moved(doc: &mut Document<MockKernel>, body: &str, [x, y, z]: [f64; 3], copy: bool) -> String {
    add(
        doc,
        json!({"type": "move", "bodies": [body], "copy": copy,
               "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}}),
    )
}

/// Scales `body` about the origin by `factors` along X, Y and Z.
fn scaled(doc: &mut Document<MockKernel>, body: &str, factors: [f64; 3]) {
    let [x, y, z] = factors;
    add(
        doc,
        json!({"type": "scale", "bodies": [body],
               "point": {"type": "fixed", "point": [0, 0, 0]},
               "scale": {"type": "non_uniform", "x": x, "y": y, "z": z}}),
    );
}

fn combine(doc: &mut Document<MockKernel>, target: &str, tool: Value, operation: &str) {
    add(
        doc,
        json!({"type": "combine", "target": target, "tools": [tool], "operation": operation}),
    );
}

/// A square bar about the vertical line at `x`, `half` from it to its sides.
fn about(x: f64, half: f64, [low, high]: [f64; 2]) -> BoundingBox {
    BoundingBox {
        min: [x - half, -half, low],
        max: [x + half, half, high],
    }
}

/// Tells the kernel what fills the shapes that have `face`.
fn fill(doc: &Document<MockKernel>, face: &str, boxes: Vec<BoundingBox>) {
    let kernel = doc.kernel();
    kernel.filled.borrow_mut().insert(face.to_owned(), boxes);
}

/// Two plates on each other under z = 0, each `thick`, from x = -50 to 250,
/// with square holes `half` wide to each side at each of `holes`, from the
/// lowest x; their bodies.
fn plates(doc: &mut Document<MockKernel>, thick: f64, holes: &[f64], half: f64) -> [String; 2] {
    [1.0, 2.0].map(|k| {
        let (low, high) = (-k * thick, (1.0 - k) * thick);
        let uid = add(
            doc,
            json!({"type": "box",
                   "plane": {"origin": [0, 0, low], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "corner": [-50, -30], "length": 300, "width": 60, "height": thick,
                   "operation": "new_body"}),
        );
        let part = |x: [f64; 2], y: [f64; 2]| BoundingBox {
            min: [x[0], y[0], low],
            max: [x[1], y[1], high],
        };
        let mut boxes = vec![
            part([-50.0, 250.0], [-30.0, -half]),
            part([-50.0, 250.0], [half, 30.0]),
        ];
        let mut from = -50.0;
        for x in holes {
            boxes.push(part([from, x - half], [-half, half]));
            from = x + half;
        }
        boxes.push(part([from, 250.0], [-half, half]));
        fill(doc, &format!("{uid}:top"), boxes);
        format!("{uid}.b0")
    })
}

/// The bolts found in a study of `bodies` and the two plates.
fn bolts(doc: &mut Document<MockKernel>, bodies: &[&str], plates: &[String; 2]) -> Vec<Value> {
    let bodies: Vec<&str> = bodies
        .iter()
        .copied()
        .chain(plates.iter().map(String::as_str))
        .collect();
    run(
        doc,
        json!({"cmd": "add_simulation_study", "name": "Joint", "bodies": bodies,
               "auto_contacts": false}),
    );
    let found = run(
        doc,
        json!({"cmd": "find_simulation_bolts", "name": "Joint"}),
    );
    found["bolts"].as_array().unwrap().clone()
}

/// Checks a bolt on `body`: its section at `at`, its head up, and its
/// thread's size.
#[track_caller]
fn assert_bolt(bolt: &Value, body: &str, at: [f64; 3], diameter: f64, pitch: f64) {
    let near = |value: &Value, wanted: f64| (value.as_f64().unwrap() - wanted).abs() < 1e-9;
    assert_eq!(bolt["body"], json!(body), "{bolt:#}");
    let section = &bolt["section"];
    for k in 0..3 {
        assert!(near(&section["origin"][k], at[k]), "{bolt:#}");
        let up = [0.0, 0.0, 1.0][k];
        assert!(near(&section["direction"][k], up), "{bolt:#}");
    }
    let nominal = &bolt["nominal"];
    assert_eq!(nominal["source"], json!("thread"), "{bolt:#}");
    assert!(near(&nominal["diameter"], diameter), "{bolt:#}");
    assert!(near(&nominal["pitch"], pitch), "{bolt:#}");
}

/// The reported case: the shank moved under the head and joined to it, and
/// the whole scaled by 1.5, which makes its M8 an M12.
#[test]
fn a_bolt_is_found_by_its_thread_after_its_shank_was_joined_to_its_head() {
    let mut doc = head_and_shank();
    moved(&mut doc, "F2.b0", [-100.0, 0.0, -24.0], false);
    combine(&mut doc, "F1.b0", json!("F2.b0"), "join");
    scaled(&mut doc, "F1.b0", [1.5; 3]);
    let through = plates(&mut doc, 12.0, &[0.0], 6.5);
    let bolt = vec![about(0.0, 10.5, [0.0, 7.5]), about(0.0, 6.0, [-36.0, 0.0])];
    fill(&doc, "F1:top", bolt);

    let found = bolts(&mut doc, &["F1.b0"], &through);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_bolt(&found[0], "F1.b0", [0.0, 0.0, -6.0], 12.0, 1.75);
}

/// What either body was scaled by before the join: the shank's is the
/// thread's, the head's, which would leave it oval, is not. The joined body
/// moved after that, and a copy of it, are bolts too.
#[test]
fn a_joined_shank_has_its_own_bodys_scales_and_so_has_its_copy() {
    let mut doc = head_and_shank();
    scaled(&mut doc, "F1.b0", [1.5, 1.6, 1.0]);
    scaled(&mut doc, "F2.b0", [1.5; 3]);
    moved(&mut doc, "F2.b0", [-150.0, 0.0, -36.0], false);
    combine(&mut doc, "F1.b0", json!("F2.b0"), "join");
    moved(&mut doc, "F1.b0", [20.0, 0.0, 0.0], false);
    let copy = moved(&mut doc, "F1.b0", [100.0, 0.0, 0.0], true);
    let through = plates(&mut doc, 12.0, &[20.0, 120.0], 6.5);
    let bolt = |x: f64| vec![about(x, 10.5, [0.0, 5.0]), about(x, 6.0, [-36.0, 0.0])];
    fill(&doc, "F1:top", bolt(20.0));
    fill(&doc, &format!("{copy}:inst1(F1:top)"), bolt(120.0));

    let copy = format!("{copy}.b0");
    let found = bolts(&mut doc, &["F1.b0", &copy], &through);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_bolt(&found[0], "F1.b0", [20.0, 0.0, -6.0], 12.0, 1.75);
    assert_bolt(&found[1], &copy, [120.0, 0.0, -6.0], 12.0, 1.75);
}

/// A shank of another component is joined where its occurrence shows it.
#[test]
fn a_linked_shank_is_where_the_join_read_it() {
    let mut doc = head();
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Shank",
               "transform": {"translation": [40, 0, -24]}}),
    );
    let [bar, _] = shank(&mut doc, -40.0, 0.0, None);
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let tool = json!({"body": format!("{bar}.b0"), "occurrence": "O1"});
    combine(&mut doc, "F1.b0", tool, "join");
    let through = plates(&mut doc, 8.0, &[0.0], 4.5);
    let bolt = vec![about(0.0, 7.0, [0.0, 5.0]), about(0.0, 4.0, [-24.0, 0.0])];
    fill(&doc, "F1:top", bolt);

    let found = bolts(&mut doc, &["F1.b0"], &through);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_bolt(&found[0], "F1.b0", [0.0, 0.0, -4.0], 8.0, 1.25);
}

/// Two threaded legs on one head, the second a pattern's copy of the first
/// and its thread: the leg that goes through the plates makes the bolt.
#[test]
fn a_leg_that_a_pattern_built_again_is_a_bolts_shank_too() {
    let mut doc = Document::new(MockKernel::default());
    // The head reaches over both legs.
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-7, -7], "length": 54, "width": 14,
               "height": 5, "operation": "new_body"}),
    );
    let leg = shank(&mut doc, 0.0, -24.0, Some("F1.b0"));
    add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": leg},
               "direction1": {"axis": "x", "quantity": 2, "distance": 40},
               "distance_type": "spacing", "compute": "adjust"}),
    );
    let through = plates(&mut doc, 8.0, &[40.0], 4.5);
    let yoke = BoundingBox {
        min: [-7.0, -7.0, 0.0],
        max: [47.0, 7.0, 5.0],
    };
    let legs = [0.0, 40.0].map(|x| about(x, 4.0, [-24.0, 0.0]));
    fill(&doc, "F1:top", vec![yoke, legs[0], legs[1]]);

    let found = bolts(&mut doc, &["F1.b0"], &through);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_bolt(&found[0], "F1.b0", [40.0, 0.0, -4.0], 8.0, 1.25);
}

/// A threaded shank cut out of the end of a pin leaves its walls there, and
/// makes no bolt of the pin.
#[test]
fn a_pin_that_a_threaded_shank_was_cut_out_of_is_no_bolt() {
    let mut doc = Document::new(MockKernel::default());
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 30,
               "operation": "new_body"}),
    );
    let [bar, _] = shank(&mut doc, 0.0, 0.0, None);
    moved(&mut doc, "F1.b0", [0.0, 0.0, -24.0], false);
    combine(&mut doc, "F1.b0", json!(format!("{bar}.b0")), "cut");
    let through = plates(&mut doc, 8.0, &[0.0], 5.5);
    // (Hollow from z = 0 up.)
    fill(&doc, "F1:top", vec![about(0.0, 5.0, [-24.0, 0.0])]);

    let found = bolts(&mut doc, &["F1.b0"], &through);
    assert!(found.is_empty(), "{found:#?}");
}
