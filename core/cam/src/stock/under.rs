// SPDX-License-Identifier: MIT
//! Stock in the way of an undercut tool's head. A height map cannot be cut
//! from below, so [`super::HeightMap::cut_move`] finds only what the neck
//! and the shank go through. Here the whole head is held against the stock
//! beside the part: at every node it passes, what stands there from the
//! stock's bottom up must end under it, or the head under that bottom.
//! Under the part itself nothing is asked: whoever plans the path knows the
//! part, and where stock may hang under it.

use super::{Grid, HeightMap};
use crate::CamError;
use crate::collision::TriMesh;
use crate::tool::Undercut;
use crate::toolpath::{Move, P3, move_points};

/// How near a wall of the part stock is not told from the part (mm): the
/// grid's, the chords' and the meshes' own rounding.
pub const BESIDE: f64 = 0.15;

/// How far the head may dip into stock (mm), for the same reason.
const DIPS: f64 = 0.05;

/// The most a stretch falls or rises while it goes across (mm): the head is
/// taken as high and as low as it comes on the stretch.
const FALL: f64 = 0.05;

/// The highest of the `meshes` over each node of `grid`, each mesh `by`
/// wider all round; far below everything where there is none.
pub fn wider_top(grid: Grid, by: f64, meshes: &[&TriMesh]) -> HeightMap {
    let mut map = HeightMap::flat(grid, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let around: Vec<[f64; 2]> = std::iter::once([0.0, 0.0])
        .chain((0..8).map(|k| {
            let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
            [by * a.cos(), by * a.sin()]
        }))
        .collect();
    for mesh in meshes {
        for t in &mesh.triangles {
            if t.iter().any(|&i| i as usize >= mesh.vertices.len()) {
                continue;
            }
            let p = t.map(|i| mesh.vertices[i as usize]);
            let near = |axis: usize| {
                let lo = p.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
                let hi = p.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
                grid.span(axis, lo - by, hi + by).is_some()
            };
            if !(near(0) && near(1)) {
                continue;
            }
            for d in &around {
                let [a, b, c] = p.map(|p| [p[0] + d[0], p[1] + d[1], p[2]]);
                map.raise_to_triangle(a, b, c);
            }
        }
    }
    map
}

/// How far over the tip the head's underside is at `r` from the axis.
fn underside(head: &Undercut, r: f64) -> f64 {
    match head.side {
        None => {
            let r = r.min(head.radius);
            head.radius - (head.radius * head.radius - r * r).max(0.0).sqrt()
        }
        Some(_) => 0.0,
    }
}

/// Whether the head goes into the stock on the straight way from `a` to
/// `b`, which is level, upright or no steeper than [`FALL`] lets it be.
fn stretch_meets(stock: &HeightMap, part: &HeightMap, head: &Undercut, a: P3, b: P3) -> bool {
    let (g, r) = (stock.grid, head.radius);
    let reach = |axis: usize| g.span(axis, a[axis].min(b[axis]) - r, a[axis].max(b[axis]) + r);
    let (Some((i0, i1)), Some((j0, j1))) = (reach(0), reach(1)) else {
        return false;
    };
    let (lowest, highest) = (a[2].min(b[2]), a[2].max(b[2]));
    let u = [b[0] - a[0], b[1] - a[1]];
    let uu = u[0] * u[0] + u[1] * u[1];
    for j in j0..=j1 {
        for i in i0..=i1 {
            let k = g.index(i, j);
            let top = stock.z[k];
            if top <= stock.bottom + DIPS || top <= lowest + DIPS {
                continue;
            }
            let q = [g.x(i) - a[0], g.y(j) - a[1]];
            let t = if uu > 0.0 {
                ((q[0] * u[0] + q[1] * u[1]) / uu).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let near = (q[0] - t * u[0]).hypot(q[1] - t * u[1]);
            if near > r {
                continue;
            }
            let low = lowest + underside(head, near);
            let under_it_all = highest + head.top(near) <= stock.bottom + DIPS;
            if top > low + DIPS && !under_it_all && part.z[k] <= low {
                return true;
            }
        }
    }
    false
}

/// Whether the head goes into `stock` anywhere along `moves` at a feed, but
/// under the `part` ([`wider_top`] by [`BESIDE`], on the stock's grid). The
/// moves start where the first one ends. A rapid is cut as a solid tool by
/// the stock itself. Refused when canceled.
pub fn head_meets(
    stock: &HeightMap,
    part: &HeightMap,
    head: &Undercut,
    moves: &[Move],
) -> Result<bool, CamError> {
    debug_assert_eq!(stock.grid, part.grid);
    let Some(first) = moves.first() else {
        return Ok(false);
    };
    let tolerance = (stock.grid.step[0].min(stock.grid.step[1]) / 4.0).clamp(1e-4, 0.05);
    let mut at = first.to();
    for m in moves {
        crate::stop::check()?;
        if matches!(m, Move::Rapid { .. }) {
            at = m.to();
            continue;
        }
        for p in move_points(at, m, tolerance) {
            let across = (p[0] - at[0]).hypot(p[1] - at[1]);
            // Long ways in pieces, so that the nodes looked at stay near.
            let pieces = if across > 1e-9 {
                (across / (4.0 * head.radius)).max((p[2] - at[2]).abs() / FALL)
            } else {
                1.0
            };
            let n = (pieces.ceil() as usize).clamp(1, 1 << 16);
            let place = |k: usize| -> P3 {
                let s = k as f64 / n as f64;
                std::array::from_fn(|i| at[i] + (p[i] - at[i]) * s)
            };
            if (0..n).any(|k| stretch_meets(stock, part, head, place(k), place(k + 1))) {
                return Ok(true);
            }
            at = p;
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "under_tests.rs"]
mod tests;
