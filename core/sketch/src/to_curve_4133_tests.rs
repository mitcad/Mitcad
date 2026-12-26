// SPDX-License-Identifier: MIT
//! Convert to Curve's options (mitcad#4133, GitHub #1368 and #1369): mixed
//! paths of lines and arcs, a closed loop with arcs, Keep Originals,
//! Maximum Control Points, Keep Sharp Corners and the end conditions, on
//! the reporter's fixtures. Each test starts from a fresh fixture.

use std::f64::consts::PI;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::point_fit::{self, EndTangents, Ends};
use crate::to_curve::{ConvertOptions, EndCondition, curve_length, fit_budget};
use mitcad_model_base::notice::FeatureError;

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

fn line(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn tangent(edit: &mut SketchEdit, a: EntityUid, b: EntityUid, at: EntityUid) -> ConstraintUid {
    edit.add_constraint(ConstraintKind::Tangent { a, b, at: Some(at) })
}

/// What a person reads of a refusal.
fn shown(error: &str) -> String {
    FeatureError::from_text(error).message
}

/// The base fixture: line A from (0, 0) to (40, 0); an arc of radius 20
/// about (40, 20) from (40, 0) to (60, 20) on A's end point, Tangent to
/// A; line C from (60, 20) to (60, 60) on the arc's end point, Tangent to
/// the arc.
struct Base {
    a: EntityUid,
    arc: EntityUid,
    c: EntityUid,
    /// The points at (0, 0), (40, 0), (60, 20), (60, 60) and the arc's
    /// centre.
    origin: EntityUid,
    join: EntityUid,
    arc_end: EntityUid,
    top: EntityUid,
    center: EntityUid,
    /// The Tangent relations A–arc and arc–C.
    a_arc: ConstraintUid,
    arc_c: ConstraintUid,
}

fn base(edit: &mut SketchEdit) -> Base {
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
    let a_arc = tangent(edit, a, arc, join);
    let arc_c = tangent(edit, arc, c, arc_end);
    Base {
        a,
        arc,
        c,
        origin,
        join,
        arc_end,
        top,
        center,
        a_arc,
        arc_c,
    }
}

fn spline_control(edit: &SketchEdit, spline: EntityUid) -> Vec<EntityUid> {
    match &edit.def.entity(spline).unwrap().kind {
        EntityKind::Spline { control, .. } => control.clone(),
        other => panic!("not a spline: {other:?}"),
    }
}

fn solved_spline(edit: &SketchEdit, spline: EntityUid) -> crate::geometry::Nurbs {
    match &edit.solved().unwrap().curves[&spline] {
        Curve2::Nurbs(n) => n.clone(),
        other => panic!("not a spline: {other:?}"),
    }
}

fn unit(v: P2) -> P2 {
    let l = v[0].hypot(v[1]);
    [v[0] / l, v[1] / l]
}

/// The spline's direction leaving its start and arriving at its end.
fn end_directions(n: &crate::geometry::Nurbs) -> (P2, P2) {
    let (lo, hi) = n.domain();
    (unit(n.eval(lo)[1]), unit(n.eval(hi)[1]))
}

fn options() -> ConvertOptions {
    ConvertOptions::default()
}

#[test]
fn a_line_an_arc_and_a_line_become_one_spline_on_the_same_end_points() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let made = edit
        .convert_to_curve_with(&[b.c, b.a, b.arc], &options())
        .unwrap();
    // 5 % of the median piece length, 40.
    assert!((made.tolerance - 2.0).abs() < 1e-12, "{made:?}");
    assert!(made.deviation <= made.tolerance, "{made:?}");
    let control = spline_control(&edit, made.spline);
    let ends = [control[0], control[control.len() - 1]];
    assert!(
        ends == [b.origin, b.top] || ends == [b.top, b.origin],
        "{ends:?}"
    );
    // The pieces, the inner points and the relations among them went.
    for c in [b.a, b.arc, b.c] {
        assert!(edit.def.entity(c).is_none());
    }
    for p in [b.join, b.arc_end, b.center] {
        assert!(edit.def.entity(p).is_none());
    }
    assert_eq!(made.dropped.len(), 2, "{made:?}");
    assert!(made.dropped.contains(&b.a_arc) && made.dropped.contains(&b.arc_c));
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&b.origin], [0.0, 0.0]) < 1e-6);
    assert!(dist(solved.points[&b.top], [60.0, 60.0]) < 1e-6);
    assert_eq!(made.stretches.len(), 1);
    assert_eq!(made.stretches[0].pieces.len(), 3);
}

