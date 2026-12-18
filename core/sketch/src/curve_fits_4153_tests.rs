// SPDX-License-Identifier: MIT
//! Linked Convert to Curve and Edit Convert to Curve (mitcad#4153, GitHub
//! mitcad/Mitcad#1372), on the reporter's fixtures: the record, the refit
//! after a changed dimension with the same spline id, a drag of the spline
//! that moves the pieces, the edits refused on the spline, out of date by a
//! failed refit and by a changed grouping, unlinking by Trim, Delete, Split
//! and Convert to Unlinked Sketch Geometry, Edit Convert to Curve's
//! tolerance and refusal, and a piece's construction flag. Each test starts
//! from a fresh fixture.

use super::*;
use crate::curve_fits::{FOLLOWS, FitSettings, FitState, UNLINKED};
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode, DragTarget, Item};
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::to_curve::{ConvertOptions, ConvertedCurve};
use crate::values::ValueInput;
use mitcad_model_base::notice::FeatureError;

fn edit_of(def: SketchDef, params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(def, params, FeatureUid(1), "Sketch1")
}

fn line(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// What a person reads of a refusal or a note.
fn shown(error: &str) -> String {
    FeatureError::from_text(error).message
}

fn linked() -> ConvertOptions {
    ConvertOptions {
        keep_originals: true,
        linked: true,
        ..ConvertOptions::default()
    }
}

/// The reporter's fixture: line A (0, 0)–(40, 0); an arc of radius 20
/// about (40, 20) from A's end point to (60, 20), Tangent to A; line C from
/// the arc's end point to (60, 60), Tangent to the arc. `constrained`: A
/// Horizontal with its start Fixed and a driving length of 40, the arc's
/// driving radius 20, C Vertical with a driving length of 40 (fully
/// constrained).
struct Base {
    a: EntityUid,
    arc: EntityUid,
    c: EntityUid,
    origin: EntityUid,
    join: EntityUid,
    arc_end: EntityUid,
    top: EntityUid,
    /// A's length dimension, when constrained.
    length: Option<ConstraintUid>,
}

fn base(edit: &mut SketchEdit, constrained: bool) -> Base {
    let origin = edit.add_point([0.0, 0.0]);
    let join = edit.add_point([40.0, 0.0]);
    let center = edit.add_point([40.0, 20.0]);
    let arc_end = edit.add_point([60.0, 20.0]);
    let top = edit.add_point([60.0, 60.0]);
    let a = line(edit, origin, join);
    let arc = edit.add_curve(EntityKind::Arc {
        center,
        start: join,
        end: arc_end,
    });
    let c = line(edit, arc_end, top);
    edit.add_constraint(ConstraintKind::Tangent {
        a,
        b: arc,
        at: Some(join),
    });
    edit.add_constraint(ConstraintKind::Tangent {
        a: arc,
        b: c,
        at: Some(arc_end),
    });
    let mut length = None;
    if constrained {
        edit.add_constraint(ConstraintKind::Horizontal { line: a });
        edit.add_constraint(ConstraintKind::Vertical { line: c });
        edit.set_fixed(&[Ref::Point(origin)], true).unwrap();
        length = Some(
            edit.add_dimension(
                DimensionKind::Length { line: a },
                Some(&ValueInput::Number(40.0)),
                false,
                None,
            )
            .unwrap(),
        );
        edit.add_dimension(
            DimensionKind::Radius { curve: arc },
            Some(&ValueInput::Number(20.0)),
            false,
            None,
        )
        .unwrap();
        edit.add_dimension(
            DimensionKind::Length { line: c },
            Some(&ValueInput::Number(40.0)),
            false,
            None,
        )
        .unwrap();
    }
    Base {
        a,
        arc,
        c,
        origin,
        join,
        arc_end,
        top,
        length,
    }
}

/// The fixture converted with Keep Originals and Linked, the edit
/// finished.
fn converted(params: &mut Parameters, constrained: bool) -> (SketchDef, Base, ConvertedCurve) {
    let mut edit = edit_of(SketchDef::default(), params);
    let b = base(&mut edit, constrained);
    let made = edit
        .convert_to_curve_with(&[b.a, b.arc, b.c], &linked())
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    (def, b, made)
}

fn control(def: &SketchDef, spline: EntityUid) -> (Vec<EntityUid>, Vec<f64>) {
    match &def.entity(spline).unwrap().kind {
        EntityKind::Spline { control, knots, .. } => (control.clone(), knots.clone()),
        other => panic!("not a spline: {other:?}"),
    }
}

fn at(def: &SketchDef, p: EntityUid) -> P2 {
    match def.entity(p).unwrap().kind {
        EntityKind::Point { at } => at,
        ref other => panic!("not a point: {other:?}"),
    }
}

/// Convert to Curve's two-way sampled check: points along the spline to
/// the nearest piece, points along the pieces to the spline.
fn within(solved: &Solved, spline: EntityUid, pieces: &[EntityUid], tolerance: f64) -> bool {
    let curve = &solved.curves[&spline];
    let (lo, hi) = curve.domain();
    let away = |p: P2| {
        pieces
            .iter()
            .map(|c| solved.curves[c].closest(p).1)
            .fold(f64::INFINITY, f64::min)
    };
    let slack = tolerance + 1e-9;
    for i in 0..=400 {
        let t = lo + (hi - lo) * i as f64 / 400.0;
        if away(curve.point(t)) > slack {
            return false;
        }
    }
    pieces.iter().all(|c| {
        let g = &solved.curves[c];
        let (a, b) = g.domain();
        (0..=100).all(|i| curve.closest(g.point(a + (b - a) * i as f64 / 100.0)).1 <= slack)
    })
}

#[test]
fn a_linked_conversion_keeps_a_current_record_with_auto() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    assert!((made.tolerance - 2.0).abs() < 1e-12, "{made:?}");
    let fit = &def.curve_fits[0];
    assert_eq!(Some(fit.id), made.fit);
    let sources: Vec<EntityUid> = fit.sources.iter().map(|s| s.curve).collect();
    assert_eq!(sources, vec![b.a, b.arc, b.c]);
    assert_eq!(fit.settings.tolerance, None, "Auto stays Auto");
    assert_eq!(fit.state, FitState::Current);
    assert_eq!(fit.splines(), vec![made.spline]);
    let (ids, _) = control(&def, made.spline);
    assert_eq!(ids[0], b.origin);
    assert_eq!(ids[ids.len() - 1], b.top);
    // The originals stay, as construction geometry.
    for c in [b.a, b.arc, b.c] {
        assert!(def.entity(c).unwrap().construction);
    }
    // Saved as `"tolerance": "auto"` and read back the same.
    let text = serde_json::to_string(&def.curve_fits).unwrap();
    assert!(text.contains("\"tolerance\":\"auto\""), "{text}");
    let back: Vec<crate::curve_fits::SketchCurveFit> = serde_json::from_str(&text).unwrap();
    assert_eq!(back, def.curve_fits);
}

