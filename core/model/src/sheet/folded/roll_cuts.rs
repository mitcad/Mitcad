// SPDX-License-Identifier: MIT
//! Cuts on a Contour Roll carried onto its body built again when an Unfold
//! opens chosen arcs or a Refold rolls them back (mitcad#5728).
//!
//! The body of a roll whose arcs are opened or rolled back is its section
//! revolved or swept again ([`super::roll::rolled_body`]), which has no
//! cut. The cuts (Sheet Cut, and the holes and cuts of ordinary features
//! through the thickness, mitcad#5356) are kept in the roll's chart as the
//! holes and notches of its blank; they are taken out of the new body
//! again cell by cell. A cell is a piece of the section (a line or an arc)
//! along a run of the path (about an axis: along the whole turn). An Unfold
//! or a Refold moves a cell rigidly, unless it opens or rolls back the
//! cell's own arc (its piece's or its run's), or a section arc before the
//! piece moves it nearer to or farther from the centre of the arc it runs
//! along (an arc of the path, or the roll's axis): then the cell's radius
//! changes (checked: [`motion`] finds no rigid motion).
//!
//! - **A cell that keeps its shape.** The material the cuts took from it
//!   is the roll as it lay before, built uncut, less its body, within the
//!   cell's slab (the cell a little deeper than the sheet on both sides).
//!   That material is moved rigidly as the cell moves and cut from the new
//!   body: exactly the walls the cut made, on flat, cylindrical, conical
//!   and toroidal cells alike.
//! - **A cell an Unfold lays flat** (its arc opened, a line of the section
//!   along a straight run). The chart's map is an isometry there: the
//!   cell's rectangle of the blank less the blank's material, both extruded
//!   through the thickness at right angles to the plane the cell lies in,
//!   is what the cuts took from it, exactly as the blank holds them.
//! - **A cell a Refold rolls back** with the cuts it had before the Unfold.
//!   The material the cuts took from it in the roll as it was then (where
//!   the cell had the shape it gets back), moved rigidly.
//! - **Any other cell** (mitcad#6201): one a Refold rolls back with a cut
//!   made or changed while it lay open, or one an Unfold or a Refold bends
//!   another way (a bend of the section along an arc of the path, one of the
//!   two opened; a part of the section an opened bend moves nearer to or
//!   farther from the centre of the arc it runs along). The cuts are built
//!   from the blank's cut-outs on the cell as it lies, through the thickness
//!   at right angles to the sheet ([`super::roll_bent`]).
//!
//! Which cells hold a cut is read from the chart: those an edge of a
//! cut-out (an edge of the material off the blank's outline) passes
//! through, and those whose middle lies off the material.

use mitcad_vec3::{distance, scale, sub};

use super::*;
use crate::kernel::{BooleanOp, ExtrudeSpec, KernelError};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment};
use crate::sheet::BoundedCurve2Ext;
use crate::topo::{RegionKey, SegmentKey};
use crate::transform::Transform;

type P2 = [f64; 2];

/// A chart point this near (mm) the blank's outline or a cell's side lies
/// on it.
const ON: f64 = 1e-6;
/// Two cuts' edges this near (mm) are the same edge.
const SAME: f64 = 1e-6;

/// Why a cell's motion could not be found.
pub(super) const UNPLACED: &str =
    "a cut of the contour roll could not be placed on the roll as it lies";

/// A cell of a roll's blank: the section's piece `piece` along the path's
/// run `run` (about an axis none: along the whole turn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cell {
    pub(super) run: Option<usize>,
    pub(super) piece: usize,
}

/// How the cuts in cells of the roll are carried onto its new body.
#[derive(Debug, Clone)]
pub(super) enum Carry {
    /// The material the cuts took from `cell` in the roll as it lies now
    /// (`earlier` false) or as it was before the Unfold being refolded
    /// (`earlier` true), moved by `motion`.
    Moved {
        cell: Cell,
        earlier: bool,
        motion: Transform,
    },
    /// The chart's cut-outs in `cells`, which lie flat in one plane:
    /// `frame.point` of a chart point is its point on the front, `back`
    /// the direction through the sheet.
    Flat {
        cells: Vec<Cell>,
        frame: SketchFrame,
        back: [f64; 3],
    },
    /// The chart's cut-outs in the cell on the cell as the new chart lays
    /// it, bent (mitcad#6201).
    Bent(Cell),
}

