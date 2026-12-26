// SPDX-License-Identifier: MIT
//! A Fit Point Spline whose own two ends a Coincident holds together
//! (mitcad#6586), replaced by Fit to Lines and Arcs (mitcad#6870): the
//! Coincident and the two points go with it, a point something else names
//! stays, and with Keep Originals all of it stays. The same for ends held
//! between two of the curves that go, and for the pieces Merge Regions
//! removes.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::repair::{CleanUpOptions, CleanedUp, Counts, JoinOptions};
use crate::repair_fit::LineArcOptions;
use crate::spline_tangents::TangentChange;

/// A loop whose ends are 0.04 mm apart.
const LOOP: [P2; 5] = [
    [0.0, 0.0],
    [12.0, 8.0],
    [24.0, 0.0],
    [12.0, -8.0],
    [0.04, 0.0],
];
/// The ends' own tangents: one direction, so the loop runs smoothly through
/// the joint, and two lengths.
const OUT: P2 = [0.0, 1.0];
const BACK: P2 = [0.0, 0.8];

const ONE_CLOSED: Counts = Counts {
    open: 0,
    closed: 1,
    loose_ends: 0,
};

fn smooth_loop(edit: &mut SketchEdit<'_>) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = LOOP.iter().map(|p| edit.add_point(*p)).collect();
    let curve = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    for (point, tangent) in [(points[0], OUT), (points[4], BACK)] {
        edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
            .unwrap();
    }
    (curve, points)
}

/// Clean Up of the whole sketch with Fit to Lines and Arcs: the spline's
/// ends held by a Coincident, the spline fitted, one closed outline.
fn clean_up(edit: &mut SketchEdit<'_>, curve: EntityUid, keep_originals: bool) -> CleanedUp {
    let options = CleanUpOptions {
        fit: Some(LineArcOptions {
            keep_originals,
            ..LineArcOptions::default()
        }),
        ..CleanUpOptions::default()
    };
    let cleaned = edit.clean_up(None, &options).unwrap();
    assert_eq!(cleaned.joined.joined.len(), 1, "{cleaned:?}");
    assert!(cleaned.joined.joined[0].held.is_some(), "{cleaned:?}");
    let fitted = cleaned.fitted.as_ref().expect("fitted");
    assert_eq!(fitted.replaced, [curve], "{cleaned:?}");
    assert!(!fitted.made.is_empty(), "{cleaned:?}");
    assert_eq!(cleaned.after, ONE_CLOSED, "{cleaned:?}");
    cleaned
}

/// The points no curve uses.
fn lone_points(edit: &SketchEdit<'_>) -> Vec<EntityUid> {
    let used: Vec<EntityUid> = edit
        .def
        .entities
        .iter()
        .filter(|e| !e.is_point())
        .flat_map(|e| e.kind.points())
        .collect();
    edit.def
        .entities
        .iter()
        .filter(|e| e.is_point() && !used.contains(&e.id))
        .map(|e| e.id)
        .collect()
}

/// A driving distance, as it is now, from `point` to a new point.
fn dimensioned(edit: &mut SketchEdit<'_>, point: EntityUid, to: P2) -> (EntityUid, ConstraintUid) {
    let other = edit.add_point(to);
    let kind = DimensionKind::Distance {
        a: Ref::Point(point),
        b: Ref::Point(other),
    };
    (other, edit.add_dimension(kind, None, false, None).unwrap())
}

#[test]
fn clean_up_leaves_nothing_of_a_fitted_spline_with_held_ends() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = smooth_loop(&mut edit);
    clean_up(&mut edit, c, false);
    assert!(edit.def.entity(c).is_none());
    for point in p {
        assert!(edit.def.entity(point).is_none(), "{point:?}");
    }
    assert!(lone_points(&edit).is_empty());
    assert!(edit.def.constraints.is_empty());
    edit.finish().unwrap();
}

#[test]
fn an_end_dimensioned_to_another_point_stays_with_its_dimension() {
    for (named, other) in [(0, 4), (4, 0)] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (c, p) = smooth_loop(&mut edit);
        let (to, dimension) = dimensioned(&mut edit, p[named], [-10.0, 0.0]);
        clean_up(&mut edit, c, false);
        assert!(edit.def.entity(p[other]).is_none());
        assert_eq!(lone_points(&edit), [p[named], to]);
        assert!(edit.def.constraints.is_empty());
        let (def, _) = edit.finish().unwrap();
        assert_eq!(def.dimensions.len(), 1);
        assert_eq!(def.dimensions[0].id, dimension);
        assert_eq!(
            def.dimensions[0].kind,
            DimensionKind::Distance {
                a: Ref::Point(p[named]),
                b: Ref::Point(to),
            }
        );
    }
}

#[test]
fn two_dimensioned_ends_stay_held_together() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = smooth_loop(&mut edit);
    let (left, _) = dimensioned(&mut edit, p[0], [-10.0, 0.0]);
    let (below, _) = dimensioned(&mut edit, p[4], [0.0, -10.0]);
    clean_up(&mut edit, c, false);
    assert_eq!(lone_points(&edit), [p[0], p[4], left, below]);
    assert_eq!(edit.def.dimensions.len(), 2);
    let kinds: Vec<&ConstraintKind> = edit.def.constraints.iter().map(|c| &c.kind).collect();
    assert_eq!(kinds, [&ConstraintKind::coincident(p[4], Ref::Point(p[0]))]);
    edit.finish().unwrap();
}

