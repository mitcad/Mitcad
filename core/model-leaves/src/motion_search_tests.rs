// SPDX-License-Identifier: MIT
//! The search of `motion_search.rs` (mitcad#7238) on bodies whose clearance
//! and overlap are known exactly at every position: an arm that turns past
//! a post, blocks that slide, a pin that turns in its hole, a finger that
//! turns and slides at once. The exact shapes on the OCCT kernel are
//! `tools/cli/tests/interference_motion.json`.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::datum::{SurfaceGeometry, Vec3};
use crate::motion_search::{
    At, Halt, Measured, PairFound, PairMotion, PairSearch, PairSettings, Range, Start,
    faces_stay_apart, golden, keeps_surface, merged, movement,
};
use crate::transform::Transform;

const Z: Vec3 = [0.0, 0.0, 1.0];

/// A pair of bodies: where the second goes in the first one's frame, and
/// what is measured there.
struct Pair<'a> {
    placed: Box<dyn Fn(f64) -> Transform + 'a>,
    /// The corners of the moving body's box.
    corners: Vec<Vec3>,
    /// Clearance (mm) and overlap (mm³).
    gap: Box<dyn Fn(f64) -> (f64, f64) + 'a>,
    /// The face that touches from the start, which may slide along itself.
    face: Option<SurfaceGeometry>,
    /// Where the kernel has no answer.
    no_answer: Option<Range>,
    /// Where the motion cannot be made.
    no_motion: Option<Range>,
    /// Measurements until the user cancels.
    left: usize,
    made: usize,
}

impl<'a> Pair<'a> {
    fn new(
        corners: Vec<Vec3>,
        placed: impl Fn(f64) -> Transform + 'a,
        gap: impl Fn(f64) -> (f64, f64) + 'a,
    ) -> Self {
        Self {
            placed: Box::new(placed),
            corners,
            gap: Box::new(gap),
            face: None,
            no_answer: None,
            no_motion: None,
            left: usize::MAX,
            made: 0,
        }
    }

    fn impossible(&self, t: f64) -> bool {
        within(self.no_motion, t)
    }
}

fn within(range: Option<Range>, t: f64) -> bool {
    range.is_some_and(|range| range.from <= t && t <= range.to)
}

impl PairMotion for Pair<'_> {
    fn movement(&mut self, a: f64, b: f64) -> Result<Option<f64>, Halt> {
        let middle = f64::midpoint(a, b);
        if [a, middle, b].iter().any(|t| self.impossible(*t)) {
            return Ok(None);
        }
        let [a, middle, b] = [a, middle, b].map(|t| (self.placed)(t));
        Ok(Some(movement(&a, &middle, &b, &self.corners)))
    }

    fn surely_apart(&mut self, t: f64) -> Result<Option<f64>, Halt> {
        // Boxes tell half of the clearance.
        Ok((!self.impossible(t)).then(|| (self.gap)(t).0 / 2.0))
    }

    fn measure(&mut self, t: f64) -> Result<Measured, Halt> {
        if self.made >= self.left {
            return Err(Halt::Cancelled);
        }
        self.made += 1;
        if within(self.no_answer, t) || self.impossible(t) {
            return Ok(Measured::Unknown);
        }
        let (clearance, volume) = (self.gap)(t);
        Ok(Measured::Known { clearance, volume })
    }

    fn slides(&mut self, a: f64, b: f64, _: f64, _: f64) -> Result<bool, Halt> {
        let Some(face) = &self.face else {
            return Ok(false);
        };
        let back = (self.placed)(a).inverse_rigid().unwrap();
        Ok([f64::midpoint(a, b), b]
            .iter()
            .all(|t| keeps_surface(face, &(self.placed)(*t).after(&back), 50.0, 1e-4)))
    }
}

fn settings(length: f64, wanted: f64) -> PairSettings {
    PairSettings {
        length,
        wanted,
        min_volume: 1e-3,
        area: 600.0,
        tolerance: 1e-4,
        graze: 1e-3,
        most_probes: 400,
    }
}

