// SPDX-License-Identifier: MIT
//! The levels round the steep walls: which comes after which, and the way
//! from one down to the next.

use std::cell::Cell;
use std::collections::BTreeMap;

use super::scallop::{self, OUTSIDE, SWING, Way};
use super::{
    BACK_LIFT, Cut, HAIR, LINK_FALL, Leave, Maker, P2, P3, SlopeOp, SlopeOrder, dist2, length,
    off_line, thinned, xy,
};
use crate::ops::Direction;

/// The points of a pass in one cell.
struct Part {
    pass: usize,
    points: Vec<P2>,
}

/// Which passes are still to be cut near a place, by coarse cells.
struct Waiting {
    /// How near a pass higher up has to be cut first.
    reach: f64,
    /// The parts of the passes still to be cut in each cell, by level.
    cells: BTreeMap<(i64, i64), BTreeMap<usize, Vec<Part>>>,
    /// The cells each pass runs through.
    own: Vec<Vec<(i64, i64)>>,
    /// A pass each one has to wait for, as last found.
    after: Vec<Cell<Option<usize>>>,
    done: Vec<bool>,
}

impl Waiting {
    fn new(cuts: &[Cut], reach: f64) -> Waiting {
        let key = |p: P2| ((p[0] / reach).floor() as i64, (p[1] / reach).floor() as i64);
        let mut cells: BTreeMap<(i64, i64), BTreeMap<usize, Vec<Part>>> = BTreeMap::new();
        let mut own = Vec::with_capacity(cuts.len());
        for (pass, cut) in cuts.iter().enumerate() {
            let mut through: BTreeMap<(i64, i64), Vec<P2>> = BTreeMap::new();
            let n = cut.points.len();
            for k in 0..if cut.closed { n } else { n - 1 } {
                let (a, b) = (cut.points[k], cut.points[(k + 1) % n]);
                let steps = (dist2(xy(a), xy(b)) / (reach / 8.0)).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let t = s as f64 / steps as f64;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    through.entry(key(p)).or_default().push(p);
                }
            }
            own.push(through.keys().copied().collect());
            for (c, points) in through {
                let level = cells.entry(c).or_default().entry(cut.at).or_default();
                level.push(Part { pass, points });
            }
        }
        Waiting {
            reach,
            cells,
            own,
            after: vec![Cell::new(None); cuts.len()],
            done: vec![false; cuts.len()],
        }
    }

    /// Whether a pass higher up than pass `k` is still to be cut near it.
    fn above(&self, k: usize, level: usize) -> bool {
        let after = &self.after[k];
        if after.get().is_none_or(|first| self.done[first]) {
            after.set(self.first_above(k, level));
        }
        after.get().is_some()
    }

    fn first_above(&self, k: usize, level: usize) -> Option<usize> {
        self.own[k].iter().find_map(|&(i, j)| {
            let here = &self.cells[&(i, j)][&level];
            let here = &here.iter().find(|p| p.pass == k)?.points;
            let near = |p: &&Part| {
                let mut pairs = here
                    .iter()
                    .flat_map(|a| p.points.iter().map(move |b| (a, b)));
                pairs.any(|(&a, &b)| dist2(a, b) < self.reach)
            };
            (0..9)
                .filter_map(|c| self.cells.get(&(i + c % 3 - 1, j + c / 3 - 1)))
                .find_map(|c| c.range(..level).rev().flat_map(|(_, l)| l).find(near))
                .map(|p| p.pass)
        })
    }

    fn done(&mut self, k: usize, level: usize) {
        self.done[k] = true;
        for c in &self.own[k] {
            if let Some(w) = self.cells.get_mut(c)
                && let Some(l) = w.get_mut(&level)
            {
                l.retain(|p| p.pass != k);
                if l.is_empty() {
                    w.remove(&level);
                }
            }
        }
    }
}

