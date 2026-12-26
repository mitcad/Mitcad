// SPDX-License-Identifier: MIT
//! Move to User Parameters of any model parameter (mitcad#4788, GitHub
//! mitcad/Mitcad#1640; `reference/parameters.md` "Move to User Parameters").
//!
//! A model parameter is a feature's: the feature owns it, and its slot (or
//! a sketch's dimension) refers to it by id. Moving it to the user
//! parameters only ends the ownership: the parameter keeps its name,
//! expression, value, limits, comment and every use, and the slot or the
//! dimension goes on using it, now by its name as a user parameter. A sketch
//! dimension's own parameter moved by `sketch.set_dimension` with its bare
//! name (mitcad#1535) ends up the same way.
//!
//! Only a parameter that one value uses moves: one used by another slot of
//! its feature, or by another feature's value as well, is refused in words,
//! as is a user parameter and a measured value (a driven dimension's, a
//! bound length's, a measured parameter's). Several parameters move in one
//! undo step, or none of them.

use super::{DocState, Document, ModelError, invalid};
use crate::expr::ParamKind;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
#[allow(unused_imports)]
use crate::ops::*;
use crate::parameters::{ParamId, ParameterError};

/// A model parameter moved to the user parameters: its name, the feature
/// that owned it (None for a model parameter no feature owned) with its
/// name, and the slot of that feature that uses it (empty when none does).
#[derive(Debug, Clone, PartialEq)]
pub struct MovedParameter {
    pub name: String,
    pub feature: Option<FeatureUid>,
    pub feature_name: String,
    pub slot: String,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ParameterMovesCommands<K: Kernel> {
    /// Moves model parameters to the user parameters, in one undo step
    /// (`Move depth to User Parameters`, `Move 2 Parameters to User
    /// Parameters`) that recomputes nothing: no value changes. Refused,
    /// with nothing moved, for an unknown name, a user parameter, a
    /// measured value, or a parameter more than one value uses.
    fn move_to_user_parameters(
        &mut self,
        names: &[String],
    ) -> Result<Vec<MovedParameter>, ModelError>;
}

impl<K: Kernel> ParameterMovesCommands<K> for Document<K> {
    fn move_to_user_parameters(
        &mut self,
        names: &[String],
    ) -> Result<Vec<MovedParameter>, ModelError> {
        if names.is_empty() {
            return Err(invalid("no parameter given to move to User Parameters"));
        }
        let mut moves: Vec<(ParamId, MovedParameter)> = Vec::new();
        for name in names {
            let id = self.param_id(name)?;
            if moves.iter().any(|(moved, _)| *moved == id) {
                continue;
            }
            moves.push((id, self.state.user_parameter_move(id)?));
        }
        let label = match moves.as_slice() {
            [(_, one)] => format!("Move {} to User Parameters", one.name),
            _ => format!("Move {} Parameters to User Parameters", moves.len()),
        };
        self.apply_with(|state| {
            for (id, _) in &moves {
                state.parameters.set_owner(*id, None);
            }
            Ok((label, moves.into_iter().map(|(_, m)| m).collect(), false))
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait ParameterMovesStateOps {
    /// What moving model parameter `id` to the user parameters moves, or
    /// why it is refused.
    fn user_parameter_move(&self, id: ParamId) -> Result<MovedParameter, ModelError>;
}

impl ParameterMovesStateOps for DocState {
    fn user_parameter_move(&self, id: ParamId) -> Result<MovedParameter, ModelError> {
        let name = self.parameters.name(id);
        let kind = self.parameters.get(id).map(|p| p.kind());
        match kind {
            Some(ParamKind::User) => {
                return Err(invalid(format!("{name} is a user parameter already")));
            }
            Some(ParamKind::Reference) => {
                return Err(invalid(format!(
                    "{name} is a value the design measures, not one it is given: only a value \
                     that is set can be a user parameter"
                )));
            }
            Some(ParamKind::Linked) => {
                return Err(ParameterError::Linked(name).into());
            }
            _ => {}
        }
        let Some(owner) = self.parameters.owner(id) else {
            return Ok(MovedParameter {
                name,
                feature: None,
                feature_name: String::new(),
                slot: String::new(),
            });
        };
        let feature_name = self
            .entry(owner)
            .map(|entry| entry.name.clone())
            .unwrap_or_default();
        // The values that use it: the owner's slots, and the other features.
        let mut slots = Vec::new();
        if let Some(entry) = self.entry(owner) {
            let _ = entry.def.map_params(&mut |slot, p: &ParamId| {
                if *p == id {
                    slots.push(slot.to_owned());
                }
                Ok::<_, ()>(())
            });
        }
        // In words for a person: the features by name, with how many of
        // their values use it when more than one does (a sketch's slots are
        // its dimensions' ids).
        let mut uses: Vec<(String, usize)> = Vec::new();
        if !slots.is_empty() {
            uses.push((feature_name.clone(), slots.len()));
        }
        for other in self.features.iter().filter(|f| f.uid != owner) {
            let count = other.def.params().iter().filter(|p| **p == id).count();
            if count > 0 {
                uses.push((other.name.clone(), count));
            }
        }
        if uses.iter().map(|(_, count)| count).sum::<usize>() > 1 {
            let words: Vec<String> = uses
                .iter()
                .map(|(feature, count)| match count {
                    1 => feature.clone(),
                    n => format!("{feature}: {n} values"),
                })
                .collect();
            return Err(invalid(format!(
                "{name} is used by more than one value ({}): only a parameter that one value \
                 uses moves to User Parameters",
                words.join("; ")
            )));
        }
        Ok(MovedParameter {
            name,
            feature: Some(owner),
            feature_name,
            slot: slots.into_iter().next().unwrap_or_default(),
        })
    }
}
