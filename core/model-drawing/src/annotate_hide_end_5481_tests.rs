// SPDX-License-Identifier: MIT
//! A dimension with one end hidden (mitcad#5481, GitHub #1748): a linear
//! (horizontal, vertical, aligned), a diameter (seen from the side and end
//! on) and a radius seen from the side draw neither the hidden end's arrow
//! nor its extension line, their line running from the other arrow to the
//! value and 2 mm past it, the value where it was; under ISO and ASME,
//! with the arrows inside and outside. Their ends are named as the sheet
//! shows them. What takes no hidden end is refused one; a radius seen end
//! on draws as before.

use super::*;

/// View (0, 0) at sheet (100, 100), 1:1.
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

/// The arrows: each one's tip and its base's middle.
fn arrows(g: &Group) -> Vec<(P2, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Fill { points } if points.len() == 3 => {
                Some((points[0], mid(points[1], points[2])))
            }
            _ => None,
        })
        .collect()
}

/// The lines' ends.
fn line_ends(g: &Group) -> Vec<P2> {
    g.items
        .iter()
        .flat_map(|i| match i {
            Item::Line { a, b, .. } => vec![*a, *b],
            _ => Vec::new(),
        })
        .collect()
}

/// The texts, where and what.
fn texts(g: &Group) -> Vec<(P2, String)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { at, text, .. } => Some((*at, text.clone())),
            _ => None,
        })
        .collect()
}

