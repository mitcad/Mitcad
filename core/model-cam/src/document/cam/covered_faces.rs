// SPDX-License-Identifier: MIT
//! A 3-axis operation's Boundary of faces of any shape (mitcad#5415): a
//! face that is not planar and level with the work plane bounds by the
//! area it covers seen down the tool axis. Its triangles (the kernel's
//! face meshes, within [`CAM_SURFACE_DEVIATION`]), placed in the
//! occurrence and nest copy as the other inputs are, are laid flat on the
//! work plane and joined ([`mitcad_cam::covered`]). When one face of such
//! an operation is not level, every face it picked is taken this way, so
//! that faces that meet or overlap seen from above make one region: one
//! run, no passes twice. Planar level faces alone keep their outlines as
//! before, as do the 2D operations' faces.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use super::{CAM_SURFACE_DEVIATION, GONE_BODY, Outlines, SetupFrame, level_loops};
use crate::cam::CamInput;
use crate::cam::CamOperation;
use crate::cam::OperationKind;
use crate::cam::outline;
use crate::document::Document;
use crate::exchange::{FaceMeshes, MeshTolerance};
use crate::ids::BodyUid;
use crate::kernel::{FaceInfo, Kernel};
use crate::topo::FaceName;
use crate::transform::Transform;
use mitcad_cam::covered::covered_regions;
use mitcad_cam::geom::{Contour, Region};

/// Said when every face picked as a 3-axis operation's Boundary covers
/// nothing seen from above and nothing else bounds it.
pub(super) const NO_AREA_SEEN_FROM_ABOVE: &str = "The faces picked as the Boundary cover no area seen from above (walls seen edge-on): pick faces that face up or down, or a sketch profile.";

/// A triangle in the work coordinates.
pub(crate) type WorkTriangle = [[f64; 3]; 3];

/// Each body's faces and their meshes, read once for the operation.
pub(crate) type FaceMeshCache = BTreeMap<BodyUid, (Vec<FaceInfo>, FaceMeshes)>;

