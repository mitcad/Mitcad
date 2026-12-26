// SPDX-License-Identifier: MIT
//! Where a Deburr's edges are still under stock: the tool is fed for a thin
//! break, not for a slot.

use super::{DeburrOp, DeburrPart, whole};
use crate::CamError;
use crate::ops::surface::{Surface, SurfaceCutter};
use crate::stock::{Cutter, HeightMap};
use crate::tool::{Tool, ToolShape};
use crate::toolpath::{Move, P3, Toolpath};

/// How far beside the part stock is a finishing's own allowance (mm): 0.2 on
/// both sides of a square corner is 0.283 from it.
const SKIN: f64 = 0.3;

/// How far apart the path is looked at (mm).
const APART: f64 = 0.5;

/// The length of `path` (mm) along which the tool cuts `stock` that stands
/// more than a break's depth above the part and the break.
pub fn deburr_uncovered(
    op: &DeburrOp,
    tool: &Tool,
    on: DeburrPart,
    stock: &HeightMap,
    path: &Toolpath,
) -> Result<f64, CamError> {
    let part = Surface::new(&whole(on))?;
    let deep = match tool.shape {
        ToolShape::VBit { angle, .. } => op.width / (angle / 2.0).to_radians().tan(),
        _ => op.width,
    } + 0.01;
    let cutter = Cutter::of(tool);
    let skin = SurfaceCutter::flat(SKIN);
    let g = stock.grid;
    let r = cutter.radius;
    let under = |at: P3| {
        let nodes = |k: usize| g.span(k, at[k] - r, at[k] + r);
        let (Some((i0, i1)), Some((j0, j1))) = (nodes(0), nodes(1)) else {
            return false;
        };
        (j0..=j1).any(|j| {
            (i0..=i1).any(|i| {
                let q = [g.x(i), g.y(j)];
                let far = (q[0] - at[0]).hypot(q[1] - at[1]);
                let top = stock.at(i, j);
                far <= r
                    && top > stock.bottom
                    && top - at[2] - cutter.height(far) > deep
                    && part.drop_cutter(&skin, q).is_none_or(|c| top - c.z > deep)
            })
        })
    };
    let mut length = 0.0;
    let mut from: Option<P3> = None;
    for m in &path.moves {
        let to = m.to();
        if let (Some(a), Move::Line { .. }) = (from, m) {
            let across = (to[0] - a[0]).hypot(to[1] - a[1]);
            let n = (across / APART).ceil() as usize;
            for k in 0..n {
                let s = (k as f64 + 0.5) / n as f64;
                if under([0, 1, 2].map(|c| a[c] + (to[c] - a[c]) * s)) {
                    length += across / n as f64;
                }
            }
        }
        from = Some(to);
    }
    Ok(length)
}
