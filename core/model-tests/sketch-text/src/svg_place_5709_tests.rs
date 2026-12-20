// SPDX-License-Identifier: MIT
//! Insert SVG's placement by its corners (mitcad#5709, GitHub
//! mitcad/Mitcad#1784), with the mock kernel: the `svg_info` query's box and
//! preview lines at scale 1, and the drawing inserted where a corner drag
//! leaves Scale and Lower left (the opposite corner kept), which is where
//! the same values typed put it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn logo() -> String {
    format!(
        "{}/../../model/data/svg/logo.svg",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// The logo inserted into a new sketch at `scale` with its lower left at
/// `at`: the import's answer and the sketch's text.
fn inserted(scale: f64, at: [f64; 2]) -> (Value, Value) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch.import_svg", "sketch": "F1", "path": logo(), "scale": scale, "at": at,
               "stroke_outline": true}),
    );
    let sketch = query(&d, json!({"query": "sketch", "uid": "F1"}));
    (made, sketch["texts"][0].clone())
}

#[test]
fn svg_info_gives_the_box_and_the_preview_at_scale_one() {
    let d = Document::new(MockKernel::default());
    let info = query(&d, json!({"query": "svg_info", "path": logo()}));
    assert_eq!(info["box"], json!([[0.0, 0.0], [100.0, 60.0]]), "{info}");
    assert_eq!(info["preview_complete"], json!(true));
    // The ring's two outlines, the disc's two, the line, the text's box.
    let preview = info["preview"].as_array().unwrap();
    assert_eq!(preview.len(), 6);
    for line in preview {
        for p in line.as_array().unwrap() {
            let p = point(p);
            assert!(
                (-1e-9..=100.0 + 1e-9).contains(&p[0]) && (-1e-9..=60.0 + 1e-9).contains(&p[1]),
                "{p:?} outside the box"
            );
        }
    }
}

#[test]
fn half_the_scale_inserts_half_the_size_where_the_corner_drag_leaves_it() {
    // A corner dragged from scale 1 at the origin to 0.5: the top right
    // corner keeps the lower left (0, 0); the bottom left one keeps the
    // upper right (100, 60), so the lower left moves to (1 - 0.5) of it.
    for at in [[0.0, 0.0], [50.0, 30.0]] {
        let (made, text) = inserted(0.5, at);
        assert_eq!(made["size"], json!([50.0, 30.0]), "{made}");
        assert_eq!(made["warnings"], json!([]), "{made}");
        assert_eq!(made["bands"], json!(1), "{made}");
        assert_eq!(made["text_count"], json!(1), "{made}");
        assert_eq!(made["filled"].as_array().unwrap().len(), 3, "{made}");
        // The text centred at (50, 10) of the drawing at scale 1: at
        // at + 0.5 (50, 10), 2.5 mm high.
        assert!(
            near(point(&text["at"]), [at[0] + 25.0, at[1] + 5.0]),
            "{text}"
        );
        assert_eq!(text["height"], json!(2.5), "{text}");
    }
}
