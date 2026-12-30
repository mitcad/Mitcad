// SPDX-License-Identifier: MIT
//! A dimension's inspection outline (mitcad#7749): one capsule around all
//! of its value's texts, under ISO and ASME, of the five dimension types;
//! clear of the dimension line, the arrows and the extension lines wherever
//! the value was moved, however short the dimension is; a drag starts from
//! where it is drawn; the PDF, the SVG, the DXF and the DWG draw it once.

use super::super::*;
use super::CORNER;
use crate::sheet::Sheet;
use crate::{dwg, dxf, pdf, svg};

fn value(main: &str, stack: Option<(&str, &str)>, after: &str) -> ValueText {
    ValueText {
        main: main.to_owned(),
        upper: stack.map(|s| s.0.to_owned()),
        lower: stack.map(|s| s.1.to_owned()),
        after: after.to_owned(),
        ..ValueText::default()
    }
}

/// The reported value with its deviations, a plain one, limits, a fit with
/// its deviations in brackets, and texts of its own on several lines.
fn values() -> Vec<ValueText> {
    vec![
        value("159.337", Some(("+0.1", "-0.1")), ""),
        value("8", None, ""),
        value("", Some(("159.437", "159.237")), ""),
        ValueText {
            brackets: true,
            ..value("Ø20 H7", Some(("+0.021", "0")), "")
        },
        value("2x\n159.337", Some(("+0.1", "-0.1")), "TYP\nBOTH SIDES"),
    ]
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

fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

/// A group's outline (its round ends' middles and radius), and the group
/// without it.
#[track_caller]
fn outline_of(group: &Group, what: &str) -> (P2, P2, f64, Group) {
    let last = group
        .items
        .iter()
        .rposition(|i| matches!(i, Item::Text { .. }))
        .unwrap_or_else(|| panic!("{what}: no text"));
    let from = last + 1;
    // Its straight sides, unless it is a circle, and its round ends.
    let count = match group.items.get(from) {
        Some(Item::Line { .. }) => 4,
        _ => 2,
    };
    let mut rest = group.clone();
    let own: Vec<Item> = rest.items.splice(from..from + count, []).collect();
    match &own[count - 2..] {
        [
            Item::Arc {
                center: p,
                radius: r,
                ..
            },
            Item::Arc {
                center: q,
                radius: s,
                ..
            },
        ] => {
            assert!((r - s).abs() < 1e-9, "{what}: {r} {s}");
            (*p, *q, *r, rest)
        }
        other => panic!("{what}: no outline after the texts: {other:?}"),
    }
}

/// How far the segments from `a` to `b` and from `p` to `q` are apart.
fn apart(a: P2, b: P2, p: P2, q: P2) -> f64 {
    let side = |a: P2, b: P2, x: P2| vec2::cross(sub2(b, a), sub2(x, a));
    if side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0 {
        return 0.0;
    }
    [
        segment_distance(a, p, q),
        segment_distance(b, p, q),
        segment_distance(p, a, b),
        segment_distance(q, a, b),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// The outline goes around every text of the group with clearance, keeps
/// the text gap from everything else it draws and is within its box.
#[track_caller]
fn check(laid: &Laid, h: f64, what: &str) {
    let (p, q, r, rest) = outline_of(&laid.group, what);
    for item in &rest.items {
        let Item::Text {
            at,
            height,
            angle,
            text,
            ..
        } = item
        else {
            continue;
        };
        let along = [angle.cos(), angle.sin()];
        let up = [-angle.sin(), angle.cos()];
        let width = text_width(text, *height);
        for (x, y) in [(0.0, 0.0), (width, 0.0), (0.0, *height), (width, *height)] {
            let corner = add2(*at, add2(mul2(along, x), mul2(up, y)));
            let d = segment_distance(corner, p, q);
            assert!(d <= r - CORNER * h + 1e-6, "{what}: {text} at {d} of {r}");
        }
        // Turned as the text reads.
        assert!(vec2::cross(sub2(p, q), along).abs() < 1e-6, "{what}");
    }
    for [a, b] in strokes(&rest) {
        let d = apart(a, b, p, q) - r;
        assert!(d >= TEXT_GAP - 0.05, "{what}: {d} off {a:?} {b:?}");
    }
    let Bounds { min, max } = laid.bounds;
    for c in [p, q] {
        for k in 0..2 {
            assert!(min[k] <= c[k] - r + 1e-9 && c[k] + r <= max[k] + 1e-9);
        }
    }
}

/// Dimensions of every type, long and too short for their values, their
/// extension lines from either side.
fn dimensions() -> Vec<(&'static str, ViewAnnotation, Vec<Seen>)> {
    let new = |kind| ViewAnnotation::new(1, kind, Vec::new());
    let mut out = Vec::new();
    for (name, along, to) in [
        ("reported", Along::Horizontal, [159.337, 0.0]),
        ("short", Along::Horizontal, [6.0, 0.0]),
        ("short upright", Along::Vertical, [0.0, 6.0]),
        ("upright", Along::Vertical, [0.0, 60.0]),
        ("slanted", Along::Aligned, [12.0, 9.0]),
    ] {
        for offset in [15.0, -15.0] {
            let mut d = new(AnnotationType::Linear);
            d.along = Some(along);
            d.line_offset = Some(offset);
            let seen = vec![Seen::Point([0.0, 0.0]), Seen::Point(to)];
            out.push((name, d, seen));
        }
    }
    for along in [Along::Horizontal, Along::Vertical] {
        let mut d = new(AnnotationType::Ordinate);
        d.along = Some(along);
        d.line_offset = Some(25.0);
        let seen = vec![Seen::Point([0.0, 0.0]), Seen::Point([12.0, 9.0])];
        out.push(("ordinate", d, seen));
    }
    for degrees in [90.0_f64, 12.0] {
        for radius in [25.0, 60.0] {
            let mut d = new(AnnotationType::Angle);
            d.line_offset = Some(radius);
            let (s, c) = degrees.to_radians().sin_cos();
            let seen = vec![
                Seen::Line([0.0, 0.0], [40.0, 0.0]),
                Seen::Line([0.0, 0.0], [40.0 * c, 40.0 * s]),
            ];
            out.push(("angle", d, seen));
        }
    }
    for kind in [AnnotationType::Radius, AnnotationType::Diameter] {
        for arc in [None, Some((0.0, FRAC_1_SQRT_2))] {
            let circle = Seen::Circle {
                center: [0.0, 0.0],
                radius: 9.0,
                end_on: true,
                across: [1.0, 0.0],
                arc,
            };
            out.push(("end on", new(kind), vec![circle]));
        }
        let axis = Seen::Axis {
            a: [0.0, 0.0],
            b: [30.0, 0.0],
            radius: 5.0,
        };
        out.push(("side on", new(kind), vec![axis]));
    }
    out
}

/// Where a dimension's value is moved to: on an extension line, on an arrow
/// and past the line; around a circle seen end on and into it.
fn places(d: &ViewAnnotation, seen: &[Seen]) -> Vec<Option<P2>> {
    let end_on = matches!(seen[0], Seen::Circle { .. });
    let mut out = vec![None];
    out.extend(match d.kind {
        AnnotationType::Ordinate => vec![Some([6.0, 0.0])],
        _ if end_on => vec![
            Some([12.0, 9.0]),
            Some([-12.0, -9.0]),
            Some([0.0, -20.0]),
            Some([3.0, 2.0]),
        ],
        _ => vec![
            Some([3.0, 0.0]),
            Some([-77.0, 0.0]),
            Some([30.0, 0.0]),
            Some([0.0, -6.0]),
        ],
    });
    out
}

#[test]
fn an_outline_goes_around_the_value_and_clear_of_the_dimension() {
    let map = map();
    for standard in [Standard::Iso, Standard::Asme] {
        for (name, plain, seen) in dimensions() {
            for words in values() {
                for text_offset in places(&plain, &seen) {
                    for arrows in [None, Some(ArrowSide::Inside), Some(ArrowSide::Outside)] {
                        if arrows.is_some() && !plain.kind.takes_arrows() {
                            continue;
                        }
                        let mut d = plain.clone();
                        d.inspection_outline = true;
                        d.text_offset = text_offset;
                        d.arrows = arrows;
                        // The drawing's letters, and larger ones of its own.
                        for h in [3.5, 6.0] {
                            if h > 3.5 && arrows.is_some() {
                                continue;
                            }
                            let what = format!(
                                "{standard:?} {name} {:?} {:?} {text_offset:?} {arrows:?} {h} {:?}",
                                d.kind, d.line_offset, words.main
                            );
                            let frame = frame(&map, standard, h);
                            let laid = lay_out(&d, &seen, &frame, Some(&words), &[])
                                .unwrap_or_else(|e| panic!("{what}: {e}"));
                            check(&laid, h, &what);
                            // Beside its line (ISO), never moved onto what
                            // it measures.
                            if let ([Seen::Point(a), Seen::Point(b)], AnnotationType::Linear) =
                                (seen.as_slice(), d.kind)
                                && standard == Standard::Iso
                                && text_offset.is_none()
                                && h < 4.0
                                && !words.broken()
                            {
                                let (p, q, r, _) = outline_of(&laid.group, &what);
                                let off = apart(map.at(*a), map.at(*b), p, q) - r;
                                assert!(off >= TEXT_GAP, "{what}: {off} off the picks");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_drag_of_an_outlined_value_starts_from_where_it_is_drawn() {
    let map = map();
    for standard in [Standard::Iso, Standard::Asme] {
        let frame = frame(&map, standard, 3.5);
        for (name, plain, seen) in dimensions() {
            // On an extension line: drawn beside it.
            for text_offset in [None, Some([3.0, 0.0])] {
                let mut d = plain.clone();
                d.inspection_outline = true;
                d.text_offset = text_offset;
                let words = &values()[0];
                let drawn = |d: &ViewAnnotation| {
                    let laid = lay_out(d, &seen, &frame, Some(words), &[]).unwrap();
                    let (p, q, ..) = outline_of(&laid.group, name);
                    mid(p, q)
                };
                let before = drawn(&d);
                moved(&mut d, &seen, &frame, Some(words), [0.0, 0.0]);
                let after = drawn(&d);
                assert!(
                    len2(sub2(after, before)) < 1e-4,
                    "{standard:?} {name} {:?} {text_offset:?}: {before:?} {after:?}",
                    d.kind
                );
            }
        }
    }
}

#[test]
fn a_side_on_radius_changes_its_half_only_when_dragged_across_the_axis() {
    let map = map();
    let words = &values()[0];
    for standard in [Standard::Iso, Standard::Asme] {
        let frame = frame(&map, standard, 3.5);
        for (b, across) in [([30.0, 0.0], [0.0, 1.0]), ([0.0, 30.0], [-1.0, 0.0])] {
            let axis = Seen::Axis {
                a: [0.0, 0.0],
                b,
                radius: 5.0,
            };
            let seen = [axis];
            for other_half in [false, true] {
                // Its line beyond either end of the face, its value in the
                // middle, or on the extension line at the rim or the axis.
                for line_offset in [None, Some(-25.0)] {
                    for text_offset in [None, Some([2.0, 0.0]), Some([-2.0, 0.0])] {
                        let what = format!(
                            "{standard:?} {b:?} {other_half} {line_offset:?} {text_offset:?}"
                        );
                        let mut d = ViewAnnotation::new(1, AnnotationType::Radius, Vec::new());
                        d.inspection_outline = true;
                        d.other_half = other_half;
                        d.line_offset = line_offset;
                        d.text_offset = text_offset;
                        let drawn = |d: &ViewAnnotation| {
                            let laid = lay_out(d, &seen, &frame, Some(words), &[]).unwrap();
                            check(&laid, 3.5, &what);
                            let (p, q, ..) = outline_of(&laid.group, &what);
                            mid(p, q)
                        };
                        let before = drawn(&d);
                        // Its line alone, farther out: the value goes along.
                        let out = if line_offset.is_none() { 4.0 } else { -4.0 };
                        let delta = mul2(perp(across), out);
                        moved(&mut d, &seen, &frame, Some(words), delta);
                        assert_eq!(d.other_half, other_half, "{what}");
                        let after = sub2(drawn(&d), delta);
                        assert!(
                            len2(sub2(after, before)) < 1e-4,
                            "{what}: {before:?} {after:?}"
                        );
                        // Across the axis: the other half.
                        let over = mul2(across, if other_half { 90.0 } else { -90.0 });
                        moved(&mut d, &seen, &frame, Some(words), over);
                        assert_eq!(d.other_half, !other_half, "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn every_file_draws_the_outline_of_the_sheet_once() {
    let map = map();
    let words = &values()[0];
    let sheet = |outlined: bool| {
        let (_, mut d, seen) = dimensions().swap_remove(0);
        d.inspection_outline = outlined;
        let laid = lay_out(
            &d,
            &seen,
            &frame(&map, Standard::Iso, 3.5),
            Some(words),
            &[],
        );
        Sheet {
            width: 420.0,
            height: 297.0,
            title: "Outline".to_owned(),
            groups: vec![laid.unwrap().group],
            widths: Default::default(),
        }
    };
    let (with, without) = (sheet(true), sheet(false));
    let (p, q, r, _) = outline_of(&with.groups[0], "the sheet");
    // The DXF's and the DWG's (read back): its two round ends where the
    // sheet has them.
    let ends = |drawing: &mitcad_dxf::Drawing| -> Vec<(P2, f64)> {
        let mut out: Vec<(P2, f64)> = drawing
            .entities
            .iter()
            .filter_map(|e| match &e.geometry {
                mitcad_dxf::Geometry::Arc { center, radius, .. } => {
                    Some(([center.x, center.y], *radius))
                }
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| b.0[0].total_cmp(&a.0[0]));
        out
    };
    let file = |s: &Sheet| {
        let read = mitcad_dwg::read(&dwg::write(s).unwrap()).unwrap();
        mitcad_dwg::flat::drawing(&read)
    };
    for drawing in [dxf::drawing(&with), file(&with)] {
        let found = ends(&drawing);
        assert_eq!(found.len(), 2, "{found:?}");
        for ((c, radius), want) in found.iter().zip([p, q]) {
            assert!(len2(sub2(*c, want)) < 1e-6 && (radius - r).abs() < 1e-6);
        }
    }
    assert!(ends(&dxf::drawing(&without)).is_empty());
    // The SVG's arcs: the two round ends.
    let arcs = |s: &Sheet| svg::write(s).matches(" A").count();
    assert_eq!(arcs(&with), arcs(&without) + 2);
    // The PDF draws more than without it.
    let size = |s: &Sheet| pdf::write(std::slice::from_ref(s), "Outline").len();
    assert!(size(&with) > size(&without));
}
