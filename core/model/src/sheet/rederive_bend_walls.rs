// SPDX-License-Identifier: MIT
//! The walls of an ordinary cut across a bend, by the cut's own names and
//! by the sheet's curves (mitcad#7766): `keep_cut_walls` for flat panels
//! reads them from the edges its curves came from; the curves of a cut
//! across a bend come from several charts' outlines joined and cut again in
//! the developed plane, so here the finished charts are compared with the
//! feature's result instead.
//!
//! In each chart the cut touched, panel or bend, the result's edges on the
//! chart's surfaces are laid into the chart's coordinates. The wall of an
//! edge that runs along a curve the cut gave the chart is that curve's.
//! Where the body becomes the rebuilt sheet instead of the feature's result
//! (a wall that leans in the bend is made square there), only a wall whose
//! edges on the front and on the back both run along the curve is the same
//! wall. A curve along which no wall or several run is not recorded, and
//! references to such a wall stay lost.

use std::collections::{BTreeMap, BTreeSet};

use super::super::folded::develop::chart_coordinates;
use super::*;
use crate::features::curve_loop::{point_at, range};
use crate::sketch::geometry::Curve2;
use crate::topo::{FaceName, TopoName};

/// Points inside an edge that must lie on a chart's curve for the edge to
/// run along it.
const POINTS: u32 = 8;

/// A curve's stretch in a chart, for points to be found on it.
pub(in crate::sheet) struct Stretch {
    support: Curve2,
    low: f64,
    high: f64,
    bounds: ([f64; 2], [f64; 2]),
}

impl Stretch {
    pub(in crate::sheet) fn of(curve: &BoundedCurve2) -> Option<Self> {
        let support = curve.support().ok()?;
        let ParamSpan { first, last } = curve.range;
        Some(Self {
            bounds: support.bounds(),
            support,
            low: first.min(last),
            high: first.max(last),
        })
    }

    pub(in crate::sheet) fn holds(&self, p: [f64; 2]) -> bool {
        let (min, max) = self.bounds;
        if (0..2).any(|i| p[i] < min[i] - RECOGNITION || p[i] > max[i] + RECOGNITION) {
            return false;
        }
        self.beside(p).is_some_and(|off| off <= RECOGNITION)
    }

    /// How far `p` lies from the curve where it lies beside the stretch;
    /// None past its ends.
    fn beside(&self, p: [f64; 2]) -> Option<f64> {
        let (mut t, off) = self.support.closest(p);
        let slack = 1e-9 * (self.high - self.low);
        if self.support.is_periodic() {
            let turn = std::f64::consts::TAU;
            t += turn * ((self.low - slack - t) / turn).ceil();
        }
        (self.low - slack..=self.high + slack)
            .contains(&t)
            .then_some(off)
    }

    /// The distance of `p` from the stretch (mitcad#7820).
    pub(in crate::sheet) fn distance(&self, p: [f64; 2]) -> f64 {
        self.beside(p).unwrap_or_else(|| {
            [self.low, self.high]
                .map(|t| crate::sketch::geometry::dist(p, self.support.point(t)))
                .into_iter()
                .fold(f64::INFINITY, f64::min)
        })
    }
}

/// Points inside an edge, clear of its ends, where it meets its neighbours.
pub(in crate::sheet) fn inside(curve: &Curve3) -> Option<Vec<V3>> {
    let (first, last) = range(curve)?;
    Some(
        (0..POINTS)
            .map(|k| {
                let part = (f64::from(k) + 0.5) / f64::from(POINTS);
                point_at(curve, first + (last - first) * part)
            })
            .collect(),
    )
}

