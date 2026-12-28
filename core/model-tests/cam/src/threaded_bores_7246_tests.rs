// SPDX-License-Identifier: MIT
//! Tapped holes whose thread took all or a part of their drilled wall
//! (mitcad#7246), in a 100 × 60 × 10 plate with its top at work Z 0: a
//! cosmetic tapering thread that ends in the wall and one that takes all of
//! it, a cosmetic thread with an undercut, the copies a pattern, a mirror
//! and a Move/Copy make of such holes with their body (one at half size),
//! and a counterbore, a countersink and a lowered face that later features
//! cut over holes whose modelled thread took the whole wall. Each is found
//! from its start to its bottom.

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{BoundingBox, Plane};

use super::*;

const UP: [f64; 3] = [0.0, 0.0, 1.0];
/// The tap drill of a 1/2-14 NPT thread that tapers.
pub(super) const NPT_DRILL: f64 = 17.4734;

pub(super) fn blank_plate() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        Plane {
            origin: [0.0, 0.0, 10.0],
            normal: UP,
        },
    );
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 100, "width": 60, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

/// A hole's wall, a piece of it or a groove in it, between two heights.
pub(super) fn wall_at(kernel: &MockKernel, face: &str, at: [f64; 2], z: [f64; 2], diameter: f64) {
    let low = [at[0], at[1], z[0]];
    wall(kernel, face, low, UP, diameter, z[1] - z[0], true, 1.0);
}

/// A cone about a hole's axis that widens upwards, `radius` wide at `z`.
pub(super) fn cone_at(
    kernel: &MockKernel,
    face: &str,
    at: [f64; 2],
    z: f64,
    radius: f64,
    degrees: f64,
) {
    kernel.surfaces.borrow_mut().insert(
        face.into(),
        SurfaceGeometry::Cone {
            origin: [at[0], at[1], z],
            axis: UP,
            radius,
            half_angle: degrees.to_radians(),
        },
    );
}

/// Empties a round place out to `radius` (three boxes whose corners reach
/// at most 1.08 times as far).
pub(super) fn hollow(kernel: &MockKernel, at: [f64; 2], z: [f64; 2], radius: f64) {
    for (x, y) in [(1.0, 0.4), (0.72, 0.72), (0.4, 1.0)] {
        let (x, y) = (x * radius, y * radius);
        kernel.hollows.borrow_mut().push(BoundingBox {
            min: [at[0] - x, at[1] - y, z[0]],
            max: [at[0] + x, at[1] + y, z[1]],
        });
    }
}

/// A Hole feature at `places` on the plate's top.
fn add_holes(
    doc: &mut Document<MockKernel>,
    places: &[[f64; 2]],
    diameter: f64,
    extent: Value,
    thread: Value,
) {
    let points: Vec<[f64; 3]> = places.iter().map(|p| [p[0], p[1], 10.0]).collect();
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
            "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": points},
            "diameter": diameter, "extent": extent, "thread": thread}}),
    );
}

/// An M6 hole 8 deep, feature `uid`, with the fields of `thread` besides
/// its size; its wall as the feature measures it before the thread.
pub(super) fn add_m6(
    doc: &mut Document<MockKernel>,
    uid: &str,
    places: &[[f64; 2]],
    thread: Value,
) {
    for (i, at) in places.iter().enumerate() {
        let face = format!("{uid}:hole{i}.wall");
        wall_at(doc.kernel(), &face, *at, [2.0, 10.0], 5.0);
    }
    let mut size = json!({"designation": "M6x1", "class": "6H"});
    for (key, value) in thread.as_object().unwrap() {
        size[key] = value.clone();
    }
    let extent = json!({"type": "distance", "depth": 8});
    add_holes(doc, places, 5.0, extent, size);
}

/// A 1/2-14 NPT through hole, feature `uid`, with a cosmetic thread that
/// tapers.
fn add_npt(doc: &mut Document<MockKernel>, uid: &str, at: [f64; 2]) {
    let face = format!("{uid}:hole0.wall");
    wall_at(doc.kernel(), &face, at, [0.0, 10.0], NPT_DRILL);
    add_holes(
        doc,
        &[at],
        NPT_DRILL,
        json!({"type": "through_all"}),
        json!({"standard": "npt", "designation": "1/2-14 NPT", "taper": true}),
    );
}

