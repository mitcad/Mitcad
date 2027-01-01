// SPDX-License-Identifier: MIT
//! Toolpaths: the tool tip's moves in the work coordinates (mm, mm/min),
//! independent of any controller. The post-processors turn them into
//! G-code; the checks and the simulation sample them.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::geom::{Contour, POS_EPS, Segment};

/// A point of the tool tip (mm).
pub type P3 = [f64; 3];

/// One move of the tool tip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Move {
    /// At the machine's rapid rate, through the air.
    Rapid { to: P3 },
    /// A straight cut at `feed` (mm/min).
    Line { to: P3, feed: f64 },
    /// An arc in the XY plane about `center`, a helix when Z changes;
    /// `to` equal to the start is a full turn.
    Arc {
        to: P3,
        center: [f64; 2],
        ccw: bool,
        feed: f64,
    },
}

impl Move {
    pub fn to(&self) -> P3 {
        match *self {
            Move::Rapid { to } | Move::Line { to, .. } | Move::Arc { to, .. } => to,
        }
    }
}

/// A toolpath: its moves from wherever the tool is when it starts; the
/// first move is a rapid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Toolpath {
    pub moves: Vec<Move>,
    /// Drilling cycles a post-processor may write as canned cycles in
    /// place of the moves they stand for (the moves stay, for the checks,
    /// the simulation and the controllers without cycles).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<DrillCycle>,
    /// Pauses after moves ([`Dwell`], H2a); written only when some, so
    /// that a toolpath without them keeps its fingerprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dwells: Vec<Dwell>,
}

/// Which canned drilling cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CycleKind {
    /// In one go (G81).
    Drill,
    /// Pecks, back out to the retract height after each (G83).
    Peck,
    /// Pecks, backing off a little after each to break the chip (G73).
    ChipBreak,
    /// In one go with a dwell at the bottom (G82, H2a): spot drilling,
    /// counterboring.
    Dwell,
    /// Tapping a right-hand thread (H2b): down at the spindle speed times
    /// the pitch, the spindle reversed at the bottom, back out at the same
    /// feed (G84; rigid on LinuxCNC: G33.1). Never written as the moves
    /// alone: without the spindle reversing they would break the tap. Nor
    /// with a live tool on a lathe, whose posts have no such cycle.
    Tap,
    /// Tapping a left-hand thread (G74; rigid on LinuxCNC: G33.1 with the
    /// spindle counter-clockwise).
    TapLeft,
    /// Reaming (H2c): in and out at the feed (G85).
    Ream,
    /// Boring with a dwell at the bottom, out at the feed (G89, H2c).
    BoreDwell,
    /// Boring with a rapid out, the spindle turning on (H2c): always
    /// written as its moves, never as G86, which would stop the spindle.
    BoreStop,
}

impl CycleKind {
    /// The G-code word.
    pub fn code(&self) -> &'static str {
        match self {
            CycleKind::Drill => "G81",
            CycleKind::Peck => "G83",
            CycleKind::ChipBreak => "G73",
            CycleKind::Dwell => "G82",
            CycleKind::Tap => "G84",
            CycleKind::TapLeft => "G74",
            CycleKind::Ream => "G85",
            CycleKind::BoreDwell => "G89",
            CycleKind::BoreStop => "G86",
        }
    }

    /// Whether it taps (H2b): a cycle the moves can never stand in for.
    pub fn taps(&self) -> bool {
        matches!(self, CycleKind::Tap | CycleKind::TapLeft)
    }

    /// Whether it is a reaming or boring cycle (H2c).
    pub fn bores(&self) -> bool {
        matches!(
            self,
            CycleKind::Ream | CycleKind::BoreDwell | CycleKind::BoreStop
        )
    }
}

