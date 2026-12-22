// SPDX-License-Identifier: MIT
//! A joint separated again (mitcad#5551): where the ends of curves are one
//! point (a Coincident between two curve ends merged them, curves drawn
//! from one point) or separate ends held by a Coincident, `separate_point`
//! and Split at Point at the joint give each curve an end of its own (or
//! remove the constraint), in one edit; constraints and dimensions on the
//! point go with the end of the curve they name. A free end is still
//! refused, in words.

use std::collections::BTreeSet;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode, BreakOutcome, DragTarget};
use crate::parameters::Parameters;
use crate::separate::{Joint, joints};
use crate::values::ValueInput;

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> EntityUid {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    line_between(edit, start, end)
}

fn line_between(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn ends(edit: &SketchEdit, curve: EntityUid) -> (EntityUid, EntityUid) {
    edit.def.entity(curve).unwrap().kind.ends().unwrap()
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-9
}

fn notes(edit: &SketchEdit) -> String {
    edit.report.notes.join(" | ")
}

/// A Coincident between two curve ends added as `sketch.add_constraint`
/// adds it: the points merge (mitcad#260). Returns the kept point.
fn merge(edit: &mut SketchEdit, a: EntityUid, b: EntityUid) -> EntityUid {
    let kind = ConstraintKind::Coincident {
        point: Ref::Point(a),
        entity: Ref::Point(b),
    };
    let (keep, drop) = edit.coincident_merge(&kind).expect("two curve ends merge");
    let id = edit.add_constraint(kind);
    edit.merge_coincident(id, keep, drop).unwrap();
    keep
}

/// Two lines joined by a Coincident merge at [10, 0]: the first along x,
/// the second up from the joint. Returns (first, second, shared point).
fn merged_corner(edit: &mut SketchEdit) -> (EntityUid, EntityUid, EntityUid) {
    let first = line(edit, [0.0, 0.0], [10.0, 0.0]);
    let second = line(edit, [10.0, 0.0], [10.0, 10.0]);
    let shared = merge(edit, ends(edit, first).1, ends(edit, second).0);
    assert_eq!(ends(edit, first).1, ends(edit, second).0, "merged");
    (first, second, shared)
}

#[test]
fn a_merged_joint_of_two_lines_separates_and_one_line_drags_away_alone() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (first, second, shared) = merged_corner(&mut edit);
    assert_eq!(
        joints(&edit.def),
        vec![Joint {
            point: shared,
            curves: vec![first, second]
        }],
        "the merged point is a joint the sketch query lists"
    );
    let dof = edit.solved().unwrap().status.dof;
    let separated = edit.separate_point(shared, &[]).unwrap();
    assert_eq!(separated.point, shared);
    assert_eq!(separated.freed.len(), 1);
    let (curve, new) = separated.freed[0];
    assert_eq!(curve, second, "the second curve gets an end of its own");
    assert_eq!(ends(&edit, first).1, shared, "the first keeps the point");
    assert_eq!(ends(&edit, second).0, new);
    assert!(
        near(edit.at(new).unwrap(), [10.0, 0.0]),
        "at the same place"
    );
    assert!(joints(&edit.def).is_empty());
    // Nothing holds the two ends together: two more degrees of freedom.
    assert_eq!(edit.solved().unwrap().status.dof, dof + 2);
    assert!(
        notes(&edit).contains("the joint was separated"),
        "{}",
        notes(&edit)
    );
    // The second line drags away alone; the first stays.
    edit.drag(&[DragTarget::By(second, [3.0, 4.0])]).unwrap();
    let (def, _) = edit.finish().unwrap();
    let at = |p: EntityUid| match def.entity(p).unwrap().kind {
        EntityKind::Point { at } => at,
        _ => panic!("a point"),
    };
    assert!(near(at(shared), [10.0, 0.0]), "{:?}", at(shared));
    assert!(near(at(new), [13.0, 4.0]), "{:?}", at(new));
}

