// SPDX-License-Identifier: MIT
//! 2D Chamfer (docs/cam.md, "Operations"): a chamfer mill (a V-bit) breaks
//! the top edge of walls in one pass, its cone lying on the chamfer face.
//!
//! With the cone's half angle `a`, the tip's radius `rt`, the Chamfer Width
//! `w` (across, from the edge) and the Chamfer Tip Offset `t` (how far the
//! tip goes below the chamfer), the tip runs at `top - w / tan(a) - t` and
//! the tool's center `rt + t tan(a)` from the edge on its waste side, so
//! the cone is `w` wider than that at the top. The edges, their sides
//! (each its own, as Contour's flipped outlines), the leads and the
//! tangential extension are Contour's; each edge is chamfered at its own
//! height.
//!
//! The cone and the shank above it are checked against the part's
//! sections (`PartLevel`) before anything is cut: below an edge's top the
//! part may touch the cone only on the chamfered wall itself, above it not
//! at all, each with the Chamfer Clearance to spare, and the tip may not
//! go into material; else the operation is refused in words with the place.
//!
//! A sloped edge chain (mitcad#4157, an edge whose height varies along it,
//! with its `heights`) is chamfered the same way at every point at that
//! point's own height: the plan path is Contour's, its cut lifted onto the
//! edge ([`slope`]).

use serde::{Deserialize, Serialize};

use super::contour::{ContourOp, Lead, PART_TOLERANCE, PartLevel, Side, contour_with_part};
use super::path::{self, Path};
use super::{Depths, Direction, Heights};
use crate::CamError;
use crate::geom::Contour;
use crate::tool::{Cutting, Tool, ToolShape};
use crate::toolpath::{Move, Toolpath, move_points};

/// The cone or the shank would touch the part: refused in words.
const CONE_INTO_PART: &str = "The chamfer mill would cut into the part beside the chamfer. Pick other edges, make the chamfer narrower or the tip offset smaller, or use a smaller chamfer mill.";

/// The tip would go into material under the chamfer: refused in words.
const TIP_INTO_PART: &str = "The tip of the chamfer mill would go into the part below the chamfer. Make the tip offset smaller or the chamfer narrower.";

/// One edge to chamfer: its outline (an open one has the part on its
/// left), its top (the edge's height) and the side the waste is on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChamferEdge {
    pub contour: Contour,
    pub top: f64,
    pub side: Side,
    /// A sloped edge chain (mitcad#4157): the edge's height at each vertex
    /// of `contour`, in order, varying linearly along each segment; `top`
    /// is then the highest of them. Empty: the edge is level at `top`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heights: Vec<f64>,
}

impl ChamferEdge {
    fn sloped(&self) -> bool {
        !self.heights.is_empty()
    }
}

/// A 2D Chamfer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChamferOp {
    pub edges: Vec<ChamferEdge>,
    #[serde(default)]
    pub direction: Direction,
    pub heights: Heights,
    pub cutting: Cutting,
    /// Chamfer Width: how wide the chamfer is across, from the edge (mm).
    pub width: f64,
    /// Chamfer Tip Offset: how far the tip goes below the chamfer (mm), so
    /// that the sharp tip of the cone does not cut it.
    #[serde(default)]
    pub tip_offset: f64,
    /// Chamfer Clearance: how far the cone and the shank keep from the
    /// part beside the chamfer (mm).
    #[serde(default)]
    pub clearance: f64,
    #[serde(default)]
    pub lead: Option<Lead>,
    /// How far an open edge runs on past each end (mm).
    #[serde(default)]
    pub extension: f64,
    /// The lead out when it differs from the lead in (LK5a, as a
    /// contour's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_out: Option<Lead>,
    /// Entry Positions (LK5a, as a contour's): each point for the closed
    /// edge loop it is nearest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry_points: Vec<[f64; 2]>,
}

/// The entry positions (LK5a) a 2D Chamfer does not use, each with why:
/// one nearest an open edge (it starts at its end).
pub fn unused_chamfer_entry_positions(op: &ChamferOp) -> Vec<([f64; 2], &'static str)> {
    op.entry_points
        .iter()
        .filter_map(|&p| {
            let nearest = op.edges.iter().min_by(|a, b| {
                a.contour
                    .distance_to(p)
                    .total_cmp(&b.contour.distance_to(p))
            })?;
            (!nearest.contour.closed).then_some((
                p,
                "Entry position not used: an open edge starts at its end.",
            ))
        })
        .collect()
}

