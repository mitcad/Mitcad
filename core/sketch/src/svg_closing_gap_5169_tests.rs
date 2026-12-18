// SPDX-License-Identifier: MIT
//! A closed SVG path whose last piece ends a hundredth of a micrometre short
//! of its start (mitcad#5169: letters drawn in another program, their last
//! Bézier pieces ending 1e-5 to 2.3e-5 mm from their starts, closed by `z`):
//! the last piece ends at the start, with no line that short back to it,
//! which became an edge of its own across the outline and a wall that thin
//! in a pocket extruded from it. A gap the drawing draws keeps its line.

use super::svg::{Segment, SubPath, SvgDrawing, SvgOptions, read};

/// A drawing of one filled path (user units are millimetres).
fn drawing(d: &str) -> SvgDrawing {
    let text = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100mm" height="100mm"><path d="{d}"/></svg>"#
    );
    read(&text, &SvgOptions::default()).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn only_path(drawing: &SvgDrawing) -> SubPath {
    assert_eq!(drawing.shapes.len(), 1, "{drawing:?}");
    let paths = &drawing.shapes[0].paths;
    assert_eq!(paths.len(), 1, "{drawing:?}");
    assert!(paths[0].closed);
    paths[0].clone()
}

fn start(segment: &Segment) -> [f64; 2] {
    match segment {
        Segment::Line(a, _) => *a,
        Segment::Bezier(points) => points[0],
        Segment::Conic(_) => panic!("no arcs here"),
    }
}

fn end(segment: &Segment) -> [f64; 2] {
    match segment {
        Segment::Line(_, b) => *b,
        Segment::Bezier(points) => points[points.len() - 1],
        Segment::Conic(_) => panic!("no arcs here"),
    }
}

#[test]
fn a_bezier_ending_short_of_the_start_ends_there() {
    // A rounded slot's outline: two lines and two half circles of cubics,
    // the last ending 2e-5 mm across the outline from the start.
    let path = only_path(&drawing(
        "M10 10 L40 10 C45.5228 10 50 14.4772 50 20 C50 25.5228 45.5228 30 40 30 \
         L10 30 C4.4772 30 0 25.5228 0 20 C0 14.4772 4.4772 10.00002 10 10.00002 z",
    ));
    assert_eq!(path.segments.len(), 6, "no closing line: {path:?}");
    let first = start(&path.segments[0]);
    let last = path.segments.last().unwrap();
    assert_eq!(end(last), first, "the last piece ends at the start");
    // The cubic's end keeps its direction (along x, as drawn).
    let Segment::Bezier(points) = last else {
        panic!("the last piece is the cubic: {last:?}");
    };
    let (p2, p3) = (points[2], points[3]);
    assert!((p3[1] - p2[1]).abs() < 1e-12, "{points:?}");
    // Each piece starts where the one before ends.
    for pair in path.segments.windows(2) {
        assert_eq!(end(&pair[0]), start(&pair[1]));
    }
}

#[test]
fn a_line_ending_short_of_the_start_ends_there() {
    // A square whose last side ends 1e-5 mm beside its first corner.
    let path = only_path(&drawing("M0 0 L20 0 L20 20 L0 20 L0.00001 0 z"));
    assert_eq!(path.segments.len(), 4, "{path:?}");
    assert_eq!(end(&path.segments[3]), start(&path.segments[0]));
}

#[test]
fn a_gap_the_drawing_draws_keeps_its_line() {
    // A hundredth of a millimetre is drawn, not a miss.
    let path = only_path(&drawing("M0 0 L20 0 L20 20 L0 20 L0.01 0 z"));
    assert_eq!(path.segments.len(), 5, "{path:?}");
    assert!(matches!(path.segments[4], Segment::Line(..)));
    assert_eq!(end(&path.segments[4]), start(&path.segments[0]));
}
