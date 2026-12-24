// SPDX-License-Identifier: MIT
//! Cuts of a Contour Roll on a cell that an Unfold or a Refold bends
//! another way (mitcad#6201), built from the blank's cut-outs on the cell
//! as it lies: a cylinder, a cone, a torus or a flat ring.
//!
//! A cell ([`super::roll_cuts::Cell`]) is a piece of the section along a
//! run of the path. Where it neither keeps its shape, lies flat nor gets
//! back the cuts it had, the cuts are taken from the blank:
//!
//! - **The slab** ([`super::roll::cell_body`]) is the cell as it lies, a
//!   little deeper than the sheet on both sides, revolved, extruded or swept
//!   as the roll's body is: its sides are the roll's own surfaces and the
//!   walls square to the sheet where the cell ends.
//! - **The walls** ([`walls`]). Every cut-out's edge that enters the cell is
//!   carried by the chart's map of the cell, once in front of the slab and
//!   once behind it, at the same parameters: the straight lines between the
//!   two run through the thickness at right angles to the sheet. The two
//!   curves are splines within [`FIT`] of the map, the kernel's own
//!   tolerance for curves it lays onto surfaces. The map is the cell's own,
//!   continued past its ends ([`cell_chart`]), so an edge that leaves the
//!   cell crosses the slab's side smoothly instead of turning on it.
//! - **The tools** ([`tools`]). The walls split the slab; its pieces that
//!   lie on a cut-out of the blank are what the cut takes from the body.
//!   Where two cells beside each other are cut, their tools meet in the
//!   slabs' own sides.

use std::f64::consts::TAU;

use mitcad_vec3::{add, distance, scale, sub};

use super::roll_cuts::{Cell, Edge, UNPLACED, edges, failed, inside, meets, middle, rect, step_of};
use super::*;
use crate::kernel::{Curve3, RuledBand, ToolInput};
use crate::sheet::BoundedCurve2Ext;
use crate::sketch::geometry::Curve2;

type P2 = [f64; 2];
type V3 = [f64; 3];

/// A wall's curves lie this near (mm) the chart's map of the cut's edge.
const FIT: f64 = 1e-7;
/// An edge enters a cell where it lies farther (mm) than this within its
/// sides; one that runs along a side does not divide the cell.
const WITHIN: f64 = 2e-6;
/// An edge's end this near (mm) a cell's side ends on it.
const ON_SIDE: f64 = 1e-4;
/// How far (mm) a wall reaches past a cell's side at most.
const REACH: f64 = 1.0;
/// A point of a piece this near (mm) the slab's front or back lies on it.
const ON_FACE: f64 = 1e-4;

/// How far (mm) a tool reaches past the front and the back of a sheet `t`
/// thick.
pub(super) fn beyond(t: f64) -> f64 {
    (0.01 * t).min(0.01)
}

/// The chart of one cell of the roll `r` as it lies: its piece of the
/// section along its run alone, at the chart coordinates it has in the
/// roll's. Its map goes on past the cell's ends as it runs within them (a
/// line on along itself, an arc on about its centre).
pub(super) fn cell_chart(r: &RolledEmbedding, cell: Cell) -> Option<RolledEmbedding> {
    let laid = r.laid().into_owned();
    let piece = laid.pieces.get(cell.piece)?.clone();
    let Some(i) = cell.run else {
        return Some(RolledEmbedding {
            pieces: vec![piece],
            ..laid
        });
    };
    let run = laid.path.get(i)?.clone();
    let start = laid.run_frames().get(i).copied()?;
    Some(RolledEmbedding {
        centre: start.origin,
        radial_start: start.lateral,
        angular_direction: start.along,
        angle_extent: run.turn.abs(),
        pieces: vec![piece],
        path: vec![run],
        ..laid
    })
}

/// How far (mm along the chart) the map of a cell's chart may be continued
/// past the cell on every side: a quarter of the cell and [`REACH`] at
/// most, a quarter of the way round to the cell's other end where it is an
/// arc, and a quarter of the way to the centre it runs about.
fn margin(chart: &RolledEmbedding, cell: (P2, P2), t: f64) -> f64 {
    let (lo, hi) = cell;
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    let mut most = REACH.min(size[0] / 4.0).min(size[1] / 4.0);
    let mut round = |length: f64, turn: f64| {
        if turn != 0.0 {
            most = most.min((TAU - turn.abs()).max(0.0) / turn.abs() * length / 4.0);
        }
    };
    let Some(piece) = chart.pieces.first() else {
        return 0.0;
    };
    round(size[1], piece.sweep);
    // The turn along the cell and where its centre lies in the section.
    let (turn, centre) = match chart.path.first() {
        Some(run) => (run.turn, run.turn.signum() * run.radius),
        None => (chart.angle_extent, 0.0),
    };
    round(size[0], turn);
    if turn != 0.0 {
        for (f, y) in [(0.0, lo[1]), (1.0, hi[1])] {
            let q = piece.at(f).0;
            let n = chart.back_normal(y).unwrap_or([0.0; 2]);
            for depth in [0.0, t] {
                most = most.min((q[0] + depth * n[0] - centre).abs() / 4.0);
            }
        }
    }
    most
}

