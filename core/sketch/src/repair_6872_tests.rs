// SPDX-License-Identifier: MIT
//! Fit to Lines and Arcs of a loop with one sharp corner (mitcad#6872,
//! found with GitHub mitcad/Mitcad#1920): the new outline ends at the old
//! corner point, so a line there stays joined and a dimension holds it; two
//! ends held by a Coincident become one point, or stay two with Keep
//! Originals; two ends nothing holds together stay two.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::repair::{Counts, JoinOptions};
use crate::repair_fit::{LineArcOptions, LinesAndArcs};
use crate::spline_tangents::TangentChange;

const ONE_CLOSED: Counts = Counts {
    open: 0,
    closed: 1,
    loose_ends: 0,
};

/// A teardrop drawn as one spline from the point `start` to the point `end`,
/// both at the origin, where it turns by 106 degrees. Its fit begins and
/// ends with an arc, and arcs end exactly at the spline's ends.
fn teardrop(edit: &mut SketchEdit<'_>, start: EntityUid, end: EntityUid) -> EntityUid {
    let control = vec![
        start,
        edit.add_point([20.0, 15.0]),
        edit.add_point([20.0, -15.0]),
        end,
    ];
    edit.add_curve(EntityKind::Spline {
        degree: 3,
        control,
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    })
}

/// A Fit Point Spline loop whose ends meet at a corner, each with a tangent
/// of its own, held together by the Coincident Join Open Ends adds: the
/// curve and its two end points.
fn held_loop(edit: &mut SketchEdit<'_>) -> (EntityUid, [EntityUid; 2]) {
    let points: Vec<EntityUid> = [
        [0.0, 0.0],
        [12.0, 8.0],
        [24.0, 0.0],
        [12.0, -8.0],
        [0.04, 0.0],
    ]
    .into_iter()
    .map(|p| edit.add_point(p))
    .collect();
    let curve = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    for (point, tangent) in [(points[0], [0.9, 0.5]), (points[4], [-1.1, 0.4])] {
        edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
            .unwrap();
    }
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.joined.len(), 1, "{joined:?}");
    assert!(joined.joined[0].held.is_some(), "{joined:?}");
    (curve, [points[0], points[4]])
}

/// Fits the whole sketch, whose one spline is `curve`.
fn fit(edit: &mut SketchEdit<'_>, curve: EntityUid, keep_originals: bool) -> LinesAndArcs {
    let options = LineArcOptions {
        keep_originals,
        ..LineArcOptions::default()
    };
    let fitted = edit.fit_lines_and_arcs(None, &options).unwrap();
    assert_eq!(fitted.replaced, [curve], "{fitted:?}");
    assert!(fitted.made.len() >= 2, "{fitted:?}");
    fitted
}

/// How many of the curves `made` end at `point`.
fn ending_at(edit: &SketchEdit<'_>, made: &[EntityUid], point: EntityUid) -> usize {
    made.iter()
        .filter_map(|id| edit.def.entity(*id)?.kind.ends())
        .map(|(s, t)| usize::from(s == point) + usize::from(t == point))
        .sum()
}

/// The first and the last new curve are arcs, so that they met exactly.
fn arcs_at_the_corner(edit: &SketchEdit<'_>, made: &[EntityUid]) {
    for id in [made[0], made[made.len() - 1]] {
        let kind = &edit.def.entity(id).unwrap().kind;
        assert!(matches!(kind, EntityKind::Arc { .. }), "{kind:?}");
    }
}

/// The sketch's points at the origin.
fn at_the_corner(edit: &SketchEdit<'_>) -> Vec<EntityUid> {
    edit.def
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Point { at } if dist(at, [0.0, 0.0]) < 0.1))
        .map(|e| e.id)
        .collect()
}

/// A driving distance, as it is now, from `point` to a new point.
fn dimensioned(edit: &mut SketchEdit<'_>, point: EntityUid, to: P2) -> DimensionKind {
    let other = edit.add_point(to);
    let kind = DimensionKind::Distance {
        a: Ref::Point(point),
        b: Ref::Point(other),
    };
    edit.add_dimension(kind.clone(), None, false, None).unwrap();
    kind
}

