// SPDX-License-Identifier: MIT
//! Path features of 10 mm pieces at the origin and 215 km from it
//! (mitcad#3563, a follow-up of mitcad#3555), with the mock kernel: a
//! Sweep (curves listed out of order and a chained selection), a Pipe, a
//! Rib, a Loft of curve sections with a rail, a Boundary Surface (a loop of
//! two runs and a network) and a Pipe along a 3D sketch's curves.
//!
//! The paths joined their pieces' ends within 1e-6 of the largest
//! coordinate: 215 mm 215 km from the origin, where the ends of each 10 mm
//! line became one point ("closes on itself") and a U whose ends lie 10 mm
//! apart was a closed path. They now join within `curves::join_tolerance`
//! (core/model-base/src/curves.rs), by the pieces' size wherever they lie.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The reported distance from the origin (mm), along -X.
const FAR: f64 = 215_000_000.0;

/// Where the pieces start along X.
const PLACES: [f64; 2] = [0.0, -FAR];

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not a text: {value}"))
        .to_owned()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// The feature built; at `x0` in the message.
fn assert_built(doc: &Document<MockKernel>, uid: FeatureUid, x0: f64) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert_eq!(status, FeatureStatus::Ok, "at {x0}");
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The kernel's last spec starting with `prefix`.
fn last_spec(doc: &Document<MockKernel>, prefix: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with(prefix))
        .cloned()
        .unwrap_or_else(|| panic!("no {prefix:?} spec"))
}

/// A planar sketch on `plane` of lines c5, c6, c7 (and c8 back to the
/// start when `closed`) through the corners p1 to p4 in turn: its uid.
fn lines_sketch(
    doc: &mut Document<MockKernel>,
    plane: &str,
    corners: [[f64; 2]; 4],
    closed: bool,
) -> String {
    let mut entities: Vec<Value> = corners
        .iter()
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "type": "point", "at": at}))
        .collect();
    let lines = if closed { 4 } else { 3 };
    for i in 0..lines {
        entities.push(json!({"id": format!("c{}", i + 5), "type": "line",
                             "start": format!("p{}", i + 1),
                             "end": format!("p{}", (i + 1) % 4 + 1)}));
    }
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": plane,
               "entities": entities}}),
    );
    text(&made["uid"])
}

/// The corners of a 10 mm square from (x0, y0): a U of three 10 mm lines
/// through them (c5 along x, c6 up, c7 back), its ends 10 mm apart.
fn square(x0: f64, y0: f64) -> [[f64; 2]; 4] {
    [
        [x0, y0],
        [x0 + 10.0, y0],
        [x0 + 10.0, y0 + 10.0],
        [x0, y0 + 10.0],
    ]
}

/// A sketch on YZ whose origin is (x0, 0, 0) (a construction point there
/// away from the origin) with a 2 mm circle about it: the sketch's uid and
/// its region's key.
fn profile(doc: &mut Document<MockKernel>, x0: f64) -> (String, String) {
    let mut create = json!({"cmd": "sketch.create", "plane": "yz"});
    if x0 != 0.0 {
        let point = command(
            doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_point",
                   "definition": {"type": "fixed", "point": [x0, 0.0, 0.0]}}}),
        );
        create["origin"] = json!({"point": text(&point["uid"])});
    }
    let sketch = text(&command(doc, create)["uid"]);
    command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 0], "diameter": 2}),
    );
    let key = region_key(doc, &sketch);
    (sketch, key)
}

/// The key of the sketch's one region.
fn region_key(doc: &Document<MockKernel>, sketch: &str) -> String {
    let query = json!({"query": "sketch", "uid": sketch}).to_string();
    let s: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{s}");
    text(&regions[0]["key"])
}

/// A 30 mm block 5 mm high round the U from (x0, 0), for a rib to join
/// (Sketch1 F1, Extrude1 F2): its body.
fn block(doc: &mut Document<MockKernel>, x0: f64) -> String {
    let corners = [
        [x0 - 10.0, -10.0],
        [x0 + 20.0, -10.0],
        [x0 + 20.0, 20.0],
        [x0 - 10.0, 20.0],
    ];
    let sketch = lines_sketch(doc, "xy", corners, true);
    let key = region_key(doc, &sketch);
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": key}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    format!("{}.b0", text(&made["uid"]))
}

#[test]
fn a_sweep_runs_along_10_mm_pieces_far_from_the_origin() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let path = lines_sketch(&mut doc, "xy", square(x0, 0.0), false);
        let (sketch, region) = profile(&mut doc, x0);
        // Listed out of order, and the first curve chained to the rest.
        for curves in [
            json!({"sketch": path, "curves": ["c5", "c7", "c6"]}),
            json!({"sketch": path, "curves": ["c5"], "chain": true}),
        ] {
            let uid = add(
                &mut doc,
                json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
                       "path": curves, "operation": "new_body"}),
            );
            assert_built(&doc, uid, x0);
            // One open path from the U's free end: swept to both ends.
            let spec = last_spec(&doc, "sweep ");
            assert!(
                spec.contains(" path c5,c6,c7 extents 1 1 "),
                "at {x0}: {spec}"
            );
        }
    }
}

