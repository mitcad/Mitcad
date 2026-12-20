// SPDX-License-Identifier: MIT
//! A drag of a radius or a diameter across a round face or a circle seen
//! from the side (mitcad#3710): as a linear dimension's, its along part
//! moves the value along the dimension line, past either extension line
//! too with the line run on to it, its across part moves the line; under
//! ISO and ASME, from where the value is drawn. A circle seen end on drags
//! as before.

use super::*;

fn frame(map: &ViewMap, standard: Standard) -> Frame<'_> {
    Frame {
        map,
        view_box: Bounds::empty(),
        text: DIMENSION_TEXT,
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

fn laid(d: &ViewAnnotation, seen: &[Seen], f: &Frame<'_>, value: &ValueText) -> Group {
    lay_out(d, seen, f, Some(value), &[]).unwrap().group
}

/// The one text's anchor.
fn text_at(g: &Group) -> P2 {
    let texts: Vec<P2> = g
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    let [at] = texts[..] else {
        panic!("{:?}", g.items)
    };
    at
}

/// The box of the texts alone.
fn text_box(g: &Group) -> Bounds {
    let mut texts = Group::new("texts");
    texts.items = g
        .items
        .iter()
        .filter(|i| matches!(i, Item::Text { .. }))
        .cloned()
        .collect();
    group_bounds(&texts)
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

/// A vertical hole of `diameter` seen from the side, its axis from view
/// (0, -10) to (0, 10): its dimension runs across the sheet.
fn hole(diameter: f64) -> [Seen; 1] {
    [Seen::Axis {
        a: [0.0, -10.0],
        b: [0.0, 10.0],
        radius: diameter / 2.0,
    }]
}

/// A circle of `radius` seen edge on, its centre at the view's origin.
fn edge_on(radius: f64) -> [Seen; 1] {
    [Seen::Circle {
        center: [0.0, 0.0],
        radius,
        end_on: false,
        across: [1.0, 0.0],
        arc: None,
    }]
}

/// Drags `d` (its dimension line horizontal on the sheet) by nothing, then
/// along its line past its right and its left extension line, then across
/// it, under `f`, its value `value`:
/// - by nothing: drawn as before;
/// - along: its value moves by the drag, wholly beyond the extension line
///   on that side, the dimension line run on from that foot towards it,
///   its line where it was;
/// - across: its line moves by the drag, its value's place along it kept.
fn drags_along_and_past_either_end(
    d: &ViewAnnotation,
    seen: &[Seen],
    f: &Frame<'_>,
    value: &ValueText,
) {
    let side = side_on(d, &seen[0], f).expect("seen from the side");
    let [_, _, fa, fb] = side.ends;
    assert!(near(fa[1], fb[1]), "a horizontal line: {fa:?} {fb:?}");
    let level = fa[1];
    let (left, right) = (fa[0].min(fb[0]), fa[0].max(fb[0]));
    let before = laid(d, seen, f, value);
    let at = text_at(&before);

    // A drag of nothing: as it is drawn, the line too.
    let mut still = d.clone();
    moved(&mut still, seen, f, Some(value), [0.0, 0.0]);
    assert!(near(still.line_offset.unwrap(), side.c), "{still:?}");
    let after = laid(&still, seen, f, value);
    assert!(
        same(&before, &after),
        "{:?}\n{:?}",
        before.items,
        after.items
    );

    let reach = right - left + 30.0;
    for sign in [1.0, -1.0] {
        // A radius's value dragged past its axis takes it to the other
        // half (mitcad#5481, annotate_radius_half_5481_tests.rs): past its
        // rim only here.
        if d.kind == AnnotationType::Radius && sign * (fa[0] - fb[0]) > 0.0 {
            continue;
        }
        let step = [sign * reach, 0.0];
        let mut dragged = d.clone();
        moved(&mut dragged, seen, f, Some(value), step);
        assert!(near(dragged.line_offset.unwrap(), side.c), "{dragged:?}");
        let g = laid(&dragged, seen, f, value);
        let moved_to = text_at(&g);
        assert!(near2(moved_to, add2(at, step)), "{at:?} -> {moved_to:?}");
        // Wholly past the extension line on that side.
        let b = text_box(&g);
        let foot = if sign > 0.0 { right } else { left };
        if sign > 0.0 {
            assert!(b.min[0] > right, "{b:?} past {right}");
        } else {
            assert!(b.max[0] < left, "{b:?} past {left}");
        }
        // The line run on from that foot to the value (to its middle, or
        // to the text gap before its box), farther than an arrow's tail.
        let near_edge = if sign > 0.0 { b.min[0] } else { b.max[0] };
        let run_on = g.items.iter().any(|i| match i {
            Item::Line { a, b, .. } => {
                let (from, to) = if near(a[0], foot) { (a, b) } else { (b, a) };
                near(from[0], foot)
                    && near(from[1], level)
                    && near(to[1], level)
                    && sign * (to[0] - near_edge) > -(TEXT_GAP + 1e-6)
            }
            _ => false,
        });
        assert!(run_on, "no line run on past {foot}: {:?}", g.items);
        // The same from a drag of nothing first.
        let mut twice = still.clone();
        moved(&mut twice, seen, f, Some(value), step);
        assert!(near2(text_at(&laid(&twice, seen, f, value)), moved_to));
    }

    // Across: its line moves, its value's place along it stays.
    let mut across = d.clone();
    moved(&mut across, seen, f, Some(value), [0.0, -4.0]);
    assert!(near(
        across.line_offset.unwrap(),
        side.c + dot2([0.0, -4.0], side.n)
    ));
    let moved_to = text_at(&laid(&across, seen, f, value));
    assert!(near(moved_to[0], at[0]), "{at:?} -> {moved_to:?}");
    assert!(near(moved_to[1], at[1] - 4.0), "{at:?} -> {moved_to:?}");
}

#[test]
fn a_side_on_diameter_s_value_drags_past_either_extension_line() {
    // The reported case: a 10 mm hole seen from the side at 1:5, its
    // value too wide for the line (ASME: drawn past its end), on an ISO
    // and on an ASME sheet; its line where it is placed by itself and
    // where it was placed.
    let map = ViewMap::new(0.2, [0.0, 0.0], [100.0, 100.0]);
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        let mut d = ViewAnnotation::new(5, AnnotationType::Diameter, Vec::new());
        drags_along_and_past_either_end(&d, &hole(10.0), &f, &words("Ø10"));
        d.line_offset = Some(-15.0);
        drags_along_and_past_either_end(&d, &hole(10.0), &f, &words("Ø10"));
    }
    // At 1:1 a 40 mm hole's value fits between its arrows.
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        let mut d = ViewAnnotation::new(5, AnnotationType::Diameter, Vec::new());
        d.line_offset = Some(-15.0);
        drags_along_and_past_either_end(&d, &hole(40.0), &f, &words("Ø40"));
    }
}

