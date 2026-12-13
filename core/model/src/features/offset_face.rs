// SPDX-License-Identifier: MIT
//! Offset face: moves faces of one body along their normals (which Press
//! Pull on a face records). A positive distance moves out of the material;
//! the neighbouring faces extend or shorten along their own surfaces. The
//! faces keep their names. With `tangent_chain` (mitcad#2438) the faces
//! joined to a listed one through smooth edges move with it, as a replace
//! face's do; a definition without it (every one before) moves the listed
//! faces alone. With `carry_tangent` (mitcad#4531, which the `.f3d` import
//! sets) the faces joined smoothly to the listed ones that run along the
//! same direction move with them (a pocket's walls round its corners), and
//! the roundings across that direction beside them (along the pocket's rim
//! and at its foot) are made again at their own radius.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::{
    BodyChange, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    is_false,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::topo::FaceName;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetFaceDef<P = ParamId> {
    pub body: BodyUid,
    pub faces: Vec<FaceName>,
    pub distance: P,
    /// Also the faces tangent to the listed ones (mitcad#2438). Off when
    /// left out, so stored offsets keep their faces; the Offset Face and
    /// Press Pull panels write it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tangent_chain: bool,
    /// The faces joined smoothly to the listed ones that run along the
    /// same direction move with them, the roundings across that direction
    /// beside them made again at their radius (mitcad#4531). Off when left
    /// out; it goes before `tangent_chain` where both are on. The `.f3d`
    /// import writes it on.
    #[serde(default, skip_serializing_if = "is_false")]
    pub carry_tangent: bool,
}

impl<P> OffsetFaceDef<P> {
    pub const TYPE: &'static str = "offset_face";
    pub const BASE_NAME: &'static str = "OffsetFace";

    map_params! {
        OffsetFaceDef {
            body: copy,
            faces: clone,
            distance: param,
            tangent_chain: copy,
            carry_tangent: copy,
        }
    }
}

impl FeatureInfo for OffsetFaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "faces to offset")
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        if value(self.distance) == 0.0 {
            Err("the offset distance must not be zero".to_owned())
        } else {
            Ok(())
        }
    }
}

impl<K: Kernel> Evaluate<K> for OffsetFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let distance = ctx.param(self.distance)?;
        if distance == 0.0 || !distance.is_finite() {
            return Err(format!(
                "{} must not be zero",
                ctx.param_name(self.distance)
            ));
        }
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let moved = if self.carry_tangent {
            ctx.kernel
                .offset_faces_carrying_tangent(ctx.uid, &shape, &faces, distance)
        } else {
            ctx.kernel
                .offset_faces(ctx.uid, &shape, &faces, distance, self.tangent_chain)
        }
        .map_err(kernel_error)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, moved)],
            ..FeatureOutput::default()
        })
    }
}