fn grid(length: f64, steps: u32) -> Vec<f64> {
    (0..=steps)
        .map(|k| length * f64::from(k) / f64::from(steps))
        .collect()
}

fn run(pair: &mut Pair, settings: PairSettings, steps: u32) -> PairFound {
    PairSearch::new(settings).run(pair, &grid(settings.length, steps))
}

fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b} to {tolerance}");
}

/// Runs into the other in one range, all of the motion checked.
fn one_collision(found: &PairFound, from: f64, to: f64, tolerance: f64) {
    assert_eq!(found.collides.len(), 1, "{found:?}");
    near(found.collides[0].from, from, tolerance);
    near(found.collides[0].to, to, tolerance);
    assert!(found.unchecked.is_empty(), "{found:?}");
    assert_eq!(found.halted, None);
}

fn clear(found: &PairFound) {
    assert!(found.collides.is_empty(), "{found:?}");
    assert!(found.close.is_empty(), "{found:?}");
    assert!(found.unchecked.is_empty(), "{found:?}");
    assert_eq!(found.halted, None);
}

fn block(size: Vec3) -> Vec<Vec3> {
    (0..8)
        .map(|k| {
            [
                f64::from(k & 1) * size[0],
                f64::from((k >> 1) & 1) * size[1],
                f64::from((k >> 2) & 1) * size[2],
            ]
        })
        .collect()
}

/// The clearance and the overlap of two boxes along the axes, each `(low,
/// high)` by axis.
fn boxes(a: [(f64, f64); 3], b: [(f64, f64); 3]) -> (f64, f64) {
    let mut apart = 0.0;
    let mut shared = 1.0;
    for ((a0, a1), (b0, b1)) in a.into_iter().zip(b) {
        let gap = (b0 - a1).max(a0 - b1);
        apart += gap.max(0.0).powi(2);
        shared *= (-gap).max(0.0).min(a1 - a0).min(b1 - b0);
    }
    (apart.sqrt(), shared)
}

/// An arm of 100 x 10 x 10 mm about the origin and a post of radius 6 mm,
/// 80 mm from it at 60°.
fn arm_and_post() -> Pair<'static> {
    const REACH: f64 = 80.0;
    const RADIUS: f64 = 6.0;
    let post = 60f64.to_radians();
    let corners = [0.0, 100.0]
        .into_iter()
        .flat_map(|x| [-5.0, 5.0].map(|y| [x, y, 0.0]))
        .collect();
    // The part of the disc below a line `u` from its middle.
    let below = |u: f64| {
        let u = u.clamp(-RADIUS, RADIUS);
        u * (RADIUS * RADIUS - u * u).max(0.0).sqrt()
            + RADIUS * RADIUS * ((u / RADIUS).asin() + FRAC_PI_2)
    };
    Pair::new(
        corners,
        |t| Transform::rotation([0.0; 3], Z, t).unwrap(),
        move |t| {
            // The post in the arm's frame.
            let (y, x) = (post - t).sin_cos();
            let (x, y) = (REACH * x, REACH * y);
            let aside = [(x - 100.0).max(-x).max(0.0), (y.abs() - 5.0).max(0.0)];
            let clearance = (aside[0].hypot(aside[1]) - RADIUS).max(0.0);
            let shared = if x > 0.0 {
                10.0 * (below(5.0 - y) - below(-5.0 - y))
            } else {
                0.0
            };
            (clearance, shared)
        },
    )
}

#[test]
fn an_arm_meets_a_post_at_its_angle() {
    // It touches where the post is 5 + 6 mm beside the arm's middle.
    let reach = (11.0f64 / 80.0).asin();
    let post = 60f64.to_radians();
    let found = run(&mut arm_and_post(), settings(FRAC_PI_2, 0.0), 48);
    one_collision(&found, post - reach, post + reach, 0.001f64.to_radians());
    // The arm over the middle of the post: its strip of the disc.
    let deepest = found.deepest.unwrap();
    near(deepest.at, post, 0.01);
    let strip = 2.0 * (5.0 * 11f64.sqrt() + 36.0 * (5.0f64 / 6.0).asin());
    near(deepest.value, 10.0 * strip, 0.1);
}

