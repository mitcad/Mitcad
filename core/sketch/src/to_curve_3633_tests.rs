// SPDX-License-Identifier: MIT
//! Convert to Curve (mitcad#3633): a path of joined pieces becomes one
//! smooth spline within the tolerance, with the same ends; a closed loop a
//! closed spline; what would be lost or broken is refused before anything
//! changes.

use std::f64::consts::{PI, TAU};

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::to_curve::{DEFAULT_TOLERANCE_SHARE, curve_length, default_tolerance};
use mitcad_model_base::notice::FeatureError;

fn line(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// Lines through `points`, each sharing its start with the one before;
/// `closed`: the last ends at the first point.
fn polyline(
    edit: &mut SketchEdit,
    points: &[P2],
    closed: bool,
) -> (Vec<EntityUid>, Vec<EntityUid>) {
    let ids: Vec<EntityUid> = points.iter().map(|p| edit.add_point(*p)).collect();
    let mut lines = Vec::new();
    for w in ids.windows(2) {
        lines.push(line(edit, w[0], w[1]));
    }
    if closed {
        lines.push(line(edit, ids[ids.len() - 1], ids[0]));
    }
    (lines, ids)
}

/// A gently bending open path of seven lines along a wide arc, as short
/// lines approximating a curve are drawn.
fn seven_segment_arc() -> Vec<P2> {
    (0..=7)
        .map(|i| {
            let a = PI / 2.0 + PI / 3.0 * (i as f64 / 7.0 - 0.5);
            [100.0 * a.cos(), 100.0 * a.sin() - 60.0]
        })
        .collect()
}

fn regular_polygon(n: usize, r: f64) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f64 / n as f64;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

fn spline_control(edit: &SketchEdit, spline: EntityUid) -> Vec<EntityUid> {
    match &edit.def.entity(spline).unwrap().kind {
        EntityKind::Spline { control, .. } => control.clone(),
        other => panic!("not a spline: {other:?}"),
    }
}

/// What a person reads of a refusal: no curve, point or constraint ids.
fn shown(error: &str) -> String {
    let message = FeatureError::from_text(error).message;
    for id in ["c1", "c2", "c3", "p1", "p2", "k1", "k2"] {
        assert!(!message.contains(id), "{message}");
    }
    message
}

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

#[test]
fn the_default_tolerance_is_five_percent_of_the_median_length() {
    assert_eq!(default_tolerance(&[]), None);
    assert_eq!(default_tolerance(&[0.0, 0.0]), None);
    let t = default_tolerance(&[10.0, 0.0, 30.0, 20.0]).unwrap();
    assert!((t - DEFAULT_TOLERANCE_SHARE * 20.0).abs() < 1e-12, "{t}");
    let t = default_tolerance(&[10.0, 20.0]).unwrap();
    assert!((t - DEFAULT_TOLERANCE_SHARE * 15.0).abs() < 1e-12, "{t}");
}

#[test]
fn a_seven_line_path_becomes_one_spline_with_the_same_ends() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let points = seven_segment_arc();
    let (lines, ids) = polyline(&mut edit, &points, false);
    // Picked in another order than the path's.
    let picked = [
        lines[3], lines[0], lines[6], lines[1], lines[5], lines[2], lines[4],
    ];
    let chain = edit.curve_chain(&picked).unwrap();
    let order: Vec<EntityUid> = chain.pieces.iter().map(|(c, _)| *c).collect();
    let mut reversed_order = lines.clone();
    reversed_order.reverse();
    assert!(order == lines || order == reversed_order, "{order:?}");
    assert!(!chain.closed);
    let made = edit.convert_to_curve(&picked, None).unwrap();
    let length = dist(points[0], points[1]);
    assert!((made.tolerance - DEFAULT_TOLERANCE_SHARE * length).abs() < 1e-9);
    assert!(made.deviation <= made.tolerance, "{made:?}");
    let control = spline_control(&edit, made.spline);
    let ends = [control[0], control[control.len() - 1]];
    assert!(
        ends == [ids[0], ids[7]] || ends == [ids[7], ids[0]],
        "{ends:?}"
    );
    // The lines and their inner points are gone; the ends stay where they
    // were.
    assert_eq!(made.replaced.len(), 7);
    let mut removed = made.removed_points.clone();
    removed.sort_unstable();
    assert_eq!(removed, ids[1..7]);
    for l in &lines {
        assert!(edit.def.entity(*l).is_none());
    }
    for p in &ids[1..7] {
        assert!(edit.def.entity(*p).is_none());
    }
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&ids[0]], points[0]) < 1e-9);
    assert!(dist(solved.points[&ids[7]], points[7]) < 1e-9);
    // The spline stays close to every inner joint.
    let spline = &solved.curves[&made.spline];
    for p in &points {
        assert!(spline.closest(*p).1 <= made.tolerance + 1e-9);
    }
}

