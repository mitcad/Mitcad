// SPDX-License-Identifier: MIT
//! Design file versions 2 (a single-file design) and 3 (a design in a
//! project; see the module documentation of `file`): version 3 is version 2
//! with B-rep data in a project's store.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{FORMAT, FileError, SINGLE_VERSION, VERSION, has_references, legacy_name};
use crate::appearance::{Appearance, BASE_COLOR, ImageData, Texture, share_images, slot_name};
use crate::assembly::{
    Assembly, ComponentDef, ExternalLink, LinkNaming, NestedLink, Occurrence, ROOT_NAME,
    from_rows_straightened, matrix_rows, reopened_placement,
};
use crate::configurations::Configurations;
use crate::document::BuiltPart;
use crate::document::{
    Analysis, Annotation, BodyAttributes, Comment, DisplayState, DocState, ImageReference,
    NamedView, TimelineGroup, check_components,
};
use crate::expr::{
    DEFAULT_DECIMALS, EvalContext, ParamId, ParamKind, ParamSpec, TableError, Unit, format_number,
    is_newly_reserved, rename_names, value_to_expression,
};
use crate::expr::{ParamLimits, ParamType};
use crate::features::{CheckContext, FeatureDef, FeatureEntry, HelixConstruction, is_false};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::motion::{ContactSet, MotionStudy};
use crate::parameter_forms::{FieldProperties, GroupProperties, Widget};
use crate::parameters::{Parameters, default_context, describe, slot_unit};
use crate::policy::Policy;
use crate::render_settings::RenderSettings;
use crate::sketch::legacy::{LegacyShape, convert};
use crate::source_failures::SourceFailure;
use crate::topo::EdgeName;
use crate::transform::Transform;
use mitcad_sketch::internal::settle;

// Writing: field order is the order in the file.

#[derive(Serialize)]
struct FileOut<'a> {
    format: &'static str,
    version: u64,
    units: UnitsOut,
    parameters: Vec<ParameterOut<'a>>,
    // Components and occurrences (F6), when there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    root_component: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    components: Vec<ComponentOut<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    occurrences: Vec<OccurrenceOut<'a>>,
    // The number the next occurrence takes where it is not one past the
    // largest listed (the largest was deleted, mitcad#1320).
    #[serde(skip_serializing_if = "Option::is_none")]
    next_occurrence: Option<u32>,
    // As that, for components (mitcad#6879).
    #[serde(skip_serializing_if = "Option::is_none")]
    next_component: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_component: Option<ComponentUid>,
    features: Vec<FeatureOut<'a>>,
    // Edges the features have found, for their refusals after a reopen.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    found_edges: BTreeMap<FeatureUid, &'a BTreeSet<EdgeName>>,
    // Where features' edges were when their names last found them
    // (mitcad#4547), for a tie a later sketch change leaves.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    edge_places: BTreeMap<FeatureUid, &'a BTreeMap<EdgeName, [f64; 3]>>,
    // The features that make the library components with Modeled Threads
    // (mitcad#6716), when there are any: here and not in the features and
    // links they are of, so that a MitCad without the choice opens the
    // design.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    modeled_threads: Vec<FeatureUid>,
    // The names linked designs gave the joints and other relationships made
    // here for theirs (mitcad#7367), when there are any: here and not in
    // the links, so that a MitCad without them opens the design.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_feature_names: BTreeMap<FeatureUid, &'a str>,
    // What failed in the linked designs when they were last read
    // (mitcad#7658), by the features that hold their bodies, when anything
    // did: here and not in the links, for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_failures: BTreeMap<FeatureUid, &'a [SourceFailure]>,
    // Which components of linked designs those have from libraries
    // (mitcad#7679), when there are any components of linked designs: here
    // for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_library_parts: BTreeMap<ComponentUid, bool>,
    // The files that linked designs link their components from in turn
    // (mitcad#8096), null for their own: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_nested_files: BTreeMap<ComponentUid, Option<&'a NestedLink>>,
    // What linked components took beyond their designs' files (mitcad#8165),
    // when any did: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_through: BTreeMap<ComponentUid, &'a BTreeMap<String, String>>,
    // How the components linked from design files were named (mitcad#7917),
    // where that is known: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_component_names: BTreeMap<ComponentUid, &'a LinkNaming>,
    // The mass overrides in effect in the linked designs (mitcad#8185), by
    // the linked component, when there are any: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    linked_masses: BTreeMap<ComponentUid, &'a [crate::document::LinkedMass]>,
    // What the rows of copied library parts set (mitcad#8163), when there are
    // any: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    library_row_dimensions: BTreeMap<ComponentUid, &'a [crate::document::RowDimension]>,
    // The components with options that do not build, as they last built
    // (mitcad#7978), when there are any: here for the same reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    last_built_parts: &'a BTreeMap<FeatureUid, BuiltPart>,
    // The extrusions up to an object that go by their offset, as before
    // MitCad 0.97 (mitcad#7491, `extrude_directions.rs`): here and not in
    // the features, so that a MitCad without the choice opens the design.
    #[serde(skip_serializing_if = "Option::is_none")]
    directions_by_offset: Option<Vec<FeatureUid>>,
    // The extrusions of a face that an older design named by a piece though it
    // was whole (W-847, `whole_profile_faces.rs`): here for the same reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    whole_profile_faces: Option<Vec<FeatureUid>>,
    // The sweeps round closed paths with their sides in two faces, as before
    // MitCad 0.97 (mitcad#7741, `sweep_starts.rs`): here for the same reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    sweeps_with_older_start: Option<Vec<FeatureUid>>,
    // The bodies' grain directions and directions down onto the print bed
    // kept as the bodies lay before the features that move them
    // (mitcad#7673, `document/body_directions.rs`), by the bodies' fields:
    // here and not in the bodies, so that a MitCad without this opens the
    // design.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    directions_before_moves: BTreeMap<BodyUid, Vec<&'static str>>,
    // The number the next feature takes where it is not one past the
    // largest listed (mitcad#1320).
    #[serde(skip_serializing_if = "Option::is_none")]
    next_feature: Option<u64>,
    // The number the next parameter takes (mitcad#6566), when it is not one
    // past the last one's.
    #[serde(skip_serializing_if = "Option::is_none")]
    next_parameter: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bodies: Vec<BodyOut<'a>>,
    // Named views (U5), when there are any.
    #[serde(skip_serializing_if = "<[NamedView]>::is_empty")]
    views: &'a [NamedView],
    // The Origin folder and Isolate (P9), when not the defaults, or when
    // the design has a display of its own (mitcad#7679).
    #[serde(skip_serializing_if = "Option::is_none")]
    display: Option<&'a DisplayState>,
    // Timeline groups (P9), when there are any.
    #[serde(skip_serializing_if = "<[TimelineGroup]>::is_empty")]
    groups: &'a [TimelineGroup],
    // Analyses (mitcad#41), when there are any.
    #[serde(skip_serializing_if = "<[Analysis]>::is_empty")]
    analyses: &'a [Analysis],
    // The document's appearances (mitcad#46), when there are any.
    #[serde(skip_serializing_if = "no_appearances")]
    appearances: Cow<'a, [Appearance]>,
    // Their embedded images, once each, when the textures refer to them by
    // digest (mitcad#313).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<ImageOut>,
    // Render settings (mitcad#47), when not the defaults.
    #[serde(skip_serializing_if = "RenderSettings::is_default")]
    render: &'a RenderSettings,
    // The configuration table (mitcad#64), when there is one.
    #[serde(skip_serializing_if = "Configurations::is_empty")]
    configurations: &'a Configurations,
    // A hybrid assembly allowed without asking (mitcad#171), when it is.
    #[serde(skip_serializing_if = "is_false")]
    hybrid_assembly: bool,
    // The joins' tolerance an importer set (mitcad#298), when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    join_tolerance: Option<f64>,
    // Flat Patterns of sheet-metal bodies (mitcad#208), when there are any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    flat_patterns: Vec<FlatPatternOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marker: Option<usize>,
    // The root component's policy (mitcad#220), when not the defaults.
    #[serde(skip_serializing_if = "Policy::is_default")]
    root_policy: Policy,
    // The library parts BUILD placed (mitcad#375), when there are any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    library_sources: Vec<crate::build::sources::SourceOut<'a>>,
    // Motion studies and contact sets (mitcad#454), when there are any.
    #[serde(skip_serializing_if = "<[MotionStudy]>::is_empty")]
    motion_studies: &'a [MotionStudy],
    #[serde(skip_serializing_if = "<[ContactSet]>::is_empty")]
    contact_sets: &'a [ContactSet],
    // Own property types and properties (mitcad#496), when there are any.
    #[serde(skip_serializing_if = "<[crate::properties::PropertyType]>::is_empty")]
    property_types: &'a [crate::properties::PropertyType],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    properties: Vec<crate::properties::OwnerProperties>,
    // The design's materials and the components' default materials
    // (mitcad#640), when there are any.
    #[serde(skip_serializing_if = "<[crate::material::Material]>::is_empty")]
    materials: &'a [crate::material::Material],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    component_materials: Vec<ComponentMaterial>,
    // The design's printer and process profiles (mitcad#640), when there
    // are any.
    #[serde(skip_serializing_if = "<[crate::print_profile::PrintProfile]>::is_empty")]
    print_profiles: &'a [crate::print_profile::PrintProfile],
    // Annotations (mitcad#702; the measurement objects of mitcad#649),
    // when there are any: as `measurements` while they all have only what
    // those had, which older versions read; else as `annotations`.
    #[serde(skip_serializing_if = "<[Annotation]>::is_empty")]
    measurements: &'a [Annotation],
    #[serde(skip_serializing_if = "<[Annotation]>::is_empty")]
    annotations: &'a [Annotation],
    // The height of the annotations' texts set for the design (mitcad#894),
    // when it is not the automatic one.
    #[serde(skip_serializing_if = "Option::is_none")]
    annotation_text_height: Option<f64>,
    // Purge volumes set by hand (mitcad#705), when there are any.
    #[serde(skip_serializing_if = "<[crate::print_purge::PurgeOverride]>::is_empty")]
    purge_volumes: &'a [crate::print_purge::PurgeOverride],
    // Drawings of the root and the components (mitcad#707), when there are
    // any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    drawings: Vec<&'a crate::drawing::def::Drawing>,
    // Image references with their images (mitcad#782), when there are any.
    #[serde(skip_serializing_if = "<[ImageReference]>::is_empty")]
    image_references: &'a [ImageReference],
    // Tables of data that expressions look values up in (mitcad#667),
    // when there are any.
    #[serde(skip_serializing_if = "crate::tables::Tables::is_empty")]
    tables: &'a crate::tables::Tables,
    // Comments (mitcad#1119), when there are any, with the number the next
    // one takes where it is not one past the largest listed (the largest
    // was deleted). A design without comments leaves both out.
    #[serde(skip_serializing_if = "<[Comment]>::is_empty")]
    comments: &'a [Comment],
    #[serde(skip_serializing_if = "Option::is_none")]
    next_comment: Option<u32>,
    // The images of comments and replies (mitcad#2011), when there are
    // any, apart from the comments so that a build without them still
    // opens the design; with the number the next one takes where it is
    // not one past the largest listed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    comment_attachments: Vec<crate::document::AttachmentOut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_comment_attachment: Option<u32>,
    // The print plates (mitcad#1050), when there are any.
    #[serde(skip_serializing_if = "<[crate::print_plates::PrintPlate]>::is_empty")]
    print_plates: &'a [crate::print_plates::PrintPlate],
    // Filament changes at print heights (mitcad#1596), when there are any.
    #[serde(skip_serializing_if = "<[crate::print_changes::ChangeSchedule]>::is_empty")]
    filament_changes: &'a [crate::print_changes::ChangeSchedule],
    // Nozzles assigned to filaments by hand (mitcad#6676), when there are
    // any, apart from the plates so that a build without them still opens
    // the design.
    #[serde(skip_serializing_if = "<[crate::print_nozzles::PlateNozzles]>::is_empty")]
    nozzle_assignments: &'a [crate::print_nozzles::PlateNozzles],
    // The direction of gravity (mitcad#1713), when the design has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    gravity: &'a Option<crate::gravity::Gravity>,
    // CAM setups, their operations and the machines they use
    // (mitcad#1013), when there are any.
    #[serde(
        skip_serializing_if = "crate::cam::CamState::is_empty",
        serialize_with = "write_cam"
    )]
    cam: &'a crate::cam::CamState,
    // Sketch blocks (mitcad#2110), when there are any.
    #[serde(skip_serializing_if = "<[crate::sketch::block::SketchBlock]>::is_empty")]
    sketch_blocks: &'a [crate::sketch::block::SketchBlock],
    // This Design's symbols (mitcad#6225), when there are any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    symbols: Vec<&'a mitcad_drafting::Symbol>,
    // The user parameters' groups (mitcad#2180), when there are any: every
    // group's path, also of those that hold no parameter, in their order.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    parameter_groups: &'a [String],
    // The groups' form properties (mitcad#2691), by path, when any is set.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    parameter_group_properties: BTreeMap<&'a str, GroupPropertiesOut<'a>>,
    // Selection sets (mitcad#2192), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::SelectionSet]>::is_empty")]
    selection_sets: &'a [crate::document::SelectionSet],
    // Accepted overlaps (mitcad#7242), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::AcceptedOverlap]>::is_empty")]
    accepted_overlaps: &'a [crate::document::AcceptedOverlap],
    // Point clouds with their points (mitcad#2240), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::PointCloud]>::is_empty")]
    point_clouds: &'a [crate::document::PointCloud],
    // Decals with their images (mitcad#2244), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::Decal]>::is_empty")]
    decals: &'a [crate::document::Decal],
    // Explode views of assemblies (mitcad#2113), when there are any.
    #[serde(skip_serializing_if = "<[crate::explode::ExplodeView]>::is_empty")]
    explode_views: &'a [crate::explode::ExplodeView],
    // The drawing book (mitcad#2448), when it has anything set.
    #[serde(skip_serializing_if = "crate::document::DrawingBook::is_empty")]
    drawing_book: &'a crate::document::DrawingBook,
    // Construction sets (mitcad#2514), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::ConstructionSet]>::is_empty")]
    construction_sets: &'a [crate::document::ConstructionSet],
    // The order given to the browser's folders (mitcad#8211), when any were
    // reordered.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    folder_order: &'a crate::document::FolderOrder,
    // Simulation studies (mitcad#1335), when there are any.
    #[serde(skip_serializing_if = "crate::simulation::SimulationState::is_empty")]
    simulation: &'a crate::simulation::SimulationState,
    // Purchased items (mitcad#2913), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::PurchasedItem]>::is_empty")]
    purchased_items: &'a [crate::document::PurchasedItem],
    // The components' flow data with their sources (mitcad#7193), when
    // there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    flow: Option<Value>,
    // The loudspeaker drivers' data (mitcad#7998), when there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    loudspeakers: Option<Value>,
    // The decimals of masses, areas and volumes in Physical Properties and
    // title blocks (mitcad#3189), when not the automatic ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    physical_decimals: Option<u8>,
    // Property forms (mitcad#3247), when there are any.
    #[serde(skip_serializing_if = "<[crate::document::PropertyForm]>::is_empty")]
    property_forms: &'a [crate::document::PropertyForm],
    // How the design shows lengths (mitcad#3252), when not as decimals.
    #[serde(skip_serializing_if = "crate::document::LengthDisplay::is_decimal")]
    length_display: crate::document::LengthDisplay,
    // The decimal places of sketch lengths by length unit (mitcad#3401),
    // the units with a choice of their own.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sketch_length_decimals: &'a BTreeMap<String, u8>,
    // Decimal sketch lengths without trailing zeros, the places of sketch
    // angles and whether they drop theirs (mitcad#3618), when not as
    // before (fixed places, four for angles).
    #[serde(skip_serializing_if = "is_false")]
    sketch_length_trim: bool,
    #[serde(skip_serializing_if = "is_default_angle_decimals")]
    sketch_angle_decimals: u8,
    #[serde(skip_serializing_if = "is_false")]
    sketch_angle_trim: bool,
    // The assembly's saved Positions (mitcad#3395), when there are any.
    #[serde(skip_serializing_if = "<[crate::assembly_positions::AssemblyPosition]>::is_empty")]
    assembly_positions: &'a [crate::assembly_positions::AssemblyPosition],
    // The text formulas of component and body names (mitcad#3861), when
    // there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    name_formulas: Option<Value>,
    // The texture sets fetched for library appearances (mitcad#4092), when
    // there are any; their images are in `images`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    library_textures: Vec<LibraryTextureFile>,
    // Property values with their digits grouped by three (mitcad#4791),
    // when on.
    #[serde(skip_serializing_if = "is_false")]
    thousands_separator: bool,
    // Display States (mitcad#5530), when there are any: in the design for
    // everyone who opens it, not per user as `display` is in a project.
    #[serde(skip_serializing_if = "<[crate::document::SavedDisplay]>::is_empty")]
    display_states: &'a [crate::document::SavedDisplay],
    // Appearances that follow features' faces (mitcad#5754), when there
    // are any: an appearance id by feature, of the features the file has.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    feature_appearances: BTreeMap<FeatureUid, &'a str>,
    // Design Instructions for AI assistants (mitcad#5776), when there are
    // any: Markdown text. Never an approval to share them, which stays
    // with each user.
    #[serde(skip_serializing_if = "str::is_empty")]
    design_instructions: &'a str,
    // Export on Save (mitcad#7241), once something was chosen. Never a
    // folder outside the design's own: that stays on each computer.
    #[serde(skip_serializing_if = "crate::document::ExportOnSave::is_default")]
    export_on_save: &'a crate::document::ExportOnSave,
    // Mass property overrides (mitcad#5822), when there are any: of the
    // bodies, components and occurrences the file has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    mass_overrides: Vec<crate::document::MassOverrideFile>,
    // When components were made and copied, where no feature says so
    // (mitcad#6671), when there are any, and the entry right after the
    // marker when both are after the same feature.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    timeline_entries: Vec<crate::document::TimelineEntryFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marker_before_entry: Option<OccurrenceUid>,
    // The Notebook (mitcad#8137), when it says more than the comments and
    // the annotations do: a build without it still opens the design and has
    // the to-dos as comments.
    #[serde(skip_serializing_if = "Option::is_none")]
    notebook: Option<crate::notebook::Notebook>,
    // The file's last fields are [`StampOut`]'s.
}

/// The last fields of a design file, after the definition: what a save
/// stamps on it.
#[derive(Serialize)]
struct StampOut<'a> {
    // The design's statistics (mitcad#1088), when anything of them is
    // known. Read apart from the definition (`file/mod.rs`, `load_parts`,
    // which takes it out before the unknown fields), so not in
    // `TOP_FIELDS`.
    #[serde(skip_serializing_if = "super::DesignStatistics::is_empty")]
    statistics: &'a super::DesignStatistics,
    // The trial version that writes the file (mitcad#5973, `file/origin.rs`);
    // a release writes none. Read apart from the definition like the
    // statistics.
    #[serde(skip_serializing_if = "Option::is_none")]
    written_by: Option<super::origin::WrittenBy>,
    // The design's preview (mitcad#1539), when it has one: last, after
    // the definition. Read apart from it like the statistics.
    #[serde(skip_serializing_if = "Option::is_none")]
    preview: Option<&'a super::DesignPreview>,
    // The conversation saved with a single-file design (mitcad#3289): last
    // of all, so that taking it out of the text leaves what is written
    // without it (`file/conversation.rs`). Read apart from the definition
    // like the statistics.
    #[serde(skip_serializing_if = "Option::is_none")]
    conversation: Option<&'a Value>,
}

/// A component's default material (mitcad#640).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentMaterial {
    component: ComponentUid,
    material: String,
    /// The appearance of the material its bodies get (mitcad#1055); left
    /// out: the material's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    appearance: Option<String>,
}

/// A Flat Pattern: its body and settings.
#[derive(Serialize)]
struct FlatPatternOut<'a> {
    body: BodyUid,
    #[serde(flatten)]
    def: &'a crate::sheet::flat::FlatPatternDef,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FlatPatternIn {
    body: BodyUid,
    stationary: crate::sheet::PanelId,
    #[serde(default)]
    x_axis: crate::sheet::flat::FlatXAxis,
    #[serde(default)]
    reference_side: Option<crate::sheet::SheetReferenceSide>,
    #[serde(default)]
    shown: bool,
    // Its bends' order (mitcad#3124), when set.
    #[serde(default)]
    bend_order: Vec<crate::sheet::BendId>,
    // Its frame seen from its Seen From side (mitcad#4967); left out by a
    // Flat Pattern saved before, which keeps its frame.
    #[serde(default)]
    seen_side: bool,
    // The face picked as its Fixed Face on a lofted flange's or a contour
    // roll's sheet (mitcad#5792), when one was.
    #[serde(default)]
    face: Option<String>,
}

