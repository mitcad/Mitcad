// SPDX-License-Identifier: MIT
//! Inlay (docs/cam.md, "Inlay", mitcad#8015): the pocket and the piece of
//! an inlay cut from the same outlines, so that the piece turned over fits
//! the pocket.
//!
//! With a V-bit both halves are V-Carves ([`super::vcarve`]). The pocket is
//! the outlines carved from the surface down to the Pocket Depth `P`. The
//! piece is what a V-Carve of everything *round* the mirrored outlines
//! leaves standing, within a border: its Start Depth `S = P − B` (`B` the
//! Bottom Gap) is where the piece is exactly as large as the outlines, and
//! it goes on by the Surface Gap `A` below that, `C = S + A` in all. Turned
//! over, the piece's face lies `S` deep in the pocket and the floor round
//! it `A` over the pocket's surface. The outlines themselves are never
//! offset, so that a stroke too narrow for the full height still stands as
//! a ridge.
//!
//! The material over Start Depth is solid, unlike an ordinary V-Carve's:
//! the passes start at the surface, and the V-bit's cone and flutes have to
//! reach the whole depth ([`InlayFit::check_reach`]).
//!
//! With an end mill the walls are straight: the outlines' corners are
//! rounded to the tool's radius on both halves alike, and the piece is
//! smaller by the Side Clearance all round.

use serde::{Deserialize, Serialize};

use cavalier_contours::shape_algorithms::Shape;

use super::contour::{ContourOp, Side, contour, shape_loops};
use super::entry::Entry;
use super::pocket::{PocketOp, pocket, shape_offset};
use super::rest::{RestStockOp, rest_from_stock};
use super::vcarve::{VCarveArea, crosses, narrower_than};
use super::{Depths, Direction, Heights};
use crate::CamError;
use crate::geom::{Contour, Region, Vertex};
use crate::stock::HeightMap;
use crate::tool::{Cutting, Tool, ToolShape, fmt_mm};
use crate::toolpath::Toolpath;

/// The Sharp Corner Angle of an Inlay when not given (degrees): more open
/// corners are followed than in a V-Carve, as both halves have to meet
/// there.
pub const DEFAULT_SHARP_CORNER_ANGLE: f64 = 170.0;

/// An Inlay's lengths when not given (mm).
pub const DEFAULT_BOTTOM_GAP: f64 = 0.5;
pub const DEFAULT_SURFACE_GAP: f64 = 2.0;
pub const DEFAULT_BORDER_WIDTH: f64 = 10.0;
pub const DEFAULT_SIDE_CLEARANCE: f64 = 0.1;

/// Lengths closer than this are the same (mm): a cone exactly as high as
/// the cut is deep reaches it.
const SAME: f64 = 1e-6;

/// How much larger than the tool's radius the corners of straight walls
/// are (mm), so that the tool runs round them.
const CORNER_SPARE: f64 = 0.01;

const NO_AREAS: &str = "The Inlay has no closed outlines to cut.";
const CROSSING: &str = "Outlines of the Inlay cross, overlap or share an edge, so neither half is cut: repair them with Merge Regions or Clean Up in their sketch.";
const HEIGHTS_DIFFER: &str =
    "The outlines of an inlay piece lie at different heights: set its Top.";
const NEEDS_FLAT: &str = "Straight walls of an Inlay need a flat end mill.";
const NOTHING_LEFT: &str = "The end mill is too large for the Inlay's outlines: choose a smaller one, or a V-bit with sloping walls.";
const LEFT_OUT: &str = "Strokes and gaps of the outlines narrower than the end mill are left out of both halves: use a smaller end mill, or a V-bit with sloping walls.";
const UNSTABLE: &str =
    "The Inlay's outlines are too fine for the end mill's radius: choose a smaller one.";

/// The two halves of an inlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlayHalf {
    /// The pocket in the base material.
    #[default]
    Pocket,
    /// The piece turned over into it, cut from the mirrored outlines.
    Piece,
}

/// An inlay's lengths (mm), the same for both halves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlaySizes {
    /// Pocket Depth: how deep the pocket is.
    pub pocket_depth: f64,
    /// Bottom Gap: how far the piece's face stays over the pocket's floor.
    pub bottom_gap: f64,
    /// Surface Gap: between the two surfaces, for the saw or the plane.
    pub surface_gap: f64,
    /// Border Width: how far round the outlines the piece is cleared.
    pub border_width: f64,
}

