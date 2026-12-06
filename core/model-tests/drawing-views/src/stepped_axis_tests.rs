// SPDX-License-Identifier: MIT
//! A view's automatic centreline of round faces on one axis (mitcad#3526,
//! ISO 128) on the mock kernel: a stepped shaft's faces and its bore, one
//! span coincident with another and one overlapping it in part, seen from
//! the side with hidden lines at 1:2 (the reported sheet's scale), draw
//! one long-dash dotted centreline run on past the part, its pattern
//! fitted to it so that its gaps show: two long dashes and a dot between,
//! no strokes over one another's gaps; the snap still finds it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The long-dash dotted lines of the automatic marks on D1's first sheet
/// drawn upright at sheet x `x`.
fn upright_chain_lines(doc: &Document<MockKernel>, x: f64) -> Vec<([f64; 2], [f64; 2])> {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "center-mark")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == "chain")
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            (near(a[0], x) && near(b[0], x)).then_some((a, b))
        })
        .collect()
}

/// A 40 x 30 x 20 block (F2.b0) whose three sides are round faces about
/// the one axis x 20, y 15 along z, each bounded by half circles of its
/// radius towards +y: a shaft's step of radius 5 from z 0 to 4, a bore
/// of radius 4 over the same span and a bore of radius 3 from z 2 to 20.
/// A drawing on A3 with a front view at 1:2, hidden lines shown.
fn stepped() -> Document<MockKernel> {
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
    let half = |z: f64, radius: f64| CurveGeometry::Circle {
        center: [20.0, 15.0, z],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [20.0 + radius, 15.0, z],
        end: [20.0 - radius, 15.0, z],
    };
    for (side, radius, low, high) in [
        ("F2:side(c1[c4,c2])", 5.0, 0.0, 4.0),
        ("F2:side(c2[c1,c3])", 4.0, 0.0, 4.0),
        ("F2:side(c3[c2,c4])", 3.0, 2.0, 20.0),
    ] {
        let find = |with: &str| {
            names
                .iter()
                .find(|n| n.contains(side) && n.contains(with))
                .cloned()
                .unwrap_or_else(|| panic!("no edge of {side} and {with}: {names:?}"))
        };
        let (top, bottom) = (find(":end("), find(":start("));
        {
            let mut curves = doc.kernel().edge_curves.borrow_mut();
            curves.insert(bottom, half(low, radius));
            curves.insert(top, half(high, radius));
        }
        doc.kernel().surfaces.borrow_mut().insert(
            side.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [20.0, 15.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius,
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    doc
}

#[test]
fn a_stepped_shaft_and_its_bore_draw_one_centerline_with_gaps() {
    let doc = stepped();
    // The axis's sheet x and its ends' sheet y, from the view's place
    // (where it draws the origin; the front view draws z upwards), at 1:2.
    let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let place = point(
        &sheet["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == 1)
            .unwrap()["place"],
    );
    let scale = 0.5;
    let x = place[0] + 20.0 * scale;
    let (low, high) = (place[1], place[1] + 20.0 * scale);
    // Its pieces from the bottom up, as (lowest, highest) sheet y.
    let mut pieces: Vec<[f64; 2]> = upright_chain_lines(&doc, x)
        .into_iter()
        .map(|(a, b)| [a[1].min(b[1]), a[1].max(b[1])])
        .collect();
    pieces.sort_by(|p, q| p[0].total_cmp(&q[0]));
    // One centreline over the whole axis (z 0 to 20, 10 mm on the sheet)
    // and 2.5 past each end: 15 mm, which the pen's own pattern (a 12 mm
    // long dash first) would draw from its middle out as two strokes with
    // no gap. Fitted to it: a long dash of 5.75, a gap of 1.5, a dot of
    // 0.5, a gap of 1.5 and a long dash of 5.75 (three faces' spans drawn
    // each on its own would paint over one another's gaps).
    let beyond = 2.5;
    let want = [
        [low - beyond, low + 3.25],
        [low + 4.75, low + 5.25],
        [low + 6.75, high + beyond],
    ];
    assert_eq!(pieces.len(), want.len(), "{pieces:?}");
    for (piece, want) in pieces.iter().zip(want) {
        assert!(
            near(piece[0], want[0]) && near(piece[1], want[1]),
            "{pieces:?}, want {want:?}"
        );
    }
    // The snap finds it where only the narrowest bore runs (z 12, away
    // from every point).
    let snap = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": [x + 0.5, low + 12.0 * scale], "want": "snap"}),
    );
    assert_eq!(snap["center_line"], true, "{snap}");
    let at = point(&snap["at"]);
    assert!(near(at[0], x) && near(at[1], low + 12.0 * scale), "{snap}");
}
