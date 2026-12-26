// SPDX-License-Identifier: MIT
//! Waterline finishing's Ramp (mitcad#6016, docs/cam.md, "3-axis
//! machining"): the tool runs round each wall going down steadily, never
//! steeper than the ramping angle and never more than the maximum ramp
//! stepdown a lap.
//!
//! - **The same wall.** The loops of the levels (and of the top) are found
//!   as for Constant Z. A loop goes down to a loop of the next level when
//!   the band between the two levels joins just the two of them
//!   ([`matched`]); where loops split or merge the ramp ends on its level,
//!   and each loop below starts a ramp of its own.
//! - **Between two levels** the points of the two loops are paired in
//!   order round them ([`Lap::strip`]). The blocked end of a point of the
//!   upper loop is blocked at every height below it, a point of the lower
//!   loop free at every height above it: between the two the wall is found
//!   with the drop-cutter at the very height the tool is at.
//! - **The fall** from one point to the next is at most the angle's over
//!   the way between them and the pair's share of a lap's stepdown.
//! - **Checked:** the way between two points is checked with the
//!   drop-cutter, points put in on the wall where it would cut more than
//!   half the tolerance into it; the points the path stays within the
//!   other half of are then left out.
//! - **A ledge** between two levels (the wall jumps out across a floor):
//!   the ramp ends just above it, and the lower wall starts a new one.
//! - **Ends:** once round level where a ramp ends. A ramp that starts
//!   below the top comes down round its first loop from the level above,
//!   beside the wall until it meets it.
//! - **In and out:** the tool goes down beside the wall and moves in to it
//!   level, and out again before it lifts; only where there is no room
//!   beside the wall it goes down on it.
//! - A slope limit and a boundary leave out the stretches of the laps as
//!   they do of the loops: the tool lifts over them.

use std::collections::BTreeMap;

use super::{Walls, WaterlineOp};
use crate::CamError;
use crate::ops::contour::MAX_RAMP_LAPS;
use crate::ops::surface::SurfaceCutter;
use crate::ops::zlevel::{Chain, Grid, Key, travel};
use crate::ops::{ContourRamp, Direction};
use crate::toolpath::{P3, PathBuilder};

type P2 = [f64; 2];

/// How often a stretch between two points is halved to stay off the wall.
const MAX_SPLITS: usize = 10;

/// How many points of a ramp are thinned out together.
const CHUNK: usize = 256;

/// The share of the ramping angle's slope the laps go down at, so that a
/// line between points left standing is no steeper than the angle.
const ANGLE_SHARE: f64 = 0.99;

const TOO_MANY_LAPS: &str = "The ramp needs too many laps to go down the walls: make the ramping angle or the maximum ramp stepdown larger.";

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn xy(p: P3) -> P2 {
    [p[0], p[1]]
}

