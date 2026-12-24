// SPDX-License-Identifier: MIT
//! Adaptive clearing's test bench, first part: the rotation and roundness
//! checks. Run in release:
//!
//!   cargo run --release -p mitcad-cam --example adaptive_bench -- [options]
//!
//! Each job is a pocket centred on the origin, cleared by
//! [`adaptive_pocket`] as it is and turned by a few angles. A toolpath's
//! quality must not depend on how the part lies on the machine, so every
//! turned copy, turned back, must match the job's first angle:
//! - **length**, **time** (feeds, rapids at 5000 mm/min) and the **highest
//!   engagement** (the engine's own measure, [`engagement`]) within a
//!   tolerance;
//! - **shape**: the cutting moves at the floor, as points, against the
//!   first angle's: how far each point is from the other path (both ways),
//!   the 95th percentile and the largest. Where the cuts lie close together
//!   any two paths are near, so this is a number for the report, not a
//!   check.
//!
//! Jobs whose rings should be round (a disc: rings about its middle) also
//! get the **roundness** check: each closed ring at the floor against its
//! best-fit circle, the spread of the distances (out of round, as a
//! measuring machine gives it). A disc's outline is exact arcs, so a
//! turned disc is the same disc: its length and time cannot change, and
//! roundness is what shows rings that follow the grid.
//!
//! Options:
//! - `--sweep`: every 5 degrees from 0 to 45 (the spread, to set the
//!   tolerances) in place of 0, 15, 30 and 45;
//! - `--fine`: every half degree from 0 to 4.5: a direction the engine
//!   prefers changes the numbers smoothly with the angle, the grid's
//!   coarseness makes them jump even there. (Moving a job shows nothing:
//!   the engine lays its grid out from the job's own box.)
//! - `--only NAME`: the jobs whose name holds NAME;
//! - `--out DIR`: the report (`report.md`) and a picture per run
//!   (`NAME-ANGLE.svg`) go there; `adaptive-bench-out` by default;
//! - `--threads N`: runs at once (half the cores by default);
//! - `--save FILE`: every run's numbers as JSON, to compare a later build
//!   with (`--compare`);
//! - `--compare FILE`: a table of each run against the same job and angle
//!   in a saved run (another build of the engine): length, time, air,
//!   lifts, links, engagement, roundness, material left.
//!
//! The exit code is 1 when a check fails.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::time::Instant;

use mitcad_cam::geom::{Contour, Region, Vertex};
use mitcad_cam::ops::adaptive::{TransitionType, engagement_of_depth};
use mitcad_cam::ops::entry::Entry;
use mitcad_cam::ops::{
    Adaptive, Depths, Direction, Heights, PocketOp, adaptive_pocket, engagement,
};
use mitcad_cam::tool::{Cutting, Tool};
use mitcad_cam::toolpath::{Move, Toolpath, move_points};

/// The rapid rate of the time estimate (mm/min).
const RAPID: f64 = 5000.0;
/// Points along the cuts for the shape and the roundness, at most this
/// far apart (mm).
const SPACING: f64 = 0.25;

// Tolerances, set from sweeps (`--sweep`, `--fine`) of the engine with
// distances the same in every direction. Turned by only half a degree, a
// job's cut length and time already move by up to 2 % (5 % with an
// island): the number of fronts is a whole number, and the grid stays
// square to the axes. With distances measured in 16 directions they moved
// by up to 11 % with the angle, and a 340 mm disc's rings were 4.4 mm out
// of round.
/// Length and time: the largest difference from the first angle (%).
const TOL_LENGTH: f64 = 5.0;
const TOL_TIME: f64 = 5.0;
/// The highest engagement: the largest difference (degrees).
const TOL_ENGAGEMENT: f64 = 3.0;
/// Roundness: the largest out-of-round of a ring, as a share of the
/// Optimal Load (the rings are straight pieces within a quarter of the
/// grid's step, itself about a quarter of the load).
const TOL_ROUND: f64 = 0.2;

struct Job {
    name: &'static str,
    region: Region,
    tool_diameter: f64,
    /// Optimal Load: the width of a straight cut (mm).
    load: f64,
    transition: TransitionType,
    /// Rings about the origin should be round.
    round: bool,
}