impl InlaySizes {
    /// The gaps in words when they give no inlay.
    pub fn validate(&self, half: InlayHalf) -> Result<(), CamError> {
        let more = |v: f64| v.is_finite() && v > 0.0;
        if !more(self.pocket_depth) {
            return Err(CamError::new("The Pocket Depth must be more than 0."));
        }
        if !(self.bottom_gap.is_finite() && self.bottom_gap >= 0.0) {
            return Err(CamError::new("The Bottom Gap must be 0 or more."));
        }
        if self.bottom_gap >= self.pocket_depth - SAME {
            return Err(CamError::new(
                "The Bottom Gap must be less than the Pocket Depth.",
            ));
        }
        if half == InlayHalf::Piece {
            if !more(self.surface_gap) {
                return Err(CamError::new("The Surface Gap must be more than 0."));
            }
            if !more(self.border_width) {
                return Err(CamError::new("The Border Width must be more than 0."));
            }
        }
        Ok(())
    }

    /// Start Depth: where the half is exactly as large as the outlines.
    pub fn start_depth(&self, half: InlayHalf) -> f64 {
        match half {
            InlayHalf::Pocket => 0.0,
            InlayHalf::Piece => self.pocket_depth - self.bottom_gap,
        }
    }

    /// How far it goes on below Start Depth.
    pub fn flat_depth(&self, half: InlayHalf) -> f64 {
        match half {
            InlayHalf::Pocket => self.pocket_depth,
            InlayHalf::Piece => self.surface_gap,
        }
    }

    /// The whole cut, from the surface.
    pub fn depth(&self, half: InlayHalf) -> f64 {
        self.start_depth(half) + self.flat_depth(half)
    }

    /// The gap over the half's flat floor, which its ridges stay below.
    fn gap(&self, half: InlayHalf) -> f64 {
        match half {
            InlayHalf::Pocket => self.bottom_gap,
            InlayHalf::Piece => self.surface_gap,
        }
    }
}

/// What a V-Carve or its clearance keeps to as half of an inlay: the
/// material over its Start Depth is solid, the V-bit reaches the whole
/// depth, and nothing is left standing that the other half would meet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InlayFit {
    pub half: InlayHalf,
    /// The gap over the flat floor (mm).
    pub gap: f64,
    /// The walls are an end mill's: no cone sets the floor's edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub straight: bool,
    /// The mirrored outlines a piece keeps: a V-bit with a flat tip lowers
    /// their ridges to what it leaves of the pocket there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Region>,
}

impl InlayFit {
    /// Refuses a V-bit whose cone or flutes end before `depth` (mm from the
    /// surface), as a half cut less deep does not fit the other.
    pub(super) fn check_reach(&self, tool: &Tool, cone: f64, depth: f64) -> Result<(), CamError> {
        let smaller = match self.half {
            InlayHalf::Pocket => "a smaller Pocket Depth",
            InlayHalf::Piece => "a smaller Pocket Depth or Surface Gap",
        };
        if cone < depth - SAME {
            return Err(CamError::new(format!(
                "The V-bit's cone is {} mm high and has to reach {} mm deep: use a larger V-bit or {smaller}.",
                fmt_mm(cone),
                fmt_mm(depth)
            )));
        }
        if tool.flute_length < depth - SAME {
            return Err(CamError::new(format!(
                "The V-bit's flutes are {} mm long and have to reach {} mm deep: use a V-bit with longer flutes or {smaller}.",
                fmt_mm(tool.flute_length),
                fmt_mm(depth)
            )));
        }
        Ok(())
    }
}

/// How the walls of an inlay stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlayWallKind {
    /// As the V-bit's cone, so that the halves wedge together.
    #[default]
    Sloping,
    /// Upright, by an end mill, with a clearance between the halves.
    Straight,
}

/// How the walls of an inlay are cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InlayWalls {
    /// Sloping, by a V-bit.
    Sloping,
    /// Straight, by an end mill of this radius; the piece smaller by the
    /// clearance on each side (mm).
    Straight { radius: f64, clearance: f64 },
}

/// One half of an inlay as its operations cut it: the V-Carve's (or the
/// end mill's) areas and depths.
#[derive(Clone, Debug, PartialEq)]
pub struct InlayShape {
    pub areas: Vec<VCarveArea>,
    pub start_depth: f64,
    pub flat_depth: f64,
    pub fit: InlayFit,
    pub notes: Vec<String>,
}

