// SPDX-License-Identifier: MIT
//! Weld symbols laid out (mitcad#2350): each basic symbol on its side of
//! the reference line by ISO 2553 and by AWS A2.4, the identification line,
//! sizes and lengths written by each standard, the supplementary symbols
//! and the tail, a line running left, staggered welds (ISO 2553's mark,
//! mitcad#2379); and the checks of what a symbol keeps.

use super::*;
use crate::annotate::{
    AnnotationType, ViewAnnotation, WeldContour, WeldFinish, WeldKind, WeldSide, WeldSymbol,
};

const H: f64 = 3.5;
const TIP: P2 = [90.0, 90.0];
const KNEE: P2 = [100.0, 100.0];

fn drawn(weld: &WeldSymbol, standard: Standard) -> Group {
    let mut g = Group::new("weld-symbol");
    weld_symbol(
        &mut g,
        TIP,
        KNEE,
        weld,
        standard,
        DecimalSeparator::Point,
        H,
    );
    g
}

fn side(kind: WeldKind) -> WeldSide {
    WeldSide::new(kind)
}

fn sized(kind: WeldKind, size: f64) -> WeldSide {
    WeldSide {
        size: Some(size),
        ..WeldSide::new(kind)
    }
}

fn texts(g: &Group) -> Vec<String> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn level(a: P2, b: P2, y: f64) -> bool {
    (a[1] - y).abs() < 1e-9 && (b[1] - y).abs() < 1e-9
}

/// The reference line: the thin level line through the knee from it.
fn reference(g: &Group) -> (P2, P2) {
    g.items
        .iter()
        .find_map(|i| match i {
            Item::Line {
                pen: Pen::Thin,
                a,
                b,
            } if level(*a, *b, KNEE[1]) && *a != TIP => Some((*a, *b)),
            _ => None,
        })
        .expect("a reference line")
}

/// The dashed identification line, if drawn.
fn identification(g: &Group) -> Option<(P2, P2)> {
    g.items.iter().find_map(|i| match i {
        Item::Line {
            pen: Pen::Hidden,
            a,
            b,
        } => Some((*a, *b)),
        _ => None,
    })
}

/// The points of the symbol's lines and arcs: every line and arc but the
/// arrow's line, the reference line and the identification line (arcs by
/// their centres and their extreme points).
fn symbol_points(g: &Group) -> Vec<P2> {
    let (ra, rb) = reference(g);
    let mut out = Vec::new();
    for item in &g.items {
        match item {
            Item::Line { pen, a, b } => {
                let arrow_line = *a == TIP || *b == TIP;
                let reference_line = *a == ra && *b == rb;
                if arrow_line || reference_line || *pen == Pen::Hidden {
                    continue;
                }
                out.push(*a);
                out.push(*b);
            }
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                for k in 0..=8 {
                    let t = start + (end - start) * f64::from(k) / 8.0;
                    out.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
                }
            }
            _ => {}
        }
    }
    out
}

fn lines(g: &Group) -> Vec<(P2, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

fn arcs(g: &Group) -> Vec<(P2, f64, f64, f64)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => Some((*center, *radius, *start, *end)),
            _ => None,
        })
        .collect()
}

#[test]
fn iso_puts_the_arrow_side_above_the_line_and_the_other_side_under_the_dashed_line() {
    let weld = WeldSymbol::arrow(sized(WeldKind::Fillet, 5.0));
    let g = drawn(&weld, Standard::Iso);
    let (a, b) = reference(&g);
    assert_eq!(a, KNEE, "the line starts where the arrow's line meets it");
    assert!(b[0] > a[0], "it runs away from the arrow: {a:?} {b:?}");
    let (da, db) = identification(&g).expect("ISO's dashed identification line");
    let dashed = KNEE[1] - IDENTIFICATION_GAP * H;
    assert!(level(da, db, dashed), "{da:?} {db:?}");
    let points = symbol_points(&g);
    assert!(!points.is_empty());
    assert!(
        points.iter().all(|p| p[1] >= KNEE[1] - 1e-9),
        "the arrow side's fillet stands on the line: {points:?}"
    );
    assert!(texts(&g).contains(&"a5".to_owned()), "{:?}", texts(&g));
    // The other side hangs from the dashed line.
    let weld = WeldSymbol {
        other_side: Some(sized(WeldKind::Fillet, 5.0)),
        ..WeldSymbol::default()
    };
    let g = drawn(&weld, Standard::Iso);
    assert!(identification(&g).is_some());
    let points = symbol_points(&g);
    assert!(
        points.iter().all(|p| p[1] <= dashed + 1e-9),
        "the other side's fillet hangs from the dashed line: {points:?}"
    );
}

