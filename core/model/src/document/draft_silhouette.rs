// SPDX-License-Identifier: MIT
//! What Silhouette Curve starts from after a Draft Analysis (mitcad#8108):
//! the analysed bodies it takes and the analysis' pull as a *Direction* and
//! *Flip* of the curve feature. The curve is a feature of the bodies' own
//! component and names only that component's geometry, while the pull is in
//! design coordinates and may come from anywhere, so the pull is brought into
//! the component and named there by something that can be picked again: never
//! by a fixed vector, and never by a direction that is only near it.

use mitcad_vec3::{cross, dot, norm};

use super::{Document, DraftAnalysis};
use crate::datum::{OriginDatum, Vec3};
use crate::exchange::BodyKind;
use crate::features::geom_ref::GeomRef;
use crate::features::silhouette_curve::direction_of;
use crate::ids::{BodyUid, ComponentUid};
use crate::joints::path_component;
use crate::kernel::Kernel;

/// The sine of the angle up to which two directions are one: what placements
/// multiplied down a path leave, far below any angle somebody gives.
const PARALLEL: f64 = 1e-9;

/// The bodies and the direction of the curve.
#[derive(Debug, Clone, PartialEq)]
pub struct SilhouetteStart {
    /// The component of the bodies, whose feature the curve is.
    pub component: ComponentUid,
    pub bodies: Vec<BodyUid>,
    pub direction: GeomRef,
    pub flip: bool,
}

/// Why no Silhouette Curve starts from an analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSilhouette {
    /// No analysed body is a solid with surfaces.
    NoSolid,
    /// The solids are in several components, a curve feature's in one.
    SeveralComponents,
    /// Nothing in the bodies' component that a direction can name runs along
    /// the pull.
    NoDirection,
}

impl NoSilhouette {
    /// The word the `draft_silhouette` query answers.
    pub fn word(self) -> &'static str {
        match self {
            Self::NoSolid => "no_solid",
            Self::SeveralComponents => "several_components",
            Self::NoDirection => "no_direction",
        }
    }
}

/// An analysis' silhouette: what it starts from, or why there is none, and
/// the analysed bodies without surfaces, which it leaves out.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftSilhouette {
    pub start: Result<SilhouetteStart, NoSilhouette>,
    pub left_out: Vec<BodyUid>,
}

impl<K: Kernel> Document<K> {
    /// The Silhouette Curve of a draft analysis' bodies along its pull
    /// (mitcad#8108; see the module), at the marker. Fails as the analysis
    /// does, when a body or its pull is not there.
    pub fn draft_silhouette(&self, draft: &DraftAnalysis) -> Result<DraftSilhouette, String> {
        let pull = self.draft_pull(draft)?;
        let (mut bodies, mut left_out) = (Vec::new(), Vec::new());
        for uid in &draft.bodies {
            let shape = self
                .body_shape(*uid)
                .ok_or_else(|| format!("body {uid} does not exist at the timeline marker"))?;
            let kind = self.kernel().body_kind(shape).map_err(|e| e.to_string())?;
            let kept = if kind == BodyKind::Solid {
                &mut bodies
            } else {
                &mut left_out
            };
            if !kept.contains(uid) {
                kept.push(*uid);
            }
        }
        let start = self.silhouette_start(draft, bodies, pull);
        Ok(DraftSilhouette { start, left_out })
    }

    fn silhouette_start(
        &self,
        draft: &DraftAnalysis,
        bodies: Vec<BodyUid>,
        pull: Vec3,
    ) -> Result<SilhouetteStart, NoSilhouette> {
        let component = bodies
            .first()
            .and_then(|body| self.body_component(*body))
            .ok_or(NoSilhouette::NoSolid)?;
        if bodies
            .iter()
            .any(|body| self.body_component(*body) != Some(component))
        {
            return Err(NoSilhouette::SeveralComponents);
        }
        // The pull in the component's coordinates, from where the analysis
        // saw the body: the placement only turns or mirrors, so its inverse
        // is its transpose.
        let placement = self
            .print_placements(&bodies[..1])
            .first()
            .copied()
            .ok_or(NoSilhouette::NoSolid)?;
        let local = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .map(|axis| dot(placement.apply_vector(axis), pull));
        // The pull's own reference when it is the component's, which the
        // curve then follows as the analysis does; else the component's
        // origin axis along it, Z first.
        let own = draft
            .pull
            .iter()
            .filter(|_| self.pull_component(draft) == Some(component))
            .cloned();
        let axes = [OriginDatum::Z, OriginDatum::X, OriginDatum::Y].map(GeomRef::Origin);
        for direction in own.chain(axes) {
            let Ok(along) = direction_of(&mut self.resolver(), &direction) else {
                continue;
            };
            if norm(cross(along, local)) <= PARALLEL {
                return Ok(SilhouetteStart {
                    component,
                    bodies,
                    direction,
                    flip: dot(along, local) < 0.0,
                });
            }
        }
        Err(NoSilhouette::NoDirection)
    }

    /// The component whose geometry an analysis' pull names; none for a
    /// fixed plane or axis and what no component has.
    fn pull_component(&self, draft: &DraftAnalysis) -> Option<ComponentUid> {
        match draft.pull.as_ref()? {
            GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } => self.body_component(*body),
            GeomRef::Datum(uid) | GeomRef::SketchCurves { sketch: uid, .. } => {
                self.feature(*uid).map(|f| f.component)
            }
            GeomRef::Origin(_) => {
                let path = draft
                    .occurrence
                    .as_ref()
                    .map_or(&[][..], |path| &path.0[..]);
                path_component(self.assembly(), ComponentUid::ROOT, path).ok()
            }
            _ => None,
        }
    }
}