/// Holes drilled the same way, standing for `moves[first..first + count]`
/// of the toolpath: from above the first hole at the `clearance` height
/// (where the move before them ends), each hole down from `retract` to
/// `bottom` at `feed`, in pecks of `peck` (zero: in one go), back up to
/// the clearance height between holes and after the last; or between two
/// holes straight across at the retract height, where the moves say so
/// (B1: the way was found clear).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrillCycle {
    pub first: usize,
    pub count: usize,
    pub kind: CycleKind,
    pub holes: Vec<[f64; 2]>,
    pub clearance: f64,
    pub retract: f64,
    pub bottom: f64,
    #[serde(default)]
    pub peck: f64,
    pub feed: f64,
    /// Seconds at the bottom ([`CycleKind::Dwell`]'s `P`, H2a); written
    /// only when not zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dwell: f64,
    /// A tapping cycle's pitch (mm per turn, H2b); zero for the others.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pitch: f64,
    /// A tapping cycle cut rigid, the feed locked to the spindle (H2b);
    /// else in a floating holder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rigid: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A pause of the tool where move `after` ends (H2a: a drill's dwell at
/// the bottom). Moves have no pause of their own: the dwells ride beside
/// them, and a post writes each after its move when it writes the moves
/// (a canned cycle that stands for them says it with its own word).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dwell {
    pub after: usize,
    pub seconds: f64,
}

impl Toolpath {
    /// The bounding box of the move end points and arcs: `(min, max)`.
    pub fn bounds(&self) -> Option<(P3, P3)> {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut grow = |p: P3| {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        };
        let mut at: Option<P3> = None;
        for m in &self.moves {
            if let (Move::Arc { .. }, Some(from)) = (m, at) {
                for p in move_points(from, m, 0.01) {
                    grow(p);
                }
            }
            grow(m.to());
            at = Some(m.to());
        }
        if min[0].is_finite() {
            Some((min, max))
        } else {
            None
        }
    }

    /// The length of the cutting moves (mm).
    pub fn cut_length(&self) -> f64 {
        let mut at: Option<P3> = None;
        let mut total = 0.0;
        for m in &self.moves {
            if let (Some(from), Move::Line { .. } | Move::Arc { .. }) = (at, m) {
                total += move_length(from, m);
            }
            at = Some(m.to());
        }
        total
    }

    /// The time the moves take at their feeds and `rapid` (mm/min), in
    /// minutes, without the controller's acceleration.
    pub fn duration(&self, rapid: f64) -> f64 {
        let mut at: Option<P3> = None;
        let mut total = 0.0;
        for m in &self.moves {
            if let Some(from) = at {
                let rate = match *m {
                    Move::Rapid { .. } => rapid,
                    Move::Line { feed, .. } | Move::Arc { feed, .. } => feed,
                };
                if rate > 0.0 {
                    total += move_length(from, m) / rate;
                }
            }
            at = Some(m.to());
        }
        total
    }
}

/// The controller a machine time is estimated for:
/// its acceleration (mm/s^2, per axis), the Z axis's own where it has one,
/// the most it may leave the path at a corner (the G64 P tolerance, mm) and
/// its rapid speed (mm/min).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub accel: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accel_z: Option<f64>,
    pub tolerance: f64,
    pub rapid: f64,
}

impl Motion {
    /// A machine's acceleration when none is given (mm/s^2): a small
    /// milling machine's.
    pub const ACCEL: f64 = 600.0;
    /// The corner tolerance when none is given (mm): the G64 P the
    /// LinuxCNC post writes.
    pub const TOLERANCE: f64 = 0.01;

    /// The defaults at a rapid rate (mm/min).
    pub fn at_rapid(rapid: f64) -> Motion {
        Motion {
            accel: Motion::ACCEL,
            accel_z: None,
            tolerance: Motion::TOLERANCE,
            rapid,
        }
    }
}

impl Toolpath {
    /// The time the moves take on a controller that slows down for corners
    /// and arcs (`motion`), in minutes: each move held to its feed (or the
    /// rapid), an arc to `sqrt(a_n r)`, each corner to `sqrt(a_n R)` for
    /// the blend arc its tolerance allows (radius `T cos(d/2) / (1 -
    /// cos(d/2))` for a turn `d`, at most what half of either move holds),
    /// the speed rising and falling at the acceleration between them. With
    /// `a_n` and the acceleration along arcs half the machine's, it times
    /// measured programs within 4 % of the LinuxCNC timing sim (machine
    /// time 30-40 % over [`Toolpath::duration`]'s).
    pub fn machine_duration(&self, motion: Motion) -> f64 {
        self.machine_move_times(motion).iter().sum::<f64>() / 60.0
    }

