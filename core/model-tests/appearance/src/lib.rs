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