/// The cone of a chamfer mill: its half angle (radians), its tip's radius
/// and its largest radius (the shank's).
#[derive(Clone, Copy, Debug)]
struct Cone {
    half: f64,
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
            return Err(CamError::new(
                "A 2D Chamfer needs a chamfer mill (a V-bit).",
            ));
        };
        tool.validate().map_err(CamError::new)?;
        Ok(Cone {
            half: (angle / 2.0).to_radians(),
            tip: tip_diameter / 2.0,
            radius: tool.radius(),
        })
    }

    /// Its radius `h` above the tip.
    fn at(&self, h: f64) -> f64 {
        if h <= 0.0 {
            return self.tip;
        }
        (self.tip + h * self.half.tan()).min(self.radius)
    }
}

impl ChamferOp {
    fn validate(&self) -> Result<(), CamError> {
        if self.edges.is_empty() {
            return Err(CamError::new("The chamfer has no edges."));
        }
        for e in &self.edges {
            e.contour.validate().map_err(CamError::new)?;
            if e.side == Side::On || !e.top.is_finite() {
                return Err(CamError::new(
                    "An edge is chamfered on its outside or its inside.",
                ));
            }
            if e.sloped()
                && (e.heights.len() != e.contour.vertices.len()
                    || e.heights.iter().any(|h| !h.is_finite()))
            {
                return Err(CamError::new(
                    "The heights along a sloped edge do not match its outline.",
                ));
            }
        }
        if !(self.width.is_finite() && self.width > 0.0) {
            return Err(CamError::new("The Chamfer Width must be more than 0."));
        }
        if !(self.tip_offset.is_finite() && self.tip_offset >= 0.0) {
            return Err(CamError::new("The Chamfer Tip Offset must be 0 or more."));
        }
        if !(self.clearance.is_finite() && self.clearance >= 0.0) {
            return Err(CamError::new("The Chamfer Clearance must be 0 or more."));
        }
        if !(self.extension.is_finite() && self.extension >= 0.0) {
            return Err(CamError::new(
                "The tangential extension must be zero or more.",
            ));
        }
        if let Some(l) = &self.lead {
            l.validate()?;
        }
        Ok(())
    }

    /// The tops of its level edges, highest first, each once.
    fn tops(&self) -> Vec<f64> {
        let mut tops: Vec<f64> = Vec::new();
        for e in self.edges.iter().filter(|e| !e.sloped()) {
            if !tops.iter().any(|t| (t - e.top).abs() < 1e-6) {
                tops.push(e.top);
            }
        }
        tops.sort_by(|a, b| b.total_cmp(a));
        tops
    }

    /// The highest point of its edges, the sloped ones' too.
    fn highest(&self) -> f64 {
        let sloped = self
            .edges
            .iter()
            .flat_map(|e| e.heights.iter().copied())
            .fold(f64::NEG_INFINITY, f64::max);
        let level = self.tops().first().copied().unwrap_or(f64::NEG_INFINITY);
        let top = sloped.max(level);
        if top.is_finite() { top } else { 0.0 }
    }

    /// The Contour that runs the tool's center `offset` (a flat `radius`
    /// a little larger) beside `edges`, its tip `depth` below `top`; the
    /// entry positions nearest one of them.
    fn contour_op(
        &self,
        edges: &[&ChamferEdge],
        top: f64,
        depth: f64,
        offset: f64,
        radius: f64,
    ) -> ContourOp {
        ContourOp {
            contours: edges.iter().map(|e| e.contour.clone()).collect(),
            side: edges[0].side,
            direction: self.direction,
            depths: Depths {
                top,
                bottom: top - depth,
                step_down: depth,
            },
            heights: self.heights,
            stock_to_leave: offset - radius,
            cutting: self.cutting,
            entry: Default::default(),
            tabs: None,
            ramp: None,
            lead: self.lead,
            extension: self.extension,
            sides: edges.iter().map(|e| e.side).collect(),
            finishing: None,
            finish_feed: None,
            slot_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: self.lead_out,
            // The points nearest one of these edges.
            entry_points: self
                .entry_points
                .iter()
                .copied()
                .filter(|&p| {
                    self.edges
                        .iter()
                        .min_by(|a, b| {
                            a.contour
                                .distance_to(p)
                                .total_cmp(&b.contour.distance_to(p))
                        })
                        .is_some_and(|e| edges.iter().any(|x| std::ptr::eq(*x, e)))
                })
                .collect(),
        }
    }
}

