// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::drawing` that lives in this crate.

pub mod custom_table_def;
pub mod edge_break_def;
pub mod hatch_def;
pub mod tables_def;
pub mod text_style;

#[allow(unused_imports)]
pub(crate) use mitcad_model_base::drawing_view::P2;
