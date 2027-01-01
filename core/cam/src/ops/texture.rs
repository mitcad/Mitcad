// SPDX-License-Identifier: MIT
//! Texture (docs/cam.md, "Texture"): many short strokes of a ball end mill
//! or a V-bit that scoop into the surface and back out, their lengths and
//! depths drawn from a seed.
//!
//! - **A stroke** of tip travel `L` and depth `d` is an arc in the upright
//!   plane along it, of the radius `ρ = (L²/4 + d²) / 2d`: at `u` from its
//!   middle the tip is `d - (ρ - √(ρ² - u²))` below the surface. It starts and
//!   ends on the surface and is written as lines, each within the tolerance
//!   of the arc and never below it.
//! - **Rows** run at `angle` degrees from X, the stepover apart, the same way
//!   in from both sides of an area, so far that the deepest stroke fits
//!   beside a straight edge. A row is split where the outline and the islands
//!   cross it; each stretch starts at a random place of its first stroke. A
//!   stroke runs over the one before it by a share of the shorter of the two.
//! - **At the edges** a stroke is made smaller, its length and depth by one
//!   factor (so its entry angle stays), until what it cuts, its ends too, lies
//!   inside the area by the Boundary Offset. One that would be less than a
//!   tenth of itself is left out.
//! - **All along** a stroke the outlines, the walls and the fixtures are kept
//!   off, however long it is and however thin they are: it is taken piece by
//!   piece, each as deep as it gets there and with all that the tool sweeps
//!   along it, and halved where that is not clear ([`Maker::clear`]).
//! - **Curves** may take the rows' place: each is one stroke that goes down
//!   along the first half of a scoop, on at its depth and up along the other
//!   half (fluting); one shorter than the scoop is a smaller scoop. A closed
//!   one is cut to its whole depth all round.
//! - **On a surface** the stroke's depth is taken off the height the tool
//!   rests at there ([`Surface::drop_cutter`]).
//!
//! **Repeatable.** The same input gives the same moves on every platform:
//! the numbers are drawn by [`Draw`] (SplitMix64, a stream of its own for
//! each row, three numbers for each stroke in its order: length, depth and
//! overlap), and the layout is worked out with additions, multiplications,
//! divisions and square roots alone, which IEEE 754 rounds the same way
//! everywhere, never with a platform's sine or arc tangent. The outlines are
//! rounded to a millionth of a millimetre before and the moves after.

use super::drill::{HOP_MARGIN, HopCheck};
use super::raster::stretches;
use super::surface::{Surface, SurfaceCutter};
use super::zlevel::{polygon, simplified_by};
use super::{Heights, POS_EPS};
use crate::CamError;
use crate::collision::TriMesh;
use crate::geom::{Contour, Region};
use crate::stock::{Grid, HeightMap};
use crate::tool::{Cutting, Tool, ToolShape, fmt_mm};
use crate::toolpath::{P3, PathBuilder, Toolpath};

/// The reporter's example, taken for what is not given (mm, percent).
pub const DEFAULT_MIN_DEPTH: f64 = 0.5;
pub const DEFAULT_MAX_DEPTH: f64 = 1.5;
pub const DEFAULT_MIN_LENGTH: f64 = 10.0;
pub const DEFAULT_MAX_LENGTH: f64 = 30.0;
pub const DEFAULT_MAX_OVERLAP: f64 = 50.0;
pub const DEFAULT_VARIATION: f64 = 50.0;
pub const DEFAULT_SEED: u32 = 1;
/// The Stepover when none is given, as a share of the cutter's diameter.
pub const DEFAULT_STEPOVER_SHARE: f64 = 0.4;
/// How far the path may be from the exact one (mm).
pub const DEFAULT_TOLERANCE: f64 = 0.01;

/// The most strokes and lines of one operation.
const MAX_STROKES: usize = 100_000;
const MAX_LINES: usize = 2_000_000;
/// The least a stroke gets on along its row (mm).
const LEAST_PITCH: f64 = 0.01;
/// A stroke made smaller than this share of itself is left out.
const LEAST_SHARE: f64 = 0.1;
/// Places are rounded to this many to the millimetre.
const GRID: f64 = 1e6;
/// What lies on an outline may be this far beside it (mm).
const ON_LINE: f64 = 0.02;
/// What touches is no more in the way than this (mm).
const TOUCH: f64 = 1e-5;
/// The steepest surface a stroke is laid on, as rise over run (45 degrees).
const STEEPEST: f64 = 1.0;

const NOTHING: &str = "The Texture has nothing to cut: no stroke fits inside the area. Lower the Boundary Offset, the Cut Depths or the Cut Lengths, or use a smaller tool.";
const ALL_AIR: &str = "The Texture has nothing to cut: earlier operations have already cleared the material under every stroke.";
const CURVE_BLOCKED: &str = "Along a picked curve the tool or its holder would run into a part of a body or a fixture that stands higher: move the curve, or use a longer or thinner tool.";
const CURVE_OFF: &str =
    "A picked curve runs off the bodies' surfaces: end it on them, or turn Follow Surface off.";
const CURVE_STEEP: &str =
    "The surface under a picked curve is steeper than 45 degrees: a stroke is not cut there.";
const NO_WAY: &str = "Between two strokes the tool would run into the stock, a body or a fixture at the Clearance Height: raise the Clearance Height.";
const TOO_MANY: &str = "The Texture would have more than 100000 strokes: raise the Stepover or the Min Cut Length, lower the Max Overlap, or pick a smaller area.";
const TOO_LONG: &str =
    "The Texture would have more than 2000000 moves: raise the Stepover or pick a smaller area.";

/// A Texture.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureOp {
    /// The areas filled with rows of strokes.
    pub areas: Vec<Region>,
    /// Curves that are the strokes, in place of rows (`areas` is not read).
    pub curves: Vec<Contour>,
    /// The untextured surface (work Z).
    pub top: f64,
    /// The range each stroke's deepest point is drawn from (mm).
    pub depth: [f64; 2],
    /// The range each stroke's length is drawn from (mm).
    pub length: [f64; 2],
    /// How far a stroke runs over the one before it at most, in percent of
    /// the shorter of the two.
    pub max_overlap: f64,
    /// How much of that varies (percent): 0 always the most, 100 from none.
    pub variation: f64,
    /// Between rows (mm).
    pub stepover: f64,
    /// The rows' direction (degrees from X, counter-clockwise).
    pub angle: f64,
    /// How far inside the area the edge of the cut stays (mm).
    pub boundary_offset: f64,
    pub seed: u32,
    /// The deepest single pass (mm): a texture is cut in one.
    pub step_down: f64,
    /// The stock's bottom (work Z), which no stroke reaches.
    pub stock_bottom: f64,
    /// How high over `top` something is taken to stand all along the areas'
    /// edges, where nothing else tells what is beside them (mm); 0: nothing.
    pub edge_walls: f64,
    pub heights: Heights,
    pub cutting: Cutting,
    pub tolerance: f64,
}

