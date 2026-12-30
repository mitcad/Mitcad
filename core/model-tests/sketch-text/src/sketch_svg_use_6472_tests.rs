// SPDX-License-Identifier: MIT
//! An SVG drawing whose `use` elements refer to a group they are in
//! (mitcad#6472): such a use is left out with a warning, where each one
//! doubled the drawing at every level and the reader did not finish. Uses
//! of uses that multiply without a cycle are refused in words.

use mitcad_model::sketch::svg::{SvgDrawing, SvgOptions, read};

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
