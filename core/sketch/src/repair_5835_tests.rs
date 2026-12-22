// SPDX-License-Identifier: MIT
//! Sketch repair for imported outlines (mitcad#5835) on the sketch edit:
//! Join Open Ends within the tolerance and bridging only when asked, an
//! arc's end kept where it is; Close with a Line; Remove Duplicates of
//! every kind; Merge Regions welding two overlapping squares and keeping a
//! counter; Fit to Lines and Arcs of a Bézier quarter circle and of a
//! polyline circle; Check Sketch's places, V-Carve's tolerated overlap and
//! its safe repairs; Clean Up in one edit.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::repair::{CleanUpOptions, Counts, DuplicateKind, JoinOptions};
use crate::repair_check::{CheckOptions, ProblemKind, unresolved};
use crate::repair_fit::LineArcOptions;
use mitcad_model_base::notice::FeatureError;

/// What a person reads of a refusal.
fn shown(error: &str) -> String {
    FeatureError::from_text(error).message
}

fn line(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> EntityUid {
    let (s, e) = (edit.add_point(a), edit.add_point(b));
    line_between(edit, s, e)
}

fn line_between(edit: &mut SketchEdit<'_>, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// A closed polygon of lines through `corners`, its corners shared.
fn polygon(edit: &mut SketchEdit<'_>, corners: &[P2]) -> Vec<EntityUid> {
    let points: Vec<EntityUid> = corners.iter().map(|p| edit.add_point(*p)).collect();
    (0..points.len())
        .map(|k| line_between(edit, points[k], points[(k + 1) % points.len()]))
        .collect()
}

/// The square from `a` to `b`.
fn square(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> Vec<EntityUid> {
    polygon(edit, &[a, [b[0], a[1]], b, [a[0], b[1]]])
}

fn counts(edit: &SketchEdit<'_>) -> Counts {
    edit.outline_counts(None).unwrap()
}

/// The sketch's curves (not points).
fn curve_count(edit: &SketchEdit<'_>) -> usize {
    edit.def.entities.iter().filter(|e| !e.is_point()).count()
}

fn at(edit: &SketchEdit<'_>, point: EntityUid) -> P2 {
    edit.existing_point(point).unwrap()
}

#[test]
fn ends_within_the_tolerance_join_and_wider_gaps_only_bridge_on_request() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A 20 mm square whose corner (20, 0) is 0.03 mm apart and whose
    // corner (20, 20) is 0.3 mm apart.
    line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let p = edit.add_point([20.03, 0.0]);
    let q = edit.add_point([20.0, 19.7]);
    line_between(&mut edit, p, q);
    let r = edit.add_point([20.0, 20.0]);
    let s = edit.add_point([0.0, 20.0]);
    line_between(&mut edit, r, s);
    let t = edit.add_point([0.0, 0.0]);
    line_between(&mut edit, s, t);
    // The square's first corner is not shared either: (0, 0) twice.
    assert_eq!(
        counts(&edit),
        Counts {
            open: 3,
            closed: 0,
            loose_ends: 6
        }
    );
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.before.open, 3);
    // (0, 0) and (20, 0) joined; the 0.3 mm gap is told, not closed.
    assert_eq!(joined.joined.len(), 2, "{joined:?}");
    assert!(joined.bridged.is_empty());
    assert_eq!(
        joined.after,
        Counts {
            open: 1,
            closed: 0,
            loose_ends: 2
        }
    );
    assert_eq!(joined.wider.len(), 1, "{joined:?}");
    assert!((joined.wider[0].width - 0.3).abs() < 1e-9);
    // Two lines met halfway.
    let corner = joined
        .joined
        .iter()
        .find(|j| j.at[0] > 10.0)
        .expect("the corner at 20, 0");
    assert!(dist(corner.at, [20.015, 0.0]) < 1e-9, "{corner:?}");
    // Bridged on request.
    let bridged = edit
        .join_open_ends(
            None,
            &JoinOptions {
                bridge: Some(0.5),
                ..JoinOptions::default()
            },
        )
        .unwrap();
    assert_eq!(bridged.bridged.len(), 1);
    assert_eq!(
        bridged.after,
        Counts {
            open: 0,
            closed: 1,
            loose_ends: 0
        }
    );
    edit.finish().unwrap();
}

#[test]
fn an_arcs_end_stays_and_the_lines_end_moves_onto_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let c = edit.add_point([0.0, 0.0]);
    let a0 = edit.add_point([10.0, 0.0]);
    let a1 = edit.add_point([0.0, 10.0]);
    edit.add_curve(EntityKind::Arc {
        center: c,
        start: a0,
        end: a1,
    });
    let l = line(&mut edit, [10.02, 0.01], [10.0, -10.0]);
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.joined.len(), 1);
    assert_eq!(joined.joined[0].kept, a0);
    assert_eq!(at(&edit, a0), [10.0, 0.0]);
    let Some((start, _)) = edit.def.entity(l).unwrap().kind.ends() else {
        panic!("a line");
    };
    assert_eq!(start, a0);
    edit.finish().unwrap();
}