impl Outlines {
    /// The regions an area covered seen from above makes, at height `z`.
    pub(super) fn add_regions(&mut self, regions: Vec<Region>, z: f64) {
        for region in regions {
            let all: Vec<Contour> = std::iter::once(region.outer.clone())
                .chain(region.islands.iter().cloned())
                .collect();
            self.contours.push((region.outer.clone(), z));
            self.regions.push((region, z));
            // Not a picked face's own outline: cleared as it is.
            self.region_sources.push(super::AreaSource::Other);
            for contour in all {
                self.widen(&contour);
                self.all.push((contour, z));
            }
        }
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamCoveredFacesOps<K: Kernel> {
    /// A planar face's outlines in the work plane, the face placed by
    /// `placement`, and their height; what is wrong when the face is gone,
    /// not planar or not level with the work plane.
    fn cam_face_loops(
        &self,
        body: BodyUid,
        face: &FaceName,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Result<(Vec<Contour>, f64), String>;

    /// Whether a 3-axis operation takes its faces as the area they cover
    /// seen from above: one of them, in any of its placements, is not a
    /// planar face level with the work plane.
    fn cam_faces_seen_from_above(&self, op: &CamOperation, sf: &SetupFrame)
    -> Result<bool, String>;

    /// A face's triangles in the work coordinates, its body placed by
    /// `placement`; the body's faces and meshes read once into `meshes`.
    fn cam_face_triangles(
        &self,
        body: BodyUid,
        face: &FaceName,
        placement: &Transform,
        sf: &SetupFrame,
        meshes: &mut FaceMeshCache,
    ) -> Result<Vec<WorkTriangle>, String>;

    /// The area `triangles` cover seen from above, added to `out` as
    /// regions; refused in words when it is none and nothing else bounds
    /// the operation.
    fn cam_add_covered(out: &mut Outlines, triangles: &[WorkTriangle]) -> Result<(), String>;
}

impl<K: Kernel> CamCoveredFacesOps<K> for Document<K> {
    fn cam_face_loops(
        &self,
        body: BodyUid,
        face: &FaceName,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Result<(Vec<Contour>, f64), String> {
        let shape = self.body_shape(body).ok_or_else(|| GONE_BODY.to_owned())?;
        let curves: Vec<crate::Curve3> = self
            .kernel()
            .face_boundary(shape, face)
            .map_err(|_| "A face of the operation cannot be read.".to_owned())?
            .into_iter()
            .map(|(_, curve)| curve)
            .collect();
        if curves.is_empty() {
            return Err("A face of the operation is gone or not planar.".to_owned());
        }
        let chains = outline::chains(Self::cam_curve_segments(&curves, placement, &sf.frame));
        level_loops(
            chains,
            "A face of the operation is not level with the work plane.",
        )
    }

    fn cam_faces_seen_from_above(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<bool, String> {
        // Horizontal Finishing's faces are the floors it finishes: level.
        // A Texture on the bodies' surfaces takes them as they are.
        let surfaces = op.kind.machines_surfaces() || super::texture::follows_surface(op);
        if !surfaces || op.kind == OperationKind::HorizontalFinish {
            return Ok(false);
        }
        for input in &op.inputs {
            let CamInput::Face { body, face, .. } = input else {
                continue;
            };
            let picked = self.cam_input_placement(input)?;
            for moved in self.cam_nest_moves(sf, input)? {
                let placement = moved.after(&picked);
                if self.cam_face_loops(*body, face, &placement, sf).is_err() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn cam_face_triangles(
        &self,
        body: BodyUid,
        face: &FaceName,
        placement: &Transform,
        sf: &SetupFrame,
        meshes: &mut FaceMeshCache,
    ) -> Result<Vec<WorkTriangle>, String> {
        let shape = self.body_shape(body).ok_or_else(|| GONE_BODY.to_owned())?;
        let (listed, mesh) = &*match meshes.entry(body) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(place) => {
                let listed = self
                    .kernel()
                    .faces(shape)
                    .map_err(|_| "A face of the operation cannot be read.".to_owned())?;
                let tolerance = MeshTolerance {
                    deviation: CAM_SURFACE_DEVIATION,
                    angle: 10.0_f64.to_radians(),
                    face_triangles: 0,
                    max_edge: 0.0,
                };
                let mesh = self
                    .kernel()
                    .face_meshes(shape, &tolerance)
                    .map_err(|_| "A face of the operation cannot be meshed.".to_owned())?;
                place.insert((listed, mesh))
            }
        };
        let corner = |i: u32| {
            mesh.vertices
                .get(i as usize)
                .map(|p| sf.frame.to_work(placement.apply_point(*p)))
        };
        let mut found = false;
        let mut out = Vec::new();
        let mut first = 0usize;
        for (info, &count) in listed.iter().zip(&mesh.face_triangles) {
            let count = count as usize;
            let named = info
                .names
                .iter()
                .filter_map(|n| n.parse::<FaceName>().ok())
                .any(|n| n.matches(face));
            if named {
                found = true;
                for t in mesh.triangles.get(first..first + count).unwrap_or_default() {
                    if let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2]))
                    {
                        out.push([a, b, c]);
                    }
                }
            }
            first += count;
        }
        if !found {
            return Err("A face of the operation is gone.".to_owned());
        }
        Ok(out)
    }

    fn cam_add_covered(out: &mut Outlines, triangles: &[WorkTriangle]) -> Result<(), String> {
        let regions = covered_regions(triangles);
        if regions.is_empty() {
            if out.regions.is_empty() {
                return Err(NO_AREA_SEEN_FROM_ABOVE.to_owned());
            }
            return Ok(());
        }
        let top = triangles
            .iter()
            .flatten()
            .map(|p| p[2])
            .fold(f64::NEG_INFINITY, f64::max);
        out.add_regions(regions, top);
        Ok(())
    }
}
