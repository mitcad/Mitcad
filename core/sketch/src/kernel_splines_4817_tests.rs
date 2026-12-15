// SPDX-License-Identifier: MIT
//! A sketch's stored spline whose knots the geometry kernel does not take
//! (as Insert DXF made them before mitcad#4682) is made in the form it
//! builds, the same curve, with the sketch's own points (mitcad#4817):
//! joined where its pieces meet, split where they do not, the extra copies
//! of an end knot dropped. The other curves stay as they are.

use crate::def::SketchDef;
use crate::geometry::Nurbs;
use crate::ids::EntityUid;
use crate::kernel_splines::{Settled, kernel_form_problem, settle};
use crate::{Constraint, ConstraintKind, ConstraintUid, Entity, EntityKind, Ref};

fn id(n: u32) -> EntityUid {
    EntityUid(n)
}

/// A sketch with a line p1-p2 (c3) and a cubic spline (c4) through the
/// points p11 onwards at `at`, with these knots.
fn sketch(at: &[[f64; 2]], knots: &[f64]) -> SketchDef {
    let mut def = SketchDef::default();
    def.entities.push(Entity::point(id(1), [0.0, -20.0]));
    def.entities.push(Entity::point(id(2), [50.0, -20.0]));
    def.entities.push(Entity::new(
        id(3),
        EntityKind::Line {
            start: id(1),
            end: id(2),
            centerline: false,
        },
    ));
    let control: Vec<EntityUid> = (0..at.len() as u32).map(|i| id(11 + i)).collect();
    def.entities.push(Entity::new(
        id(4),
        EntityKind::Spline {
            degree: 3,
            control: control.clone(),
            weights: Vec::new(),
            knots: knots.to_vec(),
        },
    ));
    for (c, p) in control.iter().zip(at) {
        def.entities.push(Entity::point(*c, *p));
    }
    def
}

/// Two cubic Bézier pieces written as one spline, each with end control
/// points of its own: the second starts at `joint`.
fn two_pieces(joint: [f64; 2]) -> (Vec<[f64; 2]>, Vec<f64>) {
    let at = vec![
        [0.0, 0.0],
        [10.0, 10.0],
        [20.0, 10.0],
        [30.0, 0.0],
        joint,
        [40.0, -10.0],
        [50.0, -10.0],
        [60.0, 0.0],
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    (at, knots)
}

fn spline(def: &SketchDef, n: u32) -> (Vec<EntityUid>, Vec<f64>) {
    match &def.entity(id(n)).expect("the spline").kind {
        EntityKind::Spline { control, knots, .. } => (control.clone(), knots.clone()),
        other => panic!("not a spline: {other:?}"),
    }
}

fn nurbs(def: &SketchDef, n: u32) -> Nurbs {
    let (control, knots) = spline(def, n);
    let at = |c: &EntityUid| match def.entity(*c).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => *at,
        _ => panic!("no point {c:?}"),
    };
    Nurbs {
        degree: 3,
        control: control.iter().map(at).collect(),
        weights: Vec::new(),
        knots,
    }
}

#[test]
fn the_kernel_form_problems_are_told_in_words() {
    let (_, knots) = two_pieces([30.0, 0.0]);
    assert_eq!(
        kernel_form_problem(3, 8, &knots),
        Some("a knot inside it repeats more often than its degree")
    );
    let ends = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    assert_eq!(
        kernel_form_problem(3, 5, &ends),
        Some("a knot at one of its ends repeats more often than its degree plus one")
    );
    assert_eq!(
        kernel_form_problem(3, 4, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]),
        None
    );
    // Empty knots and a vector of the wrong length are the clamped uniform
    // knots the view and the kernel use then.
    assert_eq!(kernel_form_problem(3, 8, &[]), None);
    assert_eq!(kernel_form_problem(3, 8, &[0.0, 1.0]), None);
    // Knots a billionth apart are one, as the view groups them.
    let b = 1.0 + 1e-12;
    let close = [0.0, 0.0, 0.0, 0.0, 1.0, b, b, b, 2.0, 2.0, 2.0, 2.0];
    assert_eq!(
        kernel_form_problem(3, 8, &close),
        Some("a knot inside it repeats more often than its degree")
    );
}