/// What a cosmetic tapering thread leaves of the wall `face` with its cone
/// `cone`: the lower 3 mm.
fn cone_left(kernel: &MockKernel, face: &str, cone: &str, at: [f64; 2]) {
    wall_at(kernel, face, at, [0.0, 3.0], NPT_DRILL);
    cone_at(kernel, cone, at, 3.0, NPT_DRILL / 2.0, 1.79);
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

pub(super) fn near(value: &Value, wanted: f64) -> bool {
    (number(value) - wanted).abs() < 2e-3
}

/// The one hole found at `at`.
pub(super) fn hole_at(answer: &Value, at: [f64; 2]) -> Value {
    let there: Vec<&Value> = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| near(&h["center"][0], at[0]) && near(&h["center"][1], at[1]))
        .collect();
    assert_eq!(there.len(), 1, "at {at:?}: {there:#?} in {answer:#}");
    there[0].clone()
}

/// Checks that the hole at `at` is one open, whole step.
pub(super) fn assert_whole(
    answer: &Value,
    at: [f64; 2],
    (top, bottom): (f64, f64),
    diameter: f64,
) -> Value {
    let hole = hole_at(answer, at);
    assert_eq!(hole["kind"], json!("hole"), "{hole:#}");
    assert!(
        near(&hole["top"], top) && near(&hole["bottom"], bottom),
        "not from {top} to {bottom}: {hole:#}"
    );
    assert!(near(&hole["depth"], top - bottom), "{hole:#}");
    assert!(near(&hole["diameter"], diameter), "{hole:#}");
    assert_eq!(hole["steps"].as_array().unwrap().len(), 1, "{hole:#}");
    assert_eq!(hole["partial"], json!(false), "{hole:#}");
    assert_eq!(hole["open"], json!(true), "{hole:#}");
    hole
}

/// A cosmetic tapering thread that ends in the wall (a part thicker than
/// its taper) and one that takes all of it (a thinner one).
#[test]
fn a_hole_with_a_cosmetic_tapering_thread_is_found_whole() {
    const THICK: [f64; 2] = [25.0, 30.0];
    const THIN: [f64; 2] = [70.0, 30.0];
    let mut doc = blank_plate();
    add_npt(&mut doc, "F2", THICK);
    doc.kernel().taper_takes_whole_face.set(true);
    add_npt(&mut doc, "F3", THIN);
    let kernel = doc.kernel();
    let cone = "F2:thread_taper(F2:hole0.wall)";
    cone_left(kernel, "F2:hole0.wall", cone, THICK);
    let whole = "F3:thread_taper(F3:hole0.wall)#1";
    cone_at(kernel, whole, THIN, 10.0, 9.16, 1.79);
    for at in [THICK, THIN] {
        hollow(kernel, at, [-1.0, 20.0], NPT_DRILL / 2.0);
    }

    let answer = holes(&doc);
    for (at, face) in [(THICK, "F2:hole0.wall"), (THIN, "F3:hole0.wall")] {
        let hole = assert_whole(&answer, at, (0.0, -10.0), NPT_DRILL);
        assert_eq!(hole["end"], json!("through"), "{hole:#}");
        assert_eq!(hole["countersink"], json!(false), "{hole:#}");
        // (What is left of the wall and the taper's cone, mitcad#7229.)
        let faces = hole["faces"].as_array().unwrap();
        assert!(
            faces
                .iter()
                .any(|f| f.as_str().is_some_and(|f| f.contains(face))),
            "{hole:#}"
        );
        assert_eq!(hole["thread"]["tapers"], json!(true), "{hole:#}");
        assert_eq!(hole["thread"]["modelled"], json!(false), "{hole:#}");
    }
    // Both alike: one group.
    let groups = answer["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{answer:#}");
}

