// SPDX-License-Identifier: MIT
//! Round finishing over a hemisphere (mitcad#6017): the spiral one pass
//! with even turns, the radial passes spaced at the rim and thinned near
//! the center, a center off the boundary's, an island, a slope limit.

use super::*;
use crate::ops::raster::tests::{ball, cutting, hemisphere};
use crate::tool::ToolShape;
use crate::toolpath::{Move, P3};

/// The hemisphere's radius, the ball end mill's and the boundary's.
const SPHERE: f64 = 20.0;
const BALL: f64 = 3.0;
const RIM: f64 = 18.0;
const STEPOVER: f64 = 2.0;

/// The hemisphere about the work zero, its top at Z 0, its rings and
/// segments a few degrees apart.
fn dome() -> Surface {
    let phis: Vec<f64> = (0..=18)
        .map(|i| (f64::from(i) * 5.0).to_radians())
        .collect();
    Surface::new(&hemisphere([0.0, 0.0, -SPHERE], SPHERE, &phis, 48)).unwrap()
}

fn circle(center: [f64; 2], radius: f64, islands: Vec<Contour>) -> Option<Region> {
    Some(Region::new(Contour::circle(center, radius), islands))
}

fn op(pattern: RoundPattern) -> RoundOp {
    RoundOp {
        pattern,
        center: None,
        outside_in: false,
        direction: Direction::Climb,
        boundary: circle([0.0; 2], RIM, Vec::new()),
        stepover: Some(STEPOVER),
        stepover_radius: None,
        min_spacing: None,
        max_slope: None,
        top: 0.0,
        bottom: -SPHERE,
        heights: Heights {
            clearance: 10.0,
            retract: 5.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: cutting(),
        tolerance: None,
    }
}

/// The passes of an operation over the dome: the points of each stretch
/// the tool cuts without going up.
fn passes(op: &RoundOp) -> Vec<Vec<P3>> {
    let path = round_finish(op, &dome(), &ball(1, 2.0 * BALL)).unwrap();
    let mut out: Vec<Vec<P3>> = Vec::new();
    let mut up = true;
    for m in &path.moves {
        if let Move::Line { to, .. } = m {
            if up {
                out.push(Vec::new());
            }
            out.last_mut().unwrap().push(*to);
        }
        up = !matches!(m, Move::Line { .. });
    }
    out
}

fn radius(p: P3) -> f64 {
    p[0].hypot(p[1])
}

/// Every pass on the dome within `most` (mm, square to the surface), the
/// lines between its points too, `stock` off it.
fn on_the_dome(passes: &[Vec<P3>], stock: f64, most: f64) {
    let dome = dome();
    let cutter = SurfaceCutter::ball(BALL).grown(stock);
    for w in passes.iter().flat_map(|p| p.windows(2)) {
        for i in 0..=4 {
            let t = f64::from(i) / 4.0;
            let p = [0, 1, 2].map(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
            let c = dome.drop_cutter(&cutter, [p[0], p[1]]).unwrap();
            let off = (p[2] - stock - c.z).abs() * c.normal[2];
            assert!(off <= most, "{off} off the dome at {p:?}");
        }
    }
}

/// How far the angle round the work zero has turned at each point of a
/// pass (counter-clockwise positive), with the point's radius; points on
/// the zero left out.
fn turned(pass: &[P3]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for p in pass.iter().filter(|p| radius(**p) > 1e-9) {
        let angle = p[1].atan2(p[0]);
        let next = match out.last() {
            Some(&(before, _)) => before + (angle - before + PI).rem_euclid(TAU) - PI,
            None => angle,
        };
        out.push((next, radius(*p)));
    }
    out
}

/// The radius at the angle `u` of a pass turning counter-clockwise.
fn radius_at(turned: &[(f64, f64)], u: f64) -> f64 {
    let k = turned
        .partition_point(|p| p.0 < u)
        .clamp(1, turned.len() - 1);
    let ((u0, r0), (u1, r1)) = (turned[k - 1], turned[k]);
    r0 + (r1 - r0) * ((u - u0) / (u1 - u0)).clamp(0.0, 1.0)
}

/// The farthest any point of a 1.5 mm grid within `area` is from the
/// passes, seen from above.
fn farthest_from(passes: &[Vec<P3>], area: impl Fn([f64; 2]) -> bool) -> f64 {
    let lines: Vec<([f64; 2], [f64; 2])> = passes
        .iter()
        .flat_map(|p| p.windows(2))
        .map(|w| ([w[0][0], w[0][1]], [w[1][0], w[1][1]]))
        .collect();
    let mut worst: f64 = 0.0;
    for i in -13..=13 {
        for j in -13..=13 {
            let p = [f64::from(i) * 1.5, f64::from(j) * 1.5];
            if area(p) {
                let near = lines
                    .iter()
                    .map(|(a, b)| segment_distance(p, *a, *b))
                    .fold(f64::INFINITY, f64::min);
                worst = worst.max(near);
            }
        }
    }
    worst
}

#[test]
fn a_spiral_over_a_hemisphere_is_one_pass_with_even_turns() {
    let found = passes(&op(RoundPattern::Spiral));
    assert_eq!(found.len(), 1, "one pass, never up between its turns");
    on_the_dome(&found, 0.0, 0.015);
    let first = found[0][0];
    assert!(radius(first) < 1e-9, "from the center: {first:?}");
    // Each turn the stepover (18 mm in nine turns) outside the one before,
    // the last along the rim.
    let turned = turned(&found[0]);
    let (from, to) = (turned[0].0, turned.last().unwrap().0);
    let mut u = from;
    while u + TAU <= to {
        let gap = radius_at(&turned, u + TAU) - radius_at(&turned, u);
        assert!(
            (-1e-6..=STEPOVER + 1e-6).contains(&gap),
            "{gap} between turns"
        );
        u += 0.1;
    }
    assert!((to - from) / TAU > 9.9, "{} turns", (to - from) / TAU);
    assert!(radius_at(&turned, to - TAU + 1e-6) > RIM - 0.01);
}

#[test]
fn the_direction_and_the_order_turn_the_spiral() {
    for (direction, outside_in, ccw) in [
        (Direction::Climb, false, true),
        (Direction::Conventional, false, false),
        (Direction::Climb, true, false),
        (Direction::Conventional, true, true),
    ] {
        let found = passes(&RoundOp {
            direction,
            outside_in,
            stock_to_leave: 0.5,
            ..op(RoundPattern::Spiral)
        });
        assert_eq!(found.len(), 1);
        on_the_dome(&found, 0.5, 0.015);
        let (start, end) = (found[0][0], *found[0].last().unwrap());
        let (inner, rim) = if outside_in {
            (end, start)
        } else {
            (start, end)
        };
        assert!(radius(inner) < 1e-9 && radius(rim) > RIM - 0.01);
        let turned = turned(&found[0]);
        let sweep = turned.last().unwrap().0 - turned[0].0;
        assert_eq!(sweep > 0.0, ccw, "{direction:?}, {outside_in}");
    }
}

#[test]
fn an_island_round_the_center_starts_the_spiral() {
    // A wheel round its hub: from the hub's edge to the rim in one pass.
    let hub = 6.0;
    let found = passes(&RoundOp {
        boundary: circle([0.0; 2], RIM, vec![Contour::circle([0.0; 2], hub)]),
        ..op(RoundPattern::Spiral)
    });
    assert_eq!(found.len(), 1);
    let turned = turned(&found[0]);
    assert!(turned.iter().all(|p| p.1 >= hub - 1e-6));
    let first_turn = radius_at(&turned, turned[0].0 + TAU - 1e-6);
    assert!((first_turn - hub).abs() < 0.01, "{first_turn}");
}

#[test]
fn radial_passes_are_spaced_at_the_rim_and_thinned_at_the_center() {
    let found = passes(&op(RoundPattern::Radial));
    // 57 radii are 2 mm apart at the rim; the next number that halves
    // down to a few is 64.
    assert_eq!(found.len(), 64);
    on_the_dome(&found, 0.0, 0.025);
    let rays: Vec<(f64, f64)> = found
        .iter()
        .map(|p| {
            let (from, to) = (p[0], *p.last().unwrap());
            assert!((radius(to) - RIM).abs() < 0.01, "out to the rim: {to:?}");
            (to[1].atan2(to[0]).rem_euclid(TAU), radius(from))
        })
        .collect();
    // The distance between neighbours wherever they run: at the rim and
    // on the way in at most the stepover.
    let mut at = 0.6;
    while at <= RIM {
        let mut angles: Vec<f64> = rays
            .iter()
            .filter(|r| r.1 <= at + 1e-9)
            .map(|r| r.0)
            .collect();
        angles.sort_by(f64::total_cmp);
        assert!(angles.len() >= 4, "{} at {at}", angles.len());
        for (k, a) in angles.iter().enumerate() {
            let next = angles.get(k + 1).copied().unwrap_or(angles[0] + TAU);
            let gap = 2.0 * at * ((next - a) / 2.0).sin();
            assert!(gap <= STEPOVER + 1e-6, "{gap} apart at {at}");
        }
        at += 0.2;
    }
    // No pass's end closer than the smallest spacing to another pass.
    let least = STEPOVER * DEFAULT_MIN_SPACING_SHARE;
    for (i, p) in found.iter().enumerate() {
        for (j, q) in found.iter().enumerate() {
            if i != j {
                let end = *q.last().unwrap();
                let d = segment_distance([p[0][0], p[0][1]], [q[0][0], q[0][1]], [end[0], end[1]]);
                assert!(d >= least - 1e-6, "passes {i} and {j} are {d} apart");
            }
        }
    }
    let nearest = rays.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
    assert!(nearest < STEPOVER / 2.0, "{nearest}");
}

#[test]
fn the_radii_run_and_turn_as_asked() {
    for (direction, outside_in, ccw) in [
        (Direction::Climb, false, false),
        (Direction::Conventional, false, true),
        (Direction::Climb, true, true),
        (Direction::Conventional, true, false),
    ] {
        // The stepover measured halfway out: half the radii.
        let found = passes(&RoundOp {
            direction,
            outside_in,
            stepover_radius: Some(RIM / 2.0),
            ..op(RoundPattern::Radial)
        });
        assert_eq!(found.len(), 32);
        for p in &found {
            let inward = radius(p[0]) > radius(*p.last().unwrap());
            assert_eq!(inward, outside_in);
        }
        // The second radius beside the first, on work X.
        let rim = |k: usize| {
            let p = &found[k];
            if outside_in { p[0] } else { *p.last().unwrap() }
        };
        assert!(rim(0)[1].abs() < 1e-9);
        assert_eq!(rim(1)[1] > 0.0, ccw, "{direction:?}, {outside_in}");
    }
}

#[test]
fn a_picked_center_off_the_boundarys_center_covers_the_boundary() {
    let center = [5.0, 3.0];
    for pattern in [RoundPattern::Spiral, RoundPattern::Radial] {
        let found = passes(&RoundOp {
            center: Some(center),
            ..op(pattern)
        });
        let start = found[0][0];
        let from = (start[0] - center[0]).hypot(start[1] - center[1]);
        assert!(from < STEPOVER / 2.0, "{pattern:?} starts at {start:?}");
        for p in found.iter().flatten() {
            assert!(radius(*p) <= RIM + 1e-6, "outside the boundary at {p:?}");
        }
        let far = farthest_from(&found, |p| p[0].hypot(p[1]) <= RIM - STEPOVER);
        assert!(far <= STEPOVER / 2.0 + 0.02, "{pattern:?}: {far}");
    }
}

#[test]
fn a_square_boundary_is_covered_to_its_corners() {
    // No boundary: the box round the bodies, the center its middle.
    for pattern in [RoundPattern::Spiral, RoundPattern::Radial] {
        let found = passes(&RoundOp {
            boundary: None,
            ..op(pattern)
        });
        for p in found.iter().flatten() {
            assert!(p[0].abs() <= SPHERE + 1e-6 && p[1].abs() <= SPHERE + 1e-6);
        }
        let far = farthest_from(&found, |p| p[0].abs().max(p[1].abs()) <= SPHERE - STEPOVER);
        assert!(far <= STEPOVER / 2.0 + 0.02, "{pattern:?}: {far}");
    }
}

#[test]
fn a_slope_limit_leaves_the_steep_side() {
    for pattern in [RoundPattern::Spiral, RoundPattern::Radial] {
        let found = passes(&RoundOp {
            max_slope: Some(30.0),
            ..op(pattern)
        });
        let far = found
            .iter()
            .flatten()
            .map(|p| radius(*p))
            .fold(0.0, f64::max);
        // The ball on the sphere at 30 degrees, a ring of the mesh off.
        let limit = (SPHERE + BALL) * 36.0_f64.to_radians().sin();
        assert!(far > 9.0 && far < limit, "{pattern:?}: {far}");
    }
}

#[test]
fn round_finishing_refuses_what_it_cannot_cut() {
    let dome = dome();
    let tool = ball(1, 2.0 * BALL);
    let radial = op(RoundPattern::Radial);
    let cases = [
        (
            RoundOp {
                min_spacing: Some(1.5),
                ..radial.clone()
            },
            "half the stepover",
        ),
        (
            RoundOp {
                stepover_radius: Some(0.0),
                ..radial.clone()
            },
            "Stepover Radius",
        ),
        (
            RoundOp {
                stepover: Some(0.0),
                ..radial.clone()
            },
            "stepover must be more than zero",
        ),
        (
            RoundOp {
                center: Some([f64::NAN, 0.0]),
                ..radial.clone()
            },
            "must be a point",
        ),
        // The side of the dome only, too steep for the limit.
        (
            RoundOp {
                boundary: circle([16.0, 0.0], 1.0, Vec::new()),
                max_slope: Some(5.0),
                ..op(RoundPattern::Spiral)
            },
            "nothing to cut",
        ),
    ];
    for (op, words) in cases {
        let e = round_finish(&op, &dome, &tool).unwrap_err();
        assert!(e.message.contains(words), "{e}");
    }
    let mut drill = ball(2, 6.0);
    drill.shape = ToolShape::Drill { point_angle: 118.0 };
    assert!(round_finish(&radial, &dome, &drill).is_err());
}
