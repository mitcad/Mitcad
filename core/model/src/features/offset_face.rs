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
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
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

/// The geometry's refusals of an offset of faces as a person reads them
/// (`offset_faces`, `move_faces`, `thickening_failure` and the cells of
/// `offset_across_seams` in `geometry/src/faceops.cpp`; Replace Face's
/// rebuild says the first too; the last, `kCarriedPast` of
/// `geometry/src/carried_past.hpp`, Move Face and Offset Face both say,
/// mitcad#6048, from every way they try and before the ways' own reasons,
/// each time in these words), listed here as whole messages so that each
/// is a template of the model's messages (mitcad#5729). The geometry is
/// C++, whose texts the template list is not made from: without these the
/// application matched only the part after a message's first colon to a
/// shorter template and showed the reporter's refusal half in Spanish,
/// half in English. The feature passes them on as the geometry words them;
/// a test checks that the geometry still says each of them.
pub const GEOMETRY_REFUSALS: [&str; 16] = [
    "the faces cannot be moved: the body rebuilt around them does not close up (the geometry kernel's offset leaves gaps between the body's faces)",
    "the neighbouring faces cannot follow the moved faces",
    "the neighbouring faces cannot follow the moved faces: a face of the body has a crease inside it (its surface is continuous only in position there), which the geometry kernel's offset does not take",
    "the faces cannot be moved by this distance: a moved face's normals cannot be computed everywhere",
    "the faces cannot be moved by this distance: a moved face's surface has a crease",
    "the faces cannot be moved by this distance: the moved faces meet partly smoothly and partly at an angle along an edge",
    "the faces cannot be moved by this distance: the moved faces' new positions cannot be extended or trimmed to meet each other",
    "the faces cannot be moved by this distance: the moved faces' new positions do not close up at this distance (a face narrower than the distance may vanish)",
    "a curved face would shrink to nothing: the distance is as large as its radius or larger",
    "the moved faces' new positions could not be cut into the body",
    "the moved faces' new positions could not be joined to the body",
    "the material between the moved faces and their new positions could not be removed from the body",
    "the material between the moved faces and their new positions could not be added to the body",
    "the faces around the moved faces cannot be extended or trimmed along their surfaces to meet their new positions",
    "the offset failed; moved that far, the face would lie beyond the end of the round face beside it, which cannot be extended to meet it there",
    "the moved faces would carry a face around them past the edge where it runs smoothly into the next face, instead of meeting that face",
];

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

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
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

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;
    use crate::test_support::joined_literals;

    /// Each refusal listed is still the geometry's (mitcad#5729): every part
    /// between its colons is a text of `faceops.cpp` or, for the refusal of
    /// a face carried past a smooth edge (mitcad#6048), of
    /// `carried_past.hpp`, so that the template matches the whole message
    /// the person is shown.
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let source = joined_literals(
            &[
                include_str!("../../../../geometry/src/faceops.cpp"),
                include_str!("../../../../geometry/src/carried_past.hpp"),
            ]
            .concat(),
        );
        for refusal in GEOMETRY_REFUSALS {
            for part in refusal.split(": ") {
                assert!(
                    source.contains(part),
                    "the geometry no longer says \"{part}\" (of \"{refusal}\")"
                );
            }
        }
    }
}
