// SPDX-License-Identifier: MIT
//! Holes threaded by a Thread feature, and threaded holes in copies of
//! another size and in bodies moved or derived after their thread
//! (mitcad#7247), in 100 × 60 × 10 plates with their tops at work Z 0. Each
//! is found from its start to its bottom, with the thread it has there.
//!
//! The real kernel's: `tools/cli/cam-thread-feature-holes-test.py`.

use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{BoundingBox, Plane};

use super::threaded_bores_7246_tests::{
    NPT_DRILL, add_m6, assert_whole, blank_plate, cone_at, hole_at, hollow, near, wall_at,
};
use super::*;

pub(super) const M6: &str = "M6x1 - 6H";
const M3: &str = "M3x0.5 - 6H";

/// Adds a feature, which must be built; its uid.
#[track_caller]
pub(super) fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let answer = command(doc, json!({"cmd": "add_feature", "def": def}));
    let uid = answer["uid"].as_str().unwrap().to_owned();
    let status = doc.status(uid.parse().unwrap());
    assert_eq!(status, Some(&FeatureStatus::Ok), "{uid}: {def}");
    uid
}

/// The uid of the feature added next.
pub(super) fn next(doc: &Document<MockKernel>) -> String {
    let last = doc.features().last().expect("a feature").uid;
    FeatureUid(last.0 + 1).to_string()
}

/// Another plate, 100 × 60 × 10, a body of its own; its feature's uid.
pub(super) fn another_plate(doc: &mut Document<MockKernel>, corner: [f64; 2]) -> String {
    let uid = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": corner, "length": 100, "width": 60,
               "height": 10, "operation": "new_body"}),
    );
    doc.kernel().side_planes.borrow_mut().insert(
        format!("{uid}:top"),
        Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    uid
}

/// A Hole feature without a thread in the top of `plate`, down to `bottom`;
/// its wall.
pub(super) fn plain_hole(
    doc: &mut Document<MockKernel>,
    plate: &str,
    at: [f64; 2],
    bottom: f64,
    diameter: f64,
) -> String {
    let wall = format!("{}:hole0.wall", next(doc));
    wall_at(doc.kernel(), &wall, at, [bottom, 10.0], diameter);
    let extent = if bottom > 0.0 {
        json!({"type": "distance", "depth": 10.0 - bottom})
    } else {
        json!({"type": "through_all"})
    };
    let body = format!("{plate}.b0");
    let uid = add(
        doc,
        json!({"type": "hole", "participants": [body],
               "placement": {"type": "face", "body": body, "face": format!("{plate}:top"),
                             "points": [[at[0], at[1], 10.0]]},
               "diameter": diameter, "extent": extent}),
    );
    assert_eq!(wall, format!("{uid}:hole0.wall"));
    wall
}

/// A Thread feature on `wall` of `body`, M6x1 6H with the fields of `extra`
/// besides; its uid.
pub(super) fn thread(
    doc: &mut Document<MockKernel>,
    body: &str,
    wall: &str,
    extra: Value,
) -> String {
    let mut def = json!({"type": "thread", "faces": [{"body": body, "face": wall}],
                         "thread": {"designation": "M6x1", "class": "6H"}});
    for (key, value) in extra.as_object().unwrap() {
        def[key] = value.clone();
    }
    add(doc, def)
}

/// A second one of `objects` `distance` along X, `size` % of the first.
fn pattern(objects: Value, distance: f64, size: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": objects,
           "direction1": {"axis": "x", "quantity": 2, "distance": distance, "size_step": size},
           "distance_type": "spacing", "compute": "adjust"})
}

fn features(uids: &[&str]) -> Value {
    json!({"type": "features", "features": uids})
}

/// Moves `body` by `transform`; the Move's uid.
pub(super) fn moved(
    doc: &mut Document<MockKernel>,
    body: &str,
    transform: Value,
    copy: bool,
) -> String {
    add(
        doc,
        json!({"type": "move", "bodies": [body], "copy": copy, "transform": transform}),
    )
}