#[test]
fn a_side_on_radius_and_a_circle_seen_edge_on_drag_alike() {
    for scale in [0.2, 1.0] {
        let map = ViewMap::new(scale, [0.0, 0.0], [100.0, 100.0]);
        for standard in [Standard::Iso, Standard::Asme] {
            let f = frame(&map, standard);
            for kind in [AnnotationType::Radius, AnnotationType::Diameter] {
                let value = words(if kind == AnnotationType::Radius {
                    "R12"
                } else {
                    "Ø24"
                });
                let mut d = ViewAnnotation::new(3, kind, Vec::new());
                d.line_offset = Some(-15.0);
                drags_along_and_past_either_end(&d, &hole(24.0), &f, &value);
                drags_along_and_past_either_end(&d, &edge_on(12.0), &f, &value);
            }
        }
    }
}

#[test]
fn an_asme_side_on_value_past_its_line_s_end_starts_its_drag_there() {
    // 1:5: "Ø10" does not fit the 2 mm line; it is drawn past an end, and
    // a short drag moves it from there, not from the line's middle.
    let map = ViewMap::new(0.2, [0.0, 0.0], [100.0, 100.0]);
    let f = frame(&map, Standard::Asme);
    let mut d = ViewAnnotation::new(5, AnnotationType::Diameter, Vec::new());
    d.line_offset = Some(-15.0);
    let value = words("Ø10");
    let at = text_at(&laid(&d, &hole(10.0), &f, &value));
    assert!((at[0] - 100.0).abs() > 1.0 + ARROW_LENGTH, "{at:?}");
    let mut dragged = d.clone();
    moved(&mut dragged, &hole(10.0), &f, Some(&value), [2.0, 0.0]);
    let moved_to = text_at(&laid(&dragged, &hole(10.0), &f, &value));
    assert!(
        near2(moved_to, add2(at, [2.0, 0.0])),
        "{at:?} -> {moved_to:?}"
    );
    // ISO starts from the middle, with its value or without.
    let iso = frame(&map, Standard::Iso);
    let mut with = d.clone();
    moved(&mut with, &hole(10.0), &iso, Some(&value), [2.0, 0.0]);
    let mut without = d.clone();
    moved(&mut without, &hole(10.0), &iso, None, [2.0, 0.0]);
    assert_eq!(with.text_offset, Some([2.0, 0.0]));
    assert_eq!(with, without);
}

#[test]
fn a_circle_seen_end_on_drags_as_before() {
    // Its text from the centre by the whole drag, whatever its value.
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    let circle = [Seen::Circle {
        center: [0.0, 0.0],
        radius: 5.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    }];
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        let mut d = ViewAnnotation::new(2, AnnotationType::Diameter, Vec::new());
        d.text_offset = Some([10.0, 10.0]);
        let mut with = d.clone();
        moved(&mut with, &circle, &f, Some(&words("Ø10")), [3.0, -2.0]);
        let mut without = d.clone();
        moved(&mut without, &circle, &f, None, [3.0, -2.0]);
        assert_eq!(with.text_offset, Some([13.0, 8.0]));
        assert_eq!(with.line_offset, None);
        assert_eq!(with, without);
    }
}
