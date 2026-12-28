// SPDX-License-Identifier: MIT
//! Freeform surfaces for 3-axis machining (docs/cam.md, "3-axis
//! machining"): the bodies' triangle meshes in the work coordinates,
//! indexed in XY, and the drop-cutter, which finds how low a cutter can
//! come down at a place before it touches the surface.
//!
//! **Cutters.** A flat, ball or bull nose end mill is a cylinder of its
//! radius whose bottom edge is rounded by its corner radius ([`SurfaceCutter`]):
//! a flat end mill's corner is zero, a ball's is the radius. Its end is
//! the flat disc of `radius - corner` at the tip and the torus of the
//! corner round it.
//!
//! A chamfer mill or an engraving cutter is a cone ([`Flank`]): the flat
//! disc of its tip, the flank rising from the disc's rim to the radius, the
//! cylinder above. Grown by a stock to leave, its tip's rim is rounded by
//! it, the flank tangent to the rounding.
//!
//! **The drop-cutter** is exact for the triangles: the cutter comes down
//! its axis and stops at the highest of its contacts with each triangle's
//! corners, edges and inside ([`Surface::drop_cutter`]):
//!
//! - a corner at `d` from the axis touches the end where the end is that
//!   high (`SurfaceCutter::height_at`);
//! - the inside of a triangle touches the cutter where the cutter's normal
//!   is the triangle's: the corner circle's point toward the uphill side
//!   and down the triangle's normal by the corner radius, in closed form;
//!   it counts when that point is inside the triangle. A cone on a
//!   triangle steeper than its flank touches with the flank's upper rim;
//! - along an edge the tip's height `z(s) - h(d(s))` is concave in the
//!   edge's parameter (the end's height is convex and growing in the
//!   distance, which is convex along a line), so its highest point is the
//!   only one: in closed form for a ball (a cylinder round the edge), a
//!   flat end mill (the end of the chord the disc cuts) and a cone (the
//!   hyperbola the edge's upright plane cuts from the flank), by golden
//!   section for a bull nose and a grown cone (to 1e-13 of the edge's
//!   parameter).
//!
//! Each contact gives the surface's normal there (the triangle's, or the
//! cutter's at the contact turned round), so that the finishing operations
//! can split their work by the surface's slope.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::zlevel::segment_distance;
use crate::CamError;
use crate::collision::TriMesh;
use crate::tool::{Tool, ToolShape};
use crate::toolpath::{Move, P3, Toolpath, move_points};

/// The end of a milling cutter: a cylinder of `radius` whose bottom edge
/// is rounded by `corner` (0 for a flat end mill, the radius for a ball).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCutter {
    pub radius: f64,
    pub corner: f64,
    /// A chamfer mill's or an engraving cutter's cone; none: the end mills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flank: Option<Flank>,
    /// A shank wider than the end above it: the radius it keeps clear, and
    /// how far over the tip that starts. It holds the end up where it would
    /// touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank: Option<[f64; 2]>,
}

/// How far a shank wider than the cutter keeps from the surface (mm).
pub(crate) const SHANK_CLEAR: f64 = 0.2;

/// The cone of a chamfer mill or an engraving cutter.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flank {
    /// The radius of the flat disc at the tip, 0 for a sharp one.
    pub tip: f64,
    /// The flank's angle from the horizontal (radians): 45 degrees for a
    /// 90-degree cutter, 60 for a 60-degree one.
    pub slope: f64,
}

/// How far beyond the radius a point still counts as on the rim (mm).
const RIM: f64 = 1e-9;

impl SurfaceCutter {
    pub fn flat(radius: f64) -> SurfaceCutter {
        SurfaceCutter::bull(radius, 0.0)
    }

    pub fn ball(radius: f64) -> SurfaceCutter {
        SurfaceCutter::bull(radius, radius)
    }

    pub fn bull(radius: f64, corner: f64) -> SurfaceCutter {
        SurfaceCutter {
            radius,
            corner,
            flank: None,
            shank: None,
        }
    }

    /// A chamfer mill or an engraving cutter: `angle` its included angle
    /// (degrees), `tip` the radius of its flat tip.
    pub fn cone(radius: f64, tip: f64, angle: f64) -> SurfaceCutter {
        SurfaceCutter {
            radius,
            corner: 0.0,
            flank: Some(Flank {
                tip,
                slope: (90.0 - angle / 2.0).to_radians(),
            }),
            shank: None,
        }
    }

    /// The cutter with `tool`'s shank over it, where that is wider.
    pub fn under_shank_of(self, tool: &Tool) -> SurfaceCutter {
        SurfaceCutter {
            shank: tool
                .wide_shank()
                .map(|[radius, over]| [radius + SHANK_CLEAR, (over - SHANK_CLEAR).max(0.0)]),
            ..self
        }
    }

    /// The cutter wider by `by`, its end as high as it was.
    pub(crate) fn wider(&self, by: f64) -> SurfaceCutter {
        SurfaceCutter {
            radius: self.radius + by,
            shank: self.shank.map(|[radius, over]| [radius + by, over]),
            ..*self
        }
    }

    /// The radius of its widest part.
    pub fn widest(&self) -> f64 {
        self.shank.map_or(self.radius, |s| s[0].max(self.radius))
    }

    /// The cutter of a flat, ball or bull nose end mill.
    pub fn of_tool(tool: &Tool) -> Result<SurfaceCutter, CamError> {
        tool.validate().map_err(CamError::new)?;
        match tool.shape {
            ToolShape::FlatEndMill => Ok(SurfaceCutter::flat(tool.radius())),
            ToolShape::BallEndMill => Ok(SurfaceCutter::ball(tool.radius())),
            ToolShape::BullNose { corner_radius } => {
                Ok(SurfaceCutter::bull(tool.radius(), corner_radius))
            }
            ToolShape::Drill { .. }
            | ToolShape::VBit { .. }
            | ToolShape::Router { .. }
            | ToolShape::Lollipop { .. }
            | ToolShape::Dovetail { .. } => Err(CamError::new(
                "The operation needs a flat, ball or bull nose end mill.",
            )),
        }
    }

    /// The cutter of an end mill as [`SurfaceCutter::of_tool`] has it, or
    /// of a chamfer mill or an engraving cutter.
    pub fn of_tool_or_v_bit(tool: &Tool) -> Result<SurfaceCutter, CamError> {
        let ToolShape::VBit {
            angle,
            tip_diameter,
        } = tool.shape
        else {
            return SurfaceCutter::of_tool(tool);
        };
        tool.validate().map_err(CamError::new)?;
        Ok(SurfaceCutter::cone(
            tool.radius(),
            tip_diameter / 2.0,
            angle,
        ))
    }

    /// The cutter grown by `by` all round: its surface `by` farther out,
    /// its tip `by` lower. A tip of the grown cutter at a height puts the
    /// cutter's own tip `by` higher, `by` off the surface the grown one
    /// touches (the stock to leave).
    pub fn grown(&self, by: f64) -> SurfaceCutter {
        SurfaceCutter {
            radius: self.radius + by,
            corner: (self.corner + by).max(0.0),
            flank: self.flank,
            shank: self.shank.map(|[radius, over]| [radius + by, over]),
        }
    }

    /// The radius of the flat disc of the end.
    pub fn flat_radius(&self) -> f64 {
        match self.flank {
            Some(f) => f.tip,
            None => (self.radius - self.corner).max(0.0),
        }
    }

    fn is_ball(&self) -> bool {
        self.flank.is_none() && self.corner >= self.radius - 1e-12
    }

    fn is_flat(&self) -> bool {
        self.flank.is_none() && self.corner <= 1e-12
    }

    /// Where a cone's flank starts, from the axis and over the tip: at the
    /// end of the rounding of its tip's rim.
    fn flank_start(&self, f: &Flank) -> [f64; 2] {
        [
            f.tip + self.corner * f.slope.sin(),
            self.corner * (1.0 - f.slope.cos()),
        ]
    }

    /// How far above the tip the end is at `d` from the axis; none
    /// beyond the radius.
    pub fn height_at(&self, d: f64) -> Option<f64> {
        if d.is_nan() || d > self.radius + RIM {
            return None;
        }
        let a = self.flat_radius();
        if d <= a {
            return Some(0.0);
        }
        let r = self.corner;
        if let Some(f) = &self.flank {
            let [from, over] = self.flank_start(f);
            if d >= from {
                return Some(over + (d - from) * f.slope.tan());
            }
        }
        let e = (d - a).min(r);
        Some(r - (r * r - e * e).max(0.0).sqrt())
    }

    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.radius.is_finite() && self.radius > 0.0) {
            return Err(CamError::new("The tool has no diameter."));
        }
        if !(self.corner.is_finite() && self.corner >= 0.0 && self.corner <= self.radius + 1e-12) {
            return Err(CamError::new(
                "The tool's corner radius must be within its radius.",
            ));
        }
        if let Some(f) = &self.flank
            && !(f.tip.is_finite()
                && f.tip >= 0.0
                && f.slope > 0.0
                && f.slope < std::f64::consts::FRAC_PI_2
                && self.flank_start(f)[0] <= self.radius + 1e-12)
        {
            return Err(CamError::new(
                "The tool's tip must be narrower than the tool and its angle between 0 and 180 degrees.",
            ));
        }
        Ok(())
    }
}

