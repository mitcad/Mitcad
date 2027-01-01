// SPDX-License-Identifier: MIT
//! Slot Feedrate and Feed Reduction (mitcad#8014): the ordinary cuts of a
//! pocket's offset loops and of a contour slowed where the cutter is buried,
//! once the path is made. The path stays where it is: a move is only split
//! where its feed changes.
//!
//! The engagement is the angle of the cutter's leading half that lies in
//! material: 0 to 180 degrees, 180 a full slot, `acos(1 - ae / r)` for a
//! straight cut `ae` deep. It is worked out from the ways the tool went
//! before (their exact sweeps, no grid) and the stock's bounds, at every
//! place of its own: nothing is averaged behind the tool, so a short heavy
//! cut and the first cut after a lift count. Where the material is not
//! known it counts as there.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::stock::HeightMap;
use crate::tool::{Tool, ToolShape};
use crate::toolpath::{Move, P3, Toolpath, arc_sweep};

/// Which cuts take less than the cutting feed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedReduction {
    /// The cuts with the whole leading half in material, at the slot feed.
    #[default]
    SlotsOnly,
    /// From the engagement of the operation's own stepover on, less and less
    /// down to the slot feed in a full slot.
    ByEngagement,
}

/// How an operation slows down in slots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotFeed {
    /// The feed in a full slot (mm/min); above the cutting feed it is the
    /// cutting feed.
    pub feed: f64,
    #[serde(default)]
    pub mode: FeedReduction,
    /// The stock's lowest and highest corner (work coordinates): there is
    /// nothing to cut outside it. None: material everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<[P3; 2]>,
    /// The top of a stock that is no box (a body with its holes, a bar).
    #[serde(skip)]
    pub shape: Option<Arc<HeightMap>>,
}

impl SlotFeed {
    pub fn validate(&self) -> Result<(), CamError> {
        if self.feed.is_finite() && self.feed > 0.0 {
            Ok(())
        } else {
            Err(CamError::new("The slot feedrate must be more than zero."))
        }
    }
}

/// The feeds between the slot feed and the cutting feed, both counted.
const LEVELS: usize = 8;
/// The cutting feed's level.
const WHOLE: usize = LEVELS - 1;
/// From here on (degrees) a cut is a full slot.
const FULL: f64 = 179.0;
/// How far over its nominal engagement (degrees) a cut still is at it: the
/// outlines' tolerance.
const NOMINAL_SLACK: f64 = 1.0;
/// Sweeps are taken this much narrower (mm), so that touching is not cut.
const TOUCH: f64 = 1e-6;
/// Heights nearer than this (mm) are one.
const SAME_Z: f64 = 1e-6;
/// The shortest piece a move is split into (mm).
const SHORTEST: f64 = 0.02;
/// The steps round the leading half where the stock's shape is looked at.
const SHAPE_STEPS: usize = 60;

/// The radius `tool` cuts with `depth` above its tip.
pub(crate) fn radius_at(tool: &Tool, depth: f64) -> f64 {
    let whole = tool.radius();
    let r = match tool.shape {
        ToolShape::BullNose { corner_radius } if depth < corner_radius => {
            let up = corner_radius - depth;
            whole - corner_radius + (corner_radius * corner_radius - up * up).max(0.0).sqrt()
        }
        ToolShape::VBit {
            angle,
            tip_diameter,
        } => tip_diameter / 2.0 + depth * (angle / 2.0).to_radians().tan(),
        _ => whole,
    };
    r.clamp((whole * 0.02).min(whole), whole)
}

/// The least depth of cut among `levels` below `top`.
pub(crate) fn least_depth(top: f64, levels: &[f64]) -> f64 {
    let mut above = top;
    let mut least = f64::INFINITY;
    for &z in levels {
        least = least.min(above - z);
        above = z;
    }
    least
}

