// SPDX-License-Identifier: MIT
//! The map between a Swept Flange and the blank it is formed from
//! (mitcad#6670).
//!
//! A place on the flange is a station of the path (a run and the fraction
//! `u` along it) and the developed distance `s` from the path along the
//! section. On the blank it lies on the station's *ruling*, a straight line
//! from the path outwards, at the distance `v` from the path.
//!
//! **Beside a straight run** the ruling stands square to the path and
//! `v = s`: the section's lines at their length, its arcs at the
//! longitudinal K-factor.
//!
//! **Where the path turns** by `T` (positive about a centre on the flange's
//! side) the formed flange has another area than the ring of the blank
//! beside the path, so the sheet stretches or shrinks. The sheet keeps its
//! thickness, so it keeps the area of its neutral surface, as the blank of a
//! drawn cup does. With `a(s)` the distance of that surface outwards from
//! the path, the K-factor through the thickness from the side facing the
//! turn's axis being the transverse one, and `m(s)` the integral of `a` from
//! 0 to `s`, the formed area up to `s` is
//!
//! `L s - T m(s)`, `L` the path's length over the turn.
//!
//! The rulings of an arc run to one centre. Between two straight runs that
//! centre lies farther from the path than the arc's own ([`SweptSpread`]),
//! so that they do not meet within a flange wider than the arc's radius: the
//! turn is laid flat over the arc and a part of both runs. With `r` the
//! path's distance from the centre, the blank's area up to `v` is, by the
//! turn's fraction `q`, `|T| r v - T v^2 / 2`. `v = s` there would give
//!
//! `E(s) = X s + T (s^2 / 2 - m(s))`
//!
//! too little area over the whole turn, `X` the path's length less the
//! integral of `r` over the turn. `E` is shared over the turn by a weight
//! `g(q)` of mean 1: `6 q (1 - q)` between two runs, so that the blank meets
//! theirs without a step; half that parabola where the path ends at one
//! side of the turn, and 1 where it ends at both. So for every `s` the
//! blank's area over a turn is exactly the formed one's.

use mitcad_vec3::{Vec3, add as add3, dot as dot3, scale as scale3, sub as sub3};

use super::*;
use crate::sheet::BoundedCurve2Ext;
use crate::sketch::geometry::{Curve2, P2, add, cross, dist, dot, norm, scale, sub};

/// A station this far (mm) past a run's end still lies on it.
const PAST: f64 = 1e-7;
/// A body's point this far (mm) past a run's end is taken at that end: its
/// caller sees how far off the flange it lies.
const PAST_BODY: f64 = 1e-3;
/// The steps a turn is measured with.
const STEPS: usize = 1024;
/// The part of a straight run between those its turns are laid flat over
/// ([`SweptMap::parts`]).
const STRAIGHT: u32 = 1;

/// The points and weights of Gauss' rule of five on [-1, 1].
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
    (0.906_179_845_938_664, 0.236_926_885_056_189_08),
];

/// The integral of `f` from `a` to `b`, in `n` equal parts.
fn integral(a: f64, b: f64, n: usize, f: &dyn Fn(f64) -> f64) -> f64 {
    let h = (b - a) / n as f64;
    (0..n)
        .map(|i| {
            let middle = a + (i as f64 + 0.5) * h;
            GAUSS
                .iter()
                .map(|(x, w)| w * f(middle + 0.5 * h * x))
                .sum::<f64>()
        })
        .sum::<f64>()
        * h
        / 2.0
}

/// `v` turned counter-clockwise by `angle`.
fn turned(v: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [c * v[0] - s * v[1], s * v[0] + c * v[1]]
}

/// The path's length over a turn by `turn` (without its sign) laid flat
/// about a centre `radius` from its straight runs and reaching `lead` along
/// each, the arc itself of the radius `arc`, less the integral of the path's
/// distance from that centre over the turn ([`SweptSpread::excess`]).
pub(super) fn excess(turn: f64, arc: f64, radius: f64, lead: f64) -> f64 {
    if lead <= 0.0 {
        return 0.0;
    }
    let reach = turn / 2.0 - (lead / radius).atan();
    let apart = (radius - arc) / (turn / 2.0).cos();
    let round = 2.0
        * integral(0.0, reach, 16, &|d| {
            (arc * arc - (apart * d.sin()).powi(2)).max(0.0).sqrt()
        });
    let over = 2.0 * radius * (lead / radius).asinh() + 2.0 * apart * reach.sin() + round;
    2.0 * lead + arc * turn - over
}

