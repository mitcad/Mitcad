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

use std::collections::BTreeMap;

use super::geometry::{V3, add, parts, scale, sub};
use super::meta::BuildMeta;
use crate::kernel::{Kernel, KernelError};
use crate::transform::Transform;

/// How far a hole frame may lie from its hole's centre, mm.
pub const ON_HOLE: f64 = 0.5;

/// The depths behind a frame's face the hole is measured at, mm.
const DEPTHS: [f64; 10] = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];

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
    let mut best: Option<(f64, [f64; 2])> = None;
    for depth in DEPTHS {
        let at = sub(origin, scale(z, depth));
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
            continue;
        }
        let width = (walls[0] + walls[1]).min(walls[2] + walls[3]);
        let off = [(walls[0] - walls[1]) / 2.0, (walls[2] - walls[3]) / 2.0];
        if width <= WIDEST && best.is_none_or(|(w, _)| width < w - 1e-9) {
            best = Some((width, off));
        }
    }
    Ok(best.map_or(HoleFit::NoHole, |(_, off)| HoleFit::On(off)))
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