#[test]
fn a_longer_a_refits_the_spline_with_the_same_id() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    let length = def
        .dimensions
        .iter()
        .find(|d| Some(d.id) == b.length)
        .and_then(|d| d.value)
        .unwrap();
    params.set_value(length, 50.0).unwrap();
    let edit = edit_of(def, &mut params);
    let (def, _) = edit.finish().unwrap();
    // The arc from (50, 0) to (70, 20), C up to (70, 60).
    assert!(dist(at(&def, b.join), [50.0, 0.0]) < 1e-6);
    assert!(dist(at(&def, b.arc_end), [70.0, 20.0]) < 1e-6);
    assert!(dist(at(&def, b.top), [70.0, 60.0]) < 1e-6);
    let fit = &def.curve_fits[0];
    assert_eq!(fit.state, FitState::Current, "{:?}", fit.reason);
    assert_eq!(fit.splines(), vec![made.spline], "the same id");
    let (ids, _) = control(&def, made.spline);
    assert_eq!((ids[0], ids[ids.len() - 1]), (b.origin, b.top));
    let mut params2 = params.clone();
    let solved = edit_of(def, &mut params2).solved().unwrap();
    // The median length is still 40: Auto is 2.
    assert!(within(&solved, made.spline, &[b.a, b.arc, b.c], 2.0));
}

#[test]
fn dragging_the_spline_moves_the_pieces() {
    // Without the Fixed point and the dimensions: the pieces follow.
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, false);
    let mut edit = edit_of(def, &mut params);
    edit.drag(&[DragTarget::By(made.spline, [5.0, 5.0])])
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    for (p, expected) in [
        (b.origin, [5.0, 5.0]),
        (b.join, [45.0, 5.0]),
        (b.arc_end, [65.0, 25.0]),
        (b.top, [65.0, 65.0]),
    ] {
        assert!(dist(at(&def, p), expected) < 1e-6, "{:?}", at(&def, p));
    }
    assert_eq!(def.curve_fits[0].state, FitState::Current);
    let mut params2 = params.clone();
    let solved = edit_of(def, &mut params2).solved().unwrap();
    assert!(within(&solved, made.spline, &[b.a, b.arc, b.c], 2.0));

    // Fully constrained: nothing moves.
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    let before: Vec<P2> = [b.origin, b.join, b.arc_end, b.top]
        .iter()
        .map(|p| at(&def, *p))
        .collect();
    let mut edit = edit_of(def, &mut params);
    edit.drag(&[DragTarget::By(made.spline, [5.0, 5.0])])
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    for (p, was) in [b.origin, b.join, b.arc_end, b.top].iter().zip(before) {
        assert!(dist(at(&def, *p), was) < 1e-6);
    }
}

