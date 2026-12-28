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

/// What [`RigidSystem::analyze`] says of a system of one linkage when each
/// body without a motion of its own is asked about alone: whether holding
/// it takes a motion of the linkage away (as it did before mitcad#7018).
fn asked_alone(s: &RigidSystem) -> Vec<bool> {
    let scale = s.size(&[]);
    let joints: Vec<usize> = (0..s.joints.len()).collect();
    let free: Vec<usize> = (0..s.bodies.len())
        .filter(|b| !s.bodies[*b].fixed)
        .collect();
    let whole = s.freedom_of(&joints, &free, scale);
    let own = s.analyze().body_dof;
    (0..s.bodies.len())
        .map(|b| {
            let others: Vec<usize> = free.iter().copied().filter(|o| *o != b).collect();
            own[b] > 0 || (free.contains(&b) && s.freedom_of(&joints, &others, scale) < whole)
        })
        .collect()
}

/// Numbers from 0 to 1, the same in every run.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// A loop of `count` bodies from the fixed world back to it, a joint with
/// the motions `motions` between each two, at `origins` and turned by the
/// vectors beside them.
fn closed_loop(
    count: usize,
    motions: &[Freedom],
    mut place: impl FnMut(usize) -> (Vec3, Vec3),
) -> RigidSystem {
    let mut s = RigidSystem::new();
    let bodies: Vec<BodyId> = (0..count).map(|_| s.add_body(false)).collect();
    for k in 0..=count {
        let (origin, turn) = place(k);
        let frame = Pose {
            rotation: rodrigues(turn),
            translation: origin,
        };
        s.add_joint(RigidJoint {
            a: bodies.get(k).copied(),
            frame_a: frame,
            b: k.checked_sub(1).map(|k| bodies[k]),
            frame_b: frame,
            motions: motions.iter().map(|m| JointMotion::free(*m)).collect(),
            alignment: Pose::IDENTITY,
        })
        .unwrap();
    }
    s
}

/// Which bodies move is what asking about each alone says, on generated
/// loops in space and in a plane, and on such whose axes are nearly
/// parallel or whose links are nearly stretched out: there the analysis
/// goes over from one answer to the other.
#[test]
fn generated_linkages_move_as_each_body_asked_alone() {
    let mut numbers = Numbers(7018);
    let (mut moving, mut held) = (0, 0);
    let mut check = |s: &RigidSystem, what: &str| {
        let found = s.analyze().body_mobile;
        assert_eq!(found, asked_alone(s), "{what}");
        moving += found.iter().filter(|m| **m).count();
        held += found.iter().filter(|m| !**m).count();
    };
    for round in 0..40 {
        let count = 3 + round % 5;
        let size = [10.0, 100.0, 3000.0][round % 3];
        let motions: &[Freedom] = if round % 4 == 0 { &[Rz, Tz] } else { &[Rz] };
        // Axes any way in space.
        let mut any = || {
            let mut v = || [0; 3].map(|_| numbers.between(-1.0, 1.0));
            (v().map(|x| x * size), v())
        };
        check(&closed_loop(count, motions, |_| any()), "in space");
        // Axes along z but for a little, down to nothing.
        let little = 10f64.powi(-(round as i32 % 14));
        let mut tilted = || {
            let mut v = |by: f64| numbers.between(-by, by);
            ([v(size), v(size), 0.0], [v(little), v(little), 0.0])
        };
        check(
            &closed_loop(count, &[Rz], |_| tilted()),
            &format!("in a plane but for {little}"),
        );
        // Three links in a line but for a little.
        let mut line = |k: usize| {
            let off = little * size * numbers.between(-1.0, 1.0);
            ([size * k as f64, off, 0.0], [0.0; 3])
        };
        check(
            &closed_loop(2 + round % 2, &[Rz], &mut line),
            &format!("in a line but for {little}"),
        );
    }
    assert!(moving > 100 && held > 100, "{moving} {held}");
}

/// The rows ranked by an analysis.
fn ranked(s: &RigidSystem) -> (RigidAnalysis, usize) {
    RANKED_ROWS.with(|r| r.set(0));
    let a = s.analyze();
    (a, RANKED_ROWS.with(std::cell::Cell::get))
}

/// Each linkage is ranked a fixed number of times whatever its number of
/// bodies: a loop whose bodies all move, and one of bodies that all stay
/// but for the slide on the last (mitcad#7018).
#[test]
fn a_linkage_is_ranked_a_few_times_whatever_its_size() {
    let mut numbers = Numbers(1);
    let mut round = |count: usize| {
        let mut place = |k: usize| {
            let at = TAU * k as f64 / (count + 1) as f64;
            let r = numbers.between(80.0, 120.0);
            ([r * at.cos(), r * at.sin(), 0.0], [0.0; 3])
        };
        closed_loop(count, &[Rz], &mut place)
    };
    let stays = |count: usize| {
        let mut s = RigidSystem::new();
        let bodies: Vec<BodyId> = (0..count).map(|_| s.add_body(false)).collect();
        for (k, &b) in bodies.iter().enumerate() {
            let x = 50.0 * k as f64;
            join(&mut s, b, None, [x, 0.0, 0.0], &[Rz]);
            join(&mut s, b, None, [x, 400.0, 0.0], &[Rz]);
            if k > 0 {
                join(&mut s, b, Some(bodies[k - 1]), [x, 200.0, 0.0], &[Rz]);
            }
        }
        let slide = s.add_body(false);
        join(&mut s, slide, bodies.last().copied(), [0.0; 3], &[Tz]);
        s
    };
    for count in [6, 24] {
        let s = round(count);
        let (a, rows) = ranked(&s);
        assert!(a.body_dof.iter().all(|&dof| dof == 0), "{a:?}");
        assert!(a.body_mobile.iter().all(|&moves| moves), "{a:?}");
        assert!(rows <= 8 * 6 * s.joints.len(), "{count} moving: {rows}");
        let s = stays(count);
        let (a, rows) = ranked(&s);
        let slides = |b: usize| b == count;
        assert!(
            a.body_mobile
                .iter()
                .enumerate()
                .all(|(b, &moves)| moves == slides(b)),
            "{a:?}"
        );
        assert!(rows <= 8 * 6 * s.joints.len(), "{count} still: {rows}");
    }
}