#[test]
fn a_symmetrical_iso_weld_has_no_identification_line() {
    let weld = WeldSymbol {
        arrow_side: Some(side(WeldKind::V)),
        other_side: Some(side(WeldKind::V)),
        ..WeldSymbol::default()
    };
    let g = drawn(&weld, Standard::Iso);
    assert!(identification(&g).is_none());
    let points = symbol_points(&g);
    assert!(points.iter().any(|p| p[1] > KNEE[1] + 1.0));
    assert!(points.iter().any(|p| p[1] < KNEE[1] - 1.0));
    // Two kinds: the dashed line tells the sides apart.
    let weld = WeldSymbol {
        arrow_side: Some(side(WeldKind::V)),
        other_side: Some(side(WeldKind::BackWeld)),
        ..WeldSymbol::default()
    };
    assert!(identification(&drawn(&weld, Standard::Iso)).is_some());
}

#[test]
fn aws_puts_the_arrow_side_below_and_the_other_side_above_one_line() {
    let weld = WeldSymbol::arrow(sized(WeldKind::Fillet, 6.0));
    let g = drawn(&weld, Standard::Asme);
    assert!(identification(&g).is_none(), "AWS has no dashed line");
    let points = symbol_points(&g);
    assert!(
        points.iter().all(|p| p[1] <= KNEE[1] + 1e-9),
        "the arrow side below: {points:?}"
    );
    // A fillet's leg written bare.
    assert!(texts(&g).contains(&"6".to_owned()), "{:?}", texts(&g));
    let weld = WeldSymbol {
        other_side: Some(side(WeldKind::Fillet)),
        ..WeldSymbol::default()
    };
    let points = symbol_points(&drawn(&weld, Standard::Asme));
    assert!(
        points.iter().all(|p| p[1] >= KNEE[1] - 1e-9),
        "the other side above: {points:?}"
    );
}

#[test]
fn every_basic_symbol_stands_on_its_side_in_its_own_shape() {
    let s = SYMBOL * H;
    let mut shapes: Vec<(WeldKind, Vec<P2>)> = Vec::new();
    for kind in WeldKind::ALL {
        for (standard, up) in [(Standard::Iso, 1.0), (Standard::Asme, -1.0)] {
            let g = drawn(&WeldSymbol::arrow(side(kind)), standard);
            let points = symbol_points(&g);
            assert!(!points.is_empty(), "{kind:?} {standard:?} draws nothing");
            // On the arrow side, within a symbol's height of the line.
            for p in &points {
                let v = (p[1] - KNEE[1]) * up;
                assert!(
                    (-1e-6..=s + 1e-6).contains(&v),
                    "{kind:?} {standard:?}: {p:?} off its side"
                );
            }
            // Mirrored, not otherwise changed, from one standard to the
            // other.
            if standard == Standard::Iso {
                shapes.push((kind, points));
            } else {
                let iso = &shapes.last().unwrap().1;
                assert_eq!(iso.len(), points.len(), "{kind:?}");
                for a in iso {
                    let mirrored = points.iter().any(|b| {
                        (a[0] - b[0]).abs() < 1e-6
                            && ((a[1] - KNEE[1]) + (b[1] - KNEE[1])).abs() < 1e-6
                    });
                    assert!(mirrored, "{kind:?}: {a:?} not mirrored in {points:?}");
                }
            }
        }
    }
    // Each kind its own shape.
    for (i, (a, pa)) in shapes.iter().enumerate() {
        for (b, pb) in &shapes[i + 1..] {
            let same = pa.len() == pb.len()
                && pa
                    .iter()
                    .zip(pb)
                    .all(|(p, q)| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6);
            assert!(!same, "{a:?} and {b:?} are drawn alike");
        }
    }
}

#[test]
fn a_fillet_bevel_and_j_have_their_upright_leg_on_the_left() {
    let s = SYMBOL * H;
    for kind in [WeldKind::Fillet, WeldKind::Bevel, WeldKind::J] {
        let g = drawn(&WeldSymbol::arrow(side(kind)), Standard::Iso);
        let points = symbol_points(&g);
        let leftmost = points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let upright = lines(&g).into_iter().any(|(a, b)| {
            (a[0] - leftmost).abs() < 1e-6
                && (b[0] - leftmost).abs() < 1e-6
                && ((a[1] - b[1]).abs() - s).abs() < 1e-6
        });
        assert!(upright, "{kind:?}: no upright leg at its left");
    }
    // A spot is a whole circle, a back weld half of one.
    let spot = drawn(&WeldSymbol::arrow(side(WeldKind::Spot)), Standard::Iso);
    assert!(
        arcs(&spot)
            .iter()
            .any(|(_, _, a, b)| (b - a - TAU).abs() < 1e-9)
    );
    let back = drawn(&WeldSymbol::arrow(side(WeldKind::BackWeld)), Standard::Iso);
    assert!(
        arcs(&back)
            .iter()
            .any(|(c, _, a, b)| { (b - a - PI).abs() < 1e-9 && (c[1] - KNEE[1]).abs() < 1e-9 })
    );
}

