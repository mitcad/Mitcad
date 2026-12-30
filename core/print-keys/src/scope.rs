// SPDX-License-Identifier: MIT
//! Which of the Bambu Studio family's keys a slicer reads from an object,
//! not from its parts (mitcad#7492), and which it keeps once for the whole
//! project (mitcad#7496). A 3MF project gives an object's and a part's
//! values as text in `Metadata/model_settings.config`; each slicer keeps
//! the object's keys (`PrintObjectConfig`), the parts' (`PrintRegionConfig`)
//! and the project's (`PrintConfig`) in lists of its own, and drops an
//! object's or the project's on a part without a message.
//!
//! The keys of the map in the object's and the project's lists, read as interface facts from
//! `src/libslic3r/PrintConfig.hpp` and `PrintApply.cpp` of OrcaSlicer 2.5.5
//! (`3c88cf76`), Bambu Studio 02.09.02.65 (`7aff212e`) and QIDI Studio
//! 2.07.02.73 (`403b619d`). They differ: OrcaSlicer keeps the accelerations
//! and jerks per object, the other two once for the whole project.

use super::{B, Dialect, O, Q};

/// The slicers' keys by the dialects that read them from an object.
static OBJECT_KEYS: &[(u8, &[&str])] = &[
    (
        B | O | Q,
        &[
            "bridge_no_support",
            "brim_object_gap",
            "brim_type",
            "brim_width",
            "detect_narrow_internal_solid_infill",
            "elefant_foot_compensation",
            "enable_support",
            "enforce_support_layers",
            "flush_into_infill",
            "flush_into_objects",
            "flush_into_support",
            "interface_shells",
            "interlocking_beam_layer_count",
            "interlocking_beam_width",
            "interlocking_boundary_avoidance",
            "interlocking_depth",
            "interlocking_orientation",
            "layer_height",
            "line_width",
            "max_bridge_length",
            "min_bead_width",
            "min_feature_size",
            "mmu_segmented_region_interlocking_depth",
            "mmu_segmented_region_max_width",
            "precise_z_height",
            "raft_contact_distance",
            "raft_expansion",
            "raft_first_layer_density",
            "raft_first_layer_expansion",
            "raft_layers",
            "seam_position",
            "slice_closing_radius",
            "slicing_mode",
            "support_angle",
            "support_base_pattern",
            "support_base_pattern_spacing",
            "support_bottom_interface_spacing",
            "support_bottom_z_distance",
            "support_critical_regions_only",
            "support_expansion",
            "support_filament",
            "support_interface_bottom_layers",
            "support_interface_filament",
            "support_interface_loop_pattern",
            "support_interface_not_for_body",
            "support_interface_pattern",
            "support_interface_spacing",
            "support_interface_speed",
            "support_interface_top_layers",
            "support_ironing_flow",
            "support_ironing_pattern",
            "support_ironing_spacing",
            "support_line_width",
            "support_object_first_layer_gap",
            "support_object_xy_distance",
            "support_on_build_plate_only",
            "support_remove_small_overhang",
            "support_speed",
            "support_style",
            "support_threshold_angle",
            "support_top_z_distance",
            "support_type",
            "thick_bridges",
            "tree_support_branch_angle",
            "tree_support_branch_diameter",
            "tree_support_branch_diameter_angle",
            "tree_support_branch_distance",
            "tree_support_wall_count",
            "wall_distribution_count",
            "wall_generator",
            "wall_transition_angle",
            "wall_transition_filter_deviation",
            "wall_transition_length",
            "xy_contour_compensation",
            "xy_hole_compensation",
        ],
    ),
    (
        O,
        &[
            "bridge_acceleration",
            "brim_flow_ratio",
            "default_acceleration",
            "default_jerk",
            "gap_fill_target",
            "infill_jerk",
            "initial_layer_acceleration",
            "initial_layer_jerk",
            "inner_wall_acceleration",
            "inner_wall_jerk",
            "internal_solid_infill_acceleration",
            "make_overhang_printable_angle",
            "make_overhang_printable_hole_size",
            "outer_wall_acceleration",
            "outer_wall_jerk",
            "sparse_infill_acceleration",
            "staggered_inner_seams",
            "support_flow_ratio",
            "support_interface_flow_ratio",
            "support_ironing",
            "top_surface_acceleration",
            "top_surface_jerk",
            "travel_acceleration",
            "travel_jerk",
            "tree_support_angle_slow",
            "tree_support_tip_diameter",
            "tree_support_top_rate",
            "wall_maximum_deviation",
            "wall_maximum_resolution",
        ],
    ),
    (
        B | Q,
        &[
            "apply_scarf_seam_on_circles",
            "circle_compensation_manual_offset",
            "detect_floating_vertical_shell",
            "enable_circle_compensation",
            "enable_support_ironing",
            "internal_bridge_support_thickness",
            "only_one_wall_first_layer",
            "role_base_wipe_speed",
            "scarf_angle_threshold",
            "seam_gap",
            "seam_placement_away_from_overhangs",
            "support_ironing_direction",
            "support_ironing_inset",
            "support_ironing_speed",
            "top_area_threshold",
            "top_one_wall_type",
            "wipe_speed",
        ],
    ),
    (O | Q, &["interlocking_beam"]),
];

