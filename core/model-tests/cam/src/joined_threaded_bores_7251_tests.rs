// SPDX-License-Identifier: MIT
//! Threaded holes in a body that was joined to another one after the thread
//! (mitcad#7251), in 100 × 60 × 10 plates with their tops at work Z 0 beside
//! a blank one that keeps the setup's zero: a hole whose modelled Thread
//! feature took its whole wall, one whose cosmetic tapering thread did and a
//! tapped one with an undercut. Each is found on the body it was joined to,
//! where the moves and scales of the body it was on put it before the join
//! and those of the joined body after it; the ones of the other body before
//! the join are none of its. Such a thread is Thread Milling's too, picked by
//! a face of its grooves (mitcad#7416).
//!
//! The real kernel's: `tools/cli/cam-joined-thread-holes-test.py`.

use super::scaled_threaded_bores_7248_tests::tapped;
use super::threaded_bores_7246_tests::{
    NPT_DRILL, assert_whole, blank_plate, hollow, near, wall_at,
};
use super::threaded_walls_7247_tests::{
    M6, add, another_plate, assert_thread, by, moved, next, plain_hole, thread,
};
use super::*;
use mitcad_model::ids::BodyUid;

/// Where the threaded hole is in the plate at (0, 200).
const AT: [f64; 2] = [20.0, 220.0];
const M9: &str = "M9x1.25 - 6H";

/// Scales `body` about `point` by `factors` along X, Y and Z.
fn scaled(doc: &mut Document<MockKernel>, body: &str, point: [f64; 3], factors: [f64; 3]) {
    let [x, y, z] = factors;
    add(
        doc,
        json!({"type": "scale", "bodies": [body],
               "point": {"type": "fixed", "point": point},
               "scale": {"type": "non_uniform", "x": x, "y": y, "z": z}}),
    );
}

/// Joins `tool` to `target`.
fn joined(doc: &mut Document<MockKernel>, target: &str, tool: Value) {
    add(
        doc,
        json!({"type": "combine", "target": target, "tools": [tool], "operation": "join"}),
    );
}

/// The blank plate, and two more: the bodies of the one at (0, 100), which
/// is joined to, and of the one at (0, 200).
fn two_plates() -> (Document<MockKernel>, String, String) {
    let mut doc = blank_plate();
    let target = another_plate(&mut doc, [0.0, 100.0]);
    let tool = another_plate(&mut doc, [0.0, 200.0]);
    (doc, format!("{target}.b0"), tool)
}

/// A hole 8 deep at [`AT`] in `plate` whose modelled Thread feature takes
/// its whole wall; the wall.
fn threaded(doc: &mut Document<MockKernel>, plate: &str) -> String {
    let wall = plain_hole(doc, plate, AT, 2.0, 5.0);
    let body = format!("{plate}.b0");
    thread(doc, &body, &wall, json!({"modeled": true}));
    wall
}

/// A Drill on the hole `wall` of `body`, by the name its thread took: Auto
/// Bottom is the floor at `bottom`, and the operation can be added.
#[track_caller]
fn assert_drills(doc: &mut Document<MockKernel>, body: &str, wall: &str, bottom: f64) {
    let drill = json!({"name": "Hole", "kind": {"type": "drill"}, "tool": 2,
        "inputs": [{"kind": "point", "at": {"body": body, "face": wall}}]});
    let answer = query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": drill}),
    );
    let found = &answer["values"]["bottom"];
    assert_eq!(found["source"], json!("blind_hole"), "{answer:#}");
    assert!(near(&found["value"], bottom), "{found}");
    let mut operation = drill;
    operation["depths"] = json!({"bottom": bottom});
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

