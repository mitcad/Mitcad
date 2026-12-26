// SPDX-License-Identifier: MIT
//! The part's bodies cut at a Contour's depths (mitcad#3079), for the
//! engine's check of the leads and the tangential extension beside an
//! open outline cut outside ([`mitcad_cam::ops::contour_with_part`]): the
//! setup's bodies cut level with the work plane just above each depth of
//! the cut and just above its top, their section curves chained into
//! outlines in the work plane. Just above (by
//! [`mitcad_cam::ops::PART_TOLERANCE`]), so that a floor at a depth
//! itself (the opening's floor an automatic Bottom stops at) is not taken
//! for a wall.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::Contour;
use mitcad_cam::ops::{Depths, PART_TOLERANCE, PartLevel, Side};

use super::super::Document;
use super::{SetupFrame, outline_side};
use crate::cam::outline;
use crate::cam::{CamOperation, CamSetup};
use crate::datum::DatumPlane;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The bodies could not be cut to check the leads and the extension.
const UNCUT: &str = "The part cannot be cut at the contour's depths to check its leads and its tangential extension.";

/// The model's vector `v` in the coordinates of a body that `placement`
/// places, its linear part orthogonal (its inverse its transpose).
fn local_vector(placement: &Transform, v: [f64; 3]) -> [f64; 3] {
    let m = &placement.linear;
    std::array::from_fn(|c| (0..3).map(|r| m[r][c] * v[r]).sum::<f64>())
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamContourPartOps<K: Kernel> {
    /// The part's sections a Contour's leads and extension are checked
    /// against: none unless it cuts an open outline outside (its own side,
    /// mitcad#3018) with a lead or a tangential extension, or when its
    /// depths are not valid (the engine refuses those in words).
    /// `source` its outlines beside the line, in the order of its sides.
    fn cam_contour_part(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        side: Side,
        source: &[(Contour, f64)],
        depths: Depths,
    ) -> Result<Vec<PartLevel>, String>;

    /// The setup's bodies cut level with the work plane at each of
    /// `heights` (work Z), their section curves chained into outlines in the
    /// work plane; `uncut` the words when a body cannot be cut.
    fn cam_part_sections(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        heights: &[f64],
        uncut: &str,
    ) -> Result<Vec<PartLevel>, String>;
}

impl<K: Kernel> CamContourPartOps<K> for Document<K> {
    fn cam_contour_part(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        side: Side,
        source: &[(Contour, f64)],
        depths: Depths,
    ) -> Result<Vec<PartLevel>, String> {
        let open_outside = side != Side::On
            && source
                .iter()
                .enumerate()
                .any(|(k, (c, _))| !c.closed && outline_side(op, side, k) == Side::Outside);
        if !open_outside || (op.lead.is_none() && op.tangential_extension.is_none()) {
            return Ok(Vec::new());
        }
        let Ok(levels) = depths.levels() else {
            return Ok(Vec::new());
        };
        let heights: Vec<f64> = std::iter::once(depths.top)
            .chain(levels)
            .map(|z| z + PART_TOLERANCE)
            .collect();
        self.cam_part_sections(setup, sf, &heights, UNCUT)
    }

    fn cam_part_sections(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        heights: &[f64],
        uncut: &str,
    ) -> Result<Vec<PartLevel>, String> {
        let bodies = self.cam_setup_bodies(setup)?;
        let mut out = Vec::new();
        for &z in heights {
            let mut segs = Vec::new();
            for (body, placement) in &bodies {
                let Some(shape) = self.body_shape(*body) else {
                    continue;
                };
                if !placement.is_orthogonal() {
                    return Err(uncut.to_owned());
                }
                let at = mitcad_vec3::sub(sf.frame.to_model([0.0, 0.0, z]), placement.translation);
                let plane = DatumPlane::from_normal(
                    local_vector(placement, at),
                    local_vector(placement, sf.frame.z),
                    Some(local_vector(placement, sf.frame.x)),
                );
                let curves: Vec<crate::Curve3> = self
                    .kernel()
                    .section_curves(shape, None, &plane)
                    .map_err(|_| uncut.to_owned())?
                    .into_iter()
                    .map(|c| c.curve)
                    .collect();
                segs.extend(Self::cam_curve_segments(&curves, placement, &sf.frame));
            }
            out.push(PartLevel {
                z,
                outlines: outline::chains(segs)
                    .into_iter()
                    .map(|c| c.contour)
                    .collect(),
            });
        }
        Ok(out)
    }
}
