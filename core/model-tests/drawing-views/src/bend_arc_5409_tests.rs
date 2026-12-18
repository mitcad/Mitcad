// SPDX-License-Identifier: MIT
//! A bend's inner arc on a drawing when a cut wrapped over the bend meets
//! it at both ends (mitcad#5409, GitHub mitcad/Mitcad#1726) on the mock
//! kernel: the kernel gives the bend's edges there as curves that are no
//! circles, yet a view along the bend sees them on the bend's circle, so a
//! Dimension on one is the bend's radius, R9, not the chord between its
//! ends (12.728); the bend's round face, seen end on with no circle
//! bounding it, is its radius too. A curve on no circle keeps its chord.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The bend's inner round face.
const BEND: &str = "F2:side(c1[c4,c2])";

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

/// Where a point of the front view (the model's x and z, at 1:1) is on the
/// sheet.
fn on_front(doc: &Document<MockKernel>, x: f64, z: f64) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the front view");
    let place = point(&view["place"]);
    [place[0] + x, place[1] + z]
}

/// What a click at a sheet point of the front view picks (the Dimension
/// tool's Auto).
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at}),
    )
}

/// An annotation of a type with these picks on the front view; its entry,
/// not broken.
fn added(doc: &mut Document<MockKernel>, kind: &str, picks: Value, at: [f64; 2]) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": kind,
               "picks": picks, "at": at}),
    );
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .map(|entry| {
            assert_eq!(entry["broken"], false, "{entry}");
            entry
        })
        .expect("the annotation")
}

/// A radius of 9.
fn assert_radius_9(entry: &Value) {
    assert_eq!(entry["type"], "radius", "{entry}");
    assert!(
        (entry["value"].as_f64().unwrap() - 9.0).abs() < 1e-9,
        "{entry}"
    );
    assert_eq!(entry["label"], "R9", "{entry}");
}

/// A 40 x 30 x 20 block (F2.b0) standing for a bent sheet whose bend runs
/// along y: its side `BEND` is the bend's inner face, a quarter round of
/// radius 9 about the axis through (20, 0, 10) along y (`round`; else a
/// free-form face), from x 11, z 10 round to x 20, z 1. A cut wrapped over
/// the bend at both ends meets it in curves that are no circles, rising 2
/// mm along the axis as they turn; its other two edges run along the axis.
/// A drawing on A3 with a front view at 1:1 (the model's x and z, looking
/// along the bend, hidden lines shown). The two curved edges' names.
fn bend(round: bool) -> (Document<MockKernel>, [String; 2]) {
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
    let find = |with: &str| {
        names
            .iter()
            .find(|n| n.contains(BEND) && n.contains(with))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {BEND} and {with}: {names:?}"))
    };
    let curve = |start: [f64; 3], end: [f64; 3]| CurveGeometry::Other {
        kind: "bspline".to_owned(),
        start,
        end,
    };
    let (near, far) = (find(":start("), find(":end("));
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(near.clone(), curve([11.0, 0.0, 10.0], [20.0, 2.0, 1.0]));
        curves.insert(far.clone(), curve([11.0, 30.0, 10.0], [20.0, 28.0, 1.0]));
        curves.insert(
            find("side(c4["),
            CurveGeometry::Line {
                start: [11.0, 0.0, 10.0],
                end: [11.0, 30.0, 10.0],
            },
        );
        curves.insert(
            find("side(c2["),
            CurveGeometry::Line {
                start: [20.0, 2.0, 1.0],
                end: [20.0, 28.0, 1.0],
            },
        );
    }
    doc.kernel().surfaces.borrow_mut().insert(
        BEND.to_owned(),
        if round {
            SurfaceGeometry::Cylinder {
                origin: [20.0, 0.0, 10.0],
                axis: [0.0, 1.0, 0.0],
                radius: 9.0,
            }
        } else {
            SurfaceGeometry::Other {
                kind: "bspline".to_owned(),
            }
        },
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    (doc, [near, far])
}

#[test]
fn an_inner_bend_edge_cut_at_both_ends_is_dimensioned_by_its_radius() {
    let (mut doc, edges) = bend(true);
    let placed = on_front(&doc, 5.0, -10.0);
    for edge in &edges {
        let pick = json!([{"body": "F2.b0", "edge": edge}]);
        // The Dimension tool's Auto on the edge picked whole, and Radius.
        assert_radius_9(&added(&mut doc, "dimension", pick.clone(), placed));
        assert_radius_9(&added(&mut doc, "radius", pick, placed));
    }
    // A click on the arc's middle sees a circle there: the edge's or the
    // bend's own, both its radius.
    let s = std::f64::consts::FRAC_1_SQRT_2 * 9.0;
    let middle = on_front(&doc, 20.0 - s, 10.0 - s);
    let picked = pick_at(&doc, middle);
    assert_eq!(picked["seen"], "circle", "{picked}");
    // A quarter arc of radius 9 round the bend's inside, from x 11, z 10
    // to x 20, z 1.
    let arc = &picked["items"][0]["arc"];
    assert!(
        (arc["radius"].as_f64().unwrap() - 9.0).abs() < 1e-9,
        "{picked}"
    );
    let (start, end) = (arc["start"].as_f64().unwrap(), arc["end"].as_f64().unwrap());
    assert!(
        (end - start - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{picked}"
    );
    assert!(
        (start.rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs() < 1e-9,
        "{picked}"
    );
    let auto = added(&mut doc, "dimension", json!([middle]), placed);
    assert_radius_9(&auto);
    // The bend's round face, which no circle bounds, seen end on.
    let face = json!([{"body": "F2.b0", "face": BEND}]);
    assert_radius_9(&added(&mut doc, "radius", face, placed));
}

#[test]
fn a_free_form_edge_on_no_circle_keeps_its_chord() {
    // The same edges on a free-form face: nothing gives them a circle, and
    // their two points fit none, so a click on their chord picks one of
    // them as the line between its ends, as before.
    let (doc, edges) = bend(false);
    let picked = pick_at(&doc, on_front(&doc, 15.5, 5.5));
    assert_eq!(picked["seen"], "line", "{picked}");
    let edge = picked["pick"]["edge"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(edges.contains(&edge), "{picked}");
    // Its ends where the view draws them: the chord's.
    let line = &picked["items"][0]["line"];
    let ends = [point(&line[0]), point(&line[1])];
    let (a, b) = (on_front(&doc, 11.0, 10.0), on_front(&doc, 20.0, 1.0));
    let at = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    assert!(
        (at(ends[0], a) && at(ends[1], b)) || (at(ends[0], b) && at(ends[1], a)),
        "{picked}"
    );
}