/// How deep the tip goes below an edge's top, and how far the tool's
/// center runs from the edge.
fn placing(op: &ChamferOp, cone: &Cone) -> (f64, f64) {
    let depth = op.width / cone.half.tan() + op.tip_offset;
    let offset = cone.tip + op.tip_offset * cone.half.tan();
    (depth, offset)
}

/// The heights the part is cut at to check a chamfer (`chamfer_check`):
/// for each edge's top, just above the tip, through the chamfer to just
/// above the top, and up the shank as far as the tool sticks out.
pub fn chamfer_check_heights(op: &ChamferOp, tool: &Tool) -> Result<Vec<f64>, CamError> {
    op.validate()?;
    let cone = Cone::of(tool)?;
    let (depth, _) = placing(op, &cone);
    let mut out = Vec::new();
    for top in op.tops() {
        let tip = top - depth;
        for k in 0..=4 {
            out.push(tip + (depth * f64::from(k) / 4.0) + PART_TOLERANCE);
        }
        let above = (tool.length - depth).max(0.0);
        let n = ((above / cone.radius.max(1.0)).ceil() as usize).clamp(1, 8);
        for k in 1..=n {
            out.push(top + above * k as f64 / n as f64);
        }
    }
    for e in op.edges.iter().filter(|e| e.sloped()) {
        out.extend(slope::check_heights(op, e, tool, &cone)?);
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    Ok(out)
}

/// The toolpath of a 2D Chamfer, checked against the part's sections at
/// [`chamfer_check_heights`] (none: not checked).
pub fn chamfer(op: &ChamferOp, tool: &Tool, part: &[PartLevel]) -> Result<Toolpath, CamError> {
    op.validate()?;
    let cone = Cone::of(tool)?;
    let (depth, offset) = placing(op, &cone);
    if offset + op.width > cone.radius + 1e-9 {
        return Err(CamError::new(format!(
            "The chamfer is wider than the chamfer mill's cone: at most {:.3} mm fits with this tip offset.",
            (cone.radius - offset).max(0.0)
        )));
    }
    if depth > tool.flute_length + 1e-9 {
        return Err(CamError::new(
            "The chamfer is deeper than the chamfer mill's flutes are long.",
        ));
    }
    op.heights.validate(op.highest())?;
    // The tool's center runs `offset` from the edge (a tenth of a micron
    // at least: a sharp tip with no tip offset on the edge's line): Contour's
    // offsets with a flat tool a little larger and a negative stock to
    // leave (the cone is checked here, not there).
    let offset = offset.max(1e-4);
    let radius = offset + 1e-3;
    let proxy = Tool {
        number: tool.number,
        name: tool.name.clone(),
        shape: ToolShape::FlatEndMill,
        diameter: 2.0 * radius,
        flute_length: tool.flute_length,
        length: tool.length,
        flutes: tool.flutes,
        cutting: tool.cutting,
        shank: None,
    };
    let mut moves: Vec<Move> = Vec::new();
    for top in op.tops() {
        crate::stop::check()?;
        let edges: Vec<&ChamferEdge> = op
            .edges
            .iter()
            .filter(|e| !e.sloped() && (e.top - top).abs() < 1e-6)
            .collect();
        let contour_op = op.contour_op(&edges, top, depth, offset, radius);
        let path = contour_with_part(&contour_op, &proxy, &[])?;
        if !part.is_empty() {
            let walls: Vec<Contour> = edges.iter().map(|e| e.contour.clone()).collect();
            let place = Place {
                flat_tip: top - depth,
                offset,
            };
            let local = |_: [f64; 2]| Local {
                top,
                tip: top - depth,
                widen: 1.0,
            };
            let walls = Walls {
                contours: &walls,
                local: &local,
                sloped: false,
                width: op.width,
            };
            check_cone(&path, &cone, place, op.clearance, &walls, part)?;
        }
        moves.extend(path.moves);
    }
    // Each sloped edge chain on its own, lifted onto its slope.
    for e in op.edges.iter().filter(|e| e.sloped()) {
        let rise = slope::Rise::of(e);
        let fit = slope::Fit::new(op, &cone, &rise)?;
        let top = rise.highest();
        let contour_op = op.contour_op(&[e], top, depth, offset, radius);
        let path = contour_with_part(&contour_op, &proxy, &[])?;
        let local = |q: [f64; 2]| fit.local(q);
        let place = Place {
            flat_tip: top - depth,
            offset,
        };
        if !part.is_empty() {
            let walls = Walls {
                contours: std::slice::from_ref(&e.contour),
                local: &local,
                sloped: true,
                width: op.width,
            };
            check_cone(&path, &cone, place, op.clearance, &walls, part)?;
        }
        moves.extend(slope::lift(&path, place.flat_tip, |q| local(q).tip).moves);
    }
    Ok(Toolpath {
        dwells: Vec::new(),
        moves,
        cycles: Vec::new(),
    })
}

/// Where a chamfer's path runs before it is lifted: the tip's height (the
/// level edges' own) and how far the tool's center runs from the edges.
#[derive(Clone, Copy, Debug)]
struct Place {
    flat_tip: f64,
    offset: f64,
}

/// The chamfer at a point near its walls: the edge's height at the wall's
/// point nearest it, the tip's height there, and how much farther across
/// the edge than its radius the cone cuts while it runs along a slope
/// (1 on a level edge).
#[derive(Clone, Copy, Debug)]
struct Local {
    top: f64,
    tip: f64,
    widen: f64,
}

/// The chamfered walls, the chamfer along them ([`Local`]), and whether
/// they are a sloped edge chain: a face beside it may rise across the edge
/// under the cone's flank (taken off within twice the chamfer's `width`),
/// and the chamfer runs out past an open chain's ends.
struct Walls<'a> {
    contours: &'a [Contour],
    local: &'a dyn Fn([f64; 2]) -> Local,
    sloped: bool,
    width: f64,
}