/// A roll as it lies: its chart, the chart's material and the body.
pub(super) struct Lying<'a, S> {
    pub(super) chart: &'a RolledEmbedding,
    pub(super) regions: &'a [MaterialRegion],
    pub(super) body: &'a S,
}

/// The cells of a roll's blank, run by run, piece by piece.
pub(super) fn cells(r: &RolledEmbedding) -> Vec<Cell> {
    let runs: Vec<Option<usize>> = if r.path.is_empty() {
        vec![None]
    } else {
        (0..r.path.len()).map(Some).collect()
    };
    runs.into_iter()
        .flat_map(|run| (0..r.pieces.len()).map(move |piece| Cell { run, piece }))
        .collect()
}

/// A cell's rectangle of the blank: its lower and upper corners.
pub(super) fn rect(r: &RolledEmbedding, cell: Cell) -> (P2, P2) {
    let (x0, x1) = match cell.run.and_then(|i| r.path.get(i)) {
        Some(run) => (run.from, run.to),
        None => (0.0, r.length()),
    };
    let (y0, y1) = r
        .pieces
        .get(cell.piece)
        .map_or((0.0, 0.0), |p| (p.from, p.to));
    ([x0, y0], [x1, y1])
}

pub(super) fn middle(r: &RolledEmbedding, cell: Cell) -> P2 {
    let (lo, hi) = rect(r, cell);
    [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
}

/// Whether a cell is bent as the roll `r` lies: across (its piece an arc)
/// and along (its run an arc; about an axis, the turn rolled).
fn bent(r: &RolledEmbedding, cell: Cell) -> (bool, bool) {
    let laid = r.laid();
    let across = laid
        .pieces
        .get(cell.piece)
        .is_some_and(|p| p.centre.is_some());
    let along = match cell.run {
        Some(i) => laid
            .path
            .get(i)
            .is_some_and(|run| run.turn != 0.0 && run.neutral_radius > 0.0),
        None => laid.path.is_empty(),
    };
    (across, along)
}

/// The rigid motion that takes the frame of the chart's map at the chart
/// point `c` (the front's point there, the chart's directions and the
/// normal) of the roll as `from` lays it to that as `to` lays it.
pub(super) fn frame_motion(
    from: &RolledEmbedding,
    to: &RolledEmbedding,
    c: P2,
) -> Option<Transform> {
    let [p0, x0, y0, n0] = from.tangent(c)?;
    let [p1, x1, y1, n1] = to.tangent(c)?;
    let linear: [[f64; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| x1[i] * x0[j] + y1[i] * y0[j] + n1[i] * n0[j])
    });
    let mut motion = Transform {
        linear,
        translation: [0.0; 3],
    };
    motion.translation = sub(p1, motion.apply_point(p0));
    Some(motion)
}

/// The rigid motion that takes a cell of the roll as `from` lays it to the
/// cell as `to` lays it (`t` the thickness): the frames of the chart's map
/// at the cell's middle, checked at four more points of the cell on the
/// front and the back.
pub(super) fn motion(
    from: &RolledEmbedding,
    to: &RolledEmbedding,
    cell: Cell,
    t: f64,
) -> Result<Transform, String> {
    let (lo, hi) = rect(to, cell);
    let at = |fx: f64, fy: f64| [lo[0] + fx * (hi[0] - lo[0]), lo[1] + fy * (hi[1] - lo[1])];
    let motion = frame_motion(from, to, at(0.5, 0.5)).ok_or(UNPLACED)?;
    for (fx, fy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
        let q = at(fx, fy);
        for depth in [0.0, t] {
            let moved = motion.apply_point(from.point(q, depth));
            let there = to.point(q, depth);
            let size = 1.0 + there.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            let off = distance(moved, there);
            if off.is_nan() || off > 1e-7 * size {
                return Err(UNPLACED.into());
            }
        }
    }
    Ok(motion)
}