/// What a texture's tool must reckon with.
#[derive(Clone, Copy, Default)]
pub struct TextureSite<'a> {
    /// The surface the strokes follow; none: level at the top.
    pub surface: Option<&'a Surface>,
    /// What stands higher than the strokes' surface ([`raised`]).
    pub walls: Option<&'a Surface>,
    /// The parts of the tool and its holder over its flutes: how far over
    /// the tip each starts, and its radius.
    pub holder: &'a [(f64, f64)],
    /// The stock, the bodies and the fixtures round the ways between strokes;
    /// none: nothing is there.
    pub ways: Option<&'a HopCheck>,
    /// The stock as earlier operations left it: what a way must clear.
    pub stock: Option<&'a HeightMap>,
    /// Leave out the strokes that cut nothing of `stock`.
    pub skip_air: bool,
}

/// A stroke as it is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureStroke {
    pub from: P3,
    pub to: P3,
    /// The tip's travel and its deepest point (mm).
    pub length: f64,
    pub depth: f64,
    /// As it was drawn, not made smaller at an edge.
    pub full: bool,
}

/// A texture's toolpath with its strokes in the order cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Textured {
    pub toolpath: Toolpath,
    pub strokes: Vec<TextureStroke>,
    pub notes: Vec<String>,
}

/// The numbers of a texture: SplitMix64, whose state goes on by a constant
/// and is mixed by shifts and multiplications of 64-bit integers.
struct Draw(u64);

fn mixed(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Draw {
    const STEP: u64 = 0x9E37_79B9_7F4A_7C15;

    /// The stream of the row (or curve) `row` of the area `area`.
    fn of(seed: u32, area: u32, row: u32) -> Draw {
        let place = (u64::from(area) << 32) | u64::from(row);
        Draw(
            mixed(u64::from(seed).wrapping_add(Draw::STEP))
                ^ mixed(place.wrapping_mul(Draw::STEP).wrapping_add(1)),
        )
    }

    /// The next number, from 0 to 1, both included.
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(Draw::STEP);
        (mixed(self.0) >> 32) as f64 / f64::from(u32::MAX)
    }

    fn within(&mut self, [lo, hi]: [f64; 2]) -> f64 {
        (lo + (hi - lo) * self.unit()).clamp(lo, hi)
    }
}

fn rounded(v: f64) -> f64 {
    // (No minus zero, which a file would keep apart from zero.)
    (v * GRID).round() / GRID + 0.0
}

/// The sine and cosine of an angle in degrees by their series, the same on
/// every platform; exact for right angles.
fn sin_cos_deg(degrees: f64) -> (f64, f64) {
    let turned = degrees % 360.0;
    let quarter = (turned / 90.0).round();
    let x = (turned - quarter * 90.0) * (std::f64::consts::PI / 180.0);
    let x2 = x * x;
    let (mut sin, mut cos, mut term) = (0.0, 0.0, 1.0);
    for k in 0..12 {
        let n = f64::from(2 * k);
        cos += term;
        let odd = term * x / (n + 1.0);
        sin += odd;
        term = -term * x2 / ((n + 1.0) * (n + 2.0));
    }
    match (quarter as i64).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The cutting end of a tool a texture takes.
#[derive(Clone, Copy, Debug)]
enum End {
    Ball {
        r: f64,
    },
    /// A flat tip of the radius `tip`, then `out` wider for each mm up.
    Cone {
        tip: f64,
        out: f64,
        r: f64,
    },
}

impl End {
    fn of(tool: &Tool) -> Result<End, CamError> {
        match tool.shape {
            ToolShape::BallEndMill => Ok(End::Ball { r: tool.radius() }),
            ToolShape::VBit {
                angle,
                tip_diameter,
            } if angle > 0.0 && angle < 180.0 => {
                let (sin, cos) = sin_cos_deg(angle / 2.0);
                Ok(End::Cone {
                    tip: tip_diameter / 2.0,
                    out: sin / cos,
                    r: tool.radius(),
                })
            }
            _ => Err(CamError::new(
                "A Texture needs a ball end mill, an engraving cutter or a chamfer mill (a V-bit).",
            )),
        }
    }

    /// Half the width it cuts in a level surface with its tip `below` it.
    fn half_width(&self, below: f64) -> f64 {
        let below = below.max(0.0);
        match *self {
            End::Ball { r } if below >= r => r,
            End::Ball { r } => (below * (2.0 * r - below)).sqrt(),
            End::Cone { tip, out, r } => (tip + below * out).min(r),
        }
    }

    /// The farthest it cuts from its axis, seen from above, in a surface that
    /// rises `slope` for each mm across, the tip `below` where it rests on it.
    fn reach_on(&self, below: f64, slope: f64) -> f64 {
        if slope <= 0.0 {
            return self.half_width(below);
        }
        match *self {
            End::Ball { r } => {
                let cos = 1.0 / (1.0 + slope * slope).sqrt();
                let into = below.max(0.0) * cos;
                if into >= r {
                    return r;
                }
                let half = (into * (2.0 * r - into)).sqrt();
                ((r - into) * slope * cos + half * cos).min(r)
            }
            End::Cone { tip, out, r } => {
                let left = 1.0 / out - slope;
                if left <= 1e-9 {
                    return r;
                }
                (tip + below.max(0.0) / left).min(r)
            }
        }
    }

    /// How far over the tip the end is at `d` from the axis; none beyond it.
    fn height_at(&self, d: f64) -> Option<f64> {
        match *self {
            End::Ball { r } => (d <= r).then(|| r - (r * r - d * d).max(0.0).sqrt()),
            End::Cone { tip, out, r } => (d <= r).then(|| ((d - tip) / out).max(0.0)),
        }
    }

    fn radius(&self) -> f64 {
        match *self {
            End::Ball { r } | End::Cone { r, .. } => r,
        }
    }

    /// The steepest surface it is laid on: never as steep as its own flank.
    fn steepest(&self) -> f64 {
        match *self {
            End::Ball { .. } => STEEPEST,
            End::Cone { out, .. } => STEEPEST.min(0.8 / out),
        }
    }
}

/// The scoop of the tip travel `len` and the depth `depth`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scoop {
    len: f64,
    depth: f64,
    /// The radius of its arc.
    rho: f64,
}

impl Scoop {
    pub(super) fn new(len: f64, depth: f64) -> Scoop {
        Scoop {
            len,
            depth,
            rho: (len * len / 4.0 + depth * depth) / (2.0 * depth),
        }
    }

    /// How far below the surface the tip is `s` from an end, on the way down
    /// or up.
    pub(super) fn below(&self, s: f64) -> f64 {
        let u = (self.len / 2.0 - s).max(0.0);
        let rise = u * u / (self.rho + (self.rho * self.rho - u * u).max(0.0).sqrt());
        (self.depth - rise).max(0.0)
    }

    /// How far from an end the tip is `down` below the surface: the other
    /// way round than [`Scoop::below`].
    pub(super) fn reached(&self, down: f64) -> f64 {
        let up = (self.depth - down).max(0.0);
        (self.len / 2.0 - (up * (2.0 * self.rho - up)).max(0.0).sqrt()).max(0.0)
    }