#[test]
fn a_pipe_runs_along_10_mm_pieces_far_from_the_origin() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let path = lines_sketch(&mut doc, "xy", square(x0, 0.0), false);
        let curves = json!({"sketch": path, "curves": ["c6", "c5", "c7"]});
        let uid = add(
            &mut doc,
            json!({"type": "pipe", "path": curves, "size": 2, "operation": "new_body"}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "pipe ");
        assert!(
            spec.contains(" path c5,c6,c7 extents 1 0 "),
            "at {x0}: {spec}"
        );
        // Open, its ends 10 mm apart: no second fraction.
        let uid = add(
            &mut doc,
            json!({"type": "pipe", "path": curves, "size": 2,
                   "extent": {"type": "partial", "fraction": 0.5, "fraction2": 0.2},
                   "operation": "new_body"}),
        );
        let message = error(&doc, uid);
        assert!(
            message.contains("only a pipe along a closed path has a second fraction"),
            "at {x0}: {message}"
        );
    }
}

#[test]
fn a_rib_of_10_mm_pieces_far_from_the_origin_is_one_open_chain() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        // A rib joins a body: the block round it.
        let body = block(&mut doc, x0);
        let curves = lines_sketch(&mut doc, "xy", square(x0, 0.0), false);
        let uid = add(
            &mut doc,
            json!({"type": "rib", "curves": {"sketch": curves, "curves": ["c6", "c5", "c7"]},
                   "thickness": 2, "extent": {"type": "depth", "depth": 5},
                   "participants": [body]}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "rib ");
        assert!(
            spec.contains(" chains c5,c6,c7 thickness 2 "),
            "at {x0}: {spec}"
        );
    }
}

#[test]
fn a_loft_of_10_mm_pieces_far_from_the_origin_has_its_sections_and_rail() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        // Two U sections, on XY and on XZ, and a rail of three 10 mm lines
        // on XZ from the first one's corner to the second one's.
        let first = lines_sketch(&mut doc, "xy", square(x0, 0.0), false);
        let second = lines_sketch(&mut doc, "xz", square(x0, 20.0), false);
        let rail = lines_sketch(
            &mut doc,
            "xz",
            [[x0, 0.0], [x0, 10.0], [x0 + 10.0, 10.0], [x0 + 10.0, 20.0]],
            false,
        );
        let uid = add(
            &mut doc,
            json!({"type": "loft", "sections": [
                    {"type": "curves", "sketch": first, "curves": ["c7", "c5", "c6"]},
                    {"type": "curves", "sketch": second, "curves": ["c5", "c6", "c7"]}],
                   "rails": [{"sketch": rail, "curves": ["c5", "c7", "c6"]}],
                   "surface": true, "operation": "new_body"}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "loft ");
        // Each section one chain of its three lines, the rail one path.
        let sections =
            spec.matches("chain c5>c6>c7").count() + spec.matches("chain c7>c6>c5").count();
        assert_eq!(sections, 2, "at {x0}: {spec}");
        assert!(
            spec.contains(" rails c5,c6,c7") || spec.contains(" rails c7,c6,c5"),
            "at {x0}: {spec}"
        );
    }
}

#[test]
fn a_boundary_surface_of_10_mm_pieces_far_from_the_origin_closes_its_loop() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let sketch = lines_sketch(&mut doc, "xy", square(x0, 0.0), true);
        // A loop of two runs of two lines each.
        let uid = add(
            &mut doc,
            json!({"type": "boundary_surface", "boundary": [
                {"sketch": sketch, "curves": ["c5", "c6"]},
                {"sketch": sketch, "curves": ["c7", "c8"]}]}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "boundary_surface");
        assert!(
            spec.ends_with(": loop [curves c5>c6 g0; curves c7>c8 g0])"),
            "at {x0}: {spec}"
        );
        // A network of single lines: each its own curve, not a point.
        let curve = |c: &str| json!({"sketch": sketch, "curves": [c]});
        let uid = add(
            &mut doc,
            json!({"type": "boundary_surface", "u": [curve("c5"), curve("c7")],
                   "v": [curve("c6"), curve("c8")]}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "boundary_surface");
        assert!(
            spec.ends_with(": u [curves c5 g0; curves c7 g0] v [curves c6 g0; curves c8 g0])"),
            "at {x0}: {spec}"
        );
    }
}

#[test]
fn a_pipe_along_a_3d_sketch_far_from_the_origin_is_open() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let sketch = text(&command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]);
        // A U of three 10 mm lines, each from the end of the one before.
        let mut start = json!([x0, 0.0, 0.0]);
        let mut lines = Vec::new();
        for end in [
            [x0 + 10.0, 0.0, 0.0],
            [x0 + 10.0, 10.0, 0.0],
            [x0, 10.0, 0.0],
        ] {
            let made = command(
                &mut doc,
                json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": start,
                       "end": end}),
            );
            lines.push(text(&made["made"][0]));
            start = made["end"].clone();
        }
        let path = json!({"spatial_sketch": sketch, "curves": lines});
        let uid = add(
            &mut doc,
            json!({"type": "pipe", "path": path, "size": 2, "operation": "new_body"}),
        );
        assert_built(&doc, uid, x0);
        let spec = last_spec(&doc, "pipe ");
        assert!(
            spec.contains(&format!(" path {} extents 1 0 ", lines.join(","))),
            "at {x0}: {spec}"
        );
        // Its ends 10 mm apart: open (a share of the coordinates, 215 mm,
        // called it closed), so no second fraction.
        let uid = add(
            &mut doc,
            json!({"type": "pipe", "path": path, "size": 2,
                   "extent": {"type": "partial", "fraction": 0.5, "fraction2": 0.2},
                   "operation": "new_body"}),
        );
        let message = error(&doc, uid);
        assert!(
            message.contains("only a pipe along a closed path has a second fraction"),
            "at {x0}: {message}"
        );
    }
}
