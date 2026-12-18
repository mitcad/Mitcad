// SPDX-License-Identifier: MIT
//! A text on a path placed across the curve at four heights (mitcad#5231):
//! `path.valign` puts the baseline, the top, the middle or the bottom of
//! the one row on the curve, on a line, an arc and a circle, with and
//! without `cap_height`, with `fit` and `flip_y`; without it `above`
//! decides as before, and `text.valign` stays ignored on a path.
//!
//! Laid out with box glyphs half an em wide and one high ("II", 2 mm high,
//! the capitals an em high): the ascender 1.25 em and the descender
//! -0.25 em, so with `cap_height` the row is the glyphs' 0 to 2 mm, and
//! without it the ascender's 2.5 mm down to the descender's -0.5 mm.

use super::*;
use crate::geometry::{Curve2, P2};
use crate::kernel::{FontGlyphs, Glyph};
use std::collections::BTreeMap;
use std::f64::consts::PI;

const TOL: f64 = 1e-6;

fn glyphs() -> FontGlyphs {
    let square = vec![
        vec![[0.0, 0.0], [0.5, 0.0]],
        vec![[0.5, 0.0], [0.5, 1.0]],
        vec![[0.5, 1.0], [0.0, 1.0]],
        vec![[0.0, 1.0], [0.0, 0.0]],
    ];
    let glyph = Glyph {
        advance: 0.5,
        contours: vec![square],
    };
    FontGlyphs {
        family: "Box".into(),
        fallback: false,
        ascender: 1.25,
        descender: -0.25,
        cap_height: 1.0,
        line_spacing: 1.5,
        glyphs: vec![glyph.clone(), glyph],
    }
}

/// The text "II", 2 mm high, on the curve `c1`; `extra` (the path, the
/// alignment, `cap_height` and the flips) is merged into it.
fn text(extra: serde_json::Value) -> SketchText {
    let mut json = serde_json::json!({
        "id": "t1", "text": "II", "at": [0.0, 0.0], "height": 2.0
    });
    for (key, value) in extra.as_object().unwrap() {
        json[key] = value.clone();
    }
    serde_json::from_value(json).unwrap()
}

/// The corners of the two glyphs of a text laid out on `curve` as `c1`.
fn corners_of(curve: Curve2, text: &SketchText) -> Vec<P2> {
    let curves = BTreeMap::from([(EntityUid(1), curve)]);
    let outline = text::layout(text, &glyphs(), &BTreeMap::new(), &curves).unwrap();
    let at: Vec<P2> = outline
        .contours
        .iter()
        .flat_map(|c| c.parts.iter())
        .map(|p| match p {
            Curve2::Line { a, .. } => *a,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(at.len(), 8);
    at
}

fn corners(curve: Curve2, extra: serde_json::Value) -> Vec<P2> {
    corners_of(curve, &text(extra))
}

/// A line along the x axis, left to right: its left side is +y.
fn line() -> Curve2 {
    Curve2::Line {
        a: [-10.0, 0.0],
        b: [10.0, 0.0],
    }
}

/// An arc about the origin, radius 10, counter-clockwise from 0 to 180
/// degrees: its left side is towards its center.
fn arc() -> Curve2 {
    Curve2::Arc {
        center: [0.0, 0.0],
        radius: 10.0,
        start: 0.0,
        end: PI,
    }
}

/// Where the glyphs lie across the path (on its left side positive), from
/// their bottom to their top, as worked out by hand for each height and
/// both `cap_height`s (mitcad#5231).
fn across(valign: &str, cap: bool) -> (f64, f64) {
    match (valign, cap) {
        // The baseline on the curve.
        ("baseline", _) => (0.0, 2.0),
        // Hanging from the capitals' top, or from the ascender 2.5 mm.
        ("top", true) => (-2.0, 0.0),
        ("top", false) => (-2.5, -0.5),
        // The middle of 0 and 2 mm, or of 2.5 and -0.5 mm: 1 mm.
        ("middle", _) => (-1.0, 1.0),
        // The baseline, or the descender -0.5 mm, on the curve.
        ("bottom", true) => (0.0, 2.0),
        ("bottom", false) => (0.5, 2.5),
        other => panic!("{other:?}"),
    }
}

/// The lowest and the highest y of the corners.
fn y_range(at: &[P2]) -> (f64, f64) {
    at.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[1]), hi.max(p[1]))
        })
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < TOL && (a.1 - b.1).abs() < TOL
}

const HEIGHTS: [&str; 4] = ["baseline", "top", "middle", "bottom"];