#[test]
fn the_steps_do_not_change_the_result() {
    let few = run(&mut arm_and_post(), settings(FRAC_PI_2, 0.0), 10);
    let many = run(&mut arm_and_post(), settings(FRAC_PI_2, 0.0), 200);
    let within = 0.001f64.to_radians();
    one_collision(&few, many.collides[0].from, many.collides[0].to, within);
    near(few.deepest.unwrap().value, many.deepest.unwrap().value, 0.1);
    let mut past = [10, 200].map(|steps| {
        let mut pair = past_a_wall();
        let mut search = PairSearch::new(settings(200.0, 0.0));
        clear(&search.run(&mut pair, &grid(200.0, steps)));
        search.least(&mut pair, &|| f64::INFINITY).unwrap().unwrap()
    });
    past.sort_by(|a, b| a.value.total_cmp(&b.value));
    near(past[0].value, past[1].value, 1e-3);
}

/// A block of 20 x 10 mm that slides along x past a wall 0.5 mm beside its
/// way, at 100 to 110 mm.
fn past_a_wall() -> Pair<'static> {
    Pair::new(
        block([20.0, 10.0, 10.0]),
        |t| Transform::translation([t, 0.0, 0.0]),
        |t| {
            boxes(
                [(t, t + 20.0), (0.0, 10.0), (0.0, 10.0)],
                [(100.0, 110.0), (10.5, 50.0), (0.0, 10.0)],
            )
        },
    )
}

#[test]
fn a_slide_past_a_wall_is_clear_with_its_clearance() {
    let mut pair = past_a_wall();
    let mut search = PairSearch::new(settings(200.0, 0.0));
    let found = search.run(&mut pair, &grid(200.0, 48));
    clear(&found);
    assert_eq!(found.start, Start::Clear);
    let least = search.least(&mut pair, &|| f64::INFINITY).unwrap().unwrap();
    near(least.value, 0.5, 1e-3);
    assert!((80.0..=110.0).contains(&least.at), "{least:?}");
}

#[test]
fn a_clearance_wanted_lists_where_the_two_are_closer() {
    let mut pair = past_a_wall();
    let found = run(&mut pair, settings(200.0, 1.0), 48);
    assert!(found.collides.is_empty());
    assert!(found.unchecked.is_empty(), "{found:?}");
    // Closer than 1 mm from sqrt(1 - 0.25) mm before the wall to as far
    // after it.
    let before = 0.75f64.sqrt();
    assert_eq!(found.close.len(), 1, "{found:?}");
    near(found.close[0].from, 80.0 - before, 1e-3);
    near(found.close[0].to, 110.0 + before, 1e-3);
    near(found.least.unwrap().value, 0.5, 1e-3);
}

#[test]
fn a_thin_wall_between_two_steps_is_found() {
    // A cube of 1 mm through a sheet of 0.01 mm, between the steps at 50
    // and 60 mm.
    let mut pair = Pair::new(
        block([1.0, 10.0, 10.0]),
        |t| Transform::translation([t, 0.0, 0.0]),
        |t| {
            boxes(
                [(t, t + 1.0), (0.0, 10.0), (0.0, 10.0)],
                [(55.3, 55.31), (0.0, 10.0), (0.0, 10.0)],
            )
        },
    );
    let found = run(&mut pair, settings(100.0, 0.0), 10);
    one_collision(&found, 54.3, 55.31, 1e-3);
    near(found.deepest.unwrap().value, 1.0, 1e-9);
}