#[test]
fn sizes_and_lengths_are_written_by_each_standard() {
    let fillet = WeldSide {
        size: Some(5.0),
        count: Some(4),
        length: Some(50.0),
        pitch: Some(150.0),
        ..WeldSide::new(WeldKind::Fillet)
    };
    assert_eq!(size_text(&fillet, Standard::Iso), "a5");
    assert_eq!(length_text(&fillet, Standard::Iso), "4×50 (100)");
    assert_eq!(size_text(&fillet, Standard::Asme), "5");
    assert_eq!(length_text(&fillet, Standard::Asme), "50-150 (4)");
    let leg = WeldSide {
        measure: Some(FilletMeasure::Leg),
        size: Some(7.0),
        ..WeldSide::new(WeldKind::Fillet)
    };
    assert_eq!(size_text(&leg, Standard::Iso), "z7");
    // Two different legs (mitcad#6571).
    let legs = WeldSide {
        leg2: Some(4.5),
        ..leg.clone()
    };
    assert_eq!(size_text(&legs, Standard::Iso), "z7×4.5");
    assert_eq!(size_text(&legs, Standard::Asme), "7×4.5");
    let groove = WeldSide {
        size: Some(10.0),
        penetration: Some(8.5),
        ..WeldSide::new(WeldKind::V)
    };
    assert_eq!(size_text(&groove, Standard::Iso), "s8.5");
    assert_eq!(size_text(&groove, Standard::Asme), "10 (8.5)");
    assert_eq!(size_text(&sized(WeldKind::Spot, 6.0), Standard::Iso), "d6");
    assert_eq!(size_text(&sized(WeldKind::Seam, 4.0), Standard::Iso), "c4");
    // Drawn beside the symbol: the size left of it, the length right.
    let g = drawn(&WeldSymbol::arrow(fillet), Standard::Iso);
    let place = |wanted: &str| {
        g.items.iter().find_map(|i| match i {
            Item::Text { text, at, .. } if text == wanted => Some(*at),
            _ => None,
        })
    };
    let (size, length) = (place("a5").unwrap(), place("4×50 (100)").unwrap());
    assert!(size[0] < length[0]);
    let points = symbol_points(&g);
    let (lo, hi) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[0]), hi.max(p[0]))
        });
    assert!(
        size[0] <= lo && length[0] >= hi,
        "{size:?} {length:?} {lo} {hi}"
    );
    let (_, end) = reference(&g);
    assert!(end[0] > length[0], "the line runs under the length");
}

#[test]
fn all_around_field_weld_and_tail_are_drawn_at_the_line_ends() {
    let weld = WeldSymbol {
        all_around: true,
        field: true,
        tail: Some("141".to_owned()),
        ..WeldSymbol::arrow(sized(WeldKind::Fillet, 4.0))
    };
    for standard in [Standard::Iso, Standard::Asme] {
        let g = drawn(&weld, standard);
        // The circle about the knee.
        assert!(
            arcs(&g).iter().any(|(c, r, a, b)| *c == KNEE
                && (r - 0.4 * H).abs() < 1e-9
                && (b - a - TAU).abs() < 1e-9),
            "{standard:?}: no all around circle"
        );
        // The flag above the knee, toward the tail.
        let flag = g.items.iter().find_map(|i| match i {
            Item::Fill { points } if points.iter().all(|p| p[1] > KNEE[1]) => Some(points.clone()),
            _ => None,
        });
        let flag = flag.expect("a field weld's flag");
        assert!(flag.iter().any(|p| p[0] > KNEE[0]));
        // The fork at the far end with the process number beyond it.
        let (_, end) = reference(&g);
        let fork = lines(&g)
            .into_iter()
            .filter(|(a, b)| *a == end && b[0] > end[0])
            .count();
        assert_eq!(fork, 2, "{standard:?}: the tail's fork");
        let tail = g.items.iter().find_map(|i| match i {
            Item::Text { text, at, .. } if text == "141" => Some(*at),
            _ => None,
        });
        assert!(tail.expect("the tail's text")[0] > end[0]);
    }
    // No tail without its text.
    let g = drawn(&WeldSymbol::arrow(side(WeldKind::Fillet)), Standard::Iso);
    let (_, end) = reference(&g);
    assert!(!lines(&g).iter().any(|(a, b)| *a == end && b[0] > end[0]));
}

