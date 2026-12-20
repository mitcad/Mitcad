// SPDX-License-Identifier: MIT
//! Edit Text's Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
//! (mitcad#5708), beside the wrap tests of mitcad#2029: the line spacing
//! sets the distance between baselines, the width scale the glyphs' and
//! advances' widths (and so the wrap), the margin keeps the lines inside
//! the frame less it, Fit to Frame makes a text that would not fit smaller
//! and never larger; a text without them is laid out and saved as before;
//! an angle dimension on a side of a text's frame turns the frame.

use std::collections::BTreeMap;

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{Curve2, P2, dot, norm, sub};
use crate::ids::FeatureUid;
use crate::kernel::{FontGlyphs, Glyph};
use crate::parameters::Parameters;
use crate::text;
use crate::text_numbers::TextNumberKind;
use crate::values::ValueInput;
use crate::{ConstraintKind, DimensionKind, EntityKind, EntityUid, Ref, SketchText};

/// A box glyph half an em wide and one high for every character but the
/// space, which has no outline; the ascender 1.25 em, the descender
/// -0.25 em, the line spacing 1.5 em (as the mitcad#2029 tests).
fn glyphs(text: &str) -> FontGlyphs {
    let square = vec![
        vec![[0.0, 0.0], [0.5, 0.0]],
        vec![[0.5, 0.0], [0.5, 1.0]],
        vec![[0.5, 1.0], [0.0, 1.0]],
        vec![[0.0, 1.0], [0.0, 0.0]],
    ];
    FontGlyphs {
        family: "Box".into(),
        fallback: false,
        ascender: 1.25,
        descender: -0.25,
        cap_height: 1.0,
        line_spacing: 1.5,
        glyphs: text
            .chars()
            .map(|c| Glyph {
                advance: 0.5,
                contours: if c == ' ' {
                    Vec::new()
                } else {
                    vec![square.clone()]
                },
            })
            .collect(),
    }
}

/// The frame's corners: p1 at the origin, p2 along x at `width`, p3 along
/// y at `height`.
fn frame(width: f64, height: f64) -> BTreeMap<EntityUid, P2> {
    BTreeMap::from([
        (EntityUid(1), [0.0, 0.0]),
        (EntityUid(2), [width, 0.0]),
        (EntityUid(3), [0.0, height]),
    ])
}

/// A text in the frame p1, p2, p3 at the top, left, with `extra` fields.
fn framed(content: &str, height: f64, extra: serde_json::Value) -> SketchText {
    let mut def = serde_json::json!({
        "id": "t1", "text": content, "at": [0.0, 0.0], "height": height,
        "frame": ["p1", "p2", "p3"], "valign": "top"
    });
    for (k, v) in extra.as_object().expect("an object") {
        def[k] = v.clone();
    }
    serde_json::from_value(def).unwrap()
}

fn laid_out(text: &SketchText, points: &BTreeMap<EntityUid, P2>) -> text::TextOutline {
    text::layout(text, &glyphs(&text.text), points, &BTreeMap::new()).unwrap()
}

/// Each letter's lowest and highest x, its baseline (its lowest y) and its
/// top.
fn letters(text: &SketchText, points: &BTreeMap<EntityUid, P2>) -> Vec<(f64, f64, f64, f64)> {
    laid_out(text, points)
        .contours
        .iter()
        .map(|c| {
            let ends: Vec<P2> = c
                .parts
                .iter()
                .map(|p| match p {
                    Curve2::Line { a, .. } => *a,
                    other => panic!("{other:?}"),
                })
                .collect();
            let lo = ends.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let hi = ends.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            let base = ends.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let top = ends.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
            (lo, hi, base, top)
        })
        .collect()
}

/// The distinct baselines, from the top down.
fn baselines(letters: &[(f64, f64, f64, f64)]) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::new();
    for &(_, _, base, _) in letters {
        if !found.iter().any(|b| (b - base).abs() < 1e-6) {
            found.push(base);
        }
    }
    found.sort_by(|a, b| b.total_cmp(a));
    found
}

const LONG: &str = "AA AA AA AA AA AA";
const TOL: f64 = 1e-6;