/// The reported case: the threaded plate moved beside the other one, joined
/// to it, and the whole scaled and moved.
#[test]
fn threaded_holes_are_found_on_the_body_theirs_was_joined_to() {
    const TAPER: [f64; 2] = [60.0, 230.0];
    const GROOVED: [f64; 2] = [35.0, 245.0];
    let (mut doc, target, plate) = two_plates();
    let body = format!("{plate}.b0");
    let whole = threaded(&mut doc, &plate);
    doc.kernel().taper_takes_whole_face.set(true);
    let taper = plain_hole(&mut doc, &plate, TAPER, 0.0, NPT_DRILL);
    let npt = json!({"thread": {"standard": "npt", "designation": "1/2-14 NPT"}, "taper": true});
    thread(&mut doc, &body, &taper, npt);
    let undercut = json!({"modeled": false, "undercut": {}});
    let grooved = tapped(&mut doc, &plate, GROOVED, undercut);

    moved(&mut doc, &target, by(0.0, 0.0, -1.0), false);
    moved(&mut doc, &body, by(100.0, -100.0, -1.0), false);
    joined(&mut doc, &target, json!(body));
    scaled(&mut doc, &target, [0.0, 100.0, 9.0], [1.5; 3]);
    moved(&mut doc, &target, by(0.0, 0.0, -2.0), false);

    // The top at 7, 3 under the blank plate's.
    let there = |at: [f64; 2]| [1.5 * (at[0] + 100.0), 100.0 + 1.5 * (at[1] - 100.0 - 100.0)];
    let kernel = doc.kernel();
    let groove = format!(
        "{}:thread_undercut({grooved})",
        grooved.split_once(':').unwrap().0
    );
    wall_at(kernel, &grooved, there(GROOVED), [1.0, 7.0], 7.5);
    wall_at(kernel, &groove, there(GROOVED), [-5.0, 1.0], 9.75);
    hollow(kernel, there(AT), [-5.0, 20.0], 3.75);
    hollow(kernel, there(GROOVED), [-5.0, 20.0], 3.75);
    hollow(kernel, there(TAPER), [-9.0, 20.0], 0.75 * NPT_DRILL);

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 3, "{answer:#}");
    let hole = assert_whole(&answer, there(AT), (-3.0, -15.0), 7.5);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_eq!(hole["end"], json!("flat"), "{hole:#}");
    assert_thread(&hole, &whole, M9, true);

    let hole = assert_whole(&answer, there(TAPER), (-3.0, -18.0), 1.5 * NPT_DRILL);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_eq!(hole["end"], json!("through"), "{hole:#}");
    assert_thread(&hole, &taper, "3/4-14 NPT", false);
    assert_eq!(hole["thread"]["tapers"], json!(true), "{hole:#}");

    let hole = assert_whole(&answer, there(GROOVED), (-3.0, -15.0), 7.5);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_eq!(hole["faces"][0], json!(grooved), "{hole:#}");
    assert_eq!(hole["thread"]["designation"], json!(M9), "{hole:#}");
    assert_drills(&mut doc, &target, &whole, -15.0);
}

/// What either body was scaled by before the join: the threaded one's is the
/// hole's, the other's, which would leave it oval, is not. A copy made of
/// the joined body has the hole too.
#[test]
fn a_joined_bodys_threaded_hole_has_its_own_bodys_scales() {
    let (mut doc, target, plate) = two_plates();
    let body = format!("{plate}.b0");
    let wall = threaded(&mut doc, &plate);
    scaled(&mut doc, &target, [0.0, 100.0, 10.0], [1.0, 1.5, 1.5]);
    moved(&mut doc, &body, by(100.0, -100.0, 0.0), false);
    scaled(&mut doc, &body, [100.0, 100.0, 10.0], [1.5; 3]);
    joined(&mut doc, &target, json!(body));
    let copy = moved(&mut doc, &target, by(0.0, 150.0, 0.0), true);

    let kernel = doc.kernel();
    hollow(kernel, [130.0, 130.0], [-2.0, 20.0], 3.75);
    hollow(kernel, [130.0, 280.0], [-2.0, 20.0], 3.75);
    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 2, "{answer:#}");
    let hole = assert_whole(&answer, [130.0, 130.0], (0.0, -12.0), 7.5);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_thread(&hole, &wall, M9, true);
    let hole = assert_whole(&answer, [130.0, 280.0], (0.0, -12.0), 7.5);
    assert_eq!(hole["body"], json!(format!("{copy}.b0")), "{hole:#}");
    assert_thread(&hole, &format!("{copy}:inst1({wall})"), M9, true);
}