#[test]
fn split_at_point_at_the_owners_merged_joint_separates_it() {
    // The reported case: Split at Point clicked where two curves joined by
    // a Coincident merge meet. Sketch mode sends the clicked place (a
    // snapped own end is not sent as a point), which the curve's end is:
    // the `at_end` case of `break_curve` refused it with "the curve
    // already ends there".
    for pick in ["position", "point"] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (first, second, shared) = merged_corner(&mut edit);
        let at = match pick {
            "position" => BreakAt::At([10.0, 0.0]),
            _ => BreakAt::Point(shared),
        };
        let outcome = edit
            .break_or_separate(second, at, BreakMode::Point)
            .unwrap();
        let BreakOutcome::Separated(separated) = outcome else {
            panic!("{pick}: separated, not split: {outcome:?}");
        };
        assert_eq!(separated.freed.len(), 1, "{pick}");
        assert_ne!(ends(&edit, first).1, ends(&edit, second).0, "{pick}");
        assert_eq!(
            edit.def.entities.iter().filter(|e| !e.is_point()).count(),
            2
        );
        // The plain break answer names the clicked curve.
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (_, second, _) = merged_corner(&mut edit);
        let pieces = edit.break_curve(second, at, BreakMode::Point).unwrap();
        assert_eq!(pieces, vec![second], "{pick}");
    }
}

#[test]
fn three_curves_at_one_point_each_get_an_end_of_their_own() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Drawn from one point, as a tool drawing from an existing end does.
    let hub = edit.add_point([0.0, 0.0]);
    let tips = [[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0]];
    let lines: Vec<EntityUid> = tips
        .iter()
        .map(|tip| {
            let p = edit.add_point(*tip);
            line_between(&mut edit, hub, p)
        })
        .collect();
    assert_eq!(joints(&edit.def)[0].curves, lines);
    let separated = edit.separate_point(hub, &[]).unwrap();
    let freed: Vec<EntityUid> = separated.freed.iter().map(|(c, _)| *c).collect();
    assert_eq!(freed, lines[1..].to_vec());
    let starts: BTreeSet<EntityUid> = lines.iter().map(|c| ends(&edit, *c).0).collect();
    assert_eq!(starts.len(), 3, "three ends");
    assert_eq!(ends(&edit, lines[0]).0, hub);
    for s in starts {
        assert!(near(edit.at(s).unwrap(), [0.0, 0.0]));
    }
    assert!(
        notes(&edit).contains("2 curves got ends of their own"),
        "{}",
        notes(&edit)
    );
    assert!(joints(&edit.def).is_empty());
}

#[test]
fn only_the_curves_named_are_freed() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let hub = edit.add_point([0.0, 0.0]);
    let lines: Vec<EntityUid> = [[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0]]
        .iter()
        .map(|tip| {
            let p = edit.add_point(*tip);
            line_between(&mut edit, hub, p)
        })
        .collect();
    let separated = edit.separate_point(hub, &[lines[2]]).unwrap();
    assert_eq!(separated.freed.len(), 1);
    assert_eq!(separated.freed[0].0, lines[2]);
    assert_eq!(ends(&edit, lines[0]).0, hub);
    assert_eq!(ends(&edit, lines[1]).0, hub);
    assert_eq!(
        joints(&edit.def),
        vec![Joint {
            point: hub,
            curves: vec![lines[0], lines[1]]
        }]
    );
    // A curve that does not end there is refused in words.
    let other = line(&mut edit, [20.0, 0.0], [30.0, 0.0]);
    let error = edit.separate_point(hub, &[other]).unwrap_err();
    assert!(error.contains("does not end at the point"), "{error}");
}

/// A line along x to [10, 0] and an arc from there up, tangent to it at
/// the joint, the joint 10 mm from the line's start by a dimension.
/// Returns (line, arc, joint, tangent, dimension).
fn tangent_corner(
    edit: &mut SketchEdit,
) -> (
    EntityUid,
    EntityUid,
    EntityUid,
    ConstraintUid,
    ConstraintUid,
) {
    let start = edit.add_point([0.0, 0.0]);
    let joint = edit.add_point([10.0, 0.0]);
    let line = line_between(edit, start, joint);
    let center = edit.add_point([10.0, 5.0]);
    let end = edit.add_point([15.0, 5.0]);
    let arc = edit.add_curve(EntityKind::Arc {
        center,
        start: joint,
        end,
    });
    let tangent = edit.add_constraint(ConstraintKind::Tangent {
        a: line,
        b: arc,
        at: Some(joint),
    });
    let dimension = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(start),
                b: Ref::Point(joint),
            },
            Some(&ValueInput::Number(10.0)),
            false,
            None,
        )
        .unwrap();
    edit.solved().expect("solves");
    (line, arc, joint, tangent, dimension)
}

fn constraint(edit: &SketchEdit, id: ConstraintUid) -> ConstraintKind {
    edit.def
        .constraints
        .iter()
        .find(|c| c.id == id)
        .unwrap()
        .kind
        .clone()
}