#[test]
fn line_spacing_sets_the_distance_from_one_baseline_to_the_next() {
    let points = frame(40.0, 40.0);
    // The font's: 1.5 em of 2 mm.
    let lines = baselines(&letters(
        &framed("AA\nAA\nAA", 2.0, serde_json::json!({})),
        &points,
    ));
    assert_eq!(lines.len(), 3);
    assert!((lines[0] - lines[1] - 3.0).abs() < TOL, "{lines:?}");
    // 5 mm of its own; the first line stays at the top.
    let lines5 = baselines(&letters(
        &framed("AA\nAA\nAA", 2.0, serde_json::json!({"line_spacing": 5.0})),
        &points,
    ));
    assert!((lines5[0] - lines[0]).abs() < TOL, "{lines5:?}");
    assert!((lines5[0] - lines5[1] - 5.0).abs() < TOL, "{lines5:?}");
    assert!((lines5[1] - lines5[2] - 5.0).abs() < TOL, "{lines5:?}");
}

#[test]
fn width_scale_narrows_the_glyphs_and_their_advances_and_the_wrap_follows() {
    let points = frame(10.0, 40.0);
    // At 100 % a letter is 1 mm wide at 2 mm: three words to a line.
    let full = letters(
        &framed(LONG, 2.0, serde_json::json!({"wrap": true})),
        &points,
    );
    assert_eq!(baselines(&full).len(), 2);
    for &(lo, hi, _, _) in &full {
        assert!((hi - lo - 1.0).abs() < TOL, "{lo} {hi}");
    }
    // At 50 %: half as wide, as high, each letter half as far on; all six
    // words on one line of 8.5 mm.
    let half = letters(
        &framed(
            LONG,
            2.0,
            serde_json::json!({"wrap": true, "width_scale": 50.0}),
        ),
        &points,
    );
    assert_eq!(half.len(), 12);
    assert_eq!(baselines(&half).len(), 1);
    for (i, &(lo, hi, base, top)) in half.iter().enumerate() {
        assert!((hi - lo - 0.5).abs() < TOL, "{i}: {lo} {hi}");
        assert!((top - base - 2.0).abs() < TOL, "{i}: {base} {top}");
    }
    assert!((half[1].0 - half[0].0 - 0.5).abs() < TOL);
    let right = half.iter().map(|l| l.1).fold(f64::NEG_INFINITY, f64::max);
    assert!((right - 8.5).abs() < TOL, "{right}");
    // Character spacing takes the scaled advance: 100 % more of 0.5 mm.
    let spaced = letters(
        &framed(
            "AA",
            2.0,
            serde_json::json!({"width_scale": 50.0, "spacing": 100.0}),
        ),
        &points,
    );
    assert!((spaced[1].0 - spaced[0].0 - 1.0).abs() < TOL, "{spaced:?}");
    // Centred in the frame by the scaled width.
    let centred = letters(
        &framed(
            "AA",
            2.0,
            serde_json::json!({"width_scale": 50.0, "align": "center"}),
        ),
        &points,
    );
    let (lo, hi) = (centred[0].0, centred[1].1);
    assert!((lo + hi - 10.0).abs() < TOL, "{lo} {hi}");
}

