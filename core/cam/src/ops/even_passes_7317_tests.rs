// SPDX-License-Identifier: MIT
//! 3D Adaptive Clearing round a plain box in a box of stock (mitcad#7317,
//! GitHub #2023): the passes beside each straight side run straight, those
//! round the corners evenly, on the deep levels round the part and on the
//! skin on top of it, with the values the panel starts a new operation with.

use super::adaptive::settled::{By, tried};
use super::adaptive::{
    Adaptive, EarlierCut, TransitionType, engagement_after, engagement_of_depth,
};
use super::entry::Entry;
use super::roughing::{Roughing3dOp, Told, roughing_told};
use super::surface::Surface;
use super::{Depths, Direction, Heights};
use crate::collision::TriMesh;
use crate::geom::{Contour, Region};
use crate::tool::{Cutting, Tool};
use crate::toolpath::{Motion, Move, Toolpath, move_points};

/// How far a pass may stray from its line along a side, and how much one
/// corner may be cut otherwise than the next (of the tool's diameter).
const EVEN: f64 = 0.05;

/// The part and the stock round it for a tool `d` wide: neither a whole
/// number of the planner's cells.
struct Job {
    d: f64,
    op: Roughing3dOp,
    surface: Surface,
    tool: Tool,
    part: [f64; 2],
    stock: [[f64; 2]; 2],
}

