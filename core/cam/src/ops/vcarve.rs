// SPDX-License-Identifier: MIT
//! V-Carve (docs/cam.md, "V-Carve", mitcad#5828): an engraving cutter or a
//! chamfer mill (a V-bit) follows the centre line of closed outlines (text,
//! logos, sketch regions, planar faces), as deep at each point as the
//! outlines are wide there, so that its cone cuts every wall at the top
//! and rises smoothly into sharp tips.
//!
//! The centre line is the medial axis of each area (an outer outline with
//! its holes and islands, even-odd): the exact Voronoi diagram of its
//! segments (lines kept whole, arcs as even chords within a quarter of the
//! tolerance), its coordinates on a 1 µm integer grid round the area's
//! middle and everything else in double precision. Its edges inside the
//! area are kept with the radius of the largest circle inscribed at each
//! of their points; the edges whose two nearest walls meet at less than
//! `180° − Sharp Corner Angle` (the spokes into flat corners, the joints
//! of an arc's chords) are pruned; an area left without edges (a round
//! dot) is cut by one plunge at its deepest point.
//!
//! For the radius `r`, the tip's diameter `t` and the included angle `α`
//! the tip goes `(r − t/2) / tan(α/2)` below Start Depth (as
//! [`crate::stock::Cutter::of`] shapes the cone), never deeper than the
//! cone is high, the flutes are long or the Flat Depth; where the outlines
//! are narrower than the tip nothing is cut (noted). The edges are joined
//! into trails (nearest first, the straightest way on at each branch) and
//! each trail is fitted: points are dropped only where the line between
//! the kept ones stays within the tolerance in XY, is never deeper than
//! the exact path and at most the tolerance shallower, and its cone stays
//! inside the walls. Every fitted move is then checked against the
//! original outlines, between its ends too: a move whose cone would reach
//! past a wall is lifted there (noted).
//!
//! Where the outlines are wider than the cone at the deepest it may go
//! (Flat Depth), the floor is cleared there by offset rings of the V-bit:
//! the wall's at `d tan(α/2) + t/2` inside the outlines, then inwards by
//! the Flat Stepover (40 % of the width at that depth unless given, at
//! most the flat tip's width with a flat tip). With a flat tip, a ring
//! halfway between two where an inner ring's convex corner leaves floor
//! beyond the tip's reach, and one inside the innermost ring where the
//! floor there is farther from it (mitcad#5844). A pointed tip leaves
//! ridges between the rings: their height is noted.
//!
//! Maximum Stepdown cuts the trails and the rings in passes from Start
//! Depth down (the [`Depths::levels`]): each pass only where the path goes
//! deeper than the one before, held up at its level, the last pass the
//! full path.
//!
//! Arcs in the fitted path (mitcad#5834): after the lines, runs of kept
//! points are joined into XY arcs (Z even along them, a helix) where the
//! arc keeps the same rules as a line: within the tolerance of the exact
//! path in XY, never deeper than it and at most the tolerance shallower,
//! its cone within half the tolerance of the inscribed radius; the check
//! against the outlines then samples the arcs too.
//!
//! Clearance tools (VC4, mitcad#5834): end mills, each a tree operation of
//! its own before the V-Carve ([`vcarve_clearance`]), largest first. The
//! first pockets each area's floor, its walls `d tan(α/2) + t/2` inside
//! the outlines plus its Allowance; each later one cuts only what the ones
//! before it left ([`super::rest::rest_from_stock`] on their simulated
//! stock). The V-bit then cuts its rings only where they left floor
//! (`cleared_by`): the wall's ring, the Allowance and the corners and
//! narrow parts the round tools could not reach. Corner Sharpen (VC5)
//! adds a pass into each corner of the floor the round tools left: along
//! the corner's bisector from where they cleared into the corner at the
//! Flat Depth, then rising on outwards into the outlines' corner, as deep
//! as they are wide there.

use std::collections::HashMap;

use boostvoronoi::prelude::{Builder, Diagram, Line as VLine, Point as VPoint, SourceCategory};
use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
use serde::{Deserialize, Serialize};

use super::contour::shape_loops;
use super::entry::Entry;
use super::inlay::{InlayFit, InlayHalf};
use super::path::{Area, Path, inside_region, region_distance};
use super::pocket::{PocketOp, is_empty, pocket, region_shape};
use super::rest::{RestStockOp, pieces_of_loop, rest_from_stock, stretches_where};
use super::{Depths, Direction, Heights, check_cutter};
use crate::CamError;
use crate::geom::{Contour, Region, Segment};
use crate::stock::HeightMap;
use crate::tool::{Cutting, Tool, ToolShape, fmt_mm};
use crate::toolpath::{Move, PathBuilder, Toolpath, arc_sweep, move_points};

/// The integer grid of the Voronoi diagram: units per millimetre (1 µm).
const SCALE: f64 = 1000.0;

/// How far a point rounded onto the grid can be from where it was (mm):
/// half a grid unit's diagonal, and a little more. A corner of the path
/// this close outside an outline is on it.
const ON_GRID: f64 = 0.75 / SCALE;

/// The largest an area may be from its middle on the grid (units), so
/// that the diagram's integer predicates stay exact.
const GRID_LIMIT: f64 = 1_000_000_000.0;

/// The Sharp Corner Angle when not given (degrees).
pub const DEFAULT_SHARP_CORNER_ANGLE: f64 = 160.0;

/// The tolerance in XY and Z when not given (mm).
pub const DEFAULT_TOLERANCE: f64 = 0.01;

/// The least and the most the tolerance may be (mm).
const MIN_TOLERANCE: f64 = 0.0001;
const MAX_TOLERANCE: f64 = 1.0;

/// The most an area may be across, as its refusal says it (mm): the grid's
/// limit on both sides of the area's middle (mitcad#6504).
const MAX_ACROSS: f64 = 2.0 * GRID_LIMIT / SCALE;

/// The Flat Stepover when not given: this share of the width the V-bit
/// cuts at the Flat Depth.
pub const DEFAULT_FLAT_STEPOVER_SHARE: f64 = 0.4;

const NOT_A_V_BIT: &str = "A V-Carve needs an engraving cutter or a chamfer mill (a V-bit).";
const NO_AREAS: &str = "The V-Carve has no closed outlines to carve.";
const CROSSING: &str = "Outlines of the V-Carve cross or overlap, so it is not carved: repair them with Clean Up or pick the regions one by one.";
/// One area of several whose outlines cross or overlap (mitcad#5917).
const AREA_CROSSING: &str = "Outlines of an area of the V-Carve cross or overlap, so that area is left out and the others are carved: repair them with Merge Regions or Clean Up in their sketch.";
const NARROW: &str = "Some strokes are narrower than the V-bit's flat tip: they are not cut there. Use a V-bit with a smaller tip.";
const LIFTED: &str = "The V-Carve is lifted where its cone would reach past an outline.";
const NO_DIAGRAM: &str = "The center lines of the V-Carve's outlines cannot be found: check them for loose ends and crossings with Check Sketch.";
const NO_ROOM: &str = "The clearance tool is too large for every flat floor of the V-Carve: choose a smaller end mill, or set a deeper Flat Depth.";
const ALLOWANCE: &str = "The Allowance must be zero or more.";
const PIECE_STEPDOWN: &str = "An inlay piece is cut from solid material: set its Maximum Stepdown.";
const PIECE_NARROW: &str = "Gaps between the outlines are narrower than the V-bit's flat tip, so the piece would not fit the pocket: use a V-bit with a smaller tip.";

/// The refusal of an area larger than the grid takes, its length a value
/// of the sentence for the design's unit (mitcad#6503).
fn too_large() -> CamError {
    CamError::new(format!(
        "An area of the V-Carve is too large to carve: at most {} mm across.",
        fmt_mm(MAX_ACROSS)
    ))
}

/// Why a V-Carve's tolerance (mm) is refused; None for one it takes. The
/// limits are values of the sentence (mitcad#6503), written with all their
/// decimals: the least has more than `fmt_mm`'s three.
pub fn tolerance_refusal(tolerance: f64) -> Option<String> {
    (!(MIN_TOLERANCE..=MAX_TOLERANCE).contains(&tolerance)).then(|| {
        format!("The V-Carve's tolerance must be from {MIN_TOLERANCE} to {MAX_TOLERANCE} mm.")
    })
}

/// An arc of the fitted path is at most this wide (mm) across; wider
/// ones are lines.
const MAX_ARC_RADIUS: f64 = 10_000.0;

/// A clearance tool that cleared a V-Carve's flat floor before it (VC4,
/// mitcad#5834): its radius and the Allowance it left on the walls (mm).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClearedBy {
    pub radius: f64,
    #[serde(default)]
    pub allowance: f64,
}

/// One area to carve: an outer outline with its islands (holes) and the
/// height of its top; for a letter of an outline font's text, the letter
/// (mitcad#5836), named when its strokes are too narrow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VCarveArea {
    pub region: Region,
    pub top: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<VCarveLetter>,
}

/// A letter of a text (mitcad#5836): its character and the text's height
/// (mm).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VCarveLetter {
    pub character: char,
    pub height: f64,
}

/// The note of a letter whose strokes are narrower than the tip
/// (mitcad#5836): the letter and the text's height, so that the user knows
/// which one to make larger or carve with a finer V-bit.
fn narrow_letter(letter: &VCarveLetter) -> String {
    format!(
        "Strokes of the letter “{}” of the text {} mm high are narrower than the V-bit's flat tip: they are not cut there. Use a V-bit with a smaller tip or a larger text.",
        letter.character,
        fmt_mm(letter.height)
    )
}

/// A V-Carve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VCarveOp {
    pub areas: Vec<VCarveArea>,
    #[serde(default)]
    pub direction: Direction,
    pub heights: Heights,
    pub cutting: Cutting,
    /// Start Depth: how far below each area's top the carving starts (mm).
    #[serde(default)]
    pub start_depth: f64,
    /// Flat Depth: the deepest the V-bit goes below Start Depth (mm); the
    /// floor wider than its cone there is cleared flat. None: off (only
    /// the cone's height and the flutes limit it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat_depth: Option<f64>,
    /// Maximum Stepdown (mm). None: one pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_down: Option<f64>,
    /// Sharp Corner Angle (degrees): corners at least this open are not
    /// followed into.
    #[serde(default = "default_sharp")]
    pub sharp_corner_angle: f64,
    /// Tolerance in XY and Z (mm).
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// Flat Stepover (mm). None: 40 % of the width at the Flat Depth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat_stepover: Option<f64>,
    /// Cut the areas in the order given; else nearest first.
    #[serde(default)]
    pub preserve_order: bool,
    /// The clearance tools that cleared the flat floor before the V-bit
    /// (VC4, mitcad#5834): its rings then cut only what they left. None:
    /// the rings clear the whole floor (VC2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleared_by: Vec<ClearedBy>,
    /// Corner Sharpen (VC5): with clearance tools, a pass into each corner
    /// of the floor they left round, rising on into the outlines' corner.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corner_sharpen: bool,
    /// It is half of an inlay (mitcad#8015): the material over Start Depth
    /// is still there, so that the passes start at the area's top, and the
    /// cut is refused rather than made less deep. None: that material is
    /// gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlay: Option<InlayFit>,
}

fn default_sharp() -> f64 {
    DEFAULT_SHARP_CORNER_ANGLE
}

fn default_tolerance() -> f64 {
    DEFAULT_TOLERANCE
}

