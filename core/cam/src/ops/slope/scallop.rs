// SPDX-License-Identifier: MIT
//! The shallow ground's passes in loops: every loop follows the ground's
//! outline one stepover farther in along the surface than the one before,
//! round islands one farther out, until they meet.
//!
//! - **The loops** are the lines of one distance from the outline of the
//!   ground the passes cut, the overlap over the border included
//!   ([`super::field`]). The first runs on the outline itself.
//! - **Where they meet** two loops may be up to two stepovers apart: the
//!   ground left between them gets a loop of its own.
//! - **Corners** of the inner loops are rounded by up to a stepover.
//! - **From loop to loop** the tool stays down: it leaves a loop a little
//!   before it is closed and swings over onto the next, landing as much
//!   farther on, so that the steps lie one beside the other and what one
//!   leaves the next one cuts. Where a loop parts into two, one side is
//!   finished first.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::field::{Field, loops};
use super::{Ground, P2, Side, TOO_FINE, dist2, spread};
use crate::CamError;
use crate::ops::Direction;
use crate::ops::path::Area;
use crate::ops::zlevel::Grid;
use crate::stop;

/// The most cells of the grid all the loops run through, one by one: what
/// they take in memory, some 50 bytes for each.
const MOST_CROSSED: usize = 40_000_000;

/// How far a way from loop to loop may be outside the boundary (mm).
pub(super) const OUTSIDE: f64 = 0.01;

/// The most of a stepover the middle between loops that meet may be from
/// them before it gets a loop of its own, and how much less it may be
/// farther along the same middle.
const LEFT: f64 = 0.54;
const LEFT_ON: f64 = 0.47;

/// How far that loop runs from a middle that is `middle` from the others,
/// all of a stepover: near enough to both, and in one piece.
fn left_loop(middle: f64) -> f64 {
    (middle - 0.45).clamp(0.25, 0.5)
}

/// Ground no more than this much of a stepover inside a loop gets no loop
/// of its own but belongs to the ground round it.
const SPOT: f64 = 0.25;

/// A loop round a part of a middle shorter than this many stepovers goes
/// where a longer one runs round the rest.
const CRUMB: f64 = 3.0;

/// How steeply the distance from the outline falls to both sides of a
/// middle, for each mm: less in a wide corner, where the loops only turn.
const STEEP_SIDES: f64 = 0.8;

/// How far a step over from loop to loop runs along them for each of its
/// width.
pub(super) const SWING: f64 = 4.0;

/// The most a loop turns where the tool steps over from it or on to it, when
/// there is such a place (degrees): the way over cuts a corner off.
const CALM: f64 = 35.0;

/// The closed passes and the ground they are on.
pub(super) struct Rings<'a> {
    ground: &'a Ground<'a>,
    /// How far along the surface each node is from the outline (below 0:
    /// outside it).
    far: Vec<f64>,
    rings: Vec<Ring>,
    /// How far apart the loops are along the surface.
    step: f64,
    /// The boundary the tool's center stays in.
    area: Option<&'a Area>,
}

/// Loops cut without lifting: the way in along the first of them, the
/// points to follow over the surface, and the way out along the last.
pub(super) struct Run {
    pub(super) into: Vec<P2>,
    pub(super) points: Vec<P2>,
    pub(super) off: Vec<P2>,
    /// The piece of ground it is on: loops beside each other share one.
    pub(super) patch: usize,
}

/// How the loops are joined to runs.
#[derive(Clone, Copy)]
pub(super) struct Joining {
    pub(super) direction: Direction,
    /// How far the tool goes on round a loop it has cut to reach the next.
    pub(super) walk: f64,
    /// How long the ways in and out are.
    pub(super) round: f64,
    /// From loop to loop all the way round instead of by a step.
    pub(super) spiral: bool,
}

/// One loop: farther ground on its left.
struct Ring {
    points: Vec<P2>,
    /// How many stepovers from the outline; a half more for one where
    /// loops meet.
    level: f64,
}

/// A loop the way it is cut, with how far along it each point is.
pub(super) struct Way {
    points: Vec<P2>,
    along: Vec<f64>,
}

impl Way {
    pub(super) fn new(mut points: Vec<P2>, reversed: bool) -> Way {
        if reversed {
            points.reverse();
        }
        let mut along = Vec::with_capacity(points.len() + 1);
        let mut sum = 0.0;
        along.push(0.0);
        for k in 0..points.len() {
            sum += dist2(points[k], points[(k + 1) % points.len()]);
            along.push(sum);
        }
        Way { points, along }
    }

    pub(super) fn long(&self) -> f64 {
        self.along[self.points.len()]
    }

    /// How far along it its point `k` is.
    pub(super) fn along_to(&self, k: usize) -> f64 {
        self.along[k]
    }

