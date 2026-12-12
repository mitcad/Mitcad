// SPDX-License-Identifier: MIT
//! Edge break symbols laid out (ISO 13715, mitcad#3793): the leader and
//! its arrow, the reference line with the symbol's double line and upright
//! line, the sign and the limits in the symbol's corner (one value, or the
//! upper over the lower), a line running left, and the annotation laid out
//! through `annotate::lay_out` with its class, moved and placed.

use super::*;
use crate::annotate::{self, AnnotationType, EdgeDeviation, Frame, Seen, ViewAnnotation, ViewPick};
use crate::clip::ViewMap;
use crate::compose::Bounds;
use crate::sheet::Item;

const H: f64 = 3.5;
const TIP: P2 = [90.0, 90.0];
const KNEE: P2 = [100.0, 98.0];

fn drawn(edge: &EdgeBreak, knee: P2) -> Group {
    let mut g = Group::new("edge-break-symbol");
    edge_break_symbol(&mut g, TIP, knee, edge, crate::DecimalSeparator::Point, H);
    g
}

/// The texts with their baselines' starts, top to bottom as drawn.
fn texts(g: &Group) -> Vec<(String, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, at, .. } => Some((text.clone(), *at)),
            _ => None,
        })
        .collect()
}

fn lines(g: &Group) -> Vec<(P2, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Line {
                pen: Pen::Thin,
                a,
                b,
            } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

fn level(a: P2, b: P2, y: f64) -> bool {
    (a[1] - y).abs() < 1e-9 && (b[1] - y).abs() < 1e-9
}

/// The level lines at a height, by their ends left to right.
fn level_at(g: &Group, y: f64) -> Vec<(f64, f64)> {
    lines(g)
        .into_iter()
        .filter(|(a, b)| level(*a, *b, y))
        .map(|(a, b)| (a[0].min(b[0]), a[0].max(b[0])))
        .collect()
}

/// The upright line: its x and its bottom and top.
fn upright(g: &Group) -> (f64, f64, f64) {
    lines(g)
        .into_iter()
        .find(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() > 1e-9)
        .map(|(a, b)| (a[0], a[1].min(b[1]), a[1].max(b[1])))
        .expect("the symbol's upright line")
}

#[test]
fn the_basic_indication_with_one_limit() {
    // The reported external corner: an undercut of up to 1.
    let g = drawn(&EdgeBreak::sized(EdgeDeviation::Undercut, 1.0), KNEE);
    // The arrow on the edge and the leader to the reference line.
    assert!(
        g.items
            .iter()
            .any(|i| matches!(i, Item::Fill { points } if points[0] == TIP)),
        "an arrowhead at the tip"
    );
    assert!(lines(&g).contains(&(TIP, KNEE)), "the leader");
    // The reference line from the knee to the right, the symbol's line
    // just above it, both ending together.
    let reference = level_at(&g, KNEE[1]);
    assert_eq!(reference.len(), 1, "{reference:?}");
    let (from, to) = reference[0];
    assert!((from - KNEE[0]).abs() < 1e-9);
    let base = KNEE[1] + DOUBLE * H;
    let symbol = level_at(&g, base);
    assert_eq!(symbol.len(), 1, "{symbol:?}");
    assert!((symbol[0].1 - to).abs() < 1e-9);
    // The upright line from the symbol's line's left end, the reference
    // line running on beyond it toward the leader.
    let (x, bottom, top) = upright(&g);
    assert!((x - symbol[0].0).abs() < 1e-9);
    assert!((x - (KNEE[0] + LEAD * H)).abs() < 1e-9);
    assert!((bottom - base).abs() < 1e-9);
    assert!((top - (base + UPRIGHT * H)).abs() < 1e-9);
    // The sign and its size in the corner, right of the upright line,
    // between the symbol's line and the upright line's top.
    let written = texts(&g);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].0, "-1");
    let at = written[0].1;
    assert!((at[0] - (x + TEXT_GAP * H)).abs() < 1e-9);
    assert!(at[1] > base && at[1] + H < top, "{at:?}");
    // The lines wide enough for the text.
    assert!(to >= at[0] + text_width("-1", H), "{to}");
}

