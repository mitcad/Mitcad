// SPDX-License-Identifier: MIT
//! Join Open Ends on a Fit Point Spline's own two ends when an end has a
//! tangent of its own (mitcad#6586, found with GitHub mitcad/Mitcad#1920):
//! a Coincident holds the ends together and both keep their shape; what
//! would say nothing goes, a relation between the two handles stays; a
//! spline with automatic tangents still ends at one point; the same where
//! Remove Duplicates takes a piece of no length between the ends.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist, norm};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::repair::{DuplicateKind, JoinOptions, Joined};
use crate::spline_handles::{HandleRef, handle_vector};
use crate::spline_tangents::{HandleSide, TangentChange, TangentHandle, tangent_handles};

/// A loop whose ends are 0.04 mm apart, and tangents that make a corner
/// where they meet.
const LOOP: [P2; 5] = [
    [0.0, 0.0],
    [12.0, 8.0],
    [24.0, 0.0],
    [12.0, -8.0],
    [0.04, 0.0],
];
const OUT: P2 = [0.9, 0.5];
const BACK: P2 = [-1.1, 0.4];

fn spline(edit: &mut SketchEdit<'_>, places: &[P2]) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    (id, points)
}

fn set(edit: &mut SketchEdit<'_>, curve: EntityUid, point: EntityUid, tangent: P2) {
    edit.set_spline_tangent(curve, point, TangentChange::Set(tangent))
        .unwrap();
}

fn handles(edit: &SketchEdit<'_>, curve: EntityUid) -> Vec<TangentHandle> {
    let solved = edit.solved().unwrap();
    tangent_handles(&edit.def, &solved, curve)
}

fn kinds(edit: &SketchEdit<'_>) -> Vec<ConstraintKind> {
    edit.def
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .collect()
}

/// Join Open Ends of the whole sketch: one pair, one closed outline.
fn join(edit: &mut SketchEdit<'_>) -> Joined {
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.joined.len(), 1, "{joined:?}");
    assert_eq!(
        (
            joined.after.open,
            joined.after.closed,
            joined.after.loose_ends
        ),
        (0, 1, 0),
        "{joined:?}"
    );
    joined
}

#[test]
fn both_ends_with_a_tangent_of_their_own_keep_it_when_joined() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &LOOP);
    set(&mut edit, c, p[0], OUT);
    set(&mut edit, c, p[4], BACK);
    // The two ends level with each other: once they are at one place, this
    // says nothing.
    let level = edit.add_constraint(ConstraintKind::horizontal_points(p[0], p[4]));
    let joined = join(&mut edit);
    let held = joined.joined[0].held.expect("held by a Coincident");
    assert_eq!((joined.joined[0].kept, joined.joined[0].gone), (p[0], p[4]));
    assert_eq!(
        kinds(&edit),
        [ConstraintKind::coincident(p[4], Ref::Point(p[0]))]
    );
    let (def, report) = edit.finish().unwrap();
    assert!(report.constraints.contains(&held), "{report:?}");
    assert!(report.removed.contains(&level.to_string()), "{report:?}");

    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let after = handles(&edit, c);
    assert_eq!(after.len(), 5);
    for (end, tangent) in [(&after[0], OUT), (&after[4], BACK)] {
        assert!(end.own, "{end:?}");
        assert!(dist(end.at, [0.02, 0.0]) < 1e-6, "{end:?}");
        assert!(dist(end.tangent, tangent) < 1e-6, "{end:?}");
    }
}

#[test]
fn one_end_with_a_tangent_of_its_own_does_not_give_it_to_the_other() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &LOOP);
    set(&mut edit, c, p[0], OUT);
    let before = handles(&edit, c);
    assert!(join(&mut edit).joined[0].held.is_some());
    let after = handles(&edit, c);
    assert!(after[0].own && !after[4].own, "{after:?}");
    assert!(dist(after[0].tangent, OUT) < 1e-6, "{after:?}");
    // The other end is automatic as before; its point moved by 0.02 mm.
    assert!(
        dist(after[4].tangent, before[4].tangent) < 0.01,
        "{before:?} {after:?}"
    );
    edit.finish().unwrap();
}

#[test]
fn automatic_ends_still_become_one_point() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &LOOP);
    // An inner point's own tangent is no matter of the ends'.
    set(&mut edit, c, p[2], [0.1, -1.0]);
    let joined = join(&mut edit);
    assert_eq!(joined.joined[0].held, None);
    assert!(edit.def.entity(p[4]).is_none());
    assert!(edit.def.constraints.is_empty());
    assert_eq!(
        edit.def.entity(c).unwrap().kind.points(),
        [p[0], p[1], p[2], p[3], p[0]]
    );
    edit.finish().unwrap();
}

#[test]
fn a_relation_between_the_two_ends_handles_stays_when_joined() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &LOOP);
    set(&mut edit, c, p[0], OUT);
    set(&mut edit, c, p[4], BACK);
    let handle = |point: EntityUid, side: HandleSide| HandleRef {
        curve: c,
        point,
        side,
    };
    let (a, b) = (
        handle(p[0], HandleSide::After),
        handle(p[4], HandleSide::Before),
    );
    // Read from its text, as a file has it: `b` is a handle, or a handle or
    // a line (mitcad#6707).
    let equal = ConstraintKind::HandleEqual {
        a,
        b: b.to_string().parse().unwrap(),
    };
    edit.add_constraint(equal.clone());
    assert!(join(&mut edit).joined[0].held.is_some());
    assert_eq!(
        kinds(&edit),
        [equal, ConstraintKind::coincident(p[4], Ref::Point(p[0]))]
    );
    let solved = edit.solved().unwrap();
    let length = |h: HandleRef| norm(handle_vector(&solved.fit_handles, h).unwrap());
    assert!((length(a) - length(b)).abs() < 1e-6);
    edit.finish().unwrap();
}

#[test]
fn a_removed_piece_of_no_length_leaves_both_ends_their_tangents() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let mut places = LOOP;
    places[4] = places[0];
    let (c, p) = spline(&mut edit, &places);
    set(&mut edit, c, p[0], OUT);
    set(&mut edit, c, p[4], BACK);
    edit.add_curve(EntityKind::Line {
        start: p[0],
        end: p[4],
        centerline: false,
    });
    let removed = edit.remove_duplicates(None, false).unwrap();
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert_eq!(removed[0].how, DuplicateKind::ZeroLength);
    assert_eq!(
        kinds(&edit),
        [ConstraintKind::coincident(p[4], Ref::Point(p[0]))]
    );
    let after = handles(&edit, c);
    assert!(dist(after[0].tangent, OUT) < 1e-6, "{after:?}");
    assert!(dist(after[4].tangent, BACK) < 1e-6, "{after:?}");
    edit.finish().unwrap();
}