/// `path` with its moves `ordinary` (the cuts and links at the cutting
/// feed `feed`: no entry, ramp or finish) slowed as `slot` says, for a cutter
/// of `radius` whose full feed holds up to `nominal` degrees.
pub(crate) fn slowed(
    mut path: Toolpath,
    ordinary: &[Range<usize>],
    slot: Option<&SlotFeed>,
    feed: f64,
    radius: f64,
    nominal: f64,
) -> Result<Toolpath, CamError> {
    let Some(slot) = slot else {
        return Ok(path);
    };
    slot.validate()?;
    if slot.feed >= feed {
        return Ok(path);
    }
    let mut ground = Ground::new(slot, radius);
    let mut asked = vec![false; path.moves.len()];
    for r in ordinary {
        asked[r.clone()].fill(true);
    }
    let rate = |engaged: f64| level(engaged, slot.mode, nominal);
    // The pieces of each move with their levels, in order; a run of cuts
    // that follow one another has one number.
    let mut pieces: Vec<Piece> = Vec::new();
    let mut run = 0;
    let mut at: Option<P3> = None;
    for (index, m) in path.moves.iter().enumerate() {
        let to = m.to();
        let Some(from) = at.replace(to) else {
            continue;
        };
        if matches!(m, Move::Rapid { .. }) {
            run += 1;
            continue;
        }
        crate::stop::check()?;
        let way = Way::of(from, m);
        let length = way.length();
        if asked[index] && length > 1e-9 {
            let z = |t: f64| from[2] + (to[2] - from[2]) * t;
            let level_at = |t: f64| rate(ground.engaged(&way, t, z(t)));
            ground.rate(&way, length, &level_at, &mut |t0, t1, level| {
                pieces.push(Piece {
                    index,
                    run,
                    t1,
                    length: (t1 - t0) * length,
                    level,
                });
            });
        } else {
            run += 1;
        }
        ground.sweep(way, from[2], to[2]);
    }
    bridge(&mut pieces, 2.0 * radius);

    let rate_of = |level: usize| match level {
        WHOLE => feed,
        k => slot.feed + (feed - slot.feed) * k as f64 / WHOLE as f64,
    };
    let mut out = Vec::with_capacity(path.moves.len());
    let mut pieces = pieces.into_iter().peekable();
    let mut at: Option<P3> = None;
    for (index, m) in path.moves.iter().enumerate() {
        let from = at.replace(m.to());
        let mut last: Option<Piece> = None;
        while let Some(p) = pieces.next_if(|p| p.index == index) {
            match &mut last {
                Some(l) if l.level == p.level => l.t1 = p.t1,
                Some(l) => {
                    let from = from.expect("a rated move has a start");
                    out.push(part_to(from, m, l.t1, rate_of(l.level)));
                    last = Some(p);
                }
                None => last = Some(p),
            }
        }
        out.push(match last {
            Some(l) => at_feed(m, rate_of(l.level)),
            None => *m,
        });
    }
    path.moves = out;
    Ok(path)
}

/// The level of a cut's feed: 0 the slot feed, [`WHOLE`] the cutting feed,
/// between them rounded down.
fn level(engaged: f64, mode: FeedReduction, nominal: f64) -> usize {
    if engaged >= FULL {
        return 0;
    }
    let nominal = nominal + NOMINAL_SLACK;
    if mode == FeedReduction::SlotsOnly || engaged <= nominal || nominal >= FULL {
        return WHOLE;
    }
    let share = (FULL - engaged) / (FULL - nominal);
    ((share * WHOLE as f64) as usize).min(WHOLE - 1)
}

/// A stretch of a move as far as the fraction `t1`, and its feed's level. It
/// begins where the one before it ended.
struct Piece {
    index: usize,
    run: usize,
    t1: f64,
    length: f64,
    level: usize,
}

/// Between two cuts at the slot feed that follow one another, a stretch
/// shorter than `least` stays at it: right after a corner of a slot the tool
/// has less in front of it for its radius, too short a way to speed up in.
fn bridge(pieces: &mut [Piece], least: f64) {
    let mut slot: Option<usize> = None;
    let mut between = 0.0;
    for i in 0..pieces.len() {
        if pieces[i].level > 0 {
            between += pieces[i].length;
            continue;
        }
        if let Some(s) = slot
            && pieces[s].run == pieces[i].run
            && between < least
        {
            for p in &mut pieces[s + 1..i] {
                p.level = 0;
            }
        }
        slot = Some(i);
        between = 0.0;
    }
}

/// The move `m` at `feed`.
fn at_feed(m: &Move, rate: f64) -> Move {
    let mut m = *m;
    if let Move::Line { feed, .. } | Move::Arc { feed, .. } = &mut m {
        *feed = rate;
    }
    m
}