/// Where a closed loop is best entered: in the middle of its longest way
/// without a corner, so that the steps from level to level have room; how
/// far along `way` from its first point, none on a loop without corners.
fn calm_start(points: &[P3], way: &Way) -> Option<f64> {
    let n = points.len();
    let corners: Vec<f64> = (0..n)
        .filter(|&k| {
            let (a, b, c) = (points[(k + n - 1) % n], points[k], points[(k + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let cross = u[0] * v[1] - u[1] * v[0];
            let turn = cross.atan2(u[0] * v[0] + u[1] * v[1]);
            turn.abs() >= 30.0_f64.to_radians()
        })
        .map(|k| way.along_to(k))
        .collect();
    let (&first, &last) = (corners.first()?, corners.last()?);
    corners
        .windows(2)
        .map(|w| (w[0], w[1]))
        .chain([(last, first + way.long())])
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        .map(|(a, b)| (a + b) / 2.0)
}

/// The closed level the tool is on: where it was met, and how much of it is
/// still to be cut: its end, or all of it when a spiral came down to it.
struct Round {
    way: Way,
    from: f64,
    z: f64,
    left: f64,
}

impl Maker<'_> {
    /// The way out of a level at a place (1), or back from where it is met
    /// (-1).
    fn level_end(&self, p: P2, z: f64, heading: P2, direction: Direction, ahead: f64) -> Vec<P3> {
        self.quarter([p[0], p[1], z], Leave::level(heading, direction), ahead)
            .unwrap_or_default()
    }

    /// Whether a way over may go through a place.
    fn inside(&self, p: P2) -> bool {
        self.area.is_none_or(|a| a.almost(p, OUTSIDE))
    }

    /// Along the level it is on from `from` to `to` of its way.
    fn round_level(&mut self, round: &Round, from: f64, to: f64) {
        for p in &round.way.stretch(from, to)[1..] {
            self.b.line([p[0], p[1], round.z], self.cutting.feed);
        }
    }

    /// The rest of the level it is on, all the way round.
    fn close_level(&mut self, round: &Round, direction: Direction) {
        let end = round.from + round.way.long();
        self.round_level(round, end - round.left, end);
        self.off = self.level_end(
            round.way.at(end),
            round.z,
            round.way.heading(end, self.round),
            direction,
            1.0,
        );
    }

    /// `p` between the level `above` and the one below it, nearer to the one
    /// above until the tool touches the wall at `z`, within `most`: halfway
    /// between two levels is off the wall in its inside corners.
    fn up_to_the_wall(&self, p: P2, z: f64, above: &Way, most: f64) -> P2 {
        let free = |q: P2| self.ground.rest_by_wall(q, most).0 < z - most;
        if !free(p) {
            return p;
        }
        let to = above.at(above.nearest(p));
        let far = dist2(p, to);
        let at = |d: f64| {
            let t = d / far;
            [p[0] + (to[0] - p[0]) * t, p[1] + (to[1] - p[1]) * t]
        };
        if far <= most || !free(at(most)) {
            return p;
        }
        let (mut off, mut on) = (most, far);
        while on - off > most / 2.0 {
            let middle = (off + on) / 2.0;
            if free(at(middle)) {
                off = middle;
            } else {
                on = middle;
            }
        }
        at(off)
    }

    /// Down all round the closed level it is on to the one below it, `way`
    /// at `z`, nowhere farther than `most` from it: where the tool is on
    /// that one then. What is left of its own level is cut first.
    fn spiral_down_to(&mut self, round: &mut Round, way: &Way, z: f64, most: f64) -> Option<f64> {
        let long = round.way.long();
        let (over, land) = scallop::round_and_over(&round.way, round.from, way, most)?;
        let most_in = 2.0 * self.tolerance;
        let mut points = Vec::with_capacity(over.len() + 1);
        let from = round.way.at(round.from);
        points.push([from[0], from[1], round.z]);
        let (mut before, mut gone) = (from, 0.0);
        let total: f64 =
            dist2(from, over[0]) + over.windows(2).map(|w| dist2(w[0], w[1])).sum::<f64>();
        for p in over {
            // The short pieces a wall's curve needs, and its long ones too.
            let steps = (dist2(before, p) / 0.5).ceil().max(1.0) as usize;
            for s in 1..=steps {
                let t = s as f64 / steps as f64;
                let q = [
                    before[0] + (p[0] - before[0]) * t,
                    before[1] + (p[1] - before[1]) * t,
                ];
                let on = (gone + dist2(before, q)) / total;
                let line = round.z + (z - round.z) * on.min(1.0);
                let q = self.up_to_the_wall(q, line, &round.way, most_in);
                let (rest, wall) = self.ground.rest_by_wall(q, most_in);
                if wall > round.z + HAIR || !self.inside(q) {
                    return None;
                }
                let down = line.max(rest).min(round.z);
                if self.ground.keeps_off(q, down) {
                    return None;
                }
                points.push([q[0], q[1], down]);
            }
            gone += dist2(before, p);
            before = p;
        }
        // All of the level itself first, unless the spiral came down to it.
        if round.left < long {
            self.round_level(round, round.from + long - round.left, round.from + long);
        }
        let points = thinned(&points, self.tolerance / 2.0);
        let points = self.ground.over_all(&points, most_in);
        self.along(&points[1..], LINK_FALL);
        Some(land)
    }

    /// From the closed level it is on over to the one below it, `way` at
    /// `z`, `wide` from it: where the tool is on that one then; none where
    /// something stands between them.
    fn step_down_to(&mut self, round: &Round, way: &Way, z: f64, wide: f64) -> Option<f64> {
        let fall = round.z - z;
        let end = round.from + round.way.long();
        let long = (SWING * fall.max(wide))
            .max(round.left)
            .min(round.way.long() / 4.0)
            .min(way.long() / 4.0);
        // As long after the first level, which is closed, as after the others:
        // each step stands over the open end of the level it leads to.
        let leave = (end - (round.left + long) / 2.0).max(end - round.left);
        let land = way.nearest(round.way.at(leave + long / 2.0)) + long / 2.0;
        // The loops are drawn within the tolerance: that much into a wall
        // is no wall between them.
        let most_in = 2.0 * self.tolerance;
        let n = (long / 0.1).ceil().clamp(12.0, 80.0) as usize;
        let mut points = Vec::with_capacity(n);
        let from = round.way.at(leave);
        points.push([from[0], from[1], round.z]);
        for (k, p) in scallop::over(&round.way, leave, way, land, long, n)
            .into_iter()
            .enumerate()
        {
            let t = (k + 1) as f64 / n as f64;
            let line = round.z - fall * t * t * (3.0 - 2.0 * t);
            let (rest, wall) = self.ground.rest_by_wall(p, most_in);
            if wall > round.z + HAIR || !self.inside(p) {
                return None;
            }
            let down = line.max(rest).min(round.z);
            if self.ground.keeps_off(p, down) {
                return None;
            }
            points.push([p[0], p[1], down]);
        }
        let to = way.at(land);
        points.push([to[0], to[1], z]);
        self.round_level(round, end - round.left, leave);
        let points = thinned(&points, self.tolerance / 2.0);
        let points = self.ground.over_all(&points, most_in);
        self.along(&points[1..], LINK_FALL);
        Some(land)
    }
}

/// How the tool comes to a pass: down from the one just cut, back over
/// that one first, up and down again, or from another wall altogether.
enum How {
    Down(f64),
    Back,
    Lift,
    New,
}

/// A pass to cut next: which, from which of its points, whether backwards.
struct Pick {
    cut: usize,
    start: usize,
    back: bool,
    how: How,
}

/// The levels still to be cut, a wall at a time (see the module
/// documentation).
pub(super) struct Walls<'a> {
    op: &'a SlopeOp,
    cuts: Vec<Option<Cut>>,
    by_level: BTreeMap<usize, Vec<usize>>,
    waiting: Waiting,
    step_down: f64,
    /// The farthest across from a pass to the one below it.
    reach: f64,
    last: Option<Cut>,
    round: Option<Round>,
}

impl<'a> Walls<'a> {
    pub(super) fn new(op: &'a SlopeOp, cuts: Vec<Cut>, step_down: f64, diameter: f64) -> Walls<'a> {
        let waiting = Waiting::new(&cuts, diameter);
        let mut by_level: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, c) in cuts.iter().enumerate() {
            by_level.entry(c.at).or_default().push(k);
        }
        Walls {
            op,
            cuts: cuts.into_iter().map(Some).collect(),
            by_level,
            waiting,
            step_down,
            // Never across more than the tool's own width.
            reach: (3.0 * step_down).min(diameter),
            last: None,
            round: None,
        }
    }

    /// The height of the highest pass left.
    pub(super) fn top(&self) -> Option<f64> {
        self.cuts
            .iter()
            .flatten()
            .map(|c| c.points[0][2])
            .max_by(f64::total_cmp)
    }

    /// The place on a cut to start it from `from`: how far, the point, and
    /// whether it is cut backwards.
    fn entry(&self, cut: &Cut, from: P2) -> (f64, usize, bool) {
        let n = cut.points.len();
        if cut.closed {
            return cut
                .points
                .iter()
                .enumerate()
                .map(|(k, &p)| {
                    let q = cut.points[(k + 1) % n];
                    (off_line([from[0], from[1], p[2]], p, q), k, false)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap_or((f64::INFINITY, 0, false));
        }
        let first = dist2(xy(cut.points[0]), from);
        let last = dist2(xy(cut.points[n - 1]), from);
        if self.op.both_ways && last < first {
            (last, n - 1, true)
        } else {
            (first, 0, false)
        }
    }

    /// The pass below the one just cut, when the tool comes to it without
    /// going over to another wall.
    fn below(&self, maker: &mut Maker, at: P3) -> Option<Pick> {
        let before = self.last.as_ref()?;
        if self.op.by_depth && self.by_level_left(before.at) {
            return None;
        }
        let level = before.at + 1;
        let below: Vec<(usize, &Cut)> = self
            .by_level
            .get(&level)?
            .iter()
            .filter_map(|&k| Some((k, self.cuts[k].as_ref()?)))
            .filter(|&(k, _)| !self.waiting.above(k, level))
            .collect();
        let nearest = |from: P2| {
            below
                .iter()
                .map(|&(k, c)| (self.entry(c, from), k))
                .min_by(|a, b| a.0.0.total_cmp(&b.0.0))
                .filter(|(e, _)| e.0 <= self.reach)
        };
        if let Some(((d, start, back), cut)) = nearest(xy(at)) {
            let how = How::Down(d);
            return Some(Pick {
                cut,
                start,
                back,
                how,
            });
        }
        if before.closed {
            return None;
        }
        let ((_, start, back), cut) = nearest(xy(before.points[0]))?;
        // Back over the pass just cut, or up and down again.
        let over =
            length(&before.points) / maker.no_engagement_feed + BACK_LIFT / maker.cutting.feed;
        let up = maker.lift_time(self.cuts[cut].as_ref()?.points[start]);
        Some(Pick {
            cut,
            start,
            back,
            how: if over < up { How::Back } else { How::Lift },
        })
    }

    /// Whether a pass is left at a level or over it.
    fn by_level_left(&self, level: usize) -> bool {
        self.by_level
            .range(..=level)
            .any(|(_, w)| w.iter().any(|&k| self.cuts[k].is_some()))
    }

    /// The nearest pass with nothing left to cut over it; of the highest
    /// when the walls go from the top.
    fn another(&self, at: Option<P3>) -> Option<Pick> {
        let from_top = self.op.by_depth || self.op.order == SlopeOrder::TopFirst;
        self.cuts
            .iter()
            .enumerate()
            .filter_map(|(k, c)| Some((k, c.as_ref()?)))
            .filter(|&(k, c)| !self.waiting.above(k, c.at))
            .map(|(cut, c)| {
                let (d, start, back) = at.map_or((0.0, 0, false), |f| self.entry(c, xy(f)));
                let how = How::New;
                let level = if from_top { c.at } else { 0 };
                let pick = Pick {
                    cut,
                    start,
                    back,
                    how,
                };
                (level, d, pick)
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(_, _, pick)| pick)
    }

    /// Cuts down a wall, from the nearest pass (or the highest) to the last
    /// one below it the tool comes to; false when none was left. Leaves off
    /// at a Cancel.
    pub(super) fn cut_one(&mut self, maker: &mut Maker) -> bool {
        self.last = None;
        let Some(mut pick) = self.another(maker.b.at()) else {
            return false;
        };
        while let Some(cut) = self.cuts[pick.cut].take() {
            self.waiting.done(pick.cut, cut.at);
            let cut = if cut.closed {
                self.cut_closed(maker, &cut, pick.start, &pick.how);
                cut
            } else {
                self.cut_open(maker, cut, &pick)
            };
            self.last = Some(cut);
            if crate::stop::asked() {
                break;
            }
            // Where the tool is, or will be with its level closed.
            let at = match &self.round {
                Some(r) => {
                    let p = r.way.at(r.from);
                    Some([p[0], p[1], r.z])
                }
                None => maker.b.at(),
            };
            let Some(next) = at.and_then(|at| self.below(maker, at)) else {
                break;
            };
            pick = next;
        }
        self.finish_round(maker);
        true
    }

    /// Closes the level the tool is on.
    fn finish_round(&mut self, maker: &mut Maker) {
        if let Some(r) = self.round.take() {
            maker.close_level(&r, self.op.direction);
        }
    }

    /// How much of a level stays open for the step to the next one.
    fn open_end(&self, way: &Way) -> f64 {
        (SWING * self.step_down).min(way.long() / 4.0)
    }

    fn cut_closed(&mut self, maker: &mut Maker, cut: &Cut, start: usize, how: &How) {
        let direction = self.op.direction;
        let way = Way::new(cut.points.iter().map(|&p| xy(p)).collect(), false);
        let z = cut.points[0][2];
        let mut from = way.along_to(start);
        // Met by a step or a spiral, and how much of it is left to cut.
        let mut left = None;
        if let How::Down(wide) = *how {
            if let Some(mut r) = self.round.take() {
                if self.op.spiral_steep
                    && let Some(land) = maker.spiral_down_to(&mut r, &way, z, self.reach)
                {
                    from = land;
                    left = Some(way.long());
                } else {
                    // All of a level come to in a spiral, but for its end.
                    let open = self.open_end(&r.way);
                    if r.left > open {
                        let end = r.from + r.way.long();
                        maker.round_level(&r, end - r.left, end - open);
                        r.left = open;
                    }
                    if let Some(land) = maker.step_down_to(&r, &way, z, wide) {
                        from = land;
                        left = Some(self.open_end(&way));
                    } else {
                        maker.close_level(&r, direction);
                    }
                }
            }
        } else {
            self.finish_round(maker);
        }
        if left.is_none() {
            let slid = maker
                .b
                .at()
                .filter(|_| matches!(how, How::Down(_)))
                .and_then(|at| {
                    let near = way.nearest(xy(at));
                    let to = way.at(near);
                    Some((near, maker.slide(at, [to[0], to[1], z])?))
                });
            if let Some((near, down)) = slid {
                from = near;
                maker.off.clear();
                maker.along(&down, LINK_FALL);
            } else {
                from = calm_start(&cut.points, &way).unwrap_or(from);
                let to = way.at(from);
                let into = maker.level_end(to, z, way.heading(from, maker.round), direction, -1.0);
                maker.lift_to([to[0], to[1], z], &into);
            }
        }
        maker.off.clear();
        let on = Round {
            from,
            z,
            left: left.unwrap_or(0.0),
            way,
        };
        let long = on.way.long();
        if on.left < long {
            maker.round_level(&on, from, from + long - on.left);
        }
        self.round = Some(on);
    }

    fn cut_open(&mut self, maker: &mut Maker, mut cut: Cut, pick: &Pick) -> Cut {
        self.finish_round(maker);
        if pick.back {
            cut.points.reverse();
        }
        let n = cut.points.len();
        let (first, end) = (cut.points[0], cut.points[n - 1]);
        let heading = |a: P3, b: P3| {
            let d = dist2(xy(a), xy(b)).max(1e-12);
            [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
        };
        // Cut backwards, the part is on the other side.
        let direction = match (self.op.direction, pick.back) {
            (d, false) => d,
            (Direction::Climb, true) => Direction::Conventional,
            (Direction::Conventional, true) => Direction::Climb,
        };
        // The way down to it, back over the last cut first or not.
        let down = match (&pick.how, maker.b.at(), &self.last) {
            (How::Down(_), Some(at), _) => maker.slide(at, first),
            (How::Back, Some(at), Some(before)) => {
                let (from, up) = (before.points[0], at[2] + BACK_LIFT);
                let down = maker.slide([from[0], from[1], up], first);
                if down.is_some() {
                    maker.off.clear();
                    for p in before.points.iter().rev() {
                        maker.b.line([p[0], p[1], up], maker.no_engagement_feed);
                    }
                }
                down
            }
            _ => None,
        };
        if let Some(down) = down {
            maker.off.clear();
            maker.along(&down, LINK_FALL);
        } else {
            let along = heading(first, cut.points[1]);
            let into = maker.level_end(xy(first), first[2], along, direction, -1.0);
            maker.lift_to(first, &into);
        }
        maker.along(&cut.points[1..], f64::INFINITY);
        let along = heading(cut.points[n - 2], end);
        maker.off = maker.level_end(xy(end), end[2], along, direction, 1.0);
        cut
    }
}
