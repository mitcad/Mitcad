// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::features::mesh_convert` that lives in this crate.

pub mod faceted;
pub mod faceted_detail;
pub mod outline;
pub mod validity;

#[allow(unused_imports)]
pub(crate) use crate::features::mesh_convert::faceted::MAX_TRIANGLES;
