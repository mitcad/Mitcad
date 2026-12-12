// SPDX-License-Identifier: MIT
//! Assembly constraints in the joint solver (mitcad#148): each part's
//! equations, values with limits and targets, the turn over of z and x
//! axes that point the wrong way, constraints solved with joints, the
//! degrees of freedom they leave, drags, and over-constrained and
//! conflicting sets.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_6, PI};

use mitcad_solver::Freedom::{self, *};
use mitcad_solver::{
    Amount, BodyId, ConstraintPart as P, JointId, JointMotion, Pose, RigidConstraint, RigidJoint,
    RigidOptions, RigidSystem, Sense, SolveStatus,
};

type V = [f64; 3];

/// A frame at `origin` with the unit axes `z` and `x` (y = z × x).
fn frame(origin: V, z: V, x: V) -> Pose {
    let y = [
        z[1] * x[2] - z[2] * x[1],
        z[2] * x[0] - z[0] * x[2],
        z[0] * x[1] - z[1] * x[0],
    ];
    Pose {
        rotation: std::array::from_fn(|r| [x[r], y[r], z[r]]),
        translation: origin,
    }
}

fn at(origin: V) -> Pose {
    Pose::translation(origin)
}

fn opts() -> RigidOptions {
    RigidOptions::default()
}

fn constraint(
    a: Option<BodyId>,
    frame_a: Pose,
    b: Option<BodyId>,
    frame_b: Pose,
    parts: &[P],
) -> RigidConstraint {
    RigidConstraint {
        a,
        frame_a,
        b,
        frame_b,
        parts: parts.to_vec(),
        value: None,
    }
}

fn near(a: V, b: V, tol: f64) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < tol)
}

fn assert_near(a: V, b: V) {
    assert!(near(a, b, 1e-7), "{a:?} != {b:?}");
}

fn column(p: &Pose, c: usize) -> V {
    std::array::from_fn(|r| p.rotation[r][c])
}

/// Where frame `f` of `body` is now.
fn now(s: &RigidSystem, body: BodyId, f: &Pose) -> Pose {
    s.body_pose(body).after(f)
}

fn assert_holds(s: &RigidSystem, ids: &[JointId]) {
    for j in ids {
        let (d, angle) = s.joint_error(*j);
        assert!(d < 1e-7 && angle < 1e-6, "{j:?}: {d} mm, {angle} rad");
    }
}

/// A turned start, far from where the constraints put the body.
fn tilted() -> Pose {
    Pose::rotation([3.0, -2.0, 7.0], [0.3, -0.5, 0.8], 0.9).after(&at([40.0, -15.0, 5.0]))
}

/// The insert of a circle (frame a, on the body) into a circle of the world
/// (frame b): centres together, planes facing.
fn insert_parts(lock: Option<f64>) -> Vec<P> {
    let mut parts = vec![
        P::OriginX,
        P::OriginY,
        P::OriginZ(Amount::Fixed(0.0)),
        P::Parallel(Sense::Opposite),
    ];
    parts.extend(lock.map(P::Twist));
    parts
}