#[test]
fn a_line_running_left_keeps_its_texts_reading_from_below() {
    let mut g = Group::new("weld-symbol");
    let weld = WeldSymbol {
        tail: Some("ISO 4063-135".to_owned()),
        ..WeldSymbol::arrow(sized(WeldKind::Fillet, 5.0))
    };
    let (tip, knee) = ([120.0, 90.0], [100.0, 100.0]);
    weld_symbol(
        &mut g,
        tip,
        knee,
        &weld,
        Standard::Iso,
        DecimalSeparator::Point,
        H,
    );
    let line = g
        .items
        .iter()
        .find_map(|i| match i {
            Item::Line {
                pen: Pen::Thin,
                a,
                b,
            } if level(*a, *b, knee[1]) => Some((*a, *b)),
            _ => None,
        })
        .unwrap();
    assert_eq!(line.1, knee, "the line ends at the knee, left of it");
    assert!(line.0[0] < knee[0]);
    // The size still left of the symbol, the tail's text left of the
    // fork, every text level.
    for item in &g.items {
        if let Item::Text { angle, .. } = item {
            assert_eq!(*angle, 0.0);
        }
    }
    let tail = g.items.iter().find_map(|i| match i {
        Item::Text {
            text, at, anchor, ..
        } if text == "ISO 4063-135" => Some((*at, *anchor)),
        _ => None,
    });
    let (at, anchor) = tail.unwrap();
    assert!(at[0] < line.0[0]);
    assert_eq!(anchor, Anchor::End);
}

#[test]
fn contours_finishes_and_blended_toes_stand_beyond_the_symbol() {
    let s = SYMBOL * H;
    for contour in [
        WeldContour::Flush,
        WeldContour::Convex,
        WeldContour::Concave,
    ] {
        let weld = WeldSymbol::arrow(WeldSide {
            contour: Some(contour),
            finish: Some(WeldFinish::Grind),
            ..WeldSide::new(WeldKind::V)
        });
        let g = drawn(&weld, Standard::Iso);
        let top = symbol_points(&g)
            .iter()
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(top > KNEE[1] + s, "{contour:?} beyond the symbol: {top}");
        assert!(texts(&g).contains(&"G".to_owned()));
    }
    let weld = WeldSymbol::arrow(WeldSide {
        toes_blended: true,
        ..WeldSide::new(WeldKind::Fillet)
    });
    let plain = arcs(&drawn(
        &WeldSymbol::arrow(side(WeldKind::Fillet)),
        Standard::Iso,
    ))
    .len();
    assert_eq!(arcs(&drawn(&weld, Standard::Iso)).len(), plain + 2);
}

#[test]
fn aws_staggered_welds_offset_the_other_side() {
    let intermittent = WeldSide {
        length: Some(50.0),
        pitch: Some(200.0),
        ..WeldSide::new(WeldKind::Fillet)
    };
    let weld = WeldSymbol {
        arrow_side: Some(intermittent.clone()),
        other_side: Some(intermittent),
        staggered: true,
        ..WeldSymbol::default()
    };
    let g = drawn(&weld, Standard::Asme);
    let points = symbol_points(&g);
    let left_of = |below: bool| {
        points
            .iter()
            .filter(|p| (p[1] < KNEE[1] - 1e-6) == below && (p[1] - KNEE[1]).abs() > 1e-6)
            .map(|p| p[0])
            .fold(f64::INFINITY, f64::min)
    };
    assert!(left_of(false) > left_of(true) + 1.0);
    // AWS A2.4 has no staggered mark: its texts written whole.
    assert_eq!(
        texts(&g).iter().filter(|t| *t == "50-200").count(),
        2,
        "{:?}",
        texts(&g)
    );
}

