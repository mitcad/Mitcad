// SPDX-License-Identifier: MIT
//! Stock left standing where a finishing pass goes (docs/cam.md, "3-axis
//! machining"): a slot the roughing tool did not fit into, a corner it did
//! not reach. A finishing tool takes a thin layer all over; run into such a
//! place at the finishing feed it breaks.
//!
//! - **What is standing.** The stock as the earlier operations left it is a
//!   height map. A node of it is standing where its top is higher than the
//!   surface with a layer of the most stock allowed all over it: the height
//!   of the middle of a ball of that radius resting on the surface. On a
//!   steep wall with an even allowance the stock is as thick as the
//!   allowance, not as the wall is high. Beside the part, all of it is.
//!   Specks of it count for nothing: the tip of a roughing step a little
//!   higher than the others, not a thin post more than twice as thick as
//!   allowed. Round a place that counts, what is nearly as
//!   thick belongs to it, so that its edge is one clean line.
//! - **Where the tool runs into it.** Where a node of such a place under
//!   the tool is higher than the tool there by nearly the most stock
//!   allowed.
//! - **It is only said.** Nothing is left out for it: the toolpath stays as
//!   it is, and the caller warns.

use super::slope::spread;
use super::surface::{Surface, SurfaceCutter};
use crate::CamError;
use crate::stock::{Cutter, Grid, HeightMap};
use crate::tool::Tool;
use crate::toolpath::{Move, P3, Toolpath, dist3, move_points};

/// The most stock a finishing tool takes unwarned, of its diameter:
/// a ball as deep as its radius. The steps of a roughing are lower (3 mm
/// ones for a 6 mm ball).
pub const MOST_STOCK: f64 = 0.5;

/// What is as thick as this much of the most stock allowed belongs to a
/// place beside it that is thicker than allowed.
const NEARLY: f64 = 0.75;

/// How far round such a place it does, of the most stock.
const ROUND_IT: f64 = 1.5;

/// However small, stock this many times as thick as allowed counts: a post.
const TALL: f64 = 2.0;

/// The stock standing over a surface.
#[derive(Clone, Debug)]
pub struct Leftover {
    grid: Grid,
    /// Its top at the nodes where it stands; below everything elsewhere.
    top: Vec<f64>,
    /// The tool is off it where it is higher than the tool by this much.
    least: f64,
}

/// Where the tool runs into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// The tool's tip where the stock is highest over it.
    pub at: P3,
    /// How much higher the stock is there than the tool.
    pub high: f64,
}

impl Leftover {
    /// The nodes of `stock` that stand more than `most` over `surface` with
    /// the stock to leave `lift` on it. Refused at a Cancel.
    pub fn new(
        stock: &HeightMap,
        surface: &Surface,
        lift: f64,
        most: f64,
    ) -> Result<Leftover, CamError> {
        let grid = stock.grid;
        let least = NEARLY * most;
        let over = |k: usize, most: f64| {
            let layer = (most + lift).max(1e-3);
            let z = stock.z[k];
            z > stock.bottom + 1e-9
                && !surface
                    .drop_cutter(
                        &SurfaceCutter::ball(layer),
                        [grid.x(k % grid.nx), grid.y(k / grid.nx)],
                    )
                    .is_some_and(|c| z <= c.z + layer + 1e-6)
        };
        // 3 thicker than twice as much as allowed, 2 than that, 1 nearly, 0
        // less.
        let thick = spread(grid.nodes(), |k| {
            let more = [least, most, TALL * most].into_iter();
            more.take_while(|&m| over(k, m)).count() as u8
        })?;
        let standing = places_of(&grid, &thick, most);
        let top = (0..grid.nodes())
            .map(|k| {
                if standing[k] {
                    stock.z[k]
                } else {
                    f64::NEG_INFINITY
                }
            })
            .collect();
        Ok(Leftover { grid, top, least })
    }

    /// Whether any stock stands at all.
    pub fn any(&self) -> bool {
        self.top.iter().any(|z| z.is_finite())
    }