#[test]
fn faces_that_pass_through_each_other_do_not_stay_apart() {
    // The faces of a cube of 1 mm and of a sheet of 0.01 mm, square to the
    // motion, on the sheet's two sides at the two positions: each pair's
    // distances add up to the movement but for their rounding.
    for steps in [7, 48, 100, 333] {
        let at = grid(200.0, steps);
        for w in at.windows(2) {
            for (moving, fixed) in [(1.0, 155.3), (1.0, 155.31), (0.0, 155.3), (0.0, 155.31)] {
                let from = w[0] + moving - fixed;
                let to = w[1] + moving - fixed;
                let ends = [from.abs(), to.abs()];
                let passes = from <= 0.0 && to >= 0.0;
                assert_eq!(
                    faces_stay_apart(ends, w[1] - w[0], 0.0),
                    !passes,
                    "{w:?}, {moving} to {fixed}"
                );
            }
        }
    }
    // Wanted 1 mm apart, and near at one position only.
    assert!(!faces_stay_apart([3.0, 3.0], 4.0, 1.0));
    assert!(faces_stay_apart([3.0, 3.1], 4.0, 1.0));
    assert!(faces_stay_apart([0.0, f64::INFINITY], 4.0, 1.0));
}

fn pin(face: Option<SurfaceGeometry>) -> Pair<'static> {
    let mut pair = Pair::new(
        block([5.0, 5.0, 20.0]),
        |t| Transform::rotation([0.0; 3], Z, t).unwrap(),
        |_| (0.0, 0.0),
    );
    pair.face = face;
    pair
}

fn hole(origin: Vec3) -> SurfaceGeometry {
    SurfaceGeometry::Cylinder {
        origin,
        axis: Z,
        radius: 5.0,
    }
}

#[test]
fn a_pin_turns_in_its_hole_without_a_collision() {
    let mut pair = pin(Some(hole([0.0; 3])));
    let found = run(&mut pair, settings(TAU, 1.0), 48);
    assert_eq!(found.start, Start::Touching);
    clear(&found);
    assert!(pair.made < 200, "{} positions", pair.made);
}

#[test]
fn a_touch_that_cannot_be_ruled_out_is_told() {
    // No face to go by, and one that the turn does not move along itself.
    for face in [None, Some(hole([1.0, 0.0, 0.0]))] {
        let found = run(&mut pin(face), settings(TAU, 0.0), 48);
        assert!(found.collides.is_empty());
        assert_eq!(found.unchecked, [Range { from: 0.0, to: TAU }], "{found:?}");
    }
}

#[test]
fn an_overlap_from_the_start_counts_where_it_grows() {
    // Two blocks 1 mm into each other, first apart, then together again.
    let into = |depth: f64| {
        boxes(
            [(0.0, 10.0), (0.0, 10.0), (0.0, 10.0)],
            [(10.0 - depth, 30.0), (0.0, 10.0), (0.0, 10.0)],
        )
    };
    let depth = |t: f64| (t - 5.0).abs() - 4.0;
    let mut pair = Pair::new(
        block([20.0, 10.0, 10.0]),
        move |t| Transform::translation([10.0 - depth(t), 0.0, 0.0]),
        move |t| into(depth(t)),
    );
    let found = run(&mut pair, settings(12.0, 0.0), 24);
    assert_eq!(found.start, Start::Overlapping(100.0));
    // As deep again at 10, 3 mm at the end.
    one_collision(&found, 10.0, 12.0, 0.01);
    near(found.deepest.unwrap().value, 300.0, 1e-6);
    // The same overlap all the way is none that grows.
    let mut still = Pair::new(
        block([20.0, 10.0, 10.0]),
        |t| Transform::translation([9.0, 0.0, t]),
        |_| (0.0, 100.0),
    );
    still.face = Some(SurfaceGeometry::Plane {
        origin: [9.0, 0.0, 0.0],
        normal: [1.0, 0.0, 0.0],
    });
    let found = run(&mut still, settings(12.0, 0.0), 24);
    assert_eq!(found.start, Start::Overlapping(100.0));
    clear(&found);
}

