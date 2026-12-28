// SPDX-License-Identifier: MIT
//! Positions given by formulas follow their parameters, and holes and
//! cylinders measured from edges keep their distances (mitcad#7141), on the
//! mock kernel: each place as saved, and after a change of its parameters.

use mitcad_model::testing::MockKernel;
use mitcad_model::{Datum, Document, FeatureDef, FeatureUid, ParamId};
use serde_json::{Value, json};

use super::*;

type Vec3 = [f64; 3];
/// A place as a function of the parameters `w` and `h`.
type Place = fn(f64, f64) -> Vec3;

/// A design of the pinned format with the parameters `w` (40 mm) and `h`
/// (10 mm) and a 100 x 60 plate as high as `h`, then `features`.
fn design(features: Vec<Value>) -> Value {
    let mut all = vec![
        json!({"id": 1, "name": "Plate", "type": "box", "body_names": ["Plate"],
        "corner": [0, 0, 0], "length": "100", "width": "60", "height": "h",
        "operation": "new_body"}),
    ];
    all.extend(features);
    json!({"format": format!("solidcraft/{}", mitcad_solidcraft::format::PINNED),
        "name": "Follow", "units": "mm",
        "params": [{"name": "w", "expr": "40 mm", "unit": "mm"},
                   {"name": "h", "expr": "10 mm", "unit": "mm"}],
        "features": all})
}

fn import(design: Value) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // A box's sides are planes on its bounds, its edges where they meet.
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().edge_paths.set(true);
    // A cut takes material from inside the plate.
    doc.kernel().cuts_keep_bounds.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "p.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    (doc, report)
}

/// The step came in whole: every position follows, nothing is noted.
fn assert_parametric(report: &SolidcraftReport, name: &str) {
    let f = report
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no record of {name}"));
    assert_eq!(f.outcome, Outcome::Parametric, "{name}: {:?}", f.notes);
}

fn feature<'d>(doc: &'d Document<MockKernel>, name: &str) -> (FeatureUid, &'d FeatureDef) {
    let f = doc
        .features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"));
    assert!(
        doc.status(f.uid).is_some_and(|s| s.is_ok()),
        "{name}: {:?}",
        doc.status(f.uid)
    );
    (f.uid, &f.def)
}

/// The three numbers after `before` in the kernel's newest call that starts
/// with `call`.
fn numbers_of_call(doc: &Document<MockKernel>, call: &str, before: &str) -> Vec3 {
    let specs = doc.kernel().specs.borrow();
    let spec = specs
        .iter()
        .rev()
        .find(|s| s.starts_with(call))
        .unwrap_or_else(|| panic!("no call {call}"));
    let from = spec.find(before).expect("the call's place") + before.len();
    let to = spec[from..].find(']').expect("the place's end") + from;
    let read: Vec<f64> = spec[from..to]
        .split(',')
        .map(|n| n.trim().parse().expect("a number"))
        .collect();
    read.try_into().expect("three numbers")
}

/// Where a step stands: a primitive's frame, a hole's or a coil's start, a
/// circular pattern's axis, a cell grid's anchor.
fn place(doc: &Document<MockKernel>, name: &str) -> Vec3 {
    let (uid, def) = feature(doc, name);
    match def {
        FeatureDef::Hole(_) => numbers_of_call(doc, &format!("hole {uid} "), "at [(["),
        FeatureDef::Coil(_) => numbers_of_call(doc, &format!("coil {uid} "), "at ["),
        FeatureDef::CircularPattern(p) => doc.resolve_axis(&p.axis).unwrap().origin,
        FeatureDef::CellGrid(g) => {
            let anchor = g.anchor.as_ref().expect("the grid's anchor");
            doc.resolve_point(anchor).unwrap()
        }
        // The mock kernel starts a primitive's bounds at its frame's origin.
        _ => {
            let body = doc
                .bodies()
                .into_iter()
                .find(|b| b.name == name)
                .unwrap_or_else(|| panic!("no body {name}"));
            doc.body_shape(body.uid).unwrap().bounds.unwrap().min
        }
    }
}

