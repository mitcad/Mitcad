// SPDX-License-Identifier: MIT
//! The degrees of freedom asked part by part (mitcad#6088): each body's
//! freedom and whether it moves are those the whole system gives with the
//! other bodies, or that body, fixed; and a framed wall's screws, each on
//! a joint of its own, take the rows of the wall a few times, not twice
//! for every screw.

use super::Freedom::{Rx, Ry, Rz, Tx, Tz};
use super::*;

fn at(origin: Vec3) -> Pose {
    Pose::translation(origin)
}

fn join(
    s: &mut RigidSystem,
    a: BodyId,
    b: Option<BodyId>,
    origin: Vec3,
    motions: &[Freedom],
) -> JointId {
    s.add_joint(RigidJoint {
        a: Some(a),
        frame_a: at(origin),
        b,
        frame_b: at(origin),
        motions: motions.iter().map(|m| JointMotion::free(*m)).collect(),
        alignment: Pose::IDENTITY,
    })
    .unwrap()
}

/// `members` members with four screws each, a rigid joint per screw; the
/// members grounded or free.
fn wall(s: &mut RigidSystem, members: usize, grounded: bool) {
    for m in 0..members {
        let member = s.add_body(grounded);
        for k in 0..4 {
            let screw = s.add_body(false);
            let origin = [600.0 * m as f64, 20.0 * k as f64, 2400.0 * (k % 2) as f64];
            join(s, screw, Some(member), origin, &[]);
        }
    }
}

/// The answers of the whole system, body by body, as they are defined.
fn asked_whole(s: &RigidSystem) -> (Vec<usize>, Vec<bool>) {
    let scale = s.size(&[]);
    let freedom = |held: &dyn Fn(usize) -> bool| {
        let mut s = s.clone();
        for (b, body) in s.bodies.iter_mut().enumerate() {
            body.fixed |= held(b);
        }
        let (n, rank, _, _) = s.rank(Mode::Joints, scale);
        n - rank
    };
    let all = freedom(&|_| false);
    s.bodies
        .iter()
        .enumerate()
        .map(|(b, body)| {
            if body.fixed {
                return (0, false);
            }
            let own = freedom(&|other| other != b);
            (own, own > 0 || freedom(&|other| other == b) < all)
        })
        .unzip()
}

fn assert_as_whole(s: &RigidSystem) {
    let a = s.analyze();
    let (dof, mobile) = asked_whole(s);
    assert_eq!(a.body_dof, dof, "{a:?}");
    assert_eq!(a.body_mobile, mobile, "{a:?}");
}

#[test]
fn bodies_move_as_the_whole_system_says() {
    let mut s = RigidSystem::new();
    // Screws on grounded and on free members.
    wall(&mut s, 2, true);
    wall(&mut s, 2, false);
    assert_as_whole(&s);
    // A body without a joint.
    s.add_body(false);
    // A four-bar linkage: no link moves alone, all of them move.
    let links = [s.add_body(false), s.add_body(false), s.add_body(false)];
    let y = -500.0;
    join(&mut s, links[0], None, [0.0, y, 0.0], &[Rz]);
    join(
        &mut s,
        links[1],
        Some(links[0]),
        [0.0, y + 30.0, 0.0],
        &[Rz],
    );
    join(
        &mut s,
        links[2],
        Some(links[1]),
        [90.0, y + 60.0, 0.0],
        &[Rz],
    );
    join(&mut s, links[2], None, [100.0, y, 0.0], &[Rz]);
    // Two turning bodies a coupling joins, one carrying a slide.
    let (g1, g2, slide) = (s.add_body(false), s.add_body(false), s.add_body(false));
    let j1 = join(&mut s, g1, None, [0.0, 900.0, 0.0], &[Rz]);
    let j2 = join(&mut s, g2, None, [80.0, 900.0, 0.0], &[Rz]);
    join(&mut s, slide, Some(g2), [90.0, 900.0, 0.0], &[Tz]);
    s.add_coupling(RigidCoupling {
        driver: (j1, Rz),
        follower: (j2, Rz),
        relation: Relation::Linear {
            ratio: -0.5,
            offset: 0.0,
        },
    })
    .unwrap();
    // A body two joints hold twice, and one on a ball.
    let twice = s.add_body(false);
    join(&mut s, twice, None, [0.0, 0.0, 50.0], &[Rz]);
    join(&mut s, twice, None, [0.0, 0.0, 90.0], &[Rz]);
    let ball = s.add_body(false);
    join(&mut s, ball, Some(twice), [40.0, 0.0, 90.0], &[Rz, Ry, Rx]);
    // A motion given twice over: a value stays free with both sides held.
    let slider = s.add_body(false);
    let turned = s
        .add_joint(RigidJoint {
            a: Some(slider),
            frame_a: at([7.0, 7.0, 7.0]),
            b: None,
            frame_b: at([7.0, 7.0, 7.0]),
            motions: vec![
                JointMotion::free(Rz),
                JointMotion::free(Ry),
                JointMotion::free(Rx),
            ],
            alignment: Pose::IDENTITY,
        })
        .unwrap();
    s.joints[turned.0 as usize].values[1] = PI / 2.0;
    assert_as_whole(&s);
    join(&mut s, slider, Some(ball), [9.0, 7.0, 7.0], &[Tx]);
    assert_as_whole(&s);
}

#[test]
fn a_walls_screws_take_the_walls_rows_a_few_times() {
    // 22 members and 88 screws, the wall of the ticket.
    for grounded in [true, false] {
        let mut s = RigidSystem::new();
        wall(&mut s, 22, grounded);
        RANKED_ROWS.with(|r| r.set(0));
        let a = s.analyze();
        let rows = RANKED_ROWS.with(std::cell::Cell::get);
        assert_eq!(a.dof, if grounded { 0 } else { 22 * 6 });
        assert!(a.body_dof.iter().all(|&dof| dof == 0));
        assert!(a.body_mobile.iter().all(|&moves| moves != grounded));
        // The whole system once, then each part for itself.
        assert!(
            rows <= 10 * 88 * 6,
            "{rows} rows ranked, grounded {grounded}"
        );
    }
}
