// SPDX-License-Identifier: MIT
//! A height picked in the model: the work Z of a vertex, a
//! point, an edge level with the work plane or a flat face level with it,
//! for an operation panel's height fields (`cam_height_of`).

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::SetupRef;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::kernel::Kernel;
use crate::topo::TopoName;

const LEVEL: f64 = 1e-6;

/// Commands and queries of this file, on a document.
pub trait CamHeightsCommands<K: Kernel> {
    /// The work Z of `at` (picked in `occurrence`) in a setup's work
    /// coordinates; refused in words when it is not level.
    fn cam_height_of_json(
        &self,
        setup: &SetupRef,
        at: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamHeightsCommands<K> for Document<K> {
    fn cam_height_of_json(
        &self,
        setup: &SetupRef,
        at: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[self.cam_setup_index(setup)?];
        let sf = self.cam_setup_frame(setup).map_err(invalid)?;
        let frame = &sf.frame;
        let placement = self
            .cam_placement(self.cam_ref_owner(at), occurrence)
            .map_err(invalid)?;
        let z = match at {
            GeomRef::Face { body, face } => {
                const NOT_FLAT: &str =
                    "A face for a height must be flat and level with the work plane.";
                let shape = self
                    .body_shape(*body)
                    .ok_or_else(|| invalid("The face's body is gone."))?;
                let plane = self
                    .kernel()
                    .face_plane(shape, face)
                    .map_err(|_| invalid(NOT_FLAT))?;
                let n = placement.apply_vector(plane.normal);
                let along = mitcad_vec3::dot(n, frame.z) / mitcad_vec3::norm(n);
                if along.abs() < 1.0 - LEVEL {
                    return Err(invalid(NOT_FLAT));
                }
                frame.to_work(placement.apply_point(plane.origin))[2]
            }
            GeomRef::Edge { body, edge } => {
                let shape = self
                    .body_shape(*body)
                    .ok_or_else(|| invalid("The edge's body is gone."))?;
                let curves = self
                    .kernel()
                    .curves_of(shape, &TopoName::Edge(edge.clone()))
                    .unwrap_or_default();
                let segs = Self::cam_curve_segments(&curves, &placement, frame);
                let zs: Vec<f64> = segs.iter().flat_map(|s| [s.a[2], s.b[2]]).collect();
                let (Some(lo), Some(hi)) = (
                    zs.iter().copied().reduce(f64::min),
                    zs.iter().copied().reduce(f64::max),
                ) else {
                    // No piece in the work plane: upright, or gone.
                    return Err(invalid(if curves.is_empty() {
                        "The edge cannot be found."
                    } else {
                        "An edge for a height must be level with the work plane: pick a level edge, a point or a flat face."
                    }));
                };
                if hi - lo > 1e-4 {
                    return Err(invalid(
                        "An edge for a height must be level with the work plane: pick a level edge, a point or a flat face.",
                    ));
                }
                (lo + hi) / 2.0
            }
            _ => {
                let point = self.cam_point(at, occurrence).map_err(invalid)?;
                frame.to_work(point)[2]
            }
        };
        Ok(json!({"z": z}))
    }
}
