// SPDX-License-Identifier: MIT
//! Waterline finishing's Ramp (mitcad#6016) on synthetic parts: a cone in
//! one descent, a box with a draft angle both ways round, two bosses that
//! join below a saddle, a ledge, a slope limit and a boundary, and the
//! refusals. Every cut is checked against the part with the drop-cutter.

use super::tests::op;
use super::*;
use crate::collision::TriMesh;
use crate::geom::Contour;
use crate::ops::raster::tests::{ball, hemisphere};
use crate::toolpath::{Move, P3};

/// How far into the part a cut may go (mm): the operation's tolerance.
const TOLERANCE_USED: f64 = 0.0101;

fn ramp(angle: f64, max_stepdown: Option<f64>) -> Option<ContourRamp> {
    Some(ContourRamp {
        angle,
        max_stepdown,
        feed: Some(700.0),
    })
}

/// The runs of cutting moves between rapids: each its points, the first
/// where the rapid ended, and the feed to each of the others.
fn runs(path: &Toolpath) -> Vec<(Vec<P3>, Vec<f64>)> {
    let mut out: Vec<(Vec<P3>, Vec<f64>)> = Vec::new();
    let mut at: Option<P3> = None;
    let mut cutting = false;
    for m in &path.moves {
        match m {
            Move::Line { to, feed } => {
                if !cutting {
                    out.push((vec![at.expect("a rapid before the cut")], Vec::new()));
                }
                let run = out.last_mut().unwrap();
                run.0.push(*to);
                run.1.push(*feed);
                cutting = true;
            }
            _ => cutting = false,
        }
        at = Some(m.to());
    }
    out
}

/// Points along the line from `a` to `b`, at most 0.2 mm apart.
fn along(a: P3, b: P3) -> Vec<P3> {
    let d = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
    let n = (d / 0.2).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            [0, 1, 2].map(|k| a[k] + t * (b[k] - a[k]))
        })
        .collect()
}

/// What every ramp keeps to: each run goes straight down once, first, at
/// the plunge feed, beside the wall; then it never rises and is never
/// steeper than the angle, the moves going down at the ramp's feed and the
/// level ones at the cutting feed; no cut goes into the part.
fn check(path: &Toolpath, surface: &Surface, cutter: SurfaceCutter, angle: f64) {
    let t = TOLERANCE_USED;
    let inner = SurfaceCutter::bull(cutter.radius - t, (cutter.corner - t).max(0.0));
    let steepest = angle.to_radians().tan();
    for (points, feeds) in runs(path) {
        for (i, w) in points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let way = (b[0] - a[0]).hypot(b[1] - a[1]);
            let fall = a[2] - b[2];
            if i == 0 {
                assert!(way < 1e-9 && fall > 0.0, "{a:?} to {b:?}");
                assert_eq!(feeds[i], 400.0);
            } else {
                assert!(fall >= 0.0, "up from {a:?} to {b:?}");
                assert!(fall <= steepest * way + 1e-9, "too steep: {a:?} to {b:?}");
                if fall > 1e-9 {
                    assert_eq!(feeds[i], 700.0);
                }
            }
            for p in along(a, b) {
                let rest = surface
                    .drop_cutter(&inner, [p[0], p[1]])
                    .map_or(f64::NEG_INFINITY, |c| c.z);
                assert!(rest - t <= p[2], "into the part at {p:?}: {rest}");
            }
        }
        // In to the wall and out from it: the plunge is off the wall.
        let second = points[2];
        assert!((second[2] - points[1][2]).abs() < 1e-12, "a level lead in");
        assert!((second[0] - points[1][0]).hypot(second[1] - points[1][1]) > 0.3);
    }
}

/// A run without its plunge, its lead in and its lead out.
fn on_the_wall(run: &[P3]) -> &[P3] {
    &run[2..run.len() - 1]
}

fn signed_area(points: &[P3]) -> f64 {
    points
        .windows(2)
        .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
        .sum::<f64>()
        / 2.0
}

