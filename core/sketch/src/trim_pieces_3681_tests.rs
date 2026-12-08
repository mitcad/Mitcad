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

/// The reporter's sketch: a circle of diameter 80 about the fixed origin
/// and two points held on it, each level with the centre.
struct Reported {
    center: EntityUid,
    circle: EntityUid,
    left: EntityUid,
    right: EntityUid,
}

fn reported(edit: &mut SketchEdit) -> Reported {
    let center = edit.add_point([0.0, 0.0]);
    edit.set_fixed(&[Ref::Point(center)], true).unwrap();
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 40.0,
        start: 0.0,
    });
    let left = edit.add_point([-40.0, 0.0]);
    let right = edit.add_point([40.0, 0.0]);
    for p in [left, right] {
        edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(p),
            entity: Ref::Curve(circle),
        });
        edit.add_constraint(ConstraintKind::HorizontalPoints {
            a: Ref::Point(p),
            b: Ref::Point(center),
        });
    }
    Reported {
        center,
        circle,
        left,
        right,
    }
}

/// Whether a point-on-curve holds `point` on `curve`.
fn held_on(edit: &SketchEdit, point: EntityUid, curve: EntityUid) -> bool {
    edit.def.constraints.iter().any(|c| {
        matches!(c.kind, ConstraintKind::Coincident { point: Ref::Point(p), entity: Ref::Curve(on) }
            if p == point && on == curve)
    })
}

#[test]
fn trim_over_the_top_half_leaves_the_bottom_arc_between_the_two_points() {
    for pick in [[-10.605119, 38.568529], [19.31789, 35.025978]] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let case = reported(&mut edit);
        let before = edit.solved().unwrap();
        edit.trim(case.circle, pick).unwrap();
        // The circle is an arc from the left point round below to the right
        // one: the points are its ends, their point-on-curve gone.
        let kind = &edit.def.entity(case.circle).unwrap().kind;
        assert_eq!(
            *kind,
            EntityKind::Arc {
                center: case.center,
                start: case.left,
                end: case.right,
            },
            "{pick:?}"
        );
        assert!(!held_on(&edit, case.left, case.circle));
        assert!(!held_on(&edit, case.right, case.circle));
        let after = edit.solved().unwrap();
        assert!(after.status.redundant.is_empty(), "{:?}", after.status);
        assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
        for (p, was) in &before.points {
            assert!(dist(after.points[p], *was) <= 1e-6, "p{} moved", p.0);
        }
        let arc = &after.curves[&case.circle];
        assert!(arc.closest([0.0, -40.0]).1 <= 1e-6, "{arc:?}");
        assert!(
            arc.closest([0.0, 40.0]).1 > 1.0,
            "the top half stays: {arc:?}"
        );
    }
}

#[test]
fn break_splits_the_circle_at_its_two_points() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let case = reported(&mut edit);
    let pieces = edit
        .break_curve(
            case.circle,
            BreakAt::At([-10.605119, 38.568529]),
            BreakMode::Crossings,
        )
        .unwrap();
    assert_eq!(pieces.len(), 2);
    // The circle keeps the bottom half, a new arc takes the top one; both
    // end at the two points.
    assert_eq!(
        edit.def.entity(pieces[0]).unwrap().kind,
        EntityKind::Arc {
            center: case.center,
            start: case.left,
            end: case.right,
        }
    );
    assert_eq!(
        edit.def.entity(pieces[1]).unwrap().kind,
        EntityKind::Arc {
            center: case.center,
            start: case.right,
            end: case.left,
        }
    );
    for piece in &pieces {
        assert!(!held_on(&edit, case.left, *piece));
        assert!(!held_on(&edit, case.right, *piece));
    }
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    assert!(after.curves[&pieces[1]].closest([0.0, 40.0]).1 <= 1e-6);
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

#[test]
fn a_line_trimmed_at_a_lone_point_ends_at_that_point() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (start, end) = (edit.add_point([0.0, 0.0]), edit.add_point([30.0, 0.0]));
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    let lone = edit.add_point([10.0, 0.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(lone),
        entity: Ref::Curve(line),
    });
    edit.trim(line, [20.0, 0.0]).unwrap();
    // The end's side is gone: the line ends at the lone point, which its
    // end now holds without the point-on-curve; the old end goes.
    assert_eq!(
        edit.def.entity(line).unwrap().kind.ends(),
        Some((start, lone))
    );
    assert!(!held_on(&edit, lone, line));
    assert!(edit.def.entity(end).is_none(), "the cut-off end stays");
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    let (s, e) = after.curves[&line].ends().unwrap();
    assert!(dist(s, [0.0, 0.0]) <= 1e-9 && dist(e, [10.0, 0.0]) <= 1e-9);
}
