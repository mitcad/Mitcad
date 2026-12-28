// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::features` that lives in this crate.

pub mod bearing_sizes;
pub mod drives;
pub mod gear_profile;
pub mod hole_sizes;
pub mod pulley_profile;
pub mod thread_table;
pub mod tool_curves;

#[allow(unused_imports)]
pub(crate) use mitcad_model_base::occurrence::OccurrencePath;
pub mod cell_grid;
pub mod envelope;
pub mod kerf_cuts;
pub mod measured_parameter;
pub mod mesh_convert;
pub mod shaft_groove;
pub mod shaft_spline;
// Living Hinge (mitcad#7214).
pub mod living_hinge;