#[test]
fn a_line_that_ends_at_the_corner_stays_joined() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let corner = edit.add_point([0.0, 0.0]);
    let curve = teardrop(&mut edit, corner, corner);
    let away = edit.add_point([-10.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: away,
        end: corner,
        centerline: false,
    });
    let before = edit.outline_counts(None).unwrap();
    let fitted = fit(&mut edit, curve, false);
    arcs_at_the_corner(&edit, &fitted.made);
    assert!(edit.def.entity(curve).is_none());
    assert_eq!(
        edit.def.entity(line).unwrap().kind.ends(),
        Some((away, corner))
    );
    assert_eq!(ending_at(&edit, &fitted.made, corner), 2, "{fitted:?}");
    assert_eq!(at_the_corner(&edit), [corner]);
    assert_eq!(edit.outline_counts(None).unwrap(), before);
    edit.finish().unwrap();
}

#[test]
fn a_dimension_on_the_corner_holds_the_new_outline() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let corner = edit.add_point([0.0, 0.0]);
    let curve = teardrop(&mut edit, corner, corner);
    let dimension = dimensioned(&mut edit, corner, [-10.0, 0.0]);
    let fitted = fit(&mut edit, curve, false);
    arcs_at_the_corner(&edit, &fitted.made);
    assert_eq!(ending_at(&edit, &fitted.made, corner), 2, "{fitted:?}");
    assert_eq!(at_the_corner(&edit), [corner]);
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.dimensions.len(), 1);
    assert_eq!(def.dimensions[0].kind, dimension);
}

/// Either of the two held ends dimensioned: that one is the new corner.
#[test]
fn held_ends_become_the_dimensioned_point() {
    for named in [0, 1] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (curve, ends) = held_loop(&mut edit);
        let dimension = dimensioned(&mut edit, ends[named], [-10.0, 0.0]);
        let fitted = fit(&mut edit, curve, false);
        assert_eq!(
            ending_at(&edit, &fitted.made, ends[named]),
            2,
            "end {named}: {fitted:?}"
        );
        assert_eq!(at_the_corner(&edit), [ends[named]], "end {named}");
        assert!(edit.def.constraints.is_empty(), "end {named}");
        assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
        let (def, _) = edit.finish().unwrap();
        assert_eq!(def.dimensions.len(), 1);
        assert_eq!(def.dimensions[0].kind, dimension);
    }
}

/// A line at each of the two held ends: both stay joined.
#[test]
fn lines_at_both_held_ends_stay_joined() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (curve, ends) = held_loop(&mut edit);
    let mut lines = Vec::new();
    for (end, to) in ends.into_iter().zip([[-10.0, 5.0], [-10.0, -5.0]]) {
        let start = edit.add_point(to);
        lines.push(edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        }));
    }
    let before = edit.outline_counts(None).unwrap();
    let fitted = fit(&mut edit, curve, false);
    let corner = at_the_corner(&edit);
    assert_eq!(corner.len(), 1, "{corner:?}");
    assert_eq!(ending_at(&edit, &fitted.made, corner[0]), 2, "{fitted:?}");
    assert_eq!(ending_at(&edit, &lines, corner[0]), 2);
    assert_eq!(edit.outline_counts(None).unwrap(), before);
    edit.finish().unwrap();
}

#[test]
fn keep_originals_leaves_the_held_ends_and_the_outline_on_them() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (curve, ends) = held_loop(&mut edit);
    let held = edit.def.constraints.clone();
    let fitted = fit(&mut edit, curve, true);
    let spline = edit.def.entity(curve).expect("the spline stays");
    assert!(spline.construction);
    assert_eq!(spline.kind.ends(), Some((ends[0], ends[1])));
    for end in ends {
        assert_eq!(ending_at(&edit, &fitted.made, end), 1, "{fitted:?}");
    }
    assert_eq!(at_the_corner(&edit), ends);
    assert_eq!(edit.def.constraints, held);
    assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED);
    edit.finish().unwrap();
}

/// Two ends at one place that nothing holds together: the new curves end at
/// each as the spline did, and the outline is as open as it was.
#[test]
fn ends_not_held_together_stay_two() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let ends = [edit.add_point([0.0, 0.0]), edit.add_point([0.0, 0.0])];
    let curve = teardrop(&mut edit, ends[0], ends[1]);
    let before = edit.outline_counts(None).unwrap();
    let fitted = fit(&mut edit, curve, false);
    arcs_at_the_corner(&edit, &fitted.made);
    for end in ends {
        assert_eq!(ending_at(&edit, &fitted.made, end), 1, "{fitted:?}");
    }
    assert_eq!(at_the_corner(&edit), ends);
    assert_eq!(edit.outline_counts(None).unwrap(), before);
    edit.finish().unwrap();
}
