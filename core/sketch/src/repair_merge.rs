// SPDX-License-Identifier: MIT
//! Merge Regions (mitcad#5835, `repair.rs`): closed outlines that cross
//! each other welded into the outline of the area they cover together,
//! the counters inside kept.
//!
//! 1. The closed outlines: the sketch's own profile curves joined end to
//!    end into loops where exactly two curves meet at each place, and the
//!    circles, ellipses and closed splines. An outline that branches or is
//!    open is left as it is (Check Sketch tells it).
//! 2. Two outlines overlap where a curve of one crosses into the other
//!    (the curve's points just before and after the meeting point lie on
//!    different sides of the other outline). Outlines that overlap,
//!    directly or through others, are one group. An outline that crosses
//!    no other, a counter inside a letter among them, stays as it is: so a
//!    group's union takes no counter in, which keeps the counters.
//! 3. Each curve of a group is split where the others cross it, by the
//!    sketch's own Split at Point (Break between the first two crossings
//!    for a closed curve, a spline whose own two ends meet among them,
//!    mitcad#6888). A piece stays where the area the group covers is on
//!    one of its sides and not on the other: pieces inside another outline
//!    and pieces two outlines share back to back go.
//! 4. The kept pieces' ends at a crossing are joined, and pieces two
//!    outlines share the same way round are one again (Remove
//!    Duplicates' exact round).

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, add, dist, norm, perp, scale, sub};
use crate::ids::EntityUid;
use crate::intersect::intersections;
use crate::modify::{BreakAt, BreakMode};
use crate::project::SAME;
use crate::regions::for_near_pairs;
use crate::repair::{network, size_of};

/// How far beside a piece its sides are looked at (mm).
const SIDE: f64 = 0.002;
/// The largest distance of an outline's samples from the curve between
/// them (mm), for the side tests.
const CHORD: f64 = 1e-4;

/// What Merge Regions did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Merged {
    /// Groups of overlapping outlines welded.
    pub groups: usize,
    /// The outlines in them.
    pub outlines: usize,
    /// The pieces removed (inside the area, or shared back to back).
    pub removed: Vec<EntityUid>,
    /// The new pieces the splits made.
    pub pieces: Vec<EntityUid>,
    /// Outlines left as they are because they branch.
    pub branched: usize,
}

impl Merged {
    pub fn changed(&self) -> bool {
        !self.removed.is_empty() || !self.pieces.is_empty()
    }
}