    /// How much higher than the tool with its tip at `p` the stock it runs
    /// into stands; 0 for none.
    fn high(&self, cutter: &Cutter, p: P3) -> f64 {
        let (r, grid) = (cutter.radius, &self.grid);
        let (Some((i0, i1)), Some((j0, j1))) = (
            grid.span(0, p[0] - r, p[0] + r),
            grid.span(1, p[1] - r, p[1] + r),
        ) else {
            return 0.0;
        };
        let mut most: f64 = 0.0;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let top = self.top[grid.index(i, j)];
                if top - p[2] <= self.least.max(most) {
                    continue;
                }
                let away = (grid.x(i) - p[0]).hypot(grid.y(j) - p[1]);
                if away <= r {
                    let high = top - p[2] - cutter.height(away);
                    if high > self.least {
                        most = most.max(high);
                    }
                }
            }
        }
        most
    }
}

/// The nodes of the places that count: the patches of 2 and more in `thick`
/// of some size or with a 3 in them, and what is 1 round them.
fn places_of(grid: &Grid, thick: &[u8], most: f64) -> Vec<bool> {
    let beside = |k: usize| {
        let (i, j) = (k % grid.nx, k / grid.nx);
        let rows = j.saturating_sub(1)..=(j + 1).min(grid.ny - 1);
        rows.flat_map(move |b| {
            (i.saturating_sub(1)..=(i + 1).min(grid.nx - 1)).map(move |a| b * grid.nx + a)
        })
    };
    let least = (most / 2.0).powi(2) / (grid.step[0] * grid.step[1]);
    let mut out = vec![false; thick.len()];
    let mut seen = vec![false; thick.len()];
    let mut rim: Vec<usize> = Vec::new();
    for start in 0..thick.len() {
        if thick[start] < 2 || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut patch = vec![start];
        let mut next = 0;
        while let Some(&k) = patch.get(next) {
            next += 1;
            for n in beside(k) {
                if thick[n] >= 2 && !seen[n] {
                    seen[n] = true;
                    patch.push(n);
                }
            }
        }
        if patch.len() as f64 >= least || patch.iter().any(|&k| thick[k] > 2) {
            for &k in &patch {
                out[k] = true;
            }
            rim.extend(patch);
        }
    }
    let steps = ROUND_IT * most / grid.step[0].min(grid.step[1]);
    for _ in 0..steps.ceil() as usize {
        let mut next = Vec::new();
        for &k in &rim {
            for n in beside(k) {
                if thick[n] > 0 && !out[n] {
                    out[n] = true;
                    next.push(n);
                }
            }
        }
        rim = next;
    }
    out
}

