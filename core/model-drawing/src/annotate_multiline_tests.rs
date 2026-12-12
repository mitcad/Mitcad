// SPDX-License-Identifier: MIT
//! A dimension's value written on several lines (mitcad#3664, GitHub
//! #1249): a line break in its own texts puts what follows on a line of
//! its own. Under ISO the lines stack away from the dimension line, the
//! shoulder or the arc, in reading order, the last line where one line
//! would stand; under ASME the block is centred where one line would be
//! and the line or arc is broken around all of it, a callout beside its
//! shoulder keeps its first line level with it. The box of the laid-out
//! annotation (its selection outline, its pick and its spacing) takes
//! every line. One line is written as before.

use std::f64::consts::FRAC_PI_2;

use super::*;

fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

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

const H: f64 = DIMENSION_TEXT;

fn words(text: &str) -> ValueText {
    ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    }
}

/// The reporter's case: `2x` before the value, a line break and `THRU
/// ALL` after it.
fn thru_all(value: &str) -> ValueText {
    ValueText {
        text: format!("2x {value}\nTHRU ALL"),
        main: format!("2x {value}"),
        after: "\nTHRU ALL".to_owned(),
        ..ValueText::default()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The texts: their words, baselines' starts and angles.
fn texts(g: &Group) -> Vec<(String, P2, f64)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Text {
                at, angle, text, ..
            } => Some((text.clone(), *at, *angle)),
            _ => None,
        })
        .collect()
}

/// Where the text `w` starts its baseline.
fn text_at(g: &Group, w: &str) -> P2 {
    let written = texts(g);
    written
        .iter()
        .find(|(t, _, _)| t == w)
        .unwrap_or_else(|| panic!("no {w}: {written:?}"))
        .1
}

/// The box of a group's texts alone.
fn text_box(g: &Group) -> Bounds {
    let mut only = Group::new("dimension");
    only.items = g
        .items
        .iter()
        .filter(|i| matches!(i, Item::Text { .. }))
        .cloned()
        .collect();
    group_bounds(&only)
}

/// A box's middle.
fn middle(b: &Bounds) -> P2 {
    [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0]
}

/// The ends of a group's arcs.
fn arc_ends(g: &Group) -> Vec<P2> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => Some([*start, *end].map(|a| add2(*center, mul2([a.cos(), a.sin()], *radius)))),
            _ => None,
        })
        .flatten()
        .collect()
}

fn laid(d: &ViewAnnotation, seen: &[Seen], standard: Standard, value: &ValueText) -> Laid {
    let map = map();
    lay_out(d, seen, &frame(&map, standard), Some(value), &[]).unwrap()
}

#[test]
fn a_value_of_several_lines_is_as_wide_as_its_longest_line_and_stacks_up() {
    let one = words("2x Ø.5");
    let two = thru_all("Ø.5");
    assert_eq!(
        two.lines()
            .iter()
            .map(|l| l.text.clone())
            .collect::<Vec<_>>(),
        ["2x Ø.5", "THRU ALL"]
    );
    let longest = text_width("2x Ø.5", H).max(text_width("THRU ALL", H));
    assert!(near(two.width(H), longest), "{}", two.width(H));
    // The last line on the baseline, the first a line above it.
    let (low, high) = two.rise(H);
    assert!(
        near(low, 0.0) && near(high, H + LINE_PITCH * H),
        "{low} {high}"
    );
    // One line as before.
    assert_eq!(one.rise(H), (0.0, H));
    assert!(near(one.width(H), text_width("2x Ø.5", H)));
    // A line break alone at an end makes no empty line.
    let trailing = ValueText {
        main: "2x\nØ.5".to_owned(),
        after: "\n".to_owned(),
        ..ValueText::default()
    };
    assert_eq!(trailing.lines().len(), 2);
}

