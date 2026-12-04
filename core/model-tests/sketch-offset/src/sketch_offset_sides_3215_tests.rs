// SPDX-License-Identifier: MIT
//! Sketch Offset's Direction (mitcad#3215, GitHub mitcad/Mitcad#808), with
//! the mock kernel: Two Sides offsets a chain to both sides, each side by a
//! distance of its own, Symmetric by one distance; One Side stays as it was.
//!
//! - A line, an open chain and a closed loop: one command makes both sides,
//!   each result at its distance on its side of its source, and one Undo
//!   takes both back.
//! - A side that cannot be made fails the command, the message naming the
//!   side, and nothing of the other side is kept.
//! - Saved and opened again, the two still name each other: Edit Offset
//!   edits the pair from either side; a Symmetric pair's distance and a
//!   changed source move both sides, one distance of a Two Sides pair
//!   leaves the other as it is; the direction changes between Two Sides and
//!   Symmetric, Flip turns both sides round and Corners apply to both.
//! - An offset to one side has no pair; removing one side of a pair leaves
//!   the other an offset to one side.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn doc() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), json, "saving again gives the same file");
    loaded.recompute();
    loaded
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn count(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// A line's ends, start first.
fn ends(s: &Value, line: &str) -> [[f64; 2]; 2] {
    let g = &entity(s, line)["geometry"];
    [xy(&g["start"]), xy(&g["end"])]
}

/// The two offsets of a pair, the one to the right of its chain first, each
/// naming the other.
fn sides(s: &Value) -> (Value, Value) {
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 2, "{s}");
    let right = offsets
        .iter()
        .find(|o| o["left"] != true)
        .unwrap_or_else(|| panic!("no offset to the right: {s}"))
        .clone();
    let left = offsets
        .iter()
        .find(|o| o["left"] == true)
        .unwrap_or_else(|| panic!("no offset to the left: {s}"))
        .clone();
    assert_eq!(right["pair"], left["id"], "{s}");
    assert_eq!(left["pair"], right["id"], "{s}");
    assert_eq!(right["symmetric"], left["symmetric"], "{s}");
    (right, left)
}

fn id(offset: &Value) -> String {
    offset["id"].as_str().unwrap().to_owned()
}

/// Each result of `offset` lies at `distance` from its source line, both
/// its ends, on the side the offset says (the sources run along their
/// chain, lines only, none vanishing).
fn check_side(s: &Value, offset: &Value, distance: f64) {
    let sign = if offset["left"] == true { 1.0 } else { -1.0 };
    let curves = strings(&offset["curves"]);
    let results = strings(&offset["results"]);
    assert_eq!(curves.len(), results.len(), "{offset}: {s}");
    for (curve, result) in curves.iter().zip(&results) {
        let [a, b] = ends(s, curve);
        let length = sub(b, a)[0].hypot(sub(b, a)[1]);
        for p in ends(s, result) {
            let h = cross(sub(b, a), sub(p, a)) / length;
            assert!(
                close(h, sign * distance),
                "{result} lies {h} from {curve}, not {}: {s}",
                sign * distance
            );
        }
    }
}

fn sketch_of(entities: Value) -> Document<MockKernel> {
    let mut d = doc();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities}}),
    );
    d
}

/// F1: a line c3 from p1 (0, 0) to p2 (40, 0).
fn line() -> Document<MockKernel> {
    sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "p2", "type": "point", "at": [40.0, 0.0]},
        {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]))
}

/// F1: an open chain, c4 from p1 (0, 0) to p2 (40, 0), c5 on to p3 (40, 30).
fn corner() -> Document<MockKernel> {
    sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "p2", "type": "point", "at": [40.0, 0.0]},
        {"id": "p3", "type": "point", "at": [40.0, 30.0]},
        {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]))
}

/// F1: a 40 x 20 rectangle, counter-clockwise, c5 to c8 (its right side is
/// outside).
fn rectangle() -> Document<MockKernel> {
    sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "p2", "type": "point", "at": [40.0, 0.0]},
        {"id": "p3", "type": "point", "at": [40.0, 20.0]},
        {"id": "p4", "type": "point", "at": [0.0, 20.0]},
        {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
        {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
        {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]))
}

fn edit(d: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.edit_offset", "sketch": "F1"});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd)
}

#[test]
fn two_sides_offset_a_line_by_each_distance_to_opposite_sides() {
    let mut d = line();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3,
               "direction": "two_sides", "distance2": 5}),
    );
    assert_eq!(count(&made["made"]), 2, "{made}");
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (right, left) = sides(&s);
    // 3 mm on the right (below the line), 5 mm on the left.
    check_side(&s, &right, 3.0);
    check_side(&s, &left, 5.0);
    assert!(right["symmetric"].is_null(), "{s}");
    assert_ne!(right["distance"], left["distance"], "{s}");
    // Both linked to the source: the line's offsets follow it.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p2", "to": [40.0, 12.0]}),
    );
    let s = sketch(&d, "F1");
    let (right, left) = sides(&s);
    check_side(&s, &right, 3.0);
    check_side(&s, &left, 5.0);
}