    /// The places from its end to its middle that draw its arc by lines
    /// within `tol`, as distances from the end, the last one the middle.
    pub(super) fn marks(&self, tol: f64) -> Vec<f64> {
        // Half a line's angle, and the whole one's sine and cosine.
        let c = (1.0 - tol / self.rho).max(0.8);
        let half = (1.0 - c * c).sqrt();
        let (sin, cos) = (2.0 * half * c, 2.0 * c * c - 1.0);
        let mut out = vec![self.len / 2.0];
        let (mut x, mut y) = (0.0, 1.0);
        loop {
            (x, y) = (x * cos + y * sin, y * cos - x * sin);
            let left = self.len / 2.0 - self.rho * x;
            if y <= 0.0 || left <= self.len * 1e-4 || out.len() > MAX_LINES {
                break;
            }
            out.push(left);
        }
        out.push(0.0);
        out.reverse();
        out
    }
}

/// `mesh` over the height `above`: the walls, bosses and fixtures that stand
/// up from it, cut off level there; none when nothing does.
pub fn raised(mesh: &TriMesh, above: f64) -> Result<Option<Surface>, CamError> {
    let mut out = TriMesh::default();
    for t in &mesh.triangles {
        if t.iter().any(|&i| i as usize >= mesh.vertices.len()) {
            continue;
        }
        let p = t.map(|i| mesh.vertices[i as usize]);
        if p.iter().all(|v| v[2] <= above + POS_EPS) {
            continue;
        }
        let mut kept: Vec<P3> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if a[2] >= above {
                kept.push(a);
            }
            if (a[2] < above) != (b[2] < above) {
                let s = (above - a[2]) / (b[2] - a[2]);
                kept.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, above]);
            }
        }
        if kept.len() < 3 {
            continue;
        }
        let base = out.vertices.len() as u32;
        out.triangles
            .extend((1..kept.len() as u32 - 1).map(|k| [base, base + k, base + k + 1]));
        out.vertices.extend(kept);
    }
    if out.triangles.is_empty() {
        return Ok(None);
    }
    Surface::new(&out).map(Some)
}

/// A texture being made: its input with what follows from the tool.
struct Maker<'a> {
    op: &'a TextureOp,
    site: &'a TextureSite<'a>,
    end: End,
    /// The cutter with its shank, for the surface and the walls.
    cutter: SurfaceCutter,
}

/// Where the tool may not be, on the way of a stroke.
enum Bar {
    Wall,
    /// Off the surface, or its cut over an outline.
    Off,
    Steep,
}

/// The way of a stroke, all by the length along it.
struct Way<'a> {
    /// Its place in the work plane.
    at: &'a dyn Fn(f64) -> [f64; 2],
    /// How far the tip is below the surface.
    below: &'a dyn Fn(f64) -> f64,
    /// Whether the edge of the cut stays inside the area between two lengths,
    /// the tip at most so far below a surface at most so steep.
    keeps: &'a dyn Fn([f64; 2], f64, f64) -> bool,
}

/// A place on a stroke's way where the tool may be.
#[derive(Clone, Copy)]
struct Spot {
    /// The length along the way.
    s: f64,
    xy: [f64; 2],
    below: f64,
    /// The tip's height, and how steep the surface is there.
    z: f64,
    slope: f64,
}

/// A stroke's place and points before it is linked.
struct Made {
    points: Vec<P3>,
    stroke: TextureStroke,
}

/// A line of an outline in a row's coordinates.
type Side = [[f64; 2]; 2];

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    (x * x + y * y).sqrt()
}

/// The distance between the piece of the row `v` from `from` to `to` and a
/// line of an outline: 0 where they cross.
fn row_distance([from, to]: [f64; 2], v: f64, side: &Side) -> f64 {
    let [a, b] = *side;
    if (a[1] - v) * (b[1] - v) < 0.0 {
        let u = a[0] + (b[0] - a[0]) * ((v - a[1]) / (b[1] - a[1]));
        if (from..=to).contains(&u) {
            return 0.0;
        }
    }
    let piece: Side = [[from, v], [to, v]];
    side_distance(piece[0], side)
        .min(side_distance(piece[1], side))
        .min(side_distance(a, &piece))
        .min(side_distance(b, &piece))
}

fn side_distance(p: [f64; 2], [a, b]: &Side) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist2(p, [a[0] + t * dx, a[1] + t * dy])
}

/// A stretch of a row: where it runs, and the outlines near it.
struct Stretch<'a> {
    maker: &'a Maker<'a>,
    /// The row's direction in the work plane.
    along: [f64; 2],
    v: f64,
    from: f64,
    to: f64,
    near: Vec<Side>,
}