    /// Each move's share of [`Toolpath::machine_duration`], in seconds, one
    /// per move (the first, from a place not known, and moves of no length
    /// take 0).
    pub fn machine_move_times(&self, motion: Motion) -> Vec<f64> {
        let mut times = vec![0.0; self.moves.len()];
        let a = motion.accel.max(1e-6);
        let a_n = 0.5 * a;
        // The acceleration along a direction that goes up or down by `share`
        // of its length: the general one across, the Z axis's straight up or
        // down, between them on a slope.
        let along = |share: f64| match motion.accel_z {
            Some(z) if share != 0.0 => {
                let across = (1.0 - share * share).max(0.0) / (a * a);
                let z = z.max(1e-6);
                1.0 / (across + share * share / (z * z)).sqrt()
            }
            _ => a,
        };
        // Each move: its length, top speed (mm/s), acceleration along it and
        // its tangents (XY, unit) at the start and the end.
        struct Piece {
            index: usize,
            len: f64,
            v: f64,
            acc: f64,
            t0: [f64; 3],
            t1: [f64; 3],
        }
        let mut pieces: Vec<Piece> = Vec::new();
        let mut at: Option<P3> = None;
        for (index, m) in self.moves.iter().enumerate() {
            let Some(from) = at else {
                at = Some(m.to());
                continue;
            };
            let len = move_length(from, m);
            at = Some(m.to());
            if len < 1e-9 {
                continue;
            }
            match *m {
                Move::Rapid { to } | Move::Line { to, .. } => {
                    let rate = match *m {
                        Move::Line { feed, .. } => feed,
                        _ => motion.rapid,
                    };
                    let t = [
                        (to[0] - from[0]) / len,
                        (to[1] - from[1]) / len,
                        (to[2] - from[2]) / len,
                    ];
                    pieces.push(Piece {
                        index,
                        len,
                        v: (rate / 60.0).max(1e-6),
                        acc: along(t[2]),
                        t0: t,
                        t1: t,
                    });
                }
                Move::Arc {
                    to,
                    center,
                    ccw,
                    feed,
                } => {
                    let r = (from[0] - center[0]).hypot(from[1] - center[1]).max(1e-9);
                    let tan = |p: P3| {
                        let (dx, dy) = ((p[0] - center[0]) / r, (p[1] - center[1]) / r);
                        if ccw { [-dy, dx, 0.0] } else { [dy, -dx, 0.0] }
                    };
                    pieces.push(Piece {
                        index,
                        len,
                        v: (feed / 60.0).min((a_n * r).sqrt()).max(1e-6),
                        acc: 0.5 * along((to[2] - from[2]) / len),
                        t0: tan(from),
                        t1: tan(to),
                    });
                }
            }
        }
        let n = pieces.len();
        if n == 0 {
            return times;
        }
        // The speed at each joint: stopped at the ends, at most what the
        // corner allows.
        let mut vj = vec![0.0; n + 1];
        for i in 0..n - 1 {
            let (p, q) = (&pieces[i], &pieces[i + 1]);
            let dot = (p.t1[0] * q.t0[0] + p.t1[1] * q.t0[1] + p.t1[2] * q.t0[2]).clamp(-1.0, 1.0);
            let turn = dot.acos();
            let v = if turn < 1e-4 {
                f64::INFINITY
            } else if motion.tolerance <= 0.0 || turn > 170f64.to_radians() {
                0.0
            } else {
                let half = 0.5 * turn;
                let r = (motion.tolerance * half.cos() / (1.0 - half.cos()))
                    .min(0.5 * p.len.min(q.len) / half.tan());
                // The speed changes along the corner's middle.
                let change = [0, 1, 2].map(|k| q.t0[k] - p.t1[k]);
                let size = dist3(change, [0.0; 3]);
                (0.5 * along(change[2] / size) * r).sqrt()
            };
            vj[i + 1] = v.min(p.v).min(q.v);
        }
        for i in 0..n {
            let p = &pieces[i];
            vj[i + 1] = f64::min(vj[i + 1], (vj[i] * vj[i] + 2.0 * p.acc * p.len).sqrt());
        }
        for i in (0..n).rev() {
            let p = &pieces[i];
            vj[i] = f64::min(vj[i], (vj[i + 1] * vj[i + 1] + 2.0 * p.acc * p.len).sqrt());
        }
        for (i, p) in pieces.iter().enumerate() {
            let (v0, v1, vm, acc) = (vj[i], vj[i + 1], p.v, p.acc);
            let peak = ((2.0 * acc * p.len + v0 * v0 + v1 * v1) / 2.0).sqrt();
            times[p.index] = if peak <= vm {
                (2.0 * peak - v0 - v1) / acc
            } else {
                let d = (2.0 * vm * vm - v0 * v0 - v1 * v1) / (2.0 * acc);
                (2.0 * vm - v0 - v1) / acc + (p.len - d) / vm
            };
        }
        times
    }