/// How much the fitting saved and how far it strayed: the line moves of
/// the exact path and the moves of the fitted one (one pass), the largest
/// distance in XY between them, and the most a move was lifted by the
/// check; `line_moves` the fitted path's moves with lines only (before
/// the arcs, mitcad#5834) and `arcs` how many of `moves` are arcs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VCarveStats {
    pub raw_moves: usize,
    pub moves: usize,
    pub max_xy_error: f64,
    pub max_lift: f64,
    pub line_moves: usize,
    pub arcs: usize,
}

/// A V-Carve's toolpath with its notes (in words) and its fitting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VCarved {
    pub toolpath: Toolpath,
    pub notes: Vec<String>,
    pub stats: VCarveStats,
}

/// The V-bit's cone: the tangent of its half angle, its tip's radius and
/// its largest radius.
#[derive(Clone, Copy, Debug)]
struct Cone {
    tan: f64,
    tip: f64,
    radius: f64,
}

impl Cone {
    fn of(tool: &Tool) -> Result<Cone, CamError> {
        let ToolShape::VBit {
            angle,
            tip_diameter,
        } = tool.shape
        else {
            return Err(CamError::new(NOT_A_V_BIT));
        };
        tool.validate().map_err(CamError::new)?;
        if !(angle > 0.0 && angle < 180.0) {
            return Err(CamError::new(
                "The V-bit's angle must be more than 0 and less than 180 degrees.",
            ));
        }
        let radius = tool.radius();
        Ok(Cone {
            tan: (angle / 2.0).to_radians().tan(),
            tip: (tip_diameter / 2.0).clamp(0.0, radius),
            radius,
        })
    }

    /// How deep the tip goes for the inscribed radius `r` (negative where
    /// `r` is under the tip's radius).
    fn depth(&self, r: f64) -> f64 {
        (r - self.tip) / self.tan
    }

    /// The cone's radius at the top when the tip is `depth` deep.
    fn width_at(&self, depth: f64) -> f64 {
        self.tip + depth.max(0.0) * self.tan
    }

    /// How high the cone is.
    fn height(&self) -> f64 {
        (self.radius - self.tip) / self.tan
    }
}

impl VCarveOp {
    fn validate(&self) -> Result<(), CamError> {
        if self.areas.is_empty() {
            return Err(CamError::new(NO_AREAS));
        }
        for a in &self.areas {
            a.region.validate().map_err(CamError::new)?;
            if !a.top.is_finite() {
                return Err(CamError::new("The depths must be numbers."));
            }
        }
        if !(self.start_depth.is_finite() && self.start_depth >= 0.0) {
            return Err(CamError::new("The Start Depth must be 0 or more."));
        }
        if self.flat_depth.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
            return Err(CamError::new("The Flat Depth must be more than 0."));
        }
        if self.step_down.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
            return Err(CamError::new("The step down must be more than zero."));
        }
        if !(self.sharp_corner_angle.is_finite()
            && self.sharp_corner_angle > 0.0
            && self.sharp_corner_angle <= 180.0)
        {
            return Err(CamError::new(
                "The Sharp Corner Angle must be more than 0 and at most 180 degrees.",
            ));
        }
        if let Some(why) = tolerance_refusal(self.tolerance) {
            return Err(CamError::new(why));
        }
        if self
            .flat_stepover
            .is_some_and(|s| !(s.is_finite() && s > 0.0))
        {
            return Err(CamError::new("The Flat Stepover must be more than 0."));
        }
        for c in &self.cleared_by {
            if !(c.radius.is_finite() && c.radius > 0.0) {
                return Err(CamError::new(
                    "A clearance tool's diameter must be more than 0.",
                ));
            }
            if !(c.allowance.is_finite() && c.allowance >= 0.0) {
                return Err(CamError::new(ALLOWANCE));
            }
        }
        Ok(())
    }
}

/// The deepest the tip goes below Start Depth: the Flat Depth, the cone's
/// height and the flutes, whichever is least.
fn floor_depth(cone: &Cone, tool: &Tool, flat_depth: Option<f64>) -> f64 {
    let by_tool = cone.height().min(tool.flute_length);
    flat_depth.map_or(by_tool, |d| d.min(by_tool))
}

/// The toolpath of a V-Carve.
pub fn vcarve(op: &VCarveOp, tool: &Tool) -> Result<VCarved, CamError> {
    op.validate()?;
    let cone = Cone::of(tool)?;
    let highest = op.areas.iter().map(|a| a.top).fold(f64::MIN, f64::max);
    op.heights.validate(highest)?;
    let by_tool = cone.height().min(tool.flute_length);
    // How much solid material lies over Start Depth.
    let solid = if let Some(fit) = &op.inlay {
        let flat = op
            .flat_depth
            .ok_or_else(|| CamError::new("The Flat Depth must be more than 0."))?;
        if fit.half == InlayHalf::Piece && op.step_down.is_none() {
            return Err(CamError::new(PIECE_STEPDOWN));
        }
        fit.check_reach(tool, cone.height(), op.start_depth + flat)?;
        op.start_depth
    } else {
        0.0
    };
    let limit = floor_depth(&cone, tool, op.flat_depth);
    check_cutter(
        tool,
        &op.cutting,
        &Depths {
            top: highest,
            bottom: highest - op.start_depth - limit,
            step_down: op.step_down.unwrap_or(solid + limit).min(solid + limit),
        },
        true,
    )?;
    let mut notes: Vec<String> = Vec::new();
    let mut note = |n: String| {
        if !notes.contains(&n) {
            notes.push(n);
        }
    };
    let mut carved: Vec<Carved> = Vec::new();
    // The index in `op.areas` of each area carved.
    let mut carved_areas: Vec<usize> = Vec::new();
    // What the clearance tools cleared of each carved area's floor (VC4).
    let mut cleared: Vec<Vec<Area>> = Vec::new();
    let mut stats = VCarveStats::default();
    // The rings run wherever a floor the clearance tools left is within
    // the V-bit's reach of them (its flat tip, or a Flat Stepover for a
    // pointed one): a ring kept only where they left floor would leave a
    // sliver on a corner's bisector between its last corner and their arc.
    let ring_reach = cone.tip.max(flat_stepover(op, &cone, limit).0);
    for (index, area) in op.areas.iter().enumerate() {
        crate::stop::check()?;
        let by = cleared_areas(op, &cone, limit, &area.region, op.tolerance);
        // An area whose outlines cross or overlap is left out in words
        // while the others are carved (mitcad#5917); alone it is refused.
        let c = match carve_area(op, &cone, limit, area, &by) {
            Ok(c) => c,
            Err(e) if e.message == CROSSING && op.areas.len() > 1 && op.inlay.is_none() => {
                note(AREA_CROSSING.to_owned());
                continue;
            }
            Err(e) => return Err(e),
        };
        cleared.push(cleared_areas(
            op,
            &cone,
            limit,
            &area.region,
            op.tolerance + ring_reach,
        ));
        stats.raw_moves += c.raw_moves;
        stats.line_moves += c.line_moves;
        stats.moves += c.trails.iter().map(Trail::moves).sum::<usize>();
        stats.arcs += c.trails.iter().map(Trail::arc_count).sum::<usize>();
        stats.max_xy_error = stats.max_xy_error.max(c.max_xy_error);
        stats.max_lift = stats.max_lift.max(c.max_lift);
        // A letter is named (mitcad#5836); other areas share one note.
        if c.narrow {
            // The pocket keeps a wall there that the piece would meet.
            if let Some(fit) = &op.inlay
                && fit.half == InlayHalf::Piece
            {
                return Err(CamError::new(PIECE_NARROW));
            }
            note(
                area.letter
                    .as_ref()
                    .map_or_else(|| NARROW.to_owned(), narrow_letter),
            );
        }
        if c.max_lift > 0.0 {
            note(LIFTED.to_owned());
        }
        if c.floor
            && let Some(fit) = &op.inlay
        {
            check_ridges(op, &cone, limit, fit)?;
        } else if c.floor {
            if op.flat_depth.is_none_or(|d| by_tool < d) {
                note(format!(
                    "Parts of the outlines are wider than the V-bit cuts: they are cut flat at {} mm deep, as deep as its cone and flutes reach. Set a Flat Depth or use a larger V-bit.",
                    fmt_mm(limit)
                ));
            }
            // With clearance tools the end mills cut the floor flat; the
            // V-bit's rings only finish what they left (VC4).
            let (_, ridge) = flat_stepover(op, &cone, limit);
            if ridge > op.tolerance && op.cleared_by.is_empty() {
                note(format!(
                    "The flat floor is left with ridges up to {} mm high between the V-bit's passes: clear it with an end mill (a V-Carve Clearance before the V-Carve), or use a V-bit with a flat tip as wide as the Flat Stepover.",
                    fmt_mm(ridge)
                ));
            }
        }
        carved.push(c);
        carved_areas.push(index);
    }
    if carved.is_empty() {
        return Err(CamError::new(CROSSING));
    }
    // A flat tip leaves the pocket's narrow strokes less deep than they are
    // sharp: the piece's ridges lowered to that.
    if let Some(fit) = &op.inlay
        && cone.tip > 0.0
    {
        for region in &fit.kept {
            let trails = lowered_ridges(op, &cone, region)?;
            if !trails.is_empty() {
                carved.push(Carved {
                    trails,
                    ..Carved::default()
                });
                carved_areas.push(0);
                cleared.push(Vec::new());
            }
        }
    }
    // The areas nearest first, or as given.
    let order: Vec<usize> = if op.preserve_order {
        (0..carved.len()).collect()
    } else {
        nearest_first(&carved)
    };
    let mut b = PathBuilder::new();
    for k in order {
        let c = &carved[k];
        let area = &op.areas[carved_areas[k]];
        let top_cut = area.top - op.start_depth;
        // To an area over the uncut stock at the clearance height; within
        // it at the retract height.
        let mut travel = op.heights.clearance;
        let deepest = c
            .trails
            .iter()
            .flat_map(|t| t.pts.iter())
            .map(|p| top_cut - p[2])
            .fold(0.0, f64::max)
            .max(if c.floor { limit } else { 0.0 });
        // From the surface where the material over Start Depth is solid.
        let from = top_cut + solid;
        let levels = pass_levels(op, from, solid + deepest)?;
        let mut above = from;
        let (fstep, _) = flat_stepover(op, &cone, limit);
        let nested = if op.inlay.is_some() && c.floor {
            nested_rings(op, &cone, &area.region, limit, top_cut, &levels)
        } else {
            Vec::new()
        };
        for (n, &level) in levels.iter().enumerate() {
            let last = n + 1 == levels.len();
            for trail in &c.trails {
                // The passes before the last as lines held at their level
                // (an arc held up is no arc).
                let spans = if last {
                    vec![trail.clone()]
                } else {
                    spans_below(&trail.densified(op.tolerance / 4.0), above, level)
                        .into_iter()
                        .map(Trail::lines)
                        .collect()
                };
                for span in spans {
                    emit(&mut b, &span, &op.heights, travel, &op.cutting);
                    travel = op.heights.retract;
                }
            }
            if c.floor {
                let depth = if last {
                    limit
                } else {
                    (top_cut - level).min(limit)
                };
                let (z, rings) = if op.inlay.is_some() {
                    let rings = nested
                        .iter()
                        .filter(|(deepest, ..)| *deepest <= level + 1e-9)
                        .map(|(_, ring, whole)| (ring.clone(), *whole))
                        .collect();
                    (level, rings)
                } else {
                    let rings = floor_rings(op, &cone, &area.region, depth, limit);
                    (top_cut - depth, rings)
                };
                for (ring, whole) in rings {
                    if whole || cleared[k].is_empty() {
                        let start = ring.vertices.first().map(|v| v.pos());
                        let Some(start) = start else { continue };
                        enter(
                            &mut b,
                            [start[0], start[1], z],
                            &op.heights,
                            travel,
                            &op.cutting,
                        );
                        b.follow(&ring, z, op.cutting.feed);
                        if let Some(at) = b.at() {
                            b.rapid([at[0], at[1], op.heights.retract]);
                        }
                        travel = op.heights.retract;
                        continue;
                    }
                    // Only what the clearance tools left (VC4), each
                    // stretch run on a stepover into what they cleared.
                    for piece in left_by(&ring, &cleared[k], fstep, op.tolerance) {
                        let Some(start) = piece.start() else { continue };
                        enter(
                            &mut b,
                            [start[0], start[1], z],
                            &op.heights,
                            travel,
                            &op.cutting,
                        );
                        piece.cut(&mut b, z, z, op.cutting.feed);
                        if let Some(at) = b.at() {
                            b.rapid([at[0], at[1], op.heights.retract]);
                        }
                        travel = op.heights.retract;
                    }
                }
            }
            above = level;
        }
    }
    if let Some(at) = b.at() {
        b.retract_to([at[0], at[1]], op.heights.clearance);
    }
    Ok(VCarved {
        toolpath: b.finish(),
        notes,
        stats,
    })
}