#[derive(Serialize)]
struct ComponentOut<'a> {
    uid: ComponentUid,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_by: Option<FeatureUid>,
    // The area of New Components it was made for (mitcad#7513).
    #[serde(skip_serializing_if = "Option::is_none")]
    created_for: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<&'a ExternalLink>,
    // The library it came from (mitcad#64).
    #[serde(skip_serializing_if = "Option::is_none")]
    library: Option<&'a crate::library::LibraryRef>,
    // Its policy (mitcad#220), when not the general defaults.
    #[serde(skip_serializing_if = "Policy::is_default")]
    policy: Policy,
    // What BUILD made it of (mitcad#375).
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<&'a crate::build::BuildRecord>,
    // What a part converted to features was listed as (mitcad#1815).
    #[serde(skip_serializing_if = "Option::is_none")]
    listed: Option<&'a serde_json::Value>,
    // The referenced file an importer did not find (mitcad#2658).
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_file: Option<&'a str>,
    // The purchased items of the design it was inserted from without
    // options (mitcad#2941).
    #[serde(skip_serializing_if = "<[crate::document::PurchasedRow]>::is_empty")]
    purchased: &'a [crate::document::PurchasedRow],
    // The color chosen for it in the Browser (mitcad#3134).
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<u8>,
    // The join tolerance a copy keeps of its design (mitcad#7119).
    #[serde(skip_serializing_if = "Option::is_none")]
    join_tolerance: Option<f64>,
}

#[derive(Serialize)]
struct OccurrenceOut<'a> {
    uid: OccurrenceUid,
    component: ComponentUid,
    parent: ComponentUid,
    number: u32,
    /// Rows of the rotation and the translation; left out for the
    /// identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<[[f64; 4]; 3]>,
    #[serde(skip_serializing_if = "is_false")]
    grounded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pattern: Option<crate::features::point_pattern::PatternInstance>,
    // The condition it is shown under (mitcad#800).
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<String>,
    // Drawn see-through (mitcad#1093).
    #[serde(skip_serializing_if = "is_false")]
    transparent: bool,
    // Flexible in its parent, with its own joint values (mitcad#1793).
    #[serde(skip_serializing_if = "Option::is_none")]
    flexible: Option<crate::assembly::Flex>,
    // The folder of its parent's occurrences it is in (mitcad#2103).
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
}

fn is_root(component: &ComponentUid) -> bool {
    component.is_root()
}

#[derive(Serialize)]
struct UnitsOut {
    length: &'static str,
    angle: &'static str,
}

#[derive(Serialize)]
struct ParameterOut<'a> {
    name: &'a str,
    /// Its number (mitcad#6566), where it is not one past the one before:
    /// designs that link this one as a skeleton know the parameter by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    /// The linked design's parameter it follows (mitcad#6566).
    #[serde(skip_serializing_if = "Option::is_none")]
    linked: Option<&'a crate::document::LinkedParameter>,
    expression: &'a str,
    unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    expression_units: Option<UnitsOut>,
    /// The value when saved (mm, rad), for readers; loading evaluates the
    /// expression.
    value: f64,
    comment: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<FeatureUid>,
    // Published on the form (mitcad#2691; a favourite of P9 before it),
    // when its own flag is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<bool>,
    // A user parameter's group (mitcad#2180), when it is in one.
    #[serde(skip_serializing_if = "str::is_empty")]
    group: &'a str,
    // Limits (mitcad#665).
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<&'a str>,
    #[serde(skip_serializing_if = "is_false")]
    strict: bool,
    // Allowed values (mitcad#798).
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<&'a [String]>,
    // Its type, when set explicitly (mitcad#2691).
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    value_type: Option<&'static str>,
    // Its form properties (mitcad#2691), those set.
    #[serde(skip_serializing_if = "str::is_empty")]
    label: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    help: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    widget: Option<&'static str>,
    #[serde(skip_serializing_if = "no_texts")]
    value_labels: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "no_texts")]
    value_pictures: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "str::is_empty")]
    visible_when: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    formula: &'a str,
    // Kept per occurrence of an inserted component (mitcad#2691).
    #[serde(skip_serializing_if = "is_false")]
    per_occurrence: bool,
}

fn no_texts(map: &&BTreeMap<String, String>) -> bool {
    map.is_empty()
}

/// A parameter group's form properties (mitcad#2691), those set.
#[derive(Serialize)]
struct GroupPropertiesOut<'a> {
    #[serde(skip_serializing_if = "str::is_empty")]
    label: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    help: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    icon: &'a str,
    #[serde(skip_serializing_if = "is_false")]
    collapsed: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    visible_when: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
}

#[derive(Serialize)]
struct FeatureOut<'a> {
    uid: FeatureUid,
    name: &'a str,
    #[serde(skip_serializing_if = "is_false")]
    suppressed: bool,
    // The condition it is suppressed under (mitcad#800).
    #[serde(skip_serializing_if = "Option::is_none")]
    suppressed_when: Option<&'a str>,
    #[serde(skip_serializing_if = "is_root")]
    component: ComponentUid,
    /// Set by the user for sketches and construction features (U3).
    #[serde(skip_serializing_if = "Option::is_none")]
    visible: Option<bool>,
    /// How large a construction plane or axis is drawn, mm, where its
    /// resize handles set it (mitcad#1748): a number, or a plane's
    /// `[width, height]` (mitcad#8084).
    #[serde(skip_serializing_if = "Option::is_none")]
    display_size: Option<crate::features::construction::DisplaySize>,
    /// How far a construction plane's drawing is moved within the plane, mm
    /// along its x and y axes (mitcad#8084); left out when not.
    #[serde(skip_serializing_if = "Option::is_none")]
    display_offset: Option<[f64; 2]>,
    /// A construction plane or axis drawn at a size on the screen (Keep
    /// Screen Size, mitcad#4634); left out when not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    screen_size: bool,
    /// The folder of its component's Sketches or Construction folder it is
    /// in (mitcad#7754).
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
    /// What the importer that made it said (mitcad#170).
    #[serde(skip_serializing_if = "Option::is_none")]
    import_note: Option<&'a str>,
    /// The text of its warning the user acknowledged (mitcad#1935).
    #[serde(skip_serializing_if = "Option::is_none")]
    acknowledged_warning: Option<&'a str>,
    /// What it remembers of the pieces it split bodies into (mitcad#408).
    #[serde(skip_serializing_if = "Option::is_none")]
    split_pieces: Option<&'a [crate::features::PieceGroup]>,
    #[serde(flatten)]
    def: FeatureDef<String>,
}

#[derive(Serialize)]
struct BodyOut<'a> {
    uid: BodyUid,
    name: &'a str,
    // Attributes, when not the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    appearance: Option<&'a str>,
    // Appearances of single faces by face name (mitcad#53).
    #[serde(skip_serializing_if = "Option::is_none")]
    face_appearances: Option<&'a BTreeMap<String, String>>,
    // The face that lies on the print bed (mitcad#731).
    #[serde(skip_serializing_if = "Option::is_none")]
    print_bed_face: Option<&'a str>,
    // The direction down onto the print bed, in the body's own
    // coordinates: its print orientation when it is no face (mitcad#2910).
    #[serde(skip_serializing_if = "Option::is_none")]
    print_down: Option<[f64; 3]>,
    // Expressions the values above follow (mitcad#800).
    #[serde(skip_serializing_if = "Option::is_none")]
    appearance_expr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    material_expr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    face_appearance_exprs: Option<&'a BTreeMap<String, String>>,
    // Drawn see-through (mitcad#1093).
    #[serde(skip_serializing_if = "is_false")]
    transparent: bool,
    // The folder of the Bodies folder it is in (mitcad#1802).
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
    // The way its wood grain runs, in the body's own coordinates
    // (mitcad#4366).
    #[serde(skip_serializing_if = "Option::is_none")]
    grain: Option<[f64; 3]>,
    // The filament materials of single faces by face name (mitcad#5758).
    #[serde(skip_serializing_if = "Option::is_none")]
    face_materials: Option<&'a BTreeMap<String, String>>,
    // The relief of its appearances' height images in the 3D print
    // (mitcad#6169); older versions refuse it.
    #[serde(skip_serializing_if = "Option::is_none")]
    print_appearance: Option<&'a crate::document::PrintAppearance>,
}

#[doc(hidden)]
pub fn save(state: &DocState) -> String {
    save_with(state, &super::DesignStatistics::default(), None)
}

/// [`save`] with the design's statistics (mitcad#1088), left out while
/// nothing of them is known, and its preview (mitcad#1539), if it has one.
pub(super) fn save_with(
    state: &DocState,
    statistics: &super::DesignStatistics,
    preview: Option<&super::DesignPreview>,
) -> String {
    save_with_conversation(state, statistics, preview, None)
}

/// [`save_with`] with the conversation saved with the design
/// (mitcad#3289), if it has one: a single-file design's only.
pub(super) fn save_with_conversation(
    state: &DocState,
    statistics: &super::DesignStatistics,
    preview: Option<&super::DesignPreview>,
    conversation: Option<&Value>,
) -> String {
    save_with_shown(state, statistics, preview, conversation, None)
}

/// [`save_with_conversation`] by a document that knows which library
/// looks its bodies show (mitcad#5654, mitcad#6411,
/// `Document::looks_shown`): the set of a material's look that none shows
/// is left out as one nothing names. None: not known, the materials' looks
/// count as shown (a state read from a file alone).
pub(super) fn save_with_shown(
    state: &DocState,
    statistics: &super::DesignStatistics,
    preview: Option<&super::DesignPreview>,
    conversation: Option<&Value>,
    looks_shown: Option<&BTreeSet<String>>,
) -> String {
    let mut text = definition_text(state, looks_shown, false);
    text.push_str(&stamp_text(statistics, preview, conversation));
    text
}

#[cfg(test)]
thread_local! {
    /// How many times a definition was written as text on this thread.
    pub(crate) static DEFINITIONS_WRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The text of a design file up to its stamp ([`stamp_text`]), which ends
/// it: the definition, the long part, which a save makes once and stamps
/// once it knows whether the file changes (mitcad#7379). With
/// `own_display` a display that hides nothing is written too (`{}`), for a
/// project's design that had one (mitcad#7679).
pub(super) fn definition_text(
    state: &DocState,
    looks_shown: Option<&BTreeSet<String>>,
    own_display: bool,
) -> String {
    #[cfg(test)]
    DEFINITIONS_WRITTEN.set(DEFINITIONS_WRITTEN.get() + 1);
    let looks = library_looks_out(state, looks_shown);
    let mut text = write_file(state, &looks, own_display, |file| {
        serde_json::to_string_pretty(file).expect("the design file schema always serializes")
    });
    // The object stays open for the stamp's fields.
    let open = text
        .strip_suffix("\n}")
        .expect("a design file is an object with fields")
        .len();
    text.truncate(open);
    text
}

/// The end of a design file's text after its [`definition_text`]: the
/// statistics, the trial that writes it, the preview and the conversation,
/// those there are, and the closing of the file.
pub(super) fn stamp_text(
    statistics: &super::DesignStatistics,
    preview: Option<&super::DesignPreview>,
    conversation: Option<&Value>,
) -> String {
    let stamp = serde_json::to_string_pretty(&StampOut {
        statistics,
        written_by: super::origin::WrittenBy::this_program(),
        preview,
        conversation,
    })
    .expect("the design file schema always serializes");
    // Laid out as the object it goes on with: `{}`, or a line per field.
    match stamp.strip_prefix("{\n") {
        Some(fields) => format!(",\n{fields}\n"),
        None => "\n}\n".to_owned(),
    }
}

/// The sets fetched for library appearances that the file keeps
/// (mitcad#5142): those of the looks the design uses
/// ([`DocState::library_looks_in_use`], read from the file as written
/// without any set). A set whose look nothing uses any more stays in the
/// open design (an undo can bring the look back) but not in the file, and
/// its images go with it unless something else refers to them.
fn library_looks_out<'a>(
    state: &'a DocState,
    looks_shown: Option<&BTreeSet<String>>,
) -> Vec<&'a Appearance> {
    if state.library_looks.is_empty() {
        return Vec::new();
    }
    let rest = write_file(state, &[], false, |file| serde_json::to_value(file));
    match rest {
        Ok(rest) => state.library_looks_in_use(&rest, looks_shown),
        // Never: the schema always serializes. Nothing is left out then.
        Err(_) => state.library_looks.iter().collect(),
    }
}

/// The definition of `state` as a design file has it, with the sets of
/// `library_looks`, made into what `finish` makes of it.
fn write_file<T>(
    state: &DocState,
    library_looks: &[&Appearance],
    own_display: bool,
    finish: impl FnOnce(&FileOut<'_>) -> T,
) -> T {
    let (appearances, library_textures, images) =
        appearances_out(&state.appearances, library_looks);
    let parameters = &state.parameters;
    let context = parameters.context();
    let assembly = &state.assembly;
    // Annotations as older versions read them while they can (mitcad#702).
    let old_form = state
        .annotations
        .iter()
        .all(Annotation::is_measurement_form);
    // A parameter's form properties (mitcad#2691), the defaults for one
    // without.
    let no_form = FieldProperties::default();
    let (timeline_entries, marker_before_entry) = state.timeline_entries_file();
    let form_of = |id: ParamId| state.parameter_forms.get(&id).unwrap_or(&no_form);
    let (parameter_ids, next_parameter) = parameter_ids_out(parameters);
    let file = FileOut {
        format: FORMAT,
        // Version 3 only when base features refer to a project's B-rep store.
        version: if has_references(state) {
            VERSION
        } else {
            SINGLE_VERSION
        },
        units: UnitsOut {
            length: context.default_length_unit.symbol(),
            angle: context.default_angle_unit.symbol(),
        },
        parameters: parameters
            .iter()
            .zip(parameter_ids)
            .map(|(p, id)| ParameterOut {
                name: p.name(),
                id,
                linked: state.linked_parameters.get(&p.id()),
                expression: p.expression(),
                unit: p.unit().to_string(),
                expression_units: p.expression_context().map(|context| UnitsOut {
                    length: context.default_length_unit.symbol(),
                    angle: context.default_angle_unit.symbol(),
                }),
                value: p.value(),
                comment: p.comment(),
                owner: parameters.owner(p.id()),
                published: form_of(p.id()).published,
                group: state.parameter_groups.group_of(p.id()).unwrap_or_default(),
                min: p.limits().min.as_deref(),
                max: p.limits().max.as_deref(),
                step: p.limits().step.as_deref(),
                strict: p.limits().strict,
                values: p.limits().values.as_deref(),
                value_type: p.limits().value_type.map(ParamType::as_str),
                label: &form_of(p.id()).label,
                help: &form_of(p.id()).help,
                widget: form_of(p.id()).widget.map(Widget::as_str),
                value_labels: &form_of(p.id()).value_labels,
                value_pictures: &form_of(p.id()).value_pictures,
                visible_when: &form_of(p.id()).visible_when,
                formula: &form_of(p.id()).formula,
                per_occurrence: form_of(p.id()).per_occurrence,
            })
            .collect(),
        root_component: (assembly.root_name != ROOT_NAME).then_some(assembly.root_name.as_str()),
        components: assembly
            .components
            .iter()
            .map(|c| ComponentOut {
                uid: c.uid,
                name: &c.name,
                created_by: c.created_by,
                created_for: c.created_for,
                link: c.link.as_ref(),
                library: c.library.as_ref(),
                policy: c.policy,
                build: c.build.as_ref(),
                listed: c.listed.as_ref(),
                missing_file: c.missing_file.as_deref(),
                purchased: &c.purchased,
                color: c.color,
                join_tolerance: c.join_tolerance,
            })
            .collect(),
        occurrences: assembly
            .occurrences
            .iter()
            .map(|o| OccurrenceOut {
                uid: o.uid,
                component: o.component,
                parent: o.parent,
                number: o.number,
                // Never one that opening would refuse (mitcad#1664).
                transform: {
                    let placed = reopened_placement(&o.transform);
                    (placed != Transform::IDENTITY).then(|| matrix_rows(&placed))
                },
                grounded: o.grounded,
                visible: (!o.visible).then_some(false),
                pattern: o.pattern.clone(),
                visible_when: state.bindings.occurrence_visible_when.get(&o.uid).cloned(),
                transparent: o.transparent,
                // Without kept placements that no longer apply (mitcad#2016).
                flexible: assembly.saved_flex(o.uid),
                folder: o.folder.as_deref(),
            })
            .collect(),
        next_occurrence: next_occurrence_out(assembly),
        next_component: next_component_out(assembly),
        active_component: (!assembly.active.is_root()).then_some(assembly.active),
        features: state
            .features
            .iter()
            .map(|f| FeatureOut {
                uid: f.uid,
                name: &f.name,
                suppressed: f.suppressed,
                suppressed_when: state
                    .bindings
                    .suppressed_when
                    .get(&f.uid)
                    .map(String::as_str),
                component: f.component,
                visible: state.feature_visibility.get(&f.uid).copied(),
                display_size: state.datum_display_sizes.get(&f.uid).copied(),
                display_offset: state.datum_display_offsets.get(&f.uid).copied(),
                screen_size: state.datum_screen_sizes.contains(&f.uid),
                folder: state.feature_folder(f),
                import_note: state.import_notes.get(&f.uid).map(String::as_str),
                acknowledged_warning: state.acknowledged_warnings.get(&f.uid).map(String::as_str),
                split_pieces: state.split_pieces.get(&f.uid).map(|g| &g[..]),
                def: {
                    let mut def = f
                        .def
                        .map_params(&mut |_, id| Ok::<_, ()>(parameters.name(*id)))
                        .expect("names never fail");
                    // At the top level (mitcad#6716, mitcad#7491,
                    // mitcad#7741, W-847).
                    match &mut def {
                        FeatureDef::DerivedPart(part) => part.modeled_threads = false,
                        FeatureDef::Extrude(extrude) => {
                            extrude.direction_by_offset = None;
                            extrude.whole_profile_face = None;
                        }
                        FeatureDef::Sweep(sweep) => sweep.older_start = None,
                        _ => {}
                    }
                    def
                },
            })
            .collect(),
        found_edges: state
            .features
            .iter()
            .filter_map(|f| state.found_edges.get(&f.uid).map(|edges| (f.uid, edges)))
            .collect(),
        edge_places: state
            .features
            .iter()
            .filter_map(|f| state.edge_places.get(&f.uid).map(|places| (f.uid, places)))
            .collect(),
        modeled_threads: modeled_threads_out(state),
        linked_feature_names: state
            .assembly
            .components
            .iter()
            .filter_map(|c| c.link.as_ref()?.tree.as_ref())
            .flat_map(|tree| &tree.features)
            .filter_map(|row| Some((row.feature, row.name.as_deref()?)))
            .collect(),
        linked_failures: state
            .assembly
            .components
            .iter()
            .filter_map(|c| c.link.as_ref())
            .filter(|link| !link.failures.is_empty())
            .map(|link| (link.feature, link.failures.as_slice()))
            .collect(),
        linked_library_parts: state
            .assembly
            .components
            .iter()
            .filter_map(|c| c.link.as_ref()?.tree.as_ref())
            .flat_map(|tree| &tree.components)
            .filter_map(|made| Some((made.component, made.library?)))
            .collect(),
        linked_nested_files: state
            .assembly
            .components
            .iter()
            .filter_map(|c| c.link.as_ref()?.tree.as_ref())
            .flat_map(|tree| &tree.components)
            .filter_map(|made| Some((made.component, made.nested.as_ref()?.as_ref())))
            .collect(),
        linked_through: state.links_through(),
        linked_component_names: state
            .assembly
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.link.as_ref()?.naming.as_ref()?)))
            .collect(),
        linked_masses: state
            .assembly
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.link.as_ref()?.masses.as_slice())))
            .filter(|(_, masses)| !masses.is_empty())
            .collect(),
        library_row_dimensions: state
            .assembly
            .components
            .iter()
            .filter(|c| !c.row_dimensions.is_empty())
            .map(|c| (c.uid, c.row_dimensions.as_slice()))
            .collect(),
        last_built_parts: &state.built_parts,
        directions_by_offset: super::extrude_directions::written(state),
        whole_profile_faces: super::whole_profile_faces::written(state),
        sweeps_with_older_start: super::sweep_starts::written(state),
        directions_before_moves: state.directions_to_write(),
        next_feature: next_feature_out(state),
        next_parameter,
        bodies: state
            .body_names
            .iter()
            .map(|(uid, name)| {
                let attributes = state.body_attributes.get(uid);
                BodyOut {
                    uid: *uid,
                    name,
                    visible: attributes.filter(|a| !a.visible).map(|_| false),
                    material: attributes.and_then(|a| a.material.as_deref()),
                    appearance: attributes.and_then(|a| a.appearance.as_deref()),
                    face_appearances: attributes
                        .map(|a| &a.face_appearances)
                        .filter(|faces| !faces.is_empty()),
                    print_bed_face: attributes.and_then(|a| a.print_bed_face.as_deref()),
                    print_down: attributes.and_then(|a| a.print_down).map(|down| down.0),
                    appearance_expr: attributes.and_then(|a| a.appearance_expr.as_deref()),
                    material_expr: attributes.and_then(|a| a.material_expr.as_deref()),
                    visible_when: attributes.and_then(|a| a.visible_when.as_deref()),
                    face_appearance_exprs: attributes
                        .map(|a| &a.face_appearance_exprs)
                        .filter(|faces| !faces.is_empty()),
                    transparent: attributes.is_some_and(|a| a.transparent),
                    folder: attributes.and_then(|a| a.folder.as_deref()),
                    grain: attributes.and_then(|a| a.grain).map(|grain| grain.0),
                    face_materials: attributes
                        .map(|a| &a.face_materials)
                        .filter(|faces| !faces.is_empty()),
                    print_appearance: attributes.and_then(|a| a.print_appearance.as_ref()),
                }
            })
            .collect(),
        views: &state.named_views,
        display: (own_display || !state.display.is_default()).then_some(&state.display),
        groups: &state.groups,
        analyses: &state.analyses,
        appearances,
        images,
        render: &state.render,
        configurations: &state.configurations,
        hybrid_assembly: state.hybrid_assembly,
        join_tolerance: state.join_tolerance,
        flat_patterns: state
            .flat_patterns
            .iter()
            .map(|(body, def)| FlatPatternOut { body: *body, def })
            .collect(),
        marker: (state.marker < state.features.len()).then_some(state.marker),
        root_policy: assembly.root_policy,
        library_sources: state
            .library_sources
            .iter()
            .map(crate::build::sources::SourceOut::of)
            .collect(),
        motion_studies: &state.motion_studies,
        contact_sets: &state.contact_sets,
        property_types: &state.properties.types,
        // Only the owners the design has (computed values are never
        // stored).
        properties: state
            .properties
            .file_owners(|owner| state.property_owner_kept(owner)),
        materials: &state.materials,
        // Only the components the design has.
        component_materials: state
            .component_materials
            .iter()
            .filter(|(c, _)| c.is_root() || assembly.component(**c).is_some())
            .map(|(c, m)| ComponentMaterial {
                component: *c,
                material: m.clone(),
                appearance: state.component_appearances.get(c).cloned(),
            })
            .collect(),
        print_profiles: &state.print_profiles,
        measurements: if old_form {
            state.annotations.as_slice()
        } else {
            &[]
        },
        annotations: if old_form {
            &[]
        } else {
            state.annotations.as_slice()
        },
        annotation_text_height: state.annotation_text_height,
        purge_volumes: &state.purge_volumes,
        // Only the components the design has.
        drawings: state
            .drawings
            .iter()
            .filter(|d| assembly.exists(d.component))
            .map(|d| &**d)
            .collect(),
        image_references: &state.image_references,
        tables: &state.tables,
        comments: &state.comments,
        next_comment: next_comment_out(state),
        comment_attachments: crate::document::attachments_out(&state.comments),
        next_comment_attachment: crate::document::next_attachment_out(state),
        print_plates: &state.print_plates,
        filament_changes: &state.filament_changes,
        nozzle_assignments: &state.nozzle_assignments,
        gravity: &state.gravity,
        cam: &state.cam,
        sketch_blocks: &state.sketch_blocks,
        symbols: state.symbols.iter().map(|s| &**s).collect(),
        parameter_groups: state.parameter_groups.paths(),
        parameter_group_properties: state
            .parameter_groups
            .all_properties()
            .iter()
            .map(|(path, g)| {
                let out = GroupPropertiesOut {
                    label: &g.label,
                    help: &g.help,
                    icon: &g.icon,
                    collapsed: g.collapsed,
                    visible_when: &g.visible_when,
                    published: g.published,
                    order: g.order.iter().map(|id| parameters.name(*id)).collect(),
                };
                (path.as_str(), out)
            })
            .collect(),
        selection_sets: &state.selection_sets,
        accepted_overlaps: &state.accepted_overlaps,
        point_clouds: &state.point_clouds,
        decals: &state.decals,
        explode_views: &state.explode_views,
        drawing_book: &state.drawing_book,
        construction_sets: &state.construction_sets,
        folder_order: &state.folder_order,
        simulation: &state.simulation,
        purchased_items: &state.purchased_items,
        flow: crate::flow_data::written(
            &state.flow,
            state
                .flow_blocks()
                .map(|(component, block)| (component.to_string(), block)),
        ),
        loudspeakers: crate::driver_data::written(
            &state.drivers,
            state
                .driver_blocks()
                .map(|(component, block)| (component.to_string(), block)),
        ),
        physical_decimals: state.physical_decimals,
        property_forms: &state.property_forms,
        length_display: state.length_display,
        sketch_length_decimals: &state.sketch_length_decimals,
        sketch_length_trim: state.sketch_length_trim,
        sketch_angle_decimals: state.sketch_angle_decimals,
        sketch_angle_trim: state.sketch_angle_trim,
        assembly_positions: &state.assembly_positions,
        name_formulas: state.name_formulas.to_json(),
        library_textures,
        thousands_separator: state.thousands_separator,
        display_states: &state.display_states,
        feature_appearances: state
            .feature_appearances
            .iter()
            .filter(|(uid, _)| state.entry(**uid).is_some())
            .map(|(uid, look)| (*uid, look.as_str()))
            .collect(),
        design_instructions: &state.design_instructions,
        export_on_save: &state.export_on_save,
        mass_overrides: state
            .mass_overrides
            .iter()
            .filter(|(target, _)| state.mass_target_exists(target))
            .map(|(target, value)| crate::document::MassOverrideFile::of(target, value))
            .collect(),
        timeline_entries,
        marker_before_entry,
        notebook: state.notebook_out(),
    };
    finish(&file)
}