pub(super) fn by(x: f64, y: f64, z: f64) -> Value {
    json!({"type": "translate_xyz", "x": x, "y": y, "z": z})
}

/// Checks a hole's one face and its thread.
#[track_caller]
pub(super) fn assert_thread(hole: &Value, face: &str, thread: &str, modelled: bool) {
    assert_eq!(hole["faces"], json!([face]), "{hole:#}");
    assert_eq!(hole["thread"]["designation"], json!(thread), "{hole:#}");
    assert_eq!(hole["thread"]["modelled"], json!(modelled), "{hole:#}");
    assert_eq!(hole.get("thread_problem"), None, "{hole:#}");
    assert_eq!(hole["countersink"], json!(false), "{hole:#}");
}

/// Adds a drilling at a hole found, picked by the name of its wall as Hole
/// Selection adds it: refused when no bore is found by the name. The kernel
/// does not know the surface of a wall the body has lost.
#[track_caller]
fn drill(doc: &mut Document<MockKernel>, hole: &Value) {
    let face = hole["faces"][0].as_str().unwrap();
    doc.kernel().surfaces.borrow_mut().remove(face);
    let mut input = json!({"kind": "point", "at": {"body": hole["body"], "face": face}});
    if let Some(occurrence) = hole.get("occurrence") {
        input["occurrence"] = occurrence.clone();
    }
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill"}, "tool": 2, "depths": {"bottom": -6}, "inputs": [input]}}),
    );
}

/// A hole whose thread took the whole wall, and whose upper five of eight
/// millimetres a later pocket took, is found under the pocket and picked by
/// its wall's name.
#[test]
fn a_whole_threaded_bore_under_a_deep_pocket_is_picked_by_its_name() {
    const AT: [f64; 2] = [80.0, 20.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[AT], json!({"modeled": true}));
    add(
        &mut doc,
        json!({"type": "box", "plane": {"origin": [0, 0, 5], "normal": [0, 0, 1]},
               "corner": [70, 10], "length": 20, "width": 20, "height": 5, "operation": "cut"}),
    );
    let kernel = doc.kernel();
    hollow(kernel, AT, [2.0, 20.0], 2.5);
    kernel.hollows.borrow_mut().push(BoundingBox {
        min: [70.0, 10.0, 5.0],
        max: [90.0, 30.0, 20.0],
    });
    let pocket = ([70.0, 10.0], [90.0, 30.0], Some(5.0));
    kernel.openings.borrow_mut().push(pocket);

    let hole = assert_whole(&holes(&doc), AT, (-5.0, -8.0), 5.0);
    assert_thread(&hole, "F2:hole0.wall", M6, true);
    drill(&mut doc, &hole);
}