fn dimension(edit: &SketchEdit, id: ConstraintUid) -> DimensionKind {
    edit.def
        .dimensions
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .kind
        .clone()
}

#[test]
fn a_joint_with_a_dimension_and_a_tangent_keeps_them_on_the_right_ends() {
    // The arc freed (the line, first, keeps the point): the tangent names
    // the line first, so it stays at the line's end, as the dimension,
    // which names no curve of the joint.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (line, arc, joint, tangent, distance) = tangent_corner(&mut edit);
    let separated = edit.separate_point(joint, &[]).unwrap();
    assert_eq!(separated.freed[0].0, arc);
    assert!(separated.moved.is_empty(), "{:?}", separated.moved);
    assert_eq!(separated.stayed, vec![tangent, distance]);
    assert!(matches!(constraint(&edit, tangent),
        ConstraintKind::Tangent { at: Some(at), .. } if at == joint));
    assert_eq!(ends(&edit, line).1, joint);
    assert!(
        notes(&edit).contains("2 constraints or dimensions stayed at the end of the curve"),
        "{}",
        notes(&edit)
    );
    edit.solved().expect("solves after the separation");

    // The line freed: the tangent goes with the line's new end; the
    // dimension, which names no curve, stays on the point, the arc's.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (line, arc, joint, tangent, distance) = tangent_corner(&mut edit);
    let separated = edit.separate_point(joint, &[line]).unwrap();
    let (freed, new) = separated.freed[0];
    assert_eq!(freed, line);
    assert_eq!(ends(&edit, line).1, new);
    assert_eq!(ends(&edit, arc).0, joint);
    assert_eq!(separated.moved, vec![tangent]);
    assert_eq!(separated.stayed, vec![distance]);
    assert_eq!(
        constraint(&edit, tangent),
        ConstraintKind::Tangent {
            a: line,
            b: arc,
            at: Some(new)
        }
    );
    assert!(matches!(dimension(&edit, distance),
        DimensionKind::Distance { b: Ref::Point(b), .. } if b == joint));
    assert!(
        notes(&edit).contains("a constraint or dimension went with the end of the curve it names"),
        "{}",
        notes(&edit)
    );
    edit.solved().expect("solves after the separation");
}

#[test]
fn separate_ends_held_by_a_coincident_are_separated_by_removing_it() {
    // An older design or an import: the ends are separate points, a
    // Coincident constraint holds them together.
    for how in ["separate", "split"] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let first = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
        let second = line(&mut edit, [10.0, 0.0], [10.0, 10.0]);
        let (end, start) = (ends(&edit, first).1, ends(&edit, second).0);
        let held = edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(end),
            entity: Ref::Point(start),
        });
        assert!(joints(&edit.def).is_empty(), "no shared point");
        assert!(edit.joined_at(end) && edit.joined_at(start));
        let separated = match how {
            "separate" => edit.separate_point(start, &[]).unwrap(),
            _ => match edit
                .break_or_separate(first, BreakAt::At([10.0, 0.0]), BreakMode::Point)
                .unwrap()
            {
                BreakOutcome::Separated(s) => s,
                other => panic!("separated, not {other:?}"),
            },
        };
        assert!(separated.freed.is_empty(), "{how}");
        assert_eq!(separated.released, vec![held], "{how}");
        assert!(
            !edit.def.constraints.iter().any(|c| c.id == held),
            "{how}: the constraint is gone"
        );
        assert!(edit.report.removed.contains(&held.to_string()), "{how}");
        assert!(
            notes(&edit).contains("the Coincident constraint that held the curve ends together"),
            "{how}: {}",
            notes(&edit)
        );
        assert!(!edit.joined_at(end), "{how}");
    }
}

#[test]
fn a_free_end_is_refused_in_words() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let c = line(&mut edit, [0.0, 0.0], [30.0, 0.0]);
    let (_, end) = ends(&edit, c);
    for at in [BreakAt::At([30.0, 0.0]), BreakAt::Point(end)] {
        let error = edit.break_curve(c, at, BreakMode::Point).unwrap_err();
        assert!(
            error.contains("the curve already ends there and nothing is joined there"),
            "{error}"
        );
    }
    let error = edit.separate_point(end, &[]).unwrap_err();
    assert!(error.contains("nothing is joined at this point"), "{error}");
    // A lone point coincident with the end is no joint of curves either.
    let lone = edit.add_point([30.0, 0.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(lone),
        entity: Ref::Point(end),
    });
    assert!(!edit.joined_at(end));
    let error = edit
        .break_curve(c, BreakAt::At([30.0, 0.0]), BreakMode::Point)
        .unwrap_err();
    assert!(error.contains("nothing is joined there"), "{error}");
}

