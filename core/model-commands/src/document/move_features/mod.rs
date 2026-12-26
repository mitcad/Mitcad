// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::document::move_features` that lives in this crate.

#[path = "../move_destination.rs"]
pub mod destination;
pub use crate::document::move_features::destination::{MoveDestination, MovedDestination};

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::follow_paths::Follow;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::move_features::{
    MoveGroup, MovePlan, PlannedGroup, follow_cut_scopes, has_origins, set_component,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::{
    DocState, Document, invalid,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::values::ModelError;