#[test]
fn edits_of_the_spline_itself_are_refused() {
    let mut params = Parameters::default();
    let (def, _, made) = converted(&mut params, true);
    let (ids, _) = control(&def, made.spline);
    let inner = ids[1];
    let mid = {
        let mut params2 = params.clone();
        let solved = edit_of(def.clone(), &mut params2).solved().unwrap();
        let curve = &solved.curves[&made.spline];
        let (lo, hi) = curve.domain();
        curve.point(0.5 * (lo + hi))
    };
    let mut edit = edit_of(def.clone(), &mut params);
    let refused = |result: Result<(), String>| {
        let error = result.unwrap_err();
        assert_eq!(shown(&error), FOLLOWS, "{error}");
    };
    refused(edit.insert_spline_point(made.spline, mid).map(|_| ()));
    refused(edit.remove_spline_point(made.spline, inner));
    refused(edit.drag(&[DragTarget::Point(inner, [10.0, 10.0])]));
    // A sketch point held on the spline's interior.
    let q = edit.add_point(mid);
    let k = edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(q),
        entity: Ref::Curve(made.spline),
    });
    refused(edit.def.check_new_constraint(k));
    refused(edit.check_solves());
    let mut edit = edit_of(def, &mut params);
    refused(
        edit.add_dimension(
            DimensionKind::Length { line: made.spline },
            Some(&ValueInput::Number(80.0)),
            false,
            None,
        )
        .map(|_| ()),
    );
}

/// Two lines (0, 0)–(20, 0) and (20, 0)–(40, 0), converted linked at
/// Tolerance 0.5 with at most 4 control points: the edit and the spline.
fn two_lines(params: &mut Parameters) -> (SketchDef, [EntityUid; 3], EntityUid) {
    let mut edit = edit_of(SketchDef::default(), params);
    let p0 = edit.add_point([0.0, 0.0]);
    let p1 = edit.add_point([20.0, 0.0]);
    let p2 = edit.add_point([40.0, 0.0]);
    let first = line(&mut edit, p0, p1);
    let second = line(&mut edit, p1, p2);
    let options = ConvertOptions {
        tolerance: Some(0.5),
        max_control_points: Some(4),
        ..linked()
    };
    let made = edit
        .convert_to_curve_with(&[first, second], &options)
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    (def, [p0, p1, p2], made.spline)
}

#[test]
fn a_refit_that_fails_leaves_the_spline_out_of_date_until_one_succeeds() {
    let mut params = Parameters::default();
    let (def, [_, _, end], spline) = two_lines(&mut params);
    let (ids, knots) = control(&def, spline);
    let inner: Vec<P2> = ids[1..ids.len() - 1].iter().map(|p| at(&def, *p)).collect();
    // The end pulled up: a sharp bend that four control points cannot
    // follow within 0.5.
    let mut edit = edit_of(def, &mut params);
    edit.drag(&[DragTarget::Point(end, [40.0, 40.0])]).unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(dist(at(&def, end), [40.0, 40.0]) < 1e-6, "the edit stays");
    let fit = &def.curve_fits[0];
    assert_eq!(fit.state, FitState::OutOfDate);
    assert!(fit.reason.is_some());
    let (now, now_knots) = control(&def, spline);
    assert_eq!(now, ids, "the same points");
    assert_eq!(now_knots, knots);
    let now_inner: Vec<P2> = now[1..now.len() - 1].iter().map(|p| at(&def, *p)).collect();
    assert_eq!(now_inner, inner, "the last inner control points");
    let mut params2 = params.clone();
    let solved = edit_of(def.clone(), &mut params2).solved().unwrap();
    assert!(solved.status.out_of_date_fits.contains_key(&fit.id));
    // The spline's end is where the point is now.
    let curve = &solved.curves[&spline];
    let (_, hi) = curve.domain();
    assert!(dist(curve.point(hi), [40.0, 40.0]) < 1e-6);

    // Back in line: fitted again, current, the same id.
    let mut edit = edit_of(def, &mut params);
    edit.drag(&[DragTarget::Point(end, [40.0, 0.0])]).unwrap();
    let (def, _) = edit.finish().unwrap();
    let fit = &def.curve_fits[0];
    assert_eq!(fit.state, FitState::Current, "{:?}", fit.reason);
    assert_eq!(fit.reason, None);
    assert_eq!(fit.splines(), vec![spline]);
}