/// The unit vector from `a` to `b`; none when they are the same place.
fn unit(a: P2, b: P2) -> Option<P2> {
    let d = dist(a, b);
    (d > 1e-9).then(|| [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

/// Sets of numbered things joined two by two.
struct Sets {
    parent: Vec<u32>,
}

impl Sets {
    fn new(n: usize) -> Sets {
        Sets {
            parent: (0..n as u32).collect(),
        }
    }

    fn root(&mut self, k: usize) -> usize {
        let mut k = k as u32;
        while self.parent[k as usize] != k {
            let up = self.parent[self.parent[k as usize] as usize];
            self.parent[k as usize] = up;
            k = up;
        }
        k as usize
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a] = b as u32;
    }
}

/// For each loop of a level (`above`, its blocked nodes `up`) the loop of
/// the next level (`below`, `down`) it goes down to: the one loop the band
/// between the levels (free at the upper, blocked at the lower) joins it
/// with, when it joins no others. Where a wall is vertical there is no
/// band and the two loops cross the same edges of the grid.
fn matched(
    grid: &Grid,
    (above, up): (&[Chain], &[bool]),
    (below, down): (&[Chain], &[bool]),
) -> Vec<Option<usize>> {
    let (na, nb) = (above.len(), below.len());
    let first = na + nb;
    let band = |k: usize| !up[k] && down[k];
    let mut sets = Sets::new(first + up.len());
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let k = j * grid.nx + i;
            if !band(k) {
                continue;
            }
            if i + 1 < grid.nx && band(k + 1) {
                sets.join(first + k, first + k + 1);
            }
            if j + 1 < grid.ny && band(k + grid.nx) {
                sets.join(first + k, first + k + grid.nx);
            }
        }
    }
    let ends = |(kind, i, j): Key| {
        let k = j * grid.nx + i;
        [k, if kind == 0 { k + 1 } else { k + grid.nx }]
    };
    let mut crossed: BTreeMap<Key, usize> = BTreeMap::new();
    for (b, chain) in below.iter().enumerate() {
        for &key in &chain.keys {
            crossed.insert(key, b);
            for k in ends(key).into_iter().filter(|&k| band(k)) {
                sets.join(na + b, first + k);
            }
        }
    }
    for (a, chain) in above.iter().enumerate() {
        for &key in &chain.keys {
            if let Some(&b) = crossed.get(&key) {
                sets.join(a, na + b);
            }
            for k in ends(key).into_iter().filter(|&k| band(k)) {
                sets.join(a, first + k);
            }
        }
    }
    let mut groups: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for a in 0..na {
        groups.entry(sets.root(a)).or_default().0.push(a);
    }
    for b in 0..nb {
        groups.entry(sets.root(na + b)).or_default().1.push(b);
    }
    let mut out = vec![None; na];
    for (upper, lower) in groups.values() {
        if let ([a], [b]) = (upper.as_slice(), lower.as_slice()) {
            out[*a] = Some(*b);
        }
    }
    out
}

/// A place round a lap: the wall is between `solid` (blocked) and `free`.
#[derive(Clone, Copy, Debug)]
struct Station {
    solid: P2,
    free: P2,
    /// The points of the upper and the lower loop it is made of.
    above: usize,
    below: usize,
    /// Its share of the lap: the way to it from the station before.
    share: f64,
}

/// The way round a wall between two levels.
struct Lap {
    stations: Vec<Station>,
    /// Round the loop itself at every height, not on the wall above it.
    ring: bool,
    length: f64,
}

fn perimeter(points: &[P2]) -> f64 {
    let n = points.len();
    (0..n).map(|k| dist(points[k], points[(k + 1) % n])).sum()
}

impl Lap {
    /// Round a loop at every height.
    fn ring(chain: &Chain) -> Lap {
        let n = chain.points.len();
        let length = perimeter(&chain.points);
        let stations = (0..n)
            .map(|k| Station {
                solid: chain.inner[k],
                free: chain.points[k],
                above: k,
                below: k,
                share: dist(chain.points[(k + n - 1) % n], chain.points[k]) / length.max(1e-12),
            })
            .collect();
        Lap {
            stations,
            ring: true,
            length,
        }
    }