/// A cone with its tip at the work zero, 1 mm out for 2 mm down, to 20 mm
/// below it, 96 sides.
fn cone() -> TriMesh {
    let mut mesh = TriMesh::default();
    mesh.vertices.push([0.0, 0.0, 0.0]);
    for k in 0..96 {
        let a = std::f64::consts::TAU * f64::from(k) / 96.0;
        mesh.vertices.push([10.0 * a.cos(), 10.0 * a.sin(), -20.0]);
    }
    for k in 0..96 {
        mesh.triangles.push([0, 1 + k, 1 + (k + 1) % 96]);
    }
    mesh
}

#[test]
fn a_cone_is_cut_in_one_descent_never_steeper_or_deeper_a_lap_than_set() {
    let surface = Surface::new(&cone()).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    for (angle, max_stepdown, step) in [(5.0, None, 1.0), (1.0, None, 1.0), (5.0, Some(0.5), 0.5)] {
        let mut o = op(0.0, -8.0, 1.0);
        o.ramp = ramp(angle, max_stepdown);
        let path = waterline(&o, &surface, &tool).unwrap();
        check(&path, &surface, SurfaceCutter::flat(3.0), angle);
        let runs = runs(&path);
        assert_eq!(runs.len(), 1, "one descent at {angle} degrees");
        let wall = on_the_wall(&runs[0].0);
        assert_eq!(wall[0][2], 0.0);
        assert_eq!(wall.last().unwrap()[2], -8.0);
        // On the wall from the first level down: the cone's radius there
        // and the tool's, less the sides' sag and the tolerance.
        let sag = (std::f64::consts::PI / 96.0).cos();
        for p in wall.iter().filter(|p| p[2] < -1.0) {
            let r = p[0].hypot(p[1]);
            assert!(r <= 3.0 - p[2] / 2.0 + 0.011, "off the wall: {p:?}");
            assert!(r >= 3.0 - p[2] / 2.0 * sag - 0.011, "in the wall: {p:?}");
        }
        // The way round so far at each point, clockwise (climb milling).
        let mut turned = vec![0.0];
        for w in wall.windows(2) {
            let cross = w[0][0] * w[1][1] - w[0][1] * w[1][0];
            let dot = w[0][0] * w[1][0] + w[0][1] * w[1][1];
            turned.push(turned.last().unwrap() - cross.atan2(dot));
        }
        let lap = std::f64::consts::TAU;
        assert!(*turned.last().unwrap() > 8.0 / step * lap);
        // A lap on from each point: at most the step lower.
        let mut k = 0;
        for i in 0..wall.len() {
            let on = turned[i] + lap;
            while k + 1 < wall.len() && turned[k + 1] < on {
                k += 1;
            }
            if k + 1 >= wall.len() {
                break;
            }
            let t = (on - turned[k]) / (turned[k + 1] - turned[k]);
            let z = wall[k][2] + t * (wall[k + 1][2] - wall[k][2]);
            assert!(wall[i][2] - z <= step + 1e-6, "{} in a lap", wall[i][2] - z);
        }
        // Once round level at the bottom.
        let first = wall.iter().position(|p| p[2] == -8.0).unwrap();
        assert!(turned[wall.len() - 1] - turned[first] > lap - 0.05);
    }
}

/// A box of half sizes `half` at `top` whose sides lean out by `draft` (mm
/// out for a mm down), to `bottom`.
fn drafted_box(half: [f64; 2], top: f64, bottom: f64, draft: f64) -> TriMesh {
    let mut mesh = TriMesh::default();
    for (z, by) in [(top, 0.0), (bottom, draft * (top - bottom))] {
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            mesh.vertices
                .push([sx * (half[0] + by), sy * (half[1] + by), z]);
        }
    }
    mesh.triangles = vec![[0, 1, 2], [0, 2, 3]];
    for k in 0..4 {
        let next = (k + 1) % 4;
        mesh.triangles.push([k, 4 + k, 4 + next]);
        mesh.triangles.push([k, 4 + next, next]);
    }
    mesh
}