#[derive(Debug, Clone)]
struct Run {
    curve: Curve2,
    first: f64,
    last: f64,
    straight: bool,
    /// Its length (mm).
    length: f64,
    turn: f64,
    continued: [bool; 2],
    /// An arc's own centre and radius.
    arc: Option<(P2, f64)>,
    spread: Option<SweptSpread>,
}

/// Where a line across the blank leaves the path, and the area it sweeps.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ruling {
    pub(super) from: P2,
    /// The unit direction outwards.
    pub(super) out: P2,
    /// The blank's area up to `v` per step along the path: `near v + widens
    /// v^2 / 2`.
    near: f64,
    widens: f64,
    /// The area added per step: `spread s + turned (s^2 / 2 - m(s))`.
    spread: f64,
    turned: f64,
}

/// A turn whose blank cannot be formed into the flange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    /// About a centre on the flange's side: its lines across meet.
    Stretched,
    /// About one on the face's side: no blank is small enough.
    Shrunk,
}

/// What forming does at a turn of the path.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Forming {
    pub(crate) run: usize,
    /// As [`SweptRun::turn`].
    pub(crate) turn: f64,
    pub(crate) inside: f64,
    /// The area of the formed neutral surface over the turn, and the
    /// blank's there, measured on its outline.
    pub(crate) formed_area: f64,
    pub(crate) blank_area: f64,
    /// The free edge's length over the turn, formed and on the blank.
    pub(crate) formed_edge: f64,
    pub(crate) blank_edge: f64,
}