#[test]
fn close_with_a_line_closes_one_open_chain_and_refuses_in_words() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let p: Vec<EntityUid> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
        .iter()
        .map(|q| edit.add_point(*q))
        .collect();
    let first = line_between(&mut edit, p[0], p[1]);
    line_between(&mut edit, p[1], p[2]);
    line_between(&mut edit, p[2], p[3]);
    let closed = edit.close_with_line(first).unwrap();
    assert!(closed.line.is_some());
    assert!((closed.gap - 10.0).abs() < 1e-9);
    assert_eq!(closed.after.closed, 1);
    assert_eq!(closed.after.open, 0);
    // Closed already.
    let error = edit.close_with_line(first).unwrap_err();
    assert_eq!(shown(&error), "the outline is closed already");
    // A single line.
    let alone = line(&mut edit, [30.0, 0.0], [40.0, 0.0]);
    let error = edit.close_with_line(alone).unwrap_err();
    assert_eq!(
        shown(&error),
        "a single line cannot be closed with another line"
    );
    edit.finish().unwrap();
}

#[test]
fn remove_duplicates_takes_repeats_overlaps_and_pieces_of_no_length() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A line drawn twice, the second the other way round.
    let a = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut edit, [10.0, 0.0], [0.0, 0.0]);
    // A line lying on a longer one.
    let long = line(&mut edit, [0.0, 5.0], [20.0, 5.0]);
    let on = line(&mut edit, [5.0, 5.0], [8.0, 5.0]);
    // An arc drawn twice.
    let c1 = edit.add_point([0.0, 30.0]);
    let s1 = edit.add_point([5.0, 30.0]);
    let e1 = edit.add_point([0.0, 35.0]);
    let arc = edit.add_curve(EntityKind::Arc {
        center: c1,
        start: s1,
        end: e1,
    });
    let c2 = edit.add_point([0.0, 30.0]);
    let s2 = edit.add_point([5.0, 30.0]);
    let e2 = edit.add_point([0.0, 35.0]);
    let again = edit.add_curve(EntityKind::Arc {
        center: c2,
        start: s2,
        end: e2,
    });
    // Two lines joined by a piece of no length.
    let p = edit.add_point([30.0, 0.0]);
    let q = edit.add_point([35.0, 0.0]);
    let q2 = edit.add_point([35.0, 0.0]);
    let r = edit.add_point([40.0, 0.0]);
    let left = line_between(&mut edit, p, q);
    let zero = line_between(&mut edit, q, q2);
    let right = line_between(&mut edit, q2, r);
    let removed = edit.remove_duplicates(None, false).unwrap();
    let how = |curve: EntityUid| {
        removed
            .iter()
            .find(|d| d.curve == curve)
            .map(|d| (d.how, d.kept))
    };
    assert_eq!(how(zero), Some((DuplicateKind::ZeroLength, None)));
    assert_eq!(how(b), Some((DuplicateKind::Same, Some(a))));
    assert_eq!(how(again), Some((DuplicateKind::Same, Some(arc))));
    assert_eq!(how(on), Some((DuplicateKind::On, Some(long))));
    assert_eq!(removed.len(), 4, "{removed:?}");
    // The lines either side of the piece of no length share its end.
    let ends = |id: EntityUid| edit.def.entity(id).unwrap().kind.ends().unwrap();
    assert_eq!(ends(left).1, ends(right).0);
    // Nothing more to remove.
    assert!(edit.remove_duplicates(None, false).unwrap().is_empty());
    edit.finish().unwrap();
}

