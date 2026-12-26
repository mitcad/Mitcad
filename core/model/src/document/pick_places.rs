// SPDX-License-Identifier: MIT
//! Where CAM's picks lie, which the model itself asks (mitcad#6669,
//! `taken_in/picks.rs`): the occurrences that place a setup's picked
//! geometry, and whether a setup turns on a lathe. Apart from CAM's
//! commands, which are a crate above the model (mitcad#6409,
//! `core/model-cam`) and use these too.

use super::Document;
use crate::cam::CamSetup;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// The component a reference's geometry belongs to; none for fixed
    /// geometry and the origin's datums.
    #[doc(hidden)]
    pub fn cam_ref_owner(&self, reference: &GeomRef) -> Option<ComponentUid> {
        match reference {
            GeomRef::Face { body, .. }
            | GeomRef::Edge { body, .. }
            | GeomRef::Vertex { body, .. }
            | GeomRef::Body(body) => self.body_component(*body),
            GeomRef::Datum(feature)
            | GeomRef::SketchCurves {
                sketch: feature, ..
            }
            | GeomRef::SketchPoint {
                sketch: feature, ..
            }
            | GeomRef::Mount { feature, .. } => self.feature(*feature).map(|f| f.component),
            _ => None,
        }
    }

    /// The occurrences from the design's root that place what a CAM
    /// reference reads: the path it was picked in, which must end in the
    /// component that owns it (`owner`); when none was kept, the owner's
    /// only placement (the root's own geometry and a component placed
    /// nowhere: none). A component placed more than once needs the path.
    #[doc(hidden)]
    pub fn cam_path(
        &self,
        owner: Option<ComponentUid>,
        occurrence: &OccurrencePath,
    ) -> Result<Vec<OccurrenceUid>, String> {
        if !occurrence.is_empty() {
            let component = path_component(self.assembly(), ComponentUid::ROOT, &occurrence.0)
                .map_err(|_| "A placement a CAM input was picked in is gone.".to_owned())?;
            if owner.is_some_and(|owner| owner != component) {
                return Err(
                    "A CAM input is not in the component placed where it was picked.".to_owned(),
                );
            }
            return Ok(occurrence.0.clone());
        }
        let Some(owner) = owner.filter(|owner| !owner.is_root()) else {
            return Ok(Vec::new());
        };
        let mut paths = self.assembly().paths_to(owner);
        match paths.len() {
            0 => Ok(Vec::new()),
            1 => Ok(paths.remove(0)),
            _ => Err(
                "A CAM input is in a component placed more than once: pick it in one of its placements."
                    .to_owned(),
            ),
        }
    }

    /// The occurrences that place a setup's picked geometry; None when they
    /// cannot be told ([`Self::cam_path`]).
    pub(super) fn cam_pick_path(
        &self,
        reference: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Option<Vec<OccurrenceUid>> {
        self.cam_path(self.cam_ref_owner(reference), occurrence)
            .ok()
    }

    /// Whether a setup turns on a lathe.
    #[doc(hidden)]
    pub fn cam_on_lathe(&self, setup: &CamSetup) -> bool {
        setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m))
            .is_some_and(|m| m.machine.lathe.is_some())
    }
}