#[test]
fn the_axes_keep_the_origin_and_are_no_joint() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let x = edit.axis(SketchAxis::X);
    let y = edit.axis(SketchAxis::Y);
    let origin = ends(&edit, x).0;
    assert_eq!(ends(&edit, y).0, origin);
    assert!(joints(&edit.def).is_empty(), "two axis lines are no joint");
    // Two lines drawn from the origin: their joint; the axes keep it.
    let a = edit.add_point([10.0, 10.0]);
    let b = edit.add_point([-10.0, 10.0]);
    let first = line_between(&mut edit, origin, a);
    let second = line_between(&mut edit, origin, b);
    assert_eq!(joints(&edit.def)[0].curves, vec![first, second]);
    let separated = edit.separate_point(origin, &[]).unwrap();
    assert_eq!(separated.freed.len(), 1);
    assert_eq!(ends(&edit, first).0, origin);
    assert_eq!(ends(&edit, x).0, origin);
    assert_eq!(ends(&edit, y).0, origin);
}

/// The corner of the reported design of mitcad#5778 (GitHub
/// mitcad/Mitcad#1814, saved with 0.93.0), at the report's places.
const REPORTED_CORNER: P2 = [26.250000000112557, 5.447211155344005];

/// The dimensioned corner of mitcad#5778's reported design: a horizontal
/// line from the corner and a vertical line down to it, whose ends are one
/// point with no Coincident (the design stores the corner so, as a
/// Coincident merge or a line drawn from the other's end leaves it). The
/// vertical line is 20 mm long by a dimension and hangs from a horizontal
/// arm, 10 mm long by a dimension, whose start keeps its x (it moves up
/// and down only).
struct DimensionedCorner {
    horizontal: EntityUid,
    vertical: EntityUid,
    corner: EntityUid,
    far: EntityUid,
    top: EntityUid,
}

fn dimensioned_corner(edit: &mut SketchEdit) -> DimensionedCorner {
    let [x, y] = REPORTED_CORNER;
    let anchor = edit.add_point([16.25, 30.0]);
    edit.def.entity_mut(anchor).unwrap().fixed = true;
    let arm_start = edit.add_point([16.25, y + 20.0]);
    let corner = edit.add_point(REPORTED_CORNER);
    let far = edit.add_point([-14.048809850258976, y]);
    let horizontal = line_between(edit, corner, far);
    let top = edit.add_point([x, y + 20.0]);
    let arm = line_between(edit, arm_start, top);
    let vertical = line_between(edit, top, corner);
    edit.add_constraint(ConstraintKind::Horizontal { line: horizontal });
    edit.add_constraint(ConstraintKind::Horizontal { line: arm });
    edit.add_constraint(ConstraintKind::Vertical { line: vertical });
    edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(anchor),
        b: Ref::Point(arm_start),
    });
    for (line, length) in [(arm, 10.0), (vertical, 20.0)] {
        edit.add_dimension(
            DimensionKind::Length { line },
            Some(&ValueInput::Number(length)),
            false,
            None,
        )
        .unwrap();
    }
    edit.solved().expect("solves");
    DimensionedCorner {
        horizontal,
        vertical,
        corner,
        far,
        top,
    }
}

/// Within the solver's reach of a drag's goal.
fn reached(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-6
}

#[test]
fn the_reported_dimensioned_corner_drags_as_one_before_it_is_separated() {
    // The control: the two lines' ends are one point, which moves only up
    // and down (the vertical line keeps its x); both lines still end there.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch2");
    let c = dimensioned_corner(&mut edit);
    assert!(
        joints(&edit.def).contains(&Joint {
            point: c.corner,
            curves: vec![c.horizontal, c.vertical]
        }),
        "the corner is a joint the sketch query lists: {:?}",
        joints(&edit.def)
    );
    edit.drag(&[DragTarget::Point(c.corner, [30.0, 2.0])])
        .unwrap();
    assert_eq!(ends(&edit, c.horizontal).0, c.corner);
    assert_eq!(ends(&edit, c.vertical).1, c.corner);
    let at = edit.at(c.corner).unwrap();
    assert!(reached(at, [REPORTED_CORNER[0], 2.0]), "{at:?}");
}

