// SPDX-License-Identifier: MIT
//! A text's stored outlines that its file drew it with (`as_drawn`,
//! mitcad#2930) stand for its font where the font is installed too.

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn region(s: &Value, key: &str) -> (f64, [f64; 2]) {
    let r = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("no region {key} in {}", s["regions"]));
    let c = &r["centroid"];
    (
        r["area"].as_f64().unwrap(),
        [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()],
    )
}

/// An `A` that is a triangle 0.5 wide and 0.7 high with advance 0.6 and a
/// `B` that is a 0.4 x 0.7 box 0.1 from its pen (units of the height), in
/// the mock's installed font, as the file drew them or not.
fn stored_ab(as_drawn: bool) -> Value {
    let mut glyphs = json!({"text": "AB", "font": "Mock Sans", "glyphs": [
        {"advance": 0.6, "contours": [[[[0, 0], [0.5, 0]], [[0.5, 0], [0.25, 0.7]],
                                       [[0.25, 0.7], [0, 0]]]]},
        {"advance": 0.5, "contours": [[[[0.1, 0], [0.5, 0]], [[0.5, 0], [0.5, 0.7]],
                                       [[0.5, 0.7], [0.1, 0.7]], [[0.1, 0.7], [0.1, 0]]]]}
    ]});
    if as_drawn {
        glyphs["as_drawn"] = json!(true);
    }
    glyphs
}

/// In the installed font the stored outlines are the shapes only where the
/// file drew the text with them: the box of the `B` 6 mm on at 10 mm a
/// unit (28 mm², its middle at (14, 8.5)); else the font's own `B`.
#[test]
fn outlines_the_file_drew_a_text_with_stand_for_its_installed_font() {
    for as_drawn in [true, false] {
        let mut d = Document::new(MockKernel::default());
        command(&mut d, json!({"cmd": "sketch.create"}));
        let made = command(
            &mut d,
            json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "AB", "at": [5, 5],
                   "height": 10, "font": "Mock Sans", "glyphs": stored_ab(as_drawn)}),
        );
        let t = made["texts"][0].as_str().unwrap().to_owned();
        let s = sketch(&d);
        // (The query gives `stored_outlines` only where it is true.)
        assert_eq!(
            s["texts"][0].get("stored_outlines").cloned(),
            as_drawn.then_some(json!(true)),
            "{as_drawn}"
        );
        if as_drawn {
            let (area, at) = region(&s, &format!("r{{{t}.g1.c0}}"));
            assert!((area - 28.0).abs() < 1e-9, "{area}");
            assert!(
                (at[0] - 14.0).abs() < 1e-7 && (at[1] - 8.5).abs() < 1e-7,
                "{at:?}"
            );
        }
    }
}