#[test]
fn width_scale_holds_on_a_path_and_without_a_frame() {
    // Without a frame: from the anchor, half as wide.
    let mut free = SketchText::new(EntityUid(1), "AA", [3.0, 4.0], 2.0);
    free.width_scale = 50.0;
    let found = letters(&free, &BTreeMap::new());
    assert!((found[0].0 - 3.0).abs() < TOL && (found[0].1 - 3.5).abs() < TOL);
    assert!((found[1].0 - 3.5).abs() < TOL && (found[1].1 - 4.0).abs() < TOL);
    // Along a line from (0, 0) to (20, 0) with Fit on Path: the scaled
    // letters spread over the whole length, as wide as scaled.
    let mut on_path: SketchText = serde_json::from_value(serde_json::json!({
        "id": "t1", "text": "AA", "at": [0.0, 0.0], "height": 2.0,
        "path": {"curve": "c9", "fit": true}, "width_scale": 50.0
    }))
    .unwrap();
    let curves = BTreeMap::from([(
        EntityUid(9),
        Curve2::Line {
            a: [0.0, 0.0],
            b: [20.0, 0.0],
        },
    )]);
    let outline = text::layout(&on_path, &glyphs("AA"), &BTreeMap::new(), &curves).unwrap();
    let xs: Vec<f64> = outline.contours[0]
        .parts
        .iter()
        .filter_map(|p| match p {
            Curve2::Line { a, .. } => Some(a[0]),
            _ => None,
        })
        .collect();
    let width = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - xs.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((width - 0.5).abs() < TOL, "{width}");
    on_path.width_scale = 100.0;
    let outline = text::layout(&on_path, &glyphs("AA"), &BTreeMap::new(), &curves).unwrap();
    // The first letter's middle a quarter of the way along at either scale.
    let middle = |o: &text::TextOutline| {
        let xs: Vec<f64> = o.contours[0]
            .parts
            .iter()
            .filter_map(|p| match p {
                Curve2::Line { a, .. } => Some(a[0]),
                _ => None,
            })
            .collect();
        (xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            + xs.iter().copied().fold(f64::INFINITY, f64::min))
            / 2.0
    };
    assert!((middle(&outline) - 5.0).abs() < TOL);
}

#[test]
fn the_frame_margin_keeps_the_lines_inside_the_frame_less_it() {
    let points = frame(10.0, 40.0);
    // 1.5 mm on each side: 7 mm wide, two words to a line.
    let text = framed(
        LONG,
        2.0,
        serde_json::json!({"wrap": true, "frame_margin": 1.5}),
    );
    let found = letters(&text, &points);
    assert_eq!(found.len(), 12);
    let lines = baselines(&found);
    assert_eq!(lines.len(), 3);
    assert_eq!(laid_out(&text, &points).lines, 3);
    for &(lo, hi, _, _) in &found {
        assert!(lo >= 1.5 - TOL && hi <= 8.5 + TOL, "{lo} {hi}");
    }
    assert!((found[0].0 - 1.5).abs() < TOL);
    // The top 1.5 mm down: the ascender (2.5 mm) below 38.5 mm.
    assert!((lines[0] - 36.0).abs() < TOL, "{lines:?}");
    // Right-aligned and at the bottom: 1.5 mm in from the right and the
    // descender 1.5 mm above the bottom.
    let text = framed(
        "AA",
        2.0,
        serde_json::json!({"frame_margin": 1.5, "align": "right", "valign": "bottom"}),
    );
    let found = letters(&text, &points);
    assert!((found[1].1 - 8.5).abs() < TOL, "{found:?}");
    assert!((found[0].2 - 2.0).abs() < TOL, "{found:?}");
    // A margin that leaves no room is refused.
    let none = framed("AA", 2.0, serde_json::json!({"frame_margin": 5.0}));
    assert!(text::layout(&none, &glyphs("AA"), &points, &BTreeMap::new()).is_err());
}

