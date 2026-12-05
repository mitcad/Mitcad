// SPDX-License-Identifier: MIT
//! Edit Offset between One Side and a Two Sides or Symmetric pair
//! (mitcad#3374, follow-up of mitcad#3215), with the mock kernel.
//!
//! - An offset to one side made Two Sides or Symmetric gets its other side,
//!   linked as a pair with the same Corners, in one command that one Undo
//!   takes back; saved and opened again, the pair edits from either side.
//! - A pair made One Side from either side keeps the edited side and
//!   removes the other with its curves, in one command that one Undo takes
//!   back; saved and opened again, what is left is an offset to one side.
//! - A second side that cannot be made fails the edit, naming the second
//!   side, and nothing changes; the fields that do not go together are
//!   refused.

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
    assert_eq!(right["round"], left["round"], "the same Corners: {s}");
    (right, left)
}

/// The only offset, to one side: no pair.
fn single(s: &Value) -> Value {
    assert_eq!(count(&s["offsets"]), 1, "{s}");
    let offset = s["offsets"][0].clone();
    assert!(offset["pair"].is_null(), "{s}");
    assert!(offset["symmetric"].is_null(), "{s}");
    offset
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

fn offset(d: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.offset", "sketch": "F1"});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd)
}

fn edit(d: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.edit_offset", "sketch": "F1"});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd)
}

fn undo(d: &mut Document<MockKernel>) {
    command(d, json!({"cmd": "undo"}));
}

#[test]
fn an_offset_to_one_side_made_two_sides_gets_its_other_side() {
    let mut d = line();
    offset(&mut d, json!({"curves": ["c3"], "distance": 3}));
    let before = sketch(&d, "F1");
    let k = id(&single(&before));

    let made = edit(
        &mut d,
        json!({"offset": k, "direction": "two_sides", "distance2": 5}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (right, left) = sides(&s);
    // The edited offset stays, 3 mm on the right (below the line); the new
    // side is 5 mm on the left, by a parameter of its own.
    assert_eq!(id(&right), k, "{s}");
    check_side(&s, &right, 3.0);
    check_side(&s, &left, 5.0);
    assert!(right["symmetric"].is_null(), "{s}");
    assert_ne!(right["distance"], left["distance"], "{s}");
    // Held as the same pair made by Offset is.
    let mut direct = line();
    offset(
        &mut direct,
        json!({"curves": ["c3"], "distance": 3, "direction": "two_sides", "distance2": 5}),
    );
    assert_eq!(s["dof"], sketch(&direct, "F1")["dof"], "{s}");
    // The edit's made: the edited side's curves, then the other side's.
    assert_eq!(
        strings(&made["made"]),
        [strings(&right["results"]), strings(&left["results"])].concat(),
        "{made}"
    );

    // Saved and opened again: a pair, edited from either side.
    let mut again = reopened(&d);
    let s = sketch(&again, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 3.0);
    check_side(&s, &l, 5.0);
    edit(
        &mut again,
        json!({"offset": id(&l), "distance": 6, "distance2": 2}),
    );
    let s = sketch(&again, "F1");
    let (r, l) = sides(&s);
    check_side(&s, &r, 2.0);
    check_side(&s, &l, 6.0);

    // One Undo: the offset to one side as it was.
    undo(&mut d);
    let s = sketch(&d, "F1");
    assert_eq!(single(&s), single(&before), "{s}");
    assert_eq!(s["entities"], before["entities"], "{s}");
}

#[test]
fn an_offset_to_one_side_made_symmetric_uses_its_distance_on_both_sides() {
    // Edited in the same command: its distance and its side (Flip).
    let mut d = corner();
    offset(
        &mut d,
        json!({"curves": ["c4", "c5"], "distance": 3, "corners": "round"}),
    );
    let before = sketch(&d, "F1");
    let k = id(&single(&before));
    assert_eq!(before["offsets"][0]["round"], true, "{before}");

    edit(
        &mut d,
        json!({"offset": k, "direction": "symmetric", "distance": 4, "flip": true}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let (right, left) = sides(&s);
    assert_eq!(id(&left), k, "flipped to the left: {s}");
    assert_eq!(right["symmetric"], true, "{s}");
    assert_eq!(right["distance"], left["distance"], "one parameter: {s}");
    assert_eq!(right["round"], true, "the same Corners: {s}");
    check_side(&s, &right, 4.0);
    check_side(&s, &left, 4.0);
    // The chain turns left: the right side's corner is outer and round.
    assert_eq!(count(&right["corners"]), 1, "{s}");
    assert_eq!(count(&left["corners"]), 0, "{s}");

    // Saved and opened again: one distance, set from the new side.
    let mut again = reopened(&d);
    let s = sketch(&again, "F1");
    let (r, l) = sides(&s);
    assert_eq!(r["symmetric"], true, "{s}");
    edit(&mut again, json!({"offset": id(&r), "distance": 2}));
    let s = sketch(&again, "F1");
    let (r, l2) = sides(&s);
    check_side(&s, &r, 2.0);
    check_side(&s, &l2, 2.0);
    assert_eq!(id(&l2), id(&l), "{s}");

    // One Undo: the offset to one side as it was.
    undo(&mut d);
    let s = sketch(&d, "F1");
    assert_eq!(single(&s), single(&before), "{s}");
    assert_eq!(s["entities"], before["entities"], "{s}");
}

#[test]
fn a_two_sides_pair_made_one_side_keeps_the_edited_side() {
    let mut d = line();
    offset(
        &mut d,
        json!({"curves": ["c3"], "distance": 3, "direction": "two_sides", "distance2": 5}),
    );
    let pair = sketch(&d, "F1");
    let (right, left) = sides(&pair);

    // From the second side, its distance changed as well.
    let made = edit(
        &mut d,
        json!({"offset": id(&left), "direction": "one_side", "distance": 6}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let kept = single(&s);
    assert_eq!(kept["id"], left["id"], "{s}");
    assert_eq!(kept["left"], true, "{s}");
    check_side(&s, &kept, 6.0);
    assert_eq!(strings(&made["made"]), strings(&kept["results"]), "{made}");
    // The other side's curves and their points are gone with it.
    for c in strings(&right["results"]) {
        assert!(
            !s["entities"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["id"] == c),
            "{c} stays: {s}"
        );
    }
    assert_eq!(
        count(&s["entities"]) + 3,
        count(&pair["entities"]),
        "a line and its two points gone: {s}"
    );
    // Held as the same offset made to one side by Offset is.
    let mut direct = line();
    offset(&mut direct, json!({"curves": ["c3"], "distance": -6}));
    assert_eq!(s["dof"], sketch(&direct, "F1")["dof"], "{s}");

    // Saved and opened again: an offset to one side, edited as one.
    let mut again = reopened(&d);
    let s = sketch(&again, "F1");
    let k = id(&single(&s));
    edit(
        &mut again,
        json!({"offset": k, "distance": 4, "flip": true}),
    );
    let s = sketch(&again, "F1");
    let kept = single(&s);
    assert_ne!(kept["left"], true, "{s}");
    check_side(&s, &kept, 4.0);

    // One Undo: the pair as it was.
    undo(&mut d);
    let s = sketch(&d, "F1");
    let (r, l) = sides(&s);
    assert_eq!((&r, &l), (&right, &left), "{s}");
    assert_eq!(s["entities"], pair["entities"], "{s}");
}

#[test]
fn a_symmetric_pair_made_one_side_from_either_side() {
    let mut d = corner();
    offset(
        &mut d,
        json!({"curves": ["c4", "c5"], "distance": 3, "direction": "symmetric"}),
    );
    let pair = sketch(&d, "F1");
    let (right, left) = sides(&pair);

    // From the first side, flipped: it goes to the left, the other side
    // goes.
    edit(
        &mut d,
        json!({"offset": id(&right), "direction": "one_side", "flip": true}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let kept = single(&s);
    assert_eq!(kept["id"], right["id"], "{s}");
    assert_eq!(kept["left"], true, "{s}");
    check_side(&s, &kept, 3.0);
    undo(&mut d);
    assert_eq!(sketch(&d, "F1")["offsets"], pair["offsets"]);

    // From the second side, whose distance is the pair's one parameter: it
    // keeps it.
    edit(
        &mut d,
        json!({"offset": id(&left), "direction": "one_side", "distance": 5}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let kept = single(&s);
    assert_eq!(kept["id"], left["id"], "{s}");
    check_side(&s, &kept, 5.0);
    let again = reopened(&d);
    let s = sketch(&again, "F1");
    let kept = single(&s);
    assert_eq!(kept["id"], left["id"], "{s}");
    check_side(&s, &kept, 5.0);

    undo(&mut d);
    let s = sketch(&d, "F1");
    assert_eq!(s["offsets"], pair["offsets"], "{s}");
    assert_eq!(s["entities"], pair["entities"], "{s}");
}

#[test]
fn a_second_side_that_cannot_be_made_changes_nothing() {
    // A circle of radius 4 offset 5 mm out: 5 mm in is past its centre.
    let mut d = sketch_of(json!([
        {"id": "p1", "type": "point", "at": [0.0, 0.0]},
        {"id": "c2", "type": "circle", "center": "p1", "radius": 4}]));
    offset(&mut d, json!({"curves": ["c2"], "distance": 5}));
    let before = sketch(&d, "F1");
    let k = id(&single(&before));
    for fields in [
        json!({"offset": k, "direction": "two_sides", "distance2": 5}),
        json!({"offset": k, "direction": "symmetric"}),
        json!({"offset": k, "direction": "symmetric", "distance": 6}),
    ] {
        let mut cmd = json!({"cmd": "sketch.edit_offset", "sketch": "F1"});
        for (key, value) in fields.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        let refused = rejected(&mut d, cmd);
        assert!(
            refused.contains("the second side cannot be offset"),
            "{fields}: {refused}"
        );
        assert_eq!(sketch(&d, "F1"), before, "{fields}");
    }
    let zero = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k,
               "direction": "two_sides", "distance2": 0}),
    );
    assert!(zero.contains("the second side cannot be offset"), "{zero}");
    assert_eq!(sketch(&d, "F1"), before);
    // Within the radius it works.
    edit(
        &mut d,
        json!({"offset": k, "direction": "two_sides", "distance2": 3}),
    );
    let s = sketch(&d, "F1");
    let (outside, inside) = sides(&s);
    let radius = |o: &Value| {
        entity(&s, &strings(&o["results"])[0])["geometry"]["radius"]
            .as_f64()
            .unwrap()
    };
    assert!(close(radius(&outside), 9.0), "{s}");
    assert!(close(radius(&inside), 1.0), "{s}");
}

#[test]
fn the_direction_s_fields_belong_together() {
    let mut d = line();
    offset(&mut d, json!({"curves": ["c3"], "distance": 3}));
    let before = sketch(&d, "F1");
    let k = id(&single(&before));
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k,
               "direction": "two_sides"}),
    );
    assert!(refused.contains("distance2"), "{refused}");
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k,
               "direction": "symmetric", "distance2": 4}),
    );
    assert!(refused.contains("one distance"), "{refused}");
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k,
               "direction": "one_side", "distance2": 4}),
    );
    assert!(refused.contains("two_sides only"), "{refused}");
    assert_eq!(sketch(&d, "F1"), before);
    // One Side of an offset to one side: edited as without a direction.
    edit(
        &mut d,
        json!({"offset": k, "direction": "one_side", "distance": 4}),
    );
    let s = sketch(&d, "F1");
    check_side(&s, &single(&s), 4.0);

    // A pair made One Side takes no second distance.
    edit(&mut d, json!({"offset": k, "direction": "symmetric"}));
    let pair = sketch(&d, "F1");
    sides(&pair);
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k,
               "direction": "one_side", "distance2": 4}),
    );
    assert!(refused.contains("two_sides only"), "{refused}");
    assert_eq!(sketch(&d, "F1"), pair);
}