#[test]
fn merge_regions_welds_two_overlapping_squares_and_keeps_a_counter() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    square(&mut edit, [0.0, 0.0], [10.0, 10.0]);
    square(&mut edit, [5.0, 5.0], [15.0, 15.0]);
    // A counter inside the first square, crossing nothing.
    let counter = square(&mut edit, [1.0, 1.0], [3.0, 3.0]);
    let merged = edit.merge_regions(None).unwrap();
    assert_eq!(merged.groups, 1);
    assert_eq!(merged.outlines, 2);
    // The two sides inside the other square went.
    assert_eq!(
        counts(&edit),
        Counts {
            open: 0,
            closed: 2,
            loose_ends: 0
        }
    );
    // The union's eight sides and the counter's four.
    assert_eq!(curve_count(&edit), 12);
    for id in counter {
        assert!(edit.def.entity(id).is_some());
    }
    // Nothing crosses any more.
    let problems = edit.check_sketch(None, &CheckOptions::default()).unwrap();
    assert_eq!(unresolved(&problems), 0, "{problems:?}");
    edit.finish().unwrap();
}

#[test]
fn fit_to_lines_and_arcs_makes_arcs_of_a_bezier_and_a_circle_of_a_polyline() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A cubic Bézier quarter circle of radius 10 (within 0.003 mm), its
    // ends joined at corners to two lines.
    let k = 0.552_284_749_8 * 10.0;
    let ends = [edit.add_point([10.0, 0.0]), edit.add_point([0.0, 10.0])];
    let control = vec![
        ends[0],
        edit.add_point([10.0, k]),
        edit.add_point([k, 10.0]),
        ends[1],
    ];
    let bezier = edit.add_curve(EntityKind::Spline {
        degree: 3,
        control,
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    });
    let below = edit.add_point([20.0, 0.0]);
    let left = edit.add_point([0.0, 20.0]);
    let l1 = line_between(&mut edit, below, ends[0]);
    let l2 = line_between(&mut edit, ends[1], left);
    // A closed polyline of 36 lines round a circle of radius 5 at (40, 0).
    let corners: Vec<P2> = (0..36)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 36.0;
            [40.0 + 5.0 * a.cos(), 5.0 * a.sin()]
        })
        .collect();
    polygon(&mut edit, &corners);
    let fitted = edit
        .fit_lines_and_arcs(
            None,
            &LineArcOptions {
                tolerance: 0.01,
                ..LineArcOptions::default()
            },
        )
        .unwrap();
    assert!(fitted.replaced.contains(&bezier));
    assert_eq!(fitted.circles, 1, "{fitted:?}");
    assert!(fitted.arcs >= 1, "{fitted:?}");
    assert!(fitted.deviation <= 0.01 + 1e-9, "{fitted:?}");
    assert!(edit.def.entity(bezier).is_none());
    // The lines on either side stay joined to the new arcs.
    assert!(edit.def.entity(l1).is_some() && edit.def.entity(l2).is_some());
    assert_eq!(
        counts(&edit),
        Counts {
            open: 1,
            closed: 1,
            loose_ends: 2
        }
    );
    let arcs = edit
        .def
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Arc { .. }))
        .count();
    assert_eq!(arcs, fitted.arcs);
    edit.finish().unwrap();
}

#[test]
fn keep_originals_leaves_the_fitted_curves_as_construction() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let corners: Vec<P2> = (0..24)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 24.0;
            [8.0 * a.cos(), 8.0 * a.sin()]
        })
        .collect();
    let lines = polygon(&mut edit, &corners);
    let fitted = edit
        .fit_lines_and_arcs(
            None,
            &LineArcOptions {
                tolerance: 0.5,
                keep_originals: true,
                ..LineArcOptions::default()
            },
        )
        .unwrap();
    assert_eq!(fitted.circles, 1);
    for id in lines {
        assert!(edit.def.entity(id).unwrap().construction);
    }
    edit.finish().unwrap();
}

