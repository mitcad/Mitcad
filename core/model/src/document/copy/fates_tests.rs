// SPDX-License-Identifier: MIT
//! What a copied component does with every field of the design's state
//! (mitcad#6935): copied, left behind on purpose, or nothing of a
//! component. A new field of [`DocState`] belongs in one of the lists, and
//! one that is copied in `copy_component_sharing` (`copy.rs`, `kept.rs`)
//! and its tests (`copy_keeps_6935_tests.rs`); one left behind on purpose is
//! named in the reference ("Inserting a design file") and the user guide.

use std::collections::BTreeSet;

use crate::document::DocState;

/// What the copied features, components and bodies have of these fields
/// comes along.
const COPIED: &[&str] = &[
    "parameters",
    "features",
    "body_names",
    "body_attributes",
    "assembly",
    "feature_visibility",
    "datum_display_sizes",
    "datum_display_offsets",
    "datum_screen_sizes",
    // The components' Browser folders' eyes.
    "display",
    "groups",
    "appearances",
    "tables",
    "flat_patterns",
    "library_sources",
    "split_pieces",
    "properties",
    "materials",
    "component_materials",
    "component_appearances",
    // Those the copied materials name.
    "print_profiles",
    "annotations",
    "drawings",
    "image_references",
    "bindings",
    "sketch_blocks",
    "decals",
    "construction_sets",
    // As the rows of the copy's bill of materials.
    "purchased_items",
    "name_formulas",
    "feature_appearances",
    "mass_overrides",
    // As the copied components' own, where this design has another
    // (mitcad#7119).
    "join_tolerance",
    // The components' blocks, with the parameters and tables they read.
    "flow",
    // The components' blocks: the design's own is its copy's, where that
    // stands for the whole design.
    "drivers",
    // Those of two copied bodies.
    "accepted_overlaps",
    // The copied components' pages (the To-dos pages stay with "comments")
    // and Named Places.
    "notebook",
    "feature_folders",
    // Of the copied components' folders.
    "folder_order",
    // Those of the copied components with options that do not build
    // (mitcad#7978).
    "built_parts",
];

/// What stays with the design it was made in.
const LEFT_BEHIND: &[&str] = &[
    "named_views",
    "parameter_forms",
    "analyses",
    "render",
    "configurations",
    "import_notes",
    "acknowledged_warnings",
    // What the copy's own evaluations find again.
    "found_edges",
    "edge_places",
    "motion_studies",
    "contact_sets",
    "purge_volumes",
    // (Those written on a copied page come with it.)
    "comments",
    "print_plates",
    "filament_changes",
    "nozzle_assignments",
    "gravity",
    "cam",
    "symbols",
    "parameter_groups",
    "selection_sets",
    "point_clouds",
    "explode_views",
    "drawing_book",
    "simulation",
    "property_forms",
    "assembly_positions",
    "library_looks",
    "display_states",
    "design_instructions",
    "export_on_save",
    "linked_parameters",
    // What a copied link has beyond its file is read again by the next
    // Update All Links (mitcad#8165).
    "linked_through",
    // When components were made and copied: the operation that brings the
    // copy has its own entry (mitcad#6671).
    "timeline_entries",
];

/// The state's own bookkeeping and how the design shows values.
const NOT_OF_A_COMPONENT: &[&str] = &[
    "marker",
    "next_uid",
    "hybrid_assembly",
    "masking_stand_ins",
    "annotation_text_height",
    "feature_index",
    "next_comment",
    "next_attachment",
    "physical_decimals",
    "length_display",
    "sketch_length_decimals",
    "sketch_length_trim",
    "sketch_angle_decimals",
    "sketch_angle_trim",
    "thousands_separator",
];

/// The names of the state's fields, from its derived `Debug` text: those
/// one level in.
fn fields() -> BTreeSet<String> {
    format!("{:#?}", DocState::default())
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| !line.starts_with([' ', '}', ']', ')']))
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[test]
fn a_copy_has_a_fate_for_every_field_of_the_state() {
    let fields = fields();
    assert!(fields.contains("features"), "{fields:?}");
    let mut listed = BTreeSet::new();
    for name in [COPIED, LEFT_BEHIND, NOT_OF_A_COMPONENT].concat() {
        assert!(listed.insert(name.to_owned()), "{name} is listed twice");
    }
    let missing: Vec<&String> = fields.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "{missing:?}: does a copied component bring it (copy it in copy.rs or kept.rs), does it \
         stay behind on purpose (say it in the reference and the user guide), or is it nothing of \
         a component? Add it to one of the lists here"
    );
    let gone: Vec<&String> = listed.difference(&fields).collect();
    assert!(gone.is_empty(), "{gone:?}: no longer fields of DocState");
}