/// The move `m` from `from` as far as its fraction `t`, or from any place on
/// it before: an arc stays on its circle.
fn part_to(from: P3, m: &Move, t: f64, feed: f64) -> Move {
    let p = Way::of(from, m).at(t);
    let to = [p[0], p[1], from[2] + (m.to()[2] - from[2]) * t];
    match *m {
        Move::Arc { center, ccw, .. } => Move::Arc {
            to,
            center,
            ccw,
            feed,
        },
        _ => Move::Line { to, feed },
    }
}

fn gap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The way of the tool's axis in the plane.
#[derive(Clone, Copy, Debug)]
enum Way {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Arc {
        c: [f64; 2],
        r: f64,
        /// The angle it starts at and its sweep (radians, counter-clockwise
        /// positive).
        a0: f64,
        sweep: f64,
    },
}

impl Way {
    fn of(from: P3, m: &Move) -> Way {
        let a = [from[0], from[1]];
        match *m {
            Move::Rapid { to } | Move::Line { to, .. } => Way::Line {
                a,
                b: [to[0], to[1]],
            },
            Move::Arc {
                to, center, ccw, ..
            } => Way::Arc {
                c: center,
                r: gap(a, center),
                a0: (a[1] - center[1]).atan2(a[0] - center[0]),
                sweep: arc_sweep(a, [to[0], to[1]], center, ccw),
            },
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Way::Line { a, b } => gap(a, b),
            Way::Arc { r, sweep, .. } => r * sweep.abs(),
        }
    }

    fn at(&self, t: f64) -> [f64; 2] {
        match *self {
            Way::Line { a, b } => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            Way::Arc { c, r, a0, sweep } => {
                let (s, k) = (a0 + sweep * t).sin_cos();
                [c[0] + r * k, c[1] + r * s]
            }
        }
    }

    /// The direction of travel (radians).
    fn heading(&self, t: f64) -> f64 {
        match *self {
            Way::Line { a, b } => (b[1] - a[1]).atan2(b[0] - a[0]),
            Way::Arc { a0, sweep, .. } => a0 + sweep * t + FRAC_PI_2.copysign(sweep),
        }
    }

    fn part(&self, t0: f64, t1: f64) -> Way {
        match *self {
            Way::Line { .. } => Way::Line {
                a: self.at(t0),
                b: self.at(t1),
            },
            Way::Arc { c, r, a0, sweep } => Way::Arc {
                c,
                r,
                a0: a0 + sweep * t0,
                sweep: sweep * (t1 - t0),
            },
        }
    }

    fn distance(&self, q: [f64; 2]) -> f64 {
        match *self {
            Way::Line { a, b } => {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let long = dx * dx + dy * dy;
                let t = if long > 0.0 {
                    (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / long).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                gap(q, [a[0] + dx * t, a[1] + dy * t])
            }
            Way::Arc { c, r, a0, sweep } => {
                let along = ((q[1] - c[1]).atan2(q[0] - c[0]) - a0) * sweep.signum();
                if along.rem_euclid(TAU) <= sweep.abs() {
                    (gap(q, c) - r).abs()
                } else {
                    gap(q, self.at(0.0)).min(gap(q, self.at(1.0)))
                }
            }
        }
    }

    /// The angles from the heading, within the leading half, between which a
    /// disk of `radius` moved along this way covers the rim of one at `p`.
    fn covers(&self, p: [f64; 2], heading: f64, radius: f64, out: &mut Vec<(f64, f64)>) {
        let reach = radius - TOUCH;
        if self.distance(p) >= radius + reach {
            return;
        }
        let mut cuts = Cuts::new(p, heading, radius);
        cuts.circle(self.at(0.0), reach);
        cuts.circle(self.at(1.0), reach);
        match *self {
            Way::Line { a, b } => {
                let l = gap(a, b);
                if l > 1e-12 {
                    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                    let off = (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1];
                    cuts.line(n, reach - off);
                    cuts.line(n, -reach - off);
                }
            }
            Way::Arc { c, r, .. } => {
                cuts.circle(c, r + reach);
                cuts.circle(c, (r - reach).abs());
            }
        }
        cuts.spans(out, |q| self.distance(q) < reach);
    }
}

/// Where the rim of the cutter's leading half meets other outlines.
struct Cuts {
    p: [f64; 2],
    heading: f64,
    radius: f64,
    at: Vec<f64>,
}

impl Cuts {
    fn new(p: [f64; 2], heading: f64, radius: f64) -> Cuts {
        Cuts {
            p,
            heading,
            radius,
            at: vec![-FRAC_PI_2, FRAC_PI_2],
        }
    }

