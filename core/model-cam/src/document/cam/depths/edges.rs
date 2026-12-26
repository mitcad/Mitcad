// SPDX-License-Identifier: MIT
//! Auto Bottom of a milling Contour on picked edges only (mitcad#3015):
//! the depth of the opening beside the edges.
//!
//! Just beside a picked edge, just under it, one side is open (a slot, a
//! hole, the waste round the part) and the other is the part. Straight
//! down from the open side the tool meets a level floor (its height) or
//! nothing (a cut through the part: the stock's bottom). An edge with the
//! part on both sides lies on a floor itself (the lower edge of a wall):
//! its own height. The edges are looked at in several places along each
//! of their pieces; every place must give the same depth, else Auto
//! Bottom is refused.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::{Contour, Segment};
use mitcad_cam::ops::Side;
use mitcad_cam::toolpath::arc_sweep;
use mitcad_vec3::sub;

use super::{BottomSource, DEPTH_TOLERANCE, Document, ResolvedBottom, SetupFrame, shared_bottom};
use crate::cam::{CamInput, CamOperation};
use crate::kernel::Kernel;
use crate::transform::Transform;

const EDGES_BOTTOM: &str = "Auto Bottom finds no single depth under the picked edges. Set Bottom explicitly for this selection.";
const EDGES_SIDE: &str = "The opening beside the picked edges is on the other side of the contour. Choose the other side, or set Bottom explicitly for this selection.";

/// How far beside an edge, and above it, its sides are looked at (mm):
/// well beyond the outlines' tolerance, well below any feature worth
/// machining.
const STEP: f64 = 0.05;
/// A floor is level where it is met at the same height this much farther
/// from the edge too (a fillet or a slope at the wall's foot is not).
const LEVEL_PROBE: f64 = 3.0 * STEP;
/// Places along each piece of the outlines: one for every this many mm,
/// at least [`MIN_PLACES`] and at most [`MAX_PLACES`]; a single one, the
/// middle, on each piece of outlines of more than [`MANY_PIECES`].
const PLACE_SPACING: f64 = 5.0;
const MIN_PLACES: usize = 3;
const MAX_PLACES: usize = 12;
const MANY_PIECES: usize = 64;

/// What lies straight under one side of an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    /// The part: material at the edge's height or from the start.
    Part,
    /// An opening with a floor at this work Z.
    Floor(f64),
    /// An opening through the bodies.
    Through,
}

/// A picked body as the probes see it: its shape and how a work point
/// reaches its own coordinates.
struct Probed<'a, S> {
    shape: &'a S,
    placement: Transform,
}

/// The length of a piece of an outline, and its point and direction (not
/// unit) at `t` in [0, 1] along it.
fn along(segment: &Segment, t: f64) -> (f64, [f64; 2], [f64; 2]) {
    let (a, b) = (segment.start, segment.end);
    match segment.arc {
        None => {
            let d = [b[0] - a[0], b[1] - a[1]];
            (d[0].hypot(d[1]), [a[0] + t * d[0], a[1] + t * d[1]], d)
        }
        Some((center, ccw)) => {
            let sweep = arc_sweep(a, b, center, ccw);
            let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
            let angle = (a[1] - center[1]).atan2(a[0] - center[0]) + t * sweep;
            let (sin, cos) = angle.sin_cos();
            (
                radius * sweep.abs(),
                [center[0] + radius * cos, center[1] + radius * sin],
                [-sin * sweep.signum(), cos * sweep.signum()],
            )
        }
    }
}