/// A dimension of each kind that hides an end, as its view sees its picks:
/// its name, kind, picks, direction, value and its ends' names.
struct Case {
    name: &'static str,
    kind: AnnotationType,
    seen: Vec<Seen>,
    along: Option<Along>,
    value: &'static str,
    ends: [&'static str; 2],
}

fn cases() -> Vec<Case> {
    // A circle of 40 mm seen edge on, its rim along the sheet's y.
    let edge_on = Seen::Circle {
        center: [0.0, 0.0],
        radius: 20.0,
        end_on: false,
        across: [0.0, 1.0],
        arc: None,
    };
    vec![
        Case {
            name: "horizontal",
            kind: AnnotationType::Linear,
            seen: vec![
                Seen::Line([0.0, 0.0], [0.0, 20.0]),
                Seen::Line([40.0, 0.0], [40.0, 20.0]),
            ],
            along: Some(Along::Horizontal),
            value: "40",
            ends: ["left", "right"],
        },
        Case {
            name: "vertical",
            kind: AnnotationType::Linear,
            seen: vec![
                Seen::Line([0.0, 0.0], [20.0, 0.0]),
                Seen::Line([0.0, 40.0], [20.0, 40.0]),
            ],
            along: Some(Along::Vertical),
            value: "40",
            ends: ["bottom", "top"],
        },
        Case {
            name: "vertical, picked from the top",
            kind: AnnotationType::Linear,
            seen: vec![
                Seen::Line([0.0, 40.0], [20.0, 40.0]),
                Seen::Line([0.0, 0.0], [20.0, 0.0]),
            ],
            along: Some(Along::Vertical),
            value: "40",
            ends: ["top", "bottom"],
        },
        Case {
            name: "aligned",
            kind: AnnotationType::Linear,
            seen: vec![Seen::Point([0.0, 0.0]), Seen::Point([30.0, 40.0])],
            along: Some(Along::Aligned),
            value: "50",
            ends: ["first", "second"],
        },
        Case {
            name: "diameter from the side",
            kind: AnnotationType::Diameter,
            seen: vec![edge_on],
            along: None,
            value: "Ø40",
            ends: ["bottom", "top"],
        },
        Case {
            name: "radius from the side",
            kind: AnnotationType::Radius,
            seen: vec![edge_on],
            along: None,
            value: "R20",
            ends: ["bottom", "top"],
        },
    ]
}

fn annotation(case: &Case, arrows: ArrowSide, hide: Option<DimensionEnd>) -> ViewAnnotation {
    let mut d = ViewAnnotation::new(1, case.kind, Vec::new());
    d.along = case.along;
    d.line_offset = Some(-15.0);
    // A radius takes no arrow choice: its arrows inside, by their room.
    d.arrows = case.kind.takes_arrows().then_some(arrows);
    d.hide_end = hide;
    d
}

/// Picks of `n` edges, for the checks that count them.
fn picks(n: usize) -> Vec<ViewPick> {
    ["start", "end"][..n]
        .iter()
        .map(|end| {
            serde_json::from_value(serde_json::json!({
                "body": "F2.b0", "edge": format!("E{{F2:{end}|F2:side(c1[c4,c2])}}")
            }))
            .unwrap()
        })
        .collect()
}

fn laid(d: &ViewAnnotation, case: &Case, f: &Frame<'_>) -> Laid {
    lay_out(d, &case.seen, f, Some(&words(case.value)), &[])
        .unwrap_or_else(|e| panic!("{}: {e}", case.name))
}

#[test]
fn a_dimension_with_one_end_hidden_draws_the_other_and_its_line_to_the_value() {
    let map = map();
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        for case in cases() {
            for side in [ArrowSide::Inside, ArrowSide::Outside] {
                // A radius's arrows stay inside; its Outside is its Inside.
                if case.kind == AnnotationType::Radius && side == ArrowSide::Outside {
                    continue;
                }
                let both = laid(&annotation(&case, side, None), &case, &f);
                assert_eq!(both.ends, Some(case.ends), "{}", case.name);
                let feet: Vec<P2> = arrows(&both.group).iter().map(|a| a.0).collect();
                let [fa, fb] = feet[..] else {
                    panic!("{}: two arrows {:?}", case.name, both.group.items)
                };
                let towards = vec2::unit(sub2(fb, fa)).unwrap();
                let length = len2(sub2(fb, fa));
                for hide in [DimensionEnd::First, DimensionEnd::Second] {
                    let what = format!("{}, {standard:?}, {side:?}, {hide:?} hidden", case.name);
                    let half = laid(&annotation(&case, side, Some(hide)), &case, &f);
                    // Its ends named as before.
                    assert_eq!(half.ends, Some(case.ends), "{what}");
                    let (shown, hidden) = match hide {
                        DimensionEnd::First => (fb, fa),
                        DimensionEnd::Second => (fa, fb),
                    };
                    let way = vec2::unit(sub2(hidden, shown)).unwrap();
                    // One arrow, at the end shown, inside or outside as
                    // chosen.
                    let drawn = arrows(&half.group);
                    let [(tip, base)] = drawn[..] else {
                        panic!("{what}: one arrow {:?}", half.group.items)
                    };
                    assert!(near2(tip, shown), "{what}: {tip:?} at {shown:?}");
                    let pointing_in = len2(sub2(base, hidden)) > len2(sub2(tip, hidden));
                    assert_eq!(pointing_in, side == ArrowSide::Outside, "{what}");
                    // An extension line at the end shown and none at the
                    // hidden one: there are lines' ends off the dimension
                    // line, and each lies on the shown end's extension
                    // line.
                    let across = perp(towards);
                    let off: Vec<P2> = line_ends(&half.group)
                        .into_iter()
                        .filter(|p| dot2(sub2(*p, fa), across).abs() > 1e-6)
                        .collect();
                    assert!(
                        !off.is_empty(),
                        "{what}: no extension line at the end shown: {:?}",
                        half.group.items
                    );
                    for p in off {
                        assert!(
                            dot2(sub2(p, shown), towards).abs() < 1e-6,
                            "{what}: {p:?} off the shown extension line: {:?}",
                            half.group.items
                        );
                    }
                    // The line from the arrow to the value and 2 mm past
                    // it: its letters' half width (ISO, along the line), or
                    // its box's reach and the gap around it (ASME).
                    let h = DIMENSION_TEXT;
                    let value = words(case.value);
                    let reach = if standard.unidirectional() {
                        let (half_box, _) = value.half_box(h);
                        reach_along(way, half_box) + TEXT_GAP
                    } else {
                        value.width(h) / 2.0
                    };
                    let farthest = line_ends(&half.group)
                        .iter()
                        .map(|p| dot2(sub2(*p, shown), way))
                        .fold(f64::NEG_INFINITY, f64::max);
                    let expected = length / 2.0 + reach + HALF_RUN_ON;
                    assert!(
                        (farthest - expected).abs() < 1e-6,
                        "{what}: the line ends {farthest} along, not {expected}"
                    );
                    assert!(farthest < length, "{what}: it reaches the hidden end");
                    // The value where it was, the whole measure.
                    assert_eq!(texts(&half.group), texts(&both.group), "{what}");
                }
            }
        }
    }
}

