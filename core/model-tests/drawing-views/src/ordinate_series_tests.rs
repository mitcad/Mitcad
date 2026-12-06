// SPDX-License-Identifier: MIT
//! Ordinate series (mitcad#3566) on the mock kernel: several signed
//! ordinates from one origin, then a vertical series from another origin
//! in the same view; `drawing_snap`'s answer to each placing click gives
//! the axis the ordinate measures along (its Direction, whatever way the
//! click lies), and the value it writes, which the placed ordinate, the
//! drawing read again and an undo agree with.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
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

fn annotations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    annotations(doc)
        .into_iter()
        .find(|a| a["id"] == *id)
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A 40 x 30 plate 10 thick and a drawing of it: its top view at 1:1 about
/// the sheet's (100, 120). Four of its edges lie on its top as the mock
/// kernel is told: (0, 0) to (40, 0), on to (40, 30), on to (0, 30), and
/// one from (10, 5) to (25, 20); their names.
fn plate() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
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
    assert!(names.len() >= 4, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, (start, end)) in names.iter().zip([
            ([0.0, 0.0], [40.0, 0.0]),
            ([40.0, 0.0], [40.0, 30.0]),
            ([40.0, 30.0], [0.0, 30.0]),
            ([10.0, 5.0], [25.0, 20.0]),
        ]) {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [start[0], start[1], 10.0],
                    end: [end[0], end[1], 10.0],
                },
            );
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, names)
}

/// A point of the plate: the start or the end of one of its edges, and
/// where it lies in the design (x, y).
struct Corner {
    pick: Value,
    at: [f64; 2],
}

fn corners(names: &[String]) -> [Corner; 6] {
    let end = |i: usize, which: &str, at: [f64; 2]| Corner {
        pick: json!({"body": "F2.b0", "edge": names[i], "point": which}),
        at,
    };
    [
        end(0, "start", [0.0, 0.0]),
        end(0, "end", [40.0, 0.0]),
        end(1, "end", [40.0, 30.0]),
        end(2, "end", [0.0, 30.0]),
        end(3, "start", [10.0, 5.0]),
        end(3, "end", [25.0, 20.0]),
    ]
}

/// The ordinate from `origin` to `to` along `along`, placed at `at` (a
/// sheet point): what `drawing_snap` previews there and the placed
/// annotation.
fn place(
    doc: &mut Document<MockKernel>,
    origin: &Corner,
    to: &Corner,
    along: &str,
    at: [f64; 2],
) -> (Value, Value) {
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                     "type": "ordinate", "along": along, "picks": [origin.pick, to.pick],
                     "at": at});
    let preview = query(
        doc,
        json!({"query": "drawing_snap", "free": true, "command": add}),
    );
    let added = command(doc, add);
    (preview, annotation(doc, &added["annotation"]))
}

/// The preview says the ordinate it makes: its type and axis, the origin
/// and the point on the sheet (1:1, so as far apart as in the design), and
/// the value the placed one writes.
fn previewed(preview: &Value, placed: &Value, origin: &Corner, to: &Corner, along: &str) {
    assert_eq!(preview["type"], "ordinate", "{preview}");
    assert_eq!(preview["along"], along, "{preview}");
    let d = point(&preview["direction"]);
    let axis = if along == "vertical" {
        [0.0, 1.0]
    } else {
        [1.0, 0.0]
    };
    assert!(near(d[0], axis[0]) && near(d[1], axis[1]), "{preview}");
    let ends = &preview["ends"];
    let (a, b) = (point(&ends[0]), point(&ends[1]));
    assert!(
        near(b[0] - a[0], to.at[0] - origin.at[0]) && near(b[1] - a[1], to.at[1] - origin.at[1]),
        "{preview}"
    );
    assert_eq!(placed["along"], along, "{placed}");
    assert_eq!(preview["label"], placed["label"], "{preview} {placed}");
    assert!(
        near(
            preview["value"].as_f64().unwrap(),
            placed["value"].as_f64().unwrap()
        ),
        "{preview} {placed}"
    );
}

#[test]
fn one_origin_gives_a_series_and_vertical_a_second_one() {
    let (mut doc, names) = plate();
    let c = corners(&names);
    // Three signed values from one origin, (10, 5), along x, each placed
    // above the view at another height: the axis stays the view's x.
    let horizontal = [
        (1, [120.0, 150.0], 30.0),
        (3, [80.0, 160.0], -10.0),
        (5, [105.0, 145.0], 15.0),
    ];
    let mut ids = Vec::new();
    for (to, at, value) in horizontal {
        let (preview, placed) = place(&mut doc, &c[4], &c[to], "horizontal", at);
        previewed(&preview, &placed, &c[4], &c[to], "horizontal");
        assert!(near(placed["value"].as_f64().unwrap(), value), "{placed}");
        ids.push(placed["id"].clone());
    }
    // A vertical series from another origin, (25, 20), its clicks beside
    // the view and also above it: the axis is the view's y, not the x of
    // the series before.
    let vertical = [
        (0, [140.0, 110.0], -20.0),
        (2, [100.0, 150.0], 10.0),
        (4, [60.0, 110.0], -15.0),
    ];
    for (to, at, value) in vertical {
        let (preview, placed) = place(&mut doc, &c[5], &c[to], "vertical", at);
        previewed(&preview, &placed, &c[5], &c[to], "vertical");
        assert!(near(placed["value"].as_f64().unwrap(), value), "{placed}");
        ids.push(placed["id"].clone());
    }
    // The horizontal ones are as they were placed.
    for (id, (_, _, value)) in ids.iter().zip(horizontal) {
        let kept = annotation(&doc, id);
        assert_eq!(kept["along"], "horizontal", "{kept}");
        assert!(near(kept["value"].as_f64().unwrap(), value), "{kept}");
    }
    // Read again, the drawing keeps them all as they were.
    let before: Vec<(Value, Value, Value)> = annotations(&doc)
        .into_iter()
        .map(|a| (a["id"].clone(), a["along"].clone(), a["label"].clone()))
        .collect();
    assert_eq!(before.len(), 6);
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // An undo takes the last one back alone.
    command(&mut doc, json!({"cmd": "undo"}));
    let left = annotations(&doc);
    assert_eq!(left.len(), 5);
    assert!(left.iter().all(|a| a["id"] != ids[5]));
    assert!(left.iter().any(|a| a["id"] == ids[4]));
}
