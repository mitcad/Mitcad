// SPDX-License-Identifier: MIT
//! A spline whose own two ends meet, as one point or as two points a
//! Coincident holds together (mitcad#6586), cut as the closed curve it is
//! (mitcad#6888): Merge Regions welds it with an outline that crosses it,
//! and after Merge Regions, Trim and Break its old end points and their
//! Coincident are gone, except a point something else names.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::P2;
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode};
use crate::parameters::Parameters;
use crate::polygon_segments::SegmentRef;
use crate::repair::{CleanUpOptions, Counts};
use crate::spline_handles::HandleRef;
use crate::spline_tangents::{HandleSide, TangentChange};

/// A loop that starts and ends at the origin, the same above and below the
/// X axis.
const LOOP: [P2; 5] = [
    [0.0, 0.0],
    [12.0, 8.0],
    [24.0, 0.0],
    [12.0, -8.0],
    [0.0, 0.0],
];
/// Tangents of its two ends that make a sharp corner of the joint, the same
/// above and below the axis.
const OUT: P2 = [1.0, 0.3];
const BACK: P2 = [-1.0, 0.3];

/// Picks on the two pieces between the lines at y = 2 and y = -2: the one
/// with the joint, and the one opposite.
const PICKS: [P2; 2] = [[0.0, 0.0], [24.0, 0.0]];

const ONE_CLOSED: Counts = Counts {
    open: 0,
    closed: 1,
    loose_ends: 0,
};

/// The loop as a Fit Point Spline: with `held`, two end points with a
/// tangent each and a Coincident between them, else one point. Returns the
/// curve and its first and last point.
fn spline_loop(edit: &mut SketchEdit<'_>, held: bool) -> (EntityUid, EntityUid, EntityUid) {
    let mut points: Vec<EntityUid> = LOOP[..4].iter().map(|p| edit.add_point(*p)).collect();
    let first = points[0];
    let last = if held { edit.add_point(LOOP[4]) } else { first };
    points.push(last);
    let curve = edit.add_curve(EntityKind::FittedSpline {
        points,
        closed: false,
        tangents: Vec::new(),
    });
    if held {
        edit.add_constraint(ConstraintKind::coincident(last, Ref::Point(first)));
        for (point, tangent) in [(first, OUT), (last, BACK)] {
            edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
                .unwrap();
        }
    }
    assert!(edit.solved().unwrap().curves[&curve].is_closed());
    (curve, first, last)
}

fn line(edit: &mut SketchEdit<'_>, start: EntityUid, end: EntityUid) {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
}

/// Two level lines, each crossing the loop once near its joint and once
/// near the other end.
fn two_lines(edit: &mut SketchEdit<'_>) {
    for y in [2.0, -2.0] {
        let ends = [[-5.0, y], [30.0, y]].map(|at| edit.add_point(at));
        line(edit, ends[0], ends[1]);
    }
}

fn rectangle(edit: &mut SketchEdit<'_>, lo: P2, hi: P2) {
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]].map(|at| edit.add_point(at));
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        line(edit, *start, *end);
    }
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

/// The Coincidents between two points.
fn joints(edit: &SketchEdit<'_>) -> Vec<ConstraintKind> {
    edit.def
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .filter(|k| {
            matches!(
                k,
                ConstraintKind::Coincident {
                    entity: Ref::Point(_),
                    ..
                }
            )
        })
        .collect()
}

/// A driving distance, as it is now, from `point` to a new point.
fn dimensioned(edit: &mut SketchEdit<'_>, point: EntityUid) -> (EntityUid, DimensionKind) {
    let other = edit.add_point([-10.0, 0.0]);
    let kind = DimensionKind::Distance {
        a: Ref::Point(point),
        b: Ref::Point(other),
    };
    edit.add_dimension(kind.clone(), None, false, None).unwrap();
    (other, kind)
}

/// How far the nearest curve of the sketch is from `at`.
fn off(edit: &SketchEdit<'_>, at: P2) -> f64 {
    let solved = edit.solved().unwrap();
    solved
        .curves
        .values()
        .map(|c| c.closest(at).1)
        .fold(f64::INFINITY, f64::min)
}

/// Trim, or Break, of the loop between the two lines around `pick`.
fn cut(edit: &mut SketchEdit<'_>, curve: EntityUid, pick: P2, trim: bool) {
    if trim {
        edit.trim(curve, pick).unwrap();
    } else {
        let pieces = edit
            .break_curve(curve, BreakAt::At(pick), BreakMode::Crossings)
            .unwrap();
        assert_eq!(pieces.len(), 2);
    }
}