/// ISO 2553's staggered intermittent weld (mitcad#2379): both sides'
/// symbols in one column, and the staggered mark, a `Z` through the
/// reference line, between each side's `n×l` and its gap `(e)`.
#[test]
fn iso_staggered_welds_draw_the_staggered_mark() {
    let intermittent = WeldSide {
        size: Some(4.0),
        count: Some(3),
        length: Some(50.0),
        pitch: Some(150.0),
        ..WeldSide::new(WeldKind::Fillet)
    };
    let weld = WeldSymbol {
        arrow_side: Some(intermittent.clone()),
        other_side: Some(intermittent.clone()),
        staggered: true,
        ..WeldSymbol::default()
    };
    let g = drawn(&weld, Standard::Iso);
    let all = texts(&g);
    // The gap split off the length: `3×50`, the mark, `(100)`; twice each.
    assert_eq!(all.iter().filter(|t| *t == "3×50").count(), 2, "{all:?}");
    assert_eq!(all.iter().filter(|t| *t == "(100)").count(), 2, "{all:?}");
    assert!(!all.iter().any(|t| t.contains("3×50 (100)")), "{all:?}");
    // A symmetrical weld: no dashed line, the mark spans the texts above
    // and below the one reference line.
    assert!(identification(&g).is_none());
    let s = SYMBOL * H;
    let top = KNEE[1] + 0.5 * s + H / 2.0;
    let bottom = KNEE[1] - 0.5 * s - H / 2.0;
    let width = STAGGER_MARK * H;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let all_lines = lines(&g);
    let bar = |y: f64| {
        all_lines
            .iter()
            .find(|(a, b)| near(a[1], y) && near(b[1], y) && near((b[0] - a[0]).abs(), width))
            .copied()
            .unwrap_or_else(|| panic!("a level bar of the mark at {y}: {all_lines:?}"))
    };
    let (t0, t1) = bar(top);
    let (b0, b1) = bar(bottom);
    let (left, right) = (t0[0].min(t1[0]), t0[0].max(t1[0]));
    assert!(near(b0[0].min(b1[0]), left) && near(b0[0].max(b1[0]), right));
    // Its slant from the top bar's right end to the bottom bar's left
    // end, through the reference line: a `Z`, not an `S`.
    assert!(
        all_lines.iter().any(|(a, b)| {
            let pair = |p: P2, q: P2| {
                near(p[0], right) && near(p[1], top) && near(q[0], left) && near(q[1], bottom)
            };
            pair(*a, *b) || pair(*b, *a)
        }),
        "the mark's slant: {all_lines:?}"
    );
    // Both symbols in one column (no offset), the mark right of the
    // symbols and of the `n×l`, the gaps right of it.
    let points: Vec<P2> = symbol_points(&g)
        .into_iter()
        .filter(|p| p[0] < left - 1e-9)
        .collect();
    let left_of = |below: bool| {
        points
            .iter()
            .filter(|p| (p[1] < KNEE[1]) == below && (p[1] - KNEE[1]).abs() > 1e-6)
            .map(|p| p[0])
            .fold(f64::INFINITY, f64::min)
    };
    assert!((left_of(false) - left_of(true)).abs() < 1e-9);
    for item in &g.items {
        let Item::Text {
            text,
            at,
            anchor,
            height,
            ..
        } = item
        else {
            continue;
        };
        let (from, to) = match anchor {
            Anchor::Start => (at[0], at[0] + text_width(text, *height)),
            Anchor::End => (at[0] - text_width(text, *height), at[0]),
            Anchor::Middle => {
                let w = text_width(text, *height) / 2.0;
                (at[0] - w, at[0] + w)
            }
        };
        match text.as_str() {
            "3×50" => assert!(to < left, "{text} ends before the mark: {to} {left}"),
            "(100)" => assert!(from > right, "{text} starts after the mark: {from} {right}"),
            _ => {}
        }
        // The texts stand within the mark's height.
        if text == "3×50" || text == "(100)" {
            assert!(
                at[1] >= bottom - 1e-9 && at[1] + height <= top + 1e-9,
                "{text} {at:?}"
            );
        }
    }
    let (_, end) = reference(&g);
    assert!(end[0] > right, "the line runs under the mark and the gaps");
    // A line running left keeps the mark (texts read from below).
    let mut left_run = Group::new("weld-symbol");
    weld_symbol(
        &mut left_run,
        [110.0, 90.0],
        KNEE,
        &weld,
        Standard::Iso,
        DecimalSeparator::Point,
        H,
    );
    assert_eq!(texts(&left_run).iter().filter(|t| *t == "(100)").count(), 2);
    // Two kinds of weld (a dashed identification line): the mark reaches
    // to the bottom of the other side's texts under the dashed line.
    let other = WeldSymbol {
        arrow_side: Some(WeldSide {
            symbol: WeldKind::Bevel,
            ..intermittent.clone()
        }),
        other_side: Some(intermittent),
        staggered: true,
        ..WeldSymbol::default()
    };
    let g = drawn(&other, Standard::Iso);
    assert!(identification(&g).is_some());
    let lowest = KNEE[1] - IDENTIFICATION_GAP * H - 0.5 * s - H / 2.0;
    assert!(
        lines(&g)
            .iter()
            .any(|(a, b)| near(a[1], lowest) && near(b[1], lowest)),
        "the mark's bottom bar under the dashed line's texts"
    );
}

