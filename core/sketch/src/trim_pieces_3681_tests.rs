// SPDX-License-Identifier: MIT
//! Trim and Break cut a curve where other curves cross it and at the
//! sketch points lying on it, none of its own (mitcad#3681, cloud report
//! #1325): the piece the tools preview is the piece Trim removes and Break
//! splits off. The cases of `trim_pieces_3681.json` are the app's too
//! (`app/tests/sketch_trim_piece.cpp` checks its preview against them).

use std::collections::BTreeMap;

use serde_json::Value;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode};
use crate::parameters::Parameters;
use crate::solve::Solved;

const CASES: &str = include_str!("trim_pieces_3681.json");

/// What a case expects: the piece's ends in the order along the curve, or
/// none (the whole curve).
type Piece = Option<(P2, P2)>;

fn xy(v: &Value) -> P2 {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// The case's sketch: its points free where it gives them, its curves on
/// them. Returns the picked curve.
fn build(edit: &mut SketchEdit, case: &Value) -> EntityUid {
    let mut names: BTreeMap<String, EntityUid> = BTreeMap::new();
    for (name, at) in case["points"].as_object().unwrap() {
        names.insert(name.clone(), edit.add_point(xy(at)));
    }
    let point = |c: &Value, key: &str| names[c[key].as_str().unwrap()];
    let mut curves: BTreeMap<String, EntityUid> = BTreeMap::new();
    for c in case["curves"].as_array().unwrap() {
        let kind = match c["type"].as_str().unwrap() {
            "line" => EntityKind::Line {
                start: point(c, "start"),
                end: point(c, "end"),
                centerline: false,
            },
            "circle" => EntityKind::Circle {
                center: point(c, "center"),
                radius: c["radius"].as_f64().unwrap(),
                start: 0.0,
            },
            "arc" => EntityKind::Arc {
                center: point(c, "center"),
                start: point(c, "start"),
                end: point(c, "end"),
            },
            "ellipse" => EntityKind::Ellipse {
                center: point(c, "center"),
                major: point(c, "major"),
                minor_radius: c["minor_radius"].as_f64().unwrap(),
            },
            other => panic!("no curve type {other} in the cases"),
        };
        curves.insert(c["id"].as_str().unwrap().to_owned(), edit.add_curve(kind));
    }
    curves[case["curve"].as_str().unwrap()]
}

fn piece(case: &Value) -> Piece {
    match &case["piece"] {
        Value::String(whole) if whole == "whole" => None,
        ends => Some((xy(&ends[0]), xy(&ends[1]))),
    }
}

/// Whether the parameter `t` of `curve` lies inside the piece from `t0` to
/// `t1` along it (round a closed curve's seam when it runs over it).
fn inside(curve: &Curve2, t0: f64, t1: f64, t: f64) -> bool {
    if curve.is_closed() {
        let (lo, hi) = curve.domain();
        let along = |u: f64| (u - t0).rem_euclid(hi - lo);
        along(t) < along(t1)
    } else {
        t > t0 && t < t1
    }
}

/// Checks a trim of the curve `id` (as `before` solved it) against the
/// piece it was to remove: every place of the old curve away from the
/// piece's ends is still on what is left of it (the curve and the curves
/// the trim added) exactly when it is outside the piece.
fn check_removed(what: &str, id: EntityUid, before: &Solved, after: &Solved, piece: Piece) {
    assert!(
        after.status.conflicts.is_empty(),
        "{what}: {:?}",
        after.status
    );
    let old = &before.curves[&id];
    let left: Vec<&Curve2> = after
        .curves
        .iter()
        .filter(|(c, _)| **c == id || !before.curves.contains_key(c))
        .map(|(_, curve)| curve)
        .collect();
    let (lo, hi) = old.domain();
    let ends = piece.map(|(a, b)| (old.closest(a).0, old.closest(b).0));
    const SAMPLES: usize = 360;
    for i in 0..SAMPLES {
        let t = lo + (hi - lo) * (i as f64 + 0.5) / SAMPLES as f64;
        let at = old.point(t);
        let removed = match (piece, ends) {
            (Some((a, b)), Some((t0, t1))) => {
                if dist(at, a) <= 0.05 || dist(at, b) <= 0.05 {
                    continue;
                }
                inside(old, t0, t1, t)
            }
            _ => true,
        };
        // A spline's piece is the old curve's by its control points: on it
        // within rounding; a removed place is at least 0.05 mm off.
        let kept = left.iter().any(|c| c.closest(at).1 <= 1e-4);
        assert_eq!(
            kept,
            !removed,
            "{what}: {at:?} on the old curve is {} after the trim",
            if kept { "still there" } else { "gone" }
        );
    }
}

/// Checks a break of the curve `id` against the piece around the pick: one
/// of the pieces runs between its ends; with no piece the break is refused.
fn check_broken(what: &str, result: Result<Vec<EntityUid>, String>, after: &Solved, piece: Piece) {
    match piece {
        None => assert!(result.is_err(), "{what}: broke into {result:?}"),
        Some((a, b)) => {
            let pieces = result.unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(pieces.len() >= 2, "{what}: {pieces:?}");
            let found = pieces.iter().any(|p| {
                after.curves[p]
                    .ends()
                    .is_some_and(|(s, e)| dist(s, a) <= 1e-6 && dist(e, b) <= 1e-6)
            });
            assert!(found, "{what}: no piece runs from {a:?} to {b:?}");
            assert!(
                after.status.conflicts.is_empty(),
                "{what}: {:?}",
                after.status
            );
        }
    }
}

#[test]
fn trim_and_break_cut_the_pieces_of_the_shared_cases() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    for case in cases["cases"].as_array().unwrap() {
        let what = case["name"].as_str().unwrap();
        let at = xy(&case["at"]);
        let piece = piece(case);

        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let id = build(&mut edit, case);
        let before = edit.solved().unwrap();
        edit.trim(id, at)
            .unwrap_or_else(|e| panic!("{what}: trim: {e}"));
        edit.def.check_definition().unwrap();
        check_removed(what, id, &before, &edit.solved().unwrap(), piece);

        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let id = build(&mut edit, case);
        let result = edit.break_curve(id, BreakAt::At(at), BreakMode::Crossings);
        edit.def.check_definition().unwrap();
        check_broken(what, result, &edit.solved().unwrap(), piece);
    }
}