#[test]
fn two_arcs_and_a_closed_loop_with_arcs_convert() {
    // Two arcs in an S.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let s = edit.add_point([0.0, 0.0]);
    let m = edit.add_point([20.0, 0.0]);
    let e = edit.add_point([40.0, 0.0]);
    let c1 = edit.add_point([10.0, 0.0]);
    let c2 = edit.add_point([30.0, 0.0]);
    let first = edit.add_curve(EntityKind::Arc {
        center: c1,
        start: m,
        end: s,
    });
    let second = edit.add_curve(EntityKind::Arc {
        center: c2,
        start: m,
        end: e,
    });
    let made = edit
        .convert_to_curve_with(&[first, second], &options())
        .unwrap();
    assert!(made.deviation <= made.tolerance, "{made:?}");

    // The slot: two lines and two half circles, joined by Tangent
    // relations.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (made, area) = slot(&mut edit);
    assert!(made.closed);
    // The arcs' lengths are measured along their samples, a little short of
    // the exact 10π.
    let expected = 0.05 * 0.5 * (40.0 + 10.0 * PI);
    assert!((made.tolerance - expected).abs() < 1e-3, "{made:?}");
    assert!(made.deviation <= made.tolerance, "{made:?}");
    let control = spline_control(&edit, made.spline);
    assert_eq!(control[0], control[control.len() - 1]);
    let slot_area = 40.0 * 20.0 + PI * 100.0;
    assert!((area - slot_area).abs() < 0.05 * slot_area, "{area}");
}

/// Builds the slot of the Acceptance and converts it: lines (0, −10)–(40,
/// −10) and (40, 10)–(0, 10), half circles of radius 10 about (40, 0) and
/// (0, 0), with Tangent relations. The result and the region's area.
fn slot(edit: &mut SketchEdit) -> (crate::to_curve::ConvertedCurve, f64) {
    let p1 = edit.add_point([0.0, -10.0]);
    let p2 = edit.add_point([40.0, -10.0]);
    let p3 = edit.add_point([40.0, 10.0]);
    let p4 = edit.add_point([0.0, 10.0]);
    let right = edit.add_point([40.0, 0.0]);
    let left = edit.add_point([0.0, 0.0]);
    let bottom = line(edit, p1, p2);
    let right_arc = edit.add_curve(EntityKind::Arc {
        center: right,
        start: p2,
        end: p3,
    });
    let top = line(edit, p3, p4);
    let left_arc = edit.add_curve(EntityKind::Arc {
        center: left,
        start: p4,
        end: p1,
    });
    tangent(edit, bottom, right_arc, p2);
    tangent(edit, right_arc, top, p3);
    tangent(edit, top, left_arc, p4);
    tangent(edit, left_arc, bottom, p1);
    let made = edit
        .convert_to_curve_with(&[bottom, right_arc, top, left_arc], &options())
        .unwrap();
    let solved = edit.solved().unwrap();
    let spline = &solved.curves[&made.spline];
    let (lo, hi) = spline.domain();
    let points = spline.sample(lo, hi);
    let area = 0.5
        * points
            .windows(2)
            .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
            .sum::<f64>()
            .abs();
    (made, area)
}

