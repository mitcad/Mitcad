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

    /// The tops of its edges, highest first, each once.
    fn tops(&self) -> Vec<f64> {
        let mut tops: Vec<f64> = Vec::new();
        for e in &self.edges {
            if !tops.iter().any(|t| (t - e.top).abs() < 1e-6) {
                tops.push(e.top);
            }
        }
        tops.sort_by(|a, b| b.total_cmp(a));
        tops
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
    let top_most = op.tops().first().copied().unwrap_or(0.0);
    op.heights.validate(top_most)?;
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
    };
    let mut moves: Vec<Move> = Vec::new();
    for top in op.tops() {
        let edges: Vec<&ChamferEdge> = op
            .edges
            .iter()
            .filter(|e| (e.top - top).abs() < 1e-6)
            .collect();
        let contour_op = ContourOp {
            contours: edges.iter().map(|e| e.contour.clone()).collect(),
            side: edges[0].side,
            direction: op.direction,
            depths: Depths {
                top,
                bottom: top - depth,
                step_down: depth,
            },
            heights: op.heights,
            stock_to_leave: offset - radius,
            cutting: op.cutting,
            entry: Default::default(),
            tabs: None,
            ramp: None,
            lead: op.lead,
            extension: op.extension,
            sides: edges.iter().map(|e| e.side).collect(),
            finishing: None,
            finish_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: op.lead_out,
            // The points nearest an edge of this height.
            entry_points: op
                .entry_points
                .iter()
                .copied()
                .filter(|&p| {
                    op.edges
                        .iter()
                        .min_by(|a, b| {
                            a.contour
                                .distance_to(p)
                                .total_cmp(&b.contour.distance_to(p))
                        })
                        .is_some_and(|e| (e.top - top).abs() < 1e-6)
                })
                .collect(),
        };
        let path = contour_with_part(&contour_op, &proxy, &[])?;
        if !part.is_empty() {
            let walls: Vec<Contour> = edges.iter().map(|e| e.contour.clone()).collect();
            let place = Place { top, depth, offset };
            check_cone(&path, &cone, place, op.clearance, &walls, part)?;
        }
        moves.extend(path.moves);
    }
    Ok(Toolpath {
        moves,
        cycles: Vec::new(),
    })
}

/// Where a chamfer runs: its edges' top, how deep the tip goes below it
/// and how far the tool's center runs from the edges.
#[derive(Clone, Copy, Debug)]
struct Place {
    top: f64,
    depth: f64,
    offset: f64,
}

/// Refuses the chamfer's `path` (at `place`) where the cone or the shank comes nearer the part's sections
/// than its radius at that height plus `clearance`; below the top the
/// chamfered `walls` themselves may be touched.
fn check_cone(
    path: &Toolpath,
    cone: &Cone,
    place: Place,
    clearance: f64,
    walls: &[Contour],
    part: &[PartLevel],
) -> Result<(), CamError> {
    let Place { top, depth, offset } = place;
    let tip = top - depth;
    // Where the tool runs at the chamfer's depth.
    let mut at_depth: Vec<[f64; 2]> = Vec::new();
    let mut from = [f64::NAN; 3];
    for m in &path.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. })
            && (to[2] - tip).abs() < 1e-6
            && (from[2] - tip).abs() < 1e-6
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
        .iter()
        .map(|w| {
            at_depth
                .iter()
                .filter_map(|&q| path::side_of(w, q))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(0.0, |(_, cross)| cross.signum())
        })
        .collect();
    // A point of the part's outline below the top that the chamfer itself
    // takes off: on a wall, or on the part's side of the nearest wall within
    // the chamfer's reach at its height (the cone's radius there past the
    // center's offset): the far corners of an open edge's ends, a wall
    // thinner than the chamfer.
    // A point of the part's outline below the top: on a wall, or on the
    // part's side of the nearest wall (`Some(d)`, `d` from it), else on the
    // waste side (`None`).
    let part_side = |q: [f64; 2]| {
        let nearest = walls
            .iter()
            .zip(&waste)
            .filter_map(|(w, s)| path::side_of(w, q).map(|(d, cross)| (d, cross * s)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest {
            Some((d, _)) if d < 2.0 * PART_TOLERANCE => Some(0.0),
            Some((d, side)) if side < 0.0 => Some(d),
            _ => None,
        }
    };
    // The centers at the chamfer's depth in square cells as wide as the
    // farthest the cone (with the clearance) reaches.
    let cell = (cone.radius + clearance).max(0.1);
    let key = |q: [f64; 2]| ((q[0] / cell).floor() as i64, (q[1] / cell).floor() as i64);
    let mut cells: std::collections::HashMap<(i64, i64), Vec<[f64; 2]>> =
        std::collections::HashMap::new();
    for &q in &at_depth {
        cells.entry(key(q)).or_default().push(q);
    }
    let nearest_center = |p: [f64; 2]| {
        let (i, j) = key(p);
        let mut best = f64::INFINITY;
        for di in -1..=1 {
            for dj in -1..=1 {
                for q in cells.get(&(i + di, j + dj)).into_iter().flatten() {
                    best = best.min((p[0] - q[0]).hypot(p[1] - q[1]));
                }
            }
        }
        best
    };
    for level in part.iter().filter(|l| l.z > tip) {
        let h = level.z - tip;
        let radius = cone.at(h);
        let below_top = level.z <= top + 2.0 * PART_TOLERANCE;
        // How far the chamfer itself reaches past a wall at this height.
        let reach = (radius - offset).max(0.0);
        let step = (radius * 0.25).clamp(0.005, 0.1);
        for p in level
            .outlines
            .iter()
            .flat_map(|o| Path::of(o).samples(step))
        {
            // Below the top, the chamfered part itself is touched within
            // the chamfer's reach and kept clear of the cone beyond it (the
            // corners at an open edge's ends); anything else is kept the
            // Chamfer Clearance from the cone too.
            let need = match below_top.then(|| part_side(p)).flatten() {
                Some(d) if d <= reach + PART_TOLERANCE => continue,
                Some(_) => radius - PART_TOLERANCE,
                None => radius + clearance - PART_TOLERANCE,
            };
            if nearest_center(p) < need {
                return Err(CamError::new(CONE_INTO_PART).placed_at([p[0], p[1], level.z]));
            }
        }
        // Near the tip's own height the tip may not stand in material (on
        // the wall itself is not in it: a sharp tip with no offset runs on
        // the edge's line).
        if h <= depth * 0.25 + 2.0 * PART_TOLERANCE {
            for &q in &at_depth {
                let inside = level
                    .outlines
                    .iter()
                    .filter(|o| o.closed && o.contains(q))
                    .count()
                    % 2
                    == 1;
                if inside && path::distance_to(&level.outlines, q) > PART_TOLERANCE {
                    return Err(CamError::new(TIP_INTO_PART).placed_at([q[0], q[1], level.z]));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "chamfer_tests.rs"]
mod tests;