#[test]
fn a_diameter_seen_end_on_hides_either_end() {
    let map = map();
    let circle = Seen::Circle {
        center: [0.0, 0.0],
        radius: 10.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    };
    let c = [100.0, 100.0];
    for standard in [Standard::Iso, Standard::Asme] {
        let f = frame(&map, standard);
        // Its text outside, up and right (as placed by itself), and
        // inside the circle.
        for shift in [None, Some([4.0, 2.0])] {
            for side in [ArrowSide::Inside, ArrowSide::Outside] {
                let mut d = ViewAnnotation::new(1, AnnotationType::Diameter, Vec::new());
                d.text_offset = shift;
                d.arrows = Some(side);
                let value = Some(words("Ø20"));
                let both = lay_out(&d, &[circle], &f, value.as_ref(), &[]).unwrap();
                assert_eq!(both.ends, Some(["first", "second"]));
                assert_eq!(arrows(&both.group).len(), 2);
                let toward = vec2::unit(shift.unwrap_or([1.0, 1.0])).unwrap();
                let rim = add2(c, mul2(toward, 10.0));
                let opposite = sub2(c, mul2(toward, 10.0));
                for hide in [DimensionEnd::First, DimensionEnd::Second] {
                    let what = format!("{standard:?}, text {shift:?}, {side:?}, {hide:?} hidden");
                    d.hide_end = Some(hide);
                    let half = lay_out(&d, &[circle], &f, value.as_ref(), &[]).unwrap();
                    assert_eq!(half.ends, Some(["first", "second"]), "{what}");
                    let drawn = arrows(&half.group);
                    let [(tip, base)] = drawn[..] else {
                        panic!("{what}: one arrow {:?}", half.group.items)
                    };
                    let shown = if hide == DimensionEnd::First {
                        rim
                    } else {
                        opposite
                    };
                    assert!(near2(tip, shown), "{what}: {tip:?} at {shown:?}");
                    let pointing_in = len2(sub2(base, c)) > len2(sub2(tip, c));
                    assert_eq!(pointing_in, side == ArrowSide::Outside, "{what}");
                    // Its line across stops 2 mm past the centre, unless it
                    // leads on to the text outside.
                    let along: Vec<f64> = line_ends(&half.group)
                        .iter()
                        .map(|p| dot2(sub2(*p, c), toward))
                        .collect();
                    match hide {
                        DimensionEnd::First => {
                            let nearest = along.iter().copied().fold(f64::INFINITY, f64::min);
                            assert!(near(nearest, -HALF_RUN_ON), "{what}: {along:?}");
                        }
                        DimensionEnd::Second if shift.is_some() => {
                            let farthest = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                            assert!(near(farthest, HALF_RUN_ON), "{what}: {along:?}");
                        }
                        DimensionEnd::Second => {
                            assert!(along.iter().any(|t| near(*t, 10.0)), "{what}: {along:?}");
                        }
                    }
                    assert_eq!(texts(&half.group), texts(&both.group), "{what}");
                }
            }
        }
    }
}

#[test]
fn a_radius_seen_end_on_and_an_angle_draw_as_before() {
    // Neither takes a hidden end in its drawing: as without it.
    let map = map();
    let f = frame(&map, Standard::Iso);
    let circle = Seen::Circle {
        center: [0.0, 0.0],
        radius: 10.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    };
    let mut r = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
    let plain = lay_out(&r, &[circle], &f, Some(&words("R10")), &[]).unwrap();
    assert_eq!(plain.ends, None);
    r.hide_end = Some(DimensionEnd::First);
    let hidden = lay_out(&r, &[circle], &f, Some(&words("R10")), &[]).unwrap();
    assert_eq!(plain.group.items, hidden.group.items);
    assert_eq!(hidden.ends, None);
    let edges = [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([0.0, 0.0], [0.0, 30.0]),
    ];
    let mut a = ViewAnnotation::new(2, AnnotationType::Angle, Vec::new());
    let plain = lay_out(&a, &edges, &f, Some(&words("90°")), &[]).unwrap();
    a.hide_end = Some(DimensionEnd::Second);
    let hidden = lay_out(&a, &edges, &f, Some(&words("90°")), &[]).unwrap();
    assert_eq!(plain.group.items, hidden.group.items);
    assert_eq!(plain.ends, None);
}

#[test]
fn what_takes_no_hidden_end_is_refused_one() {
    for kind in [
        AnnotationType::Angle,
        AnnotationType::Ordinate,
        AnnotationType::CenterMark,
        AnnotationType::Note,
        AnnotationType::HoleCallout,
    ] {
        let mut d = ViewAnnotation::new(1, kind, Vec::new());
        d.hide_end = Some(DimensionEnd::First);
        let why = d.check().expect_err("refused");
        assert_eq!(why, format!("annotation 1: {HIDE_END_TAKEN}"), "{kind:?}");
    }
    for (kind, n) in [
        (AnnotationType::Linear, 2),
        (AnnotationType::Diameter, 1),
        (AnnotationType::Radius, 1),
    ] {
        let mut d = ViewAnnotation::new(1, kind, picks(n));
        if kind == AnnotationType::Linear {
            d.along = Some(Along::Horizontal);
        }
        d.hide_end = Some(DimensionEnd::Second);
        assert_eq!(d.check(), Ok(()), "{kind:?}");
        let json = serde_json::to_value(&d).unwrap();
        assert_eq!(json["hide_end"], "second");
    }
}

#[test]
fn the_ends_are_named_as_the_sheet_shows_them() {
    assert_eq!(end_names([0.0, 0.0], [10.0, 0.0]), ["left", "right"]);
    assert_eq!(end_names([10.0, 0.0], [0.0, 0.0]), ["right", "left"]);
    assert_eq!(end_names([0.0, 10.0], [0.0, 0.0]), ["top", "bottom"]);
    assert_eq!(end_names([0.0, 0.0], [0.0, 10.0]), ["bottom", "top"]);
    assert_eq!(end_names([0.0, 0.0], [10.0, 10.0]), ["first", "second"]);
    assert_eq!(end_names([0.0, 0.0], [0.0, 0.0]), ["first", "second"]);
    // A line turned a hundredth of a degree is still level.
    let a = 0.01_f64.to_radians();
    assert_eq!(
        end_names([0.0, 0.0], [10.0 * a.cos(), 10.0 * a.sin()]),
        ["left", "right"]
    );
}