#[test]
fn the_end_that_stays_is_fixed_when_the_one_that_goes_was() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = smooth_loop(&mut edit);
    let (to, _) = dimensioned(&mut edit, p[4], [-10.0, 0.0]);
    edit.set_fixed(&[Ref::Point(p[0])], true).unwrap();
    clean_up(&mut edit, c, false);
    assert!(edit.def.entity(p[0]).is_none());
    assert_eq!(lone_points(&edit), [p[4], to]);
    assert!(edit.def.entity(p[4]).unwrap().fixed);
    assert!(dist(edit.existing_point(p[4]).unwrap(), LOOP[0]) < 1e-6);
    edit.finish().unwrap();
}

#[test]
fn keep_originals_keeps_the_spline_its_points_and_the_coincident() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = smooth_loop(&mut edit);
    let held = clean_up(&mut edit, c, true).joined.joined[0].held.unwrap();
    let (def, _) = edit.finish().unwrap();
    let spline = def.entity(c).expect("the spline stays");
    assert!(spline.construction);
    assert_eq!(spline.kind.points(), p);
    for point in &p {
        assert!(def.entity(*point).is_some(), "{point:?}");
    }
    assert_eq!(def.constraints.len(), 1);
    assert_eq!(def.constraints[0].id, held);
    assert_eq!(
        def.constraints[0].kind,
        ConstraintKind::coincident(p[4], Ref::Point(p[0]))
    );
}

/// Fit to Lines and Arcs run alone, the ends held before.
#[test]
fn fit_alone_takes_ends_held_before() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = smooth_loop(&mut edit);
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert!(joined.joined[0].held.is_some(), "{joined:?}");
    let fitted = edit
        .fit_lines_and_arcs(None, &LineArcOptions::default())
        .unwrap();
    assert_eq!(fitted.replaced, [c], "{fitted:?}");
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    for end in [p[0], p[4]] {
        assert!(edit.def.entity(end).is_none(), "{end:?}");
    }
    assert!(lone_points(&edit).is_empty());
    assert!(edit.def.constraints.is_empty());
    edit.finish().unwrap();
}

/// Two splines that make one loop, a Coincident at each of the two joints:
/// both go with the splines.
#[test]
fn fit_takes_the_joints_held_between_two_splines() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let down: P2 = [-OUT[0], -OUT[1]];
    let mut curves = Vec::new();
    let mut ends = Vec::new();
    for (places, first, last) in [
        ([LOOP[0], LOOP[1], LOOP[2]], OUT, down),
        ([LOOP[2], LOOP[3], LOOP[0]], down, OUT),
    ] {
        let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
        let curve = edit.add_curve(EntityKind::FittedSpline {
            points: points.clone(),
            closed: false,
            tangents: Vec::new(),
        });
        for (point, tangent) in [(points[0], first), (points[2], last)] {
            edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
                .unwrap();
        }
        curves.push(curve);
        ends.push((points[0], points[2]));
    }
    edit.add_constraint(ConstraintKind::coincident(ends[1].0, Ref::Point(ends[0].1)));
    edit.add_constraint(ConstraintKind::coincident(ends[1].1, Ref::Point(ends[0].0)));
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    let fitted = edit
        .fit_lines_and_arcs(None, &LineArcOptions::default())
        .unwrap();
    assert_eq!(fitted.replaced, curves, "{fitted:?}");
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    for (start, end) in ends {
        assert!(edit.def.entity(start).is_none(), "{start:?}");
        assert!(edit.def.entity(end).is_none(), "{end:?}");
    }
    assert!(lone_points(&edit).is_empty());
    assert!(edit.def.constraints.is_empty());
    edit.finish().unwrap();
}

/// The four lines of a square, each between two of `corners`' points.
fn square(edit: &mut SketchEdit<'_>, corners: [(EntityUid, EntityUid); 4]) {
    for (start, end) in corners {
        edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        });
    }
}

/// Merge Regions removes the two pieces that met at a corner of two held
/// points, inside the other outline.
#[test]
fn merge_regions_leaves_nothing_of_held_ends_inside_the_other_outline() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let first = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]].map(|at| edit.add_point(at));
    square(
        &mut edit,
        [0, 1, 2, 3].map(|k| (first[k], first[(k + 1) % 4])),
    );
    // The second square's corner inside the first is two points.
    let second = [
        [5.0, 5.0],
        [15.0, 5.0],
        [15.0, 15.0],
        [5.0, 15.0],
        [5.0, 5.0],
    ]
    .map(|at| edit.add_point(at));
    square(&mut edit, [0, 1, 2, 3].map(|k| (second[k], second[k + 1])));
    let (out, back) = (second[0], second[4]);
    edit.add_constraint(ConstraintKind::coincident(back, Ref::Point(out)));
    let merged = edit.merge_regions(None).unwrap();
    assert_eq!((merged.groups, merged.outlines), (1, 2), "{merged:?}");
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    for end in [out, back] {
        assert!(edit.def.entity(end).is_none(), "{end:?}");
    }
    assert!(lone_points(&edit).is_empty());
    edit.finish().unwrap();
}