/// How far `p` is outside a rectangle of half sizes `half`.
fn outside(p: P3, half: [f64; 2]) -> f64 {
    (p[0].abs() - half[0])
        .max(0.0)
        .hypot((p[1].abs() - half[1]).max(0.0))
}

#[test]
fn a_box_with_a_draft_angle_is_cut_along_its_walls_both_ways_round() {
    let draft = 5.0_f64.to_radians().tan();
    let surface = Surface::new(&drafted_box([10.0, 7.0], 0.0, -12.0, draft)).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    for direction in [Direction::Climb, Direction::Conventional] {
        let mut o = op(0.0, -5.0, 1.0);
        o.direction = direction;
        o.ramp = ramp(3.0, None);
        let path = waterline(&o, &surface, &tool).unwrap();
        check(&path, &surface, SurfaceCutter::flat(3.0), 3.0);
        let runs = runs(&path);
        assert_eq!(runs.len(), 1);
        let wall = on_the_wall(&runs[0].0);
        assert_eq!(wall.last().unwrap()[2], -5.0);
        for p in wall.iter().filter(|p| p[2] <= -1.0) {
            let by = -p[2] * draft;
            let d = outside(*p, [10.0 + by, 7.0 + by]);
            assert!((d - 3.0).abs() < 0.011, "{d} from the wall at {p:?}");
        }
        let area = signed_area(wall);
        assert_eq!(area < 0.0, direction == Direction::Climb, "{area}");
    }
    // With stock to leave the walls keep it.
    let mut o = op(0.0, -3.0, 1.0);
    o.stock_to_leave = 0.4;
    o.ramp = ramp(3.0, None);
    let path = waterline(&o, &surface, &tool).unwrap();
    check(&path, &surface, SurfaceCutter::flat(3.4), 3.0);
}

/// Two cones of 45 degrees, their tips at the work zero's height 16 mm
/// apart, on a floor 9 mm below: a grid of half millimetres. The loops of
/// a 6 mm flat end mill round them meet 5 mm down.
fn two_bosses() -> TriMesh {
    let (nx, ny) = (68_u32, 36_u32);
    let mut mesh = TriMesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) / 2.0 - 17.0, f64::from(j) / 2.0 - 9.0);
            let z = -(x.abs() - 8.0).hypot(y);
            mesh.vertices.push([x, y, z.max(-9.0)]);
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            mesh.triangles
                .push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.triangles
                .push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

#[test]
fn a_ramp_ends_where_two_bosses_join_and_starts_again_round_both() {
    let surface = Surface::new(&two_bosses()).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    // Levels 1.26 apart: apart at -3.78, joined at -5.04.
    let mut o = op(0.0, -7.56, 1.3);
    o.ramp = ramp(5.0, None);
    let path = waterline(&o, &surface, &tool).unwrap();
    check(&path, &surface, SurfaceCutter::flat(3.0), 5.0);
    let runs = runs(&path);
    assert_eq!(runs.len(), 3, "a ramp round each boss and one round both");
    let extent = |k: usize| {
        let wall = on_the_wall(&runs[k].0);
        let low = wall.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let high = wall.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        (low, high, wall[0][2], wall.last().unwrap()[2])
    };
    let mut sides = Vec::new();
    for k in 0..2 {
        let (low, high, from, to) = extent(k);
        assert!(low > 0.5 || high < -0.5, "round one boss: {low} to {high}");
        sides.push(low > 0.0);
        assert_eq!(from, 0.0);
        assert!((to + 3.78).abs() < 1e-9, "{to}");
    }
    assert_ne!(sides[0], sides[1]);
    let (low, high, from, to) = extent(2);
    assert!(low < -11.0 && high > 11.0, "round both: {low} to {high}");
    assert!((from + 3.78).abs() < 1e-9, "{from}");
    assert_eq!(to, -7.56);
}