/// A `w` by `h` rectangle about the origin with its corners rounded at
/// `r`.
fn rounded_rect(w: f64, h: f64, r: f64) -> Contour {
    let (x, y) = (w / 2.0, h / 2.0);
    if (h - 2.0 * r).abs() < 1e-9 {
        // A slot: half circles at the ends.
        return Contour::closed(vec![
            Vertex::new(x - r, -y, 1.0),
            Vertex::new(x - r, y, 0.0),
            Vertex::new(-x + r, y, 1.0),
            Vertex::new(-x + r, -y, 0.0),
        ]);
    }
    // A quarter turn's bulge.
    let q = (PI / 8.0).tan();
    Contour::closed(vec![
        Vertex::new(x - r, -y, q),
        Vertex::new(x, -y + r, 0.0),
        Vertex::new(x, y - r, q),
        Vertex::new(x - r, y, 0.0),
        Vertex::new(-x + r, y, q),
        Vertex::new(-x, y - r, 0.0),
        Vertex::new(-x, -y + r, q),
        Vertex::new(-x + r, -y, 0.0),
    ])
}

/// The width of a straight cut at 45 degrees with a 10 mm tool, as the
/// benchmark parts were cut.
const LOAD_45_D10: f64 = 5.0 * (1.0 - std::f64::consts::FRAC_1_SQRT_2);

fn jobs() -> Vec<Job> {
    let rect = |w: f64, h: f64| Contour::rectangle([-w / 2.0, -h / 2.0], [w / 2.0, h / 2.0]);
    vec![
        // The bug's own part: a 340 mm disc, 16 mm tool, Optimal Load 5 mm.
        Job {
            name: "disc-340",
            region: Region::new(Contour::circle([0.0, 0.0], 170.0), vec![]),
            tool_diameter: 16.0,
            load: 5.0,
            transition: TransitionType::Smooth,
            round: true,
        },
        Job {
            name: "disc-100",
            region: Region::new(Contour::circle([0.0, 0.0], 50.0), vec![]),
            tool_diameter: 10.0,
            load: 1.5,
            transition: TransitionType::StraightLine,
            round: true,
        },
        Job {
            name: "rect-60x30",
            region: Region::new(rect(60.0, 30.0), vec![]),
            tool_diameter: 6.0,
            load: 0.9,
            transition: TransitionType::StraightLine,
            round: false,
        },
        Job {
            name: "rect-70x50",
            region: Region::new(rect(70.0, 50.0), vec![]),
            tool_diameter: 10.0,
            load: 1.5,
            transition: TransitionType::Smooth,
            round: false,
        },
        Job {
            name: "l-pocket",
            region: Region::new(
                Contour::polygon(&[
                    [-45.0, -45.0],
                    [45.0, -45.0],
                    [45.0, -15.0],
                    [-15.0, -15.0],
                    [-15.0, 45.0],
                    [-45.0, 45.0],
                ]),
                vec![],
            ),
            tool_diameter: 10.0,
            load: 1.5,
            transition: TransitionType::StraightLine,
            round: false,
        },
        // The benchmark parts P1-P4 (P5, open to one side, and P6, the L,
        // apart): 10 mm tool at 45 degrees, P3 a 6 mm tool.
        Job {
            name: "p1-rect-r6",
            region: Region::new(rounded_rect(70.0, 50.0, 6.0), vec![]),
            tool_diameter: 10.0,
            load: LOAD_45_D10,
            transition: TransitionType::StraightLine,
            round: false,
        },
        Job {
            name: "p2-two-bosses",
            region: Region::new(
                rounded_rect(100.0, 60.0, 6.0),
                vec![
                    Contour::circle([-25.0, 0.0], 10.0),
                    Contour::circle([25.0, 0.0], 10.0),
                ],
            ),
            tool_diameter: 10.0,
            load: LOAD_45_D10,
            transition: TransitionType::StraightLine,
            round: false,
        },
        Job {
            name: "p3-slot-6.2",
            region: Region::new(rounded_rect(60.0, 6.2, 3.1), vec![]),
            tool_diameter: 6.0,
            load: 3.0 * (1.0 - std::f64::consts::FRAC_1_SQRT_2),
            transition: TransitionType::StraightLine,
            round: false,
        },
        Job {
            name: "p4-ring-channel",
            region: Region::new(rect(80.0, 80.0), vec![rect(48.0, 48.0)]),
            tool_diameter: 10.0,
            load: LOAD_45_D10,
            transition: TransitionType::StraightLine,
            round: false,
        },
        Job {
            name: "island-off-centre",
            region: Region::new(rect(100.0, 60.0), vec![Contour::circle([20.0, 8.0], 10.0)]),
            tool_diameter: 10.0,
            load: 1.5,
            transition: TransitionType::StraightLine,
            round: false,
        },
    ]
}