/// The `next_comment` a file keeps (mitcad#1119): only with comments, and
/// only where it is not one past the largest of them, which reading takes.
fn next_comment_out(state: &DocState) -> Option<u32> {
    let largest = state.comments.iter().map(|c| c.id).max()?;
    (state.next_comment > largest.saturating_add(1)).then_some(state.next_comment)
}

/// The `next_feature` a file keeps (mitcad#1320): only where it is not one
/// past the largest feature uid listed, which reading takes, so that the
/// uid of a deleted last feature is not given out again after a reload (a
/// plate item, a comment or a drawing's recorded body keeps it on purpose).
fn next_feature_out(state: &DocState) -> Option<u64> {
    let largest: u64 = state.features.iter().map(|f| f.uid.0).max().unwrap_or(0);
    (state.next_uid > largest.saturating_add(1)).then_some(state.next_uid)
}

/// The numbers the parameters keep in a file (mitcad#6566) and the one the
/// next parameter takes. A user parameter, or a linked design's, has its
/// number where it is not one past the parameter's before it; a feature's
/// own parameter, which nothing outside the design knows, is numbered
/// after the one before it when read. The next one's is given where it is
/// not one past the last one's, so that a deleted parameter's is not given
/// again.
pub(super) fn parameter_ids_out(parameters: &Parameters) -> (Vec<Option<u32>>, Option<u32>) {
    let mut next = 0u32;
    let ids = parameters
        .iter()
        .map(|p| {
            let raw = p.id().raw();
            let kept = matches!(p.kind(), ParamKind::User | ParamKind::Linked) && raw != next;
            next = if kept { raw } else { next }.saturating_add(1);
            kept.then_some(raw)
        })
        .collect();
    let after = parameters.table().next_id();
    (ids, (after > next).then_some(after))
}

/// The `next_occurrence` a file keeps (mitcad#1320), as [`next_feature_out`]
/// for occurrences.
fn next_occurrence_out(assembly: &Assembly) -> Option<u32> {
    let largest: u32 = assembly
        .occurrences
        .iter()
        .map(|o| o.uid.0)
        .max()
        .unwrap_or(0);
    (assembly.next_occurrence > largest.saturating_add(1)).then_some(assembly.next_occurrence)
}

/// The `next_component` a file keeps (mitcad#6879), as [`next_feature_out`]
/// for components.
fn next_component_out(assembly: &Assembly) -> Option<u32> {
    let largest: u32 = assembly
        .components
        .iter()
        .map(|c| c.uid.0)
        .max()
        .unwrap_or(0);
    (assembly.next_component > largest.saturating_add(1)).then_some(assembly.next_component)
}

fn no_appearances(appearances: &[Appearance]) -> bool {
    appearances.is_empty()
}

/// An embedded image in the file's `images` (mitcad#313).
#[derive(Serialize)]
struct ImageOut {
    sha256: String,
    data: ImageData,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageIn {
    sha256: String,
    data: ImageData,
}

/// A texture set fetched for a library appearance (mitcad#4092) as the
/// file keeps it: the library's id and the texture, its images by digest
/// in `images`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryTextureFile {
    appearance: String,
    texture: Texture,
}

/// The appearances as the file keeps them, the sets fetched for library
/// appearances (mitcad#4092) and the file's `images`: as before
/// mitcad#313 (each embedded image in its texture's `data`, no `images`)
/// unless an image of a map other than the base colour is embedded, one
/// image is embedded more than once or a library appearance has a set;
/// then each image is kept once in `images`, in the order of first use,
/// and the textures refer to it by its digest (`image`).
fn appearances_out<'a>(
    appearances: &'a [Appearance],
    library_looks: &[&Appearance],
) -> (
    Cow<'a, [Appearance]>,
    Vec<LibraryTextureFile>,
    Vec<ImageOut>,
) {
    let mut uses: HashMap<&str, usize> = HashMap::new();
    let mut maps = !library_looks.is_empty();
    for texture in appearances.iter().filter_map(|a| a.texture.as_ref()) {
        for (map, data) in texture.images() {
            *uses.entry(data.sha256()).or_default() += 1;
            maps |= map != BASE_COLOR;
        }
    }
    if !maps && uses.values().all(|n| *n == 1) {
        return (Cow::Borrowed(appearances), Vec::new(), Vec::new());
    }
    let mut images: Vec<ImageOut> = Vec::new();
    let mut listed = HashSet::new();
    let mut out = appearances.to_vec();
    let mut library_textures: Vec<LibraryTextureFile> = library_looks
        .iter()
        .filter_map(|a| {
            Some(LibraryTextureFile {
                appearance: a.id.clone(),
                texture: a.texture.clone()?,
            })
        })
        .collect();
    let textures = out
        .iter_mut()
        .filter_map(|a| a.texture.as_mut())
        .chain(library_textures.iter_mut().map(|l| &mut l.texture));
    for texture in textures {
        for slot in texture.slots_mut() {
            if let Some(data) = slot.data.take() {
                let sha256 = data.sha256().to_owned();
                if listed.insert(sha256.clone()) {
                    images.push(ImageOut {
                        sha256: sha256.clone(),
                        data,
                    });
                }
                *slot.image = Some(sha256);
            }
        }
    }
    (Cow::Owned(out), library_textures, images)
}

/// A texture set fetched for a library appearance (mitcad#4092), read: the
/// library's look with the texture, its images taken from the file's
/// `images`; None for an id this version's library does not have (a newer
/// version's look), which shows nothing of it.
fn library_texture_in(
    i: usize,
    value: Value,
    images: &HashMap<String, ImageData>,
) -> Result<Option<Appearance>, FileError> {
    let LibraryTextureFile {
        appearance,
        mut texture,
    } = serde_json::from_value(value).map_err(|e| schema(format!("library_textures[{i}]: {e}")))?;
    for slot in texture.slots_mut() {
        let what = slot_name(slot.map);
        let digest = slot.image.take().ok_or_else(|| {
            invalid(format!(
                "library_textures[{i}]: {what}: the image is not embedded"
            ))
        })?;
        if slot.data.is_some() {
            return Err(schema(format!(
                "library_textures[{i}]: {what}: both `data` and `image`"
            )));
        }
        *slot.data = Some(images.get(&digest).cloned().ok_or_else(|| {
            invalid(format!(
                "library_textures[{i}]: {what}: image {digest} is not in `images`"
            ))
        })?);
    }
    let Some(library) = crate::appearance::library_appearance(&appearance) else {
        return Ok(None);
    };
    let look = Appearance {
        texture: Some(texture),
        ..library.clone()
    };
    look.check()
        .map_err(|e| invalid(format!("library_textures[{i}]: {e}")))?;
    Ok(Some(look))
}

/// The file's `images` by digest, each checked: a PNG or JPEG file of at
/// most 32 MB whose SHA-256 is the one given, listed once.
fn images_in(top: &mut Map<String, Value>) -> Result<HashMap<String, ImageData>, FileError> {
    let mut images = HashMap::new();
    for (i, image) in array(top, "images", false)?.into_iter().enumerate() {
        let image: ImageIn =
            serde_json::from_value(image).map_err(|e| schema(format!("images[{i}]: {e}")))?;
        image
            .data
            .bytes()
            .map_err(|e| invalid(format!("images[{i}]: {e}")))?;
        if image.data.sha256() != image.sha256 {
            return Err(invalid(format!(
                "images[{i}]: the image's SHA-256 is {}, not {}",
                image.data.sha256(),
                image.sha256
            )));
        }
        if images.insert(image.sha256.clone(), image.data).is_some() {
            return Err(invalid(format!(
                "images[{i}]: image {} is listed more than once",
                image.sha256
            )));
        }
    }
    Ok(images)
}

/// An appearance of the file, its textures' images (`image`) taken from
/// the file's `images`, shared.
fn appearance_in(
    i: usize,
    value: Value,
    images: &HashMap<String, ImageData>,
) -> Result<Appearance, FileError> {
    let mut appearance = serde_json::from_value::<Appearance>(value)
        .map_err(|e| schema(format!("appearances[{i}]: {e}")))?;
    if let Some(texture) = appearance.texture.as_mut() {
        for slot in texture.slots_mut() {
            let Some(digest) = slot.image.take() else {
                continue;
            };
            let what = slot_name(slot.map);
            if slot.data.is_some() {
                return Err(schema(format!(
                    "appearances[{i}]: {what}: both `data` and `image`"
                )));
            }
            *slot.data = Some(images.get(&digest).cloned().ok_or_else(|| {
                invalid(format!(
                    "appearances[{i}]: {what}: image {digest} is not in `images`"
                ))
            })?);
        }
    }
    appearance
        .check()
        .map_err(|e| invalid(format!("appearances[{i}]: {e}")))?;
    Ok(appearance)
}

// Reading: the JSON value is walked, so every error can say where it is.

/// A parameter: `expression` and `unit`, or only a `value` (millimetres or
/// radians) in files written before expressions.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParameterIn {
    name: String,
    // Its number (mitcad#6566); left out, one past the one before.
    #[serde(default)]
    id: Option<u32>,
    // The linked design's parameter it follows (mitcad#6566).
    #[serde(default)]
    linked: Option<crate::document::LinkedParameter>,
    #[serde(default)]
    expression: Option<String>,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    expression_units: Option<UnitsIn>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default)]
    comment: String,
    #[serde(default)]
    owner: Option<FeatureUid>,
    // A favourite (P9): read as `published` (mitcad#2691), never written.
    #[serde(default)]
    favorite: bool,
    // Published on the form (mitcad#2691); none: as its group.
    #[serde(default)]
    published: Option<bool>,
    // A user parameter's group (mitcad#2180); none in older files.
    #[serde(default)]
    group: String,
    // Limits (mitcad#665).
    #[serde(default)]
    min: Option<String>,
    #[serde(default)]
    max: Option<String>,
    #[serde(default)]
    step: Option<String>,
    #[serde(default)]
    strict: bool,
    // Allowed values (mitcad#798): a list, or a table column as its one
    // entry, also written as the column alone (`"Screws.Size"`, mitcad#806).
    #[serde(default, deserialize_with = "values_list")]
    values: Option<Vec<String>>,
    // Its type, when set explicitly (mitcad#2691).
    #[serde(default, rename = "type")]
    value_type: Option<String>,
    // Its form properties (mitcad#2691).
    #[serde(default)]
    label: String,
    #[serde(default)]
    help: String,
    #[serde(default)]
    widget: Option<String>,
    #[serde(default)]
    value_labels: BTreeMap<String, String>,
    #[serde(default)]
    value_pictures: BTreeMap<String, String>,
    #[serde(default)]
    visible_when: String,
    #[serde(default)]
    formula: String,
    #[serde(default)]
    per_occurrence: bool,
}

/// A parameter group's form properties in the file (mitcad#2691).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupPropertiesIn {
    #[serde(default)]
    label: String,
    #[serde(default)]
    help: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    collapsed: bool,
    #[serde(default)]
    visible_when: String,
    #[serde(default)]
    published: Option<bool>,
    #[serde(default)]
    order: Vec<String>,
}