#[test]
fn a_ramp_ends_above_a_ledge_and_does_not_cross_it() {
    let mut mesh = drafted_box([10.0, 10.0], 0.0, -5.0, 0.0);
    let lower = drafted_box([20.0, 20.0], -5.0, -15.0, 0.0);
    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend(lower.vertices);
    mesh.triangles
        .extend(lower.triangles.iter().map(|t| t.map(|i| i + base)));
    let surface = Surface::new(&mesh).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut o = op(0.0, -8.0, 2.0);
    o.ramp = ramp(5.0, None);
    let path = waterline(&o, &surface, &tool).unwrap();
    check(&path, &surface, SurfaceCutter::flat(3.0), 5.0);
    let runs = runs(&path);
    assert_eq!(runs.len(), 2);
    // Down the upper wall to just above the ledge.
    let upper = on_the_wall(&runs[0].0);
    let end = upper.last().unwrap()[2];
    assert!((-5.0..-4.9).contains(&end), "{end}");
    for p in upper {
        assert!((outside(*p, [10.0, 10.0]) - 3.0).abs() < 0.011, "{p:?}");
    }
    // Then down the lower one, from the level above the ledge.
    let lower = on_the_wall(&runs[1].0);
    assert_eq!((lower[0][2], lower.last().unwrap()[2]), (-4.0, -8.0));
    for p in lower {
        assert!((outside(*p, [20.0, 20.0]) - 3.0).abs() < 0.011, "{p:?}");
    }
}

#[test]
fn a_slope_limit_and_a_boundary_leave_out_stretches_of_the_laps() {
    let (s, r) = (20.0_f64, 3.0_f64);
    let center = [0.0, 0.0, -s];
    let phis: Vec<f64> = (0..=36)
        .map(|i| (f64::from(i) * 2.5).to_radians())
        .collect();
    let surface = Surface::new(&hemisphere(center, s, &phis, 72)).unwrap();
    let tool = ball(1, 2.0 * r);
    let mut o = op(0.0, -12.0, 2.0);
    o.ramp = ramp(4.0, None);
    o.min_slope = Some(45.0);
    let path = waterline(&o, &surface, &tool).unwrap();
    check(&path, &surface, SurfaceCutter::ball(r), 4.0);
    // The ball's tip where the sphere is 45 degrees steep.
    let at45 = center[2] + (s + r) * 45.0_f64.to_radians().cos() - r;
    let runs_steep = runs(&path);
    for (points, _) in &runs_steep {
        for p in &points[1..] {
            assert!(p[2] <= at45 + 1.0, "a cut above the steep part: {p:?}");
        }
    }
    let lowest = runs_steep.last().unwrap().0.last().unwrap()[2];
    assert_eq!(lowest, -12.0);
    // A boundary: only the half in it, the leads too.
    o.boundary = Some(Region::new(
        Contour::rectangle([0.0, -30.0], [30.0, 30.0]),
        Vec::new(),
    ));
    let path = waterline(&o, &surface, &tool).unwrap();
    let half = runs(&path);
    assert!(half.len() > 1, "lifted between the laps");
    for (points, _) in &half {
        assert!(points.iter().all(|p| p[0] >= -1e-3));
    }
}

#[test]
fn bad_ramp_values_are_refused_in_words() {
    let surface = Surface::new(&cone()).unwrap();
    let tool = Tool::flat_end_mill(1, 6.0);
    for (values, message) in [
        (
            ramp(0.0, None),
            "The ramping angle must be more than 0 and less than 90 degrees.",
        ),
        (
            ramp(90.0, None),
            "The ramping angle must be more than 0 and less than 90 degrees.",
        ),
        (
            ramp(2.0, Some(1000.0)),
            "The maximum ramp stepdown is deeper than the tool's flutes are long.",
        ),
        (
            ramp(1e-6, None),
            "The ramp needs too many laps to go down the walls: make the ramping angle or the maximum ramp stepdown larger.",
        ),
    ] {
        let mut o = op(0.0, -8.0, 1.0);
        o.ramp = values;
        let refused = waterline(&o, &surface, &tool).unwrap_err();
        assert!(refused.to_string().contains(message), "{refused}");
    }
}