#[test]
fn a_tangent_tie_at_an_end_moves_to_the_spline_or_is_refused_with_position() {
    // Converting A and the arc: C's Tangent to the arc at (60, 20) moves to
    // the spline, which arrives there along (0, 1).
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let made = edit
        .convert_to_curve_with(&[b.a, b.arc], &options())
        .unwrap();
    // The arc's length is measured along its samples, a little short of the
    // exact 10π.
    assert!(
        (made.tolerance - 0.05 * 0.5 * (40.0 + 10.0 * PI)).abs() < 1e-3,
        "{made:?}"
    );
    assert!(made.deviation <= made.tolerance, "{made:?}");
    assert_eq!(made.moved, vec![b.arc_c]);
    let k = edit
        .def
        .constraints
        .iter()
        .find(|k| k.id == b.arc_c)
        .unwrap();
    let ConstraintKind::Tangent { a, b: other, .. } = k.kind else {
        panic!("not a tangent: {k:?}");
    };
    assert!(
        (a, other) == (made.spline, b.c) || (a, other) == (b.c, made.spline),
        "{k:?}"
    );
    let control = spline_control(&edit, made.spline);
    assert_eq!(control[0], b.origin);
    assert_eq!(*control.last().unwrap(), b.arc_end);
    let spline = solved_spline(&edit, made.spline);
    let (_, arriving) = end_directions(&spline);
    assert!(dist(arriving, [0.0, 1.0]) < 1e-6, "{arriving:?}");

    // Position there: refused, naming C's Tangent; nothing changes.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let before = edit.def.clone();
    let asked = ConvertOptions {
        endpoint_conditions: vec![(b.arc_end, EndCondition::Position)],
        ..options()
    };
    let error = edit
        .convert_to_curve_with(&[b.a, b.arc], &asked)
        .unwrap_err();
    assert!(
        shown(&error).contains("a Tangent constraint at an end of the path ties it"),
        "{error}"
    );
    assert_eq!(edit.def, before);
}

#[test]
fn keep_originals_keeps_the_pieces_as_construction_with_their_relations() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let keep = ConvertOptions {
        keep_originals: true,
        ..options()
    };
    let made = edit.convert_to_curve_with(&[b.a, b.arc], &keep).unwrap();
    assert!(made.kept_originals);
    // The arc's length is measured along its samples, a little short of
    // the exact 10π.
    assert!((made.tolerance - 1.785398).abs() < 1e-3, "{made:?}");
    assert!(made.deviation <= made.tolerance, "{made:?}");
    for c in [b.a, b.arc] {
        assert!(edit.def.entity(c).unwrap().construction, "{c:?}");
    }
    assert!(!edit.def.entity(b.c).unwrap().construction);
    assert!(!edit.def.entity(made.spline).unwrap().construction);
    // The relations stay on the originals; C keeps its Tangent to the arc.
    for id in [b.a_arc, b.arc_c] {
        assert!(edit.def.constraints.iter().any(|k| k.id == id));
    }
    let k = edit
        .def
        .constraints
        .iter()
        .find(|k| k.id == b.arc_c)
        .unwrap();
    assert!(
        matches!(k.kind, ConstraintKind::Tangent { a, b: o, .. } if a == b.arc && o == b.c),
        "{k:?}"
    );
    assert!(made.removed_points.is_empty() && made.dropped.is_empty());
    let control = spline_control(&edit, made.spline);
    assert_eq!(control[0], b.origin);
    assert_eq!(*control.last().unwrap(), b.arc_end);
    edit.solved().unwrap();
}

#[test]
fn keep_originals_takes_dimensions_and_attachments_that_block_otherwise() {
    let setup = |edit: &mut SketchEdit| -> (Base, ConstraintUid, EntityUid) {
        let b = base(edit);
        let length = edit
            .add_dimension(DimensionKind::Length { line: b.a }, None, false, None)
            .unwrap();
        let below = edit.add_point([40.0, -10.0]);
        let d = line(edit, b.join, below);
        (b, length, d)
    };
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (b, _, _) = setup(&mut edit);
    let before = edit.def.clone();
    assert!(
        edit.convert_to_curve_with(&[b.a, b.arc, b.c], &options())
            .is_err()
    );
    assert_eq!(edit.def, before);

    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (b, length, d) = setup(&mut edit);
    let keep = ConvertOptions {
        keep_originals: true,
        ..options()
    };
    let made = edit
        .convert_to_curve_with(&[b.a, b.arc, b.c], &keep)
        .unwrap();
    assert!(made.deviation <= made.tolerance, "{made:?}");
    assert!(edit.def.dimensions.iter().any(|x| x.id == length));
    let EntityKind::Line { start, .. } = edit.def.entity(d).unwrap().kind else {
        panic!("D is gone");
    };
    assert_eq!(start, b.join);
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&b.join], [40.0, 0.0]) < 1e-6);
}

