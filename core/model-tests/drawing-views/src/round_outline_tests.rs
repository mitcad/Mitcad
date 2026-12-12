// SPDX-License-Identifier: MIT
//! The Dimension tool's Auto on the two outlines of a round face seen from
//! the side (mitcad#4356, GitHub mitcad/Mitcad#1427) on the mock kernel: a
//! round face of diameter 9 split along both its outlines as a view sees
//! it, whose two straight edges there a click takes as edges (a drawn
//! straight edge wins over the face, mitcad#1691). Auto on both is the
//! face's diameter, written Ø9; the Linear type keeps the distance, 9
//! without Ø; a line of another face there, and edges where a flat face
//! meets the round one (a slot's sides), stay a linear distance.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The round face.
const ROUND: &str = "F2:side(c1[c4,c2])";
/// The faces either side of it, along its outlines seen from above: the
/// same cylinder when it is split, else flat.
const BESIDE: [&str; 2] = ["F2:side(c4[c3,c1])", "F2:side(c2[c1,c3])"];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// Where a point of a view at 1:1 drawn from its place is on the sheet.
fn on_view(doc: &Document<MockKernel>, id: u64, x: f64, y: f64) -> [f64; 2] {
    let place = point(&view(doc, id)["place"]);
    [place[0] + x, place[1] + y]
}

/// An annotation of a type (`dimension`: the picks choose it) with these
/// picks on the top view (view 2), placed beside the round face, with
/// `extra` fields of the command; its entry, not broken.
fn added(doc: &mut Document<MockKernel>, kind: &str, picks: Value, extra: Value) -> Value {
    let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2,
                           "type": kind, "picks": picks, "at": on_view(&*doc, 2, 30.0, 15.0)});
    if let Some(extra) = extra.as_object() {
        for (key, value) in extra {
            asked[key.as_str()] = value.clone();
        }
    }
    let added = command(doc, asked);
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A 40 x 30 x 20 block (F2.b0) whose side `ROUND` stands for a round face
/// of diameter 9 about the axis at y 15, z 10 along x, from its circle at
/// x 0 to its circle at x 16. Its edges with the faces beside it are lines
/// along it at z 10, y 10.5 and y 19.5: on its two outlines as the top
/// view sees it. The faces beside it are the same cylinder (`split`: the
/// round face split along its outlines, as an imported part's often is),
/// else flat (where a slot's flat sides meet its round end). One edge of
/// the opposite side, `other`, a line at y 19.5, z 20 from x 0 to 16: on
/// the second outline's line as the top view sees it, of no round face. A
/// drawing on A3 with a front view at 1:1 (view 1) and a top view above it
/// (view 2: the model's x and y). The two edges along the outlines, the
/// low one first, and the other edge.
fn round_face(split: bool) -> (Document<MockKernel>, [String; 2], String) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let find = |with: &[&str], without: Option<&str>| {
        names
            .iter()
            .find(|n| with.iter().all(|w| n.contains(w)) && without.is_none_or(|w| !n.contains(w)))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {with:?}: {names:?}"))
    };
    let low = find(&[ROUND, "side(c4["], None);
    let high = find(&[ROUND, "side(c2["], None);
    let other = find(&["side(c3[", ":end("], Some(ROUND));
    let line = |start: [f64; 3], end: [f64; 3]| CurveGeometry::Line { start, end };
    let circle = |x: f64| {
        let rim = [x, 15.0, 14.5];
        CurveGeometry::Circle {
            center: [x, 15.0, 10.0],
            normal: [1.0, 0.0, 0.0],
            radius: 4.5,
            start: rim,
            end: rim,
        }
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(find(&[ROUND, ":start("], None), circle(0.0));
        curves.insert(find(&[ROUND, ":end("], None), circle(16.0));
        curves.insert(low.clone(), line([0.0, 10.5, 10.0], [16.0, 10.5, 10.0]));
        curves.insert(high.clone(), line([0.0, 19.5, 10.0], [16.0, 19.5, 10.0]));
        curves.insert(other.clone(), line([0.0, 19.5, 20.0], [16.0, 19.5, 20.0]));
    }
    let cylinder = SurfaceGeometry::Cylinder {
        origin: [0.0, 15.0, 10.0],
        axis: [1.0, 0.0, 0.0],
        radius: 4.5,
    };
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        surfaces.insert(ROUND.to_owned(), cylinder.clone());
        if split {
            for face in BESIDE {
                surfaces.insert(face.to_owned(), cylinder.clone());
            }
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, [low, high], other)
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

/// A diameter of 9 written Ø9 on the round face, picked whole.
fn assert_diameter(entry: &Value) {
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 9.0), "{entry}");
    assert_eq!(entry["label"], "Ø9", "{entry}");
    let picks = entry["picks"].as_array().unwrap();
    assert_eq!(picks.len(), 1, "{entry}");
    assert_eq!(picks[0]["face"], ROUND, "{entry}");
    assert!(picks[0].get("edge").is_none(), "{entry}");
}

/// A linear distance of 9 across, written 9 without Ø.
fn assert_distance(entry: &Value) {
    assert_eq!(entry["type"], "linear", "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 9.0), "{entry}");
    assert_eq!(entry["label"], "9", "{entry}");
    assert_eq!(entry["picks"].as_array().unwrap().len(), 2, "{entry}");
}

#[test]
fn auto_on_both_outlines_of_a_round_face_seen_from_the_side_is_its_diameter() {
    let (mut doc, [low, high], _) = round_face(true);
    let face = json!({"body": "F2.b0", "face": ROUND});
    // Auto on its two edges along its outlines, either order, and on one
    // of them with the face itself: the face's diameter, Ø9.
    for picks in [
        json!([edge(&low), edge(&high)]),
        json!([edge(&high), edge(&low)]),
        json!([edge(&low), face.clone()]),
        json!([face, edge(&high)]),
    ] {
        let entry = added(&mut doc, "dimension", picks, json!({}));
        assert_diameter(&entry);
    }
    // The Linear type keeps the distance between them, without Ø.
    let entry = added(
        &mut doc,
        "linear",
        json!([edge(&low), edge(&high)]),
        json!({"along": "vertical"}),
    );
    assert_distance(&entry);
    assert_eq!(entry["along"], "vertical", "{entry}");
}

#[test]
fn lines_along_a_round_face_of_other_faces_stay_a_linear_distance() {
    // A line of another face on the second outline's line: no diameter.
    let (mut doc, [low, _], other) = round_face(true);
    let entry = added(
        &mut doc,
        "dimension",
        json!([edge(&low), edge(&other)]),
        json!({}),
    );
    assert_distance(&entry);
    // The round face's edges with flat faces beside it (a slot's sides
    // where they meet its round end): the flat faces' lines, a distance.
    let (mut doc, [low, high], _) = round_face(false);
    let entry = added(
        &mut doc,
        "dimension",
        json!([edge(&low), edge(&high)]),
        json!({}),
    );
    assert_distance(&entry);
}