/// A cosmetic thread's undercut at the hole's bottom is no step of it.
#[test]
fn an_undercut_is_no_step_of_its_hole() {
    const AT: [f64; 2] = [30.0, 30.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[AT], json!({"undercut": {}}));
    let kernel = doc.kernel();
    wall_at(kernel, "F2:hole0.wall", AT, [6.0, 10.0], 5.0);
    let groove = "F2:thread_undercut(F2:hole0.wall)";
    wall_at(kernel, groove, AT, [2.0, 6.0], 6.5);
    hollow(kernel, AT, [2.0, 20.0], 2.5);
    let hole = assert_whole(&holes(&doc), AT, (0.0, -8.0), 5.0);
    assert_eq!(hole["end"], json!("flat"), "{hole:#}");
}

/// The holes of a plate copied by a pattern, a mirror and a Move/Copy of
/// the pattern's copy: one whose modelled thread took the whole wall, one
/// it left the lower 3 mm of, and one with a cosmetic tapering thread.
#[test]
fn copies_of_threaded_holes_are_found_as_the_holes_are() {
    const TAKEN: [f64; 2] = [20.0, 20.0];
    const PART: [f64; 2] = [45.0, 20.0];
    const TAPER: [f64; 2] = [75.0, 30.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[TAKEN], json!({"modeled": true}));
    let part = json!({"modeled": true, "length": 5});
    add_m6(&mut doc, "F3", &[PART], part);
    add_npt(&mut doc, "F4", TAPER);
    let body = json!({"type": "bodies", "bodies": ["F1.b0"]});
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "rectangular_pattern", "objects": body,
             "direction1": {"axis": "x", "quantity": 2, "distance": 110},
             "distance_type": "spacing"}},
            {"cmd": "add_feature", "def": {"type": "mirror", "objects": body,
             "plane": {"origin": [0, 65, 0], "normal": [0, 1, 0]}}},
            {"cmd": "add_feature", "def": {"type": "move", "bodies": ["F5.b0"], "copy": true,
             "transform": {"type": "translate_xyz", "x": 0, "y": 130, "z": 0}}},
        ]),
    );
    // Where each body's holes are, and how its faces are named.
    type Placed = fn([f64; 2]) -> [f64; 2];
    let bodies: [(&str, &str, Placed); 4] = [
        ("", "", |p| p),
        ("F5:inst1(", ")", |p| [p[0] + 110.0, p[1]]),
        ("F6:inst1(", ")", |p| [p[0], 130.0 - p[1]]),
        ("F7:inst1(F5:inst1(", "))", |p| [p[0] + 110.0, p[1] + 130.0]),
    ];
    let kernel = doc.kernel();
    for (before, after, placed) in bodies {
        let name = |face: &str| format!("{before}{face}{after}");
        wall_at(
            kernel,
            &name("F3:hole0.wall"),
            placed(PART),
            [2.0, 5.0],
            5.0,
        );
        let cone = name("F4:thread_taper(F4:hole0.wall)");
        cone_left(kernel, &name("F4:hole0.wall"), &cone, placed(TAPER));
        hollow(kernel, placed(TAKEN), [2.0, 20.0], 2.5);
        hollow(kernel, placed(PART), [2.0, 20.0], 2.5);
        hollow(kernel, placed(TAPER), [-1.0, 20.0], NPT_DRILL / 2.0);
    }

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 12, "{answer:#}");
    for (before, after, placed) in bodies {
        for (face, at, bottom, diameter, thread) in [
            ("F2:hole0.wall", TAKEN, -8.0, 5.0, "M6x1 - 6H"),
            ("F3:hole0.wall", PART, -8.0, 5.0, "M6x1 - 6H"),
            ("F4:hole0.wall", TAPER, -10.0, NPT_DRILL, "1/2-14 NPT"),
        ] {
            let hole = assert_whole(&answer, placed(at), (0.0, bottom), diameter);
            let face = format!("{before}{face}{after}");
            // (A taper's cone is a face of its hole too, mitcad#7229.)
            assert!(
                hole["faces"].as_array().unwrap().contains(&json!(face)),
                "{hole:#}"
            );
            assert_eq!(hole["countersink"], json!(false), "{hole:#}");
            assert_eq!(hole["thread"]["designation"], json!(thread), "{hole:#}");
        }
    }
}

