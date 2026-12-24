// SPDX-License-Identifier: MIT
//! The font of a V-Carve's typed text as the panel's chooser gives it
//! (mitcad#6177), on the mock kernel, whose installed font is "Mock Sans"
//! and whose font files are read as they are:
//!
//! - A font file chosen by its path: "MIT" carved as a sketch text in the
//!   same file is, the file's family, path, licence note and letters kept
//!   with the operation. Without the file it opens and carves the same, its
//!   height still changes, and new words ask for the file.
//! - A path that came with the design is never read.
//! - Edit as Sketch takes the font file along.
//! - A text saved without a font, or in a family that is not installed,
//!   keeps it, and saving it again leaves its toolpath up to date.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use crate::v_carve_5836_tests::{
    add, command, cuts, design, last_feature, query, refusal, v_carve,
};

/// A test font of `core/model/data/fonts`.
fn font(name: &str) -> String {
    format!(
        "{}/../../model/data/fonts/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// The inputs of a typed text at (10, 20) with `fields` over "MIT" 10 mm
/// high.
fn typed(fields: Value) -> Value {
    let mut text = json!({"words": "MIT", "height": 10});
    for (k, v) in fields.as_object().unwrap() {
        text[k] = v.clone();
    }
    json!([{"kind": "text", "text": text, "at": {"point": [10, 20, 0]}}])
}

fn edit(operation: u32, inputs: &Value) -> Value {
    json!({"cmd": "cam_operation_edit", "operation": operation, "changes": {"inputs": inputs}})
}

/// The setup's last operation as the query gives it.
fn last_operation(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
}

/// The extent of the cuts below the top: least and most x, y and z.
fn extent(doc: &Document<MockKernel>) -> [f64; 6] {
    let mut e = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let cuts = cuts(doc).unwrap_or_else(|e| panic!("{e}"));
    for p in cuts.iter().filter(|p| p[2] < -1e-6) {
        for (i, at) in p.iter().enumerate() {
            e[2 * i] = e[2 * i].min(*at);
            e[2 * i + 1] = e[2 * i + 1].max(*at);
        }
    }
    assert!(e[0].is_finite(), "nothing is carved");
    e
}

fn near(a: [f64; 6], b: [f64; 6]) {
    // The least and most x and y and the deepest z; the shallowest cut is
    // where a tip runs out at the top.
    for (p, q) in a.iter().zip(&b).take(5) {
        assert!((p - q).abs() < 0.02, "{a:?} {b:?}");
    }
}

/// The design with its last operation's typed text changed by `change`, as
/// a file made elsewhere would have it.
fn reopened(
    doc: &Document<MockKernel>,
    change: impl Fn(&mut serde_json::Map<String, Value>),
) -> Document<MockKernel> {
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let text = saved["cam"]["setups"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["inputs"][0]["text"]
        .as_object_mut()
        .unwrap();
    change(text);
    let mut doc = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

#[test]
fn a_typed_text_in_a_font_file_keeps_its_letters_without_the_file() {
    let file = font("LiberationSans-Regular.ttf");
    let mut doc = design();
    // As a sketch text in the file carves.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = last_feature(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": sketch, "text": "MIT", "at": [10, 20],
               "height": 10, "font_file": file}),
    );
    let text = made["texts"][0].as_str().unwrap();
    let whole = json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]);
    add(&mut doc, v_carve(2, whole, json!({})));
    let from_sketch = extent(&doc);
    let op = add(
        &mut doc,
        v_carve(2, typed(json!({"font_file": file})), json!({})),
    );
    let before = extent(&doc);
    near(before, from_sketch);
    // Its family, path and licence note; the letters stay in the design.
    let asked = last_operation(&doc)["inputs"].clone();
    let text = &asked[0]["text"];
    assert_eq!(text["font"], "Liberation Sans", "{text}");
    assert_eq!(text["font_file"]["path"], file.as_str());
    let licence = text["font_file"]["licence"].as_str().unwrap();
    assert!(licence.contains("Open Font License"), "{licence}");
    assert!(text.get("glyphs").is_none(), "{text}");

    // Where the file is not, it opens and carves the same.
    let gone = "/no/such/folder/LiberationSans-Regular.ttf";
    let mut away = reopened(&doc, |text| {
        assert_eq!(text["glyphs"]["glyphs"].as_array().unwrap().len(), 3);
        text["font_file"]["path"] = json!(gone);
    });
    near(extent(&away), before);
    // The panel sends the file's path again with a new height, a script the
    // answer's own record: either keeps the letters.
    command(
        &mut away,
        edit(op, &typed(json!({"font_file": gone, "height": 20}))),
    );
    let twice = extent(&away);
    assert!((twice[4] - 2.0 * before[4]).abs() < 0.05, "{twice:?}");
    let record = last_operation(&away)["inputs"].clone();
    command(&mut away, edit(op, &record));
    near(extent(&away), twice);
    // New words need the file, in words without its path.
    let why = refusal(
        &mut away,
        edit(op, &typed(json!({"font_file": gone, "words": "MITs"}))),
    );
    assert!(
        why.contains("font file of the typed text cannot be read") && !why.contains("folder"),
        "{why}"
    );
    let mut other_words = record;
    other_words[0]["text"]["words"] = json!("MITs");
    let why = refusal(&mut away, edit(op, &other_words));
    assert!(why.contains("choose the font file again"), "{why}");
    near(extent(&away), twice);
    // The file where it is now, then an installed font, which leaves it.
    command(
        &mut away,
        edit(op, &typed(json!({"font_file": file, "words": "MITs"}))),
    );
    assert!(extent(&away)[1] > before[1] + 1.0);
    command(&mut away, edit(op, &typed(json!({"font": "Mock Sans"}))));
    let text = last_operation(&away)["inputs"][0]["text"].clone();
    assert_eq!(text["font"], "Mock Sans");
    assert!(text.get("font_file").is_none(), "{text}");

    // Edit as Sketch: the sketch text is in the font file.
    let made = command(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": op}),
    );
    let sketch = query(&doc, json!({"query": "sketch", "uid": made["sketch"]}));
    assert_eq!(sketch["texts"][0]["font_file"]["path"], file.as_str());
    assert_eq!(sketch["texts"][0]["stored_outlines"], true);
    near(extent(&doc), before);
}