#[test]
fn planes_align_facing_or_the_same_way_with_an_offset() {
    let fb = frame([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    for (sense, offset) in [
        (Sense::Opposite, 0.0),
        (Sense::Same, 5.0),
        (Sense::Opposite, -2.5),
    ] {
        let mut s = RigidSystem::new();
        let body = s.add_body(false);
        let fa = tilted().after(&frame([1.0, 2.0, 3.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
        let c = s
            .add_constraint(constraint(
                Some(body),
                fa,
                None,
                fb,
                &[P::OriginZ(Amount::Fixed(offset)), P::Parallel(sense)],
            ))
            .unwrap();
        let r = s.solve(&opts());
        assert!(r.is_ok(), "{sense:?}: {r:?}");
        assert_holds(&s, &[c]);
        let placed = now(&s, body, &fa);
        assert!(
            (placed.translation[2] - 10.0 - offset).abs() < 1e-8,
            "{placed:?}"
        );
        let z = column(&placed, 2)[2];
        let want = if sense == Sense::Same { 1.0 } else { -1.0 };
        assert!((z - want).abs() < 1e-8, "{sense:?}: z {z}");
        // A plane on a plane leaves sliding in it and turning about its
        // normal.
        let a = s.analyze();
        assert_eq!(a.body_dof, vec![3], "{a:?}");
        assert!(a.redundant.is_empty() && a.conflicts.is_empty());
    }
}

#[test]
fn a_body_upside_down_is_turned_over() {
    // Frame a starts with its z axis along b's, but the constraint wants
    // them facing: the parallel equations hold both ways, the solve turns
    // the body over.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = at([5.0, 5.0, 20.0]);
    let fb = at([0.0; 3]);
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            fb,
            &[P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    let placed = now(&s, body, &fa);
    assert!((column(&placed, 2)[2] + 1.0).abs() < 1e-9);
    // Without an iteration's help as well (no placement first).
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            fb,
            &[P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)],
        ))
        .unwrap();
    let r = s.solve(&RigidOptions {
        place: false,
        ..opts()
    });
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[c]);
}

#[test]
fn points_and_axes_align() {
    // Coincident points leave the three turns; at a distance, also two
    // motions on the sphere.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = tilted().after(&at([1.0, 1.0, 1.0]));
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            at([10.0, 0.0, 0.0]),
            &[P::OriginX, P::OriginY, P::OriginZ(Amount::Fixed(0.0))],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    assert_near(now(&s, body, &fa).translation, [10.0, 0.0, 0.0]);
    assert_eq!(s.analyze().body_dof, vec![3]);

    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            at([10.0, 0.0, 0.0]),
            &[P::Distance(Amount::Fixed(4.0))],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    let d = now(&s, body, &fa).translation;
    let dist = ((d[0] - 10.0).powi(2) + d[1].powi(2) + d[2].powi(2)).sqrt();
    assert!((dist - 4.0).abs() < 1e-8);
    assert_eq!(s.analyze().body_dof, vec![5]);

    // Axes along each other: a cylindrical pair, two motions left.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = tilted().after(&frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
    let fb = frame([0.0, 5.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            fb,
            &[P::OriginX, P::OriginY, P::Parallel(Sense::Same)],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    let placed = now(&s, body, &fa);
    assert!(placed.translation[0].abs() < 1e-8 && placed.translation[2].abs() < 1e-8);
    assert!((column(&placed, 2)[1] - 1.0).abs() < 1e-9);
    assert_eq!(s.analyze().body_dof, vec![2]);
}

#[test]
fn an_insert_turns_freely_or_keeps_its_turn() {
    let fb = frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let fa = tilted().after(&frame([2.0, 3.0, 4.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]));
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let c = s
        .add_constraint(constraint(Some(body), fa, None, fb, &insert_parts(None)))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    assert_near(now(&s, body, &fa).translation, [0.0; 3]);
    let a = s.analyze();
    assert_eq!(a.body_dof, vec![1]);
    assert_eq!(a.dof, 1);

    // Locked at 30°: frame a's x axis 30° about b's z from b's x.
    for lock in [FRAC_PI_6, PI - 0.2, -FRAC_PI_2] {
        let mut s = RigidSystem::new();
        let body = s.add_body(false);
        let c = s
            .add_constraint(constraint(
                Some(body),
                fa,
                None,
                fb,
                &insert_parts(Some(lock)),
            ))
            .unwrap();
        assert!(s.solve(&opts()).is_ok());
        assert_holds(&s, &[c]);
        let x = column(&now(&s, body, &fa), 0);
        assert_near(x, [lock.cos(), lock.sin(), 0.0]);
        assert_eq!(s.analyze().body_dof, vec![0]);
    }
}

#[test]
fn an_axis_insert_slides_along_the_hole_when_dragged() {
    // A circle on the hole's axis, depth and turn free: a drag along the
    // axis moves it, one across it does not.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = frame([20.0, 0.0, 30.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let fb = frame([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            fb,
            &[P::OriginX, P::OriginY, P::Parallel(Sense::Same)],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    // The depth stays where it was.
    assert_near(now(&s, body, &fa).translation, [0.0, 0.0, 30.0]);
    assert_eq!(s.analyze().body_dof, vec![2]);
    let r = s.drag(body, [0.0, 0.0, 30.0], [0.0, 0.0, 45.0], &opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[c]);
    assert_near(now(&s, body, &fa).translation, [0.0, 0.0, 45.0]);
    let r = s.drag(body, [0.0, 0.0, 45.0], [10.0, 0.0, 45.0], &opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[c]);
    let t = now(&s, body, &fa).translation;
    assert!(t[0].abs() < 1e-7 && t[1].abs() < 1e-7, "{t:?}");
}

#[test]
fn an_angle_sets_a_hinge() {
    // A lid on a revolute joint about the world's x axis, its normal at an
    // angle to the world's z: the hinge turns to it.
    for angle in [FRAC_PI_6, FRAC_PI_2, 2.5] {
        let mut s = RigidSystem::new();
        let lid = s.add_body(false);
        let hinge = s
            .add_joint(RigidJoint {
                a: Some(lid),
                frame_a: frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                b: None,
                frame_b: frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                motions: vec![JointMotion::free(Rz)],
                alignment: Pose::IDENTITY,
            })
            .unwrap();
        // The lid's top face starts parallel to the world's xy-plane: the
        // angle's derivative is zero there, the placement turns it first.
        let top = frame([0.0, 10.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let c = s
            .add_constraint(constraint(
                Some(lid),
                top,
                None,
                at([0.0; 3]),
                &[P::Angle(Amount::Fixed(angle))],
            ))
            .unwrap();
        let r = s.solve(&opts());
        assert!(r.is_ok(), "{angle}: {r:?}");
        assert_holds(&s, &[hinge, c]);
        let z = column(&now(&s, lid, &top), 2);
        assert!((z[2] - angle.cos()).abs() < 1e-8, "{angle}: {z:?}");
        assert_eq!(s.analyze().dof, 0);
    }
}

#[test]
fn a_value_stays_within_its_limits_and_goes_to_its_target() {
    // A plane above a plane, between 2 and 8: from 20 it comes down to 8,
    // from 5 it stays; with a rest value of 3 it goes there.
    let fb = at([0.0; 3]);
    let solve = |height: f64, target: Option<f64>| -> (f64, Vec<f64>, usize) {
        let mut s = RigidSystem::new();
        let body = s.add_body(false);
        let fa = frame([1.0, 1.0, height], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        let c = s
            .add_constraint(RigidConstraint {
                value: Some(JointMotion {
                    freedom: Tz,
                    min: Some(2.0),
                    max: Some(8.0),
                    target,
                }),
                ..constraint(
                    Some(body),
                    fa,
                    None,
                    fb,
                    &[P::OriginZ(Amount::Value), P::Parallel(Sense::Opposite)],
                )
            })
            .unwrap();
        let r = s.solve(&opts());
        assert!(r.is_ok(), "{r:?}");
        assert_holds(&s, &[c]);
        let z = now(&s, body, &fa).translation[2];
        (z, s.joint_values(c).to_vec(), s.analyze().body_dof[0])
    };
    let (z, values, dof) = solve(20.0, None);
    assert!((z - 8.0).abs() < 1e-8 && (values[0] - 8.0).abs() < 1e-8);
    // Free within its limits: the offset is a motion too.
    assert_eq!(dof, 4);
    let (z, _, _) = solve(5.0, None);
    assert!((z - 5.0).abs() < 1e-8);
    let (z, _, dof) = solve(5.0, Some(3.0));
    assert!((z - 3.0).abs() < 1e-8);
    assert_eq!(dof, 4, "targets do not count");

    // Limits in the wrong order are refused.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let bad = RigidConstraint {
        value: Some(JointMotion {
            freedom: Tz,
            min: Some(8.0),
            max: Some(2.0),
            target: None,
        }),
        ..constraint(
            Some(body),
            at([0.0; 3]),
            None,
            fb,
            &[P::OriginZ(Amount::Value)],
        )
    };
    assert!(s.add_constraint(bad).is_err());
    // A part holding a value the constraint does not have.
    let bad = constraint(
        Some(body),
        at([0.0; 3]),
        None,
        fb,
        &[P::OriginZ(Amount::Value)],
    );
    assert!(s.add_constraint(bad).is_err());
}

#[test]
fn tangent_parts_hold_a_cylinder_on_a_plane() {
    // A roller's axis (frame a) across the world's z, 6 above its xy-plane.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = tilted().after(&frame([0.0; 3], [0.0, 0.6, 0.8], [1.0, 0.0, 0.0]));
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            at([0.0; 3]),
            &[P::Perpendicular, P::OriginZ(Amount::Fixed(6.0))],
        ))
        .unwrap();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[c]);
    let placed = now(&s, body, &fa);
    assert!(column(&placed, 2)[2].abs() < 1e-8);
    assert!((placed.translation[2] - 6.0).abs() < 1e-8);
    // Rolling and sliding on the plane: four motions.
    assert_eq!(s.analyze().body_dof, vec![4]);

    // Two cylinders side by side: axes along each other, 5 + 3 apart.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let fa = tilted().after(&frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]));
    let c = s
        .add_constraint(constraint(
            Some(body),
            fa,
            None,
            at([0.0; 3]),
            &[P::Parallel(Sense::Either), P::Radial(Amount::Fixed(8.0))],
        ))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    assert_holds(&s, &[c]);
    let t = now(&s, body, &fa).translation;
    assert!(((t[0] * t[0] + t[1] * t[1]).sqrt() - 8.0).abs() < 1e-8);
}

#[test]
fn constraints_solve_with_joints() {
    // A slider along the world's x carries a block; an insert of a pin
    // (a second body) into the block's hole, and the pin's top face 7 below
    // a fixed plane: the slider moves so that the pin reaches the plane.
    let mut s = RigidSystem::new();
    let block = s.add_body(false);
    let pin = s.add_body(false);
    let slide = s
        .add_joint(RigidJoint {
            a: Some(block),
            frame_a: frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            b: None,
            frame_b: frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            motions: vec![JointMotion::free(Tz)],
            alignment: Pose::IDENTITY,
        })
        .unwrap();
    let hole = frame([10.0, 0.0, 5.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let pin_bottom = frame([50.0, 30.0, 40.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let insert = s
        .add_constraint(constraint(
            Some(pin),
            pin_bottom,
            Some(block),
            hole,
            &insert_parts(None),
        ))
        .unwrap();
    // The pin's axis (along its bottom's normal, upwards) on a fixed axis
    // parallel to z through x = 25.
    let pin_axis = frame([50.0, 30.0, 40.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let guide = frame([25.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let on_axis = s
        .add_constraint(constraint(
            Some(pin),
            pin_axis,
            None,
            guide,
            &[P::OriginX, P::OriginY],
        ))
        .unwrap();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[slide, insert, on_axis]);
    // The hole's centre came to x = 25: the slider moved 15.
    assert!(
        (s.joint_values(slide)[0] - 15.0).abs() < 1e-7,
        "{:?}",
        s.joint_values(slide)
    );
    assert_near(now(&s, pin, &pin_bottom).translation, [25.0, 0.0, 5.0]);
    // Left: the pin's turn about its axis.
    assert_eq!(s.analyze().dof, 1);
}

#[test]
fn over_constrained_sets_are_reported() {
    // Two planes of the body on the same fixed plane, 10 apart on the
    // body: they cannot both hold; the newer one is reported with both.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let parts = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let bottom = frame([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let raised = frame([0.0, 0.0, 10.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let c1 = s
        .add_constraint(constraint(Some(body), bottom, None, at([0.0; 3]), &parts))
        .unwrap();
    let c2 = s
        .add_constraint(constraint(Some(body), raised, None, at([0.0; 3]), &parts))
        .unwrap();
    let r = s.solve(&opts());
    assert_eq!(r.status, SolveStatus::Conflicting, "{r:?}");
    assert!(
        r.conflicts
            .iter()
            .any(|c| c.joint == c2 && c.involved.contains(&c1)),
        "{r:?}"
    );
    // The same plane twice is redundant: it holds.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let c1 = s
        .add_constraint(constraint(Some(body), bottom, None, at([0.0; 3]), &parts))
        .unwrap();
    let c2 = s
        .add_constraint(constraint(Some(body), bottom, None, at([0.0; 3]), &parts))
        .unwrap();
    assert!(s.solve(&opts()).is_ok());
    let a = s.analyze();
    assert!(
        a.redundant
            .iter()
            .any(|d| d.joint == c2 && d.involved.contains(&c1)),
        "{a:?}"
    );
    assert!(a.conflicts.is_empty());

    // A constraint against a rigid joint that holds the body elsewhere.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let j = s
        .add_joint(RigidJoint {
            a: Some(body),
            frame_a: at([0.0; 3]),
            b: None,
            frame_b: at([0.0, 0.0, 30.0]),
            motions: Vec::new(),
            alignment: Pose::IDENTITY,
        })
        .unwrap();
    let c = s
        .add_constraint(constraint(Some(body), bottom, None, at([0.0; 3]), &parts))
        .unwrap();
    let r = s.solve(&opts());
    assert_eq!(r.status, SolveStatus::Conflicting, "{r:?}");
    assert!(
        r.conflicts
            .iter()
            .any(|d| d.joint == c && d.involved.contains(&j)),
        "{r:?}"
    );
    // A conflicting value target is named.
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    s.add_joint(RigidJoint {
        a: Some(body),
        frame_a: at([0.0; 3]),
        b: None,
        frame_b: at([0.0, 0.0, 30.0]),
        motions: vec![JointMotion::free(Freedom::Rz)],
        alignment: Pose::IDENTITY,
    })
    .unwrap();
    let c = s
        .add_constraint(RigidConstraint {
            value: Some(JointMotion {
                target: Some(5.0),
                ..JointMotion::free(Tz)
            }),
            ..constraint(
                Some(body),
                bottom,
                None,
                at([0.0; 3]),
                &[P::OriginZ(Amount::Value)],
            )
        })
        .unwrap();
    let r = s.solve(&opts());
    assert_eq!(r.status, SolveStatus::Conflicting, "{r:?}");
    assert!(
        r.conflicts.iter().any(|d| d.targets.contains(&(c, Tz))),
        "{r:?}"
    );
}

#[test]
fn a_constraint_reports_its_error_and_measure() {
    let c = RigidConstraint {
        value: Some(JointMotion {
            min: Some(0.0),
            max: Some(4.0),
            ..JointMotion::free(Tz)
        }),
        ..constraint(
            None,
            frame([3.0, 0.0, 6.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
            None,
            at([0.0; 3]),
            &[P::OriginZ(Amount::Value), P::Parallel(Sense::Opposite)],
        )
    };
    assert_eq!(c.measured(), Some(6.0));
    let (d, angle) = c.error();
    assert!((d - 2.0).abs() < 1e-12 && angle < 1e-12, "{d} {angle}");
    // Pointing the same way is half a turn off.
    let same = RigidConstraint {
        frame_a: at([3.0, 0.0, 2.0]),
        ..c.clone()
    };
    let (d, angle) = same.error();
    assert!(d < 1e-12 && (angle - PI).abs() < 1e-12, "{d} {angle}");
}

/// Three faces of a part, 5e-8 rad from square as an imported part's are,
/// each on one of three square fixed planes (mitcad#3988): their turns are
/// redundant and agree only as well as the faces are square, no row
/// conflicts, and the solve holds them as well as they agree instead of
/// failing.
#[test]
fn faces_nearly_square_on_three_square_planes_hold() {
    let e = 5e-8;
    let n = (1.0_f64 + e * e).sqrt();
    let parts = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let faces = [
        frame([50.0, 50.0, 3.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        frame(
            [50.0, 2.0, 50.0],
            [e / n, -1.0 / n, 0.0],
            [1.0 / n, e / n, 0.0],
        ),
        frame([1.0, 50.0, 50.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let planes = [
        frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        frame([0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let mut s = RigidSystem::new();
    let body = s.add_body(false);
    let ids: Vec<JointId> = faces
        .iter()
        .zip(&planes)
        .map(|(f, p)| {
            s.add_constraint(constraint(Some(body), *f, None, *p, &parts))
                .unwrap()
        })
        .collect();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert!(r.conflicts.is_empty(), "{r:?}");
    for j in &ids {
        let (d, angle) = s.joint_error(*j);
        assert!(d < 1e-5 && angle < 1e-6, "{j:?}: {d} mm, {angle} rad");
    }
    // Each face on its plane.
    for (k, f) in faces.iter().enumerate() {
        let placed = now(&s, body, f);
        assert!(placed.translation[2 - k].abs() < 1e-5, "{k}: {placed:?}");
    }
    let a = s.analyze();
    assert!(a.conflicts.is_empty(), "{a:?}");
    assert!(!a.redundant.is_empty(), "{a:?}");
}

/// Two free parts, none grounded, whose three plane rows already hold
/// where the parts are as well as they agree (mitcad#4025): the faces of
/// one are 5e-7 rad from square and 1 m from the other's planes, as an
/// imported assembly's are where the file places them. The rows are
/// redundant and cannot all hold exactly; the solve is `Converged` and
/// leaves both parts where they are, within what placing them before the
/// iteration moves (5e-7 rad, a fraction of a micrometre per metre).
/// Before, the iteration went on towards the rows' least-squares place,
/// and in the reported assembly every part turned 2.9e-4 rad and the
/// frames and profiles slid 10 mm apart in one solve.
#[test]
fn rows_that_hold_as_well_as_they_agree_leave_free_parts_where_they_are() {
    let e = 5e-7;
    let n = (1.0_f64 + e * e).sqrt();
    let parts = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let faces = [
        frame([1050.0, 50.0, 3.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        frame(
            [1050.0, 2.0, 50.0],
            [e / n, -1.0 / n, 0.0],
            [1.0 / n, e / n, 0.0],
        ),
        frame([1001.0, 50.0, 50.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let planes = [
        frame([0.0, 0.0, 3.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        frame([0.0, 2.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        frame([1001.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let mut s = RigidSystem::new();
    let part = s.add_body(false);
    let frame_body = s.add_body(false);
    let ids: Vec<JointId> = faces
        .iter()
        .zip(&planes)
        .map(|(f, p)| {
            s.add_constraint(constraint(Some(part), *f, Some(frame_body), *p, &parts))
                .unwrap()
        })
        .collect();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert!(r.conflicts.is_empty(), "{r:?}");
    for j in &ids {
        let (d, angle) = s.joint_error(*j);
        assert!(d < 1e-3 && angle < 1e-6, "{j:?}: {d} mm, {angle} rad");
    }
    for body in [part, frame_body] {
        let p = s.body_pose(body);
        let moved = p.translation.iter().map(|v| v * v).sum::<f64>().sqrt();
        let turned = ((p.rotation[0][0] + p.rotation[1][1] + p.rotation[2][2] - 1.0) / 2.0)
            .clamp(-1.0, 1.0)
            .acos();
        assert!(
            moved < 1e-3 && turned < 1e-6,
            "{body:?}: moved {moved} mm, turned {turned} rad"
        );
    }
}

/// A loop of three free bodies, none grounded, joined by plane constraints
/// on planes at z = 300 (mitcad#4389), the loop's size 1000 mm: A and B,
/// B and C, and four between C and A, at x = 1000 and 500 with z planes, at
/// x = 0 with a plane 1e-3 rad from them about y, which leaves the bodies
/// one translation along x nearly free. C's sides of its constraints with
/// B and A are `off` higher than the other sides, and the one at x = 500
/// another `disagree` higher, so that the rows disagree by `disagree`.
/// The constraints and the frames of each body's sides.
fn nearly_free_loop(off: f64, disagree: f64) -> (RigidSystem, Vec<JointId>, Vec<(BodyId, Pose)>) {
    let tilt = 1e-3;
    let k = (1.0_f64 + tilt * tilt).sqrt();
    let (n, along) = ([tilt / k, 0.0, 1.0 / k], [1.0 / k, 0.0, -tilt / k]);
    let up = [0.0, 0.0, 1.0];
    let down = [0.0, 0.0, -1.0];
    let x = [1.0, 0.0, 0.0];
    let plane = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let mut s = RigidSystem::new();
    let a = s.add_body(false);
    let b = s.add_body(false);
    let c = s.add_body(false);
    let sides = [
        (
            a,
            frame([250.0, 0.0, 300.0], up, x),
            b,
            frame([250.0, 0.0, 300.0], down, x),
        ),
        (
            b,
            frame([750.0, 0.0, 300.0], up, x),
            c,
            frame([750.0, 0.0, 300.0 + off], down, x),
        ),
        (
            c,
            frame([1000.0, 0.0, 300.0 + off], up, x),
            a,
            frame([1000.0, 0.0, 300.0], down, x),
        ),
        (
            c,
            frame([0.0, 0.0, 300.0 + off], n, along),
            a,
            frame([0.0, 0.0, 300.0], [-n[0], -n[1], -n[2]], along),
        ),
        (
            c,
            frame([500.0, 0.0, 300.0 + off + disagree], up, x),
            a,
            frame([500.0, 0.0, 300.0], down, x),
        ),
    ];
    let mut ids = Vec::new();
    let mut frames = Vec::new();
    for (body_a, frame_a, body_b, frame_b) in sides {
        ids.push(
            s.add_constraint(constraint(
                Some(body_a),
                frame_a,
                Some(body_b),
                frame_b,
                &plane,
            ))
            .unwrap(),
        );
        frames.extend([(body_a, frame_a), (body_b, frame_b)]);
    }
    (s, ids, frames)
}

/// How far the solve moved each body's sides of its constraints at most
/// (mm; the bodies start where they were made).
fn moved_most(s: &RigidSystem, frames: &[(BodyId, Pose)]) -> f64 {
    frames
        .iter()
        .map(|(body, f)| {
            let p = now(s, *body, f).translation;
            (0..3)
                .map(|i| (p[i] - f.translation[i]).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(0.0, f64::max)
}

/// A loop of free bodies whose rows disagree by 0.8e-6 of its size and
/// leave one translation nearly free, every row holding where the bodies
/// are as well as the rows agree (mitcad#4389): the solve is `Converged`
/// and leaves every body where it is. Before, placing snapped the rows in
/// turn and moved bodies by as much as the rows disagree, and in the
/// reported frame assembly, where that left rows farther off than they
/// disagree, the run from there slid the frames 19 µm along -z.
#[test]
fn rows_that_agree_where_a_free_loop_is_leave_every_body_there() {
    let disagree = 8e-4;
    let (mut s, ids, frames) = nearly_free_loop(0.0, disagree);
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert!(r.conflicts.is_empty(), "{r:?}");
    for j in &ids {
        let (d, angle) = s.joint_error(*j);
        assert!(
            d <= disagree * 1.001 && angle < 1e-9,
            "{j:?}: {d} mm, {angle} rad"
        );
    }
    let moved = moved_most(&s, &frames);
    assert!(moved < 1e-9, "moved {moved} mm");
}

/// The same loop with C 0.4e-3 mm off its constraints with A and B, so
/// that the row at x = 500 is 1.2e-3 mm off, more than the conflict
/// tolerance (mitcad#4389). Without placing, the iteration cannot make
/// the disagreeing rows hold, and the run from the start towards where
/// they agree within that tolerance moves the bodies about as far as the
/// rows are off. Before, its nearly Gauss-Newton step went to the rows'
/// least-squares place and slid A and C apart along x to keep the tilted
/// plane's row. The run before it, which cannot converge, spreads the
/// bodies; the start's residual is measured against the tolerance at the
/// start's size, not at the spread bodies' larger one.
#[test]
fn the_run_to_where_rows_agree_does_not_slide_along_a_nearly_free_translation() {
    let disagree = 8e-4;
    let (mut s, ids, frames) = nearly_free_loop(4e-4, disagree);
    let r = s.solve(&RigidOptions {
        place: false,
        ..opts()
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(r.conflicts.is_empty(), "{r:?}");
    // Within the conflict tolerance, 1e-6 of the loop's size.
    assert!(r.residual <= 1.01e-3, "{r:?}");
    for j in &ids {
        let (d, angle) = s.joint_error(*j);
        assert!(d < 1.1e-3 && angle < 1e-5, "{j:?}: {d} mm, {angle} rad");
    }
    let moved = moved_most(&s, &frames);
    assert!(moved <= disagree, "moved {moved} mm");
}

/// Two free bodies joined by two plane constraints 1000 mm apart whose
/// rows disagree by 4e-4 mm, within the conflict tolerance, both turned
/// the wrong way where the bodies are: their planes face the same way, the
/// constraints ask for opposite (mitcad#4389). Parallel rows hold as well
/// half a turn over, so every row holds there as well as the rows agree;
/// the bodies must not stay there. Before, the solve kept them there and
/// the constraints stayed half a turn off (in a mirrored frame assembly,
/// the next rigid relationships on a square profile turned it half a turn
/// about its edge).
#[test]
fn rows_that_agree_half_a_turn_over_are_turned_back() {
    let disagree = 4e-4;
    let up = [0.0, 0.0, 1.0];
    let x = [1.0, 0.0, 0.0];
    let plane = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let mut s = RigidSystem::new();
    let a = s.add_body(false);
    let b = s.add_body(false);
    let ids: Vec<JointId> = [(0.0, 0.0), (1000.0, disagree)]
        .into_iter()
        .map(|(at_x, off)| {
            s.add_constraint(constraint(
                Some(a),
                frame([at_x, 0.0, 300.0], up, x),
                Some(b),
                frame([at_x, 0.0, 300.0 + off], up, x),
                &plane,
            ))
            .unwrap()
        })
        .collect();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert!(r.conflicts.is_empty(), "{r:?}");
    for j in &ids {
        let (d, angle) = s.joint_error(*j);
        assert!(
            d <= disagree * 1.001 && angle < 1e-6,
            "{j:?}: {d} mm, {angle} rad"
        );
    }
}

/// A constraint between a frame that an earlier constraint places and a
/// part no constraint has placed yet moves the part (mitcad#4006): the
/// frame stays where it is. The new constraint's planes are across the
/// earlier one's at 45°: placing it by moving the frame (its side a) took
/// the frame off its plane, and the iteration then moved the frame and
/// the part part of the way each, the frame by millimetres along its
/// plane.
#[test]
fn a_new_constraint_moves_the_part_not_the_frame_placed_before() {
    let r2 = std::f64::consts::FRAC_1_SQRT_2;
    let n = [r2, 0.0, r2];
    let across = [r2, 0.0, -r2];
    let plane = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let mut s = RigidSystem::new();
    let frame_body = s.add_body(false);
    let part = s.add_body(false);
    // The frame's bottom on the world's plane z = 0: it holds there.
    let on_floor = s
        .add_constraint(constraint(
            Some(frame_body),
            frame([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
            None,
            frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            &plane,
        ))
        .unwrap();
    // The frame's slanted face (side a) and the part's face 20 mm off it
    // along its normal (side b), facing it.
    let face = [0.0, 0.0, 5.0];
    let part_face: V = std::array::from_fn(|i| face[i] + 20.0 * n[i]);
    let on_frame = s
        .add_constraint(constraint(
            Some(frame_body),
            frame(face, n, across),
            Some(part),
            frame(part_face, [-n[0], -n[1], -n[2]], across),
            &plane,
        ))
        .unwrap();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &[on_floor, on_frame]);
    assert_near(s.body_pose(frame_body).translation, [0.0; 3]);
    assert_near(column(&s.body_pose(frame_body), 2), [0.0, 0.0, 1.0]);
    // The part moved onto the frame's face, along its normal.
    assert_near(
        s.body_pose(part).translation,
        [-20.0 * n[0], 0.0, -20.0 * n[2]],
    );
}

/// Three free bodies as in an imported end cap assembly (mitcad#4245):
/// a holder's bottom on a relief part's top (`on_relief`), the relief
/// part's bottom on a cap's top and its axis on the cap's centre axis
/// (`on_cap`, `centred`); a captured position left the holder 3 mm off
/// the cap's second axis. The constraints, in order, and the new one: the
/// holder's axis concentric with that axis of the cap (side a the cap).
fn end_cap() -> (RigidSystem, [BodyId; 3], Vec<JointId>) {
    let plane = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    let axes = [P::OriginX, P::OriginY, P::Parallel(Sense::Either)];
    let up = [0.0, 0.0, 1.0];
    let down = [0.0, 0.0, -1.0];
    let x = [1.0, 0.0, 0.0];
    let mut s = RigidSystem::new();
    let cap = s.add_body(false);
    let relief = s.add_body(false);
    let holder = s.add_body(false);
    let holder_at = [0.5, -3.0, 2.0];
    let mut ids = Vec::new();
    for (a, fa, b, fb, parts) in [
        // The holder's bottom on the relief part's top.
        (
            holder,
            frame(holder_at, down, x),
            relief,
            frame([0.0, 0.0, 2.0], up, x),
            &plane[..],
        ),
        // The relief part's bottom on the cap's top.
        (
            relief,
            frame([0.0; 3], down, x),
            cap,
            frame([0.0; 3], up, x),
            &plane[..],
        ),
        // The relief part's axis on the cap's centre axis.
        (
            relief,
            frame([0.0; 3], up, x),
            cap,
            frame([0.0; 3], up, x),
            &axes[..],
        ),
        // New: the cap's second axis and the holder's axis concentric.
        (
            cap,
            frame([0.0, -6.0, 0.0], up, x),
            holder,
            frame(holder_at, up, x),
            &axes[..],
        ),
    ] {
        ids.push(
            s.add_constraint(constraint(Some(a), fa, Some(b), fb, parts))
                .unwrap(),
        );
    }
    (s, [cap, relief, holder], ids)
}

/// How far a body moved and turned since it was added (mm; the largest
/// entry of its rotation off the identity's).
fn moved(s: &RigidSystem, body: BodyId) -> (f64, f64) {
    let p = s.body_pose(body);
    let length = p.translation.iter().map(|v| v * v).sum::<f64>().sqrt();
    let turn = (0..3).fold(0.0_f64, |m, r| {
        (0..3).fold(m, |m, c| {
            let identity = if r == c { 1.0 } else { 0.0 };
            m.max((p.rotation[r][c] - identity).abs())
        })
    });
    (length, turn)
}

/// A new constraint between two free sides that earlier constraints both
/// relate moves the side whose move keeps them (mitcad#4245). The holder,
/// related first, used to stay and the cap moved off its two constraints
/// with the relief part; the iteration then moved all three part of the
/// way (in the reported assembly the cap 1.417 mm and the holder 0.74 mm,
/// where the file moves only the holder). Sliding the holder along the
/// relief part's top keeps every constraint: it alone moves.
#[test]
fn a_new_constraint_moves_the_side_its_earlier_constraints_let_move() {
    let (mut s, [cap, relief, holder], ids) = end_cap();
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &ids);
    for body in [cap, relief] {
        let (length, turn) = moved(&s, body);
        assert!(
            length < 1e-7 && turn < 1e-9,
            "{body:?}: {length} mm, {turn}"
        );
    }
    assert_near(s.body_pose(holder).translation, [-0.5, -3.0, 0.0]);
    assert_near(column(&s.body_pose(holder), 2), [0.0, 0.0, 1.0]);
}

/// After it, the holder's side face on a plane of the cap (mitcad#4245, the
/// next relationship of the reported assembly): it takes a quarter turn
/// about the holder's axis. Placing turns the holder about the cap
/// plane's origin, off the axis, so the concentric constraint is 2 mm off;
/// the iteration then slides the holder back onto the axis along the
/// planes it is on, the cap and the relief part staying (before, they
/// moved with it part of the way: 6.3 mm in the reported assembly).
#[test]
fn the_side_a_new_constraint_placed_moves_first_in_the_iteration() {
    let (mut s, [cap, relief, holder], mut ids) = end_cap();
    let plane = [P::OriginZ(Amount::Fixed(0.0)), P::Parallel(Sense::Opposite)];
    ids.push(
        s.add_constraint(constraint(
            Some(cap),
            frame([2.0, -6.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            Some(holder),
            frame([0.5, -3.0, 2.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            &plane,
        ))
        .unwrap(),
    );
    let r = s.solve(&opts());
    assert!(r.is_ok(), "{r:?}");
    assert_holds(&s, &ids);
    for body in [cap, relief] {
        let (length, turn) = moved(&s, body);
        assert!(
            length < 1e-4 && turn < 1e-6,
            "{body:?}: {length} mm, {turn}"
        );
    }
    // A quarter turn about z through the axis, which ends on the cap's
    // second axis: (0.5, -3, 2) to (0, -6, 2).
    let p = s.body_pose(holder);
    assert!(near(p.translation, [-3.0, -6.5, 0.0], 1e-4), "{p:?}");
    assert!(near(column(&p, 0), [0.0, 1.0, 0.0], 1e-6), "{p:?}");
    assert!(near(column(&p, 2), [0.0, 0.0, 1.0], 1e-6), "{p:?}");
}