#[test]
fn the_reported_dimensioned_corner_separates_by_each_route_and_opens_from_either_line() {
    // Delete of the joint's Coincident symbol (sketch.separate_point) and
    // Split at Point clicked at the corner on either line: the horizontal
    // line keeps the point, the vertical one gets an end of its own at the
    // same place; Horizontal, Vertical, the dimensions and the other joint
    // stay as they were. Then each line's end drags away alone.
    for route in ["delete", "split on the horizontal", "split on the vertical"] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch2");
        let c = dimensioned_corner(&mut edit);
        let constraints = edit.def.constraints.clone();
        let dimensions = edit.def.dimensions.clone();
        let others: Vec<Joint> = joints(&edit.def)
            .into_iter()
            .filter(|j| j.point != c.corner)
            .collect();
        assert_eq!(
            others.len(),
            1,
            "{route}: the arm's joint with the vertical line"
        );
        let dof = edit.solved().unwrap().status.dof;
        let separated = if route == "delete" {
            edit.separate_point(c.corner, &[]).unwrap()
        } else {
            let curve = if route == "split on the horizontal" {
                c.horizontal
            } else {
                c.vertical
            };
            match edit
                .break_or_separate(curve, BreakAt::At(REPORTED_CORNER), BreakMode::Point)
                .unwrap()
            {
                BreakOutcome::Separated(separated) => separated,
                other => panic!("{route}: separated, not split: {other:?}"),
            }
        };
        assert_eq!(separated.point, c.corner, "{route}");
        assert_eq!(separated.freed.len(), 1, "{route}");
        let (freed, end) = separated.freed[0];
        assert_eq!(freed, c.vertical, "{route}: the vertical line is freed");
        assert_ne!(end, c.corner, "{route}");
        assert_eq!(ends(&edit, c.horizontal), (c.corner, c.far), "{route}");
        assert_eq!(ends(&edit, c.vertical), (c.top, end), "{route}");
        assert!(
            reached(edit.at(c.corner).unwrap(), REPORTED_CORNER),
            "{route}: {:?}",
            edit.at(c.corner)
        );
        assert!(
            reached(edit.at(end).unwrap(), REPORTED_CORNER),
            "{route}: the new end at the corner: {:?}",
            edit.at(end)
        );
        assert_eq!(
            joints(&edit.def),
            others,
            "{route}: the corner's joint is gone"
        );
        assert_eq!(edit.def.constraints, constraints, "{route}");
        assert_eq!(edit.def.dimensions, dimensions, "{route}");
        assert!(
            separated.moved.is_empty() && separated.stayed.is_empty(),
            "{route}"
        );
        assert_eq!(edit.solved().unwrap().status.dof, dof + 2, "{route}");
        // From the horizontal line's side: its end goes away alone, the
        // line stays horizontal.
        edit.drag(&[DragTarget::Point(c.corner, [30.0, 2.0])])
            .unwrap();
        assert!(
            reached(edit.at(end).unwrap(), REPORTED_CORNER),
            "{route}: the vertical line's end stays: {:?}",
            edit.at(end)
        );
        // From the vertical line's side: its end moves down with the arm
        // (the line keeps its x); the horizontal line's end stays.
        edit.drag(&[DragTarget::Point(end, [REPORTED_CORNER[0], 0.0])])
            .unwrap();
        let (def, _) = edit.finish().unwrap();
        let at = |p: EntityUid| match def.entity(p).unwrap().kind {
            EntityKind::Point { at } => at,
            _ => panic!("a point"),
        };
        assert!(
            reached(at(c.corner), [30.0, 2.0]),
            "{route}: {:?}",
            at(c.corner)
        );
        assert!(
            (at(c.far)[1] - 2.0).abs() <= 1e-6,
            "{route}: the horizontal line stays horizontal: {:?}",
            at(c.far)
        );
        assert!(
            reached(at(end), [REPORTED_CORNER[0], 0.0]),
            "{route}: {:?}",
            at(end)
        );
        assert!(
            reached(at(c.top), [REPORTED_CORNER[0], 20.0]),
            "{route}: the vertical line keeps its 20 mm: {:?}",
            at(c.top)
        );
        assert!(
            dist(at(c.corner), at(end)) > 1.0,
            "{route}: the corner is open"
        );
    }
}