/// The keys a slicer keeps once for the whole project, by the dialects
/// that do (mitcad#7496): in `PrintConfig` or a class it derives from, in
/// neither `PrintObjectConfig` nor `PrintRegionConfig`. Without the bed
/// surface (`curr_bed_type`), which the export chooses by a rule of its
/// own. `spiral_mode` and `print_sequence` are here for a project without
/// print plates; a plate keeps its own.
static PROJECT_KEYS: &[(u8, &[&str])] = &[
    (
        B | O | Q,
        &[
            "accel_to_decel_enable",
            "accel_to_decel_factor",
            "bed_exclude_area",
            "draft_shield",
            "enable_arc_fitting",
            "enable_mixed_color_sublayer",
            "enable_prime_tower",
            "enable_tower_interface_features",
            "enable_wrapping_detection",
            "exclude_object",
            "flush_multiplier",
            "independent_support_layer_height",
            "initial_layer_infill_speed",
            "initial_layer_line_width",
            "initial_layer_print_height",
            "initial_layer_speed",
            "initial_layer_travel_acceleration",
            "max_travel_detour_distance",
            "nozzle_diameter",
            "ooze_prevention",
            "prime_tower_brim_width",
            "prime_tower_enable_framework",
            "prime_tower_flat_ironing",
            "prime_tower_infill_gap",
            "prime_tower_skip_points",
            "prime_tower_width",
            "print_sequence",
            "printable_area",
            "printable_height",
            "printer_model",
            "reduce_crossing_wall",
            "resolution",
            "skirt_distance",
            "skirt_height",
            "skirt_loops",
            "spiral_mode",
            "spiral_mode_max_xy_smoothing",
            "spiral_mode_smooth",
            "standby_temperature_delta",
            "timelapse_type",
            "travel_speed",
            "travel_speed_z",
            "wipe_tower_no_sparse_layers",
        ],
    ),
    (
        B | Q,
        &[
            "avoid_crossing_wall_includes_support",
            "default_acceleration",
            "default_jerk",
            "enable_order_independent_overlap_carving",
            "infill_jerk",
            "initial_layer_acceleration",
            "initial_layer_jerk",
            "inner_wall_acceleration",
            "inner_wall_jerk",
            "is_infill_first",
            "outer_wall_acceleration",
            "outer_wall_jerk",
            "prime_tower_extra_rib_length",
            "prime_tower_fillet_wall",
            "prime_tower_lift_height",
            "prime_tower_lift_speed",
            "prime_tower_max_speed",
            "prime_tower_rib_wall",
            "prime_tower_rib_width",
            "reduce_infill_retraction_mode",
            "skirt_per_object",
            "sparse_infill_acceleration",
            "top_surface_acceleration",
            "top_surface_jerk",
            "top_z_overrides_xy_distance",
            "travel_acceleration",
            "travel_jerk",
            "travel_short_distance_acceleration",
            "z_direction_outwall_speed_continuous",
        ],
    ),
    (
        O,
        &[
            "initial_layer_travel_speed",
            "min_skirt_length",
            "single_extruder_multi_material_priming",
            "skirt_speed",
            "slow_down_layers",
            "toolchange_ordering",
            "wipe_tower_bridging",
            "wipe_tower_cone_angle",
            "wipe_tower_extra_flow",
            "wipe_tower_extra_spacing",
            "wipe_tower_filament",
        ],
    ),
];

/// Whether `keys` has `dialect_key` for a dialect.
fn has(keys: &[(u8, &[&str])], dialect: Dialect, dialect_key: &str) -> bool {
    keys.iter()
        .any(|(dialects, keys)| dialects & dialect.bit() != 0 && keys.contains(&dialect_key))
}

impl Dialect {
    /// Whether the slicer reads its key `dialect_key` from an object of a
    /// 3MF project alone, for all its parts (mitcad#7492). False for a key
    /// of a part or of the whole project, and for the slicers outside the
    /// Bambu Studio family.
    pub fn per_object(self, dialect_key: &str) -> bool {
        has(OBJECT_KEYS, self, dialect_key)
    }

    /// Whether the slicer keeps one value of its key `dialect_key` for a
    /// whole 3MF project, and reads none from an object or a part
    /// (mitcad#7496). False for the bed surface, which has a rule of its
    /// own, and for the slicers outside the Bambu Studio family.
    pub fn per_project(self, dialect_key: &str) -> bool {
        has(PROJECT_KEYS, self, dialect_key)
    }
}