#[test]
fn two_joined_lines_become_one_spline() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, ids) = polyline(&mut edit, &[[0.0, 0.0], [10.0, 1.0], [20.0, 0.0]], false);
    let made = edit.convert_to_curve(&lines, None).unwrap();
    assert!(made.deviation <= made.tolerance, "{made:?}");
    assert_eq!(made.replaced.len(), 2);
    assert_eq!(made.removed_points, vec![ids[1]]);
    let control = spline_control(&edit, made.spline);
    let ends = [control[0], control[control.len() - 1]];
    assert!(
        ends == [ids[0], ids[2]] || ends == [ids[2], ids[0]],
        "{ends:?}"
    );
}

/// A line from (-10, 0) to (0, 0) and a quarter arc on from there to
/// (10, 10) about (0, 10).
fn line_and_arc(edit: &mut SketchEdit) -> (EntityUid, EntityUid, EntityUid, EntityUid) {
    let a = edit.add_point([-10.0, 0.0]);
    let joint = edit.add_point([0.0, 0.0]);
    let center = edit.add_point([0.0, 10.0]);
    let b = edit.add_point([10.0, 10.0]);
    let l = line(edit, a, joint);
    let arc = edit.add_curve(EntityKind::Arc {
        center,
        start: joint,
        end: b,
    });
    (l, arc, a, b)
}

#[test]
fn a_line_and_an_arc_become_one_spline_in_either_pick_order() {
    let mut results = Vec::new();
    for flip in [false, true] {
        let mut params = Parameters::default();
        let mut edit = new_edit(&mut params);
        let (l, arc, a, b) = line_and_arc(&mut edit);
        let picked = if flip { [arc, l] } else { [l, arc] };
        let made = edit.convert_to_curve(&picked, None).unwrap();
        assert!(made.deviation <= made.tolerance, "{made:?}");
        let control = spline_control(&edit, made.spline);
        let ends = [control[0], control[control.len() - 1]];
        assert!(ends == [a, b] || ends == [b, a], "{ends:?}");
        // The arc's centre went with it.
        assert_eq!(made.removed_points.len(), 2, "{made:?}");
        let solved = edit.solved().unwrap();
        let spline = solved.curves[&made.spline].clone();
        results.push((ends, spline));
    }
    // The pick order does not change the result.
    assert_eq!(results[0], results[1]);
}

#[test]
fn a_line_and_an_open_spline_become_one_spline() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let a = edit.add_point([-10.0, 0.0]);
    let joint = edit.add_point([0.0, 0.0]);
    let c1 = edit.add_point([4.0, 0.0]);
    let c2 = edit.add_point([8.0, 3.0]);
    let b = edit.add_point([10.0, 8.0]);
    let l = line(&mut edit, a, joint);
    let s = edit.add_curve(EntityKind::Spline {
        degree: 3,
        control: vec![joint, c1, c2, b],
        weights: Vec::new(),
        knots: Vec::new(),
    });
    let made = edit.convert_to_curve(&[s, l], None).unwrap();
    assert!(made.deviation <= made.tolerance, "{made:?}");
    let control = spline_control(&edit, made.spline);
    let ends = [control[0], control[control.len() - 1]];
    assert!(ends == [a, b] || ends == [b, a], "{ends:?}");
}

#[test]
fn a_closed_line_loop_becomes_a_closed_smooth_spline() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, ids) = polyline(&mut edit, &regular_polygon(12, 10.0), true);
    let made = edit.convert_to_curve(&lines, None).unwrap();
    assert!(made.closed);
    assert!(made.deviation <= made.tolerance, "{made:?}");
    let control = spline_control(&edit, made.spline);
    // Closed through one of its joints, that point kept.
    assert_eq!(control[0], control[control.len() - 1]);
    assert!(ids.contains(&control[0]));
    assert_eq!(made.removed_points.len(), 11);
    // Smooth at the join: the same tangent leaving and arriving.
    let solved = edit.solved().unwrap();
    let Curve2::Nurbs(n) = &solved.curves[&made.spline] else {
        panic!("not a spline");
    };
    let (lo, hi) = n.domain();
    let [_, leaving, _] = n.eval(lo);
    let [_, arriving, _] = n.eval(hi);
    let sine = (leaving[0] * arriving[1] - leaving[1] * arriving[0])
        / (leaving[0].hypot(leaving[1]) * arriving[0].hypot(arriving[1]));
    assert!(sine.abs() < 1e-6, "{leaving:?} {arriving:?}");
    assert!(leaving[0] * arriving[0] + leaving[1] * arriving[1] > 0.0);
    // About as long as the polygon.
    let polygon = 12.0 * dist(regular_polygon(12, 10.0)[0], regular_polygon(12, 10.0)[1]);
    let length = curve_length(&solved.curves[&made.spline]);
    assert!(
        (length - polygon).abs() < 0.05 * polygon,
        "{length} {polygon}"
    );
}