/// Places along the outlines: a work point with the unit direction of the
/// outline there (in the work plane), and the outline's place in the list
/// (for its side, mitcad#3018) and whether it is closed (mitcad#3351).
fn places(outlines: &[(Contour, f64)]) -> Vec<([f64; 3], [f64; 2], usize, bool)> {
    let pieces: usize = outlines.iter().map(|(c, _)| c.segments().len()).sum();
    let mut out = Vec::new();
    for (index, (contour, z)) in outlines.iter().enumerate() {
        for segment in contour.segments() {
            let (length, _, _) = along(&segment, 0.0);
            if !(length.is_finite() && length > 1e-9) {
                continue;
            }
            let count = if pieces > MANY_PIECES {
                1
            } else {
                ((length / PLACE_SPACING).ceil() as usize).clamp(MIN_PLACES, MAX_PLACES)
            };
            for i in 0..count {
                let (_, p, d) = along(&segment, (i as f64 + 0.5) / count as f64);
                let n = d[0].hypot(d[1]);
                if n > 1e-12 {
                    out.push((
                        [p[0], p[1], *z],
                        [d[0] / n, d[1] / n],
                        index,
                        contour.closed,
                    ));
                }
            }
        }
    }
    out
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDepthsEdgesOps<K: Kernel> {
    /// The Bottom of an Inside or Outside Contour whose inputs are all
    /// edges, from the opening beside them (see the module's text).
    /// `outlines` are the outlines the contour follows, closed or open, and
    /// `side` the operation's own Side, which each outline's flip turns
    /// (mitcad#3018). An open outline has no inside (mitcad#3351): cut
    /// Outside, the tool runs on the side away from the part (GitHub
    /// mitcad/Mitcad#1027), the opening's side; cut Inside, on the part's
    /// side, away from the opening.
    fn cam_edges_bottom(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        outlines: &[(Contour, f64)],
        side: Side,
        top: f64,
    ) -> Result<ResolvedBottom, String>;
}

impl<K: Kernel> CamDepthsEdgesOps<K> for Document<K> {
    fn cam_edges_bottom(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        outlines: &[(Contour, f64)],
        side: Side,
        top: f64,
    ) -> Result<ResolvedBottom, String> {
        let unresolved = || EDGES_BOTTOM.to_owned();
        let mut bodies: Vec<Probed<'_, K::Shape>> = Vec::new();
        for input in &op.inputs {
            let CamInput::Edges { body, .. } = input else {
                return Err(unresolved());
            };
            let shape = self.body_shape(*body).ok_or_else(unresolved)?;
            // On a nest's sheet where its copies lie (mitcad#3362).
            let placement = self.cam_nest_placement(sf, input)?;
            // Its inverse is its transpose.
            if !placement.is_orthogonal() || !placement.is_finite() {
                return Err(unresolved());
            }
            bodies.push(Probed { shape, placement });
        }
        let to_z = sf.stock_min[2] - 1.0;
        // What a vertical line from `from` down to below the stock meets
        // first, of every picked body.
        let under = |from: [f64; 3], edge_z: f64| -> Result<Under, String> {
            let mut found = Under::Through;
            for body in &bodies {
                let local = |w: [f64; 3]| -> [f64; 3] {
                    let d = sub(sf.frame.to_model(w), body.placement.translation);
                    let m = &body.placement.linear;
                    std::array::from_fn(|c| (0..3).map(|r| m[r][c] * d[r]).sum::<f64>())
                };
                let crossings = self
                    .kernel()
                    .segment_crossings(body.shape, local(from), local([from[0], from[1], to_z]))
                    .map_err(|_| unresolved())?;
                let here = match crossings.first() {
                    None => Under::Through,
                    // Inside material from the start.
                    Some((_, false)) => Under::Part,
                    Some((t, true)) => {
                        let z = from[2] + t * (to_z - from[2]);
                        if z >= edge_z - STEP {
                            Under::Part
                        } else {
                            Under::Floor(z)
                        }
                    }
                };
                found = match (found, here) {
                    (Under::Part, _) | (_, Under::Part) => Under::Part,
                    (Under::Floor(a), Under::Floor(b)) => Under::Floor(a.max(b)),
                    (Under::Floor(z), Under::Through) | (Under::Through, Under::Floor(z)) => {
                        Under::Floor(z)
                    }
                    (Under::Through, Under::Through) => Under::Through,
                };
            }
            Ok(found)
        };
        let inside = |p: [f64; 2]| outlines.iter().any(|(c, _)| c.contains(p));

        let mut bottoms: Vec<(f64, BottomSource)> = Vec::new();
        for (at, direction, index, closed) in places(outlines) {
            // The side this outline is cut on.
            let side = super::super::outline_side(op, side, index);
            // The left and the right of the outline there.
            let across = [-direction[1], direction[0]];
            let beside = |sign: f64, distance: f64| {
                [
                    at[0] + sign * distance * across[0],
                    at[1] + sign * distance * across[1],
                ]
            };
            let mut open = Vec::new();
            for sign in [1.0, -1.0] {
                let p = beside(sign, STEP);
                match under([p[0], p[1], at[2] + STEP], at[2])? {
                    Under::Part => {}
                    found => open.push((sign, found)),
                }
            }
            bottoms.push(match open.as_slice() {
                // A floor's own edge: the part on both sides.
                [] => (at[2], BottomSource::PickedFloor),
                [(sign, found)] => {
                    // The tool cuts the opening's side of the outline; an
                    // open outline's opening is its outside.
                    let opening_inside = closed && inside(beside(*sign, STEP));
                    if opening_inside != (side == Side::Inside) {
                        return Err(EDGES_SIDE.to_owned());
                    }
                    match found {
                        Under::Floor(z) => {
                            let p = beside(*sign, LEVEL_PROBE);
                            match under([p[0], p[1], at[2] + STEP], at[2])? {
                                Under::Floor(again) if (again - z).abs() <= DEPTH_TOLERANCE => {
                                    (*z, BottomSource::PickedFloor)
                                }
                                _ => return Err(unresolved()),
                            }
                        }
                        _ => (sf.stock_min[2], BottomSource::StockCutout),
                    }
                }
                // Open on both sides: no part beside the edge.
                _ => return Err(unresolved()),
            });
        }
        let z = shared_bottom(bottoms.iter().map(|(z, _)| *z)).ok_or_else(unresolved)?;
        if z >= top - DEPTH_TOLERANCE || z < sf.stock_min[2] - DEPTH_TOLERANCE {
            return Err(unresolved());
        }
        let source = if bottoms
            .iter()
            .all(|(_, s)| matches!(s, BottomSource::StockCutout))
        {
            BottomSource::StockCutout
        } else {
            BottomSource::PickedFloor
        };
        Ok(ResolvedBottom::new(z, source))
    }
}
