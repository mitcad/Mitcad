// SPDX-License-Identifier: MIT
//! The document's CAM commands (`cam`) and the model's names they use.

// CAM setups, operations, machines and their toolpaths (mitcad#1013).
pub mod cam;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::model_cam::invalid;
#[allow(unused_imports)]
pub(crate) use mitcad_model::{Document, InsertOptions};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::values::ModelError;