fn turn(p: [f64; 2], a: f64) -> [f64; 2] {
    let (s, c) = a.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

fn turn_contour(c: &Contour, a: f64) -> Contour {
    Contour {
        vertices: c
            .vertices
            .iter()
            .map(|v| {
                let p = turn(v.pos(), a);
                Vertex::new(p[0], p[1], v.bulge)
            })
            .collect(),
        closed: c.closed,
    }
}

fn turn_region(r: &Region, a: f64) -> Region {
    Region::new(
        turn_contour(&r.outer, a),
        r.islands.iter().map(|c| turn_contour(c, a)).collect(),
    )
}

fn turn_path(p: &Toolpath, a: f64) -> Toolpath {
    let t3 = |q: [f64; 3]| {
        let xy = turn([q[0], q[1]], a);
        [xy[0], xy[1], q[2]]
    };
    Toolpath {
        dwells: Vec::new(),
        moves: p
            .moves
            .iter()
            .map(|m| match *m {
                Move::Rapid { to } => Move::Rapid { to: t3(to) },
                Move::Line { to, feed } => Move::Line { to: t3(to), feed },
                Move::Arc {
                    to,
                    center,
                    ccw,
                    feed,
                } => Move::Arc {
                    to: t3(to),
                    center: turn(center, a),
                    ccw,
                    feed,
                },
            })
            .collect(),
        cycles: p.cycles.clone(),
    }
}

const FLOOR: f64 = -5.0;

fn op(job: &Job, region: Region) -> PocketOp {
    let r = job.tool_diameter / 2.0;
    PocketOp {
        region,
        stepover: None,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: FLOOR,
            step_down: -FLOOR,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 10000.0,
            feed: 1500.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Helix {
            radius: 0.4 * job.tool_diameter,
            angle: 3.0,
        },
        adaptive: Some(Adaptive {
            max_engagement: engagement_of_depth(job.load, r),
            transition_type: job.transition,
            ..Default::default()
        }),
        finish: Default::default(),
    }
}

/// The cutting moves at the floor as chains of points (a chain ends where
/// the tool leaves the floor): the points at most [`SPACING`] apart, and
/// for each move's end its index among them.
fn floor_chains(p: &Toolpath) -> Vec<(Vec<[f64; 2]>, Vec<usize>)> {
    let on_floor = |z: f64| (z - FLOOR).abs() < 1e-6;
    let mut chains = Vec::new();
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        let cut = !matches!(m, Move::Rapid { .. });
        if let Some(from) = at
            && cut
            && on_floor(from[2])
            && on_floor(m.to()[2])
        {
            if pts.is_empty() {
                pts.push([from[0], from[1]]);
                ends.push(0);
            }
            let mut prev = from;
            for q in move_points(from, m, 0.005) {
                let len = (q[0] - prev[0]).hypot(q[1] - prev[1]);
                let n = (len / SPACING).ceil().max(1.0) as usize;
                for k in 1..=n {
                    let t = k as f64 / n as f64;
                    pts.push([
                        prev[0] + (q[0] - prev[0]) * t,
                        prev[1] + (q[1] - prev[1]) * t,
                    ]);
                }
                prev = q;
            }
            ends.push(pts.len() - 1);
        } else if !pts.is_empty() {
            chains.push((std::mem::take(&mut pts), std::mem::take(&mut ends)));
        }
        at = Some(m.to());
    }
    if !pts.is_empty() {
        chains.push((pts, ends));
    }
    chains
}

/// The closed rings at the floor that go once round the origin: where a
/// chain comes back to a move's end it passed before.
fn rings(chains: &[(Vec<[f64; 2]>, Vec<usize>)]) -> Vec<Vec<[f64; 2]>> {
    let key = |p: [f64; 2]| ((p[0] * 1e5).round() as i64, (p[1] * 1e5).round() as i64);
    let mut out = Vec::new();
    for (pts, ends) in chains {
        let mut seen: HashMap<(i64, i64), usize> = HashMap::new();
        for &e in ends {
            let k = key(pts[e]);
            if let Some(&s) = seen.get(&k)
                && e > s + 8
            {
                let ring = &pts[s..=e];
                // Once round the origin.
                let mut sweep = 0.0;
                for w in ring.windows(2) {
                    let mut d = w[1][1].atan2(w[1][0]) - w[0][1].atan2(w[0][0]);
                    if d > PI {
                        d -= 2.0 * PI;
                    } else if d < -PI {
                        d += 2.0 * PI;
                    }
                    sweep += d;
                }
                if (sweep.abs() - 2.0 * PI).abs() < 0.1 {
                    out.push(ring.to_vec());
                }
                seen.clear();
            }
            seen.insert(k, e);
        }
    }
    out
}