/// Where a dropped cutter rests: the tip's height and the surface's
/// normal at the contact (a unit vector, up out of the part).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub z: f64,
    pub normal: [f64; 3],
}

impl Contact {
    /// The angle of the surface touched from the horizontal (degrees).
    pub fn slope(&self) -> f64 {
        self.normal[2].clamp(-1.0, 1.0).acos().to_degrees()
    }
}

#[derive(Clone, Debug)]
struct Facet {
    p: [P3; 3],
    /// The unit normal turned up; none for a triangle without area.
    n: Option<[f64; 3]>,
    /// Whether the triangle itself faces up (its corners counter-clockwise
    /// seen from above).
    up: bool,
    lo: [f64; 2],
    hi: [f64; 2],
    top: f64,
}

impl Facet {
    /// Whether it lies over a box its own box meets.
    fn meets(&self, [lo, hi]: [[f64; 2]; 2]) -> bool {
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let half = [(hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0];
        // Apart from it as seen along one of its sides?
        !(0..3).any(|k| {
            let (a, b) = (self.p[k], self.p[(k + 1) % 3]);
            let across = [a[1] - b[1], b[0] - a[0]];
            let at = |x: f64, y: f64| (x - mid[0]) * across[0] + (y - mid[1]) * across[1];
            let (side, tip) = (at(a[0], a[1]), self.p[(k + 2) % 3]);
            let tip = at(tip[0], tip[1]);
            let reach = half[0] * across[0].abs() + half[1] * across[1].abs();
            let slack = 1e-9 * (1.0 + reach);
            side.min(tip) > reach + slack || side.max(tip) < -reach - slack
        })
    }

    /// No contact of a cutter at `xy` with it is higher than this: its
    /// highest corner seen from the nearest place of its box.
    fn ceiling(&self, cutter: &SurfaceCutter, xy: [f64; 2]) -> f64 {
        ceiling(cutter, xy, [self.lo, self.hi], self.top)
    }
}

/// The highest the tip of a cutter at `xy` can be on something in a box
/// seen from above, no higher than `top`.
fn ceiling(cutter: &SurfaceCutter, xy: [f64; 2], [lo, hi]: [[f64; 2]; 2], top: f64) -> f64 {
    let off = |k: usize| (lo[k] - xy[k]).max(xy[k] - hi[k]).max(0.0);
    cutter
        .height_at(off(0).hypot(off(1)))
        .map_or(f64::NEG_INFINITY, |over| top - over)
}

/// A triangle mesh in the work coordinates, indexed in XY for the
/// drop-cutter.
#[derive(Clone, Debug)]
pub struct Surface {
    facets: Vec<Facet>,
    min: P3,
    max: P3,
    cell: f64,
    nx: usize,
    ny: usize,
    bins: Vec<Vec<u32>>,
    /// The highest corner of each bin's triangles, and the highest one that
    /// lies in the bin.
    tops: Vec<f64>,
    peaks: Vec<Option<P3>>,
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A level area of the surface facing up ([`Surface::level_areas`]): its
/// height and its triangles.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LevelArea {
    pub z: f64,
    pub facets: Vec<u32>,
}

/// The most a level strip may be from a curved face and be taken as a
/// piece of it (mm): a little more than the bodies' meshes are from their
/// faces (0.005 mm).
const CURVED_SAG: f64 = 0.006;

/// The least a normal goes up on a floor that is nearly level: 3 degrees.
const NEARLY_LEVEL: f64 = 0.998_629_5;

/// The most a mesh turns from one triangle of a curved face to the next
/// (radians): a little more than the bodies' meshes do (10 degrees).
const GENTLE: f64 = 0.21;

/// An edge of the mesh by its ends to 0.01 µm, whichever way it runs.
type EdgeKey = ([i64; 3], [i64; 3]);

fn edge_key(a: P3, b: P3) -> EdgeKey {
    let at = |p: P3| p.map(|v| (v * 1e5).round() as i64);
    let (a, b) = (at(a), at(b));
    if a <= b { (a, b) } else { (b, a) }
}

/// The area seen from above of what of a triangle lies below `z`.
fn area_below(p: &[P3; 3], z: f64) -> f64 {
    let whole = 0.5 * cross(sub(p[1], p[0]), sub(p[2], p[0]))[2].abs();
    let mut h = p.map(|p| p[2]);
    h.sort_by(f64::total_cmp);
    let [low, mid, high] = h;
    whole
        * if z >= high {
            1.0
        } else if z <= low {
            0.0
        } else if z <= mid {
            (z - low).powi(2) / ((mid - low) * (high - low))
        } else {
            1.0 - (high - z).powi(2) / ((high - mid) * (high - low))
        }
}

/// The distance from `q` to a triangle, both seen from above.
pub(crate) fn plan_distance(p: &[P3; 3], q: [f64; 2]) -> f64 {
    if inside_triangle(p, q) {
        return 0.0;
    }
    (0..3)
        .map(|k| {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            segment_distance(q, [a[0], a[1]], [b[0], b[1]])
        })
        .fold(f64::INFINITY, f64::min)
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The distance from `q` to the triangle `p` with the unit normal `n`.
fn triangle_distance(p: &[P3; 3], n: [f64; 3], q: P3) -> f64 {
    let sides = [0, 1, 2].map(|k| {
        let (a, b) = (p[k], p[(k + 1) % 3]);
        (a, sub(b, a), sub(q, a))
    });
    let turns = sides.map(|(_, e, v)| dot(cross(e, v), n));
    if turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0) {
        return dot(sides[0].2, n).abs();
    }
    sides
        .iter()
        .map(|(_, e, v)| {
            let len2 = dot(*e, *e);
            let t = if len2 > 0.0 {
                (dot(*v, *e) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = [v[0] - t * e[0], v[1] - t * e[1], v[2] - t * e[2]];
            dot(d, d).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

impl Surface {
    /// The surface of a mesh's triangles (those with an index past its
    /// points are left out).
    pub fn new(mesh: &TriMesh) -> Result<Surface, CamError> {
        let mut facets = Vec::new();
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for t in &mesh.triangles {
            if t.iter().any(|&i| i as usize >= mesh.vertices.len()) {
                continue;
            }
            let p = t.map(|i| mesh.vertices[i as usize]);
            if p.iter().flatten().any(|v| !v.is_finite()) {
                return Err(CamError::new(
                    "A surface of the operation has a point that is not a number.",
                ));
            }
            let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let len = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
            let n = (len > 1e-18).then(|| {
                let s = if c[2] < 0.0 { -1.0 / len } else { 1.0 / len };
                [c[0] * s, c[1] * s, c[2] * s]
            });
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            let mut top = f64::NEG_INFINITY;
            for q in &p {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
                top = top.max(q[2]);
                for k in 0..3 {
                    min[k] = min[k].min(q[k]);
                    max[k] = max[k].max(q[k]);
                }
            }
            let up = c[2] > 0.0;
            facets.push(Facet {
                p,
                n,
                up,
                lo,
                hi,
                top,
            });
        }
        if facets.is_empty() {
            return Err(CamError::new(
                "The operation's bodies have no surfaces to machine.",
            ));
        }
        let ex = (max[0] - min[0]).max(1e-9);
        let ey = (max[1] - min[1]).max(1e-9);
        let cell = (2.0 * (ex * ey / facets.len() as f64).sqrt())
            .max(ex.max(ey) / 1024.0)
            .max(1e-6);
        let nx = (ex / cell).floor() as usize + 1;
        let ny = (ey / cell).floor() as usize + 1;
        let mut bins: Vec<Vec<u32>> = vec![Vec::new(); nx * ny];
        let mut surface = Surface {
            facets: Vec::new(),
            min,
            max,
            cell,
            nx,
            ny,
            bins: Vec::new(),
            tops: vec![f64::NEG_INFINITY; nx * ny],
            peaks: vec![None; nx * ny],
        };
        for (index, f) in facets.iter().enumerate() {
            let (i0, j0) = surface.bin_of(f.lo);
            let (i1, j1) = surface.bin_of(f.hi);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    // A long thin triangle's box covers much it does not.
                    if (i0, j0) != (i1, j1) && !f.meets(surface.bin_box(j * nx + i)) {
                        continue;
                    }
                    bins[j * nx + i].push(index as u32);
                    let top = &mut surface.tops[j * nx + i];
                    *top = top.max(f.top);
                }
            }
            for v in &f.p {
                let (i, j) = surface.bin_of([v[0], v[1]]);
                let peak = &mut surface.peaks[j * nx + i];
                if peak.is_none_or(|p| p[2] < v[2]) {
                    *peak = Some(*v);
                }
            }
        }
        surface.facets = facets;
        surface.bins = bins;
        Ok(surface)
    }

    fn bin_of(&self, p: [f64; 2]) -> (usize, usize) {
        let i = ((p[0] - self.min[0]) / self.cell).floor();
        let j = ((p[1] - self.min[1]) / self.cell).floor();
        (
            (i.max(0.0) as usize).min(self.nx - 1),
            (j.max(0.0) as usize).min(self.ny - 1),
        )
    }

    /// The box round the triangles: `(min, max)`.
    pub fn bounds(&self) -> (P3, P3) {
        (self.min, self.max)
    }

    /// The heights of the level triangles (the floors of the part),
    /// highest first, each once.
    pub fn flats(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .facets
            .iter()
            .filter(|f| f.n.is_some_and(|n| n[2] > 1.0 - 1e-9))
            .map(|f| (f.p[0][2] + f.p[1][2] + f.p[2][2]) / 3.0)
            .collect();
        out.sort_by(|a, b| b.total_cmp(a));
        out.dedup_by(|a, b| (*a - *b).abs() <= 1e-6);
        out
    }

    /// The level areas facing up, highest first: the level triangles that
    /// share edges are one area. A level strip of a curved face (the top of
    /// a round, the bottom of a groove, meshed with a triangle's edge on
    /// each side of it) is none: it lies within [`CURVED_SAG`] of a curve
    /// that goes on into the triangles beside it.
    pub(crate) fn level_areas(&self) -> Vec<LevelArea> {
        let level = |f: &Facet| f.up && f.n.is_some_and(|n| n[2] > 1.0 - 1e-9);
        let height = |f: &Facet| (f.p[0][2] + f.p[1][2] + f.p[2][2]) / 3.0;
        // The triangles at each edge of the level ones.
        let mut edges: HashMap<EdgeKey, Vec<u32>> = HashMap::new();
        for f in self.facets.iter().filter(|f| level(f)) {
            for k in 0..3 {
                edges.entry(edge_key(f.p[k], f.p[(k + 1) % 3])).or_default();
            }
        }
        for (i, f) in self.facets.iter().enumerate() {
            if f.n.is_none() {
                continue;
            }
            for k in 0..3 {
                if let Some(at) = edges.get_mut(&edge_key(f.p[k], f.p[(k + 1) % 3])) {
                    at.push(i as u32);
                }
            }
        }
        let mut seen = vec![false; self.facets.len()];
        let mut out = Vec::new();
        for start in 0..self.facets.len() {
            if seen[start] || !level(&self.facets[start]) {
                continue;
            }
            seen[start] = true;
            let mut facets = vec![start as u32];
            let mut z = height(&self.facets[start]);
            let mut area = 0.0;
            let mut round = 0.0;
            // The edges on into gently sloping triangles, and their angles
            // weighted by the edges' lengths.
            let mut gentle = 0.0;
            let mut turned = 0.0;
            let mut next = 0;
            while next < facets.len() {
                let i = facets[next];
                next += 1;
                let f = &self.facets[i as usize];
                z = z.max(height(f));
                area += cross(sub(f.p[1], f.p[0]), sub(f.p[2], f.p[0]))[2] / 2.0;
                for k in 0..3 {
                    let (a, b) = (f.p[k], f.p[(k + 1) % 3]);
                    let mut border = true;
                    let mut slope: Option<f64> = None;
                    for &j in edges.get(&edge_key(a, b)).into_iter().flatten() {
                        if j == i {
                            continue;
                        }
                        let beside = &self.facets[j as usize];
                        if level(beside) {
                            border = false;
                            if !seen[j as usize] {
                                seen[j as usize] = true;
                                facets.push(j);
                            }
                        } else if beside.up
                            && let Some(n) = beside.n
                        {
                            slope = Some(n[2].clamp(-1.0, 1.0).acos());
                        }
                    }
                    if border {
                        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                        round += length;
                        if let Some(s) = slope.filter(|s| *s <= GENTLE) {
                            gentle += length;
                            turned += length * s;
                        }
                    }
                }
            }
            if gentle > 0.3 * round {
                // How far a curve through the edges of a strip as wide,
                // turning by that angle from one triangle to the next, is
                // from the strip.
                let width = 2.0 * area / round;
                if width / 2.0 * (turned / gentle / 4.0).tan() <= CURVED_SAG {
                    continue;
                }
            }
            facets.sort_unstable();
            out.push(LevelArea { z, facets });
        }
        out.sort_by(|a, b| b.z.total_cmp(&a.z));
        out
    }

    /// How many triangles there are: an area's are numbers below it.
    pub(crate) fn facet_count(&self) -> usize {
        self.facets.len()
    }

    /// The corners of a triangle.
    pub(crate) fn facet(&self, index: u32) -> &[P3; 3] {
        &self.facets[index as usize].p
    }

    /// Whether one of the triangles `marked` is within `reach` of `p` seen
    /// from above.
    pub(crate) fn near(&self, marked: &[bool], p: [f64; 2], reach: f64) -> bool {
        let (i0, j0) = self.bin_of([p[0] - reach, p[1] - reach]);
        let (i1, j1) = self.bin_of([p[0] + reach, p[1] + reach]);
        (j0..=j1).any(|j| {
            (i0..=i1).any(|i| {
                self.bins[j * self.nx + i].iter().any(|&index| {
                    marked[index as usize]
                        && plan_distance(&self.facets[index as usize].p, p) <= reach
                })
            })
        })
    }

    /// The triangles within `reach` of `p`, by their number, with their
    /// normals turned up; those without area left out.
    pub(crate) fn at(&self, p: P3, reach: f64) -> Vec<(u32, [f64; 3])> {
        let (lo, hi) = ([p[0] - reach, p[1] - reach], [p[0] + reach, p[1] + reach]);
        self.candidates(lo, hi)
            .into_iter()
            .filter_map(|index| {
                let f = &self.facets[index as usize];
                let n = f.n?;
                let away = f.lo[0] > hi[0]
                    || f.hi[0] < lo[0]
                    || f.lo[1] > hi[1]
                    || f.hi[1] < lo[1]
                    || f.top < p[2] - reach;
                (!away && triangle_distance(&f.p, n, p) <= reach).then_some((index, n))
            })
            .collect()
    }

    /// The triangles near the box `[lo, hi]` in XY, by their number.
    pub(crate) fn touching(&self, lo: [f64; 2], hi: [f64; 2]) -> Vec<u32> {
        self.candidates(lo, hi)
    }

    /// [`Surface::flats`] with at least `area` of level triangles (mm2)
    /// each: heights within 0.001 mm of the highest of them count as one.
    pub(crate) fn wide_flats(&self, area: f64) -> Vec<f64> {
        self.level_heights()
            .into_iter()
            .filter(|f| f.area >= area)
            .map(|f| f.z)
            .collect()
    }

    /// The heights [`Surface::wide_flats`] leaves out, each with the middle
    /// of its largest triangle.
    pub(crate) fn small_flats(&self, area: f64) -> Vec<P3> {
        self.level_heights()
            .into_iter()
            .filter(|f| f.area < area)
            .map(|f| [f.at[0], f.at[1], f.z])
            .collect()
    }

    /// The heights of the level triangles, highest first, those within
    /// 0.001 mm of the highest of them as one.
    fn level_heights(&self) -> Vec<LevelHeight> {
        let mut level: Vec<LevelHeight> = self
            .facets
            .iter()
            .filter(|f| f.n.is_some_and(|n| n[2] > 1.0 - 1e-9))
            .map(|f| {
                let c = cross(sub(f.p[1], f.p[0]), sub(f.p[2], f.p[0]));
                let middle = |k: usize| (f.p[0][k] + f.p[1][k] + f.p[2][k]) / 3.0;
                let area = 0.5 * c[2].abs();
                LevelHeight {
                    z: middle(2),
                    area,
                    at: [middle(0), middle(1)],
                    largest: area,
                }
            })
            .collect();
        level.sort_by(|a, b| b.z.total_cmp(&a.z));
        let mut out: Vec<LevelHeight> = Vec::new();
        for f in level {
            match out.last_mut() {
                Some(last) if last.z - f.z <= 1e-3 => {
                    last.area += f.area;
                    if f.largest > last.largest {
                        (last.largest, last.at) = (f.largest, f.at);
                    }
                }
                _ => out.push(f),
            }
        }
        out
    }

    /// Heights at most `apart` one below the other over the areas of at
    /// least `area` (mm2) that are nearly level ([`NEARLY_LEVEL`]) but not
    /// quite: a floor with a fall. The highest is at the area's top.
    pub(crate) fn falling_floors(&self, area: f64, apart: f64) -> Vec<f64> {
        let gentle: Vec<&Facet> = self
            .facets
            .iter()
            .filter(|f| f.up && f.n.is_some_and(|n| n[2] >= NEARLY_LEVEL))
            .collect();
        let mut beside: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
        for (i, f) in gentle.iter().enumerate() {
            for k in 0..3 {
                let key = edge_key(f.p[k], f.p[(k + 1) % 3]);
                beside.entry(key).or_default().push(i);
            }
        }
        let mut seen = vec![false; gentle.len()];
        let mut out = Vec::new();
        for start in 0..gentle.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut one = vec![start];
            let mut next = 0;
            while let Some(&i) = one.get(next) {
                next += 1;
                let p = &gentle[i].p;
                for k in 0..3 {
                    for &j in &beside[&edge_key(p[k], p[(k + 1) % 3])] {
                        if !std::mem::replace(&mut seen[j], true) {
                            one.push(j);
                        }
                    }
                }
            }
            // How much of it, seen from above, lies below a height.
            let below = |z: f64| -> f64 {
                let of = |&i: &usize| area_below(&gentle[i].p, z);
                one.iter().map(of).sum()
            };
            if below(f64::INFINITY) < area {
                continue;
            }
            let heights = || one.iter().flat_map(|&i| gentle[i].p.map(|p| p[2]));
            let lo = heights().fold(f64::INFINITY, f64::min);
            let hi = heights().fold(f64::NEG_INFINITY, f64::max);
            if hi - lo <= 1e-3 {
                continue;
            }
            let n = ((hi - lo) / apart).ceil().max(1.0);
            for k in 0..n as usize {
                let z = hi - (hi - lo) * k as f64 / n;
                // (Not for a last little corner of it.)
                if below(z) < area {
                    break;
                }
                out.push(z);
            }
        }
        out.sort_by(|a, b| b.total_cmp(a));
        out
    }

    /// The triangles whose boxes meet the box `[lo, hi]` in XY.
    fn candidates(&self, lo: [f64; 2], hi: [f64; 2]) -> Vec<u32> {
        let (i0, j0) = self.bin_of(lo);
        let (i1, j1) = self.bin_of(hi);
        let mut out = Vec::new();
        for j in j0..=j1 {
            for i in i0..=i1 {
                out.extend_from_slice(&self.bins[j * self.nx + i]);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The bins the box `[lo, hi]` meets.
    fn bins_round(
        &self,
        lo: [f64; 2],
        hi: [f64; 2],
    ) -> impl Iterator<Item = usize> + Clone + use<> {
        let (i0, j0) = self.bin_of(lo);
        let (i1, j1) = self.bin_of(hi);
        let nx = self.nx;
        (j0..=j1).flat_map(move |j| (i0..=i1).map(move |i| j * nx + i))
    }

    /// The triangles in these bins `cutter` at `xy` may touch with its tip
    /// at `least` or higher, some of them more than once.
    fn within(
        &self,
        cutter: &SurfaceCutter,
        xy: [f64; 2],
        bins: impl Iterator<Item = usize>,
        least: f64,
    ) -> Vec<u32> {
        let mut out = Vec::new();
        for b in bins {
            if ceiling(cutter, xy, self.bin_box(b), self.tops[b]) < least {
                continue;
            }
            let reached = |&&index: &&u32| self.facets[index as usize].ceiling(cutter, xy) >= least;
            out.extend(self.bins[b].iter().filter(reached));
        }
        out
    }

    /// The box of a bin, wide enough for what the bins at the rim take from
    /// beyond it.
    fn bin_box(&self, b: usize) -> [[f64; 2]; 2] {
        let (i, j) = (b % self.nx, b / self.nx);
        let lo = [
            self.min[0] + i as f64 * self.cell,
            self.min[1] + j as f64 * self.cell,
        ];
        let slack = 1e-9 * (1.0 + self.cell);
        [
            [lo[0] - slack, lo[1] - slack],
            [lo[0] + self.cell + slack, lo[1] + self.cell + slack],
        ]
    }

    /// Where `cutter` comes to rest when it comes down its axis at `xy`:
    /// the highest of its contacts with the triangles' corners, edges and
    /// insides; none when nothing is under it.
    pub fn drop_cutter(&self, cutter: &SurfaceCutter, xy: [f64; 2]) -> Option<Contact> {
        let mut best = self.drop_end(cutter, xy);
        if let Some([radius, over]) = cutter.shank {
            let held = self.drop_end(&SurfaceCutter::flat(radius), xy);
            better(&mut best, held.map(|c| Contact { z: c.z - over, ..c }));
        }
        best
    }

    /// [`Surface::drop_cutter`] of the cutter's end alone.
    fn drop_end(&self, cutter: &SurfaceCutter, xy: [f64; 2]) -> Option<Contact> {
        let [x, y] = xy;
        let rr = cutter.radius + RIM;
        if x + rr < self.min[0]
            || x - rr > self.max[0]
            || y + rr < self.min[1]
            || y - rr > self.max[1]
        {
            return None;
        }
        // It rests at least as high as on any corner: most triangles are
        // out of reach from there, without working out their contacts.
        let on_corner = |v: &P3| {
            cutter
                .height_at((v[0] - x).hypot(v[1] - y))
                .map_or(f64::NEG_INFINITY, |over| v[2] - over)
        };
        let round = self.bins_round([x - rr, y - rr], [x + rr, y + rr]);
        let least = round
            .clone()
            .filter_map(|b| self.peaks[b].as_ref().map(on_corner))
            .fold(f64::NEG_INFINITY, f64::max);
        let mut near = self.within(cutter, xy, round, least - CLEAR);
        let least = near
            .iter()
            .flat_map(|&index| &self.facets[index as usize].p)
            .map(on_corner)
            .fold(least, f64::max)
            - CLEAR;
        near.retain(|&index| self.facets[index as usize].ceiling(cutter, xy) >= least);
        near.sort_unstable();
        near.dedup();
        let mut best: Option<Contact> = None;
        for index in near {
            let f = &self.facets[index as usize];
            if f.hi[0] < x - rr || f.lo[0] > x + rr || f.hi[1] < y - rr || f.lo[1] > y + rr {
                continue;
            }
            // No contact with a triangle can be above its highest corner.
            if best.is_some_and(|b| f.top < b.z - TIE) {
                continue;
            }
            for k in 0..3 {
                better(&mut best, vertex_contact(cutter, xy, f.p[k]));
                better(
                    &mut best,
                    edge_contact(cutter, xy, f.p[k], f.p[(k + 1) % 3]),
                );
            }
            better(&mut best, facet_contact(cutter, xy, f));
        }
        best
    }
}

/// The level triangles at a height ([`Surface::level_heights`]).
struct LevelHeight {
    z: f64,
    /// Of them all together (mm2).
    area: f64,
    /// The middle of the largest of them, and its area.
    at: [f64; 2],
    largest: f64,
}

impl Surface {
    /// Whether `cutter` at `xy` comes to rest above `z`: what
    /// [`Surface::drop_cutter`] says, sooner.
    pub(crate) fn rests_above(&self, cutter: &SurfaceCutter, xy: [f64; 2], z: f64) -> bool {
        self.end_rests_above(cutter, xy, z)
            || cutter.shank.is_some_and(|[radius, over]| {
                self.end_rests_above(&SurfaceCutter::flat(radius), xy, z + over)
            })
    }

    fn end_rests_above(&self, cutter: &SurfaceCutter, xy: [f64; 2], z: f64) -> bool {
        let [x, y] = xy;
        let rr = cutter.radius + RIM;
        let mut round = self.bins_round([x - rr, y - rr], [x + rr, y + rr]);
        let over = |v: &P3| {
            cutter
                .height_at((v[0] - x).hypot(v[1] - y))
                .is_some_and(|h| v[2] - h > z)
        };
        if round
            .clone()
            .any(|b| self.peaks[b].as_ref().is_some_and(over))
        {
            return true;
        }
        round.any(|b| {
            ceiling(cutter, xy, self.bin_box(b), self.tops[b]) > z
                && self.bins[b].iter().any(|&index| {
                    let f = &self.facets[index as usize];
                    f.ceiling(cutter, xy) > z
                        && (f.p.iter().any(over)
                            || facet_contact(cutter, xy, f).is_some_and(|c| c.z > z)
                            || (0..3).any(|k| {
                                edge_contact(cutter, xy, f.p[k], f.p[(k + 1) % 3])
                                    .is_some_and(|c| c.z > z)
                            }))
                })
        })
    }

    /// What `cutter` at `xy` with its tip at `z` runs into: of the
    /// triangles it would have to be lifted off, the one with the least
    /// lift; none when it is free there. The ground beside the cutter at
    /// that height, where [`Surface::drop_cutter`] may rest on a ledge
    /// higher up.
    pub(crate) fn run_into(&self, cutter: &SurfaceCutter, xy: [f64; 2], z: f64) -> Option<Contact> {
        let end = self.end_runs_into(cutter, xy, z);
        let shank = cutter.shank.and_then(|[radius, over]| {
            self.end_runs_into(&SurfaceCutter::flat(radius), xy, z + over)
                .map(|c| Contact { z: c.z - over, ..c })
        });
        match (end, shank) {
            (Some(e), Some(s)) if s.z < e.z => Some(s),
            (end, shank) => end.or(shank),
        }
    }

    fn end_runs_into(&self, cutter: &SurfaceCutter, xy: [f64; 2], z: f64) -> Option<Contact> {
        let [x, y] = xy;
        let rr = cutter.radius + RIM;
        let mut least: Option<Contact> = None;
        let round = self.bins_round([x - rr, y - rr], [x + rr, y + rr]);
        let mut near = self.within(cutter, xy, round, z - CLEAR);
        near.sort_unstable();
        near.dedup();
        for index in near {
            let f = &self.facets[index as usize];
            if f.top <= z
                || f.hi[0] < x - rr
                || f.lo[0] > x + rr
                || f.hi[1] < y - rr
                || f.lo[1] > y + rr
            {
                continue;
            }
            let mut rest: Option<Contact> = None;
            for k in 0..3 {
                better(&mut rest, vertex_contact(cutter, xy, f.p[k]));
                better(
                    &mut rest,
                    edge_contact(cutter, xy, f.p[k], f.p[(k + 1) % 3]),
                );
            }
            better(&mut rest, facet_contact(cutter, xy, f));
            if let Some(c) = rest
                && c.z > z
                && least.is_none_or(|l| {
                    c.z < l.z - TIE || ((c.z - l.z).abs() <= TIE && c.normal[2] < l.normal[2])
                })
            {
                least = Some(c);
            }
        }
        least
    }
}

/// How much of a finishing's cut (mm) a shank wider than the cutter holds
/// off the surface, `[side, lift]` the stock left beside and under the tool:
/// where the shank rests on the part and the cutter's end does not.
pub fn held_by_shank(
    surface: &Surface,
    tool: &Tool,
    [side, lift]: [f64; 2],
    path: &Toolpath,
) -> Result<f64, CamError> {
    if tool.wide_shank().is_none() {
        return Ok(0.0);
    }
    // As far off as counts as resting (mm).
    const NEAR: f64 = 0.05;
    let end = SurfaceCutter::of_tool(tool)?;
    let whole = end.under_shank_of(tool).wider(side + NEAR);
    let end = end.wider(side + NEAR);
    let mut held = 0.0;
    let mut at: Option<P3> = None;
    for m in &path.moves {
        let Some(from) = at.replace(m.to()) else {
            continue;
        };
        if matches!(m, Move::Rapid { .. }) {
            continue;
        }
        let mut p = from;
        for q in move_points(from, m, 0.05) {
            let long = (q[0] - p[0]).hypot(q[1] - p[1]);
            let n = (long / 0.5).ceil().max(1.0);
            for k in 0..n as usize {
                let t = (k as f64 + 0.5) / n;
                let c = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
                let z = c[2] - lift - NEAR;
                let xy = [c[0], c[1]];
                if surface.rests_above(&whole, xy, z) && !surface.rests_above(&end, xy, z) {
                    held += long / n;
                }
            }
            p = q;
        }
    }
    Ok(held)
}
/// How far a triangle must be out of reach to be passed over (mm): more
/// than the rounding of a contact, which counts most at the rim, where the
/// end is upright.
const CLEAR: f64 = 1e-5;

/// Contacts this close in height are the same height (mm).
const TIE: f64 = 1e-12;

/// Of two contacts at the same height, one is steeper when the Z of its
/// normal is this much smaller: a bull nose's edge contact a micrometre
/// into its corner rises as little as the tie, and is the flat's.
const STEEPER: f64 = 1e-9;

/// Keeps the higher contact; of two at the same height the steeper surface
/// (a flat end mill's rim on a wall's top edge rather than its flat on the
/// top beside it, so that a waterline along the wall sees the wall); of
/// two as steep, the one whose normal points more nearly up (a facet's
/// exact normal rather than an edge's contact found a hair into a bull
/// nose's corner).
fn better(best: &mut Option<Contact>, found: Option<Contact>) {
    if let Some(c) = found
        && best.is_none_or(|b| {
            let tie = (c.z - b.z).abs() <= TIE;
            let steeper = c.normal[2] < b.normal[2] - STEEPER;
            let as_steep = (c.normal[2] - b.normal[2]).abs() <= STEEPER;
            c.z > b.z + TIE || (tie && (steeper || (as_steep && c.normal[2] > b.normal[2])))
        })
    {
        *best = Some(c);
    }
}

/// How far inside a flat end mill's rim a contact still counts as on the
/// rim (mm): the waterlines' points are found that close to it.
const RIM_BAND: f64 = 1e-6;

/// The surface's normal at a contact point `p`, `d` from the axis at `xy`,
/// with the tip at `tip`: up where the flat of the end touches, else from
/// the contact to the center of the corner's circle there (level, toward
/// the axis, on a flat end mill's sharp rim: a wall it runs along).
fn contact_normal(c: &SurfaceCutter, xy: [f64; 2], p: P3, d: f64, tip: f64) -> [f64; 3] {
    let a = c.flat_radius();
    let sharp = c.corner <= 1e-12;
    if let Some(f) = &c.flank
        && d >= 1e-15
        && d >= c.flank_start(f)[0] - RIM_BAND
    {
        // The flank's own normal; level at its upper rim, as on a flat end
        // mill's: a wall it runs along.
        let (out, up) = if d >= c.radius - RIM_BAND {
            (1.0, 0.0)
        } else {
            f.slope.sin_cos()
        };
        return [-(p[0] - xy[0]) / d * out, -(p[1] - xy[1]) / d * out, up];
    }
    let on_flat = if c.flank.is_some() {
        d <= a + 1e-12
    } else if sharp {
        d < c.radius - RIM_BAND
    } else {
        d <= a + 1e-12
    };
    if on_flat || d < 1e-15 {
        return [0.0, 0.0, 1.0];
    }
    let ux = (p[0] - xy[0]) / d;
    let uy = (p[1] - xy[1]) / d;
    if sharp {
        return [-ux, -uy, 0.0];
    }
    let q = [xy[0] + a * ux, xy[1] + a * uy, tip + c.corner];
    let v = sub(q, p);
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-15 {
        return [0.0, 0.0, 1.0];
    }
    [v[0] / len, v[1] / len, v[2] / len]
}

/// The cutter on a corner of a triangle.
fn vertex_contact(c: &SurfaceCutter, xy: [f64; 2], v: P3) -> Option<Contact> {
    let d = (v[0] - xy[0]).hypot(v[1] - xy[1]);
    let h = c.height_at(d)?;
    let tip = v[2] - h;
    Some(Contact {
        z: tip,
        normal: contact_normal(c, xy, v, d, tip),
    })
}

/// The cutter on the inside of a triangle (see the module documentation).
fn facet_contact(c: &SurfaceCutter, xy: [f64; 2], f: &Facet) -> Option<Contact> {
    let n = f.n?;
    if n[2] < 1e-9 {
        return None;
    }
    let s = n[0].hypot(n[1]);
    let a = c.flat_radius();
    let r = c.corner;
    // Uphill, where the end touches a tilted plane first.
    let (ux, uy) = if s > 1e-12 {
        (-n[0] / s, -n[1] / s)
    } else {
        (0.0, 0.0)
    };
    let plane = n[0] * f.p[0][0] + n[1] * f.p[0][1] + n[2] * f.p[0][2];
    if let Some(flank) = &c.flank
        && s > flank.slope.sin()
    {
        // Steeper than the flank: the flank's upper rim, uphill, touches.
        let over = c.height_at(c.radius)?;
        let z = (plane - n[0] * xy[0] - n[1] * xy[1] + c.radius * s) / n[2] - over;
        let rim = [xy[0] + c.radius * ux, xy[1] + c.radius * uy];
        return inside_triangle(&f.p, rim).then_some(Contact { z, normal: n });
    }
    let z = (plane - n[0] * xy[0] - n[1] * xy[1] + a * s + r * (1.0 - n[2])) / n[2];
    let cc = [xy[0] + a * ux - r * n[0], xy[1] + a * uy - r * n[1]];
    inside_triangle(&f.p, cc).then_some(Contact { z, normal: n })
}

/// Whether `q` is inside the triangle seen from above (its edges count).
fn inside_triangle(p: &[P3; 3], q: [f64; 2]) -> bool {
    let side = |a: P3, b: P3| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    let d0 = side(p[0], p[1]);
    let d1 = side(p[1], p[2]);
    let d2 = side(p[2], p[0]);
    let tol = 1e-12;
    (d0 >= -tol && d1 >= -tol && d2 >= -tol) || (d0 <= tol && d1 <= tol && d2 <= tol)
}

/// The cutter on an edge from `p0` to `p1` (its ends are corners, found
/// on their own): the highest point of the concave tip height along the
/// edge inside it.
fn edge_contact(c: &SurfaceCutter, xy: [f64; 2], p0: P3, p1: P3) -> Option<Contact> {
    let ex = p1[0] - p0[0];
    let ey = p1[1] - p0[1];
    let lh = ex.hypot(ey);
    if lh < 1e-12 {
        return None;
    }
    let (ux, uy) = (ex / lh, ey / lh);
    let ax = xy[0] - p0[0];
    let ay = xy[1] - p0[1];
    // Along the edge from p0 to the foot of the axis, and across to it.
    let s0 = ax * ux + ay * uy;
    let w = (ax * uy - ay * ux).abs();
    let reach = c.radius + RIM;
    if w > reach {
        return None;
    }
    let rho = (reach * reach - w * w).max(0.0).sqrt();
    let lo = (s0 - rho).max(0.0);
    let hi = (s0 + rho).min(lh);
    if lo > hi {
        return None;
    }
    let m = (p1[2] - p0[2]) / lh;
    // Between `lo` and `hi` the edge is within the reach: rounding may not
    // take it past the rim. A flat end mill rests on the very end of the
    // chord, and lost that contact where the distance came out a digit
    // longer (mitcad#6226).
    let tip_at = |s: f64| {
        let ds = s - s0;
        // (On the rim itself rounding puts it a hair past the reach: still
        // a contact, or a flat end would go down beside the edge.)
        c.height_at((w * w + ds * ds).sqrt().min(reach))
            .map_or(f64::NEG_INFINITY, |h| p0[2] + m * s - h)
    };
    let s = if c.is_ball() {
        // The center of the ball on the cylinder of its radius round the
        // edge: highest where the slope along the edge meets the circle's.
        let rr = (c.radius * c.radius - w * w).max(0.0).sqrt();
        s0 + m * rr / (1.0 + m * m).sqrt()
    } else if c.is_flat() {
        // The disc's chord along the edge: its higher end.
        if m > 0.0 {
            s0 + rho
        } else if m < 0.0 {
            s0 - rho
        } else {
            s0.clamp(lo, hi)
        }
    } else if let (Some(f), true) = (&c.flank, c.corner <= 1e-12) {
        // Over the tip's disc the edge's own climb counts, to the end of
        // the chord; on the flank as far as it climbs less than the edge,
        // to the rim where the edge is the steeper.
        let chord = (f.tip * f.tip - w * w).max(0.0).sqrt();
        let rise = f.slope.tan();
        let along = if m.abs() >= rise {
            rho
        } else {
            (w * m.abs() / (rise * rise - m * m).sqrt())
                .max(chord)
                .min(rho)
        };
        if m > 0.0 {
            s0 + along
        } else if m < 0.0 {
            s0 - along
        } else if chord > 0.0 {
            // Level over the disc: any place of the chord.
            s0.clamp(lo, hi).clamp(s0 - chord, s0 + chord)
        } else {
            s0
        }
    } else {
        golden_max(lo, hi, tip_at)
    };
    if s.is_nan() || s < lo || s > hi {
        // The highest point is past an end of the edge: a corner's.
        return None;
    }
    let z = tip_at(s);
    if !z.is_finite() {
        return None;
    }
    let p = [p0[0] + ux * s, p0[1] + uy * s, p0[2] + m * s];
    let ds = s - s0;
    let d = (w * w + ds * ds).sqrt();
    Some(Contact {
        z,
        normal: contact_normal(c, xy, p, d, z),
    })
}

/// The highest point of a concave function on `[lo, hi]` by golden
/// section.
fn golden_max(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    const G: f64 = 0.618_033_988_749_894_9;
    let mut a = hi - G * (hi - lo);
    let mut b = lo + G * (hi - lo);
    let mut fa = f(a);
    let mut fb = f(b);
    for _ in 0..200 {
        if hi - lo <= 1e-13 * (1.0 + hi.abs().max(lo.abs())) {
            break;
        }
        if fa < fb {
            lo = a;
            a = b;
            fa = fb;
            b = lo + G * (hi - lo);
            fb = f(b);
        } else {
            hi = b;
            b = a;
            fb = fa;
            a = hi - G * (hi - lo);
            fa = f(a);
        }
    }
    let mut best = (lo, f(lo));
    for t in [a, b, hi] {
        let v = f(t);
        if v > best.1 {
            best = (t, v);
        }
    }
    best.0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A mesh of the triangles given as corner triples.
    pub(crate) fn mesh_of(triangles: &[[P3; 3]]) -> TriMesh {
        let mut mesh = TriMesh::default();
        for t in triangles {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend_from_slice(t);
            mesh.triangles.push([base, base + 1, base + 2]);
        }
        mesh
    }

    /// The plane `z = z0 + gx x + gy y` over `[-size, size]` squared, as
    /// two triangles.
    fn plane(z0: f64, gx: f64, gy: f64, size: f64) -> TriMesh {
        let p = |x: f64, y: f64| [x, y, z0 + gx * x + gy * y];
        mesh_of(&[
            [p(-size, -size), p(size, -size), p(size, size)],
            [p(-size, -size), p(size, size), p(-size, size)],
        ])
    }

    /// A sphere of `radius` about `center`, `rings` from pole to pole and
    /// `segments` round, every vertex on the sphere (the mesh inside it).
    pub(crate) fn sphere(center: P3, radius: f64, rings: usize, segments: usize) -> TriMesh {
        let mut mesh = TriMesh::default();
        let point = |i: usize, k: usize| {
            let phi = std::f64::consts::PI * i as f64 / rings as f64;
            let theta = std::f64::consts::TAU * k as f64 / segments as f64;
            [
                center[0] + radius * phi.sin() * theta.cos(),
                center[1] + radius * phi.sin() * theta.sin(),
                center[2] + radius * phi.cos(),
            ]
        };
        for i in 0..=rings {
            for k in 0..segments {
                mesh.vertices.push(point(i, k));
            }
        }
        let at = |i: usize, k: usize| (i * segments + k % segments) as u32;
        for i in 0..rings {
            for k in 0..segments {
                mesh.triangles
                    .push([at(i, k), at(i + 1, k), at(i + 1, k + 1)]);
                mesh.triangles
                    .push([at(i, k), at(i + 1, k + 1), at(i, k + 1)]);
            }
        }
        mesh
    }

    /// The tip's height of a cutter on a plane with the unit normal `n`
    /// through the origin's height `z0`, in closed form.
    fn on_plane(c: &SurfaceCutter, n: P3, z0: f64, xy: [f64; 2]) -> f64 {
        let s = n[0].hypot(n[1]);
        (n[2] * z0 - n[0] * xy[0] - n[1] * xy[1] + c.flat_radius() * s + c.corner * (1.0 - n[2]))
            / n[2]
    }

    fn cutters() -> [SurfaceCutter; 3] {
        [
            SurfaceCutter::flat(3.0),
            SurfaceCutter::ball(3.0),
            SurfaceCutter::bull(3.0, 1.0),
        ]
    }

    #[test]
    fn a_cutter_rests_on_a_tilted_plane_as_its_normal_says() {
        let (gx, gy) = (0.3, -0.2);
        let surface = Surface::new(&plane(1.5, gx, gy, 40.0)).unwrap();
        let len = (gx * gx + gy * gy + 1.0_f64).sqrt();
        let n = [-gx / len, -gy / len, 1.0 / len];
        for c in cutters() {
            for xy in [[0.0, 0.0], [7.3, -4.1], [-12.0, 9.5], [20.0, 20.0]] {
                let got = surface.drop_cutter(&c, xy).unwrap();
                let want = on_plane(&c, n, 1.5, xy);
                assert!(
                    (got.z - want).abs() < 1e-6,
                    "{c:?} at {xy:?}: {} not {want}",
                    got.z
                );
                assert!((got.slope() - n[2].acos().to_degrees()).abs() < 1e-6);
            }
        }
        // Level: every cutter's tip on the plane, its normal up.
        let surface = Surface::new(&plane(-2.0, 0.0, 0.0, 10.0)).unwrap();
        for c in cutters() {
            let got = surface.drop_cutter(&c, [1.0, 2.0]).unwrap();
            assert!((got.z + 2.0).abs() < 1e-6);
            assert!(got.slope() < 1e-9, "{c:?}: {got:?}");
        }
        // Beyond the plane's edge by more than the radius: nothing under it.
        assert!(
            surface
                .drop_cutter(&SurfaceCutter::flat(3.0), [13.1, 0.0])
                .is_none()
        );
        // Within the radius of the edge: the rim (flat) or the corner on the
        // edge.
        let z = surface
            .drop_cutter(&SurfaceCutter::ball(3.0), [12.0, 0.0])
            .unwrap()
            .z;
        assert!((z - (-2.0 - 3.0 + (9.0_f64 - 4.0).sqrt())).abs() < 1e-6);
        let z = surface
            .drop_cutter(&SurfaceCutter::flat(3.0), [12.5, 0.0])
            .unwrap()
            .z;
        assert!((z + 2.0).abs() < 1e-6);
    }

    /// A ball resting on a point is a sphere of its radius about the point,
    /// and a bull nose's tip over a point follows its torus.
    #[test]
    fn a_cutter_over_a_point_follows_its_end() {
        let v = [1.0, 2.0, 3.0];
        let mesh = mesh_of(&[[v, v, v]]);
        let surface = Surface::new(&mesh).unwrap();
        for c in cutters() {
            for d in [0.0, 0.5, 1.9, 2.5, 2.999] {
                let got = surface.drop_cutter(&c, [1.0 + d, 2.0]).unwrap().z;
                let want = 3.0 - c.height_at(d).unwrap();
                assert!((got - want).abs() < 1e-6, "{c:?} at {d}");
            }
            assert!(surface.drop_cutter(&c, [4.1, 2.0]).is_none());
        }
        let ball = surface
            .drop_cutter(&SurfaceCutter::ball(3.0), [3.0, 2.0])
            .unwrap()
            .z;
        assert!((ball - (3.0 - 3.0 + (9.0_f64 - 4.0).sqrt())).abs() < 1e-6);
    }

    /// Over a sloping edge the ball's center is on the cylinder of its
    /// radius round the edge; the bull nose's tip is the highest of the
    /// torus' heights along the edge.
    #[test]
    fn a_cutter_over_an_edge_rests_at_its_highest_point() {
        let (p0, p1) = ([-10.0, 0.0, 0.0], [10.0, 0.0, 5.0]);
        // A sliver under the edge: its inside is only the edge itself.
        let mesh = mesh_of(&[[p0, p1, [10.0, 0.0, 5.0 - 1e-12]]]);
        let surface = Surface::new(&mesh).unwrap();
        let (r, w) = (3.0_f64, 1.2_f64);
        // The ball: its center `r` from the edge's line, `w` across.
        let got = surface
            .drop_cutter(&SurfaceCutter::ball(r), [0.0, w])
            .unwrap()
            .z;
        let slope: f64 = 5.0 / 20.0;
        let along = 1.0 / (1.0 + slope * slope).sqrt();
        // The line at x: z = 2.5 + slope x; the center at height
        // z(x) + sqrt(r^2 - w^2) / cos(angle) above the line at x = 0.
        let want = 2.5 + (r * r - w * w).sqrt() / along - r;
        assert!((got - want).abs() < 1e-6, "{got} not {want}");
        // The bull nose against a brute-force search along the edge.
        let c = SurfaceCutter::bull(3.0, 1.0);
        let got = surface.drop_cutter(&c, [0.0, w]).unwrap().z;
        let mut want = f64::NEG_INFINITY;
        for i in 0..=2_000_000 {
            let x = -10.0 + 20.0 * i as f64 / 2_000_000.0;
            if let Some(h) = c.height_at(x.hypot(w)) {
                want = want.max(2.5 + slope * x - h);
            }
        }
        assert!((got - want).abs() < 1e-6, "{got} not {want}");
    }

    /// A flat end mill beside a sloping edge rests with its rim on it,
    /// wherever the axis is: the contact is not lost to rounding, which
    /// left holes in the walls' corners (mitcad#6226).
    #[test]
    fn a_flat_end_mill_keeps_its_rim_on_a_sloping_edge() {
        let r = 3.0;
        // The corner of a box with a draft angle, the side of a cone and
        // the corner of a leaning block.
        for (p0, p1) in [
            ([-10.0, -7.0, 0.0], [-11.05, -8.05, -12.0]),
            ([0.0, 0.0, 0.0], [9.469, 3.214, -20.0]),
            ([3.0, 3.0, 10.0], [0.0, 0.0, 0.0]),
        ] {
            // A sliver on the edge: its inside is only the edge itself.
            let mesh = mesh_of(&[[p0, p1, [p1[0], p1[1], p1[2] - 1e-12]]]);
            let surface = Surface::new(&mesh).unwrap();
            let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
            for i in 1..40 {
                let t = f64::from(i) / 40.0;
                let on = [p0[0] + t * dx, p0[1] + t * dy];
                // The axis a radius from the point, the edge's lower end
                // on the axis's side: the point is the chord's upper end.
                for k in -44..=44 {
                    let a = dy.atan2(dx) + f64::from(2 * k).to_radians();
                    let xy = [on[0] + r * a.cos(), on[1] + r * a.sin()];
                    let got = surface.drop_cutter(&SurfaceCutter::flat(r), xy).unwrap();
                    let want = p0[2] + t * (p1[2] - p0[2]);
                    assert!(
                        (got.z - want).abs() < 1e-5,
                        "{} not {want} at {xy:?}",
                        got.z
                    );
                }
            }
        }
    }

    /// On a sphere's mesh (every corner on the sphere): where the cutter's
    /// corner circle points at a corner of the mesh, through the sphere's
    /// center, the cutter rests on the sphere exactly; elsewhere never
    /// above it, and below it by at most the mesh's deviation.
    #[test]
    fn a_cutter_rests_on_a_sphere() {
        let (center, radius) = ([2.0, -1.0, -20.0], 10.0);
        let (rings, segments) = (24, 48);
        let mesh = sphere(center, radius, rings, segments);
        let surface = Surface::new(&mesh).unwrap();
        // The largest distance of a triangle from the sphere (the sag of
        // the longest chord).
        let step = std::f64::consts::PI / rings as f64;
        let deviation = radius * (1.0 - (step / 2.0_f64.sqrt()).cos()) * 2.0;
        for c in cutters() {
            let a = c.flat_radius();
            let r = c.corner;
            // At the mesh's corners on the upper half.
            for i in 1..rings / 2 {
                for k in [0, 7, 19, 30] {
                    let v = mesh.vertices[i * segments + k];
                    let u = sub(v, center).map(|q| q / radius);
                    let horizontal = u[0].hypot(u[1]);
                    // The corner circle's center along the normal at v,
                    // and the axis `a` farther out.
                    let q = [
                        center[0] + (radius + r) * u[0],
                        center[1] + (radius + r) * u[1],
                        center[2] + (radius + r) * u[2],
                    ];
                    let xy = [q[0] + a * u[0] / horizontal, q[1] + a * u[1] / horizontal];
                    let got = surface.drop_cutter(&c, xy).unwrap().z;
                    let want = q[2] - r;
                    assert!(
                        (got - want).abs() < 1e-6,
                        "{c:?} at ring {i}: {got} not {want}"
                    );
                }
            }
            // Between the corners: within the deviation below the sphere.
            for xy in [[2.3, -0.4], [5.0, 3.0], [-4.0, -6.5]] {
                let got = surface.drop_cutter(&c, xy).unwrap().z;
                let dx = xy[0] - center[0];
                let dy = xy[1] - center[1];
                let d = dx.hypot(dy);
                let want = if d <= a {
                    center[2] + radius
                } else {
                    center[2] + ((radius + r).powi(2) - (d - a).powi(2)).sqrt() - r
                };
                assert!(got <= want + 1e-9, "{c:?} above the sphere at {xy:?}");
                assert!(got >= want - deviation, "{c:?} too low at {xy:?}");
            }
        }
    }

    /// The cutters with a cone: sharp, with a flat tip, and one grown by a
    /// stock to leave.
    fn cones() -> [SurfaceCutter; 4] {
        [
            SurfaceCutter::cone(3.0, 0.0, 90.0),
            SurfaceCutter::cone(5.0, 1.0, 60.0),
            SurfaceCutter::cone(4.0, 0.5, 120.0),
            SurfaceCutter::cone(5.0, 1.0, 90.0).grown(0.4),
        ]
    }

    #[test]
    fn a_cones_end_rises_from_its_tip_to_its_rim() {
        let c = SurfaceCutter::cone(5.0, 1.0, 90.0);
        for (d, h) in [(0.0, 0.0), (1.0, 0.0), (2.5, 1.5), (5.0, 4.0)] {
            assert!((c.height_at(d).unwrap() - h).abs() < 1e-12, "{d}");
        }
        assert!(c.height_at(5.1).is_none());
        // Grown: 0.4 off its flat and off its flank, as far as its rim.
        let g = c.grown(0.4);
        let slope = std::f64::consts::FRAC_PI_4;
        assert!((g.height_at(0.5).unwrap() - 0.0).abs() < 1e-12);
        for d in [2.0, 3.5, 5.0] {
            // A flank's point moved out along its normal, the tip 0.4 lower.
            let q = [d + 0.4 * slope.sin(), (d - 1.0) + 0.4 - 0.4 * slope.cos()];
            assert!((g.height_at(q[0]).unwrap() - q[1]).abs() < 1e-12, "{d}");
        }
        // Convex and growing: the drop-cutter's edges rest on that.
        for c in cones() {
            let h = |i: i32| c.height_at(c.radius * f64::from(i) / 400.0).unwrap();
            for i in 1..400 {
                assert!(h(i) >= h(i - 1) - 1e-12 && h(i + 1) + h(i - 1) >= 2.0 * h(i) - 1e-9);
            }
        }
    }

    /// On a plane less steep than the flank the tip's rim touches, on a
    /// steeper one the flank's upper rim.
    #[test]
    fn a_cone_rests_on_a_tilted_plane() {
        for degrees in [0.0_f64, 20.0, 44.0, 46.0, 70.0] {
            let gx = degrees.to_radians().tan();
            let surface = Surface::new(&plane(1.5, gx, 0.0, 40.0)).unwrap();
            for c in cones() {
                let got = surface.drop_cutter(&c, [2.0, -1.0]).unwrap();
                // The end's highest touch, by trying every distance.
                let want = (0..=200_000)
                    .map(|i| c.radius * f64::from(i) / 200_000.0)
                    .map(|d| 1.5 + gx * (2.0 + d) - c.height_at(d).unwrap())
                    .fold(f64::NEG_INFINITY, f64::max);
                assert!(
                    (got.z - want).abs() < 1e-4,
                    "{c:?} on {degrees}: {got:?}, {want}"
                );
                assert!(got.z >= want - 1e-9, "{c:?} on {degrees}: too low");
                assert!((got.slope() - degrees).abs() < 1e-6, "{c:?}: {got:?}");
            }
        }
    }

    /// A block's top edge under a 90-degree cutter: the flank on the edge,
    /// as 2D Chamfer places it.
    #[test]
    fn a_cones_flank_rests_on_a_blocks_edge() {
        let corner = |x: f64, y: f64, z: f64| [x, y, z];
        let (a, b) = (-20.0, 20.0);
        // The top at Z 0 for X below 0, its wall down to -10.
        let block = mesh_of(&[
            [corner(a, a, 0.0), corner(0.0, a, 0.0), corner(0.0, b, 0.0)],
            [corner(a, a, 0.0), corner(0.0, b, 0.0), corner(a, b, 0.0)],
            [
                corner(0.0, a, -10.0),
                corner(0.0, b, -10.0),
                corner(0.0, b, 0.0),
            ],
            [
                corner(0.0, a, -10.0),
                corner(0.0, b, 0.0),
                corner(0.0, a, 0.0),
            ],
        ]);
        let surface = Surface::new(&block).unwrap();
        let c = SurfaceCutter::cone(5.0, 0.5, 90.0);
        for x in [0.75, 2.0, 4.5] {
            let got = surface.drop_cutter(&c, [x, 1.0]).unwrap();
            assert!((got.z + (x - 0.5)).abs() < 1e-9, "{x}: {got:?}");
            assert!((got.slope() - 45.0).abs() < 1e-6, "{x}: {got:?}");
        }
        // Over the top: on its tip.
        let got = surface.drop_cutter(&c, [-3.0, 1.0]).unwrap();
        assert!(got.z.abs() < 1e-12 && got.slope() < 1e-9, "{got:?}");
    }

    /// Triangles in every position against a search over their points:
    /// never lower than a point allows, and as high as the best.
    #[test]
    fn a_cone_rests_on_triangles_in_any_position() {
        let mut seed = 7_u64;
        let mut next = |lo: f64, hi: f64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            lo + (hi - lo) * ((seed >> 33) as f64 / f64::from(1_u32 << 31))
        };
        let mut touched = 0;
        for _ in 0..60 {
            let t: [P3; 3] =
                std::array::from_fn(|_| [next(-6.0, 6.0), next(-6.0, 6.0), next(-9.0, 9.0)]);
            let surface = Surface::new(&mesh_of(&[t])).unwrap();
            let xy = [next(-4.0, 4.0), next(-4.0, 4.0)];
            for c in cones() {
                let mut want = f64::NEG_INFINITY;
                let n = 300;
                for i in 0..=n {
                    for j in 0..=n - i {
                        let (u, v) = (f64::from(i) / f64::from(n), f64::from(j) / f64::from(n));
                        let p: P3 = std::array::from_fn(|k| {
                            t[0][k] * (1.0 - u - v) + t[1][k] * u + t[2][k] * v
                        });
                        if let Some(h) = c.height_at((p[0] - xy[0]).hypot(p[1] - xy[1])) {
                            want = want.max(p[2] - h);
                        }
                    }
                }
                let got = surface.drop_cutter(&c, xy).map(|c| c.z);
                if want == f64::NEG_INFINITY {
                    continue;
                }
                touched += 1;
                let got = got.unwrap();
                assert!(
                    got >= want - 1e-9,
                    "{c:?} at {xy:?} on {t:?}: {got}, {want}"
                );
                // (The search's own step on the steepest triangle.)
                assert!(got - want < 0.6, "{c:?} at {xy:?} on {t:?}: {got}, {want}");
            }
        }
        assert!(touched > 100, "{touched}");
    }

    #[test]
    fn a_v_bit_drops_only_where_it_is_asked_for() {
        let mut t = Tool::flat_end_mill(1, 6.0);
        assert_eq!(
            SurfaceCutter::of_tool_or_v_bit(&t).unwrap(),
            SurfaceCutter::flat(3.0)
        );
        t.shape = ToolShape::VBit {
            angle: 90.0,
            tip_diameter: 0.4,
        };
        assert_eq!(
            SurfaceCutter::of_tool_or_v_bit(&t).unwrap(),
            SurfaceCutter::cone(3.0, 0.2, 90.0)
        );
        // The finishing operations keep their end mills.
        assert!(SurfaceCutter::of_tool(&t).is_err());
        assert!(SurfaceCutter::cone(3.0, 3.5, 90.0).validate().is_err());
        assert!(SurfaceCutter::cone(3.0, 0.0, 180.0).validate().is_err());
        for c in cones() {
            c.validate().unwrap();
        }
    }

    #[test]
    fn only_milling_cutters_drop() {
        let mut t = Tool::flat_end_mill(1, 6.0);
        assert_eq!(
            SurfaceCutter::of_tool(&t).unwrap(),
            SurfaceCutter::flat(3.0)
        );
        t.shape = ToolShape::BallEndMill;
        assert_eq!(
            SurfaceCutter::of_tool(&t).unwrap(),
            SurfaceCutter::ball(3.0)
        );
        t.shape = ToolShape::BullNose { corner_radius: 0.5 };
        assert_eq!(
            SurfaceCutter::of_tool(&t).unwrap(),
            SurfaceCutter::bull(3.0, 0.5)
        );
        t.shape = ToolShape::Drill { point_angle: 118.0 };
        assert!(SurfaceCutter::of_tool(&t).is_err());
        assert!(Surface::new(&TriMesh::default()).is_err());
    }

    /// The short test says what the drop-cutter does, for flat, bull and
    /// ball ends over a sphere.
    #[test]
    fn rests_above_agrees_with_the_drop_cutter() {
        let surface = Surface::new(&sphere([0.0, 0.0, -10.0], 10.0, 12, 24)).unwrap();
        for cutter in [
            SurfaceCutter::flat(3.0),
            SurfaceCutter::flat(3.0).grown(0.5),
            SurfaceCutter::ball(4.0),
        ] {
            for k in 0..900 {
                let p = [(k % 30) as f64 - 14.7, (k / 30) as f64 - 14.3];
                let rest = surface.drop_cutter(&cutter, p).map(|c| c.z);
                for z in [-15.0, -8.0, -3.0, -0.5, 0.1] {
                    assert_eq!(
                        surface.rests_above(&cutter, p, z),
                        rest.is_some_and(|r| r > z),
                        "{p:?} {z}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_flat_end_never_loses_the_edge_under_its_rim() {
        // One slope, 45 degrees up along Y, that ends at X 0: past its end
        // the disc rests on the slope's own edge, where its rim crosses it.
        let mesh = mesh_of(&[
            [[0.0, 0.0, 0.0], [0.0, 40.0, 40.0], [-40.0, 0.0, 0.0]],
            [[-40.0, 0.0, 0.0], [0.0, 40.0, 40.0], [-40.0, 40.0, 40.0]],
        ]);
        let surface = Surface::new(&mesh).unwrap();
        for r in [1.5, 3.0, 5.0] {
            let cutter = SurfaceCutter::flat(r);
            for k in 0..2000 {
                let x = r * (k % 40) as f64 / 41.3 + 0.01;
                let y = 6.0 + 0.4472 * (k / 40) as f64;
                let z = y + (r * r - x * x).sqrt();
                let rest = surface.drop_cutter(&cutter, [x, y]).unwrap().z;
                assert!((rest - z).abs() < 1e-6, "{r} {x} {y}: {rest}, not {z}");
                assert!(surface.rests_above(&cutter, [x, y], z - 1e-6));
            }
        }
    }

    #[test]
    fn a_floor_with_a_fall_gives_heights_down_it() {
        // 100 mm long, 2 mm down along it; `up`: which way it faces.
        let floor = |fall: f64, up: bool| {
            let at = |x: f64, y: f64| [x, y, -fall * x / 100.0];
            let (a, b, c, d) = (at(0.0, 0.0), at(100.0, 0.0), at(100.0, 20.0), at(0.0, 20.0));
            let vertices = vec![a, b, c, d];
            let triangles = if up {
                vec![[0, 1, 2], [0, 2, 3]]
            } else {
                vec![[0, 2, 1], [0, 3, 2]]
            };
            Surface::new(&TriMesh {
                vertices,
                triangles,
            })
            .unwrap()
        };
        let heights = floor(2.0, true).falling_floors(200.0, 0.8);
        assert_eq!(heights.len(), 3, "{heights:?}");
        assert!((heights[0]).abs() < 1e-9 && (heights[1] + 2.0 / 3.0).abs() < 1e-9);
        // Smaller than asked, level, steeper than 3 degrees or an underside.
        assert!(floor(2.0, true).falling_floors(3000.0, 0.8).is_empty());
        assert!(floor(0.0, true).falling_floors(200.0, 0.8).is_empty());
        assert!(floor(6.0, true).falling_floors(200.0, 0.8).is_empty());
        assert!(floor(2.0, false).falling_floors(200.0, 0.8).is_empty());
    }

    #[test]
    fn small_flats_are_left_out_of_the_wide_ones() {
        let at = |z: f64, size: f64| [[0.0, 0.0, z], [size, 0.0, z], [0.0, size, z]];
        // 50 mm2, 0.5 mm2, and two of 8 mm2 that count as one.
        let mesh = mesh_of(&[
            at(-1.0, 10.0),
            at(-2.0, 1.0),
            at(-3.0, 4.0),
            at(-3.0005, 4.0),
        ]);
        let surface = Surface::new(&mesh).unwrap();
        let wide = surface.wide_flats(10.0);
        assert_eq!(wide.len(), 2, "{wide:?}");
        assert!(
            (wide[0] + 1.0).abs() < 1e-9 && (wide[1] + 3.0).abs() < 1e-9,
            "{wide:?}"
        );
    }
}