/// The areas and depths of `half` of the inlay of the outlines `source`.
/// The piece's are everything round the outlines mirrored left to right
/// about the middle of their bounds, within the bounds widened by the
/// Border Width. Refused in words when the outlines or lengths give no two
/// halves that fit.
pub fn inlay_shape(
    source: &[VCarveArea],
    half: InlayHalf,
    sizes: &InlaySizes,
    walls: InlayWalls,
) -> Result<InlayShape, CamError> {
    sizes.validate(half)?;
    if source.is_empty() {
        return Err(CamError::new(NO_AREAS));
    }
    for a in source {
        a.region.validate().map_err(CamError::new)?;
        if !a.top.is_finite() {
            return Err(CamError::new("The depths must be numbers."));
        }
    }
    let regions: Vec<Region> = source.iter().map(|a| a.region.clone()).collect();
    let (lo, hi) = bounds(&regions).ok_or_else(|| CamError::new(NO_AREAS))?;
    // Both halves refuse the same outlines, before either is cut.
    let round = grown(lo, hi, 1.0);
    for r in around(&regions, &round)? {
        if crosses(&r)? {
            return Err(CamError::new(CROSSING));
        }
    }
    let mut shape = InlayShape {
        areas: source.to_vec(),
        start_depth: sizes.start_depth(half),
        flat_depth: sizes.flat_depth(half),
        fit: InlayFit {
            half,
            gap: sizes.gap(half),
            straight: matches!(walls, InlayWalls::Straight { .. }),
            kept: Vec::new(),
        },
        notes: Vec::new(),
    };
    let top = source[0].top;
    let level = source.iter().all(|a| (a.top - top).abs() <= SAME);
    if half == InlayHalf::Piece && !level {
        return Err(CamError::new(HEIGHTS_DIFFER));
    }
    let area = |region: Region, top: f64| VCarveArea {
        region,
        top,
        letter: None,
    };
    let kept = match walls {
        InlayWalls::Sloping => regions,
        InlayWalls::Straight { radius, clearance } => {
            if !(clearance.is_finite() && clearance >= 0.0) {
                return Err(CamError::new("The Side Clearance must be 0 or more."));
            }
            // Areas at different heights are rounded each height alone.
            let mut all = Vec::new();
            shape.areas.clear();
            for (z, regions) in by_height(source) {
                let (rounded, left_out) = rounded(&regions, radius + CORNER_SPARE)?;
                if left_out {
                    shape.notes = vec![LEFT_OUT.to_owned()];
                }
                shape
                    .areas
                    .extend(rounded.iter().map(|r| area(r.clone(), z)));
                all.extend(rounded);
            }
            if all.is_empty() {
                return Err(CamError::new(NOTHING_LEFT));
            }
            if half == InlayHalf::Piece && clearance > 0.0 {
                all = offset(&all, clearance);
                if all.is_empty() {
                    return Err(CamError::new(
                        "The Side Clearance leaves nothing of the piece: choose a smaller one.",
                    ));
                }
            }
            all
        }
    };
    if half == InlayHalf::Piece {
        // Mirrored together, so that a text reads right once it is turned
        // over.
        let axis = lo[0] + hi[0];
        let kept: Vec<Region> = kept.iter().map(|r| mirrored(r, axis)).collect();
        let border = grown(lo, hi, sizes.border_width);
        shape.areas = around(&kept, &border)?
            .into_iter()
            .map(|r| area(r, top))
            .collect();
        if !shape.fit.straight {
            shape.fit.kept = kept;
        }
    }
    Ok(shape)
}

/// Half of an inlay with straight walls: an end mill over the areas from
/// the surface to the whole depth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlayStraightOp {
    pub areas: Vec<VCarveArea>,
    /// The whole depth from the surface (mm).
    pub depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover: Option<f64>,
    pub step_down: f64,
    #[serde(default)]
    pub direction: Direction,
    pub heights: Heights,
    pub cutting: Cutting,
    #[serde(default)]
    pub entry: Entry,
}