/// The plane a cell lies flat in as the roll `r` lies, as the frame whose
/// `point` of a chart point is its point on the front, and the direction
/// through the sheet; none where the cell is bent.
pub(super) fn flat_frame(r: &RolledEmbedding, cell: Cell) -> Option<(SketchFrame, [f64; 3])> {
    if bent(r, cell) != (false, false) {
        return None;
    }
    let c = middle(r, cell);
    let [p, x, y, n] = r.tangent(c)?;
    let origin = sub(sub(p, scale(x, c[0])), scale(y, c[1]));
    Some((
        SketchFrame {
            origin,
            x_axis: x,
            y_axis: y,
        },
        n,
    ))
}

fn same_frame(a: &SketchFrame, b: &SketchFrame) -> bool {
    let size = 1.0 + a.origin.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    distance(a.origin, b.origin) <= 1e-9 * size
        && distance(a.x_axis, b.x_axis) <= 1e-12
        && distance(a.y_axis, b.y_axis) <= 1e-12
}

fn dist2(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Points along a chart edge at most `step` apart (at least 64 pieces),
/// with the fractions (0 to 1) along it they lie at. Where it turns back
/// across or along the blank, its outermost point is one of them: a hole
/// that bulges a hair over a cell's side reaches into that cell.
fn sampled(curve: &BoundedCurve2, step: f64) -> Result<(Vec<f64>, Vec<P2>), String> {
    let (a, b) = (curve.range.first, curve.range.last);
    let support = curve.support()?;
    let at = |s: f64| support.point(a + (b - a) * s);
    let along = |n: usize| -> Vec<(f64, P2)> {
        (0..=n)
            .map(|k| k as f64 / n as f64)
            .map(|s| (s, at(s)))
            .collect()
    };
    let mut points = along(64);
    let length: f64 = points.windows(2).map(|w| dist2(w[0].1, w[1].1)).sum();
    let n = ((length / step).ceil() as usize).clamp(64, 8192);
    if n > 64 {
        points = along(n);
    }
    let mut turns = Vec::new();
    for k in [0, 1] {
        // The outermost point (the way `sign` says) between two fractions.
        let outermost = |sign: f64, from: f64, to: f64| {
            let (mut lo, mut hi) = (from, to);
            for _ in 0..80 {
                let (m, n) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if sign * at(m)[k] < sign * at(n)[k] {
                    lo = m;
                } else {
                    hi = n;
                }
            }
            let s = 0.5 * (lo + hi);
            (s, at(s))
        };
        for w in points.windows(3) {
            let (d, e) = (w[1].1[k] - w[0].1[k], w[2].1[k] - w[1].1[k]);
            if d.abs() > 1e-12 && e.abs() > 1e-12 && (d > 0.0) != (e > 0.0) {
                turns.push(outermost(d.signum(), w[0].0, w[2].0));
            }
        }
        // Between an end and the sample beside it.
        for w in [&points[..2], &points[n - 1..]] {
            for sign in [1.0, -1.0] {
                let turn = outermost(sign, w[0].0, w[1].0);
                if sign * turn.1[k] > (sign * w[0].1[k]).max(sign * w[1].1[k]) + 1e-12 {
                    turns.push(turn);
                }
            }
        }
    }
    points.extend(turns);
    points.sort_by(|p, q| p.0.total_cmp(&q.0));
    points.dedup_by(|p, q| p.0 == q.0);
    Ok(points.into_iter().unzip())
}

/// An edge of the chart's material, sampled (`fractions` along its curve's
/// range, `points` there), and whether it is a cut-out's (off the blank's
/// outline).
pub(super) struct Edge<'a> {
    pub(super) curve: &'a BoundedCurve2,
    pub(super) fractions: Vec<f64>,
    pub(super) points: Vec<P2>,
    pub(super) cut: bool,
}

pub(super) fn edges<'a>(
    regions: &'a [MaterialRegion],
    r: &RolledEmbedding,
    step: f64,
) -> Result<Vec<Edge<'a>>, String> {
    let (length, width) = (r.length(), r.width());
    let on = |p: P2, side: usize| match side {
        0 => p[1].abs() <= ON,
        1 => (p[0] - length).abs() <= ON,
        2 => (p[1] - width).abs() <= ON,
        _ => p[0].abs() <= ON,
    };
    let mut out = Vec::new();
    for edge in regions.iter().flat_map(|g| &g.loops).flat_map(|l| &l.edges) {
        let (fractions, points) = sampled(&edge.curve, step)?;
        let outline = (0..4).any(|side| points.iter().all(|p| on(*p, side)));
        out.push(Edge {
            curve: &edge.curve,
            fractions,
            points,
            cut: !outline,
        });
    }
    Ok(out)
}