/// The rings of an inlay's half (mitcad#8015), each with the lowest it is
/// cut at: the floor's ([`floor_rings`]) in every pass, and along the wall
/// one where each pass below Start Depth ends, in the passes down to that
/// one. As a pass runs only where the one before it did, it nowhere takes
/// more than its step off the solid material.
fn nested_rings(
    op: &VCarveOp,
    cone: &Cone,
    region: &Region,
    limit: f64,
    top_cut: f64,
    levels: &[f64],
) -> Vec<(f64, Contour, bool)> {
    let floor = top_cut - limit;
    let mut out: Vec<(f64, Contour, bool)> = floor_rings(op, cone, region, limit, limit)
        .into_iter()
        .map(|(ring, whole)| {
            (
                floor.min(levels.last().copied().unwrap_or(floor)),
                ring,
                whole,
            )
        })
        .collect();
    let shape = region_shape(region);
    let reverse = op.direction == Direction::Conventional;
    for &level in levels.iter().rev() {
        let depth = top_cut - level;
        if depth <= 1e-9 || depth >= limit - 1e-9 {
            continue;
        }
        let wall = shape.parallel_offset(cone.width_at(depth), &ShapeOffsetOptions::default());
        out.extend(
            shape_loops(&wall, reverse)
                .into_iter()
                .map(|ring| (level, ring, true)),
        );
    }
    out
}

/// Refuses an inlay's flat floor whose ridges between the V-bit's rings
/// would stand higher than the gap over it (mitcad#8015): the other half
/// would lie on them.
fn check_ridges(op: &VCarveOp, cone: &Cone, limit: f64, fit: &InlayFit) -> Result<(), CamError> {
    let (_, ridge) = flat_stepover(op, cone, limit);
    let gap = match fit.half {
        InlayHalf::Pocket => "Bottom Gap",
        InlayHalf::Piece => "Surface Gap",
    };
    if cone.tip <= 0.0 && fit.gap <= op.tolerance {
        return Err(CamError::new(format!(
            "A pointed V-bit leaves ridges on the flat floor, which the {gap} has no room for: set a larger {gap}, or use a V-bit with a flat tip."
        )));
    }
    if ridge > fit.gap.max(op.tolerance) + 1e-9 {
        return Err(CamError::new(format!(
            "The flat floor is left with ridges up to {} mm high, more than the {gap} of {} mm: set a smaller Flat Stepover.",
            fmt_mm(ridge),
            fmt_mm(fit.gap)
        )));
    }
    Ok(())
}

/// A trail (x, y, inscribed radius) with a point added wherever its radius
/// crosses `radius`.
fn with_crossings(trail: &[[f64; 3]], radius: f64) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::with_capacity(trail.len());
    for &p in trail {
        if let Some(&q) = out.last()
            && (q[2] - radius) * (p[2] - radius) < 0.0
        {
            let t = (radius - q[2]) / (p[2] - q[2]);
            out.push([q[0] + (p[0] - q[0]) * t, q[1] + (p[1] - q[1]) * t, radius]);
        }
        out.push(p);
    }
    out
}