#[test]
fn a_changed_grouping_leaves_the_spline_out_of_date() {
    let mut params = Parameters::default();
    let mut edit = edit_of(SketchDef::default(), &mut params);
    let p0 = edit.add_point([0.0, 0.0]);
    let p1 = edit.add_point([20.0, 0.0]);
    let p2 = edit.add_point([40.0, 0.0]);
    let p3 = edit.add_point([40.0, 20.0]);
    let l1 = line(&mut edit, p0, p1);
    let l2 = line(&mut edit, p1, p2);
    let l3 = line(&mut edit, p2, p3);
    let options = ConvertOptions {
        keep_corners: true,
        ..linked()
    };
    let made = edit.convert_to_curve_with(&[l1, l2, l3], &options).unwrap();
    assert_eq!(made.splines.len(), 1);
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.curve_fits[0].results[0].pieces, vec![l1, l2]);
    let (ids, knots) = control(&def, made.spline);
    let inner: Vec<P2> = ids[1..ids.len() - 1].iter().map(|p| at(&def, *p)).collect();
    // (0, 0)–(20, 0), (20, 0)–(20, 20), (20, 20)–(20, 40): the corner
    // moves to the first join.
    let mut edit = edit_of(def, &mut params);
    edit.drag(&[
        DragTarget::Point(p2, [20.0, 20.0]),
        DragTarget::Point(p3, [20.0, 40.0]),
    ])
    .unwrap();
    let (def, _) = edit.finish().unwrap();
    let fit = &def.curve_fits[0];
    assert_eq!(fit.state, FitState::OutOfDate);
    assert_eq!(fit.results[0].pieces, vec![l1, l2], "never moved");
    let (now, now_knots) = control(&def, made.spline);
    assert_eq!((now.clone(), now_knots), (ids, knots));
    let now_inner: Vec<P2> = now[1..now.len() - 1].iter().map(|p| at(&def, *p)).collect();
    assert_eq!(now_inner, inner);
}

#[test]
fn trimming_the_spline_unlinks_it_first() {
    let mut params = Parameters::default();
    let (def, _, made) = converted(&mut params, false);
    let mut edit = edit_of(def, &mut params);
    let left = edit.add_point([-10.0, 10.0]);
    let right = edit.add_point([100.0, 10.0]);
    line(&mut edit, left, right);
    let solved = edit.solved().unwrap();
    let curve = &solved.curves[&made.spline];
    let (lo, hi) = curve.domain();
    let near_start = curve.point(lo + 0.1 * (hi - lo));
    edit.trim(made.spline, near_start).unwrap();
    assert!(edit.def.curve_fits.is_empty(), "unlinked");
    let (def, report) = edit.finish().unwrap();
    assert!(def.curve_fits.is_empty());
    assert!(
        report.notes.iter().any(|n| shown(n) == UNLINKED),
        "{report:?}"
    );
}

#[test]
fn deleting_a_piece_unlinks_and_deleting_a_spline_takes_the_record() {
    // The arc deleted: an ordinary spline with its id and shape, A and C
    // kept.
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, false);
    let before = control(&def, made.spline);
    let mut edit = edit_of(def, &mut params);
    edit.remove(&[Item::Entity(Ref::Curve(b.arc))]).unwrap();
    let (def, report) = edit.finish().unwrap();
    assert!(def.curve_fits.is_empty());
    assert_eq!(control(&def, made.spline), before);
    assert!(def.entity(b.a).is_some() && def.entity(b.c).is_some());
    assert!(report.notes.iter().any(|n| shown(n) == UNLINKED));

    // Two splines (Keep Sharp Corners): deleting one deletes the other and
    // the record; the originals stay.
    let mut params = Parameters::default();
    let mut edit = edit_of(SketchDef::default(), &mut params);
    let points: Vec<EntityUid> = [
        [0.0, 0.0],
        [20.0, 0.0],
        [40.0, 0.0],
        [40.0, 20.0],
        [40.0, 40.0],
    ]
    .iter()
    .map(|p| edit.add_point(*p))
    .collect();
    let lines: Vec<EntityUid> = points
        .windows(2)
        .map(|w| line(&mut edit, w[0], w[1]))
        .collect();
    let options = ConvertOptions {
        keep_corners: true,
        ..linked()
    };
    let made = edit.convert_to_curve_with(&lines, &options).unwrap();
    assert_eq!(made.splines.len(), 2);
    let (def, _) = edit.finish().unwrap();
    let mut edit = edit_of(def, &mut params);
    edit.remove(&[Item::Entity(Ref::Curve(made.splines[0]))])
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(def.curve_fits.is_empty());
    assert!(def.entity(made.splines[0]).is_none());
    assert!(def.entity(made.splines[1]).is_none());
    for l in &lines {
        assert!(def.entity(*l).is_some());
    }
}