    /// The angles `w` to both sides of `middle` (both absolute).
    fn both(&mut self, middle: f64, w: f64) {
        for a in [middle - w, middle + w] {
            let a = (a - self.heading + PI).rem_euclid(TAU) - PI;
            if a.abs() < FRAC_PI_2 {
                self.at.push(a);
            }
        }
    }

    fn circle(&mut self, c: [f64; 2], rho: f64) {
        let d = gap(c, self.p);
        if d < 1e-12 {
            return;
        }
        let r = self.radius;
        let k = (r * r + d * d - rho * rho) / (2.0 * r * d);
        if k.abs() <= 1.0 {
            self.both((c[1] - self.p[1]).atan2(c[0] - self.p[0]), k.acos());
        }
    }

    /// The line `off` from the cutter's middle along the unit `n`.
    fn line(&mut self, n: [f64; 2], off: f64) {
        let k = off / self.radius;
        if k.abs() <= 1.0 {
            self.both(n[1].atan2(n[0]), k.acos());
        }
    }

    /// The spans between the angles whose middle is `free`.
    fn spans(mut self, out: &mut Vec<(f64, f64)>, free: impl Fn([f64; 2]) -> bool) {
        self.at.sort_by(f64::total_cmp);
        for w in self.at.windows(2) {
            if w[1] - w[0] > 1e-12 {
                let (s, k) = (self.heading + (w[0] + w[1]) / 2.0).sin_cos();
                if free([self.p[0] + self.radius * k, self.p[1] + self.radius * s]) {
                    out.push((w[0], w[1]));
                }
            }
        }
    }
}

/// A way the tool went and its tip's heights at both ends.
struct Swept {
    way: Way,
    z: [f64; 2],
}

impl Swept {
    /// The part of it with the tip at `z` or below.
    fn below(&self, z: f64) -> Option<Way> {
        let z = z + SAME_Z;
        let [a, b] = self.z;
        match (a <= z, b <= z) {
            (true, true) => Some(self.way),
            (false, false) => None,
            (true, false) => Some(self.way.part(0.0, (z - a) / (b - a))),
            (false, true) => Some(self.way.part((z - a) / (b - a), 1.0)),
        }
    }
}

/// The stock and what the tool swept so far.
struct Ground<'a> {
    slot: &'a SlotFeed,
    radius: f64,
    swept: Vec<Swept>,
    /// The sweeps that reach a cutter whose middle is in a cell.
    cells: HashMap<(i64, i64), Vec<u32>>,
}

impl<'a> Ground<'a> {
    fn new(slot: &'a SlotFeed, radius: f64) -> Self {
        Ground {
            slot,
            radius,
            swept: Vec::new(),
            cells: HashMap::new(),
        }
    }

    fn cell(&self, p: [f64; 2]) -> (i64, i64) {
        let size = 3.0 * self.radius;
        ((p[0] / size).floor() as i64, (p[1] / size).floor() as i64)
    }