/// A Size per Step's copy of the body has its hole, whose thread took the
/// whole wall, at its own size.
#[test]
fn a_smaller_copys_bore_is_of_its_size() {
    const AT: [f64; 2] = [20.0, 20.0];
    let mut doc = blank_plate();
    doc.kernel().measures.set(true);
    add_m6(&mut doc, "F2", &[AT], json!({"modeled": true}));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "rectangular_pattern",
            "objects": {"type": "bodies", "bodies": ["F1.b0"]},
            "direction1": {"axis": "x", "quantity": 2, "distance": 110, "size_step": 50},
            "distance_type": "spacing"}}),
    );
    let result = doc.feature_result(FeatureUid(3)).unwrap();
    let element = result.output.as_ref().unwrap().elements[1];
    let [start, floor] = [10.0, 2.0].map(|z| element.apply_point([AT[0], AT[1], z]));
    assert!(
        (start[2] - floor[2] - 4.0).abs() < 1e-9,
        "{start:?} {floor:?}"
    );
    let copy = [start[0], start[1]];
    hollow(doc.kernel(), AT, [2.0, 20.0], 2.5);
    hollow(doc.kernel(), copy, [floor[2], 20.0], 1.25);

    let answer = holes(&doc);
    assert_whole(&answer, AT, (0.0, -8.0), 5.0);
    assert_whole(&answer, copy, (start[2] - 10.0, floor[2] - 10.0), 2.5);
}

/// Holes whose modelled thread took the whole wall start under what later
/// features cut over them: a Ø9 counterbore 2 deep and one 5 deep, which
/// leaves less than half of the bore, a 90° countersink 1.5 deep, and a
/// pocket that lowers the face by 2. The wall's name, which operations pick
/// such a hole by, is the bore that is left: it can be drilled, and Auto
/// Bottom finds its floor.
#[test]
fn a_whole_threaded_bore_starts_under_later_cuts() {
    const BORED: [f64; 2] = [15.0, 20.0];
    const SUNK: [f64; 2] = [45.0, 20.0];
    const LOWERED: [f64; 2] = [80.0, 20.0];
    const DEEP: [f64; 2] = [30.0, 45.0];
    let mut doc = blank_plate();
    let places = [BORED, SUNK, LOWERED, DEEP];
    add_m6(&mut doc, "F2", &places, json!({"modeled": true}));
    let kernel = doc.kernel();
    for at in places {
        hollow(kernel, at, [2.0, 20.0], 2.5);
    }
    let before = holes(&doc);
    for at in places {
        assert_whole(&before, at, (0.0, -8.0), 5.0);
    }

    command(
        &mut doc,
        json!([
            cut(BORED, 8.0, 9.0, 2.0, "cut"),
            cut(SUNK, 8.5, 8.0, 1.5, "cut"),
            {"cmd": "add_feature", "def": {"type": "box",
             "plane": {"origin": [0, 0, 8], "normal": [0, 0, 1]}, "corner": [70, 10],
             "length": 20, "width": 20, "height": 2, "operation": "cut"}},
            cut(DEEP, 5.0, 9.0, 5.0, "cut"),
        ]),
    );
    let kernel = doc.kernel();
    wall_at(kernel, "F3:side0", BORED, [8.0, 10.0], 9.0);
    hollow(kernel, BORED, [8.0, 20.0], 4.5);
    wall_at(kernel, "F6:side0", DEEP, [5.0, 10.0], 9.0);
    hollow(kernel, DEEP, [5.0, 20.0], 4.5);
    cone_at(kernel, "F4:bottom", SUNK, 8.5, 2.5, 45.0);
    hollow(kernel, SUNK, [8.5, 20.0], 4.0);
    kernel.hollows.borrow_mut().push(BoundingBox {
        min: [70.0, 10.0, 8.0],
        max: [90.0, 30.0, 20.0],
    });
    let pocket = ([70.0, 10.0], [90.0, 30.0], Some(8.0));
    kernel.openings.borrow_mut().push(pocket);

    let answer = holes(&doc);
    for (at, under) in [(BORED, -2.0), (DEEP, -5.0)] {
        let bored = hole_at(&answer, at);
        assert_eq!(
            bored["steps"],
            json!([
                {"diameter": 9.0, "top": 0.0, "bottom": under},
                {"diameter": 5.0, "top": under, "bottom": -8.0},
            ]),
            "{bored:#}"
        );
    }
    let sunk = assert_whole(&answer, SUNK, (-1.5, -8.0), 5.0);
    assert_eq!(sunk["countersink"], json!(true), "{sunk:#}");
    let lowered = assert_whole(&answer, LOWERED, (-2.0, -8.0), 5.0);
    assert_eq!(lowered["countersink"], json!(false), "{lowered:#}");

    // (The mock tells a listed surface of a face the body has lost too, a
    // real kernel does not.)
    for (i, at) in places.iter().enumerate() {
        let face = format!("F2:hole{i}.wall");
        kernel.surfaces.borrow_mut().remove(&face);
        let hole = ([at[0] - 2.5, at[1] - 2.5], [at[0] + 2.5, at[1] + 2.5]);
        // (Before the pocket's: the first at a place is its floor.)
        let floor = (hole.0, hole.1, Some(2.0));
        kernel.openings.borrow_mut().insert(0, floor);
    }
    for i in 0..places.len() {
        let inputs = json!([{"kind": "point",
                             "at": {"body": "F1.b0", "face": format!("F2:hole{i}.wall")}}]);
        let drill = json!({"kind": {"type": "drill"}, "tool": 2, "inputs": inputs});
        let found = query(
            &doc,
            json!({"query": "cam_auto_bottom", "setup": 1, "operation": drill}),
        );
        assert_eq!(found["bottom_source"], json!("blind_hole"), "{i}: {found}");
        assert!(near(&found["resolved_bottom"], -8.0), "{i}: {found}");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": drill}),
        );
    }
}