/// A curve of the chart by the fraction (0 to 1) along its range.
struct Along {
    support: Curve2,
    first: f64,
    last: f64,
}

impl Along {
    fn of(curve: &BoundedCurve2) -> Result<Self, String> {
        Ok(Self {
            support: curve.support()?,
            first: curve.range.first,
            last: curve.range.last,
        })
    }

    fn at(&self, s: f64) -> P2 {
        self.support
            .point(self.first + s * (self.last - self.first))
    }

    /// The derivative at the start (`end` false) or the end of the curve,
    /// from within it.
    fn end_derivative(&self, end: bool) -> P2 {
        const H: f64 = 1e-5;
        let (s, h) = if end { (1.0, -H) } else { (0.0, H) };
        let (p, a, b) = (self.at(s), self.at(s + h), self.at(s + 2.0 * h));
        std::array::from_fn(|k| (-3.0 * p[k] + 4.0 * a[k] - b[k]) / (2.0 * h))
    }

    /// The curve, continued straight past its ends.
    fn continued(&self, s: f64, ends: &[P2; 2]) -> P2 {
        if s < 0.0 {
            let p = self.at(0.0);
            return std::array::from_fn(|k| p[k] + s * ends[0][k]);
        }
        if s > 1.0 {
            let p = self.at(1.0);
            return std::array::from_fn(|k| p[k] + (s - 1.0) * ends[1][k]);
        }
        self.at(s)
    }