#[test]
fn splitting_a_piece_unlinks_first() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, false);
    let mut edit = edit_of(def, &mut params);
    edit.break_curve(b.a, BreakAt::At([20.0, 0.0]), BreakMode::Point)
        .unwrap();
    let (def, report) = edit.finish().unwrap();
    assert!(def.curve_fits.is_empty());
    assert!(def.entity(made.spline).is_some());
    assert!(report.notes.iter().any(|n| shown(n) == UNLINKED));
}

#[test]
fn convert_to_unlinked_sketch_geometry_keeps_the_spline() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    let before = control(&def, made.spline);
    let mut edit = edit_of(def, &mut params);
    let out = edit.convert_projected(&[Ref::Curve(made.spline)]).unwrap();
    assert_eq!(out.curve_fits, vec![made.fit.unwrap()]);
    assert!(out.converted.contains(&Ref::Curve(made.spline)));
    let (def, _) = edit.finish().unwrap();
    assert!(def.curve_fits.is_empty());
    assert_eq!(control(&def, made.spline).0, before.0);
    assert!(def.entity(b.a).is_some());
}

#[test]
fn edit_convert_to_curve_refits_within_the_new_tolerance() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    let id = made.fit.unwrap();
    // Tolerance 0.5, with room for the control points it needs: whether
    // the pieces' own budget (seven here) follows the jumps in curvature at
    // the arc's ends that closely is not this test's question.
    let settings = FitSettings {
        tolerance: Some(0.5),
        max_control_points: Some(20),
        ..def.curve_fits[0].settings.clone()
    };
    let mut edit = edit_of(def, &mut params);
    let edited = edit.edit_convert_to_curve(id, settings).unwrap();
    assert_eq!(edited.tolerance, 0.5);
    assert!(edited.deviation() <= 0.5, "{edited:?}");
    assert_eq!(edited.splines[0].0, made.spline, "the same id");
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.curve_fits[0].settings.tolerance, Some(0.5));
    assert_eq!(def.curve_fits[0].state, FitState::Current);
    let mut params2 = params.clone();
    let solved = edit_of(def.clone(), &mut params2).solved().unwrap();
    assert!(within(&solved, made.spline, &[b.a, b.arc, b.c], 0.5));

    // A change the fit cannot meet: refused, nothing changed.
    let settings = FitSettings {
        tolerance: Some(0.0001),
        max_control_points: Some(4),
        ..def.curve_fits[0].settings.clone()
    };
    let mut edit = edit_of(def.clone(), &mut params);
    assert!(edit.edit_convert_to_curve(id, settings).is_err());
    assert_eq!(edit.def, def);
}

#[test]
fn turning_a_piece_ordinary_keeps_the_link() {
    let mut params = Parameters::default();
    let (def, b, made) = converted(&mut params, true);
    let mut edit = edit_of(def, &mut params);
    edit.set_construction(&[b.a], false).unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(!def.entity(b.a).unwrap().construction);
    assert_eq!(def.curve_fits[0].splines(), vec![made.spline]);
    assert_eq!(def.curve_fits[0].state, FitState::Current);
}

#[test]
fn linked_needs_keep_originals_and_ordinary_pieces() {
    let mut params = Parameters::default();
    let mut edit = edit_of(SketchDef::default(), &mut params);
    let b = base(&mut edit, false);
    let before = edit.def.clone();
    let options = ConvertOptions {
        linked: true,
        ..ConvertOptions::default()
    };
    let error = edit
        .convert_to_curve_with(&[b.a, b.arc, b.c], &options)
        .unwrap_err();
    assert!(shown(&error).contains("Keep Originals"), "{error}");
    assert_eq!(edit.def, before);

    // A linked spline is no piece of another conversion.
    let made = edit
        .convert_to_curve_with(&[b.a, b.arc, b.c], &linked())
        .unwrap();
    let far = edit.add_point([60.0, 100.0]);
    let post = line(&mut edit, b.top, far);
    let before = edit.def.clone();
    let error = edit
        .convert_to_curve_with(&[made.spline, post], &linked())
        .unwrap_err();
    assert!(
        shown(&error).contains("follows its original pieces"),
        "{error}"
    );
    assert_eq!(edit.def, before);
}