/// Merge Regions with a rectangle round the joint, which removes it, and
/// with one across the opposite end, where the kept piece runs on through
/// the joint: with two ends a sharp corner halfway along the piece.
fn welds(held: bool) {
    // The rectangle, and the place of the loop inside it.
    let cases = [
        ([-5.0, -2.0], [8.0, 2.0], LOOP[0], LOOP[2]),
        ([20.0, -2.0], [30.0, 2.0], LOOP[2], LOOP[0]),
    ];
    for (lo, hi, inside, kept) in cases {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (_, first, last) = spline_loop(&mut edit, held);
        rectangle(&mut edit, lo, hi);
        let merged = edit.merge_regions(None).unwrap();
        assert_eq!((merged.groups, merged.outlines), (1, 2), "{merged:?}");
        assert_eq!(edit.outline_counts(None).unwrap(), ONE_CLOSED, "{merged:?}");
        // The loop's piece and the three pieces of the rectangle's sides
        // outside it.
        let curves = edit.def.entities.iter().filter(|e| !e.is_point()).count();
        assert_eq!(curves, 4, "{merged:?}");
        assert!(off(&edit, inside) > 1.0, "{merged:?}");
        assert!(off(&edit, kept) < 1e-6, "{merged:?}");
        for end in [first, last] {
            assert!(edit.def.entity(end).is_none(), "{end:?}");
        }
        assert!(lone_points(&edit).is_empty());
        assert!(joints(&edit).is_empty());
        edit.finish().unwrap();
    }
}

#[test]
fn merge_regions_welds_a_spline_whose_two_ends_a_coincident_holds() {
    welds(true);
}

#[test]
fn merge_regions_welds_a_spline_that_starts_and_ends_at_one_point() {
    welds(false);
}

/// Clean Up holds the ends together itself, 0.04 mm apart before, and then
/// merges.
#[test]
fn clean_up_joins_the_ends_and_merges() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let mut places = LOOP;
    places[4] = [0.04, 0.0];
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let (first, last) = (points[0], points[4]);
    let curve = edit.add_curve(EntityKind::FittedSpline {
        points,
        closed: false,
        tangents: Vec::new(),
    });
    for (point, tangent) in [(first, OUT), (last, BACK)] {
        edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
            .unwrap();
    }
    rectangle(&mut edit, [-5.0, -2.0], [8.0, 2.0]);
    let options = CleanUpOptions {
        merge_regions: true,
        ..CleanUpOptions::default()
    };
    let cleaned = edit.clean_up(None, &options).unwrap();
    assert!(cleaned.joined.joined[0].held.is_some(), "{cleaned:?}");
    assert_eq!(cleaned.merged.as_ref().map(|m| m.groups), Some(1));
    assert_eq!(cleaned.after, ONE_CLOSED, "{cleaned:?}");
    assert!(lone_points(&edit).is_empty());
    assert!(joints(&edit).is_empty());
    edit.finish().unwrap();
}

#[test]
fn trim_and_break_leave_nothing_of_the_old_ends() {
    for held in [true, false] {
        for pick in PICKS {
            for trim in [true, false] {
                let case = format!("held {held}, pick {pick:?}, trim {trim}");
                let mut params = Parameters::default();
                let mut edit =
                    SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
                let (c, first, last) = spline_loop(&mut edit, held);
                two_lines(&mut edit);
                cut(&mut edit, c, pick, trim);
                for end in [first, last] {
                    assert!(edit.def.entity(end).is_none(), "{case}: {end:?}");
                }
                assert!(lone_points(&edit).is_empty(), "{case}");
                assert!(joints(&edit).is_empty(), "{case}");
                // Break keeps all of the loop, Trim all but the piece picked.
                for place in PICKS {
                    let gone = trim && place == pick;
                    assert_eq!(off(&edit, place) > 1e-6, gone, "{case}: {place:?}");
                }
                edit.finish().unwrap();
            }
        }
    }
}