/// Holes whose Thread feature took the whole wall: a modelled thread on a
/// plain hole and on a cut circle and a cosmetic tapering one; the copy a
/// pattern of the hole and its thread makes, and those of the whole body.
#[test]
fn holes_with_a_thread_feature_are_found_whole_and_so_are_their_copies() {
    const HOLE: [f64; 2] = [15.0, 20.0];
    const COPY: [f64; 2] = [45.0, 20.0];
    const TAPER: [f64; 2] = [80.0, 25.0];
    const CIRCLE: [f64; 2] = [20.0, 45.0];
    let mut doc = blank_plate();
    doc.kernel().taper_takes_whole_face.set(true);

    let hole = plain_hole(&mut doc, "F1", HOLE, 2.0, 5.0);
    let threaded = thread(&mut doc, "F1.b0", &hole, json!({"modeled": true}));
    let copy = format!("{}:inst1({hole})", next(&doc));
    wall_at(doc.kernel(), &copy, COPY, [2.0, 10.0], 5.0);
    let (of, _) = hole.split_once(':').unwrap();
    add(&mut doc, pattern(features(&[of, &threaded]), 30.0, 100.0));

    let taper = plain_hole(&mut doc, "F1", TAPER, 0.0, NPT_DRILL);
    let npt = json!({"thread": {"standard": "npt", "designation": "1/2-14 NPT"}, "taper": true});
    let coned = thread(&mut doc, "F1.b0", &taper, npt);
    let cone = format!("{coned}:thread_taper({taper})#1");
    cone_at(doc.kernel(), &cone, TAPER, 10.0, 9.16, 1.79);

    let circle = format!("{}:side0", next(&doc));
    wall_at(doc.kernel(), &circle, CIRCLE, [2.0, 10.0], 5.0);
    command(&mut doc, cut(CIRCLE, 2.0, 5.0, 8.0, "cut"));
    thread(&mut doc, "F1.b0", &circle, json!({"modeled": true}));

    let bodies = json!({"type": "bodies", "bodies": ["F1.b0"]});
    let again = add(&mut doc, pattern(bodies, 110.0, 100.0));
    let kernel = doc.kernel();
    for x in [0.0, 110.0] {
        for at in [HOLE, COPY, CIRCLE] {
            hollow(kernel, [at[0] + x, at[1]], [2.0, 20.0], 2.5);
        }
        let at = [TAPER[0] + x, TAPER[1]];
        hollow(kernel, at, [-1.0, 20.0], NPT_DRILL / 2.0);
    }

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 8, "{answer:#}");
    for (x, before, after) in [
        (0.0, String::new(), ""),
        (110.0, format!("{again}:inst1("), ")"),
    ] {
        for (wall, at, bottom, diameter, designation) in [
            (&hole, HOLE, -8.0, 5.0, M6),
            (&copy, COPY, -8.0, 5.0, M6),
            (&circle, CIRCLE, -8.0, 5.0, M6),
            (&taper, TAPER, -10.0, NPT_DRILL, "1/2-14 NPT"),
        ] {
            let at = [at[0] + x, at[1]];
            let found = assert_whole(&answer, at, (0.0, bottom), diameter);
            let face = format!("{before}{wall}{after}");
            let tapers = wall == &taper;
            assert_thread(&found, &face, designation, !tapers);
            assert_eq!(found["thread"]["tapers"], json!(tapers), "{found:#}");
            let end = if tapers { "through" } else { "flat" };
            assert_eq!(found["end"], json!(end), "{found:#}");
        }
    }
}

/// A cosmetic Thread feature's thread is as deep from the hole's start as it
/// goes, measured from either end of the wall (whose axis runs from the
/// hole's start down, as the kernel has it), and Same Thread takes the holes
/// with a Thread feature and the tapped ones alike.
#[test]
fn a_cosmetic_thread_feature_is_the_holes_thread() {
    const TAPPED: [f64; 2] = [15.0, 20.0];
    const PLAIN: [f64; 2] = [85.0, 45.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[TAPPED], json!({}));
    let threads = [
        ([40.0, 20.0], json!({}), None),
        (
            [65.0, 20.0],
            json!({"length": 5, "offset": 1, "location": "low_end"}),
            Some(6.0),
        ),
        (
            [15.0, 45.0],
            json!({"length": 5, "offset": 2, "location": "high_end"}),
            Some(6.0),
        ),
        // From the hole's bottom up: as deep as the hole.
        (
            [40.0, 45.0],
            json!({"length": 5, "location": "high_end"}),
            None,
        ),
    ];
    let mut walls = Vec::new();
    for (at, extra, _) in &threads {
        let wall = plain_hole(&mut doc, "F1", *at, 2.0, 5.0);
        thread(&mut doc, "F1.b0", &wall, extra.clone());
        walls.push(wall);
    }
    let plain = plain_hole(&mut doc, "F1", PLAIN, 2.0, 5.0);

    let same_thread = |face: &str| {
        query(
            &doc,
            json!({"query": "cam_holes", "setup": 1, "changes": {"name": "Holes",
                "kind": {"type": "drill", "holes": {"mode": "same_thread"}}, "tool": 2,
                "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": face}}],
                "depths": {"bottom": -5}}}),
        )
    };
    let answer = same_thread(&walls[0]);
    for ((at, _, depth), wall) in threads.iter().zip(&walls) {
        let hole = assert_whole(&answer, *at, (0.0, -8.0), 5.0);
        assert_thread(&hole, wall, M6, false);
        assert_eq!(hole["thread"]["depth"], json!(depth), "{hole:#}");
    }
    let hole = hole_at(&answer, PLAIN);
    assert_eq!(hole["thread"], Value::Null, "{hole:#}");

    let drilled = &answer["drilled"];
    let added = drilled["added"]
        .as_array()
        .unwrap_or_else(|| panic!("{drilled:#}"));
    let added: Vec<&Value> = added
        .iter()
        .map(|i| &answer["holes"][i.as_u64().unwrap() as usize]["faces"][0])
        .collect();
    assert_eq!(added.len(), 4, "{added:?}");
    assert!(
        added.contains(&&json!("F2:hole0.wall")) && !added.contains(&&json!(plain)),
        "{added:?}"
    );
    let answer = same_thread(&plain);
    let refused = &answer["drilled"]["error"];
    assert!(
        refused.as_str().unwrap().contains("a Thread's"),
        "{refused}"
    );
}