    /// The points of two loops paired in order round them, from the two
    /// nearest each other: on along the one, the other or both, whichever
    /// keeps the pair closest.
    fn strip(upper: &Chain, lower: &Chain) -> Lap {
        let (a, b) = (&upper.points, &lower.points);
        let (n, m) = (a.len(), b.len());
        let (la, lb) = (perimeter(a), perimeter(b));
        let mut nearest = (0, 0, f64::INFINITY);
        for i in (0..n).step_by((n / 64).max(1)) {
            for (j, &q) in b.iter().enumerate() {
                let d = dist(a[i], q);
                if d < nearest.2 {
                    nearest = (i, j, d);
                }
            }
        }
        let (i0, j0, _) = nearest;
        let at_a = |i: usize| a[(i0 + i) % n];
        let at_b = |j: usize| b[(j0 + j) % m];
        let station = |i: usize, j: usize, way: f64| {
            let (above, below) = ((i0 + i) % n, (j0 + j) % m);
            Station {
                solid: upper.inner[above],
                free: b[below],
                above,
                below,
                share: way / (la + lb).max(1e-12),
            }
        };
        let (mut i, mut j) = (0, 0);
        let mut stations = vec![station(0, 0, 0.0)];
        while i < n || j < m {
            let on_a = if i < n {
                dist(at_a(i + 1), at_b(j))
            } else {
                f64::INFINITY
            };
            let on_b = if j < m {
                dist(at_a(i), at_b(j + 1))
            } else {
                f64::INFINITY
            };
            let both = if i < n && j < m {
                dist(at_a(i + 1), at_b(j + 1))
            } else {
                f64::INFINITY
            };
            let (di, dj) = if both <= on_a.min(on_b) {
                (1, 1)
            } else if on_a <= on_b {
                (1, 0)
            } else {
                (0, 1)
            };
            let way = dist(at_a(i), at_a(i + di)) + dist(at_b(j), at_b(j + dj));
            i += di;
            j += dj;
            if i == n && j == m {
                // Round again: the way to the first station.
                stations[0].share = way / (la + lb).max(1e-12);
            } else {
                stations.push(station(i, j, way));
            }
        }
        Lap {
            stations,
            ring: false,
            length: la.max(lb),
        }
    }
}

/// A point of a ramp.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: P3,
    /// Whether the operation cuts here.
    keep: bool,
    /// On the lap round level at the end.
    level: bool,
    /// Whether the tool cuts its way here from the spot before.
    joined: bool,
}

/// Where going down between two levels ended, at which station.
enum Stop {
    /// On the lower level.
    Reached(usize),
    /// Above a ledge the wall jumps across.
    Ledge(usize),
}

struct Descent<'a> {
    walls: &'a Walls<'a>,
    /// The grown cutter smaller by half the tolerance, its tip that much
    /// higher: where it is blocked the tool cuts more than that into the
    /// wall.
    inner: SurfaceCutter,
    inner_lift: f64,
    slack: f64,
    /// The steepest the tool goes down (mm down for a mm of way).
    steepest: f64,
    /// The most it goes down in a lap.
    step: f64,
    /// 1 with the wall on the right of the cut, -1 on its left.
    side: f64,
}