#[test]
fn symmetric_offsets_an_open_chain_by_one_distance_to_both_sides() {
    // Flip (a negative distance) only says which side is the first.
    let mut d = corner();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c4", "c5"], "distance": -3,
               "direction": "symmetric"}),
    );
    assert_eq!(count(&made["made"]), 4, "{made}");
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (right, left) = sides(&s);
    check_side(&s, &right, 3.0);
    check_side(&s, &left, 3.0);
    assert_eq!(right["symmetric"], true, "{s}");
    assert_eq!(right["distance"], left["distance"], "one parameter: {s}");
    // The first side is the flipped one, to the left.
    assert_eq!(
        strings(&made["made"])[0],
        strings(&left["results"])[0],
        "{made}"
    );
}

#[test]
fn two_sides_offset_a_closed_loop_and_one_undo_takes_both_back() {
    let mut d = rectangle();
    let before = sketch(&d, "F1");
    let made = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c5", "c6", "c7", "c8"],
               "distance": 3, "direction": "two_sides", "distance2": 5}),
    );
    assert_eq!(count(&made["made"]), 8, "{made}");
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (outside, inside) = sides(&s);
    check_side(&s, &outside, 3.0);
    check_side(&s, &inside, 5.0);
    // The outside's bottom side 3 mm below, the inside's 5 mm above.
    let bottom = |o: &Value| {
        let at = strings(&o["curves"])
            .iter()
            .position(|c| c == "c5")
            .unwrap_or_else(|| panic!("c5 not offset: {s}"));
        ends(&s, &strings(&o["results"])[at])[0][1]
    };
    assert!(close(bottom(&outside), -3.0), "{s}");
    assert!(close(bottom(&inside), 5.0), "{s}");
    assert_eq!(s["dof"], before["dof"], "the results add no freedom: {s}");

    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d, "F1");
    assert_eq!(count(&s["offsets"]), 0, "{s}");
    assert_eq!(count(&s["entities"]), count(&before["entities"]), "{s}");
}

#[test]
fn a_side_that_cannot_be_made_fails_the_whole_offset_naming_it() {
    // A circle of radius 4: 5 mm inward is past its centre.
    let mut d = sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "c2", "type": "circle", "center": "p1", "radius": 4}]));
    let before = sketch(&d, "F1");
    let second = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c2"], "distance": 3,
               "direction": "two_sides", "distance2": 5}),
    );
    assert!(
        second.contains("the second side cannot be offset"),
        "{second}"
    );
    let first = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c2"], "distance": -5,
               "direction": "two_sides", "distance2": 3}),
    );
    assert!(first.contains("the first side cannot be offset"), "{first}");
    let zero = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c2"], "distance": 3,
               "direction": "two_sides", "distance2": 0}),
    );
    assert!(zero.contains("the second side cannot be offset"), "{zero}");
    // Nothing of either side is kept.
    let s = sketch(&d, "F1");
    assert_eq!(count(&s["offsets"]), 0, "{s}");
    assert_eq!(count(&s["entities"]), count(&before["entities"]), "{s}");
    // Both sides within the circle's radius work.
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c2"], "distance": 3,
               "direction": "symmetric"}),
    );
    let s = sketch(&d, "F1");
    let (outside, inside) = sides(&s);
    let radius = |o: &Value| {
        entity(&s, &strings(&o["results"])[0])["geometry"]["radius"]
            .as_f64()
            .unwrap()
    };
    assert!(close(radius(&outside), 7.0), "{s}");
    assert!(close(radius(&inside), 1.0), "{s}");
}