/// Whether the segment from `a` to `b` meets the box from `lo` to `hi`.
pub(super) fn meets(a: P2, b: P2, lo: P2, hi: P2) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for k in [0, 1] {
        let d = b[k] - a[k];
        if d.abs() <= 1e-300 {
            if a[k] < lo[k] || a[k] > hi[k] {
                return false;
            }
            continue;
        }
        let (mut s0, mut s1) = ((lo[k] - a[k]) / d, (hi[k] - a[k]) / d);
        if s0 > s1 {
            std::mem::swap(&mut s0, &mut s1);
        }
        t0 = t0.max(s0);
        t1 = t1.min(s1);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Whether a chart point lies within the material (by the crossings of a
/// ray along +x with the edges' samples).
pub(super) fn inside(edges: &[Edge<'_>], p: P2) -> bool {
    let mut crossings = 0usize;
    for w in edges.iter().flat_map(|e| e.points.windows(2)) {
        let (a, b) = (w[0], w[1]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x > p[0] {
                crossings += 1;
            }
        }
    }
    crossings % 2 == 1
}

/// The sampling step of a roll's chart: a quarter of its narrowest cell.
pub(super) fn step_of(r: &RolledEmbedding) -> f64 {
    let narrowest = cells(r)
        .into_iter()
        .map(|c| {
            let (lo, hi) = rect(r, c);
            (hi[0] - lo[0]).min(hi[1] - lo[1])
        })
        .fold(f64::INFINITY, f64::min);
    narrowest.max(1e-3) / 4.0
}

fn grown(r: &RolledEmbedding, cell: Cell) -> (P2, P2) {
    let (lo, hi) = rect(r, cell);
    ([lo[0] - ON, lo[1] - ON], [hi[0] + ON, hi[1] + ON])
}

/// The cells of the roll `r` that hold a cut of the chart's material
/// `regions`: an edge of a cut-out passes through them, or their middle
/// lies off the material.
pub(super) fn touched(
    regions: &[MaterialRegion],
    r: &RolledEmbedding,
) -> Result<Vec<Cell>, String> {
    let edges = edges(regions, r, step_of(r))?;
    if edges.iter().all(|e| !e.cut) {
        return Ok(Vec::new());
    }
    Ok(cells(r)
        .into_iter()
        .filter(|cell| {
            let (lo, hi) = grown(r, *cell);
            let crossed = edges
                .iter()
                .filter(|e| e.cut)
                .any(|e| e.points.windows(2).any(|w| meets(w[0], w[1], lo, hi)));
            crossed || !inside(&edges, middle(r, *cell))
        })
        .collect())
}

/// Whether the cuts of two charts' materials `a` and `b` of the roll `r`
/// are the same in a cell: every sample of a cut-out's edge of either in
/// the cell lies on a cut-out's edge of the other, and the cell's middle on
/// the material of both or of neither.
fn same_cuts(
    a: &[MaterialRegion],
    b: &[MaterialRegion],
    r: &RolledEmbedding,
    cell: Cell,
) -> Result<bool, String> {
    let step = step_of(r);
    let (ea, eb) = (edges(a, r, step)?, edges(b, r, step)?);
    let (lo, hi) = grown(r, cell);
    let within = |p: &&P2| p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1];
    let covered = |p: &[Edge<'_>], q: &[Edge<'_>]| -> Result<bool, String> {
        let supports = q
            .iter()
            .filter(|e| e.cut)
            .map(|e| e.curve.support())
            .collect::<Result<Vec<_>, String>>()?;
        Ok(p.iter()
            .filter(|e| e.cut)
            .flat_map(|e| e.points.iter())
            .filter(within)
            .all(|pt| supports.iter().any(|s| s.closest(*pt).1 <= SAME)))
    };
    let c = middle(r, cell);
    Ok(covered(&ea, &eb)? && covered(&eb, &ea)? && inside(&ea, c) == inside(&eb, c))
}

/// How the cuts of the chart's material `regions` are carried from the
/// roll as it lies now (`now`) onto the roll as `new` lays it, `t` thick;
/// for a Refold, `earlier` the chart and material of the roll as it was
/// before the Unfold (see the module documentation).
pub(super) fn plan(
    regions: &[MaterialRegion],
    now: &RolledEmbedding,
    earlier: Option<(&RolledEmbedding, &[MaterialRegion])>,
    new: &RolledEmbedding,
    t: f64,
) -> Result<Vec<Carry>, String> {
    let mut carries = Vec::new();
    let mut flat: Vec<(SketchFrame, [f64; 3], Vec<Cell>)> = Vec::new();
    for cell in touched(regions, new)? {
        let shape = bent(new, cell);
        // The same bending, and no radius changed: a rigid motion.
        if bent(now, cell) == shape
            && let Ok(motion) = motion(now, new, cell, t)
        {
            carries.push(Carry::Moved {
                cell,
                earlier: false,
                motion,
            });
            continue;
        }
        if let Some((frame, back)) = flat_frame(new, cell) {
            match flat.iter_mut().find(|(f, _, _)| same_frame(f, &frame)) {
                Some((_, _, cells)) => cells.push(cell),
                None => flat.push((frame, back, vec![cell])),
            }
            continue;
        }
        if let Some((chart, before)) = earlier
            && bent(chart, cell) == shape
            && same_cuts(before, regions, new, cell)?
            && let Ok(motion) = motion(chart, new, cell, t)
        {
            carries.push(Carry::Moved {
                cell,
                earlier: true,
                motion,
            });
            continue;
        }
        carries.push(Carry::Bent(cell));
    }
    carries.extend(
        flat.into_iter()
            .map(|(frame, back, cells)| Carry::Flat { cells, frame, back }),
    );
    Ok(carries)
}

fn segment_key(slot: &mut usize) -> Result<SegmentKey, String> {
    *slot += 1;
    format!("c{slot}")
        .parse()
        .map_err(|_| "a cut of the contour roll could not be outlined".to_owned())
}

fn region_of(loops: Vec<ProfileLoop>) -> Result<ProfileRegion, String> {
    let key = RegionKey::new(
        loops
            .iter()
            .flat_map(|l| &l.segments)
            .map(|s| s.key.clone()),
    )
    .ok_or("a cut of the contour roll could not be outlined")?;
    Ok(ProfileRegion { key, loops })
}

/// A cell's rectangle of the blank as a profile, `over` beyond the blank's
/// outline where it lies on it.
fn window(
    r: &RolledEmbedding,
    cell: Cell,
    over: f64,
    slot: &mut usize,
) -> Result<ProfileRegion, String> {
    let (mut lo, mut hi) = rect(r, cell);
    let top = [r.length(), r.width()];
    for k in [0, 1] {
        if lo[k] <= ON {
            lo[k] -= over;
        }
        if hi[k] >= top[k] - ON {
            hi[k] += over;
        }
    }
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let mut segments = Vec::with_capacity(4);
    for (k, start) in corners.iter().enumerate() {
        segments.push(ProfileSegment {
            key: segment_key(slot)?,
            geometry: SegmentGeometry::Line {
                start: *start,
                end: corners[(k + 1) % 4],
            },
        });
    }
    region_of(vec![ProfileLoop { segments }])
}

/// The chart's material as profiles in the chart's coordinates.
fn profiles(regions: &[MaterialRegion], slot: &mut usize) -> Result<Vec<ProfileRegion>, String> {
    let mut out = Vec::with_capacity(regions.len());
    for region in regions {
        let mut loops = Vec::with_capacity(region.loops.len());
        for l in &region.loops {
            let mut segments = Vec::with_capacity(l.edges.len());
            for e in &l.edges {
                segments.push(ProfileSegment {
                    key: segment_key(slot)?,
                    geometry: e.curve.geometry_piece()?,
                });
            }
            loops.push(ProfileLoop { segments });
        }
        out.push(region_of(loops)?);
    }
    Ok(out)
}

/// The kernel's refusal of a cut carried, in words.
pub(super) fn failed(e: KernelError) -> String {
    format!(
        "the cuts of the contour roll could not be carried onto its body: {}",
        crate::notice::user_message(&e.to_string())
    )
}

/// The body of the roll `roll` as the chart `new` lays it, `t` thick, with
/// the cuts of the chart's material `regions` carried onto it (see the
/// module documentation) from the roll as it lies now (`now`) and, for a
/// Refold, as it was before the Unfold (`earlier`). The tools are named
/// after the feature `by`.
#[allow(clippy::too_many_arguments)]
pub(super) fn carried<K: Kernel>(
    kernel: &K,
    by: FeatureUid,
    roll: FeatureUid,
    t: f64,
    regions: &[MaterialRegion],
    now: &Lying<'_, K::Shape>,
    earlier: Option<&Lying<'_, K::Shape>>,
    new: &RolledEmbedding,
) -> Result<K::Shape, String> {
    let mut body = super::roll::rolled_body(kernel, roll, new, t)?;
    let carries = plan(
        regions,
        now.chart,
        earlier.map(|e| (e.chart, e.regions)),
        new,
        t,
    )?;
    if carries.is_empty() {
        return Ok(body);
    }
    // A little past the front and the back.
    let over = super::roll_bent::beyond(t);
    // The material the cuts took, of the roll now and before the Unfold.
    let mut taken: [Option<Vec<K::Shape>>; 2] = [None, None];
    let mut tools: Vec<K::Shape> = Vec::new();
    let mut slot = 0;
    for carry in &carries {
        match carry {
            Carry::Moved {
                cell,
                earlier: before,
                motion,
            } => {
                let source = if *before {
                    earlier.ok_or(UNPLACED)?
                } else {
                    now
                };
                let k = usize::from(*before);
                if taken[k].is_none() {
                    let whole = super::roll::rolled_body(kernel, roll, source.chart, t)?;
                    let cut = kernel
                        .boolean(BooleanOp::Cut, &[&whole], source.body)
                        .map_err(failed)?;
                    taken[k] = Some(cut.pieces.into_iter().map(|p| p.shape).collect());
                }
                let Some(removed) = taken[k].as_ref().filter(|r| !r.is_empty()) else {
                    continue;
                };
                let slab = super::roll::cell_body(
                    kernel,
                    by,
                    source.chart,
                    cell.run,
                    cell.piece,
                    [-over, t + over],
                )?;
                let targets: Vec<&K::Shape> = removed.iter().collect();
                let within = kernel
                    .boolean(BooleanOp::Intersect, &targets, &slab)
                    .map_err(failed)?;
                for piece in within.pieces {
                    tools.push(if motion.is_identity() {
                        piece.shape
                    } else {
                        kernel
                            .transform_shape(&piece.shape, motion, None)
                            .map_err(failed)?
                    });
                }
            }
            Carry::Flat { cells, frame, back } => {
                let windows = cells
                    .iter()
                    .map(|c| window(new, *c, over, &mut slot))
                    .collect::<Result<Vec<_>, String>>()?;
                let cut_from = kernel
                    .extrude(&ExtrudeSpec {
                        feature: by,
                        frame: *frame,
                        regions: &windows,
                        direction: *back,
                        start: -over,
                        end: t + over,
                    })
                    .map_err(failed)?;
                let material = profiles(regions, &mut slot)?;
                let kept = kernel
                    .extrude(&ExtrudeSpec {
                        feature: by,
                        frame: *frame,
                        regions: &material,
                        direction: *back,
                        start: -2.0 * over,
                        end: t + 2.0 * over,
                    })
                    .map_err(failed)?;
                let out = kernel
                    .boolean(BooleanOp::Cut, &[&cut_from], &kept)
                    .map_err(failed)?;
                tools.extend(out.pieces.into_iter().map(|p| p.shape));
            }
            Carry::Bent(cell) => {
                tools.extend(super::roll_bent::tools(
                    kernel, by, new, *cell, regions, t, &mut slot,
                )?);
            }
        }
    }
    for tool in &tools {
        let out = kernel
            .boolean(BooleanOp::Cut, &[&body], tool)
            .map_err(failed)?;
        if !out.touched.first().copied().unwrap_or(false) {
            continue;
        }
        let [piece] = out.pieces.as_slice() else {
            return Err(
                "the cuts carried onto the contour roll would part it in pieces: make the cuts \
                 after the Unfold or the Refold"
                    .into(),
            );
        };
        body = piece.shape.clone();
    }
    Ok(body)
}