/// Copies a pattern of the features makes at half size (as deep as the
/// holes, built again) have the thread of their own size, a tapped hole's
/// and a Thread feature's.
#[test]
fn a_smaller_copy_of_a_threaded_hole_has_its_own_sizes_thread() {
    const TAPPED: [f64; 2] = [15.0, 20.0];
    const THREADED: [f64; 2] = [15.0, 45.0];
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[TAPPED], json!({}));
    let tapped = "F3:inst1(F2:hole0.wall)";
    wall_at(doc.kernel(), tapped, [45.0, 20.0], [2.0, 10.0], 2.5);
    assert_eq!(add(&mut doc, pattern(features(&["F2"]), 30.0, 50.0)), "F3");
    let wall = plain_hole(&mut doc, "F1", THREADED, 2.0, 5.0);
    thread(&mut doc, "F1.b0", &wall, json!({"modeled": true}));
    let threaded = "F6:inst1(F4:hole0.wall)";
    wall_at(doc.kernel(), threaded, [45.0, 45.0], [2.0, 10.0], 2.5);
    let both = features(&["F4", "F5"]);
    assert_eq!(add(&mut doc, pattern(both, 30.0, 50.0)), "F6");
    hollow(doc.kernel(), THREADED, [2.0, 20.0], 2.5);
    hollow(doc.kernel(), [45.0, 45.0], [2.0, 20.0], 1.25);

    let answer = holes(&doc);
    for (at, face, modelled) in [(TAPPED, "F2:hole0.wall", false), (THREADED, &*wall, true)] {
        let hole = assert_whole(&answer, at, (0.0, -8.0), 5.0);
        assert_thread(&hole, face, M6, modelled);
    }
    for (y, face, modelled) in [(20.0, tapped, false), (45.0, threaded, true)] {
        let hole = assert_whole(&answer, [45.0, y], (0.0, -8.0), 2.5);
        assert_thread(&hole, face, M3, modelled);
        let thread = &hole["thread"];
        assert!(
            near(&thread["major"], 3.0) && near(&thread["pitch"], 0.5),
            "{hole:#}"
        );
    }
}