#[test]
fn kept_end_points_keep_their_fix_and_dimensions_with_and_without_originals() {
    for keep_originals in [false, true] {
        let mut params = Parameters::default();
        let mut edit = new_edit(&mut params);
        let b = base(&mut edit);
        edit.def.entity_mut(b.origin).unwrap().fixed = true;
        let anchor = edit.add_point([100.0, 100.0]);
        edit.def.entity_mut(anchor).unwrap().fixed = true;
        let across = edit
            .add_dimension(
                DimensionKind::HorizontalDistance {
                    a: crate::Ref::Point(anchor),
                    b: crate::Ref::Point(b.top),
                    signed: false,
                    reversed: false,
                },
                None,
                false,
                None,
            )
            .unwrap();
        let asked = ConvertOptions {
            keep_originals,
            ..options()
        };
        let made = edit
            .convert_to_curve_with(&[b.a, b.arc, b.c], &asked)
            .unwrap();
        assert!(edit.def.entity(b.origin).unwrap().fixed);
        assert!(edit.def.dimensions.iter().any(|d| d.id == across));
        let control = spline_control(&edit, made.spline);
        assert!(control.contains(&b.origin) && control.contains(&b.top));
        let solved = edit.solved().unwrap();
        assert!(dist(solved.points[&b.top], [60.0, 60.0]) < 1e-6);
    }
}

#[test]
fn a_construction_path_gives_a_construction_spline() {
    for keep_originals in [false, true] {
        let mut params = Parameters::default();
        let mut edit = new_edit(&mut params);
        let b = base(&mut edit);
        for c in [b.a, b.arc, b.c] {
            edit.def.entity_mut(c).unwrap().construction = true;
        }
        let asked = ConvertOptions {
            keep_originals,
            ..options()
        };
        let made = edit
            .convert_to_curve_with(&[b.a, b.arc, b.c], &asked)
            .unwrap();
        assert!(edit.def.entity(made.spline).unwrap().construction);
    }
}

/// Six lines through (50 cos 15i°, 50 sin 15i°), i = 0 … 6.
fn six_lines(edit: &mut SketchEdit) -> (Vec<EntityUid>, Vec<EntityUid>) {
    let ids: Vec<EntityUid> = (0..=6)
        .map(|i| {
            let a = (15.0 * i as f64).to_radians();
            edit.add_point([50.0 * a.cos(), 50.0 * a.sin()])
        })
        .collect();
    let lines = ids.windows(2).map(|w| line(edit, w[0], w[1])).collect();
    (lines, ids)
}

#[test]
fn the_budget_is_the_need_plus_three_or_maximum_control_points() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, _) = six_lines(&mut edit);
    let solved = edit.solved().unwrap();
    let curves: Vec<Curve2> = lines.iter().map(|c| solved.curves[c].clone()).collect();
    assert_eq!(fit_budget(&curves, None), 9);
    assert_eq!(fit_budget(&curves, Some(4)), 4);
    assert_eq!(fit_budget(&curves, Some(20)), 20);
    // The Auto tolerance on the six lines.
    let length = curve_length(&curves[0]);
    assert!((0.05 * length - 0.652631).abs() < 1e-6, "{length}");
}

#[test]
fn maximum_control_points_caps_the_fit_or_refuses_with_the_deviation() {
    // Four are enough for the Auto tolerance.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, _) = six_lines(&mut edit);
    let asked = ConvertOptions {
        max_control_points: Some(4),
        ..options()
    };
    let made = edit.convert_to_curve_with(&lines, &asked).unwrap();
    assert_eq!(made.control_points, 4, "{made:?}");
    assert!(made.deviation <= made.tolerance, "{made:?}");
    // Twenty are not for five corners within 0.01 mm.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, _) = six_lines(&mut edit);
    let before = edit.def.clone();
    let asked = ConvertOptions {
        tolerance: Some(0.01),
        max_control_points: Some(20),
        ..options()
    };
    let error = edit.convert_to_curve_with(&lines, &asked).unwrap_err();
    let message = shown(&error);
    assert!(
        message.contains("at most 20 control points") && message.contains(" mm off the path"),
        "{message}"
    );
    assert_eq!(edit.def, before);
    // Out of range.
    for n in [3, 61] {
        let asked = ConvertOptions {
            max_control_points: Some(n),
            ..options()
        };
        let error = asked.check().unwrap_err();
        assert!(shown(&error).contains("from 4 to 60"), "{error}");
    }
}