#[test]
fn an_end_dimensioned_to_another_point_stays_with_its_dimension() {
    // The end named: the one point, or the first or the last of two.
    for (held, of_last) in [(false, false), (true, false), (true, true)] {
        for trim in [true, false] {
            let case = format!("held {held}, the last {of_last}, trim {trim}");
            let mut params = Parameters::default();
            let mut edit =
                SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
            let (c, first, last) = spline_loop(&mut edit, held);
            two_lines(&mut edit);
            let (named, other) = if of_last {
                (last, first)
            } else {
                (first, last)
            };
            let (to, dimension) = dimensioned(&mut edit, named);
            cut(&mut edit, c, PICKS[1], trim);
            assert_eq!(lone_points(&edit), [named, to], "{case}");
            assert_eq!(edit.def.entity(other).is_none(), held, "{case}");
            assert!(joints(&edit).is_empty(), "{case}");
            let (def, _) = edit.finish().unwrap();
            assert_eq!(def.dimensions.len(), 1, "{case}");
            assert_eq!(def.dimensions[0].kind, dimension, "{case}");
        }
    }
}

#[test]
fn two_named_ends_stay_held_together() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, first, last) = spline_loop(&mut edit, true);
    two_lines(&mut edit);
    let (left, _) = dimensioned(&mut edit, first);
    // A line drawn from the other end uses it.
    let below = edit.add_point([-10.0, -10.0]);
    line(&mut edit, last, below);
    edit.trim(c, PICKS[1]).unwrap();
    assert_eq!(lone_points(&edit), [first, left]);
    assert_eq!(
        joints(&edit),
        [ConstraintKind::coincident(last, Ref::Point(first))]
    );
    edit.finish().unwrap();
}

#[test]
fn the_end_that_stays_is_fixed_when_the_one_that_goes_was() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, first, last) = spline_loop(&mut edit, true);
    two_lines(&mut edit);
    dimensioned(&mut edit, last);
    edit.set_fixed(&[Ref::Point(first)], true).unwrap();
    edit.trim(c, PICKS[1]).unwrap();
    assert!(edit.def.entity(first).is_none());
    assert!(edit.def.entity(last).unwrap().fixed);
    edit.finish().unwrap();
}

/// A relation between the handles of the two ends goes with the handles.
#[test]
fn a_relation_between_the_ends_handles_goes_with_them() {
    for trim in [true, false] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (c, first, last) = spline_loop(&mut edit, true);
        two_lines(&mut edit);
        let handle = |point: EntityUid, side: HandleSide| HandleRef {
            curve: c,
            point,
            side,
        };
        edit.add_constraint(ConstraintKind::HandleEqual {
            a: handle(first, HandleSide::After),
            b: handle(last, HandleSide::Before)
                .to_string()
                .parse()
                .unwrap(),
        });
        cut(&mut edit, c, PICKS[1], trim);
        assert!(lone_points(&edit).is_empty(), "trim {trim}");
        assert!(joints(&edit).is_empty(), "trim {trim}");
        assert!(
            edit.def
                .constraints
                .iter()
                .all(|c| c.kind.handles().is_empty()),
            "trim {trim}"
        );
        edit.finish().unwrap();
    }
}

/// A spline by control points whose ends meet, a segment of its control
/// polygon at the joint held level.
#[test]
fn a_spline_by_control_points_leaves_nothing_of_its_old_ends_either() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let control: Vec<EntityUid> = [[0.0, 0.0], [40.0, 0.0], [20.0, 40.0], [0.0, 0.0]]
        .into_iter()
        .map(|at| edit.add_point(at))
        .collect();
    let (first, next, last) = (control[0], control[1], control[3]);
    let c = edit.add_curve(EntityKind::Spline {
        degree: 3,
        control,
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    });
    edit.add_constraint(ConstraintKind::coincident(last, Ref::Point(first)));
    edit.add_constraint(ConstraintKind::SegmentHorizontal {
        segment: SegmentRef {
            curve: c,
            a: first,
            b: next,
        },
    });
    // A line across the loop, from one side of it to the other.
    let ends = [[-5.0, 8.0], [50.0, 8.0]].map(|at| edit.add_point(at));
    line(&mut edit, ends[0], ends[1]);
    edit.trim(c, [0.0, 0.0]).unwrap();
    for end in [first, last] {
        assert!(edit.def.entity(end).is_none(), "{end:?}");
    }
    assert!(lone_points(&edit).is_empty());
    assert!(joints(&edit).is_empty());
    let (def, _) = edit.finish().unwrap();
    assert!(def.constraints.iter().all(|c| c.kind.segments().is_empty()));
}
