// SPDX-License-Identifier: MIT
//! Threaded holes in a body that a Scale feature scaled after the thread
//! (mitcad#7248): in a 100 × 60 × 10 plate scaled about a corner of its top
//! (at work Z 0), a hole whose Thread feature took its whole wall, a tapped
//! one whose thread did and one whose thread left the wall's lower 3 mm.
//! Each is found from its start to its bottom at its scaled diameter, with
//! the thread the `threads` query lists on its wall: at the size it has in
//! the scaled body (mitcad#7249). So is a plain hole of a cut circle, whose
//! wall an uneven scale keeps as a spline.
//!
//! The real kernel's: `tools/cli/cam-scaled-thread-holes-test.py`.

use super::threaded_bores_7246_tests::{assert_whole, blank_plate, hollow, near, wall_at};
use super::threaded_walls_7247_tests::{
    M6, add, another_plate, assert_thread, by, moved, next, plain_hole, thread,
};
use super::*;

/// The corner of the plate's top the scales are about.
const CORNER: [f64; 3] = [0.0, 100.0, 10.0];
const THREADED: [f64; 2] = [20.0, 120.0];
const TAPPED: [f64; 2] = [70.0, 140.0];
const PART: [f64; 2] = [25.0, 145.0];

/// Scales `body` about [`CORNER`] by `factors` along X, Y and Z.
fn scaled(doc: &mut Document<MockKernel>, body: &str, factors: [f64; 3]) {
    let [x, y, z] = factors;
    let scale = if x == y && y == z {
        json!({"type": "uniform", "factor": x})
    } else {
        json!({"type": "non_uniform", "x": x, "y": y, "z": z})
    };
    add(
        doc,
        json!({"type": "scale", "bodies": [body],
               "point": {"type": "fixed", "point": CORNER}, "scale": scale}),
    );
}

/// Where a scale by `factors` puts a point.
fn put(factors: [f64; 3], point: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| CORNER[i] + factors[i] * (point[i] - CORNER[i]))
}

/// A tapped M6 hole 8 deep with a modelled thread with the fields of
/// `extra`; its wall.
pub(super) fn tapped(
    doc: &mut Document<MockKernel>,
    plate: &str,
    at: [f64; 2],
    extra: Value,
) -> String {
    let wall = format!("{}:hole0.wall", next(doc));
    wall_at(doc.kernel(), &wall, at, [2.0, 10.0], 5.0);
    let mut size = json!({"designation": "M6x1", "class": "6H", "modeled": true});
    for (key, value) in extra.as_object().unwrap() {
        size[key] = value.clone();
    }
    let body = format!("{plate}.b0");
    add(
        doc,
        json!({"type": "hole", "participants": [body],
               "placement": {"type": "face", "body": body, "face": format!("{plate}:top"),
                             "points": [[at[0], at[1], 10.0]]},
               "diameter": 5, "extent": {"type": "distance", "depth": 8}, "thread": size}),
    );
    wall
}

/// Checks that a hole's thread is the one the `threads` query lists on
/// `wall` of `body`.
#[track_caller]
fn assert_listed(doc: &Document<MockKernel>, hole: &Value, body: &str, wall: &str) {
    let threads = query(doc, json!({"query": "threads"}));
    let on: Vec<&Value> = threads
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["body"] == json!(body) && t["face"] == json!(wall))
        .collect();
    assert_eq!(on.len(), 1, "on {wall}: {threads:#}");
    let (listed, found) = (on[0], &hole["thread"]);
    let name = |key: &str| listed[key].as_str().unwrap().to_owned();
    assert_eq!(
        found["designation"],
        json!(format!("{} - {}", name("designation"), name("class"))),
        "{hole:#}"
    );
    for (key, of) in [
        ("major", "major_diameter"),
        ("minor", "minor_diameter"),
        ("pitch", "pitch"),
    ] {
        let value = listed[of].as_f64().unwrap();
        assert!(near(&found[key], value), "{key}: {hole:#} {listed:#}");
    }
    assert_eq!(found["modelled"], listed["modeled"], "{hole:#}");
    let depth = listed.get("depth").unwrap_or(&Value::Null);
    assert_eq!(found["depth"].as_f64(), depth.as_f64(), "{hole:#}");
}