    /// Slows the moves that go straight up or down at a feed meant for going
    /// across to `most` (mm/min), the machine's maximum Z feed: a lift, or
    /// the way down onto floor already cut. With `ramps` the sloping ones
    /// too, slowed until they go up or down at `most`. A move at one of the
    /// feeds `down`, which say how fast the tool goes down, stays as it is,
    /// for the machine check to tell. The path stays the same.
    pub fn hold_vertical(&mut self, most: f64, ramps: bool, down: &[f64]) {
        let mut at: Option<P3> = None;
        for m in &mut self.moves {
            let Some(from) = at.replace(m.to()) else {
                continue;
            };
            let vertical = vertical_feed(from, m);
            if vertical <= most {
                continue;
            }
            let straight = matches!(m, Move::Line { to, .. }
                if (to[0] - from[0]).hypot(to[1] - from[1]) < 1e-9);
            if let Move::Line { feed, .. } | Move::Arc { feed, .. } = m
                && (straight || ramps)
                && !down.contains(feed)
            {
                *feed = if straight {
                    most
                } else {
                    *feed * most / vertical
                };
            }
        }
    }
}

/// The sweep of an arc from `from` to `to` about `center` (radians,
/// positive counter-clockwise); a whole turn when they meet.
pub fn arc_sweep(from: [f64; 2], to: [f64; 2], center: [f64; 2], ccw: bool) -> f64 {
    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
    let a1 = (to[1] - center[1]).atan2(to[0] - center[0]);
    let mut d = a1 - a0;
    if ccw {
        while d <= 1e-12 {
            d += TAU;
        }
        while d > TAU + 1e-12 {
            d -= TAU;
        }
    } else {
        while d >= -1e-12 {
            d -= TAU;
        }
        while d < -TAU - 1e-12 {
            d += TAU;
        }
    }
    d
}

/// The shortest chord (mm) of an outline's arc that is cut as an arc. A
/// shorter one (an offset's arc about a vertex of a finely tessellated
/// curve, a piece left where a loop is split) is cut as the line between
/// its ends, at most half the chord off the arc: written as an arc, its
/// end could round to its start at the program's digits, which a
/// controller runs as a whole turn.
pub(crate) const MIN_ARC_CHORD: f64 = 0.01;

/// Whether an outline's arc from `from` to `to` about `center` is cut as
/// an arc ([`MIN_ARC_CHORD`]); an arc of more than half a turn always is.
pub(crate) fn cut_as_arc(from: [f64; 2], to: [f64; 2], center: [f64; 2], ccw: bool) -> bool {
    (from[0] - to[0]).hypot(from[1] - to[1]) >= MIN_ARC_CHORD
        || arc_sweep(from, to, center, ccw).abs() > PI
}

/// The length of a move from `from`.
pub fn move_length(from: P3, m: &Move) -> f64 {
    match *m {
        Move::Rapid { to } | Move::Line { to, .. } => dist3(from, to),
        Move::Arc {
            to, center, ccw, ..
        } => {
            let r = (from[0] - center[0]).hypot(from[1] - center[1]);
            let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw).abs();
            (r * sweep).hypot(to[2] - from[2])
        }
    }
}

