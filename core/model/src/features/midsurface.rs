// SPDX-License-Identifier: MIT
//! Midsurface (mitcad#2643): the mid-surface of a thin-walled solid as a
//! new surface body, for analysis meshes and sheet parts. The walls are
//! searched for as pairs of opposite faces (offsets of each other at a
//! constant distance, or planes at a small angle), or taken from the face
//! pairs picked; each gives the surface halfway between its faces, and the
//! patches are trimmed and joined where the walls meet. The faces are
//! `<feature>:mid(<face>)`. Each patch's wall thickness is kept with the
//! result (the `midsurface_patches` query). Faces the search finds no
//! opposite face for, and picked pairs that are no wall, are a warning
//! that paints them. The solid is not changed.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::exchange::BodyKind;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::topo::FaceName;

/// A face of the solid and the face opposite it across a wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FacePair {
    pub face: FaceName,
    pub opposite: FaceName,
}

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MidsurfaceDef<P = ParamId> {
    /// The thin-walled solid.
    pub body: BodyUid,
    /// The walls' face pairs; none: the walls are searched for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<FacePair>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> MidsurfaceDef<P> {
    pub const TYPE: &'static str = "midsurface";
    pub const BASE_NAME: &'static str = "Midsurface";

    map_params! {
        MidsurfaceDef {
            body: copy,
            pairs: clone,
            values: phantom,
        }
    }
}

impl FeatureInfo for MidsurfaceDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(
            &mut references,
            self.pairs.iter().flat_map(|p| [&p.face, &p.opposite]),
        );
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        for (i, pair) in self.pairs.iter().enumerate() {
            if pair.face == pair.opposite {
                return Err(crate::notice::placed(
                    "a face pair names the same face twice; pick the face opposite it",
                    NoticePlace::face(pair.face.to_string()),
                    format!("pair {} names face {} twice", i + 1, pair.face),
                ));
            }
            if self.pairs[..i].contains(pair) {
                return Err(crate::notice::placed(
                    "a face pair is listed more than once",
                    NoticePlace::face(pair.face.to_string()),
                    format!("pair {} is listed more than once", i + 1),
                ));
            }
            for face in [&pair.face, &pair.opposite] {
                for feature in face.features() {
                    ctx.feature(feature).map_err(|e| {
                        crate::notice::about_place(
                            NoticePlace::face(face.to_string()),
                            &e.to_string(),
                        )
                    })?;
                }
            }
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for MidsurfaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        if !matches!(ctx.kernel.body_kind(&shape), Ok(BodyKind::Solid)) {
            return Err(
                "Midsurface needs a solid body; the body picked is a surface body".to_owned(),
            );
        }
        let mut pairs = Vec::with_capacity(self.pairs.len());
        for pair in &self.pairs {
            let found = require_faces(
                ctx,
                self.body,
                &shape,
                &[pair.face.clone(), pair.opposite.clone()],
            )?;
            let mut found = found.into_iter();
            let face = found.next().unwrap_or_else(|| pair.face.clone());
            let opposite = found.next().unwrap_or_else(|| pair.opposite.clone());
            pairs.push((face, opposite));
        }
        let made = ctx
            .kernel
            .midsurface(ctx.uid, &shape, &pairs)
            .map_err(kernel_error)?;
        if !made.unmatched.is_empty() {
            let body = Some(self.body.to_string());
            let places: Vec<NoticePlace> = made
                .unmatched
                .iter()
                .map(|name| NoticePlace::Face {
                    body: body.clone(),
                    name: name.clone(),
                })
                .collect();
            if pairs.is_empty() {
                let count = places.len();
                let message = if count == 1 {
                    "a face of the body has no opposite face across a thin wall; the mid-surface leaves it out"
                        .to_owned()
                } else {
                    format!(
                        "{count} faces of the body have no opposite face across a thin wall; the mid-surface leaves them out"
                    )
                };
                ctx.warn_at(message, places);
            } else {
                let count = made.unmatched_pairs;
                let message = if count == 1 {
                    "a picked face pair is not the two opposite faces of a wall; the mid-surface leaves it out"
                        .to_owned()
                } else {
                    format!(
                        "{count} picked face pairs are not the two opposite faces of a wall; the mid-surface leaves them out"
                    )
                };
                ctx.warn_at(message, places);
            }
        }
        ctx.warn_notes(&made.shape);
        ctx.midsurface = made.patches;
        let mut output = FeatureOutput {
            tool: Some(made.shape.clone()),
            ..FeatureOutput::default()
        };
        output
            .changes
            .push(BodyChange::Set(ctx.new_body(), made.shape));
        Ok(output)
    }
}
