// SPDX-License-Identifier: MIT
//! The references a place on a face is measured from (mitcad#7709):
//!
//! - two edges given without distances answer those of the click, square to
//!   each other and at another angle, and parallel ones are refused;
//! - another edge (`measure_from`) takes the place of the reference it runs
//!   with, or of the one named: the component stays where it is, and the
//!   mount's record is as if that edge had been given.

use super::*;

use std::f64::consts::FRAC_PI_2;

impl Rig {
    /// The straight edge of the plate's top on its side `side`: side0 is at
    /// y = 0, side1 at x = PL, side2 at y = 80 and side3 at x = 0.
    fn edge(&self, side: &str) -> Value {
        json!({"body": BodyUid::new(self.solid, 0), "edge": edge_name(self.solid, "top", side)})
    }

    /// The preview's place: measured from the edges `sides` at `distances`,
    /// the middle of the holes at (`x`, `y`).
    fn measured(&self, place: &Value, sides: [&str; 2], distances: [f64; 2], [x, y]: [f64; 2]) {
        assert_eq!(place["measured_from"], "edges", "{place}");
        for (i, (side, distance)) in sides.into_iter().zip(distances).enumerate() {
            let edge = &self.edge(side)["edge"];
            assert_eq!(place["edges"][i]["geometry"]["edge"], *edge, "{place}");
            assert!(close(&place["distances"][i], distance), "{place}");
        }
        assert!(
            close(&place["at"][0], x) && close(&place["at"][1], y),
            "{place}"
        );
    }
}

/// The mock's edge of the plate at x = 120 set aslant: from (120, 0) to
/// (100, 80).
fn slanted(r: &Rig) {
    r.doc.kernel().edge_curves.borrow_mut().insert(
        edge_name(r.solid, "top", "side1"),
        CurveGeometry::Line {
            start: [120.0, 0.0, 10.0],
            end: [100.0, 80.0, 10.0],
        },
    );
}

/// How far (`x`, `y`) is from the line of [`slanted`], square to it.
fn from_slanted(x: f64, y: f64) -> f64 {
    (80.0 * (120.0 - x) - 20.0 * y) / 80f64.hypot(20.0)
}

#[test]
fn two_edges_given_without_distances_answer_those_of_the_click() {
    let mut r = rig(5.5);
    let two =
        |r: &Rig, a: &str, b: &str| json!({"place": {"edge1": r.edge(a), "edge2": r.edge(b)}});
    // Square to each other: from the far edges.
    let preview = r.preview(40.0, 30.0, two(&r, "side2", "side1"));
    r.measured(
        &preview["on_face"],
        ["side2", "side1"],
        [50.0, 80.0],
        [40.0, 30.0],
    );
    // Two that never meet.
    let fields = r.fields(40.0, 30.0, two(&r, "side0", "side2"));
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("parallel"), "{error}");
    // At another angle: each distance square to its own edge.
    slanted(&r);
    let there = from_slanted(40.0, 30.0);
    let preview = r.preview(40.0, 30.0, two(&r, "side0", "side1"));
    r.measured(
        &preview["on_face"],
        ["side0", "side1"],
        [30.0, there],
        [40.0, 30.0],
    );
    let more = two(&r, "side0", "side1");
    let answer = r.mount(40.0, 30.0, more);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(40.0, 30.0, 0.0)
    ));
    let place = r.record()["place"].clone();
    assert!(close(&place["offset2"], there), "{place}");
}

#[test]
fn another_edge_takes_the_place_of_a_reference_and_the_component_stays() {
    let mut r = rig(5.5);
    let from = |r: &Rig, side: &str| json!({"edge": r.edge(side)});
    // The click is 30 from side0 and 40 from side3. The edge beyond runs
    // with the second reference.
    let more = json!({"measure_from": from(&r, "side1")});
    let preview = r.preview(40.0, 30.0, more.clone());
    r.measured(
        &preview["on_face"],
        ["side0", "side1"],
        [30.0, 80.0],
        [40.0, 30.0],
    );
    // As the first reference: the one it took the place of stays along it.
    let mut first = more.clone();
    first["measure_from"]["reference"] = json!(1);
    let preview = r.preview(40.0, 30.0, first);
    r.measured(
        &preview["on_face"],
        ["side1", "side0"],
        [80.0, 30.0],
        [40.0, 30.0],
    );
    // From 10 beside the face's middle, to an edge and the one nearest
    // across it.
    let preview = r.preview(
        40.0,
        30.0,
        json!({"center": "middle", "place": {"offset1": -10},
               "measure_from": from(&r, "side2")}),
    );
    r.measured(
        &preview["on_face"],
        ["side2", "side3"],
        [40.0, 50.0],
        [50.0, 40.0],
    );
    // An edge aslant: the one it is least square to goes.
    slanted(&r);
    let preview = r.preview(40.0, 30.0, more.clone());
    r.measured(
        &preview["on_face"],
        ["side0", "side1"],
        [30.0, from_slanted(40.0, 30.0)],
        [40.0, 30.0],
    );
    // The mount's record knows the edge, not how it was asked for.
    r.mount(40.0, 30.0, more);
    let record = r.record();
    assert!(record.get("measure_from").is_none(), "{record}");
    assert_eq!(record["place"]["edge2"], r.edge("side1"), "{record}");
    // What is no other edge is refused.
    for (by, why) in [
        (json!({"edge": r.face("top")}), "straight edge"),
        (
            json!({"edge": r.edge("side1"), "reference": 3}),
            "reference is 1 or 2",
        ),
    ] {
        let fields = r.fields(40.0, 30.0, json!({"measure_from": by}));
        let error = command(&mut r.doc, fields).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn off_existing_holes_it_keeps_the_turn_they_gave_it() {
    let mut r = rig(5.5);
    r.drill(&square(50.0, 40.0), 5.5, None);
    let near = json!({"hole": {"depth": "through"}});
    let preview = r.preview(50.0, 40.0, near.clone());
    let turned = preview["on_face"]["matches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| close(&m["angle"], FRAC_PI_2))
        .unwrap_or_else(|| panic!("no place at 90 degrees: {preview}"));
    let mut more = near;
    more["existing"] = turned["existing"].clone();
    more["measure_from"] = json!({"edge": r.edge("side1")});
    let preview = r.preview(50.0, 40.0, more);
    let place = &preview["on_face"];
    assert!(close(&place["angle"], FRAC_PI_2), "{preview}");
    assert!(
        close(&place["at"][0], 50.0) && close(&place["at"][1], 40.0),
        "{preview}"
    );
    // From the clicked edge at x = 120; the other is the one nearest.
    let clicked = &r.edge("side1")["edge"];
    let row = (0..2)
        .find(|i| place["edges"][*i]["geometry"]["edge"] == *clicked)
        .unwrap_or_else(|| panic!("not measured from the edge: {preview}"));
    assert!(close(&place["distances"][row], 70.0), "{preview}");
    assert!(close(&place["distances"][1 - row], 40.0), "{preview}");
}