impl Job {
    fn new(d: f64) -> Job {
        let part = [6.13 * d, 4.07 * d];
        let stock = [[-d, -d], [part[0] + d, part[1] + d]];
        let deep = 0.8 * d + 1.0;
        let mut mesh = TriMesh::default();
        for z in [-deep - 1.0, -1.0] {
            for [x, y] in [[0.0, 0.0], [part[0], 0.0], part, [0.0, part[1]]] {
                mesh.vertices.push([x, y, z]);
            }
        }
        mesh.triangles
            .extend([[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]);
        for k in 0..4 {
            let next = (k + 1) % 4;
            mesh.triangles
                .extend([[k, next, next + 4], [k, next + 4, k + 4]]);
        }
        let op = Roughing3dOp {
            boundary: None,
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -deep,
                step_down: 0.5 * d,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: (0.1 * d).min(0.5),
            floor_stock: None,
            cutting: Cutting {
                spindle_rpm: 12000.0,
                feed: 1200.0,
                plunge_feed: 300.0,
                ramp_feed: None,
            },
            entry: Entry::Helix {
                radius: 0.475 * d,
                angle: 2.0,
            },
            adaptive: Some(Adaptive {
                max_engagement: engagement_of_depth(0.4 * d, d / 2.0),
                transition_type: TransitionType::Smooth,
                min_cutting_radius: 0.1 * d,
                no_engagement_feed: Some(3000.0),
                lift_height: 0.3,
                ..Adaptive::default()
            }),
            tolerance: None,
            stock_contours: Some(stock),
            stock_offset: None,
            fine_step_down: Some(0.5 * d / 4.0),
            deep_first: true,
            wide_where_shallow: true,
        };
        Job {
            d,
            op,
            surface: Surface::new(&mesh).unwrap(),
            tool: Tool::flat_end_mill(1, d),
            part,
            stock,
        }
    }

    fn planned(&self) -> (Toolpath, Told) {
        roughing_told(&self.op, &self.surface, &self.tool).unwrap()
    }

    /// The heights of the floors cut, and the first move on each.
    fn floors(&self, path: &Toolpath) -> Vec<(f64, usize)> {
        let mut out: Vec<(f64, usize)> = Vec::new();
        for (k, pair) in path.moves.windows(2).enumerate() {
            let (a, b) = (pair[0].to(), pair[1].to());
            if self.cuts(&pair[1])
                && (a[2] - b[2]).abs() < 1e-9
                && b[2] < 0.0
                && (a[0] - b[0]).hypot(a[1] - b[1]) > 0.5
                && out.iter().all(|o| (o.0 - b[2]).abs() > 1e-6)
            {
                out.push((b[2], k + 1));
            }
        }
        out
    }

    fn cuts(&self, m: &Move) -> bool {
        match m {
            Move::Rapid { .. } => false,
            Move::Line { feed, .. } | Move::Arc { feed, .. } => *feed <= self.op.cutting.feed,
        }
    }

    /// The ways the tool goes at the floor `z` without leaving it, as points
    /// close together.
    fn ways(&self, path: &Toolpath, z: f64) -> Vec<Vec<[f64; 2]>> {
        let mut ways: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut on = false;
        for pair in path.moves.windows(2) {
            let (from, to) = (pair[0].to(), pair[1].to());
            if !(self.cuts(&pair[1]) && (from[2] - z).abs() < 1e-6 && (to[2] - z).abs() < 1e-6) {
                on = false;
                continue;
            }
            if !on {
                ways.push(vec![[from[0], from[1]]]);
                on = true;
            }
            let way = ways.last_mut().unwrap();
            for q in move_points(from, &pair[1], 0.001) {
                let p = *way.last().unwrap();
                let l = (q[0] - p[0]).hypot(q[1] - p[1]);
                let n = (l / (0.05 * self.d)).ceil().max(1.0);
                for k in 1..=n as usize {
                    let t = k as f64 / n;
                    way.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
                }
            }
        }
        ways
    }
}

/// What a way does along one side, off the corners at its ends.
struct Stretch {
    /// Along X (0) or Y (1), and whether up it.
    along: usize,
    up: bool,
    /// The points of the way it goes from and to.
    from: usize,
    to: usize,
    /// How far from the axis it runs next to the corner before it, and next
    /// to the one after.
    first: f64,
    last: f64,
    /// How far from the axis its line runs, at the most often.
    line: f64,
    /// Between the nearest and the farthest of it.
    strays: f64,
    /// How far it comes back on its way across: nothing for a pass that steps
    /// in from the lap before.
    wavers: f64,
    /// Long enough to tell.
    told: bool,
}

/// The stretches of a way in their order: each as far as it goes within 45
/// degrees of one side.
fn stretches(way: &[[f64; 2]], d: f64) -> Vec<Stretch> {
    let heads = |k: usize| {
        let (dx, dy) = (way[k + 1][0] - way[k][0], way[k + 1][1] - way[k][1]);
        if dx.abs() > dy.abs() {
            (0, dx > 0.0)
        } else {
            (1, dy > 0.0)
        }
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from + 1 < way.len() {
        let head = heads(from);
        let mut to = from + 1;
        while to + 1 < way.len() && heads(to) == head {
            to += 1;
        }
        let along = head.0;
        let (a, b) = (way[from][along], way[to][along]);
        // (The corners, and the arcs in and out.)
        let off = 0.75 * d;
        let mut across: Vec<f64> = way[from..=to]
            .iter()
            .filter(|p| (p[along] - a).abs() > off && (p[along] - b).abs() > off)
            .map(|p| p[1 - along])
            .collect();
        let told = (b - a).abs() > 2.0 * off + 0.5 * d && across.len() > 2;
        // The farthest it goes one way after having gone the other.
        let (mut up, mut down) = (0.0_f64, 0.0_f64);
        let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in &across {
            (lowest, highest) = (lowest.min(v), highest.max(v));
            (up, down) = (up.max(v - lowest), down.max(highest - v));
        }
        let ends = [across.first(), across.last()].map(|v| v.copied().unwrap_or(0.0));
        across.sort_by(f64::total_cmp);
        let strays = match (across.first(), across.last()) {
            (Some(lo), Some(hi)) => hi - lo,
            _ => 0.0,
        };
        out.push(Stretch {
            along,
            up: head.1,
            from,
            to,
            first: ends[0],
            last: ends[1],
            line: across.get(across.len() / 2).copied().unwrap_or(0.0),
            strays,
            wavers: up.min(down),
            told,
        });
        from = to;
    }
    out
}

/// What a corner is round.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Round {
    /// What is left of the stock.
    Stock,
    /// The part, from its wall to its wall.
    Part,
    /// From a lap round the stock onto the part's wall, or off it.
    Between,
}

/// A corner of a way between two sides.
#[derive(Debug)]
struct Corner {
    round: Round,
    /// How far the way stays from where the sides beside it would meet.
    cut: f64,
    /// The lap steps in from the one before on the side after it: what the
    /// lap before left there is not as at the others.
    steps_in: bool,
}

/// The corners of a way whose `sides` (all its stretches) are long enough to
/// tell; `walls`: where the tool runs beside the part, for each axis.
fn corners(
    way: &[[f64; 2]],
    sides: &[Stretch],
    walls: Option<[[f64; 2]; 2]>,
    d: f64,
) -> Vec<Corner> {
    // The way the laps step in on: that on which the sides stray the most.
    let of = |along: usize, up: bool| -> f64 {
        sides
            .iter()
            .filter(|s| s.told && (s.along, s.up) == (along, up))
            .map(|s| s.strays)
            .sum()
    };
    let steps = [(0, false), (0, true), (1, false), (1, true)]
        .into_iter()
        .max_by(|a, b| of(a.0, a.1).total_cmp(&of(b.0, b.1)));
    let on_wall = |along: usize, v: f64| {
        walls.is_some_and(|w| w[1 - along].iter().any(|w| (v - w).abs() <= EVEN * d))
    };
    let mut out = Vec::new();
    for pair in sides.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if !(a.told && b.told) || a.along == b.along {
            continue;
        }
        let mut meet = [0.0; 2];
        meet[1 - a.along] = a.last;
        meet[1 - b.along] = b.first;
        // (Of these two sides only: the next lap's corner is near as well.)
        let cut = way[a.from..=b.to]
            .iter()
            .map(|p| (p[0] - meet[0]).hypot(p[1] - meet[1]))
            .fold(f64::INFINITY, f64::min);
        out.push(Corner {
            round: match (on_wall(a.along, a.last), on_wall(b.along, b.first)) {
                (true, true) => Round::Part,
                (false, false) => Round::Stock,
                _ => Round::Between,
            },
            cut,
            steps_in: steps == Some((b.along, b.up)),
        });
    }
    out
}