    fn sweep(&mut self, way: Way, z0: f64, z1: f64) {
        let id = self.swept.len() as u32;
        // A place on it every radius: a cutter it reaches is within two and
        // a half of one, so in the next cell at the most.
        let n = (way.length() / self.radius).ceil().max(1.0) as usize;
        let mut before = None;
        for k in 0..=n {
            let cell = self.cell(way.at(k as f64 / n as f64));
            if before.replace(cell) == Some(cell) {
                continue;
            }
            for i in cell.0 - 1..=cell.0 + 1 {
                for j in cell.1 - 1..=cell.1 + 1 {
                    let ids = self.cells.entry((i, j)).or_default();
                    if ids.last() != Some(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        self.swept.push(Swept { way, z: [z0, z1] });
    }

    /// The angle (degrees) of the leading half in material at the fraction
    /// `t` of `way`, the tip at `z`.
    fn engaged(&self, way: &Way, t: f64, z: f64) -> f64 {
        // Below the stock the cutter's side is still in it.
        let mut z = z;
        if let Some([lo, hi]) = self.slot.stock {
            if z >= hi[2] - SAME_Z {
                return 0.0;
            }
            z = z.max(lo[2]);
        }
        let (p, heading, r) = (way.at(t), way.heading(t), self.radius);
        let mut free: Vec<(f64, f64)> = Vec::new();
        if let Some([lo, hi]) = self.slot.stock {
            let inside =
                |q: [f64; 2], by: f64| (0..2).all(|k| q[k] - by >= lo[k] && q[k] + by <= hi[k]);
            if !inside(p, r) {
                let mut cuts = Cuts::new(p, heading, r);
                for (k, n) in [[1.0, 0.0], [0.0, 1.0]].into_iter().enumerate() {
                    cuts.line(n, lo[k] - p[k]);
                    cuts.line(n, hi[k] - p[k]);
                }
                cuts.spans(&mut free, |q| !inside(q, 0.0));
            }
        }
        if let Some(shape) = &self.slot.shape {
            let step = PI / SHAPE_STEPS as f64;
            let air = |k: usize| {
                let (s, c) = (heading - FRAC_PI_2 + step * k as f64).sin_cos();
                shape
                    .height_at(p[0] + r * c, p[1] + r * s)
                    .is_some_and(|top| top <= z + SAME_Z)
            };
            let mut before = air(0);
            for k in 1..=SHAPE_STEPS {
                let now = air(k);
                if before && now {
                    let to = step * k as f64 - FRAC_PI_2;
                    free.push((to - step, to));
                }
                before = now;
            }
        }
        // What this move cut itself is behind the tool, but on a tight arc.
        if matches!(way, Way::Arc { .. }) && t > 0.0 {
            way.part(0.0, t).covers(p, heading, r, &mut free);
        }
        for &id in self.cells.get(&self.cell(p)).into_iter().flatten() {
            if let Some(way) = self.swept[id as usize].below(z) {
                way.covers(p, heading, r, &mut free);
            }
        }
        free.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = -FRAC_PI_2;
        let mut air = 0.0;
        for (a, b) in free {
            if b > end {
                air += b - a.max(end);
                end = b;
            }
        }
        (PI - air).to_degrees().max(0.0)
    }

    /// Gives `piece` the stretches of a way of `length` with their levels:
    /// the slower of what holds at a stretch's ends, a change found to a
    /// sixty-fourth of the radius.
    fn rate(
        &self,
        way: &Way,
        length: f64,
        level: &impl Fn(f64) -> usize,
        piece: &mut impl FnMut(f64, f64, usize),
    ) {
        let finest = (self.radius / 64.0).max(SHORTEST);
        let steps = |step: f64| (length / step).ceil().max(1.0) as usize;
        let mut n = steps((self.radius / 8.0).max(2.0 * SHORTEST));
        let arc = match way {
            Way::Line { .. } => false,
            Way::Arc { sweep, .. } => {
                // A tight arc turns the leading half in a short way.
                let turns = (sweep.abs() / (PI / 18.0)).ceil() as usize;
                n = n.max(turns.min((length / (2.0 * SHORTEST)) as usize));
                true
            }
        };
        let mut before = level(0.0);
        for k in 1..=n {
            let (t0, t1) = ((k - 1) as f64 / n as f64, k as f64 / n as f64);
            let now = level(t1);
            let most = if arc { level((t0 + t1) / 2.0) } else { WHOLE };
            if most < before.min(now) {
                piece(t0, t1, most);
            } else {
                halved(length, finest, [t0, t1], [before, now], level, piece);
            }
            before = now;
        }
    }
}

/// The stretch `t` with the levels `ends`, halved where they differ.
fn halved(
    length: f64,
    finest: f64,
    t: [f64; 2],
    ends: [usize; 2],
    level: &impl Fn(f64) -> usize,
    piece: &mut impl FnMut(f64, f64, usize),
) {
    if ends[0] == ends[1] || (t[1] - t[0]) * length <= 2.0 * finest {
        piece(t[0], t[1], ends[0].min(ends[1]));
        return;
    }
    let mid = (t[0] + t[1]) / 2.0;
    let at = level(mid);
    halved(length, finest, [t[0], mid], [ends[0], at], level, piece);
    halved(length, finest, [mid, t[1]], [at, ends[1]], level, piece);
}

#[cfg(test)]
#[path = "slot_feed_tests.rs"]
mod tests;
