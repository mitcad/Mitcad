// SPDX-License-Identifier: MIT
//! An SVG drawing whose `use` elements refer to a group they are in
//! (mitcad#6472): such a use is left out with a warning, where each one
//! doubled the drawing at every level and the reader did not finish. Uses
//! of uses that multiply without a cycle are refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::sketch::svg::{SvgDrawing, SvgOptions, read};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const HELD: &str = "a use of an element that holds the use itself is left out";

/// The fault's drawing: a group with two uses of itself.
const TWICE_ITSELF: &str =
    r##"<g id="a"><circle cx="5" cy="5" r="2"/><use href="#a" x="1"/><use href="#a" y="1"/></g>"##;

/// A drawing of `content`, its root with the id `root`.
fn drawing(content: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" id="root" viewBox="0 0 100 60" width="100mm" height="60mm">{content}</svg>"#
    )
}

fn read_ok(content: &str) -> SvgDrawing {
    read(&drawing(content), &SvgOptions::default()).unwrap_or_else(|e| panic!("{e}\n{content}"))
}

#[test]
fn a_use_of_a_group_it_is_in_is_left_out() {
    // The content, and the shapes it draws without the uses that would
    // repeat themselves.
    let cases = [
        (TWICE_ITSELF, 1),
        // Two groups that use each other twice: each draws its own shape
        // and twice the other's.
        (
            r##"<g id="a"><circle r="2"/><use href="#b"/><use href="#b"/></g>
                <g id="b"><rect width="3" height="3"/><use href="#a"/><use href="#a"/></g>"##,
            6,
        ),
        // A symbol, which only its use draws.
        (
            r##"<symbol id="s"><circle r="2"/><use xlink:href="#s"/><use xlink:href="#s"/></symbol>
                <use xlink:href="#s"/>"##,
            1,
        ),
        // The whole drawing, and a use of itself.
        (
            r##"<circle r="2"/><use href="#root"/><use href="#root"/>"##,
            1,
        ),
        (r##"<circle r="2"/><use id="u" href="#u"/>"##, 1),
    ];
    for (content, shapes) in cases {
        let made = read_ok(content);
        assert_eq!(made.shapes.len(), shapes, "{content}\n{made:?}");
        assert_eq!(made.warnings, [HELD], "{content}");
    }
}

#[test]
fn an_element_used_many_times_is_drawn_each_time() {
    // Side by side and through a group of uses: no cycle.
    let made = read_ok(
        r##"<defs><circle id="hole" r="2"/><g id="pair"><use href="#hole"/><use href="#hole" x="10"/></g></defs>
            <use href="#pair"/><use href="#pair" y="10"/><use href="#hole" x="50"/>"##,
    );
    assert_eq!(made.shapes.len(), 5, "{made:?}");
    assert_eq!(made.warnings, Vec::<String>::new());
}

#[test]
fn uses_that_multiply_without_a_cycle_are_refused() {
    // Each of 28 groups uses the one before it twice: 2^28 copies of a
    // path of 2,000 pieces.
    let mut content = format!(r#"<defs><path id="g0" d="M0 0{}"/>"#, "h1v1".repeat(1000));
    for level in 1..=28 {
        let before = level - 1;
        content.push_str(&format!(
            r##"<g id="g{level}"><use href="#g{before}"/><use href="#g{before}"/></g>"##
        ));
    }
    content.push_str(r##"</defs><use href="#g28"/>"##);
    let error = read(&drawing(&content), &SvgOptions::default())
        .map(|made| made.shapes.len())
        .unwrap_err();
    assert_eq!(
        error,
        "the SVG drawing's use elements repeat too much to be read"
    );
}

#[test]
fn a_file_with_a_group_that_uses_itself_comes_in_through_the_api() {
    let dir = unique_temp_dir("svg-use-6472");
    let path = dir.join("itself.svg");
    std::fs::write(&path, drawing(TWICE_ITSELF)).unwrap();
    let path = path.to_str().unwrap();
    let mut d = Document::new(MockKernel::default());
    let info: Value = serde_json::from_str(
        &d.query(&json!({"query": "svg_info", "path": path}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(info["shapes"], json!(1), "{info}");
    assert_eq!(info["warnings"], json!([HELD]), "{info}");
    d.command(&json!({"cmd": "sketch.create"}).to_string())
        .unwrap();
    let made: Value = serde_json::from_str(
        &d.command(&json!({"cmd": "sketch.import_svg", "sketch": "F1", "path": path}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(made["curves"], json!(1), "{made}");
    assert_eq!(made["warnings"], json!([HELD]), "{made}");
}