/// The corners cut otherwise than most of their kind: those round the stock
/// and those round the part each alike, one from the one to the other
/// between the two, and one where a lap steps in no more than any.
fn uneven_corners(corners: &[Corner], most: f64) -> Vec<String> {
    let usual = |round: Round| {
        let mut cuts: Vec<f64> = corners
            .iter()
            .filter(|c| c.round == round && !c.steps_in)
            .map(|c| c.cut)
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.get(cuts.len() / 2).copied()
    };
    let (stock, part) = (usual(Round::Stock), usual(Round::Part));
    let either = [stock, part];
    let least = either
        .iter()
        .flatten()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let greatest = either.iter().flatten().copied().fold(0.0, f64::max);
    let mut found = Vec::new();
    for c in corners {
        let (lo, hi) = match (c.round, stock, part) {
            _ if c.steps_in => (0.0, greatest),
            (Round::Stock, Some(v), _) | (Round::Part, _, Some(v)) => (v, v),
            _ => (least, greatest),
        };
        if c.cut < lo - most || c.cut > hi + most {
            found.push(format!(
                "a corner round {:?} cut by {:.2}, not {lo:.2} to {hi:.2}",
                c.round, c.cut
            ));
        }
    }
    found
}

/// What is uneven in a path: a pass that wavers beside a side, one that
/// strays from its line there but for one step in a lap, corners cut
/// otherwise than the others of their kind. And how many stretches and
/// corners were looked at.
fn uneven(job: &Job, path: &Toolpath) -> (Vec<String>, usize, usize) {
    let (d, most) = (job.d, EVEN * job.d);
    let mut found = Vec::new();
    let (mut sides, mut turns) = (0, 0);
    for (z, _) in job.floors(path) {
        let off = d / 2.0 + job.op.stock_to_leave;
        let walls = (z <= -1.0).then(|| job.part.map(|l| [-off, l + off]));
        let mut round = Vec::new();
        for way in job.ways(path, z) {
            let all = stretches(&way, d);
            let mut stepped: Option<usize> = None;
            for (k, s) in all.iter().enumerate().filter(|(_, s)| s.told) {
                sides += 1;
                let at = format!(
                    "at {z:.2}, stretch {k} of {}, line {:.2}",
                    all.len(),
                    s.line
                );
                if s.wavers > most {
                    found.push(format!("{at}: wavers by {:.2}", s.wavers));
                }
                if s.strays > most {
                    // The step in from the lap before: once a lap.
                    if stepped.is_some_and(|b| k - b < 4) {
                        found.push(format!("{at}: strays by {:.2} again", s.strays));
                    }
                    stepped = Some(k);
                }
            }
            round.extend(corners(&way, &all, walls, d));
        }
        turns += round.len();
        let odd = uneven_corners(&round, most);
        if !odd.is_empty() {
            found.push(format!("at {z:.2}: {}\n  of {round:.2?}", odd.join("; ")));
        }
    }
    (found, sides, turns)
}

/// The floors on which a cut takes more than the load and the little the
/// walk may take over it.
fn over_the_load(job: &Job, path: &Toolpath) -> Vec<String> {
    let (d, r) = (job.d, job.d / 2.0);
    let leave = job.op.stock_to_leave;
    let [lo, hi] = job.stock;
    let mut found = Vec::new();
    for (z, first) in job.floors(path) {
        let skin = z > -1.0;
        let part = Contour::rectangle([-leave, -leave], [job.part[0] + leave, job.part[1] + leave]);
        let region = Region::new(
            Contour::rectangle(lo, hi),
            if skin { Vec::new() } else { vec![part] },
        );
        let of = |moves: &[Move]| Toolpath {
            moves: moves.to_vec(),
            ..Toolpath::default()
        };
        let (before, cut) = (of(&path.moves[..first]), of(&path.moves[first - 1..]));
        let before = [EarlierCut {
            tool: &job.tool,
            path: &before,
        }];
        let most = engagement_after(&cut, &before, &region, r, z).unwrap();
        let load = if skin { 0.5 * d } else { 0.4 * d };
        let allowed = engagement_of_depth(1.1 * load, r) + 0.5;
        if most > allowed {
            found.push(format!("at {z:.2}: engaged {most:.1} over {allowed:.1}"));
        }
    }
    found
}