/// How fast a cutting move from `from` goes up or down (mm/min): of its feed
/// the share its height is of its length ([`move_length`]), on a ramp or a
/// helix too; 0 for a rapid and a move of no length.
pub fn vertical_feed(from: P3, m: &Move) -> f64 {
    let (Move::Line { to, feed } | Move::Arc { to, feed, .. }) = *m else {
        return 0.0;
    };
    let length = move_length(from, m);
    if length < 1e-9 {
        0.0
    } else {
        feed * (to[2] - from[2]).abs() / length
    }
}

pub fn dist3(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Points along a move from `from` (its end included, its start not),
/// arcs within `tolerance` (mm) of the true arc.
pub fn move_points(from: P3, m: &Move, tolerance: f64) -> Vec<P3> {
    match *m {
        Move::Rapid { to } | Move::Line { to, .. } => vec![to],
        Move::Arc {
            to, center, ccw, ..
        } => {
            let r = (from[0] - center[0]).hypot(from[1] - center[1]);
            let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw);
            let tol = tolerance.max(1e-6).min(r);
            // The chord of a step of angle t sags r (1 - cos(t / 2)).
            let step = if r > 0.0 {
                2.0 * (1.0 - tol / r).clamp(-1.0, 1.0).acos()
            } else {
                TAU
            };
            let n = ((sweep.abs() / step.max(1e-3)).ceil() as usize).max(1);
            let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
            (1..=n)
                .map(|i| {
                    if i == n {
                        return to;
                    }
                    let t = i as f64 / n as f64;
                    let a = a0 + sweep * t;
                    [
                        center[0] + r * a.cos(),
                        center[1] + r * a.sin(),
                        from[2] + (to[2] - from[2]) * t,
                    ]
                })
                .collect()
        }
    }
}

/// Builds a toolpath, leaving out moves that go nowhere.
#[derive(Clone, Debug, Default)]
pub struct PathBuilder {
    moves: Vec<Move>,
    at: Option<P3>,
}

impl PathBuilder {
    pub fn new() -> Self {
        PathBuilder::default()
    }

    /// A builder whose tool is already at `at` (the moves before are
    /// someone else's).
    pub(crate) fn starting_at(at: P3) -> Self {
        PathBuilder {
            moves: Vec::new(),
            at: Some(at),
        }
    }

    /// The moves so far.
    pub(crate) fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// Where the tool is after the last move.
    pub fn at(&self) -> Option<P3> {
        self.at
    }

    fn here(&self, to: P3) -> bool {
        self.at.is_some_and(|a| dist3(a, to) <= POS_EPS)
    }

    pub fn rapid(&mut self, to: P3) {
        if !self.here(to) {
            self.moves.push(Move::Rapid { to });
            self.at = Some(to);
        }
    }

    pub fn line(&mut self, to: P3, feed: f64) {
        if !self.here(to) {
            self.moves.push(Move::Line { to, feed });
            self.at = Some(to);
        }
    }

    pub fn arc(&mut self, to: P3, center: [f64; 2], ccw: bool, feed: f64) {
        self.moves.push(Move::Arc {
            to,
            center,
            ccw,
            feed,
        });
        self.at = Some(to);
    }

    /// The move `m` as it is, from where the tool is.
    pub(crate) fn go(&mut self, m: &Move) {
        match *m {
            Move::Rapid { to } => self.rapid(to),
            Move::Line { to, feed } => self.line(to, feed),
            Move::Arc {
                to,
                center,
                ccw,
                feed,
            } => self.arc(to, center, ccw, feed),
        }
    }

    /// Goes up to `z` where it is, then across to `xy` there: the way
    /// between two cuts.
    pub fn retract_to(&mut self, xy: [f64; 2], z: f64) {
        if let Some(at) = self.at
            && at[2] < z
        {
            self.rapid([at[0], at[1], z]);
        }
        self.rapid([xy[0], xy[1], z]);
    }