#[test]
fn the_reported_passing_reads_plus_one() {
    let g = drawn(&EdgeBreak::sized(EdgeDeviation::Passing, 1.0), KNEE);
    let written: Vec<String> = texts(&g).into_iter().map(|(t, _)| t).collect();
    assert_eq!(written, ["+1"]);
    // Either way by one size, and a sign alone.
    let g = drawn(&EdgeBreak::sized(EdgeDeviation::Either, 0.05), KNEE);
    assert_eq!(texts(&g)[0].0, "±0.05");
    let g = drawn(&EdgeBreak::sign_only(EdgeDeviation::Undercut), KNEE);
    assert_eq!(texts(&g)[0].0, "-");
}

#[test]
fn two_limits_stand_the_upper_over_the_lower() {
    // An internal corner's relief of 0.1 to 0.5.
    let edge = EdgeBreak {
        deviation: EdgeDeviation::Undercut,
        upper: Some(-0.1),
        lower: Some(-0.5),
    };
    let g = drawn(&edge, KNEE);
    let written = texts(&g);
    assert_eq!(written.len(), 2);
    assert_eq!(written[0].0, "-0.1");
    assert_eq!(written[1].0, "-0.5");
    // The upper limit above the lower, both at the corner's left.
    let (upper, lower) = (written[0].1, written[1].1);
    assert!(upper[1] > lower[1] + H, "{upper:?} {lower:?}");
    assert!((upper[0] - lower[0]).abs() < 1e-9);
    // The upright line taller, over both.
    let (_, bottom, top) = upright(&g);
    assert!((top - bottom - UPRIGHT_PAIR * H).abs() < 1e-9);
    assert!(upper[1] + H < top && lower[1] > bottom);
}

#[test]
fn a_line_left_of_its_arrow_runs_left() {
    let knee = [80.0, 98.0];
    let g = drawn(&EdgeBreak::sized(EdgeDeviation::Undercut, 1.0), knee);
    let reference = level_at(&g, knee[1]);
    let (from, to) = reference[0];
    // From the knee to the left: the leader meets its right end.
    assert!((to - knee[0]).abs() < 1e-9 && from < to);
    // The upright line at the left end still, the texts right of it.
    let (x, _, _) = upright(&g);
    assert!((x - from).abs() < 1e-9);
    let symbol = level_at(&g, knee[1] + DOUBLE * H);
    assert!((symbol[0].1 - (knee[0] - LEAD * H)).abs() < 1e-9);
    assert!(texts(&g)[0].1[0] > x);
}