/// On a line each height puts the row's span across the line where it is
/// worked out by hand, with and without `cap_height`; Flip Vertical
/// mirrors the span about the line.
#[test]
fn each_height_on_a_line() {
    for valign in HEIGHTS {
        for cap in [true, false] {
            for flip_y in [false, true] {
                let at = corners(
                    line(),
                    serde_json::json!({
                        "align": "center", "cap_height": cap, "flip_y": flip_y,
                        "path": {"curve": "c1", "valign": valign}
                    }),
                );
                let (lo, hi) = across(valign, cap);
                let wanted = if flip_y { (-hi, -lo) } else { (lo, hi) };
                assert!(
                    near(y_range(&at), wanted),
                    "{valign} cap {cap} flip {flip_y}: {:?}, wanted {wanted:?}: {at:?}",
                    y_range(&at)
                );
                // Centred along the line: the glyphs from -1 to 1 mm.
                let xs: Vec<f64> = at.iter().map(|p| p[0]).collect();
                let (x0, x1) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| {
                    (r.0.min(*x), r.1.max(*x))
                });
                assert!(near((x0, x1), (-1.0, 1.0)), "{valign}: {at:?}");
            }
        }
    }
}

/// On an arc each height puts the glyphs' bottom and top on the radii
/// worked out by hand: the left side of a counter-clockwise arc is towards
/// its center, so a span (lo, hi) across the path lies between the radii
/// 10 - hi and 10 - lo (at their middles; the corners half an advance,
/// 0.5 mm, off them along the tangent). Flip Vertical mirrors it about the
/// arc.
#[test]
fn each_height_on_an_arc() {
    for valign in HEIGHTS {
        for cap in [true, false] {
            for flip_y in [false, true] {
                let at = corners(
                    arc(),
                    serde_json::json!({
                        "align": "center", "cap_height": cap, "flip_y": flip_y,
                        "path": {"curve": "c1", "valign": valign}
                    }),
                );
                let (lo, hi) = across(valign, cap);
                let (lo, hi) = if flip_y { (-hi, -lo) } else { (lo, hi) };
                let radii = [(10.0 - hi).hypot(0.5), (10.0 - lo).hypot(0.5)];
                for p in &at {
                    let r = p[0].hypot(p[1]);
                    assert!(
                        radii.iter().any(|e| (r - e).abs() < TOL),
                        "{valign} cap {cap} flip {flip_y}: {p:?} at {r}, wanted {radii:?}"
                    );
                }
                // Both radii are used: the glyphs span the whole row.
                for e in radii {
                    assert!(
                        at.iter().any(|p| (p[0].hypot(p[1]) - e).abs() < TOL),
                        "{valign} cap {cap} flip {flip_y}: none at {e}: {at:?}"
                    );
                }
            }
        }
    }
}

/// With `fit` the characters spread over the whole line, and the heights
/// place them across it as without.
#[test]
fn each_height_with_fit() {
    for valign in HEIGHTS {
        for cap in [true, false] {
            let at = corners(
                line(),
                serde_json::json!({
                    "cap_height": cap,
                    "path": {"curve": "c1", "valign": valign, "fit": true}
                }),
            );
            assert!(
                near(y_range(&at), across(valign, cap)),
                "{valign} cap {cap}: {at:?}"
            );
            // The two glyphs' middles a quarter and three quarters along
            // the 20 mm line, at -5 and 5 mm.
            let middle = |k: usize| at[4 * k..4 * k + 4].iter().map(|p| p[0]).sum::<f64>() / 4.0;
            assert!((middle(0) + 5.0).abs() < TOL, "{at:?}");
            assert!((middle(1) - 5.0).abs() < TOL, "{at:?}");
        }
    }
}

/// A middle text's outlines are symmetric about a straight path, also on a
/// slanted line, flipped or not, with and without `cap_height`: each
/// corner's mirror image about the line is a corner too, within
/// 0.000 001 mm.
#[test]
fn a_middle_text_is_symmetric_about_a_straight_path() {
    let (a, b) = ([-6.0, -8.0], [6.0, 8.0]);
    let slanted = Curve2::Line { a, b };
    let direction = [0.6, 0.8];
    let mirror = |p: P2| -> P2 {
        let d = [p[0] - a[0], p[1] - a[1]];
        let along = d[0] * direction[0] + d[1] * direction[1];
        let foot = [a[0] + along * direction[0], a[1] + along * direction[1]];
        [2.0 * foot[0] - p[0], 2.0 * foot[1] - p[1]]
    };
    for cap in [true, false] {
        for flip_y in [false, true] {
            let at = corners(
                slanted.clone(),
                serde_json::json!({
                    "align": "center", "cap_height": cap, "flip_y": flip_y,
                    "path": {"curve": "c1", "valign": "middle"}
                }),
            );
            for p in &at {
                let m = mirror(*p);
                assert!(
                    at.iter()
                        .any(|q| (q[0] - m[0]).abs() < 1e-6 && (q[1] - m[1]).abs() < 1e-6),
                    "cap {cap} flip {flip_y}: {p:?} mirrored to {m:?}, not a corner: {at:?}"
                );
            }
        }
    }
}