/// A tapped hole's thread is on its drilled wall and on that of a copy, not
/// on a counterbore's.
#[test]
fn only_the_drilled_wall_of_a_tapped_hole_has_its_thread() {
    let mut doc = blank_plate();
    add_m6(&mut doc, "F2", &[[15.0, 20.0]], json!({}));
    let copy = "F3:inst1(F2:hole0.wall)";
    wall_at(doc.kernel(), copy, [45.0, 20.0], [2.0, 10.0], 5.0);
    assert_eq!(add(&mut doc, pattern(features(&["F2"]), 30.0, 100.0)), "F3");
    let threads = doc.wall_threads();
    let on = |face: &str| {
        let thread = threads.of("F1.b0".parse().unwrap(), &face.parse().unwrap());
        thread.map(|t| (t.data.designation, t.starts))
    };
    let m6 = Some(("M6x1".to_owned(), 1));
    assert_eq!(on("F2:hole0.wall"), m6);
    assert_eq!(on(copy), m6);
    assert_eq!(on("F2:hole0.cbore_wall"), None);
    assert_eq!(on("F3:inst1(F2:hole0.cbore_wall)"), None);
}

/// So do the holes in a copy of the whole body at half size.
#[test]
fn a_smaller_copy_of_the_body_has_its_own_sizes_threads() {
    const TAPPED: [f64; 2] = [20.0, 20.0];
    const THREADED: [f64; 2] = [60.0, 40.0];
    let mut doc = blank_plate();
    doc.kernel().measures.set(true);
    add_m6(&mut doc, "F2", &[TAPPED], json!({}));
    let wall = plain_hole(&mut doc, "F1", THREADED, 2.0, 5.0);
    thread(&mut doc, "F1.b0", &wall, json!({"modeled": true}));
    let bodies = json!({"type": "bodies", "bodies": ["F1.b0"]});
    let uid = add(&mut doc, pattern(bodies, 110.0, 50.0));
    let result = doc.feature_result(uid.parse().unwrap()).unwrap();
    let element = result.output.as_ref().unwrap().elements[1];
    let there = |at: [f64; 2]| {
        let [start, floor] = [10.0, 2.0].map(|z| element.apply_point([at[0], at[1], z]));
        ([start[0], start[1]], [floor[2], start[2]])
    };
    let kernel = doc.kernel();
    let copy = format!("{uid}:inst1(F2:hole0.wall)");
    let (at, span) = there(TAPPED);
    wall_at(kernel, &copy, at, span, 2.5);
    let (at, [floor, _]) = there(THREADED);
    hollow(kernel, at, [floor, 20.0], 1.25);
    hollow(kernel, THREADED, [2.0, 20.0], 2.5);

    let answer = holes(&doc);
    for (at, face, modelled) in [(TAPPED, "F2:hole0.wall", false), (THREADED, &*wall, true)] {
        let hole = assert_whole(&answer, at, (0.0, -8.0), 5.0);
        assert_thread(&hole, face, M6, modelled);
        let (at, [floor, start]) = there(at);
        let hole = assert_whole(&answer, at, (start - 10.0, floor - 10.0), 2.5);
        assert_thread(&hole, &format!("{uid}:inst1({face})"), M3, modelled);
    }
}

