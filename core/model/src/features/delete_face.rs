// SPDX-License-Identifier: MIT
//! Delete face: removes faces of one body and heals it by extending the
//! neighbouring faces until they close the gap. It fails when they cannot
//! (two opposite sides of a box). The other faces keep their names.
//!
//! Where the faces around lie on the same surfaces as the deleted ones (the
//! pieces of a face split by a sketch, mitcad#3795), they close over them
//! and the body keeps its shape: only the edges between them go. That is
//! the delete done right, but nothing seems to change, so the panel says so
//! (a remark, [`CLOSED_OVER`]).

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::topo::FaceName;

/// What the panel points out when the faces around close over the deleted
/// faces on the same surfaces, so that the body's shape stays as it was
/// (mitcad#3795: a region of a face split by a sketch deleted, the sketch
/// still drawn there).
pub const CLOSED_OVER: &str = "The faces around lie on the same surfaces as the deleted faces and close over them, so the body's shape is unchanged: only the edges around the deleted faces are gone.";

/// A point of a deleted face this near (mm) the healed body's faces lies on
/// them: within it the kernel measures the distance to that face
/// ([`Kernel::boundary_distances`]).
const ON_BOUNDARY: f64 = 1e-5;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteFaceDef<P = ParamId> {
    pub body: BodyUid,
    pub faces: Vec<FaceName>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> DeleteFaceDef<P> {
    pub const TYPE: &'static str = "delete_face";
    pub const BASE_NAME: &'static str = "DeleteFace";

    map_params! {
        DeleteFaceDef {
            body: copy,
            faces: clone,
            values: phantom,
        }
    }
}

impl FeatureInfo for DeleteFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "faces to delete")
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for DeleteFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let healed = ctx
            .kernel
            .delete_faces(ctx.uid, &shape, &faces)
            .map_err(kernel_error)?;
        if closed_over(ctx.kernel, &shape, &healed, &faces) {
            ctx.remark(CLOSED_OVER, Vec::new());
        }
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, healed)],
            ..FeatureOutput::default()
        })
    }
}

/// Whether the healed body still has every deleted face's region on its
/// faces (mitcad#3795): the points the kernel spreads inside each deleted
/// face (every face a name stands for, the pieces of a split face too) all
/// lie on the healed body's boundary, so the faces around continue over
/// them on the same surfaces. A deleted face that took material with it
/// (a rounding, a pocket's wall) leaves its points inside the material or
/// outside it. A kernel that cannot list the points or measure them, or a
/// face without points (too thin for the kernel's grid), says no.
fn closed_over<K: Kernel>(
    kernel: &K,
    body: &K::Shape,
    healed: &K::Shape,
    faces: &[FaceName],
) -> bool {
    let Ok(inside) = kernel.face_points(body) else {
        return false;
    };
    let mut found = vec![false; faces.len()];
    let mut points = Vec::new();
    for face in inside {
        let Ok(name) = face.name.parse::<FaceName>() else {
            continue;
        };
        let mut deleted = false;
        for (seen, reference) in found.iter_mut().zip(faces) {
            if name.matches(reference) {
                *seen = true;
                deleted = true;
            }
        }
        if deleted {
            if face.points.is_empty() {
                return false;
            }
            points.extend(face.points);
        }
    }
    if points.is_empty() || found.contains(&false) {
        return false;
    }
    kernel
        .boundary_distances(healed, &points)
        .is_ok_and(|distances| {
            distances.len() == points.len() && distances.iter().all(|d| *d <= ON_BOUNDARY)
        })
}