    /// Where the curve's pieces meet: its ends and a spline's knots, as
    /// fractions in rising order.
    fn joints(&self) -> Vec<f64> {
        let mut out = vec![0.0, 1.0];
        if let Curve2::Nurbs(n) = &self.support {
            out.extend(
                n.knots
                    .iter()
                    .map(|k| (k - self.first) / (self.last - self.first))
                    .filter(|s| *s > 1e-9 && *s < 1.0 - 1e-9),
            );
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
        out
    }
}

/// The stretches of a chart edge within the box from `lo` to `hi`, as
/// fractions along it: from the edge's samples, those between two samples
/// outside looked for closer where their chord meets the box, the ends
/// halved to.
fn stretches(edge: &Edge<'_>, curve: &Along, lo: P2, hi: P2) -> Vec<(f64, f64)> {
    let within = |p: P2| p[0] > lo[0] && p[0] < hi[0] && p[1] > lo[1] && p[1] < hi[1];
    let mut samples: Vec<(f64, bool)> = Vec::with_capacity(edge.points.len());
    let mut last: Option<(f64, P2)> = None;
    for (&s, &p) in edge.fractions.iter().zip(&edge.points) {
        if let Some(before) = last {
            // Halving, nearest first: (from, to, how often still).
            let mut open = vec![(before, (s, p), 24)];
            while let Some((a, b, left)) = open.pop() {
                if left == 0 || within(a.1) || within(b.1) || !meets(a.1, b.1, lo, hi) {
                    if b.0 < s {
                        samples.push((b.0, within(b.1)));
                    }
                    continue;
                }
                let m = 0.5 * (a.0 + b.0);
                let m = (m, curve.at(m));
                open.push((m, b, left - 1));
                open.push((a, m, left - 1));
            }
        }
        samples.push((s, within(p)));
        last = Some((s, p));
    }
    // Between a sample outside and one inside, where the edge enters.
    let border = |out: f64, inn: f64| {
        let (mut out, mut inn) = (out, inn);
        for _ in 0..60 {
            let m = 0.5 * (out + inn);
            if within(curve.at(m)) {
                inn = m;
            } else {
                out = m;
            }
        }
        inn
    };
    let mut found = Vec::new();
    let mut from: Option<f64> = None;
    for (i, &(s, inn)) in samples.iter().enumerate() {
        match (inn, from) {
            (true, None) => {
                from = Some(if i == 0 {
                    s
                } else {
                    border(samples[i - 1].0, s)
                });
            }
            (false, Some(start)) => {
                found.push((start, border(s, samples[i - 1].0)));
                from = None;
            }
            _ => {}
        }
    }
    if let (Some(start), Some(&(s, _))) = (from, samples.last()) {
        found.push((start, s));
    }
    found
}

/// A cubic span of a wall's two curves between two of their parameters: in
/// front of the slab and behind it.
type Span = [[V3; 4]; 2];

/// The cubics with the ends and the end derivatives `at` has at `from` and
/// `to`, taken from between them (a corner of the chart's curve there
/// stays one).
fn cubic(at: &dyn Fn(f64) -> [V3; 2], from: f64, to: f64) -> Span {
    let h = 1e-5_f64.min((to - from) / 8.0);
    let (p, a, b) = (at(from), at(from + h), at(from + 2.0 * h));
    let (q, c, d) = (at(to), at(to - h), at(to - 2.0 * h));
    let third = (to - from) / 3.0;
    let derivative = |p: V3, a: V3, b: V3, h: f64| {
        scale(sub(sub(scale(a, 4.0), scale(p, 3.0)), b), 1.0 / (2.0 * h))
    };
    std::array::from_fn(|k| {
        let start = derivative(p[k], a[k], b[k], h);
        let end = derivative(q[k], c[k], d[k], -h);
        [
            p[k],
            add(p[k], scale(start, third)),
            sub(q[k], scale(end, third)),
            q[k],
        ]
    })
}

/// The two curves `at` gives over the parameters `joints` (rising), as
/// cubic splines at the same parameters within [`FIT`] of them.
fn splines(at: &dyn Fn(f64) -> [V3; 2], joints: &[f64]) -> Result<[Curve3; 2], String> {
    let mut knots: Vec<f64> = Vec::new();
    let mut poles: [Vec<V3>; 2] = [Vec::new(), Vec::new()];
    let mut open: Vec<(f64, f64)> = joints.windows(2).map(|w| (w[0], w[1])).rev().collect();
    while let Some((from, to)) = open.pop() {
        let span = cubic(at, from, to);
        let m = 0.5 * (from + to);
        let there = at(m);
        let near = (0..2).all(|k| {
            let [a, b, c, d] = span[k];
            let half = scale(add(add(a, d), scale(add(b, c), 3.0)), 0.125);
            distance(half, there[k]) <= FIT
        });
        if !near {
            if to - from < 1e-5 {
                return Err(UNPLACED.into());
            }
            open.push((m, to));
            open.push((from, m));
            continue;
        }
        if knots.is_empty() {
            knots.extend([from; 4]);
            for (all, one) in poles.iter_mut().zip(&span) {
                all.push(one[0]);
            }
        }
        knots.extend([to; 3]);
        for (all, one) in poles.iter_mut().zip(&span) {
            all.extend_from_slice(&one[1..]);
        }
    }
    let Some(end) = knots.last().copied() else {
        return Err(UNPLACED.into());
    };
    knots.push(end);
    Ok(poles.map(|poles| Curve3::BSpline {
        degree: 3,
        poles,
        weights: Vec::new(),
        knots: knots.clone(),
    }))
}

/// The walls of the blank's cut-outs through a cell as the roll `r` lays
/// it, `t` thick: for each stretch of a cut-out's edge that enters the
/// cell, the band between its images at the depths `depths` behind the
/// front. A band reaches past the cell's sides where its edge does, and
/// where the edge ends on a side no other goes on from. Empty where no edge
/// divides the cell.
pub(super) fn walls(
    all: &[Edge<'_>],
    r: &RolledEmbedding,
    cell: Cell,
    t: f64,
    depths: [f64; 2],
    slot: &mut usize,
) -> Result<Vec<RuledBand>, String> {
    let chart = cell_chart(r, cell).ok_or(UNPLACED)?;
    let (lo, hi) = rect(r, cell);
    let mut entering: Vec<(&Edge<'_>, Along)> = Vec::new();
    for edge in all.iter().filter(|e| e.cut) {
        let curve = Along::of(edge.curve)?;
        let (low, high) = (
            [lo[0] + WITHIN, lo[1] + WITHIN],
            [hi[0] - WITHIN, hi[1] - WITHIN],
        );
        if !stretches(edge, &curve, low, high).is_empty() {
            entering.push((edge, curve));
        }
    }
    let reach = margin(&chart, (lo, hi), t);
    let (low, high) = (
        [lo[0] - reach, lo[1] - reach],
        [hi[0] + reach, hi[1] + reach],
    );
    let ends: Vec<[P2; 2]> = entering
        .iter()
        .map(|(_, c)| [c.at(0.0), c.at(1.0)])
        .collect();
    let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) <= ON_SIDE;
    let mut bands = Vec::new();
    for (i, (edge, curve)) in entering.iter().enumerate() {
        let derivatives = [curve.end_derivative(false), curve.end_derivative(true)];
        // How far (a fraction of the edge) it goes on past its end `k`.
        let past = |k: usize| -> f64 {
            let p = ends[i][k];
            let speed = derivatives[k][0].hypot(derivatives[k][1]);
            let alone = ends
                .iter()
                .enumerate()
                .all(|(j, e)| (0..2).all(|m| (j, m) == (i, k) || !near(p, e[m])));
            if !alone || speed <= 1e-9 {
                return 0.0;
            }
            // Out of the edge at that end.
            let sign = if k == 0 { -1.0 } else { 1.0 };
            let out: P2 = std::array::from_fn(|a| sign * derivatives[k][a] / speed);
            let leaves = (0..2).any(|a| {
                ((p[a] - lo[a]).abs() <= ON_SIDE && out[a] < -1e-3)
                    || ((p[a] - hi[a]).abs() <= ON_SIDE && out[a] > 1e-3)
            });
            if leaves { reach / speed } else { 0.0 }
        };
        let at = |s: f64| {
            let p = curve.continued(s, &derivatives);
            depths.map(|depth| chart.point(p, depth))
        };
        for (from, to) in stretches(edge, curve, low, high) {
            let start = if from <= 0.0 { from - past(0) } else { from };
            let end = if to >= 1.0 { to + past(1) } else { to };
            let mut joints = vec![start];
            joints.extend(
                curve
                    .joints()
                    .into_iter()
                    .filter(|s| *s > start + 1e-9 && *s < end - 1e-9),
            );
            joints.push(end);
            // Every piece in four at least, so that a symmetric one is not
            // taken for its cubic by its middle alone.
            let joints: Vec<f64> = joints
                .windows(2)
                .flat_map(|w| (0..4).map(|k| w[0] + (w[1] - w[0]) * f64::from(k) / 4.0))
                .chain([end])
                .collect();
            let [front, back] = splines(&at, &joints)?;
            *slot += 1;
            bands.push(RuledBand {
                name: format!("c{slot}"),
                from: front,
                to: back,
            });
        }
    }
    Ok(bands)
}

/// Whether a piece of a cell's slab with the face points `points` lies on
/// a cut-out of the blank: most of its points on the slab's front and back
/// (at the depths `faces`) do. None where it has no such point.
pub(super) fn on_cut_out(
    all: &[Edge<'_>],
    chart: &RolledEmbedding,
    faces: [f64; 2],
    points: impl Iterator<Item = V3>,
) -> Option<bool> {
    let (mut off, mut on) = (0usize, 0usize);
    for p in points {
        let Some((q, depth)) = chart.coordinates(p) else {
            continue;
        };
        if faces.iter().all(|d| (depth - d).abs() > ON_FACE) {
            continue;
        }
        if inside(all, q) {
            on += 1;
        } else {
            off += 1;
        }
    }
    (off + on > 0).then_some(off > on)
}

/// What the cut-outs of the chart's material `regions` take from the cell
/// `cell` of the roll `r` as it lies, `t` thick, through the thickness at
/// right angles to the sheet (see the module documentation): solids a
/// little deeper than the sheet, named after the feature `by`.
pub(super) fn tools<K: Kernel>(
    kernel: &K,
    by: FeatureUid,
    r: &RolledEmbedding,
    cell: Cell,
    regions: &[MaterialRegion],
    t: f64,
    slot: &mut usize,
) -> Result<Vec<K::Shape>, String> {
    let over = beyond(t);
    let all = edges(regions, r, step_of(r))?;
    let faces = [-over, t + over];
    let bands = walls(&all, r, cell, t, [-2.0 * over, t + 2.0 * over], slot)?;
    if bands.is_empty() && inside(&all, middle(r, cell)) {
        // An edge runs along the cell's side and takes nothing from it.
        return Ok(Vec::new());
    }
    let slab = super::roll::cell_body(kernel, by, r, cell.run, cell.piece, faces)?;
    if bands.is_empty() {
        return Ok(vec![slab]);
    }
    let walls = kernel.ruled_bands(by, &bands).map_err(failed)?;
    let pieces = kernel
        .split_body(by, &slab, &ToolInput::Body { shape: &walls }, false)
        .map_err(failed)?;
    let chart = cell_chart(r, cell).ok_or(UNPLACED)?;
    let mut out = Vec::new();
    for piece in pieces {
        let points = kernel.face_points(&piece).map_err(failed)?;
        if on_cut_out(
            &all,
            &chart,
            faces,
            points.iter().flat_map(|f| f.points.iter().copied()),
        )
        .ok_or(UNPLACED)?
        {
            out.push(piece);
        }
    }
    if out.is_empty() {
        return Err(UNPLACED.into());
    }
    Ok(out)
}