#[test]
fn a_circle_a_fork_and_two_crossed_lines_stay_refused_with_keep_originals() {
    let keep = ConvertOptions {
        keep_originals: true,
        ..options()
    };
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let center = edit.add_point([100.0, 0.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 5.0,
        start: 0.0,
    });
    let error = edit.curve_chain_with(&[b.a, circle], &keep).unwrap_err();
    assert!(shown(&error).contains("takes joined lines"), "{error}");
    let away = edit.add_point([40.0, -30.0]);
    let branch = line(&mut edit, b.join, away);
    let error = edit
        .curve_chain_with(&[b.a, b.arc, branch], &keep)
        .unwrap_err();
    assert!(shown(&error).contains("fork"), "{error}");
    // Two lines that cross without a common end point.
    let crossed = [[[0.0, 100.0], [10.0, 110.0]], [[0.0, 110.0], [10.0, 100.0]]].map(|ends| {
        let [start, end] = ends.map(|p| edit.add_point(p));
        line(&mut edit, start, end)
    });
    let error = edit.curve_chain_with(&crossed, &keep).unwrap_err();
    assert!(shown(&error).contains("do not join"), "{error}");
}

/// The six lines and a line (0, 50)–(0, 80) on the last one's end.
fn six_lines_and_a_post(edit: &mut SketchEdit) -> (Vec<EntityUid>, EntityUid, Vec<EntityUid>) {
    let (lines, ids) = six_lines(edit);
    let top = edit.add_point([0.0, 80.0]);
    let post = line(edit, ids[6], top);
    (lines, post, ids)
}

#[test]
fn keep_sharp_corners_converts_the_stretch_and_keeps_the_corner() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (lines, post, ids) = six_lines_and_a_post(&mut edit);
    let mut picked = lines.clone();
    picked.push(post);
    let asked = ConvertOptions {
        keep_corners: true,
        ..options()
    };
    let made = edit.convert_to_curve_with(&picked, &asked).unwrap();
    assert_eq!(made.splines.len(), 1, "{made:?}");
    assert_eq!(made.stretches.len(), 2, "{made:?}");
    let (converted, kept) = (&made.stretches[0], &made.stretches[1]);
    let (converted, kept) = if converted.spline.is_some() {
        (converted, kept)
    } else {
        (kept, converted)
    };
    assert_eq!(converted.pieces.len(), 6);
    assert_eq!(kept.pieces, vec![post]);
    assert!(kept.spline.is_none());
    // The post stays as it was, on the corner point.
    let EntityKind::Line { start, .. } = edit.def.entity(post).unwrap().kind else {
        panic!("the post is gone");
    };
    assert_eq!(start, ids[6]);
    let control = spline_control(&edit, made.spline);
    let spline = solved_spline(&edit, made.spline);
    let (leaving, arriving) = end_directions(&spline);
    let wanted = [-0.991445, 0.130526];
    if control[control.len() - 1] == ids[6] {
        assert!(dist(arriving, wanted) < 1e-6, "{arriving:?}");
    } else {
        assert_eq!(control[0], ids[6]);
        assert!(
            dist(leaving, [-wanted[0], -wanted[1]]) < 1e-6,
            "{leaving:?}"
        );
    }
    assert!(made.deviation <= made.tolerance, "{made:?}");
}

