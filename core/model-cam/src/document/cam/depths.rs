// SPDX-License-Identifier: MIT
//! Resolving an empty Bottom for milling contours and drilling.

#[allow(unused_imports)]
use crate::ops::*;

use std::f64::consts::TAU;

use mitcad_cam::geom::Contour;
use mitcad_cam::ops::Side;
use mitcad_vec3::{add, cross, dot, norm, scale};
use serde::Serialize;
use serde_json::{Value, json};

use super::holes::{HoleBottom, SAME, coned_wall};
use super::{Document, ModelError, NO_KIND, NO_OUTLINES, SetupFrame, invalid};
use crate::cam::{
    CamInput, CamOperation, CamOperationInput, CamSetup, OperationKind, SetupRef, ValueKind,
};
use crate::features::geom_ref::GeomRef;
use crate::kernel::{Cylinder, Kernel};

// Auto Bottom of a contour on picked edges (mitcad#3015).
pub(crate) mod edges;

const DEPTH_TOLERANCE: f64 = 1e-6;
const CONTOUR_BOTTOM: &str = "Auto Bottom needs level floor faces, edges beside an opening, or an outside contour on a top face. Set Bottom explicitly for this selection.";
const DRILL_BOTTOM: &str = "Auto Bottom needs complete blind hole walls with a clear bottom. Set Bottom explicitly for this selection.";

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BottomSource {
    Explicit,
    PickedFloor,
    BlindHole,
    StockCutout,
    LegacyStockBottom,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ResolvedBottom {
    pub z: f64,
    source: BottomSource,
}

impl ResolvedBottom {
    pub fn new(z: f64, source: BottomSource) -> Self {
        Self { z, source }
    }

    /// Where its depth comes from.
    pub fn source(self) -> BottomSource {
        self.source
    }

    pub fn write_json(self, entry: &mut Value) {
        entry["resolved_bottom"] = json!(self.z);
        entry["bottom_source"] = json!(self.source);
        if matches!(self.source, BottomSource::LegacyStockBottom) {
            entry["warnings"] = json!([
                "This saved operation uses the stock bottom for Auto Bottom. Set Bottom explicitly or resolve it from the selection."
            ]);
        }
    }
}

/// A toolpath has one Bottom. When depths agree within geometric tolerance,
/// use the shallower one so it does not go past any selected surface.
fn shared_bottom(depths: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut depths = depths.into_iter();
    let first = depths.next()?;
    if !first.is_finite() {
        return None;
    }
    let (low, high) = depths.try_fold((first, first), |(low, high), z| {
        z.is_finite().then_some((low.min(z), high.max(z)))
    })?;
    (high - low <= DEPTH_TOLERANCE).then_some(high)
}

/// Commands and queries of this file, on a document.
pub trait CamDepthsCommands<K: Kernel> {
    /// The `cam_auto_bottom` query (mitcad#2792): the Bottom of a milling
    /// Contour or Drill defined by `input` (with `edited`, the saved
    /// operation with `input`'s changes; else a new one, `kind` needed) as
    /// Generate resolves it, before the operation is added or changed:
    /// `{resolved_bottom, bottom_source}` (and the saved operation's
    /// `warnings`), `{error}` when Auto cannot resolve it, `{}` for other
    /// operations and on a lathe. Nothing is changed.
    fn cam_auto_bottom_json(
        &self,
        setup: &SetupRef,
        edited: Option<u32>,
        input: CamOperationInput,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamDepthsCommands<K> for Document<K> {
    fn cam_auto_bottom_json(
        &self,
        setup: &SetupRef,
        edited: Option<u32>,
        input: CamOperationInput,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        let mut op = match edited {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state().cam.setups[s].operations[o].clone()
            }
            None => {
                let kind = input.kind.clone().ok_or_else(|| invalid(NO_KIND))?;
                self.new_cam_operation(setup, 0, String::new(), kind, input.tool.unwrap_or(0))
            }
        };
        input.apply(&mut op);
        let milled = matches!(
            op.kind,
            OperationKind::Contour { .. } | OperationKind::Drill { .. }
        );
        if !milled || self.cam_on_lathe(setup) {
            return Ok(json!({}));
        }
        let mut answer = json!({});
        match self.cam_auto_bottom(&op, setup) {
            Ok(resolved) => resolved.write_json(&mut answer),
            Err(e) => answer["error"] = json!(e),
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamDepthsOps<K: Kernel> {
    fn cam_contour_bottom(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        outlines: &[(Contour, f64)],
        side: Side,
        top: f64,
    ) -> Result<ResolvedBottom, String>;

    /// A milling Contour's or Drill's Bottom as `cam_compute_with` resolves
    /// it: an explicit Bottom, a saved operation's stock bottom, or what
    /// its picks give.
    fn cam_auto_bottom(
        &self,
        op: &CamOperation,
        setup: &CamSetup,
    ) -> Result<ResolvedBottom, String>;

    fn cam_drill_bottom(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
        top: f64,
    ) -> Result<ResolvedBottom, String>;

    fn cam_blind_wall_bottom(&self, input: &CamInput, sf: &SetupFrame) -> Option<f64>;

    /// The floor of the blind hole `input` drills whose thread took all or a
    /// part of its wall (mitcad#7246), by the bore `cam_holes` finds: the
    /// face picked, if any, is a piece that may end above the floor.
    fn cam_threaded_bore_bottom(
        &self,
        setup: &CamSetup,
        input: &CamInput,
        sf: &SetupFrame,
    ) -> Option<f64>;

    /// As [`Self::cam_blind_wall_bottom`], of a threaded hole's wall its
    /// thread took: the bore the feature measured (mitcad#7234).
    fn cam_blind_bore_bottom(&self, input: &CamInput, sf: &SetupFrame) -> Option<f64>;

    /// The work Z of the blind floor a hole's whole wall `cylinder` ends
    /// at, in the body's coordinates; none for one the drill does not come
    /// straight to.
    fn cam_blind_floor(
        &self,
        shape: &K::Shape,
        cylinder: &Cylinder,
        input: &CamInput,
        sf: &SetupFrame,
    ) -> Option<f64>;
}

impl<K: Kernel> CamDepthsOps<K> for Document<K> {
    fn cam_contour_bottom(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        outlines: &[(Contour, f64)],
        side: Side,
        top: f64,
    ) -> Result<ResolvedBottom, String> {
        let unresolved = || CONTOUR_BOTTOM.to_owned();
        // The operation's own Side, which each outline's flip turns
        // (mitcad#3018), for the edges' rule below.
        let operation_side = side;
        // A lone outline flipped inside is no cut-out (mitcad#3018).
        let side = super::uniform_side(op, side, outlines.len());
        if matches!(op.inputs.as_slice(), [CamInput::Stock]) && side == Side::Outside {
            return Ok(ResolvedBottom::new(
                sf.stock_min[2],
                BottomSource::StockCutout,
            ));
        }
        // Edges only, cut beside them: the depth of the opening beside the
        // edges (mitcad#3015), on closed and open outlines alike (an open
        // chain cut Outside, GitHub mitcad/Mitcad#1027, mitcad#3351), each
        // outline checked on the side it is cut on, flips included. On the
        // Line keeps the rule below (which refuses edges).
        if side != Side::On
            && !op.inputs.is_empty()
            && op
                .inputs
                .iter()
                .all(|input| matches!(input, CamInput::Edges { .. }))
        {
            return self.cam_edges_bottom(op, sf, outlines, operation_side, top);
        }
        let z = shared_bottom(outlines.iter().map(|(_, z)| *z)).ok_or_else(unresolved)?;
        for input in &op.inputs {
            let CamInput::Face { body, face, .. } = input else {
                return Err(unresolved());
            };
            let shape = self.body_shape(*body).ok_or_else(unresolved)?;
            let plane = self
                .kernel()
                .face_plane(shape, face)
                .map_err(|_| unresolved())?;
            // On a nest's sheet where its copies lie (mitcad#3362).
            let placement = self.cam_nest_placement(sf, input)?;
            let normal = placement.apply_vector(plane.normal);
            let plane_z = sf.frame.to_work(placement.apply_point(plane.origin))[2];
            if !placement.is_orthogonal()
                || dot(normal, sf.frame.z) <= 0.0
                || norm(cross(normal, sf.frame.z)) > 1e-9
                || (plane_z - z).abs() > DEPTH_TOLERANCE
            {
                return Err(unresolved());
            }
            let (low, high) = self
                .cam_box(&[(*body, placement)], &sf.frame)
                .ok_or_else(unresolved)?;
            if z > high[2] + DEPTH_TOLERANCE {
                return Err(unresolved());
            }
            if z >= high[2] - DEPTH_TOLERANCE {
                // A cut-out uses one exterior outline of the selected body.
                // Its top is independent of the margins around the stock.
                let [(outline, _)] = outlines else {
                    return Err(unresolved());
                };
                if side != Side::Outside || op.inputs.len() != 1 || !outline.closed {
                    return Err(unresolved());
                }
                // A small raised face can share the body's top height.
                // Its outline must also reach the body's extent in XY.
                let (outline_min, outline_max) = outline.bounds().ok_or_else(unresolved)?;
                if (0..2).any(|axis| {
                    (outline_min[axis] - low[axis]).abs() > crate::cam::outline::TOLERANCE
                        || (outline_max[axis] - high[axis]).abs() > crate::cam::outline::TOLERANCE
                }) {
                    return Err(unresolved());
                }
                return Ok(ResolvedBottom::new(
                    sf.stock_min[2],
                    BottomSource::StockCutout,
                ));
            }
        }
        if z >= top - DEPTH_TOLERANCE || z < sf.stock_min[2] - DEPTH_TOLERANCE {
            return Err(unresolved());
        }
        Ok(ResolvedBottom::new(z, BottomSource::PickedFloor))
    }

    fn cam_auto_bottom(
        &self,
        op: &CamOperation,
        setup: &CamSetup,
    ) -> Result<ResolvedBottom, String> {
        let sf = self.cam_setup_frame(setup)?;
        let top = self
            .cam_value(&op.depths.top, ValueKind::Length)?
            .unwrap_or(sf.stock_max[2]);
        if let Some(z) = self.cam_value(&op.depths.bottom, ValueKind::Length)? {
            return Ok(ResolvedBottom::new(z, BottomSource::Explicit));
        }
        // The holes a Hole Selection finds count as picked (H1b).
        let op = self.cam_op_with_holes(setup, &sf, op)?;
        let op = op.as_ref();
        if !op.auto_bottom_from_selection {
            return Ok(ResolvedBottom::new(
                sf.stock_min[2],
                BottomSource::LegacyStockBottom,
            ));
        }
        match op.kind {
            OperationKind::Contour { side, .. } => {
                let outlines = self.cam_outlines(op, &sf)?;
                let source = if side == Side::On {
                    &outlines.all
                } else {
                    &outlines.contours
                };
                if source.is_empty() {
                    return Err(NO_OUTLINES.to_owned());
                }
                self.cam_contour_bottom(op, &sf, source, side, top)
            }
            _ => self.cam_drill_bottom(setup, op, &sf, top),
        }
    }

    fn cam_drill_bottom(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
        top: f64,
    ) -> Result<ResolvedBottom, String> {
        let depths = op
            .inputs
            .iter()
            .map(|input| {
                self.cam_blind_wall_bottom(input, sf)
                    .or_else(|| self.cam_blind_bore_bottom(input, sf))
                    .or_else(|| self.cam_threaded_bore_bottom(setup, input, sf))
            })
            .collect::<Option<Vec<_>>>();
        let z = depths
            .and_then(shared_bottom)
            .filter(|z| *z < top - DEPTH_TOLERANCE && *z >= sf.stock_min[2] - DEPTH_TOLERANCE)
            .ok_or_else(|| DRILL_BOTTOM.to_owned())?;
        Ok(ResolvedBottom::new(z, BottomSource::BlindHole))
    }

    fn cam_threaded_bore_bottom(
        &self,
        setup: &CamSetup,
        input: &CamInput,
        sf: &SetupFrame,
    ) -> Option<f64> {
        if self.cam_on_lathe(setup) {
            return None;
        }
        let found = self.cam_holes(setup, sf).ok()?;
        let hole = found
            .iter()
            .find(|h| h.threaded_bore && h.is_picked(input))?;
        // The drilled wall is the lowest step, and there is a floor under it.
        let last = hole.steps.last()?;
        let blind = matches!(hole.end, Some(HoleBottom::Flat | HoleBottom::DrillPoint));
        (blind && !hole.partial && (last.diameter - hole.diameter).abs() < SAME)
            .then_some(hole.bottom)
    }

    fn cam_blind_wall_bottom(&self, input: &CamInput, sf: &SetupFrame) -> Option<f64> {
        let CamInput::Point {
            at: GeomRef::Face { body, face },
            ..
        } = input
        else {
            return None;
        };
        let shape = self.body_shape(*body)?;
        let faces = self.kernel().faces(shape).ok()?;
        // A wall that is all a taper pipe thread's cone: the bore the cone
        // was cut into, and how much of a turn is left (mitcad#7229).
        let (cylinder, coned) = match self.kernel().face_cylinder(shape, face) {
            Ok(cylinder) => (cylinder, None),
            Err(_) => {
                let bore = coned_wall(self, shape, &faces, face)?;
                (bore.cylinder, Some(bore.share))
            }
        };
        if !cylinder.internal || cylinder.length <= DEPTH_TOLERANCE || cylinder.radius <= 0.0 {
            return None;
        }
        // An extent alone also describes a partial or split cylindrical
        // face. Require one full wall and its full lateral area.
        let mut matching = faces.iter().filter(|element| {
            element.names.iter().any(|name| {
                name.parse::<crate::topo::FaceName>()
                    .is_ok_and(|name| name.matches(face))
            })
        });
        let area = matching.next()?.area;
        let full_area = TAU * cylinder.radius * cylinder.length;
        let area = coned.map_or(area, |share| share * full_area);
        if !area.is_finite()
            || !full_area.is_finite()
            || (area - full_area).abs() > full_area * DEPTH_TOLERANCE
            || matching.next().is_some()
        {
            return None;
        }

        self.cam_blind_floor(shape, &cylinder, input, sf)
    }

    fn cam_blind_bore_bottom(&self, input: &CamInput, sf: &SetupFrame) -> Option<f64> {
        let CamInput::Point {
            at: GeomRef::Face { body, face },
            ..
        } = input
        else {
            return None;
        };
        let bore = self.cam_whole_threaded_wall(*body, face)?;
        self.cam_blind_floor(self.body_shape(*body)?, &bore, input, sf)
    }

    fn cam_blind_floor(
        &self,
        shape: &K::Shape,
        cylinder: &Cylinder,
        input: &CamInput,
        sf: &SetupFrame,
    ) -> Option<f64> {
        let placement = self.cam_nest_placement(sf, input).ok()?;
        let axis = cylinder.axis;
        let axis_position = sf.frame.to_work(placement.apply_point(axis.origin));
        let direction = placement.apply_vector(axis.direction);
        let z_per_mm = dot(direction, sf.frame.z);
        if !placement.is_orthogonal()
            || norm(cross(direction, sf.frame.z)) > 1e-9
            || (z_per_mm.abs() - 1.0).abs() > 1e-9
        {
            return None;
        }
        let other_z = axis_position[2] + z_per_mm * cylinder.length;
        let bottom = axis_position[2].min(other_z);
        // The lower wall end of a through-hole or counterbore is not a
        // blind floor. The bore's centre must enter material there, with
        // no earlier crossing along the drill's approach.
        let pad = 1e-3;
        let from_z = axis_position[2].max(other_z).max(sf.stock_max[2]) + pad;
        let to_z = bottom - pad;
        let at = |z| {
            add(
                axis.origin,
                scale(axis.direction, (z - axis_position[2]) / z_per_mm),
            )
        };
        let crossings = self
            .kernel()
            .segment_crossings(shape, at(from_z), at(to_z))
            .ok()?;
        let [(fraction, true)] = crossings.as_slice() else {
            return None;
        };
        let crossed_z = from_z + fraction * (to_z - from_z);
        ((crossed_z - bottom).abs() <= DEPTH_TOLERANCE).then_some(bottom)
    }
}
