// SPDX-License-Identifier: MIT
//! An SVG drawing with a DOCTYPE through the api (mitcad#1721): the file
//! comes in as without it, and one that is not XML is refused in words, the
//! parser's own text only in the detail. The reader's own tests are in
//! core/sketch/src/svg_read_tests.rs.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, PLACED_TAIL};
use mitcad_model::sketch::svg::{SvgOptions, read};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const SVG11: &str = r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#;

/// A drawing of a square with a hole, a circle and a stroked line, after
/// `prolog` (an XML declaration, a DOCTYPE or nothing).
fn drawing(prolog: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
{prolog}
<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="0 0 100 60" width="100mm" height="60mm">
  <path fill-rule="evenodd" d="M0 0H40V40H0Z M10 10H30V30H10Z"/>
  <circle cx="70" cy="20" r="10"/>
  <line x1="50" y1="50" x2="90" y2="55" stroke="black"/>
</svg>
"#
    )
}

/// What a person reads of an error: the text before its detail line.
fn user_part(error: &str) -> &str {
    error.find(PLACED_TAIL).map_or(error, |at| &error[..at])
}

fn read_err(text: &str) -> String {
    match read(text, &SvgOptions::default()) {
        Ok(drawing) => panic!("must be refused, read {drawing:?}"),
        Err(e) => e,
    }
}

#[test]
fn a_file_with_a_doctype_comes_in_through_the_api() {
    let dir = unique_temp_dir("svg-doctype-1721");
    let plain_path = dir.join("plain.svg");
    let doctype_path = dir.join("doctype.svg");
    std::fs::write(&plain_path, drawing("")).unwrap();
    std::fs::write(&doctype_path, drawing(SVG11)).unwrap();
    let mut d = Document::new(MockKernel::default());
    let info = |d: &Document<MockKernel>, path: &std::path::Path| -> Value {
        let text = d
            .query(&json!({"query": "svg_info", "path": path.to_str().unwrap()}).to_string())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).unwrap()
    };
    let plain = info(&d, &plain_path);
    assert_eq!(info(&d, &doctype_path), plain);
    // The square and its hole, the circle, the line.
    assert_eq!(plain["paths"], json!(4), "{plain}");
    d.command(&json!({"cmd": "sketch.create"}).to_string())
        .unwrap();
    let made: Value = serde_json::from_str(
        &d.command(
            &json!({"cmd": "sketch.import_svg", "sketch": "F1", "path": doctype_path.to_str().unwrap()})
                .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(made["warnings"], json!([]), "{made}");
}

#[test]
fn a_file_that_is_not_xml_says_so_in_words() {
    let error = read_err("<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0\"></svg>");
    assert_eq!(
        user_part(&error),
        "it is not an SVG drawing: the file is not valid XML"
    );
    // The parser's own text (with its line and column) is the detail.
    let detail = FeatureError::from_text(&error).detail;
    assert!(
        detail.starts_with("it is not an SVG drawing: ") && detail.len() > user_part(&error).len(),
        "{error}"
    );
    // Through the API the file's path stays before the message.
    let dir = unique_temp_dir("svg-not-xml-1721");
    let path = dir.join("broken.svg");
    std::fs::write(&path, "this is not XML").unwrap();
    let d = Document::new(MockKernel::default());
    let error = d
        .query(&json!({"query": "svg_info", "path": path.to_str().unwrap()}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        user_part(&error).ends_with("it is not an SVG drawing: the file is not valid XML"),
        "{error}"
    );
}