    /// The point `u` along the loop, round and round.
    pub(super) fn at(&self, u: f64) -> P2 {
        let u = u.rem_euclid(self.long());
        let k = self
            .along
            .partition_point(|&a| a <= u)
            .clamp(1, self.points.len())
            - 1;
        let (a, b) = (self.points[k], self.points[(k + 1) % self.points.len()]);
        let long = self.along[k + 1] - self.along[k];
        let t = if long > 0.0 {
            (u - self.along[k]) / long
        } else {
            0.0
        };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// The way it goes at `u`, over `about` on both sides of it.
    pub(super) fn heading(&self, u: f64, about: f64) -> P2 {
        let (a, b) = (self.at(u - about), self.at(u + about));
        let d = dist2(a, b);
        if d > 1e-12 {
            [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
        } else {
            [1.0, 0.0]
        }
    }

    /// Whether it goes nearly straight on from `from` to `to`, its corners
    /// drawn over `about`.
    fn calm(&self, from: f64, to: f64, about: f64) -> bool {
        let (a, b) = (self.heading(from, about), self.heading(to, about));
        a[0] * b[0] + a[1] * b[1] > CALM.to_radians().cos()
    }

    /// The middle of its longest way without a corner, drawn over `about`;
    /// none on a loop that has none, or turns all along.
    fn calmest(&self, about: f64) -> Option<f64> {
        let long = self.long();
        let n = (long / about).ceil().clamp(8.0, 5000.0) as usize;
        let at = |k: usize| long * k as f64 / n as f64;
        let corners: Vec<f64> = (0..n)
            .map(at)
            .filter(|&u| !self.calm(u - about, u + about, about))
            .collect();
        let (&first, &last) = (corners.first()?, corners.last()?);
        corners
            .windows(2)
            .map(|w| (w[0], w[1]))
            .chain([(last, first + long)])
            .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
            .filter(|(a, b)| b - a > 4.0 * about)
            .map(|(a, b)| (a + b) / 2.0)
    }

    /// How far along it the point nearest to `p` is.
    pub(super) fn nearest(&self, p: P2) -> f64 {
        let n = self.points.len();
        let mut best = (f64::INFINITY, 0.0);
        for k in 0..n {
            let (a, b) = (self.points[k], self.points[(k + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = dist2(p, [a[0] + d[0] * t, a[1] + d[1] * t]);
            if off < best.0 {
                best = (off, self.along[k] + t * (self.along[k + 1] - self.along[k]));
            }
        }
        best.1
    }

    /// The points from `from` on to `to` (not less than it) along it, both
    /// included.
    pub(super) fn stretch(&self, from: f64, to: f64) -> Vec<P2> {
        let long = self.long();
        if long <= 0.0 {
            // All of it one point: round and round for ever.
            return vec![self.points[0]; 2];
        }
        let turns = (from / long).floor() * long;
        let to = to.max(from + 1e-9);
        let mut out = vec![self.at(from)];
        let mut round = turns;
        'round: loop {
            for k in 0..self.points.len() {
                let u = round + self.along[k];
                if u <= from + 1e-9 {
                    continue;
                }
                if u >= to - 1e-9 {
                    break 'round;
                }
                out.push(self.points[k]);
            }
            round += long;
        }
        out.push(self.at(to));
        out
    }
}

/// A loop as points `step` apart with its corners rounded, each point the
/// middle of the loop `about` it on both sides, twice, and the small waves
/// that the grid and the mesh's triangles leave in it taken out.
fn rounded(points: Vec<P2>, about: f64, step: f64) -> Vec<P2> {
    /// Over how much of the loop the waves are looked at, for each of
    /// `about`, how high they are at the most, and from what height it is a
    /// corner (a turn of some 25 degrees).
    const LONG: f64 = 4.0;
    const HIGH: f64 = 0.15;
    const CORNER: f64 = 0.6;
    let way = Way::new(points, false);
    let long = way.long();
    // A small round one would shrink.
    let most = long / 30.0;
    if about.min(most) < step / 4.0 {
        return way.points;
    }
    let n = (long / step).ceil().max(8.0) as usize;
    let points: Vec<P2> = (0..n).map(|k| way.at(long * k as f64 / n as f64)).collect();
    let half = |about: f64| ((about.min(most) / (long / n as f64)).round() as usize).max(1);
    let points = averaged(&averaged(&points, half(about)), half(about));
    let wide = half(LONG * about);
    let even = averaged(&averaged(&points, wide), wide);
    // A corner stays, with all of the loop beside it whose middle it draws
    // to its side.
    let corner = |k: usize| dist2(points[k], even[k]) > CORNER * about;
    let mut off = vec![2 * wide; n];
    for back in [false, true] {
        let mut from = 2 * wide;
        for k in 0..2 * n {
            let k = if back { 2 * n - 1 - k } else { k } % n;
            from = if corner(k) { 0 } else { from + 1 };
            off[k] = off[k].min(from);
        }
    }
    (0..n)
        .map(|k| {
            let (p, e) = (points[k], even[k]);
            // By no more than the waves' height: the rest is the loop's own
            // shape. (Not less beside a bend than before it, which would be
            // a wave again.)
            let share = (HIGH * about / dist2(p, e)).min(1.0)
                * (off[k] as f64 / wide as f64 - 1.0).clamp(0.0, 1.0);
            [p[0] + (e[0] - p[0]) * share, p[1] + (e[1] - p[1]) * share]
        })
        .collect()
}

/// Each point of a loop the middle of the `half` ones to both sides of it.
fn averaged(points: &[P2], half: usize) -> Vec<P2> {
    let n = points.len();
    let half = half.min((n - 1) / 2);
    let mut sum = [0.0; 2];
    for k in 0..=2 * half {
        for (s, p) in sum.iter_mut().zip(points[(k + n - half) % n]) {
            *s += p;
        }
    }
    let count = (2 * half + 1) as f64;
    let mut next = Vec::with_capacity(n);
    for k in 0..n {
        next.push(sum.map(|s| s / count));
        let (out, into) = (points[(k + n - half) % n], points[(k + half + 1) % n]);
        for i in 0..2 {
            sum[i] += into[i] - out[i];
        }
    }
    next
}

/// A loop with the corners of `outlines` put back where two of its points,
/// at most `most` apart, are on both sides of them.
fn with_corners(points: Vec<P2>, outlines: &[Way], most: f64) -> Vec<P2> {
    let on = |p: P2| {
        outlines.iter().enumerate().find_map(|(i, o)| {
            let u = o.nearest(p);
            (dist2(o.at(u), p) < 1e-6).then_some((i, u))
        })
    };
    let places: Vec<Option<(usize, f64)>> = points.iter().map(|&p| on(p)).collect();
    let mut out = Vec::with_capacity(points.len());
    for (k, &p) in points.iter().enumerate() {
        out.push(p);
        let (Some((i, a)), Some((j, b))) = (places[k], places[(k + 1) % points.len()]) else {
            continue;
        };
        if i != j {
            continue;
        }
        let o = &outlines[i];
        let on = (b - a).rem_euclid(o.long());
        let between = if on <= 2.0 * most {
            o.stretch(a, a + on)
        } else if o.long() - on <= 2.0 * most {
            let mut back = o.stretch(b, b + o.long() - on);
            back.reverse();
            back
        } else {
            continue;
        };
        let n = between.len();
        if n > 2 {
            out.extend(&between[1..n - 1]);
        }
    }
    out
}

/// Takes the sharp corners of `ring` farther out, towards the loop round it,
/// `far` the distance from the outline: two loops `step` apart are farther
/// from each other from corner to corner, the more the sharper it is. Not
/// where one of the loops `between` runs.
fn into_corners(ring: &mut Ring, step: f64, between: &[Ring], far: impl Fn(P2) -> f64) {
    /// The least turn of such a corner (degrees).
    const TURN: f64 = 40.0;
    /// How near to the loop round it the ground is that the corner has to
    /// cut, and how near to that ground it goes, of a stepover.
    const OUT: f64 = 0.55;
    const NEAR: f64 = 0.55;
    /// The farthest such ground is from the corner.
    const MOST: f64 = 2.5;
    let way = Way::new(ring.points.clone(), false);
    let long = way.long();
    let wide = (1.2 * step).min(long / 8.0);
    let n = (4.0 * long / step).ceil().clamp(16.0, 100_000.0) as usize;
    let headings = |u: f64| {
        (
            way.heading(u - wide / 2.0, wide / 2.0),
            way.heading(u + wide / 2.0, wide / 2.0),
        )
    };
    // To the left at a corner towards the outline: the farther ground is on
    // the left.
    let turns: Vec<f64> = (0..n)
        .map(|k| {
            let (a, b) = headings(long * k as f64 / n as f64);
            (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
        })
        .collect();
    let round = ((wide / long * n as f64).ceil() as usize).max(1);
    let mut corners: Vec<(f64, P2)> = Vec::new();
    for k in 0..n {
        let sharpest = (1..=round)
            .all(|d| turns[k] >= turns[(k + d) % n] && turns[k] > turns[(k + n - d) % n]);
        if turns[k] < TURN.to_radians() || !sharpest {
            continue;
        }
        let u = long * k as f64 / n as f64;
        let (a, b) = headings(u);
        let out = [a[0] - b[0], a[1] - b[1]];
        let size = out[0].hypot(out[1]).max(1e-9);
        let tip = way.at(u);
        let along = |d: f64| [tip[0] + out[0] / size * d, tip[1] + out[1] / size * d];
        let least = (ring.level - 1.0 + OUT) * step;
        let mut gone = 0.0;
        while gone <= MOST * step && far(along(gone)) > least {
            gone += 0.05 * step;
        }
        let more = gone - NEAR * step;
        let spot = along(gone);
        let cut = between
            .iter()
            .flat_map(|r| &r.points)
            .any(|&p| dist2(p, spot) < 0.7 * step);
        if gone <= MOST * step && more >= 0.1 * step && !cut {
            corners.push((u, along(more)));
        }
    }
    if corners.is_empty() {
        return;
    }
    let mut points = Vec::with_capacity(ring.points.len() + corners.len());
    for (i, &(u, tip)) in corners.iter().enumerate() {
        points.push(tip);
        let next = corners.get(i + 1).map_or(corners[0].0 + long, |c| c.0);
        if next - wide > u + wide {
            points.extend(way.stretch(u + wide, next - wide));
        }
    }
    ring.points = points;
}

/// The points of loops by coarse cells.
struct Near {
    cell: f64,
    cells: HashMap<(i64, i64), Vec<(u32, P2)>>,
}

impl Near {
    fn new(rings: &[Ring], cell: f64) -> Near {
        let mut cells: HashMap<(i64, i64), Vec<(u32, P2)>> = HashMap::new();
        for (i, ring) in rings.iter().enumerate() {
            for &p in &ring.points {
                cells
                    .entry(Self::key(cell, p))
                    .or_default()
                    .push((i as u32, p));
            }
        }
        Near { cell, cells }
    }

    fn key(cell: f64, p: P2) -> (i64, i64) {
        ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64)
    }

    /// The loops within `reach` (at most the cells' size) of `p`, each with
    /// how far its nearest point is, in the loops' order.
    fn loops(&self, p: P2, reach: f64, wanted: impl Fn(usize) -> bool) -> Vec<(usize, f64)> {
        let (i, j) = Self::key(self.cell, p);
        let mut out: Vec<(usize, f64)> = Vec::new();
        for a in -1..=1 {
            for b in -1..=1 {
                for &(ring, q) in self.cells.get(&(i + a, j + b)).into_iter().flatten() {
                    let d = dist2(p, q);
                    let ring = ring as usize;
                    if d > reach || !wanted(ring) {
                        continue;
                    }
                    match out.iter_mut().find(|o| o.0 == ring) {
                        Some(o) => o.1 = o.1.min(d),
                        None => out.push((ring, d)),
                    }
                }
            }
        }
        out.sort_by_key(|o| o.0);
        out
    }
}

/// Takes the spots off the top of the distances `far` that hardly reach over
/// a loop's own: where two sides meet nearly evenly the loop would come
/// apart into drops.
fn drop_spots(grid: &Grid, far: &mut [f64], step: f64) {
    let band = |v: f64| {
        if v.is_finite() && v > 0.0 {
            (v / step).floor()
        } else {
            0.0
        }
    };
    let bands: Vec<f64> = far.iter().map(|&v| band(v)).collect();
    let mut seen: Vec<bool> = bands.iter().map(|&b| b < 1.0).collect();
    for start in 0..far.len() {
        if seen[start] {
            continue;
        }
        let own = bands[start];
        let nodes = super::patch(grid, start, &mut seen, |k| bands[k] == own);
        let most = nodes.iter().map(|&k| far[k]).fold(0.0, f64::max);
        let higher = |&k: &usize| super::beside(grid, k, false).any(|n| bands[n] > own);
        if most - own * step <= SPOT * step && !nodes.iter().any(higher) {
            for k in nodes {
                far[k] = own * step * (1.0 - 1e-9);
            }
        }
    }
}

impl<'a> Rings<'a> {
    /// The loops `step` apart along the surface on the ground the passes of
    /// the shallow side cut, inside `area`.
    pub(super) fn new(
        ground: &'a Ground<'a>,
        area: Option<&'a Area>,
        step: f64,
    ) -> Result<Rings<'a>, CamError> {
        let grid = &ground.grid;
        let n = ground.rests.len();
        let z: Vec<f64> = (0..n).map(|k| ground.height(k)).collect();
        let field = Field { grid, z: &z };
        let on_edge = |k: usize| {
            let (i, j) = (k % grid.nx, k / grid.nx);
            i == 0 || j == 0 || i + 1 == grid.nx || j + 1 == grid.ny
        };
        // How far over the border the loops run: on a level floor that is
        // left out only the one pass beside it.
        let over = |k: usize| {
            if ground.sides[k] == Side::Floor {
                ground.overlap.min(step)
            } else {
                ground.overlap
            }
        };
        // Whether they run there, and whether they would with a stepover more
        // of overlap.
        let reached: Vec<[bool; 2]> = {
            let rows = spread(grid.ny, |j| {
                (j * grid.nx..(j + 1) * grid.nx)
                    .map(|k| {
                        let soon = !on_edge(k)
                            && ground.joins().to_loops[k] - over(k) <= step
                            && ground.sides[k] != Side::Kept
                            && area.is_none_or(|a| a.contains(field.at(k)));
                        [soon && ground.cuts.to_loops[k] <= over(k), soon]
                    })
                    .collect::<Vec<[bool; 2]>>()
            })?;
            rows.into_iter().flatten().collect()
        };
        let mut own: Vec<bool> = reached.iter().map(|r| r[0]).collect();
        // Where the loops from two sides nearly meet they run on through the
        // strip between: ground just past the overlap, or an edge just too
        // steep for them, that a step across it climbs like the ground they
        // run on. It came apart into specks, each with a loop of its own.
        let bridged = |k: usize| {
            let usable = !on_edge(k)
                && !matches!(ground.sides[k], Side::Kept | Side::Void)
                && area.is_none_or(|a| a.contains(field.at(k)));
            usable
                && [1, grid.nx, grid.nx + 1, grid.nx - 1].iter().any(|d| {
                    let (a, b) = (k - d, k + d);
                    reached[a][0]
                        && reached[b][0]
                        && ground.climbs(z[b] - z[a], dist2(field.at(a), field.at(b)))
                })
        };
        let mut seen = own.clone();
        for start in 0..n {
            if !seen[start] {
                let strip = super::patch(grid, start, &mut seen, |k| !reached[k][0]);
                if strip.iter().all(|&k| reached[k][1] || bridged(k)) {
                    strip.into_iter().for_each(|k| own[k] = true);
                }
            }
        }
        let own = own;
        // Where the outline crosses from a node of it to one outside: at
        // the boundary, or the overlap over the border.
        let crosses = |k: usize, n: usize| {
            let (p, q) = (field.at(k), field.at(n));
            let mut t: f64 = 1.0;
            if let Some(area) = area
                && !area.contains(q)
            {
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..30 {
                    let mid = (lo + hi) / 2.0;
                    if area.contains([p[0] + (q[0] - p[0]) * mid, p[1] + (q[1] - p[1]) * mid]) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                t = lo;
            }
            if !ground.gentle(k, n) {
                let (mut lo, mut hi) = (0.0, t);
                for _ in 0..12 {
                    let mid = (lo + hi) / 2.0;
                    let at = [p[0] + (q[0] - p[0]) * mid, p[1] + (q[1] - p[1]) * mid];
                    if ground.gentle_at(k, at, mid * grid.h) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                t = lo;
            }
            if ground.sides[n] == Side::Kept {
                let (mut lo, mut hi) = (0.0, t);
                for _ in 0..12 {
                    let mid = (lo + hi) / 2.0;
                    let at = [p[0] + (q[0] - p[0]) * mid, p[1] + (q[1] - p[1]) * mid];
                    if ground.keeps_off_at(at) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                t = lo;
            }
            let (a, b) = (ground.cuts.to_loops[k], ground.cuts.to_loops[n]);
            if b.is_finite() && b > over(n) {
                t = t.min(((over(n) - a) / (b - a)).max(0.0));
            } else if !b.is_finite() && t > 0.0 {
                // (No way there: the overlap may still end before.)
                let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                let way = super::dist3(
                    [p[0], p[1], ground.height(k)],
                    [at[0], at[1], ground.rest_at(at)],
                );
                let most = if ground.sides[n] == Side::Rim {
                    ground.on_rim()
                } else {
                    over(k)
                };
                if a + way > most {
                    t *= ((most - a) / way).clamp(0.0, 1.0);
                }
            }
            t
        };
        // Where the outline crosses, worked out side by side.
        let pairs: Vec<(usize, usize)> = (0..n)
            .filter(|&k| own[k])
            .flat_map(|k| {
                super::beside(grid, k, false)
                    .filter(|&n| !own[n])
                    .map(move |n| (k, n))
            })
            .collect();
        let found = spread(pairs.len(), |i| {
            let (k, n) = pairs[i];
            let (p, q) = (field.at(k), field.at(n));
            let t = crosses(k, n);
            let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
            (t, ground.rest_at(at))
        })?;
        let found: HashMap<(usize, usize), (f64, f64)> = pairs.into_iter().zip(found).collect();
        let border = field.border(|k| own[k], |k, n| found[&(k, n)]);
        let mut far = field.march(&border.inner, f64::INFINITY, |_, n| own[n]);
        stop::check()?;
        for (k, own) in own.iter().enumerate() {
            if !own {
                far[k] = -grid.h;
            }
        }
        for &(k, d) in &border.outer {
            far[k] = -d;
        }
        let whole = far.clone();
        drop_spots(grid, &mut far, step);
        let mut out = Rings {
            ground,
            far,
            rings: Vec::new(),
            step,
            area,
        };
        // Each cell with the loops that run through it.
        let mut through: Vec<Vec<usize>> = Vec::new();
        let mut crossed: usize = 0;
        for k in (0..n).filter(|k| k % grid.nx + 1 < grid.nx && k / grid.nx + 1 < grid.ny) {
            let c = [k, k + 1, k + grid.nx, k + grid.nx + 1].map(|c| out.far[c]);
            let (lo, hi) = c
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                    (lo.min(v), hi.max(v))
                });
            if hi < 0.0 || !hi.is_finite() {
                continue;
            }
            let first = (lo / step).floor().max(0.0) as usize;
            let last = (hi / step).floor() as usize;
            crossed = crossed.saturating_add((last - first).saturating_add(1));
            if crossed > MOST_CROSSED {
                return Err(CamError::new(TOO_FINE));
            }
            for level in first..=last {
                if through.len() <= level {
                    through.resize_with(level + 1, Vec::new);
                }
                through[level].push(k);
            }
        }
        let far = &out.far;
        let about = 0.7 * step;
        let outlines: Vec<Way> = area
            .map(Area::polygons)
            .unwrap_or_default()
            .into_iter()
            .map(|points| Way::new(points, false))
            .collect();
        let rings = spread(through.len(), |level| {
            let v = level as f64 * step;
            let above = |k: usize| if level == 0 { own[k] } else { far[k] > v };
            let lines = loops(
                grid,
                through[level].iter().copied(),
                above,
                |a, b| match border.at.get(&(a, b)) {
                    Some(&t) if level == 0 => t,
                    _ => (far[a] - v) / (far[a] - far[b]),
                },
                |c| c.iter().map(|&k| far[k]).sum::<f64>() / 4.0 > v,
            );
            lines
                .into_iter()
                .filter(|l| Way::new(l.clone(), false).long() > 1e-3 * step)
                .map(|points| Ring {
                    points: if level == 0 {
                        with_corners(points, &outlines, 1.5 * grid.h)
                    } else {
                        rounded(points, about, step / 3.0)
                    },
                    level: level as f64,
                })
                .collect::<Vec<Ring>>()
        })?;
        let mut rings: Vec<Ring> = rings.into_iter().flatten().collect();
        let between = out.between(&field, &own, &whole);
        for ring in rings.iter_mut().filter(|r| r.level > 0.0) {
            stop::check()?;
            into_corners(ring, step, &between, |p| ground.between(&whole, p));
        }
        rings.extend(between);
        out.rings = rings;
        Ok(out)
    }

    /// The loops round the middles of the ground left where loops meet;
    /// `whole` has the distances from the outline before spots were dropped.
    fn between(&self, field: &Field, own: &[bool], whole: &[f64]) -> Vec<Ring> {
        let (far, step) = (&self.far, self.step);
        let grid = field.grid;
        let band = |k: usize| (far[k] / step).floor();
        // How far each node is from the loop farther in.
        let mut seeds = Vec::new();
        for k in (0..far.len()).filter(|&k| own[k]) {
            let up = (band(k) + 1.0) * step;
            let over = |n: usize| far[n] >= up && far[n].is_finite();
            if [k + 1, k - 1, k + grid.nx, k - grid.nx]
                .into_iter()
                .any(over)
            {
                seeds.push((k, up - far[k]));
            }
        }
        let to_inner = field.march(&seeds, step, |k, n| own[n] && band(n) == band(k));
        // The middle runs past a node where the distance from the outline
        // falls away on both its sides: how far each of the three is from
        // it, and how far it is from the loops.
        let mut from_middle: Vec<(usize, f64)> = Vec::new();
        let mut middle: BTreeMap<usize, f64> = BTreeMap::new();
        for k in (0..far.len()).filter(|&k| own[k] && to_inner[k] > step / 2.0) {
            for d in [1, grid.nx, grid.nx + 1, grid.nx - 1] {
                let (a, n) = (k - d, k + d);
                let (da, dk, dn) = (whole[a], whole[k], whole[n]);
                if !(own[a] && own[n] && dk.is_finite() && da <= dk && dn <= dk) {
                    continue;
                }
                let apart = dist2(field.at(a), field.at(k));
                let fall = dk - da.min(dn);
                if fall < STEEP_SIDES * apart {
                    continue;
                }
                let peak = (da + dn) / 2.0 + fall;
                let wide = peak / step - band(k);
                let most = middle.entry(k).or_insert(wide);
                *most = most.max(wide);
                from_middle.extend([(a, peak - da), (k, peak - dk), (n, peak - dn)]);
            }
        }
        // The mean along the middle, a stepover each way.
        let near = (step / grid.h).ceil() as usize;
        let around = |k: usize| {
            let (i, j) = (k % grid.nx, k / grid.nx);
            let columns = i.saturating_sub(near)..=(i + near).min(grid.nx - 1);
            (j.saturating_sub(near)..=(j + near).min(grid.ny - 1))
                .flat_map(move |y| columns.clone().map(move |x| y * grid.nx + x))
        };
        let mean = |of: &BTreeMap<usize, f64>, k: usize| {
            let (sum, count) = around(k)
                .filter(|&n| band(n) == band(k))
                .filter_map(|n| of.get(&n))
                .fold((0.0, 0.0), |(sum, count), v| (sum + v, count + 1.0));
            (count > 0.0).then(|| sum / count)
        };
        let even: BTreeMap<usize, f64> = middle
            .iter()
            .filter(|&(_, &wide)| wide > LEFT_ON - 0.1)
            .filter_map(|(&k, _)| Some((k, mean(&middle, k)?)))
            .filter(|&(_, wide)| wide > LEFT_ON)
            .collect();
        // Whole middles, wide enough somewhere along them.
        let mut kept: BTreeMap<usize, f64> = BTreeMap::new();
        let mut parts: BTreeMap<usize, usize> = BTreeMap::new();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        for &start in even.keys() {
            if !seen.insert(start) {
                continue;
            }
            let mut nodes = vec![start];
            let mut next = 0;
            while let Some(&k) = nodes.get(next) {
                next += 1;
                for n in super::beside(grid, k, true) {
                    if even.contains_key(&n) && band(n) == band(start) && seen.insert(n) {
                        nodes.push(n);
                    }
                }
            }
            // In a corner of the loops the next one is close by.
            let alone = nodes.iter().all(|&k| !to_inner[k].is_finite());
            let (lo, hi) = nodes.iter().map(|&k| field.at(k)).fold(
                ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
                |(lo, hi), p| {
                    (
                        [lo[0].min(p[0]), lo[1].min(p[1])],
                        [hi[0].max(p[0]), hi[1].max(p[1])],
                    )
                },
            );
            let long = dist2(lo, hi) > 3.0 * step;
            if (alone || long) && nodes.iter().any(|k| even[k] > LEFT) {
                parts.extend(nodes.iter().map(|&k| (k, start)));
                kept.extend(nodes.into_iter().map(|k| (k, left_loop(even[&k]) * step)));
            }
        }
        if kept.is_empty() {
            return Vec::new();
        }
        let seeds: Vec<(usize, f64)> = from_middle
            .into_iter()
            .filter(|&(k, _)| {
                kept.contains_key(&k) || super::beside(grid, k, true).any(|n| kept.contains_key(&n))
            })
            .collect();
        let to_middle = field.march(&seeds, 1.5 * step, |k, n| own[n] && band(n) == band(k));
        // How far inside the loop round the middle each node is.
        let inside: Vec<f64> = (0..far.len())
            .map(|k| {
                if !to_middle[k].is_finite() {
                    return f64::NEG_INFINITY;
                }
                // Clear of the loop farther in, where that one ends.
                let clear = to_inner[k] - 0.25 * step;
                mean(&kept, k).map_or(f64::NEG_INFINITY, |wide| (wide - to_middle[k]).min(clear))
            })
            .collect();
        let cells =
            (0..far.len()).filter(|k| k % grid.nx + 1 < grid.nx && k / grid.nx + 1 < grid.ny);
        let found = loops(
            grid,
            cells,
            |k| inside[k] > 0.0,
            |a, b| {
                if inside[b].is_finite() {
                    inside[a] / (inside[a] - inside[b])
                } else {
                    0.5
                }
            },
            |_| false,
        );
        // Of the loops round one middle the crumbs beside the longest go.
        let long: Vec<f64> = found
            .iter()
            .map(|l| Way::new(l.clone(), false).long())
            .collect();
        let part: Vec<Option<usize>> = found
            .iter()
            .map(|l| {
                let p = l[0];
                let i = ((p[0] - grid.x0) / grid.h).round() as usize;
                let j = ((p[1] - grid.y0) / grid.h).round() as usize;
                around(j * grid.nx + i)
                    .filter(|n| parts.contains_key(n))
                    .min_by(|&a, &b| dist2(field.at(a), p).total_cmp(&dist2(field.at(b), p)))
                    .map(|n| parts[&n])
            })
            .collect();
        let crumb = |i: usize| {
            long[i] < CRUMB * step
                && (0..found.len()).any(|o| part[o] == part[i] && (long[o], o) > (long[i], i))
        };
        let whole: Vec<bool> = (0..found.len()).map(|i| !crumb(i)).collect();
        found
            .into_iter()
            .zip(whole)
            .filter(|&(_, whole)| whole)
            .map(|(points, _)| {
                let level = self.far_at(points[0]).max(0.0) / step;
                Ring {
                    points: rounded(points, 0.35 * step, step / 3.0),
                    level: level.floor() + 0.5,
                }
            })
            .collect()
    }

    /// How far in from the outline a place is.
    fn far_at(&self, p: P2) -> f64 {
        self.ground.between(&self.far, p)
    }

    /// The way of the loop `ring` at its uncut side: `inward` when that is
    /// the farther ground.
    fn way(&self, ring: usize, inward: bool, direction: Direction) -> Way {
        // The uncut side on the tool's right cuts climb: the farther ground
        // is on the left of a loop as it is.
        let reversed = inward == (direction == Direction::Climb);
        Way::new(self.rings[ring].points.clone(), reversed)
    }

    /// The loops one after another, each joined to the next where the tool
    /// can stay down; one piece of ground after the other.
    pub(super) fn passes(&self, joining: Joining) -> Result<Vec<Run>, CamError> {
        let Joining {
            direction,
            walk,
            round,
            spiral,
        } = joining;
        let step = self.step;
        let reach = 2.2 * step;
        let near = Near::new(&self.rings, reach);
        let beside: Vec<Vec<usize>> = spread(self.rings.len(), |i| {
            let mut out = BTreeSet::new();
            for &p in &self.rings[i].points {
                out.extend(near.loops(p, 1.4 * step, |r| r != i).iter().map(|l| l.0));
            }
            out.into_iter().collect()
        })?;
        let patches = patches(&beside);
        let mut left: BTreeSet<usize> = (0..self.rings.len()).collect();
        let mut out: Vec<Run> = Vec::new();
        while !left.is_empty() {
            stop::check()?;
            let here = out.last().and_then(|r| r.points.last()).copied();
            let same: BTreeSet<usize> = out
                .last()
                .map(|r| {
                    let here = |&k: &usize| patches[k] == r.patch;
                    left.iter().copied().filter(here).collect()
                })
                .unwrap_or_default();
            let from = if same.is_empty() { &left } else { &same };
            let Some((first, start)) = self.first_of(from, &beside, here) else {
                break;
            };
            let level = |r: usize| self.rings[r].level;
            let mut ring = first;
            left.remove(&ring);
            let deeper = beside[ring]
                .iter()
                .any(|r| left.contains(r) && level(*r) > level(ring));
            let shallower = beside[ring]
                .iter()
                .any(|r| left.contains(r) && level(*r) < level(ring));
            let mut way = self.way(ring, deeper || !shallower, direction);
            let mut from = way.nearest(start);
            // A loop swung onto may be left before it is closed.
            let mut swung = false;
            // Come to in a spiral: none of the loop itself is cut yet.
            let mut spun = false;
            let mut points: Vec<P2> = Vec::new();
            let mut into = way.stretch(from - round.min(way.long()), from);
            into.pop();
            let off = loop {
                if spiral && let Some(inner) = self.only_inner(ring, &left, &beside) {
                    let on = self.way(inner, true, direction);
                    if let Some((over, land)) = round_and_over(&way, from, &on, 6.0 * step)
                        .filter(|(over, _)| self.stays_on(over))
                    {
                        if !spun {
                            points.extend(way.stretch(from, from + way.long()));
                        }
                        points.extend(over);
                        left.remove(&inner);
                        (ring, way, from) = (inner, on, land);
                        (swung, spun) = (false, true);
                        continue;
                    }
                }
                let next = self.next_of(
                    &way,
                    from,
                    swung,
                    level(ring),
                    &left,
                    &near,
                    walk,
                    direction,
                );
                let Some(next) = next else {
                    let end = from + way.long();
                    points.extend(way.stretch(from, end));
                    break way.stretch(end, end + round.min(way.long())).split_off(1);
                };
                points.extend(way.stretch(from, next.leave));
                points.extend(next.swing);
                left.remove(&next.ring);
                ring = next.ring;
                way = next.way;
                from = next.land;
                (swung, spun) = (true, false);
            };
            out.push(Run {
                into,
                points,
                off,
                patch: patches[first],
            });
        }
        Ok(out)
    }

    /// The one loop beside `ring` a stepover farther in, when it is the
    /// only one and `ring` the only one round it.
    fn only_inner(
        &self,
        ring: usize,
        left: &BTreeSet<usize>,
        beside: &[Vec<usize>],
    ) -> Option<usize> {
        let level = |r: usize| self.rings[r].level;
        let only = |of: usize, apart: f64| {
            let mut found = beside[of]
                .iter()
                .filter(|&&r| level(r) - level(of) == apart);
            let one = *found.next()?;
            found.next().is_none().then_some(one)
        };
        let inner = only(ring, 1.0)?;
        (left.contains(&inner) && only(inner, -1.0) == Some(ring)).then_some(inner)
    }

    /// The loop to begin with and where: an outer one of those left, the
    /// nearest; begun beside a calm place of the deepest of the ground
    /// inside it, so that the steps from loop to loop run straight in, clear
    /// of the loops' corners.
    fn first_of(
        &self,
        left: &BTreeSet<usize>,
        beside: &[Vec<usize>],
        here: Option<P2>,
    ) -> Option<(usize, P2)> {
        let level = |r: usize| self.rings[r].level;
        let nearest = |r: usize, p: P2| {
            self.rings[r]
                .points
                .iter()
                .map(|&q| (dist2(p, q), q))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let (_, _, ring) = left
            .iter()
            .map(|&r| {
                let inner = beside[r]
                    .iter()
                    .any(|b| left.contains(b) && level(*b) < level(r));
                let away = here
                    .and_then(|h| nearest(r, h))
                    .map_or(-(self.rings[r].points.len() as f64), |n| n.0);
                (inner, away, r)
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
        // From loop to loop inwards, as long as there is one farther in.
        let mut chain = vec![ring];
        while let Some(&inner) = beside[*chain.last()?]
            .iter()
            .filter(|r| left.contains(r) && level(**r) > level(*chain.last().unwrap_or(&ring)))
            .max_by_key(|r| self.rings[**r].points.len())
        {
            chain.push(inner);
        }
        // And straight out again.
        let deepest = &self.rings[*chain.last()?].points;
        let mut at = deepest[0];
        if chain.len() == 1 {
            at = here.and_then(|h| nearest(ring, h)).map_or(at, |n| n.1);
        } else {
            let way = Way::new(deepest.clone(), false);
            at = way.calmest(self.step).map_or(at, |u| way.at(u));
        }
        for &r in chain.iter().rev().skip(1) {
            at = nearest(r, at)?.1;
        }
        Some((ring, at))
    }

    /// The loop the tool goes on to from `way`, on since `from`.
    #[allow(clippy::too_many_arguments)]
    fn next_of(
        &self,
        way: &Way,
        from: f64,
        swung: bool,
        level: f64,
        left: &BTreeSet<usize>,
        near: &Near,
        walk: f64,
        direction: Direction,
    ) -> Option<Next> {
        let step = self.step;
        let long = way.long();
        let early = if swung {
            (SWING * step).min(long / 4.0)
        } else {
            0.0
        };
        let end = from + long;
        let mut found: Vec<(f64, f64, usize, f64)> = Vec::new();
        let mut u = end - early;
        let most = end + walk.min(long);
        while u <= most {
            for (ring, d) in near.loops(way.at(u + early / 2.0), near.cell, |r| left.contains(&r)) {
                let to = self.rings[ring].level;
                // Farther in first, then over to the loops of the other
                // side, and out along them.
                let turn = if to > level {
                    0.0
                } else if to == level {
                    2.0
                } else {
                    3.0
                };
                let cost = (u - end).max(0.0) + (turn + 3.0 * (d / step - 1.0).max(0.0)) * step;
                found.push((cost, u, ring, d));
            }
            u += step / 2.0;
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        found.truncate(24);
        let mut ways = found.into_iter().map(|(_, u, ring, _)| {
            let next = self.swing(way, u, early, ring, level, direction);
            next.map(|n| (ring, n))
        });
        let (ring, first) = ways.by_ref().flatten().next()?;
        if first.calm {
            return Some(first);
        }
        // On to a calmer place of the same loops, when there is one near.
        ways.flatten()
            .find(|(r, next)| *r == ring && next.calm)
            .map(|(_, next)| next)
            .or(Some(first))
    }

    /// Whether a way over stays on the ground of the loops.
    fn stays_on(&self, way: &[P2]) -> bool {
        let slack = -0.3 * self.ground.grid.h;
        way.iter()
            .all(|&p| self.far_at(p) >= slack && self.area.is_none_or(|a| a.almost(p, OUTSIDE)))
    }

    /// The step over from `way` at `u` onto the loop `ring`; none where it
    /// would leave the ground.
    fn swing(
        &self,
        way: &Way,
        u: f64,
        early: f64,
        ring: usize,
        level: f64,
        direction: Direction,
    ) -> Option<Next> {
        let step = self.step;
        let to = self.rings[ring].level;
        let meets = to.fract() != 0.0;
        let mut on = self.way(ring, to > level, direction);
        let about = step / 2.0;
        let heading = way.heading(u + early / 2.0, about);
        let land = on.nearest(way.at(u + early / 2.0));
        let facing = |on: &Way, land: f64| {
            let h = on.heading(land, about);
            h[0] * heading[0] + h[1] * heading[1]
        };
        let mut land = land;
        // The ground left between two sides is cut either way round.
        if meets && facing(&on, land) < 0.0 {
            on = self.way(ring, to <= level, direction);
            land = on.nearest(way.at(u + early / 2.0));
        }
        let wide = dist2(way.at(u + early / 2.0), on.at(land));
        let (leave, pull) = if facing(&on, land) > 0.2 {
            let along = (SWING * wide)
                .max(early)
                .min(way.long() / 4.0)
                .min(on.long() / 4.0);
            land += along / 2.0;
            (u + (early - along).max(0.0) / 2.0, along)
        } else {
            (u, 1.5 * wide)
        };
        let calm = way.calm(leave, leave + pull, about) && on.calm(land - pull, land, about);
        let n = ((wide + pull) / (step / 3.0)).ceil().clamp(6.0, 60.0) as usize;
        let swing: Vec<P2> = if facing(&on, land) > 0.2 {
            over(way, leave, &on, land, pull, n)
        } else {
            turned(way, leave, &on, land, pull, about, n)
        };
        self.stays_on(&swing).then_some(Next {
            ring,
            leave,
            swing,
            way: on,
            land,
            calm,
        })
    }
}

/// Which piece of ground each loop is on, by the loops beside each.
fn patches(beside: &[Vec<usize>]) -> Vec<usize> {
    let mut out = vec![usize::MAX; beside.len()];
    for start in 0..beside.len() {
        let mut open = vec![start];
        while let Some(r) = open.pop() {
            if out[r] == usize::MAX {
                out[r] = start;
                open.extend(&beside[r]);
            }
        }
    }
    out
}

/// Once round the loop `a` from `from` on, going evenly over to `b` beside
/// it: the points and where on `b` it ends; none when `b` is somewhere
/// farther than `most` from `a`, or runs against it.
pub(super) fn round_and_over(a: &Way, from: f64, b: &Way, most: f64) -> Option<(Vec<P2>, f64)> {
    let long = a.long();
    let about = long.min(b.long()) / 50.0;
    let mut out = Vec::new();
    let (mut before, mut gone) = (a.at(from), 0.0);
    let mut land = 0.0;
    for p in a.stretch(from, from + long).into_iter().skip(1) {
        gone += dist2(before, p);
        before = p;
        land = b.nearest(p);
        let q = b.at(land);
        if dist2(p, q) > most {
            return None;
        }
        let t = (gone / long).min(1.0);
        out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
    }
    let (h, g) = (a.heading(from, about), b.heading(land, about));
    (h[0] * g[0] + h[1] * g[1] > 0.5).then_some((out, land))
}

/// The points of the way over from the loop `a`, left at `leave`, to the
/// loop `b`, met at `land`, `along` long: along both of them, going from
/// the one over to the other, so that it stays between them.
pub(super) fn over(a: &Way, leave: f64, b: &Way, land: f64, along: f64, n: usize) -> Vec<P2> {
    (1..n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let w = t * t * (3.0 - 2.0 * t);
            let (p, q) = (a.at(leave + along * t), b.at(land - along * (1.0 - t)));
            [p[0] + (q[0] - p[0]) * w, p[1] + (q[1] - p[1]) * w]
        })
        .collect()
}

/// The same between loops that run against each other: round from the one
/// into the other.
fn turned(a: &Way, leave: f64, b: &Way, land: f64, pull: f64, about: f64, n: usize) -> Vec<P2> {
    let (from, to) = (a.at(leave), b.at(land));
    let (p, q) = (a.heading(leave, about), b.heading(land, about));
    (1..n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            let h = [
                2.0 * t3 - 3.0 * t2 + 1.0,
                t3 - 2.0 * t2 + t,
                3.0 * t2 - 2.0 * t3,
                t3 - t2,
            ];
            [0, 1].map(|i| h[0] * from[i] + h[1] * pull * p[i] + h[2] * to[i] + h[3] * pull * q[i])
        })
        .collect()
}

/// The step to the next loop: where it is left, the way over and the loop
/// with where it is met.
struct Next {
    ring: usize,
    leave: f64,
    swing: Vec<P2>,
    way: Way,
    land: f64,
    /// Whether both loops go nearly straight on there.
    calm: bool,
}

impl Ground<'_> {
    /// A value of the nodes at a place between them.
    pub(super) fn between<T: Copy + Into<f64>>(&self, values: &[T], p: P2) -> f64 {
        let corners = self.corners(p);
        let q = self.node(corners[0]);
        let [a, b, c, d] = corners.map(|k| values[k].into());
        let h = self.grid.h;
        let (s, t) = (
            ((p[0] - q[0]) / h).clamp(0.0, 1.0),
            ((p[1] - q[1]) / h).clamp(0.0, 1.0),
        );
        (a * (1.0 - s) + b * s) * (1.0 - t) + (c * (1.0 - s) + d * s) * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_stays_straight_up_to_its_corners() {
        let square = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]];
        let loop_ = rounded(square, 1.0, 0.1);
        for p in &loop_ {
            let [x, y] = p.map(|c| c.min(40.0 - c));
            assert!(x.min(y).abs() < 1e-3 || x.max(y) < 2.2, "{p:?}");
        }
        // Its small waves go, and its corners stay where they were.
        let waves = (0..1600).map(|k| {
            let t = f64::from(k) / 10.0;
            let (side, along) = ((t / 40.0) as usize, t % 40.0);
            let off = 0.05 * (along * 2.0).sin();
            [
                [along, off],
                [40.0 - off, along],
                [40.0 - along, 40.0 - off],
                [off, 40.0 - along],
            ][side]
        });
        let calm = rounded(waves.collect(), 1.0, 0.1);
        let middle = calm
            .iter()
            .filter(|p| (15.0..25.0).contains(&p[0]) && p[1] < 5.0);
        let worst = middle.map(|p| p[1].abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "{worst}");
    }
}