/// A copy of the threaded body that is joined to another one, which is moved
/// and scaled after that.
#[test]
fn a_joined_copys_threaded_hole_goes_with_the_body_it_was_joined_to() {
    let (mut doc, target, plate) = two_plates();
    let body = format!("{plate}.b0");
    let wall = threaded(&mut doc, &plate);
    let copy = moved(&mut doc, &body, by(100.0, -100.0, 0.0), true);
    joined(&mut doc, &target, json!(format!("{copy}.b0")));
    moved(&mut doc, &target, by(0.0, 0.0, -2.0), false);
    scaled(&mut doc, &target, [0.0, 100.0, 8.0], [1.5; 3]);

    let kernel = doc.kernel();
    hollow(kernel, AT, [2.0, 20.0], 2.5);
    hollow(kernel, [180.0, 130.0], [-4.0, 20.0], 3.75);
    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 2, "{answer:#}");
    let hole = assert_whole(&answer, AT, (0.0, -8.0), 5.0);
    assert_eq!(hole["body"], json!(body), "{hole:#}");
    assert_thread(&hole, &wall, M6, true);
    let hole = assert_whole(&answer, [180.0, 130.0], (-2.0, -14.0), 7.5);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_thread(&hole, &format!("{copy}:inst1({wall})"), M9, true);
}

/// A body of another component is joined where its occurrence shows it.
#[test]
fn a_linked_tools_threaded_hole_is_where_the_join_read_it() {
    const IN_PLATE: [f64; 2] = [20.0, 20.0];
    let mut doc = blank_plate();
    let target = another_plate(&mut doc, [0.0, 100.0]);
    let target = format!("{target}.b0");
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"translation": [100, 100, 0]}}),
    );
    let plate = another_plate(&mut doc, [0.0, 0.0]);
    let wall = plain_hole(&mut doc, &plate, IN_PLATE, 2.0, 5.0);
    let body = format!("{plate}.b0");
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    joined(&mut doc, &target, json!({"body": body, "occurrence": "O1"}));
    hollow(doc.kernel(), [120.0, 120.0], [2.0, 20.0], 2.5);

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 1, "{answer:#}");
    let hole = assert_whole(&answer, [120.0, 120.0], (0.0, -8.0), 5.0);
    assert_eq!(hole["body"], json!(target), "{hole:#}");
    assert_thread(&hole, &wall, M6, true);
}

/// A boss with a threaded through hole sunk 3 into the plate it is joined
/// to, which fills the hole's end: a blind hole from there on.
#[test]
fn a_threaded_hole_ends_where_the_joined_body_fills_it() {
    let (mut doc, target, plate) = two_plates();
    let body = format!("{plate}.b0");
    let wall = plain_hole(&mut doc, &plate, AT, 0.0, 5.0);
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    joined(&mut doc, &target, json!(body));
    let kernel = doc.kernel();
    hollow(kernel, AT, [3.0, 20.0], 2.5);
    let filled = ([15.0, 215.0], [25.0, 225.0], Some(3.0));
    kernel.openings.borrow_mut().push(filled);

    let hole = assert_whole(&holes(&doc), AT, (0.0, -7.0), 5.0);
    assert_eq!(hole["end"], json!("flat"), "{hole:#}");
    assert_thread(&hole, &wall, M6, true);
    assert_drills(&mut doc, &target, &wall, -7.0);
}