#[test]
fn a_weld_symbol_keeps_only_what_it_can_be() {
    let check = |weld: WeldSymbol| {
        let mut a = ViewAnnotation::new(1, AnnotationType::Weld, Vec::new());
        a.weld = Some(weld);
        a.weld.as_ref().unwrap().check()
    };
    assert!(check(WeldSymbol::arrow(side(WeldKind::Fillet))).is_ok());
    let none = check(WeldSymbol::default()).unwrap_err();
    assert!(none.contains("arrow side"), "{none}");
    let pitch = check(WeldSymbol::arrow(WeldSide {
        length: Some(50.0),
        pitch: Some(40.0),
        ..WeldSide::new(WeldKind::Fillet)
    }))
    .unwrap_err();
    assert!(pitch.contains("pitch"), "{pitch}");
    let measure = check(WeldSymbol::arrow(WeldSide {
        measure: Some(FilletMeasure::Leg),
        ..WeldSide::new(WeldKind::V)
    }))
    .unwrap_err();
    assert!(measure.contains("fillet"), "{measure}");
    // A second leg without a first (mitcad#6571).
    let second = check(WeldSymbol::arrow(WeldSide {
        leg2: Some(4.0),
        ..sized(WeldKind::Fillet, 6.0)
    }))
    .unwrap_err();
    assert!(second.contains("second leg"), "{second}");
    let staggered = check(WeldSymbol {
        staggered: true,
        ..WeldSymbol::arrow(side(WeldKind::Fillet))
    })
    .unwrap_err();
    assert!(staggered.contains("both sides"), "{staggered}");
    let size = check(WeldSymbol::arrow(sized(WeldKind::Fillet, -1.0))).unwrap_err();
    assert!(size.contains("more than 0"), "{size}");
    let tail = check(WeldSymbol {
        tail: Some("  ".to_owned()),
        ..WeldSymbol::arrow(side(WeldKind::Fillet))
    })
    .unwrap_err();
    assert!(tail.contains("tail"), "{tail}");
    // Its label.
    let weld = WeldSymbol {
        all_around: true,
        tail: Some("141".to_owned()),
        ..WeldSymbol::arrow(sized(WeldKind::Fillet, 5.0))
    };
    assert_eq!(weld.label(), "fillet a5 (arrow side) / all around / 141");
}

#[test]
fn a_weld_annotation_is_laid_out_on_its_pick() {
    use crate::annotate::{Frame, Seen, lay_out};
    use crate::clip::ViewMap;
    let map = ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]);
    let frame = Frame {
        map: &map,
        view_box: crate::compose::Bounds::empty(),
        text: H,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    let mut annotation = ViewAnnotation::new(7, AnnotationType::Weld, Vec::new());
    annotation.weld = Some(WeldSymbol::arrow(sized(WeldKind::Fillet, 5.0)));
    let seen = [Seen::Line([0.0, 0.0], [40.0, 0.0])];
    annotation.at = Some([20.0, 0.0]);
    let laid = lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
    assert_eq!(laid.group.class, "weld-symbol");
    assert_eq!(laid.group.id.as_deref(), Some("A7"));
    // The arrow on the edge where it was clicked, the line from it to the
    // reference line by the default shift.
    assert!(laid.group.items.iter().any(|i| matches!(i,
        Item::Line { a, b, .. } if *a == [20.0, 0.0]
            && *b == [20.0 + crate::annotate::WELD_SHIFT[0], crate::annotate::WELD_SHIFT[1]])));
    assert!(texts(&laid.group).contains(&"a5".to_owned()));
}

