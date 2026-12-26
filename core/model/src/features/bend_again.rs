// SPDX-License-Identifier: MIT
//! Bend Again: bends a board that a Flatten Board laid flat back, with the
//! cuts made and the wood joined while it was flat.
//!
//! All bends close together to their Bend Boards' own Amounts, where the
//! board lies now. The Flatten Board kept the board on both sides of each
//! bend ([`pairs`]), and a Bend Again takes them from the first to the last:
//! a board nothing changed since is the very board that was flattened; one
//! that was changed is compared with the flat one, and only the wood gone or
//! added is bent, never the board anew, so that what was cut from the wood
//! the bend stretches stays cut. The pairs stay with the result, for the
//! next Flatten Board or Bend Board.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::bend_board::pairs::{self, Changed};
use super::board_state::{BoardShape, board_now, check_same_board};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BendAgainDef<P = ParamId> {
    /// The flattened board.
    pub body: BodyUid,
    /// The Flatten Board it undoes: the last switch of the board.
    pub flatten: FeatureUid,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> BendAgainDef<P> {
    pub const TYPE: &'static str = "bend_again";
    pub const BASE_NAME: &'static str = "BendAgain";

    map_params! {
        BendAgainDef {
            body: copy,
            flatten: copy,
            marker: phantom,
        }
    }
}

impl FeatureInfo for BendAgainDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.features.insert(self.flatten);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        let entry = ctx.feature(self.flatten)?;
        match &entry.def {
            FeatureDef::FlattenBoard(_) => Ok(()),
            _ => Err(format!(
                "{} ({}) is not a Flatten Board feature",
                entry.name, entry.uid
            )),
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        // Not stored: the boards of the bends it closes are not.
        false
    }
}

impl<K: Kernel> Evaluate<K> for BendAgainDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let body = self.body;
        let shape = ctx.surface_body(body)?;
        ctx.needs_flatten_board(self.flatten)?;
        let label = ctx
            .body_label(body)
            .unwrap_or_else(|| "the board".to_owned());
        let steps = ctx.board_steps(body);
        let now = board_now(&steps);
        // (A copy of the flat board goes on with the original's switch.)
        let flattened = steps.iter().find(|step| step.uid == self.flatten);
        let flattened = match flattened {
            Some(step)
                if now.shape == Some(BoardShape::Flat) && now.last_switch == Some(step.uid) =>
            {
                step.at
            }
            _ => {
                let name = ctx.feature_name(self.flatten);
                return Err(format!("{label} is not flattened by {name}"));
            }
        };
        let changes = ctx.board_changes(body, &steps);
        check_same_board(&label, &steps, &changes)?;
        let unchanged = changes.iter().all(|change| change.at < flattened);
        let (kept, _) = pairs::before(ctx, body, &steps)?;
        let changed = Changed {
            board: &label,
            by: &changes,
            carried: Some(flattened),
        };
        let pairs = pairs::bend_all_again(ctx, kept, shape, unchanged, &changed)?;
        let bent = pairs
            .pairs
            .last()
            .map(|pair| pair.bent.clone())
            .ok_or("the board before it was flattened is not known")?;
        ctx.board_pairs = Some(pairs);
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, bent)],
            ..FeatureOutput::default()
        })
    }
}