#[test]
fn a_line_with_a_stacked_tolerance_keeps_it_and_clears_the_next_line() {
    let value = ValueText {
        main: "Ø.5".to_owned(),
        upper: Some("+.002".to_owned()),
        lower: Some("-.001".to_owned()),
        after: "\nTHRU ALL".to_owned(),
        ..ValueText::default()
    };
    let lines = value.lines();
    assert_eq!(lines[0].text, "Ø.5 +.002/-.001");
    assert_eq!(lines[0].upper.as_deref(), Some("+.002"));
    assert_eq!(lines[1].text, "THRU ALL");
    let map = map();
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.line_offset = Some(10.0);
    let seen = [Seen::Point([0.0, 0.0]), Seen::Point([40.0, 0.0])];
    let g = lay_out(&d, &seen, &frame(&map, Standard::Iso), Some(&value), &[])
        .unwrap()
        .group;
    // The tolerance's lower part stays above the next line's letters.
    let lower = text_at(&g, "-.001");
    let below = text_at(&g, "THRU ALL");
    assert!(below[1] + H < lower[1] - 1e-9, "{below:?} {lower:?}");
}

#[test]
fn iso_linear_lines_stack_away_from_the_dimension_line() {
    // Horizontal: the line at y 110, the text above it, the last line
    // nearest; vertical: the line at x 115, the text on its left reading
    // up, the last line nearest; aligned the same across its line.
    let horizontal = {
        let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
        d.line_offset = Some(10.0);
        (d, [Seen::Point([0.0, 0.0]), Seen::Point([40.0, 0.0])])
    };
    let vertical = {
        let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
        d.along = Some(Along::Vertical);
        d.line_offset = Some(15.0);
        (d, [Seen::Point([0.0, 0.0]), Seen::Point([0.0, 40.0])])
    };
    let aligned = {
        let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
        d.along = Some(Along::Aligned);
        d.line_offset = Some(10.0);
        (d, [Seen::Point([0.0, 0.0]), Seen::Point([30.0, 30.0])])
    };
    let value = thru_all("40");
    for (d, seen) in [horizontal, vertical, aligned] {
        let one = laid(&d, &seen, Standard::Iso, &words("2x 40"));
        let two = laid(&d, &seen, Standard::Iso, &value);
        let g = &two.group;
        let (_, at_one, angle) = texts(&one.group)[0].clone();
        let up = [-angle.sin(), angle.cos()];
        let first = text_at(g, "2x 40");
        let last = text_at(g, "THRU ALL");
        // Read the same way as one line.
        assert!(texts(g).iter().all(|(_, _, a)| near(*a, angle)));
        // The last line's baseline where one line's is, across the line.
        assert!(
            near(dot2(last, up), dot2(at_one, up)),
            "{last:?} {at_one:?}"
        );
        // The first a line further from the dimension line.
        assert!(
            near(dot2(sub2(first, last), up), LINE_PITCH * H),
            "{first:?} {last:?}"
        );
        // Both centred where one line is centred, along the line.
        let along = [angle.cos(), angle.sin()];
        let centre = |w: &str, at: P2| dot2(at, along) + text_width(w, H) / 2.0;
        assert!(near(centre("2x 40", first), centre("2x 40", at_one)));
        assert!(near(centre("THRU ALL", last), centre("2x 40", at_one)));
        // The box takes both lines: taller than one line's by a line.
        let across = |b: &Bounds| {
            let corners = [b.min, b.max, [b.min[0], b.max[1]], [b.max[0], b.min[1]]];
            let d: Vec<f64> = corners.iter().map(|c| dot2(*c, up)).collect();
            d.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - d.iter().copied().fold(f64::INFINITY, f64::min)
        };
        if near(angle, 0.0) || near(angle, FRAC_PI_2) {
            assert!(
                near(
                    across(&text_box(g)),
                    across(&text_box(&one.group)) + LINE_PITCH * H
                ),
                "{:?}",
                text_box(g)
            );
        }
        assert!(two.bounds.max[0] >= text_box(g).max[0] - 1e-9);
        assert!(two.bounds.max[1] >= text_box(g).max[1] - 1e-9);
        assert!(two.bounds.min[0] <= text_box(g).min[0] + 1e-9);
        assert!(two.bounds.min[1] <= text_box(g).min[1] + 1e-9);
    }
}