impl Stretch<'_> {
    fn xy(&self, u: f64) -> [f64; 2] {
        let [cos, sin] = self.along;
        [u * cos - self.v * sin, u * sin + self.v * cos]
    }

    /// Whether the tool may be anywhere on a piece of the row, from one place
    /// to another, with its tip as much as `below` the surface: the cut inside
    /// the area by the offset, and its body off what is beside it.
    fn inside(&self, piece: [f64; 2], below: f64, slope: f64) -> bool {
        let need = self.maker.need(below, slope) - TOUCH;
        self.near
            .iter()
            .all(|side| row_distance(piece, self.v, side) >= need)
    }

    /// Whether the scoop fits from `from` on, all along it.
    fn fits(&self, from: f64, scoop: &Scoop) -> bool {
        if from < self.from - TOUCH || from + scoop.len > self.to + TOUCH {
            return false;
        }
        let at = |s: f64| self.xy(from + s);
        let below = |s: f64| scoop.below(s.min(scoop.len - s));
        let keeps = |[a, b]: [f64; 2], below: f64, slope: f64| {
            self.inside([from + a, from + b], below, slope)
        };
        let way = Way {
            at: &at,
            below: &below,
            keeps: &keeps,
        };
        // A few places first, which refuse most that do not fit: closer
        // together at the ends, where the cut widens fast.
        let mut places = (0..=12u32).flat_map(|k| {
            let t = f64::from(k) / 12.0;
            let s = scoop.len / 2.0 * t * t;
            [s, scoop.len - s]
        });
        places.all(|s| self.maker.spot(&way, s).is_ok())
            && self
                .maker
                .clear(&way, &[0.0, scoop.len / 2.0, scoop.len])
                .is_ok()
    }

    /// The largest scoops of the drawn one's shape between `from` and `to`,
    /// each as `(from, share)`: a scoop shrunk about a place on its chord lies
    /// within the larger one, so the largest that fits is found by halving.
    fn fitted(&self, from: f64, to: f64, drawn: &Scoop, again: u32, out: &mut Vec<(f64, f64)>) {
        let most = (to - from) / drawn.len;
        if most < LEAST_SHARE {
            return;
        }
        let halvings = if self.maker.heavy() { 12 } else { 22 };
        let mut best = (0.0, 0.0);
        for anchor in [1.0, 0.0, 0.5] {
            let at = |share: f64| from + (to - from - share * drawn.len) * anchor;
            let fits = |share: f64| {
                self.fits(
                    at(share),
                    &Scoop::new(share * drawn.len, share * drawn.depth),
                )
            };
            let share = if fits(most) {
                most
            } else if !fits(LEAST_SHARE) {
                continue;
            } else {
                let (mut lo, mut hi) = (LEAST_SHARE, most);
                for _ in 0..halvings {
                    let mid = (lo + hi) / 2.0;
                    if fits(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                lo
            };
            // (The first of two as good: never by a last digit.)
            if share > best.1 + 1e-4 {
                best = (at(share), share);
            }
            if best.1 >= most {
                break;
            }
        }
        let (at, share) = best;
        if share < LEAST_SHARE {
            return;
        }
        // What is left on either side of it may take a smaller one.
        if again > 0 {
            self.fitted(from, at, drawn, again - 1, out);
        }
        out.push((at, share));
        if again > 0 {
            self.fitted(at + share * drawn.len, to, drawn, again - 1, out);
        }
    }
}

impl Maker<'_> {
    /// Whether a place is asked of a surface or of walls: slower.
    fn heavy(&self) -> bool {
        self.site.surface.is_some() || self.site.walls.is_some()
    }

    /// How far from an outline the axis must be with the tip `below` the
    /// surface there.
    fn need(&self, below: f64, slope: f64) -> f64 {
        let cut = self.end.reach_on(below, slope) + self.op.boundary_offset;
        if self.op.edge_walls <= 0.0 {
            return cut;
        }
        // Something stands along the edge: no part of the tool as low as its
        // top goes over it.
        let up = below + self.op.edge_walls;
        let shank = self
            .cutter
            .shank
            .filter(|[_, over]| *over < up)
            .map_or(0.0, |[r, _]| r);
        let holder = (self.site.holder.iter())
            .filter(|(over, _)| *over < up)
            .map(|(_, r)| *r)
            .fold(0.0, f64::max);
        cut.max(self.end.half_width(up)).max(shank).max(holder)
    }

    /// The most [`Maker::need`] asks for.
    fn most_need(&self) -> f64 {
        let deepest = self.op.depth[1];
        if self.site.surface.is_some() {
            return self.end.radius() + self.op.boundary_offset;
        }
        self.need(deepest, 0.0)
    }

    /// The tip's height at `xy`, `below` the surface there, and how steep
    /// that is; what bars the tool otherwise.
    fn stands(&self, xy: [f64; 2], below: f64) -> Result<(f64, f64), Bar> {
        let (z, slope) = match self.site.surface {
            None => (self.op.top - below, 0.0),
            Some(surface) => {
                let rests = surface.drop_cutter(&self.cutter, xy).ok_or(Bar::Off)?;
                let [nx, ny, nz] = rests.normal;
                if nz <= 1e-6 {
                    return Err(Bar::Steep);
                }
                let slope = (nx * nx + ny * ny).sqrt() / nz;
                if slope > self.end.steepest() + 1e-9 {
                    return Err(Bar::Steep);
                }
                (rests.z - below, slope)
            }
        };
        if self.barred(xy, z, below, 0.0) {
            return Err(Bar::Wall);
        }
        Ok((z, slope))
    }

    /// Whether the tool runs into a wall, or its holder into the surface too,
    /// somewhere up to `half` to either side of `xy` along a straight way, its
    /// tip never lower than `z` nor more than `below` under the surface.
    ///
    /// What is `d` from the axis there is at most `√(d² + half²)` from the
    /// middle's: the tool grown by the difference, which is the largest for
    /// the smallest `d`, covers all it sweeps. Of a ball that is its radius,
    /// as it is made of balls one over the other. A cone meets what stands
    /// over a level surface no nearer than it is wide there.
    fn barred(&self, xy: [f64; 2], z: f64, below: f64, half: f64) -> bool {
        let more = |r: f64| (r * r + half * half).sqrt() - r;
        let by = more(match self.end {
            End::Ball { r } => r,
            End::Cone { tip, .. } if self.site.surface.is_some() => tip,
            End::Cone { .. } => self.end.half_width(below),
        });
        let cutter = self.cutter.grown(by);
        let holder = |s: &Surface| {
            self.site.holder.iter().any(|&(over, r)| {
                s.rests_above(&SurfaceCutter::flat(r + more(r)), xy, z + over + TOUCH)
            })
        };
        self.site
            .walls
            .is_some_and(|w| w.rests_above(&cutter, xy, z - by + TOUCH) || holder(w))
            || self.site.surface.is_some_and(holder)
    }

    /// How far apart the places are at which a surface is asked (mm).
    fn spacing(&self) -> f64 {
        (self.end.radius() / 4.0).clamp(0.01, 1.0)
    }

    /// The place `s` along a way; what bars the tool there otherwise.
    fn spot(&self, way: &Way, s: f64) -> Result<Spot, (Bar, P3)> {
        let (xy, below) = ((way.at)(s), (way.below)(s));
        let bars = |bar| (bar, [xy[0], xy[1], self.op.top]);
        let (z, slope) = self.stands(xy, below).map_err(bars)?;
        if !(way.keeps)([s, s], below, slope) {
            return Err(bars(Bar::Off));
        }
        Ok(Spot {
            s,
            xy,
            below,
            z,
            slope,
        })
    }

    /// Whether the tool is shown to be clear of everything all along a way,
    /// not only at places of it: what bars it otherwise. Between two of
    /// `marks` the way is straight, and goes only down or only up.
    fn clear(&self, way: &Way, marks: &[f64]) -> Result<(), (Bar, P3)> {
        let most = match self.site.surface {
            Some(_) => 2.0 * self.spacing(),
            None => 4.0 * self.end.radius(),
        };
        let mut last = self.spot(way, marks[0])?;
        for w in marks.windows(2) {
            let n = ((w[1] - w[0]) / most).ceil().max(1.0);
            for k in 1..=n as usize {
                let next = self.spot(way, w[0] + (w[1] - w[0]) * k as f64 / n)?;
                self.clear_between(way, &last, &next)?;
                last = next;
            }
        }
        Ok(())
    }

    /// [`Maker::clear`] of a piece: as a whole, else of each of its halves.
    /// One within the tolerance that is not clear as a whole is barred, so
    /// nothing is ever cut into, and a stroke gives away no more than that.
    fn clear_between(&self, way: &Way, a: &Spot, b: &Spot) -> Result<(), (Bar, P3)> {
        let mid = self.spot(way, (a.s + b.s) / 2.0)?;
        let Err(bar) = self.piece(way, a, &mid, b) else {
            return Ok(());
        };
        if b.s - a.s <= self.op.tolerance / 2.0 {
            return Err((bar, [mid.xy[0], mid.xy[1], self.op.top]));
        }
        self.clear_between(way, a, &mid)?;
        self.clear_between(way, &mid, b)
    }

    /// Whether the tool is clear all along the piece from `a` over its middle
    /// to `b`, taken as deep and as steep as it gets on it.
    fn piece(&self, way: &Way, a: &Spot, mid: &Spot, b: &Spot) -> Result<(), Bar> {
        let below = a.below.max(b.below);
        let slope = a.slope.max(mid.slope).max(b.slope);
        if !(way.keeps)([a.s, b.s], below, slope) {
            return Err(Bar::Off);
        }
        let low = match self.site.surface {
            None => self.op.top - below,
            // Lower than all three by as much as they are out of line.
            Some(_) => a.z.min(mid.z).min(b.z) - (mid.z - (a.z + b.z) / 2.0).abs(),
        };
        if self.barred(mid.xy, low, below, (b.s - a.s) / 2.0) {
            return Err(Bar::Wall);
        }
        Ok(())
    }

    /// The points of a stroke along `at` (a place for each length along it),
    /// its tip `below` the surface, through the lengths `marks`: straight
    /// between them where it is level, else as many more as the surface asks.
    fn points(
        &self,
        marks: &[f64],
        at: &dyn Fn(f64) -> [f64; 2],
        below: &dyn Fn(f64) -> f64,
    ) -> Result<Vec<P3>, (Bar, P3)> {
        let point = |s: f64| -> Result<P3, (Bar, P3)> {
            let xy = at(s);
            let z = match self.site.surface {
                None => self.op.top - below(s),
                Some(_) => {
                    self.stands(xy, below(s))
                        .map_err(|bar| (bar, [xy[0], xy[1], self.op.top]))?
                        .0
                }
            };
            Ok([xy[0], xy[1], z])
        };
        if self.site.surface.is_none() {
            return marks.iter().map(|&s| point(s)).collect();
        }
        let tol = self.op.tolerance;
        let spacing = self.spacing();
        let mut found: Vec<P3> = vec![point(marks[0])?];
        // The marks kept whatever the surface: its ends and its deepest place.
        let deepest = marks
            .iter()
            .copied()
            .fold((marks[0], f64::NEG_INFINITY), |best, s| {
                if below(s) > best.1 {
                    (s, below(s))
                } else {
                    best
                }
            })
            .0;
        let mut middle = 0;
        for w in marks.windows(2) {
            let n = ((w[1] - w[0]) / spacing).ceil().max(1.0);
            let mut lo = (w[0], found[found.len() - 1]);
            for k in 1..=n as usize {
                let s = w[0] + (w[1] - w[0]) * k as f64 / n;
                let hi = (s, point(s)?);
                self.refine(lo, hi, 0, &point, &mut found)?;
                lo = hi;
            }
            if w[1] == deepest {
                middle = found.len() - 1;
            }
            if found.len() > MAX_LINES {
                break;
            }
        }
        let thinned = |points: &[P3]| -> Vec<P3> {
            simplified_by(points.len(), tol / 4.0, |k, a, b| {
                off_line(points[k], points[a], points[b])
            })
            .into_iter()
            .map(|k| points[k])
            .collect()
        };
        let mut out = thinned(&found[..=middle]);
        out.extend(thinned(&found[middle..]).into_iter().skip(1));
        Ok(out)
    }

    fn refine(
        &self,
        lo: (f64, P3),
        hi: (f64, P3),
        deep: u32,
        point: &dyn Fn(f64) -> Result<P3, (Bar, P3)>,
        out: &mut Vec<P3>,
    ) -> Result<(), (Bar, P3)> {
        if deep < 6 {
            let s = (lo.0 + hi.0) / 2.0;
            let mid = point(s)?;
            if (mid[2] - (lo.1[2] + hi.1[2]) / 2.0).abs() > self.op.tolerance / 4.0 {
                self.refine(lo, (s, mid), deep + 1, point, out)?;
                return self.refine((s, mid), hi, deep + 1, point, out);
            }
        }
        out.push(hi.1);
        Ok(())
    }

    /// Whether the stroke through `points` is shown to cut nothing of the
    /// stock: every node near it lies under the cutter's end, the end taken
    /// nearer to it by a node's distance.
    fn in_air(&self, points: &[P3]) -> bool {
        let Some(stock) = self.site.stock.filter(|_| self.site.skip_air) else {
            return false;
        };
        let g = stock.grid;
        let cell = dist2([0.0, 0.0], g.step);
        let reach = self.end.radius() + cell;
        points.windows(2).all(|w| {
            let side = [[w[0][0], w[0][1]], [w[1][0], w[1][1]]];
            let low = w[0][2].min(w[1][2]);
            let span = |k: usize| {
                g.span(
                    k,
                    w[0][k].min(w[1][k]) - reach,
                    w[0][k].max(w[1][k]) + reach,
                )
            };
            let (Some((i0, i1)), Some((j0, j1))) = (span(0), span(1)) else {
                return true;
            };
            (j0..=j1).all(|j| {
                (i0..=i1).all(|i| {
                    let z = stock.at(i, j);
                    if z <= low + POS_EPS || z <= stock.bottom + POS_EPS {
                        return true;
                    }
                    let d = (side_distance([g.x(i), g.y(j)], &side) - cell).max(0.0);
                    self.end.height_at(d).is_none_or(|h| z <= low + h + POS_EPS)
                })
            })
        })
    }

    /// The strokes of an area, row by row, each row the other way round than
    /// the one before.
    fn rows(&self, index: u32, area: &Region, told: &mut Told) -> Result<Vec<Made>, CamError> {
        let op = self.op;
        let (sin, cos) = sin_cos_deg(op.angle);
        let polygons: Vec<Vec<[f64; 2]>> = std::iter::once(&area.outer)
            .chain(&area.islands)
            .map(|c| {
                polygon(c, op.tolerance / 10.0)
                    .into_iter()
                    .map(|p| {
                        let [x, y] = p.map(rounded);
                        [x * cos + y * sin, y * cos - x * sin]
                    })
                    .collect()
            })
            .collect();
        let sides: Vec<Side> = polygons
            .iter()
            .flat_map(|p| (0..p.len()).map(move |k| [p[k], p[(k + 1) % p.len()]]))
            .collect();
        let (low, high) = polygons
            .iter()
            .flatten()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[1]), hi.max(p[1]))
            });
        if low >= high {
            return Ok(Vec::new());
        }
        let beside = self.most_need();
        let between = ((high - low - 2.0 * beside) / op.stepover + 1e-6)
            .floor()
            .max(0.0);
        if between >= MAX_STROKES as f64 {
            return Err(CamError::new(TOO_MANY));
        }
        let first = (low + high) / 2.0 - between * op.stepover / 2.0;
        let mut out = Vec::new();
        for row in 0..=between as u32 {
            crate::stop::check()?;
            let v = first + f64::from(row) * op.stepover;
            let near: Vec<Side> = sides
                .iter()
                .filter(|s| {
                    s[0][1].min(s[1][1]) <= v + beside && s[0][1].max(s[1][1]) >= v - beside
                })
                .copied()
                .collect();
            let mut draw = Draw::of(op.seed, index, row);
            let mut strokes = Vec::new();
            for (from, to) in stretches(&polygons, v) {
                let stretch = Stretch {
                    maker: self,
                    along: [cos, sin],
                    v,
                    from,
                    to,
                    near: near
                        .iter()
                        .filter(|s| {
                            s[0][0].min(s[1][0]) <= to + beside
                                && s[0][0].max(s[1][0]) >= from - beside
                        })
                        .copied()
                        .collect(),
                };
                self.stretch(&stretch, &mut draw, told, &mut strokes)?;
            }
            if row % 2 == 1 {
                strokes.reverse();
                for made in &mut strokes {
                    made.points.reverse();
                    std::mem::swap(&mut made.stroke.from, &mut made.stroke.to);
                }
            }
            out.extend(strokes);
        }
        Ok(out)
    }

    /// The strokes of one stretch of a row.
    fn stretch(
        &self,
        on: &Stretch,
        draw: &mut Draw,
        told: &mut Told,
        out: &mut Vec<Made>,
    ) -> Result<(), CamError> {
        let op = self.op;
        let least = op.max_overlap * (1.0 - op.variation / 100.0);
        let shares = [least / 100.0, op.max_overlap / 100.0];
        let drawn = |draw: &mut Draw| {
            let (len, depth) = (draw.within(op.length), draw.within(op.depth));
            (Scoop::new(len, depth), draw.within(shares))
        };
        let back = draw.unit();
        let (mut scoop, mut over) = drawn(draw);
        let mut at = on.from - back * scoop.len;
        while at < on.to {
            crate::stop::check()?;
            told.drawn += 1;
            if told.drawn > MAX_STROKES {
                return Err(CamError::new(TOO_MANY));
            }
            let mut pieces = Vec::new();
            if on.fits(at, &scoop) {
                pieces.push((at, 1.0));
            } else {
                let (from, to) = (at.max(on.from), (at + scoop.len).min(on.to));
                on.fitted(from, to, &scoop, 1, &mut pieces);
            }
            for (from, share) in pieces {
                let cut = Scoop::new(share * scoop.len, share * scoop.depth);
                let Some(made) = self.stroke(on, from, &cut, share >= 1.0) else {
                    continue;
                };
                if self.in_air(&made.points) {
                    told.air += 1;
                    continue;
                }
                told.lines += made.points.len();
                if told.lines > MAX_LINES {
                    return Err(CamError::new(TOO_LONG));
                }
                out.push(made);
            }
            let (next, then) = drawn(draw);
            at += scoop.len - over * scoop.len.min(next.len);
            (scoop, over) = (next, then);
        }
        Ok(())
    }

    /// A row's stroke; none where the surface under it does not take it.
    fn stroke(&self, on: &Stretch, from: f64, scoop: &Scoop, full: bool) -> Option<Made> {
        // On a surface half of the tolerance is for its shape.
        let share = match self.site.surface {
            Some(_) => 0.5,
            None => 1.0,
        };
        let half = scoop.marks(self.op.tolerance * share);
        let mut marks = half.clone();
        marks.extend(half.iter().rev().skip(1).map(|s| scoop.len - s));
        let points = self
            .points(&marks, &|s| on.xy(from + s), &|s| {
                scoop.below(s.min(scoop.len - s))
            })
            .ok()?;
        Some(self.made(points, scoop, full))
    }

    fn made(&self, points: Vec<P3>, scoop: &Scoop, full: bool) -> Made {
        // Rounded, but never below the deepest it may go.
        let floor = self.op.top - self.op.depth[1];
        let level = self.site.surface.is_none();
        let mut points: Vec<P3> = points
            .into_iter()
            .map(|p| {
                let [x, y, z] = p.map(rounded);
                [x, y, if level { z.max(floor) } else { z }]
            })
            .collect();
        points.dedup();
        Made {
            stroke: TextureStroke {
                from: points[0],
                to: points[points.len() - 1],
                length: scoop.len,
                depth: scoop.depth,
                full,
            },
            points,
        }
    }

    /// The strokes along the picked curves, the nearest next.
    fn along_curves(&self, told: &mut Told) -> Result<Vec<Made>, CamError> {
        let op = self.op;
        let mut left = Vec::new();
        for (k, curve) in op.curves.iter().enumerate() {
            crate::stop::check()?;
            if k >= MAX_STROKES {
                return Err(CamError::new(TOO_MANY));
            }
            curve.validate().map_err(CamError::new)?;
            let mut draw = Draw::of(op.seed, u32::MAX, k as u32);
            let (len, depth) = (draw.within(op.length), draw.within(op.depth));
            let Some(made) = self.along(curve, Scoop::new(len, depth))? else {
                told.short += 1;
                continue;
            };
            told.drawn += 1;
            if self.in_air(&made.points) {
                told.air += 1;
                continue;
            }
            told.lines += made.points.len();
            if told.lines > MAX_LINES {
                return Err(CamError::new(TOO_LONG));
            }
            left.push(made);
        }
        let mut out: Vec<Made> = Vec::with_capacity(left.len());
        while !left.is_empty() {
            crate::stop::check()?;
            let at = out.last().map_or([0.0, 0.0, 0.0], |m| m.stroke.to);
            let far = |p: P3| dist2([p[0], p[1]], [at[0], at[1]]);
            let mut best = (0, false, f64::INFINITY);
            for (k, made) in left.iter().enumerate() {
                for (turned, p) in [(false, made.stroke.from), (true, made.stroke.to)] {
                    if far(p) < best.2 - POS_EPS {
                        best = (k, turned, far(p));
                    }
                }
            }
            let mut made = left.remove(best.0);
            if best.1 {
                made.points.reverse();
                std::mem::swap(&mut made.stroke.from, &mut made.stroke.to);
            }
            out.push(made);
        }
        Ok(out)
    }

    /// The stroke along a curve; none along one too short for any.
    fn along(&self, curve: &Contour, drawn: Scoop) -> Result<Option<Made>, CamError> {
        let tol = self.op.tolerance;
        let mut line: Vec<[f64; 2]> = polygon(curve, tol / 4.0)
            .into_iter()
            .map(|p| p.map(rounded))
            .collect();
        if curve.closed
            && let Some(&first) = line.first()
        {
            line.push(first);
        }
        line.dedup();
        let mut lengths = vec![0.0];
        for w in line.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + dist2(w[0], w[1]));
        }
        let whole = lengths[lengths.len() - 1];
        // A closed one runs on past its start until it is out again, so that
        // its whole length is cut to the depth.
        let (scoop, run) = if curve.closed {
            (drawn, whole + drawn.len)
        } else if whole >= drawn.len {
            (drawn, whole)
        } else {
            let share = whole / drawn.len;
            (Scoop::new(whole, drawn.depth * share), whole)
        };
        if whole <= 10.0 * tol || scoop.depth <= tol {
            return Ok(None);
        }
        let place = |s: f64| -> [f64; 2] {
            let mut s = s.clamp(0.0, run);
            if curve.closed {
                while s > whole {
                    s -= whole;
                }
            }
            let k = lengths
                .partition_point(|l| *l < s)
                .clamp(1, lengths.len() - 1);
            let (a, b) = (line[k - 1], line[k]);
            let t = (s - lengths[k - 1]) / (lengths[k] - lengths[k - 1]);
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        };
        let below = |s: f64| scoop.below(s.min(run - s).min(scoop.len / 2.0));
        let half = scoop.marks(tol / 2.0);
        let mut marks: Vec<f64> = half.clone();
        marks.extend(half.iter().map(|s| run - s));
        let mut lap = 0.0;
        while lap < run {
            marks.extend(lengths.iter().map(|l| l + lap).filter(|s| *s < run));
            lap += whole;
            if marks.len() > MAX_LINES {
                return Err(CamError::new(TOO_LONG));
            }
        }
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|b, a| *b - *a < 1e-6);
        // (The last one is the end itself.)
        if let Some(last) = marks.last_mut() {
            *last = run;
        }
        let refused = |(bar, at): (Bar, P3)| {
            CamError::new(match bar {
                Bar::Wall => CURVE_BLOCKED,
                Bar::Off => CURVE_OFF,
                Bar::Steep => CURVE_STEEP,
            })
            .placed_at(at)
        };
        if self.heavy() {
            let way = Way {
                at: &place,
                below: &below,
                keeps: &|_, _, _| true,
            };
            self.clear(&way, &marks).map_err(refused)?;
        }
        let points = self.points(&marks, &place, &below).map_err(refused)?;
        if points.len() < 2 {
            return Ok(None);
        }
        Ok(Some(self.made(points, &scoop, scoop.len >= drawn.len)))
    }

    /// Whether the tool goes from `from` to `to` at the height `z` clear of
    /// everything, by the margin of a drilling's hops.
    fn way_clear(&self, from: [f64; 2], to: [f64; 2], z: f64) -> bool {
        self.site.ways.is_none_or(|w| w.clear(from, to, z)) && self.over_stock(from, to, z)
    }

    fn over_stock(&self, from: [f64; 2], to: [f64; 2], z: f64) -> bool {
        let Some(stock) = self.site.stock else {
            return true;
        };
        if stock.top() <= z - HOP_MARGIN {
            return true;
        }
        let g = stock.grid;
        let holder = self.site.holder.iter().map(|(_, r)| *r);
        let widest = holder.fold(self.cutter.widest(), f64::max) + HOP_MARGIN;
        let span = |k: usize| g.span(k, from[k].min(to[k]) - widest, from[k].max(to[k]) + widest);
        let (Some((i0, i1)), Some((j0, j1))) = (span(0), span(1)) else {
            return true;
        };
        (j0..=j1).all(|j| {
            (i0..=i1).all(|i| {
                let up = stock.at(i, j) - (z - HOP_MARGIN);
                if up <= 0.0 {
                    return true;
                }
                let shank = self.cutter.shank.filter(|[_, over]| *over <= up);
                let holder = (self.site.holder.iter())
                    .filter(|(over, _)| *over <= up)
                    .map(|(_, r)| *r)
                    .fold(shank.map_or(0.0, |[r, _]| r), f64::max);
                let r = self.end.radius().max(holder) + HOP_MARGIN;
                side_distance([g.x(i), g.y(j)], &[from, to]) >= r
            })
        })
    }

    /// The strokes one after another: a short way low over the surface where
    /// it is clear, else at the clearance height; never a rapid into anything.
    fn linked(&self, strokes: &[Made]) -> Result<Toolpath, CamError> {
        let op = self.op;
        let heights = &op.heights;
        // Over a surface the Feed Height may lie under what is on the way.
        let lows = match self.site.surface {
            Some(_) => vec![heights.retract],
            None => vec![heights.approach(), heights.retract],
        };
        let mut b = PathBuilder::new();
        for made in strokes {
            crate::stop::check()?;
            let start = made.points[0];
            let xy = [start[0], start[1]];
            let on = b.at().is_some_and(|at| {
                dist2([at[0], at[1]], xy) <= POS_EPS && (at[2] - start[2]).abs() <= POS_EPS
            });
            if !on {
                let from = b.at();
                let low = from.and_then(|at| {
                    lows.iter().copied().find(|&z| {
                        z > at[2] && z > start[2] && self.way_clear([at[0], at[1]], xy, z)
                    })
                });
                match (from, low) {
                    (Some(at), Some(z)) => {
                        b.rapid([at[0], at[1], z]);
                        b.rapid([xy[0], xy[1], z]);
                    }
                    _ => {
                        let at = from.unwrap_or([xy[0], xy[1], heights.clearance]);
                        let across = self
                            .site
                            .ways
                            .is_none_or(|w| w.free([at[0], at[1]], xy, heights.clearance));
                        if !across {
                            return Err(CamError::new(NO_WAY).placed_at([
                                xy[0],
                                xy[1],
                                heights.clearance,
                            ]));
                        }
                        b.retract_to(xy, heights.clearance);
                        // Down at the rapid only as far as nothing is there.
                        if let Some(z) = lows
                            .iter()
                            .copied()
                            .find(|&z| z > start[2] && self.way_clear(xy, xy, z))
                        {
                            b.rapid([xy[0], xy[1], z]);
                        }
                    }
                }
                b.line(start, op.cutting.plunge_feed);
            }
            for w in made.points.windows(2) {
                b.line(w[1], self.feed(w[0], w[1]));
            }
        }
        if let Some(at) = b.at() {
            b.rapid([at[0], at[1], heights.clearance]);
        }
        Ok(b.finish())
    }

    /// The feed of a line: the cutting feed, held on a way down so that the
    /// tool goes down no faster than the plunge feed.
    fn feed(&self, from: P3, to: P3) -> f64 {
        let cutting = &self.op.cutting;
        let across = dist2([from[0], from[1]], [to[0], to[1]]);
        held_feed(cutting.feed, cutting.plunge_feed, across, from[2] - to[2])
    }
}