#[test]
fn a_font_file_named_by_the_design_is_not_read_and_a_file_that_is_no_font_is_refused() {
    let mut doc = design();
    let file = font("LiberationSans-Regular.ttf");
    add(
        &mut doc,
        v_carve(2, typed(json!({"font_file": file})), json!({})),
    );
    // The file is there, but the design came without the letters.
    let without = reopened(&doc, |text| {
        text.remove("glyphs");
    });
    let why = cuts(&without).unwrap_err();
    assert!(why.contains("choose the font file again"), "{why}");
    let why = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               v_carve(2, typed(json!({"font_file": font("README.md")})), json!({}))}),
    );
    assert!(
        why.contains("font file of the typed text cannot be read") && !why.contains("README"),
        "{why}"
    );
}

#[test]
fn a_text_saved_without_a_font_or_in_a_missing_family_stays_up_to_date() {
    for (fields, stored) in [
        (json!({}), Value::Null),
        (json!({"font": "No Such Family"}), json!("No Such Family")),
    ] {
        let mut doc = design();
        let op = add(&mut doc, v_carve(2, typed(fields.clone()), json!({})));
        command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let before = extent(&doc);
        let mut doc = reopened(&doc, |text| {
            assert_eq!(text.get("font").cloned().unwrap_or_default(), stored);
            assert!(!text.contains_key("font_file") && !text.contains_key("glyphs"));
        });
        assert_eq!(last_operation(&doc)["state"], "up_to_date");
        near(extent(&doc), before);
        // OK in the panel without a change.
        command(&mut doc, edit(op, &typed(fields)));
        let saved = last_operation(&doc);
        assert_eq!(saved["state"], "up_to_date", "{saved}");
        assert_eq!(saved["inputs"][0]["text"]["font"], stored, "{saved}");
    }
}