impl Descent<'_> {
    fn gouges(&self, p: P2, z: f64) -> bool {
        self.walls
            .surface
            .drop_cutter(&self.inner, p)
            .is_some_and(|c| c.z + self.inner_lift > z)
    }

    /// The wall at the height `z` between a blocked and a free place: the
    /// last blocked and the first free place, `precision` apart.
    fn onto_wall(&self, mut solid: P2, mut free: P2, z: f64, precision: f64) -> (P2, P2) {
        for _ in 0..64 {
            if dist(solid, free) <= precision {
                break;
            }
            let mid = [(solid[0] + free[0]) / 2.0, (solid[1] + free[1]) / 2.0];
            if self.walls.blocked(mid, z) {
                solid = mid;
            } else {
                free = mid;
            }
        }
        (solid, free)
    }

    /// Off the wall, for a cut along `way`.
    fn outward(&self, way: P2) -> P2 {
        [-way[1] * self.side, way[0] * self.side]
    }

    /// Whether the tool can go straight from `a` to `b`; the points on the
    /// wall it needs between them are put into `via`.
    fn clear(&self, a: P3, b: P3, splits: usize, via: &mut Vec<P3>) -> bool {
        let Some(way) = unit(xy(a), xy(b)) else {
            return true;
        };
        let d = dist(xy(a), xy(b));
        let h = self.walls.grid.h;
        let mid = [
            (a[0] + b[0]) / 2.0,
            (a[1] + b[1]) / 2.0,
            (a[2] + b[2]) / 2.0,
        ];
        if !self.gouges(xy(mid), mid[2]) {
            return d <= 1.5 * h
                || (self.clear(a, mid, splits, via) && self.clear(mid, b, splits, via));
        }
        if splits == 0 {
            return false;
        }
        let out = self.outward(way);
        let mut off = self.slack;
        while off <= 4.0 * h.max(d) {
            let place = [mid[0] + off * out[0], mid[1] + off * out[1]];
            if !self.walls.blocked(place, mid[2]) {
                let (_, on) = self.onto_wall(xy(mid), place, mid[2], self.walls.precision);
                let on = [on[0], on[1], mid[2]];
                if !self.clear(a, on, splits - 1, via) {
                    return false;
                }
                via.push(on);
                return self.clear(on, b, splits - 1, via);
            }
            off *= 2.0;
        }
        false
    }

    /// On to `to`.
    fn go(&self, spots: &mut Vec<Spot>, to: P3, keep: bool, level: bool) {
        let mut joined = false;
        if let Some(last) = spots.last().copied()
            && last.keep
            && keep
        {
            let mut via = Vec::new();
            joined = self.clear(last.at, to, MAX_SPLITS, &mut via);
            if joined {
                spots.extend(via.into_iter().map(|at| Spot {
                    at,
                    keep,
                    level,
                    joined,
                }));
            }
        }
        spots.push(Spot {
            at: to,
            keep,
            level,
            joined,
        });
    }

    /// Down round `lap` to the height `bottom`, from the last spot: it is
    /// at the station `from`, or at the end of the lap above it when
    /// `arriving`.
    fn go_down(
        &self,
        lap: &Lap,
        from: usize,
        arriving: bool,
        bottom: f64,
        spots: &mut Vec<Spot>,
    ) -> Result<Stop, CamError> {
        let n = lap.stations.len();
        let h = self.walls.grid.h;
        let coarse = (self.walls.tolerance / 100.0).max(self.walls.precision);
        // Two loops' shares of a lap differ by a station or two where one
        // lap runs from the one pair of loops into the next, and what a
        // station did not use is carried on to the next one: the laps go
        // down that much less than the step.
        let step = self.step * (0.985 - 3.0 / n as f64).max(0.5);
        let carried = 0.005 * self.step;
        let mut owed = 0.0_f64;
        let mut k = from;
        let mut arriving = arriving;
        for _ in 0..n.saturating_mul(MAX_RAMP_LAPS) {
            let Some(last) = spots.last().copied() else {
                break;
            };
            let (p, z) = (xy(last.at), last.at[2]);
            if z <= bottom {
                return Ok(Stop::Reached(k));
            }
            let next = if arriving { k } else { (k + 1) % n };
            let (st, before) = (&lap.stations[next], &lap.stations[k]);
            owed = owed.min(carried) + if arriving { 0.0 } else { st.share * step };
            // The way there at the tool's height, the fall over it, then
            // the wall at the height it comes down to.
            let (s0, f0) = if lap.ring {
                (st.solid, st.free)
            } else {
                self.onto_wall(st.solid, st.free, z, coarse)
            };
            let fall = (self.steepest * ANGLE_SHARE * dist(p, f0))
                .min(owed)
                .min(z - bottom);
            let down = z - fall;
            let (solid, q) = if lap.ring {
                (s0, f0)
            } else if self.walls.blocked(f0, down) {
                self.onto_wall(f0, st.free, down, self.walls.precision)
            } else {
                self.onto_wall(s0, f0, down, self.walls.precision)
            };
            let way = dist(p, q);
            if !lap.ring
                && way > 4.0 * h + dist(st.free, before.free) + dist(st.solid, before.solid)
            {
                return Ok(Stop::Ledge(k));
            }
            // Never steeper over the way it really goes; higher up the
            // place is free too.
            let mut to = down.max(z - self.steepest * ANGLE_SHARE * way);
            if to - bottom <= 1e-9 {
                to = bottom;
            }
            owed -= z - to;
            let keep = self.walls.keeps(q, solid);
            self.go(spots, [q[0], q[1], to], keep, false);
            k = next;
            arriving = false;
        }
        Err(CamError::new(TOO_MANY_LAPS))
    }

    /// Once round `lap` at the height of the last spot, from the station
    /// `at` to it again.
    fn round_level(&self, lap: &Lap, at: usize, spots: &mut Vec<Spot>) {
        let Some(z) = spots.last().map(|s| s.at[2]) else {
            return;
        };
        let n = lap.stations.len();
        for i in 1..=n {
            let st = &lap.stations[(at + i) % n];
            let (solid, q) = if lap.ring {
                (st.solid, st.free)
            } else {
                self.onto_wall(st.solid, st.free, z, self.walls.precision)
            };
            let keep = self.walls.keeps(q, solid);
            self.go(spots, [q[0], q[1], z], keep, true);
        }
    }

    /// The place beside the wall the tool comes in from to `at` (`coming`)
    /// or goes out to from it, the cut along `way` there: out from the wall
    /// and along it by a half, a quarter or an eighth of the radius, or
    /// straight out; none where there is no room.
    fn beside(&self, at: P3, way: P2, coming: bool) -> Option<P2> {
        let out = self.outward(way);
        let along = if coming { -1.0 } else { 1.0 };
        let radius = self.walls.grown.radius;
        for slant in [along, 0.0] {
            for share in [0.5, 0.25, 0.125] {
                let r = radius * share;
                let to = [
                    at[0] + r * (out[0] + slant * way[0]),
                    at[1] + r * (out[1] + slant * way[1]),
                ];
                let n = (dist(xy(at), to) / self.walls.grid.h).ceil().max(1.0) as usize;
                let room = (1..=n).all(|k| {
                    let t = k as f64 / n as f64;
                    let p = [at[0] + t * (to[0] - at[0]), at[1] + t * (to[1] - at[1])];
                    !self.gouges(p, at[2]) && self.walls.area.as_ref().is_none_or(|a| a.contains(p))
                });
                if room {
                    return Some(to);
                }
            }
        }
        None
    }

    /// Where round a loop a ramp from the height `z` starts: the nearest
    /// place to `here` that is cut and has room to come in beside it.
    fn start(&self, chain: &Chain, here: Option<P2>, z: f64) -> usize {
        let n = chain.points.len();
        let mut order: Vec<usize> = (0..n).step_by((n / 96).max(1)).collect();
        if let Some(here) = here {
            order.sort_by(|&a, &b| {
                dist(chain.points[a], here).total_cmp(&dist(chain.points[b], here))
            });
        }
        let cut: Vec<usize> = order
            .into_iter()
            .filter(|&k| self.walls.keeps(chain.points[k], chain.inner[k]))
            .collect();
        cut.iter()
            .copied()
            .find(|&k| {
                let p = chain.points[k];
                let ahead = (1..n).map(|i| chain.points[(k + i) % n]);
                self.heading(p, ahead)
                    .is_some_and(|way| self.beside([p[0], p[1], z], way, true).is_some())
            })
            .or(cut.first().copied())
            .unwrap_or(0)
    }

    /// The direction from `p` to the first of `ahead` that is far enough
    /// away to tell it.
    fn heading(&self, p: P2, ahead: impl Iterator<Item = P2>) -> Option<P2> {
        let far = self.walls.grid.h / 2.0;
        let mut last = None;
        for q in ahead {
            last = unit(p, q).or(last);
            if dist(p, q) >= far {
                break;
            }
        }
        last
    }

    /// The spots of a stretch that draw it within half the tolerance and no
    /// steeper than the angle, its ends and the end of its ramp among them.
    fn thinned(&self, spots: &[Spot]) -> Vec<usize> {
        let last = spots.len() - 1;
        let mut out = vec![0];
        let mut a = 0;
        while a < last {
            let level = spots[a + 1].level;
            let mut e = a + 1;
            while e < last && e - a < CHUNK && spots[e + 1].level == level {
                e += 1;
            }
            let mut keep = vec![false; e - a + 1];
            let mut stack = vec![(a, e)];
            while let Some((from, to)) = stack.pop() {
                keep[to - a] = true;
                if to <= from + 1 {
                    continue;
                }
                let (p, q) = (spots[from].at, spots[to].at);
                let mut far = (from + to) / 2;
                let mut most = 0.0;
                for (k, s) in spots.iter().enumerate().take(to).skip(from + 1) {
                    let d = segment_distance(s.at, p, q);
                    if d > most {
                        most = d;
                        far = k;
                    }
                }
                let steep = p[2] - q[2] > self.steepest * dist(xy(p), xy(q)) + 1e-12;
                if most > self.slack || steep {
                    stack.push((from, far));
                    stack.push((far, to));
                }
            }
            out.extend((a + 1..=e).filter(|&k| keep[k - a]));
            a = e;
        }
        out
    }

    /// Cuts the kept stretches of a ramp, the tool lifted between them.
    fn cut(&self, b: &mut PathBuilder, op: &WaterlineOp, ramp: &ContourRamp, spots: &[Spot]) {
        let feed = op.cutting.feed;
        let ramp_feed = ramp.feed.unwrap_or(feed);
        for stretch in spots.chunk_by(|_, next| next.joined) {
            if stretch.len() < 2 {
                continue;
            }
            let (first, last) = (stretch[0].at, stretch[stretch.len() - 1].at);
            let from = self
                .heading(xy(first), stretch[1..].iter().map(|s| xy(s.at)))
                .and_then(|way| self.beside(first, way, true));
            let to = self
                .heading(xy(last), stretch.iter().rev().skip(1).map(|s| xy(s.at)))
                .and_then(|way| self.beside(last, [-way[0], -way[1]], false));
            let start = from.unwrap_or(xy(first));
            if b.at().is_none() {
                travel(b, start, op.heights.clearance);
            }
            travel(b, start, op.heights.retract);
            b.rapid([start[0], start[1], op.heights.approach()]);
            b.line([start[0], start[1], first[2]], op.cutting.plunge_feed);
            b.line(first, feed);
            for k in self.thinned(stretch).into_iter().skip(1) {
                let s = &stretch[k];
                b.line(s.at, if s.level { feed } else { ramp_feed });
            }
            if let Some(to) = to {
                b.line([to[0], to[1], last[2]], feed);
            }
        }
    }
}