/// Where the kernel built the cylinder `name`, also one joined to a body
/// (the body's bounds are the whole's): its frame's origin in the body's
/// history.
fn built_at(doc: &Document<MockKernel>, name: &str) -> Vec3 {
    let (uid, _) = feature(doc, name);
    let call = format!("cylinder({uid}:");
    let history = doc
        .bodies()
        .into_iter()
        .filter_map(|b| doc.body_shape(b.uid))
        .map(|shape| shape.history.as_str())
        .find(|history| history.contains(&call))
        .unwrap_or_else(|| panic!("no body has {name}"));
    let from = history.find(&call).expect("the call");
    let (_, at) = history[from..].split_once('@').expect("its place");
    let (at, _) = at.split_once(')').expect("the place's end");
    let read: Vec<f64> = at
        .split(',')
        .map(|n| n.parse().expect("a number"))
        .collect();
    read.try_into().expect("three numbers")
}

fn assert_near(what: &str, got: Vec3, expected: Vec3) {
    assert!(
        (0..3).all(|i| (got[i] - expected[i]).abs() < 1e-9),
        "{what}: {got:?}, expected {expected:?}"
    );
}

/// The parameters `w` and `h` before and after the change.
const VALUES: [(f64, f64); 2] = [(40.0, 10.0), (60.0, 14.0)];

fn change(doc: &mut Document<MockKernel>) {
    let (w, h) = VALUES[1];
    doc.set_parameter_expression("w", &format!("{w} mm"), None)
        .unwrap();
    doc.set_parameter_expression("h", &format!("{h} mm"), None)
        .unwrap();
}

/// Checks each step's place, given as a function of `w` and `h`, as saved
/// and after the change.
fn assert_follow(features: Vec<Value>, places: &[(&str, Place)]) {
    let (mut doc, report) = import(design(features));
    for (name, _) in places {
        assert_parametric(&report, name);
    }
    for (i, (w, h)) in VALUES.into_iter().enumerate() {
        if i == 1 {
            change(&mut doc);
        }
        for (name, at) in places {
            assert_near(&format!("{name} at w {w}"), place(&doc, name), at(w, h));
        }
    }
}