/// A whole circle runs from its `start_angle`: a middle text straddles the
/// circle there, its glyphs' middles 0.5 and 1.5 mm round from the start.
#[test]
fn a_middle_text_on_a_circle_from_its_start() {
    let circle = Curve2::Circle {
        center: [0.0, 0.0],
        radius: 10.0,
        start: PI / 2.0,
    };
    let at = corners(
        circle,
        serde_json::json!({"cap_height": true, "path": {"curve": "c1", "valign": "middle"}}),
    );
    let radii = [9.0f64.hypot(0.5), 11.0f64.hypot(0.5)];
    for p in &at {
        let r = p[0].hypot(p[1]);
        assert!(radii.iter().any(|e| (r - e).abs() < TOL), "{p:?}: {r}");
    }
    let angle = |k: usize| {
        let four = &at[4 * k..4 * k + 4];
        let x = four.iter().map(|p| p[0]).sum::<f64>() / 4.0;
        let y = four.iter().map(|p| p[1]).sum::<f64>() / 4.0;
        y.atan2(x)
    };
    assert!((angle(0) - (PI / 2.0 + 0.05)).abs() < TOL, "{at:?}");
    assert!((angle(1) - (PI / 2.0 + 0.15)).abs() < TOL, "{at:?}");
}

/// Without `path.valign`, `above` decides as before: `false` hangs the
/// text from its top, as `valign: top` does, `true` (the default) puts its
/// baseline on the curve, as `valign: baseline` does; `text.valign` (a
/// framed text's `top`) is ignored on a path. The outlines are those of
/// before mitcad#5231, worked out by hand.
#[test]
fn old_path_texts_keep_their_outlines() {
    for cap in [true, false] {
        for curve in [line(), arc()] {
            let lay = |mut extra: serde_json::Value| {
                extra["cap_height"] = serde_json::json!(cap);
                extra["align"] = serde_json::json!("center");
                corners(curve.clone(), extra)
            };
            let hanging = lay(serde_json::json!({"path": {"curve": "c1", "above": false}}));
            assert_eq!(
                hanging,
                lay(serde_json::json!({"path": {"curve": "c1", "valign": "top"}}))
            );
            let above = lay(serde_json::json!({"path": {"curve": "c1", "above": true}}));
            assert_eq!(above, lay(serde_json::json!({"path": {"curve": "c1"}})));
            assert_eq!(
                above,
                lay(serde_json::json!({"path": {"curve": "c1", "valign": "baseline"}}))
            );
            assert_eq!(
                above,
                lay(serde_json::json!({"valign": "top", "path": {"curve": "c1", "above": true}}))
            );
            assert_eq!(
                hanging,
                lay(
                    serde_json::json!({"valign": "middle", "path": {"curve": "c1", "above": false}})
                )
            );
        }
        // On the line, where they were before: hanging from the capitals'
        // top or the ascender, or the baseline on the line.
        let at = corners(
            line(),
            serde_json::json!({
                "cap_height": cap, "align": "center",
                "path": {"curve": "c1", "above": false}
            }),
        );
        assert!(near(y_range(&at), across("top", cap)), "{at:?}");
        let at = corners(
            line(),
            serde_json::json!({
                "cap_height": cap, "align": "center", "valign": "top",
                "path": {"curve": "c1", "above": true}
            }),
        );
        assert!(near(y_range(&at), (0.0, 2.0)), "{at:?}");
    }
}

/// `path.valign` is written, and `above` then is not; a path without it
/// is written as before (an imported `above: false` stays).
#[test]
fn the_path_writes_valign_without_above() {
    let path = |json: serde_json::Value| -> TextPath { serde_json::from_value(json).unwrap() };
    let middle = path(serde_json::json!({"curve": "c1", "above": false, "valign": "middle"}));
    assert_eq!(middle.on_curve(), TextVAlign::Middle);
    assert_eq!(
        serde_json::to_value(middle).unwrap(),
        serde_json::json!({"curve": "c1", "valign": "middle"})
    );
    let top = path(serde_json::json!({"curve": "c1", "valign": "top", "fit": true}));
    assert_eq!(top.on_curve(), TextVAlign::Top);
    assert_eq!(
        serde_json::to_value(top).unwrap(),
        serde_json::json!({"curve": "c1", "valign": "top", "fit": true})
    );
    let old = path(serde_json::json!({"curve": "c1", "above": false}));
    assert_eq!(old.on_curve(), TextVAlign::Top);
    assert_eq!(
        serde_json::to_value(old).unwrap(),
        serde_json::json!({"curve": "c1", "above": false})
    );
    let plain = path(serde_json::json!({"curve": "c1"}));
    assert_eq!(plain.on_curve(), TextVAlign::Baseline);
    assert_eq!(
        serde_json::to_value(plain).unwrap(),
        serde_json::json!({"curve": "c1"})
    );
    // An unknown field is still refused.
    assert!(
        serde_json::from_value::<TextPath>(serde_json::json!({"curve": "c1", "side": 1})).is_err()
    );
}