/// Points of the model in a chart's coordinates, with whether they lie on
/// its back; None where they do not all lie on its front or on its back.
pub(in crate::sheet) fn on_surface(
    embedding: &SheetEmbedding,
    points: &[V3],
    thickness: f64,
) -> Option<(bool, Vec<[f64; 2]>)> {
    let mut back = None;
    let mut laid = Vec::with_capacity(points.len());
    for point in points {
        let (at, depth) = chart_coordinates(embedding, *point, thickness)?;
        let side = if depth.abs() <= RECOGNITION {
            false
        } else if (depth - thickness).abs() <= RECOGNITION {
            true
        } else {
            return None;
        };
        if *back.get_or_insert(side) != side {
            return None;
        }
        laid.push(at);
    }
    Some((back?, laid))
}

/// The walls the curves of the cut `feature` in `charts` are, among the
/// named `edges` of the cut's result. `same`: the rebuilt sheet is that
/// result; else a wall must run along its curve on both surfaces.
fn walls(
    feature: FeatureUid,
    charts: &[SheetPatch],
    edges: &[(TopoName, Curve3)],
    thickness: f64,
    same: bool,
) -> Vec<CutWall> {
    // The cut's curves in each chart, by their numbers.
    let mut cut: Vec<(&SheetPatch, BTreeMap<u32, Vec<Stretch>>)> = Vec::new();
    for patch in charts {
        let mut curves: BTreeMap<u32, Vec<Stretch>> = BTreeMap::new();
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            if let SheetCurveId::Generated { feature: by, slot } = edge.piece.curve
                && by == feature
            {
                curves
                    .entry(slot)
                    .or_default()
                    .extend(Stretch::of(&edge.curve));
            }
        }
        if !curves.is_empty() {
            cut.push((patch, curves));
        }
    }
    // The walls along each curve, on the front and on the back.
    let mut along: BTreeMap<(SheetDomainRef, u32), [BTreeSet<&FaceName>; 2]> = BTreeMap::new();
    for (name, curve) in edges {
        let TopoName::Edge(edge) = name else {
            continue;
        };
        let Some(points) = inside(curve) else {
            continue;
        };
        for (patch, curves) in &cut {
            let Some((back, laid)) = on_surface(&patch.embedding, &points, thickness) else {
                continue;
            };
            for (slot, stretches) in curves {
                if laid.iter().all(|p| stretches.iter().any(|s| s.holds(*p)))
                    && let Some(wall) = beside_surface(edge)
                {
                    along.entry((patch.domain, *slot)).or_default()[usize::from(back)].insert(wall);
                }
            }
        }
    }
    let wall_of = |domain: SheetDomainRef, slot: u32| -> Option<&FaceName> {
        let [front, back] = along.get(&(domain, slot))?;
        let wall = *front.first()?;
        let certain = front.len() == 1 && !is_sheet_wall(wall) && (same || front == back);
        certain.then_some(wall)
    };
    let curves = || {
        cut.iter().flat_map(|(patch, curves)| {
            let domain = patch.domain;
            curves.keys().map(move |slot| (domain, *slot))
        })
    };
    // A curve that is no certain wall in one of its charts tells none of
    // them: a name of it there would be taken for the wall it is elsewhere.
    let open: BTreeSet<u32> = curves()
        .filter(|(domain, slot)| wall_of(*domain, *slot).is_none())
        .map(|(_, slot)| slot)
        .collect();
    curves()
        .filter(|(_, slot)| !open.contains(slot))
        .filter_map(|(domain, slot)| {
            Some(CutWall {
                domain,
                curve: SheetCurveId::Generated { feature, slot },
                face: wall_of(domain, slot)?.clone(),
                copy: None,
                of: None,
            })
        })
        .collect()
}

/// Records in `state`, re-derived from the feature's result `shape`, which
/// wall of the result each curve of the cut is ([`walls`]). Nothing where
/// the kernel does not list its edges.
pub(super) fn keep_walls<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    state: &mut SheetState,
    thickness: f64,
    same: bool,
) {
    let Ok(edges) = ctx.kernel.named_edge_curves(shape) else {
        return;
    };
    let kept = walls(ctx.uid, &state.charts, &edges, thickness, same);
    state.cut_walls.extend(kept);
}

#[cfg(test)]
#[path = "rederive_bend_walls_tests.rs"]
mod tests;
