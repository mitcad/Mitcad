// SPDX-License-Identifier: MIT
//! Commands on a document that nothing in the model calls: CSV import and export,
//! automatic fixes, dependencies, sketch blocks, slicer presets, terrain and the
//! like. The document's methods are extension traits: import the [`prelude`] to call
//! them.

// A feature's direct references to other components' geometry, for the
// Browser's markers on both ends (mitcad#3288).
pub mod geometry_links;
#[cfg(test)]
mod parameters_csv_tests;
// Sketch blocks in a design (mitcad#2110).
#[cfg(test)]
mod sketch_block_tests;
#[cfg(test)]
mod tables_csv_tests;

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::Document;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::link_copies::designs_to_bring;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::materials::MaterialSource;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::point_clouds::{
    CloudInsert, CloudSource,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::recompute::FeatureStatus;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::ids::BodyUid;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::internal::base64;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::monitor::RecomputeMonitor;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::values::{ModelError, ValueInput};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::{
    analysis, appearance, configurations, datum, developed, ids, kernel, monitor, notice,
    parameters, profile, properties, reader_guard, render_settings, topo, transform,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_leaves::{
    assembly_cut, material, material_dataset, material_exchange, order_list, parameter_groups,
    parameters_csv, point_cloud_files, point_cloud_store, point_cloud_tools, print_library,
    print_profile, tables, tables_csv, thread_recognition,
};
#[allow(unused_imports)]
pub(crate) use {mitcad_expr as expr, mitcad_print_keys as print_keys, mitcad_sketch as sketch};
pub(crate) mod assembly {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::assembly::{Assembly, inverse};
}
pub mod build;
pub(crate) mod def_json {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::def_json::{
        PARAM, Place, body_beside, edit_def, path_field, read_references, to_json, walk_references,
    };
}
pub mod document;
pub mod exchange;
pub(crate) mod features {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::base::{
        BaseBody, BaseDef, Brep,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::cage::ControlCage;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::extrude::{
        Extent, ExtrudeDef, Operation, ProfileRef, Side,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::form::FormDef;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::kerf_cuts::KerfCutsOutput;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::occurrence::ComponentFromBodiesDef;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::pattern::PatternObjects;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::remove_body::RemoveBodyDef;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::sheet_contour_flange::SheetContourExtent;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::thread_conversion::ThreadConversionDef;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::features::{
        FeatureDef, FeatureEntry, FeatureInfo, Opening,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_base::occurrence::OccurrencePath;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_base::values::ValueInput;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_leaves::features::thread_table::ThreadStandard;
    #[allow(unused_imports)]
    pub(crate) use mitcad_sketch::def::{FrameDef, SketchDef, SketchOutput, SketchPlane};
    pub(crate) mod coil {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::coil::is_unsure_name;
    }
    pub(crate) mod component_pattern {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::component_pattern::{
            ReleasedCopy, is_released, released_mut,
        };
    }
    pub(crate) mod construction {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::construction::datum_kind;
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::construction::plane::ConstructionPlaneDef;
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::geom_ref::{
            GeomRef, Want,
        };
        pub(crate) mod plane {
            #[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::features::construction::plane::PlaneRebase;
        }
    }
    pub(crate) mod derived_part {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::derived_part::{
            Tilt, bounds_of, end_faces, end_plane, evaluate_source, evaluate_source_modeled,
        };
    }
    pub(crate) mod extrude {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::extrude::{
            Extent, Operation, Side, Start,
        };
    }
    pub(crate) mod extrude_scope {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::extrude_scope::{
            BodyTarget, ComponentMove, ComponentTarget, CutBody, CutScope, MachinedFrame,
            TargetScope,
        };
    }
    pub(crate) mod feature_links {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::feature_links::{
            FeatureLink, FeatureLinkMut, LinkKey, LinkPlaceMut,
        };
    }
    pub(crate) mod geom_ref {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::geom_ref::{
            GeomRef, parse_mount,
        };
    }
    pub(crate) mod joint {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::joint::mount_of;
    }
    pub(crate) mod moves {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::moves::{
            MoveDef, MoveSpec,
        };
    }
    pub(crate) mod path {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::path::samples;
    }
    pub(crate) mod reference_geometry {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::reference_geometry::{
            detached_def, linked_def, reference_detached,
        };
    }
    pub(crate) mod sheet_folded {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::sheet_folded::SheetFlangeWidth;
    }
    pub(crate) mod sketch {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::sketch::projected_curves;
    }
    pub(crate) mod surface_bodies {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::surface_bodies::is_mesh;
    }
    pub(crate) mod thread {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::thread::fit::ThreadFitMiss;
    }
    pub(crate) mod thread_conversion {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::internal::for_model_commands::features::thread_conversion::{
            TriedConversions, plain_face,
        };
    }
}
pub mod file;
pub(crate) mod joints {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::joints::{
        JointKind, Motion, applies, path_component, referenced_occurrences, relation_holds,
    };
}
pub(crate) mod links {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::links::{
        OccurrenceLinkExt, first_path,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_base::occurrence::OccurrenceLink;
}
pub(crate) mod part_options {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::part_options::{
        configure, options_json, part_values,
    };
}
pub(crate) mod policy {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::policy::{
        Setting, containment, feature_links, is_datum,
    };
}
pub(crate) mod preview {
    #[allow(unused_imports)]
    pub(crate) use mitcad_preview::{Format, RenderArgs, View};
}
pub(crate) mod print_files {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::print_files::{
        ImportReport, Imported, is_own_colour, own_colour_again, read_file,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_leaves::print_files::{filaments, installed, source};
}
pub(crate) mod recompute {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::recompute::final_bodies::{
        Writes, writes,
    };
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::recompute::{
        ChangeHead, FeatureResult, FeatureStatus, Read, Recomputed,
    };
}
pub mod sheet;
pub(crate) mod symbol_library {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::symbol_library::check_symbols;
}
#[cfg(test)]
pub(crate) use mitcad_model::designs_linking;
#[cfg(test)]
pub(crate) use mitcad_model::test_support;
#[cfg(test)]
pub(crate) use mitcad_model_testkit as testing;

pub use crate::document::assembly_projections::{
    AssemblyProjectionList, AssemblyProjectionRequest, AssemblyProjectionSource,
    AssemblyProjectionsUpdated,
};
pub use crate::document::auto_fix::{AutoFix, AutoFixLeft, Repair};
pub use crate::document::auto_operation::AutoOperation;
pub use crate::document::autoselect::AutoselectProfiles;
pub use crate::document::body_clone::{BodyTimeline, ClonedBody};
pub use crate::document::command_outcome::TimelineBefore;
pub use crate::document::configuration_rows_csv::{RowsCsvColumn, RowsCsvImport, RowsCsvRole};
pub use crate::document::convert_derived::{CONVERT_LABEL, ConvertedPart};
pub use crate::document::dependencies::{
    DependencyBranch, DependencyChange, DependencyDirection, DependencyEdge, DependencyImpact,
    DependencyNode, DependencyReason, DependencyStart, DependencyTarget, EdgeState, ImpactItem,
    TrialOutcome, dependency_tree,
};
pub use crate::document::dependency_geometry::{DependencyGeometry, NamedGeometry, UsedGeometry};
pub use crate::document::design_package::{DesignPackage, PackageExtra, UNSAVED_DESIGN_NAME};
pub use crate::document::design_summary::{SUMMARY_KEYS, SUMMARY_SET};
pub use crate::document::discard_history::{DiscardHistoryOptions, DiscardHistoryPlan};
pub use crate::document::first_ground::FirstPlacement;
pub use crate::document::image_trace::{
    ImageTrace, TraceMode, TraceOutcome, TracePreview, TraceRegion, TraceSettings,
};
pub use crate::document::material_import::{DatasetMaterials, MaterialImport, NameConflict};
pub use crate::document::move_features::destination::{MoveDestination, MovedDestination};
pub use crate::document::parameter_locations::{ModelPlace, ModelPlaceKind, ParameterLocation};
pub use crate::document::parameter_moves::MovedParameter;
pub use crate::document::parameter_uses::{ParameterUse, ParameterUseKind};
pub use crate::document::parameters_csv::{CsvAction, CsvImport, CsvLimits, CsvRowOutcome};
pub use crate::document::point_cloud_terrain::{
    ContourRequest, ContoursMade, TerrainRequest, TerrainVolume,
};
pub use crate::document::point_cloud_tools::{
    AlignSettings, AlignStart, AlignTarget, Alignment, CloudFilter, CloudFiltered,
    CloudReconstructed, DEFAULT_ALIGN_SAMPLES,
};
pub use crate::document::rolled_back::RolledBackRun;
pub use crate::document::sketch_again::SketchAgain;
pub use crate::document::sketch_blocks::BlockEdit;
pub use crate::document::sketch_explode_text::TextExploded;
pub use crate::document::slicer_presets::{PresetChoice, SameName};
pub use crate::document::symbols::{LoneInstance, PlacedSketchSymbol, SketchSymbolForm};
pub use crate::document::tables_csv::{TableCsvChange, TableCsvFailure, TableCsvImport};
pub use crate::document::thread_conversion::{ConvertedThread, ThreadPick};
pub use crate::document::thread_fit::{AutoFixFit, NoFit, SharedChoice};
pub use crate::geometry_links::GeometryLink;

/// The commands on a [`Document`](mitcad_model::Document): import them to call them.
pub mod prelude {
    pub use crate::document::assembly_policy::AssemblyPolicyCommands;
    pub use crate::document::assembly_projections::AssemblyProjectionsCommands;
    pub use crate::document::auto_fix::AutoFixCommands;
    pub use crate::document::auto_operation::AutoOperationCommands;
    pub use crate::document::autoselect::AutoselectCommands;
    pub use crate::document::body_clone::BodyCloneCommands;
    pub use crate::document::command_outcome::CommandOutcomeCommands;
    pub use crate::document::configuration_rows_csv::ConfigurationRowsCsvCommands;
    pub use crate::document::convert_derived::ConvertDerivedCommands;
    pub use crate::document::datum_projections::DatumProjectionsCommands;
    pub use crate::document::dependencies::DependenciesCommands;
    pub use crate::document::dependency_geometry::DependencyGeometryCommands;
    pub use crate::document::design_package::DesignPackageCommands;
    pub use crate::document::design_summary::DesignSummaryCommands;
    pub use crate::document::discard_history::DiscardHistoryCommands;
    pub use crate::document::feature_edits::FeatureEditsCommands;
    pub use crate::document::feature_folders::FeatureFoldersCommands;
    pub use crate::document::feature_names::FeatureNamesCommands;
    pub use crate::document::feature_names::FeatureNamesStateCommands;
    pub use crate::document::first_ground::FirstGroundCommands;
    pub use crate::document::flatten::FlattenCommands;
    pub use crate::document::folder_order::FolderOrderCommands;
    pub use crate::document::forms::FormsCommands;
    pub use crate::document::image_trace::ImageTraceCommands;
    pub use crate::document::insert::InsertCommands;
    pub use crate::document::intersection_curves::IntersectionCurvesCommands;
    pub use crate::document::kept_cages::KeptCagesCommands;
    pub use crate::document::kerf_cuts::KerfCutsCommands;
    pub use crate::document::material_import::MaterialImportCommands;
    pub use crate::document::material_variants::MaterialVariantsCommands;
    pub use crate::document::midsurface::MidsurfaceCommands;
    pub use crate::document::move_features::destination::MoveDestinationCommands;
    pub use crate::document::occurrence_folders::OccurrenceFoldersCommands;
    pub use crate::document::occurrence_order::OccurrenceOrderCommands;
    pub use crate::document::order_parts::OrderPartsCommands;
    pub use crate::document::parameter_groups::ParameterGroupsCommands;
    pub use crate::document::parameter_locations::ParameterLocationsCommands;
    pub use crate::document::parameter_moves::ParameterMovesCommands;
    pub use crate::document::parameter_uses::ParameterUsesStateCommands;
    pub use crate::document::parameters_csv::ParametersCsvCommands;
    pub use crate::document::point_cloud_terrain::PointCloudTerrainCommands;
    pub use crate::document::point_cloud_tools::PointCloudToolsCommands;
    pub use crate::document::reference_links::ReferenceLinksCommands;
    pub use crate::document::render_settings::RenderSettingsCommands;
    pub use crate::document::rolled_back::RolledBackCommands;
    pub use crate::document::script_omissions::ScriptOmissionsStateCommands;
    pub use crate::document::sectioning::SectioningCommands;
    pub use crate::document::sketch_again::SketchAgainCommands;
    pub use crate::document::sketch_blocks::SketchBlocksCommands;
    pub use crate::document::sketch_blocks::SketchBlocksStateCommands;
    pub use crate::document::sketch_explode_text::SketchExplodeTextCommands;
    pub use crate::document::sketch_paste::SketchPasteCommands;
    pub use crate::document::slicer_presets::SlicerPresetsCommands;
    pub use crate::document::symbols::SymbolsCommands;
    pub use crate::document::tables_csv::TablesCsvCommands;
    pub use crate::document::thread_conversion::ThreadConversionCommands;
    pub use crate::document::thread_fit::ThreadFitCommands;
    pub use crate::exchange::urdf::ExchangeUrdfCommands;
    pub use crate::file::design_copy::FileDesignCopyCommands;
    pub use crate::file::drawn_preview::FileDrawnPreviewCommands;
    pub use crate::geometry_links::GeometryLinksCommands;
}

/// Every method of this crate, for its own files (some are called in their own file only).
#[allow(unused_imports)]
pub(crate) mod ops {
    pub(crate) use crate::document::assembly_policy::AssemblyPolicyCommands;
    pub(crate) use crate::document::assembly_projections::AssemblyProjectionsCommands;
    pub(crate) use crate::document::assembly_projections::AssemblyProjectionsOps;
    pub(crate) use crate::document::auto_fix::AutoFixCommands;
    pub(crate) use crate::document::auto_fix::AutoFixOps;
    pub(crate) use crate::document::auto_operation::AutoOperationCommands;
    pub(crate) use crate::document::auto_operation::AutoOperationOps;
    pub(crate) use crate::document::autoselect::AutoselectCommands;
    pub(crate) use crate::document::body_clone::BodyCloneCommands;
    pub(crate) use crate::document::command_outcome::CommandOutcomeCommands;
    pub(crate) use crate::document::command_outcome::CommandOutcomeOps;
    pub(crate) use crate::document::configuration_rows_csv::ConfigurationRowsCsvCommands;
    pub(crate) use crate::document::convert_derived::ConvertDerivedCommands;
    pub(crate) use crate::document::convert_derived::ConvertDerivedOps;
    pub(crate) use crate::document::datum_projections::DatumProjectionsCommands;
    pub(crate) use crate::document::dependencies::DependenciesCommands;
    pub(crate) use crate::document::design_package::DesignPackageCommands;
    pub(crate) use crate::document::design_summary::DesignSummaryCommands;
    pub(crate) use crate::document::discard_history::DiscardHistoryCommands;
    pub(crate) use crate::document::discard_history::DiscardHistoryOps;
    pub(crate) use crate::document::feature_edits::FeatureEditsCommands;
    pub(crate) use crate::document::feature_folders::FeatureFoldersCommands;
    pub(crate) use crate::document::feature_names::FeatureNamesCommands;
    pub(crate) use crate::document::feature_names::FeatureNamesStateCommands;
    pub(crate) use crate::document::first_ground::FirstGroundCommands;
    pub(crate) use crate::document::flatten::FlattenCommands;
    pub(crate) use crate::document::flatten::FlattenOps;
    pub(crate) use crate::document::forms::FormsCommands;
    pub(crate) use crate::document::image_trace::ImageTraceCommands;
    pub(crate) use crate::document::image_trace::ImageTraceOps;
    pub(crate) use crate::document::insert::InsertCommands;
    pub(crate) use crate::document::intersection_curves::IntersectionCurvesCommands;
    pub(crate) use crate::document::kept_cages::KeptCagesCommands;
    pub(crate) use crate::document::kerf_cuts::KerfCutsCommands;
    pub(crate) use crate::document::material_import::MaterialImportCommands;
    pub(crate) use crate::document::material_import::MaterialImportOps;
    pub(crate) use crate::document::material_variants::MaterialVariantsCommands;
    pub(crate) use crate::document::midsurface::MidsurfaceCommands;
    pub(crate) use crate::document::move_features::destination::MoveDestinationCommands;
    pub(crate) use crate::document::move_features::destination::MoveDestinationOps;
    pub(crate) use crate::document::occurrence_folders::OccurrenceFoldersCommands;
    pub(crate) use crate::document::occurrence_order::OccurrenceOrderCommands;
    pub(crate) use crate::document::order_parts::OrderPartsCommands;
    pub(crate) use crate::document::order_parts::OrderPartsOps;
    pub(crate) use crate::document::parameter_groups::ParameterGroupsCommands;
    pub(crate) use crate::document::parameter_locations::ParameterLocationsCommands;
    pub(crate) use crate::document::parameter_moves::ParameterMovesCommands;
    pub(crate) use crate::document::parameter_moves::ParameterMovesStateOps;
    pub(crate) use crate::document::parameter_uses::ParameterUsesStateCommands;
    pub(crate) use crate::document::parameter_uses::ParameterUsesStateOps;
    pub(crate) use crate::document::parameters_csv::ParametersCsvCommands;
    pub(crate) use crate::document::point_cloud_terrain::PointCloudTerrainCommands;
    pub(crate) use crate::document::point_cloud_terrain::PointCloudTerrainOps;
    pub(crate) use crate::document::point_cloud_tools::PointCloudToolsCommands;
    pub(crate) use crate::document::point_cloud_tools::PointCloudToolsOps;
    pub(crate) use crate::document::reference_links::ReferenceLinksCommands;
    pub(crate) use crate::document::render_settings::RenderSettingsCommands;
    pub(crate) use crate::document::render_settings::RenderSettingsOps;
    pub(crate) use crate::document::rolled_back::RolledBackCommands;
    pub(crate) use crate::document::script_omissions::ScriptOmissionsStateCommands;
    pub(crate) use crate::document::sectioning::SectioningCommands;
    pub(crate) use crate::document::sectioning::SectioningOps;
    pub(crate) use crate::document::sketch_again::SketchAgainCommands;
    pub(crate) use crate::document::sketch_again::SketchAgainOps;
    pub(crate) use crate::document::sketch_blocks::SketchBlocksCommands;
    pub(crate) use crate::document::sketch_blocks::SketchBlocksOps;
    pub(crate) use crate::document::sketch_blocks::SketchBlocksStateCommands;
    pub(crate) use crate::document::sketch_blocks::SketchBlocksStateOps;
    pub(crate) use crate::document::sketch_explode_text::SketchExplodeTextCommands;
    pub(crate) use crate::document::sketch_explode_text::SketchExplodeTextOps;
    pub(crate) use crate::document::sketch_paste::SketchPasteCommands;
    pub(crate) use crate::document::sketch_paste::SketchPasteStateOps;
    pub(crate) use crate::document::slicer_presets::SlicerPresetsCommands;
    pub(crate) use crate::document::slicer_presets::SlicerPresetsOps;
    pub(crate) use crate::document::slicer_presets::update::SlicerPresetsUpdateOps;
    pub(crate) use crate::document::symbols::SymbolsCommands;
    pub(crate) use crate::document::symbols::SymbolsStateOps;
    pub(crate) use crate::document::tables_csv::TablesCsvCommands;
    pub(crate) use crate::document::tables_csv::TablesCsvOps;
    pub(crate) use crate::document::thread_conversion::ThreadConversionCommands;
    pub(crate) use crate::document::thread_conversion::ThreadConversionOps;
    pub(crate) use crate::document::thread_fit::ThreadFitCommands;
    pub(crate) use crate::document::thread_fit::ThreadFitOps;
    pub(crate) use crate::exchange::urdf::ExchangeUrdfCommands;
    pub(crate) use crate::exchange::urdf::ExchangeUrdfOps;
    pub(crate) use crate::file::design_copy::FileDesignCopyCommands;
    pub(crate) use crate::file::design_copy::FileDesignCopyOps;
    pub(crate) use crate::file::drawn_preview::FileDrawnPreviewCommands;
    pub(crate) use crate::geometry_links::GeometryLinksCommands;
}