/// Scaled evenly, and more along the holes' axes than across them.
#[test]
fn threaded_holes_are_found_whole_in_a_body_scaled_after_their_threads() {
    // (An M6 at 1.5 times is an M9, at 1.25 times an M7.)
    for (factors, size) in [([1.5; 3], "M9x1.25 - 6H"), ([1.25, 1.25, 2.0], "M7x1 - 6H")] {
        let mut doc = blank_plate();
        let plate = another_plate(&mut doc, [0.0, 100.0]);
        let body = format!("{plate}.b0");
        let threaded = plain_hole(&mut doc, &plate, THREADED, 2.0, 5.0);
        thread(&mut doc, &body, &threaded, json!({"modeled": true}));
        let whole = tapped(&mut doc, &plate, TAPPED, json!({}));
        let part = tapped(&mut doc, &plate, PART, json!({"length": 5}));
        scaled(&mut doc, &body, factors);

        let (across, along) = (factors[0], factors[2]);
        let there = |at: [f64; 2]| {
            let [x, y, _] = put(factors, [at[0], at[1], 10.0]);
            [x, y]
        };
        let floor = 10.0 - 8.0 * along;
        let kernel = doc.kernel();
        // What the part thread left of its wall, scaled.
        let left = [floor, 10.0 - 5.0 * along];
        wall_at(kernel, &part, there(PART), left, 5.0 * across);
        for at in [THREADED, TAPPED, PART] {
            hollow(kernel, there(at), [floor, 20.0], 2.5 * across);
        }

        let answer = holes(&doc);
        assert_eq!(answer["holes"].as_array().unwrap().len(), 3, "{answer:#}");
        for (wall, at) in [(&threaded, THREADED), (&whole, TAPPED), (&part, PART)] {
            let hole = assert_whole(&answer, there(at), (0.0, -8.0 * along), 5.0 * across);
            assert_eq!(hole["body"], json!(body), "{hole:#}");
            assert_eq!(hole["end"], json!("flat"), "{hole:#}");
            assert_thread(&hole, wall, size, true);
            assert_listed(&doc, &hole, &body, wall);
        }
    }
}

/// A bore follows moves and scales in their order, and a copy made between
/// two scales keeps the first one's size.
#[test]
fn a_threaded_bore_follows_moves_scales_and_copies_in_their_order() {
    let mut doc = blank_plate();
    let plate = another_plate(&mut doc, [0.0, 100.0]);
    let body = format!("{plate}.b0");
    let wall = plain_hole(&mut doc, &plate, THREADED, 2.0, 5.0);
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    moved(&mut doc, &body, by(0.0, 0.0, -3.0), false);
    scaled(&mut doc, &body, [2.0; 3]);
    let copy = moved(&mut doc, &body, by(250.0, 0.0, 0.0), true);
    scaled(&mut doc, &body, [0.5; 3]);

    // Its start at 7 and its floor at -1, twice as far under the corner's 10
    // in the copy.
    let kernel = doc.kernel();
    let there = [290.0, 140.0];
    hollow(kernel, THREADED, [-1.0, 20.0], 2.5);
    hollow(kernel, there, [-12.0, 20.0], 5.0);
    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 2, "{answer:#}");
    let hole = assert_whole(&answer, THREADED, (-3.0, -11.0), 5.0);
    assert_thread(&hole, &wall, M6, true);
    let hole = assert_whole(&answer, there, (-6.0, -22.0), 10.0);
    assert_eq!(hole["body"], json!(format!("{copy}.b0")), "{hole:#}");
    assert_thread(
        &hole,
        &format!("{copy}:inst1({wall})"),
        "M12x1.75 - 6H",
        true,
    );
}

/// A hole that a scale leaves oval is no round hole.
#[test]
fn a_threaded_hole_scaled_out_of_round_is_not_found() {
    let mut doc = blank_plate();
    let plate = another_plate(&mut doc, [0.0, 100.0]);
    let body = format!("{plate}.b0");
    let wall = plain_hole(&mut doc, &plate, THREADED, 2.0, 5.0);
    thread(&mut doc, &body, &wall, json!({"modeled": true}));
    scaled(&mut doc, &body, [1.5, 1.0, 1.0]);
    hollow(doc.kernel(), [30.0, 120.0], [2.0, 20.0], 2.5);
    let answer = holes(&doc);
    assert_eq!(answer["holes"], json!([]), "{answer:#}");
}

/// A plain hole of a cut circle in a body scaled more along it than across:
/// its wall is a spline that lies on a cylinder (mitcad#7249).
#[test]
fn a_round_hole_of_a_cut_circle_is_found_in_a_body_scaled_unevenly() {
    let factors = [1.25, 1.25, 2.0];
    let mut doc = blank_plate();
    let plate = another_plate(&mut doc, [0.0, 100.0]);
    let body = format!("{plate}.b0");
    let wall = format!("{}:side0", next(&doc));
    wall_at(doc.kernel(), &wall, THREADED, [2.0, 10.0], 5.0);
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": {"origin": [0, 0, 2], "normal": [0, 0, 1]},
               "center": THREADED, "diameter": 5, "height": 8, "operation": "cut",
               "participants": [body]}),
    );
    scaled(&mut doc, &body, factors);

    let [x, y, floor] = put(factors, [THREADED[0], THREADED[1], 2.0]);
    let kernel = doc.kernel();
    wall_at(kernel, &wall, [x, y], [floor, 10.0], 6.25);
    let mut listed = kernel.listed_surfaces.borrow_mut();
    listed.insert(wall.clone(), "bspline".to_owned());
    drop(listed);
    hollow(kernel, [x, y], [floor, 20.0], 3.125);

    let answer = holes(&doc);
    assert_eq!(answer["holes"].as_array().unwrap().len(), 1, "{answer:#}");
    let hole = assert_whole(&answer, [x, y], (0.0, floor - 10.0), 6.25);
    assert_eq!(hole["body"], json!(body), "{hole:#}");
    assert_eq!(hole["faces"], json!([wall]), "{hole:#}");
    assert_eq!(hole["thread"], Value::Null, "{hole:#}");
}