impl SketchEdit<'_> {
    /// Merge Regions (see the module documentation).
    pub fn merge_regions(&mut self, only: Option<&[EntityUid]>) -> Result<Merged, String> {
        let scope = self.repair_scope(only)?;
        self.merge_in(&scope)
    }

    pub(crate) fn merge_in(&mut self, scope: &BTreeSet<EntityUid>) -> Result<Merged, String> {
        let solved = self.solved()?;
        solved.store(&mut self.def.entities);
        let net = network(&self.def, scope);
        let mut out = Merged::default();
        let mut by_outline: BTreeMap<usize, Vec<EntityUid>> = BTreeMap::new();
        for (id, k) in &net.outline {
            if !net.open[*k] && !net.branched[*k] {
                by_outline.entry(*k).or_default().push(*id);
            }
        }
        out.branched = (0..net.open.len())
            .filter(|k| !net.open[*k] && net.branched[*k])
            .count();
        let loops: Vec<Vec<EntityUid>> = by_outline.into_values().collect();
        if loops.len() < 2 {
            return Ok(out);
        }
        let tol = SAME * size_of(&self.def, scope);
        let near = 10.0 * tol;
        let shapes: Vec<Vec<(P2, P2)>> = loops
            .iter()
            .map(|l| {
                l.iter()
                    .filter_map(|id| solved.curves.get(id))
                    .flat_map(|c| segments(&dense(c)))
                    .collect()
            })
            .collect();
        let curves: Vec<(EntityUid, usize, Curve2)> = loops
            .iter()
            .enumerate()
            .flat_map(|(k, l)| {
                l.iter()
                    .filter_map(|id| Some((*id, k, solved.curves.get(id)?.clone())))
                    .collect::<Vec<_>>()
            })
            .collect();
        let bounds: Vec<(P2, P2)> = curves.iter().map(|c| c.2.bounds()).collect();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for_near_pairs(&bounds, near, |i, j| pairs.push((i, j)));
        pairs.sort_unstable();
        let mut group: Vec<usize> = (0..loops.len()).collect();
        let mut cuts: BTreeMap<EntityUid, Vec<P2>> = BTreeMap::new();
        for (i, j) in pairs {
            let ((a, ka, ca), (b, kb, cb)) = (&curves[i], &curves[j]);
            if ka == kb {
                continue;
            }
            for hit in intersections(ca, cb, near) {
                if !crosses_into(ca, hit.ta, &shapes[*kb])
                    && !crosses_into(cb, hit.tb, &shapes[*ka])
                {
                    continue;
                }
                let (ra, rb) = (root(&mut group, *ka), root(&mut group, *kb));
                group[ra.max(rb)] = ra.min(rb);
                cuts.entry(*a).or_default().push(hit.point);
                cuts.entry(*b).or_default().push(hit.point);
            }
        }
        // The groups of two outlines or more.
        let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for k in 0..loops.len() {
            let r = root(&mut group, k);
            members.entry(r).or_default().push(k);
        }
        members.retain(|_, m| m.len() > 1);
        if members.is_empty() {
            return Ok(out);
        }
        out.groups = members.len();
        out.outlines = members.values().map(Vec::len).sum();
        // Each crossed curve split where the others cross it.
        let mut pieces_of: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
        for (id, places) in &cuts {
            let mut places: Vec<P2> = places.clone();
            places.dedup_by(|p, q| dist(*p, *q) <= near);
            let pieces = self.split_at(*id, &places, near, &solved.curves)?;
            out.pieces
                .extend(pieces.iter().copied().filter(|p| *p != *id));
            pieces_of.insert(*id, pieces);
        }
        // The pieces with the group's area on one side only stay.
        let solved = self.solved()?;
        let mut removed: BTreeSet<EntityUid> = BTreeSet::new();
        for list in members.values() {
            let group_shapes: Vec<&Vec<(P2, P2)>> = list.iter().map(|k| &shapes[*k]).collect();
            let covered = |p: P2| group_shapes.iter().any(|s| inside(s, p));
            for k in list {
                for id in &loops[*k] {
                    let pieces = pieces_of.get(id).cloned().unwrap_or_else(|| vec![*id]);
                    for piece in pieces {
                        let Some(c) = solved.curves.get(&piece) else {
                            continue;
                        };
                        let [m, d, _] = c.eval(smooth_middle(c));
                        let length = norm(d);
                        if length <= 0.0 {
                            continue;
                        }
                        let n = scale(perp(d), SIDE / length);
                        if covered(add(m, n)) == covered(sub(m, n)) {
                            removed.insert(piece);
                        }
                    }
                }
            }
        }
        out.removed = removed.iter().copied().collect();
        self.drop_curves(&removed);
        // The kept pieces' ends at the crossings joined, and the pieces two
        // outlines share the same way round made one.
        let mut kept: BTreeSet<EntityUid> = scope
            .iter()
            .chain(out.pieces.iter())
            .copied()
            .filter(|id| self.def.entity(*id).is_some())
            .collect();
        let now = network(&self.def, &kept);
        let crossing_places: Vec<P2> = cuts.values().flatten().copied().collect();
        let loose: Vec<_> = now
            .loose
            .iter()
            .copied()
            .filter(|l| crossing_places.iter().any(|p| dist(*p, l.at) <= near))
            .collect();
        let mut used: BTreeSet<EntityUid> = BTreeSet::new();
        for (i, a) in loose.iter().enumerate() {
            if used.contains(&a.point) {
                continue;
            }
            let partner = loose[i + 1..]
                .iter()
                .filter(|b| !used.contains(&b.point) && b.curve != a.curve)
                .map(|b| (dist(a.at, b.at), *b))
                .filter(|(d, _)| *d <= near)
                .min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((gap, b)) = partner {
                used.insert(a.point);
                used.insert(b.point);
                self.join_pair(*a, b, gap);
            }
        }
        kept.retain(|id| self.def.entity(*id).is_some());
        for d in self.duplicates_in(&kept, true) {
            out.removed.push(d.curve);
        }
        Ok(out)
    }

    /// Splits a curve at `places` (Split at Point; a closed curve first
    /// broken between its first two places): its pieces, the curve first.
    fn split_at(
        &mut self,
        id: EntityUid,
        places: &[P2],
        near: f64,
        curves: &BTreeMap<EntityUid, Curve2>,
    ) -> Result<Vec<EntityUid>, String> {
        let Some(curve) = curves.get(&id) else {
            return Ok(vec![id]);
        };
        let mut pieces = vec![id];
        // By its shape, as Break and Split at Point take it: a spline whose
        // own two ends meet is closed too (mitcad#6888).
        if curve.is_closed() {
            // A closed curve met once only touches the other outline.
            if places.len() < 2 {
                return Ok(pieces);
            }
            let mut at: Vec<f64> = places.iter().map(|p| curve.closest(*p).0).collect();
            at.sort_by(f64::total_cmp);
            let pick = curve.point(0.5 * (at[0] + at[1]));
            pieces = self.break_curve(id, BreakAt::At(pick), BreakMode::Crossings)?;
        }
        for place in places {
            let shapes: Vec<(EntityUid, Curve2)> = pieces
                .iter()
                .filter_map(|p| Some((*p, self.shape_now(*p)?)))
                .collect();
            let at_an_end = shapes.iter().any(|(_, c)| {
                c.ends()
                    .is_some_and(|(s, e)| dist(s, *place) <= near || dist(e, *place) <= near)
            });
            if at_an_end {
                continue;
            }
            let Some((piece, _)) = shapes
                .iter()
                .map(|(p, c)| (*p, c.closest(*place).1))
                .filter(|(_, d)| *d <= near)
                .min_by(|a, b| a.1.total_cmp(&b.1))
            else {
                continue;
            };
            for made in self.break_curve(piece, BreakAt::At(*place), BreakMode::Point)? {
                if !pieces.contains(&made) {
                    pieces.push(made);
                }
            }
        }
        Ok(pieces)
    }

    /// A curve's shape as the definition places it now; a fit point
    /// spline's by a solve.
    fn shape_now(&self, id: EntityUid) -> Option<Curve2> {
        let index = crate::EntityIndex::new(&self.def.entities);
        let e = index.get(id)?;
        let at = |p: EntityUid| index.point(p);
        crate::again::placed(&e.kind, &at).or_else(|| self.solved().ok()?.curves.get(&id).cloned())
    }
}