/// A drawing's Decimal Separator (mitcad#4149): with Comma a weld's sizes,
/// lengths and gaps are written with a comma (`s8,5`, `2×12,5 (37,5)`, by
/// AWS A2.4 `10 (8,5)`), ISO 2553's staggered gaps too, through the
/// layout's frame as well; the tail's text stays as typed; with Point as
/// before.
#[test]
fn sizes_and_lengths_take_the_drawings_decimal_separator() {
    use crate::DecimalSeparator::{Comma, Point};
    use crate::annotate::{Frame, Seen, lay_out};
    use crate::clip::ViewMap;
    let groove = WeldSide {
        size: Some(10.0),
        penetration: Some(8.5),
        count: Some(2),
        length: Some(12.5),
        pitch: Some(50.0),
        ..WeldSide::new(WeldKind::V)
    };
    let weld = WeldSymbol {
        tail: Some("ISO 4063-1.5".to_owned()),
        ..WeldSymbol::arrow(groove.clone())
    };
    let written = |weld: &WeldSymbol, standard, separator| {
        let mut g = Group::new("weld-symbol");
        weld_symbol(&mut g, TIP, KNEE, weld, standard, separator, H);
        texts(&g)
    };
    let iso = written(&weld, Standard::Iso, Comma);
    for text in ["s8,5", "2×12,5 (37,5)", "ISO 4063-1.5"] {
        assert!(iso.iter().any(|t| t == text), "{text} in {iso:?}");
    }
    assert!(!iso.iter().any(|t| t == "s8.5"), "{iso:?}");
    let asme = written(&weld, Standard::Asme, Comma);
    assert!(asme.iter().any(|t| t == "10 (8,5)"), "{asme:?}");
    assert!(asme.iter().any(|t| t == "12,5-50 (2)"), "{asme:?}");
    let point = written(&weld, Standard::Iso, Point);
    for text in ["s8.5", "2×12.5 (37.5)", "ISO 4063-1.5"] {
        assert!(point.iter().any(|t| t == text), "{text} in {point:?}");
    }
    // ISO 2553's staggered mark: its `n×l` and its gap each with a comma.
    let fillet = WeldSide {
        symbol: WeldKind::Fillet,
        size: Some(4.5),
        penetration: None,
        ..groove.clone()
    };
    let staggered = WeldSymbol {
        arrow_side: Some(fillet.clone()),
        other_side: Some(fillet),
        staggered: true,
        ..WeldSymbol::default()
    };
    let marked = written(&staggered, Standard::Iso, Comma);
    assert_eq!(
        marked.iter().filter(|t| *t == "a4,5").count(),
        2,
        "{marked:?}"
    );
    assert_eq!(
        marked.iter().filter(|t| *t == "2×12,5").count(),
        2,
        "{marked:?}"
    );
    assert_eq!(
        marked.iter().filter(|t| *t == "(37,5)").count(),
        2,
        "{marked:?}"
    );
    // Laid out as an annotation: the frame's separator.
    let map = ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]);
    let frame = Frame {
        map: &map,
        view_box: crate::compose::Bounds::empty(),
        text: H,
        standard: Standard::Iso,
        separator: Comma,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    let mut annotation = ViewAnnotation::new(8, AnnotationType::Weld, Vec::new());
    annotation.weld = Some(weld);
    annotation.at = Some([20.0, 0.0]);
    let seen = [Seen::Line([0.0, 0.0], [40.0, 0.0])];
    let laid = lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
    assert!(texts(&laid.group).contains(&"s8,5".to_owned()));
}

// --- Bevels with a broad root face, both hands (mitcad#4710) ---------------

/// Each bevel with a broad root face drawn in `g`: which way its sloping
/// branch reaches from its full-height upright (-1 left, 1 right on the
/// sheet), which way from the reference line it stands (1 above, -1
/// below), and how far up the upright the branch leaves it (per symbol
/// height).
fn root_faces(g: &Group) -> Vec<(f64, f64, f64)> {
    let s = SYMBOL * H;
    let thin: Vec<(P2, P2)> = g
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line {
                pen: Pen::Thin,
                a,
                b,
            } if *a != TIP && *b != TIP => Some((*a, *b)),
            _ => None,
        })
        .collect();
    let uprights: Vec<(P2, P2)> = thin
        .iter()
        .copied()
        .filter(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && ((a[1] - b[1]).abs() - s).abs() < 1e-9)
        .collect();
    let mut out = Vec::new();
    for (a, b) in &thin {
        if (a[0] - b[0]).abs() < 1e-9 || (a[1] - b[1]).abs() < 1e-9 {
            continue;
        }
        for (u0, u1) in &uprights {
            let (low, high) = (u0[1].min(u1[1]), u0[1].max(u1[1]));
            for (from, to) in [(a, b), (b, a)] {
                let on =
                    (from[0] - u0[0]).abs() < 1e-9 && from[1] > low + 1e-6 && from[1] < high - 1e-6;
                if !on {
                    continue;
                }
                // The upright's foot is its end on the line it stands on:
                // the end the branch's free end is farther from.
                let away = if to[1] > from[1] { 1.0 } else { -1.0 };
                let foot = if away > 0.0 { low } else { high };
                out.push((
                    (to[0] - from[0]).signum(),
                    away,
                    ((from[1] - foot) / s).abs(),
                ));
            }
        }
    }
    out
}

fn root_face_drawn(weld: &WeldSymbol, standard: Standard, tip: P2) -> Group {
    let mut g = Group::new("weld-symbol");
    weld_symbol(
        &mut g,
        tip,
        KNEE,
        weld,
        standard,
        DecimalSeparator::Point,
        H,
    );
    g
}

