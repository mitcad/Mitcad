// SPDX-License-Identifier: MIT
//! A shaded drawing view paints each body in its display colour
//! (mitcad#2660): two bodies of different appearances stay apart, a new
//! appearance shows when the view is drawn again, a body without one is
//! neutral, and a view without shading keeps its lines only.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Two blocks, F2.b0 and F4.b0, and an isometric shaded view of both.
fn shaded_blocks() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "create_appearance", "id": "red", "name": "Red", "base_color": [0.9, 0.1, 0.1]},
            {"cmd": "create_appearance", "id": "blue", "name": "Blue", "base_color": [0.1, 0.2, 0.9]},
            {"cmd": "create_appearance", "id": "green", "name": "Green", "base_color": [0.1, 0.8, 0.1]},
            {"cmd": "add_drawing", "name": "Layout"},
            {"cmd": "add_drawing_view", "drawing": "Layout", "type": "base",
             "direction": "iso", "at": [150, 120], "style": {"shaded": true}},
        ]),
    );
    doc
}

/// The items of the drawing's first sheet.
fn items(doc: &Document<MockKernel>) -> Vec<Value> {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect()
}

/// The colours the shaded faces' gradients run between.
fn shade_colors(doc: &Document<MockKernel>) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for item in items(doc).iter().filter(|i| i.get("shade").is_some()) {
        assert_eq!(item["from"].as_array().map(Vec::len), Some(2), "{item}");
        assert_eq!(item["to"].as_array().map(Vec::len), Some(2), "{item}");
        let colors = item["colors"].as_array().unwrap();
        assert_eq!(colors.len(), 2, "{item}");
        for c in colors {
            let c: Vec<f64> = c
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect();
            assert!(c.iter().all(|v| (0.0..=1.0).contains(v)), "{item}");
            out.push([c[0], c[1], c[2]]);
        }
    }
    out
}

/// Whether a colour leans to its channel `k` well above the others.
fn leans(c: [f64; 3], k: usize) -> bool {
    (0..3).filter(|j| *j != k).all(|j| c[k] > c[j] + 0.3)
}

#[test]
fn shaded_views_paint_each_body_in_its_colour() {
    let mut doc = shaded_blocks();

    // Without appearances: neutral (the isometric view sees the blocks'
    // three sides alike).
    let neutral = shade_colors(&doc);
    assert!(!neutral.is_empty());
    for c in &neutral {
        assert!(
            (c[0] - c[1]).abs() < 0.06 && (c[1] - c[2]).abs() < 0.06,
            "{c:?}"
        );
    }

    // Two colours: both shown, apart.
    command(
        &mut doc,
        json!([
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "red"},
            {"cmd": "set_body_appearance", "uid": "F4.b0", "appearance": "blue"},
        ]),
    );
    let colored = shade_colors(&doc);
    assert!(colored.iter().any(|c| leans(*c, 0)), "{colored:?}");
    assert!(colored.iter().any(|c| leans(*c, 2)), "{colored:?}");
    assert!(
        colored.iter().all(|c| leans(*c, 0) || leans(*c, 2)),
        "{colored:?}"
    );

    // A new appearance shows when the sheet is drawn again.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "green"}),
    );
    let changed = shade_colors(&doc);
    assert!(changed.iter().any(|c| leans(*c, 1)), "{changed:?}");
    assert!(!changed.iter().any(|c| leans(*c, 0)), "{changed:?}");
    assert!(changed.iter().any(|c| leans(*c, 2)), "{changed:?}");

    // The default look again: neutral.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    let back = shade_colors(&doc);
    assert!(!back.iter().any(|c| leans(*c, 1)), "{back:?}");

    // Without shading: the lines, no faces.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"shaded": false}}),
    );
    let plain = items(&doc);
    assert!(!plain.iter().any(|i| i.get("shade").is_some()));
    assert!(
        plain
            .iter()
            .any(|i| i.get("line").is_some() || i.get("polyline").is_some())
    );
}