/// The root of `k` in the groups.
fn root(group: &mut [usize], k: usize) -> usize {
    let mut r = k;
    while group[r] != r {
        r = group[r];
    }
    let mut at = k;
    while group[at] != r {
        let up = group[at];
        group[at] = r;
        at = up;
    }
    r
}

/// A parameter inside a curve where it has no corner: the middle, of a
/// spline the middle of its longest knot span. A piece that runs on through
/// the place where a spline's own two ends met has a corner there, which may
/// be its middle (mitcad#6888); beside the tip of a sharp one both sides are
/// outside.
fn smooth_middle(c: &Curve2) -> f64 {
    let (lo, hi) = c.domain();
    let (mut from, mut to) = (lo, hi);
    if let Curve2::Nurbs(n) = c {
        let (knots, _) = n.distinct_knots();
        let longest = knots
            .windows(2)
            .filter(|w| w[0] >= lo && w[1] <= hi)
            .max_by(|v, w| (v[1] - v[0]).total_cmp(&(w[1] - w[0])));
        if let Some(w) = longest {
            (from, to) = (w[0], w[1]);
        }
    }
    0.5 * (from + to)
}

/// Whether the curve passes from one side of the outline `shape` to the
/// other at `t`.
fn crosses_into(c: &Curve2, t: f64, shape: &[(P2, P2)]) -> bool {
    let (lo, hi) = c.domain();
    let speed = norm(c.eval(t)[1]);
    if speed <= 0.0 {
        return false;
    }
    let dt = 10.0 * SIDE / speed;
    let (before, after) = ((t - dt).max(lo), (t + dt).min(hi));
    if after - before <= 0.0 {
        return false;
    }
    inside(shape, c.point(before)) != inside(shape, c.point(after))
}

/// Points along a curve close enough for the side tests: a circle's or an
/// arc's within [`CHORD`], others' samples each cut into eight.
fn dense(c: &Curve2) -> Vec<P2> {
    let (lo, hi) = c.domain();
    match c {
        Curve2::Line { a, b } => vec![*a, *b],
        Curve2::Circle { radius, .. } | Curve2::Arc { radius, .. } => {
            let step = 2.0 * (1.0 - (CHORD / radius.abs().max(CHORD)).min(1.0)).acos();
            let count = (((hi - lo).abs() / step.max(1e-6)).ceil() as usize).clamp(8, 8192);
            (0..=count)
                .map(|i| c.point(lo + (hi - lo) * i as f64 / count as f64))
                .collect()
        }
        _ => {
            let params = c.sample_params(lo, hi);
            let mut out = Vec::with_capacity(params.len() * 8);
            for w in params.windows(2) {
                for k in 0..8 {
                    out.push(c.point(w[0] + (w[1] - w[0]) * k as f64 / 8.0));
                }
            }
            if let Some(last) = params.last() {
                out.push(c.point(*last));
            }
            out
        }
    }
}

/// The segments between neighbouring points.
fn segments(points: &[P2]) -> Vec<(P2, P2)> {
    points.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Whether `p` is inside the closed outline its segments make (even-odd).
fn inside(shape: &[(P2, P2)], p: P2) -> bool {
    let mut inside = false;
    for (a, b) in shape {
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if x > p[0] {
                inside = !inside;
            }
        }
    }
    inside
}