#[test]
fn a_bevel_with_a_broad_root_face_keeps_its_hand_on_either_side_and_either_run() {
    let left_run: P2 = [110.0, 90.0];
    for (kind, hand) in [
        (WeldKind::BevelRootFaceLeft, -1.0),
        (WeldKind::BevelRootFaceRight, 1.0),
    ] {
        for standard in [Standard::Iso, Standard::Asme] {
            // ISO 2553: the arrow side above, the other side below; AWS
            // A2.4 the other way round.
            let (arrow_away, other_away) = if standard == Standard::Iso {
                (1.0, -1.0)
            } else {
                (-1.0, 1.0)
            };
            for tip in [TIP, left_run] {
                for (weld, away) in [
                    (WeldSymbol::arrow(side(kind)), arrow_away),
                    (
                        WeldSymbol {
                            other_side: Some(side(kind)),
                            ..WeldSymbol::default()
                        },
                        other_away,
                    ),
                ] {
                    let g = root_face_drawn(&weld, standard, tip);
                    let found = root_faces(&g);
                    assert_eq!(found.len(), 1, "{kind:?} {standard:?} {tip:?}: {found:?}");
                    let (h, a, up) = found[0];
                    assert_eq!(h, hand, "{kind:?} {standard:?} {tip:?}: its hand");
                    assert_eq!(a, away, "{kind:?} {standard:?} {tip:?}: its side");
                    // The root face: the branch leaves the upright partway
                    // up, where the Y's branches leave its stem.
                    assert!((up - 0.4).abs() < 1e-9, "{kind:?}: {up}");
                }
            }
        }
    }
    // Neither is the plain bevel, whose slope begins on the line, nor the
    // Y with its two branches (no full-height upright at all).
    let bevel = root_face_drawn(
        &WeldSymbol::arrow(side(WeldKind::Bevel)),
        Standard::Iso,
        TIP,
    );
    assert!(root_faces(&bevel).is_empty());
    let y = root_face_drawn(&WeldSymbol::arrow(side(WeldKind::Y)), Standard::Iso, TIP);
    assert!(root_faces(&y).is_empty());
}

#[test]
fn equal_hands_are_symmetrical_and_opposite_hands_are_not() {
    let (l, r) = (WeldKind::BevelRootFaceLeft, WeldKind::BevelRootFaceRight);
    let both = |arrow: WeldKind, other: WeldKind| WeldSymbol {
        arrow_side: Some(side(arrow)),
        other_side: Some(side(other)),
        ..WeldSymbol::default()
    };
    // Equal hands: no dashed line, both on the continuous line, each its
    // hand.
    for (kind, hand) in [(l, -1.0), (r, 1.0)] {
        let weld = both(kind, kind);
        assert!(!identification_line(&weld, Standard::Iso));
        let g = drawn(&weld, Standard::Iso);
        assert!(identification(&g).is_none(), "{kind:?}");
        let mut found = root_faces(&g);
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(found.len(), 2, "{kind:?}: {found:?}");
        assert_eq!((found[0].0, found[0].1), (hand, -1.0));
        assert_eq!((found[1].0, found[1].1), (hand, 1.0));
        // Both uprights stand on the continuous line.
        let feet = lines(&g)
            .into_iter()
            .filter(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() > 1e-9)
            .filter(|(a, b)| near_knee(a[1]) || near_knee(b[1]))
            .count();
        assert_eq!(feet, 2, "{kind:?}");
    }
    // Opposite hands: two kinds, the dashed line under the continuous one,
    // each side its own hand.
    for (arrow, other) in [(l, r), (r, l)] {
        let weld = both(arrow, other);
        assert!(identification_line(&weld, Standard::Iso));
        let g = drawn(&weld, Standard::Iso);
        assert!(identification(&g).is_some());
        let hand = |k: WeldKind| if k == l { -1.0 } else { 1.0 };
        let mut found = root_faces(&g);
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].0, found[0].1), (hand(arrow), 1.0));
        assert_eq!((found[1].0, found[1].1), (hand(other), -1.0));
        // AWS A2.4: one line, the arrow side below, the other above.
        let g = drawn(&weld, Standard::Asme);
        assert!(identification(&g).is_none());
        let mut found = root_faces(&g);
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!((found[0].0, found[0].1), (hand(arrow), -1.0));
        assert_eq!((found[1].0, found[1].1), (hand(other), 1.0));
    }
}

fn near_knee(y: f64) -> bool {
    (y - KNEE[1]).abs() < 1e-9
}

#[test]
fn a_bevel_with_a_broad_root_face_is_dimensioned_as_a_groove() {
    for kind in [WeldKind::BevelRootFaceLeft, WeldKind::BevelRootFaceRight] {
        assert!(kind.is_groove());
        let deep = WeldSide {
            penetration: Some(8.0),
            ..sized(kind, 10.0)
        };
        assert_eq!(size_text(&deep, Standard::Iso), "s8");
        assert_eq!(size_text(&deep, Standard::Asme), "10 (8)");
        assert_eq!(size_text(&sized(kind, 10.0), Standard::Iso), "10");
    }
    assert_eq!(WeldKind::BevelRootFaceLeft.key(), "bevel_root_face_left");
    assert_eq!(WeldKind::BevelRootFaceRight.key(), "bevel_root_face_right");
}