/// The best-fit circle of points (least squares on the circle's equation,
/// about the points' mean): its radius and the spread of the points'
/// distances from its middle (out of round).
fn out_of_round(pts: &[[f64; 2]]) -> (f64, f64) {
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p[0]).sum::<f64>() / n;
    let my = pts.iter().map(|p| p[1]).sum::<f64>() / n;
    let (mut suu, mut suv, mut svv, mut su3, mut sv3, mut suvv, mut svuu) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pts {
        let (u, v) = (p[0] - mx, p[1] - my);
        suu += u * u;
        suv += u * v;
        svv += v * v;
        su3 += u * u * u;
        sv3 += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    // The middle (uc, vc) solves
    // [suu suv; suv svv] (uc, vc) = ((su3 + suvv) / 2, (sv3 + svuu) / 2).
    let det = suu * svv - suv * suv;
    let (bu, bv) = ((su3 + suvv) / 2.0, (sv3 + svuu) / 2.0);
    let (uc, vc) = if det.abs() > 1e-12 {
        ((bu * svv - bv * suv) / det, (suu * bv - suv * bu) / det)
    } else {
        (0.0, 0.0)
    };
    let c = [mx + uc, my + vc];
    let (mut lo, mut hi, mut sum) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for p in pts {
        let d = (p[0] - c[0]).hypot(p[1] - c[1]);
        lo = lo.min(d);
        hi = hi.max(d);
        sum += d;
    }
    (sum / n, hi - lo)
}

/// Points in square cells, for the nearest point.
struct Cells {
    size: f64,
    map: HashMap<(i64, i64), Vec<[f64; 2]>>,
}

impl Cells {
    fn new(pts: &[[f64; 2]], size: f64) -> Cells {
        let mut map: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
        for &p in pts {
            map.entry(Self::cell(p, size)).or_default().push(p);
        }
        Cells { size, map }
    }

    fn cell(p: [f64; 2], size: f64) -> (i64, i64) {
        ((p[0] / size).floor() as i64, (p[1] / size).floor() as i64)
    }

    /// The distance from `p` to the nearest point.
    fn nearest(&self, p: [f64; 2]) -> f64 {
        let (ci, cj) = Self::cell(p, self.size);
        let mut best = f64::INFINITY;
        for ring in 0..1000i64 {
            // Every point in ring `ring` or beyond is at least
            // `(ring - 1) * size` away.
            if best <= (ring - 1).max(0) as f64 * self.size {
                break;
            }
            for i in ci - ring..=ci + ring {
                for j in cj - ring..=cj + ring {
                    if (i - ci).abs() != ring && (j - cj).abs() != ring {
                        continue;
                    }
                    if let Some(v) = self.map.get(&(i, j)) {
                        for q in v {
                            best = best.min((p[0] - q[0]).hypot(p[1] - q[1]));
                        }
                    }
                }
            }
        }
        best
    }
}

/// The distances from each point of `a` to the path `b`, both ways: the
/// 95th percentile and the largest.
fn shape_distance(a: &[[f64; 2]], b: &[[f64; 2]]) -> (f64, f64) {
    if a.is_empty() || b.is_empty() {
        return (f64::INFINITY, f64::INFINITY);
    }
    let (ca, cb) = (Cells::new(a, 2.0), Cells::new(b, 2.0));
    let mut d: Vec<f64> = a.iter().map(|&p| cb.nearest(p)).collect();
    d.extend(b.iter().map(|&p| ca.nearest(p)));
    d.sort_by(f64::total_cmp);
    let p95 = d[((d.len() as f64 * 0.95) as usize).min(d.len() - 1)];
    (p95, *d.last().unwrap())
}

/// The material at the floor on a square grid: cut by the tool's disc
/// along the moves, to tell the moves at the floor that cut from those
/// that go through cleared ground (air).
struct Stock {
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    material: Vec<bool>,
}