/// The toolpath of a half with straight walls: its areas pocketed; with
/// `stock` (as the clearance tools left it) only what they left, then once
/// round every wall.
pub fn inlay_straight(
    op: &InlayStraightOp,
    tool: &Tool,
    stock: Option<&HeightMap>,
) -> Result<Toolpath, CamError> {
    if tool.shape != ToolShape::FlatEndMill {
        return Err(CamError::new(NEEDS_FLAT));
    }
    if op.areas.is_empty() {
        return Err(CamError::new(NO_AREAS));
    }
    let mut all = Toolpath::default();
    for area in &op.areas {
        crate::stop::check()?;
        let depths = Depths {
            top: area.top,
            bottom: area.top - op.depth,
            step_down: op.step_down,
        };
        let Some(stock) = stock else {
            let path = pocket(
                &PocketOp {
                    region: area.region.clone(),
                    stepover: op.stepover,
                    direction: op.direction,
                    depths,
                    heights: op.heights,
                    stock_to_leave: 0.0,
                    cutting: op.cutting,
                    entry: op.entry,
                    adaptive: None,
                    finish: Default::default(),
                },
                tool,
            )?;
            all.moves.extend(path.moves);
            continue;
        };
        let rest = rest_from_stock(
            &RestStockOp {
                region: area.region.clone(),
                stepover: op.stepover,
                direction: op.direction,
                depths,
                heights: op.heights,
                stock_to_leave: 0.0,
                cutting: op.cutting,
                entry: op.entry,
            },
            stock,
            tool,
        )?;
        all.moves.extend(rest.moves);
        // What the rest cut takes for cleared may stand a hair over the
        // wall: the walls once round on their own.
        let mut contours = vec![area.region.outer.clone()];
        contours.extend(area.region.islands.iter().cloned());
        let mut sides = vec![Side::Inside];
        sides.resize(contours.len(), Side::Outside);
        let walls = contour(
            &ContourOp {
                contours,
                side: Side::Inside,
                direction: op.direction,
                depths,
                heights: op.heights,
                stock_to_leave: 0.0,
                cutting: op.cutting,
                entry: Entry::Plunge,
                tabs: None,
                ramp: None,
                lead: None,
                lead_out: None,
                entry_points: Vec::new(),
                extension: 0.0,
                sides,
                finishing: None,
                finish_feed: None,
                slot_feed: None,
                repeat_finishing: false,
                finishing_overlap: 0.0,
                finishing_stepdowns: None,
                finish_at_final_depth: false,
                order_by_depth: false,
            },
            tool,
        )?;
        all.moves.extend(walls.moves);
    }
    Ok(all)
}

/// The bounds of the regions' outer outlines.
fn bounds(regions: &[Region]) -> Option<([f64; 2], [f64; 2])> {
    regions
        .iter()
        .filter_map(|r| r.outer.bounds())
        .reduce(|(lo, hi), (a, b)| {
            (
                [lo[0].min(a[0]), lo[1].min(a[1])],
                [hi[0].max(b[0]), hi[1].max(b[1])],
            )
        })
}

fn grown(lo: [f64; 2], hi: [f64; 2], by: f64) -> Contour {
    Contour::rectangle([lo[0] - by, lo[1] - by], [hi[0] + by, hi[1] + by])
}

/// The region mirrored left to right: X becomes `axis − X`, its outlines
/// running the way they did.
fn mirrored(region: &Region, axis: f64) -> Region {
    let flip = |c: &Contour| {
        let vertices = c
            .vertices
            .iter()
            .map(|v| Vertex::new(axis - v.x, v.y, -v.bulge))
            .collect();
        Contour {
            vertices,
            closed: c.closed,
        }
        .reversed()
    };
    Region::new(
        flip(&region.outer),
        region.islands.iter().map(flip).collect(),
    )
}

/// How many of the other outlines each one lies in.
fn depths_of(loops: &[&Contour]) -> Vec<usize> {
    loops
        .iter()
        .enumerate()
        .map(|(i, c)| {
            loops
                .iter()
                .enumerate()
                .filter(|&(j, o)| j != i && o.encloses(c, SAME))
                .count()
        })
        .collect()
}

