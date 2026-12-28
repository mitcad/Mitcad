// SPDX-License-Identifier: MIT
//! The model's lowest layer (mitcad#6408): mesh and point cloud tools, materials,
//! print profiles and libraries, stored tables and parameter tables, the tables
//! and profiles of gears, pulleys, shafts, threads, holes and bearings, and the
//! curvature comb. Nothing here knows a document or a feature. `mitcad-model`
//! re-exports every module at its old path (`mitcad_model::mesh_tools`, ...), so
//! its users name them as before.

pub mod accessibility;
#[cfg(test)]
mod accessibility_tests;
pub mod assembly_cut;
pub mod assembly_path;
#[cfg(test)]
mod assembly_path_tests;
pub mod curvature_comb;
pub mod dressup_record;
pub mod european_materials;
pub mod length_text;
/// Manufacturing Check's geometry (mitcad#7292).
pub mod manufacturing;
pub mod material;
pub mod material_dataset;
pub mod material_exchange;
pub mod material_machining;
pub mod material_rubber;
pub mod material_units;
#[cfg(test)]
mod material_values_tests;
pub mod measure_axes;
pub mod mesh_tools;
pub mod order_list;
pub mod overlap_extent;
pub mod parameter_forms;
pub mod parameter_groups;
pub mod parameters_csv;
pub mod point_cloud_files;
pub mod point_cloud_store;
pub mod point_cloud_tools;
pub mod print_analysis;
#[cfg(test)]
mod print_analysis_tests;
pub mod print_colour;
pub mod print_fits;
pub mod print_library;
pub mod print_profile;
pub mod print_purge;
pub mod sheet_side;
pub mod supplier_part;
pub mod supplier_shops;
pub mod surface_analysis;
#[cfg(test)]
mod surface_analysis_tests;
pub mod tables;
pub mod tables_csv;
pub mod thread_library;
pub mod thread_recognition;

#[allow(unused_imports)]
pub(crate) use mitcad_expr as expr;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::analysis;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::appearance;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::boundary;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::datum;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::ids;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::internal::fingerprint;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::internal::sha256;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::kernel;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::monitor;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::notice;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::parameters;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::parameters::ParamId;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::profile;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::properties;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::surface_quality;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::sweeps;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::topo;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::transform;
#[allow(unused_imports)]
pub(crate) use mitcad_print_keys as print_keys;
pub mod drawing;
pub mod exchange;
pub mod features;
pub mod file;
pub(crate) mod library {

    #[allow(unused_imports)]
    pub(crate) use crate::supplier_part::SupplierPart;
}
pub mod print_files;
pub mod sheet;
#[cfg(test)]
pub(crate) use mitcad_model_testkit as testing;
// Two bodies over a motion: where they collide and how close they come
// (mitcad#7238).
pub mod motion_search;
#[cfg(test)]
mod motion_search_tests;