#[test]
fn the_positions_of_an_overlap_are_told_with_the_largest_among_them() {
    // Through a wall: into it from 4, the deepest at 6, out of it at 8.
    let gap = |t: f64| ((t - 6.0).abs() - 2.0).max(0.0);
    let volume = |t: f64| 100.0 * (2.0 - (t - 6.0).abs()).max(0.0);
    let mut pair = Pair::new(
        block([10.0; 3]),
        |t| Transform::translation([t, 0.0, 0.0]),
        move |t| (gap(t), volume(t)),
    );
    let mut search = PairSearch::new(settings(12.0, 0.0));
    let found = search.run(&mut pair, &grid(12.0, 24));
    let overlaps = search.overlaps();
    assert!(overlaps.contains(&found.deepest.unwrap()), "{overlaps:?}");
    assert!(overlaps.is_sorted_by(|a, b| a.at < b.at), "{overlaps:?}");
    assert!(
        overlaps
            .iter()
            .all(|at| at.value > 1e-3 && at.value == volume(at.at)),
        "{overlaps:?}"
    );
}

#[test]
fn a_finger_that_turns_and_slides_is_found_on_its_way() {
    // A ball of 3 mm on a screw line of 30 mm radius that rises 10 mm in a
    // radian, and one of 2 mm on that line at 2 radians.
    let at = |t: f64| [30.0 * t.cos(), 30.0 * t.sin(), 10.0 * t];
    let apart = move |t: f64| mitcad_vec3::distance(at(t), at(2.0));
    let gap = move |t: f64| {
        let d = apart(t);
        let (r, s) = (3.0f64, 2.0f64);
        let shared = if d >= r + s {
            0.0
        } else if d <= r - s {
            4.0 / 3.0 * PI * s.powi(3)
        } else {
            PI * (r + s - d).powi(2) * (d * d + 2.0 * d * (r + s) - 3.0 * (r - s).powi(2))
                / (12.0 * d)
        };
        ((d - r - s).max(0.0), shared)
    };
    let corners = block([6.0; 3])
        .into_iter()
        .map(|[x, y, z]| [x + 27.0, y - 3.0, z - 3.0])
        .collect();
    let mut pair = Pair::new(
        corners,
        |t| {
            Transform::translation([0.0, 0.0, 10.0 * t])
                .after(&Transform::rotation([0.0; 3], Z, t).unwrap())
        },
        gap,
    );
    let found = run(&mut pair, settings(PI, 0.0), 10);
    // Where the two are 5 mm apart: 1800 (1 - cos d) + 100 d^2 = 25.
    let mut d = 0.15f64;
    for _ in 0..50 {
        d -= (1800.0 * (1.0 - d.cos()) + 100.0 * d * d - 25.0) / (1800.0 * d.sin() + 200.0 * d);
    }
    one_collision(&found, 2.0 - d, 2.0 + d, 1e-4);
}

#[test]
fn a_stretch_without_an_answer_is_told() {
    // The kernel has none from 90 to 91 mm, beside the wall; the joints
    // cannot be moved from 140 to 145 mm.
    let mut pair = past_a_wall();
    pair.no_answer = Some(Range {
        from: 90.0,
        to: 91.0,
    });
    pair.no_motion = Some(Range {
        from: 140.0,
        to: 145.0,
    });
    let found = run(&mut pair, settings(200.0, 0.0), 200);
    assert!(found.collides.is_empty());
    assert_eq!(found.halted, None);
    let told = |t: f64| found.unchecked.iter().any(|r| r.from <= t && t <= r.to);
    assert!(told(90.5) && !told(89.5) && !told(91.5), "{found:?}");
    assert!(told(142.0) && told(140.1) && told(144.9), "{found:?}");
    assert!(!told(139.5) && !told(145.5) && !told(20.0), "{found:?}");
}

#[test]
fn a_cancel_keeps_what_was_found() {
    let all = {
        let mut pair = arm_and_post();
        let found = run(&mut pair, settings(FRAC_PI_2, 0.0), 48);
        assert_eq!(found.collides.len(), 1);
        pair.made
    };
    let mut pair = arm_and_post();
    pair.left = all / 2;
    let found = run(&mut pair, settings(FRAC_PI_2, 0.0), 48);
    assert_eq!(found.halted, Some(Halt::Cancelled));
    assert_eq!(pair.made, all / 2);
    assert_eq!(found.collides.len(), 1, "{found:?}");
    // Nothing measured: nothing known.
    let mut pair = pin(None);
    pair.left = 0;
    let found = run(&mut pair, settings(TAU, 0.0), 48);
    assert_eq!(found.start, Start::Unknown);
    assert_eq!(found.unchecked, [Range { from: 0.0, to: TAU }]);
}