/// The stretches of a trail (x, y, inscribed radius) at most `radius` wide.
fn within_radius(trail: &[[f64; 3]], radius: f64) -> Vec<Vec<[f64; 3]>> {
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut cur: Vec<[f64; 3]> = Vec::new();
    for p in with_crossings(trail, radius) {
        if p[2] <= radius + 1e-9 {
            cur.push(p);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    // A point where a wider trail only touches the radius is no stretch.
    out.retain(|s| s.len() > 1 || s.len() == trail.len());
    out
}

/// The fewest of the points between which the line stays within
/// `tolerance` of those left out.
fn thinned(pts: &[[f64; 3]], tolerance: f64) -> Vec<[f64; 3]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (pts[i], pts[j]);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len2 = d.iter().map(|v| v * v).sum::<f64>();
        let off = |p: [f64; 3]| {
            let e = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
            let t = if len2 > 0.0 {
                ((e[0] * d[0] + e[1] * d[1] + e[2] * d[2]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (0..3)
                .map(|k| (e[k] - d[k] * t).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        let far = (i + 1..j).max_by(|&x, &y| off(pts[x]).total_cmp(&off(pts[y])));
        if let Some(k) = far
            && off(pts[k]) > tolerance
        {
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// Along the middle of a piece's strokes too narrow for its full height
/// (mitcad#8015), with a flat tip: its ridges are sharp where the tip left
/// the pocket's floor as wide as itself, so the tip runs along them at the
/// height of that floor.
fn lowered_ridges(op: &VCarveOp, cone: &Cone, region: &Region) -> Result<Vec<Trail>, CamError> {
    let top = op.areas.iter().map(|a| a.top).fold(f64::MIN, f64::max);
    let start = top - op.start_depth;
    let full = cone.width_at(op.start_depth);
    let mut out = Vec::new();
    for t in &raw_trails(op, region)? {
        for piece in within_radius(t, full) {
            let pts: Vec<[f64; 3]> = with_crossings(&piece, cone.tip)
                .iter()
                .map(|p| [p[0], p[1], start + cone.depth(p[2]).max(0.0)])
                .collect();
            out.push(Trail::lines(thinned(&pts, op.tolerance / 2.0)));
        }
    }
    Ok(out)
}

/// Whether the region has strokes narrower than a tool of `radius`, its
/// corners left out.
pub(super) fn narrower_than(region: &Region, radius: f64) -> Result<bool, CamError> {
    let medial = medial_axis(DEFAULT_TOLERANCE, DEFAULT_SHARP_CORNER_ANGLE, region)?;
    if medial.edges.is_empty() {
        return Ok(medial.deepest.is_some_and(|d| d[2] < radius));
    }
    Ok(trails(&medial.edges)
        .iter()
        .any(|t| narrow_stroke(t, radius, DEFAULT_TOLERANCE)))
}

/// Whether outlines of the region cross, overlap or share an edge.
pub(super) fn crosses(region: &Region) -> Result<bool, CamError> {
    let Some((lo, hi)) = region.outer.bounds() else {
        return Ok(false);
    };
    let origin = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let polys = grid_polygons(region, origin, DEFAULT_TOLERANCE / 4.0)?;
    let segs: Vec<[[i32; 2]; 2]> = polys
        .iter()
        .flat_map(|p| (0..p.len()).map(move |k| [p[k], p[(k + 1) % p.len()]]))
        .collect();
    Ok(any_crossing(&segs))
}

/// The levels of the passes below `top_cut` down to `deepest`: one pass
/// without a Maximum Stepdown.
fn pass_levels(op: &VCarveOp, top_cut: f64, deepest: f64) -> Result<Vec<f64>, CamError> {
    match op.step_down {
        Some(step_down) if deepest > step_down + 1e-9 => Depths {
            top: top_cut,
            bottom: top_cut - deepest,
            step_down,
        }
        .levels(),
        _ => Ok(vec![top_cut - deepest]),
    }
}

/// The spans of `trail` deeper than `above`, each held up at `level`
/// (none of it deeper), from where it crosses `above`.
fn spans_below(trail: &[[f64; 3]], above: f64, level: f64) -> Vec<Vec<[f64; 3]>> {
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut cur: Vec<[f64; 3]> = Vec::new();
    let held = |p: [f64; 3]| [p[0], p[1], p[2].max(level)];
    let deeper = |p: [f64; 3]| p[2] < above - 1e-9;
    for (i, &p) in trail.iter().enumerate() {
        if i > 0 {
            let q = trail[i - 1];
            // Where the move crosses `above`.
            if deeper(p) != deeper(q) && (p[2] - q[2]).abs() > 1e-12 {
                let t = (above - q[2]) / (p[2] - q[2]);
                let x = [q[0] + (p[0] - q[0]) * t, q[1] + (p[1] - q[1]) * t, above];
                if deeper(p) {
                    cur.push(held(x));
                } else {
                    cur.push(held(x));
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
        if deeper(p) {
            cur.push(held(p));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Goes to `start`: across at `travel` (up first where lower), down to
/// the approach height, in at the plunge feed.
fn enter(b: &mut PathBuilder, start: [f64; 3], heights: &Heights, travel: f64, cutting: &Cutting) {
    match b.at() {
        Some(at) => {
            let z = at[2].max(travel);
            b.rapid([at[0], at[1], z]);
            b.rapid([start[0], start[1], z]);
        }
        None => b.rapid([start[0], start[1], travel]),
    }
    b.rapid([start[0], start[1], heights.approach().max(start[2])]);
    b.line(start, cutting.plunge_feed);
}

/// Cuts along a trail: in from `travel` ([`enter`]), along its lines and
/// arcs at the feed, back up to the retract height.
fn emit(b: &mut PathBuilder, trail: &Trail, heights: &Heights, travel: f64, cutting: &Cutting) {
    let pts = &trail.pts;
    let Some(&start) = pts.first() else {
        return;
    };
    enter(b, start, heights, travel, cutting);
    for (k, w) in pts.windows(2).enumerate() {
        let s = Segment {
            start: [w[0][0], w[0][1]],
            end: [w[1][0], w[1][1]],
            arc: trail.arcs.get(k).copied().flatten(),
        };
        b.segment(&s, w[1], cutting.feed);
    }
    b.rapid([
        pts[pts.len() - 1][0],
        pts[pts.len() - 1][1],
        heights.retract,
    ]);
}

/// A fitted trail: its points (x, y, z) and the move to each next one, a
/// line (`None`) or an arc in XY about a centre (`true`: counter-
/// clockwise) with Z going evenly along it (mitcad#5834).
#[derive(Clone, Debug, Default, PartialEq)]
struct Trail {
    pts: Vec<[f64; 3]>,
    arcs: Vec<Option<([f64; 2], bool)>>,
}

impl Trail {
    /// Lines through the points.
    fn lines(pts: Vec<[f64; 3]>) -> Trail {
        let arcs = vec![None; pts.len().saturating_sub(1)];
        Trail { pts, arcs }
    }

    fn moves(&self) -> usize {
        self.pts.len().saturating_sub(1)
    }

    fn arc_count(&self) -> usize {
        self.arcs.iter().filter(|a| a.is_some()).count()
    }

    /// Its points with its arcs divided within `tolerance` (mm).
    fn densified(&self, tolerance: f64) -> Vec<[f64; 3]> {
        let mut out = Vec::with_capacity(self.pts.len());
        if let Some(&first) = self.pts.first() {
            out.push(first);
        }
        for (k, w) in self.pts.windows(2).enumerate() {
            match self.arcs.get(k).copied().flatten() {
                Some((center, ccw)) => out.extend(move_points(
                    w[0],
                    &Move::Arc {
                        to: w[1],
                        center,
                        ccw,
                        feed: 0.0,
                    },
                    tolerance,
                )),
                None => out.push(w[1]),
            }
        }
        out
    }
}

/// Points along the move from `a` to `b` (a line, or an arc about a
/// centre) at most `step` apart, its ends left out.
fn inner_samples(
    a: [f64; 3],
    b: [f64; 3],
    arc: Option<([f64; 2], bool)>,
    step: f64,
) -> Vec<[f64; 3]> {
    let step = step.max(1e-4);
    match arc {
        None => {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let n = ((len / step).ceil() as usize).clamp(1, 100_000);
            (1..n)
                .map(|k| {
                    let t = k as f64 / n as f64;
                    [
                        a[0] + (b[0] - a[0]) * t,
                        a[1] + (b[1] - a[1]) * t,
                        a[2] + (b[2] - a[2]) * t,
                    ]
                })
                .collect()
        }
        Some((c, ccw)) => {
            let r = (a[0] - c[0]).hypot(a[1] - c[1]);
            let sweep = arc_sweep([a[0], a[1]], [b[0], b[1]], c, ccw);
            let n = ((r * sweep.abs() / step).ceil() as usize).clamp(1, 100_000);
            let a0 = (a[1] - c[1]).atan2(a[0] - c[0]);
            (1..n)
                .map(|k| {
                    let t = k as f64 / n as f64;
                    let ang = a0 + sweep * t;
                    [
                        c[0] + r * ang.cos(),
                        c[1] + r * ang.sin(),
                        a[2] + (b[2] - a[2]) * t,
                    ]
                })
                .collect()
        }
    }
}

/// What the clearance tools cleared of an area's floor (VC4): each one's
/// reach, its centre kept the V-bit's width at the Flat Depth, its
/// Allowance and its radius inside the outlines, less `margin` (at least
/// the tolerance, so that a wall it ran along counts as left).
fn cleared_areas(
    op: &VCarveOp,
    cone: &Cone,
    limit: f64,
    region: &Region,
    margin: f64,
) -> Vec<Area> {
    if op.cleared_by.is_empty() {
        return Vec::new();
    }
    let w = cone.width_at(limit);
    let shape = region_shape(region);
    let options = ShapeOffsetOptions::default();
    op.cleared_by
        .iter()
        .filter_map(|c| {
            let centres = shape.parallel_offset(w + c.allowance + c.radius, &options);
            if is_empty(&centres) {
                return None;
            }
            let reach = centres.parallel_offset(margin - c.radius, &options);
            (!is_empty(&reach)).then(|| Area::of_shape(&reach))
        })
        .collect()
}

/// The stretches of a ring outside what the clearance tools cleared,
/// found every quarter `step` (at least the tolerance), each run on
/// `step` into the cleared floor at both ends (VC4).
fn left_by(ring: &Contour, cleared: &[Area], step: f64, tolerance: f64) -> Vec<Path> {
    let path = Path::of(ring);
    let stretches = stretches_where(&path, (step / 4.0).max(tolerance), |p| {
        !cleared.iter().any(|a| a.contains(p))
    });
    pieces_of_loop(&path, &stretches, step)
}

/// The unit tangents of a segment at its start and at its end.
fn tangents(s: &Segment) -> Option<([f64; 2], [f64; 2])> {
    let unit = |v: [f64; 2]| {
        let len = v[0].hypot(v[1]);
        (len > 1e-12).then(|| [v[0] / len, v[1] / len])
    };
    match s.arc {
        None => {
            let d = unit([s.end[0] - s.start[0], s.end[1] - s.start[1]])?;
            Some((d, d))
        }
        Some((c, ccw)) => {
            let along = |p: [f64; 2]| {
                let r = [p[0] - c[0], p[1] - c[1]];
                if ccw { [-r[1], r[0]] } else { [r[1], -r[0]] }
            };
            Some((unit(along(s.start))?, unit(along(s.end))?))
        }
    }
}

/// Corner Sharpen (VC5): for each corner of the floor's edge (the wall's
/// ring at the Flat Depth) that the round clearance tools left, a trail
/// (x, y, inscribed radius, as the medial ones) from where they cleared
/// along the corner's bisector into the corner, then on outwards, rising
/// into the outlines' corner while they narrow.
fn corner_trails(
    op: &VCarveOp,
    cone: &Cone,
    limit: f64,
    region: &Region,
    cleared: &[Area],
) -> Vec<Vec<[f64; 3]>> {
    if cleared.is_empty() || !op.corner_sharpen {
        return Vec::new();
    }
    let w = cone.width_at(limit);
    let edge = region_shape(region).parallel_offset(w, &ShapeOffsetOptions::default());
    if is_empty(&edge) {
        return Vec::new();
    }
    let floor = Area::of_shape(&edge);
    let step = op.tolerance.max(0.005);
    let reach = op
        .cleared_by
        .iter()
        .map(|c| c.radius + c.allowance)
        .fold(0.0, f64::max);
    // The band the rings cut whole (`floor_rings`).
    let allowance = op
        .cleared_by
        .iter()
        .map(|c| c.allowance)
        .fold(f64::INFINITY, f64::min);
    let room = |q: [f64; 2]| {
        if inside_region(region, q) {
            region_distance(region, q)
        } else {
            -1.0
        }
    };
    let is_cleared = |q: [f64; 2]| cleared.iter().any(|a| a.contains(q));
    let at = |v: [f64; 2], n: [f64; 2], s: f64| [v[0] + n[0] * s, v[1] + n[1] * s];
    let mut out = Vec::new();
    for l in shape_loops(&edge, false) {
        let segs = l.segments();
        let count = segs.len();
        if count < 2 {
            continue;
        }
        for k in 0..count {
            let (s_in, s_out) = (&segs[(k + count - 1) % count], &segs[k]);
            let v = s_out.start;
            let (Some((_, u)), Some((t, _))) = (tangents(s_in), tangents(s_out)) else {
                continue;
            };
            let d = [t[0] - u[0], t[1] - u[1]];
            let len = d[0].hypot(d[1]);
            if len < 1e-6 {
                continue;
            }
            let n = [d[0] / len, d[1] / len];
            // A corner of the floor (its inside on the bisector's side),
            // not a notch into it.
            let probe = 1e-3;
            if !floor.contains(at(v, n, probe)) || floor.contains(at(v, n, -probe)) {
                continue;
            }
            let turn = (u[0] * t[0] + u[1] * t[1]).clamp(-1.0, 1.0).acos();
            let half = (std::f64::consts::PI - turn) / 2.0;
            if half <= 1e-3 {
                continue;
            }
            // Where the round tools cleared along the bisector.
            let s_max = reach / half.sin() + step;
            let mut s = step;
            let mut found = None;
            while s <= s_max {
                let q = at(v, n, s);
                if !floor.contains(q) {
                    break;
                }
                if is_cleared(q) {
                    found = Some(s);
                    break;
                }
                s += step;
            }
            let Some(s_m) = found else { continue };
            // Nothing left beyond the Allowance, which the rings cut.
            if s_m <= (allowance + op.tolerance) / half.sin() + op.tolerance {
                continue;
            }
            let mut pts = Vec::new();
            let m_steps = ((s_m / step).ceil() as usize).max(1);
            for i in 0..=m_steps {
                let q = at(v, n, s_m * (1.0 - i as f64 / m_steps as f64));
                pts.push([q[0], q[1], room(q).max(0.0)]);
            }
            // On outwards into the outlines' corner while they narrow.
            let mut last = room(v);
            let mut s = step;
            for _ in 0..1_000_000 {
                let q = at(v, n, -s);
                let r = room(q);
                if r < 0.0 || r > last + op.tolerance {
                    break;
                }
                pts.push([q[0], q[1], r]);
                if cone.depth(r) <= 0.0 {
                    break;
                }
                last = r;
                s += step;
            }
            out.push(pts);
        }
    }
    out
}

/// A V-Carve's clearance tool (VC4, mitcad#5834): an end mill that clears
/// the flat floors before the V-bit, a tree operation of its own. Its
/// areas, Start Depth and Flat Depth are the V-Carve's, `v_bit` its V-bit
/// (whose cone sets the floor's edge: `d tan(α/2) + t/2` inside the
/// outlines), `allowance` what it leaves on those walls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VCarveClearOp {
    pub areas: Vec<VCarveArea>,
    pub v_bit: Tool,
    #[serde(default)]
    pub start_depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat_depth: Option<f64>,
    #[serde(default)]
    pub allowance: f64,
    /// The distance between the pocket's loops; 40 % of the tool's flat
    /// width when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover: Option<f64>,
    /// The Maximum Stepdown of the end mill (mm).
    pub step_down: f64,
    #[serde(default)]
    pub direction: Direction,
    pub heights: Heights,
    pub cutting: Cutting,
    #[serde(default)]
    pub entry: Entry,
    /// It clears for half of an inlay, as [`VCarveOp::inlay`]: from the
    /// area's top, the material over Start Depth being there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlay: Option<InlayFit>,
}

/// The toolpath of a V-Carve's clearance tool: each area's floor wide
/// enough for it pocketed from Start Depth down to the Flat Depth, the
/// walls the floor's edge plus the Allowance; with `stock` (the earlier
/// clearance tools' cut, simulated) only what they left
/// ([`rest_from_stock`]). Refused when it fits on no floor.
pub fn vcarve_clearance(
    op: &VCarveClearOp,
    tool: &Tool,
    stock: Option<&HeightMap>,
) -> Result<Toolpath, CamError> {
    if op.areas.is_empty() {
        return Err(CamError::new(NO_AREAS));
    }
    for a in &op.areas {
        a.region.validate().map_err(CamError::new)?;
        if !a.top.is_finite() {
            return Err(CamError::new("The depths must be numbers."));
        }
    }
    if !(op.allowance.is_finite() && op.allowance >= 0.0) {
        return Err(CamError::new(ALLOWANCE));
    }
    if !(op.start_depth.is_finite() && op.start_depth >= 0.0) {
        return Err(CamError::new("The Start Depth must be 0 or more."));
    }
    if op.flat_depth.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
        return Err(CamError::new("The Flat Depth must be more than 0."));
    }
    let straight = op.inlay.as_ref().is_some_and(|f| f.straight);
    let (limit, wall) = match op.flat_depth {
        // An end mill's straight walls (mitcad#8015): no cone at the floor.
        Some(flat) if straight => (flat, op.allowance),
        _ => {
            let cone = Cone::of(&op.v_bit)?;
            let limit = floor_depth(&cone, &op.v_bit, op.flat_depth);
            (limit, cone.width_at(limit) + op.allowance)
        }
    };
    let mut solid = 0.0;
    if let Some(fit) = &op.inlay {
        solid = op.start_depth;
        if !straight {
            let depth = op.start_depth + op.flat_depth.unwrap_or(limit);
            fit.check_reach(&op.v_bit, Cone::of(&op.v_bit)?.height(), depth)?;
        }
    }
    let options = ShapeOffsetOptions::default();
    let mut all = Toolpath::default();
    let mut fits = false;
    for area in &op.areas {
        // Only the floors wide enough for the tool.
        let centres = region_shape(&area.region).parallel_offset(wall + tool.radius(), &options);
        if is_empty(&centres) {
            continue;
        }
        fits = true;
        let top = area.top - op.start_depth;
        let depths = Depths {
            top: top + solid,
            bottom: top - limit,
            step_down: op.step_down,
        };
        let path = match stock {
            None => pocket(
                &PocketOp {
                    region: area.region.clone(),
                    stepover: op.stepover,
                    direction: op.direction,
                    depths,
                    heights: op.heights,
                    stock_to_leave: wall,
                    cutting: op.cutting,
                    entry: op.entry,
                    adaptive: None,
                    finish: Default::default(),
                },
                tool,
            )?,
            Some(stock) => rest_from_stock(
                &RestStockOp {
                    region: area.region.clone(),
                    stepover: op.stepover,
                    direction: op.direction,
                    depths,
                    heights: op.heights,
                    stock_to_leave: wall,
                    cutting: op.cutting,
                    entry: op.entry,
                },
                stock,
                tool,
            )?,
        };
        all.moves.extend(path.moves);
    }
    if !fits {
        return Err(CamError::new(NO_ROOM));
    }
    Ok(all)
}

/// The areas' order: each next the one whose first cut is nearest where
/// the last ended.
fn nearest_first(carved: &[Carved]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..carved.len()).collect();
    let mut out = Vec::with_capacity(left.len());
    let mut at: Option<[f64; 2]> = None;
    while !left.is_empty() {
        let pick = match at {
            None => 0,
            Some(a) => {
                let dist = |k: usize| {
                    carved[left[k]]
                        .start()
                        .map_or(f64::INFINITY, |s| (s[0] - a[0]).hypot(s[1] - a[1]))
                };
                (0..left.len())
                    .min_by(|&x, &y| dist(x).total_cmp(&dist(y)))
                    .unwrap_or(0)
            }
        };
        let k = left.remove(pick);
        at = carved[k].end().or(at);
        out.push(k);
    }
    out
}

/// The Flat Stepover the rings take at the Flat Depth `limit`, and the
/// height of the ridges it leaves between them.
fn flat_stepover(op: &VCarveOp, cone: &Cone, limit: f64) -> (f64, f64) {
    let width = 2.0 * cone.width_at(limit);
    let tip = 2.0 * cone.tip;
    let mut step = op.flat_stepover.unwrap_or_else(|| {
        let share = width * DEFAULT_FLAT_STEPOVER_SHARE;
        // An inlay's ridges stay within half the gap over them.
        op.inlay
            .as_ref()
            .map_or(share, |fit| share.min(tip + fit.gap * cone.tan))
    });
    // A flat tip finishes the floor flat while the rings are at most its
    // width apart.
    if tip > 0.0 {
        step = step.min(tip);
    }
    let step = step.max(op.tolerance);
    let ridge = ((step - tip).max(0.0) / 2.0) / cone.tan;
    (step, ridge)
}

/// The rings clearing an area's floor at `depth` below Start Depth, the
/// innermost first, each with whether it is cut whole. Without clearance
/// tools (VC2) the wall's at the cone's width there, then inwards by the
/// Flat Stepover, all whole. With them (VC4) whole from the wall's ring to
/// the least Allowance they left on the walls, at most a Flat Stepover
/// apart (so that the band they left is cut as a floor is); the rings on
/// inwards from there by the Flat Stepover only where they left floor
/// ([`left_by`]).
fn floor_rings(
    op: &VCarveOp,
    cone: &Cone,
    region: &Region,
    depth: f64,
    limit: f64,
) -> Vec<(Contour, bool)> {
    let (step, _) = flat_stepover(op, cone, limit);
    let shape = region_shape(region);
    let options = ShapeOffsetOptions::default();
    let first = cone.width_at(depth);
    // The band cut whole, and how many rings it takes.
    let (band_end, band) = if op.cleared_by.is_empty() {
        (first, 0)
    } else {
        let least = op
            .cleared_by
            .iter()
            .map(|c| c.allowance)
            .fold(f64::INFINITY, f64::min);
        let end = (cone.width_at(limit) + least).max(first);
        (end, ((end - first) / step - 1e-9).ceil().max(0.0) as usize)
    };
    let reverse = op.direction == Direction::Conventional;
    // A flat tip cuts the floor flat as far as its radius from a ring; a
    // ridge a tenth of the tolerance high is let be.
    let reach = cone.tip;
    let spare = op.tolerance / 10.0 * cone.tan;
    let mut out: Vec<(Vec<Contour>, bool)> = Vec::new();
    let mut d = first;
    // The ring outside the next one (its offset) and whether it is whole.
    let mut before: Option<(f64, bool)> = None;
    // At most as many rings as fit across the area.
    for k in 0..10_000usize {
        if !op.cleared_by.is_empty() {
            d = if k <= band {
                first + (band_end - first) * k as f64 / band.max(1) as f64
            } else {
                band_end + step * (k - band) as f64
            };
        }
        let s = shape.parallel_offset(d, &options);
        if is_empty(&s) {
            break;
        }
        let loops = shape_loops(&s, reverse);
        if loops.is_empty() {
            break;
        }
        let whole = op.cleared_by.is_empty() || k <= band;
        // Rings a flat tip's width apart leave the floor uncut on the
        // bisector of an inner ring's convex corner (the point there is
        // `gap / (1 + sin(θ/2))` from both rings): a ring halfway between
        // them, at most the tip's radius from each, cuts it.
        if let Some((outer, _)) = before
            && reach > 0.0
        {
            let gap = d - outer;
            if gap / (1.0 + corner_reach(&shape_loops(&s, false))) > reach + spare {
                let mid = shape_loops(&shape.parallel_offset(outer + gap / 2.0, &options), reverse);
                if !mid.is_empty() {
                    out.push((mid, whole));
                }
            }
        }
        out.push((loops, whole));
        before = Some((d, whole));
        d += step;
    }
    // Inside the innermost ring the floor may lie up to the next ring's
    // offset (`d`, empty) from it: where it is farther than the flat tip
    // reaches, a ring halfway.
    if let Some((last, whole)) = before
        && reach > 0.0
        && !shape_loops(
            &shape.parallel_offset(last + reach + spare, &options),
            false,
        )
        .is_empty()
    {
        let mid = shape_loops(
            &shape.parallel_offset(last + (d - last) / 2.0, &options),
            reverse,
        );
        if !mid.is_empty() {
            out.push((mid, whole));
        }
    }
    out.into_iter()
        .rev()
        .flat_map(|(loops, whole)| loops.into_iter().map(move |l| (l, whole)))
        .collect()
}

/// The least `sin(θ/2)` over the convex corners (inside angle θ) of an
/// offset's loops, the inside on each loop's left (outlines
/// counter-clockwise, holes clockwise, as `shape_loops` gives them
/// unreversed); 1 without a corner.
fn corner_reach(loops: &[Contour]) -> f64 {
    use std::f64::consts::{PI, TAU};
    let mut least = 1.0_f64;
    for c in loops.iter().filter(|c| c.closed) {
        let n = c.vertices.len();
        // Each stretch's direction at its start and at its end (radians),
        // stretches of no length left out.
        let mut dirs: Vec<(f64, f64)> = Vec::with_capacity(n);
        for (i, a) in c.vertices.iter().enumerate() {
            let b = &c.vertices[(i + 1) % n];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            if dx.hypot(dy) < 1e-9 {
                continue;
            }
            let chord = dy.atan2(dx);
            // An arc leaves its chord by half its sweep (4 atan(bulge)).
            let half = 2.0 * a.bulge.atan();
            dirs.push((chord - half, chord + half));
        }
        if dirs.len() < 2 {
            continue;
        }
        for (i, &(start, _)) in dirs.iter().enumerate() {
            let end_before = dirs[(i + dirs.len() - 1) % dirs.len()].1;
            // The left turn there, in (-π, π].
            let turn = PI - (PI - (start - end_before)).rem_euclid(TAU);
            if turn > 1e-9 {
                least = least.min((turn / 2.0).cos());
            }
        }
    }
    least
}

/// One area carved: its fitted trails (x, y, z), whether its floor is
/// cleared flat, and what the fitting and the check found.
#[derive(Clone, Debug, Default)]
struct Carved {
    trails: Vec<Trail>,
    floor: bool,
    narrow: bool,
    raw_moves: usize,
    line_moves: usize,
    max_xy_error: f64,
    max_lift: f64,
}

impl Carved {
    fn start(&self) -> Option<[f64; 2]> {
        self.trails.first()?.pts.first().map(|p| [p[0], p[1]])
    }

    fn end(&self) -> Option<[f64; 2]> {
        self.trails.last()?.pts.last().map(|p| [p[0], p[1]])
    }
}

/// A site of the diagram, in grid units: an outline's vertex or segment.
#[derive(Clone, Copy, Debug)]
enum Site {
    Point([f64; 2]),
    Segment([f64; 2], [f64; 2]),
}

impl Site {
    /// The site's point nearest `q`.
    fn nearest(&self, q: [f64; 2]) -> [f64; 2] {
        match *self {
            Site::Point(p) => p,
            Site::Segment(a, b) => {
                let d = [b[0] - a[0], b[1] - a[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let t = if len2 > 0.0 {
                    (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                [a[0] + d[0] * t, a[1] + d[1] * t]
            }
        }
    }
}

/// A medial edge inside an area: its end nodes and its points (x, y in
/// mm, the inscribed radius in mm).
#[derive(Clone, Debug)]
struct MedialEdge {
    a: usize,
    b: usize,
    points: Vec<[f64; 3]>,
}

/// The area's outlines as closed polygons on the grid: the outer one
/// counter-clockwise, the islands clockwise (the area on their left),
/// arcs as even chords within `chord` mm, round `origin`.
fn grid_polygons(
    region: &Region,
    origin: [f64; 2],
    chord: f64,
) -> Result<Vec<Vec<[i32; 2]>>, CamError> {
    let mut out = Vec::new();
    let outlines = std::iter::once(region.outer.oriented(true))
        .chain(region.islands.iter().map(|i| i.oriented(false)));
    for c in outlines {
        let mut pts: Vec<[i32; 2]> = Vec::new();
        let mut push = |p: [f64; 2]| -> Result<(), CamError> {
            let x = ((p[0] - origin[0]) * SCALE).round();
            let y = ((p[1] - origin[1]) * SCALE).round();
            if x.abs() > GRID_LIMIT || y.abs() > GRID_LIMIT {
                return Err(too_large());
            }
            let q = [x as i32, y as i32];
            if pts.last() != Some(&q) {
                pts.push(q);
            }
            Ok(())
        };
        for s in c.segments() {
            push(s.start)?;
            if let Some((center, ccw)) = s.arc {
                let r = (s.start[0] - center[0]).hypot(s.start[1] - center[1]);
                let sweep = arc_sweep(s.start, s.end, center, ccw);
                let a0 = (s.start[1] - center[1]).atan2(s.start[0] - center[0]);
                // Chords within `chord` of the arc.
                let step = if r > chord {
                    2.0 * (1.0 - chord / r).acos()
                } else {
                    std::f64::consts::PI / 2.0
                };
                let n = ((sweep.abs() / step.max(1e-6)).ceil() as usize).clamp(1, 100_000);
                for k in 1..n {
                    let a = a0 + sweep * k as f64 / n as f64;
                    push([center[0] + r * a.cos(), center[1] + r * a.sin()])?;
                }
            }
        }
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        // Spikes (a point and straight back) taken out.
        let mut changed = true;
        while changed && pts.len() >= 3 {
            changed = false;
            let n = pts.len();
            for k in 0..n {
                let prev = pts[(k + n - 1) % n];
                let next = pts[(k + 1) % n];
                if prev == next || collinear_back(prev, pts[k], next) {
                    pts.remove(k);
                    changed = true;
                    break;
                }
            }
        }
        if pts.len() >= 3 {
            out.push(pts);
        }
    }
    Ok(out)
}

/// Whether the path `a` → `b` → `c` turns straight back on itself.
fn collinear_back(a: [i32; 2], b: [i32; 2], c: [i32; 2]) -> bool {
    let u = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
    let v = [i128::from(c[0] - b[0]), i128::from(c[1] - b[1])];
    u[0] * v[1] - u[1] * v[0] == 0 && u[0] * v[0] + u[1] * v[1] < 0
}

/// The sign of the turn `a` → `b` → `c`, exactly.
fn orient(a: [i32; 2], b: [i32; 2], c: [i32; 2]) -> i32 {
    let v = (i128::from(b[0]) - i128::from(a[0])) * (i128::from(c[1]) - i128::from(a[1]))
        - (i128::from(b[1]) - i128::from(a[1])) * (i128::from(c[0]) - i128::from(a[0]));
    v.signum() as i32
}

/// Whether `p` lies on the segment `a`–`b` (collinear with it, within its
/// box).
fn on_segment(a: [i32; 2], b: [i32; 2], p: [i32; 2]) -> bool {
    orient(a, b, p) == 0
        && p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}

/// Whether two segments meet anywhere but at a shared end.
fn segments_cross(s: [[i32; 2]; 2], t: [[i32; 2]; 2]) -> bool {
    let shared = |p: [i32; 2]| p == t[0] || p == t[1];
    let (o1, o2) = (orient(s[0], s[1], t[0]), orient(s[0], s[1], t[1]));
    let (o3, o4) = (orient(t[0], t[1], s[0]), orient(t[0], t[1], s[1]));
    if o1 == 0 && o2 == 0 {
        // Collinear: overlapping is crossing, touching at a shared end is
        // not.
        let inner = |p: [i32; 2], a: [i32; 2], b: [i32; 2]| on_segment(a, b, p) && p != a && p != b;
        return inner(t[0], s[0], s[1])
            || inner(t[1], s[0], s[1])
            || inner(s[0], t[0], t[1])
            || inner(s[1], t[0], t[1])
            || (s[0] == t[0] && s[1] == t[1])
            || (s[0] == t[1] && s[1] == t[0]);
    }
    if shared(s[0]) || shared(s[1]) {
        // Meeting at a shared end only, unless one runs on through the
        // other's interior.
        return false;
    }
    if o1 != o2 && o3 != o4 {
        return true;
    }
    (o1 == 0 && on_segment(s[0], s[1], t[0]))
        || (o2 == 0 && on_segment(s[0], s[1], t[1]))
        || (o3 == 0 && on_segment(t[0], t[1], s[0]))
        || (o4 == 0 && on_segment(t[0], t[1], s[1]))
}

/// Whether any two of the segments cross (sweeping by X).
fn any_crossing(segs: &[[[i32; 2]; 2]]) -> bool {
    let mut order: Vec<usize> = (0..segs.len()).collect();
    let lo = |s: &[[i32; 2]; 2]| s[0][0].min(s[1][0]);
    let hi = |s: &[[i32; 2]; 2]| s[0][0].max(s[1][0]);
    order.sort_by_key(|&k| lo(&segs[k]));
    let mut active: Vec<usize> = Vec::new();
    for &k in &order {
        let x = lo(&segs[k]);
        active.retain(|&j| hi(&segs[j]) >= x);
        for &j in &active {
            let (s, t) = (segs[k], segs[j]);
            let (sy0, sy1) = (s[0][1].min(s[1][1]), s[0][1].max(s[1][1]));
            let (ty0, ty1) = (t[0][1].min(t[1][1]), t[0][1].max(t[1][1]));
            if sy1 < ty0 || ty1 < sy0 {
                continue;
            }
            if segments_cross(s, t) {
                return true;
            }
        }
        active.push(k);
    }
    false
}

/// Whether the grid point `q` is inside the polygons, even-odd.
fn inside_grid(polys: &[Vec<[f64; 2]>], q: [f64; 2]) -> bool {
    let mut inside = false;
    for poly in polys {
        let n = poly.len();
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            if (a[1] > q[1]) != (b[1] > q[1]) {
                let x = a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if q[0] < x {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

/// The medial axis of one area, in mm round its real place: the kept
/// edges, the deepest point of all its inner edges (radius, place) and
/// the inscribed radius at each node.
struct Medial {
    edges: Vec<MedialEdge>,
    deepest: Option<[f64; 3]>,
}

/// `tolerance` in XY; corners more open than `sharp_corner_angle` (degrees)
/// are not followed into.
fn medial_axis(
    tolerance: f64,
    sharp_corner_angle: f64,
    region: &Region,
) -> Result<Medial, CamError> {
    let (lo, hi) = region
        .outer
        .bounds()
        .ok_or_else(|| CamError::new(NO_AREAS))?;
    let origin = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let polys = grid_polygons(region, origin, tolerance / 4.0)?;
    if polys.is_empty() {
        return Ok(Medial {
            edges: Vec::new(),
            deepest: None,
        });
    }
    let mut segs: Vec<[[i32; 2]; 2]> = Vec::new();
    for poly in &polys {
        let n = poly.len();
        for k in 0..n {
            segs.push([poly[k], poly[(k + 1) % n]]);
        }
    }
    if any_crossing(&segs) {
        return Err(CamError::new(CROSSING));
    }
    let lines: Vec<VLine<i32>> = segs
        .iter()
        .map(|s| VLine::new(VPoint::new(s[0][0], s[0][1]), VPoint::new(s[1][0], s[1][1])))
        .collect();
    let diagram: Diagram = Builder::<i32>::default()
        .with_segments(lines.iter().copied())
        .and_then(|b| b.build())
        .map_err(|_| CamError::new(NO_DIAGRAM))?;
    let fpolys: Vec<Vec<[f64; 2]>> = polys
        .iter()
        .map(|p| {
            p.iter()
                .map(|q| [f64::from(q[0]), f64::from(q[1])])
                .collect()
        })
        .collect();
    let fsegs: Vec<[[f64; 2]; 2]> = segs
        .iter()
        .map(|s| {
            [
                [f64::from(s[0][0]), f64::from(s[0][1])],
                [f64::from(s[1][0]), f64::from(s[1][1])],
            ]
        })
        .collect();
    let site_of = |cell: &boostvoronoi::prelude::Cell| -> Option<Site> {
        let (index, category) = cell.source_index_2();
        let s = fsegs.get(index.usize())?;
        Some(match category {
            SourceCategory::Segment => Site::Segment(s[0], s[1]),
            SourceCategory::SegmentStart | SourceCategory::SinglePoint => Site::Point(s[0]),
            SourceCategory::SegmentEnd => Site::Point(s[1]),
        })
    };
    let to_mm = |q: [f64; 2]| [q[0] / SCALE + origin[0], q[1] / SCALE + origin[1]];
    // Edges whose nearest walls meet at less than this (radians) are
    // spokes into flat corners.
    let spoke = (180.0 - sharp_corner_angle).to_radians();
    let chord = tolerance / 4.0 * SCALE;
    let mut edges = Vec::new();
    let mut deepest: Option<[f64; 3]> = None;
    for e in diagram.edges() {
        let id = e.id();
        let Ok(twin) = e.twin() else { continue };
        if id.usize() > twin.usize() || e.is_secondary() {
            continue;
        }
        let (Some(v0), Ok(Some(v1))) = (e.vertex0(), diagram.edge_get_vertex1(id)) else {
            continue;
        };
        let (Ok(p0), Ok(p1)) = (diagram.vertex(v0), diagram.vertex(v1)) else {
            continue;
        };
        let (p0, p1) = ([p0.x(), p0.y()], [p1.x(), p1.y()]);
        let cells = (
            e.cell().ok().and_then(|c| diagram.cell(c).ok()),
            diagram
                .edge(twin)
                .ok()
                .and_then(|t| t.cell().ok())
                .and_then(|c| diagram.cell(c).ok()),
        );
        let (Some(c0), Some(c1)) = cells else {
            continue;
        };
        let (Some(s0), Some(s1)) = (site_of(c0), site_of(c1)) else {
            continue;
        };
        let pts = edge_points(p0, p1, s0, s1, e.is_curved(), chord);
        if pts.len() < 2 {
            continue;
        }
        let mid = pts[pts.len() / 2];
        let probe = if pts.len() == 2 {
            [(p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0]
        } else {
            mid
        };
        if !inside_grid(&fpolys, probe) {
            continue;
        }
        // The inscribed radius at each point, and the largest angle at
        // which its two nearest walls are seen.
        let mut opening: f64 = 0.0;
        let mut points = Vec::with_capacity(pts.len());
        for q in &pts {
            let n0 = s0.nearest(*q);
            let n1 = s1.nearest(*q);
            let u = [n0[0] - q[0], n0[1] - q[1]];
            let v = [n1[0] - q[0], n1[1] - q[1]];
            let (ru, rv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
            if ru > 1e-9 && rv > 1e-9 {
                let cross = u[0] * v[1] - u[1] * v[0];
                let dot = u[0] * v[0] + u[1] * v[1];
                opening = opening.max(cross.abs().atan2(dot));
            }
            let r = ru.min(rv) / SCALE;
            let m = to_mm(*q);
            if deepest.is_none_or(|d| r > d[2]) {
                deepest = Some([m[0], m[1], r]);
            }
            points.push([m[0], m[1], r]);
        }
        if opening < spoke {
            continue;
        }
        edges.push(MedialEdge {
            a: v0.usize(),
            b: v1.usize(),
            points,
        });
    }
    Ok(Medial { edges, deepest })
}

/// The points of a Voronoi edge from `p0` to `p1` between the sites `s0`
/// and `s1`, within `chord` of it (grid units): a parabola between a
/// point and a segment sampled, a line between two segments as it is, a
/// line between two points (or a point and a segment) divided so that
/// the inscribed radius between its points stays within `chord`.
fn edge_points(
    p0: [f64; 2],
    p1: [f64; 2],
    s0: Site,
    s1: Site,
    curved: bool,
    chord: f64,
) -> Vec<[f64; 2]> {
    if (p0[0] - p1[0]).hypot(p0[1] - p1[1]) <= 1e-9 {
        return vec![p0];
    }
    let parabola = match (s0, s1) {
        (Site::Point(p), Site::Segment(a, b)) | (Site::Segment(a, b), Site::Point(p)) if curved => {
            Some((p, a, b))
        }
        _ => None,
    };
    if let Some((p, a, b)) = parabola {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len > 1e-9 {
            let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let mut n = [-u[1], u[0]];
            let pv0 = (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1];
            if pv0 < 0.0 {
                n = [-n[0], -n[1]];
            }
            let pu = (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1];
            let pv = pv0.abs();
            if pv > 1e-9 {
                let along = |q: [f64; 2]| (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
                let (u0, u1) = (along(p0), along(p1));
                // The parabola's chord error over a step `h` in u is at most
                // h² / (8 pv).
                let h = (8.0 * pv * chord).sqrt().max(1e-6);
                let n_steps = (((u1 - u0).abs() / h).ceil() as usize).clamp(1, 100_000);
                let mut out = vec![p0];
                for k in 1..n_steps {
                    let s = u0 + (u1 - u0) * k as f64 / n_steps as f64;
                    let v = ((s - pu) * (s - pu) + pv * pv) / (2.0 * pv);
                    out.push([a[0] + s * u[0] + v * n[0], a[1] + s * u[1] + v * n[1]]);
                }
                out.push(p1);
                return out;
            }
        }
    }
    if matches!((s0, s1), (Site::Segment(..), Site::Segment(..))) {
        return vec![p0, p1];
    }
    // The radius along a straight edge from a point site is convex: steps
    // within `chord` of the chord.
    let radius = |q: [f64; 2]| {
        let a = s0.nearest(q);
        (a[0] - q[0]).hypot(a[1] - q[1])
    };
    let r_min = radius(p0).min(radius(p1)).max(chord);
    let h = (8.0 * r_min * chord).sqrt();
    let len = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
    let n_steps = ((len / h).ceil() as usize).clamp(1, 100_000);
    (0..=n_steps)
        .map(|k| {
            let t = k as f64 / n_steps as f64;
            [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t]
        })
        .collect()
}

/// The edges joined into trails: from the free end nearest `at` (an odd
/// node first), on along the straightest unused edge at each node, until
/// none is left there.
fn trails(edges: &[MedialEdge]) -> Vec<Vec<[f64; 3]>> {
    let mut at_node: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, e) in edges.iter().enumerate() {
        at_node.entry(e.a).or_default().push(k);
        at_node.entry(e.b).or_default().push(k);
    }
    let node_pos = |n: usize, k: usize| -> [f64; 2] {
        let e = &edges[k];
        let p = if e.a == n {
            e.points[0]
        } else {
            e.points[e.points.len() - 1]
        };
        [p[0], p[1]]
    };
    let mut used = vec![false; edges.len()];
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut at: Option<[f64; 2]> = None;
    let mut nodes: Vec<usize> = at_node.keys().copied().collect();
    nodes.sort_unstable();
    loop {
        let free = |n: usize| at_node[&n].iter().filter(|&&k| !used[k]).count();
        let mut best: Option<(bool, f64, usize)> = None;
        for &n in &nodes {
            let f = free(n);
            if f == 0 {
                continue;
            }
            let k = at_node[&n][0];
            let p = node_pos(n, k);
            let d = at.map_or(0.0, |a| (p[0] - a[0]).hypot(p[1] - a[1]));
            let even = f % 2 == 0;
            let better = match best {
                None => true,
                Some((b_even, b_d, _)) => (even, d) < (b_even, b_d),
            };
            if better {
                best = Some((even, d, n));
            }
        }
        let Some((_, _, start)) = best else { break };
        let mut trail: Vec<[f64; 3]> = Vec::new();
        let mut node = start;
        let mut heading: Option<[f64; 2]> = None;
        loop {
            let candidates: Vec<usize> = at_node[&node]
                .iter()
                .copied()
                .filter(|&k| !used[k])
                .collect();
            if candidates.is_empty() {
                break;
            }
            // The straightest way on.
            let way = |k: usize| {
                let e = &edges[k];
                let pts: Vec<[f64; 3]> = if e.a == node {
                    e.points.clone()
                } else {
                    e.points.iter().rev().copied().collect()
                };
                pts
            };
            let pick = candidates
                .iter()
                .copied()
                .max_by(|&x, &y| {
                    let score = |k: usize| {
                        let pts = way(k);
                        let (Some(h), Some(p0), Some(p1)) = (heading, pts.first(), pts.get(1))
                        else {
                            return 0.0;
                        };
                        let d = [p1[0] - p0[0], p1[1] - p0[1]];
                        let len = d[0].hypot(d[1]);
                        if len <= 1e-12 {
                            0.0
                        } else {
                            (h[0] * d[0] + h[1] * d[1]) / len
                        }
                    };
                    score(x).total_cmp(&score(y))
                })
                .unwrap_or(candidates[0]);
            used[pick] = true;
            let pts = way(pick);
            if trail.is_empty() {
                trail.extend(pts.iter().copied());
            } else {
                trail.extend(pts.iter().skip(1).copied());
            }
            if let [.., a, b] = trail.as_slice() {
                let d = [b[0] - a[0], b[1] - a[1]];
                let len = d[0].hypot(d[1]);
                if len > 1e-12 {
                    heading = Some([d[0] / len, d[1] / len]);
                }
            }
            let e = &edges[pick];
            node = if e.a == node { e.b } else { e.a };
        }
        if let Some(last) = trail.last() {
            at = Some([last[0], last[1]]);
        }
        if !trail.is_empty() {
            out.push(trail);
        }
    }
    out
}

/// The pieces of a trail (x, y, inscribed radius) where it is at least
/// the tip's radius wide, and whether a stroke of it is narrower than the
/// tip ([`narrow_stroke`]).
fn trimmed(trail: &[[f64; 3]], tip: f64, tolerance: f64) -> (Vec<Vec<[f64; 3]>>, bool) {
    if tip <= 0.0 {
        return (vec![trail.to_vec()], false);
    }
    let wide = |p: &[f64; 3]| p[2] >= tip - 1e-9;
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut cur: Vec<[f64; 3]> = Vec::new();
    for (i, &p) in trail.iter().enumerate() {
        if i > 0 {
            let q = trail[i - 1];
            if wide(&p) != wide(&q) && (p[2] - q[2]).abs() > 1e-12 {
                let t = (tip - q[2]) / (p[2] - q[2]);
                let x = [q[0] + (p[0] - q[0]) * t, q[1] + (p[1] - q[1]) * t, tip];
                cur.push(x);
                if !wide(&p) {
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
        if wide(&p) {
            cur.push(p);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    (out, narrow_stroke(trail, tip, tolerance))
}

/// Whether a trail (x, y, inscribed radius) has a stroke narrower than the
/// tip's radius `tip` (mitcad#5836): a stretch under it more than
/// `tolerance` long, or the whole trail. A stretch at an end of the trail
/// that narrows all the way towards that end, out of a part wide enough, is the
/// way into a corner or a sharp tip, which no flat tip reaches: no stroke,
/// so that a letter is not named for its corners.
fn narrow_stroke(trail: &[[f64; 3]], tip: f64, tolerance: f64) -> bool {
    if tip <= 0.0 || trail.is_empty() {
        return false;
    }
    let n = trail.len();
    let wide = |i: usize| trail[i][2] >= tip - 1e-9;
    // The narrow share of the piece from point i - 1 to point i, in mm.
    let narrow_along = |i: usize| {
        let (q, p) = (trail[i - 1], trail[i]);
        let len = (p[0] - q[0]).hypot(p[1] - q[1]);
        match (wide(i - 1), wide(i)) {
            (true, true) => 0.0,
            (false, false) => len,
            _ if (p[2] - q[2]).abs() <= 1e-12 => len,
            (true, false) => len * (1.0 - (tip - q[2]) / (p[2] - q[2])),
            (false, true) => len * (tip - q[2]) / (p[2] - q[2]),
        }
    };
    // The radius at `a` no more than at `b`, and falling from `b` to `a`
    // as on the way into a corner (at least a twentieth of the way along:
    // a corner of up to 174 degrees less), not as along a stroke of one
    // width.
    let no_wider = |a: usize, b: usize| {
        let len = (trail[a][0] - trail[b][0]).hypot(trail[a][1] - trail[b][1]);
        let fall = trail[b][2] - trail[a][2];
        fall >= -1e-9 && (len <= 1e-12 || fall >= 0.05 * len)
    };
    let mut i = 0;
    while i < n {
        if wide(i) {
            i += 1;
            continue;
        }
        let s = i;
        while i < n && !wide(i) {
            i += 1;
        }
        let e = i - 1;
        if s == 0 && e == n - 1 {
            return true;
        }
        let corner = (s == 0 && (0..=e).all(|k| no_wider(k, k + 1)))
            || (e == n - 1 && (s..=e).all(|k| no_wider(k, k - 1)));
        let len: f64 = (s.max(1)..=(e + 1).min(n - 1)).map(narrow_along).sum();
        if !corner && len > tolerance {
            return true;
        }
    }
    false
}

/// The trail fitted: the fewest of its points such that between each two
/// kept ones the line stays within `tolerance` of the exact path in XY,
/// is never deeper than it and at most `tolerance` shallower, and its
/// cone (widened by how far it strays) stays within half the tolerance
/// of the inscribed radius (the check after allows the whole). `z_of`
/// gives the exact height and `width` the cone's radius at the
/// top for a height. Runs of the kept points are then joined into arcs
/// by the same rules ([`ArcFit`]). Returns the fitted trail, the largest
/// distance in XY from the exact path and the moves it had with lines
/// only.
fn fitted(
    trail: &[[f64; 3]],
    z_of: &dyn Fn(f64) -> f64,
    width: &dyn Fn(f64) -> f64,
    tolerance: f64,
    z_noise: f64,
) -> (Trail, f64, usize) {
    let n = trail.len();
    let exact: Vec<[f64; 3]> = trail.iter().map(|p| [p[0], p[1], z_of(p[2])]).collect();
    if n <= 2 {
        let moves = n.saturating_sub(1);
        return (Trail::lines(exact), 0.0, moves);
    }
    let mut along = vec![0.0; n];
    for k in 1..n {
        along[k] =
            along[k - 1] + (trail[k][0] - trail[k - 1][0]).hypot(trail[k][1] - trail[k - 1][1]);
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut max_err: f64 = 0.0;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let (a, b) = (exact[i], exact[j]);
        let span = along[j] - along[i];
        let mut worst: Option<(f64, usize)> = None;
        let mut errs: f64 = 0.0;
        for k in i + 1..j {
            let t = if span > 1e-12 {
                (along[k] - along[i]) / span
            } else {
                0.5
            };
            let q = [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
            let p = exact[k];
            let xy = (q[0] - p[0]).hypot(q[1] - p[1]);
            let dz = q[2] - p[2];
            let over = width(q[2]) + xy - trail[k][2].max(width(p[2]));
            let score = (xy / tolerance)
                .max(if dz < -1e-9 {
                    1.0 + -dz / tolerance
                } else {
                    0.0
                })
                .max(dz / tolerance)
                .max(if over > tolerance / 2.0 {
                    1.0 + over / tolerance
                } else {
                    0.0
                });
            if score > 1.0 && worst.is_none_or(|w| score > w.0) {
                worst = Some((score, k));
            }
            errs = errs.max(xy);
        }
        match worst {
            Some((_, k)) => {
                keep[k] = true;
                stack.push((i, k));
                stack.push((k, j));
            }
            None => max_err = max_err.max(errs),
        }
    }
    let kept: Vec<usize> = (0..n).filter(|&k| keep[k]).collect();
    // Runs of the kept points joined into arcs where an arc keeps the same
    // rules (mitcad#5834).
    let radii: Vec<f64> = trail.iter().map(|p| p[2]).collect();
    let fit = ArcFit {
        exact: &exact,
        along: &along,
        radii: &radii,
        width,
        tolerance,
        z_noise,
    };
    let mut out = Trail {
        pts: vec![exact[kept[0]]],
        arcs: Vec::new(),
    };
    let mut a = 0;
    while a + 1 < kept.len() {
        let mut best: Option<(usize, ([f64; 2], bool), f64)> = None;
        let mut b = a + 2;
        while b < kept.len() {
            match fit.arc(kept[a], kept[b]) {
                Some((arc, err)) => {
                    best = Some((b, arc, err));
                    b += 1;
                }
                None => break,
            }
        }
        match best {
            Some((b, arc, err)) => {
                out.pts.push(exact[kept[b]]);
                out.arcs.push(Some(arc));
                max_err = max_err.max(err);
                a = b;
            }
            None => {
                out.pts.push(exact[kept[a + 1]]);
                out.arcs.push(None);
                a += 1;
            }
        }
    }
    (out, max_err, kept.len() - 1)
}

/// The exact path of a trail for fitting arcs: its points (x, y, z), the
/// length along it in XY to each, the inscribed radius at each, the
/// cone's radius at the top for a height and the tolerance; `z_noise` how
/// far the exact path's own heights may be off (the outlines' arcs as
/// chords, the diagram's grid), which an arc may lie below a point of it.
struct ArcFit<'a> {
    exact: &'a [[f64; 3]],
    along: &'a [f64],
    radii: &'a [f64],
    width: &'a dyn Fn(f64) -> f64,
    tolerance: f64,
    z_noise: f64,
}

impl ArcFit<'_> {
    /// The arc (centre, counter-clockwise) from point `i` to point `j`
    /// through the one halfway along, with Z even along it, when every
    /// point between is within the tolerance of it in XY (between the
    /// points too), the arc never deeper than the exact path and at most
    /// the tolerance shallower, and its cone within half the tolerance of
    /// the inscribed radius; with the largest distance in XY. At most half
    /// a turn.
    fn arc(&self, i: usize, j: usize) -> Option<(([f64; 2], bool), f64)> {
        if j < i + 2 {
            return None;
        }
        let e = self.exact;
        let tol = self.tolerance;
        let half = (self.along[i] + self.along[j]) / 2.0;
        let m = (i + 1..j).min_by(|&x, &y| {
            (self.along[x] - half)
                .abs()
                .total_cmp(&(self.along[y] - half).abs())
        })?;
        let (a, b, c) = ([e[i][0], e[i][1]], [e[m][0], e[m][1]], [e[j][0], e[j][1]]);
        let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
        let (vx, vy) = (c[0] - a[0], c[1] - a[1]);
        let det = 2.0 * (ux * vy - uy * vx);
        if det.abs() < 1e-12 {
            return None;
        }
        let (uu, vv) = (ux * ux + uy * uy, vx * vx + vy * vy);
        let center = [
            a[0] + (vy * uu - uy * vv) / det,
            a[1] + (ux * vv - vx * uu) / det,
        ];
        let r = (a[0] - center[0]).hypot(a[1] - center[1]);
        if !(r.is_finite() && r <= MAX_ARC_RADIUS) {
            return None;
        }
        let ccw = det > 0.0;
        let sweep = arc_sweep(a, c, center, ccw);
        if sweep.abs() > std::f64::consts::PI + 1e-9 || sweep.abs() < 1e-9 {
            return None;
        }
        let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
        let mut prev_t = 0.0;
        let mut worst: f64 = 0.0;
        for k in i..=j {
            let p = [e[k][0], e[k][1]];
            let xy = ((p[0] - center[0]).hypot(p[1] - center[1]) - r).abs();
            // Where along the arc it is, 0 to 1.
            let ang = (p[1] - center[1]).atan2(p[0] - center[0]) - a0;
            let mut ang = if ccw { ang } else { -ang };
            ang = ang.rem_euclid(std::f64::consts::TAU);
            if k == i {
                ang = 0.0;
            } else if k == j {
                ang = sweep.abs();
            }
            let t = ang / sweep.abs();
            if t < prev_t - 1e-9 || t > 1.0 + 1e-9 {
                return None;
            }
            // Between this point and the one before, the arc bows from the
            // chord by its sagitta.
            if k > i {
                let q = [e[k - 1][0], e[k - 1][1]];
                let chord = (p[0] - q[0]).hypot(p[1] - q[1]);
                if xy + chord * chord / (8.0 * r) > tol {
                    return None;
                }
            }
            let z = e[i][2] + (e[j][2] - e[i][2]) * t;
            let dz = z - e[k][2];
            if xy > tol || dz < -self.z_noise - 1e-9 || dz > tol {
                return None;
            }
            let over = (self.width)(z) + xy - self.radii[k].max((self.width)(e[k][2]));
            if over > tol / 2.0 {
                return None;
            }
            prev_t = t;
            worst = worst.max(xy);
        }
        Some(((center, ccw), worst))
    }
}

/// The fitted trail checked against the area's original outlines every
/// `step` along each move: inside the area, the cone's radius at the top
/// no more than the distance to the nearest wall (and the tolerance).
/// Where it is, the move is held up there just enough; where the
/// outlines are narrower than the tip, the trail is broken. Returns the
/// pieces and the most it was lifted.
fn checked(
    fitted: &Trail,
    region: &Region,
    top_cut: f64,
    cone: &Cone,
    tolerance: f64,
) -> (Vec<Trail>, f64) {
    let width = |z: f64| cone.width_at(top_cut - z);
    // A point on an outline (the tip of a sharp corner, which the grid may
    // have moved just outside it) has no room but is not outside.
    let room = |q: [f64; 2]| {
        let d = region_distance(region, q);
        if d <= ON_GRID || inside_region(region, q) {
            d
        } else {
            -1.0
        }
    };
    let fits = |p: [f64; 3]| width(p[2]) <= room([p[0], p[1]]) + tolerance;
    let step = tolerance.max(0.02);
    if fitted.pts.iter().all(|&p| fits(p))
        && fitted.pts.windows(2).enumerate().all(|(k, w)| {
            inner_samples(w[0], w[1], fitted.arcs.get(k).copied().flatten(), step)
                .into_iter()
                .all(fits)
        })
    {
        return (vec![fitted.clone()], 0.0);
    }
    // Lifted where needed, in steps of the check. A step on the move that
    // needs no lift is left out (the move runs through it), but where the
    // trail is broken the piece ends at the last step that fits, not at
    // the last point kept before it.
    let trail = fitted.densified(tolerance / 4.0);
    let trail = trail.as_slice();
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut cur: Vec<[f64; 3]> = Vec::new();
    let mut last: Option<[f64; 3]> = None;
    let mut lift: f64 = 0.0;
    let mut visit = |p: [f64; 3], lifted_only: bool| {
        let r = room([p[0], p[1]]);
        if r + tolerance < cone.tip {
            if let Some(l) = last.take()
                && cur.last() != Some(&l)
            {
                cur.push(l);
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            return;
        }
        let z_need = top_cut - cone.depth((r + tolerance).max(cone.tip)).max(0.0);
        let z = p[2].max(z_need);
        lift = lift.max(z - p[2]);
        let q = [p[0], p[1], z];
        if !lifted_only || z > p[2] + 1e-9 || cur.is_empty() {
            cur.push(q);
        }
        last = Some(q);
    };
    for (i, &p) in trail.iter().enumerate() {
        if i > 0 {
            let q = trail[i - 1];
            let len = (p[0] - q[0]).hypot(p[1] - q[1]);
            let n = ((len / tolerance.max(0.02)).ceil() as usize).clamp(1, 100_000);
            for k in 1..n {
                let t = k as f64 / n as f64;
                visit(
                    [
                        q[0] + (p[0] - q[0]) * t,
                        q[1] + (p[1] - q[1]) * t,
                        q[2] + (p[2] - q[2]) * t,
                    ],
                    true,
                );
            }
        }
        visit(p, false);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    (out.into_iter().map(Trail::lines).collect(), lift)
}

/// One area's medial trails (and Corner Sharpen's, after what the
/// clearance tools `cleared`), trimmed, fitted and checked.
fn carve_area(
    op: &VCarveOp,
    cone: &Cone,
    limit: f64,
    area: &VCarveArea,
    cleared: &[Area],
) -> Result<Carved, CamError> {
    let mut raw = raw_trails(op, &area.region)?;
    raw.extend(corner_trails(op, cone, limit, &area.region, cleared));
    let top_cut = area.top - op.start_depth;
    let z_of = |r: f64| top_cut - cone.depth(r).clamp(0.0, limit);
    let width = |z: f64| cone.width_at(top_cut - z);
    let mut c = Carved::default();
    let w_limit = cone.width_at(limit);
    // How far the exact path's heights may be off: its radii come from
    // arcs as chords within a quarter of the tolerance, on a grid of
    // 1 µm (an arc of the fitted path may lie that much below a point).
    let z_noise = (op.tolerance / 4.0 + 2.0 / SCALE) / cone.tan;
    for t in &raw {
        if t.iter().any(|p| p[2] > w_limit + op.tolerance) {
            c.floor = true;
        }
        let (pieces, narrow) = trimmed(t, cone.tip, op.tolerance);
        c.narrow |= narrow;
        for piece in pieces {
            // A point where the floor begins: a line between two walls has
            // only its ends, and one held at the Flat Depth at its far end
            // alone would run too shallow all the way there.
            let piece = with_crossings(&piece, w_limit);
            c.raw_moves += piece.len().saturating_sub(1);
            let (fit, err, line_moves) = fitted(&piece, &z_of, &width, op.tolerance, z_noise);
            c.line_moves += line_moves;
            c.max_xy_error = c.max_xy_error.max(err);
            let (parts, lift) = checked(&fit, &area.region, top_cut, cone, op.tolerance);
            c.max_lift = c.max_lift.max(lift);
            c.trails
                .extend(parts.into_iter().filter(|p| !p.pts.is_empty()));
        }
        // Into the corners round an inlay's piece narrower than a flat tip,
        // at Start Depth: what stood there would meet the pocket's sharp
        // corner.
        if op
            .inlay
            .as_ref()
            .is_some_and(|f| f.half == InlayHalf::Piece)
            && cone.tip > 0.0
        {
            c.trails
                .extend(within_radius(t, cone.tip).into_iter().map(|corner| {
                    let pts: Vec<[f64; 3]> = corner.iter().map(|p| [p[0], p[1], top_cut]).collect();
                    Trail::lines(thinned(&pts, op.tolerance / 2.0))
                }));
        }
    }
    Ok(c)
}

/// The medial trails of a region (x, y, inscribed radius), a round dot's
/// one point.
fn raw_trails(op: &VCarveOp, region: &Region) -> Result<Vec<Vec<[f64; 3]>>, CamError> {
    let medial = medial_axis(op.tolerance, op.sharp_corner_angle, region)?;
    let mut raw = trails(&medial.edges);
    // A round dot: one plunge at its middle.
    if raw.is_empty()
        && let Some(d) = medial.deepest
    {
        raw.push(vec![d]);
    }
    // A trail that stays within the tolerance of its deepest point (what
    // the grid leaves of a round dot's middle) is one plunge there too.
    for t in &mut raw {
        let deepest = t.iter().copied().max_by(|a, b| a[2].total_cmp(&b[2]));
        if let Some(d) = deepest
            && t.len() > 1
            && t.iter()
                .all(|p| (p[0] - d[0]).hypot(p[1] - d[1]) <= op.tolerance)
        {
            *t = vec![d];
        }
    }
    Ok(raw)
}

#[cfg(test)]
#[path = "vcarve_tests.rs"]
mod tests;

// Clearance tools, Corner Sharpen and arcs (mitcad#5834).
#[cfg(test)]
#[path = "vcarve_5834_tests.rs"]
mod clearance_tests;
