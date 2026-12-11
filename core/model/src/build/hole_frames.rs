// SPDX-License-Identifier: MIT
//! A slot connector's hole frames against its bodies (mitcad#3653): each
//! frame a `fasteners[]` entry lists in `frames` lies on a hole of the
//! connector, within [`ON_HOLE`] of its centre. `library check` holds a
//! library's connectors to it (`core/ffi/src/libraries.rs`, with the
//! geometry kernel); the parts library's generator lists the frames from
//! the supplier's files (`tools/libraries/connector_holes.py`).
//!
//! The hole is measured, not looked up: from points on the frame's axis a
//! little behind its face (into the connector, along its -z), rays along
//! the frame's x and y in both directions meet the hole's wall
//! ([`Kernel::segment_crossings`]); at the depth where the hole is
//! narrowest (its bore, not a recess on the face around it or a
//! counterbore behind it) the middle between the walls is the hole's
//! centre, across a round hole and along and across an elongated one.
//!
//! The depths run through the connector as far as the generator reads a
//! hole's loops (20 mm), so that a bore behind a deep recess is found
//! (mitcad#3734: a bracket's bore 8 mm behind its face), and end where
//! the opening widens past the hole (a counterbore, or the space behind
//! the leg). Of depths equally narrow across, the one with the shortest
//! opening along the hole is its bore, as the generator takes the
//! narrowest loop and of those the smallest: an elongated hole whose end
//! slopes into the corner (longer on the face than at the back) has its
//! centre where it is shortest, not on the face.

use std::collections::BTreeMap;

use super::geometry::{V3, add, parts, scale, sub};
use super::meta::BuildMeta;
use crate::kernel::{Kernel, KernelError};
use crate::transform::Transform;

/// How far a hole frame may lie from its hole's centre, mm.
pub const ON_HOLE: f64 = 0.5;

/// The first depth behind a frame's face the hole is measured at, and the
/// step to the next, mm: off the whole and half millimetres a connector's
/// faces usually lie on.
const FIRST_DEPTH: f64 = 0.25;
const DEPTH_STEP: f64 = 0.5;

/// How far behind its face a hole is measured, mm: as far as the parts
/// library's generator reads its loops (`connector_holes.py`, `BEHIND`).
const DEEPEST: f64 = 20.0;

/// An opening this much longer (mm) than at the depth before, across or
/// along, is past the hole: a counterbore or the space behind the leg.
const WIDER: f64 = 1.0;

/// Two widths this close (mm) are the same.
const SAME_WIDTH: f64 = 0.01;

/// How far a ray looks for a hole's wall, mm.
const REACH: f64 = 25.0;

/// The widest hole a fastener goes through (an M12's clearance with room),
/// mm: a wider opening is no fastener's hole.
const WIDEST: f64 = 16.0;

/// Where a hole frame lies against its hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoleFit {
    /// On a hole: how far the frame's origin is from its centre, in the
    /// frame's x and y, mm.
    On([f64; 2]),
    /// On no hole: material, or no wall around it within reach.
    NoHole,
}

/// The distance from `from` along `direction` (a unit vector) to the
/// first wall of `bodies` it meets, None when it starts in material or
/// meets none within [`REACH`].
fn wall<K: Kernel>(
    kernel: &K,
    bodies: &[K::Shape],
    from: V3,
    direction: V3,
) -> Result<Option<f64>, KernelError> {
    let to = add(from, scale(direction, REACH));
    let mut nearest: Option<f64> = None;
    for body in bodies {
        let hits = kernel.segment_crossings(body, from, to)?;
        match hits.first() {
            Some((t, true)) => nearest = Some(nearest.map_or(t * REACH, |n| n.min(t * REACH))),
            Some((_, false)) => return Ok(None),
            None => {}
        }
    }
    Ok(nearest)
}

/// Where the hole frame `frame` (in the bodies' coordinates, z out of the
/// connector's face) lies against the hole under it. An error when the
/// kernel cannot cast rays.
pub fn hole_fit<K: Kernel>(
    kernel: &K,
    bodies: &[K::Shape],
    frame: &Transform,
) -> Result<HoleFit, KernelError> {
    let [origin, x, y, z] = parts(frame);
    let back = |v: V3| scale(v, -1.0);
    // The narrowest opening so far: its width, its area and the frame's
    // offset from its middle.
    let mut best: Option<(f64, f64, [f64; 2])> = None;
    // The spans (along x, along y) at the depth before, once the hole is
    // seen.
    let mut before: Option<[f64; 2]> = None;
    let mut depth = FIRST_DEPTH;
    while depth < DEEPEST {
        let at = sub(origin, scale(z, depth));
        depth += DEPTH_STEP;
        let mut walls = [0.0; 4];
        let mut found = true;
        for (k, direction) in [x, back(x), y, back(y)].into_iter().enumerate() {
            match wall(kernel, bodies, at, direction)? {
                Some(d) => walls[k] = d,
                None => {
                    found = false;
                    break;
                }
            }
        }
        if !found {
            // Material, or open on a side: before the hole a recess open
            // to an edge, after it the hole has ended.
            if before.is_some() {
                break;
            }
            continue;
        }
        let spans = [walls[0] + walls[1], walls[2] + walls[3]];
        if before.is_some_and(|b| spans[0] > b[0] + WIDER || spans[1] > b[1] + WIDER) {
            break;
        }
        before = Some(spans);
        let width = spans[0].min(spans[1]);
        let area = spans[0] * spans[1];
        let off = [(walls[0] - walls[1]) / 2.0, (walls[2] - walls[3]) / 2.0];
        let narrower = best.is_none_or(|(w, a, _)| {
            width < w - SAME_WIDTH || (width <= w + SAME_WIDTH && area < a - 1e-9)
        });
        if width <= WIDEST && narrower {
            best = Some((width, area, off));
        }
    }
    Ok(best.map_or(HoleFit::NoHole, |(_, _, off)| HoleFit::On(off)))
}

/// What is wrong with a slot connector's hole frames against its bodies
/// (`mounts` its frames, both in its design's coordinates), as
/// `library check` says it: a hole frame on no hole of the connector, or
/// more than [`ON_HOLE`] from its hole's centre. A frame the design does
/// not have is the frames' check's to name; a timber connector's
/// fasteners (`placement: outer`) are not held to it. Nothing when the
/// kernel cannot cast rays.
pub fn hole_frame_problems<K: Kernel>(
    kernel: &K,
    meta: &BuildMeta,
    mounts: &BTreeMap<String, Transform>,
    bodies: &[K::Shape],
) -> Vec<String> {
    let Some(connector) = meta.connector.as_ref().filter(|c| !c.is_outer()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, fastener) in connector.fasteners.iter().enumerate() {
        for name in &fastener.frames {
            let Some(frame) = mounts.get(name) else {
                continue;
            };
            match hole_fit(kernel, bodies, frame) {
                Ok(HoleFit::On(off)) if off[0].hypot(off[1]) <= ON_HOLE => {}
                Ok(HoleFit::On(off)) => out.push(format!(
                    "build.connector.fasteners[{i}]: the hole frame {name} lies {:.2} mm from its hole's \
                     centre (at most {ON_HOLE} mm)",
                    off[0].hypot(off[1])
                )),
                Ok(HoleFit::NoHole) => out.push(format!(
                    "build.connector.fasteners[{i}]: the hole frame {name} lies on no hole of the design"
                )),
                Err(_) => return Vec::new(),
            }
        }
    }
    out
}