#[test]
fn check_sketch_finds_each_kind_and_v_carve_tolerates_overlapping_outlines() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Two overlapping squares: two crossings.
    square(&mut edit, [0.0, 0.0], [10.0, 10.0]);
    square(&mut edit, [5.0, 5.0], [15.0, 15.0]);
    // A bow tie crossing itself.
    polygon(
        &mut edit,
        &[[30.0, 0.0], [40.0, 10.0], [40.0, 0.0], [30.0, 10.0]],
    );
    // An open line: two loose ends.
    line(&mut edit, [50.0, 0.0], [60.0, 0.0]);
    // A line drawn twice and a piece of no length.
    line(&mut edit, [0.0, 30.0], [10.0, 30.0]);
    line(&mut edit, [0.0, 30.0], [10.0, 30.0]);
    line(&mut edit, [20.0, 30.0], [20.0, 30.0]);
    let problems = edit.check_sketch(None, &CheckOptions::default()).unwrap();
    let count = |kind: ProblemKind| problems.iter().filter(|p| p.kind == kind).count();
    assert_eq!(count(ProblemKind::Crossing), 2, "{problems:?}");
    assert_eq!(count(ProblemKind::SelfIntersection), 1, "{problems:?}");
    assert_eq!(count(ProblemKind::Duplicate), 1, "{problems:?}");
    assert_eq!(count(ProblemKind::ZeroLength), 1, "{problems:?}");
    // The open line's ends and the doubled line's (once: the repeat's
    // ends are the line's).
    assert_eq!(count(ProblemKind::LooseEnd), 2 + 2, "{problems:?}");
    let crossing = problems
        .iter()
        .find(|p| p.kind == ProblemKind::Crossing)
        .unwrap();
    assert!(
        dist(crossing.at, [5.0, 10.0]) < 1e-6 || dist(crossing.at, [10.0, 5.0]) < 1e-6,
        "{crossing:?}"
    );
    // V-Carve takes the squares' overlap, not the bow tie.
    let v_carve = edit
        .check_sketch(None, &CheckOptions { v_carve: true })
        .unwrap();
    let tolerated: Vec<_> = v_carve.iter().filter(|p| p.tolerated).collect();
    assert_eq!(tolerated.len(), 2, "{v_carve:?}");
    assert!(tolerated.iter().all(|p| p.kind == ProblemKind::Crossing));
    // The safe repairs: the doubled line and the piece of no length only.
    let repaired = edit.remove_duplicates(None, true).unwrap();
    assert_eq!(repaired.len(), 2, "{repaired:?}");
    let after = edit.check_sketch(None, &CheckOptions::default()).unwrap();
    assert!(
        !after
            .iter()
            .any(|p| matches!(p.kind, ProblemKind::Duplicate | ProblemKind::ZeroLength))
    );
    edit.finish().unwrap();
}

#[test]
fn clean_up_repairs_a_messy_drawing_in_one_edit() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // A square drawn as four loose lines with gaps of up to 0.04 mm, one
    // side twice, and an overlapping second square.
    line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    line(&mut edit, [10.04, 0.0], [10.0, 10.0]);
    line(&mut edit, [10.0, 10.02], [0.0, 10.0]);
    line(&mut edit, [0.0, 10.0], [0.0, 0.03]);
    line(&mut edit, [0.0, 10.0], [0.0, 0.03]);
    square(&mut edit, [5.0, 5.0], [15.0, 15.0]);
    let options = CleanUpOptions {
        merge_regions: true,
        ..CleanUpOptions::default()
    };
    let cleaned = edit.clean_up(None, &options).unwrap();
    assert_eq!(cleaned.duplicates.len(), 1, "{cleaned:?}");
    assert_eq!(cleaned.joined.joined.len(), 4, "{cleaned:?}");
    assert_eq!(cleaned.merged.as_ref().map(|m| m.groups), Some(1));
    assert_eq!(
        cleaned.after,
        Counts {
            open: 0,
            closed: 1,
            loose_ends: 0
        }
    );
    assert_eq!(unresolved(&cleaned.problems), 0, "{:?}", cleaned.problems);
    assert!(cleaned.changed());
    edit.finish().unwrap();
}

#[test]
fn the_repairs_refuse_in_words() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let guide = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    edit.set_construction(&[guide], true).unwrap();
    let error = edit
        .join_open_ends(Some(&[guide]), &JoinOptions::default())
        .unwrap_err();
    assert!(
        shown(&error).starts_with("none of the picked curves can be repaired"),
        "{error}"
    );
    let error = edit
        .join_open_ends(
            None,
            &JoinOptions {
                tolerance: 0.0,
                bridge: None,
            },
        )
        .unwrap_err();
    assert_eq!(shown(&error), "the tolerance must be more than zero");
    let error = edit
        .join_open_ends(
            None,
            &JoinOptions {
                tolerance: 0.05,
                bridge: Some(0.01),
            },
        )
        .unwrap_err();
    assert_eq!(
        shown(&error),
        "the widest gap to bridge must be more than the tolerance"
    );
    let error = edit
        .fit_lines_and_arcs(
            None,
            &LineArcOptions {
                max_angle: 0.0,
                ..LineArcOptions::default()
            },
        )
        .unwrap_err();
    assert_eq!(
        shown(&error),
        "Max Angle must be more than 0 and at most 180 degrees"
    );
}