#[test]
fn fit_to_frame_makes_a_text_that_would_not_fit_smaller_and_never_larger() {
    // Wrapped, 4 mm high in a frame 10 by 5: it runs on below without Fit
    // to Frame (mitcad#2029) ...
    let points = frame(10.0, 5.0);
    let plain = framed(LONG, 4.0, serde_json::json!({"wrap": true}));
    assert!(laid_out(&plain, &points).fitted.is_none());
    let below = letters(&plain, &points);
    assert!(below.iter().any(|l| l.2 < 0.0));
    // ... and with it, every letter is inside the frame, smaller.
    let fit = framed(
        LONG,
        4.0,
        serde_json::json!({"wrap": true, "fit_frame": true}),
    );
    let outline = laid_out(&fit, &points);
    let used = outline.fitted.expect("made smaller");
    assert!(used > 0.0 && used < 4.0, "{used}");
    let found = letters(&fit, &points);
    assert_eq!(found.len(), 12);
    for &(lo, hi, base, top) in &found {
        assert!(lo >= -TOL && hi <= 10.0 + TOL, "{lo} {hi}");
        assert!(base >= -TOL && top <= 5.0 + TOL, "{base} {top}");
        assert!((top - base - used).abs() < TOL, "{base} {top} {used}");
    }
    // As large as fits: the block from the ascender of the first line to
    // the descender of the last fills the frame's height or a line its
    // width.
    let lines = baselines(&found).len() as f64;
    let block = used * (1.25 + 0.25 + 1.5 * (lines - 1.0));
    let widest = found.iter().map(|l| l.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (block - 5.0).abs() < 1e-6 || (widest - 10.0).abs() < 1e-6,
        "{block} {widest}"
    );
    // Not wrapped: one line 10 mm wide at 2 mm in a frame 5 wide, made
    // 1 mm high.
    let wide = framed("AAAAAAAAAA", 2.0, serde_json::json!({"fit_frame": true}));
    let points = frame(5.0, 40.0);
    let used = laid_out(&wide, &points).fitted.expect("made smaller");
    assert!((used - 1.0).abs() < 1e-9, "{used}");
    let right = letters(&wide, &points)
        .iter()
        .map(|l| l.1)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(right <= 5.0 + 1e-9, "{right}");
    // A text that fits stays at its height, the same as without Fit to
    // Frame: never made larger.
    let small = framed("AA", 2.0, serde_json::json!({"fit_frame": true}));
    let outline = laid_out(&small, &points);
    assert!(outline.fitted.is_none());
    assert_eq!(
        outline.contours,
        laid_out(&framed("AA", 2.0, serde_json::json!({})), &points).contours
    );
    // With a line spacing of its own, that shrinks in proportion too.
    let spaced = framed(
        "AA\nAA\nAA",
        2.0,
        serde_json::json!({"line_spacing": 10.0, "fit_frame": true}),
    );
    let points = frame(10.0, 10.0);
    let used = laid_out(&spaced, &points).fitted.expect("made smaller");
    let lines = baselines(&letters(&spaced, &points));
    assert!(
        (lines[0] - lines[1] - 10.0 * used / 2.0).abs() < TOL,
        "{lines:?} {used}"
    );
}

#[test]
fn a_text_without_the_new_fields_is_saved_and_laid_out_as_before() {
    let text = SketchText::new(EntityUid(4), "AB", [1.0, 2.0], 3.0);
    let saved = serde_json::to_value(&text).unwrap();
    for key in ["width_scale", "frame_margin", "fit_frame", "line_spacing"] {
        assert!(saved.get(key).is_none(), "{key} in {saved}");
    }
    // A text saved before reads with the defaults.
    let read: SketchText = serde_json::from_value(serde_json::json!({
        "id": "t4", "text": "AB", "at": [1.0, 2.0], "height": 3.0
    }))
    .unwrap();
    assert_eq!(read, text);
    assert_eq!(read.width_scale, 100.0);
    assert_eq!(read.frame_margin, 0.0);
    assert!(!read.fit_frame);
    // Set, they are saved and read back.
    let mut set = text.clone();
    set.width_scale = 80.0;
    set.frame_margin = 1.0;
    set.fit_frame = true;
    set.line_spacing = 4.0;
    let saved = serde_json::to_value(&set).unwrap();
    assert_eq!(saved["width_scale"], 80.0);
    assert_eq!(saved["frame_margin"], 1.0);
    assert_eq!(saved["fit_frame"], true);
    assert_eq!(serde_json::from_value::<SketchText>(saved).unwrap(), set);
}

/// A sketch with parameter `Pos` 10 mm.
fn parameters() -> Parameters {
    let mut params = Parameters::default();
    params
        .add(
            crate::expr::ParamSpec::user("Pos", "10 mm", crate::expr::Unit::MM),
            None,
        )
        .unwrap();
    params
}