/// A hole through two plates on each other, threaded in the upper one only,
/// is one hole when they are joined, its thread as deep as the upper one.
#[test]
fn a_hole_through_two_joined_plates_is_one_threaded_down_to_the_seam() {
    let mut doc = blank_plate();
    let upper = another_plate(&mut doc, [0.0, 200.0]);
    let lower = another_plate(&mut doc, [0.0, 200.0]);
    let (above, below) = (format!("{upper}.b0"), format!("{lower}.b0"));
    moved(&mut doc, &below, by(0.0, 0.0, -10.0), false);
    let wall = format!("{}:hole0.wall", next(&doc));
    wall_at(doc.kernel(), &wall, AT, [0.0, 10.0], 5.0);
    add(
        &mut doc,
        json!({"type": "hole", "participants": [above, below],
               "placement": {"type": "face", "body": above, "face": format!("{upper}:top"),
                             "points": [[AT[0], AT[1], 10.0]]},
               "diameter": 5, "extent": {"type": "through_all"}}),
    );
    thread(&mut doc, &above, &wall, json!({"modeled": true}));
    joined(&mut doc, &below, json!(above));
    // What is left of the wall is the lower plate's; on the upper one, as it
    // was before the thread, it stays that one's.
    let shape = doc.body_shape(below.parse::<BodyUid>().unwrap()).unwrap();
    let left = Cylinder {
        axis: Axis {
            origin: [AT[0], AT[1], 0.0],
            direction: [0.0, 0.0, -1.0],
        },
        radius: 2.5,
        length: 10.0,
        internal: true,
    };
    let kernel = doc.kernel();
    let on = (shape.history.clone(), wall.clone());
    kernel.shape_cylinders.borrow_mut().insert(on, left);
    hollow(kernel, AT, [-11.0, 20.0], 2.5);

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 1, "{answer:#}");
    let hole = assert_whole(&answer, AT, (0.0, -20.0), 5.0);
    assert_eq!(hole["body"], json!(below), "{hole:#}");
    assert_eq!(hole["end"], json!("through"), "{hole:#}");
    assert_thread(&hole, &wall, M6, true);
    assert!(near(&hole["thread"]["depth"], 10.0), "{hole:#}");
}

/// The modelled thread of a scaled plate, and that of a plate moved, joined
/// to another and scaled, each picked by the face of its grooves for a Thread
/// Milling: its size there, down to its end (mitcad#7416).
#[test]
fn thread_milling_takes_the_thread_of_a_scaled_and_of_a_joined_body_from_a_face() {
    #[track_caller]
    fn assert_milled(doc: &mut Document<MockKernel>, body: &str, groove: &str, bottom: f64) {
        let mut machine = crate::thread_mill_tests::machine();
        machine["id"] = json!("router");
        command(doc, json!({"cmd": "cam_machine_put", "machine": machine}));
        let mut operation = crate::thread_mill_tests::thread(groove, 8, json!({}));
        operation["inputs"][0]["at"]["body"] = json!(body);
        let values = crate::thread_mill_tests::auto(doc, operation);
        let name = &values["thread_name"];
        assert_eq!(name["value"], json!(M9), "{values:#}");
        assert_eq!(name["source"], json!("model"), "{values:#}");
        assert_eq!(name["inside"], json!(true), "{values:#}");
        assert!(near(&values["thread_pitch"]["value"], 1.25), "{values:#}");
        assert!(near(&values["bottom"]["value"], bottom), "{values:#}");
    }
    let groove = |doc: &Document<MockKernel>, wall: &str| {
        format!("{}:thread({wall})", doc.features().last().unwrap().uid)
    };

    let (mut doc, _, plate) = two_plates();
    let body = format!("{plate}.b0");
    let wall = threaded(&mut doc, &plate);
    let picked = groove(&doc, &wall);
    scaled(&mut doc, &body, [0.0, 200.0, 10.0], [1.5; 3]);
    hollow(doc.kernel(), [30.0, 230.0], [-2.0, 20.0], 3.75);
    assert_milled(&mut doc, &body, &picked, -12.0);

    let (mut doc, target, plate) = two_plates();
    let body = format!("{plate}.b0");
    let wall = threaded(&mut doc, &plate);
    let picked = groove(&doc, &wall);
    moved(&mut doc, &target, by(0.0, 0.0, -1.0), false);
    moved(&mut doc, &body, by(100.0, -100.0, -1.0), false);
    joined(&mut doc, &target, json!(body));
    scaled(&mut doc, &target, [0.0, 100.0, 9.0], [1.5; 3]);
    moved(&mut doc, &target, by(0.0, 0.0, -2.0), false);
    hollow(doc.kernel(), [180.0, 130.0], [-5.0, 20.0], 3.75);
    assert_milled(&mut doc, &target, &picked, -15.0);
}
