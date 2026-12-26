// SPDX-License-Identifier: MIT
//! Leaders on edited rims and walls (mitcad#6677, GitHub
//! mitcad/Mitcad#1806) on the mock kernel (`MockKernel::nearest_points`):
//! the reported ring, Ø25 with a Ø10 bore, 35 mm high and then 15. Every
//! leader kind's arrow stays on its circular edge or round face through the
//! edit, its undo and redo and the design saved and opened again, also in a
//! placed occurrence; an arc keeps it between its ends, a clicked body on
//! its faces; a pick that is gone leaves the leader broken.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model_api::DocumentApi;

const WALL: &str = "F2:side(c1)";
const BORE: &str = "F4:side(c1)";
const TOP: &str = "F2:end(r{c1})";
/// The top at the bore, as the mock names its rim there.
const BORE_TOP: &str = "F4:end(r{c1})";

/// The kernel of these tests: round picks measured, the ring's walls with
/// their own radii.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.measures_selections.set(true);
    kernel.measures_edge_lengths.set(true);
    kernel.nearest_points.set(true);
    // The bore's tool reaches past the ring: the ring stays as large.
    kernel.cuts_keep_bounds.set(true);
    kernel
        .hole_radii
        .borrow_mut()
        .extend([(WALL.to_owned(), 12.5), (BORE.to_owned(), 5.0)]);
    kernel
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The design saved and opened again, its bodies made anew.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    command(&mut opened, json!({"cmd": "recompute"}));
    opened
}

fn annotation(doc: &Document<MockKernel>, name: &str) -> Value {
    let answer: Value =
        serde_json::from_str(&doc.query(r#"{"query": "annotations"}"#).unwrap()).unwrap();
    answer
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {name}"))
}

/// Its arrow's tip.
fn tip(doc: &Document<MockKernel>, name: &str) -> [f64; 3] {
    let annotation = annotation(doc, name);
    assert!(annotation.get("error").is_none(), "{annotation}");
    let tip = &annotation["drawing"]["arrows"][0]["tip"];
    std::array::from_fn(|i| {
        tip[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no tip: {annotation}"))
    })
}

fn at(doc: &Document<MockKernel>, name: &str, expected: [f64; 3]) {
    let tip = tip(doc, name);
    assert!(
        tip.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6),
        "{name} points at {tip:?} instead of {expected:?}"
    );
}

/// The reported ring: Ø25 about Z (F2), a Ø10 bore through it (F4), as high
/// as the parameter `height` (35 mm).
fn ring() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "35 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 25},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
              "extent": {"type": "through_all"}, "operation": "cut"}},
        ]),
    );
    doc
}

/// The edge of F2.b0 between two faces, by its name.
fn edge(doc: &Document<MockKernel>, one: &str, other: &str) -> Value {
    let shape = doc.body_shape("F2.b0".parse().unwrap()).expect("the ring");
    let name = shape
        .edges
        .iter()
        .map(|(a, b)| EdgeName::new(a.clone(), b.clone()))
        .find(|name| {
            let faces = name.faces().each_ref().map(ToString::to_string);
            faces.iter().any(|f| f == one) && faces.iter().any(|f| f == other)
        })
        .unwrap_or_else(|| panic!("no edge between {one} and {other}"));
    json!({"body": "F2.b0", "edge": name.to_string()})
}

fn face(face: &str) -> Value {
    json!({"body": "F2.b0", "face": face})
}

fn height(doc: &mut Document<MockKernel>, value: f64) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": "height", "value": value}),
    );
}

/// Every leader kind on `pick`, clicked at `at`; their names.
fn leaders(doc: &mut Document<MockKernel>, pick: &Value, at: [f64; 3]) -> Vec<String> {
    [
        json!({"kind": "note", "text": "Deburr"}),
        json!({"kind": "datum"}),
        json!({"kind": "frame", "frame": {"characteristic": "circularity", "value": 0.05}}),
        json!({"kind": "hole_callout"}),
        json!({"kind": "material"}),
        json!({"kind": "process_note"}),
    ]
    .into_iter()
    .map(|mut new| {
        new["cmd"] = json!("add_annotation");
        new["a"] = pick.clone();
        new["at"] = json!(at);
        new["text_offset"] = json!([20, 15]);
        command(doc, new)["name"].as_str().unwrap().to_owned()
    })
    .collect()
}

/// Every one points at `expected`.
fn all_at(doc: &Document<MockKernel>, names: &[String], expected: [f64; 3]) {
    for name in names {
        at(doc, name, expected);
    }
}