/// Where `tool` on `path` runs deepest into `leftover`; none where it never
/// does. Refused at a Cancel.
pub fn runs_into(
    path: &Toolpath,
    leftover: &Leftover,
    tool: &Tool,
) -> Result<Option<Standing>, CamError> {
    if !leftover.any() {
        return Ok(None);
    }
    let step = leftover.grid.step[0].min(leftover.grid.step[1]);
    let mut places: Vec<P3> = Vec::new();
    let mut at: Option<P3> = None;
    for m in &path.moves {
        if let (Some(start), Move::Line { .. } | Move::Arc { .. }) = (at, m) {
            let mut from = start;
            places.push(start);
            for to in move_points(start, m, 0.01) {
                let n = (dist3(from, to) / step).ceil().max(1.0);
                places.extend((1..=n as usize).map(|k| -> P3 {
                    let t = k as f64 / n;
                    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t)
                }));
                from = to;
            }
        }
        at = Some(m.to());
    }
    let cutter = Cutter::of(tool);
    let high = spread(places.len(), |k| leftover.high(&cutter, places[k]))?;
    let mut most: Option<Standing> = None;
    for (at, high) in places.into_iter().zip(high) {
        if high > most.map_or(0.0, |m| m.high) {
            most = Some(Standing { at, high });
        }
    }
    Ok(most)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::TriMesh;
    use crate::machine::Bounds;
    use crate::ops::raster::tests::ball;
    use crate::toolpath::PathBuilder;

    /// A level plate at 0, 60 mm square.
    fn plate() -> Surface {
        let mut mesh = TriMesh::default();
        mesh.vertices.extend([
            [-30.0, -30.0, 0.0],
            [30.0, -30.0, 0.0],
            [30.0, 30.0, 0.0],
            [-30.0, 30.0, 0.0],
        ]);
        mesh.triangles.extend([[0, 1, 2], [0, 2, 3]]);
        Surface::new(&mesh).unwrap()
    }

    /// The plate with 0.5 mm of stock on it, and as high as `high` where
    /// `there` says.
    fn stock(high: f64, there: impl Fn(f64, f64) -> bool) -> HeightMap {
        let bounds = Bounds {
            min: [-30.0, -30.0, -5.0],
            max: [30.0, 30.0, 0.5],
        };
        let mut map = HeightMap::of_box(&bounds, 0.5, 100_000);
        for k in 0..map.z.len() {
            let (i, j) = (k % map.grid.nx, k / map.grid.nx);
            if there(map.grid.x(i), map.grid.y(j)) {
                map.z[k] = high;
            }
        }
        map
    }

    /// Rows along X, 5 mm apart, lifting between them.
    fn rows() -> Toolpath {
        let mut b = PathBuilder::new();
        for k in -4..=4 {
            let y = 5.0 * f64::from(k);
            let over = if k == -4 { 30.0 } else { 20.0 };
            b.rapid([-25.0, y, over]);
            b.rapid([-25.0, y, 15.0]);
            b.line([-25.0, y, 0.0], 100.0);
            b.line([25.0, y, 0.0], 1000.0);
            b.rapid([25.0, y, 20.0]);
        }
        b.rapid([25.0, 20.0, 30.0]);
        b.finish()
    }

    /// What the rows run into with 6 mm of tool.
    fn met(stock: &HeightMap, most: f64) -> Option<Standing> {
        let left = Leftover::new(stock, &plate(), 0.0, most).unwrap();
        runs_into(&rows(), &left, &ball(1, 6.0)).unwrap()
    }

    #[test]
    fn a_thin_layer_all_over_is_nothing_to_say() {
        assert_eq!(met(&stock(0.5, |_, _| false), 1.5), None);
    }

    #[test]
    fn the_highest_of_two_posts_is_said_with_its_place() {
        let mut map = stock(8.0, |x, y| (x + 10.0).hypot(y) < 3.0);
        let small = stock(5.0, |x, y| (x - 12.0).abs() < 2.0 && (y - 15.0).abs() < 1.0);
        for (z, other) in map.z.iter_mut().zip(small.z) {
            *z = z.max(other);
        }
        let met = met(&map, 1.5).unwrap();
        assert!((met.high - 8.0).abs() < 1e-9, "{met:?}");
        // The row through its middle.
        assert!((met.at[0] + 10.0).abs() < 3.1 && met.at[1].abs() < 1e-9);
    }

    #[test]
    fn a_thin_post_counts_by_its_height() {
        // 1 x 0.5 mm, less than the least a place counts from with 3 mm.
        let post = |x: f64, y: f64| x.abs() < 0.6 && y.abs() < 0.3;
        // The tip of a roughing step a little too high.
        assert_eq!(met(&stock(4.0, post), 3.0), None);
        let met = met(&stock(12.0, post), 3.0).unwrap();
        assert!((met.high - 12.0).abs() < 1e-9, "{met:?}");
    }

    #[test]
    fn uncut_stock_is_met_at_its_height() {
        let met = met(&stock(10.0, |_, _| true), 1.5).unwrap();
        assert!((met.high - 10.0).abs() < 1e-9, "{met:?}");
    }

    #[test]
    fn a_wall_with_an_even_layer_is_no_standing_stock() {
        // A wall 80 degrees steep and 20 mm high with 0.5 mm on it.
        let run = 20.0 / 80.0_f64.to_radians().tan();
        let mut mesh = TriMesh::default();
        for (x, z) in [(-30.0, 0.0), (0.0, 0.0), (run, 20.0), (30.0, 20.0)] {
            mesh.vertices.extend([[x, -30.0, z], [x, 30.0, z]]);
        }
        for k in [0u32, 2, 4] {
            mesh.triangles
                .extend([[k, k + 2, k + 3], [k, k + 3, k + 1]]);
        }
        let surface = Surface::new(&mesh).unwrap();
        let bounds = Bounds {
            min: [-30.0, -30.0, -5.0],
            max: [30.0, 30.0, 20.5],
        };
        let mut map = HeightMap::of_box(&bounds, 0.25, 1_000_000);
        let layer = SurfaceCutter::ball(0.5);
        for k in 0..map.z.len() {
            let p = [map.grid.x(k % map.grid.nx), map.grid.y(k / map.grid.nx)];
            map.z[k] = surface.drop_cutter(&layer, p).map_or(-5.0, |c| c.z + 0.5);
        }
        let any = |most: f64| Leftover::new(&map, &surface, 0.0, most).unwrap().any();
        assert!(!any(1.5) && any(0.3));
    }
}
