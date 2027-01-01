// SPDX-License-Identifier: MIT
//! Items other Mitcad crates use; not part of this crate's API.
//!
//! The JSON api (`mitcad-model-api`), BUILD planning
//! (`mitcad-model-build`), drawings (`mitcad-model-drawing`), the design
//! comparison (`mitcad-model-diff`) and the model's test crates were split
//! out of this crate (mitcad#777). What they need of its insides is
//! re-exported here, one module per module of the model it comes from
//! (mitcad#811), so that the crate root and its documented modules show
//! the model's API alone.

// The model base's own internal items: Base64, fingerprints, SHA-256 and
// the helpers of its modules.
pub use mitcad_model_base::internal::*;

/// BUILD's vector helpers, what BUILD reads of a placed part and how it
/// reads a command's value.
pub mod build {
    pub use crate::build::geometry::*;
    pub use crate::build::part_info::{
        PartInfo, TypedSection, chosen_standard, designation, has_text_options, part_number,
        part_option_values, part_row, part_values, typed_section,
    };
    pub use crate::build::{round, value_in};
}

/// The angular tolerance of assembly constraints.
pub mod constraints {
    pub use crate::constraints::ANGULAR;
}

/// The contact pairs of a motion study.
pub mod contact {
    pub use crate::contact::ContactPairs;
}

/// The document's helpers and the types of its methods the api reads.
pub mod document {
    #[cfg(any(test, feature = "testing"))]
    pub use crate::document::ResultVersions;
    pub use crate::document::{
        Carried, DEFAULT_DRAFT_ANGLE, DocResolver, FrameAt, MaterialWrite, MovedOccurrence,
        ReparentPlan, check_draft_angle, check_minimum_wall, check_overhang_angle, feature_level,
        feature_notices, feature_notices_placed, library_kind, normalized_color, noted_message,
        noted_status, print_material, purge_defaults_json, status_message, status_text,
        with_warnings, writable_library,
    };
    // Remarks (mitcad#1914).
    pub use crate::document::remark_notices;
    // Minimum Radius (mitcad#2518).
    pub use crate::document::check_min_radius_limit;
    // Draft Analysis' refinement (mitcad#6673).
    pub use crate::document::check_draft_refinement;
}

/// The drawing definitions' sizes and checks, and a date from days.
pub mod drawing {
    pub use crate::drawing::annotate_def::{DIMENSION_TEXT, check_height};
    pub use crate::drawing::civil_from_days;
    pub use crate::drawing::template_def::REVISION_ROW;
}

/// Data exchange: the sketch drawing of the DXF export and USDZ colours.
pub mod exchange {
    pub use crate::exchange::sketch_drawing;
    pub use crate::exchange::usdz::linear;
}

/// Features' helpers: derived parts, regions, found faces, mesh bodies.
pub mod features {
    pub use crate::features::bound_length::measure_to as measure_bound_length;
    // The plane an end is cut to (mitcad#8196).
    pub use crate::features::bound_length::target_plane;
    pub use crate::features::derived_part::{
        Evaluated, configured, end_plane, end_tool, evaluate_source, turned_end_plane,
    };
    #[cfg(any(test, feature = "testing"))]
    pub use crate::features::extrude::selected_regions;
    pub use crate::features::geom_ref::Resolver;
    pub use crate::features::renamed::{Cause, Lost, find_face, with_edge_suggestions};
    pub use crate::features::slot_label;
    pub use crate::features::surface_bodies::is_mesh;
    pub use crate::features::thread::CREST_ON_FACE;
}

/// A design file's state read alone.
pub mod file {
    pub use crate::file::load_state;
}

/// Joint frames, occurrence paths and the joints' state.
pub mod joints {
    pub use crate::joints::{
        ActiveJoint, JointsState, MotionSpec, alignment, apply_override, find_path_from, frame,
        frame_parts, limit_values, origin_frame, path_component, referenced_occurrences,
    };
    // A planar face's longest straight edge (mitcad#2000).
    pub use crate::joints::face_edge_axis;
    // Overrides relative to the plane or face (mitcad#2286).
    pub use crate::joints::{absolute_override, relative_form, relative_override};
    // Directions of origins on points (mitcad#3185).
    pub use crate::joints::{aimed, direction_frame, joint_origin_frame};
    // Offsets along all three axes (mitcad#4298).
    pub use crate::joints::shifted_alignment;
}

/// Links to other components' geometry.
pub mod links {
    pub use crate::links::{OccurrenceLinkExt, first_path, link_for};
}

/// The active motion links.
pub mod motion_links {
    pub use crate::motion_links::ActiveLink;
}

/// The print analysis' cache.
pub mod print_analysis {
    pub use crate::print_analysis::PrintCache;
}

