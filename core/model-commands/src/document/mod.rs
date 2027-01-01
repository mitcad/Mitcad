// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::document` that lives in this crate.

// An assembly's own construction geometry and patterns (mitcad#3657):
// Release from Pattern and Freeze in Place.
pub mod assembly_policy;
// Projections of the assembly around a design edited in place, linked to
// the assembly's file and updated from it (mitcad#3496).
pub mod assembly_projections;
// Auto Fix: the references a warning found again written into the
// definitions (mitcad#1223).
pub mod auto_fix;
// Extrude's automatic operation (mitcad#289).
pub mod auto_operation;
// Origin groups of the final unused sketch (mitcad#193).
pub mod autoselect;
// Clone Body and a body's own timeline (mitcad#3834).
pub mod body_clone;
// The failed features after a command, and whether it made them
// (mitcad#401); a feature added at a timeline position (mitcad#403).
pub mod command_outcome;
// A configuration table's rows as CSV (mitcad#1044).
pub mod configuration_rows_csv;
// Convert to Features: a placed library part replaced by its source's
// features, every reference to it rewritten (mitcad#1815).
pub mod convert_derived;
// Construction planes, axes and points projected into and intersected with
// a sketch's plane (mitcad#3238).
pub mod datum_projections;
// Dependencies of a design object both ways and the impact of a change
// (mitcad#5752): the `dependencies` query.
pub mod dependencies;
// The faces, edges and points a dependency's child names on its parent
// (mitcad#7005).
pub mod dependency_geometry;
// The design and the files it refers to packed into a zip for a report
// (mitcad#1795).
pub mod design_package;
// The design's summary, the root's property set Summary (mitcad#1088).
pub mod design_summary;
// Discard History: a component's bodies kept as base features without the
// features that made them, with Flatten (mitcad#3720).
pub mod discard_history;
// Several features' definitions replaced in one command, one recompute
// (mitcad#2495).
pub mod feature_edits;
// Features may share a name; lookups by name refuse a shared one with the
// uids (mitcad#1107).
pub mod feature_names;
// The first occurrence an interactive insert places in an empty parent,
// grounded as the base (mitcad#5831).
pub mod first_ground;
// The folds of a flat body a Flatten made (mitcad#6260).
pub mod flatten;
// Forms: a Form's cage read and edited in one step, and the outline of a
// face it starts from (mitcad#1757).
pub mod forms;
// Trace Image: an image reference traced into a sketch's curves
// (mitcad#2674).
pub mod image_trace;
pub mod insert;
// The curve of an Intersection Curve projected into a later sketch
// (mitcad#1405).
pub mod intersection_curves;
// The control cage kept with an imported Form body opened as a Form's cage
// (mitcad#1757).
pub mod kept_cages;
// Kerf Cuts features: their layouts (mitcad/Mitcad#964).
pub mod kerf_cuts;
// Materials imported from JSON and CSV files, into the design or a library
// (mitcad#1213).
pub mod material_import;
// One filament's separate materials merged into one with variants per
// printer and nozzle (mitcad#1054).
pub mod material_variants;
// A Midsurface's patches with their walls' thicknesses (mitcad#2643).
pub mod midsurface;
// Folders of a component's occurrences in the browser, and the rename of
// a folder of a Bodies folder (mitcad#2103).
pub mod occurrence_folders;
// Folders of a component's Sketches and Construction folders (mitcad#7754).
pub mod feature_folders;
// The order of a component's folders in the browser (mitcad#8211).
pub mod folder_order;
// The order of a component's occurrences among their siblings (mitcad#2104).
pub mod occurrence_order;
// A Bill of Materials' parts as an order list counts them (mitcad#6166):
// the articles they name, their libraries' and the ones chosen.
pub mod order_parts;
// Groups of user parameters: made, renamed, deleted, parameters moved into
// them (mitcad#2180).
pub mod parameter_groups;
// Every parameter's references with their model paths, for Edit
// Parameters' grouping by model location or by parameter (mitcad#3255).
pub mod parameter_locations;
// Move to User Parameters of any model parameter, a feature's or a
// sketch dimension's, in one undo step (mitcad#4788, GitHub
// mitcad/Mitcad#1640).
pub mod parameter_moves;
// Where Used: every use of one parameter in the design, directly or
// through other parameters' formulas, read-only (mitcad#3112).
pub mod parameter_uses;
// The parameters exported to and imported from CSV (mitcad#666).
pub mod parameters_csv;
// Extract Contours and Terrain Volume of survey point clouds (mitcad#3363).
pub mod point_cloud_terrain;
// Point cloud tools: a cloud aligned to a body, a mesh or another cloud,
// filtered into a new cloud, and rebuilt as a mesh body (mitcad#2516).
pub mod point_cloud_tools;
// A Reference Faces' or Reference Edges' link to its sources detached and
// linked again (mitcad#3200).
pub mod reference_links;
// Render settings of the document (mitcad#47).
pub mod render_settings;
// The rolled-back features evaluated beside the document, adopted by it
// (mitcad#1267).
pub mod rolled_back;
// What a script made from the timeline does not make again (mitcad#2245).
pub mod script_omissions;
// Bodies a library says are not sectioned in drawings (mitcad#3135).
pub mod sectioning;
// Project Sketch Again: a whole sketch projected into a later sketch
// brought up to date with it, or with another earlier sketch in its place,
// in one undo step (mitcad#4678, GitHub mitcad/Mitcad#1615).
pub mod sketch_again;
// The design's sketch blocks: Create, Insert, Explode and Edit Block
// (mitcad#2110).
pub mod sketch_blocks;
// Explode Text: a text as plain sketch curves, later features' names of its
// pieces rewritten to them (mitcad#2163).
pub mod sketch_explode_text;
// Copy and paste of a planar sketch as a sketch of its own (mitcad#2904).
pub mod sketch_paste;
// The user presets of an installed Bambu-family slicer, listed and
// imported (mitcad#830).
pub mod slicer_presets;
// The Symbol Library (mitcad#6225): This Design's symbols, a sketch's
// selection as a symbol, a symbol placed in a sketch and updated there.
pub mod symbols;
// A table exported to and imported from CSV (mitcad#804).
pub mod tables_csv;
// Recognize Threads and their conversion to cosmetic threads (mitcad#5749).
pub mod thread_conversion;
// A thread's face fitted to the thread by a change of what sets its
// diameter: Auto Fix and the Thread panel (mitcad#1632).
pub mod thread_fit;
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

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::annotations::Annotation;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::bodies::BodyAttributes;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::bom::BomNeed;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::components::{
    InsertOptions, InstanceView,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::image_references::EmbeddedImage;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::library_parts::PartsListRow;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::link_copies::LinkedCopies;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::mass_overrides::{
    MassOverride, overridden_properties,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::materials::MaterialSource;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::{
    Added, DocState, Document, PreviewReport, Projecting, ProjectionTarget, PushGroup,
    display_names, invalid, push_group, same_placement,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::features::FeatureEntry;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::values::ModelError;
#[allow(unused_imports)]
pub(crate) use mitcad_sketch::edit::EditReport;
pub(crate) mod assembly_projection_cycles {
    #[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::assembly_projection_cycles::{Designs, made_from};
}
pub(crate) mod components {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::components::{
        InstanceView, followed_link, is_default_body_name, link_root, normalized,
        recorded_link_path, relative_path, resolve_path,
    };
}
pub(crate) mod configuration_tables {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::configuration_tables::add_new_parameters;
}
pub(crate) mod copy {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::copy::beside::Standing;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::copy::{
        CopySource, Ids, TopologyCopy, copy_def, keep_measurement_sides,
    };
}
pub(crate) mod kept_placements {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::kept_placements::{
        KeptPlacement, StandIns,
    };
}
pub(crate) mod library_items {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::library_items::{
        FileWrite, MaterialWrite, free_name, library_folder, library_item, with_warnings,
    };
}
pub(crate) mod mesh_convert {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::mesh_convert::hidden_mesh;
}
pub mod move_features;
pub(crate) mod point_clouds {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::point_clouds::{
        CloudData, PointCloud, rigid_inverse,
    };
}
pub(crate) mod print_import {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::print_import::IMPORT_ORIGIN;
}
pub(crate) mod properties {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::properties::PART_NUMBER_KEY;
}
pub(crate) mod made_names {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::made_names::MadeNames;
}
pub(crate) mod save_component {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::save_component::{
        CameIn, Renames, edit_def, occurrence_path, relink, subtree,
    };
}
pub(crate) mod setback_refusal {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::setback_refusal::{
        lists_setbacks, refuse_failed_setbacks,
    };
}
pub(crate) mod taken_in {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::document::taken_in::TakenBody;
}