/// The allowed values of a parameter in the file: a list of expressions,
/// or a table column (`"Screws.Size"`) read as a list of that one entry.
fn values_list<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Values {
        List(Vec<String>),
        Column(String),
    }
    Ok(match Option::<Values>::deserialize(deserializer)? {
        None => None,
        Some(Values::List(list)) => Some(list),
        Some(Values::Column(column)) => Some(vec![column]),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitsIn {
    #[serde(default)]
    length: Option<String>,
    #[serde(default)]
    angle: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyIn {
    uid: BodyUid,
    name: String,
    #[serde(default = "visible")]
    visible: bool,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    appearance: Option<String>,
    #[serde(default)]
    face_appearances: BTreeMap<String, String>,
    #[serde(default)]
    print_bed_face: Option<String>,
    // The print orientation as a direction (mitcad#2910).
    #[serde(default)]
    print_down: Option<[f64; 3]>,
    // Bindings (mitcad#800).
    #[serde(default)]
    appearance_expr: Option<String>,
    #[serde(default)]
    material_expr: Option<String>,
    #[serde(default)]
    visible_when: Option<String>,
    #[serde(default)]
    face_appearance_exprs: BTreeMap<String, String>,
    // Drawn see-through (mitcad#1093).
    #[serde(default)]
    transparent: bool,
    // The folder of the Bodies folder it is in (mitcad#1802).
    #[serde(default)]
    folder: Option<String>,
    // The way its wood grain runs (mitcad#4366).
    #[serde(default)]
    grain: Option<[f64; 3]>,
    // The filament materials of single faces (mitcad#5758).
    #[serde(default)]
    face_materials: BTreeMap<String, String>,
    // The relief in the 3D print (mitcad#6169).
    #[serde(default)]
    print_appearance: Option<crate::document::PrintAppearance>,
}

fn visible() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentIn {
    uid: ComponentUid,
    name: String,
    #[serde(default)]
    created_by: Option<FeatureUid>,
    #[serde(default)]
    created_for: Option<u32>,
    #[serde(default)]
    link: Option<ExternalLink>,
    #[serde(default)]
    library: Option<crate::library::LibraryRef>,
    #[serde(default)]
    policy: Policy,
    #[serde(default)]
    build: Option<crate::build::BuildRecord>,
    #[serde(default)]
    listed: Option<serde_json::Value>,
    #[serde(default)]
    missing_file: Option<String>,
    #[serde(default)]
    purchased: Vec<crate::document::PurchasedRow>,
    #[serde(default)]
    color: Option<u8>,
    #[serde(default)]
    join_tolerance: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OccurrenceIn {
    uid: OccurrenceUid,
    component: ComponentUid,
    #[serde(default)]
    parent: ComponentUid,
    number: u32,
    #[serde(default)]
    transform: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    grounded: bool,
    #[serde(default = "visible")]
    visible: bool,
    #[serde(default)]
    pattern: Option<crate::features::point_pattern::PatternInstance>,
    #[serde(default)]
    visible_when: Option<String>,
    // Drawn see-through (mitcad#1093).
    #[serde(default)]
    transparent: bool,
    // Flexible in its parent (mitcad#1793).
    #[serde(default)]
    flexible: Option<crate::assembly::Flex>,
    // The folder of its parent's occurrences it is in (mitcad#2103).
    #[serde(default)]
    folder: Option<String>,
}

struct FeatureIn {
    uid: FeatureUid,
    name: String,
    suppressed: bool,
    /// The condition it is suppressed under (mitcad#800).
    suppressed_when: Option<String>,
    component: ComponentUid,
    visible: Option<bool>,
    /// How large a construction plane or axis is drawn (mitcad#1748).
    display_size: Option<crate::features::construction::DisplaySize>,
    /// How far a construction plane's drawing is moved (mitcad#8084).
    display_offset: Option<[f64; 2]>,
    /// Drawn at a size on the screen (Keep Screen Size, mitcad#4634).
    screen_size: bool,
    /// The folder of its component's Sketches or Construction folder it is
    /// in (mitcad#7754).
    folder: Option<String>,
    /// What the importer that made it said (mitcad#170).
    import_note: Option<String>,
    /// The text of its warning the user acknowledged (mitcad#1935).
    acknowledged_warning: Option<String>,
    /// What it remembers of the pieces of its splits (mitcad#408).
    split_pieces: Vec<crate::features::PieceGroup>,
    def: FeatureDef<String>,
    /// A sketch of rectangles and circles (`"shapes"`, early version 2):
    /// converted again with the parameter values once they are loaded, so
    /// that the stored positions are exact.
    shapes: Option<Value>,
}

const TOP_FIELDS: &[&str] = &[
    "format",
    "version",
    "units",
    "parameters",
    "root_component",
    "components",
    "occurrences",
    "active_component",
    "features",
    "found_edges",
    "edge_places",
    // The library components with Modeled Threads (mitcad#6716).
    "modeled_threads",
    // The names linked designs gave their relationships (mitcad#7367).
    "linked_feature_names",
    // What failed in the linked designs (mitcad#7658).
    "linked_failures",
    // Which components of linked designs are from libraries (mitcad#7679).
    "linked_library_parts",
    // The files that linked designs link in turn (mitcad#8096).
    "linked_nested_files",
    // What linked components took beyond their designs' files (mitcad#8165).
    "linked_through",
    // How the linked components were named (mitcad#7917).
    "linked_component_names",
    // The mass overrides of the linked designs (mitcad#8185).
    "linked_masses",
    // What the rows of copied library parts set (mitcad#8163).
    "library_row_dimensions",
    // The components that do not build, as they last built (mitcad#7978).
    "last_built_parts",
    // The extrusions that go by their offset (mitcad#7491).
    "directions_by_offset", // `extrude_directions::FIELD`
    // The extrusions of a whole face named by a piece (W-847).
    "whole_profile_faces", // `whole_profile_faces::FIELD`
    // The sweeps with their sides in two faces (mitcad#7741).
    "sweeps_with_older_start", // `sweep_starts::FIELD`
    // The directions that follow their bodies' moves (mitcad#7673).
    "directions_before_moves", // `body_directions::FIELD`
    "bodies",
    "marker",
    "views",
    "display",
    "groups",
    "analyses",
    "appearances",
    "render",
    // The configuration table (mitcad#64).
    "configurations",
    // A hybrid assembly allowed without asking (mitcad#171).
    "hybrid_assembly",
    // The joins' tolerance an importer set (mitcad#298).
    "join_tolerance",
    // Flat Patterns of sheet-metal bodies (mitcad#208).
    "flat_patterns",
    // The root component's policy (mitcad#220), when not the defaults.
    "root_policy",
    // Embedded images by digest (mitcad#313).
    "images",
    // The library parts BUILD placed (mitcad#375).
    "library_sources",
    // Motion studies and contact sets (mitcad#454).
    "motion_studies",
    "contact_sets",
    // Own property types and properties (mitcad#496).
    "property_types",
    "properties",
    // The design's materials and the components' defaults (mitcad#640).
    "materials",
    "component_materials",
    // The design's printer and process profiles (mitcad#640).
    "print_profiles",
    // Measurement objects (mitcad#649), read as annotations.
    "measurements",
    // Annotations (mitcad#702).
    "annotations",
    // Purge volumes set by hand (mitcad#705).
    "purge_volumes",
    // Drawings of the root and the components (mitcad#707).
    "drawings",
    // Image references (mitcad#782).
    "image_references",
    // Tables of data that expressions look values up in (mitcad#667).
    "tables",
    // The height of the annotations' texts (mitcad#894).
    "annotation_text_height",
    // Comments and the next comment's number (mitcad#1119).
    "comments",
    "next_comment",
    // The images of comments and replies and the next one's number
    // (mitcad#2011).
    "comment_attachments",
    "next_comment_attachment",
    // The print plates (mitcad#1050).
    "print_plates",
    // The numbers the next feature and occurrence take (mitcad#1320).
    "next_feature",
    "next_occurrence",
    // The number the next component takes (mitcad#6879).
    "next_component",
    // The number the next parameter takes (mitcad#6566).
    "next_parameter",
    // Filament changes at print heights (mitcad#1596).
    "filament_changes",
    // Nozzles assigned to filaments by hand (mitcad#6676).
    "nozzle_assignments",
    // The direction of gravity (mitcad#1713).
    "gravity",
    // CAM setups, operations and machines (mitcad#1013).
    "cam",
    // Sketch blocks (mitcad#2110).
    "sketch_blocks",
    // The user parameters' groups (mitcad#2180).
    "parameter_groups",
    // The groups' form properties (mitcad#2691).
    "parameter_group_properties",
    // Selection sets (mitcad#2192).
    "selection_sets",
    // Point clouds (mitcad#2240).
    "point_clouds",
    // Decals (mitcad#2244).
    "decals",
    // Explode views (mitcad#2113).
    "explode_views",
    // The drawing book (mitcad#2448).
    "drawing_book",
    // Construction sets (mitcad#2514).
    "construction_sets",
    // The order of the browser's folders (mitcad#8211).
    "folder_order",
    // Simulation studies (mitcad#1335).
    "simulation",
    // Purchased items (mitcad#2913).
    "purchased_items",
    // The decimals of masses, areas and volumes (mitcad#3189).
    "physical_decimals",
    // Property forms (mitcad#3247).
    "property_forms",
    // How the design shows lengths (mitcad#3252).
    "length_display",
    // The decimal places of sketch lengths by length unit (mitcad#3401).
    "sketch_length_decimals",
    // Trailing zeros of sketch lengths, the places of sketch angles and
    // their trailing zeros (mitcad#3618).
    "sketch_length_trim",
    "sketch_angle_decimals",
    "sketch_angle_trim",
    // The assembly's saved Positions (mitcad#3395).
    "assembly_positions",
    // The text formulas of component and body names (mitcad#3861).
    "name_formulas",
    // The texture sets fetched for library appearances (mitcad#4092).
    "library_textures",
    // Property values with their digits grouped by three (mitcad#4791).
    "thousands_separator",
    // Display States (mitcad#5530).
    "display_states",
    // Appearances that follow features' faces (mitcad#5754).
    "feature_appearances",
    // Design Instructions for AI assistants (mitcad#5776).
    "design_instructions",
    // The Notebook (mitcad#8137).
    "notebook",
    // Export on Save (mitcad#7241).
    "export_on_save",
    // Mass property overrides (mitcad#5822).
    "mass_overrides",
    // This Design's symbols (mitcad#6225).
    "symbols",
    // When components were made and copied (mitcad#6671).
    "timeline_entries",
    "marker_before_entry",
    // The components' flow data (mitcad#7193).
    "flow",
    // Accepted overlaps (mitcad#7242).
    "accepted_overlaps",
    // The loudspeaker drivers' data (mitcad#7998).
    "loudspeakers",
];

fn schema(message: impl Into<String>) -> FileError {
    FileError::Schema(message.into())
}

/// A part of a design file that cannot be read (mitcad#2011): `message`
/// says in words what is wrong, as the application shows it (no ids, no
/// fields); `detail`, with the field's path and the ids, goes to agents and
/// the log, as a failure's detail does (`notice::FeatureError`'s text).
fn damaged(message: String, detail: String) -> FileError {
    FileError::Invalid(
        crate::notice::FeatureError::new(message)
            .with_detail(detail)
            .text(),
    )
}

fn invalid(message: impl Into<String>) -> FileError {
    FileError::Invalid(message.into())
}

fn array(
    top: &mut Map<String, Value>,
    field: &str,
    required: bool,
) -> Result<Vec<Value>, FileError> {
    match top.remove(field) {
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(schema(format!("\"{field}\" must be an array"))),
        None if required => Err(schema(format!("missing field `{field}`"))),
        None => Ok(Vec::new()),
    }
}

/// The features that make the library components with Modeled Threads
/// (mitcad#6716): their derived parts, and the base features of those linked
/// with their components.
fn modeled_threads_out(state: &DocState) -> Vec<FeatureUid> {
    let linked: BTreeSet<FeatureUid> = state
        .assembly
        .components
        .iter()
        .filter_map(|c| c.link.as_ref())
        .filter(|link| {
            link.tree
                .as_ref()
                .and_then(|tree| tree.options.as_ref())
                .is_some_and(|options| options.modeled_threads)
        })
        .map(|link| link.feature)
        .collect();
    state
        .features
        .iter()
        .filter(|f| {
            matches!(&f.def, FeatureDef::DerivedPart(part) if part.modeled_threads)
                || linked.contains(&f.uid)
        })
        .map(|f| f.uid)
        .collect()
}

/// Gives the components the features `made` make their Modeled Threads
/// ([`modeled_threads_out`]).
fn take_modeled_threads(
    entries: &mut [Arc<FeatureEntry>],
    assembly: &mut Assembly,
    made: &BTreeSet<FeatureUid>,
) {
    for entry in entries.iter_mut().filter(|entry| made.contains(&entry.uid)) {
        if matches!(entry.def, FeatureDef::DerivedPart(_))
            && let FeatureDef::DerivedPart(part) = &mut Arc::make_mut(entry).def
        {
            part.modeled_threads = true;
        }
    }
    let linked = assembly
        .components
        .iter_mut()
        .filter_map(|c| c.link.as_mut())
        .filter(|link| made.contains(&link.feature))
        .filter_map(|link| link.tree.as_mut()?.options.as_mut());
    for options in linked {
        options.modeled_threads = true;
    }
}

fn feature_in(i: usize, value: Value) -> Result<FeatureIn, FileError> {
    let Value::Object(mut fields) = value else {
        return Err(schema(format!("features[{i}]: expected an object")));
    };
    let text = |fields: &mut Map<String, Value>, field: &str| match fields.remove(field) {
        Some(Value::String(text)) => Ok(text),
        Some(_) => Err(schema(format!(
            "features[{i}]: \"{field}\" must be a string"
        ))),
        None => Err(schema(format!("features[{i}]: missing field `{field}`"))),
    };
    let uid_text = text(&mut fields, "uid")?;
    let name = text(&mut fields, "name")?;
    let uid = uid_text
        .parse()
        .map_err(|e| schema(format!("features[{i}] ({name}): {e}")))?;
    let suppressed = match fields.remove("suppressed") {
        None => false,
        Some(Value::Bool(value)) => value,
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"suppressed\" must be true or false"
            )));
        }
    };
    let suppressed_when = match fields.remove("suppressed_when") {
        None => None,
        Some(Value::String(text)) => Some(text).filter(|t| !t.trim().is_empty()),
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"suppressed_when\" must be a string"
            )));
        }
    };
    let component = match fields.remove("component") {
        None => ComponentUid::ROOT,
        Some(Value::String(text)) => text
            .parse()
            .map_err(|e| schema(format!("features[{i}] ({name}): {e}")))?,
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"component\" must be a component id"
            )));
        }
    };
    let visible = match fields.remove("visible") {
        None => None,
        Some(Value::Bool(value)) => Some(value),
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"visible\" must be true or false"
            )));
        }
    };
    let display_size = match fields.remove("display_size") {
        None => None,
        Some(value) => {
            let size: crate::features::construction::DisplaySize = serde_json::from_value(value)
                .map_err(|_| {
                    schema(format!(
                        "features[{i}] ({name}): \"display_size\" must be a number of millimeters or [width, height]"
                    ))
                })?;
            if !size.sides().iter().all(|s| s.is_finite() && *s > 0.0) {
                return Err(schema(format!(
                    "features[{i}] ({name}): \"display_size\" must be greater than zero"
                )));
            }
            Some(size.simplified())
        }
    };
    let display_offset = match fields.remove("display_offset") {
        None => None,
        Some(value) => match serde_json::from_value::<[f64; 2]>(value) {
            Ok(offset) if offset.iter().all(|by| by.is_finite()) => {
                Some(offset).filter(|by| by.iter().any(|v| *v != 0.0))
            }
            _ => {
                return Err(schema(format!(
                    "features[{i}] ({name}): \"display_offset\" must be two numbers of millimeters"
                )));
            }
        },
    };
    let screen_size = match fields.remove("screen_size") {
        None => false,
        Some(Value::Bool(value)) => value,
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"screen_size\" must be true or false"
            )));
        }
    };
    let folder = match fields.remove("folder") {
        None => None,
        Some(Value::String(folder)) => Some(folder).filter(|f| !f.trim().is_empty()),
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"folder\" must be a string"
            )));
        }
    };
    let import_note = match fields.remove("import_note") {
        None => None,
        Some(Value::String(note)) => Some(note).filter(|n| !n.trim().is_empty()),
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"import_note\" must be a string"
            )));
        }
    };
    let acknowledged_warning = match fields.remove("acknowledged_warning") {
        None => None,
        Some(Value::String(text)) => Some(text).filter(|t| !t.is_empty()),
        Some(_) => {
            return Err(schema(format!(
                "features[{i}] ({name}): \"acknowledged_warning\" must be a string"
            )));
        }
    };
    let split_pieces = match fields.remove("split_pieces") {
        None => Vec::new(),
        Some(value) => serde_json::from_value(value)
            .map_err(|e| schema(format!("features[{i}] ({name}): split_pieces: {e}")))?,
    };
    let shapes = fields.get("shapes").cloned();
    let def = serde_json::from_value(Value::Object(fields))
        .map_err(|e| schema(format!("features[{i}] ({name}): {e}")))?;
    Ok(FeatureIn {
        uid,
        name,
        suppressed,
        suppressed_when,
        component,
        visible,
        display_size,
        display_offset,
        screen_size,
        folder,
        import_note,
        acknowledged_warning,
        split_pieces,
        def,
        shapes,
    })
}

/// The components and occurrences of a file; files without them have
/// only the root component, which holds every feature. Also the conditions
/// occurrences are shown under (mitcad#800). The occurrences whose
/// placements were a little off a rotation and were straightened
/// (mitcad#1664) are added to `straightened`.
fn assembly_in(
    top: &mut Map<String, Value>,
    straightened: &mut Vec<OccurrenceUid>,
) -> Result<(Assembly, BTreeMap<OccurrenceUid, String>), FileError> {
    let mut assembly = Assembly::default();
    let mut visible_when = BTreeMap::new();
    match top.remove("root_component") {
        None => {}
        Some(Value::String(name)) if !name.trim().is_empty() => assembly.root_name = name,
        Some(_) => return Err(schema("\"root_component\" must be a name")),
    }
    // Files without it have the general defaults (mitcad#220).
    if let Some(policy) = top.remove("root_policy") {
        assembly.root_policy =
            serde_json::from_value(policy).map_err(|e| schema(format!("root_policy: {e}")))?;
    }
    for (i, c) in array(top, "components", false)?.into_iter().enumerate() {
        let c: ComponentIn =
            serde_json::from_value(c).map_err(|e| schema(format!("components[{i}]: {e}")))?;
        if assembly.exists(c.uid) {
            return Err(invalid(format!(
                "components[{i}]: component {} is listed more than once",
                c.uid
            )));
        }
        assembly.next_component = assembly.next_component.max(c.uid.0 + 1);
        if c.color
            .is_some_and(|color| color >= crate::assembly::COMPONENT_COLORS)
        {
            return Err(invalid(format!(
                "components[{i}]: color must be 0 to {}",
                crate::assembly::COMPONENT_COLORS - 1
            )));
        }
        if c.join_tolerance.is_some_and(|t| !t.is_finite() || t < 0.0) {
            return Err(schema(format!(
                "components[{i}]: \"join_tolerance\" must be zero or a positive number"
            )));
        }
        assembly.components.push(ComponentDef {
            uid: c.uid,
            name: c.name,
            created_by: c.created_by,
            created_for: c.created_for,
            link: c.link,
            library: c.library,
            policy: c.policy,
            build: c.build,
            listed: c.listed,
            missing_file: c.missing_file,
            in_place: false,
            purchased: c.purchased,
            color: c.color,
            join_tolerance: c.join_tolerance,
            // Set from the file's `flow`.
            flow: None,
            // And from its `loudspeakers`.
            driver: None,
            // And from its `library_row_dimensions`.
            row_dimensions: Vec::new(),
        });
    }
    for (i, o) in array(top, "occurrences", false)?.into_iter().enumerate() {
        let o: OccurrenceIn =
            serde_json::from_value(o).map_err(|e| schema(format!("occurrences[{i}]: {e}")))?;
        if assembly.occurrence(o.uid).is_some() {
            return Err(invalid(format!(
                "occurrences[{i}]: occurrence {} is listed more than once",
                o.uid
            )));
        }
        let transform = match &o.transform {
            None => Transform::IDENTITY,
            Some(rows) => {
                let (transform, repaired) = from_rows_straightened(rows)
                    .map_err(|e| invalid(format!("occurrences[{i}]: {e}")))?;
                if repaired {
                    straightened.push(o.uid);
                }
                transform
            }
        };
        assembly.next_occurrence = assembly.next_occurrence.max(o.uid.0 + 1);
        if let Some(text) = o.visible_when.filter(|t| !t.trim().is_empty()) {
            visible_when.insert(o.uid, text);
        }
        assembly.occurrences.push(Occurrence {
            uid: o.uid,
            component: o.component,
            parent: o.parent,
            transform,
            grounded: o.grounded,
            visible: o.visible,
            transparent: o.transparent,
            number: o.number,
            pattern: o.pattern,
            flexible: o.flexible,
            folder: o.folder.filter(|f| !f.trim().is_empty()),
        });
    }
    // The number the next occurrence takes, kept where the largest was
    // deleted (mitcad#1320); older files have none, and a smaller one
    // than the largest listed counts on from that.
    if let Some(value) = top.remove("next_occurrence") {
        let next: u32 = value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .ok_or_else(|| schema("\"next_occurrence\" must be a number from 1"))?;
        assembly.next_occurrence = assembly.next_occurrence.max(next);
    }
    // The next component's alike (mitcad#6879).
    if let Some(value) = top.remove("next_component") {
        let next: u32 = value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .ok_or_else(|| schema("\"next_component\" must be a number from 1"))?;
        assembly.next_component = assembly.next_component.max(next);
    }
    match top.remove("active_component") {
        None => {}
        Some(value) => {
            assembly.active = serde_json::from_value(value)
                .map_err(|e| schema(format!("active_component: {e}")))?;
        }
    }
    Ok((assembly, visible_when))
}

/// Takes the top-level fields this build does not know out of a design
/// file's object and returns their names, sorted (mitcad#1132). A newer MitCad wrote them: they are ignored, so that a
/// field added later does not keep this build from opening the design,
/// and the caller warns that they were not read (saving over the file
/// drops them). Fields inside the known ones are still checked strictly.
pub(super) fn take_unknown_fields(value: &mut Value) -> Vec<String> {
    let Some(top) = value.as_object_mut() else {
        return Vec::new();
    };
    // Which trial saved it last (mitcad#5973): known, no part of the
    // definition, and nothing is lost when a save leaves it out.
    top.remove(super::origin::FIELD);
    let unknown: Vec<String> = top
        .keys()
        .filter(|k| !TOP_FIELDS.contains(&k.as_str()))
        .cloned()
        .collect();
    for field in &unknown {
        top.remove(field);
    }
    unknown
}

/// The kind of the input that marks an operation in the file whose tool is
/// kept at a distance from its Boundary (mitcad#6938).
const CONTAINMENT_MARK: &str = "tool_containment";

/// The entries of the list `key` of an object in JSON; none without it.
fn entries<'a>(value: &'a mut Value, key: &str) -> std::slice::IterMut<'a, Value> {
    match value.get_mut(key) {
        Some(Value::Array(list)) => list.iter_mut(),
        _ => Default::default(),
    }
}

/// The operations of a CAM section in JSON.
fn cam_operations(cam: &mut Value) -> impl Iterator<Item = &mut Map<String, Value>> {
    entries(cam, "setups")
        .flat_map(|setup| entries(setup, "operations"))
        .filter_map(Value::as_object_mut)
}

/// Writes the CAM section. A MitCad older than the Tool Containment and the
/// Additional Offset would ignore the two fields and cut up to the Boundary
/// itself, the tool past it: an operation with one of them gets an input of
/// a kind such a MitCad does not know, so that it opens the design without
/// its CAM and says why ([`take_cam`]). [`read_cam`] takes the mark away.
fn write_cam<S: serde::Serializer>(
    cam: &&crate::cam::CamState,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut operations = cam.setups.iter().flat_map(|s| &s.operations);
    if !operations.any(|o| o.tool_containment.is_some() || o.boundary_offset.is_some()) {
        return cam.serialize(serializer);
    }
    let mut value = serde_json::to_value(cam).map_err(serde::ser::Error::custom)?;
    for operation in cam_operations(&mut value) {
        if ["tool_containment", "boundary_offset"]
            .iter()
            .any(|field| operation.contains_key(*field))
            && let Value::Array(inputs) = operation
                .entry("inputs")
                .or_insert_with(|| Value::Array(Vec::new()))
        {
            inputs.push(serde_json::json!({"kind": CONTAINMENT_MARK}));
        }
    }
    value.serialize(serializer)
}

/// Reads a design file's CAM section (mitcad#1013) and checks it as a
/// whole: a value it cannot decode is a schema error, a section that
/// decodes but is wrong (two operations with one id) an invalid one; the
/// message says what is wrong without naming the section.
fn read_cam(mut value: Value) -> Result<crate::cam::CamState, FileError> {
    for operation in cam_operations(&mut value) {
        if let Some(Value::Array(inputs)) = operation.get_mut("inputs") {
            inputs.retain(|i| i["kind"] != CONTAINMENT_MARK);
        }
    }
    let mut cam =
        serde_json::from_value::<crate::cam::CamState>(value).map_err(|e| schema(e.to_string()))?;
    cam.check().map_err(invalid)?;
    Ok(cam)
}

/// Takes the CAM section out of a version 2 or 3 design file's object and
/// reads it (mitcad#2581): None without one. A section this build cannot
/// read (a value of another build, two operations with one id) is an
/// error of its own, what is wrong with it in words, not the file's: the
/// caller opens the design without its CAM and says why, so that the
/// model is never locked out by its CAM. The rest of the file is read and
/// checked as before.
pub(super) fn take_cam(value: &mut Value) -> Result<Option<crate::cam::CamState>, String> {
    match value.as_object_mut().and_then(|top| top.remove("cam")) {
        None | Some(Value::Null) => Ok(None),
        Some(cam) => read_cam(cam).map(Some).map_err(|e| match e {
            FileError::Schema(message) | FileError::Invalid(message) => message,
            other => other.to_string(),
        }),
    }
}