impl Forming {
    /// How far the free edge is stretched (a fraction; negative: shrunk).
    pub(crate) fn strain(&self) -> f64 {
        self.formed_edge / self.blank_edge - 1.0
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SweptMap {
    chart: SweptEmbedding,
    runs: Vec<Run>,
    /// `m` where each piece starts, for a centre on the face's side and on
    /// the flange's.
    moments: [Vec<f64>; 2],
}

impl SweptMap {
    pub(crate) fn new(chart: &SweptEmbedding) -> Result<Self, String> {
        let runs = chart
            .runs
            .iter()
            .map(|run| {
                let curve = run.curve.support()?;
                let (first, last) = (run.curve.range.first, run.curve.range.last);
                let straight = matches!(curve, Curve2::Line { .. });
                let arc = match &curve {
                    Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
                        Some((*center, *radius))
                    }
                    _ => None,
                };
                let length = integral(0.0, 1.0, if straight { 1 } else { 64 }, &|u| {
                    norm(curve.eval(first + u * (last - first))[1]) * (last - first).abs()
                });
                Ok(Run {
                    curve,
                    first,
                    last,
                    straight,
                    length,
                    turn: run.turn,
                    continued: run.continued,
                    arc,
                    spread: run.spread.clone(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut map = Self {
            chart: chart.clone(),
            runs,
            moments: [Vec::new(), Vec::new()],
        };
        for outward in [false, true] {
            let mut total = 0.0;
            let mut starts = Vec::with_capacity(chart.pieces.len());
            for piece in &chart.pieces {
                starts.push(total);
                total += map.piece_moment(piece, 1.0, outward);
            }
            map.moments[usize::from(outward)] = starts;
        }
        Ok(map)
    }

    pub(crate) fn width(&self) -> f64 {
        self.chart.width()
    }

    // The section.

    /// The piece at the developed distance `s` and the fraction along it.
    fn piece_at(&self, s: f64) -> Option<(usize, f64)> {
        let pieces = &self.chart.pieces;
        let i = pieces
            .iter()
            .position(|p| s <= p.to)
            .or_else(|| pieces.len().checked_sub(1))?;
        let span = pieces[i].to - pieces[i].from;
        let f = if span <= 0.0 {
            0.0
        } else {
            (s - pieces[i].from) / span
        };
        Some((i, f))
    }

    /// The section's point on the front at `s`, its direction there and the
    /// normal towards the back.
    pub(super) fn section(&self, s: f64) -> Option<[P2; 3]> {
        let (i, f) = self.piece_at(s)?;
        let (q, t) = self.chart.pieces[i].at(f);
        Some([q, t, [-t[1], t[0]]])
    }

    /// How deep behind the front the neutral line of a turn lies, the
    /// normal towards the back having the outward part `n`, about a centre
    /// on the flange's side (`outward`) or on the face's.
    fn neutral_depth(&self, n: f64, outward: bool) -> f64 {
        let k = self.chart.transverse_k_factor;
        let t = self.chart.thickness;
        // The back faces the axis where its normal points to it.
        if (n > 0.0) == outward {
            (1.0 - k) * t
        } else {
            k * t
        }
    }

    /// `a(s)`: how far outwards from the path a turn's neutral line lies.
    pub(super) fn lateral(&self, s: f64, outward: bool) -> f64 {
        self.section(s).map_or(0.0, |[q, _, n]| {
            q[0] + n[0] * self.neutral_depth(n[0], outward)
        })
    }

    /// The integral of `a` over the first `f` of a piece.
    fn piece_moment(&self, piece: &RolledPiece, f: f64, outward: bool) -> f64 {
        let length = piece.to - piece.from;
        let Some(centre) = piece.centre else {
            let (q, t) = piece.at(0.0);
            let n = -t[1];
            let off = n * self.neutral_depth(n, outward);
            return length * ((q[0] + off) * f + t[0] * length * f * f / 2.0);
        };
        let from = sub(piece.start, centre);
        let (radius, start) = (norm(from), from[1].atan2(from[0]));
        let way = if piece.sweep < 0.0 { -1.0 } else { 1.0 };
        // Divided where the normal turns from one side to the other.
        let (lo, hi) = (
            start.min(start + f * piece.sweep),
            start.max(start + f * piece.sweep),
        );
        let mut at = vec![lo];
        let half = std::f64::consts::FRAC_PI_2;
        let mut k = ((lo - half) / std::f64::consts::PI).ceil();
        while half + k * std::f64::consts::PI < hi {
            at.push(half + k * std::f64::consts::PI);
            k += 1.0;
        }
        at.push(hi);
        let total: f64 = at
            .windows(2)
            .map(|w| {
                let n = -way * (0.5 * (w[0] + w[1])).cos();
                let r = radius - way * self.neutral_depth(n, outward);
                centre[0] * (w[1] - w[0]) + r * (w[1].sin() - w[0].sin())
            })
            .sum();
        length * total / piece.sweep.abs()
    }

    /// `m(s)`, the integral of [`Self::lateral`] from 0 to `s`.
    pub(super) fn moment(&self, s: f64, outward: bool) -> f64 {
        self.piece_at(s).map_or(0.0, |(i, f)| {
            self.moments[usize::from(outward)][i]
                + self.piece_moment(&self.chart.pieces[i], f, outward)
        })
    }

    // The path.

    /// The path's point and unit direction at `u` along a run, and its
    /// curvature there, positive about a centre on the flange's side.
    fn on_path(&self, run: usize, u: f64) -> (P2, P2, f64) {
        let r = &self.runs[run];
        let [p, d1, d2] = r.curve.eval(r.first + u * (r.last - r.first));
        let way = if r.last < r.first { -1.0 } else { 1.0 };
        let speed = norm(d1).max(1e-300);
        (
            p,
            scale(d1, way / speed),
            -way * cross(d1, d2) / speed.powi(3),
        )
    }

    /// The weight of the added area at the fraction `q` of a turn.
    fn weight(q: f64, continued: [bool; 2]) -> f64 {
        match continued {
            [true, true] => 6.0 * q * (1.0 - q),
            [true, false] => 1.5 * q * (2.0 - q),
            [false, true] => 1.5 * (1.0 - q * q),
            [false, false] => 1.0,
        }
    }

    /// The fraction of an arc's turn at which a ruling through `p` lies
    /// (below 0 and above 1 outside it).
    fn fraction(&self, run: usize, p: P2) -> Option<f64> {
        let (r, z) = (&self.runs[run], self.runs[run].spread.as_ref()?);
        let e = sub(p, z.centre);
        let mut angle = -r.turn.signum() * cross(z.start, e).atan2(dot(z.start, e));
        // An arc past half a turn goes on beyond 180 degrees.
        if angle < r.turn.abs() / 2.0 - std::f64::consts::PI {
            angle += std::f64::consts::TAU;
        }
        Some(angle / r.turn.abs())
    }

    /// The ruling through the path's point `p` in an arc's turn.
    fn arc_ruling(&self, run: usize, p: P2) -> Option<Ruling> {
        let r = &self.runs[run];
        let z = r.spread.as_ref()?;
        let e = sub(p, z.centre);
        let distance = norm(e);
        let q = self.fraction(run, p)?.clamp(0.0, 1.0);
        let g = Self::weight(q, r.continued);
        Some(Ruling {
            from: p,
            out: scale(e, -r.turn.signum() / distance),
            near: distance * r.turn.abs(),
            widens: -r.turn,
            spread: g * z.excess,
            turned: g * r.turn,
        })
    }

    /// How much of a straight run the turns before and after it take.
    fn leads(&self, run: usize) -> [f64; 2] {
        let lead = |i: Option<usize>| {
            i.and_then(|i| self.runs.get(i))
                .and_then(|r| r.spread.as_ref())
                .map_or(0.0, |z| z.lead)
        };
        [lead(run.checked_sub(1)), lead(Some(run + 1))]
    }

    pub(super) fn ruling(&self, run: usize, u: f64) -> Ruling {
        let r = &self.runs[run];
        let (from, along, curvature) = self.on_path(run, u);
        let straight = Ruling {
            from,
            out: [along[1], -along[0]],
            near: 1.0,
            widens: 0.0,
            spread: 0.0,
            turned: 0.0,
        };
        if r.straight {
            let x = u * r.length;
            let [before, after] = self.leads(run);
            let turn = if x < before {
                Some(run - 1)
            } else if x > r.length - after {
                Some(run + 1)
            } else {
                None
            };
            return turn
                .and_then(|i| self.arc_ruling(i, from))
                .unwrap_or(straight);
        }
        if let Some(ruling) = self.arc_ruling(run, from) {
            return ruling;
        }
        if r.turn == 0.0 {
            return straight;
        }
        // Any other curve, by its length: its rulings square to it.
        let start = self.on_path(run, 0.0).1;
        let mut angle = -r.turn.signum() * cross(start, along).atan2(dot(start, along));
        if angle < r.turn.abs() / 2.0 - std::f64::consts::PI {
            angle += std::f64::consts::TAU;
        }
        let q = (angle / r.turn.abs()).clamp(0.0, 1.0);
        Ruling {
            widens: -curvature,
            turned: Self::weight(q, r.continued) * curvature,
            ..straight
        }
    }

    /// The path's station at the fraction `q` of an arc's turn.
    fn turn_station(&self, run: usize, q: f64) -> Option<(usize, f64)> {
        let r = &self.runs[run];
        let z = r.spread.as_ref()?;
        let (centre, arc) = r.arc?;
        let whole = r.turn.abs();
        let lead_angle = (z.lead / z.radius).atan();
        if z.lead > 0.0 && q * whole < lead_angle {
            let before = &self.runs[run - 1];
            let x = before.length - z.lead + z.radius * (q * whole).tan();
            return Some((run - 1, (x / before.length).clamp(0.0, 1.0)));
        }
        if z.lead > 0.0 && (1.0 - q) * whole < lead_angle {
            let after = &self.runs[run + 1];
            let x = z.lead - z.radius * ((1.0 - q) * whole).tan();
            return Some((run + 1, (x / after.length).clamp(0.0, 1.0)));
        }
        let e = turned(z.start, -r.turn.signum() * q * whole);
        let apart = sub(z.centre, centre);
        // Where the line from the turn's centre leaves the arc's circle.
        let b = dot(apart, e);
        let distance = -b + (b * b - dot(apart, apart) + arc * arc).max(0.0).sqrt();
        let p = sub(add(z.centre, scale(e, distance)), centre);
        let p0 = sub(self.on_path(run, 0.0).0, centre);
        let mut angle = -r.turn.signum() * cross(p0, p).atan2(dot(p0, p));
        if angle < whole / 2.0 - std::f64::consts::PI {
            angle += std::f64::consts::TAU;
        }
        Some((run, (angle / whole).clamp(0.0, 1.0)))
    }

    /// `n + 1` stations over the turn `run`.
    fn turn_stations(&self, run: usize, n: usize) -> Vec<(usize, f64)> {
        (0..=n)
            .filter_map(|i| {
                let q = i as f64 / n as f64;
                if self.runs[run].spread.is_some() {
                    self.turn_station(run, q)
                } else {
                    Some((run, q))
                }
            })
            .collect()
    }

    // Between the two.

    /// The area of a ruling's strip up to `s`, and its derivative.
    fn area(&self, r: &Ruling, s: f64) -> (f64, f64) {
        let outward = r.widens < 0.0;
        let (m, a) = if r.turned == 0.0 {
            (0.0, 0.0)
        } else {
            (self.moment(s, outward), self.lateral(s, outward))
        };
        (
            r.near * s + r.widens * s * s / 2.0 + r.spread * s + r.turned * (s * s / 2.0 - m),
            r.near + r.widens * s + r.spread + r.turned * (s - a),
        )
    }

    /// `v` of `s` on a ruling; None where the strip has no such area.
    pub(super) fn flat(&self, r: &Ruling, s: f64) -> Option<f64> {
        if r.widens == 0.0 && r.turned == 0.0 && r.spread == 0.0 {
            return Some(s);
        }
        let area = self.area(r, s).0;
        let root = r.near * r.near + 2.0 * r.widens * area;
        (root > 0.0).then(|| 2.0 * area / (r.near + root.sqrt()))
    }

    /// `s` of `v` on a ruling, within the section.
    fn formed(&self, r: &Ruling, v: f64) -> f64 {
        let width = self.width();
        if r.widens == 0.0 && r.turned == 0.0 && r.spread == 0.0 {
            return v.clamp(0.0, width);
        }
        let area = r.near * v + r.widens * v * v / 2.0;
        let (mut lo, mut hi) = (0.0, width);
        if area <= 0.0 {
            return lo;
        }
        if area >= self.area(r, hi).0 {
            return hi;
        }
        let mut s = v.clamp(lo, hi);
        for _ in 0..80 {
            let (at, slope) = self.area(r, s);
            if at < area {
                lo = s;
            } else {
                hi = s;
            }
            let newton = s + (area - at) / slope;
            let next = if newton > lo && newton < hi {
                newton
            } else {
                0.5 * (lo + hi)
            };
            let done = (next - s).abs() <= 1e-13 * width.max(1.0);
            s = next;
            if done {
                break;
            }
        }
        s
    }

    /// The station and ruling a chart point lies on, and how far from the
    /// path; None beside no part of the path.
    fn on_blank(&self, p: P2) -> Option<(usize, f64, Ruling, f64)> {
        let mut best: Option<(usize, f64, Ruling, f64)> = None;
        for run in 0..self.runs.len() {
            let r = &self.runs[run];
            let station = if r.straight {
                let (from, along, _) = self.on_path(run, 0.0);
                let x = dot(sub(p, from), along);
                let [before, after] = self.leads(run);
                (x >= before - PAST && x <= r.length - after + PAST)
                    .then(|| (run, (x / r.length).clamp(0.0, 1.0)))
            } else if let Some(z) = &r.spread {
                let past = PAST / (z.radius * r.turn.abs()).max(PAST);
                self.fraction(run, p)
                    .filter(|q| *q >= -past && *q <= 1.0 + past)
                    .and_then(|q| self.turn_station(run, q.clamp(0.0, 1.0)))
            } else {
                self.foot(run, p, PAST).map(|u| (run, u))
            };
            let Some((run, u)) = station else {
                continue;
            };
            let ruling = self.ruling(run, u);
            let v = dot(sub(p, ruling.from), ruling.out);
            let off = dist(p, add(ruling.from, scale(ruling.out, v)));
            if v < -PAST || off > 1e-6 {
                continue;
            }
            if best.as_ref().is_none_or(|b| v < b.3) {
                best = Some((run, u, ruling, v));
            }
        }
        best
    }

    /// The fraction along a curved run whose normal holds `p`, within `past`.
    fn foot(&self, run: usize, p: P2, past: f64) -> Option<f64> {
        let r = &self.runs[run];
        let u_of = |t: f64| (t - r.first) / (r.last - r.first);
        let n = 64;
        let nearest = (0..=n).map(|i| i as f64 / f64::from(n)).min_by(|a, b| {
            dist(self.on_path(run, *a).0, p).total_cmp(&dist(self.on_path(run, *b).0, p))
        })?;
        let (t, _) = r
            .curve
            .closest_near(p, r.first + nearest * (r.last - r.first));
        let u = u_of(t).clamp(0.0, 1.0);
        let (from, along, _) = self.on_path(run, u);
        (dot(sub(p, from), along).abs() <= past).then_some(u)
    }

    // In the model.

    fn back(&self) -> Vec3 {
        scale3(
            self.chart.front_frame.normal(),
            self.chart.front_to_back_sign.sign(),
        )
    }

    /// A direction of the face's plane in the model.
    pub(super) fn in_plane(&self, v: P2) -> Vec3 {
        let f = &self.chart.front_frame;
        add3(scale3(f.x_axis, v[0]), scale3(f.y_axis, v[1]))
    }

    /// The flange's front at a station: its point, the path's direction, the
    /// section's direction and the direction towards the back.
    pub(super) fn frame(&self, run: usize, u: f64, s: f64) -> Option<[Vec3; 4]> {
        let [q, t, n] = self.section(s)?;
        let (from, along, _) = self.on_path(run, u);
        let out = self.in_plane([along[1], -along[0]]);
        let back = self.back();
        let place = |v: P2| add3(scale3(out, v[0]), scale3(back, v[1]));
        let point = add3(self.chart.front_frame.point(from), place(q));
        Some([point, self.in_plane(along), place(t), place(n)])
    }

    /// The model point of a chart point `depth` behind the front.
    pub(crate) fn point(&self, p: P2, depth: f64) -> Option<Vec3> {
        let (run, u, ruling, v) = self.on_blank(p)?;
        let [point, _, _, back] = self.frame(run, u, self.formed(&ruling, v))?;
        Some(add3(point, scale3(back, depth)))
    }

    /// At a chart point: the front's point, the directions the chart's x
    /// and y run there and the direction towards the back.
    pub(crate) fn tangent(&self, p: P2) -> Option<[Vec3; 4]> {
        let (run, u, ruling, v) = self.on_blank(p)?;
        let [point, along, across, back] = self.frame(run, u, self.formed(&ruling, v))?;
        let out = ruling.out;
        let forward = [-out[1], out[0]];
        let axis = |k: usize| add3(scale3(along, forward[k]), scale3(across, out[k]));
        Some([point, axis(0), axis(1), back])
    }

    /// The chart point and the depth behind the front of a model point; None
    /// beside no part of the path.
    pub(crate) fn coordinates(&self, x: Vec3) -> Option<(P2, f64)> {
        let (run, u, s, depth) = self.nearest(x)?;
        let ruling = self.ruling(run, u);
        let v = self.flat(&ruling, s)?;
        Some((add(ruling.from, scale(ruling.out, v)), depth))
    }

    /// Where a model point lies on the formed flange: the nearest run and
    /// the fraction along it, the developed distance from the path and the
    /// depth behind the front.
    fn nearest(&self, x: Vec3) -> Option<(usize, f64, f64, f64)> {
        let f = &self.chart.front_frame;
        let d = sub3(x, f.origin);
        let p = [dot3(d, f.x_axis), dot3(d, f.y_axis)];
        let b = dot3(d, self.back());
        // The nearest of the runs' sections.
        let mut best: Option<(f64, usize, f64, f64, f64)> = None;
        for run in 0..self.runs.len() {
            let r = &self.runs[run];
            let u = if r.straight {
                let (from, along, _) = self.on_path(run, 0.0);
                let x = dot(sub(p, from), along);
                (x >= -PAST_BODY && x <= r.length + PAST_BODY)
                    .then(|| (x / r.length).clamp(0.0, 1.0))
            } else if let Some((centre, radius)) = r.arc {
                let (p0, e) = (sub(self.on_path(run, 0.0).0, centre), sub(p, centre));
                let mut angle = -r.turn.signum() * cross(p0, e).atan2(dot(p0, e));
                if angle < r.turn.abs() / 2.0 - std::f64::consts::PI {
                    angle += std::f64::consts::TAU;
                }
                let past = PAST_BODY / radius;
                (angle >= -past && angle <= r.turn.abs() + past)
                    .then(|| (angle / r.turn.abs()).clamp(0.0, 1.0))
            } else {
                self.foot(run, p, PAST_BODY)
            };
            let Some(u) = u else {
                continue;
            };
            let (from, along, _) = self.on_path(run, u);
            let q = [dot(sub(p, from), [along[1], -along[0]]), b];
            for piece in &self.chart.pieces {
                let at = piece.nearest(q);
                let (foot, t) = piece.at(at);
                let off = sub(q, foot);
                let depth = -off[0] * t[1] + off[1] * t[0];
                let s = piece.from + at * (piece.to - piece.from);
                if best.is_none_or(|(b, ..)| norm(off) < b) {
                    best = Some((norm(off), run, u, s, depth));
                }
            }
        }
        best.map(|(_, run, u, s, depth)| (run, u, s, depth))
    }

    // The blank.

    /// The chart point at `s` on the ruling at a station.
    pub(crate) fn blank_point(&self, run: usize, u: f64, s: f64) -> P2 {
        let r = self.ruling(run, u);
        let v = self.flat(&r, s).unwrap_or(f64::NAN);
        add(r.from, scale(r.out, v))
    }

    /// Why the blank cannot be formed into the flange, if it cannot: at
    /// every step over every turn the blank's strip holds the area, with a
    /// twentieth of its way to the turn's centre left, and its lines along
    /// the flange keep their order.
    pub(super) fn fault(&self) -> Option<Fault> {
        const N: usize = 32;
        let width = self.width();
        for (run, r) in self.runs.iter().enumerate() {
            if r.turn == 0.0 {
                continue;
            }
            let fault = if r.turn > 0.0 {
                Fault::Stretched
            } else {
                Fault::Shrunk
            };
            let mut stations = self.turn_stations(run, N);
            if stations.len() != N + 1 {
                return Some(fault);
            }
            // (The weight's greatest is at a free end or in the middle.)
            stations.extend([(run, 0.0), (run, 1.0)]);
            for (i, u) in stations {
                let ruling = self.ruling(i, u);
                for k in 0..=8 * self.chart.pieces.len().max(1) {
                    let s = width * k as f64 / (8 * self.chart.pieces.len().max(1)) as f64;
                    let (area, slope) = self.area(&ruling, s);
                    let root = ruling.near.powi(2) + 2.0 * ruling.widens * area;
                    if slope.is_nan()
                        || slope <= 1e-3 * ruling.near
                        || root.is_nan()
                        || root <= (0.05 * ruling.near).powi(2)
                    {
                        return Some(fault);
                    }
                }
            }
        }
        None
    }

    /// The parts of a run laid flat alike: the fractions they lie between,
    /// and which they are: a straight run's [`STRAIGHT`] part or the one
    /// before or after it that a turn is laid flat over; any other run's
    /// whole.
    fn parts(&self, run: usize) -> Vec<(f64, f64, u32)> {
        let r = &self.runs[run];
        if !r.straight {
            return vec![(0.0, 1.0, 0)];
        }
        let [before, after] = self.leads(run);
        let (a, b) = (before / r.length, 1.0 - after / r.length);
        [(0.0, a, 0), (a, b, STRAIGHT), (b, 1.0, 2)]
            .into_iter()
            .filter(|(from, to, _)| (to - from) * r.length > 1e-9)
            .collect()
    }

    /// The line at `s` along the whole flange: a line beside a straight run,
    /// a spline through its exact points over a turn. Each with a number that
    /// stays the run's and its part's whatever the other parts are.
    pub(super) fn line_along(&self, s: f64) -> Vec<(u32, SegmentGeometry)> {
        const N: usize = 32;
        let mut out = Vec::new();
        for run in 0..self.runs.len() {
            for (from, to, part) in self.parts(run) {
                let number = 4 * run as u32 + part;
                let at = |f: f64| self.blank_point(run, from + f * (to - from), s);
                if part == STRAIGHT {
                    out.push((
                        number,
                        SegmentGeometry::Line {
                            start: at(0.0),
                            end: at(1.0),
                        },
                    ));
                    continue;
                }
                let points: Vec<P2> = (0..=N).map(|i| at(i as f64 / N as f64)).collect();
                let h = 1e-5;
                let derivatives: Vec<P2> = (0..=N)
                    .map(|i| {
                        let f = i as f64 / N as f64;
                        // Within the part at its ends.
                        let way = if i == 0 { 1.0 } else { -1.0 };
                        if i == 0 || i == N {
                            let (a, b, c) = (at(f), at(f + way * h), at(f + 2.0 * way * h));
                            std::array::from_fn(|k| {
                                way * (4.0 * b[k] - 3.0 * a[k] - c[k]) / (2.0 * h)
                            })
                        } else {
                            let (a, b) = (at(f - h), at(f + h));
                            std::array::from_fn(|k| (b[k] - a[k]) / (2.0 * h))
                        }
                    })
                    .collect();
                out.push((number, super::lofted::chart_spline(&points, &derivatives)));
            }
        }
        out
    }

    /// [`Self::line_along`] as straight chords within `off` (mm) of it.
    pub(super) fn chords_along(&self, s: f64, off: f64) -> Vec<[P2; 2]> {
        let mut out = Vec::new();
        for run in 0..self.runs.len() {
            for (from, to, part) in self.parts(run) {
                let at = |f: f64| self.blank_point(run, from + f * (to - from), s);
                let mut n = 1;
                while part != STRAIGHT && n < 64 {
                    let near = (0..n).all(|i| {
                        let (a, b) = (at(i as f64 / n as f64), at((i + 1) as f64 / n as f64));
                        let m = at((i as f64 + 0.5) / n as f64);
                        let d = sub(b, a);
                        cross(d, sub(m, a)).abs() <= off * norm(d).max(1e-300)
                    });
                    // (An S has its middle on its chord.)
                    if near && n >= 4 {
                        break;
                    }
                    n *= 2;
                }
                out.extend(
                    (0..n).map(|i| [at(i as f64 / n as f64), at((i + 1) as f64 / n as f64)]),
                );
            }
        }
        out
    }

    /// The line across the blank at `u` along a run.
    pub(super) fn line_across(&self, run: usize, u: f64) -> [P2; 2] {
        [
            self.on_path(run, u).0,
            self.blank_point(run, u, self.width()),
        ]
    }

    /// What forming does at each turn.
    pub(crate) fn forming(&self) -> Vec<Forming> {
        let width = self.width();
        self.runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.turn != 0.0)
            .map(|(run, r)| {
                let outward = r.turn > 0.0;
                let length = r.length + 2.0 * r.spread.as_ref().map_or(0.0, |z| z.lead);
                let stations = self.turn_stations(run, STEPS);
                let path: Vec<P2> = stations
                    .iter()
                    .map(|(i, u)| self.on_path(*i, *u).0)
                    .collect();
                let edge: Vec<P2> = stations
                    .iter()
                    .map(|(i, u)| self.blank_point(*i, *u, width))
                    .collect();
                let around: Vec<P2> = path.iter().rev().chain(&edge).copied().collect();
                Forming {
                    run,
                    turn: r.turn,
                    inside: self.chart.runs[run].inside,
                    formed_area: length * width - r.turn * self.moment(width, outward),
                    blank_area: crate::sketch::geometry::polygon_area(&around).abs(),
                    formed_edge: length - r.turn * self.lateral(width, outward),
                    blank_edge: edge.windows(2).map(|w| dist(w[0], w[1])).sum(),
                }
            })
            .collect()
    }

    /// The direction through the material from a sketch's plane that lies on
    /// the front or the back of a flat part of the flange; None where it
    /// lies on none.
    pub(crate) fn flat_side(&self, frame: &SketchFrame) -> Option<Vec3> {
        let t = self.chart.thickness;
        let normal = frame.normal();
        for piece in self.chart.pieces.iter().filter(|p| p.centre.is_none()) {
            // A line of the section in the face's plane stays in one plane
            // along every run, another along the straight ones.
            let level = piece.at(0.0).1[1].abs() <= 1e-9;
            for (run, r) in self.runs.iter().enumerate() {
                if !r.straight && !level {
                    continue;
                }
                let [on, _, _, back] = self.frame(run, 0.5, 0.5 * (piece.from + piece.to))?;
                if dot3(normal, back).abs() < 1.0 - 1e-9 {
                    continue;
                }
                let offset = dot3(sub3(frame.origin, on), back);
                if offset.abs() <= 1e-6 {
                    return Some(back);
                }
                if (offset - t).abs() <= 1e-6 {
                    return Some(scale3(back, -1.0));
                }
            }
        }
        None
    }

    /// The chart point in the middle of a face of the flange: of the piece
    /// `piece` of its section along the path's middle run, or along `run`.
    pub(crate) fn middle(&self, piece: usize, run: Option<usize>) -> Option<P2> {
        let p = self.chart.pieces.get(piece)?;
        let run = run.unwrap_or(self.runs.len() / 2);
        Some(self.blank_point(run, 0.5, 0.5 * (p.from + p.to)))
    }

    /// The run of the path a point of the body lies beside.
    pub(crate) fn run_beside(&self, x: Vec3) -> Option<usize> {
        self.nearest(x).map(|(run, ..)| run)
    }

    /// The developed distance from the path of a chart point.
    pub(crate) fn distance_at(&self, p: P2) -> Option<f64> {
        self.on_blank(p).map(|(_, _, r, v)| self.formed(&r, v))
    }
}

#[cfg(test)]
#[path = "swept_map_tests.rs"]
mod tests;