/// How far toward the waste side past an open end of a sloped chain the
/// wall may go on and still be where the chamfer runs out, per millimetre
/// past the end (tan 15 degrees): the chain's last piece is a chord of a
/// curve read as points (the ellipse along a rounding, a few degrees off
/// the edge's own way at its end, mitcad#4157), or the wall going on
/// curves round the waste side (a rounding beyond the chain's end).
const RUN_OUT_SLANT: f64 = 0.267_949_192_431_123;

/// Where a point of the part's outline lies from the chamfered walls.
#[derive(Clone, Copy, Debug)]
enum Beside {
    /// On a wall.
    Wall,
    /// On the part's side of the nearest wall, this far from it.
    Part(f64),
    /// Past an open end of a sloped chain, not on its waste side (within
    /// [`RUN_OUT_SLANT`] of its way there), this far from the end: where
    /// the chamfer runs out.
    RunOut(f64),
    /// On the waste side.
    Waste,
}

/// Refuses the chamfer's `path` (at `place`) where the cone or the shank comes nearer the part's sections
/// than its radius at that height plus `clearance`; below the top the
/// chamfered `walls` themselves may be touched.
fn check_cone(
    path: &Toolpath,
    cone: &Cone,
    place: Place,
    clearance: f64,
    walls: &Walls,
    part: &[PartLevel],
) -> Result<(), CamError> {
    let Place { flat_tip, offset } = place;
    // Where the tool runs at the chamfer's depth.
    let mut at_depth: Vec<[f64; 2]> = Vec::new();
    let mut from = [f64::NAN; 3];
    for m in &path.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. })
            && (to[2] - flat_tip).abs() < 1e-6
            && (from[2] - flat_tip).abs() < 1e-6
        {
            let step = (cone.radius * 0.05).clamp(0.01, 0.2);
            let p = Path::polyline(
                &std::iter::once([from[0], from[1]])
                    .chain(move_points(from, m, 0.001).iter().map(|q| [q[0], q[1]]))
                    .collect::<Vec<_>>(),
            );
            at_depth.extend(p.samples(step));
        }
        from = to;
    }
    // Which side of each wall the waste is on: the side its centers run on
    // (the sign of `path::side_of`'s cross product).
    let waste: Vec<f64> = walls
        .contours
        .iter()
        .map(|w| {
            at_depth
                .iter()
                .filter_map(|&q| path::side_of(w, q))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(0.0, |(_, cross)| cross.signum())
        })
        .collect();
    // A point of the part's outline that the chamfer itself may take off:
    // on a wall, or on the part's side of the nearest wall within the
    // chamfer's reach at its height (the cone's radius there past the
    // center's offset): the far corners of an open edge's ends, a wall
    // thinner than the chamfer; past a sloped chain's open end, where its
    // chamfer runs out.
    let part_side = |q: [f64; 2]| {
        let nearest = walls
            .contours
            .iter()
            .zip(&waste)
            .filter_map(|(w, s)| path::side_of(w, q).map(|(d, cross)| (w, d, cross * s)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match nearest {
            Some((_, d, _)) if d < 2.0 * PART_TOLERANCE => Beside::Wall,
            Some((w, d, side))
                if walls.sloped
                    && side < PART_TOLERANCE + d * RUN_OUT_SLANT
                    && past_open_end(w, q, d) =>
            {
                Beside::RunOut(d)
            }
            Some((_, d, side)) if side < 0.0 => Beside::Part(d),
            _ => Beside::Waste,
        }
    };
    // The centers at the chamfer's depth, each with its tip's height, in
    // square cells as wide as the farthest the cone (with the clearance)
    // reaches.
    let centers: Vec<([f64; 2], Local)> = at_depth.iter().map(|&q| (q, (walls.local)(q))).collect();
    let lowest_tip = centers
        .iter()
        .map(|(_, l)| l.tip)
        .fold(f64::INFINITY, f64::min);
    let cell = (cone.radius + clearance).max(0.1);
    let key = |q: [f64; 2]| ((q[0] / cell).floor() as i64, (q[1] / cell).floor() as i64);
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    for (k, (q, _)) in centers.iter().enumerate() {
        cells.entry(key(*q)).or_default().push(k);
    }
    // Whether a center whose tip is below `z` has its cone (`extra` wider)
    // nearer `p` than its radius there.
    let touched = |p: [f64; 2], z: f64, extra: f64| {
        let (i, j) = key(p);
        (-1..=1).any(|di| {
            (-1..=1).any(|dj| {
                cells
                    .get(&(i + di, j + dj))
                    .into_iter()
                    .flatten()
                    .any(|&k| {
                        let (q, l) = centers[k];
                        z > l.tip
                            && (p[0] - q[0]).hypot(p[1] - q[1])
                                < cone.at(z - l.tip) + extra - PART_TOLERANCE
                    })
            })
        })
    };
    // The part's outlines' points looked at, `step` apart: a sloped chain's
    // only near its centers.
    let reach_all = cone.radius + clearance + PART_TOLERANCE;
    let near = path_bounds(&at_depth).map(|(lo, hi)| {
        (
            [lo[0] - reach_all, lo[1] - reach_all],
            [hi[0] + reach_all, hi[1] + reach_all],
        )
    });
    let tan = cone.half.tan();
    for level in part.iter().filter(|l| l.z > lowest_tip) {
        // The smallest cone at this height (the highest tip below it) sets
        // the step.
        let highest_tip = centers
            .iter()
            .map(|(_, l)| l.tip)
            .filter(|&t| t < level.z)
            .fold(f64::NEG_INFINITY, f64::max);
        let step = (cone.at(level.z - highest_tip) * 0.25).clamp(0.005, 0.1);
        let samples: Vec<[f64; 2]> = if walls.sloped {
            level
                .outlines
                .iter()
                .flat_map(|o| near_samples(o, near, step))
                .collect()
        } else {
            level
                .outlines
                .iter()
                .flat_map(|o| Path::of(o).samples(step))
                .collect()
        };
        for p in samples {
            // Nothing near enough to look further.
            if !touched(p, level.z, clearance) {
                continue;
            }
            // Below the edge's top (on a sloped chain also a face rising
            // across the edge under the cone's flank), the chamfered part
            // itself is touched within the chamfer's reach and kept clear
            // of the cone beyond it (the corners at an open edge's ends);
            // anything else is kept the Chamfer Clearance from the cone too.
            let l = (walls.local)(p);
            let radius = cone.at(level.z - l.tip) * l.widen;
            // How far above the edge's height the point lies; on a sloped
            // chain a face beside it may rise across the edge under the
            // line of the cone's flank through the edge, and is taken off
            // within twice the chamfer's width of it.
            let above = level.z - l.top - 2.0 * PART_TOLERANCE;
            let under = |d: f64| above <= 0.0 || (walls.sloped && above <= d / tan);
            let own = |d: f64, reach: f64| {
                if above <= 0.0 {
                    d <= reach + PART_TOLERANCE
                } else {
                    under(d) && d <= reach.min(2.0 * walls.width) + PART_TOLERANCE
                }
            };
            let extra = match part_side(p) {
                Beside::Wall if above <= 0.0 => continue,
                Beside::Part(d) if own(d, (radius - offset).max(0.0)) => continue,
                Beside::RunOut(d)
                    if own(d, (radius * radius - offset * offset).max(0.0).sqrt()) =>
                {
                    continue;
                }
                Beside::Part(d) | Beside::RunOut(d) if under(d) => 0.0,
                _ => clearance,
            };
            if touched(p, level.z, extra) {
                return Err(CamError::new(CONE_INTO_PART).placed_at([p[0], p[1], level.z]));
            }
        }
        // Near the tip's own height the tip may not stand in material (on
        // the wall itself is not in it: a sharp tip with no offset runs on
        // the edge's line).
        for (q, l) in &centers {
            let h = level.z - l.tip;
            if h <= 0.0 || h > (l.top - l.tip) * 0.25 + 2.0 * PART_TOLERANCE {
                continue;
            }
            let inside = level
                .outlines
                .iter()
                .filter(|o| o.closed && o.contains(*q))
                .count()
                % 2
                == 1;
            if inside && path::distance_to(&level.outlines, *q) > PART_TOLERANCE {
                return Err(CamError::new(TIP_INTO_PART).placed_at([q[0], q[1], level.z]));
            }
        }
    }
    Ok(())
}

/// Whether the point of the open outline `w` nearest `q` (`d` from it) is
/// one of its ends.
fn past_open_end(w: &Contour, q: [f64; 2], d: f64) -> bool {
    if w.closed {
        return false;
    }
    let ends = [w.vertices.first(), w.vertices.last()];
    ends.into_iter()
        .flatten()
        .any(|v| (path::dist2(v.pos(), q) - d).abs() <= 1e-9)
}

/// The bounds of points.
fn path_bounds(points: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let first = points.first()?;
    let mut lo = *first;
    let mut hi = *first;
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    Some((lo, hi))
}

/// Points `step` apart along the segments of `o` that come within `near`
/// (all of them without it).
fn near_samples(o: &Contour, near: Option<([f64; 2], [f64; 2])>, step: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for s in o.segments() {
        // The segment's bounds: an arc's within its circle.
        let (lo, hi) = match s.arc {
            None => (
                [s.start[0].min(s.end[0]), s.start[1].min(s.end[1])],
                [s.start[0].max(s.end[0]), s.start[1].max(s.end[1])],
            ),
            Some((c, _)) => {
                let r = path::dist2(s.start, c);
                ([c[0] - r, c[1] - r], [c[0] + r, c[1] + r])
            }
        };
        if let Some((nlo, nhi)) = near
            && (hi[0] < nlo[0] || lo[0] > nhi[0] || hi[1] < nlo[1] || lo[1] > nhi[1])
        {
            continue;
        }
        let mut p = Path::default();
        p.push(s, path::seg_length(&s));
        out.extend(p.samples(step));
    }
    out
}

#[path = "chamfer_slope.rs"]
mod slope;

#[cfg(test)]
#[path = "chamfer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "chamfer_slope_tests.rs"]
mod slope_tests;

// The deburring case of mitcad#5828: a block with a hole.
#[cfg(test)]
#[path = "chamfer_1321_tests.rs"]
mod deburr_tests;