/// Reads a version 2 or 3 design file's object whose unknown top-level
/// fields [`take_unknown_fields`] took out.
pub(super) fn load(value: Value) -> Result<(DocState, Vec<String>), FileError> {
    let Value::Object(mut top) = value else {
        return Err(FileError::NotADesign);
    };
    let context = match top.remove("units") {
        None => default_context(),
        Some(units) => {
            let units: UnitsIn =
                serde_json::from_value(units).map_err(|e| schema(format!("units: {e}")))?;
            units_context(&units)?
        }
    };
    let parameters = array(&mut top, "parameters", true)?
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            serde_json::from_value::<ParameterIn>(p)
                .map_err(|e| schema(format!("parameters[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut straightened = Vec::new();
    let (mut assembly, occurrence_visible_when) = assembly_in(&mut top, &mut straightened)?;
    // Two occurrences of one component with one number, as an older Replace
    // Component left them (mitcad#6555).
    let renumbered = assembly.renumber_repeated();
    let features = array(&mut top, "features", true)?
        .into_iter()
        .enumerate()
        .map(|(i, f)| feature_in(i, f))
        .collect::<Result<Vec<_>, _>>()?;
    let bodies = array(&mut top, "bodies", false)?
        .into_iter()
        .enumerate()
        .map(|(i, b)| {
            serde_json::from_value::<BodyIn>(b).map_err(|e| schema(format!("bodies[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let views = array(&mut top, "views", false)?
        .into_iter()
        .enumerate()
        .map(|(i, v)| {
            let view = serde_json::from_value::<NamedView>(v)
                .map_err(|e| schema(format!("views[{i}]: {e}")))?;
            view.check()
                .map_err(|e| invalid(format!("views[{i}]: {e}")))?;
            Ok(view)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let display = match top.remove("display") {
        None => DisplayState::default(),
        Some(value) => serde_json::from_value::<DisplayState>(value)
            .map_err(|e| schema(format!("display: {e}")))?,
    };
    let groups = array(&mut top, "groups", false)?
        .into_iter()
        .enumerate()
        .map(|(i, g)| {
            serde_json::from_value::<TimelineGroup>(g)
                .map_err(|e| schema(format!("groups[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let analyses = array(&mut top, "analyses", false)?
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            let analysis = serde_json::from_value::<Analysis>(a)
                .map_err(|e| schema(format!("analyses[{i}]: {e}")))?;
            analysis
                .check()
                .map_err(|e| invalid(format!("analyses[{i}]: {e}")))?;
            Ok(analysis)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let images = images_in(&mut top)?;
    let mut appearances = array(&mut top, "appearances", false)?
        .into_iter()
        .enumerate()
        .map(|(i, a)| appearance_in(i, a, &images))
        .collect::<Result<Vec<_>, FileError>>()?;
    // The sets fetched for library appearances (mitcad#4092), each id once.
    let mut library_looks: Vec<Appearance> = Vec::new();
    for (i, value) in array(&mut top, "library_textures", false)?
        .into_iter()
        .enumerate()
    {
        let Some(look) = library_texture_in(i, value, &images)? else {
            continue;
        };
        if library_looks.iter().any(|l| l.id == look.id) {
            return Err(invalid(format!(
                "library_textures[{i}]: {} is listed more than once",
                look.id
            )));
        }
        library_looks.push(look);
    }
    // One copy of each image, also of one embedded twice in an older file.
    let mut shared = HashMap::new();
    for texture in appearances
        .iter_mut()
        .chain(library_looks.iter_mut())
        .filter_map(|a| a.texture.as_mut())
    {
        share_images(texture, &mut shared);
    }
    let render = match top.remove("render") {
        None => RenderSettings::default(),
        Some(value) => {
            let render = serde_json::from_value::<RenderSettings>(value)
                .map_err(|e| schema(format!("render: {e}")))?;
            render
                .check()
                .map_err(|e| invalid(format!("render: {e}")))?;
            render
        }
    };
    let configurations = match top.remove("configurations") {
        None => Configurations::default(),
        Some(value) => serde_json::from_value::<Configurations>(value)
            .map_err(|e| schema(format!("configurations: {e}")))?,
    };
    let hybrid_assembly = match top.remove("hybrid_assembly") {
        None => false,
        Some(Value::Bool(allowed)) => allowed,
        Some(_) => return Err(schema("\"hybrid_assembly\" must be true or false")),
    };
    let join_tolerance = match top.remove("join_tolerance") {
        None => None,
        Some(value) => match value.as_f64() {
            Some(t) if t.is_finite() && t > 0.0 => Some(t),
            _ => return Err(schema("\"join_tolerance\" must be a positive number")),
        },
    };
    let flat_patterns = array(&mut top, "flat_patterns", false)?
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            serde_json::from_value::<FlatPatternIn>(f)
                .map_err(|e| schema(format!("flat_patterns[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let mut library_sources = crate::build::LibrarySources::default();
    for (i, s) in array(&mut top, "library_sources", false)?
        .into_iter()
        .enumerate()
    {
        let s: crate::build::sources::SourceIn =
            serde_json::from_value(s).map_err(|e| schema(format!("library_sources[{i}]: {e}")))?;
        let source = s
            .source()
            .map_err(|e| invalid(format!("library_sources[{i}]: {e}")))?;
        if library_sources.get(source.id).is_some() {
            return Err(invalid(format!(
                "library_sources[{i}]: source {} is listed more than once",
                source.id
            )));
        }
        library_sources.0.push(source);
    }
    // Motion studies and contact sets (mitcad#454).
    let motion_studies = array(&mut top, "motion_studies", false)?
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let study = serde_json::from_value::<MotionStudy>(s)
                .map_err(|e| schema(format!("motion_studies[{i}]: {e}")))?;
            study
                .check()
                .map_err(|e| invalid(format!("motion_studies[{i}]: {e}")))?;
            Ok(study)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let contact_sets = array(&mut top, "contact_sets", false)?
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let set = serde_json::from_value::<ContactSet>(s)
                .map_err(|e| schema(format!("contact_sets[{i}]: {e}")))?;
            set.check()
                .map_err(|e| invalid(format!("contact_sets[{i}]: {e}")))?;
            Ok(set)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    // Own property types and properties (mitcad#496).
    let property_types = array(&mut top, "property_types", false)?
        .into_iter()
        .enumerate()
        .map(|(i, t)| {
            serde_json::from_value::<crate::properties::PropertyType>(t)
                .map_err(|e| schema(format!("property_types[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let property_owners = array(&mut top, "properties", false)?
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            serde_json::from_value::<crate::properties::OwnerProperties>(p)
                .map_err(|e| schema(format!("properties[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let properties = crate::properties::PropertyStore::from_file(property_types, property_owners)
        .map_err(invalid)?;
    // The design's materials and the components' defaults (mitcad#640).
    let materials = array(&mut top, "materials", false)?
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let material = serde_json::from_value::<crate::material::Material>(m)
                .map_err(|e| schema(format!("materials[{i}]: {e}")))?;
            material
                .check()
                .map_err(|e| invalid(format!("materials[{i}]: {e}")))?;
            Ok(material)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let component_materials = array(&mut top, "component_materials", false)?
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            serde_json::from_value::<ComponentMaterial>(c)
                .map_err(|e| schema(format!("component_materials[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let known_material = |id: &str| {
        crate::material::built_in_material(id).is_some() || materials.iter().any(|m| m.id == id)
    };
    // The design's printer and process profiles (mitcad#640): each valid,
    // each id once.
    let print_profiles = array(&mut top, "print_profiles", false)?
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let profile = serde_json::from_value::<crate::print_profile::PrintProfile>(p)
                .map_err(|e| schema(format!("print_profiles[{i}]: {e}")))?;
            profile
                .check()
                .map_err(|e| invalid(format!("print_profiles[{i}]: {e}")))?;
            Ok(profile)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, profile) in print_profiles.iter().enumerate() {
        if print_profiles[..i].iter().any(|p| p.id == profile.id) {
            return Err(invalid(format!(
                "print_profiles[{i}]: profile {} is listed more than once",
                profile.id
            )));
        }
    }
    // Annotations (mitcad#702), and the measurement objects older files
    // keep as `measurements` (mitcad#649), read as annotations unchanged:
    // their picks are resolved when they are asked for, so one whose pick
    // is gone loads and says why.
    let mut annotations: Vec<Annotation> = Vec::new();
    for key in ["measurements", "annotations"] {
        for (i, a) in array(&mut top, key, false)?.into_iter().enumerate() {
            let annotation = serde_json::from_value::<Annotation>(a)
                .map_err(|e| schema(format!("{key}[{i}]: {e}")))?;
            annotation
                .check()
                .map_err(|e| invalid(format!("{key}[{i}]: {e}")))?;
            if annotations.iter().any(|m| m.name == annotation.name) {
                return Err(invalid(format!(
                    "{key}[{i}]: annotation {} is listed more than once",
                    annotation.name
                )));
            }
            // Each datum letter on one label, as every edit keeps it.
            if let Some(letter) = &annotation.letter
                && let Some(other) = annotations
                    .iter()
                    .find(|m| m.letter.as_ref() == Some(letter))
            {
                return Err(invalid(format!(
                    "{key}[{i}]: datum {letter} is lettered on {} and on {}",
                    other.name, annotation.name
                )));
            }
            annotations.push(annotation);
        }
    }
    // A frame under no dimension (one deleted or renamed by an older
    // version) stands on its leader.
    crate::document::settle_frames(&mut annotations);
    // The six colours new annotations took in turn before mitcad#894 were
    // the program's, not the user's: read as Auto.
    crate::document::read_old_defaults(&mut annotations);
    let annotation_text_height = match top.remove("annotation_text_height") {
        None => None,
        Some(value) => match value.as_f64() {
            Some(h) if crate::document::check_text_height(h).is_ok() => Some(h),
            _ => {
                return Err(schema(
                    "\"annotation_text_height\" must be a height from 0.1 to 1000 mm",
                ));
            }
        },
    };
    // Comments (mitcad#1119): each as a command could have made it, each id
    // once; the next id one past the largest ever used. Their targets are
    // found when they are asked for, so one whose target is gone loads.
    // A refusal says in words what is wrong (mitcad#2011): the field and
    // the ids are its detail, for agents and the log.
    const COMMENT: &str = "a comment is damaged";
    let mut file_comments: Vec<Comment> = Vec::new();
    for (i, c) in array(&mut top, "comments", false)?.into_iter().enumerate() {
        let comment = serde_json::from_value::<Comment>(c)
            .map_err(|e| damaged(COMMENT.to_owned(), format!("comments[{i}]: {e}")))?;
        if let Some((words, e)) = comment.damage() {
            return Err(damaged(
                format!("{COMMENT}: {words}"),
                format!("comments[{i}] ({}): {e}", comment.name()),
            ));
        }
        if file_comments.iter().any(|c| c.id == comment.id) {
            return Err(damaged(
                format!("{COMMENT}: two comments have the same number"),
                format!(
                    "comments[{i}]: comment {} is listed more than once",
                    comment.name()
                ),
            ));
        }
        file_comments.push(comment);
    }
    let next_comment = match top.remove("next_comment") {
        None => 1,
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .ok_or_else(|| {
                damaged(
                    "the numbering of the comments is damaged".to_owned(),
                    "\"next_comment\" must be a number from 1".to_owned(),
                )
            })?,
    };
    let next_comment = file_comments
        .iter()
        .map(|c| c.id.saturating_add(1))
        .fold(next_comment, u32::max);
    // Their images (mitcad#2011): each on a comment or a reply of the file,
    // a PNG or JPEG of the size its fields say, each id once; the next id
    // one past the largest ever used.
    const IMAGE: &str = "an image of a comment is damaged";
    let attachment_entries = array(&mut top, "comment_attachments", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::AttachmentIn>(value)
                .map_err(|e| damaged(IMAGE.to_owned(), format!("comment_attachments[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let largest_attachment =
        crate::document::attachments_in(&mut file_comments, attachment_entries)
            .map_err(|(words, detail)| damaged(format!("{IMAGE}: {words}"), detail))?;
    let next_attachment = match top.remove("next_comment_attachment") {
        None => 1,
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n >= 1)
            .ok_or_else(|| {
                damaged(
                    "the numbering of the comments' images is damaged".to_owned(),
                    "\"next_comment_attachment\" must be a number from 1".to_owned(),
                )
            })?,
    }
    .max(largest_attachment.saturating_add(1));
    // Purge volumes set by hand (mitcad#705): each valid, each pair once. A
    // pair of a material the design no longer has is kept as it is.
    let purge_volumes = array(&mut top, "purge_volumes", false)?
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let pair = serde_json::from_value::<crate::print_purge::PurgeOverride>(p)
                .map_err(|e| schema(format!("purge_volumes[{i}]: {e}")))?;
            pair.check()
                .map_err(|e| invalid(format!("purge_volumes[{i}]: {e}")))?;
            Ok(pair)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, pair) in purge_volumes.iter().enumerate() {
        if purge_volumes[..i]
            .iter()
            .any(|p| p.from == pair.from && p.to == pair.to)
        {
            return Err(invalid(format!(
                "purge_volumes[{i}]: from {} to {} is listed more than once",
                pair.from, pair.to
            )));
        }
    }
    // The print plates (mitcad#1050): each valid, each id and name once.
    // An item whose body or occurrence is not in the design is kept.
    let print_plates = array(&mut top, "print_plates", false)?
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let plate = serde_json::from_value::<crate::print_plates::PrintPlate>(p)
                .map_err(|e| schema(format!("print_plates[{i}]: {e}")))?;
            plate
                .check()
                .map_err(|e| invalid(format!("print_plates[{i}]: {e}")))?;
            Ok(plate)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, plate) in print_plates.iter().enumerate() {
        if print_plates[..i]
            .iter()
            .any(|p| p.id == plate.id || p.name.trim().eq_ignore_ascii_case(plate.name.trim()))
        {
            return Err(invalid(format!(
                "print_plates[{i}]: plate {} is listed more than once",
                plate.name
            )));
        }
    }
    // Filament changes at print heights (mitcad#1596): each schedule
    // valid, one per plate, of a plate the design has. A material the
    // design no longer has is kept (the export says so).
    let filament_changes = array(&mut top, "filament_changes", false)?
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let schedule = serde_json::from_value::<crate::print_changes::ChangeSchedule>(s)
                .map_err(|e| schema(format!("filament_changes[{i}]: {e}")))?;
            schedule
                .check()
                .map_err(|e| invalid(format!("filament_changes[{i}]: {e}")))?;
            Ok(schedule)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, schedule) in filament_changes.iter().enumerate() {
        if filament_changes[..i]
            .iter()
            .any(|s| s.plate == schedule.plate)
        {
            return Err(invalid(format!(
                "filament_changes[{i}]: the schedule of {} is listed more than once",
                schedule.plate.as_deref().unwrap_or("the design")
            )));
        }
        if let Some(plate) = schedule.plate.as_deref()
            && !print_plates.iter().any(|p| p.id == plate)
        {
            return Err(invalid(format!(
                "filament_changes[{i}]: there is no print plate {plate}"
            )));
        }
    }
    // Nozzles assigned to filaments by hand (mitcad#6676): each entry
    // valid, one per plate, of a plate the design has. A material the
    // design no longer has is kept (nothing prints with it).
    let nozzle_assignments = array(&mut top, "nozzle_assignments", false)?
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let own = serde_json::from_value::<crate::print_nozzles::PlateNozzles>(n)
                .map_err(|e| schema(format!("nozzle_assignments[{i}]: {e}")))?;
            own.check()
                .map_err(|e| invalid(format!("nozzle_assignments[{i}]: {e}")))?;
            Ok(own)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, own) in nozzle_assignments.iter().enumerate() {
        if nozzle_assignments[..i].iter().any(|n| n.plate == own.plate) {
            return Err(invalid(format!(
                "nozzle_assignments[{i}]: a plate is listed more than once"
            )));
        }
        if let Some(plate) = own.plate.as_deref()
            && !print_plates.iter().any(|p| p.id == plate)
        {
            return Err(invalid(format!(
                "nozzle_assignments[{i}]: there is no print plate {plate}"
            )));
        }
    }
    // The direction of gravity (mitcad#1713): a unit vector, and what it
    // was taken from.
    let gravity = match top.remove("gravity") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let gravity = serde_json::from_value::<crate::gravity::Gravity>(value)
                .map_err(|e| schema(format!("gravity: {e}")))?;
            gravity
                .check()
                .map_err(|e| invalid(format!("gravity: {e}")))?;
            Some(gravity)
        }
    };
    // CAM (mitcad#1013): read tolerantly, so that fields a newer MitCad
    // adds inside the section are ignored; each machine and setup checked.
    // An input whose body or sketch is gone is kept (its toolpath says so).
    // A design file's section that cannot be read was already taken out
    // ([`take_cam`], mitcad#2581); here only one the caller left in.
    let cam = match top.remove("cam") {
        None | Some(Value::Null) => crate::cam::CamState::default(),
        Some(value) => read_cam(value).map_err(|e| match e {
            FileError::Schema(message) => schema(format!("cam: {message}")),
            FileError::Invalid(message) => invalid(format!("cam: {message}")),
            other => other,
        })?,
    };
    // The user parameters' groups (mitcad#2180): their paths, in order;
    // the parameters say which one each is in.
    let group_paths = array(&mut top, "parameter_groups", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| match value {
            Value::String(path) => Ok(path),
            _ => Err(schema(format!("parameter_groups[{i}]: not a text"))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let parameter_groups = crate::parameter_groups::ParameterGroups::from_paths(
        group_paths.iter().map(String::as_str),
    )
    .map_err(|e| invalid(format!("parameter_groups: {e}")))?;
    // Simulation studies (mitcad#1335): read tolerantly as CAM's, so that
    // fields a newer MitCad adds are ignored; each study's own values
    // checked. A body or a face that is gone is kept: the study's check
    // reports it.
    let simulation = match top.remove("simulation") {
        None | Some(Value::Null) => crate::simulation::SimulationState::default(),
        Some(value) => {
            let simulation = serde_json::from_value::<crate::simulation::SimulationState>(value)
                .map_err(|e| schema(format!("simulation: {e}")))?;
            simulation
                .check()
                .map_err(|e| invalid(format!("simulation: {e}")))?;
            simulation
        }
    };
    // Their form properties (mitcad#2691), by path; set once the
    // parameters are there.
    let group_properties: BTreeMap<String, GroupPropertiesIn> =
        match top.remove("parameter_group_properties") {
            None | Some(Value::Null) => BTreeMap::new(),
            Some(value) => serde_json::from_value(value)
                .map_err(|e| schema(format!("parameter_group_properties: {e}")))?,
        };
    // Sketch blocks (mitcad#2110): names unique, nesting without a cycle.
    let sketch_blocks = array(&mut top, "sketch_blocks", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::sketch::block::SketchBlock>(value)
                .map_err(|e| schema(format!("sketch_blocks[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::sketch::block::check_blocks(&sketch_blocks)
        .map_err(|e| invalid(format!("sketch_blocks: {e}")))?;
    // This Design's symbols (mitcad#6225): ids and names once each.
    let symbols = array(&mut top, "symbols", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            mitcad_drafting::Symbol::from_json(value)
                .map(std::sync::Arc::new)
                .map_err(|e| damaged(e, format!("symbols[{i}]")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::symbol_library::check_symbols(&symbols).map_err(|e| damaged(e, "symbols".to_owned()))?;
    // Selection sets (mitcad#2192): names once each; members whose items
    // are gone are left out once the state is read.
    let selection_sets = array(&mut top, "selection_sets", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::SelectionSet>(value)
                .map_err(|e| schema(format!("selection_sets[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (i, set) in selection_sets.iter().enumerate() {
        if set.name.trim().is_empty() {
            return Err(invalid(format!("selection_sets[{i}]: the name is empty")));
        }
        if selection_sets[..i].iter().any(|s| s.name == set.name) {
            return Err(invalid(format!(
                "selection_sets[{i}]: selection set {} is listed more than once",
                set.name
            )));
        }
    }
    // Accepted overlaps (mitcad#7242): each number once; one whose body is
    // gone loads and says so.
    let accepted_overlaps = array(&mut top, "accepted_overlaps", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let overlap = serde_json::from_value::<crate::document::AcceptedOverlap>(value)
                .map_err(|e| schema(format!("accepted_overlaps[{i}]: {e}")))?;
            overlap
                .check()
                .map_err(|e| invalid(format!("accepted_overlaps[{i}]: {e}")))?;
            Ok(overlap)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let mut numbers = BTreeSet::new();
    if let Some(i) = accepted_overlaps
        .iter()
        .position(|overlap| overlap.id == 0 || !numbers.insert(overlap.id))
    {
        return Err(invalid(format!(
            "accepted_overlaps[{i}]: an accepted overlap needs a number of its own"
        )));
    }
    // Decals (mitcad#2244): their faces are found when they are asked for,
    // so one whose face is gone loads and says why.
    let decals = array(&mut top, "decals", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let decal = serde_json::from_value::<crate::document::Decal>(value)
                .map_err(|e| schema(format!("decals[{i}]: {e}")))?;
            decal
                .check_image()
                .map_err(|e| invalid(format!("decals[{i}]: {e}")))?;
            Ok(decal)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, decal) in decals.iter().enumerate() {
        if decals[..i].iter().any(|o| o.name == decal.name) {
            return Err(invalid(format!(
                "decals[{i}]: decal {} is listed more than once",
                decal.name
            )));
        }
    }
    // Explode views (mitcad#2113): names once each, their steps checked;
    // their occurrences are checked once the assembly is read.
    let explode_views = array(&mut top, "explode_views", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let mut view = serde_json::from_value::<crate::explode::ExplodeView>(value)
                .map_err(|e| schema(format!("explode_views[{i}]: {e}")))?;
            view.check()
                .map_err(|e| invalid(format!("explode_views[{i}]: {e}")))?;
            // The steps of a file written before their identities
            // (mitcad#7285) get theirs.
            view.number_steps();
            Ok(view)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, view) in explode_views.iter().enumerate() {
        if explode_views[..i].iter().any(|v| v.name == view.name) {
            return Err(invalid(format!(
                "explode_views[{i}]: explode view {} is listed more than once",
                view.name
            )));
        }
    }
    // The drawing book (mitcad#2448): references to drawings of the design
    // and of linked designs, read tolerantly; a drawing that is gone loads
    // (the book's entries say so).
    let drawing_book = match top.remove("drawing_book") {
        None | Some(Value::Null) => crate::document::DrawingBook::default(),
        Some(value) => {
            let book = serde_json::from_value::<crate::document::DrawingBook>(value)
                .map_err(|e| schema(format!("drawing_book: {e}")))?;
            book.check()
                .map_err(|e| invalid(format!("drawing_book: {e}")))?;
            book
        }
    };
    // Construction sets (mitcad#2514): names once each, at most one
    // active; sets of components that are gone and members whose items are
    // gone are left out once the state is read.
    let construction_sets = array(&mut top, "construction_sets", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::ConstructionSet>(value)
                .map_err(|e| schema(format!("construction_sets[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::document::check_construction_sets(&construction_sets).map_err(invalid)?;
    // The order of the browser's folders (mitcad#8211).
    let folder_order: crate::document::FolderOrder = match top.remove("folder_order") {
        None => BTreeMap::new(),
        Some(value) => {
            serde_json::from_value(value).map_err(|e| schema(format!("folder_order: {e}")))?
        }
    };
    // Purchased items (mitcad#2913): kept as written; their expressions are
    // worked out when they are listed, so one the parameters do not work
    // out loads.
    let purchased_items = array(&mut top, "purchased_items", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::PurchasedItem>(value)
                .map_err(|e| schema(format!("purchased_items[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    // The components' flow data (mitcad#7193): kept as written; what is in
    // a block is looked at when it is read, so an unknown key or a value the
    // parameters do not work out loads.
    let flow = match top.remove("flow") {
        None => Default::default(),
        Some(value) => crate::flow_data::read(value)
            .map_err(|e| damaged("the design's flow data are damaged".to_owned(), e))?,
    };
    // The loudspeaker drivers' data (mitcad#7998): kept as written likewise.
    let drivers = match top.remove("loudspeakers") {
        None => Default::default(),
        Some(value) => crate::driver_data::read(value)
            .map_err(|e| damaged("the design's driver data are damaged".to_owned(), e))?,
    };
    // The decimals of masses, areas and volumes (mitcad#3189); none: the
    // automatic texts, as in designs saved before.
    let physical_decimals = match top.remove("physical_decimals") {
        None => None,
        Some(value) => match value
            .as_u64()
            .and_then(|d| u8::try_from(d).ok())
            .filter(|d| crate::document::check_physical_decimals(*d).is_ok())
        {
            Some(decimals) => Some(decimals),
            None => {
                return Err(damaged(
                    format!(
                        "the decimals of masses, areas and volumes are damaged: they are 0 to {}",
                        crate::properties::MAX_PHYSICAL_DECIMALS
                    ),
                    format!("physical_decimals: {value}"),
                ));
            }
        },
    };
    // Property forms (mitcad#3247): each valid, no name twice.
    let property_forms = array(&mut top, "property_forms", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::PropertyForm>(value)
                .map_err(|e| schema(format!("property_forms[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let property_forms = crate::document::checked_forms(property_forms).map_err(|e| {
        damaged(
            "the design's property forms are damaged".to_owned(),
            format!("property_forms: {e}"),
        )
    })?;
    // The decimal places of sketch lengths by length unit (mitcad#3401);
    // none: every unit takes the default, as in designs saved before.
    let sketch_length_decimals = match top.remove("sketch_length_decimals") {
        None | Some(Value::Null) => BTreeMap::new(),
        Some(value) => sketch_length_decimals_in(&value).ok_or_else(|| {
            damaged(
                format!(
                    "the decimal places of sketch lengths are damaged: each length unit has 0 to {}",
                    crate::document::MAX_SKETCH_LENGTH_DECIMALS
                ),
                format!("sketch_length_decimals: {value}"),
            )
        })?,
    };
    // Trailing zeros of sketch lengths and the places of sketch angles with
    // their trailing zeros (mitcad#3618); none: fixed places, four for
    // angles, as in designs saved before.
    let sketch_length_trim = sketch_choice_in(&mut top, "sketch_length_trim")?;
    let sketch_angle_trim = sketch_choice_in(&mut top, "sketch_angle_trim")?;
    let sketch_angle_decimals = match top.remove("sketch_angle_decimals") {
        None | Some(Value::Null) => crate::document::DEFAULT_SKETCH_ANGLE_DECIMALS,
        Some(value) => value
            .as_u64()
            .and_then(|p| u8::try_from(p).ok())
            .filter(|p| crate::document::check_sketch_angle_decimals(*p).is_ok())
            .ok_or_else(|| {
                damaged(
                    format!(
                        "the decimal places of sketch angles are damaged: 0 to {}",
                        crate::document::MAX_SKETCH_LENGTH_DECIMALS
                    ),
                    format!("sketch_angle_decimals: {value}"),
                )
            })?,
    };
    // The assembly's saved Positions (mitcad#3395): each valid, no name or
    // id twice. A joint or parameter a Position names that the design no
    // longer has loads: the references in that Position say so.
    let assembly_positions = array(&mut top, "assembly_positions", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let position =
                serde_json::from_value::<crate::assembly_positions::AssemblyPosition>(value)
                    .map_err(|e| schema(format!("assembly_positions[{i}]: {e}")))?;
            position.check().map_err(|e| {
                damaged(
                    "the design's saved positions are damaged".to_owned(),
                    format!("assembly_positions[{i}]: {e}"),
                )
            })?;
            Ok(position)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, position) in assembly_positions.iter().enumerate() {
        if assembly_positions[..i]
            .iter()
            .any(|p| p.id == position.id || p.name == position.name)
        {
            return Err(damaged(
                "the design's saved positions are damaged: two have one name or id".to_owned(),
                format!(
                    "assembly_positions[{i}] ({}, id {}): listed more than once",
                    position.name, position.id
                ),
            ));
        }
    }
    // The text formulas of component and body names (mitcad#3861): each
    // one that parses; the names are as saved, the formulas only follow
    // the next change of what they read.
    let name_formulas = match top.remove("name_formulas") {
        None | Some(Value::Null) => crate::document::NameFormulas::default(),
        Some(value) => crate::document::NameFormulas::from_json(value).map_err(|e| {
            damaged(
                "the formulas of component and body names are damaged".to_owned(),
                e,
            )
        })?,
    };
    // Property values with their digits grouped by three (mitcad#4791);
    // off in designs saved before.
    let thousands_separator = match top.remove("thousands_separator") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(on)) => on,
        Some(value) => {
            return Err(damaged(
                "the thousands separator of property values is damaged: true or false".to_owned(),
                format!("thousands_separator: {value}"),
            ));
        }
    };
    // Display States (mitcad#5530): names once each; none in designs saved
    // before.
    let display_states = array(&mut top, "display_states", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let saved = serde_json::from_value::<crate::document::SavedDisplay>(value)
                .map_err(|e| schema(format!("display_states[{i}]: {e}")))?;
            saved
                .check()
                .map_err(|e| invalid(format!("display_states[{i}]: {e}")))?;
            Ok(saved)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, saved) in display_states.iter().enumerate() {
        if display_states[..i].iter().any(|s| s.name == saved.name) {
            return Err(invalid(format!(
                "display_states[{i}]: display state {} is listed more than once",
                saved.name
            )));
        }
    }
    // Appearances that follow features' faces (mitcad#5754): an appearance
    // id by feature; none in designs saved before. The features are
    // checked once they are read, below.
    let feature_appearances: BTreeMap<FeatureUid, String> = match top.remove("feature_appearances")
    {
        None | Some(Value::Null) => BTreeMap::new(),
        Some(value) => serde_json::from_value(value)
            .map_err(|e| schema(format!("feature_appearances: {e}")))?,
    };
    // Design Instructions for AI assistants (mitcad#5776): text as
    // `set_design_instructions` keeps it; none in designs saved before.
    let design_instructions = match top.remove("design_instructions") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => {
            let text = crate::document::normalized_instructions(&text);
            crate::document::check_instructions(&text).map_err(|e| {
                damaged(
                    "the design's instructions for AI assistants are damaged".to_owned(),
                    format!("design_instructions: {e}"),
                )
            })?;
            text
        }
        Some(_) => {
            return Err(damaged(
                "the design's instructions for AI assistants are damaged: text".to_owned(),
                "design_instructions: not a text".to_owned(),
            ));
        }
    };
    // The Notebook (mitcad#8137): tied to the comments and the annotations
    // below; a design saved before gets a line for each comment.
    let notebook = match top.remove("notebook") {
        None | Some(Value::Null) => crate::notebook::Notebook::default(),
        Some(value) => crate::notebook::read(value).map_err(|e| {
            damaged(
                "the design's Notebook is damaged".to_owned(),
                format!("notebook: {e}"),
            )
        })?,
    };
    // Export on Save (mitcad#7241): off in designs saved before. A format
    // or an option this MitCad does not know stays as it is, unwritten; a
    // folder is checked when a file is written, not here.
    let export_on_save: crate::document::ExportOnSave = match top.remove("export_on_save") {
        None | Some(Value::Null) => Default::default(),
        Some(value) => serde_json::from_value(value).map_err(|e| {
            damaged(
                "the design's Export on Save settings are damaged".to_owned(),
                format!("export_on_save: {e}"),
            )
        })?,
    };
    // Mass property overrides (mitcad#5822): none in designs saved before;
    // their targets are checked once the features are read, below.
    let mass_overrides = array(&mut top, "mass_overrides", false)?
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            serde_json::from_value::<crate::document::MassOverrideFile>(entry)
                .map_err(|e| schema(format!("mass_overrides[{i}]: {e}")))?
                .read()
                .map_err(|e| invalid(format!("mass_overrides[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    // Drawings (mitcad#707): definitions only; their views are projected
    // when they are asked for, so one whose subject is gone loads and says
    // why.
    let drawings = array(&mut top, "drawings", false)?
        .into_iter()
        .enumerate()
        .map(|(i, d)| {
            let mut drawing = serde_json::from_value::<crate::drawing::def::Drawing>(d)
                .map_err(|e| schema(format!("drawings[{i}]: {e}")))?;
            // A drawing of before brought up to date (mitcad#4734): its
            // sheets' lines, arcs, texts and hatches into their paper
            // spaces. That fails only for a drafting whose chunk files are
            // not read yet, which a file of the older form does not have;
            // the items then stay as read, and the check below judges them.
            let _ = drawing.upgrade_drafting();
            drawing
                .check()
                .map_err(|e| invalid(format!("drawings[{i}]: {e}")))?;
            Ok(drawing)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, drawing) in drawings.iter().enumerate() {
        if drawings[..i].iter().any(|d| d.uid == drawing.uid) {
            return Err(invalid(format!(
                "drawings[{i}]: drawing {} is listed more than once",
                drawing.uid
            )));
        }
        if drawings[..i]
            .iter()
            .any(|d| d.component == drawing.component && d.name == drawing.name)
        {
            return Err(invalid(format!(
                "drawings[{i}]: two drawings of {} are named {}",
                drawing.component, drawing.name
            )));
        }
    }
    // Image references (mitcad#782): their planes are resolved when they
    // are asked for, so one whose plane is gone loads and says why.
    let image_references = array(&mut top, "image_references", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let image = serde_json::from_value::<ImageReference>(value)
                .map_err(|e| schema(format!("image_references[{i}]: {e}")))?;
            image
                .check_image()
                .map_err(|e| invalid(format!("image_references[{i}]: {e}")))?;
            Ok(image)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, image) in image_references.iter().enumerate() {
        if image_references[..i].iter().any(|o| o.name == image.name) {
            return Err(invalid(format!(
                "image_references[{i}]: image reference {} is listed more than once",
                image.name
            )));
        }
    }
    // Point clouds (mitcad#2240): names once each, whole points; a cloud
    // whose occurrence is gone is drawn in the root.
    let point_clouds = array(&mut top, "point_clouds", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let cloud = serde_json::from_value::<crate::document::PointCloud>(value)
                .map_err(|e| schema(format!("point_clouds[{i}]: {e}")))?;
            cloud
                .check()
                .map_err(|e| invalid(format!("point_clouds[{i}]: {e}")))?;
            Ok(cloud)
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    for (i, cloud) in point_clouds.iter().enumerate() {
        if point_clouds[..i].iter().any(|o| o.name == cloud.name) {
            return Err(invalid(format!(
                "point_clouds[{i}]: point cloud {} is listed more than once",
                cloud.name
            )));
        }
    }
    let marker = match top.remove("marker") {
        None => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|m| usize::try_from(m).ok())
                .ok_or_else(|| schema("\"marker\" must be a feature count"))?,
        ),
    };
    // When components were made and copied (mitcad#6671): none in designs
    // saved before; their features and occurrences are checked below.
    let timeline_entries = array(&mut top, "timeline_entries", false)?
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            serde_json::from_value::<crate::document::TimelineEntryFile>(value)
                .map_err(|e| schema(format!("timeline_entries[{i}]: {e}")))
        })
        .collect::<Result<Vec<_>, FileError>>()?;
    let marker_before_entry: Option<OccurrenceUid> = match top.remove("marker_before_entry") {
        None => None,
        Some(value) => serde_json::from_value(value)
            .map_err(|e| schema(format!("marker_before_entry: {e}")))?,
    };
    // The number the next feature takes, kept where the largest was
    // deleted (mitcad#1320); older files have none.
    let next_feature: u64 = match top.remove("next_feature") {
        None => 1,
        Some(value) => value
            .as_u64()
            .filter(|n| *n >= 1)
            .ok_or_else(|| schema("\"next_feature\" must be a number from 1"))?,
    };
    // Tables (mitcad#667), before the parameters that look values up in
    // them.
    let mut tables = Vec::new();
    for (i, table) in array(&mut top, "tables", false)?.into_iter().enumerate() {
        let table = serde_json::from_value::<crate::tables::Table>(table)
            .map_err(|e| schema(format!("tables[{i}]: {e}")))?;
        table
            .check()
            .map_err(|e| invalid(format!("tables[{i}]: {e}")))?;
        tables.push(table);
    }
    let tables =
        crate::tables::Tables::from_list(tables).map_err(|e| invalid(format!("tables: {e}")))?;

    let mut state = DocState {
        tables,
        parameter_groups,
        ..DocState::default()
    };
    let mut warnings = Vec::new();
    // How the design shows lengths (mitcad#3252); decimals as in designs
    // saved before. A display this version does not know (a later
    // version's) shows decimals: it changes only texts, so the design
    // opens and says so.
    if let Some(value) = top.remove("length_display") {
        match value
            .as_str()
            .and_then(crate::document::LengthDisplay::from_name)
        {
            Some(display) => state.length_display = display,
            None => warnings.push(
                "the design's display of lengths is unknown to this version: lengths are shown as decimals"
                    .to_owned(),
            ),
        }
    }
    // The number the next parameter takes (mitcad#6566); older files have
    // none.
    let next_parameter: u32 = match top.remove("next_parameter") {
        None => 0,
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| crate::ids::leaves_reserve(*n))
            .ok_or_else(|| {
                damaged(
                    "the numbering of the parameters is damaged".to_owned(),
                    format!("next_parameter: {value}"),
                )
            })?,
    };
    let renamed = load_parameters(
        &mut state,
        context,
        &parameters,
        next_parameter,
        &features,
        &mut warnings,
    )?;
    load_group_properties(&mut state, group_properties, &renamed, &mut warnings)?;

    // Uids first, so references can tell a missing feature from a later
    // one. Names may repeat (mitcad#1107): references go by uid.
    let mut uids = HashSet::new();
    for (i, f) in features.iter().enumerate() {
        if !uids.insert(f.uid) {
            return Err(invalid(format!(
                "features[{i}] ({}): uid {} is used more than once",
                f.name, f.uid
            )));
        }
        if f.name.trim().is_empty() {
            return Err(invalid(format!("features[{i}]: the name is empty")));
        }
    }
    let mut entries = Vec::with_capacity(features.len());
    for (i, f) in features.iter().enumerate() {
        let params = &state.parameters;
        let mut def = f
            .def
            .map_params(&mut |slot, name: &String| {
                let actual = renamed.get(name).unwrap_or(name);
                params
                    .find(actual)
                    .ok_or_else(|| format!("{slot}: parameter {name} does not exist"))
            })
            .map_err(|e| invalid(format!("features[{i}] ({}): {e}", f.name)))?;
        // A growing helix of a file written before mitcad#83 is FreeCAD's.
        if let FeatureDef::Helix(helix) = &mut def {
            helix.settle_construction(HelixConstruction::Freecad);
        }
        // A modelled thread of a file written before mitcad#1300 keeps its
        // flat ends, so that what refers to them keeps working.
        if let FeatureDef::Thread(thread) = &mut def {
            thread.settle_ends(crate::features::thread::ThreadEnds::Flat);
        }
        // So does a hole's modelled thread (mitcad#1307): a countersink
        // above it keeps its lip.
        if let FeatureDef::Hole(hole) = &mut def {
            hole.settle_thread_ends(crate::features::thread::ThreadEnds::Flat);
        }
        if let FeatureDef::SheetFace(face) = &mut def {
            face.settle(None);
        }
        crate::features::sheet_folded::settle(&mut def, None);
        if let (Some(shapes), FeatureDef::Sketch(sketch)) = (&f.shapes, &mut def)
            && let Ok(shapes) = serde_json::from_value::<Vec<LegacyShape<String>>>(shapes.clone())
        {
            let size = |name: &String| {
                params
                    .find(renamed.get(name).unwrap_or(name))
                    .and_then(|id| params.value(id))
            };
            let exact = convert(shapes, &size);
            for (entity, placed) in sketch.entities.iter_mut().zip(exact.entities) {
                entity.kind = placed.kind;
            }
            // Values that do not solve load and fail at recompute.
            let _ = settle(sketch, params);
        }
        entries.push(Arc::new(FeatureEntry {
            uid: f.uid,
            name: f.name.clone(),
            suppressed: f.suppressed,
            component: f.component,
            def,
        }));
        if let Some(visible) = f.visible {
            state.feature_visibility.insert(f.uid, visible);
        }
        // Only a construction plane's or axis's display size is kept
        // (mitcad#1748); one on another feature is left out, and so is a
        // width and a height on an axis, which has one length, and a shift
        // on anything but a plane (mitcad#8084).
        let plane = matches!(
            entries.last().expect("pushed above").def,
            FeatureDef::ConstructionPlane(_)
        );
        if let Some(size) = f.display_size
            && crate::document::has_display_size(&entries.last().expect("pushed above").def)
            && (plane || matches!(size, crate::features::construction::DisplaySize::Square(_)))
        {
            state.datum_display_sizes.insert(f.uid, size);
        }
        if let Some(offset) = f.display_offset
            && plane
        {
            state.datum_display_offsets.insert(f.uid, offset);
        }
        // Keep Screen Size too (mitcad#4634), only on a plane or an axis.
        if f.screen_size
            && crate::document::has_display_size(&entries.last().expect("pushed above").def)
        {
            state.datum_screen_sizes.insert(f.uid);
        }
        // A folder (mitcad#7754) only on a sketch or construction geometry.
        if let Some(folder) = &f.folder
            && crate::document::FeatureFolderKind::of(&entries.last().expect("pushed above").def)
                .is_some()
        {
            state.feature_folders.insert(f.uid, folder.clone());
        }
        if let Some(text) = &f.suppressed_when {
            state.bindings.suppressed_when.insert(f.uid, text.clone());
        }
        if let Some(note) = &f.import_note {
            state.import_notes.insert(f.uid, note.clone());
        }
        if let Some(text) = &f.acknowledged_warning {
            state.acknowledged_warnings.insert(f.uid, text.clone());
        }
        if !f.split_pieces.is_empty() {
            state
                .split_pieces
                .insert(f.uid, Arc::new(f.split_pieces.clone()));
        }
    }
    let feature_uids: BTreeSet<FeatureUid> = uids.iter().copied().collect();
    if let Some(value) = top.remove("found_edges") {
        let mut found: crate::recompute::FoundEdges =
            serde_json::from_value(value).map_err(|e| schema(format!("found_edges: {e}")))?;
        found.retain(|uid, edges| feature_uids.contains(uid) && !edges.is_empty());
        state.found_edges = Arc::new(found);
    }
    if let Some(value) = top.remove("edge_places") {
        let mut places: crate::recompute::EdgePlaces =
            serde_json::from_value(value).map_err(|e| schema(format!("edge_places: {e}")))?;
        places.retain(|uid, places| feature_uids.contains(uid) && !places.is_empty());
        state.edge_places = Arc::new(places);
    }
    if let Some(value) = top.remove("modeled_threads") {
        let made: BTreeSet<FeatureUid> =
            serde_json::from_value(value).map_err(|e| schema(format!("modeled_threads: {e}")))?;
        take_modeled_threads(&mut entries, &mut assembly, &made);
    }
    if let Some(value) = top.remove("linked_feature_names") {
        let mut names: BTreeMap<FeatureUid, String> = serde_json::from_value(value)
            .map_err(|e| schema(format!("linked_feature_names: {e}")))?;
        let rows = assembly
            .components
            .iter_mut()
            .filter_map(|c| c.link.as_mut()?.tree.as_mut())
            .flat_map(|tree| tree.features.iter_mut());
        for row in rows {
            row.name = names.remove(&row.feature);
        }
    }
    if let Some(value) = top.remove("linked_failures") {
        let mut failures: BTreeMap<FeatureUid, Vec<SourceFailure>> =
            serde_json::from_value(value).map_err(|e| schema(format!("linked_failures: {e}")))?;
        for link in assembly
            .components
            .iter_mut()
            .filter_map(|c| c.link.as_mut())
        {
            link.failures = failures.remove(&link.feature).unwrap_or_default();
        }
    }
    if let Some(value) = top.remove("linked_library_parts") {
        let parts: BTreeMap<ComponentUid, bool> = serde_json::from_value(value)
            .map_err(|e| schema(format!("linked_library_parts: {e}")))?;
        let made = assembly
            .components
            .iter_mut()
            .filter_map(|c| c.link.as_mut()?.tree.as_mut())
            .flat_map(|tree| tree.components.iter_mut());
        for made in made {
            made.library = parts.get(&made.component).copied();
        }
    }
    if let Some(value) = top.remove("linked_nested_files") {
        let mut files: BTreeMap<ComponentUid, Option<NestedLink>> =
            serde_json::from_value(value)
                .map_err(|e| schema(format!("linked_nested_files: {e}")))?;
        let made = assembly
            .components
            .iter_mut()
            .filter_map(|c| c.link.as_mut()?.tree.as_mut())
            .flat_map(|tree| tree.components.iter_mut());
        for made in made {
            made.nested = files.remove(&made.component);
        }
    }
    if let Some(value) = top.remove("linked_component_names") {
        let mut names: BTreeMap<ComponentUid, LinkNaming> = serde_json::from_value(value)
            .map_err(|e| schema(format!("linked_component_names: {e}")))?;
        for component in &mut assembly.components {
            if let Some(link) = component.link.as_mut() {
                link.naming = names.remove(&component.uid);
            }
        }
    }
    if let Some(value) = top.remove("linked_masses") {
        let mut masses: BTreeMap<ComponentUid, Vec<crate::document::LinkedMass>> =
            serde_json::from_value(value).map_err(|e| schema(format!("linked_masses: {e}")))?;
        for component in &mut assembly.components {
            if let Some(link) = component.link.as_mut() {
                link.masses = masses.remove(&component.uid).unwrap_or_default();
            }
        }
    }
    if let Some(value) = top.remove("library_row_dimensions") {
        let mut dimensions: BTreeMap<ComponentUid, Vec<crate::document::RowDimension>> =
            serde_json::from_value(value)
                .map_err(|e| schema(format!("library_row_dimensions: {e}")))?;
        for component in &mut assembly.components {
            component.row_dimensions = dimensions.remove(&component.uid).unwrap_or_default();
        }
    }
    if let Some(value) = top.remove("last_built_parts") {
        let built: BTreeMap<FeatureUid, BuiltPart> =
            serde_json::from_value(value).map_err(|e| schema(format!("last_built_parts: {e}")))?;
        // One without its part or its design has nothing to follow.
        let is_part = |uid: FeatureUid| {
            entries
                .iter()
                .any(|e| e.uid == uid && matches!(e.def, FeatureDef::DerivedPart(_)))
        };
        state.built_parts = built
            .into_iter()
            .filter(|(part, built)| is_part(*part) && library_sources.get(built.source).is_some())
            .collect();
    }
    if let Some(value) = top.remove(super::extrude_directions::FIELD) {
        let listed: BTreeSet<FeatureUid> = serde_json::from_value(value)
            .map_err(|e| schema(format!("{}: {e}", super::extrude_directions::FIELD)))?;
        super::extrude_directions::take(&mut entries, &listed);
    }
    if let Some(value) = top.remove(super::whole_profile_faces::FIELD) {
        let listed: BTreeSet<FeatureUid> = serde_json::from_value(value)
            .map_err(|e| schema(format!("{}: {e}", super::whole_profile_faces::FIELD)))?;
        super::whole_profile_faces::take(&mut entries, &listed);
    }
    if let Some(value) = top.remove(super::sweep_starts::FIELD) {
        let listed: BTreeSet<FeatureUid> = serde_json::from_value(value)
            .map_err(|e| schema(format!("{}: {e}", super::sweep_starts::FIELD)))?;
        super::sweep_starts::take(&mut entries, &listed);
    }
    let before_moves: BTreeMap<BodyUid, BTreeSet<String>> =
        match top.remove(crate::document::body_directions::FIELD) {
            Some(value) => serde_json::from_value(value)
                .map_err(|e| schema(format!("{}: {e}", crate::document::body_directions::FIELD)))?,
            None => BTreeMap::new(),
        };
    // Regions saved without the link their feature's path has
    // (mitcad#7083).
    crate::document::profile_links::link_saved_profiles(&mut entries);
    assembly.check(&feature_uids).map_err(invalid)?;
    // Placements a little off a rotation, straightened (mitcad#1664).
    for uid in straightened {
        warnings.push(format!(
            "the placement of {} was distorted and has been straightened \
             to a rotation and a translation",
            assembly.occurrence_name(uid)
        ));
    }
    match renumbered {
        0 => {}
        1 => warnings.push(
            "an occurrence had the same number as an earlier one of its component \
             and has been given the next free number"
                .to_owned(),
        ),
        plural_count => warnings.push(format!(
            "{plural_count} occurrences had the same numbers as earlier ones of their components \
             and have been given the next free numbers"
        )),
    }
    // (The features by uid: a search per check made loading a large
    // design quadratic in its features, mitcad#841.)
    let index = crate::feature_index::FeatureIndex::default();
    for (i, entry) in entries.iter().enumerate() {
        let ctx = CheckContext {
            uid: entry.uid,
            earlier: &entries[..i],
            all: &entries,
            index: &index,
        };
        entry
            .def
            .info()
            .check(&ctx)
            .and_then(|()| crate::joints::check_generated_references(&assembly, &ctx, &entry.def))
            .and_then(|()| {
                entry.def.active_cut_scope().map_or(Ok(()), |scope| {
                    scope.check_components(&assembly, &ctx, entry.component)
                })
            })
            .and_then(|()| check_components(&assembly, &entries, &index, entry))
            .map_err(|e| invalid(format!("features[{i}] ({}): {e}", entry.name)))?;
    }
    // Derived parts are made from the file's sources (mitcad#375).
    for (i, entry) in entries.iter().enumerate() {
        if let FeatureDef::DerivedPart(part) = &entry.def
            && library_sources.get(part.source).is_none()
        {
            return Err(invalid(format!(
                "features[{i}] ({}): library source {} is not in the file",
                entry.name, part.source
            )));
        }
    }
    state.library_sources = library_sources;
    state.features = entries;
    state.assembly = assembly;
    if let Some(value) = top.remove("linked_through") {
        let through: BTreeMap<ComponentUid, BTreeMap<String, String>> =
            serde_json::from_value(value).map_err(|e| schema(format!("linked_through: {e}")))?;
        for (component, links) in through {
            state.set_link_through(component, links);
        }
    }

    for (i, p) in parameters.iter().enumerate() {
        if let Some(owner) = p.owner.filter(|o| !uids.contains(o)) {
            return Err(invalid(format!(
                "parameters[{i}]: the owner {owner} is not a feature of the file"
            )));
        }
    }
    for (i, body) in bodies.into_iter().enumerate() {
        if !uids.contains(&body.uid.feature) {
            return Err(invalid(format!(
                "bodies[{i}]: feature {} does not exist",
                body.uid.feature
            )));
        }
        if body.name.trim().is_empty() {
            return Err(invalid(format!("bodies[{i}]: the name is empty")));
        }
        if state.body_names.insert(body.uid, body.name).is_some() {
            return Err(invalid(format!(
                "bodies[{i}]: body {} is listed more than once",
                body.uid
            )));
        }
        if let Some(id) = body.material.as_deref().filter(|id| !known_material(id)) {
            return Err(invalid(format!("bodies[{i}]: unknown material {id}")));
        }
        if let Some(face) = body
            .face_appearances
            .keys()
            .find(|face| face.parse::<crate::topo::FaceName>().is_err())
        {
            return Err(invalid(format!(
                "bodies[{i}]: {face} is no face name in face_appearances"
            )));
        }
        if let Some(face) = body
            .face_appearance_exprs
            .keys()
            .find(|face| face.parse::<crate::topo::FaceName>().is_err())
        {
            return Err(invalid(format!(
                "bodies[{i}]: {face} is no face name in face_appearance_exprs"
            )));
        }
        // Each face's filament material a face name and a known material
        // (mitcad#5758).
        if let Some(face) = body
            .face_materials
            .keys()
            .find(|face| face.parse::<crate::topo::FaceName>().is_err())
        {
            return Err(invalid(format!(
                "bodies[{i}]: {face} is no face name in face_materials"
            )));
        }
        if let Some(id) = body.face_materials.values().find(|id| !known_material(id)) {
            return Err(invalid(format!(
                "bodies[{i}]: unknown material {id} in face_materials"
            )));
        }
        if let Some(face) = body
            .print_bed_face
            .as_deref()
            .filter(|face| face.parse::<crate::topo::FaceName>().is_err())
        {
            return Err(invalid(format!(
                "bodies[{i}]: {face} is no face name in print_bed_face"
            )));
        }
        // A direction of a length, and no face beside it (mitcad#2910).
        let print_down = body
            .print_down
            .map(|down| {
                crate::document::PrintDown::of(down).ok_or_else(|| {
                    invalid(format!(
                        "bodies[{i}]: print_down must be a direction with a length"
                    ))
                })
            })
            .transpose()?;
        if print_down.is_some() && body.print_bed_face.is_some() {
            return Err(invalid(format!(
                "bodies[{i}]: a body has print_bed_face or print_down, not both"
            )));
        }
        // A grain direction of a length (mitcad#4366).
        let grain = body
            .grain
            .map(|grain| {
                crate::document::PrintDown::of(grain).ok_or_else(|| {
                    invalid(format!(
                        "bodies[{i}]: grain must be a direction with a length"
                    ))
                })
            })
            .transpose()?;
        // A print appearance within its limits (mitcad#6169).
        let mut print_appearance = body.print_appearance;
        if let Some(print) = &mut print_appearance {
            print
                .check()
                .map_err(|e| invalid(format!("bodies[{i}]: print_appearance: {e}")))?;
        }
        let attributes = BodyAttributes {
            visible: body.visible,
            material: body.material,
            appearance: body.appearance,
            face_appearances: body.face_appearances,
            print_bed_face: body.print_bed_face,
            print_down,
            appearance_expr: body.appearance_expr.filter(|t| !t.trim().is_empty()),
            material_expr: body.material_expr.filter(|t| !t.trim().is_empty()),
            visible_when: body.visible_when.filter(|t| !t.trim().is_empty()),
            face_appearance_exprs: body.face_appearance_exprs,
            transparent: body.transparent,
            folder: body.folder.filter(|f| !f.trim().is_empty()),
            grain,
            face_materials: body.face_materials,
            print_appearance,
        };
        if !attributes.is_default() {
            state.body_attributes.insert(body.uid, attributes);
        }
    }
    // The directions of a design saved before mitcad#7673 are on the bodies
    // as these lie.
    state.directions_as_read(&before_moves);
    state.marker = match marker {
        Some(m) if m > state.features.len() => {
            return Err(invalid(format!(
                "the marker {m} is past the end of the timeline ({} features)",
                state.features.len()
            )));
        }
        Some(m) => m,
        None => state.features.len(),
    };
    state
        .take_timeline_entries_file(timeline_entries, marker_before_entry)
        .map_err(|detail| {
            damaged(
                "the timeline's entries of made and copied components do not fit the design"
                    .to_owned(),
                detail,
            )
        })?;
    // One past the largest uid listed, or the file's `next_feature` when it
    // is past that (mitcad#1320): a deleted last feature's uid stays unused.
    state.next_uid = state
        .features
        .iter()
        .map(|f| f.uid.0 + 1)
        .max()
        .unwrap_or(1)
        .max(next_feature);
    for (i, view) in views.iter().enumerate() {
        if views[..i].iter().any(|v| v.name == view.name) {
            return Err(invalid(format!(
                "views[{i}]: named view {} is listed more than once",
                view.name
            )));
        }
    }
    state.named_views = views;
    state.display = display;
    for (i, group) in groups.iter().enumerate() {
        if let Some(missing) = group
            .features
            .iter()
            .find(|uid| state.position(**uid).is_none())
        {
            return Err(invalid(format!(
                "groups[{i}] ({}): feature {missing} does not exist",
                group.name
            )));
        }
    }
    state.groups = groups;
    state.normalize_groups();
    // Analyses (mitcad#41): their references are resolved when they are
    // asked for, so one whose plane is gone loads and says why.
    for (i, analysis) in analyses.iter().enumerate() {
        if analyses[..i].iter().any(|a| a.name == analysis.name) {
            return Err(invalid(format!(
                "analyses[{i}]: analysis {} is listed more than once",
                analysis.name
            )));
        }
    }
    state.analyses = analyses;
    // Motion studies and contact sets (mitcad#454): names once each, keys
    // of joints' free motions, occurrences where their paths say.
    for (i, study) in motion_studies.iter().enumerate() {
        if motion_studies[..i].iter().any(|s| s.name == study.name) {
            return Err(invalid(format!(
                "motion_studies[{i}]: motion study {} is listed more than once",
                study.name
            )));
        }
        for key in &study.keys {
            let motions = state
                .entry(key.joint)
                .and_then(|e| crate::document::joint_motions(&e.def));
            if !motions.is_some_and(|m| m.contains(&key.motion)) {
                return Err(invalid(format!(
                    "motion_studies[{i}] ({}): {} has no free motion {}",
                    study.name, key.joint, key.motion
                )));
            }
        }
    }
    for (i, set) in contact_sets.iter().enumerate() {
        if contact_sets[..i].iter().any(|s| s.name == set.name) {
            return Err(invalid(format!(
                "contact_sets[{i}]: contact set {} is listed more than once",
                set.name
            )));
        }
        for path in &set.occurrences {
            crate::joints::path_component(&state.assembly, ComponentUid::ROOT, &path.0)
                .map_err(|e| invalid(format!("contact_sets[{i}] ({}): {e}", set.name)))?;
        }
    }
    state.motion_studies = motion_studies;
    state.contact_sets = contact_sets;
    state.properties = properties;
    // Appearances (mitcad#46): ids of their own, not the library's; one the
    // library took only later (the filament colours) gets a free id at the
    // end (`free_library_appearance_ids`, mitcad#1133).
    for (i, appearance) in appearances.iter().enumerate() {
        let id = &appearance.id;
        if !crate::appearance::valid_id(id) {
            return Err(invalid(format!(
                "appearances[{i}]: {id} is no appearance id"
            )));
        }
        if crate::appearance::library_appearance(id).is_some()
            && !crate::appearance::library_id_taken_later(id)
        {
            return Err(invalid(format!(
                "appearances[{i}]: {id} is a library appearance's id"
            )));
        }
        if appearances[..i].iter().any(|a| a.id == *id) {
            return Err(invalid(format!(
                "appearances[{i}]: appearance {id} is listed more than once"
            )));
        }
    }
    state.appearances = appearances;
    state.library_looks = library_looks;
    // Materials (mitcad#640): each id once; components' defaults of
    // components the file has, by materials it knows.
    for (i, material) in materials.iter().enumerate() {
        if materials[..i].iter().any(|m| m.id == material.id) {
            return Err(invalid(format!(
                "materials[{i}]: material {} is listed more than once",
                material.id
            )));
        }
    }
    for (i, c) in component_materials.into_iter().enumerate() {
        if !c.component.is_root() && state.assembly.component(c.component).is_none() {
            return Err(invalid(format!(
                "component_materials[{i}]: there is no component {}",
                c.component
            )));
        }
        if !known_material(&c.material) {
            return Err(invalid(format!(
                "component_materials[{i}]: unknown material {}",
                c.material
            )));
        }
        // An appearance the design and the library do not have (a file
        // edited by hand) is dropped with a warning, as setting it refuses
        // it: the component shows its material's appearance.
        if let Some(look) = c.appearance {
            if state.look(&look).is_some() {
                state.component_appearances.insert(c.component, look);
            } else {
                warnings.push(format!(
                    "component_materials[{i}]: there is no appearance {look}; the component \
                     shows its material's"
                ));
            }
        }
        if state
            .component_materials
            .insert(c.component, c.material)
            .is_some()
        {
            return Err(invalid(format!(
                "component_materials[{i}]: component {} is listed more than once",
                c.component
            )));
        }
    }
    state.materials = materials;
    // A material's own filament colour from before (mitcad#1055): an
    // appearance of its list.
    let coloured: Vec<usize> = state
        .materials
        .iter()
        .enumerate()
        .filter(|(_, m)| m.filament.contains_key("filament_colour"))
        .map(|(i, _)| i)
        .collect();
    for i in coloured {
        let mut material = state.materials[i].clone();
        state.adopt_filament_colour(&mut material, false);
        state.materials[i] = material;
    }
    state.print_profiles = print_profiles;
    state.annotations = annotations;
    state.annotation_text_height = annotation_text_height;
    state.comments = file_comments;
    state.next_comment = next_comment;
    state.next_attachment = next_attachment;
    state.take_notebook(notebook);
    state.purge_volumes = purge_volumes;
    state.print_plates = print_plates;
    state.filament_changes = filament_changes;
    state.nozzle_assignments = nozzle_assignments;
    state.gravity = gravity;
    state.cam = cam;
    state.sketch_blocks = sketch_blocks;
    state.symbols = symbols;
    state.accepted_overlaps = accepted_overlaps;
    state.selection_sets = selection_sets;
    state.prune_selection_sets();
    state.decals = decals;
    // Explode views (mitcad#2113): of components that exist, the
    // occurrences their steps move where their paths say. What a step takes
    // its direction or axis from may be gone (deleted, or moved out of the
    // view's component): the edits keep such a path, and the step says that
    // its geometry is gone (mitcad#6658).
    for (i, view) in explode_views.iter().enumerate() {
        if !state.assembly.exists(view.component) {
            return Err(invalid(format!(
                "explode_views[{i}] ({}): there is no component {}",
                view.name, view.component
            )));
        }
        for step in &view.steps {
            for path in step.moved_paths() {
                crate::joints::path_component(&state.assembly, view.component, &path.0)
                    .map_err(|e| invalid(format!("explode_views[{i}] ({}): {e}", view.name)))?;
            }
        }
    }
    state.explode_views = explode_views;
    state.drawing_book = drawing_book;
    state.construction_sets = construction_sets;
    state.purchased_items = purchased_items;
    state.take_read_flow(flow, &mut warnings);
    state.take_read_drivers(drivers, &mut warnings);
    state.physical_decimals = physical_decimals;
    state.property_forms = property_forms;
    state.sketch_length_decimals = sketch_length_decimals;
    state.sketch_length_trim = sketch_length_trim;
    state.sketch_angle_decimals = sketch_angle_decimals;
    state.sketch_angle_trim = sketch_angle_trim;
    state.assembly_positions = assembly_positions;
    for uid in name_formulas.components.keys() {
        if !uid.is_root() && state.assembly.component(*uid).is_none() {
            return Err(invalid(format!(
                "name_formulas: there is no component {uid}"
            )));
        }
    }
    state.name_formulas = name_formulas;
    for (uid, appearance) in &feature_appearances {
        if state.entry(*uid).is_none() {
            return Err(invalid(format!(
                "feature_appearances: there is no feature {uid}"
            )));
        }
        if appearance.trim().is_empty() {
            return Err(invalid(format!(
                "feature_appearances: the appearance of {uid} is empty"
            )));
        }
    }
    state.feature_appearances = feature_appearances;
    for (i, (target, value)) in mass_overrides.into_iter().enumerate() {
        if !state.mass_target_exists(&target) {
            return Err(invalid(format!(
                "mass_overrides[{i}]: the body, component or occurrence does not exist"
            )));
        }
        if state.mass_overrides.insert(target, value).is_some() {
            return Err(invalid(format!(
                "mass_overrides[{i}]: its target is listed more than once"
            )));
        }
    }
    state.thousands_separator = thousands_separator;
    state.display_states = display_states;
    state.design_instructions = design_instructions;
    state.export_on_save = export_on_save;
    state.prune_construction_sets();
    state.take_read_folder_order(folder_order);
    state.simulation = simulation;
    for (i, drawing) in drawings.iter().enumerate() {
        if !state.assembly.exists(drawing.component) {
            return Err(invalid(format!(
                "drawings[{i}]: there is no component {}",
                drawing.component
            )));
        }
    }
    state.drawings = drawings.into_iter().map(Into::into).collect();
    state.image_references = image_references;
    state.point_clouds = point_clouds;
    state.render = render;
    // The configuration table (mitcad#64): rows of the file's parameters,
    // under the names they were loaded with.
    let mut configurations = configurations;
    if !renamed.is_empty() {
        for name in configurations
            .parameters
            .iter_mut()
            .chain(&mut configurations.options)
        {
            if let Some(new) = renamed.get(name) {
                new.clone_into(name);
            }
        }
        // The rules' conditions, options and expressions (mitcad#799).
        for rule in &mut configurations.rules {
            if let Some(when) = rule.when.as_mut() {
                *when = rename_names(when, &renamed);
            }
            for action in rule.then.iter_mut().chain(&mut rule.otherwise) {
                if let Some(option) = action.option.as_mut()
                    && let Some(new) = renamed.get(option.as_str())
                {
                    new.clone_into(option);
                }
                // The options of an `in_table` action (mitcad#806).
                if let Some(columns) = action.columns.as_mut() {
                    *columns = std::mem::take(columns)
                        .into_iter()
                        .map(|(option, column)| {
                            (renamed.get(&option).cloned().unwrap_or(option), column)
                        })
                        .collect();
                }
                for list in [&mut action.values, &mut action.exclude]
                    .into_iter()
                    .flatten()
                {
                    for text in list.iter_mut() {
                        *text = rename_names(text, &renamed);
                    }
                }
                for text in [
                    &mut action.min,
                    &mut action.max,
                    &mut action.step,
                    &mut action.require,
                ]
                .into_iter()
                .flatten()
                {
                    *text = rename_names(text, &renamed);
                }
            }
        }
        for row in &mut configurations.rows {
            row.values = std::mem::take(&mut row.values)
                .into_iter()
                .map(|(name, expression)| {
                    let name = renamed.get(&name).cloned().unwrap_or(name);
                    (name, rename_names(&expression, &renamed))
                })
                .collect();
        }
    }
    // A table of the old form (selectors, before mitcad#798) opens as a
    // closed table whose options are new text parameters.
    let (_, migrated) = crate::document::configurations::migrate(
        &mut configurations,
        &mut state.parameters,
        &Configurations::default(),
    )
    .map_err(|e| invalid(format!("configurations: {e}")))?;
    warnings.extend(migrated);
    if let Some(problem) = configurations.problems(&state.parameters).first() {
        return Err(invalid(format!("configurations: {problem}")));
    }
    state.configurations = configurations;
    state.hybrid_assembly = hybrid_assembly;
    state.join_tolerance = join_tolerance;
    // Flat Patterns (mitcad#208): evaluated when asked for, so one whose
    // body or panel is gone loads and says why.
    for (i, f) in flat_patterns.into_iter().enumerate() {
        let def = crate::sheet::flat::FlatPatternDef {
            stationary: f.stationary,
            x_axis: f.x_axis,
            reference_side: f
                .reference_side
                .unwrap_or(crate::sheet::SheetReferenceSide::Front),
            shown: f.shown,
            bend_order: f.bend_order,
            seen_side: f.seen_side,
            face: f.face,
        };
        if state.flat_patterns.insert(f.body, def).is_some() {
            return Err(invalid(format!(
                "flat_patterns[{i}]: body {} is listed more than once",
                f.body
            )));
        }
    }
    // One shown at a time: the first shown one. An interference check is
    // never shown (mitcad#2664): a file that leaves its `visible` out does
    // not hide the shown one with it.
    let mut shown = false;
    for analysis in &mut state.analyses {
        analysis.visible = analysis.visible && analysis.def.is_drawn() && !shown;
        shown = shown || analysis.visible;
    }
    settle_unitless_slots(&mut state, &mut warnings);
    // Bindings (mitcad#800): those of occurrences the file has, and every
    // bound value as its expression gives it with the file's parameters.
    state.bindings.occurrence_visible_when = occurrence_visible_when;
    if !renamed.is_empty() {
        state.edit_binding_texts(|text| *text = rename_names(text, &renamed));
        // And the formulas of names (mitcad#3861).
        state
            .name_formulas
            .edit_texts(|text| *text = rename_names(text, &renamed));
    }
    free_library_appearance_ids(&mut state, &mut warnings);
    state.settle_bindings();
    Ok((state, warnings))
}

/// The design's own appearances whose ids the library took only later
/// (mitcad#1133: the `filament_*` colours,
/// `appearance::library_id_taken_later`; another library id is refused
/// above) keep their values under a free id, the first of `<id>_2`, `<id>_3`, …
/// that no appearance and no reference uses, and under a free name when
/// the library's has theirs (`<name> (2)`). Every reference follows: the
/// bodies' and faces' appearances, the materials' default and list, the
/// components' appearances and the bindings' quoted texts (`'filament_red'`).
/// One warning per renamed appearance. A parameter's text that spells the
/// old id is a value of its own and names the library's from now on.
fn free_library_appearance_ids(state: &mut DocState, warnings: &mut Vec<String>) {
    use crate::appearance::{library, library_id_taken_later};
    let clashing: Vec<String> = state
        .appearances
        .iter()
        .filter(|a| library_id_taken_later(&a.id))
        .map(|a| a.id.clone())
        .collect();
    if clashing.is_empty() {
        return;
    }
    let mut ids: BTreeSet<String> = library()
        .iter()
        .chain(&state.appearances)
        .map(|a| a.id.clone())
        .collect();
    ids.extend(state.body_attributes.values().flat_map(|attributes| {
        attributes
            .appearance
            .iter()
            .chain(attributes.face_appearances.values())
            .cloned()
    }));
    ids.extend(state.materials.iter().flat_map(|m| m.appearance_list()));
    ids.extend(state.component_appearances.values().cloned());
    ids.extend(state.feature_appearances.values().cloned());
    let mut names: BTreeSet<String> = library()
        .iter()
        .chain(&state.appearances)
        .map(|a| a.name.clone())
        .collect();
    for old in clashing {
        let new = (2..)
            .map(|n| format!("{old}_{n}"))
            .find(|id| ids.insert(id.clone()))
            .expect("an unused appearance id exists");
        let follow = |id: &mut String| {
            if *id == old {
                new.clone_into(id);
            }
        };
        for appearance in &mut state.appearances {
            if appearance.id != old {
                continue;
            }
            appearance.id.clone_from(&new);
            if library().iter().any(|a| a.name == appearance.name) {
                let name = appearance.name.clone();
                appearance.name = (2..)
                    .map(|n| format!("{name} ({n})"))
                    .find(|candidate| names.insert(candidate.clone()))
                    .expect("an unused appearance name exists");
            }
        }
        for attributes in state.body_attributes.values_mut() {
            attributes.appearance.iter_mut().for_each(follow);
            attributes.face_appearances.values_mut().for_each(follow);
        }
        for material in &mut state.materials {
            material.appearance.iter_mut().for_each(follow);
            material.appearances.iter_mut().for_each(follow);
        }
        state.component_appearances.values_mut().for_each(follow);
        state.feature_appearances.values_mut().for_each(follow);
        let quoted: Vec<(String, String)> = ['\'', '"']
            .into_iter()
            .map(|q| (format!("{q}{old}{q}"), format!("{q}{new}{q}")))
            .collect();
        state.edit_binding_texts(|text| {
            for (from, to) in &quoted {
                if text.contains(from.as_str()) {
                    *text = text.replace(from.as_str(), to);
                }
            }
        });
        warnings.push(format!(
            "appearance {old} of this design is now {new}: the library has an appearance {old}"
        ));
    }
}

/// Count, factor and fraction slots are unitless (mitcad#662). A file from
/// before keeps their parameters in a length unit, whose value in
/// millimetres each slot read as its number. A slot's own parameter that
/// only unitless slots of its feature use, that no other parameter refers
/// to and that no configuration sets becomes unitless with that number:
/// its expression stays when it gives the same number without a unit,
/// else the number replaces it (with a warning when the expression named
/// parameters). Any other parameter keeps its unit with a warning, and the
/// slot reads its number as before.
fn settle_unitless_slots(state: &mut DocState, warnings: &mut Vec<String>) {
    // Each parameter's uses: the feature, its name, the slot and whether
    // the slot is unitless.
    let mut uses: BTreeMap<ParamId, Vec<(FeatureUid, String, String, bool)>> = BTreeMap::new();
    for entry in &state.features {
        let _ = entry.def.map_params(&mut |slot, id: &ParamId| {
            uses.entry(*id).or_default().push((
                entry.uid,
                entry.name.clone(),
                slot.to_owned(),
                slot_unit(slot).is_unitless(),
            ));
            Ok::<_, ()>(())
        });
    }
    for (id, uses) in uses {
        let Some((_, feature, slot, _)) = uses.iter().find(|u| u.3) else {
            continue;
        };
        let Some(param) = state.parameters.get(id) else {
            continue;
        };
        if param.unit().is_unitless() {
            continue;
        }
        let name = param.name().to_owned();
        let value = param.value();
        let owner = state.parameters.owner(id);
        let own = uses
            .iter()
            .all(|(uid, _, _, unitless)| *unitless && Some(*uid) == owner);
        if !own
            || !state.parameters.table().dependents(id).is_empty()
            || state.configurations.parameters.contains(&name)
        {
            warnings.push(format!(
                "{feature} {slot}: parameter {name} is {} ({}) in a slot that takes a \
                 unitless number; the slot reads it as {}: give the parameter no unit, or use \
                 another one",
                describe(param.unit()),
                param.formatted_value(DEFAULT_DECIMALS),
                short_number(value)
            ));
            continue;
        }
        let expression = param.expression().to_owned();
        let references = !param.expr().is_constant();
        let same = state
            .parameters
            .table()
            .evaluate(&expression, Unit::NONE)
            .is_ok_and(|q| (q.value - value).abs() <= 1e-9 * value.abs().max(1.0));
        let number = short_number(value);
        let new = if same { &expression } else { &number };
        // Limits in a length unit (mitcad#665) keep it a length.
        if let Err(error) = state.parameters.update(id, new, Unit::NONE) {
            warnings.push(format!(
                "{feature} {slot}: parameter {name} keeps its unit in a slot that takes a \
                 unitless number ({error}); the slot reads it as {number}"
            ));
            continue;
        }
        if !same && references {
            warnings.push(format!(
                "{feature} {slot}: parameter {name} is now unitless with the number it gave, \
                 {number}; its expression “{expression}” gives another number without a unit"
            ));
        }
    }
}

/// The shortest decimal within 1e-12 (relative) of `value`: a count saved
/// in inches as `0.11811023622047245 in` is 3, not 3.0000000000000004.
fn short_number(value: f64) -> String {
    (0..16)
        .map(|decimals| format_number(value, decimals))
        .find(|text| {
            text.parse::<f64>()
                .is_ok_and(|v| (v - value).abs() <= 1e-12 * value.abs().max(1.0))
        })
        .unwrap_or_else(|| value_to_expression(value, Unit::NONE))
}

/// A file's decimal places of sketch lengths (mitcad#3401): an object of
/// length units by their symbols (`"in": 6`), each 0 to
/// [`crate::document::MAX_SKETCH_LENGTH_DECIMALS`]; None when it is not.
fn sketch_length_decimals_in(value: &Value) -> Option<BTreeMap<String, u8>> {
    value
        .as_object()?
        .iter()
        .map(|(symbol, places)| {
            let unit = crate::document::sketch_decimals_unit(symbol)?;
            let places = places
                .as_u64()
                .and_then(|p| u8::try_from(p).ok())
                .filter(|p| crate::document::check_sketch_length_decimals(*p).is_ok())?;
            Some((unit.symbol().to_owned(), places))
        })
        .collect()
}

/// Whether the sketch angles' places are the default (mitcad#3618): left
/// out of the file then.
fn is_default_angle_decimals(places: &u8) -> bool {
    *places == crate::document::DEFAULT_SKETCH_ANGLE_DECIMALS
}

/// A file's trailing-zero choice of sketch numbers (mitcad#3618), taken
/// out of `top`: false when left out, damaged when not true or false.
fn sketch_choice_in(top: &mut Map<String, Value>, field: &str) -> Result<bool, FileError> {
    match top.remove(field) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(on)) => Ok(on),
        Some(value) => Err(damaged(
            "the trailing zeros of sketch numbers are damaged: true or false".to_owned(),
            format!("{field}: {value}"),
        )),
    }
}

/// The default units of a file.
fn units_context(units: &UnitsIn) -> Result<EvalContext, FileError> {
    let mut context = default_context();
    if let Some(text) = &units.length {
        context.default_length_unit = Unit::parse(text)
            .ok()
            .and_then(|u| match (u.length(), u.angle()) {
                (Some((unit, 1)), None) => Some(unit),
                _ => None,
            })
            .ok_or_else(|| invalid(format!("units: “{text}” is not a length unit")))?;
    }
    if let Some(text) = &units.angle {
        context.default_angle_unit = Unit::parse(text)
            .ok()
            .and_then(|u| match (u.length(), u.angle()) {
                (None, Some((unit, 1))) => Some(unit),
                _ => None,
            })
            .ok_or_else(|| invalid(format!("units: “{text}” is not an angle unit")))?;
    }
    Ok(context)
}

/// Builds the parameters. Files from before expressions store values: they
/// become expressions in millimetres, or degrees when a feature uses the
/// parameter as an angle, and names that are now reserved (`m`, `E`, `in`,
/// ...) are renamed with a warning. Returns the renames.
fn load_parameters(
    state: &mut DocState,
    context: EvalContext,
    parameters: &[ParameterIn],
    next_parameter: u32,
    features: &[FeatureIn],
    warnings: &mut Vec<String>,
) -> Result<HashMap<String, String>, FileError> {
    let mut angles = HashSet::new();
    for f in features {
        let _ = f.def.map_params(&mut |slot, name: &String| {
            if slot_unit(slot) == Unit::DEG {
                angles.insert(name.clone());
            }
            Ok::<_, ()>(())
        });
    }
    let mut taken: HashSet<String> = parameters.iter().map(|p| p.name.clone()).collect();
    let mut renamed = HashMap::new();
    let mut seen = HashSet::new();
    let mut specs = Vec::with_capacity(parameters.len());
    // The number the next one takes when it has none of its own
    // (mitcad#6566). One that does not increase (a file put together from
    // two) is numbered on from the one before it.
    let mut next_id = 0u32;
    for (i, p) in parameters.iter().enumerate() {
        let at = |message: String| invalid(format!("parameters[{i}]: {message}"));
        let id = p.id.map_or(next_id, |id| id.max(next_id));
        if !crate::ids::leaves_reserve(id) {
            return Err(damaged(
                "the numbering of the parameters is damaged".to_owned(),
                format!("parameters[{i}].id: {id}"),
            ));
        }
        next_id = id + 1;
        if p.name.is_empty() {
            return Err(at("the name is empty".to_owned()));
        }
        if !seen.insert(p.name.as_str()) {
            return Err(at(format!("parameter {} already exists", p.name)));
        }
        // A name that is now reserved: in files from before expressions a
        // unit, function or constant (`m`, `E`); with an expression only a
        // name reserved since mitcad#663 (`Max`, `pi`, `sum`), as any other
        // reserved name (`mm`, `sin`) was never valid there and is refused.
        let renamable = p.expression.is_none() || is_newly_reserved(&p.name);
        let legacy = if renamable {
            legacy_name(&p.name, &taken)
        } else {
            None
        };
        let name = match legacy {
            Some(new) => {
                warnings.push(format!(
                    "parameter {} is renamed to {new}: {} is a unit, function \
                     or constant in expressions",
                    p.name, p.name
                ));
                taken.insert(new.clone());
                renamed.insert(p.name.clone(), new.clone());
                new
            }
            None => p.name.clone(),
        };
        let spec = match (&p.expression, p.value) {
            (Some(expression), _) => {
                let unit = Unit::parse(p.unit.as_deref().unwrap_or(""))
                    .map_err(|e| at(format!("unit: {e}")))?;
                ParamSpec::user(&name, expression, unit)
            }
            (None, Some(value)) => {
                if p.unit.is_some() {
                    return Err(at("a unit needs an expression".to_owned()));
                }
                let unit = if angles.contains(&p.name) {
                    Unit::DEG
                } else {
                    Unit::MM
                };
                ParamSpec::user(&name, &value_to_expression(value, unit), unit)
            }
            (None, None) => {
                return Err(schema(format!(
                    "parameters[{i}]: missing field `expression`"
                )));
            }
        };
        let expression_context = p
            .expression_units
            .as_ref()
            .map(units_context)
            .transpose()
            .map_err(|e| at(format!("expression_units: {e}")))?;
        // Limits (mitcad#665).
        let value_type = match p.value_type.as_deref() {
            None => None,
            Some(text) => {
                Some(ParamType::parse(text).ok_or_else(|| at(format!("type: no type {text}")))?)
            }
        };
        let limits = ParamLimits {
            min: p.min.clone(),
            max: p.max.clone(),
            step: p.step.clone(),
            strict: p.strict,
            values: p.values.clone(),
            value_type,
        };
        let mut spec = spec
            .with_comment(&p.comment)
            .with_expression_context(expression_context)
            .with_limits(limits);
        if p.linked.is_some() && p.owner.is_none() {
            spec.kind = ParamKind::Linked;
        }
        specs.push((ParamId::from_raw(id), spec, p.owner));
    }
    // The expressions use the new names.
    if !renamed.is_empty() {
        for (_, spec, _) in &mut specs {
            spec.expression = rename_names(&spec.expression, &renamed);
        }
    }
    let index_of = |name: &str| {
        parameters
            .iter()
            .position(|p| renamed.get(&p.name).unwrap_or(&p.name) == name)
    };
    // They look values up in the design's tables (mitcad#667).
    let tables = state.tables.source();
    let built = Parameters::build_saved(context, specs, next_parameter, tables);
    state.parameters = built.map_err(|e| {
        let name = match &e {
            TableError::InvalidName(name)
            | TableError::ReservedName(name)
            | TableError::DuplicateName(name)
            | TableError::TableName(name) => Some(name.as_str()),
            TableError::Parse { parameter, .. } | TableError::Eval { parameter, .. } => {
                Some(parameter.as_str())
            }
            TableError::Limit { parameter, .. } => Some(parameter.as_str()),
            _ => None,
        };
        match name.and_then(index_of) {
            Some(i) => invalid(format!("parameters[{i}]: {e}")),
            None => invalid(format!("parameters: {e}")),
        }
    })?;
    // The linked designs' parameters (mitcad#6566) with what they follow.
    for p in parameters.iter().filter(|p| p.owner.is_none()) {
        if let Some(linked) = &p.linked
            && let Some(id) = state
                .parameters
                .find(renamed.get(&p.name).unwrap_or(&p.name))
        {
            state.linked_parameters.insert(id, linked.clone());
        }
    }
    // The form properties (mitcad#2691); a favourite of an older file
    // (P9) is published.
    for (i, p) in parameters.iter().enumerate() {
        let widget = match p.widget.as_deref() {
            None => None,
            Some(text) => Some(
                Widget::parse(text)
                    .ok_or_else(|| invalid(format!("parameters[{i}].widget: no widget {text}")))?,
            ),
        };
        let mut form = FieldProperties {
            published: p.published.or(p.favorite.then_some(true)),
            label: p.label.clone(),
            help: p.help.clone(),
            widget,
            value_labels: p.value_labels.clone(),
            value_pictures: p.value_pictures.clone(),
            visible_when: p.visible_when.clone(),
            formula: p.formula.clone(),
            per_occurrence: p.per_occurrence,
        };
        if form.is_empty() {
            continue;
        }
        if !renamed.is_empty() {
            form.edit_expressions(|text| *text = rename_names(text, &renamed));
        }
        if let Some(id) = state
            .parameters
            .find(renamed.get(&p.name).unwrap_or(&p.name))
        {
            state.parameter_forms.insert(id, form);
        }
    }
    // The user parameters' groups (mitcad#2180): a model parameter's is
    // left out, as a command never gives it one.
    for (i, p) in parameters.iter().enumerate() {
        if p.group.is_empty() {
            continue;
        }
        let group = crate::parameter_groups::group_path(&p.group)
            .map_err(|e| invalid(format!("parameters[{i}].group: {e}")))?;
        if let Some(id) = state
            .parameters
            .find(renamed.get(&p.name).unwrap_or(&p.name))
            && state
                .parameters
                .get(id)
                .is_some_and(|param| param.kind() == crate::expr::ParamKind::User)
        {
            state.parameter_groups.set(id, &group);
        }
    }
    Ok(renamed)
}

/// Sets the parameter groups' form properties of the file (mitcad#2691)
/// once the parameters are there: a group that does not exist, and a name
/// in an order that is no parameter of the group, are left out with a
/// warning.
fn load_group_properties(
    state: &mut DocState,
    properties: BTreeMap<String, GroupPropertiesIn>,
    renamed: &HashMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<(), FileError> {
    for (path, g) in properties {
        let path = crate::parameter_groups::group_path(&path)
            .map_err(|e| invalid(format!("parameter_group_properties: {e}")))?;
        if !path.is_empty() && !state.parameter_groups.contains(&path) {
            warnings.push(format!(
                "the form properties of the parameter group {path} are left out: there is no \
                 such group"
            ));
            continue;
        }
        let mut order = Vec::with_capacity(g.order.len());
        for name in &g.order {
            let id = state
                .parameters
                .find(renamed.get(name).unwrap_or(name))
                .filter(|id| state.parameter_groups.group_of(*id).unwrap_or_default() == path);
            match id {
                Some(id) => order.push(id),
                None => warnings.push(format!(
                    "the order of the parameter group {path} leaves out {name}: it is not in \
                     the group"
                )),
            }
        }
        let visible_when = if renamed.is_empty() {
            g.visible_when
        } else {
            rename_names(&g.visible_when, renamed)
        };
        let published = if path.is_empty() { None } else { g.published };
        state.parameter_groups.set_properties(
            &path,
            GroupProperties {
                label: g.label,
                help: g.help,
                icon: g.icon,
                collapsed: g.collapsed,
                visible_when,
                published,
                order,
            },
        );
    }
    Ok(())
}
