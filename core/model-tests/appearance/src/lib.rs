// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777):
//! Appearances, texture maps, render settings, mesh export, typed
//! properties and materials, and bindings of appearances, materials,
//! suppression and visibility to expressions (mitcad#800).
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod appearance_tests;
mod binding_tests;
mod copy_binding_tests;
mod made_from_3103_tests;
mod made_from_3158_tests;
mod material_properties_tests;
mod material_tests;
mod mesh_export_tests;
mod properties_tests;
mod render_settings_tests;
mod render_shots_tests;
mod texture_map_tests;
// Property forms: named, reusable fields that fill in typed properties
// (mitcad#3247).
mod property_forms_tests;
// A texture's tint that multiplies its base colour image (mitcad#3712).
mod texture_tint_3712_tests;
// A texture's images set one by one, a displacement map with its amount
// (mitcad#4093).
mod texture_maps_4093_tests;
// Texture sets fetched for library appearances, embedded in the design
// (mitcad#4092).
mod library_textures_4092_tests;
// The appearances query with ids: only those (mitcad#4367).
mod appearances_ids_4367_tests;
// Optimize Design: the unused resources listed with their sizes and
// removed in one undo step (mitcad#5143).
mod unused_resources_5143_tests;
// One use finder for library looks' sets in the save and Optimize Design
// (mitcad#5156).
mod library_texture_uses_5156_tests;
// The default material's look with suppressed, failed and rolled-back
// features (mitcad#5692).
mod default_look_timeline_5692_tests;
// Appearances that follow a feature's faces (mitcad#5754).
mod feature_appearance_5754_tests;
// Their faces keep the look through Discard History (mitcad#5800).
mod feature_appearance_discard_5800_tests;
// Combine's Keep Appearances: the faces a tool leaves keep its look
// (mitcad#5759).
mod combine_keep_appearances_5759_tests;
// Keep Appearances beside appearances that follow a feature's faces
// (mitcad#5876).
mod combine_keep_appearances_5876_tests;
// Keep Appearances of Split Body, Boundary Fill, Stitch, Replace Face and
// an extrusion's join of several bodies (mitcad#5763).
mod keep_appearances_tools_5763_tests;
// Keep Appearances of the joins of the other operation features
// (mitcad#5765).
mod keep_appearances_joins_5765_tests;
// A material's look is used only while a body shows it (mitcad#6411).
mod material_looks_6411_tests;
// A deleted feature's own parameter that only its own bindings use goes
// with it (mitcad#6713).
mod own_binding_params_6713_tests;
// Paste New of a component made from bodies keeps its default material,
// that one's appearance and its color (mitcad#6740).
mod pasted_component_material_6740_tests;
// Copied components' properties and the parameters they refer to
// (mitcad#6735).
mod copied_properties_6735_tests;
// The material new designs start with (mitcad#6570).
mod start_material_6570_tests;
// What a material cuts like and its own cutting numbers (mitcad#7215).
mod material_machining_7215_tests;
// The standard finishes of the library's metals (mitcad#8222).
mod metal_finishes_8222_tests;