#[test]
fn asme_breaks_a_vertical_line_around_every_line_of_its_value() {
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(Along::Vertical);
    d.line_offset = Some(15.0);
    let seen = [Seen::Point([0.0, 0.0]), Seen::Point([0.0, 60.0])];
    let value = thru_all("2.362");
    let g = laid(&d, &seen, Standard::Asme, &value).group;
    // Horizontal, both lines, one centred over the other.
    assert!(texts(&g).iter().all(|(_, _, a)| *a == 0.0));
    let block = text_box(&g);
    assert!(near(block.max[1] - block.min[1], H + LINE_PITCH * H));
    // The line's pieces (its upright lines; the extension lines are
    // level) end the text gap clear of the whole block.
    for item in &g.items {
        if let Item::Line { a, b, .. } = item
            && near(a[0], b[0])
            && !near(a[1], b[1])
        {
            let (lo, hi) = (a[1].min(b[1]), a[1].max(b[1]));
            assert!(
                hi <= block.min[1] - TEXT_GAP + 1e-6 || lo >= block.max[1] + TEXT_GAP - 1e-6,
                "a piece {lo}..{hi} runs into the value {block:?}"
            );
        }
    }
    // Centred on the line's middle, at y 130.
    assert!(
        near((block.min[1] + block.max[1]) / 2.0, 130.0),
        "{block:?}"
    );
}

#[test]
fn asme_angle_and_ordinate_values_of_several_lines_are_centred_as_one_line() {
    // An angle's value in a break of its arc, its block's middle where one
    // line's middle is; an ordinate's beyond its line's end, its block the
    // text gap from it.
    let mut angle = ViewAnnotation::new(1, AnnotationType::Angle, Vec::new());
    angle.line_offset = Some(30.0);
    let rays = [
        Seen::Line([0.0, 0.0], [40.0, 0.0]),
        Seen::Line([0.0, 0.0], [0.0, 40.0]),
    ];
    let mut ordinate = ViewAnnotation::new(1, AnnotationType::Ordinate, Vec::new());
    ordinate.line_offset = Some(20.0);
    let points = [Seen::Point([0.0, 0.0]), Seen::Point([25.0, 5.0])];
    for (d, seen) in [(&angle, &rays[..]), (&ordinate, &points[..])] {
        let one = laid(d, seen, Standard::Asme, &words("2x 90°"));
        let two = laid(d, seen, Standard::Asme, &thru_all("90°"));
        let (b1, b2) = (text_box(&one.group), text_box(&two.group));
        if d.kind == AnnotationType::Angle {
            assert!(near(middle(&b1)[0], middle(&b2)[0]), "{b1:?} {b2:?}");
            // The arc is broken around the taller block.
            for p in arc_ends(&two.group) {
                let inside = p[0] > b2.min[0] - TEXT_GAP + 1e-6
                    && p[0] < b2.max[0] + TEXT_GAP - 1e-6
                    && p[1] > b2.min[1] - TEXT_GAP + 1e-6
                    && p[1] < b2.max[1] + TEXT_GAP - 1e-6;
                assert!(!inside, "the arc ends at {p:?} in the value {b2:?}");
            }
        } else {
            // Beyond the leader's end at (125, 120), the text gap between:
            // the block's foot there, its middle in line with the leader.
            assert!(
                near(b1.min[1], 121.0) && near(b2.min[1], 121.0),
                "{b1:?} {b2:?}"
            );
            assert!(near(middle(&b2)[0], 125.0), "{b2:?}");
        }
        assert!(b2.max[1] - b2.min[1] > b1.max[1] - b1.min[1] + H);
    }
}