/// Slicer settings files: colours and per-filament keys.
pub mod print_files {
    pub use crate::print_files::hex_rgb;
    pub use crate::print_files::source::per_filament_keys;
}

/// Printed fits: the parameters they add and their table.
pub mod print_fits {
    pub use crate::print_fits::{evaluation_parameters, json};
}

/// The recompute's cache and results.
pub mod recompute {
    pub use crate::recompute::{
        Cache, CacheStats, CacheUsage, Change, FeatureResult, Flag, Output, Read, Recomputed,
        Versioned,
    };
}

/// Value inputs' texts (mitcad#6184): `name = value` taken apart.
pub mod values {
    pub use mitcad_model_base::internal::values::split_named;
}

/// What the CAM crate (`mitcad-model-cam`, mitcad#6409) reads of the model's
/// insides.
pub mod model_cam {
    pub use crate::cam::part_table::{pack, unpack};
    pub use crate::document::invalid;
    pub use crate::file::project::write_atomically;
    pub use crate::file::{load_state_at, single_file};
}

pub mod for_model_commands {
    // The model's own items that `mitcad_model_commands` reads (tools/model-commands-move/move.py).
    pub mod assembly {
        pub use crate::assembly::{Assembly, inverse};
    }
    pub mod build {
        pub mod geometry {
            pub use crate::build::geometry::parts;
        }
        pub mod meta {
            pub use crate::build::meta::BuildMeta;
        }
    }
    pub mod def_json {
        pub use crate::def_json::{
            PARAM, Place, body_beside, edit_def, path_field, read_references, to_json,
            walk_references,
        };
    }
    pub mod document {
        pub use crate::document::{
            Added, DocState, Document, PreviewReport, Projecting, ProjectionTarget, PushGroup,
            display_names, invalid, push_group, same_placement,
        };
        pub mod annotations {
            pub use crate::document::annotations::Annotation;
        }
        pub mod assembly_projection_cycles {
            pub use crate::document::assembly_projection_cycles::{Designs, made_from};
        }
        pub mod bodies {
            pub use crate::document::bodies::BodyAttributes;
        }
        pub mod bom {
            pub use crate::document::bom::BomNeed;
        }
        pub mod components {
            pub use crate::document::components::{
                InsertOptions, InstanceView, followed_link, is_default_body_name, link_root,
                normalized, recorded_link_path, relative_path, resolve_path,
            };
        }
        pub mod configuration_tables {
            pub use crate::document::configuration_tables::add_new_parameters;
        }
        pub mod copy {
            pub use crate::document::copy::{
                CopySource, Ids, TopologyCopy, copy_def, keep_measurement_sides,
            };
            pub mod beside {
                pub use crate::document::copy::beside::Standing;
            }
        }
        pub mod follow_paths {
            pub use crate::document::follow_paths::Follow;
        }
        pub mod image_references {
            pub use crate::document::image_references::EmbeddedImage;
        }
        pub mod kept_placements {
            pub use crate::document::kept_placements::{KeptPlacement, StandIns};
        }
        pub mod library_items {
            pub use crate::document::library_items::{
                FileWrite, MaterialWrite, free_name, library_folder, library_item, with_warnings,
            };
        }
        pub mod library_parts {
            pub use crate::document::library_parts::PartsListRow;
        }
        pub mod link_copies {
            pub use crate::document::link_copies::{LinkedCopies, designs_to_bring};
        }
        pub mod mass_overrides {
            pub use crate::document::mass_overrides::{MassOverride, overridden_properties};
        }
        pub mod materials {
            pub use crate::document::materials::MaterialSource;
        }
        pub mod made_names {
            pub use crate::document::made_names::MadeNames;
        }
        pub mod mesh_convert {
            pub use crate::document::mesh_convert::hidden_mesh;
        }
        pub mod move_features {
            pub use crate::document::move_features::{
                MoveGroup, MovePlan, PlannedGroup, follow_cut_scopes, has_origins, set_component,
            };
        }
        pub mod point_clouds {
            pub use crate::document::point_clouds::{
                CloudData, CloudInsert, CloudSource, PointCloud, rigid_inverse,
            };
        }
        pub mod print_import {
            pub use crate::document::print_import::IMPORT_ORIGIN;
        }
        pub mod properties {
            pub use crate::document::properties::PART_NUMBER_KEY;
        }
        pub mod save_component {
            pub use crate::document::save_component::{
                CameIn, Renames, edit_def, occurrence_path, relink, subtree,
            };
        }
        pub mod setback_refusal {
            pub use crate::document::setback_refusal::{lists_setbacks, refuse_failed_setbacks};
        }
        pub mod taken_in {
            pub use crate::document::taken_in::TakenBody;
        }
    }
    pub mod exchange {
        pub use crate::exchange::{BaseInput, body_failure, invalid, kernel_error, unique_name};
    }
    pub mod features {
        pub use crate::features::{FeatureDef, FeatureEntry, FeatureInfo, Opening};
        pub mod base {
            pub use crate::features::base::{BaseBody, BaseDef, Brep};
        }
        pub mod cage {
            pub use crate::features::cage::ControlCage;
        }
        pub mod coil {
            pub use crate::features::coil::is_unsure_name;
        }
        pub mod component_pattern {
            pub use crate::features::component_pattern::{ReleasedCopy, is_released, released_mut};
        }
        pub mod construction {
            pub use crate::features::construction::datum_kind;
            pub mod plane {
                pub use crate::features::construction::plane::{ConstructionPlaneDef, PlaneRebase};
            }
        }
        pub mod derived_part {
            pub use crate::features::derived_part::{
                Tilt, bounds_of, end_faces, end_plane, evaluate_source, evaluate_source_modeled,
            };
        }
        pub mod extrude {
            pub use crate::features::extrude::{
                Extent, ExtrudeDef, Operation, ProfileRef, Side, Start,
            };
        }
        pub mod extrude_scope {
            pub use crate::features::extrude_scope::{
                BodyTarget, ComponentMove, ComponentTarget, CutBody, CutScope, MachinedFrame,
                TargetScope,
            };
        }
        pub mod feature_links {
            pub use crate::features::feature_links::{
                FeatureLink, FeatureLinkMut, LinkKey, LinkPlaceMut,
            };
        }
        pub mod form {
            pub use crate::features::form::FormDef;
        }
        pub mod geom_ref {
            pub use crate::features::geom_ref::{GeomRef, Want, parse_mount};
        }
        pub mod joint {
            pub use crate::features::joint::mount_of;
        }
        pub mod kerf_cuts {
            pub use crate::features::kerf_cuts::KerfCutsOutput;
        }
        pub mod moves {
            pub use crate::features::moves::{MoveDef, MoveSpec};
        }
        pub mod occurrence {
            pub use crate::features::occurrence::ComponentFromBodiesDef;
        }
        pub mod path {
            pub use crate::features::path::samples;
        }
        pub mod pattern {
            pub use crate::features::pattern::PatternObjects;
        }
        pub mod reference_geometry {
            pub use crate::features::reference_geometry::{
                detached_def, linked_def, reference_detached,
            };
        }
        pub mod remove_body {
            pub use crate::features::remove_body::RemoveBodyDef;
        }
        pub mod sheet_contour_flange {
            pub use crate::features::sheet_contour_flange::SheetContourExtent;
        }
        pub mod sheet_folded {
            pub use crate::features::sheet_folded::SheetFlangeWidth;
        }
        pub mod sketch {
            pub use crate::features::sketch::projected_curves;
        }
        pub mod surface_bodies {
            pub use crate::features::surface_bodies::is_mesh;
        }
        pub mod thread {
            pub mod fit {
                pub use crate::features::thread::fit::ThreadFitMiss;
            }
        }
        pub mod thread_conversion {
            pub use crate::features::thread_conversion::{
                ThreadConversionDef, TriedConversions, plain_face,
            };
        }
    }
    pub mod file {
        pub use crate::file::{
            DesignError, FileError, FileFormat, brep_references, drafting_references, linked_paths,
            load_state, needs_store, not_read_from_store, refuse_not_read, viewed_paths,
        };
        pub mod project {
            pub use crate::file::project::{
                BlobStore, PROJECT_MARKER, Project, brep_path, write_atomically,
            };
        }
        pub mod v2 {
            pub use crate::file::v2::save;
        }
    }
    pub mod joints {
        pub use crate::joints::{
            JointKind, Motion, applies, path_component, referenced_occurrences, relation_holds,
        };
    }
    pub mod links {
        pub use crate::links::{OccurrenceLinkExt, first_path};
    }
    pub mod part_options {
        pub use crate::part_options::{configure, options_json, part_values};
    }
    pub mod policy {
        pub use crate::policy::{Setting, containment, feature_links, is_datum};
    }
    pub mod print_files {
        pub use crate::print_files::{
            ImportReport, Imported, is_own_colour, own_colour_again, read_file,
        };
    }
    pub mod recompute {
        pub use crate::recompute::{ChangeHead, FeatureResult, FeatureStatus, Read, Recomputed};
        pub mod final_bodies {
            pub use crate::recompute::final_bodies::{Writes, writes};
        }
    }
    pub mod sheet {
        pub mod rederive {
            pub use crate::sheet::rederive::regions;
        }
    }
    pub mod symbol_library {
        pub use crate::symbol_library::check_symbols;
    }
}
