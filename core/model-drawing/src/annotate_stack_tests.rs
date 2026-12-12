// SPDX-License-Identifier: MIT
//! A dimension's stacked tolerance (mitcad#4100, GitHub #1405): of a
//! Deviation or Limits tolerance, the upper value stands above the lower
//! one with a gap between them, under ASME and under ISO; the stack is
//! centred on the value's letters, a reference tolerance's brackets hold
//! both values, and the dimension line and a shoulder stay clear of the
//! lower value. A ± tolerance, a fit code and a value without a tolerance
//! are written on one line as before.

use super::*;

const H: f64 = DIMENSION_TEXT;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn stacked(main: &str, upper: &str, lower: &str) -> ValueText {
    ValueText {
        text: [main, upper, lower]
            .iter()
            .filter(|t| !t.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" "),
        main: main.to_owned(),
        upper: Some(upper.to_owned()),
        lower: Some(lower.to_owned()),
        ..ValueText::default()
    }
}

fn words(text: &str) -> ValueText {
    ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    }
}

/// A text written in a group: its baseline's start, its height and its
/// angle.
fn written(g: &Group, w: &str) -> (P2, f64, f64) {
    g.items
        .iter()
        .find_map(|i| match i {
            Item::Text {
                at,
                height,
                angle,
                text,
                ..
            } if text == w => Some((*at, *height, *angle)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {w}: {:?}", g.items))
}

/// How far a text's baseline and its letters' top lie along its own up.
fn foot_and_top(g: &Group, w: &str) -> (f64, f64) {
    let (at, height, angle) = written(g, w);
    let up = [-angle.sin(), angle.cos()];
    let foot = dot2(at, up);
    (foot, foot + height)
}

/// The reporter's dimensions: a linear one of 175 and a radius of 9 of a
/// circle seen end on, the radius's text out to the right at (112, 109).
fn dimension(kind: AnnotationType) -> (ViewAnnotation, Vec<Seen>) {
    let mut d = ViewAnnotation::new(1, kind, Vec::new());
    if kind == AnnotationType::Linear {
        d.line_offset = Some(10.0);
        (d, vec![Seen::Point([0.0, 0.0]), Seen::Point([175.0, 0.0])])
    } else {
        d.text_offset = Some([12.0, 9.0]);
        let circle = Seen::Circle {
            center: [0.0, 0.0],
            radius: 9.0,
            end_on: true,
            across: [1.0, 0.0],
            arc: None,
        };
        (d, vec![circle])
    }
}

fn laid(kind: AnnotationType, standard: Standard, value: &ValueText) -> Group {
    let map = map();
    let frame = Frame {
        map: &map,
        view_box: Bounds::empty(),
        text: H,
        standard,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    let (d, seen) = dimension(kind);
    lay_out(&d, &seen, &frame, Some(value), &[])
        .unwrap_or_else(|e| panic!("{kind:?} {standard:?}: {e}"))
        .group
}

/// Deviation and Limits of both of the reporter's dimensions.
fn cases() -> Vec<(AnnotationType, ValueText)> {
    vec![
        (AnnotationType::Linear, stacked("175", "+0.1", "-0.1")),
        (AnnotationType::Linear, stacked("", "175.1", "174.9")),
        (AnnotationType::Radius, stacked("R9", "+0.1", "-0.1")),
        (AnnotationType::Radius, stacked("R", "9.1", "8.9")),
    ]
}

#[test]
fn a_stacked_tolerance_stands_upper_over_lower_with_a_gap_under_both_standards() {
    let small = H * STACK;
    for standard in [Standard::Asme, Standard::Iso] {
        for (kind, value) in cases() {
            let g = laid(kind, standard, &value);
            let upper = value.upper.as_deref().unwrap();
            let lower = value.lower.as_deref().unwrap();
            let (upper_foot, upper_top) = foot_and_top(&g, upper);
            let (lower_foot, lower_top) = foot_and_top(&g, lower);
            let what = format!("{kind:?} {standard:?} {}", value.text);
            // Both the stacked letters' height, written the same way.
            assert!(near(upper_top - upper_foot, small), "{what}");
            assert!(near(lower_top - lower_foot, small), "{what}");
            assert!(near(written(&g, upper).2, written(&g, lower).2), "{what}");
            // The lower value's top the gap below the upper's baseline.
            assert!(
                near(upper_foot - lower_top, STACK_GAP * small),
                "{what}: lower top {lower_top}, upper baseline {upper_foot}"
            );
            // Side by side along the line: both start at the same place.
            let (a, _, angle) = written(&g, upper);
            let (b, _, _) = written(&g, lower);
            let along = [angle.cos(), angle.sin()];
            assert!(near(dot2(a, along), dot2(b, along)), "{what}");
            // Centred on the value's letters.
            if !value.main.is_empty() {
                let (main_foot, main_top) = foot_and_top(&g, &value.main);
                assert!(
                    near((lower_foot + upper_top) / 2.0, (main_foot + main_top) / 2.0),
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn the_value_reaches_as_far_as_its_stack_and_its_brackets_hold_both_values() {
    let small = H * STACK;
    let (low, high) = stack_baselines(H);
    let value = stacked("175", "+0.1", "-0.1");
    assert_eq!(value.rise(H), (low, high + small));
    assert!(low < 0.0 && high + small > H);
    // A fit's deviations in brackets: each bracket from the lower value's
    // foot to the upper value's top.
    let fit = ValueText {
        brackets: true,
        ..stacked("Ø20 H7", "+0.021", "0")
    };
    let parts = fit.line_parts(H);
    let part = |w: &str| {
        parts
            .iter()
            .find(|(_, _, t, _)| t == w)
            .cloned()
            .unwrap_or_else(|| panic!("no {w}: {parts:?}"))
    };
    let (_, upper_y, _, upper_size) = part("+0.021");
    let (_, lower_y, _, _) = part("0");
    for bracket in ["(", ")"] {
        let (_, y, _, size) = part(bracket);
        assert!(near(y, lower_y), "{bracket} {y}");
        assert!(near(y + size, upper_y + upper_size), "{bracket} {size}");
    }
    // The brackets around the stack, along the line.
    let (open, _, _, _) = part("(");
    let (upper_x, _, _, _) = part("+0.021");
    let (close, _, _, _) = part(")");
    assert!(open < upper_x && upper_x < close);
    assert!(near(fit.width(H), parts_width(&parts)));
}

#[test]
fn the_dimension_line_and_the_shoulder_clear_the_lower_value_under_iso() {
    for (kind, value) in cases() {
        let g = laid(kind, Standard::Iso, &value);
        let lower = value.lower.as_deref().unwrap();
        let (lower_foot, _) = foot_and_top(&g, lower);
        if kind == AnnotationType::Linear {
            // The dimension line at y 110, the lower value's foot the text
            // gap above it, as one line's foot would be.
            let line = g
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Line { a, b, .. } if near(a[1], b[1]) && (a[0] - b[0]).abs() > 100.0 => {
                        Some(a[1])
                    }
                    _ => None,
                })
                .expect("a dimension line");
            assert!(near(line, 110.0), "{line}");
            assert!(near(lower_foot - line, TEXT_GAP), "{lower_foot}");
            let one = laid(kind, Standard::Iso, &words("175"));
            let (one_foot, _) = foot_and_top(&one, "175");
            assert!(near(lower_foot, one_foot), "{lower_foot} {one_foot}");
        } else {
            // The shoulder at y 109, the lower value's foot 1 mm above it,
            // as one line's foot would be.
            assert!(near(lower_foot, 109.0 + 1.0), "{lower_foot}");
        }
    }
}

#[test]
fn a_plus_minus_tolerance_a_fit_code_and_a_plain_value_stay_on_one_line() {
    for text in ["175", "175 ±0.1", "Ø20 H7"] {
        let value = words(text);
        assert_eq!(value.rise(H), (0.0, H), "{text}");
        assert_eq!(value.line_parts(H), [(0.0, 0.0, text.to_owned(), H)]);
        // Under ISO its baseline the text gap above the dimension line.
        let g = laid(AnnotationType::Linear, Standard::Iso, &value);
        let (foot, top) = foot_and_top(&g, text);
        assert!(near(foot, 110.0 + TEXT_GAP), "{text}: {foot}");
        assert!(near(top - foot, H), "{text}");
    }
}