fn frame(map: &ViewMap) -> Frame<'_> {
    Frame {
        map,
        view_box: Bounds::empty(),
        text: H,
        standard: crate::Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn edge_pick() -> ViewPick {
    serde_json::from_value(serde_json::json!({
        "body": "F2.b0", "edge": "E{F2:start|F2:side(c1[c4,c2])}"
    }))
    .unwrap()
}

fn on_edge() -> (ViewAnnotation, Vec<Seen>) {
    let mut annotation = ViewAnnotation::new(4, AnnotationType::EdgeBreak, vec![edge_pick()]);
    annotation.edge_break = Some(EdgeBreak::sized(EdgeDeviation::Passing, 1.0));
    (annotation, vec![Seen::Line([0.0, 0.0], [0.0, 20.0])])
}

#[test]
fn the_annotation_is_laid_out_moved_and_placed() {
    // View (0, 0) at sheet (50, 50), 1:1.
    let map = ViewMap::new(1.0, [0.0, 0.0], [50.0, 50.0]);
    let frame = frame(&map);
    let (mut annotation, seen) = on_edge();
    assert_eq!(annotation.check(), Ok(()));
    let laid = annotate::lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
    assert_eq!(laid.group.class, "edge-break-symbol");
    assert_eq!(laid.group.id.as_deref(), Some("A4"));
    // Its reference line where the arrow's tip is shifted by default.
    let tip = annotate::leader_line(&annotation, &seen, &frame, &[])
        .expect("a leader")
        .0;
    let knee = [tip[0] + EDGE_BREAK_SHIFT[0], tip[1] + EDGE_BREAK_SHIFT[1]];
    assert!(
        !level_at(&laid.group, knee[1]).is_empty(),
        "the reference line at the default place"
    );
    // A drag moves the reference line by it, the arrow staying.
    annotate::moved(&mut annotation, &seen, &frame, None, [3.0, -2.0]);
    assert_eq!(
        annotation.text_offset,
        Some([EDGE_BREAK_SHIFT[0] + 3.0, EDGE_BREAK_SHIFT[1] - 2.0])
    );
    let (from, to) = annotate::leader_line(&annotation, &seen, &frame, &[]).unwrap();
    assert_eq!(from, tip);
    assert!((to[0] - knee[0] - 3.0).abs() < 1e-9 && (to[1] - knee[1] + 2.0).abs() < 1e-9);
    // Placed with a click: the reference line starts there.
    annotate::placed_at(&mut annotation, &seen, &frame, [70.0, 90.0]);
    let (_, to) = annotate::leader_line(&annotation, &seen, &frame, &[]).unwrap();
    assert!((to[0] - 70.0).abs() < 1e-9 && (to[1] - 90.0).abs() < 1e-9);
    // Turned with its view, its shift turns too.
    let before = annotation.text_offset.unwrap();
    annotate::turned_with_view(&mut annotation, 90.0);
    let after = annotation.text_offset.unwrap();
    assert!((after[0] + before[1]).abs() < 1e-9 && (after[1] - before[0]).abs() < 1e-9);
}

#[test]
fn the_annotation_keeps_only_its_own_requirement() {
    let (mut annotation, _) = on_edge();
    annotation.edge_break = None;
    assert!(annotation.check().unwrap_err().contains("type of edge"));
    let mut note = ViewAnnotation::new(5, AnnotationType::Note, vec![edge_pick()]);
    note.text = Some("BREAK EDGES".to_owned());
    note.edge_break = Some(EdgeBreak::sized(EdgeDeviation::Undercut, 0.5));
    assert!(
        note.check()
            .unwrap_err()
            .contains("only an edge break symbol")
    );
    // An unsized passing or undercut refused on the annotation too.
    let (mut either, _) = on_edge();
    either.edge_break = Some(EdgeBreak::sign_only(EdgeDeviation::Either));
    assert!(either.check().unwrap_err().contains("both limits"));
}

/// A drawing's Decimal Separator (mitcad#4149): with Comma the limits are
/// written `±0,05`, `+0,3` over `-0,1`, through the layout's frame too;
/// with Point as before; a sign alone stays a sign.
#[test]
fn the_limits_take_the_drawings_decimal_separator() {
    use crate::DecimalSeparator::{Comma, Point};
    let words = |edge: &EdgeBreak, separator| {
        let mut g = Group::new("edge-break-symbol");
        edge_break_symbol(&mut g, TIP, KNEE, edge, separator, H);
        texts(&g).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    let sharp = EdgeBreak::sized(EdgeDeviation::Either, 0.05);
    assert_eq!(words(&sharp, Comma), ["±0,05"]);
    assert_eq!(words(&sharp, Point), ["±0.05"]);
    let either = EdgeBreak {
        deviation: EdgeDeviation::Either,
        upper: Some(0.3),
        lower: Some(-0.1),
    };
    assert_eq!(words(&either, Comma), ["+0,3", "-0,1"]);
    assert_eq!(words(&either, Point), ["+0.3", "-0.1"]);
    assert_eq!(
        words(&EdgeBreak::sign_only(EdgeDeviation::Passing), Comma),
        ["+"]
    );
    // Laid out as an annotation: the frame's separator.
    let map = ViewMap::new(1.0, [0.0, 0.0], [50.0, 50.0]);
    let (mut annotation, seen) = on_edge();
    annotation.edge_break = Some(sharp);
    let comma = Frame {
        separator: Comma,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
        ..frame(&map)
    };
    let laid = annotate::lay_out(&annotation, &seen, &comma, None, &[]).unwrap();
    let drawn: Vec<String> = texts(&laid.group).into_iter().map(|(t, _)| t).collect();
    assert_eq!(drawn, ["±0,05"]);
    let laid = annotate::lay_out(&annotation, &seen, &frame(&map), None, &[]).unwrap();
    let drawn: Vec<String> = texts(&laid.group).into_iter().map(|(t, _)| t).collect();
    assert_eq!(drawn, ["±0.05"]);
}