/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: P3, a: P3, b: P3) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if len2 > 0.0 {
        ((v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let r = [v[0] - t * d[0], v[1] - t * d[1], v[2] - t * d[2]];
    (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt()
}

/// Down round each wall in one ramp (see the module documentation), the
/// highest ramps first and of those the nearest next.
pub(super) fn ramp_down(
    b: &mut PathBuilder,
    op: &WaterlineOp,
    ramp: &ContourRamp,
    levels: &[f64],
    walls: &Walls,
) -> Result<(), CamError> {
    let mut heights = vec![op.depths.top];
    heights.extend_from_slice(levels);
    // The loops at each height, in the cut's direction, and the loop below
    // each goes down to. The grid ends beyond the bodies: every loop is
    // closed.
    let mut chains: Vec<Vec<Chain>> = Vec::with_capacity(heights.len());
    let mut below: Vec<Vec<Option<usize>>> = Vec::with_capacity(heights.len());
    let mut before: Vec<bool> = Vec::new();
    for &z in &heights {
        crate::stop::check()?;
        let blocked = walls.blocked_nodes(z);
        let mut found = walls.chains(z, &blocked);
        found.retain(|c| c.closed);
        if op.direction == Direction::Conventional {
            for c in &mut found {
                c.points.reverse();
                c.inner.reverse();
                c.keys.reverse();
            }
        }
        if let Some(above) = chains.last() {
            below.push(matched(&walls.grid, (above, &before), (&found, &blocked)));
        }
        chains.push(found);
        before = blocked;
    }
    below.push(vec![None; chains.last().map_or(0, Vec::len)]);
    // The loops a ramp starts on: those no loop above goes down to, and at
    // the top those that go down.
    let mut heads: Vec<(usize, usize)> = Vec::new();
    for (level, found) in chains.iter().enumerate() {
        for c in 0..found.len() {
            let starts = match level {
                0 => below[0][c].is_some(),
                _ => !below[level - 1].contains(&Some(c)),
            };
            if starts {
                heads.push((level, c));
            }
        }
    }
    let slack = walls.tolerance / 2.0;
    let cutter = &walls.cutter;
    let descent = Descent {
        walls,
        inner: SurfaceCutter {
            shank: cutter.shank.map(|[r, over]| [r + walls.lift - slack, over]),
            ..SurfaceCutter::bull(
                (cutter.radius + walls.lift - slack).max(cutter.radius / 2.0),
                (cutter.corner + walls.lift - slack).max(0.0),
            )
        },
        inner_lift: walls.lift - slack,
        slack,
        steepest: ramp.angle.to_radians().tan(),
        step: ramp.max_stepdown.unwrap_or(op.depths.step_down),
        side: match op.direction {
            Direction::Climb => 1.0,
            Direction::Conventional => -1.0,
        },
    };
    while let Some(highest) = heads.iter().map(|h| h.0).min() {
        let here = b.at().map(xy);
        let away = |&(level, c): &(usize, usize)| {
            here.map_or(0.0, |here| {
                chains[level][c]
                    .points
                    .iter()
                    .map(|&p| dist(p, here))
                    .fold(f64::INFINITY, f64::min)
            })
        };
        let Some(next) = (0..heads.len())
            .filter(|&i| heads[i].0 == highest)
            .min_by(|&i, &k| away(&heads[i]).total_cmp(&away(&heads[k])))
        else {
            break;
        };
        let (mut level, mut c) = heads.swap_remove(next);
        let mut laps = 0.0;
        let mut count = |lap: &Lap, depth: f64| {
            laps += depth / (descent.steepest * ANGLE_SHARE * lap.length).min(descent.step);
            if laps <= MAX_RAMP_LAPS as f64 {
                Ok(())
            } else {
                Err(CamError::new(TOO_MANY_LAPS))
            }
        };
        // Below the top: down round the loop itself from the level above.
        let chain = &chains[level][c];
        let z = heights[level.saturating_sub(1)];
        let start = descent.start(chain, here, z);
        let p = chain.points[start];
        let mut spots = vec![Spot {
            at: [p[0], p[1], z],
            keep: walls.keeps(p, chain.inner[start]),
            level: false,
            joined: false,
        }];
        let mut lap = Lap::ring(chain);
        let mut station = start;
        if level > 0 {
            count(&lap, z - heights[level])?;
            match descent.go_down(&lap, start, false, heights[level], &mut spots)? {
                Stop::Reached(k) | Stop::Ledge(k) => station = k,
            }
        }
        // On down the wall from level to level.
        while let Some(under) = below[level][c] {
            let point = lap.stations[station].below;
            lap = Lap::strip(&chains[level][c], &chains[level + 1][under]);
            count(&lap, heights[level] - heights[level + 1])?;
            station = lap
                .stations
                .iter()
                .position(|s| s.above == point)
                .unwrap_or(0);
            level += 1;
            c = under;
            match descent.go_down(&lap, station, true, heights[level], &mut spots)? {
                Stop::Reached(k) => station = k,
                Stop::Ledge(k) => {
                    station = k;
                    heads.push((level, c));
                    break;
                }
            }
        }
        descent.round_level(&lap, station, &mut spots);
        descent.cut(b, op, ramp, &spots);
    }
    Ok(())
}