/// Auto Bottom of a Drill takes the hole's floor where its thread took the
/// whole wall (picked as Hole Selection adds it, by the wall's name, and by
/// the point on its axis that operations had before) and where the piece the
/// thread left, which is picked, ends above the floor.
/// A through hole has no floor.
#[test]
fn auto_bottom_takes_the_floor_under_a_threaded_bore() {
    const TAKEN: [f64; 2] = [20.0, 20.0];
    const UPPER: [f64; 2] = [45.0, 20.0];
    const THROUGH: [f64; 2] = [75.0, 30.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[TAKEN], json!({"modeled": true}));
    let part = json!({"modeled": true, "length": 5, "offset": 3});
    add_m6(&mut doc, "F3", &[UPPER], part);
    add_npt(&mut doc, "F4", THROUGH);
    let kernel = doc.kernel();
    wall_at(kernel, "F3:hole0.wall", UPPER, [7.0, 10.0], 5.0);
    let cone = "F4:thread_taper(F4:hole0.wall)";
    cone_left(kernel, "F4:hole0.wall", cone, THROUGH);
    hollow(kernel, TAKEN, [2.0, 20.0], 2.5);
    hollow(kernel, UPPER, [2.0, 20.0], 2.5);
    hollow(kernel, THROUGH, [-1.0, 20.0], NPT_DRILL / 2.0);

    let bottom = |at: Value| {
        let answer = query(
            &doc,
            json!({"query": "cam_operation_auto", "setup": 1, "changes": {
                "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
                "inputs": [{"kind": "point", "at": at}]}}),
        );
        answer["values"]["bottom"].clone()
    };
    for at in [
        json!({"body": "F1.b0", "face": "F2:hole0.wall"}),
        json!({"point": [TAKEN[0], TAKEN[1], 10.0]}),
        json!({"body": "F1.b0", "face": "F3:hole0.wall"}),
    ] {
        let found = bottom(at.clone());
        assert_eq!(found["source"], json!("blind_hole"), "{at}: {found}");
        assert!(near(&found["value"], -8.0), "{at}: {found}");
    }
    for at in [
        json!({"body": "F1.b0", "face": "F4:hole0.wall"}),
        // Beside every hole.
        json!({"point": [60.0, 50.0, 10.0]}),
    ] {
        let found = bottom(at.clone());
        assert_ne!(found["source"], json!("blind_hole"), "{at}: {found}");
    }
}