#[test]
fn another_pairs_smaller_clearance_ends_a_search_for_the_least() {
    let mut pair = past_a_wall();
    let mut search = PairSearch::new(settings(200.0, 0.0));
    clear(&search.run(&mut pair, &grid(200.0, 48)));
    let before = pair.made;
    search.least(&mut pair, &|| 0.01).unwrap();
    assert!(pair.made <= before + 2, "{} more", pair.made - before);
    assert!(search.least_possible(&mut pair).unwrap() <= 0.5);
}

#[test]
fn the_movement_covers_a_turn_and_a_slide() {
    // A quarter turn at 10 mm goes 15.708 mm, with a slide of 20 mm at once
    // 25.43 mm.
    for (rise, way) in [(0.0, 5.0 * PI), (20.0, (5.0 * PI).hypot(20.0))] {
        let at = |t: f64| {
            Transform::translation([0.0, 0.0, rise * t])
                .after(&Transform::rotation([0.0; 3], Z, FRAC_PI_2 * t).unwrap())
        };
        let found = movement(&at(0.0), &at(0.5), &at(1.0), &[[0.0; 3], [10.0, 0.0, 0.0]]);
        assert!(found >= way && found < 1.05 * way, "{found} for {way}");
    }
}

#[test]
fn surfaces_slide_along_themselves() {
    let turn = Transform::rotation([0.0; 3], Z, 0.3).unwrap();
    let rise = Transform::translation([0.0, 0.0, 2.0]);
    let aside = Transform::translation([2.0, 0.0, 0.0]);
    let keeps = |face: &SurfaceGeometry| {
        [&turn, &rise, &aside].map(|by| keeps_surface(face, by, 50.0, 1e-6))
    };
    assert_eq!(keeps(&hole([0.0; 3])), [true, true, false]);
    assert_eq!(keeps(&hole([1.0, 0.0, 0.0])), [false, true, false]);
    let plane = |normal| SurfaceGeometry::Plane {
        origin: [0.0; 3],
        normal,
    };
    assert_eq!(keeps(&plane(Z)), [true, false, true]);
    assert_eq!(keeps(&plane([1.0, 0.0, 0.0])), [false, true, false]);
    let cone = SurfaceGeometry::Cone {
        origin: [0.0; 3],
        axis: Z,
        radius: 5.0,
        half_angle: 0.2,
    };
    assert_eq!(keeps(&cone), [true, false, false]);
    let ball = SurfaceGeometry::Sphere {
        center: [0.0; 3],
        radius: 5.0,
    };
    assert_eq!(keeps(&ball), [true, false, false]);
    let ring = SurfaceGeometry::Torus {
        center: [0.0; 3],
        axis: Z,
        major_radius: 5.0,
        minor_radius: 1.0,
    };
    assert_eq!(keeps(&ring), [true, false, false]);
    let other = SurfaceGeometry::Other {
        kind: "bspline".into(),
    };
    assert_eq!(keeps(&other), [false; 3]);
}

#[test]
fn ranges_that_meet_are_one() {
    let range = |from, to| Range { from, to };
    assert_eq!(
        merged(vec![range(3.0, 4.0), range(0.0, 1.0), range(1.0, 2.0)]),
        [range(0.0, 2.0), range(3.0, 4.0)]
    );
    let mut best = At {
        at: 0.0,
        value: 9.0,
    };
    golden(0.0, 4.0, 1e-4, 0.0, |t| {
        let value = (t - 1.25).powi(2) + 0.5;
        if value < best.value {
            best = At { at: t, value };
        }
        Ok::<_, Halt>(value)
    })
    .unwrap();
    near(best.at, 1.25, 1e-3);
}