#[test]
fn iso_angle_and_ordinate_values_stack_away_from_the_arc_and_about_the_leader() {
    // The angle's text outside its arc, every line clear of it.
    let mut angle = ViewAnnotation::new(1, AnnotationType::Angle, Vec::new());
    angle.line_offset = Some(20.0);
    let rays = [
        Seen::Line([0.0, 0.0], [40.0, 0.0]),
        Seen::Line([0.0, 0.0], [0.0, 40.0]),
    ];
    let g = laid(&angle, &rays, Standard::Iso, &thru_all("90°")).group;
    let first = text_at(&g, "2x 90°");
    let last = text_at(&g, "THRU ALL");
    let center = [100.0, 100.0];
    let reach = |p: P2| len2(sub2(p, center));
    assert!(reach(last) >= 20.0 + TEXT_GAP - 1e-6, "{last:?}");
    assert!(reach(first) > reach(last), "{first:?} {last:?}");
    // The ordinate's text along its leader, the block's middle on it.
    let mut ordinate = ViewAnnotation::new(1, AnnotationType::Ordinate, Vec::new());
    ordinate.line_offset = Some(20.0);
    let points = [Seen::Point([0.0, 0.0]), Seen::Point([25.0, 5.0])];
    let g = laid(&ordinate, &points, Standard::Iso, &thru_all("25")).group;
    let block = text_box(&g);
    assert!(
        near((block.min[0] + block.max[0]) / 2.0, 125.0),
        "{block:?}"
    );
    assert!(near(block.max[0] - block.min[0], H + LINE_PITCH * H));
    // One line as before: its letters' middle on the leader.
    let g = laid(&ordinate, &points, Standard::Iso, &words("25")).group;
    let block = text_box(&g);
    assert!(
        near((block.min[0] + block.max[0]) / 2.0, 125.0),
        "{block:?}"
    );
}

#[test]
fn round_callouts_stack_above_an_iso_shoulder_and_below_an_asme_one() {
    // A diameter of a circle of radius 5 seen end on at sheet (100, 100),
    // its text out to the right at (112, 109).
    let circle = Seen::Circle {
        center: [0.0, 0.0],
        radius: 5.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    };
    let bend = [112.0, 109.0];
    for kind in [AnnotationType::Diameter, AnnotationType::Radius] {
        let mut d = ViewAnnotation::new(1, kind, Vec::new());
        d.text_offset = Some([12.0, 9.0]);
        // ISO: the shoulder as long as the longest line, the last line on
        // it as one line would be, the first above.
        let value = thru_all("Ø.5");
        let g = laid(&d, std::slice::from_ref(&circle), Standard::Iso, &value).group;
        let first = text_at(&g, "2x Ø.5");
        let last = text_at(&g, "THRU ALL");
        assert!(near(last[1], bend[1] + 1.0), "{last:?}");
        assert!(near(first[1], last[1] + LINE_PITCH * H), "{first:?}");
        assert!(near(first[0], bend[0] + 0.5) && near(last[0], bend[0] + 0.5));
        let shoulder = g
            .items
            .iter()
            .find_map(|i| match i {
                Item::Line { a, b, .. } if near(a[1], bend[1]) && near(b[1], bend[1]) => {
                    Some((a[0] - b[0]).abs())
                }
                _ => None,
            })
            .expect("a shoulder");
        assert!(near(shoulder, value.width(H) + 1.0), "{shoulder}");
        // ASME: the first line's middle level with the shoulder, the next
        // below it.
        let g = laid(&d, std::slice::from_ref(&circle), Standard::Asme, &value).group;
        let first = text_at(&g, "2x Ø.5");
        let last = text_at(&g, "THRU ALL");
        assert!(near(first[1] + H / 2.0, bend[1]), "{first:?}");
        assert!(near(last[1], first[1] - LINE_PITCH * H), "{last:?}");
    }
}

#[test]
fn a_replaced_value_of_several_lines_is_written_line_by_line() {
    // Replace Value with a line break in it: each line a text of its own.
    let value = words("SEE NOTE\n4 PLACES");
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.line_offset = Some(10.0);
    let seen = [Seen::Point([0.0, 0.0]), Seen::Point([40.0, 0.0])];
    let g = laid(&d, &seen, Standard::Iso, &value).group;
    let written: Vec<String> = texts(&g).into_iter().map(|(t, _, _)| t).collect();
    assert_eq!(written, ["SEE NOTE", "4 PLACES"]);
    assert!(texts(&g).iter().all(|(t, _, _)| !t.contains('\n')));
}