#[test]
fn a_symmetric_pair_reopened_edits_from_either_side_and_follows_its_source() {
    let mut d = corner();
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c4", "c5"], "distance": 3,
               "direction": "symmetric"}),
    );
    let mut d = reopened(&d);
    let s = sketch(&d, "F1");
    let (right, left) = sides(&s);
    assert_eq!(right["symmetric"], true, "{s}");
    check_side(&s, &right, 3.0);
    check_side(&s, &left, 3.0);
    // From the second side: both sides.
    edit(&mut d, json!({"offset": id(&left), "distance": 4}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 4.0);
    check_side(&s, &l, 4.0);
    assert_eq!(r["distance"], l["distance"], "{s}");
    // From the first side: both sides.
    edit(&mut d, json!({"offset": id(&right), "distance": 2.5}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 2.5);
    check_side(&s, &l, 2.5);
    // A source curve changed: both sides follow.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p3", "to": [50.0, 30.0]}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (r, l) = sides(&s);
    check_side(&s, &r, 2.5);
    check_side(&s, &l, 2.5);
}

#[test]
fn a_two_sides_pair_reopened_edits_each_distance_its_direction_and_flip() {
    let mut d = line();
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3,
               "direction": "two_sides", "distance2": 5}),
    );
    let mut d = reopened(&d);
    let s = sketch(&d, "F1");
    let (right, left) = sides(&s);
    let (a, b) = (id(&right), id(&left));
    // One distance: the other stays.
    edit(&mut d, json!({"offset": a, "distance": 4}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 4.0);
    check_side(&s, &l, 5.0);
    // From the other side, as Edit Offset's panel sends it: the picked
    // side's distance first, the other side's second.
    edit(&mut d, json!({"offset": b, "distance": 5, "distance2": 6}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 6.0);
    check_side(&s, &l, 5.0);
    // Symmetric: the picked side's distance on both.
    edit(&mut d, json!({"offset": a, "direction": "symmetric"}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    assert_eq!(r["symmetric"], true, "{s}");
    assert_eq!(r["distance"], l["distance"], "{s}");
    check_side(&s, &r, 6.0);
    check_side(&s, &l, 6.0);
    edit(&mut d, json!({"offset": b, "distance": 7}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 7.0);
    check_side(&s, &l, 7.0);
    // Two Sides again: the other side gets a distance of its own.
    edit(
        &mut d,
        json!({"offset": a, "direction": "two_sides", "distance2": 2}),
    );
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    assert!(r["symmetric"].is_null(), "{s}");
    assert_ne!(r["distance"], l["distance"], "{s}");
    check_side(&s, &r, 7.0);
    check_side(&s, &l, 2.0);
    edit(&mut d, json!({"offset": a, "distance": 8}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 8.0);
    check_side(&s, &l, 2.0);
    // Flip turns both sides round.
    edit(&mut d, json!({"offset": a, "flip": true}));
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    assert_eq!(id(&r), b, "{s}");
    assert_eq!(id(&l), a, "{s}");
    check_side(&s, &r, 2.0);
    check_side(&s, &l, 8.0);
    // A symmetric pair has one distance.
    let two = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": a,
               "direction": "symmetric", "distance2": 3}),
    );
    assert!(two.contains("one distance"), "{two}");
}

#[test]
fn corners_of_a_pair_apply_to_both_sides() {
    let mut d = corner();
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c4", "c5"], "distance": 3,
               "direction": "two_sides", "distance2": 2}),
    );
    let s = sketch(&d, "F1");
    let (right, left) = sides(&s);
    edit(&mut d, json!({"offset": id(&left), "corners": "round"}));
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (r, l) = sides(&s);
    assert_eq!(r["round"], true, "{s}");
    assert_eq!(l["round"], true, "{s}");
    // The chain turns left: the right side's corner is outer and round, the
    // left side's inner and trimmed.
    assert_eq!(count(&r["corners"]), 1, "{s}");
    assert_eq!(count(&l["corners"]), 0, "{s}");
    check_side(&s, &r, 3.0);
    check_side(&s, &l, 2.0);
    assert_eq!(id(&r), id(&right), "{s}");
}

#[test]
fn one_side_stays_as_it_was_and_a_removed_side_leaves_one() {
    // One Side (the default): no pair, no second distance.
    let mut d = line();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3}),
    );
    assert_eq!(count(&made["made"]), 1, "{made}");
    let s = sketch(&d, "F1");
    let offset = &s["offsets"][0];
    assert!(offset["pair"].is_null(), "{s}");
    assert!(offset["symmetric"].is_null(), "{s}");
    check_side(&s, offset, 3.0);
    let k = id(offset);
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k, "distance2": 4}),
    );
    assert!(refused.contains("one side only"), "{refused}");
    // Edit Offset's Flip as before.
    edit(&mut d, json!({"offset": k, "distance": 4, "flip": true}));
    let s = sketch(&d, "F1");
    assert_eq!(s["offsets"][0]["left"], true, "{s}");
    check_side(&s, &s["offsets"][0], 4.0);
    // The direction's fields belong together.
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3,
               "direction": "two_sides"}),
    );
    assert!(refused.contains("distance2"), "{refused}");
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3,
               "distance2": 4}),
    );
    assert!(refused.contains("distance2"), "{refused}");

    // A pair whose one side is removed (its curves freed from the source).
    let mut d = line();
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c3"], "distance": 3,
               "direction": "symmetric"}),
    );
    let s = sketch(&d, "F1");
    let (right, left) = sides(&s);
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [id(&left)]}),
    );
    let s = sketch(&d, "F1");
    assert_eq!(count(&s["offsets"]), 1, "{s}");
    let kept = &s["offsets"][0];
    assert_eq!(kept["id"], right["id"], "{s}");
    assert!(kept["pair"].is_null(), "{s}");
    assert!(kept["symmetric"].is_null(), "{s}");
    edit(&mut d, json!({"offset": id(&right), "distance": 4}));
    let s = sketch(&d, "F1");
    check_side(&s, &s["offsets"][0], 4.0);
}