#[test]
fn a_closed_spline_is_cut_at_lone_points_but_not_at_its_fit_points() {
    let places = [[20.0, 0.0], [0.0, 12.0], [-20.0, 0.0], [0.0, -12.0]];
    let sketch = |edit: &mut SketchEdit| -> (EntityUid, P2, P2) {
        let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
        let id = edit.add_curve(EntityKind::FittedSpline {
            points,
            closed: true,
            tangents: Vec::new(),
        });
        let solved = edit.solved().unwrap();
        let curve = &solved.curves[&id];
        assert!(curve.is_closed());
        // Two lone points on it, each between two fit points.
        let (t0, _) = curve.closest([14.0, 9.0]);
        let (t1, _) = curve.closest([-14.0, -9.0]);
        let (a, b) = (curve.point(t0), curve.point(t1));
        edit.add_point(a);
        edit.add_point(b);
        (id, a, b)
    };
    // The pick on the far side of the fit point at (0, 12) from the first
    // lone point: the piece runs from it over (0, 12) and (-20, 0) to the
    // other one.
    let pick = [-12.0, 10.0];

    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (id, a, b) = sketch(&mut edit);
    let before = edit.solved().unwrap();
    edit.trim(id, pick).unwrap();
    check_removed(
        "closed spline",
        id,
        &before,
        &edit.solved().unwrap(),
        Some((a, b)),
    );

    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (id, a, b) = sketch(&mut edit);
    let result = edit.break_curve(id, BreakAt::At(pick), BreakMode::Crossings);
    check_broken(
        "closed spline",
        result,
        &edit.solved().unwrap(),
        Some((a, b)),
    );
}