/// Everything within `border` that the regions do not cover: the land
/// round them and in their holes. Regions that cover one another are
/// refused.
fn around(regions: &[Region], border: &Contour) -> Result<Vec<Region>, CamError> {
    let mut loops: Vec<&Contour> = Vec::new();
    let mut hole: Vec<bool> = Vec::new();
    for r in regions {
        loops.push(&r.outer);
        hole.push(false);
        for i in &r.islands {
            loops.push(i);
            hole.push(true);
        }
    }
    let depth = depths_of(&loops);
    if depth.iter().zip(&hole).any(|(d, h)| (d % 2 == 1) != *h) {
        return Err(CamError::new(CROSSING));
    }
    let within = |outer: Option<usize>, at: usize| -> Vec<Contour> {
        (0..loops.len())
            .filter(|&k| depth[k] == at && outer.is_none_or(|o| loops[o].encloses(loops[k], SAME)))
            .map(|k| loops[k].clone())
            .collect()
    };
    let mut out = vec![Region::new(border.clone(), within(None, 0))];
    for (k, c) in loops.iter().enumerate() {
        if hole[k] {
            out.push(Region::new((*c).clone(), within(Some(k), depth[k] + 1)));
        }
    }
    Ok(out)
}

/// The regions the outlines close in, even-odd.
fn regions_of(loops: &[Contour]) -> Vec<Region> {
    let refs: Vec<&Contour> = loops.iter().collect();
    let depth = depths_of(&refs);
    (0..loops.len())
        .filter(|&k| depth[k].is_multiple_of(2))
        .map(|k| {
            let islands = (0..loops.len())
                .filter(|&i| depth[i] == depth[k] + 1 && loops[k].encloses(&loops[i], SAME))
                .map(|i| loops[i].clone())
                .collect();
            Region::new(loops[k].clone(), islands)
        })
        .collect()
}

/// The regions together, `d` in from their outlines (out when negative).
fn offset(regions: &[Region], d: f64) -> Vec<Region> {
    let plines = regions.iter().flat_map(|r| {
        std::iter::once(r.outer.oriented(true).to_pline())
            .chain(r.islands.iter().map(|i| i.oriented(false).to_pline()))
    });
    let shape = shape_offset(&Shape::from_plines(plines), d);
    regions_of(&shape_loops(&shape, false))
}

fn area_of(regions: &[Region]) -> f64 {
    regions
        .iter()
        .map(|r| r.outer.area().abs() - r.islands.iter().map(|i| i.area().abs()).sum::<f64>())
        .sum()
}

/// The regions as an end mill of `radius` cuts them from the inside and,
/// for the piece, from the outside: every corner rounded to the radius.
/// With whether strokes or gaps narrower than the tool were left out.
fn rounded(regions: &[Region], radius: f64) -> Result<(Vec<Region>, bool), CamError> {
    let Some((lo, hi)) = bounds(regions) else {
        return Ok((Vec::new(), false));
    };
    let border = grown(lo, hi, 4.0 * radius);
    let opened = |regions: &[Region]| offset(&offset(regions, radius), -radius);
    let mut left_out = false;
    for r in regions.iter().chain(&around(regions, &border)?) {
        left_out |= narrower_than(r, radius)?;
    }
    let mut out = opened(regions);
    // Rounding the outside may make a neck the inside does not fit, and the
    // other way round: until both keep it.
    for _ in 0..8 {
        if out.is_empty() {
            return Ok((out, true));
        }
        let outside: Vec<Region> = around(&out, &border)?
            .iter()
            .flat_map(|r| opened(std::slice::from_ref(r)))
            .collect();
        // Back to the inside: the outlines of the land but the border's.
        let loops: Vec<Contour> = outside
            .iter()
            .flat_map(|r| std::iter::once(&r.outer).chain(&r.islands))
            .cloned()
            .collect();
        let refs: Vec<&Contour> = loops.iter().collect();
        let inner: Vec<Contour> = depths_of(&refs)
            .into_iter()
            .zip(&loops)
            .filter(|(d, _)| *d > 0)
            .map(|(_, c)| c.clone())
            .collect();
        let closed = regions_of(&inner);
        let next = opened(&closed);
        let same = (area_of(&next) - area_of(&closed)).abs() <= 1e-4 * area_of(&closed).max(1.0);
        out = next;
        if same {
            return Ok((out, left_out));
        }
    }
    Err(CamError::new(UNSTABLE))
}

/// The areas' regions by the height of their top.
fn by_height(areas: &[VCarveArea]) -> Vec<(f64, Vec<Region>)> {
    let mut out: Vec<(f64, Vec<Region>)> = Vec::new();
    for a in areas {
        match out.iter_mut().find(|(z, _)| (*z - a.top).abs() <= SAME) {
            Some((_, regions)) => regions.push(a.region.clone()),
            None => out.push((a.top, vec![a.region.clone()])),
        }
    }
    out
}

#[cfg(test)]
#[path = "inlay_tests.rs"]
mod tests;