impl Stock {
    fn new(region: &Region, cell: f64) -> Stock {
        let (min, max) = region.outer.bounds().expect("an outline");
        let x0 = min[0] - cell;
        let y0 = min[1] - cell;
        let nx = ((max[0] - min[0]) / cell).ceil() as usize + 3;
        let ny = ((max[1] - min[1]) / cell).ceil() as usize + 3;
        let mut material = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let p = [x0 + (i as f64 + 0.5) * cell, y0 + (j as f64 + 0.5) * cell];
                material[j * nx + i] =
                    region.outer.contains(p) && !region.islands.iter().any(|c| c.contains(p));
            }
        }
        Stock {
            x0,
            y0,
            cell,
            nx,
            ny,
            material,
        }
    }

    /// Clears the tool's disc at `p`; the cells it took.
    fn cut(&mut self, p: [f64; 2], r: f64) -> usize {
        let (fi, fj) = ((p[0] - self.x0) / self.cell, (p[1] - self.y0) / self.cell);
        let k = (r / self.cell).ceil() as i64 + 1;
        let mut taken = 0;
        for j in (fj as i64 - k).max(0)..=(fj as i64 + k).min(self.ny as i64 - 1) {
            for i in (fi as i64 - k).max(0)..=(fi as i64 + k).min(self.nx as i64 - 1) {
                let c = [
                    self.x0 + (i as f64 + 0.5) * self.cell,
                    self.y0 + (j as f64 + 0.5) * self.cell,
                ];
                let n = j as usize * self.nx + i as usize;
                if self.material[n] && (c[0] - p[0]).hypot(c[1] - p[1]) <= r {
                    self.material[n] = false;
                    taken += 1;
                }
            }
        }
        taken
    }

    fn left(&self) -> f64 {
        self.material.iter().filter(|&&m| m).count() as f64 * self.cell * self.cell
    }
}

/// What a toolpath does at the floor: the length of its feed moves there
/// that cut nothing (air), how many times it goes up off the floor, how
/// many stretches of air at least a tool radius long it has there (the
/// links where it stays down), and the material it leaves (mm²; corners a
/// flat tool cannot reach, and the stock's cells along the walls, count).
fn floor_use(p: &Toolpath, region: &Region, r: f64) -> (f64, usize, usize, f64) {
    let cell = r / 8.0;
    let mut stock = Stock::new(region, cell);
    let on_floor = |z: f64| (z - FLOOR).abs() < 1e-6;
    let (mut air, mut lifts, mut links) = (0.0, 0, 0);
    let mut run = 0.0;
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        let to = m.to();
        if let Some(from) = at {
            let feed = !matches!(m, Move::Rapid { .. });
            if on_floor(from[2]) && !on_floor(to[2]) && to[2] > from[2] {
                lifts += 1;
            }
            if feed && on_floor(from[2]) && on_floor(to[2]) {
                let mut prev = from;
                for q in move_points(from, m, 0.005) {
                    let len = (q[0] - prev[0]).hypot(q[1] - prev[1]);
                    let n = (len / (2.0 * cell)).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let s = [
                            prev[0] + (q[0] - prev[0]) * t,
                            prev[1] + (q[1] - prev[1]) * t,
                        ];
                        if stock.cut(s, r) == 0 {
                            air += len / n as f64;
                            run += len / n as f64;
                        } else {
                            if run >= r {
                                links += 1;
                            }
                            run = 0.0;
                        }
                    }
                    prev = q;
                }
            } else if feed && to[2] <= FLOOR + 1e-6 {
                // Down to the floor (helix, ramp, plunge): clears the bore.
                for q in move_points(from, m, 0.005) {
                    stock.cut([q[0], q[1]], r);
                }
            } else {
                if run >= r {
                    links += 1;
                }
                run = 0.0;
            }
        }
        at = Some(to);
    }
    if run >= r {
        links += 1;
    }
    (air, lifts, links, stock.left())
}

struct RunResult {
    job: usize,
    angle: f64,
    seconds: f64,
    /// The toolpath turned back to the job's first angle, or the error.
    path: Result<Toolpath, String>,
    length: f64,
    time: f64,
    engagement: f64,
    /// Rings found, the worst out-of-round (mm) and its ring's radius.
    rings: usize,
    worst_round: f64,
    worst_round_radius: f64,
    points: Vec<[f64; 2]>,
    /// From [`floor_use`].
    air: f64,
    lifts: usize,
    links: usize,
    left: f64,
}

