// SPDX-License-Identifier: MIT
//! Flatten Board: lays a board that Bend Boards bent flat again, with the
//! cuts made and the wood joined while it was bent.
//!
//! All bends in effect open together ([`super::board_state`]). Each Bend
//! Board kept the board on both sides of its bend, and a Flatten Board
//! takes them from the last to the first ([`pairs`]), where the board lies
//! now: a board nothing changed since is the very board it was before the
//! bend; one that was changed is compared with the bent one, and the wood
//! gone or added goes back with the piece it lies in. So a hole drilled
//! through a bend is on the flat board what bending turns into that hole.
//! The pairs stay with the result, the bent board as it was flattened among
//! them.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::bend_board::pairs;
use super::board_state::{BoardShape, FromBent, board_now, no_longer};
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlattenBoardDef<P = ParamId> {
    /// A board that one or more Bend Boards bent.
    pub body: BodyUid,
    #[serde(skip)]
    pub marker: PhantomData<P>,
}

impl<P> FlattenBoardDef<P> {
    pub const TYPE: &'static str = "flatten_board";
    pub const BASE_NAME: &'static str = "FlattenBoard";

    map_params! {
        FlattenBoardDef {
            body: copy,
            marker: phantom,
        }
    }
}

impl FeatureInfo for FlattenBoardDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body).map(|_| ())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        // Not stored: the boards of the bends it opens are not.
        false
    }
}

impl<K: Kernel> Evaluate<K> for FlattenBoardDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let body = self.body;
        let shape = ctx.surface_body(body)?;
        let label = ctx
            .body_label(body)
            .unwrap_or_else(|| "the board".to_owned());
        // Also one that was bent again since: only its own bends would open.
        match ctx.came_from_bent(body) {
            Some(FromBent::Piece) => {
                return Err(format!(
                    "{label} was split off a bent board and cannot be switched: copy the \
                     board with Move/Copy and cut each copy instead"
                ));
            }
            Some(FromBent::Image(bend)) => return Err(no_longer(&label, &bend)),
            None => {}
        }
        let steps = ctx.board_steps(body);
        match board_now(&steps).shape {
            Some(BoardShape::Bent) => {}
            Some(BoardShape::Flat) => return Err(format!("{label} is already flat")),
            None => return Err(format!("{label} is not bent by a Bend Board")),
        }
        let changes = ctx.board_changes(body, &steps);
        let pairs = pairs::flattened(ctx, body, &label, &steps, &changes, shape)?;
        let flat = pairs
            .pairs
            .first()
            .map(|pair| pair.flat.clone())
            .ok_or("the board before its bend is not known")?;
        ctx.board_pairs = Some(pairs);
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(body, flat)],
            ..FeatureOutput::default()
        })
    }
}