/// Holes whose thread took the whole wall, a tapped one and one with a
/// Thread feature, go with their body: through a Move, a turn and an Align,
/// into the copy a Move/Copy makes then, which a later Move of the body does
/// not take along.
#[test]
fn a_whole_threaded_bore_goes_with_its_moved_body() {
    let mut doc = blank_plate();
    let plate = another_plate(&mut doc, [0.0, 100.0]);
    let body = format!("{plate}.b0");
    let wall = plain_hole(&mut doc, &plate, [20.0, 120.0], 2.0, 5.0);
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    let tapped = format!("{}:hole0.wall", next(&doc));
    wall_at(doc.kernel(), &tapped, [70.0, 140.0], [2.0, 10.0], 5.0);
    add(
        &mut doc,
        json!({"type": "hole", "participants": [body],
               "placement": {"type": "face", "body": body, "face": format!("{plate}:top"),
                             "points": [[70, 140, 10]]},
               "diameter": 5, "extent": {"type": "distance", "depth": 8},
               "thread": {"designation": "M6x1", "class": "6H", "modeled": true}}),
    );
    moved(&mut doc, &body, by(150.0, 0.0, -3.0), false);
    // A quarter turn: (x, y) to (330 - y, x - 70).
    let turn = json!([[0, -1, 0, 330], [1, 0, 0, -70], [0, 0, 1, 0]]);
    moved(
        &mut doc,
        &body,
        json!({"type": "free", "matrix": turn}),
        false,
    );
    add(
        &mut doc,
        json!({"type": "align", "bodies": [body],
               "from": {"type": "point", "point": {"type": "fixed", "point": [0, 0, 0]}},
               "to": {"type": "point", "point": {"type": "fixed", "point": [0, 50, 0]}}}),
    );
    let copy = moved(&mut doc, &body, by(100.0, 0.0, 0.0), true);
    moved(&mut doc, &body, by(0.0, 0.0, -2.0), false);

    // (20, 120) and (70, 140): 150 on, turned, 50 on.
    let places = [(&wall, [210.0, 150.0]), (&tapped, [190.0, 200.0])];
    let kernel = doc.kernel();
    for (_, at) in places {
        hollow(kernel, at, [-3.0, 20.0], 2.5);
        hollow(kernel, [at[0] + 100.0, at[1]], [-1.0, 20.0], 2.5);
    }
    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 4, "{answer:#}");
    for (wall, at) in places {
        let hole = assert_whole(&answer, at, (-5.0, -13.0), 5.0);
        assert_eq!(hole["body"], json!(body), "{hole:#}");
        assert_thread(&hole, wall, M6, true);
        drill(&mut doc, &hole);
        let hole = assert_whole(&answer, [at[0] + 100.0, at[1]], (-3.0, -11.0), 5.0);
        assert_eq!(hole["body"], json!(format!("{copy}.b0")), "{hole:#}");
        assert_thread(&hole, &format!("{copy}:inst1({wall})"), M6, true);
        drill(&mut doc, &hole);
    }
}

/// A body derived into another component through their placements has the
/// holes whose thread took the whole wall where it is, also moved there.
#[test]
fn a_derived_bodys_whole_threaded_bore_is_where_the_derive_put_it() {
    const AT: [f64; 2] = [20.0, 20.0];
    let mut doc = blank_plate();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"translation": [110, 0, 0]}}),
    );
    let plate = another_plate(&mut doc, [0.0, 0.0]);
    let body = format!("{plate}.b0");
    let wall = plain_hole(&mut doc, &plate, AT, 2.0, 5.0);
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    command(
        &mut doc,
        json!([
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "create_component", "name": "Copy",
             "transform": {"translation": [0, 80, 0]}},
        ]),
    );
    let mut derive = json!({"type": "derive", "bodies": [body], "links": {}});
    derive["links"][&body] = json!({"source": "O1"});
    let derive = add(&mut doc, derive);
    let derived = format!("{derive}.b0");
    // In the component, over the plate it is derived from; 160 beside it.
    moved(&mut doc, &derived, by(0.0, 160.0, 0.0), false);
    hollow(doc.kernel(), AT, [2.0, 20.0], 2.5);
    // (Its own coordinates: 110 on by the plate's place, 80 back by its own.)
    let there = [AT[0] + 110.0, AT[1] - 80.0 + 160.0];
    hollow(doc.kernel(), there, [2.0, 20.0], 2.5);

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 2, "{answer:#}");
    let source = assert_whole(&answer, [130.0, 20.0], (0.0, -8.0), 5.0);
    assert_eq!(source["body"], json!(body), "{source:#}");
    assert_thread(&source, &wall, M6, true);
    let copy = assert_whole(&answer, [130.0, 180.0], (0.0, -8.0), 5.0);
    assert_eq!(copy["body"], json!(derived), "{copy:#}");
    drill(&mut doc, &source);
    drill(&mut doc, &copy);
    assert_thread(&copy, &format!("{derive}:inst1({wall})"), M6, true);
}