/// The box cleared by a tool `d` wide: evenly at every level, within the
/// load, and nothing left or told of.
fn is_cleared_evenly(d: f64) {
    let job = Job::new(d);
    let (path, told) = job.planned();
    let floors = job.floors(&path);
    // (Two deep levels round the part and the skin on top of it.)
    assert!(floors.len() == 3, "{d} mm tool: {floors:?}");
    assert!(
        told.left.is_empty() && told.tight.is_empty() && told.over == 0.0 && told.radius.is_none(),
        "{d} mm tool: {told:?}"
    );
    let (mut found, sides, turns) = uneven(&job, &path);
    found.extend(over_the_load(&job, &path));
    // (Two laps and more round the part on each deep level, three on top.)
    if sides < 20 || turns < 12 {
        found.push(format!("only {sides} stretches, {turns} corners"));
    }
    assert!(found.is_empty(), "{d} mm tool:\n{}", found.join("\n"));
}

/// The corner measure itself: a lap's corner is measured by its own two
/// sides, whatever lap runs beside it, and one corner cut otherwise is found.
#[test]
fn a_corner_cut_otherwise_is_found() {
    let d = 10.0;
    // Two laps of a box, the second 3 further in: each corner cut straight
    // across, from `c` before where its sides meet to half as far after it.
    let spiral = |cuts: [f64; 8]| {
        let mut way: Vec<[f64; 2]> = vec![[0.0, 30.0]];
        for (k, c) in cuts.into_iter().enumerate() {
            let i = if k < 4 { 0.0 } else { 3.0 };
            let (far, near) = (60.0 - i, i);
            let (p, q) = match k % 4 {
                0 => ([near, near + c], [near + c / 2.0, near]),
                1 => ([far - c, near], [far, near + c / 2.0]),
                2 => ([far, far - c], [far - c / 2.0, far]),
                _ => ([near + c, far], [near, far - c / 2.0]),
            };
            for to in [p, q] {
                let from = *way.last().unwrap();
                way.extend((1..=100).map(|k| {
                    let t = k as f64 / 100.0;
                    [
                        from[0] + (to[0] - from[0]) * t,
                        from[1] + (to[1] - from[1]) * t,
                    ]
                }));
            }
        }
        way
    };
    let odd = |cuts| {
        let way = spiral(cuts);
        let all = corners(&way, &stretches(&way, d), None, d);
        (all.len(), uneven_corners(&all, EVEN * d).len())
    };
    assert_eq!(odd([2.0; 8]), (7, 0));
    let mut cuts = [2.0; 8];
    cuts[5] = 4.0;
    assert_eq!(odd(cuts), (7, 1));
}

#[test]
fn a_box_is_cleared_evenly_by_a_6_mm_tool() {
    is_cleared_evenly(6.0);
}

#[test]
fn a_box_is_cleared_evenly_by_a_10_mm_tool() {
    is_cleared_evenly(10.0);
}

#[test]
fn a_box_is_cleared_evenly_by_a_12_mm_tool() {
    is_cleared_evenly(12.0);
}

/// What the even line is worth: the passes before it waver on the same box
/// (what GitHub #2023 shows), and take the machine as long; the walk by the
/// load alone, without the live line, takes longer.
#[test]
fn the_even_line_costs_no_time() {
    let job = Job::new(10.0);
    let time = |path: &Toolpath| 60.0 * path.machine_duration(Motion::at_rapid(5000.0));
    let [is, was, by_load] = std::thread::scope(|scope| {
        [By::Settled, By::NoEvenLine, By::NoLiveWalk]
            .map(|by| {
                let job = &job;
                scope.spawn(move || tried(by, || job.planned().0))
            })
            .map(|planned| planned.join().unwrap())
    });
    assert!(!uneven(&job, &was).0.is_empty(), "even without the line");
    let (is, was, by_load) = (time(&is), time(&was), time(&by_load));
    let all = format!("{is:.1} s, before {was:.1} s, by the load alone {by_load:.1} s");
    assert!(is <= 1.01 * was, "{all}");
    assert!(is <= 1.01 * by_load, "{all}");
}