#[test]
fn the_ends_keep_what_attaches_them_to_other_geometry() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let points = seven_segment_arc();
    let (lines, ids) = polyline(&mut edit, &points, false);
    // Another line from the path's first end, and a point held on its
    // last end.
    let away = edit.add_point([points[0][0], points[0][1] - 20.0]);
    let other = line(&mut edit, ids[0], away);
    let held = edit.add_point(points[7]);
    let coincident = edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(held),
        entity: Ref::Point(ids[7]),
    });
    // A horizontal on a piece is the path's own and goes with it.
    let horizontal = edit.add_constraint(ConstraintKind::Horizontal { line: lines[3] });
    let made = edit.convert_to_curve(&lines, None).unwrap();
    assert_eq!(made.dropped, vec![horizontal]);
    assert!(edit.def.constraints.iter().any(|k| k.id == coincident));
    assert!(!edit.def.constraints.iter().any(|k| k.id == horizontal));
    let EntityKind::Line { start, .. } = edit.def.entity(other).unwrap().kind else {
        panic!("the other line is gone");
    };
    assert_eq!(start, ids[0]);
    let control = spline_control(&edit, made.spline);
    assert!(control.contains(&ids[0]) && control.contains(&ids[7]));
    edit.solved().unwrap();
}

#[test]
fn a_fork_pieces_apart_and_single_or_closed_curves_are_refused() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, ids) = polyline(&mut edit, &[[0.0, 0.0], [10.0, 0.0], [20.0, 2.0]], false);
    let branch_end = edit.add_point([10.0, 10.0]);
    let branch = line(&mut edit, ids[1], branch_end);
    let error = edit.curve_chain(&[lines[0], lines[1], branch]).unwrap_err();
    assert!(shown(&error).contains("fork"), "{error}");
    // A line outside the path that meets it at its joint.
    let error = edit.convert_to_curve(&lines, None).unwrap_err();
    assert!(shown(&error).contains("joint"), "{error}");

    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (first, _) = polyline(&mut edit, &[[0.0, 0.0], [10.0, 0.0]], false);
    let (second, _) = polyline(&mut edit, &[[20.0, 0.0], [30.0, 0.0]], false);
    let error = edit.curve_chain(&[first[0], second[0]]).unwrap_err();
    assert!(shown(&error).contains("do not join"), "{error}");
    let error = edit.curve_chain(&[first[0]]).unwrap_err();
    assert!(shown(&error).contains("at least two"), "{error}");
    let center = edit.add_point([50.0, 0.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 5.0,
        start: 0.0,
    });
    let error = edit.curve_chain(&[first[0], circle]).unwrap_err();
    assert!(shown(&error).contains("takes joined lines"), "{error}");
}

#[test]
fn ties_to_other_geometry_and_driving_dimensions_are_refused_and_nothing_changes() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, ids) = polyline(&mut edit, &[[0.0, 0.0], [10.0, 1.0], [20.0, 0.0]], false);
    let (outside, _) = polyline(&mut edit, &[[0.0, 20.0], [10.0, 21.0]], false);
    let parallel = edit.add_constraint(ConstraintKind::Parallel {
        a: lines[0],
        b: outside[0],
    });
    let before = edit.def.clone();
    let error = edit.convert_to_curve(&lines, None).unwrap_err();
    // In words without the constraint's kind as a value; its id in the
    // agents' detail (mitcad#5071).
    assert!(
        shown(&error).contains("a constraint ties the path to other geometry"),
        "{error}"
    );
    assert!(error.contains(&format!("{parallel} ties")), "{error}");
    assert_eq!(edit.def, before);
    edit.def.constraints.retain(|k| k.id != parallel);

    let dimension = edit
        .add_dimension(
            DimensionKind::Distance {
                a: crate::Ref::Point(ids[0]),
                b: crate::Ref::Point(ids[1]),
            },
            None,
            false,
            None,
        )
        .unwrap();
    let before = edit.def.clone();
    let error = edit.convert_to_curve(&lines, None).unwrap_err();
    assert!(shown(&error).contains("dimension"), "{error}");
    assert_eq!(edit.def, before);
    edit.def.dimensions.retain(|d| d.id != dimension);

    edit.def.entity_mut(lines[1]).unwrap().fixed = true;
    let error = edit.convert_to_curve(&lines, None).unwrap_err();
    assert!(shown(&error).contains("fixed"), "{error}");
}

#[test]
fn a_path_the_tolerance_cannot_follow_is_kept_with_the_reason() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    // A sharp zigzag and a tiny tolerance.
    let (lines, _) = polyline(
        &mut edit,
        &[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]],
        false,
    );
    let before = edit.def.clone();
    let error = edit.convert_to_curve(&lines, Some(0.001)).unwrap_err();
    let message = shown(&error);
    assert!(message.contains("tolerance"), "{message}");
    assert_eq!(edit.def, before);
    let error = edit.convert_to_curve(&lines, Some(0.0)).unwrap_err();
    assert!(shown(&error).contains("greater than zero"), "{error}");
}