#[test]
fn the_new_numbers_follow_parameters_and_refuse_values_a_text_cannot_have() {
    let mut params = parameters();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let id = edit
        .text(SketchText::new(EntityUid(0), "A", [0.0, 0.0], 5.0))
        .unwrap();
    let name = |s: &str| ValueInput::Name(s.to_owned());
    edit.set_text_number(id, TextNumberKind::LineSpacing, &name("Pos / 2"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::WidthScale, &name("Pos / 1 mm * 8"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::FrameMargin, &name("Pos / 10"))
        .unwrap();
    for (of, bad) in [
        (TextNumberKind::LineSpacing, -1.0),
        (TextNumberKind::WidthScale, 0.0),
        (TextNumberKind::FrameMargin, -0.5),
    ] {
        assert!(
            edit.set_text_number(id, of, &ValueInput::Number(bad))
                .is_err(),
            "{of:?} {bad}"
        );
    }
    let (def, _) = edit.finish().unwrap();
    let t = &def.texts[0];
    assert!((t.line_spacing - 5.0).abs() < 1e-9);
    assert!((t.width_scale - 80.0).abs() < 1e-9);
    assert!((t.frame_margin - 1.0).abs() < 1e-9);
    for of in [
        TextNumberKind::LineSpacing,
        TextNumberKind::WidthScale,
        TextNumberKind::FrameMargin,
    ] {
        assert!(def.text_number(id, of).is_some(), "{of:?}");
    }
    assert_eq!(
        TextNumberKind::LineSpacing.slot(id),
        format!("texts[t{}].line_spacing", id.0)
    );
}

#[test]
fn an_angle_dimension_on_a_side_of_a_text_frame_turns_the_frame() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // The Text tool's frame: a construction rectangle held horizontal and
    // vertical.
    let corners = edit
        .text_frame(
            &serde_json::json!({"corner": [0.0, 0.0], "diagonal": [20.0, 10.0]}),
            0.0,
        )
        .unwrap();
    let mut t = SketchText::new(EntityUid(0), "AA", [0.0, 0.0], 2.0);
    t.frame = corners.clone();
    edit.text(t).unwrap();
    let line_between = |edit: &SketchEdit<'_>, p: EntityUid, q: EntityUid| {
        edit.def
            .entities
            .iter()
            .find(|e| match e.kind {
                EntityKind::Line { start, end, .. } => {
                    (start == p && end == q) || (start == q && end == p)
                }
                _ => false,
            })
            .map(|e| e.id)
            .expect("a side")
    };
    let bottom = line_between(&edit, corners[0], corners[1]);
    // A fixed line along x to measure the angle from.
    let reference = edit
        .add_line(
            PointInput::At([0.0, -5.0]),
            PointInput::At([20.0, -5.0]),
            false,
            false,
        )
        .unwrap();
    let ends = match edit.def.entity(reference).map(|e| &e.kind) {
        Some(EntityKind::Line { start, end, .. }) => [*start, *end],
        _ => panic!("a line"),
    };
    edit.set_fixed(&[Ref::Point(ends[0]), Ref::Point(ends[1])], true)
        .unwrap();
    // The frame's Horizontal and Vertical become square corners.
    assert!(edit.free_text_frame_turn(&[reference, bottom]));
    assert!(!edit.def.constraints.iter().any(|c| matches!(
        c.kind,
        ConstraintKind::Horizontal { .. } | ConstraintKind::Vertical { .. }
    )));
    let square = edit
        .def
        .constraints
        .iter()
        .filter(|c| matches!(c.kind, ConstraintKind::Perpendicular { .. }))
        .count();
    assert_eq!(square, 3);
    // Nothing more to free a second time.
    assert!(!edit.free_text_frame_turn(&[bottom]));
    let before = edit.redundancy().unwrap();
    edit.add_dimension(
        DimensionKind::Angle {
            a: reference,
            b: bottom,
            reverse_a: None,
            reverse_b: None,
        },
        Some(&ValueInput::Name("30 deg".to_owned())),
        false,
        None,
    )
    .unwrap();
    edit.require_needed(before).unwrap();
    let solved = edit.solved().unwrap();
    let (o, a, b) = (
        solved.points[&corners[0]],
        solved.points[&corners[1]],
        solved.points[&corners[2]],
    );
    let along = sub(a, o);
    assert!(
        ((along[1] / norm(along)).abs() - 0.5).abs() < 1e-6,
        "the frame's x side along {along:?}"
    );
    assert!(dot(along, sub(b, o)).abs() < 1e-6, "still square");
    // The text turns with it: its anchor angle is the side's.
    let def = edit.def.clone();
    let (_, angle) = text::frame_anchor(&def.texts[0], &solved.points).unwrap();
    assert!((angle.sin().abs() - 0.5).abs() < 1e-6, "{angle}");
}