/// Cylinders, cones, spheres and tori at formulas, on the three origin
/// planes, against an axis and along an oblique one.
#[test]
fn primitives_follow_their_positions_along_every_axis() {
    let body = |id: u64, name: &str, kind: &str, more: Value| {
        let mut v = json!({"id": id, "name": name, "type": kind, "body_names": [name],
            "operation": "new_body"});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let base = json!(["w / 2", "h + 1 mm", "w - h"]);
    let cylinder = |id, name, axis: Value| {
        body(
            id,
            name,
            "cylinder",
            json!({"base": base, "axis": axis, "radius": "2", "height": "5"}),
        )
    };
    let at = |w: f64, h: f64| [w / 2.0, h + 1.0, w - h];
    assert_follow(
        vec![
            cylinder(2, "AlongZ", json!([0, 0, 1])),
            cylinder(3, "AlongY", json!([0, 1, 0])),
            cylinder(4, "AlongX", json!([1, 0, 0])),
            cylinder(5, "AgainstZ", json!([0, 0, -1])),
            cylinder(6, "AgainstY", json!([0, -1, 0])),
            cylinder(7, "AgainstX", json!([-1, 0, 0])),
            cylinder(8, "Oblique", json!([0.0, 0.6, 0.8])),
            body(
                9,
                "Cone",
                "cone",
                json!({"base": base, "axis": [1, 0, 0], "radius": "3", "top_radius": "1",
                    "height": "5"}),
            ),
            body(10, "Ball", "sphere", json!({"center": base, "radius": "2"})),
            body(
                11,
                "Ring",
                "torus",
                json!({"center": base, "major": "6", "minor": "1"}),
            ),
            body(
                12,
                "Block",
                "box",
                json!({"corner": base, "length": "4", "width": "4", "height": "4"}),
            ),
        ],
        &[
            ("AlongZ", at),
            ("AlongY", at),
            ("AlongX", at),
            ("AgainstZ", at),
            ("AgainstY", at),
            ("AgainstX", at),
            ("Oblique", at),
            ("Cone", at),
            ("Ball", at),
            ("Ring", at),
            ("Block", at),
        ],
    );
}

/// A box by its centre grows both ways: its corner is the centre less half
/// its size, whichever of the two changes.
#[test]
fn a_box_by_its_centre_grows_both_ways() {
    assert_follow(
        vec![
            json!({"id": 2, "name": "Middle", "type": "box", "body_names": ["Middle"],
                "param_names": ["d1", "d2", "d3"], "corner": ["w", "0", "h"],
                "length": "w / 2", "width": "h", "height": "6", "centred": true,
                "operation": "new_body"}),
        ],
        &[("Middle", |w, h| [w - w / 4.0, -h / 2.0, h - 3.0])],
    );
}

/// Holes, coils, circular patterns and cell grids at formulas.
#[test]
fn holes_coils_patterns_and_cell_grids_follow_their_points() {
    let field = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p2", "pos": [100.0, 0.0], "fixed": true},
            {"id": "p3", "pos": [100.0, 60.0], "fixed": true},
            {"id": "p4", "pos": [0.0, 60.0], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4},
            {"id": "l4", "type": "line", "a": 4, "b": 1}],
        "constraints": []});
    assert_follow(
        vec![
            json!({"id": 2, "name": "Bore", "type": "hole", "position": [20, 5, 10],
                "at": ["w / 2", "5", "h"], "direction": [0, 0, -1], "diameter": "4",
                "hole": {"type": "simple"}}),
            json!({"id": 3, "name": "Spring", "type": "coil", "body_names": ["Spring"],
                "base": ["w / 2", "3", "h"], "diameter": "20", "pitch": "5", "turns": "3",
                "section_size": "2", "operation": "new_body"}),
            json!({"id": 4, "name": "Pin", "type": "cylinder", "body_names": ["Pin"],
                "base": [200, 0, 0], "axis": [0, 0, 1], "radius": "2", "height": "5",
                "operation": "new_body"}),
            json!({"id": 5, "name": "Around", "type": "pattern", "features": [4],
                "pattern": {"type": "circular", "origin": ["w / 2", "h", "0"],
                    "axis": [0, 0, 1], "count": "4", "angle": "360 deg"}}),
            json!({"id": 6, "name": "Field", "type": "sketch",
                "plane": {"type": "origin", "name": "XY"}, "sketch": field}),
            json!({"id": 7, "name": "Vents", "type": "cell_grid", "sketch": 6,
                "profiles": {"type": "all"}, "shape": "hexagon", "size": "8", "web": "2",
                "clip": "whole", "depth": "4", "direction": "positive",
                "anchor": ["w / 2", "h", "0"], "targets": ["Plate"]}),
        ],
        &[
            ("Bore", |w, h| [w / 2.0, 5.0, h]),
            ("Spring", |w, h| [w / 2.0, 3.0, h]),
            ("Around", |w, h| [w / 2.0, h, 0.0]),
            ("Vents", |w, h| [w / 2.0, h, 0.0]),
        ],
    );
}