fn run(index: usize, job: &Job, angle: f64) -> RunResult {
    let a = angle.to_radians();
    let region = turn_region(&job.region, a);
    let o = op(job, region.clone());
    let tool = Tool::flat_end_mill(1, job.tool_diameter);
    let started = Instant::now();
    let made = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap());
    let seconds = started.elapsed().as_secs_f64();
    let mut out = RunResult {
        job: index,
        angle,
        seconds,
        path: Err(String::new()),
        length: 0.0,
        time: 0.0,
        engagement: 0.0,
        rings: 0,
        worst_round: 0.0,
        worst_round_radius: 0.0,
        points: Vec::new(),
        air: 0.0,
        lifts: 0,
        links: 0,
        left: 0.0,
    };
    let p = match made {
        Ok(p) => p,
        Err(e) => {
            out.path = Err(e.message);
            return out;
        }
    };
    out.length = p.cut_length();
    out.time = p.duration(RAPID);
    out.engagement = engagement(&p, &region, job.tool_diameter / 2.0, FLOOR).unwrap_or(f64::NAN);
    (out.air, out.lifts, out.links, out.left) = floor_use(&p, &region, job.tool_diameter / 2.0);
    let back = turn_path(&p, -a);
    let chains = floor_chains(&back);
    if job.round {
        let rs = rings(&chains);
        out.rings = rs.len();
        for ring in &rs {
            let (rad, oor) = out_of_round(ring);
            if oor > out.worst_round {
                out.worst_round = oor;
                out.worst_round_radius = rad;
            }
        }
    }
    out.points = chains.into_iter().flat_map(|(p, _)| p).collect();
    out.path = Ok(back);
    out
}