#[test]
fn pieces_that_meet_are_one_spline_with_the_sketchs_points() {
    let (at, knots) = two_pieces([30.0, 0.0]);
    let mut def = sketch(&at, &knots);
    let before = nurbs(&def, 4);
    let line = def.entity(id(3)).cloned();
    let settled = settle(&mut def);
    assert_eq!(
        settled,
        Settled {
            joined: 1,
            ..Settled::default()
        }
    );
    // One control point at the joint: the first piece's end (p14); the
    // second piece's own start (p15) is used by nothing else and goes.
    let (control, new_knots) = spline(&def, 4);
    assert_eq!(
        control,
        [11, 12, 13, 14, 16, 17, 18].map(id).to_vec(),
        "{def:?}"
    );
    assert_eq!(
        new_knots,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]
    );
    assert_eq!(kernel_form_problem(3, control.len(), &new_knots), None);
    assert!(def.entity(id(15)).is_none(), "{def:?}");
    assert_eq!(def.entity(id(3)).cloned(), line);
    // The same curve.
    let after = nurbs(&def, 4);
    for k in 0..=40 {
        let t = 2.0 * k as f64 / 40.0;
        let (a, b) = (before.point(t), after.point(t));
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{t}: {a:?} {b:?}");
    }
    // In the form the kernel takes, nothing is done again.
    let again = def.clone();
    assert!(settle(&mut def).is_empty());
    assert_eq!(def, again);
}

#[test]
fn pieces_that_do_not_meet_are_split_and_keep_their_points() {
    let (at, knots) = two_pieces([35.0, 5.0]);
    let mut def = sketch(&at, &knots);
    let next = def.next_entity();
    let settled = settle(&mut def);
    assert_eq!(
        settled,
        Settled {
            split: 1,
            pieces: 2,
            ..Settled::default()
        }
    );
    // The first piece keeps the spline's id, the second gets a new one,
    // right after it; every control point is still used.
    let (first, first_knots) = spline(&def, 4);
    let (second, second_knots) = spline(&def, next.0);
    assert_eq!(first, [11, 12, 13, 14].map(id).to_vec());
    assert_eq!(second, [15, 16, 17, 18].map(id).to_vec());
    assert_eq!(first_knots, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
    assert_eq!(second_knots, vec![1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]);
    let place = |n: u32| def.entities.iter().position(|e| e.id == id(n)).unwrap();
    assert_eq!(place(next.0), place(4) + 1);
    for n in 11..=18 {
        assert!(def.entity(id(n)).is_some(), "p{n}");
    }
}

#[test]
fn a_dropped_point_that_something_refers_to_stays() {
    let (at, knots) = two_pieces([30.0, 0.0]);
    let mut def = sketch(&at, &knots);
    def.constraints.push(Constraint::new(
        ConstraintUid(20),
        ConstraintKind::Coincident {
            point: Ref::Point(id(15)),
            entity: Ref::Point(id(14)),
        },
    ));
    assert_eq!(settle(&mut def).joined, 1);
    let (control, _) = spline(&def, 4);
    assert!(!control.contains(&id(15)));
    assert!(def.entity(id(15)).is_some(), "{def:?}");
}

#[test]
fn extra_end_knots_go_with_their_control_points() {
    // An end knot five times in a cubic: the first control point has no
    // influence.
    let at = [
        [-5.0, 3.0],
        [0.0, 0.0],
        [10.0, 10.0],
        [20.0, 10.0],
        [30.0, 0.0],
    ];
    let knots = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let mut def = sketch(&at, &knots);
    assert_eq!(
        settle(&mut def),
        Settled {
            trimmed: 1,
            ..Settled::default()
        }
    );
    let (control, new_knots) = spline(&def, 4);
    assert_eq!(control, [12, 13, 14, 15].map(id).to_vec());
    assert_eq!(new_knots, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
    assert!(def.entity(id(11)).is_none());
}

#[test]
fn what_was_changed_is_said_in_words() {
    let text = Settled {
        joined: 2,
        split: 1,
        pieces: 3,
        trimmed: 1,
    }
    .describe();
    assert!(
        text.contains("joined into one spline where their pieces meet: 2"),
        "{text}"
    );
    assert!(
        text.contains("split where their pieces do not meet: 1, now 3 splines"),
        "{text}"
    );
    assert!(
        text.contains("without the end control points that had no influence on their shape: 1"),
        "{text}"
    );
}