/// What a texture's strokes came to.
#[derive(Default)]
struct Told {
    drawn: usize,
    lines: usize,
    air: usize,
    /// Curves too short for a stroke.
    short: usize,
}

/// The `feed` of a cut `across` far that goes `down` (up below 0), held so
/// that the tool goes down no faster than the `plunge` feed.
pub(super) fn held_feed(feed: f64, plunge: f64, across: f64, down: f64) -> f64 {
    if down <= 0.0 {
        return feed;
    }
    let most = plunge * (across * across + down * down).sqrt() / down;
    if most >= feed {
        return feed;
    }
    // Down to a tenth, so that a post's rounding does not take it over.
    let tenths = (most * 10.0).floor() / 10.0;
    if tenths > 0.0 { tenths } else { most }
}

/// The distance of `p` from the line from `a` to `b`.
fn off_line(p: P3, a: P3, b: P3) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let e: [f64; 3] = std::array::from_fn(|k| p[k] - a[k]);
    let len2: f64 = d.iter().map(|v| v * v).sum();
    let t = if len2 > 0.0 {
        ((d[0] * e[0] + d[1] * e[1] + d[2] * e[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (0..3)
        .map(|k| (e[k] - t * d[k]) * (e[k] - t * d[k]))
        .sum::<f64>()
        .sqrt()
}

/// How far from its axis `tool` cuts with its tip `below` a level surface.
pub fn half_width(tool: &Tool, below: f64) -> Result<f64, CamError> {
    Ok(End::of(tool)?.half_width(below))
}

/// Which nodes of `grid` a texture is to cut: inside `areas` (each one's
/// outline and islands as points) and within `reach` of `lines` (mm). A node
/// on an outline counts: the cut's edge may touch it.
///
/// Where the part is as high on both sides of an outline, only this tells the
/// texture's own cut from one that went over the outline.
pub fn texture_nodes(
    grid: &Grid,
    areas: &[Vec<Vec<[f64; 2]>>],
    lines: &[Vec<[f64; 2]>],
    reach: f64,
) -> Vec<bool> {
    let mut nodes = vec![false; grid.nx * grid.ny];
    let column = |x: f64| ((x - grid.origin[0]) / grid.step[0]).clamp(0.0, grid.nx as f64);
    let row = |y: f64| ((y - grid.origin[1]) / grid.step[1]).clamp(0.0, grid.ny as f64);
    for area in areas {
        for j in 0..grid.ny {
            for (from, to) in stretches(area, grid.y(j)) {
                let (first, last) = (column(from - ON_LINE).ceil(), column(to + ON_LINE).floor());
                for i in first as usize..=last as usize {
                    if i < grid.nx {
                        nodes[grid.index(i, j)] = true;
                    }
                }
            }
        }
    }
    let within = reach + ON_LINE;
    for side in lines.iter().flat_map(|line| line.windows(2)) {
        let side: Side = [side[0], side[1]];
        let (low, high) = (
            [0, 1].map(|k| side[0][k].min(side[1][k]) - within),
            [0, 1].map(|k| side[0][k].max(side[1][k]) + within),
        );
        for j in row(low[1]).ceil() as usize..=row(high[1]).floor() as usize {
            for i in column(low[0]).ceil() as usize..=column(high[0]).floor() as usize {
                if i < grid.nx
                    && j < grid.ny
                    && side_distance([grid.x(i), grid.y(j)], &side) <= within
                {
                    nodes[grid.index(i, j)] = true;
                }
            }
        }
    }
    nodes
}

/// An area's outline and islands as points, as a texture reads them.
pub fn area_points(area: &Region, tolerance: f64) -> Vec<Vec<[f64; 2]>> {
    std::iter::once(&area.outer)
        .chain(&area.islands)
        .map(|c| polygon(c, tolerance / 10.0))
        .collect()
}

/// A curve as points, back to its start when it is closed.
pub fn curve_points(curve: &Contour, tolerance: f64) -> Vec<[f64; 2]> {
    let mut line = polygon(curve, tolerance / 4.0);
    if curve.closed
        && let Some(&first) = line.first()
    {
        line.push(first);
    }
    line
}

/// What is wrong with a texture's lengths, whatever its tool; none when they
/// go together.
pub fn texture_refusal(op: &TextureOp) -> Option<String> {
    let rows = op.curves.is_empty();
    let more = |v: f64| v.is_finite() && v > 0.0;
    let percent = |v: f64| v.is_finite() && (0.0..=100.0).contains(&v);
    let said = |text: &str| Some(text.to_owned());
    if !op.depth.iter().all(|d| more(*d)) {
        return said("The Min and Max Cut Depth must be more than 0.");
    }
    if op.depth[0] > op.depth[1] {
        return said("The Min Cut Depth must not be more than the Max Cut Depth.");
    }
    if !op.length.iter().all(|l| more(*l)) {
        return said("The Min and Max Cut Length must be more than 0.");
    }
    if op.length[0] > op.length[1] {
        return said("The Min Cut Length must not be more than the Max Cut Length.");
    }
    if op.depth[1] > op.length[0] / 2.0 + 1e-9 {
        return said(
            "The Max Cut Depth must be at most half the Min Cut Length: a stroke cannot go down and out again in less.",
        );
    }
    if !(more(op.tolerance) && op.tolerance >= 1e-4 && op.tolerance <= 1.0) {
        return said("The Texture's tolerance must be from 0.0001 to 1 mm.");
    }
    if !rows {
        return None;
    }
    if !percent(op.max_overlap) || op.max_overlap >= 100.0 {
        return said("The Max Overlap must be from 0 to less than 100 %.");
    }
    if op.length[0] * (1.0 - op.max_overlap / 100.0) < LEAST_PITCH {
        return said(
            "With this Max Overlap the strokes hardly get on along their row: lower it, or raise the Min Cut Length.",
        );
    }
    if !percent(op.variation) {
        return said("The Variation must be from 0 to 100 %.");
    }
    if !more(op.stepover) {
        return said("The Stepover must be more than 0.");
    }
    if !op.angle.is_finite() {
        return said("The Angle must be a number.");
    }
    if !(op.boundary_offset.is_finite() && op.boundary_offset >= 0.0) {
        return said("The Boundary Offset must be 0 or more.");
    }
    None
}

fn check(op: &TextureOp, site: &TextureSite, tool: &Tool) -> Result<(), CamError> {
    tool.validate().map_err(CamError::new)?;
    op.cutting.validate().map_err(CamError::new)?;
    op.heights.validate(op.top)?;
    if let Some(why) = texture_refusal(op) {
        return Err(CamError::new(why));
    }
    let deepest = op.depth[1];
    if !(op.step_down.is_finite() && op.step_down > 0.0) {
        return Err(CamError::new("The step down must be more than zero."));
    }
    if deepest > op.step_down + 1e-9 {
        return Err(CamError::new(format!(
            "The Max Cut Depth is more than the Step Down of {} mm, and a Texture is cut in one pass: lower the Max Cut Depth, or raise the Step Down if the tool can take it.",
            fmt_mm(op.step_down)
        )));
    }
    if deepest > tool.flute_length + 1e-9 {
        return Err(CamError::new(format!(
            "The Max Cut Depth is more than the tool's flutes, which are {} mm long: lower it, or use a tool with longer flutes.",
            fmt_mm(tool.flute_length)
        )));
    }
    if deepest > tool.length + 1e-9 {
        return Err(CamError::new(
            "The cut is deeper than the tool sticks out of its holder.",
        ));
    }
    match site.surface {
        None if op.top - deepest <= op.stock_bottom + POS_EPS => Err(CamError::new(
            "The Texture would cut through the stock: lower the Max Cut Depth, raise the Top, or use a thicker stock.",
        )),
        Some(surface) if surface.bounds().1[2] >= op.heights.retract - 1e-9 => Err(CamError::new(
            "The bodies reach up to the retract height: raise it above them.",
        )),
        _ => Ok(()),
    }
}

/// The toolpath of a texture among what `site` says is there.
pub fn texture(op: &TextureOp, site: &TextureSite, tool: &Tool) -> Result<Textured, CamError> {
    let end = End::of(tool)?;
    check(op, site, tool)?;
    let maker = Maker {
        op,
        site,
        end,
        cutter: SurfaceCutter::of_tool_or_v_bit(tool)?.under_shank_of(tool),
    };
    let mut told = Told::default();
    let strokes = if op.curves.is_empty() {
        let mut all = Vec::new();
        for (k, area) in op.areas.iter().enumerate() {
            // (An area picked twice is textured once.)
            if op.areas[..k].contains(area) {
                continue;
            }
            area.validate().map_err(CamError::new)?;
            all.extend(maker.rows(k as u32, area, &mut told)?);
        }
        all
    } else {
        maker.along_curves(&mut told)?
    };
    if strokes.is_empty() {
        return Err(CamError::nothing(if told.air > 0 {
            ALL_AIR
        } else {
            NOTHING
        }));
    }
    if site.surface.is_some()
        && strokes
            .iter()
            .flat_map(|s| &s.points)
            .any(|p| p[2] <= op.stock_bottom + POS_EPS)
    {
        return Err(CamError::new(
            "The Texture would cut through the stock: lower the Max Cut Depth, or use a thicker stock.",
        ));
    }
    let mut notes = Vec::new();
    if told.air > 0 {
        notes.push(if told.air == 1 {
            "1 stroke is left out: earlier operations have cleared the material under it."
                .to_owned()
        } else {
            format!(
                "{} strokes are left out: earlier operations have cleared the material under them.",
                told.air
            )
        });
    }
    if told.short > 0 {
        notes.push("Picked curves too short for a stroke are left out.".to_owned());
    }
    Ok(Textured {
        toolpath: maker.linked(&strokes)?,
        strokes: strokes.iter().map(|s| s.stroke).collect(),
        notes,
    })
}

#[cfg(test)]
#[path = "texture_tests.rs"]
mod tests;