/// A picture of a run: the pocket's outline and the cuts at the floor
/// (turned back), the rapids and the ways off the floor left out.
fn svg(job: &Job, r: &RunResult) -> String {
    let (min, max) = job
        .region
        .outer
        .bounds()
        .unwrap_or(([-1.0, -1.0], [1.0, 1.0]));
    let pad = job.tool_diameter;
    let (w, h) = (max[0] - min[0] + 2.0 * pad, max[1] - min[1] + 2.0 * pad);
    let scale = 1000.0 / w.max(h);
    let px = |p: [f64; 2]| ((p[0] - min[0] + pad) * scale, (max[1] + pad - p[1]) * scale);
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}"><rect width="100%" height="100%" fill="white"/>"#,
        w * scale,
        h * scale
    );
    let outline = |c: &Contour| {
        let o = Toolpath {
            dwells: Vec::new(),
            moves: {
                let mut v = vec![Move::Rapid {
                    to: [c.vertices[0].x, c.vertices[0].y, 0.0],
                }];
                let n = c.vertices.len();
                for k in 0..n {
                    let a = c.vertices[k];
                    let b = c.vertices[(k + 1) % n];
                    v.push(if a.bulge == 0.0 {
                        Move::Line {
                            to: [b.x, b.y, 0.0],
                            feed: 1.0,
                        }
                    } else {
                        // Centre of the bulged segment.
                        let (dx, dy) = (b.x - a.x, b.y - a.y);
                        let k = (1.0 - a.bulge * a.bulge) / (4.0 * a.bulge);
                        Move::Arc {
                            to: [b.x, b.y, 0.0],
                            center: [a.x + dx / 2.0 - k * dy, a.y + dy / 2.0 + k * dx],
                            ccw: a.bulge > 0.0,
                            feed: 1.0,
                        }
                    });
                }
                v
            },
            cycles: vec![],
        };
        let mut d = String::new();
        let mut at = None;
        for m in &o.moves {
            match at {
                None => {
                    let (x, y) = px([m.to()[0], m.to()[1]]);
                    let _ = write!(d, "M{x:.2},{y:.2}");
                }
                Some(from) => {
                    for q in move_points(from, m, 0.01) {
                        let (x, y) = px([q[0], q[1]]);
                        let _ = write!(d, " L{x:.2},{y:.2}");
                    }
                }
            }
            at = Some(m.to());
        }
        format!(r#"<path d="{d}" fill="none" stroke="black" stroke-width="2"/>"#)
    };
    let _ = writeln!(s, "{}", outline(&job.region.outer));
    for i in &job.region.islands {
        let _ = writeln!(s, "{}", outline(i));
    }
    if let Ok(p) = &r.path {
        for (pts, _) in floor_chains(p) {
            let mut d = String::new();
            for (k, q) in pts.iter().enumerate() {
                let (x, y) = px(*q);
                let _ = write!(d, "{}{x:.2},{y:.2}", if k == 0 { "M" } else { " L" });
            }
            let _ = writeln!(
                s,
                r##"<path d="{d}" fill="none" stroke="#1f5fbf" stroke-width="1"/>"##
            );
        }
    }
    let _ = writeln!(
        s,
        r#"<text x="10" y="24" font-family="sans-serif" font-size="20">{} turned {}°, shown turned back</text></svg>"#,
        job.name, r.angle
    );
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let sweep = args.iter().any(|a| a == "--sweep");
    let fine = args.iter().any(|a| a == "--fine");
    let only = value("--only");
    let out_dir = value("--out").unwrap_or_else(|| "adaptive-bench-out".into());
    let threads: usize = value("--threads")
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1))
        });
    std::fs::create_dir_all(&out_dir).expect("the output folder");
    let angles: Vec<f64> = if fine {
        (0..=9).map(|k| 0.5 * k as f64).collect()
    } else if sweep {
        (0..=9).map(|k| 5.0 * k as f64).collect()
    } else {
        vec![0.0, 15.0, 30.0, 45.0]
    };
    let jobs: Vec<Job> = jobs()
        .into_iter()
        .filter(|j| only.as_deref().is_none_or(|o| j.name.contains(o)))
        .collect();
    let tasks: Vec<(usize, f64)> = (0..jobs.len())
        .flat_map(|j| angles.iter().map(move |&a| (j, a)))
        .collect();
    let next = Mutex::new(0usize);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads.min(tasks.len()).max(1) {
            s.spawn(|| {
                loop {
                    let t = {
                        let mut n = next.lock().unwrap();
                        let t = *n;
                        *n += 1;
                        t
                    };
                    let Some(&(j, a)) = tasks.get(t) else {
                        break;
                    };
                    let r = run(j, &jobs[j], a);
                    eprintln!("{} {}°: {:.1} s", jobs[j].name, a, r.seconds);
                    results.lock().unwrap().push(r);
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| (a.job, a.angle).partial_cmp(&(b.job, b.angle)).unwrap());

    // Failures: (how far over its tolerance, as a multiple, job, text).
    let mut failures: Vec<(f64, String)> = Vec::new();
    let mut table = String::new();
    let _ = writeln!(
        table,
        "| Job | Angle | Time to make (s) | Cut length (mm) | Δ % | Cycle time (min) | Δ % | Max engagement (°) | Δ ° | Shape p95 / max (mm) | Air (mm) | Lifts | Links | Left (mm²) | Rings | Worst out-of-round (mm) at radius |"
    );
    let _ = writeln!(
        table,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for r in &results {
        let job = &jobs[r.job];
        let svg_name = format!("{}-{:04.1}.svg", job.name, r.angle);
        let _ = std::fs::write(format!("{out_dir}/{svg_name}"), svg(job, r));
        let base = results
            .iter()
            .find(|b| b.job == r.job && b.angle == angles[0])
            .unwrap();
        if let Err(e) = &r.path {
            let _ = writeln!(
                table,
                "| {} | {}° | {:.1} | refused: {e} | | | | | | | | | | | | |",
                job.name, r.angle, r.seconds
            );
            failures.push((
                f64::INFINITY,
                format!("{} turned {}°: refused ({e})", job.name, r.angle),
            ));
            continue;
        }
        let pct = |v: f64, b: f64| 100.0 * (v - b) / b;
        let dl = pct(r.length, base.length);
        let dt = pct(r.time, base.time);
        let de = r.engagement - base.engagement;
        let (p95, max) = if r.angle == angles[0] {
            (0.0, 0.0)
        } else {
            shape_distance(&r.points, &base.points)
        };
        let _ = writeln!(
            table,
            "| {} | {}° | {:.1} | {:.0} | {:+.2} | {:.2} | {:+.2} | {:.1} | {:+.1} | {:.2} / {:.2} | {:.0} | {} | {} | {:.1} | {} | {} |",
            job.name,
            r.angle,
            r.seconds,
            r.length,
            dl,
            r.time,
            dt,
            r.engagement,
            de,
            p95,
            max,
            r.air,
            r.lifts,
            r.links,
            r.left,
            if job.round {
                r.rings.to_string()
            } else {
                "-".into()
            },
            if job.round && r.rings > 0 {
                format!("{:.2} at R{:.0}", r.worst_round, r.worst_round_radius)
            } else {
                "-".into()
            },
        );
        let mut check = |over: f64, text: String| {
            if over > 1.0 {
                failures.push((over, format!("{} turned {}°: {text}", job.name, r.angle)));
            }
        };
        check(
            dl.abs() / TOL_LENGTH,
            format!("cut length {dl:+.2} % (limit {TOL_LENGTH} %)"),
        );
        check(
            dt.abs() / TOL_TIME,
            format!("cycle time {dt:+.2} % (limit {TOL_TIME} %)"),
        );
        check(
            de.abs() / TOL_ENGAGEMENT,
            format!("max engagement {de:+.1}° (limit {TOL_ENGAGEMENT}°)"),
        );
        if job.round {
            let limit = TOL_ROUND * job.load;
            check(
                r.worst_round / limit,
                format!(
                    "rings not round: {:.2} mm out of round at R{:.0} (limit {limit:.2} mm)",
                    r.worst_round, r.worst_round_radius
                ),
            );
            if r.rings == 0 {
                failures.push((
                    f64::INFINITY,
                    format!("{} turned {}°: no closed ring found", job.name, r.angle),
                ));
            }
        }
    }
    failures.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut report = String::new();
    let _ = writeln!(report, "# Adaptive bench: rotation and roundness\n");
    let _ = writeln!(
        report,
        "{} jobs, angles {:?}; {} failures.\n",
        jobs.len(),
        angles,
        failures.len()
    );
    if !failures.is_empty() {
        let _ = writeln!(report, "## Failures, worst first\n");
        for (over, text) in &failures {
            if over.is_finite() {
                let _ = writeln!(report, "- {text} ({over:.1}× the limit)");
            } else {
                let _ = writeln!(report, "- {text}");
            }
        }
        let _ = writeln!(report);
    }
    let _ = writeln!(report, "## All runs\n\n{table}");
    if let Some(file) = value("--save") {
        let runs: Vec<serde_json::Value> = results
            .iter()
            .map(|r| {
                serde_json::json!({
                    "job": jobs[r.job].name,
                    "angle": r.angle,
                    "refused": r.path.as_ref().err(),
                    "seconds": r.seconds,
                    "length": r.length,
                    "time": r.time,
                    "engagement": r.engagement,
                    "air": r.air,
                    "lifts": r.lifts,
                    "links": r.links,
                    "left": r.left,
                    "rings": r.rings,
                    "worst_round": r.worst_round,
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&runs).expect("JSON");
        std::fs::write(&file, text).expect("the --save file");
    }
    if let Some(file) = value("--compare") {
        let text = std::fs::read_to_string(&file).expect("the --compare file");
        let saved: Vec<serde_json::Value> = serde_json::from_str(&text).expect("a saved run");
        let _ = writeln!(report, "## Against {file}\n");
        let _ = writeln!(
            report,
            "| Job | Angle | Length Δ % | Time Δ % | Air (mm) then → now | Lifts | Links | Max engagement (°) | Out-of-round (mm) | Left (mm²) |"
        );
        let _ = writeln!(report, "|---|---|---|---|---|---|---|---|---|---|");
        for r in &results {
            let name = jobs[r.job].name;
            let Some(b) = saved
                .iter()
                .find(|b| b["job"] == name && b["angle"].as_f64() == Some(r.angle))
            else {
                let _ = writeln!(
                    report,
                    "| {name} | {}° | not in the saved run | | | | | | | |",
                    r.angle
                );
                continue;
            };
            let f = |k: &str| b[k].as_f64().unwrap_or(f64::NAN);
            if r.path.is_err() || !b["refused"].is_null() {
                let _ = writeln!(
                    report,
                    "| {name} | {}° | refused then: {}, now: {} | | | | | | | |",
                    r.angle,
                    !b["refused"].is_null(),
                    r.path.is_err()
                );
                continue;
            }
            let _ = writeln!(
                report,
                "| {name} | {}° | {:+.1} | {:+.1} | {:.0} → {:.0} | {} → {} | {} → {} | {:.1} → {:.1} | {} | {:.0} → {:.0} |",
                r.angle,
                100.0 * (r.length - f("length")) / f("length"),
                100.0 * (r.time - f("time")) / f("time"),
                f("air"),
                r.air,
                f("lifts"),
                r.lifts,
                f("links"),
                r.links,
                f("engagement"),
                r.engagement,
                if jobs[r.job].round {
                    format!("{:.2} → {:.2}", f("worst_round"), r.worst_round)
                } else {
                    "-".into()
                },
                f("left"),
                r.left,
            );
        }
        let _ = writeln!(report);
    }
    let _ = std::fs::write(format!("{out_dir}/report.md"), &report);
    print!("{report}");
    if !failures.is_empty() {
        std::process::exit(1);
    }
}