    /// Cuts along `contour` at height `z` from its first vertex (where
    /// the tool must be), round to the first vertex again when closed.
    pub fn follow(&mut self, contour: &Contour, z: f64, feed: f64) {
        for s in contour.segments() {
            self.segment(&s, [s.end[0], s.end[1], z], feed);
        }
    }

    /// Cuts along an outline's segment from its start (where the tool
    /// is) to `to`, its end at the height `to[2]`: an arc as an arc,
    /// unless its chord is shorter than [`MIN_ARC_CHORD`], when the line
    /// between its ends stands for it.
    pub(crate) fn segment(&mut self, s: &Segment, to: P3, feed: f64) {
        match s.arc {
            Some((center, ccw)) if cut_as_arc(s.start, s.end, center, ccw) => {
                self.arc(to, center, ccw, feed)
            }
            _ => self.line(to, feed),
        }
    }

    /// How many moves it has so far.
    pub fn len(&self) -> usize {
        self.moves.len()
    }

    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }

    pub fn finish(self) -> Toolpath {
        Toolpath {
            dwells: Vec::new(),
            moves: self.moves,
            cycles: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Motion, Move, Toolpath};

    #[test]
    fn machine_duration_counts_the_speeding_up_and_the_corners() {
        let m = Motion {
            accel: 600.0,
            accel_z: None,
            tolerance: 0.01,
            rapid: 12000.0,
        };
        // 100 mm at 60 mm/s from rest to rest: 100/60 s and 0.1 s lost to
        // speeding up and slowing down (60/600 s each way, half the time).
        let line = Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [0.0, 0.0, 0.0],
                },
                Move::Line {
                    to: [100.0, 0.0, 0.0],
                    feed: 3600.0,
                },
            ],
            ..Default::default()
        };
        let t = line.machine_duration(m) * 60.0;
        assert!((t - (100.0 / 60.0 + 0.1)).abs() < 1e-9, "{t}");
        // A square corner costs more than going straight on.
        let corner = Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [0.0, 0.0, 0.0],
                },
                Move::Line {
                    to: [50.0, 0.0, 0.0],
                    feed: 3600.0,
                },
                Move::Line {
                    to: [50.0, 50.0, 0.0],
                    feed: 3600.0,
                },
            ],
            ..Default::default()
        };
        assert!(corner.machine_duration(m) * 60.0 > t + 0.05);
        assert!(corner.machine_duration(m) > corner.duration(12000.0));
        // A Z axis that speeds up slower: a short way down takes longer, from
        // rest to rest without reaching its feed; one across takes the same.
        let slow = Motion {
            accel_z: Some(100.0),
            ..m
        };
        let down = Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [0.0, 0.0, 0.0],
                },
                Move::Line {
                    to: [0.0, 0.0, -2.0],
                    feed: 3600.0,
                },
            ],
            ..Default::default()
        };
        for (motion, accel) in [(m, 600.0_f64), (slow, 100.0)] {
            let t = down.machine_duration(motion) * 60.0;
            assert!((t - 2.0 * (2.0 / accel).sqrt()).abs() < 1e-9, "{t}");
        }
        assert_eq!(corner.machine_duration(slow), corner.machine_duration(m));
    }

    use super::*;

    #[test]
    fn arc_points_stay_within_the_tolerance() {
        let m = Move::Arc {
            to: [-10.0, 0.0, -2.0],
            center: [0.0, 0.0],
            ccw: true,
            feed: 1.0,
        };
        let pts = move_points([10.0, 0.0, 0.0], &m, 0.01);
        assert!(pts.len() > 10);
        let mut prev = [10.0, 0.0, 0.0];
        for p in &pts {
            let mid = [(prev[0] + p[0]) / 2.0, (prev[1] + p[1]) / 2.0];
            assert!(10.0 - mid[0].hypot(mid[1]) <= 0.01 + 1e-9);
            assert!(p[1] >= -1e-9);
            prev = *p;
        }
        assert_eq!(*pts.last().unwrap(), [-10.0, 0.0, -2.0]);
    }
}