#[test]
fn leaders_stay_on_a_rim_that_moves_along_its_axis() {
    let mut doc = ring();
    // On the outer top rim in the direction (3, 4) from its middle, and on
    // the bore's, in the direction (-3, 4).
    let outer_rim = edge(&doc, WALL, TOP);
    let bore_rim = edge(&doc, BORE, BORE_TOP);
    let outer = leaders(&mut doc, &outer_rim, [7.5, 10.0, 35.0]);
    let bore = leaders(&mut doc, &bore_rim, [-3.0, 4.0, 35.0]);
    all_at(&doc, &outer, [7.5, 10.0, 35.0]);
    all_at(&doc, &bore, [-3.0, 4.0, 35.0]);
    height(&mut doc, 15.0);
    all_at(&doc, &outer, [7.5, 10.0, 15.0]);
    all_at(&doc, &bore, [-3.0, 4.0, 15.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    all_at(&doc, &outer, [7.5, 10.0, 35.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    all_at(&doc, &outer, [7.5, 10.0, 15.0]);
    let doc = reopened(&doc);
    all_at(&doc, &outer, [7.5, 10.0, 15.0]);
    all_at(&doc, &bore, [-3.0, 4.0, 15.0]);
    // What was picked is kept as it was.
    assert_eq!(annotation(&doc, "Note1")["at"], json!([7.5, 10.0, 35.0]));
}

#[test]
fn leaders_stay_on_a_round_face_that_ends_below_where_it_was_picked() {
    let mut doc = ring();
    let high = leaders(&mut doc, &face(WALL), [7.5, 10.0, 30.0]);
    let low = command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": face(WALL), "at": [-7.5, 10, 8], "text": "Turned"}),
    )["name"]
        .as_str()
        .unwrap()
        .to_owned();
    // A hole callout points at the end its hole is seen from, the others
    // where they were clicked.
    let (callouts, others): (Vec<String>, Vec<String>) = high
        .into_iter()
        .partition(|name| name.starts_with("HoleCallout"));
    assert_eq!((callouts.len(), others.len()), (1, 5));
    all_at(&doc, &others, [7.5, 10.0, 30.0]);
    all_at(&doc, &callouts, [7.5, 10.0, 35.0]);
    at(&doc, &low, [-7.5, 10.0, 8.0]);
    // 15 high, the wall ends below the click: on its rim, straight below;
    // a click below the new height stays.
    height(&mut doc, 15.0);
    all_at(&doc, &others, [7.5, 10.0, 15.0]);
    all_at(&doc, &callouts, [7.5, 10.0, 15.0]);
    at(&doc, &low, [-7.5, 10.0, 8.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    all_at(&doc, &others, [7.5, 10.0, 30.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    let doc = reopened(&doc);
    all_at(&doc, &others, [7.5, 10.0, 15.0]);
    all_at(&doc, &callouts, [7.5, 10.0, 15.0]);
}

#[test]
fn a_leader_follows_its_rim_in_a_placed_occurrence() {
    // The ring's cylinder in a component turned a quarter about X and
    // moved: its (x, y, z) is (100 + x, 20 - z, 30 + y) in the design.
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "35 mm"},
            {"cmd": "create_component", "name": "Ring", "transform": {"translation": [100, 20, 30],
              "rotation": {"axis": [1, 0, 0], "angle": std::f64::consts::FRAC_PI_2}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 25},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    let mut rim = edge(&doc, WALL, TOP);
    let mut wall = face(WALL);
    rim["occurrence"] = json!("O1");
    wall["occurrence"] = json!("O1");
    for (name, pick, click) in [
        ("Rim", rim, [7.5, 10.0, 35.0]),
        ("Wall", wall, [7.5, 10.0, 30.0]),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_annotation", "name": name, "a": pick, "at": click, "text": name}),
        );
    }
    at(&doc, "Rim", [107.5, -15.0, 40.0]);
    at(&doc, "Wall", [107.5, -10.0, 40.0]);
    height(&mut doc, 15.0);
    at(&doc, "Rim", [107.5, 5.0, 40.0]);
    at(&doc, "Wall", [107.5, 5.0, 40.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    at(&doc, "Rim", [107.5, -15.0, 40.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    let doc = reopened(&doc);
    at(&doc, "Rim", [107.5, 5.0, 40.0]);
    at(&doc, "Wall", [107.5, 5.0, 40.0]);
}

#[test]
fn a_leader_stays_between_an_arcs_ends_and_on_a_clicked_body() {
    let mut doc = ring();
    let rim = edge(&doc, WALL, TOP);
    // The rim as a quarter from X to Y.
    doc.kernel().edge_curves.borrow_mut().insert(
        rim["edge"].as_str().unwrap().to_owned(),
        CurveGeometry::Circle {
            center: [0.0, 0.0, 35.0],
            normal: [0.0, 0.0, 1.0],
            radius: 12.5,
            start: [12.5, 0.0, 35.0],
            end: [0.0, 12.5, 35.0],
        },
    );
    for (name, click) in [
        ("On", [7.5, 10.0, 35.0]),
        ("Before", [12.0, -3.5, 35.0]),
        ("After", [-3.5, 12.0, 35.0]),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_annotation", "name": name, "a": rim, "at": click, "text": name}),
        );
    }
    at(&doc, "On", [7.5, 10.0, 35.0]);
    at(&doc, "Before", [12.5, 0.0, 35.0]);
    at(&doc, "After", [0.0, 12.5, 35.0]);
    // A body clicked on its top.
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "name": "Steel", "kind": "material",
               "a": {"body": "F2.b0"}, "at": [2, 8, 35]}),
    );
    height(&mut doc, 15.0);
    at(&doc, "Steel", [2.0, 8.0, 15.0]);
}

#[test]
fn a_leader_whose_rim_is_gone_is_broken() {
    let mut doc = ring();
    let bore_rim = edge(&doc, BORE, BORE_TOP);
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "kind": "hole_callout", "a": bore_rim, "at": [5, 0, 35]}),
    );
    assert_eq!(
        annotation(&doc, "HoleCallout1")["label"]["lines"],
        json!(["Ø10"])
    );
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F4"}));
    let broken = annotation(&doc, "HoleCallout1");
    assert!(
        broken["error"]
            .as_str()
            .unwrap()
            .starts_with("a pick is not there"),
        "{broken}"
    );
    assert!(broken.get("drawing").is_none(), "{broken}");
}