#[test]
fn keep_sharp_corners_is_all_or_nothing_and_refuses_a_closed_loop() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    // A straight pair at each end of the six lines: whichever way the path
    // runs, a stretch that fits comes before the one that does not.
    let (mut picked, ids) = six_lines(&mut edit);
    for (from, places) in [
        (ids[0], [[75.0, 0.0], [100.0, 0.0]]),
        (ids[6], [[0.0, 65.0], [0.0, 80.0]]),
    ] {
        let [near, far] = places.map(|p| edit.add_point(p));
        picked.push(line(&mut edit, from, near));
        picked.push(line(&mut edit, near, far));
    }
    let before = edit.def.clone();
    let asked = ConvertOptions {
        keep_corners: true,
        tolerance: Some(0.0001),
        max_control_points: Some(4),
        ..options()
    };
    let error = edit.convert_to_curve_with(&picked, &asked).unwrap_err();
    assert!(shown(&error).contains("control points"), "{error}");
    assert_eq!(edit.def, before);

    // Every join a corner: nothing to convert.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p: Vec<EntityUid> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]
        .iter()
        .map(|p| edit.add_point(*p))
        .collect();
    let zig = [line(&mut edit, p[0], p[1]), line(&mut edit, p[1], p[2])];
    let asked = ConvertOptions {
        keep_corners: true,
        ..options()
    };
    let error = edit.convert_to_curve_with(&zig, &asked).unwrap_err();
    assert!(shown(&error).contains("sharp corner"), "{error}");

    // A closed loop.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p: Vec<EntityUid> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
        .iter()
        .map(|p| edit.add_point(*p))
        .collect();
    let square: Vec<EntityUid> = (0..4)
        .map(|i| line(&mut edit, p[i], p[(i + 1) % 4]))
        .collect();
    let error = edit.curve_chain_with(&square, &asked).unwrap_err();
    assert!(shown(&error).contains("open path"), "{error}");
}

#[test]
fn end_conditions_name_the_path_s_ends_once() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let b = base(&mut edit);
    let pieces = [b.a, b.arc, b.c];
    let inner = ConvertOptions {
        endpoint_conditions: vec![(b.join, EndCondition::Tangent)],
        ..options()
    };
    let error = edit.curve_chain_with(&pieces, &inner).unwrap_err();
    assert!(shown(&error).contains("not an end of the path"), "{error}");
    let twice = ConvertOptions {
        endpoint_conditions: vec![
            (b.origin, EndCondition::Tangent),
            (b.origin, EndCondition::Position),
        ],
        ..options()
    };
    let error = edit.curve_chain_with(&pieces, &twice).unwrap_err();
    assert!(shown(&error).contains("two end conditions"), "{error}");
    // Tangent at both ends: the spline leaves along A and arrives along C.
    let both = ConvertOptions {
        endpoint_conditions: vec![
            (b.origin, EndCondition::Tangent),
            (b.top, EndCondition::Tangent),
        ],
        ..options()
    };
    let made = edit.convert_to_curve_with(&pieces, &both).unwrap();
    let spline = solved_spline(&edit, made.spline);
    let control = spline_control(&edit, made.spline);
    let (leaving, arriving) = end_directions(&spline);
    if control[0] == b.origin {
        assert!(dist(leaving, [1.0, 0.0]) < 1e-6, "{leaving:?}");
        assert!(dist(arriving, [0.0, 1.0]) < 1e-6, "{arriving:?}");
    } else {
        assert!(dist(leaving, [0.0, -1.0]) < 1e-6, "{leaving:?}");
        assert!(dist(arriving, [-1.0, 0.0]) < 1e-6, "{arriving:?}");
    }
}

#[test]
fn the_fit_keeps_end_tangents_it_is_given() {
    // A quarter circle sampled; the fit keeps the given end directions.
    let points: Vec<P2> = (0..=40)
        .map(|i| {
            let a = 0.5 * PI * i as f64 / 40.0;
            [10.0 * a.cos(), 10.0 * a.sin()]
        })
        .collect();
    let tangents = EndTangents {
        start: Some([0.0, 1.0]),
        end: Some([-1.0, 0.0]),
    };
    let fit = point_fit::fit_with(&points, 0.01, 20, Ends::Open, tangents).unwrap();
    assert!(fit.within, "{fit:?}");
    let n = fit.nurbs();
    let (leaving, arriving) = end_directions(&n);
    assert!(dist(leaving, [0.0, 1.0]) < 1e-9, "{leaving:?}");
    assert!(dist(arriving, [-1.0, 0.0]) < 1e-9, "{arriving:?}");
    assert!(point_fit::fit_with(&points, 0.01, 20, Ends::Closed, tangents).is_err());
}