/// A plane placed by formulas, and planes turned about an axis whose origin
/// is one: in the plane they are turned from, and off it.
#[test]
fn planes_follow_their_origins_and_axes() {
    let (mut doc, report) = import(design(vec![
        json!({"id": 2, "name": "Placed", "type": "construction_plane",
            "plane": {"type": "placed", "origin": ["w / 2", "0", "h"],
                "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}}),
        json!({"id": 3, "name": "Upright", "type": "construction_plane", "param_names": ["a1"],
            "plane": {"type": "at_angle", "base": {"type": "origin", "name": "XY"},
                "axis_origin": ["w / 2", "0", "0"], "axis_dir": [0, 1, 0],
                "angle": "90 deg"}}),
        json!({"id": 4, "name": "Aside", "type": "construction_plane", "param_names": ["a2"],
            "plane": {"type": "at_angle", "base": {"type": "origin", "name": "XY"},
                "axis_origin": ["w / 2", "0", "h"], "axis_dir": [0, 1, 0],
                "angle": "90 deg"}}),
    ]));
    for (i, (w, h)) in VALUES.into_iter().enumerate() {
        if i == 1 {
            change(&mut doc);
        }
        // The plane turned from XY about a line `h` over it lies `h` off
        // that line, on the side its turn takes it to.
        for (name, x) in [
            ("Placed", w / 2.0),
            ("Upright", w / 2.0),
            ("Aside", w / 2.0 - h),
        ] {
            assert_parametric(&report, name);
            let (uid, _) = feature(&doc, name);
            let Some(Datum::Plane(plane)) = doc.datum(uid) else {
                panic!("{name} is no plane")
            };
            // Square to X, at `x` along it.
            assert!(
                plane.x_axis[0].abs() < 1e-9 && plane.y_axis[0].abs() < 1e-9,
                "{name}: {plane:?}"
            );
            assert!(
                (plane.origin[0] - x).abs() < 1e-9,
                "{name} at w {w}: {plane:?}"
            );
        }
    }
}

/// A joint's origin and an occurrence moved by formulas: the part follows.
#[test]
fn joints_and_occurrences_follow_their_origins() {
    let at = |x: f64| json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [x, 0, 0, 1]]);
    let mut v = design(Vec::new());
    v["components"] = json!([{"id": 101, "name": "Base"}, {"id": 102, "name": "Arm"},
        {"id": 103, "name": "Cart"}]);
    v["occurrences"] = json!([
        {"id": 201, "component": 101, "name": "Base:1", "grounded": true, "transform": at(0.0)},
        {"id": 202, "component": 102, "name": "Arm:1", "transform": at(20.0)},
        {"id": 203, "component": 103, "name": "Cart:1", "transform": at(20.0),
         "expressed_moves": [{"translate": ["w / 2", null, null], "at": [20.0, 0.0, 0.0]}]}]);
    v["assembly"] = json!({"joints": [
        {"id": 80, "name": "Fixed", "kind": "rigid", "flip": true,
         "a": {"occurrence": 202, "snap": {"type": "frame", "origin": [0, 0, 0],
               "z": [0, 0, 1], "x": [1, 0, 0]}},
         "b": {"occurrence": 201, "snap": {"type": "axis", "x": [1, 0, 0],
               "axis": {"type": "line", "origin": ["w / 2", "0", "0"], "dir": [0, 0, 1]}}},
         "angle": 0.0, "offset": 0.0, "offset_xy": [0.0, 0.0], "limits": [], "values": []}]});
    let (mut doc, _) = import(v);
    for (i, (w, _)) in VALUES.into_iter().enumerate() {
        if i == 1 {
            change(&mut doc);
        }
        for name in ["Arm:1", "Cart:1"] {
            let assembly = doc.assembly();
            let uid = assembly
                .children(ComponentUid::ROOT)
                .find(|o| assembly.occurrence_name(o.uid) == name)
                .unwrap_or_else(|| panic!("no occurrence {name}"))
                .uid;
            let placed = doc.placement(uid).expect("its placement").translation;
            assert_near(&format!("{name} at w {w}"), placed, [w / 2.0, 0.0, 0.0]);
        }
    }
}

/// A hole and a cylinder measured from two edges, from the far edges (the
/// other side of each line), and from one edge alone, where the other
/// coordinate stays as the file holds it. They stand on their face.
#[test]
fn distances_from_edges_keep_their_edges_and_sides() {
    let hole = |id: u64, name: &str, at: [f64; 2], references: Value| {
        json!({"id": id, "name": name, "type": "hole", "position": [at[0], at[1], 10],
            "direction": [0, 0, -1], "diameter": "4", "hole": {"type": "simple"},
            "references": references})
    };
    let (left, right) = (json!([0, 15, 10]), json!([100, 15, 10]));
    let (front, back) = (json!([20, 0, 10]), json!([20, 60, 10]));
    let pin = json!({"id": 5, "name": "Pin", "type": "cylinder", "body_names": ["Pin"],
        "base": [20, 15, 10], "axis": [0, 0, 1], "radius": "2", "height": "5",
        "references": [{"edge": left, "distance": "w / 2"}, {"edge": front, "distance": "15"}],
        "operation": "new_body"});
    assert_follow(
        vec![
            pin,
            hole(
                2,
                "Near",
                [20.0, 25.0],
                json!([{"edge": left, "distance": "w / 2"}, {"edge": front, "distance": "25"}]),
            ),
            hole(
                3,
                "Far",
                [60.0, 40.0],
                json!([{"edge": right, "distance": "w"}, {"edge": back, "distance": "2 * h"}]),
            ),
            hole(
                4,
                "One",
                [20.0, 45.0],
                json!([{"edge": left, "distance": "w / 2"}]),
            ),
        ],
        &[
            ("Pin", |w, h| [w / 2.0, 15.0, h]),
            ("Near", |w, h| [w / 2.0, 25.0, h]),
            ("Far", |w, h| [100.0 - w, 60.0 - 2.0 * h, h]),
            ("One", |w, h| [w / 2.0, 45.0, h]),
        ],
    );
}

/// An edge that is not there fails the step with its reason; its place in
/// the timeline stays.
#[test]
fn a_distance_from_a_missing_edge_fails() {
    let (doc, report) = import(design(vec![
        json!({"id": 2, "name": "Lost", "type": "hole",
        "position": [20, 15, 10], "direction": [0, 0, -1], "diameter": "4",
        "hole": {"type": "simple"},
        "references": [{"edge": [50, 30, 10], "distance": "5"}]}),
    ]));
    let lost = report.features.iter().find(|f| f.name == "Lost").unwrap();
    assert_eq!(lost.outcome, Outcome::Failed, "{:?}", lost.notes);
    assert!(
        lost.notes.iter().any(|n| n.contains("no edge at")),
        "{:?}",
        lost.notes
    );
    assert!(doc.features().any(|f| f.name == "Lost"));
}

/// A plain number stays a plain number, without a parameter of its own and
/// without construction geometry.
#[test]
fn plain_numbers_stay_numbers() {
    let (doc, report) = import(design(vec![
        json!({"id": 2, "name": "Pin", "type": "cylinder",
        "body_names": ["Pin"], "base": [5, "6", 0], "axis": [0, 0, 1], "radius": "2",
        "height": "5", "operation": "new_body"}),
    ]));
    assert_parametric(&report, "Pin");
    let (_, def) = feature(&doc, "Pin");
    // As JSON, its values by their parameters' names.
    let named: FeatureDef<String> = def
        .map_params(&mut |_, id: &ParamId| Ok::<_, ()>(doc.parameters().name(*id)))
        .unwrap();
    let def = serde_json::to_value(&named).unwrap();
    assert_eq!(def["center"], json!([5.0, 6.0]), "{def}");
    assert_eq!(doc.features().count(), 2, "a plate and a pin");
}

/// The motor plate (`motor-plate-formulas`): every step comes in whole, and
/// with another size and hole spacing the holes and the peg stay even about
/// the plate's middle, those measured from its edges too (the solid itself:
/// `cli.import_solidcraft`).
#[test]
fn a_plate_of_formulas_grows_evenly_about_its_middle() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../solidcraft/tests/designs/motor-plate-formulas.solidcraft.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (mut doc, report) = import(v);
    assert_eq!(report.features.len(), 12);
    for f in &report.features {
        assert_eq!(f.outcome, Outcome::Parametric, "{}: {:?}", f.name, f.notes);
    }
    assert!(report.unmapped.is_empty(), "{:?}", report.unmapped);
    for (size, spacing) in [(90.0, 60.0), (120.0, 80.0)] {
        doc.set_parameter_expression("size", &format!("{size} mm"), None)
            .unwrap();
        doc.set_parameter_expression("spacing", &format!("{spacing} mm"), None)
            .unwrap();
        let half = spacing / 2.0;
        for (name, x, y) in [
            ("Bore", 0.0, 0.0),
            ("Mount1", -half, half),
            ("Mount2", -half, -half),
            ("Mount3", half, -half),
            ("Mount4", half, half),
        ] {
            assert_near(&format!("{name} at {size}"), place(&doc, name), [x, y, 8.0]);
        }
        let peg = built_at(&doc, "Peg");
        assert_near(&format!("Peg at {size}"), peg, [0.0, -half, 8.0]);
    }
}
