// SPDX-License-Identifier: MIT
//! A drag of an ASME linear dimension whose value is drawn past its line's
//! end (mitcad#2669): it starts from where the value is drawn, so a drag of
//! nothing leaves the value there and a drag along the line moves it by as
//! much; a value that fits, a short upright line's elbow and ISO start
//! their drags as before.

use super::*;

fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap, standard: Standard, text: f64) -> Frame<'_> {
    Frame {
        map,
        view_box: Bounds::empty(),
        text,
        standard,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn words(text: &str) -> ValueText {
    ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// The texts: their words and baselines' anchors.
fn texts(g: &Group) -> Vec<(String, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { at, text, .. } => Some((text.clone(), *at)),
            _ => None,
        })
        .collect()
}

/// Every point a group draws: its lines' ends, its arrowheads' corners and
/// its texts' anchors, in order.
fn points(g: &Group) -> Vec<P2> {
    g.items
        .iter()
        .flat_map(|i| match i {
            Item::Line { a, b, .. } => vec![*a, *b],
            Item::Fill { points } => points.clone(),
            Item::Text { at, .. } => vec![*at],
            _ => Vec::new(),
        })
        .collect()
}

/// Whether two groups draw the same (within rounding).
fn same(a: &Group, b: &Group) -> bool {
    let (pa, pb) = (points(a), points(b));
    pa.len() == pb.len() && pa.iter().zip(&pb).all(|(p, q)| near2(*p, *q))
}

fn laid(d: &ViewAnnotation, seen: &[Seen], f: &Frame<'_>, value: &ValueText) -> Group {
    lay_out(d, seen, f, Some(value), &[]).unwrap().group
}

/// The one text's anchor.
fn text_at(g: &Group) -> P2 {
    let [(_, at)] = texts(g)[..] else {
        panic!("{:?}", g.items)
    };
    at
}

/// A linear dimension along `along` from view `a` to `b`, its line 15 mm
/// below (or left of) its picks.
fn dimension(along: Along, a: P2, b: P2) -> (ViewAnnotation, [Seen; 2]) {
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(along);
    d.line_offset = Some(-15.0);
    (d, [Seen::Point(a), Seen::Point(b)])
}

/// Drags `d` by nothing and by `step` (along its line) under ASME: the
/// value stays where it is drawn, then moves by `step`; its line stays.
fn drags_from_where_it_is(d: &ViewAnnotation, seen: &[Seen], f: &Frame<'_>, step: P2) {
    let value = words("6.25");
    let before = laid(d, seen, f, &value);
    let at = text_at(&before);
    let mut still = d.clone();
    moved(&mut still, seen, f, Some(&value), [0.0, 0.0]);
    assert!(still.text_offset.is_some());
    assert_eq!(still.line_offset, d.line_offset);
    let after = laid(&still, seen, f, &value);
    assert!(
        same(&before, &after),
        "{:?}\n{:?}",
        before.items,
        after.items
    );
    let mut dragged = d.clone();
    moved(&mut dragged, seen, f, Some(&value), step);
    assert_eq!(dragged.line_offset, d.line_offset);
    let moved_to = text_at(&laid(&dragged, seen, f, &value));
    assert!(near2(moved_to, add2(at, step)), "{at:?} -> {moved_to:?}");
    // A drag of nothing first, then the step: the same place.
    moved(&mut still, seen, f, Some(&value), step);
    assert!(near2(text_at(&laid(&still, seen, f, &value)), moved_to));
}

#[test]
fn an_asme_value_past_its_line_s_end_is_dragged_from_where_it_is() {
    let map = map();
    // A horizontal line 6 mm long, too short for "6.25": the value right
    // of its right end, past the arrow; in the drawing's letters and in
    // larger ones of its own.
    for h in [DIMENSION_TEXT, 5.0] {
        let f = frame(&map, Standard::Asme, h);
        let (d, seen) = dimension(Along::Horizontal, [0.0, 0.0], [6.0, 0.0]);
        let g = laid(&d, &seen, &f, &words("6.25"));
        let at = text_at(&g);
        assert!(at[0] > 106.0 + ARROW_LENGTH, "{at:?}");
        // Written horizontal.
        assert!(
            g.items
                .iter()
                .all(|i| !matches!(i, Item::Text { angle, .. } if *angle != 0.0)),
            "{:?}",
            g.items
        );
        drags_from_where_it_is(&d, &seen, &f, [5.0, 0.0]);
        drags_from_where_it_is(&d, &seen, &f, [-5.0, 0.0]);
    }
}

#[test]
fn either_end_and_an_aligned_line_drag_from_where_the_value_is() {
    let map = map();
    let f = frame(&map, Standard::Asme, DIMENSION_TEXT);
    // Picked right to left: the value left of the line's left end.
    let (d, seen) = dimension(Along::Horizontal, [6.0, 0.0], [0.0, 0.0]);
    let at = text_at(&laid(&d, &seen, &f, &words("6.25")));
    assert!(at[0] < 100.0 - ARROW_LENGTH, "{at:?}");
    drags_from_where_it_is(&d, &seen, &f, [5.0, 0.0]);
    // An aligned line 5 mm long, leaning too far for an elbow: the value
    // past its end along it; a drag along the line moves it along.
    let (d, seen) = dimension(Along::Aligned, [0.0, 0.0], [4.0, 3.0]);
    drags_from_where_it_is(&d, &seen, &f, [4.0, 3.0]);
}

#[test]
fn a_value_that_fits_an_elbow_and_iso_drag_as_before() {
    let map = map();
    let asme = frame(&map, Standard::Asme, DIMENSION_TEXT);
    // A value in the line's break: from the middle, as without words.
    let (d, seen) = dimension(Along::Horizontal, [0.0, 0.0], [40.0, 0.0]);
    let mut with = d.clone();
    moved(&mut with, &seen, &asme, Some(&words("40")), [5.0, 0.0]);
    let mut without = d.clone();
    moved(&mut without, &seen, &asme, None, [5.0, 0.0]);
    assert_eq!(with.text_offset, Some([5.0, 0.0]));
    assert_eq!(with, without);
    // A short upright line's value on an elbow: as before.
    let (d, seen) = dimension(Along::Vertical, [0.0, 0.0], [0.0, 4.0]);
    let mut with = d.clone();
    moved(&mut with, &seen, &asme, Some(&words("4")), [0.0, 2.0]);
    let mut without = d.clone();
    moved(&mut without, &seen, &asme, None, [0.0, 2.0]);
    assert_eq!(with, without);
    // ISO: the value along the line, its drag from the middle.
    let iso = frame(&map, Standard::Iso, DIMENSION_TEXT);
    let (d, seen) = dimension(Along::Horizontal, [0.0, 0.0], [6.0, 0.0]);
    let mut with = d.clone();
    moved(&mut with, &seen, &iso, Some(&words("6.25")), [5.0, 0.0]);
    let mut without = d.clone();
    moved(&mut without, &seen, &iso, None, [5.0, 0.0]);
    assert_eq!(with.text_offset, Some([5.0, 0.0]));
    assert_eq!(with, without);
    let before = laid(&d, &seen, &iso, &words("6.25"));
    let mut still = d.clone();
    moved(&mut still, &seen, &iso, Some(&words("6.25")), [0.0, 0.0]);
    assert!(same(&before, &laid(&still, &seen, &iso, &words("6.25"))));
}
