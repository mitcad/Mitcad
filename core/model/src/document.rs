// SPDX-License-Identifier: MIT
//! The parametric part document: the definition state (parameters, the
//! timeline with its marker, body names), the commands that change it, undo
//! and redo, and the results of the last recompute.
//!
//! Every command works on a copy of the definition state and replaces it
//! only when the command succeeds, so a rejected command changes nothing.
//! The replaced state goes onto the undo stack with a label; the state is
//! cheap to copy (features are shared until changed), and recompute reuses
//! cached results, so undo and redo are fast. After each command the
//! document recomputes and names new bodies (`Body1`, ...).
//!
//! Every state the document takes has a revision number, which undo and
//! redo take back with the state, so the document can tell whether it is
//! the state last saved (P8) without comparing design files.
//!
//! A command computes its new state before it takes it, so a computation
//! cancelled through the document's monitor (P7, [`Document::set_monitor`])
//! rejects the command like any other error: the state, the undo and redo
//! steps, the revision and the results stay as they were.

pub(crate) mod bodies;
// Browser and timeline (U3).
mod browser;
// Which features keep a display size (mitcad#1748): the design file reads it.
pub(crate) use browser::has_display_size;
// The user's preference which features hide the sketches they use
// (mitcad#2393, mitcad#3414).
pub use browser::UsedSketchHiding;
pub(crate) mod components;
pub(crate) mod copy;
// What a copied component keeps besides its features (mitcad#6935).
pub use copy::{CopiedItems, LeftOut};
mod datums;
mod point_patterns;
// Named views (U5).
mod views;
// The Origin folder, Isolate and favourite parameters (P9).
mod display;
// What the view shows with Isolate on (mitcad#4280): the Visible bodies export.
pub(crate) use display::instance_shown;
// Timeline groups (P9).
mod groups;
// Analyses kept in the document (mitcad#41).
mod analyses;
// Appearances kept in the document (mitcad#46).
mod appearances;
// Joints between occurrences (mitcad#55).
mod joints;
// Library components and configuration tables (mitcad#64).
pub(crate) mod library_parts;
pub use library_parts::{LibraryChange, LibraryPart, PartsListRow};
// Configurations: options, the cascade of rules, `configure` (mitcad#797).
pub(crate) mod configurations;
pub use configurations::ConfigurationsSet;
// Tables in configurations: rows generated from a table, options moved by
// a table edit (mitcad#806).
pub(crate) mod configuration_tables;
// Move Features into a Component (mitcad#171).
pub(crate) mod move_features;
pub use move_features::{MoveConflict, MoveGroup, MovePlan, MovedGroup, PlannedGroup};
// What the importers say about the features they made (mitcad#170).
mod import_notes;
pub use import_notes::{feature_level, feature_notices, feature_notices_placed, remark_notices};
pub use import_notes::{status_message as noted_message, status_text as noted_status};
// Sheet-metal Flat Patterns kept in the document (mitcad#208).
mod flat_patterns;
// Design policy: per-component creation and link permissions (mitcad#220).
mod policy;
pub use policy::{PolicyItem, PolicyReport};
// Moving an occurrence to another parent (mitcad#219).
mod reparent;
pub use reparent::{Carried, MovedOccurrence, ReparentPlan};
// Body edges and vertices in a sketch's plane (mitcad#256).
mod plane_geometry;
pub use plane_geometry::PlaneShape;
// Features added many at once (the IFC import, mitcad#273).
mod feature_batch;
pub use feature_batch::FeatureBatch;
// Motion studies and contact sets (mitcad#454).
mod motion;
pub use joints::Driven;
pub use joints::JointPose;
pub(crate) use motion::joint_motions;
pub use motion::{JointValues, MotionOutcome};
// Motion links between joints (mitcad#466).
mod motion_links;
// Bodies moved into another component on the timeline (mitcad#465).
mod body_transfer;
pub use body_transfer::TransferDestination;
// Typed property sets (mitcad#496).
pub(crate) mod properties;
pub use properties::PropertyTypeChange;
// Reorient Design (mitcad#502).
mod reorient;
pub use reorient::ReorientReport;
// Mount frames of any part and placing a part by one (mitcad#525).
mod mounts;
pub(crate) use mounts::listed_mounts;
pub use mounts::{
    EdgePlace, FrameAt, GridPlace, GridZones, Inserted, MountAim, MountAt, MountFrame, MountInput,
    MountOptions, MountPlan, MountPreview, MountSource, PlacedLook,
};
// Materials as objects, component default materials (mitcad#640).
pub(crate) mod materials;
pub use materials::{AppearanceChoice, DeletedMaterial, MaterialSource};
// Printer and process profiles, the Print property sets and what a body
// prints with (mitcad#640, part 3).
mod print_settings;
pub use print_settings::{EffectivePrint, PrintFrom, PrintTarget, print_key_name};
// The design's copies of library materials and profiles (mitcad#640, part
// 4).
mod print_library;
pub use print_library::LibraryUpdate;
// Importing a slicer's print settings (mitcad#640, part 5).
pub(crate) mod print_import;
pub use print_import::read_print_file;
// Materials and print profiles listed, edited and chosen where they live
// (mitcad#655).
pub(crate) mod library_items;
pub(crate) use library_items::write_atomic as write_library_file;
pub use library_items::{MaterialWrite, library_kind, with_warnings, writable_library};
// What a design's copy changes from its library item (mitcad#7111).
mod library_changes;
// Annotations: dimensions and notes kept in the design (mitcad#702), grown
// from the measurement objects of mitcad#649.
pub(crate) mod annotations;
pub use annotations::normalized_color;
pub use annotations::{
    AUTO_COLOR, Annotation, AnnotationFormat, AnnotationPlane, Characteristic, DatumNeed,
    GeometricTolerance, MAX_DECIMALS, MaterialCondition, MeasureKind, MeasurePick, Measurement,
    NewMeasurement, OLD_DEFAULT_COLORS, ShownBodies, TEXT_HEIGHTS, Tolerance,
    automatic_text_height, check_text_height, datum_letter,
};
pub(crate) use annotations::{
    check_format, check_frame, check_tolerance, read_old_defaults, settle_frames,
};
// Purge volumes on filament changes: the table of the filament slots and
// the pairs set by hand (mitcad#705).
mod purge_volumes;
pub use purge_volumes::PurgeChange;
pub use purge_volumes::purge_defaults_json;
// Drawings kept in the root's and components' Drawings folders (mitcad#707).
mod drawings;
// A body's print bed face, which the 3D print export turns down onto the
// plate (mitcad#731).
mod print_bed;
pub use print_bed::{PrintBedDown, PrintBedFace, PrintOrientation};
// Runtime caches kept beside the results, one per type (mitcad#777).
mod side_caches;
// Redefine Sketch Plane: a sketch moved to another plane and placed there
// (mitcad#787).
mod sketch_plane;
pub use sketch_plane::SketchPlaneChange;
// Image references: images placed on planes and faces to model from
// (mitcad#782).
pub(crate) mod image_references;
pub use image_references::{
    CalibrationPoint, EmbeddedImage, ImageEdit, ImageReference, ImageSize, ImageSource, ImageTarget,
};
// Appearance, material, suppression and visibility from expressions of
// parameters (mitcad#800).
mod bindings;
pub use bindings::{BindingKind, Bindings};
// Options of inserted components: library parts, linked designs and BUILD
// parts as expressions of the design's parameters (mitcad#801).
mod component_options;
pub use component_options::{ComponentOptions, OptionsChange, OptionsChanged};
// Tables of data that expressions look values up in (mitcad#667).
mod tables;
// Save Component as Design: a component written as a design of its own,
// optionally replaced by a link to it (mitcad#1057).
pub(crate) mod save_component;
pub use save_component::{CutKind, CutReference, SaveComponentOptions, SavedComponent};
// Convert Mesh's Faceted solid hides the mesh body it was made from in the
// step that adds it (mitcad#1082).
pub(crate) mod mesh_convert;
// Comments: notes pinned to features, faces, edges and points for an AI
// agent, addressed and resolved (mitcad#1119).
mod comments;
pub(crate) use comments::{
    AttachmentIn, AttachmentOut, attachments_in, attachments_out, next_attachment_out,
};
pub use comments::{
    AttachmentSource, COMMENT_USER, Comment, CommentAttachment, CommentEdit, CommentEdited,
    CommentFound, CommentReply, CommentSketchItem, CommentStatus, CommentTarget, CommentTargetKind,
    MAX_COMMENT_IMAGE, attachment_number, comment_number,
};
// Those on the CAM's setups, operations and toolpath patterns (mitcad#7223).
mod comments_cam;
pub use comments_cam::cam_target_name;
// Bodies and sketches the view does not pick, each in one occurrence
// (mitcad#3244).
mod selectable;
pub use selectable::Unselectable;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

pub use analyses::{Analysis, AnalysisDef, SectionAnalysis, SectionPlane};
pub use analyses::{DEFAULT_DRAFT_ANGLE, DraftAnalysis, check_draft_angle};
// Draft Analysis' refinement (mitcad#6673).
pub use analyses::check_draft_refinement;
// Minimum Radius (mitcad#2518).
pub use analyses::{EstimateCheck, MinGapCheck, OverhangCheck, PrintAnalysis, ThinWallCheck};
pub use analyses::{MinRadiusAnalysis, check_min_radius_limit};
pub use analyses::{check_minimum_wall, check_overhang_angle, print_material};
pub use appearances::DeletedAppearance;
pub use bodies::{BodyAttributes, FaceAppearance, FaceMaterial, PrintDown};
// The relief of the appearances' height images in the 3D print
// (mitcad#6169).
mod print_appearance;
pub use components::{InsertOptions, InstanceView};
pub use datums::{DatumView, DocResolver};
pub use display::{DisplayState, Folder, Isolated};
pub use groups::TimelineGroup;
pub(crate) use print_appearance::PlacedPrintAppearance;
pub use print_appearance::{
    DEFAULT_PRINT_DETAIL, MAX_PRINT_DEPTH, PRINT_DETAIL, PrintAppearance, PrintAppearanceFaces,
    PrintFaceScope, PrintSmooth,
};
pub use views::NamedView;

use crate::appearance::Appearance;
use crate::assembly::Assembly;
use crate::expr::ParamLimits;
use crate::expr::{LengthUnit, ParamSpec, Unit, value_to_expression, with_decimal_points};
use crate::features::extrude_scope::Exclusion;
use crate::features::feature_links::LinkKey;
use crate::features::{
    CheckContext, FeatureDef, FeatureEntry, HelixConstruction, ProfileRef, SketchDef, SketchPlane,
    ValueInput, slot_label,
};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLinkExt;
use crate::model_table::ModelTable;
use crate::monitor::RecomputeMonitor;
use crate::parameters::{ParamId, ParameterError, Parameters, fits_slot, slot_unit, unit_for};
use crate::profile::{ProfileRegion, SketchFrame};
use crate::recompute::{
    Cache, FeatureStatus, FinalBodies, Recomputed, def_fingerprint, recompute, recompute_after,
};
use crate::render_settings::RenderSettings;
use crate::sketch::edit::{EditReport, SketchEdit};
use crate::store::{self, PersistReport, ResultStore};
use crate::topo::RegionKey;
use crate::topo::SegmentKey;
use mitcad_model_base::internal::parameters::expression_dims;

// Moved down to the base so that the sketch resolves its values as the
// document does (mitcad#780).
pub use mitcad_model_base::internal::values::split_named;
use mitcad_model_base::internal::values::{resolve_value_as, value_uses_parameter};
pub use mitcad_model_base::values::ModelError;

#[doc(hidden)]
pub fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::Invalid(message.into())
}

/// The base of a new feature's default name: its type's, but
/// `ProjectedCurve` for an Intersection Curve that projects sketch curves
/// onto faces or bodies (mitcad#4962).
fn name_base<P>(def: &FeatureDef<P>) -> &'static str {
    match def {
        FeatureDef::IntersectionCurve(curve) => curve.name_base(),
        _ => def.base_name(),
    }
}

/// A sketch's value by its slot, in words for a refusal (mitcad#2057):
/// `offsets[k5].distance` is its "offset distance".
fn sketch_value_words(slot: &str) -> &'static str {
    if slot.starts_with("offsets[") {
        "offset distance"
    } else if slot.starts_with("texts[") {
        "text"
    } else if slot.starts_with("placement") {
        "placement"
    } else if slot.starts_with("patterns[") && slot.ends_with(".angle") {
        "pattern angle"
    } else if slot.starts_with("patterns[") {
        "pattern spacing"
    } else if slot.starts_with("dimensions[") {
        "dimension"
    } else {
        "value"
    }
}

/// `d12` and the like: the names the model gives new dimension parameters
/// (`d` and a number without a leading zero, mitcad#1577).
fn is_automatic_name(name: &str) -> bool {
    name.strip_prefix('d').is_some_and(|digits| {
        !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
    })
}

/// What can still refuse an edit once its result is there
/// ([`Document::apply_checked`]).
pub(crate) type EditCheck<'a, S> =
    &'a mut dyn FnMut(&DocState, &Recomputed<S>) -> Result<(), ModelError>;

/// The definition state: everything a design file saves.
#[derive(Debug, Clone, PartialEq)]
pub struct DocState {
    pub parameters: Parameters,
    /// In timeline order.
    pub features: Vec<Arc<FeatureEntry>>,
    /// The number of features before the timeline marker; features after it
    /// are rolled back (not evaluated), and new features go in at it.
    pub marker: usize,
    /// Display names given to bodies, by the commands or the user.
    pub body_names: BTreeMap<BodyUid, String>,
    /// Visibility, material and appearance of bodies; only those that
    /// differ from the default are listed.
    pub body_attributes: BTreeMap<BodyUid, BodyAttributes>,
    /// The number of the next feature uid.
    pub next_uid: u64,
    /// Components, occurrences and the active component (F6).
    pub assembly: Assembly,
    /// Light bulbs of sketches and construction features set by the user
    /// (browser, U3) where they differ from the default (a sketch hidden
    /// while a feature uses it, construction geometry shown; see
    /// `document/browser.rs`).
    pub feature_visibility: BTreeMap<FeatureUid, bool>,
    /// How large construction planes and axes are drawn, mm, where set by
    /// their resize handles (mitcad#1748; `document/browser.rs`): display
    /// only, the datum's geometry does not change.
    pub datum_display_sizes: BTreeMap<FeatureUid, crate::features::construction::DisplaySize>,
    /// How far the drawing of a construction plane is moved from where it
    /// is fitted, mm along the plane's x and y axes, where its move or
    /// resize handles set it (mitcad#8084; `document/browser.rs`): display
    /// only.
    pub datum_display_offsets: BTreeMap<FeatureUid, [f64; 2]>,
    /// The construction planes and axes the application draws at a size on
    /// the screen instead of in millimetres (Keep Screen Size, mitcad#4634;
    /// `document/browser.rs`): display only, their display size is kept for
    /// when the switch goes off.
    pub datum_screen_sizes: BTreeSet<FeatureUid>,
    /// Cameras saved by name (U5), in the order they were added.
    pub named_views: Vec<NamedView>,
    /// The Origin folder's light bulb and Isolate (P9).
    pub display: DisplayState,
    /// The form properties of user parameters (mitcad#2691,
    /// `parameter_forms.rs`) that have any: published, label, help,
    /// widget, value labels and pictures, condition and formula. The star
    /// of Change Parameters (P9's favourites) is `published`.
    pub parameter_forms: BTreeMap<ParamId, crate::parameter_forms::FieldProperties>,
    /// Timeline groups (P9), in the order they were made.
    pub groups: Vec<TimelineGroup>,
    /// Analyses kept in the document (mitcad#41), in the order they were
    /// added.
    pub analyses: Vec<Analysis>,
    /// The document's own appearances (mitcad#46), in the order they were
    /// made; the library's are not listed.
    pub appearances: Vec<Appearance>,
    /// How the rendered view lights and shows the design (mitcad#47).
    pub render: RenderSettings,
    /// The configuration table (mitcad#64): sizes of the design.
    pub configurations: crate::configurations::Configurations,
    /// Tables of data that expressions look values up in (mitcad#667),
    /// in the order they were made. The parameters evaluate with the same
    /// tables: they change together (`document/tables.rs`).
    pub tables: crate::tables::Tables,
    /// A component made where modelled bodies are does not offer to move
    /// them into a component first (mitcad#171: "don't ask again").
    pub hybrid_assembly: bool,
    /// What an importer said about the features it made (mitcad#170): a
    /// fallback's base feature, an item that came in partly, a placeholder
    /// of a skipped item. Shown as the feature's warning until an edit of
    /// its definition builds.
    pub import_notes: BTreeMap<FeatureUid, String>,
    /// Warnings the user acknowledged (mitcad#1935), by feature: the
    /// warning's text as it was then. Not shown as a warning while the
    /// feature builds with that very text (`document/acknowledged_warnings.rs`).
    pub acknowledged_warnings: BTreeMap<FeatureUid, String>,
    /// An importer's stand-ins (base features with an import note that
    /// replace bodies) an edit before them rebuilt a replaced body of
    /// (mitcad#5379): they still put the file's bodies in its place, so they
    /// warn that the change does not show
    /// (`document/import_notes.rs`). Not saved.
    pub masking_stand_ins: BTreeSet<FeatureUid>,
    /// Flat Patterns of sheet-metal bodies (mitcad#208), by body.
    pub flat_patterns: BTreeMap<BodyUid, crate::sheet::flat::FlatPatternDef>,
    /// The distance (mm) within which the features' joins still fuse
    /// where they fail exactly ([`Kernel::join_within`], mitcad#298): set
    /// by an importer whose bodies match a file's only within its
    /// geometric tolerance; None (exact joins) for the model's own designs.
    /// A component copied from a design with another one keeps that
    /// ([`DocState::join_tolerance_in`], mitcad#7119).
    pub join_tolerance: Option<f64>,
    /// The library parts BUILD placed, each kept once (mitcad#375).
    pub library_sources: crate::build::LibrarySources,
    /// What features remember of the pieces they split bodies into, by
    /// feature (mitcad#408, `features/pieces.rs`): taken from each
    /// recompute, saved with the features.
    pub split_pieces: crate::features::SplitPieces,
    /// Historical observations the saved design cannot recover by
    /// evaluating its current definitions (mitcad#3694). A live document
    /// keeps them in its cache instead.
    pub found_edges: Arc<crate::recompute::FoundEdges>,
    /// Where features' edges were when their names last found them
    /// (mitcad#4547), for a name a later sketch change leaves tied. A live
    /// document keeps them in its cache (`Cache::edge_places`); the saved
    /// state holds those of edges the definitions still name.
    pub edge_places: Arc<crate::recompute::EdgePlaces>,
    /// Motion studies (mitcad#454), in the order they were added.
    pub motion_studies: Vec<crate::motion::MotionStudy>,
    /// Contact sets (mitcad#454), in the order they were added.
    pub contact_sets: Vec<crate::motion::ContactSet>,
    /// Own property types and the properties of components, occurrences
    /// and bodies (mitcad#496).
    pub properties: crate::properties::PropertyStore,
    /// The document's own materials (mitcad#640), in the order they were
    /// made; one with a built-in's id takes its place.
    pub materials: Vec<crate::material::Material>,
    /// Default materials of components (C0: the root's), by component.
    pub component_materials: BTreeMap<ComponentUid, String>,
    /// The appearance of a component's default material that its bodies
    /// without one of their own get (mitcad#1055), by component; none:
    /// the material's default.
    pub component_appearances: BTreeMap<ComponentUid, String>,
    /// The design's printer and process profiles (mitcad#640, part 3), in
    /// the order they were made.
    pub print_profiles: Vec<crate::print_profile::PrintProfile>,
    /// Annotations (mitcad#702; the measurement objects of mitcad#649), in
    /// the order they were added.
    pub annotations: Vec<Annotation>,
    /// The height (mm) of the annotations' texts (mitcad#894); none for
    /// the automatic one.
    pub annotation_text_height: Option<f64>,
    /// Purge volumes set by hand for pairs of materials (mitcad#705), in
    /// the order they were set.
    pub purge_volumes: Vec<crate::print_purge::PurgeOverride>,
    /// Drawings of the root and the components (mitcad#707), in the order
    /// they were made. Held shared (mitcad#4731): a clone of the state, an
    /// undo step, copies pointers; equality takes the same pointer as the
    /// same drawing without reading it, and the undo, redo and Recompute
    /// All paths compare them by pointer only
    /// (`DocState::same_with_drawings_held`, mitcad#4828).
    pub drawings: Vec<crate::drawing::shared::SharedDrawing>,
    /// Image references (mitcad#782), in the order they were inserted.
    pub image_references: Vec<ImageReference>,
    /// Suppression of features and visibility of occurrences from
    /// expressions (mitcad#800); those of bodies are in their attributes.
    pub bindings: Bindings,
    /// Where each feature is in `features` (mitcad#841): not part of the
    /// definition, and right whatever changed `features` (see
    /// `feature_index.rs`).
    pub feature_index: crate::feature_index::FeatureIndex,
    /// Comments (mitcad#1119), in the order they were added.
    pub comments: Vec<Comment>,
    /// The number of the next comment's id: one past the largest ever
    /// used, so that an id is never given again.
    pub next_comment: u32,
    /// The Notebook (mitcad#8137, `document/notebook.rs`): the pages with the
    /// to-dos' lines, Named Places and files.
    pub notebook: crate::notebook::Notebook,
    /// The number of the next image attached to a comment or a reply
    /// (mitcad#2011): one past the largest ever used.
    pub next_attachment: u32,
    /// The print plates (mitcad#1050), in their order: the first takes
    /// what no plate names.
    pub print_plates: Vec<crate::print_plates::PrintPlate>,
    /// Filament changes at print heights (mitcad#1596): the design's own
    /// schedule and print plates' own, at most one per plate.
    pub filament_changes: Vec<crate::print_changes::ChangeSchedule>,
    /// Nozzles assigned to filaments by hand (mitcad#6676): the print
    /// plates' own, or the build's of a design without plates; at most one
    /// entry for each, none empty.
    pub nozzle_assignments: Vec<crate::print_nozzles::PlateNozzles>,
    /// The direction of gravity (mitcad#1713, Part B), None without one.
    pub gravity: Option<crate::gravity::Gravity>,
    /// CAM setups, their operations and the machines they use
    /// (mitcad#1013), kept with the design and off the timeline.
    #[doc(hidden)]
    pub cam: crate::cam::CamState,
    /// The design's sketch blocks (mitcad#2110), in the order they were
    /// made; sketches hold instances of them.
    pub sketch_blocks: Vec<crate::sketch::block::SketchBlock>,
    /// This Design's symbols (mitcad#6225), in the order they were added.
    pub symbols: Vec<Arc<mitcad_drafting::Symbol>>,
    /// The groups of the user parameters (mitcad#2180): their paths, also
    /// of groups that hold no parameter, and each grouped parameter's.
    pub parameter_groups: crate::parameter_groups::ParameterGroups,
    /// Selection sets (mitcad#2192), in the order they were added: named
    /// links to bodies, occurrences and features.
    pub selection_sets: Vec<SelectionSet>,
    /// Overlaps of two bodies that are meant (mitcad#7242), in the order
    /// they were accepted; the interference check knows them.
    pub accepted_overlaps: Vec<AcceptedOverlap>,
    /// Point clouds (mitcad#2240), in the order they were inserted.
    pub point_clouds: Vec<PointCloud>,
    /// Decals (mitcad#2244), in the order they were inserted: images put
    /// on faces of bodies.
    pub decals: Vec<Decal>,
    /// Explode views of assemblies (mitcad#2113), in the order they were
    /// added.
    pub explode_views: Vec<crate::explode::ExplodeView>,
    /// The drawing book (mitcad#2448): drawings of the design and of the
    /// designs it links, to print as one job.
    pub drawing_book: DrawingBook,
    /// Construction sets (mitcad#2514), in the order they were added:
    /// named Browser groups of a component's sketches, construction
    /// geometry and surface bodies, at most one of them active.
    pub construction_sets: Vec<ConstructionSet>,
    /// Simulation studies (mitcad#1335), kept with the design and off the
    /// timeline.
    pub simulation: crate::simulation::SimulationState,
    /// Purchased items of the design (mitcad#2913), in the order they were
    /// added: what is bought or cut beside its bodies, their quantities and
    /// lengths expressions of its parameters.
    pub purchased_items: Vec<PurchasedItem>,
    /// The flow data of the design's root, their sources and what this
    /// version does not know of them (mitcad#7193); the other components
    /// have theirs in the assembly.
    pub flow: crate::flow_data::DesignFlow,
    /// The driver data of the design's root and what this version does not
    /// know of them (mitcad#7998); the other components have theirs in the
    /// assembly.
    pub drivers: crate::driver_data::DesignDrivers,
    /// The decimals masses, areas and volumes are shown with in Physical
    /// Properties and drawings' title blocks (mitcad#3189); none for the
    /// automatic ones.
    pub physical_decimals: Option<u8>,
    /// The design's property forms (mitcad#3247), in the order they were
    /// saved: named fields that fill in typed properties.
    pub property_forms: Vec<PropertyForm>,
    /// How the design shows lengths (mitcad#3252): decimals of its unit by
    /// default.
    pub length_display: LengthDisplay,
    /// The decimal places sketch lengths are shown with, by the length unit
    /// they are shown in (its symbol: `mm`, `in`, …), for the units that
    /// have a choice of their own (mitcad#3401); the others show 4.
    pub sketch_length_decimals: BTreeMap<String, u8>,
    /// Whether decimal sketch lengths drop their trailing zeros (mitcad#3618:
    /// `12.5` instead of `12.5000`, `25` for a whole value), one choice
    /// for every length unit; off by default and in designs saved before.
    pub sketch_length_trim: bool,
    /// The decimal places sketch angles are shown with in degrees
    /// (mitcad#3618); 4 by default and in designs saved before.
    pub sketch_angle_decimals: u8,
    /// Whether sketch angles drop their trailing zeros (mitcad#3618).
    pub sketch_angle_trim: bool,
    /// The assembly's saved Positions (mitcad#3395), in the order they
    /// were captured.
    pub assembly_positions: Vec<crate::assembly_positions::AssemblyPosition>,
    /// The text formulas that give components and bodies their names
    /// (mitcad#3861, `document/name_formulas.rs`).
    pub name_formulas: NameFormulas,
    /// Library appearances with the texture set fetched for them and
    /// embedded in the design (mitcad#4092, `document/library_textures.rs`):
    /// each the library's look with that texture, by the library's id.
    pub library_looks: Vec<Appearance>,
    /// Whether property values of 1000 and more group their digits by
    /// three (mitcad#4791, `document/physical_decimals.rs`); off by default
    /// and in designs saved before.
    pub thousands_separator: bool,
    /// Display States (mitcad#5530, `document/display_states.rs`): the
    /// display saved under names, in the order they were saved; kept in
    /// the design file, as the display itself.
    pub display_states: Vec<display_states::SavedDisplay>,
    /// Appearances that follow features' faces (mitcad#5754,
    /// `document/feature_appearances.rs`): an appearance id by feature;
    /// the faces are found at the marker whenever they are read.
    pub feature_appearances: BTreeMap<FeatureUid, String>,
    /// Design Instructions for AI assistants (mitcad#5776,
    /// `document/design_instructions.rs`): Markdown, empty when none.
    pub design_instructions: String,
    /// Export on Save (mitcad#7241, `document/export_on_save.rs`): the
    /// files each save writes beside the design; off by default.
    pub export_on_save: ExportOnSave,
    /// Mass property overrides (mitcad#5822, `document/mass_overrides.rs`):
    /// measured masses, centers and inertias by body, component or
    /// occurrence.
    pub mass_overrides: BTreeMap<mass_overrides::MassTarget, mass_overrides::MassOverride>,
    /// The parameters of linked skeleton designs (mitcad#6566,
    /// `document/linked_parameters.rs`): what each parameter of the kind
    /// `linked` follows.
    pub linked_parameters: BTreeMap<ParamId, LinkedParameter>,
    /// When components were made and copied, where no feature says so
    /// (mitcad#6671, `document/timeline_entries.rs`): places between the
    /// features, and which of them are before the marker.
    pub timeline_entries: timeline_entries::TimelineEntries,
    /// The folders of their components' Sketches and Construction folders
    /// the browser lists sketches and construction geometry in
    /// (mitcad#7754, `document/feature_folders.rs`): organization only, a
    /// name by feature; one in none is not listed.
    pub feature_folders: BTreeMap<FeatureUid, String>,
    /// The components with options that do not build now, as they last built
    /// (mitcad#7978, `document/linked_faces/built.rs`), by the derived part that
    /// makes each: what the names of their faces are followed from when they
    /// build again. Their designs stay in `library_sources` until then.
    pub built_parts: BTreeMap<FeatureUid, BuiltPart>,
    /// What linked components took beyond their designs' files (mitcad#8165,
    /// `document/link_rebuilds.rs`): Update All Links took what those designs
    /// link in turn, too.
    pub linked_through: BTreeMap<ComponentUid, LinkedThrough>,
    /// The order given to the folders of the browser's lists (mitcad#8211,
    /// `document/folder_order.rs`), by component; only of lists whose folders
    /// were reordered.
    pub folder_order: FolderOrder,
}

impl Default for DocState {
    fn default() -> Self {
        Self {
            parameters: Parameters::default(),
            features: Vec::new(),
            marker: 0,
            body_names: BTreeMap::new(),
            body_attributes: BTreeMap::new(),
            next_uid: 1,
            assembly: Assembly::default(),
            feature_visibility: BTreeMap::new(),
            datum_display_sizes: BTreeMap::new(),
            datum_display_offsets: BTreeMap::new(),
            datum_screen_sizes: BTreeSet::new(),
            named_views: Vec::new(),
            display: DisplayState::default(),
            parameter_forms: BTreeMap::new(),
            groups: Vec::new(),
            analyses: Vec::new(),
            appearances: Vec::new(),
            render: RenderSettings::default(),
            configurations: Default::default(),
            tables: Default::default(),
            hybrid_assembly: false,
            import_notes: BTreeMap::new(),
            acknowledged_warnings: BTreeMap::new(),
            masking_stand_ins: BTreeSet::new(),
            flat_patterns: BTreeMap::new(),
            join_tolerance: None,
            library_sources: Default::default(),
            split_pieces: BTreeMap::new(),
            found_edges: Arc::default(),
            edge_places: Arc::default(),
            motion_studies: Vec::new(),
            contact_sets: Vec::new(),
            properties: Default::default(),
            materials: Vec::new(),
            component_materials: BTreeMap::new(),
            component_appearances: BTreeMap::new(),
            print_profiles: Vec::new(),
            annotations: Vec::new(),
            annotation_text_height: None,
            purge_volumes: Vec::new(),
            drawings: Vec::new(),
            image_references: Vec::new(),
            bindings: Bindings::default(),
            feature_index: Default::default(),
            comments: Vec::new(),
            next_comment: 1,
            notebook: Default::default(),
            next_attachment: 1,
            print_plates: Vec::new(),
            filament_changes: Vec::new(),
            nozzle_assignments: Vec::new(),
            gravity: None,
            cam: Default::default(),
            sketch_blocks: Vec::new(),
            symbols: Vec::new(),
            parameter_groups: Default::default(),
            selection_sets: Vec::new(),
            accepted_overlaps: Vec::new(),
            point_clouds: Vec::new(),
            decals: Vec::new(),
            explode_views: Vec::new(),
            drawing_book: DrawingBook::default(),
            construction_sets: Vec::new(),
            simulation: Default::default(),
            purchased_items: Vec::new(),
            flow: Default::default(),
            drivers: Default::default(),
            physical_decimals: None,
            property_forms: Vec::new(),
            length_display: LengthDisplay::Decimal,
            sketch_length_decimals: BTreeMap::new(),
            sketch_length_trim: false,
            sketch_angle_decimals: DEFAULT_SKETCH_ANGLE_DECIMALS,
            sketch_angle_trim: false,
            assembly_positions: Vec::new(),
            name_formulas: NameFormulas::default(),
            library_looks: Vec::new(),
            thousands_separator: false,
            display_states: Vec::new(),
            feature_appearances: BTreeMap::new(),
            design_instructions: String::new(),
            export_on_save: ExportOnSave::default(),
            mass_overrides: BTreeMap::new(),
            linked_parameters: BTreeMap::new(),
            timeline_entries: Default::default(),
            feature_folders: BTreeMap::new(),
            built_parts: BTreeMap::new(),
            linked_through: BTreeMap::new(),
            folder_order: BTreeMap::new(),
        }
    }
}

/// What [`Document::fill_component_copy`] copied: each occurrence and
/// feature of the source document with its copy.
#[derive(Debug, Clone, Default)]
pub struct ComponentCopy {
    pub occurrences: HashMap<OccurrenceUid, OccurrenceUid>,
    pub features: HashMap<FeatureUid, FeatureUid>,
    /// The source's parameters the copied features use, each with the one
    /// they use now.
    pub parameters: HashMap<ParamId, ParamId>,
    /// What [`Document::fill_component_copy`] took of the source's results.
    pub results: CopiedResults,
    /// The copied views of linked designs' drawings whose linked component
    /// was copied from another design with them (mitcad#6487): the copied
    /// drawing, the view's id in it and the component's copy.
    pub linked_views: Vec<(crate::drawing::def::DrawingUid, u32, ComponentUid)>,
    /// What came along besides the features, and what was left out
    /// (mitcad#6935).
    pub kept: CopiedItems,
}

/// The results a copy of another design took from it instead of evaluating
/// its features again (mitcad#6081).
#[derive(Debug, Clone, Default)]
pub struct CopiedResults {
    /// The copy's features whose results are the source's.
    pub taken: usize,
    /// The first feature of each component whose source's result does not
    /// stand for it, with what differs, for a trace.
    pub apart: Vec<(FeatureUid, String)>,
}

/// A feature added by a command.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub uid: FeatureUid,
    pub name: String,
    /// Dimension parameters the command created.
    pub parameters: Vec<String>,
}

/// A feature's own parameter kept as a user parameter because the new
/// value of its slot uses it (mitcad#1536), as a sketch dimension's is
/// (mitcad#1535): its name, the slot (`extent.distance`), the parameter
/// the slot uses now, and the note that says so.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptSlotParameter {
    pub name: String,
    pub slot: String,
    pub parameter: String,
    pub note: String,
}

/// A shape added to a sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeAdded {
    pub curves: Vec<EntityUid>,
    pub region: RegionKey,
    pub parameters: Vec<String>,
    /// Everything the edit created, and the sketch's status.
    pub report: EditReport,
}

impl DocState {
    /// Keeps file links pointing at their original targets when Save As
    /// changes the design's folder. Library links use their own roots.
    pub(crate) fn link_rebaser(from: &Path, to: &Path) -> impl Fn(&mut Self) {
        let from = components::normalized(from);
        let to = components::normalized(to);
        let root = components::link_root(&to);
        move |state| {
            if from == to {
                return;
            }
            let mut rebase_path = |path: &mut String| {
                if Path::new(path).is_relative() {
                    let target = components::normalized(&from.join(path.as_str()));
                    *path = root
                        .as_ref()
                        .filter(|root| target.starts_with(root))
                        .and_then(|_| components::relative_path(&target, &to))
                        .unwrap_or_else(|| target.to_string_lossy().into_owned());
                }
            };
            state.for_each_file_path(&mut rebase_path);
        }
    }

    /// Gives `change` every path of a design file the design names, as it
    /// saves them: of its linked components (library links use their own
    /// roots), its views of other designs' drawings, its drawing book's
    /// drawings and its assembly projections. `change` may be asked for a
    /// path twice, and gives the same for it.
    pub(crate) fn for_each_file_path(&mut self, change: &mut impl FnMut(&mut String)) {
        for component in &mut self.assembly.components {
            if component.library.is_none()
                && let Some(link) = component.link.as_mut()
            {
                change(&mut link.path);
            }
        }
        self.for_each_path_beside_links(change);
    }

    /// [`Self::for_each_file_path`] but for the linked components' own.
    pub(crate) fn for_each_path_beside_links(&mut self, change: &mut impl FnMut(&mut String)) {
        // A view of another design's drawing names its file the same way, a
        // copied one by nothing else (mitcad#6487).
        let shared = std::cell::RefCell::new(&mut *change);
        self.change_linked_sources(0, |source| {
            let mut path = source.to_owned();
            let mut change = shared.borrow_mut();
            (**change)(&mut path);
            Some(path)
        });
        // A drawing book identifies a linked part's drawings by the
        // same saved path as the component link.
        for drawing in &mut self.drawing_book.drawings {
            if let Some(source) = &mut drawing.source {
                change(source);
            }
        }
        // Assembly projections record their assembly's file the same
        // way (mitcad#3496).
        for feature in &mut self.features {
            let linked = matches!(&feature.def, FeatureDef::Sketch(def)
                if !def.assembly_projections.is_empty());
            if !linked {
                continue;
            }
            if let FeatureDef::Sketch(def) = &mut Arc::make_mut(feature).def {
                for projection in &mut def.assembly_projections {
                    change(&mut projection.assembly);
                }
            }
        }
    }

    pub fn position(&self, uid: FeatureUid) -> Option<usize> {
        self.feature_index.position(&self.features, uid)
    }

    pub fn entry(&self, uid: FeatureUid) -> Option<&FeatureEntry> {
        self.feature_index.find(&self.features, uid).map(|f| &**f)
    }

    #[doc(hidden)]
    pub fn require(&self, uid: FeatureUid) -> Result<usize, ModelError> {
        self.position(uid).ok_or(ModelError::NoSuchFeature(uid))
    }

    /// Checks a feature placed at `position` against the features before it.
    pub fn check_feature(&self, position: usize, entry: &FeatureEntry) -> Result<(), String> {
        let ctx = CheckContext {
            uid: entry.uid,
            earlier: &self.features[..position],
            all: &self.features,
            index: &self.feature_index,
        };
        entry.def.info().check(&ctx)?;
        crate::joints::check_generated_references(&self.assembly, &ctx, &entry.def)?;
        if let Some(scope) = entry.def.active_cut_scope() {
            scope.check_components(&self.assembly, &ctx, entry.component)?;
        }
        check_components(&self.assembly, &self.features, &self.feature_index, entry)
    }

    /// Checks the mount frames a feature being made, edited or moved names
    /// as a part's own (`F7:mount(end_b)`, mitcad#6939): one of another
    /// component only through a link that leads to that component, as a
    /// construction plane's ([`check_components`]). Not part of
    /// [`Self::check_feature`], which also checks the features an edit
    /// leaves as they are and has its twin at a file's opening: a design
    /// saved with such a frame still opens and can be edited.
    fn check_frames(&self, entry: &FeatureEntry) -> Result<(), String> {
        self.check_fixed_point_frames(entry)?;
        let frames = entry.def.info().references().frames;
        // Those that place what they name by occurrence paths of their own
        // have no links.
        let by_path = || {
            matches!(entry.def, FeatureDef::PatternAtPoints(_))
                || crate::features::component_pattern::repeats_components(&entry.def)
                || entry.def.move_spec().is_some()
                || crate::joints::check_components(&self.assembly, &self.features, entry).is_some()
        };
        if frames.is_empty() || by_path() {
            return Ok(());
        }
        let linked = linked_features(&entry.def);
        for uid in frames {
            let Some(part) = self.entry(uid) else {
                continue;
            };
            if let Some((_, link)) = linked.iter().find(|(u, _)| *u == uid) {
                // One that leads nowhere now is left to recompute.
                if let Ok(component) = link.source_component(&self.assembly)
                    && part.component != component
                {
                    return Err(crate::notice::said(
                        "the link of the mount frame leads to another component than the one \
                         with the frame: pick the frame again",
                        format!(
                            "the mount frame of {} is in {}, not in {}, where the link {} leads",
                            part.name,
                            self.assembly.name(part.component),
                            self.assembly.name(component),
                            link.source
                        ),
                    ));
                }
            } else if part.component != entry.component {
                return Err(crate::notice::said(
                    "the mount frame is in another component and has no link to where the \
                     design shows it: pick the frame again",
                    format!(
                        "the mount frame of {} is in {}; a feature of {} cannot use it without \
                         a link in datum_links",
                        part.name,
                        self.assembly.name(part.component),
                        self.assembly.name(entry.component)
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Checks that a joint being made or edited does not aim a fixed point
    /// of a linked design along one of the design's joint origins (its mount
    /// frames, mitcad#3480): when the link comes back whole, the point goes
    /// on into a component of the design while the frame stays with the
    /// link (`deepen_fixed_origins`, which marks such a direction lost). In
    /// a component of this design the two stay together (mitcad#7218). A
    /// direction the joint has already is left, so that the joint can still
    /// be edited; and, as [`Self::check_frames`], this is no part of
    /// [`Self::check_feature`], so that a design saved with one opens.
    fn check_fixed_point_frames(&self, entry: &FeatureEntry) -> Result<(), String> {
        use crate::features::joint::fixed_point_directions;
        let before = self
            .entry(entry.uid)
            .map(|old| fixed_point_directions(&old.def))
            .unwrap_or_default();
        for uid in fixed_point_directions(&entry.def) {
            let Some(frame) = self.entry(uid).filter(|_| !before.contains(&uid)) else {
                continue;
            };
            if matches!(frame.def, FeatureDef::JointOrigin(_))
                && self.assembly.is_linked(frame.component)
            {
                return Err(crate::notice::said(
                    "a point of a linked design given by its coordinates takes no direction along \
                     a mount frame of that design, as the two could come apart when the design is \
                     updated: pick an axis, or put the joint on the mount frame",
                    format!(
                        "direction: {} ({uid}) is a joint origin of the linked design {}, which \
                         gives a fixed point no direction",
                        frame.name,
                        self.assembly.name(frame.component)
                    ),
                ));
            }
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn check_values(&self, def: &FeatureDef) -> Result<(), ModelError> {
        def.info()
            .check_values(&|id| self.parameters.value(id).unwrap_or(f64::NAN))
            .map_err(ModelError::Invalid)
    }

    #[doc(hidden)]
    pub fn new_uid(&mut self) -> FeatureUid {
        self.next_uid += 1;
        FeatureUid(self.next_uid - 1)
    }

    /// The next free default name, as in V0: `Extrude3` for the
    /// third extrude, or the first unused number after it.
    #[doc(hidden)]
    pub fn default_name(&self, base: &str) -> String {
        self.default_name_except(base, None)
    }

    /// [`DocState::default_name`] with `except` (a feature that takes its
    /// default name again, mitcad#6699) left out of the count and the names.
    pub(crate) fn default_name_except(&self, base: &str, except: Option<FeatureUid>) -> String {
        let others = || self.features.iter().filter(move |f| Some(f.uid) != except);
        let count = others().filter(|f| name_base(&f.def) == base).count();
        (count + 1..)
            .map(|n| format!("{base}{n}"))
            .find(|name| others().all(|f| &f.name != name))
            .expect("an unused name exists")
    }

    /// A feature's name may be any but an empty one: features may share a
    /// name (a sketch and its extrude, mitcad#1107); lookups by name refuse
    /// a shared one ([`DocState::feature_by_text`]).
    fn check_feature_name(&self, name: &str) -> Result<(), ModelError> {
        if name.trim().is_empty() {
            return Err(invalid("the feature name is empty"));
        }
        Ok(())
    }

    /// Converts command values to parameters. A name refers to a parameter;
    /// a number sets the parameter of the same slot in `old` if the feature
    /// owns it, or creates a dimension parameter owned by the feature.
    /// A value that uses the slot's own parameter keeps that parameter as a
    /// user parameter (mitcad#1536): the third list says what moved.
    #[doc(hidden)]
    pub fn resolve(
        &mut self,
        def: &FeatureDef<ValueInput>,
        owner: FeatureUid,
        owner_name: &str,
        old: Option<&FeatureDef>,
    ) -> Result<(FeatureDef, Vec<String>, Vec<KeptSlotParameter>), ModelError> {
        if def.has_legacy_bend_relief() && !old.is_some_and(FeatureDef::has_legacy_bend_relief) {
            // A new Tear is the type `slit` (mitcad#4052); `tear` stays the
            // rectangular slot of saved designs.
            return Err(invalid(
                "The saved designs' Tear slot is no longer available for new bend reliefs. \
                 Choose Rectangular, Round or Tear (the type slit), which removes no material.",
            ));
        }
        // A mount frame's system given as a text of the parameters
        // (`"system": "System"`) follows them (mitcad#3997).
        let settled = crate::features::joint::settle_mount_texts(def, &self.parameters);
        let def = settled.as_ref().unwrap_or(def);
        let mut old_slots = HashMap::new();
        if let Some(old) = old {
            let _ = old.map_params(&mut |slot, id: &ParamId| {
                old_slots.insert(slot.to_owned(), *id);
                Ok::<_, ()>(())
            });
        }
        // A rib's override sent without its place (mitcad#7196).
        if let (FeatureDef::WingStructure(new), Some(FeatureDef::WingStructure(old))) = (def, old) {
            crate::features::wing_structure::parts::take_over(
                &new.overrides,
                &old.overrides,
                &mut old_slots,
            );
        }
        // A library thread size's values and origin before the edit
        // (mitcad#4520), read before the slots take their new values.
        let old_thread = old.and_then(|o| thread_library::custom_content(o, &self.parameters));
        // Library sheet rules' likewise (mitcad#6984).
        let old_rules = old.and_then(|o| sheet_rules_library::linked_rules(o, &self.parameters));
        let mut created = Vec::new();
        let mut kept = Vec::new();
        // The parameters other features use: a slot's own parameter that one
        // of them uses stays this feature's (mitcad#1536). Gathered only when
        // a slot uses its own parameter (an edit): gathering them for every
        // feature added went through every definition of the design each
        // time, which made adding features quadratic in the design's
        // features (mitcad#4561: most of a large building import's time).
        let features = &self.features;
        let mut elsewhere: Option<BTreeSet<ParamId>> = None;
        // A derived part's values take its source's units (mitcad#801).
        let mut part_units = crate::part_options::slot_units(self, def);
        // A table pattern's variables take their parameters' own units
        // (mitcad#2691).
        part_units.extend(crate::features::table_pattern::variable_units(
            &self.parameters,
            def,
        ));
        // A pattern's parameter steps take their parameters' units
        // (mitcad#5440).
        part_units.extend(crate::features::pattern_steps::step_units(
            &self.parameters,
            def,
        ));
        // A measured parameter's is a length, an area, a volume or an angle
        // by the value it keeps (mitcad#4708).
        if let FeatureDef::MeasuredParameter(measured) = def {
            part_units.insert(
                "parameter".to_owned(),
                crate::features::measured_parameter::value_unit(measured.value, &self.parameters),
            );
        }
        let params = &mut self.parameters;
        let mut resolved = def.map_params(&mut |slot, value| -> Result<ParamId, ModelError> {
            if let ValueInput::Name(expression) = value {
                let expression =
                    split_named(expression).map_or(expression.as_str(), |(_, rest)| rest);
                created.extend(crate::print_fits::ensure(params, expression)?);
            }
            let comment = format!("{owner_name} {}", slot_label(slot));
            // A value that uses the slot's own parameter (`depth * 2` in the
            // distance of depth) keeps that parameter, with its name and
            // value, as a user parameter, and the slot takes the value as a
            // new parameter of its own (mitcad#1536, as a sketch
            // dimension's, mitcad#1535). A parameter another slot of the
            // feature or another feature uses as well stays as it is; this
            // slot only stops using it.
            let mut own = old_slots.get(slot).copied();
            let mut keep = None;
            if let Some(p) = own.filter(|p| {
                params.owner(*p) == Some(owner) && uses_own_parameter(params, value, *p)
            }) {
                let shared = old_slots
                    .iter()
                    .any(|(other, id)| other.as_str() != slot && *id == p)
                    || elsewhere
                        .get_or_insert_with(|| {
                            features
                                .iter()
                                .filter(|f| f.uid != owner)
                                .flat_map(|f| f.def.params())
                                .collect()
                        })
                        .contains(&p);
                if !shared {
                    params.set_owner(p, None);
                    keep = Some(p);
                }
                own = None;
            }
            let (id, new) = resolve_value_as(
                params,
                slot,
                part_units.get(slot).copied(),
                value,
                owner,
                &comment,
                own.as_ref(),
            )?;
            created.extend(new);
            if let Some(p) = keep {
                kept.push(kept_slot_parameter(params, p, id, slot, &comment));
            }
            Ok(id)
        })?;
        // The areas an Extrude or a Revolve makes a body or a component of
        // each are numbered, or keep their numbers (mitcad#7513).
        if let Some(areas) = resolved.area_def_mut() {
            areas
                .number_areas(old.and_then(FeatureDef::area_def))
                .map_err(invalid)?;
        }
        // Driven dimensions get their reference parameters (mitcad#231).
        if let FeatureDef::Sketch(sketch) = &mut resolved {
            let new = mitcad_sketch::internal::settle_references(
                sketch,
                params,
                owner,
                owner_name,
                &|slot| old_slots.get(slot).copied(),
                None,
            )
            .map_err(invalid)?;
            created.extend(new);
        }
        // So do a 3D sketch's (mitcad#1661).
        if let FeatureDef::SpatialSketch(sketch) = &mut resolved {
            let new = mitcad_sketch::spatial_edit::settle_spatial_references(
                sketch, params, owner, owner_name, None,
            )
            .map_err(invalid)?;
            created.extend(new);
        }
        // A bound length's parameter is its own reference (mitcad#375).
        if let FeatureDef::BoundLength(bound) = &resolved {
            crate::features::bound_length::settle_parameter(params, bound.parameter, owner)
                .map_err(invalid)?;
            let cut = bound.trim.iter().flat_map(|trim| trim.measured());
            crate::features::end_trim::settle(params, cut, owner).map_err(invalid)?;
        }
        // So is a measured parameter's (mitcad#4708).
        if let FeatureDef::MeasuredParameter(measured) = &resolved {
            crate::features::measured_parameter::settle_parameter(params, measured, owner)
                .map_err(invalid)?;
        }
        // So are an edge frame's miter angles (mitcad#2234).
        if let FeatureDef::EdgeFrame(frame) = &resolved {
            crate::features::edge_frame::settle_angles(params, frame, owner).map_err(invalid)?;
        }
        // A shaft groove's size and a keyway's length are parameters it
        // makes and sets itself (mitcad#6397).
        if let FeatureDef::ShaftGroove(groove) = &mut resolved {
            let new = crate::features::shaft_groove::settle_parameters(
                params,
                groove,
                owner,
                owner_name,
                &|slot| old_slots.get(slot).copied(),
            )
            .map_err(invalid)?;
            created.extend(new);
        }
        // Sheet rules added or edited cut their corner relief at flange
        // corners (mitcad#2342); rules saved before keep their corners
        // until they are edited. An explicit `false` stays.
        if let FeatureDef::SheetRules(rules) = &mut resolved {
            rules.flange_corner_relief.get_or_insert(true);
        }
        // A bend table's CSV text or shipped table becomes its rows, and a
        // table or an unfold equation is checked as it is entered
        // (mitcad#3122): the rules' and a fold's own.
        let allowance = match &mut resolved {
            FeatureDef::SheetRules(rules) => Some(&mut rules.allowance),
            FeatureDef::SheetFlange(flange) => flange.allowance.as_mut(),
            FeatureDef::SheetBend(bend) => bend.allowance.as_mut(),
            FeatureDef::SheetFold(fold) => fold.allowance.as_mut(),
            FeatureDef::SheetJog(jog) => jog.allowance.as_mut(),
            _ => None,
        };
        if let Some(allowance) = allowance {
            allowance.settle().map_err(invalid)?;
        }
        // A fillet added or edited without its ride meets two roundings
        // wider than a strip on its middle line (mitcad#5622); fillets saved
        // before keep the contact line until they are edited, and one that
        // asked for the contact line (the `.f3d` import's) keeps it through
        // an edit that leaves it out.
        if let FeatureDef::Fillet(fillet) = &mut resolved {
            fillet.settle_ride(match old {
                Some(FeatureDef::Fillet(before)) => before.narrow_face_ride,
                _ => None,
            });
            // So does one with edges rounded only where the body has them
            // (mitcad#3375).
            fillet.settle_optional_edges(match old {
                Some(FeatureDef::Fillet(before)) => Some(before),
                _ => None,
            });
        }
        // A coil added names its sides by their pieces alone; one edited
        // keeps the names of its whole faces beside them when it has them
        // (mitcad#7056).
        if let FeatureDef::Coil(coil) = &mut resolved {
            coil.settle_names(match old {
                Some(FeatureDef::Coil(before)) => Some(before),
                _ => None,
            });
        }
        // An extrusion up to an object of a design saved before MitCad 0.97
        // keeps the way it went when it is edited (mitcad#7491).
        if let FeatureDef::Extrude(extrude) = &mut resolved {
            let before = match old {
                Some(FeatureDef::Extrude(before)) => Some(before),
                _ => None,
            };
            extrude.settle_direction(before);
            // And one of a whole face that an older design named by a piece
            // keeps finding it while the face is the same (W-847).
            extrude.settle_whole_face(before);
        }
        // A sweep of a design saved then keeps its faces too (mitcad#7741).
        if let FeatureDef::Sweep(sweep) = &mut resolved {
            sweep.settle_start(match old {
                Some(FeatureDef::Sweep(before)) => Some(before),
                _ => None,
            });
        }
        // A mirror of features added or edited without a compute option
        // adjusts, rebuilding the tools it reflects where they end on
        // bodies (mitcad#2430); mirrors saved before keep reflecting the
        // finished tools until they are edited.
        if let FeatureDef::Mirror(mirror) = &mut resolved {
            mirror.settle_compute();
            // And a mirror of components turns its copies about the
            // centre of their contents (mitcad#5135); mirrors saved before
            // keep turning them about the component's origin until they
            // are edited.
            mirror.settle_about_centre();
        }
        // A rectangular or circular pattern that names the copies of a grid
        // by their cells (`cell_names`, mitcad#2694) keeps doing so when an
        // edit leaves the option out (a panel that does not show it): what
        // refers to its copies uses those names.
        match (&mut resolved, old) {
            (
                FeatureDef::RectangularPattern(pattern),
                Some(FeatureDef::RectangularPattern(before)),
            ) => pattern.cell_names |= before.cell_names,
            (FeatureDef::CircularPattern(pattern), Some(FeatureDef::CircularPattern(before))) => {
                pattern.cell_names |= before.cell_names;
                // The edges single copies leave as they are (mitcad#3375).
                pattern.settle_unrounded_edges(before);
            }
            // And a path pattern that names its copies by their steps
            // (mitcad#2815).
            (FeatureDef::PathPattern(pattern), Some(FeatureDef::PathPattern(before))) => {
                pattern.cell_names |= before.cell_names;
            }
            _ => {}
        }
        // A pattern of components keeps the copies released from it
        // (mitcad#3657) when an edit leaves them out (its panel does not
        // show them), those of the sources and targets it still has.
        if let Some(before) = old
            && std::mem::discriminant(before) == std::mem::discriminant(&resolved)
        {
            let kept: Vec<_> = crate::features::component_pattern::released(before)
                .iter()
                .filter(|r| crate::features::component_pattern::still_makes(&resolved, r))
                .cloned()
                .collect();
            if let Some(released) = crate::features::component_pattern::released_mut(&mut resolved)
                && released.is_empty()
            {
                *released = kept;
            }
        }
        // A mirror of components keeps the mirrored components it made
        // (mitcad#5521) when an edit leaves them out (its panel does not
        // show them), those of the sources it still mirrors while it makes
        // mirror images; the others go with their components
        // (`DocState::settle_mirrored_components`).
        if let (FeatureDef::Mirror(mirror), Some(FeatureDef::Mirror(before))) = (&mut resolved, old)
            && mirror.mirrored.is_empty()
            && mirror.makes_mirror_images()
            && let crate::features::PatternObjects::Components { occurrences } = &mirror.objects
        {
            mirror.mirrored = before
                .mirrored
                .iter()
                .filter(|m| occurrences.contains(&m.source))
                .cloned()
                .collect();
        }
        // A Flex item's length is a reference parameter of its own
        // (mitcad#1713).
        if let FeatureDef::Flex(flex) = &mut resolved {
            let new = crate::features::flex::settle_length(
                flex,
                params,
                owner,
                owner_name,
                old_slots.get("length").copied(),
            )
            .map_err(invalid)?;
            created.extend(new);
        }
        // A growing helix without a construction keeps the one it had, else
        // it is Mitcad's (mitcad#83).
        if let FeatureDef::Helix(helix) = &mut resolved {
            let had = match old {
                Some(FeatureDef::Helix(old)) => old.construction,
                _ => None,
            };
            helix.settle_construction(had.unwrap_or(HelixConstruction::Mitcad));
        }
        // A modelled thread made or edited without `ends` runs out
        // (mitcad#1300).
        if let FeatureDef::Thread(thread) = &mut resolved {
            thread.settle_ends(crate::features::thread::ThreadEnds::RunOut);
        }
        // So does a hole's (mitcad#1307).
        if let FeatureDef::Hole(hole) = &mut resolved {
            hole.settle_thread_ends(crate::features::thread::ThreadEnds::RunOut);
        }
        if let FeatureDef::SheetFace(face) = &mut resolved {
            face.settle(match old {
                Some(FeatureDef::SheetFace(old)) => Some(old),
                _ => None,
            });
        }
        crate::features::sheet_folded::settle(&mut resolved, old);
        // A Flex item's body takes the material and the appearance its
        // item names (mitcad#1713).
        if let FeatureDef::Flex(flex) = &resolved {
            let before = match old {
                Some(FeatureDef::Flex(old)) => Some(&old.item),
                _ => None,
            };
            self.settle_flex_look(owner, &flex.item, before);
        }
        // A custom thread's designation, a thread's or a tapped hole's,
        // without its outer spaces (mitcad#4503).
        match &mut resolved {
            FeatureDef::Thread(thread) => {
                if let Some(custom) = &mut thread.custom {
                    custom.settle();
                }
            }
            FeatureDef::Hole(hole) => {
                if let Some(custom) = hole.thread.as_mut().and_then(|t| t.custom.as_mut()) {
                    custom.settle();
                }
            }
            _ => {}
        }
        // A change of a library size's basis, values or designation
        // detaches it from the library; an edit that leaves them keeps its
        // origin (mitcad#4520).
        thread_library::settle_origin(old_thread.as_ref(), &mut resolved, &self.parameters);
        // So does a change of the values of library sheet rules
        // (mitcad#6984).
        sheet_rules_library::settle_origin(old_rules.as_ref(), &mut resolved, &self.parameters);
        Ok((resolved, created, kept))
    }

    /// The features that refer to any of `of`, directly or through each
    /// other, in timeline order.
    pub fn dependents(&self, of: &BTreeSet<FeatureUid>) -> Vec<FeatureUid> {
        let mut affected = of.clone();
        let mut dependents = Vec::new();
        // A feature only refers to earlier ones, so one pass in order finds
        // all transitive dependents.
        for entry in &self.features {
            if affected.contains(&entry.uid) {
                continue;
            }
            // (An end cut to a face stays without it, mitcad#8196.)
            let (named, occurrences) = match &entry.def {
                FeatureDef::EdgeFrame(frames) => (
                    frames.line_references().features,
                    frames.occurrence.0.clone(),
                ),
                def => (
                    def.info().references().features,
                    crate::joints::referenced_occurrences(def),
                ),
            };
            if named.iter().any(|f| affected.contains(f))
                || occurrences.iter().any(|uid| {
                    self.assembly
                        .occurrence(*uid)
                        .and_then(|o| o.pattern.as_ref())
                        .is_some_and(|p| affected.contains(&p.feature))
                })
                || entry.def.active_cut_scope().is_some_and(|scope| {
                    self.features
                        .iter()
                        .take_while(|f| f.uid != entry.uid)
                        .any(|f| affected.contains(&f.uid) && scope.depends_on(&self.assembly, f))
                })
            {
                affected.insert(entry.uid);
                dependents.push(entry.uid);
            }
        }
        dependents
    }

    /// Drops the cut scopes' exclusions of what a delete took out of the
    /// design (mitcad#1236): an excluded occurrence, an excluded body or
    /// its maker. A scope refers to nothing it leaves alone, so the delete
    /// neither needs it nor makes it fail.
    pub fn drop_gone_exclusions(&mut self) {
        let features: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        let made = |body: BodyUid| features.contains(&body.feature);
        let mut changed = Vec::new();
        for (i, entry) in self.features.iter().enumerate() {
            if let Some(scope) = entry.def.stored_cut_scope() {
                let mut scope = scope.clone();
                let dropped = scope.drop_gone_exclusions(&self.assembly, &made);
                if !dropped.is_empty() {
                    changed.push((i, scope));
                }
            }
        }
        for (i, scope) in changed {
            if let Some(slot) = Arc::make_mut(&mut self.features[i]).def.cut_scope_mut() {
                *slot = Some(scope);
            }
        }
    }

    /// Joints aimed at an end that is gone stand square again.
    fn drop_gone_aims(&mut self) {
        let features: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        for i in 0..self.features.len() {
            let FeatureDef::Joint(joint) = &self.features[i].def else {
                continue;
            };
            let gone = joint.aim.as_ref().is_some_and(|aim| {
                let path = &aim.to.occurrence.0;
                let made = match &aim.to.geometry {
                    crate::features::geom_ref::GeomRef::Datum(uid) => features.contains(uid),
                    _ => true,
                };
                !made || path.iter().any(|o| self.assembly.occurrence(*o).is_none())
            });
            if gone && let FeatureDef::Joint(joint) = &mut Arc::make_mut(&mut self.features[i]).def
            {
                joint.aim = None;
            }
        }
    }

    /// The notices of the cut-scope exclusions `before` had that this
    /// state's features no longer have ([`DocState::drop_gone_exclusions`]),
    /// named as `before` named them: one information per exclusion, about
    /// its feature.
    pub fn dropped_exclusions(&self, before: &DocState) -> Vec<crate::notice::Notice> {
        let place = |path: &[OccurrenceUid]| {
            if path.is_empty() {
                before.assembly.root_name.clone()
            } else {
                before.assembly.path_name(path)
            }
        };
        let mut notices = Vec::new();
        for entry in &self.features {
            let Some(was) = before.entry(entry.uid).map(|e| &e.def) else {
                continue;
            };
            let (Some(now), Some(was)) = (entry.def.stored_cut_scope(), was.stored_cut_scope())
            else {
                continue;
            };
            let kept = now.exclusions();
            for gone in was.exclusions().into_iter().filter(|e| !kept.contains(e)) {
                let what = match &gone {
                    Exclusion::Component(target) => place(&target.occurrence.0),
                    Exclusion::Body(target) => {
                        let name = before.body_names.get(&target.body);
                        let name = name.cloned().unwrap_or_else(|| target.body.to_string());
                        format!("body {name} of {}", place(&target.occurrence.0))
                    }
                };
                let message = format!(
                    "{}: its exclusion of {what} was dropped; it is no longer in the design",
                    entry.name
                );
                notices.push(crate::notice::Notice::info(message).with_target(entry.uid));
            }
        }
        notices
    }

    fn names_of(&self, uids: &[FeatureUid]) -> Vec<String> {
        uids.iter()
            .map(|uid| {
                self.entry(*uid)
                    .map_or_else(|| uid.to_string(), |f| f.name.clone())
            })
            .collect()
    }

    /// Removes the parameters a feature owned that nothing uses any more
    /// (no feature and no other parameter's expression); used ones become
    /// user parameters when the feature is gone.
    pub fn release_params(&mut self, owner: FeatureUid) {
        let used = self.params_in_use(&BTreeSet::from([owner]));
        let exists = self.position(owner).is_some();
        self.parameters
            .release(&BTreeSet::from([owner]), exists, &|id| used.contains(&id));
        // A reference whose driven dimension is gone keeps its last value
        // as a user parameter (mitcad#231).
        if exists {
            let kept: BTreeSet<ParamId> = match self.entry(owner).map(|e| &e.def) {
                Some(FeatureDef::Sketch(def)) => {
                    def.dimensions.iter().filter_map(|d| d.reference).collect()
                }
                // A 3D sketch's driven dimensions too (mitcad#1661).
                Some(FeatureDef::SpatialSketch(def)) => {
                    def.dimensions.iter().filter_map(|d| d.reference).collect()
                }
                // A bound length keeps its own reference (mitcad#375).
                // With what it measures of its cut to a face (mitcad#8196).
                Some(FeatureDef::BoundLength(def)) => std::iter::once(def.parameter)
                    .chain(def.trim.iter().flat_map(|trim| trim.measured()))
                    .collect(),
                // So does a measured parameter (mitcad#4708).
                Some(FeatureDef::MeasuredParameter(def)) => BTreeSet::from([def.parameter]),
                // A Flex item keeps its length (mitcad#1713).
                Some(FeatureDef::Flex(def)) => def.length.into_iter().collect(),
                // An edge frame keeps its miter angles (mitcad#2234).
                Some(FeatureDef::EdgeFrame(def)) => def
                    .start_angle
                    .into_iter()
                    .chain(def.end_angle)
                    .chain(crate::features::edge_frame::trim_parameters(def))
                    .collect(),
                // A shaft groove keeps those it sets (mitcad#6397).
                Some(FeatureDef::ShaftGroove(def)) => def.own_parameters().collect(),
                _ => BTreeSet::new(),
            };
            for id in self.parameters.owned_by(owner) {
                if self.parameters.is_reference(id) && !kept.contains(&id) {
                    self.parameters.set_owner(id, None);
                }
            }
        }
    }

    /// Removes the parameters of features deleted together that nothing
    /// left uses, also those they use of each other in expressions
    /// (mitcad#6722); the others become user parameters.
    fn release_gone_params(&mut self, gone: &BTreeSet<FeatureUid>) {
        let used = self.params_in_use(gone);
        self.parameters
            .release(gone, false, &|id| used.contains(&id));
    }

    /// Whether the parameter `id`, which `owner` had, is a user parameter
    /// that a deletion of `owner` left.
    fn left_by_deletion(&self, id: ParamId, owner: FeatureUid) -> bool {
        self.parameters.get(id).is_some()
            && self.parameters.owner(id).is_none()
            && self.position(owner).is_none()
    }

    /// Of the parameters `owned` (with the features that had them), those a
    /// deletion left for something that is gone by now go too, as when all
    /// went in one [`DocState::remove_features`] (mitcad#6722). Whether any
    /// went.
    fn release_left_params(&mut self, owned: &[(ParamId, FeatureUid)]) -> bool {
        let mut gone = BTreeSet::new();
        let mut left = 0;
        for (id, owner) in owned {
            if self.left_by_deletion(*id, *owner) {
                self.parameters.set_owner(*id, Some(*owner));
                gone.insert(*owner);
                left += 1;
            }
        }
        if left == 0 {
            return false;
        }
        self.release_gone_params(&gone);
        let kept = owned
            .iter()
            .filter(|(id, owner)| self.left_by_deletion(*id, *owner))
            .count();
        kept < left
    }

    /// The parameters something other than a parameter's expression uses,
    /// as far as releasing those of the features `gone` asks.
    fn params_in_use(&self, gone: &BTreeSet<FeatureUid>) -> BTreeSet<ParamId> {
        let mut used = used_params(&self.features);
        // Those that bindings use stay too (mitcad#800), and those of the
        // form's conditions and formulas (mitcad#2691).
        used.extend(self.binding_param_ids());
        used.extend(self.form_param_ids());
        // And those the values of explode steps use (mitcad#6678).
        used.extend(self.explode_param_ids());
        // Those of names' formulas, Equation Curves and linked designs'
        // options (mitcad#6697).
        used.extend(self.stored_parameter_ids());
        // And those CAM's values (mitcad#1830) and its toolpath patterns'
        // spacings (mitcad#6686) use.
        used.extend(
            self.cam
                .parameter_names()
                .iter()
                .filter_map(|name| self.parameters.find(name)),
        );
        // And those a drawing sketch's dimension or a drawing's dimensional
        // constraint reads (mitcad#6738): of the gone features' own, the
        // only ones that can go.
        used.extend(
            self.parameters
                .owned()
                .into_iter()
                .filter(|(_, owner)| gone.contains(owner))
                .map(|(id, _)| id)
                .filter(|id| self.drawing_reads_parameter(&self.parameters.name(*id))),
        );
        used
    }

    /// Refuses uses of reference parameters (mitcad#231) the timeline gives
    /// no value: a reference is known only after its sketch, so only the
    /// features after it may use it, directly or through other parameters'
    /// expressions, and the sketch's own driving dimensions (mitcad#1116:
    /// solved after it, see [`DocState::check_driven_uses`]) and pattern
    /// spacings and angles (mitcad#2057; a 3D sketch's patterns not), not
    /// its offsets, texts or placement. The refusal names the value that
    /// uses it in words (`Sketch1's offset distance`).
    pub(crate) fn check_reference_order(&self) -> Result<(), ModelError> {
        // Measured parameters' values the same way (mitcad#4708).
        self.check_measured_order()?;
        // Each reference: its sketch's position and name, and its dimension.
        let mut refs: HashMap<ParamId, (usize, &str, crate::sketch::ConstraintUid)> =
            HashMap::new();
        for (position, entry) in self.features.iter().enumerate() {
            if let FeatureDef::Sketch(def) = &entry.def {
                for d in &def.dimensions {
                    if let Some(id) = d.reference {
                        refs.insert(id, (position, entry.name.as_str(), d.id));
                    }
                }
            }
            // A 3D sketch's (mitcad#1661).
            if let FeatureDef::SpatialSketch(def) = &entry.def {
                for d in &def.dimensions {
                    if let Some(id) = d.reference {
                        refs.insert(id, (position, entry.name.as_str(), d.id));
                    }
                }
            }
        }
        if refs.is_empty() {
            return Ok(());
        }
        let table = self.parameters.table();
        // The references each parameter's value depends on, itself included.
        let mut memo: HashMap<ParamId, BTreeSet<ParamId>> = HashMap::new();
        let mut uses = |id: ParamId| -> BTreeSet<ParamId> {
            if let Some(found) = memo.get(&id) {
                return found.clone();
            }
            let mut found = BTreeSet::new();
            let mut seen = BTreeSet::from([id]);
            let mut todo = vec![id];
            while let Some(p) = todo.pop() {
                if refs.contains_key(&p) {
                    found.insert(p);
                }
                for d in table.get(p).map(|p| p.dependencies()).unwrap_or_default() {
                    if seen.insert(*d) {
                        todo.push(*d);
                    }
                }
            }
            memo.insert(id, found.clone());
            found
        };
        for (position, entry) in self.features.iter().enumerate() {
            // What the feature uses: a sketch's own references are not uses.
            let mut used = entry.def.params();
            // A sketch's driving dimensions may use its own references
            // (mitcad#1116), and so may its patterns' spacings and angles
            // (mitcad#2057: users like the dimensions, solved in stages);
            // its other values (offsets, texts, placement) not. Each value
            // refused, in words.
            let mut solved_values = BTreeSet::new();
            let mut other_values: BTreeMap<ParamId, &'static str> = BTreeMap::new();
            // Its patterns may use them (a 3D sketch's planar patterns not).
            let mut patterns_may = false;
            if let FeatureDef::Sketch(def) = &entry.def {
                for r in def.dimensions.iter().filter_map(|d| d.reference) {
                    if let Some(i) = used.iter().position(|p| *p == r) {
                        used.swap_remove(i);
                    }
                }
                solved_values.extend(def.dimensions.iter().filter_map(|d| d.value));
                solved_values.extend(def.patterns.iter().flat_map(|p| p.values()).copied());
                patterns_may = true;
                let _ = def.map_params(&mut |slot, id: &ParamId| {
                    if !slot.starts_with("dimensions[") && !slot.starts_with("patterns[") {
                        other_values.entry(*id).or_insert(sketch_value_words(slot));
                    }
                    Ok::<_, ()>(())
                });
            }
            // A 3D sketch's driving dimensions may use its own references
            // too (mitcad#1661: solved in stages).
            if let FeatureDef::SpatialSketch(def) = &entry.def {
                for r in def.dimensions.iter().filter_map(|d| d.reference) {
                    if let Some(i) = used.iter().position(|p| *p == r) {
                        used.swap_remove(i);
                    }
                }
                solved_values.extend(def.dimensions.iter().filter_map(|d| d.value));
                let _ = def.map_params(&mut |slot, id: &ParamId| {
                    if !slot.starts_with("dimensions[") {
                        other_values.entry(*id).or_insert(sketch_value_words(slot));
                    }
                    Ok::<_, ()>(())
                });
            }
            for id in used {
                let in_solve = solved_values.contains(&id) && !other_values.contains_key(&id);
                for r in uses(id) {
                    let (at, sketch, dimension) = refs[&r];
                    if position < at || (position == at && !in_solve) {
                        let through = if id == r {
                            String::new()
                        } else {
                            format!(" (through parameter {})", self.parameters.name(id))
                        };
                        let (user, who) = if position == at {
                            let user = match other_values.get(&id) {
                                Some(what) => format!("{sketch}'s {what}"),
                                None => format!("{sketch} itself"),
                            };
                            let who = if patterns_may {
                                format!(
                                    "; only its dimensions, pattern spacings and angles, and \
                                     the features after {sketch} can"
                                )
                            } else {
                                format!("; only its dimensions and the features after {sketch} can")
                            };
                            (user, who)
                        } else {
                            (
                                format!("{}, before {sketch} in the timeline,", entry.name),
                                format!("; only features after {sketch} can"),
                            )
                        };
                        return Err(invalid(format!(
                            "{} is what the driven dimension {dimension} of {sketch} measures: \
                             {user} cannot use it{through}{who}",
                            self.parameters.name(r)
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// Refuses uses of a measured parameter's value (mitcad#4708) the
    /// timeline gives no value: it is known only after its feature, so only
    /// the features after it may use it, directly or through other
    /// parameters' expressions. The refusal names the parameter, its
    /// feature and the feature that uses it.
    fn check_measured_order(&self) -> Result<(), ModelError> {
        let mut measured: HashMap<ParamId, (usize, &str)> = HashMap::new();
        for (position, entry) in self.features.iter().enumerate() {
            if let FeatureDef::MeasuredParameter(def) = &entry.def {
                measured.insert(def.parameter, (position, entry.name.as_str()));
            }
            // The sizes a shaft groove sets (mitcad#6397).
            if let FeatureDef::ShaftGroove(def) = &entry.def {
                for id in def.own_parameters() {
                    measured.insert(id, (position, entry.name.as_str()));
                }
            }
        }
        if measured.is_empty() {
            return Ok(());
        }
        let table = self.parameters.table();
        for (position, entry) in self.features.iter().enumerate() {
            if matches!(entry.def, FeatureDef::MeasuredParameter(_)) {
                // Its own parameter is its only value.
                continue;
            }
            // A shaft groove's own are results, not values it uses.
            let used = match &entry.def {
                FeatureDef::ShaftGroove(def) => def.used_parameters(),
                def => def.params(),
            };
            for id in used {
                let mut seen = BTreeSet::from([id]);
                let mut todo = vec![id];
                while let Some(p) = todo.pop() {
                    if let Some(&(at, name)) = measured.get(&p)
                        && position == at
                    {
                        return Err(invalid(format!(
                            "{} is what {name} finds: {name} itself cannot use it; only features \
                             after {name} can",
                            self.parameters.name(p)
                        )));
                    }
                    if let Some(&(at, name)) = measured.get(&p)
                        && position < at
                    {
                        let through = if id == p {
                            String::new()
                        } else {
                            format!(" (through parameter {})", self.parameters.name(id))
                        };
                        return Err(invalid(format!(
                            "{} is what {name} measures: {}, before {name} in the timeline, \
                             cannot use it{through}; only features after {name} can",
                            self.parameters.name(p),
                            entry.name
                        )));
                    }
                    for d in table.get(p).map(|p| p.dependencies()).unwrap_or_default() {
                        if seen.insert(*d) {
                            todo.push(*d);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Refuses a circular dependency in a sketch whose driving dimensions or
    /// patterns use its own driven ones (mitcad#1116, mitcad#2057): a
    /// driving dimension or a pattern that can move what a driven dimension
    /// it uses measures, directly or through
    /// other driven dimensions (`mitcad_sketch::driven`). Sketches whose
    /// definition and parameters are those of `before` are not checked
    /// again.
    pub(crate) fn check_driven_uses(&self, before: Option<&DocState>) -> Result<(), ModelError> {
        let params = &self.parameters;
        let same_params = before.is_some_and(|b| b.parameters == *params);
        for entry in &self.features {
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            let uses = crate::features::sketch::driven_uses(def, params);
            if uses.is_empty() {
                continue;
            }
            if same_params
                && before
                    .and_then(|b| b.entry(entry.uid))
                    .is_some_and(|old| old.def == entry.def)
            {
                continue;
            }
            mitcad_sketch::driven::check_uses(
                def,
                &uses,
                &mut |id| {
                    params
                        .value(id)
                        .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
                },
                &|id| params.name(id),
            )
            .map_err(|e| invalid(format!("{}: {e}", entry.name)))?;
        }
        Ok(())
    }

    /// Takes the values driven dimensions measured in a recompute into
    /// their reference parameters (mitcad#231).
    pub(crate) fn take_measured(&mut self, measured: &[(ParamId, f64)]) {
        for (id, value) in measured {
            let _ = self.parameters.set_measured(*id, *value);
        }
    }

    /// Takes what the features a recompute evaluated remember of the
    /// pieces of their splits (mitcad#408); features it did not evaluate
    /// (suppressed, rolled back, failed) keep theirs.
    pub(crate) fn take_split_pieces(&mut self, made: &crate::features::SplitPieces) {
        for (feature, groups) in made {
            if groups.is_empty() {
                self.split_pieces.remove(feature);
            } else if self.split_pieces.get(feature) != Some(groups) {
                self.split_pieces.insert(*feature, groups.clone());
            }
        }
    }

    /// Gives every sketch's driven dimensions their reference parameters,
    /// as a design file read without them needs (mitcad#231).
    pub(crate) fn settle_references(&mut self) -> Result<(), ModelError> {
        for i in 0..self.features.len() {
            let entry = &self.features[i];
            // A 3D sketch's (mitcad#1661).
            if let FeatureDef::SpatialSketch(def) = &entry.def {
                let mut def = def.clone();
                let (uid, name) = (entry.uid, entry.name.clone());
                mitcad_sketch::spatial_edit::settle_spatial_references(
                    &mut def,
                    &mut self.parameters,
                    uid,
                    &name,
                    None,
                )
                .map_err(invalid)?;
                if let FeatureDef::SpatialSketch(old) = &self.features[i].def
                    && *old != def
                {
                    let mut entry = (*self.features[i]).clone();
                    entry.def = FeatureDef::SpatialSketch(def);
                    self.features[i] = Arc::new(entry);
                }
                continue;
            }
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            let mut def = def.clone();
            let (uid, name) = (entry.uid, entry.name.clone());
            mitcad_sketch::internal::settle_references(
                &mut def,
                &mut self.parameters,
                uid,
                &name,
                &|_| None,
                None,
            )
            .map_err(invalid)?;
            let FeatureDef::Sketch(old) = &self.features[i].def else {
                continue;
            };
            if *old != def {
                let mut entry = (*self.features[i]).clone();
                entry.def = FeatureDef::Sketch(def);
                self.features[i] = Arc::new(entry);
            }
        }
        Ok(())
    }

    /// Refuses a unit for a parameter that a feature uses as another kind
    /// of value (an angle for a length).
    #[doc(hidden)]
    pub fn check_unit_change(&self, id: ParamId, unit: Unit) -> Result<(), ModelError> {
        for entry in &self.features {
            let mut wrong = None;
            // A derived part's values have its source's units (mitcad#801).
            let free = matches!(entry.def, FeatureDef::DerivedPart(_));
            let _ = entry.def.map_params(&mut |slot, p: &ParamId| {
                if free && slot.starts_with("parameters.") {
                    return Ok::<_, ()>(());
                }
                if *p == id && wrong.is_none() && !fits_slot(unit, slot_unit(slot)) {
                    wrong = Some(slot_unit(slot));
                }
                Ok::<_, ()>(())
            });
            if let Some(expected) = wrong {
                return Err(ParameterError::UnitInUse {
                    name: self.parameters.name(id),
                    unit,
                    user: entry.name.clone(),
                    expected,
                }
                .into());
            }
        }
        Ok(())
    }

    /// The features that use a parameter, by name, then the bindings and the
    /// rest that is no parameter and no configuration, in words.
    fn param_users(&self, id: ParamId) -> Vec<String> {
        let mut users: Vec<String> = self
            .features
            .iter()
            .filter(|f| f.def.params().contains(&id))
            .map(|f| f.name.clone())
            .collect();
        // The bindings that use it (mitcad#800), and CAM's setups and
        // operations (mitcad#1830).
        let name = self.parameters.name(id);
        users.extend(self.binding_users(&name));
        users.extend(self.cam.parameter_users(&name));
        // The form's conditions and formulas (mitcad#2691).
        users.extend(self.form_users(&name));
        // The formulas of names, Equation Curves and linked designs'
        // options (mitcad#6697).
        users.extend(self.stored_parameter_users(&name));
        // The distances and angles of explode steps (mitcad#6678).
        users.extend(self.explode_users(&name));
        // The drawing sketches' dimensions (mitcad#6734).
        users.extend(self.drawing_sketch_parameter_users(&name));
        // The drawings' dimensional constraints (mitcad#6738).
        users.extend(self.drafting_parameter_users(&name));
        // The cut sheets' lengths (mitcad#7222).
        users.extend(self.cut_sheet_parameter_users(&name));
        users
    }

    /// What uses a parameter, in words (mitcad#2202): the features, the
    /// bindings, CAM's setups and operations, the explode views, the
    /// drawing sketches' dimensions, the drawings' dimensional constraints,
    /// the configuration's rules, options and columns, and the parameters
    /// whose expressions refer to it. `delete_parameter` refuses a
    /// parameter while any of them uses it; the Parameters window disables
    /// its delete button and says why.
    pub fn parameter_users(&self, name: &str) -> Vec<String> {
        let Some(id) = self.parameters.find(name) else {
            return Vec::new();
        };
        let mut users = self.param_users(id);
        users.extend(
            self.configurations
                .rules_using(name)
                .into_iter()
                .map(|rule| format!("the rule {rule}")),
        );
        if self.configurations.is_option(name)
            || self.configurations.parameters.iter().any(|p| p == name)
        {
            users.push("the configurations".to_owned());
        }
        users.extend(
            self.parameters
                .table()
                .dependents(id)
                .into_iter()
                .map(|dependent| {
                    // A feature's dimension with its feature: `d1 of the
                    // feature Extrude1`.
                    let name = self.parameters.name(dependent);
                    match self
                        .parameters
                        .owner(dependent)
                        .and_then(|owner| self.entry(owner))
                    {
                        Some(feature) => format!("{name} of the feature {}", feature.name),
                        None => name,
                    }
                }),
        );
        users
    }

    /// Whether anything but one value slot of `feature` uses parameter `id`
    /// (mitcad#3213, a radius made a diameter): another of its slots,
    /// another feature, a binding, the form, a name's formula, an Equation
    /// Curve, a linked design's option, an explode step, CAM, a drawing
    /// (its sketches' dimensions and its dimensional constraints,
    /// mitcad#6738) or the
    /// configurations. The expressions of other parameters are not counted:
    /// the sketch edit reads them itself.
    pub fn parameter_used_besides_slot(&self, id: ParamId, feature: FeatureUid) -> bool {
        let slots: usize = self
            .features
            .iter()
            .map(|f| {
                let uses = f.def.params().iter().filter(|p| **p == id).count();
                if f.uid == feature {
                    uses.saturating_sub(1)
                } else {
                    uses
                }
            })
            .sum();
        if slots > 0
            || self.binding_param_ids().contains(&id)
            || self.form_param_ids().contains(&id)
            || self.explode_param_ids().contains(&id)
            || self.stored_parameter_ids().contains(&id)
        {
            return true;
        }
        let name = self.parameters.name(id);
        self.cam.parameter_names().contains(&name)
            || self.drawing_reads_parameter(&name)
            || !self.configurations.rules_using(&name).is_empty()
            || self.configurations.is_option(&name)
            || self.configurations.parameters.contains(&name)
    }

    /// Adds a feature to the active component.
    #[doc(hidden)]
    pub fn add_feature(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
    ) -> Result<Added, ModelError> {
        self.add_feature_in(def, name, self.assembly.active)
    }

    /// Adds a feature to a component at the marker; a new-component
    /// operation also makes its component, placed in that one.
    pub fn add_feature_in(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
        component: ComponentUid,
    ) -> Result<Added, ModelError> {
        if !self.assembly.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        let uid = self.new_uid();
        let name = match name {
            Some(name) => {
                self.check_feature_name(name)?;
                name.to_owned()
            }
            // Rules copied from a library have its name (mitcad#6984).
            None => sheet_rules_library::feature_name(self, def)
                .unwrap_or_else(|| self.default_name(name_base(def))),
        };
        let (def, parameters, _) = self.resolve(def, uid, &name, None)?;
        let mut entry = FeatureEntry {
            uid,
            name: name.clone(),
            suppressed: false,
            component,
            def,
        };
        self.link_profiles(&mut entry);
        self.check_feature(self.marker, &entry)
            .and_then(|()| self.check_frames(&entry))
            .map_err(ModelError::Invalid)?;
        self.check_values(&entry.def)?;
        self.settle_structure(&mut entry)?;
        self.insert_resolved(entry)?;
        // A Panelize's panels: materials, components (mitcad#2005).
        self.sync_panels(uid, None)?;
        // A Wing Structure's materials are there (mitcad#7196).
        self.check_structure_materials(uid, None)?;
        // A Print Regions' colours as appearances (mitcad#3837).
        self.sync_print_region_looks(uid);
        Ok(Added {
            uid,
            name,
            parameters,
        })
    }

    /// Removes features with the parameters they owned, their bodies'
    /// names and attributes and the components they made (when nothing
    /// else is in them). Returns the removed features in timeline order.
    pub fn remove_features(&mut self, removed: &BTreeSet<FeatureUid>) -> Vec<FeatureUid> {
        let order: Vec<FeatureUid> = self
            .features
            .iter()
            .map(|f| f.uid)
            .filter(|f| removed.contains(f))
            .collect();
        let before_marker = self.features[..self.marker]
            .iter()
            .filter(|f| removed.contains(&f.uid))
            .count();
        self.features.retain(|f| !removed.contains(&f.uid));
        self.assembly.occurrences.retain(|o| {
            o.pattern
                .as_ref()
                .is_none_or(|p| !removed.contains(&p.feature))
        });
        self.marker -= before_marker;
        // A part centred between profiles one of which went is bound to
        // its side's nearer end before the parameters go (mitcad#1401).
        self.fall_back_gaps();
        // The components they made go before the parameters: the formulas of
        // their names use none any more (mitcad#6697).
        self.release_components(removed);
        self.release_gone_params(&order.iter().copied().collect());
        self.body_names
            .retain(|body, _| !removed.contains(&body.feature));
        self.body_attributes
            .retain(|body, _| !removed.contains(&body.feature));
        self.feature_visibility
            .retain(|uid, _| !removed.contains(uid));
        self.datum_display_sizes
            .retain(|uid, _| !removed.contains(uid));
        self.datum_display_offsets
            .retain(|uid, _| !removed.contains(uid));
        self.datum_screen_sizes.retain(|uid| !removed.contains(uid));
        self.feature_folders.retain(|uid, _| !removed.contains(uid));
        self.built_parts.retain(|uid, _| !removed.contains(uid));
        self.import_notes.retain(|uid, _| !removed.contains(uid));
        self.masking_stand_ins.retain(|uid| !removed.contains(uid));
        self.acknowledged_warnings
            .retain(|uid, _| !removed.contains(uid));
        // An appearance that followed a deleted feature's faces goes with
        // it (mitcad#5754): it paints nothing else.
        self.feature_appearances
            .retain(|uid, _| !removed.contains(uid));
        self.drop_orphan_drawings();
        order
    }

    /// After features were deleted: the components they made go too when
    /// nothing else is in them, else they stay as plain components.
    fn release_components(&mut self, removed: &BTreeSet<FeatureUid>) {
        let made: Vec<ComponentUid> = self
            .assembly
            .components
            .iter()
            .filter(|c| c.created_by.is_some_and(|f| removed.contains(&f)))
            .map(|c| c.uid)
            .collect();
        for c in made {
            // One with features, occurrences or drawings of its own stays
            // as a plain component.
            if self.features.iter().any(|f| f.component == c)
                || self.assembly.children(c).next().is_some()
                || self.has_drawings(c)
            {
                if let Some(def) = self.assembly.component_mut(c) {
                    def.created_by = None;
                    def.created_for = None;
                }
            } else {
                self.assembly.remove(c);
            }
        }
    }

    pub fn edit_feature(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<Vec<String>, ModelError> {
        self.edit_feature_keeping(uid, def)
            .map(|(created, _)| created)
    }

    /// [`DocState::edit_feature`], also returning the slots' own parameters
    /// kept as user parameters because their new values use them
    /// (mitcad#1536).
    pub fn edit_feature_keeping(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<(Vec<String>, Vec<KeptSlotParameter>), ModelError> {
        self.edit_feature_following(uid, def, None)
    }

    /// [`DocState::edit_feature_keeping`]; with `follow`, the later
    /// features that work only on the geometry the feature makes go with
    /// it when the edit changes its operation (mitcad#2185,
    /// [`DocState::follow_operation`]): into the component it now makes,
    /// or back into its own component before the one it made goes.
    pub fn edit_feature_following(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
        follow: Option<&OperationFollow>,
    ) -> Result<(Vec<String>, Vec<KeptSlotParameter>), ModelError> {
        let position = self.require(uid)?;
        let old = self.features[position].clone();
        if old.def.type_name() != def.type_name() {
            return Err(invalid(format!(
                "cannot change {} ({}) into a {}",
                old.name,
                old.def.type_name(),
                def.type_name()
            )));
        }
        // Another source of a derived part is one the design has
        // (mitcad#7465): a design saved without it would not open.
        if let (FeatureDef::DerivedPart(before), FeatureDef::DerivedPart(after)) = (&old.def, def)
            && before.source != after.source
            && self.library_sources.get(after.source).is_none()
        {
            return Err(invalid(format!(
                "library source {} is not in the design",
                after.source
            )));
        }
        // A chamfer keeps its form (mitcad#3943): edge sets or vertices.
        if let (FeatureDef::Chamfer(before), FeatureDef::Chamfer(after)) = (&old.def, def)
            && before.vertices.is_empty() != after.vertices.is_empty()
        {
            let (was, would) = if before.vertices.is_empty() {
                ("edge", "vertex")
            } else {
                ("vertex", "edge")
            };
            return Err(invalid(format!(
                "a chamfer keeps its type: an edit cannot make the {was} chamfer {} a {would} chamfer",
                old.name
            )));
        }
        // One side or two before the edit, with the values before it
        // (mitcad#4560).
        let sides_before = cap_sides::two_sided_caps(&old.def, &|id| self.parameters.value(id));
        let (def, created, kept) = self.resolve(def, uid, &old.name, Some(&old.def))?;
        let mut entry = FeatureEntry {
            def,
            ..(*old).clone()
        };
        self.link_profiles(&mut entry);
        self.check_feature(position, &entry)
            .and_then(|()| self.check_frames(&entry))
            .map_err(ModelError::Invalid)?;
        self.check_values(&entry.def)?;
        self.settle_structure(&mut entry)?;
        self.features[position] = Arc::new(entry);
        self.sync_point_pattern(uid)?;
        // An Extrude or a Revolve changed between one side and two: what
        // refers to its caps keeps their places (mitcad#4560).
        let sides_after = cap_sides::two_sided_caps(&self.features[position].def, &|id| {
            self.parameters.value(id)
        });
        if let (Some(before), Some(after)) = (sides_before, sides_after)
            && before != after
        {
            self.swap_cap_names(uid, position)?;
        }
        // What works only on its geometry follows it (mitcad#2185): into
        // the component it now makes (made first), or back into its own.
        let mut from: BTreeSet<ComponentUid> = self.assembly.all_created_by(uid).collect();
        self.make_components(uid);
        if let Some(follow) = follow {
            if from.is_empty() {
                from.insert(old.component);
            }
            self.follow_operation(uid, &from, follow);
        }
        // The features after it may refer to what the edit removed.
        for later in position + 1..self.features.len() {
            let entry = self.features[later].clone();
            self.check_feature(later, &entry)
                .map_err(|e| invalid(format!("{} would no longer work: {e}", entry.name)))?;
        }
        self.drop_components(uid)?;
        // A Panelize's panels: materials, components (mitcad#2005).
        self.sync_panels(uid, Some(&old.def))?;
        // A Wing Structure's materials are there (mitcad#7196).
        self.check_structure_materials(uid, Some(&old.def))?;
        // A Print Regions' colours as appearances (mitcad#3837).
        self.sync_print_region_looks(uid);
        self.release_params(uid);
        Ok((created, kept))
    }
}

/// Sketches and construction geometry are in their component's
/// coordinates, so a feature uses only those of its own component (F6);
/// a joint's origins use those of the components they are on.
pub(crate) fn check_components(
    assembly: &Assembly,
    features: &[Arc<FeatureEntry>],
    index: &crate::feature_index::FeatureIndex,
    entry: &FeatureEntry,
) -> Result<(), String> {
    if !assembly.exists(entry.component) {
        return Err(format!("component {} does not exist", entry.component));
    }
    if let FeatureDef::PatternAtPoints(def) = &entry.def {
        return def.check_components(assembly, features, entry);
    }
    // Patterns and mirrors of components: references picked on other
    // occurrences, a pattern followed (mitcad#3111).
    if crate::features::component_pattern::repeats_components(&entry.def) {
        return crate::features::component_pattern::check_components(assembly, features, entry);
    }
    // A move's points and axes may be picked in occurrences (mitcad#699).
    if let Some(spec) = entry.def.move_spec() {
        return spec.check_components(assembly, features, entry);
    }
    // Joints use geometry of the components their occurrences place
    // (mitcad#55).
    if let Some(result) = crate::joints::check_components(assembly, features, entry) {
        return result;
    }
    // What its links name (mitcad#100) is geometry of the component each
    // leads to: a sketch's plane and projections, sketch profiles, paths,
    // construction geometry (mitcad#6459: of every feature alike); a path
    // that leads nowhere now is left to recompute, which reports it. A
    // body's own feature is no geometry a component's coordinates place.
    let linked = linked_features(&entry.def);
    // An Intersection Curve's curve is in its component's coordinates
    // too (mitcad#1417): another component's only through a link.
    // So is a 3D sketch's geometry (mitcad#1543), and a Helix Curve's
    // curve (mitcad#1777).
    let is_placed = |other: &FeatureEntry| {
        crate::joints::placed_geometry(&other.def)
            || other.def.makes_curve()
            || matches!(other.def, FeatureDef::SpatialSketch(_))
    };
    let used = match &entry.def {
        // What a box Envelope holds is geometry of the component its
        // occurrence places (mitcad#7911), its orientation its own's.
        FeatureDef::Envelope(envelope) if !envelope.occurrence.is_empty() => {
            let at =
                crate::joints::path_component(assembly, entry.component, &envelope.occurrence.0);
            if let Ok(at) = at {
                for uid in envelope.source_features() {
                    if let Some(other) = index.find(features, uid)
                        && is_placed(other)
                        && other.component != at
                    {
                        return Err(format!(
                            "{} is in {}, not in {}, whose geometry the envelope holds",
                            other.name,
                            assembly.name(other.component),
                            assembly.name(at)
                        ));
                    }
                }
            }
            envelope.orientation_references().features
        }
        def => def.info().references().features,
    };
    for uid in used {
        let Some(other) = index.find(features, uid) else {
            continue;
        };
        let placed = is_placed(other);
        if let Some((_, link)) = linked.iter().find(|(u, _)| *u == uid) {
            if let Ok(component) = link.source_component(assembly)
                && placed
                && other.component != component
            {
                return Err(format!(
                    "{} is in {}, not in {}, where the link {} leads",
                    other.name,
                    assembly.name(other.component),
                    assembly.name(component),
                    link.source
                ));
            }
            continue;
        }
        if placed && other.component != entry.component {
            return Err(format!(
                "{} is in {}; a feature of {} cannot use it",
                other.name,
                assembly.name(other.component),
                assembly.name(entry.component)
            ));
        }
    }
    Ok(())
}

/// The features whose geometry a definition reads through links, each with
/// its link; not a body's, which its component's coordinates do not place.
fn linked_features(def: &FeatureDef) -> Vec<(FeatureUid, &crate::links::OccurrenceLink)> {
    def.links()
        .into_iter()
        .filter(|link| link.is_read() && !matches!(link.key, LinkKey::Body(_)))
        .flat_map(|link| {
            let read = link.link;
            link.key.features().into_iter().map(move |uid| (uid, read))
        })
        .collect()
}

/// Every parameter the features use.
pub(crate) fn used_params(features: &[Arc<FeatureEntry>]) -> BTreeSet<ParamId> {
    features.iter().flat_map(|f| f.def.params()).collect()
}

/// Whether a slot's value uses its own parameter `id` (mitcad#1536):
/// [`value_uses_parameter`], but not for the bare own name, which leaves
/// the slot as it is. Definitions read back from the model name their own
/// parameters so (the `feature` query's `def`, the edits that change one
/// field of a feature), so the bare name must not move anything.
fn uses_own_parameter(params: &Parameters, value: &ValueInput, id: ParamId) -> bool {
    if let ValueInput::Name(text) = value
        && text.trim() == params.name(id)
    {
        return false;
    }
    value_uses_parameter(params, value, id)
}

/// What [`DocState::resolve`] reports of a slot's own parameter `kept` as a
/// user parameter, the slot using `now` (mitcad#1536): the note says it as
/// a sketch dimension's does (`depth is now a user parameter (10 mm);
/// Extrude1 distance is d3 = depth * 2`).
fn kept_slot_parameter(
    params: &Parameters,
    kept: ParamId,
    now: ParamId,
    slot: &str,
    what: &str,
) -> KeptSlotParameter {
    let expression = |id: ParamId| {
        params
            .get(id)
            .map(|p| p.expression().to_owned())
            .unwrap_or_default()
    };
    let name = params.name(kept);
    let parameter = params.name(now);
    let note = format!(
        "{name} is now a user parameter ({}); {what} is {parameter} = {}",
        expression(kept),
        expression(now)
    );
    KeptSlotParameter {
        name,
        slot: slot.to_owned(),
        parameter,
        note,
    }
}

/// The parameters an edit renamed, as (old name, new name): the same id
/// under a new name, where the old name is gone and the new one was free.
fn renamed_parameters(before: &Parameters, after: &Parameters) -> Vec<(String, String)> {
    after
        .table()
        .iter()
        .filter_map(|(id, p)| {
            let old = before.get(id)?.name();
            (old != p.name() && after.find(old).is_none() && before.find(p.name()).is_none())
                .then(|| (old.to_owned(), p.name().to_owned()))
        })
        .collect()
}

/// A feature in the timeline with its status after the last recompute.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineItem<'a> {
    pub entry: &'a FeatureEntry,
    /// None until the document has been recomputed.
    pub status: Option<&'a FeatureStatus>,
    /// What a feature that succeeded built with caveats (P9).
    pub warnings: &'a [String],
    /// What is worth knowing of how it was built (mitcad#1106).
    pub infos: &'a [String],
    /// Where its warnings are about, by message (mitcad#1327).
    pub warning_places: &'a [(String, Vec<crate::notice::NoticePlace>)],
    /// What the importer that made it said (mitcad#170).
    pub import_note: Option<&'a str>,
    /// What its panel points out while it is open, with their places
    /// (mitcad#1914): information notices that do not count in its level.
    pub remarks: &'a [(String, Vec<crate::notice::NoticePlace>)],
}

impl TimelineItem<'_> {
    /// `ok`, `warning` (succeeded with warnings), `error`, `suppressed`,
    /// `rolled_back`, or `pending` before the first recompute.
    pub fn status_text(&self) -> &'static str {
        import_notes::status_text(self.status, self.warnings, self.import_note)
    }

    /// The error of a failed feature, or its import note and warnings.
    pub fn message(&self) -> Option<String> {
        import_notes::status_message(self.status, self.warnings, self.import_note)
    }

    /// The error of a failed feature; None for any other (mitcad#1040: the
    /// queries' `error` carries only a failure).
    pub fn error(&self) -> Option<&str> {
        self.status.and_then(FeatureStatus::error)
    }

    /// Its notices: its error, its warnings, its infos, its import note
    /// ([`feature_notices`]), then its remarks ([`remark_notices`]).
    pub fn notices(&self) -> Vec<crate::notice::Notice> {
        let mut notices = import_notes::feature_notices_placed(
            self.status,
            self.warnings,
            self.infos,
            self.import_note,
            self.entry.uid,
            self.warning_places,
        );
        notices.extend(import_notes::remark_notices(self.remarks, self.entry.uid));
        notices
    }

    /// Its level: error, warning or information ([`feature_level`]).
    pub fn level(&self) -> Option<crate::notice::NoticeLevel> {
        import_notes::feature_level(self.status, self.warnings, self.infos, self.import_note)
    }
}

/// A feature's status as the queries give it: `warning` for one that
/// succeeded with warnings.
pub fn status_text(status: Option<&FeatureStatus>, warnings: &[String]) -> &'static str {
    match status {
        Some(FeatureStatus::Ok) if !warnings.is_empty() => "warning",
        Some(status) => status.as_str(),
        None => "pending",
    }
}

/// A failed feature's error, or a feature's warnings joined.
pub fn status_message(status: Option<&FeatureStatus>, warnings: &[String]) -> Option<String> {
    match status.and_then(FeatureStatus::error) {
        Some(error) => Some(error.to_owned()),
        None if !warnings.is_empty() => Some(warnings.join("; ")),
        None => None,
    }
}

/// A body at the timeline marker.
#[derive(Debug)]
pub struct BodyView<'a, S> {
    pub uid: BodyUid,
    pub name: String,
    /// The shape in its component's coordinates (F6: see
    /// [`Document::body_component`] and [`Document::instances`]).
    pub shape: &'a S,
}

/// A profile region of an evaluated sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileView {
    pub sketch: FeatureUid,
    pub region: RegionKey,
    /// An extrude uses it (the profile is then hidden).
    pub consumed: bool,
    pub face_bounded: bool,
}

/// The first failed feature of a recompute.
#[derive(Debug, Clone, PartialEq)]
pub struct FirstFailure {
    pub uid: FeatureUid,
    pub name: String,
    /// Its error's text for agents and the log (names and coordinates).
    pub message: String,
    /// Its error (mitcad#1612): what a person reads, its places.
    pub error: crate::notice::FeatureError,
}

impl FirstFailure {
    /// What a person reads of it, as an error notice about the feature:
    /// "Chamfer4: <the error's message>", its places (mitcad#1612).
    pub fn notice(&self) -> crate::notice::Notice {
        let mut notice = self.error.notice().with_target(self.uid);
        notice.message = format!("{}: {}", self.name, notice.message);
        notice
    }
}

impl fmt::Display for FirstFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}

/// What the last recompute did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecomputeStats {
    /// Features evaluated (not taken from the cache), in timeline order.
    pub evaluated: Vec<FeatureUid>,
    /// The first feature that failed, in timeline order.
    pub error: Option<FirstFailure>,
    /// How long each of `evaluated` took.
    pub times: Vec<Duration>,
    /// Features whose results came from the result store (P7d), in
    /// timeline order, and how long reading each took.
    pub restored: Vec<FeatureUid>,
    pub restore_times: Vec<Duration>,
}

/// The outcome of a previewed command.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewReport {
    pub sheet_states: serde_json::Value,
    pub uid: FeatureUid,
    pub name: String,
    pub status: FeatureStatus,
    /// What the feature built with caveats (P9).
    pub warnings: Vec<String>,
    /// What is worth knowing of how it was built (mitcad#1106).
    pub infos: Vec<String>,
    /// The own parameters OK will keep as user parameters (mitcad#1536), a
    /// line each: information too, in words that quote the user's names and
    /// expressions as they are (mitcad#6159).
    pub kept_parameters: Vec<String>,
    /// Where its warnings are about, by message (mitcad#1327).
    pub warning_places: crate::notice::WarningPlaces,
    /// What its panel points out while it is open, with their places
    /// (mitcad#1914).
    pub remarks: crate::notice::WarningPlaces,
    /// A pattern's elements by number, suppressed ones too (P9).
    pub elements: Vec<crate::transform::Transform>,
    /// Where each element is, by the same numbers (mitcad#3050): the
    /// middle of its copy as built, or of the originals moved there (a
    /// suppressed element); None where the originals have no box.
    pub element_points: Vec<Option<[f64; 3]>>,
    /// Where a path pattern's copies run along its path (mitcad#3419): its
    /// Start Point, the way the copies go, each element's point on the
    /// path and where the path first bends.
    pub path_run: Option<crate::features::pattern::PathRun>,
    /// Where a flange's sizes are drawn while its panel is open
    /// (mitcad#3717): its Angle, Length, offsets and relief.
    pub flange_sizes: Option<crate::features::sheet_folded::FlangeSizes>,
    /// The corners a Fillet or Chamfer sets back with their worked-out
    /// setbacks (mitcad#3952), also when it failed: its panel starts a
    /// listed corner's distance at them. Each with its body; a preview of
    /// several features lists those of all of them (mitcad#4000).
    pub setback_corners: Option<Vec<SetbackCorner>>,
    pub anchor: Option<crate::features::point_pattern::PatternAnchor>,
    /// Where a sweep's profile lies on its path (mitcad#795).
    pub sweep_place: Option<crate::features::sweep::SweepPlace>,
    /// What a move's motion was worked out from: a Rotate's axis, the
    /// points of Point to Point and Point to Position (mitcad#838).
    pub move_basis: Option<crate::features::moves::MotionBasis>,
    /// The Pocket Insert's seating frame in design coordinates, before its angle.
    pub pocket_insert_frame: Option<crate::transform::Transform>,
    /// New shared-body occurrence instances, in world coordinates.
    pub instances: Vec<crate::assembly::Instance>,
    pub removed_instances: Vec<(Vec<OccurrenceUid>, BodyUid)>,
    pub cut_targets: Option<crate::features::extrude_scope::CutTargets>,
    /// Bodies at the marker after the command: id, name and whether the
    /// command changed or created it.
    pub bodies: Vec<(BodyUid, String, bool)>,
    /// Bodies the command removed.
    pub removed: Vec<BodyUid>,
    pub tool: bool,
    /// Occurrences the command places elsewhere in the design (joints,
    /// moves of occurrences; mitcad#55): each path from the root with its
    /// new placement in the design. An occurrence inside a moved one is
    /// listed too.
    pub placements: Vec<(Vec<OccurrenceUid>, crate::transform::Transform)>,
    /// Where the tool body (`tool`) is in the design (mitcad#636): the
    /// tool is in its feature's component's coordinates, so one entry per
    /// occurrence of that component (the root: one, unplaced), each path
    /// from the root, its placement in the design and whether every
    /// occurrence on the path is shown. Empty without a tool.
    pub tool_instances: Vec<(Vec<OccurrenceUid>, crate::transform::Transform, bool)>,
    /// The outlines of the areas a Support Regions feature marks
    /// (mitcad#4406) or of an Infill Zones feature's zones (mitcad#6068), in
    /// its component's coordinates: what its panel draws while it is open.
    /// Empty for other features.
    pub support_outlines: Vec<Vec<[f64; 3]>>,
    /// A fillet weld's corner, radians (mitcad#6571,
    /// [`crate::features::WeldRuns::corner`]): what its panel's reference
    /// angles and throat are worked out in. None for other features.
    pub weld_corner: Option<f64>,
    /// The lines the previewed feature draws besides its result
    /// ([`crate::features::Evaluate::preview_lines`], mitcad#4669: a loft's
    /// connection lines), in its component's coordinates. Empty for most.
    pub preview_lines: Vec<Vec<[f64; 3]>>,
    /// The face appearances of the bodies the command changes, as the
    /// preview's shapes have them (mitcad#5759): the faces that keep the
    /// look of the body they came from, then the body's own face
    /// appearances. Bodies without kept faces are left out.
    pub face_looks: BTreeMap<BodyUid, Vec<PreviewFaceLook>>,
}

#[doc(hidden)]
pub struct Preview<S> {
    pub uid: FeatureUid,
    pub state: DocState,
    pub result: Recomputed<S>,
    /// What it removes, once asked for (mitcad#6251,
    /// [`Document::preview_removed_material`]).
    pub removed: Option<RemovedMaterial<S>>,
}

/// The versions of each feature's result and of each body (P7d tests).
#[cfg(any(test, feature = "testing"))]
pub type ResultVersions = (Vec<(FeatureUid, Option<u128>)>, Vec<(BodyUid, u128)>);

/// An undo or redo step: the command's label and the state on the other
/// side of it, with that state's revision, and the library files the
/// command wrote (mitcad#655), which undo and redo write back.
#[derive(Clone)]
#[doc(hidden)]
pub struct Step {
    pub label: String,
    /// Shared with the command checkpoints that hold the step
    /// (mitcad#7018): a command that opens copies no definition of the
    /// steps before it.
    pub state: Arc<DocState>,
    pub revision: u64,
    pub files: Vec<library_items::FileWrite>,
    /// What going from that state to the other side did to the session's
    /// poses (mitcad#7378): it goes back with the step, the other poses
    /// stay.
    pub(crate) poses: Vec<pose_history::KeptChange>,
}

/// Definition/history retained while an asynchronous frontend command is
/// being prepared. Geometry stays in the shared recompute cache rather
/// than being copied into the checkpoint.
struct CommandCheckpoint {
    token: String,
    pub state: DocState,
    pub revision: u64,
    saved_revision: Option<u64>,
    pub undo: Vec<Step>,
    redo: Vec<Step>,
    pose_history: pose_history::PoseHistory,
}

/// Where a command of several steps started ([`Document::command_start`]):
/// the definition and the history [`Document::back_to_start`] brings back.
pub struct CommandStart(CommandCheckpoint);

/// Parametric part document: definition state, history and results.
pub struct Document<K: Kernel> {
    pub kernel: K,
    pub state: DocState,
    /// The revision of `state`: no other state of this document had it.
    pub revision: u64,
    /// The revision the next change gets.
    next_revision: u64,
    /// The revision last marked saved; None while the document matches no
    /// saved file.
    saved_revision: Option<u64>,
    /// The revision opening the design left it at when its linked designs'
    /// names replaced some of a file that recorded none (mitcad#7823,
    /// [`Document::mark_opened`]); None once saved.
    opened_renamed: Option<u64>,
    pub undo: Vec<Step>,
    redo: Vec<Step>,
    /// The drags that posed components, to take back beside the design's
    /// steps (mitcad#7378). Runtime context only.
    pose_history: pose_history::PoseHistory,
    /// While set, each command's undo step joins the one after the first
    /// `depth` steps, named `label`, when the next command is made
    /// ([`Document::merge_undo_as_made`], mitcad#5976).
    undo_merged: Option<(usize, String)>,
    /// The side of the timeline's entries the marker was on when a command
    /// rolled it back (mitcad#6671), taken again when it comes back.
    pub(crate) marker_side: Option<timeline_entries::MarkerSide>,
    command_checkpoint: Option<CommandCheckpoint>,
    next_command_token: u64,
    pub cache: Cache<K::Shape>,
    pub result: Recomputed<K::Shape>,
    /// Recomputes so far, so callers can tell whether a command recomputed;
    /// a cancelled one is not counted.
    pub recomputes: u64,
    pub preview: Option<Preview<K::Shape>>,
    /// What loading the design file changed, such as renamed parameters.
    pub warnings: Vec<String>,
    /// The notes of drawings whose views were pinned to what they showed
    /// (mitcad#1293, [`Document::take_drawing_notes`]), not yet taken.
    drawing_notes: Vec<String>,
    /// Where recomputes report progress and find cancel requests (P7).
    pub monitor: Option<Arc<RecomputeMonitor>>,
    /// Reads library components (mitcad#64); the process's when None.
    resolver: Option<Arc<dyn crate::library::LinkResolver>>,
    /// The last loaded or saved design's folder. Runtime context only:
    /// copied appearances resolve relative image paths against it.
    pub source_directory: RwLock<Option<PathBuf>>,
    /// The design's file name, the computed `File name` of the root
    /// (mitcad#6006, `document/file_names.rs`). Runtime context only.
    pub file_name: RwLock<Option<String>>,
    /// The folders relative link paths were recorded against by inserts
    /// into a design with no folder yet (never saved), by path as recorded
    /// (mitcad#2691): its links are read again from where they were read,
    /// as an occurrence moved to other options does. Runtime only.
    link_folders: BTreeMap<String, PathBuf>,
    /// Flat Pattern evaluations (mitcad#208), separate from modelling results.
    flat_cache: flat_patterns::FlatCache<K::Shape>,
    /// The plan of the folding asked for last (mitcad#6759), kept while the
    /// slider moves.
    folding_cache: flat_patterns::FoldingCache,
    /// Print Analysis meshes and results (mitcad#620), separate from
    /// modelling results.
    print_cache: crate::print_analysis::PrintCache,
    /// Runtime caches separate from modelling results, one per type
    /// ([`Document::side_cache`]): the drawing views projected before
    /// (mitcad#707), the annotations' picks measured before (mitcad#716).
    side_caches: side_caches::SideCaches,
    /// The components an import filled from other documents, by the
    /// document's name for them, with their sub-components
    /// ([`Document::set_import_scopes`]). Runtime context only.
    import_scopes: Vec<(String, BTreeSet<ComponentUid>)>,
    /// The components each entity of another document that a design names
    /// can be in, by the id of the reference ([`Document::set_import_focus`]).
    /// Runtime context only.
    import_focus: std::collections::HashMap<u64, Vec<ComponentUid>>,
    /// Changes are checked against the design policy (mitcad#220): on
    /// while a JSON command runs ([`Document::with_policy_checks`]).
    policy_checks: bool,
    /// Policy checks are off even in commands (an importer replaying a
    /// file's design, [`Document::without_policy_checks`]).
    policy_suspended: bool,
    /// The design policy of the project the design is in (mitcad#4973,
    /// [`Document::set_project_policy`]): an enforced one holds the root's
    /// policy. Runtime context only.
    project_policy: Option<crate::project_policy::ProjectPolicy>,
    /// The root's policy when the design came under its project's design
    /// policy (mitcad#5176): undo and redo may take the root back to it.
    /// Runtime context only.
    project_origin: Option<crate::policy::Policy>,
    /// The movement level of the window the design is open in (mitcad#5279,
    /// [`Document::set_movement_level`]): kept moves of components beyond it
    /// are refused, as beyond their owner's policy. Runtime context only.
    movement_level: crate::policy::Movement,
    /// A pose by a Move's preview runs (mitcad#5279, `pose_by_move`): the
    /// preview is no kept move. Runtime context only.
    movement_exempt: bool,
    /// The parameters that deletions left as user parameters, with the
    /// features that had them, since the last undo or redo: when the steps
    /// become one, those nothing uses any more go (mitcad#6722). Runtime
    /// context only.
    freed_params: BTreeMap<ParamId, FeatureUid>,
    /// Whether a change that moves components off assembly constraints
    /// that hold now is asked about first, and the rows asked about
    /// (mitcad#5818, `constraint_questions.rs`). Runtime context only.
    constraint_questions: constraint_questions::ConstraintQuestions,
    /// The component BUILD places parts in while a timber frame drives the
    /// fasteners of its own component (mitcad#522). Runtime context only.
    build_host_override: Option<ComponentUid>,
    /// The last answers of the `sketch` query with what they were made
    /// from (mitcad#679), the newest first. Runtime context only.
    sketch_answers: std::sync::Mutex<Vec<SketchAnswer>>,
    /// The options the cascade of configuration rules moved in the command
    /// that made the revision kept with them (mitcad#799,
    /// [`Document::configuration_moves`]). Runtime context only.
    configuration_moves: (u64, Vec<crate::configurations::ConfigurationMove>),
    /// The design's statistics (mitcad#1088): beside the state, not in it,
    /// so that undo leaves them; a stamped save changes them through a
    /// shared reference ([`Document::save_file_stamped`]).
    statistics: RwLock<crate::file::KeptStatistics>,
    /// The top-level fields of the design file this document was read
    /// from that this build did not read (mitcad#1132): beside the state,
    /// so that undo leaves them; a save over that file clears them
    /// through a shared reference ([`Document::save_file`]).
    pub unknown_fields: RwLock<crate::file::UnknownFields>,
    /// The design has a display of its own (mitcad#7679): its file says
    /// what is hidden, or a project's save wrote it there. From then on a
    /// display that hides nothing is written too, so that no computer's old
    /// one takes its place. Beside the state, as the fields above.
    own_display: std::sync::atomic::AtomicBool,
    /// The preview the design file carries (mitcad#1539): beside the
    /// state, like the statistics; a save given a new one changes it
    /// through a shared reference ([`Document::save_file_previewed`]).
    design_preview: RwLock<Option<crate::file::DesignPreview>>,
    /// The conversation saved with a single-file design (mitcad#3289):
    /// beside the state like the preview; set through a shared reference
    /// ([`Document::set_design_conversation`]).
    design_conversation: RwLock<Option<serde_json::Value>>,
    /// Where the last save kept the conversation its project's file held
    /// (mitcad#3472), until the application takes it
    /// ([`Document::take_conversation_copy`]): runtime only.
    conversation_copy: RwLock<Option<PathBuf>>,
    /// Where the last save of a trial version kept the design as it was
    /// before (mitcad#5973), until the application takes it
    /// ([`Document::take_before_trial_copy`]): runtime only.
    before_trial_copy: RwLock<Option<PathBuf>>,
    /// The Flex item that hangs (mitcad#1713): runtime only, never saved
    /// or undone ([`Document::flex_hang`]).
    hang_session: std::sync::Mutex<Option<flex_hang::HangSession<K::Shape>>>,
    /// The kind of step the running command's sketch edits record, and the
    /// step recorded last (mitcad#1750, [`Document::set_sketch_step_kind`]).
    /// Runtime context only.
    sketch_step_kind: Option<String>,
    recorded_sketch_step: Option<(FeatureUid, u32)>,
    sketch_step_changes: Vec<EntityUid>,
    /// The sketch the sketch edits of a uid no feature has go to: a
    /// drawing sketch edited with the design sketch's commands
    /// (mitcad#5837, [`Document::redirect_sketch_edits`]). Runtime only.
    sketch_redirect: Option<Box<SketchRedirect>>,
    /// The slicers' data folders the 3MF export looks printer presets up
    /// in (mitcad#2207, [`Document::set_slicer_folders`]); the installed
    /// slicers' when None. Runtime context only.
    slicer_folders: Option<Vec<crate::print_files::installed::SlicerFolder>>,
    /// The design edited in place in a holder (mitcad#2321,
    /// `document/edit_in_place.rs`). Runtime context only.
    pub in_place: Option<edit_in_place::InPlaceMode>,
    in_place_checkpoint: Option<CommandCheckpoint>,
    /// Where the assembly's bodies shown around the design edited in place
    /// are in the holder, for projections linked to it (mitcad#3496).
    /// Runtime context only.
    pub in_place_links: Option<Arc<edit_in_place::InPlaceLinks<K::Shape>>>,
    /// Which features hide a planar sketch when they first use it
    /// (mitcad#2393, mitcad#3414, [`Document::set_used_sketch_hiding`]):
    /// the user's preference, all of them by default. Runtime context only:
    /// never saved or undone.
    used_sketch_hiding: UsedSketchHiding,
    /// Preferences › Design › Ground first component (mitcad#6033,
    /// [`Document::set_ground_first_component`]): a component placed in
    /// the root while the root holds no other occurrence starts grounded,
    /// in the undo step that places it. Off by default. Runtime context
    /// only: never saved or undone.
    pub ground_first_component: bool,
    /// The release of the design's version history that the saved state
    /// of the revision kept with it is (mitcad#3548,
    /// [`Document::version_release`]). Runtime context only.
    version_release: Option<(u64, String)>,
    /// A projection made with Projection Link off keeps its source in the
    /// sketch's `unlinked_projections` (mitcad#3836,
    /// [`Document::keeping_unlinked_sources`]): set for one command only.
    keep_unlinked_sources: bool,
    /// A linked projection of geometry that a later feature moves relative
    /// to the sketch's component is made without its link instead of
    /// refused (mitcad#6140, [`Document::unlinking_moved`]): set for one
    /// command only.
    unlink_moved: bool,
    /// A body a modelling command makes as the only body of a named
    /// component takes the component's name (mitcad#5791,
    /// [`Document::naming_bodies_after_components`]): `Some(true)` for one
    /// such command, `Some(false)` within any other api command, None
    /// outside them.
    name_bodies_after_components: Option<bool>,
    /// The lines that reading a design linked with its components and
    /// options again wrote during Edit Options or a parameter edit
    /// (mitcad#4253, [`Document::take_link_messages`]), not yet taken.
    /// Runtime context only: never saved or undone.
    link_messages: Vec<String>,
    /// For each feature, the edges whose places (`Cache::edge_places`) its
    /// last evaluation needed (mitcad#4547,
    /// [`Document::edge_places_to_save`]): what a save keeps for a feature
    /// not evaluated now (rolled back, suppressed, opened and not yet
    /// computed), so that the file does not depend on the marker. A
    /// design opened afresh starts with the places its file kept.
    needed_edge_places: BTreeMap<FeatureUid, BTreeSet<crate::topo::EdgeName>>,
    /// The results from before a sketch edit rolled the timeline back,
    /// held until it rolls forward again (mitcad#4952,
    /// [`Document::set_marker_holding`]). Runtime context only.
    pub held_results: Option<held_results::HeldResults<K::Shape>>,
    /// Where the occurrences are shown while a sketch edit has the timeline
    /// rolled back (mitcad#6125,
    /// [`Document::set_marker_holding_placements`]). Runtime context only.
    held_placements: Option<held_placements::HeldPlacements>,
    /// The profiles' hashes kept per sketch evaluation (mitcad#5714,
    /// [`Document::kept_profile_hash`]). Runtime context only.
    profile_hashes: std::sync::Mutex<profile_hashes::ProfileHashes>,
    /// The features' results a design kept only for its copies gives them
    /// (mitcad#6081, [`Document::keep_for_copies`]). Runtime context only.
    copy_sources: std::sync::Mutex<crate::recompute::CopySources<K::Shape>>,
    /// The numbers after the last user parameter's (mitcad#6876), feature's
    /// and occurrence's (mitcad#6877) and component's (mitcad#6879) that a
    /// saved file has had (`document/parameter_numbers.rs`): kept through
    /// undo, never saved themselves; a save notes them through a shared
    /// reference.
    saved_numbers: parameter_numbers::SavedNumbers,
    /// The 3D sketches' profiles out of their sketch planes, kept per
    /// sketch evaluation (mitcad#7383, [`Document::spatial_loops`]).
    /// Runtime context only.
    spatial_loops_kept: std::sync::Mutex<spatial_loops::KeptSpatialLoops>,
}

/// A `sketch` query's answer with what it was made from (mitcad#679): the
/// sketch's definition (held, so that a changed one is another entry, see
/// [`Document::known_sketch_answer`]), its last evaluation's status and
/// version, its warnings, the parameters (names, expressions, values,
/// limits) and whether its warnings are acknowledged (the answer's
/// `warnings_acknowledged`, mitcad#3956: acknowledging changes nothing else
/// the answer is made from).
pub(crate) struct SketchAnswer {
    pub uid: FeatureUid,
    pub entry: Arc<FeatureEntry>,
    pub result: Option<(FeatureStatus, Option<crate::recompute::Version>)>,
    pub warnings: Vec<String>,
    pub params: Parameters,
    acknowledged: bool,
    pub answer: String,
}

/// How many sketches' answers a document keeps.
const SKETCH_ANSWERS: usize = 4;

impl<K: Kernel> Document<K> {
    /// An empty document; it is not modified (there is nothing to save).
    pub fn new(kernel: K) -> Self {
        let mut document = Self::from_state(kernel, DocState::default());
        document.mark_saved();
        document
    }

    /// A document of a loaded definition; nothing is evaluated until
    /// [`Document::recompute`]. It is modified until
    /// [`Document::mark_saved`]: the definition need not come from the file
    /// it will be saved to (an imported design, recovered work).
    pub fn from_state(kernel: K, mut state: DocState) -> Self {
        let mut cache = Cache::with_gone_edges(std::mem::take(&mut state.found_edges));
        cache.edge_places = std::mem::take(&mut state.edge_places);
        // The places a file kept were needed when it was saved.
        let needed_edge_places = cache
            .edge_places
            .iter()
            .map(|(uid, places)| (*uid, places.keys().cloned().collect()))
            .collect();
        Self {
            kernel,
            state,
            revision: 0,
            next_revision: 1,
            saved_revision: None,
            opened_renamed: None,
            undo: Vec::new(),
            redo: Vec::new(),
            pose_history: pose_history::PoseHistory::default(),
            undo_merged: None,
            marker_side: None,
            command_checkpoint: None,
            next_command_token: 1,
            cache,
            result: Recomputed::default(),
            recomputes: 0,
            preview: None,
            warnings: Vec::new(),
            drawing_notes: Vec::new(),
            monitor: None,
            resolver: None,
            source_directory: RwLock::new(None),
            file_name: RwLock::new(None),
            link_folders: BTreeMap::new(),
            flat_cache: Default::default(),
            folding_cache: Default::default(),
            print_cache: Default::default(),
            side_caches: Default::default(),
            import_scopes: Vec::new(),
            import_focus: Default::default(),
            policy_checks: false,
            policy_suspended: false,
            project_policy: None,
            project_origin: None,
            movement_level: crate::policy::Movement::Free,
            movement_exempt: false,
            freed_params: BTreeMap::new(),
            constraint_questions: Default::default(),
            build_host_override: None,
            sketch_answers: Default::default(),
            configuration_moves: (0, Vec::new()),
            statistics: RwLock::new(crate::file::KeptStatistics::new_design()),
            unknown_fields: RwLock::new(Default::default()),
            own_display: Default::default(),
            design_preview: RwLock::new(None),
            design_conversation: RwLock::new(None),
            conversation_copy: RwLock::new(None),
            before_trial_copy: RwLock::new(None),
            hang_session: Default::default(),
            sketch_step_kind: None,
            recorded_sketch_step: None,
            sketch_step_changes: Vec::new(),
            sketch_redirect: None,
            slicer_folders: None,
            in_place: None,
            in_place_links: None,
            in_place_checkpoint: None,
            used_sketch_hiding: UsedSketchHiding::All,
            ground_first_component: false,
            version_release: None,
            keep_unlinked_sources: false,
            unlink_moved: false,
            name_bodies_after_components: None,
            link_messages: Vec::new(),
            needed_edge_places,
            held_results: None,
            held_placements: None,
            profile_hashes: Default::default(),
            copy_sources: Default::default(),
            saved_numbers: Default::default(),
            spatial_loops_kept: Default::default(),
        }
    }

    /// The component BUILD places parts in instead of the active one's
    /// host while a timber frame drives its own fasteners (mitcad#522).
    pub fn build_host_override(&self) -> Option<ComponentUid> {
        self.build_host_override
    }

    /// Sets (or with None ends) the BUILD host override; returns the one
    /// before, to restore.
    pub fn set_build_host_override(&mut self, host: Option<ComponentUid>) -> Option<ComponentUid> {
        std::mem::replace(&mut self.build_host_override, host)
    }

    pub(crate) fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    /// The statistics a design file gave (mitcad#1088): the design was in
    /// a file.
    pub(crate) fn with_statistics(self, statistics: crate::file::KeptStatistics) -> Self {
        self.set_kept_statistics(statistics);
        self.note_in_file();
        self
    }

    pub(crate) fn kept_statistics(&self) -> crate::file::KeptStatistics {
        self.statistics
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn set_kept_statistics(&self, statistics: crate::file::KeptStatistics) {
        *self.statistics.write().unwrap_or_else(|e| e.into_inner()) = statistics;
    }

    /// The top-level fields a design file had that this build did not
    /// read (mitcad#1132).
    pub(crate) fn with_unknown_fields(self, unknown: crate::file::UnknownFields) -> Self {
        self.set_unknown_fields(unknown);
        self
    }

    pub(crate) fn kept_unknown_fields(&self) -> crate::file::UnknownFields {
        self.unknown_fields
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn set_unknown_fields(&self, unknown: crate::file::UnknownFields) {
        *self
            .unknown_fields
            .write()
            .unwrap_or_else(|e| e.into_inner()) = unknown;
    }

    /// Whether the design has a display of its own (mitcad#7679).
    pub(crate) fn has_own_display(&self) -> bool {
        self.own_display.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The design has a display of its own from now on.
    pub(crate) fn keep_own_display(&self) {
        self.own_display
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// As its file has a display of its own or not.
    pub(crate) fn with_own_display(self, own: bool) -> Self {
        self.own_display
            .store(own, std::sync::atomic::Ordering::Relaxed);
        self
    }

    /// The preview a design file gave (mitcad#1539).
    pub(crate) fn with_design_preview(self, preview: Option<crate::file::DesignPreview>) -> Self {
        self.set_kept_design_preview(preview);
        self
    }

    #[doc(hidden)]
    pub fn kept_design_preview(&self) -> Option<crate::file::DesignPreview> {
        self.design_preview
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    #[doc(hidden)]
    pub fn set_kept_design_preview(&self, preview: Option<crate::file::DesignPreview>) {
        *self
            .design_preview
            .write()
            .unwrap_or_else(|e| e.into_inner()) = preview;
    }

    /// The conversation a design file gave (mitcad#3289).
    pub(crate) fn with_conversation(self, conversation: Option<serde_json::Value>) -> Self {
        self.set_kept_conversation(conversation);
        self
    }

    pub(crate) fn kept_conversation(&self) -> Option<serde_json::Value> {
        self.design_conversation
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn set_kept_conversation(&self, conversation: Option<serde_json::Value>) {
        *self
            .design_conversation
            .write()
            .unwrap_or_else(|e| e.into_inner()) = conversation;
    }

    /// Where a save kept the conversation the project's file held, in a
    /// single-file copy outside the project (mitcad#3472), once: the next
    /// call gives None until another save keeps one.
    pub fn take_conversation_copy(&self) -> Option<PathBuf> {
        self.conversation_copy
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub(crate) fn set_conversation_copy(&self, copy: Option<PathBuf>) {
        *self
            .conversation_copy
            .write()
            .unwrap_or_else(|e| e.into_inner()) = copy;
    }

    /// Where a save of a trial version kept the design as it was before the
    /// trial (mitcad#5973), once: the next call gives None until another
    /// save keeps one.
    pub fn take_before_trial_copy(&self) -> Option<PathBuf> {
        self.before_trial_copy
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub(crate) fn set_before_trial_copy(&self, copy: Option<PathBuf>) {
        *self
            .before_trial_copy
            .write()
            .unwrap_or_else(|e| e.into_inner()) = copy;
    }

    #[doc(hidden)]
    pub fn source_directory(&self) -> Option<PathBuf> {
        self.source_directory
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The folder an insert into this design, not saved yet, recorded the
    /// relative link path `path` against (mitcad#2691); None when the
    /// design has a folder or the path was not recorded so.
    pub(crate) fn link_folder(&self, path: &str) -> Option<PathBuf> {
        if self.source_directory().is_some() {
            return None;
        }
        self.link_folders.get(path).cloned()
    }

    /// Keeps the folder `base` a linked insert into this design recorded
    /// `recorded` against, while the design has no folder of its own and the
    /// path is relative ([`Document::link_folder`]).
    pub(crate) fn remember_link_folder(&mut self, recorded: &str, base: Option<&Path>) {
        let Some(base) = base else {
            return;
        };
        if self.source_directory().is_some() || Path::new(recorded).is_absolute() {
            return;
        }
        let folder = std::path::absolute(base).unwrap_or_else(|_| base.to_path_buf());
        self.link_folders.insert(recorded.to_owned(), folder);
    }

    pub(crate) fn set_source_directory(&self, directory: &Path) {
        *self
            .source_directory
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(directory.to_path_buf());
    }

    /// Applies a successful Save As to the open document and to any
    /// state that undo, redo or an active command can restore.
    pub(crate) fn rebase_link_paths(&mut self, rebase: impl Fn(&mut DocState)) {
        rebase(&mut self.state);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            rebase(Arc::make_mut(&mut step.state));
        }
        if let Some(checkpoint) = &mut self.command_checkpoint {
            rebase(&mut checkpoint.state);
            for step in checkpoint.undo.iter_mut().chain(&mut checkpoint.redo) {
                rebase(Arc::make_mut(&mut step.state));
            }
        }
        if let Some(preview) = &mut self.preview {
            rebase(&mut preview.state);
        }
    }

    /// What loading the design file changed (renamed parameters, ...).
    pub fn load_warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn kernel(&self) -> &K {
        &self.kernel
    }

    pub fn state(&self) -> &DocState {
        &self.state
    }

    /// The design's CAM: its machines and setups.
    pub fn cam(&self) -> &crate::cam::CamState {
        &self.state.cam
    }

    pub fn parameters(&self) -> &Parameters {
        &self.state.parameters
    }

    /// Features in timeline order.
    pub fn features(&self) -> impl Iterator<Item = &FeatureEntry> {
        self.state.features.iter().map(|f| &**f)
    }

    pub fn feature(&self, uid: FeatureUid) -> Option<&FeatureEntry> {
        self.state.entry(uid)
    }

    /// The number of features before the timeline marker.
    pub fn marker(&self) -> usize {
        self.state.marker
    }

    // Recompute and results.

    /// Evaluates the timeline, reusing cached results. A cancelled
    /// recompute (see [`Document::try_recompute`]) keeps the last results.
    pub fn recompute(&mut self) -> RecomputeStats {
        self.try_recompute().unwrap_or_else(|_| self.stats())
    }

    /// Evaluates the timeline; fails only when the monitor cancels it, and
    /// then the last results stay.
    pub fn try_recompute(&mut self) -> Result<RecomputeStats, ModelError> {
        let monitor = self.monitor.as_ref();
        let result = recompute(&self.kernel, &self.state, &mut self.cache, monitor)?;
        self.state.take_measured(&result.measured);
        // Where the attached nodes of Flex items are now (mitcad#1713).
        self.state.take_flex_places(&result);
        self.state.follow_set_body_transfers(None, &result);
        self.set_result(result);
        Ok(self.stats())
    }

    /// Evaluates every feature again from the start, with none of the
    /// cached or stored results (Recompute All, mitcad#1982). The results
    /// of this run become the cache; a cancel leaves the document and its
    /// cache as they were. What the run measured anew (driven dimensions, a
    /// Flex item's nodes) is one undo step, `Recompute All`, when it differs
    /// from the state; otherwise there is no step. Returns the stats and
    /// whether there was a step.
    pub fn try_recompute_all(&mut self) -> Result<(RecomputeStats, bool), ModelError> {
        let mut fresh = self.cache.emptied();
        // A feed of final bodies goes with the run through the timeline.
        fresh.final_bodies = self.cache.final_bodies.take();
        let monitor = self.monitor.as_ref();
        let mut result = recompute(&self.kernel, &self.state, &mut fresh, monitor)?;
        fresh.store = self.cache.store.take();
        self.cache = fresh;
        // The fresh cache has none of a sketch edit's held results
        // (mitcad#4952): they would only take memory.
        self.release_held_results();
        let mut next = self.state.clone();
        next.take_measured(&result.measured);
        next.take_flex_places(&result);
        next.follow_set_body_transfers(Some((&self.state, &self.result)), &result);
        // The names of a design saved before mitcad#6286.
        next.follow_part_names(&mut result);
        // Its drawings by pointer, none of them read (mitcad#4828).
        let changed = !next.same_with_drawings_held(&mut self.state);
        if changed {
            self.commit("Recompute All".to_owned(), next);
        }
        self.set_result(result);
        self.name_new_bodies();
        Ok((self.stats(), changed))
    }

    /// Evaluates a definition state with the document's cache, reporting
    /// to its monitor; nothing of the document but the cache changes.
    #[doc(hidden)]
    pub fn compute(&mut self, state: &DocState) -> Result<Recomputed<K::Shape>, ModelError> {
        let monitor = self.monitor.as_ref();
        Ok(recompute(&self.kernel, state, &mut self.cache, monitor)?)
    }

    /// Like [`Document::compute`] for a state a command made from the
    /// document's: the features at the start of its timeline that the
    /// document's last results evaluated, and that nothing changed for,
    /// are taken from those results instead of being gone through again
    /// (mitcad#841: an import appends its features in batches to a
    /// timeline of thousands, `recompute::recompute_after`). The result is
    /// the same.
    #[doc(hidden)]
    pub fn compute_after(&mut self, state: &DocState) -> Result<Recomputed<K::Shape>, ModelError> {
        let monitor = self.monitor.as_ref();
        let before = Some(&self.result);
        Ok(recompute_after(
            &self.kernel,
            state,
            &mut self.cache,
            monitor,
            before,
        )?)
    }

    /// Takes the results of a recompute of the state.
    fn set_result(&mut self, result: Recomputed<K::Shape>) {
        let mut result = result;
        // The pieces of splits as this recompute made them (mitcad#408).
        self.state.take_split_pieces(&result.split_pieces);
        // Who is joined now, and the joined occurrences whose Assembly Pose
        // is off where they are built (mitcad#3494).
        assembly_poses::settle_poses(&mut self.state.assembly, &mut result);
        // Stand-ins that mask an edit before them say so (mitcad#5379).
        import_notes::show_masking(&self.state.masking_stand_ins, &mut result);
        self.result = result;
        self.recomputes += 1;
        // Which edge places the evaluated features need (mitcad#4547).
        self.note_needed_edge_places();
        // Results only the last ones held may go now (a memory budget).
        self.cache.trim();
        // A sketch edit's rolled-back results go once the timeline rolled
        // forward again (mitcad#4952).
        self.settle_held_results();
        // And the occurrences are shown where the timeline places them again
        // (mitcad#6125).
        self.settle_held_placements();
        // The views of a design file written before mitcad#1293 keep what
        // they show now.
        self.pin_drawing_subjects();
    }

    /// Evidence from a diagnosed missing edge, while the feature still
    /// names that edge. Neither the marker nor a feature's suppression
    /// counts as evidence that an edge stopped existing.
    fn found_edges_to_save(&self, state: &DocState) -> crate::recompute::FoundEdges {
        use crate::topo::EdgeName;
        use serde_json::Value;

        fn keep_named_edges(
            value: &Value,
            known: &BTreeSet<EdgeName>,
            keep: &mut BTreeSet<EdgeName>,
        ) {
            let mut keep_named_edge = |name: &str| {
                if name.starts_with("E{")
                    && let Ok(edge) = name.parse::<EdgeName>()
                    && known.contains(&edge)
                {
                    keep.insert(edge);
                }
            };
            match value {
                Value::String(name) => keep_named_edge(name),
                Value::Array(values) => {
                    for value in values {
                        keep_named_edges(value, known, keep);
                    }
                }
                Value::Object(fields) => {
                    for name in fields.keys() {
                        keep_named_edge(name);
                    }
                    for value in fields.values() {
                        keep_named_edges(value, known, keep);
                    }
                }
                _ => {}
            }
        }

        let mut saved = BTreeMap::new();
        if self.cache.gone_edges.is_empty() {
            return saved;
        }
        for entry in &state.features {
            let Some(known) = self.cache.gone_edges.get(&entry.uid) else {
                continue;
            };
            let def = entry
                .def
                .map_params(&mut |_, id| Ok::<_, ()>(state.parameters.name(*id)))
                .expect("names never fail");
            let value = serde_json::to_value(def).expect("definitions serialize");
            let mut keep = BTreeSet::new();
            keep_named_edges(&value, known, &mut keep);
            if !keep.is_empty() {
                saved.insert(entry.uid, keep);
            }
        }
        saved
    }

    /// Where the features' edges were when their names last found them
    /// (mitcad#4547, `Cache::edge_places`), for the edges each feature's
    /// definition still names and needs them for: its last result found
    /// the name under another name, or as a tie it could not settle. A
    /// design opened afresh then settles such a tie as the session that
    /// saved it did. Places of names that find their edges stay out of the
    /// file, so that it does not depend on what was computed before the
    /// save (a design built and one opened and computed save alike).
    /// A feature not evaluated now (none yet, suppressed, rolled back)
    /// keeps the places its last evaluation needed
    /// (`Document::needed_edge_places`), so that a save at another marker
    /// writes the same places.
    pub(crate) fn edge_places_to_save(&self, state: &DocState) -> crate::recompute::EdgePlaces {
        let mut saved = crate::recompute::EdgePlaces::new();
        if self.cache.edge_places.is_empty() {
            return saved;
        }
        for entry in &state.features {
            let Some(known) = self.cache.edge_places.get(&entry.uid) else {
                continue;
            };
            let def = entry
                .def
                .map_params(&mut |_, id| Ok::<_, ()>(state.parameters.name(*id)))
                .expect("names never fail");
            let text = serde_json::to_string(&def).expect("definitions serialize");
            let remembered = self.needed_edge_places.get(&entry.uid);
            let needed = |edge: &crate::topo::EdgeName| -> bool {
                self.feature_result(entry.uid)
                    .and_then(|result| needs_edge_place(result, edge))
                    .unwrap_or_else(|| remembered.is_some_and(|edges| edges.contains(edge)))
            };
            let kept: BTreeMap<_, _> = known
                .iter()
                .filter(|(edge, _)| text.contains(&edge.to_string()) && needed(edge))
                .map(|(edge, at)| (edge.clone(), *at))
                .collect();
            if !kept.is_empty() {
                saved.insert(entry.uid, kept);
            }
        }
        saved
    }

    /// After a recompute, which of their edge places the evaluated
    /// features need (`Document::needed_edge_places`); a feature not
    /// evaluated (suppressed, rolled back) keeps what it had.
    fn note_needed_edge_places(&mut self) {
        let mut needed = std::mem::take(&mut self.needed_edge_places);
        for (uid, places) in self.cache.edge_places.iter() {
            let Some(result) = self.feature_result(*uid) else {
                continue;
            };
            let mut edges = BTreeSet::new();
            let mut evaluated = false;
            for edge in places.keys() {
                if let Some(need) = needs_edge_place(result, edge) {
                    evaluated = true;
                    if need {
                        edges.insert(edge.clone());
                    }
                }
            }
            if !evaluated {
                continue;
            }
            if edges.is_empty() {
                needed.remove(uid);
            } else {
                needed.insert(*uid, edges);
            }
        }
        self.needed_edge_places = needed;
    }

    /// Recomputes from now on report their progress to `monitor` and stop
    /// when it is cancelled (P7); None detaches it. A cancelled
    /// computation rejects the command, undo, redo or preview that ran it,
    /// which then changes nothing but the cache (see the module comment).
    pub fn set_monitor(&mut self, monitor: Option<Arc<RecomputeMonitor>>) {
        self.monitor = monitor;
    }

    pub fn monitor(&self) -> Option<&Arc<RecomputeMonitor>> {
        self.monitor.as_ref()
    }

    /// Reads this document's library components with `resolver` instead
    /// of the process's ([`crate::library::set_link_resolver`]).
    pub fn set_link_resolver(&mut self, resolver: Option<Arc<dyn crate::library::LinkResolver>>) {
        self.resolver = resolver;
    }

    /// The resolver of library components: the document's, else the
    /// process's.
    pub fn link_resolver(&self) -> Option<Arc<dyn crate::library::LinkResolver>> {
        self.resolver.clone().or_else(crate::library::link_resolver)
    }

    /// The number of recomputes so far.
    pub fn recompute_count(&self) -> u64 {
        self.recomputes
    }

    /// The versions of the last recompute's results and bodies (P7d tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn versions(&self) -> ResultVersions {
        let outputs = self
            .result
            .results
            .iter()
            .map(|r| (r.uid, r.output.as_ref().map(|o| o.version)))
            .collect();
        let bodies = self
            .result
            .bodies
            .iter()
            .map(|(uid, body)| (*uid, body.version))
            .collect();
        (outputs, bodies)
    }

    /// What the last recompute did.
    pub fn stats(&self) -> RecomputeStats {
        let error = self.result.results.iter().find_map(|r| {
            r.status.failure().map(|error| FirstFailure {
                uid: r.uid,
                name: self
                    .state
                    .entry(r.uid)
                    .map_or_else(|| r.uid.to_string(), |f| f.name.clone()),
                message: error.agent_text().to_owned(),
                error: error.clone(),
            })
        });
        RecomputeStats {
            evaluated: self.result.evaluated.clone(),
            error,
            times: self.result.times.clone(),
            restored: self.result.restored.clone(),
            restore_times: self.result.restore_times.clone(),
        }
    }

    // The result store (P7d).

    /// Recomputes from now on take results from the store when the memory
    /// cache has none, and [`Document::persist_results`] writes there;
    /// None: no store (the default).
    pub fn set_result_store(&mut self, store: Option<ResultStore>) {
        self.cache.store = store;
    }

    pub fn result_store(&self) -> Option<&ResultStore> {
        self.cache.store.as_ref()
    }

    /// The most memory the cached results may take, estimated in bytes;
    /// None: no limit (the default). Beyond it the results used longest ago
    /// go, except those of the document's results and its preview; they
    /// can still come from the result store.
    pub fn set_memory_budget(&mut self, bytes: Option<u64>) {
        self.cache.set_budget(bytes);
    }

    pub fn memory_budget(&self) -> Option<u64> {
        self.cache.budget()
    }

    /// Recomputes from now on evaluate the features of independent
    /// components ahead on up to `workers` threads, each with a fork of
    /// the kernel, and take their results in timeline order (mitcad#842,
    /// `recompute/ahead.rs`): the results, the cache and the progress are
    /// those of one thread. 1 evaluates every feature on the recompute's
    /// own thread, as before; 0 counts as 1. The default is 1, or the
    /// environment variable `MITCAD_RECOMPUTE_WORKERS`.
    pub fn set_recompute_workers(&mut self, workers: usize) {
        self.cache.workers = workers.max(1);
    }

    pub fn recompute_workers(&self) -> usize {
        self.cache.workers
    }

    /// Whether recomputes with workers also share out the features of one
    /// component where these are independent of each other (mitcad#6084,
    /// `recompute/ahead.rs`): an import's elements, a sketch and its
    /// extrusion each, that it adds to a component in one command. The
    /// results are those of one thread as with
    /// [`Document::set_recompute_workers`]. False by default.
    pub fn set_split_components(&mut self, split: bool) {
        self.cache.split_components = split;
    }

    pub fn splits_components(&self) -> bool {
        self.cache.split_components
    }

    /// The next recompute that goes through the timeline from its start
    /// (opening a design) puts each shown body into `feed` as soon as no
    /// later feature can change it, and closes the feed when it ends
    /// (mitcad#881, `recompute/final_bodies.rs`): another thread meshes
    /// them for display meanwhile. A recompute that goes on after earlier
    /// results, or a preview's, closes it at once; a feed given before
    /// replaces nothing but is closed.
    pub fn feed_final_bodies(&mut self, feed: FinalBodies<K::Shape>) {
        if let Some(earlier) = self.cache.final_bodies.replace(feed) {
            earlier.close();
        }
    }

    /// The memory the cached results take, estimated in bytes.
    pub fn memory_cache_bytes(&self) -> u64 {
        self.cache.bytes()
    }

    /// Drops the cached results that neither the document's results nor
    /// its preview hold; returns their number and bytes.
    pub fn clear_memory_cache(&mut self) -> (u64, u64) {
        self.cache.clear()
    }

    // Definitions evaluated in parallel (the .f3d import, mitcad#95).

    /// A copy of the document for another thread, which evaluates features
    /// on the same results at the same time ([`Kernel::fork`]; None when
    /// the kernel has no fork): the definition, the cached results and the
    /// last recompute, shared, without undo history, result store or
    /// monitor. Features added to the copy get the uids they would get
    /// here, and their results the same versions, so
    /// [`Document::adopt_results`] can take them over.
    pub fn fork(&self) -> Option<Document<K>> {
        let kernel = self.kernel.fork()?;
        Some(Self {
            kernel,
            state: self.state.clone(),
            revision: self.revision,
            next_revision: self.next_revision,
            saved_revision: self.saved_revision,
            opened_renamed: self.opened_renamed,
            undo: Vec::new(),
            redo: Vec::new(),
            pose_history: pose_history::PoseHistory::default(),
            undo_merged: None,
            marker_side: self.marker_side.clone(),
            command_checkpoint: None,
            next_command_token: 1,
            cache: self.cache.fork(),
            result: self.result.fork(),
            recomputes: self.recomputes,
            preview: None,
            warnings: Vec::new(),
            drawing_notes: Vec::new(),
            monitor: None,
            resolver: self.resolver.clone(),
            source_directory: RwLock::new(self.source_directory()),
            file_name: RwLock::new(self.file_name()),
            link_folders: self.link_folders.clone(),
            flat_cache: Default::default(),
            folding_cache: Default::default(),
            print_cache: Default::default(),
            side_caches: Default::default(),
            import_scopes: self.import_scopes.clone(),
            import_focus: self.import_focus.clone(),
            policy_checks: false,
            policy_suspended: self.policy_suspended,
            project_policy: self.project_policy.clone(),
            project_origin: self.project_origin,
            movement_level: self.movement_level,
            movement_exempt: false,
            freed_params: self.freed_params.clone(),
            constraint_questions: self.constraint_questions.forked(),
            build_host_override: None,
            sketch_answers: Default::default(),
            configuration_moves: (0, Vec::new()),
            statistics: RwLock::new(self.kept_statistics()),
            unknown_fields: RwLock::new(self.kept_unknown_fields()),
            own_display: self.has_own_display().into(),
            design_preview: RwLock::new(self.kept_design_preview()),
            design_conversation: RwLock::new(self.kept_conversation()),
            conversation_copy: RwLock::new(None),
            before_trial_copy: RwLock::new(None),
            hang_session: Default::default(),
            sketch_step_kind: None,
            recorded_sketch_step: None,
            sketch_step_changes: Vec::new(),
            sketch_redirect: None,
            slicer_folders: self.slicer_folders.clone(),
            in_place: self.in_place.clone(),
            in_place_links: self.in_place_links.clone(),
            in_place_checkpoint: None,
            used_sketch_hiding: self.used_sketch_hiding,
            ground_first_component: self.ground_first_component,
            version_release: self.version_release.clone(),
            keep_unlinked_sources: false,
            unlink_moved: false,
            name_bodies_after_components: None,
            link_messages: Vec::new(),
            needed_edge_places: self.needed_edge_places.clone(),
            held_results: None,
            held_placements: None,
            profile_hashes: Default::default(),
            copy_sources: Default::default(),
            saved_numbers: self.saved_numbers.clone(),
            spatial_loops_kept: Default::default(),
        })
    }

    /// Takes over the cached results of the features `uids` that a fork of
    /// this document evaluated ([`Document::fork`]): adding the same
    /// definitions here then reuses them instead of evaluating them again.
    /// Returns how many were taken.
    pub fn adopt_results(&mut self, fork: &Document<K>, uids: &[FeatureUid]) -> usize {
        self.cache.adopt(&fork.cache, uids)
    }

    /// The cache and the last recompute, for diagnostics (`model-api/src/cache.rs`).
    pub fn cache(&self) -> &Cache<K::Shape> {
        &self.cache
    }

    /// Runs `apply` with base features' B-rep data known as written from
    /// the shapes beside it, which their evaluations then adopt
    /// (mitcad#244, [`crate::kernel::Kernel::adopt_shape`]); forgotten
    /// after it, so later evaluations read the data.
    #[doc(hidden)]
    pub fn with_written_from<T>(
        &mut self,
        written_from: Vec<(crate::features::Brep, K::Shape)>,
        apply: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.cache.written_from = written_from;
        let result = apply(self);
        self.cache.written_from = Vec::new();
        result
    }

    pub fn last_result(&self) -> &Recomputed<K::Shape> {
        &self.result
    }

    /// The Print Analysis meshes and results kept (mitcad#620).
    pub fn print_cache(&self) -> &crate::print_analysis::PrintCache {
        &self.print_cache
    }

    /// The document's runtime cache of type `T`, made empty on first use
    /// (mitcad#777). Side caches change no state and are not kept by a
    /// fork; a layer above the model keeps its own caches here, such as
    /// the annotations' measured picks (mitcad#716).
    pub fn side_cache<T: std::any::Any + Send + Sync + Default>(&self) -> Arc<T> {
        self.side_caches.get()
    }

    /// Writes to the result store the results of the last recompute that
    /// are not there yet: the features that succeeded, whose evaluation
    /// took at least `min_time`, or less with shapes small for its time
    /// (quick results, mitcad#882), and whose results the store takes (see
    /// `store.rs`). What a preview computed is not written.
    pub fn persist_results(&mut self, min_time: Duration) -> PersistReport {
        match self.cache.store.as_ref() {
            Some(store) => self.write_results(store, Some(min_time)),
            None => PersistReport::default(),
        }
    }

    /// Writes every result of the last recompute that a store takes to
    /// `store`, however quick its evaluation was, and leaves them marked
    /// as not written to the document's own store: the import process
    /// hands the import's evaluation over to the application this way
    /// (mitcad#413), which reads the imported design with that store and
    /// so restores the results instead of evaluating every feature again.
    /// What a preview computed is not written.
    pub fn hand_off_results(&self, store: &ResultStore) -> PersistReport {
        self.write_to_stores(store, None).0
    }

    /// [`Document::hand_off_results`] to `store` and
    /// [`Document::persist_results`] at once (mitcad#6084): each result is
    /// read and compressed once, on the machine's threads, and written to
    /// `store` and, where `persist_results` would store it, to the
    /// document's own store too. What was written to each; without a store
    /// of the document's, nothing to the second.
    pub fn hand_off_and_persist(
        &self,
        store: &ResultStore,
        min_time: Duration,
    ) -> (PersistReport, PersistReport) {
        let own = self.cache.store.as_ref().map(|own| (own, min_time));
        self.write_to_stores(store, own)
    }

    /// Writes every result a store takes to `handed`, and to `own` those
    /// not written yet that took at least its time or are worth storing
    /// although quicker, marked written.
    fn write_to_stores(
        &self,
        handed: &ResultStore,
        own: Option<(&ResultStore, Duration)>,
    ) -> (PersistReport, PersistReport) {
        let start = Instant::now();
        let params = &self.state.parameters;
        let entries: HashMap<FeatureUid, &FeatureEntry> =
            self.state.features.iter().map(|f| (f.uid, &**f)).collect();
        let results: Vec<_> = self
            .result
            .results
            .iter()
            .filter_map(|r| Some((*entries.get(&r.uid)?, r.output.as_ref()?)))
            .filter(|(entry, output)| store::takes(entry, output))
            .collect();
        let written = store::on_kernels(&self.kernel, &results, |kernel, (entry, output)| {
            // (As in `take_results`: a parameter renamed since.)
            if def_fingerprint(&entry.def, params) != output.def_fp {
                return None;
            }
            let own = own.and_then(|(own, min_time)| {
                let quick = output.time < min_time;
                let wanted = !output.persisted.get()
                    && (!quick
                        || own.worth_storing(output.time, store::shape_memory(kernel, output)));
                wanted.then_some((own, quick))
            });
            let packed = match handed.prepare(kernel, entry, output, params) {
                Ok(pending) => pending.packed(),
                Err(error) => {
                    let failed = own.map(|(_, quick)| (Err(error.clone()), quick));
                    return Some((Err(error), failed));
                }
            };
            let stored = own.map(|(own, quick)| {
                output.persisted.set(true);
                (own.put(packed.clone()), quick)
            });
            Some((handed.put(packed), stored))
        });
        let mut reports = (PersistReport::default(), PersistReport::default());
        for (handed, stored) in written.into_iter().flatten() {
            reports.0.add(handed, false);
            if let Some((stored, quick)) = stored {
                reports.1.add(stored, quick);
            }
        }
        reports.0.time = start.elapsed();
        if own.is_some() {
            reports.1.time = reports.0.time;
        }
        reports
    }

    /// Takes the results [`Document::persist_results`] would write to the
    /// document's result store (mitcad#1796): the features that succeeded,
    /// not written yet, whose evaluation took at least `min_time` or less
    /// with shapes small for its time, their shapes as the kernel writes
    /// them, and marks them written. [`ResultWrites::write`] then writes
    /// them on any thread while the document goes on: the application
    /// stores what was computed since the last save at each autosave this
    /// way, so that a design recovered after the program was killed finds
    /// its results. Taking costs the shapes' bytes, not their compression
    /// nor the files. Without a store, nothing.
    pub fn take_results_to_write(&self, min_time: Duration) -> ResultWrites {
        match self.cache.store.clone() {
            Some(store) => self.take_results(store, Some(min_time)),
            None => ResultWrites::default(),
        }
    }

    /// Writes the results of the last recompute that succeeded and that
    /// the store takes: with `min_time`, those not written yet whose
    /// evaluation took at least that long or that are worth storing
    /// although quicker ([`ResultStore::worth_storing`]), marked written;
    /// without, all.
    fn write_results(&self, store: &ResultStore, min_time: Option<Duration>) -> PersistReport {
        self.take_results(store.clone(), min_time).write()
    }

    /// The results [`Document::write_results`] writes, taken for
    /// [`ResultWrites::write`].
    fn take_results(&self, store: ResultStore, min_time: Option<Duration>) -> ResultWrites {
        results_to_write(
            &self.kernel,
            &self.state,
            &self.result,
            store,
            min_time,
            &|| false,
        )
    }

    pub fn status(&self, uid: FeatureUid) -> Option<&FeatureStatus> {
        self.feature_result(uid).map(|r| &r.status)
    }

    /// The last recompute's result of a feature. The results are in
    /// timeline order, one per feature, so it is found where the feature is
    /// in the timeline (mitcad#841: an importer asks for the status of
    /// every feature it adds), else searched for.
    #[doc(hidden)]
    pub fn feature_result(
        &self,
        uid: FeatureUid,
    ) -> Option<&crate::recompute::FeatureResult<K::Shape>> {
        if let Some(i) = self.state.position(uid)
            && let Some(result) = self.result.results.get(i)
            && result.uid == uid
        {
            return Some(result);
        }
        self.result.result(uid)
    }

    /// The warnings of a feature that succeeded in the last recompute (P9:
    /// a fillet built as rings).
    pub fn warnings(&self, uid: FeatureUid) -> &[String] {
        self.feature_result(uid).map_or(&[], |r| r.warnings())
    }

    /// The infos of a feature that succeeded in the last recompute
    /// (mitcad#1106: a fillet built 0.1 % smaller than asked).
    pub fn infos(&self, uid: FeatureUid) -> &[String] {
        self.feature_result(uid).map_or(&[], |r| r.infos())
    }

    /// The places of the warnings of a feature that succeeded in the last
    /// recompute, by message (mitcad#1327).
    pub fn warning_places(&self, uid: FeatureUid) -> &[(String, Vec<crate::notice::NoticePlace>)] {
        self.feature_result(uid).map_or(&[], |r| r.warning_places())
    }

    /// The factor the diameters of the copy `role` (`inst<k>`,
    /// `copy<cell>`) that pattern or mirror `feature` made are scaled by,
    /// from its element's transform in the last recompute (mitcad#5684: a
    /// Size per Step's copy of a tapped hole, whose thread the threads query
    /// lists at the copy's size): 1 for a copy moved, turned or mirrored.
    /// Where the pattern scales across itself only (mitcad#5710), the
    /// factor within its plane (mitcad#6723). None where the feature kept
    /// no such element (no pattern, or not recomputed).
    pub fn copy_scale(&self, feature: FeatureUid, role: &str) -> Option<f64> {
        let (_, element, steps) = self.copy_element(feature, role)?;
        crate::body_history::copy_scale(element, steps)
    }

    /// The element of pattern or mirror `feature` whose copy is named
    /// `role` (`inst<k>`, `copy<cell>`): its number, its transform in the
    /// last recompute, and what the pattern kept of its increments. None
    /// where the feature kept no such element.
    #[allow(clippy::type_complexity)]
    pub(crate) fn copy_element(
        &self,
        feature: FeatureUid,
        role: &str,
    ) -> Option<(
        usize,
        &crate::transform::Transform,
        Option<&crate::features::pattern_steps::CopySteps>,
    )> {
        let output = self.feature_result(feature)?.output.as_deref()?;
        crate::body_history::copy_element(output, role)
    }

    /// The remarks of a feature that succeeded in the last recompute, with
    /// their places (mitcad#1914: a fillet's tangent chain that stops
    /// short): what its panel points out while it is open.
    pub fn remarks(&self, uid: FeatureUid) -> &[(String, Vec<crate::notice::NoticePlace>)] {
        self.feature_result(uid).map_or(&[], |r| r.remarks())
    }

    pub fn timeline(&self) -> Vec<TimelineItem<'_>> {
        self.features()
            .map(|entry| TimelineItem {
                entry,
                status: self.status(entry.uid),
                warnings: self.warnings(entry.uid),
                infos: self.infos(entry.uid),
                warning_places: self.warning_places(entry.uid),
                import_note: self.import_note(entry.uid),
                remarks: self.remarks(entry.uid),
            })
            .collect()
    }

    /// Bodies at the timeline marker, by id.
    /// Bodies at the timeline marker, by id, of every component (each in
    /// its component's coordinates; [`Document::instances`] places them).
    pub fn bodies(&self) -> Vec<BodyView<'_, K::Shape>> {
        self.bodies_where(|component| {
            !self
                .import_scopes
                .iter()
                .any(|(_, components)| components.contains(&component))
        })
    }

    /// The bodies of the components `keep` takes, with the components they
    /// are in.
    fn bodies_where(&self, keep: impl Fn(ComponentUid) -> bool) -> Vec<BodyView<'_, K::Shape>> {
        let names = display_names(&self.state, &self.result);
        self.result
            .bodies
            .iter()
            .filter(|(uid, _)| {
                self.result.owners.get(uid).is_none_or(|component| {
                    // (Machined pieces are no component's bodies, mitcad#2131.)
                    *component != crate::assembly_cut::MACHINED_HOLDER && keep(*component)
                })
            })
            .map(|(uid, shape)| BodyView {
                uid: *uid,
                name: names.get(uid).cloned().unwrap_or_else(|| uid.to_string()),
                shape: &shape.value,
            })
            .collect()
    }

    /// Sets the components that stand for other documents while an import
    /// replays a design: `scopes` are each document's name for them (the
    /// `.f3d` import: its GUID) and the components it filled from it.
    /// Their sub-components belong to them. While set, [`Document::bodies`]
    /// leaves out the bodies of the components of all scopes (the import
    /// matches the design's own history, which holds none of them), and
    /// [`Document::scope_bodies`] gives those of one. An empty list clears
    /// them. Runtime context of an import (mitcad#196): not part of the
    /// design, not undone.
    pub fn set_import_scopes(&mut self, scopes: Vec<(String, Vec<ComponentUid>)>) {
        let assembly = &self.state.assembly;
        self.import_scopes = scopes
            .into_iter()
            .map(|(name, roots)| {
                let mut all: BTreeSet<ComponentUid> = BTreeSet::new();
                let mut open = roots;
                while let Some(c) = open.pop() {
                    if all.insert(c) {
                        open.extend(assembly.children(c).map(|o| o.component));
                    }
                }
                (name, all)
            })
            .collect();
    }

    /// Sets the components each entity of another document can be in, by
    /// the id of the reference that names it (the `.f3d` import: the
    /// occurrences the reference's context transform says, an occurrence
    /// and those inside it that sit at the same placement, mitcad#196), for
    /// the lookups that find the entities among [`Document::scope_bodies`]:
    /// a document placed several times has a copy per arrangement and the
    /// entity is in one of them. An empty map clears it. Runtime context of
    /// an import: not part of the design, not undone.
    pub fn set_import_focus(&mut self, focus: std::collections::HashMap<u64, Vec<ComponentUid>>) {
        self.import_focus = focus;
    }

    /// The components an entity of another document can be in, when the
    /// import knows them ([`Document::set_import_focus`]).
    pub fn import_focus(&self, reference: u64) -> Option<&[ComponentUid]> {
        self.import_focus.get(&reference).map(Vec::as_slice)
    }

    /// Whether a component belongs to an import scope
    /// ([`Document::set_import_scopes`]): a component filled from another
    /// document or one inside it.
    pub fn in_import_scope(&self, component: ComponentUid) -> bool {
        self.import_scopes
            .iter()
            .any(|(_, components)| components.contains(&component))
    }

    /// The components of an import scope ([`Document::set_import_scopes`]).
    pub fn import_scope(&self, name: &str) -> Vec<ComponentUid> {
        self.import_scopes
            .iter()
            .filter(|(n, _)| n == name)
            .flat_map(|(_, c)| c.iter().copied())
            .collect()
    }

    /// The bodies of the components of one import scope
    /// ([`Document::set_import_scopes`]).
    pub fn scope_bodies(&self, name: &str) -> Vec<BodyView<'_, K::Shape>> {
        let scope: BTreeSet<ComponentUid> = self.import_scope(name).into_iter().collect();
        self.bodies_where(|component| scope.contains(&component))
    }

    /// The bodies of some components with their names (an import's lookups
    /// of the entities in a component of another document,
    /// [`Document::set_import_focus`]).
    pub fn bodies_of_components(&self, components: &[ComponentUid]) -> Vec<BodyView<'_, K::Shape>> {
        self.bodies_where(|c| components.contains(&c))
    }

    /// The component a body at the marker belongs to.
    pub fn body_component(&self, uid: BodyUid) -> Option<ComponentUid> {
        self.result.component_of(uid)
    }

    /// The occurrences assembly cuts machined at the marker (mitcad#2131),
    /// by their paths from the root.
    pub fn machined_occurrences(&self) -> &crate::assembly_cut::Machined {
        &self.result.machined
    }

    /// `def` with where an assembly cut lies against each occurrence it
    /// machines kept (mitcad#2131, `CutScope::keep_frames`): by the
    /// placements the feature `at` read where it is in the timeline, else
    /// (a new feature, which goes at the marker) those at the marker. The
    /// open command's preview of the feature read every occurrence it
    /// could reach; a saved explicit scope's recompute reads none of them
    /// one by one (mitcad#4588), so the preview's come first.
    #[doc(hidden)]
    pub fn with_machined_frames<'d>(
        &self,
        def: &'d FeatureDef<ValueInput>,
        at: Option<FeatureUid>,
    ) -> std::borrow::Cow<'d, FeatureDef<ValueInput>> {
        let Some(scope) = def.active_cut_scope() else {
            return std::borrow::Cow::Borrowed(def);
        };
        let previewed = self
            .preview
            .as_ref()
            .filter(|p| Some(p.uid) == at)
            .and_then(|p| p.result.result(p.uid));
        let committed = at.and_then(|uid| self.result.result(uid));
        let read: BTreeMap<OccurrenceUid, crate::transform::Transform> = committed
            .into_iter()
            .chain(previewed)
            .filter_map(|r| r.output.as_ref())
            .flat_map(|output| &output.reads)
            .filter_map(|read| match read {
                crate::recompute::Read::Placement(uid, Some(bits)) => {
                    Some((*uid, crate::recompute::placement_from_bits(bits)))
                }
                _ => None,
            })
            .collect();
        // A posed occurrence where it is built, as the cut reads it
        // (mitcad#4340).
        let placement = |o: OccurrenceUid| {
            read.get(&o)
                .copied()
                .or_else(|| self.result.unposed.built(o))
                .or_else(|| self.evaluated_placement(o))
                .unwrap_or(crate::transform::Transform::IDENTITY)
        };
        let mut scope = scope.clone();
        if !scope.keep_frames(&self.state.assembly, &placement) {
            return std::borrow::Cow::Borrowed(def);
        }
        let mut def = def.clone();
        if let Some(slot) = def.cut_scope_mut() {
            *slot = Some(scope);
        }
        std::borrow::Cow::Owned(def)
    }

    pub fn body_shape(&self, uid: BodyUid) -> Option<&K::Shape> {
        self.result.bodies.get(&uid).map(|b| &b.value)
    }

    /// The identity of a body's shape at the marker (its version, P7d):
    /// the same as long as the shape is, e.g. to keep what was measured
    /// on it.
    pub fn body_version(&self, uid: BodyUid) -> Option<u128> {
        self.result.bodies.get(&uid).map(|b| b.version)
    }

    /// The last feature before the marker that set each body at the marker
    /// (mitcad#1704: the timeline marks it while the body or a face, edge
    /// or vertex of it is selected). One pass over the results' change
    /// heads, which leaves results read from the store packed (mitcad#858).
    pub fn body_last_features(&self) -> BTreeMap<BodyUid, FeatureUid> {
        let mut last = BTreeMap::new();
        for result in &self.result.results {
            if !result.status.is_ok() {
                continue;
            }
            let Some(output) = result.output.as_ref() else {
                continue;
            };
            for head in output.changes.heads() {
                if let crate::recompute::ChangeHead::Set(body, _) = head {
                    last.insert(*body, result.uid);
                }
            }
        }
        last.retain(|body, _| self.result.bodies.contains_key(body));
        last
    }

    /// The display name of a body (stored, or the default it would get).
    ///
    /// A stored name is given at once (mitcad#6623): after a command every
    /// body has one, and `display_names` keeps those it finds. Only a
    /// body without one needs the names of all of them.
    pub fn body_name(&self, uid: BodyUid) -> String {
        if let Some(name) = self.state.body_names.get(&uid) {
            return name.clone();
        }
        self.body_display_names()
            .remove(&uid)
            .unwrap_or_else(|| uid.to_string())
    }

    /// Every body's name as [`Document::body_name`] gives it, made at once,
    /// for a loop over bodies that may have no stored name yet (a
    /// preview's): [`Document::body_name`] makes all the names for each of
    /// those, which is quadratic in the bodies (mitcad#413, mitcad#5994).
    /// A body missing here goes by its id.
    pub(crate) fn body_display_names(&self) -> BTreeMap<BodyUid, String> {
        display_names(&self.state, &self.result)
    }

    /// Profile regions of the evaluated sketches before the marker.
    pub fn profiles(&self) -> Vec<ProfileView> {
        let mut consumed: BTreeSet<(FeatureUid, RegionKey)> = BTreeSet::new();
        for f in &self.state.features {
            let info = f.def.info();
            for p in info.profiles() {
                // A whole text (mitcad#4339): the letters it means now.
                if p.region.text().is_some() {
                    if let Some(found) = self
                        .result
                        .sketches
                        .get(&p.sketch)
                        .and_then(|o| o.value.found(&p.region))
                    {
                        consumed.extend(
                            found
                                .regions
                                .iter()
                                .map(|r| (p.sketch, r.profile.key.clone())),
                        );
                    }
                } else {
                    consumed.insert((p.sketch, p.region.clone()));
                }
            }
        }
        let mut profiles = Vec::new();
        for entry in &self.state.features {
            let Some(output) = self.result.sketches.get(&entry.uid) else {
                continue;
            };
            for region in &output.value.regions {
                profiles.push(ProfileView {
                    sketch: entry.uid,
                    region: region.key.clone(),
                    consumed: consumed.contains(&(entry.uid, region.key.clone())),
                    face_bounded: region.face_bounded(),
                });
            }
        }
        profiles
    }

    /// An evaluated profile region with its sketch frame: the one a
    /// reference with the key means, under its current key (the best match
    /// when the key changed with the sketch, as features find it; see
    /// `SketchOutput::resolved`), so that the application highlights what a
    /// feature extrudes (mitcad#199).
    pub fn profile_region(
        &self,
        sketch: FeatureUid,
        region: &RegionKey,
    ) -> Option<(SketchFrame, &ProfileRegion)> {
        let output = &self.result.sketches.get(&sketch)?.value;
        Some((output.frame, output.resolved(region)?))
    }

    /// All regions a profile reference means now ([`profile_region`]'s
    /// main one first, then the other pieces of a region a sketch change
    /// split, mitcad#407), with the sketch frame and whether the key is
    /// the region's own: what the application highlights for the
    /// reference.
    ///
    /// [`profile_region`]: Self::profile_region
    pub fn profile_pieces(
        &self,
        sketch: FeatureUid,
        region: &RegionKey,
    ) -> Option<(SketchFrame, Vec<&ProfileRegion>, bool)> {
        let output = &self.result.sketches.get(&sketch)?.value;
        let found = output.found(region)?;
        Some((
            output.frame,
            found.regions.iter().map(|r| &r.profile).collect(),
            found.exact,
        ))
    }

    /// The output of an evaluated sketch: frame, solved geometry, status
    /// and regions (None when it failed or is not evaluated).
    pub fn sketch_output(&self, sketch: FeatureUid) -> Option<&crate::features::SketchOutput> {
        self.result.sketches.get(&sketch).map(|o| &*o.value)
    }

    /// A curve or point of an evaluated sketch in its component's
    /// coordinates, where its last evaluation solved it: the geometry a
    /// linked projection of it starts from (mitcad#904; an import finds the
    /// earlier sketch's curve a linked curve follows by it, mitcad#3767).
    /// None when the sketch is not evaluated or has no such entity.
    pub fn sketch_entity_curve(
        &self,
        sketch: FeatureUid,
        entity: crate::sketch::Ref,
    ) -> Option<crate::Curve3> {
        crate::features::sketch::sketch_entity_curve(self.sketch_output(sketch)?, entity)
    }

    /// A sketch's definition as it last evaluated, when that differs from
    /// `def`, its stored one: linked projections where their sources were
    /// (the stored definition keeps them where the last edit left them), its
    /// offsets made again, its airfoils as their values draw them and its
    /// equation curves where their formulas put them.
    pub fn followed_sketch(&self, sketch: FeatureUid, def: &SketchDef) -> Option<SketchDef> {
        self.sketch_output(sketch)?.followed(def)
    }

    /// A sketch's definition as it is drawn now: `def`, its stored one, as
    /// it last evaluated, with every point where the solve put it
    /// (mitcad#6905); `def` itself for a sketch that has no evaluation.
    pub fn drawn_sketch(&self, sketch: FeatureUid, def: &SketchDef) -> SketchDef {
        self.sketch_output(sketch)
            .map_or_else(|| def.clone(), |output| output.drawn(def))
    }

    /// The solve of a sketch's last evaluation when it is the solve of its
    /// definition with the parameters' values now (mitcad#679): the
    /// evaluation succeeded, was made from this very definition (the one
    /// the cache keeps with it, else by fingerprint) and read the values
    /// the parameters have now. The
    /// `sketch` query then shows it instead of solving again; the solve
    /// is the same, as the same definition and values always solve the
    /// same. None for a sketch with projections (its evaluation solves
    /// what its links follow, the query the definition as it evaluated),
    /// and when anything differs: the caller solves.
    pub fn evaluated_solve(&self, sketch: FeatureUid) -> Option<Arc<crate::sketch::solve::Solved>> {
        let entry = self.feature(sketch)?;
        let FeatureDef::Sketch(def) = &entry.def else {
            return None;
        };
        if !def.projections.is_empty() {
            return None;
        }
        let result = self.feature_result(sketch)?;
        if !result.status.is_ok() {
            return None;
        }
        let output = result.output.as_ref()?;
        let solved = &output.sketch.as_ref()?.value.solved;
        let params = &self.state.parameters;
        let same_values = output.reads.iter().all(|read| match read {
            // A number's bits, a text's hash (mitcad#664).
            crate::recompute::Read::Param(id, bits) => params.read_bits(*id) == *bits,
            _ => true,
        });
        // The definition it was made from, as the cache keeps it (a rename
        // changes no definition), else by its fingerprint.
        let same_def = match self.cache.definition_of(sketch, output) {
            Some(made_from) => *made_from == entry.def,
            None => crate::recompute::def_fingerprint(&entry.def, params) == output.def_fp,
        };
        (same_values && same_def).then(|| solved.clone())
    }

    /// What a `sketch` query's answer is made from now: the sketch's entry,
    /// its last evaluation's status and version, and its warnings.
    #[allow(clippy::type_complexity)]
    fn sketch_answer_inputs(
        &self,
        sketch: FeatureUid,
    ) -> Option<(
        &Arc<FeatureEntry>,
        Option<(&FeatureStatus, Option<crate::recompute::Version>)>,
        &[String],
    )> {
        let entry = self
            .state
            .feature_index
            .find(&self.state.features, sketch)?;
        let result = self
            .feature_result(sketch)
            .map(|r| (&r.status, r.output.as_ref().map(|o| o.version)));
        Some((entry, result, self.warnings(sketch)))
    }

    /// The `sketch` query's last answer for `sketch` while nothing it is
    /// made from changed (mitcad#679): the same definition (the entry
    /// itself: an edit makes a new one, as the answer holds the old), the
    /// same evaluation, warnings, parameters and acknowledgement of the
    /// warnings (mitcad#3956). The application asks it
    /// several times per refresh, and a large sketch's answer takes long.
    pub fn known_sketch_answer(&self, sketch: FeatureUid) -> Option<String> {
        let (entry, result, warnings) = self.sketch_answer_inputs(sketch)?;
        let answers = self.sketch_answers.lock().ok()?;
        answers
            .iter()
            .find(|a| {
                a.uid == sketch
                    && Arc::ptr_eq(&a.entry, entry)
                    && a.result.as_ref().map(|(s, v)| (s, *v)) == result
                    && a.warnings == warnings
                    && a.params == self.state.parameters
                    && a.acknowledged == self.warning_acknowledged(sketch)
            })
            .map(|a| a.answer.clone())
    }

    /// Keeps a `sketch` query's answer for [`Self::known_sketch_answer`].
    pub fn keep_sketch_answer(&self, sketch: FeatureUid, answer: &str) {
        let Some((entry, result, warnings)) = self.sketch_answer_inputs(sketch) else {
            return;
        };
        let kept = SketchAnswer {
            uid: sketch,
            entry: entry.clone(),
            result: result.map(|(s, v)| (s.clone(), v)),
            warnings: warnings.to_vec(),
            params: self.state.parameters.clone(),
            acknowledged: self.warning_acknowledged(sketch),
            answer: answer.to_owned(),
        };
        if let Ok(mut answers) = self.sketch_answers.lock() {
            answers.retain(|a| a.uid != sketch);
            answers.insert(0, kept);
            answers.truncate(SKETCH_ANSWERS);
        }
    }

    // Commands.

    /// Runs a command on a copy of the state; on success the copy becomes
    /// the state and the old one an undo step.
    pub fn apply<T>(
        &mut self,
        edit: impl FnOnce(&mut DocState) -> Result<(String, T), ModelError>,
    ) -> Result<T, ModelError> {
        self.apply_with(|state| edit(state).map(|(label, value)| (label, value, true)))
    }

    /// [`Document::apply`] for an edit that deletes features, in one or
    /// several goes (a component's, then the joints left without an
    /// occurrence): their own parameters go with them, also when one uses
    /// another's in its expression (mitcad#6722).
    pub fn apply_deletion<T>(
        &mut self,
        edit: impl FnOnce(&mut DocState) -> Result<(String, T), ModelError>,
    ) -> Result<T, ModelError> {
        let owned = self.state.parameters.owned();
        // A mount frame that flow data name stays (mitcad#7193).
        let framed = (self.state.flow_data_count() > 0).then(|| self.state.clone());
        let value = self.apply(|state| {
            let done = edit(state)?;
            if let Some(before) = &framed {
                state.flow_keeps_frames(before)?;
            }
            state.release_left_params(&owned);
            state.drop_gone_aims();
            state.drop_gone_trims();
            Ok(done)
        })?;
        let state = &self.state;
        self.freed_params.extend(
            owned
                .into_iter()
                .filter(|(id, owner)| state.left_by_deletion(*id, *owner)),
        );
        Ok(value)
    }

    /// Before the steps after the first `depth` become one: the parameters
    /// that a deletion among them left for a feature that a later one took
    /// go, in a step of its own that joins them (mitcad#6722: the features
    /// selected and deleted together are a command each).
    fn release_freed_params(&mut self, depth: usize) {
        if self.freed_params.is_empty() {
            return;
        }
        let Some(before) = self.undo.get(depth) else {
            return;
        };
        let owned: Vec<(ParamId, FeatureUid)> = self
            .freed_params
            .iter()
            .map(|(id, owner)| (*id, *owner))
            .filter(|(id, owner)| before.state.parameters.owner(*id) == Some(*owner))
            .collect();
        let mut next = self.state.clone();
        if !next.release_left_params(&owned) {
            return;
        }
        // One that a configuration sets stays: the edit is refused.
        let _ = self.apply_with(|state| {
            *state = next;
            Ok((String::new(), (), false))
        });
    }

    /// Like [`Document::apply`]; the edit also tells whether anything
    /// evaluation reads changed. Parameter edits that change no value (a
    /// rename, a comment, an expression with the same value) do not
    /// recompute, unless a pattern's copies are worked out with them
    /// ([`history_reuse::copies_follow_edit`]).
    ///
    /// The new state is computed before it is taken, so a cancelled
    /// computation (P7) rejects the command and leaves the document as it
    /// was; what was evaluated before the cancel stays in the cache.
    ///
    /// An edit of parameters or tables that keeps the design's values can
    /// still change them in a saved Position: the features that use the
    /// Position are then made again, whatever the edit tells
    /// ([`history_reuse::positions_follow_edit`]).
    #[doc(hidden)]
    pub fn apply_with<T>(
        &mut self,
        edit: impl FnOnce(&mut DocState) -> Result<(String, T, bool), ModelError>,
    ) -> Result<T, ModelError> {
        self.apply_inner(edit, |_, _| Ok(()))
    }

    /// Like [`Document::apply`]; `check` sees the result of the new state
    /// before it is taken and can still refuse it (mitcad#219: a hierarchy
    /// move must not make a feature fail).
    #[doc(hidden)]
    pub fn apply_checked<T>(
        &mut self,
        edit: impl FnOnce(&mut DocState) -> Result<(String, T), ModelError>,
        check: impl FnOnce(&DocState, &Recomputed<K::Shape>) -> Result<(), ModelError>,
    ) -> Result<T, ModelError> {
        self.apply_inner(
            |state| edit(state).map(|(label, value)| (label, value, true)),
            check,
        )
    }

    fn apply_inner<T>(
        &mut self,
        edit: impl FnOnce(&mut DocState) -> Result<(String, T, bool), ModelError>,
        check: impl FnOnce(&DocState, &Recomputed<K::Shape>) -> Result<(), ModelError>,
    ) -> Result<T, ModelError> {
        let mut next = self.state_to_edit();
        let (label, value, recompute) = edit(&mut next)?;
        let mut check = Some(check);
        let mut check = |state: &DocState, result: &Recomputed<K::Shape>| match check.take() {
            Some(check) => check(state, result),
            None => Ok(()),
        };
        let take_edited = ModelTable::<K>::of().take_edited;
        take_edited(self, next, label, recompute, &mut check)?;
        Ok(value)
    }

    /// What follows an edit, once for every edit: `apply_inner` alone is
    /// compiled again for each closure. `next` is the state edited,
    /// `recompute` whether the edit changed anything that evaluation reads,
    /// `check` sees the result once, before it is taken.
    pub(crate) fn take_edited_here(
        &mut self,
        mut next: DocState,
        label: String,
        mut recompute: bool,
        check: EditCheck<'_, K::Shape>,
    ) -> Result<(), ModelError> {
        // What a drawing's sheets show of one another's views follows the
        // edit (mitcad#6961).
        next.link_drawing_sheets(&self.state);
        // Also when the edit put a state of its own in its place
        // (mitcad#6877): a file saved from it gives none of them again.
        self.saved_numbers.keep_from(&mut next);
        // The CAM setups of an older design name their stock's material by a
        // word of its own (mitcad#7215): written down as the material it
        // means before this edit, in this undo step.
        self.settle_stock_words(&mut next);
        // The first component placed in an empty root starts grounded
        // when the preference asks for it (mitcad#6033), in this undo step.
        if self.ground_first_component {
            next.ground_first_placed(&self.state);
        }
        // Print-bridged holes take their layers from the design's layer
        // height (mitcad#1516): every edit that changes it (a property set
        // or removed, the chosen process profile edited, deleted or
        // imported, mitcad#1831) evaluates them again; the cache keeps the
        // rest.
        if !recompute
            && next.design_layer_height() != self.state.design_layer_height()
            && next.has_print_bridging()
        {
            recompute = true;
        }
        // A print orientation of a design saved before mitcad#7673 is kept
        // as the body lay before its moves from this edit on: what is made
        // before them reads it as the body lay there.
        if !recompute
            && next.print_orientations_differ(&self.state)
            && next.reads_print_orientations()
        {
            recompute = true;
        }
        // A Split for the print bed takes the printer's bed when its own
        // is left out (mitcad#2691): a change of it splits again.
        if !recompute
            && next.has_bed_splits()
            && next.design_print_volume() != self.state.design_print_volume()
        {
            recompute = true;
        }
        // Every placement the edit stores is a rotation and a translation
        // (mitcad#1664): one a little off (solver rounding) is straightened,
        // one far off refuses the edit, so no design is kept or saved that
        // would not open again.
        if next.assembly.occurrences != self.state.assembly.occurrences {
            next.assembly
                .straighten_placements(&self.state.assembly)
                .map_err(invalid)?;
        }
        // A Build part is made from what its derived part is (mitcad#7465).
        next.settle_build_sources();
        // A library source goes with its last derived part (mitcad#375).
        next.prune_library_sources(&self.state);
        // The parameters of a skeleton link that went become this design's
        // where it uses them (mitcad#6566).
        let mut link_messages = next.settle_linked_parameters()?;
        // A note on a sketch's curve or point the edit deletes stays broken
        // (mitcad#5780), not taken for a later entity of the same id.
        next.mark_gone_sketch_picks(&self.state);
        // So does a tolerance stack's row picked from a dimension or an
        // annotation the edit deletes (mitcad#7237).
        next.mark_gone_stack_rows(&self.state);
        // Configurations follow renames, also those a value slot's
        // `name = expression` made (mitcad#231), and so do the comments
        // pinned to a parameter (mitcad#1305) and CAM's values
        // (mitcad#1830).
        if next.parameters != self.state.parameters {
            let renames = renamed_parameters(&self.state.parameters, &next.parameters);
            for (old, new) in &renames {
                next.configurations
                    .rename_parameter(old, new)
                    .map_err(invalid)?;
                next.cam.rename_parameter(old, new);
                // And the parameters flow studies list and keep the values
                // of (mitcad#6123).
                next.simulation.rename_parameter(old, new);
                // And the drawings' texts that show it (mitcad#2483); a
                // drawing without one stays shared (mitcad#4828).
                for drawing in &mut next.drawings {
                    crate::drawing::shared::Shared::change(drawing, |d| {
                        d.rename_parameter(old, new)
                    });
                }
                // And the property values that refer to it (mitcad#4504).
                next.rename_parameter_in_properties(old, new);
            }
            next.rename_in_comments(&renames);
            // And the parameters saved Positions set (mitcad#6737).
            next.follow_renames_in_positions(&self.state.parameters);
        }
        // Nothing that breaks the design policy is added (mitcad#220).
        self.check_policy(&next)?;
        // Driven dimensions' references are used only after their sketches
        // (mitcad#231).
        next.check_reference_order()?;
        // A sketch's driving dimensions may use its own driven ones, but
        // not in a circle (mitcad#1116).
        next.check_driven_uses(Some(&self.state))?;
        // Parameters can disappear with their owning features or
        // components, or change units or dependencies. Keep every saved
        // configuration applicable before committing any such edit.
        // A table edit too (mitcad#667): rows look values up in them.
        if (next.parameters != self.state.parameters
            || next.configurations != self.state.configurations
            || next.tables != self.state.tables)
            && let Some(problem) = next.configurations.problems(&next.parameters).first()
        {
            return Err(invalid(format!("configurations: {problem}")));
        }
        // The cascade of the configuration's rules and closed table
        // (mitcad#798, mitcad#799): options that are no longer allowed
        // move, in this undo step; a rule the change breaks refuses it.
        let moves = if next.parameters != self.state.parameters
            || next.configurations != self.state.configurations
        {
            let unenforced = next.parameters.clone();
            let moves = configurations::enforce(&self.state, &mut next)?;
            // A closed table's row set its parameter columns, also without
            // a move (a table filled with the options on a row, mitcad#1044).
            recompute |= next.parameters != unenforced;
            moves
        } else {
            Vec::new()
        };
        recompute |= !moves.is_empty();
        // Bindings follow renames, and their values follow the parameters
        // (mitcad#800), after the cascade so that they settle on the options it
        // moved: a feature whose suppression changed recomputes.
        if next.parameters != self.state.parameters {
            for (old, new) in renamed_parameters(&self.state.parameters, &next.parameters) {
                next.rename_in_bindings(&old, &new);
                next.rename_in_tree_options(&old, &new);
                // So do the formulas of equation curves (mitcad#2237).
                next.rename_in_equation_curves(&old, &new);
                // And the form's conditions and formulas (mitcad#2691).
                next.rename_in_parameter_forms(&old, &new);
                // And the formulas of names (mitcad#3861).
                next.rename_in_name_formulas(&old, &new);
                // And the distances and angles of explode steps
                // (mitcad#6678).
                next.rename_in_explode_views(&old, &new);
            }
        }
        recompute |= next.settle_bindings();
        // The ends of flow data follow the mount frames' names
        // (mitcad#7193).
        next.flow_follows_frames(&self.state)?;
        // The drafting drawings' dimensional constraints follow the
        // parameters (mitcad#4753), and an edit of a table those that look
        // values up in it themselves (mitcad#6715); so do the features whose
        // evaluation read the table.
        if next.parameters != self.state.parameters {
            next.follow_drafting_parameters(None);
        } else if next.tables != self.state.tables {
            next.follow_drafting_parameters(Some(&self.state.tables));
        }
        recompute |= next.tables != self.state.tables
            && tables::changed_table_read(&self.result, &next.tables);
        // Designs linked with their components and options follow the
        // parameters their values use, and the tables they look them up in
        // (mitcad#6696), in this undo step (mitcad#2695); the lines reading
        // them again wrote are the command's (mitcad#4253), kept once the
        // step is taken.
        if next.parameters != self.state.parameters || next.tables != self.state.tables {
            recompute |= self.follow_tree_options(&mut next, &mut link_messages)?;
        }
        if next.parameters != self.state.parameters {
            // And the sketches of designs linked with options (mitcad#4271).
            recompute |= self.follow_part_references(&mut next, &mut link_messages)?;
        }
        // Timeline groups stay runs whatever the edit did (P9).
        next.normalize_groups();
        // So do the entries of made and copied components keep their places
        // between the features, and go with their occurrences
        // (mitcad#6671).
        next.settle_timeline_entries();
        // A deleted parameter, or one a feature adopted, leaves its
        // parameter group (mitcad#2180).
        if next.parameters != self.state.parameters {
            next.parameter_groups.retain_users(&next.parameters);
            // So do its form properties (mitcad#2691).
            let parameters = &next.parameters;
            next.parameter_forms
                .retain(|id, _| parameters.get(*id).is_some());
        }
        // Studies and contact sets lose what deleted joints and
        // occurrences leave behind (mitcad#454).
        next.prune_motion();
        // Selection sets lose the items deleted (mitcad#2192).
        next.prune_selection_sets();
        // Explode views lose the occurrences deleted (mitcad#2113).
        next.prune_explode_views();
        // Construction sets lose the items deleted or moved away, and the
        // active one its activity in another component (mitcad#2514).
        // A component whose placements the edit ended is not active any more
        // (mitcad#8216), before its construction set goes with it.
        next.leave_removed_component();
        next.prune_construction_sets();
        // So does the order of the browser's folders (mitcad#8211).
        next.prune_folder_order(&|body| self.result.component_of(body));
        // Appearances that followed the faces of features deleted by any
        // edit go with them (mitcad#5754).
        if !next.feature_appearances.is_empty() {
            let links = std::mem::take(&mut next.feature_appearances);
            next.feature_appearances = links
                .into_iter()
                .filter(|(uid, _)| next.entry(*uid).is_some())
                .collect();
        }
        // Mass overrides of deleted bodies, components and occurrences go
        // with them (mitcad#5822).
        next.prune_mass_overrides();
        // A sketch that got its first consumer hides (unless the user's
        // preference keeps it shown, mitcad#2393), one that lost its last
        // shows (mitcad#7).
        next.follow_sketch_use(&self.state, self.used_sketch_hiding);
        // A surface body a Thicken starts to thicken hides, so that the
        // solid made of it shows (mitcad#3730).
        next.follow_thicken_use(&self.state, &|body, faces| {
            self.names_every_face(body, faces)
        });
        // Carriages that move together (mitcad#2274): an edit of one's
        // offset moves the others with it.
        if next.parameters != self.state.parameters {
            next.lead_followed_edits(&self.state, &self.result)?;
        }
        // The copies of patterns and mirrors of components follow the
        // quantities' parameters (after the configurations' cascade and the
        // bindings above), their sources and the patterns they follow,
        // whatever the edit changed (mitcad#3111).
        recompute |= next.sync_component_patterns();
        // Mirrored components (mitcad#5521) go with their mirrors and with
        // the sources those no longer mirror.
        recompute |= next.settle_mirrored_components(&self.state);
        // A pattern whose copies have values of their own follows an
        // expression, a limit or a table they are worked out from, also
        // where the design's values stay (mitcad#6729).
        if !recompute
            && (next.parameters != self.state.parameters || next.tables != self.state.tables)
        {
            recompute = history_reuse::copies_follow_edit(&next, &self.result);
        }
        // A change of parameters that no feature's last evaluation read
        // (only bindings of looks, name formulas or forms use them,
        // mitcad#5094): the looks the bindings settled above are the
        // change, the results stay as they are and no feature is
        // evaluated (`history_reuse::evaluates_alike`).
        let kept = recompute
            && next.parameters != self.state.parameters
            && history_reuse::evaluates_alike(&self.state, &next, &self.result);
        if kept {
            recompute = false;
        }
        // A feature that sees geometry in a saved Position follows an
        // expression, a limit or a table that changes a value there, also
        // where the design's own values stay (mitcad#6732). (Kept results
        // hold in the Positions too.)
        if !recompute
            && !kept
            && (next.parameters != self.state.parameters || next.tables != self.state.tables)
        {
            recompute = history_reuse::positions_follow_edit(&self.state, &next, &self.result);
        }
        // A mass that a parameter keeps follows the materials (mitcad#7785),
        // whose edits recompute nothing else.
        recompute = recompute || crate::recompute::densities_changed(&self.result, &next);
        // Each body of a component linked with options has the number it had
        // before the edit, whichever others its values show (mitcad#6305):
        // the links of a design saved before record them first.
        let stale = if recompute {
            next.record_evaluated_bodies(&self.result)
        } else {
            BTreeSet::new()
        };
        let mut result = if recompute {
            Some(self.compute_after(&next)?)
        } else {
            None
        };
        // A linked part replaced by another design numbers its bodies anew
        // (mitcad#6305).
        if let Some(computed) = &result
            && self.renumber_replaced_parts(&mut next, computed)
        {
            result = Some(self.compute_after(&next)?);
        }
        // What uses the faces of a component linked with options stays on
        // them in another version, row or value (mitcad#7934): recomputed
        // when a face has another name now.
        if let Some(computed) = &result {
            let followed = self.follow_part_faces(&mut next, computed)?;
            let renamed = followed.renamed;
            link_messages.extend(followed.lines());
            if renamed {
                result = Some(self.compute_after(&next)?);
            }
        }
        // A carriage that follows another keeps its offset where the
        // recompute left it, recomputed with it in this step.
        if let Some(computed) = &result
            && next.take_followed_offsets(computed, &self.result.joints)?
        {
            result = Some(self.compute_after(&next)?);
        }
        // A Mirror of components that found a source symmetric about none
        // of its own planes gives it a mirrored component, in this undo
        // step and recomputed with it (mitcad#5521); the occurrences of
        // mirrored assemblies follow their sources' placements
        // (mitcad#5590).
        if let Some(computed) = &result {
            let taken = next.take_mirrored_components(computed)?;
            let followed = next.follow_mirrored_placements(&computed.placements);
            if taken || followed {
                result = Some(self.compute_after(&next)?);
            }
        }
        // A BUILD profile whose section is a region of a sketch of the
        // design follows the sketch, in this undo step and recomputed with
        // it (mitcad#5762), and so do the joints that keep the section
        // (mitcad#6248).
        if let Some(computed) = &result
            && next.follow_section_sketches(&self.kernel, computed)
        {
            result = Some(self.compute_after(&next)?);
        }
        // The bodies of components linked with options take what their
        // designs give them now, whatever changed which bodies they show
        // (mitcad#6301), and their links record the new ones (mitcad#6305);
        // recomputed when a body takes a print orientation.
        if let Some(computed) = &mut result
            && self.follow_part_looks(&mut next, computed, &stale)?
        {
            result = Some(self.compute_after(&next)?);
        }
        // The bodies of Wing Structures take their names, folders and
        // components, in this undo step (mitcad#7196).
        if let Some(computed) = &mut result
            && next.follow_wing_structures((&self.state, &self.result), computed)?
        {
            result = Some(self.compute_after(&next)?);
        }
        // And those of a wing of several bodies are in its folder.
        next.follow_wing_folders(&self.state);
        if let Some(result) = &result {
            check(&next, result)?;
            // A change that moves components off assembly constraints that
            // hold now is asked about first while the window asks
            // (mitcad#5818): refused here, before anything is kept.
            self.question_constraint_breaks(&next, result)?;
            next.follow_set_body_transfers(Some((&self.state, &self.result)), result);
            next.take_measured(&result.measured);
            // A sketch the edit placed on a planar face keeps the frame it
            // has now (mitcad#2409).
            next.keep_face_sketch_frames(&self.state, result);
            // Where the attached nodes of Flex items are now (mitcad#1713).
            next.take_flex_places(result);
            // A BUILD part's automatic name follows its designation, in
            // this undo step (mitcad#2030): after the measured values, so
            // that a bound length's new value counts.
            next.follow_build_designations(&self.state);
            // And its bodies' materials and appearances follow its row
            // and options (mitcad#6280).
            self.follow_build_looks(&mut next)?;
        } else if kept {
            // (Also when the parameters it may read are read by no
            // feature, mitcad#5094.)
            next.follow_build_designations(&self.state);
            self.follow_build_looks(&mut next)?;
        }
        // The records and names of library parts with options follow the
        // parameters their values use, in this undo step (mitcad#7601):
        // before their bodies, which are named after the records.
        self.follow_part_records(&mut next, result.as_mut());
        // An edited definition that builds clears its import note
        // (mitcad#170).
        if let Some(result) = &mut result {
            next.settle_import_notes(&self.state, result);
            // A stand-in that masks the edit warns before acknowledgements
            // are settled, so that an acknowledged one stays so
            // (mitcad#5379).
            import_notes::show_masking(&next.masking_stand_ins, result);
            // An acknowledged warning lapses when the feature's warning
            // changes or it fails (mitcad#1935).
            next.settle_acknowledged_warnings(result);
            // The bodies of designs linked with options or in a row take
            // their names there, in this undo step (mitcad#6286).
            next.follow_part_names(result);
        }
        // Names given by text formulas follow the parameters and tables
        // they read, in this undo step (mitcad#3861): a parameter edit, a
        // configuration switch; one that cannot keeps its name.
        next.follow_name_formulas(result.as_ref().unwrap_or(&self.result));
        // The joints BUILD placed its parts with are named after them
        // (mitcad#2088), also through a rename that recomputes nothing.
        next.follow_build_joint_names(&self.state);
        // New sketches, construction geometry and surface bodies join the
        // active construction set in this undo step (mitcad#2514).
        next.gather_into_active_set(&self.state, &self.result, result.as_ref(), &self.kernel);
        // An edit that recomputes nothing and changes the assembly only
        // where evaluation does not read it (a rename, an activation, New
        // Component, mitcad#3631): the results become those of the new
        // assembly, so that the next command goes on after their features
        // instead of going through the timeline from the start.
        if result.is_none()
            && next.assembly != self.state.assembly
            && (kept || history_reuse::evaluates_alike(&self.state, &next, &self.result))
        {
            self.result
                .take_alike_assembly(&self.state.assembly, &next.assembly);
        }
        // The Notebooks of deleted components go with them, annotations have
        // a number each, and the links of the Notebook's pages the names
        // their items have now, in this undo step (mitcad#8137).
        next.drop_notebooks_of_gone()?;
        next.number_annotations();
        next.settle_links(|state| display_names(state, result.as_ref().unwrap_or(&self.result)));
        self.commit(label, next);
        self.configuration_moves = (self.revision, moves);
        self.link_messages.extend(link_messages);
        if let Some(result) = result {
            self.set_result(result);
            self.name_new_bodies();
        } else if kept {
            self.note_result_kept();
        }
        Ok(())
    }

    /// The lines that reading a design linked with its components and
    /// options again wrote since they were last taken (mitcad#4253): those
    /// Update Link gives for the same change (`slide:1: its own value of
    /// Joint1 is dropped, as …`), written by Edit Options
    /// (`set_component_parameters`) and by the refresh after a parameter
    /// edit that changes a bound value. Only
    /// edits that were taken leave lines; the command's answer gives them
    /// (`link_messages`).
    pub fn take_link_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.link_messages)
    }

    /// Makes `next` the state, with a new revision, and the state it
    /// replaces an undo step named `label`.
    fn commit(&mut self, label: String, next: DocState) {
        let revision = self.new_revision();
        let poses = pose_history::kept_changes(&self.state.assembly, &next.assembly);
        self.pose_history.design_step(self.undo.len());
        let mut before = std::mem::replace(&mut self.state, next);
        // (Found again if the step comes back, mitcad#841.)
        before.feature_index.clear();
        self.undo.push(Step {
            label,
            state: Arc::new(before),
            revision: std::mem::replace(&mut self.revision, revision),
            files: Vec::new(),
            poses,
        });
        self.redo.clear();
        self.clear_preview();
        // An import's commands, one step as they are made (mitcad#5976):
        // the states in between are not kept, but for the newest command's,
        // which can still be taken back alone (mitcad#6475).
        if let Some((depth, label)) = self.undo_merged.clone()
            && let Some(newest) = self.undo.pop()
        {
            self.join_undo(depth, &label, false);
            self.undo.push(newest);
        }
    }

    fn name_new_bodies(&mut self) {
        // (Only when a body has no name yet: the names of every body were
        // copied and numbered after each command, also when the importer
        // that made it named all its bodies, mitcad#841.)
        let names = &self.state.body_names;
        let unnamed = self.result.results.iter().any(|feature| {
            feature.output.as_ref().is_some_and(|output| {
                // (By the heads: restored shapes stay packed, mitcad#858.)
                output.changes.heads().iter().any(|change| {
                    matches!(change, crate::recompute::ChangeHead::Set(uid, _)
                        if !names.contains_key(uid))
                })
            })
        });
        if !unnamed {
            return;
        }
        // Panels by their faces' normals (mitcad#2005).
        self.name_panels();
        let mut names = display_names(&self.state, &self.result);
        // A modelling command's body as the only body of a named component
        // takes the component's name (mitcad#5791).
        self.give_component_names(&mut names);
        for (uid, name) in names {
            self.state.body_names.entry(uid).or_insert(name);
        }
    }

    /// Refuses profile regions the evaluated sketch has nothing like.
    /// Region keys depend on the solved geometry, so this checks against
    /// the last recompute; a key that changed with the sketch still finds
    /// the region with the most curves in common.
    #[doc(hidden)]
    pub fn check_profiles(&self, def: &FeatureDef<ValueInput>) -> Result<(), ModelError> {
        let FeatureDef::Extrude(extrude) = def else {
            return Ok(());
        };
        for p in &extrude.profiles {
            let Some(output) = self.result.sketches.get(&p.sketch) else {
                continue;
            };
            if output.value.resolve_region(&p.region).is_none() {
                let name = self
                    .state
                    .entry(p.sketch)
                    .map_or_else(|| p.sketch.to_string(), |f| f.name.clone());
                return Err(invalid(crate::features::extrude::no_profile(
                    &name, &p.region,
                )));
            }
        }
        Ok(())
    }

    /// The profile references of a feature's definition that no region of
    /// their sketch, as last computed, shares a curve with: profiles that
    /// were deleted from the sketch (mitcad#1264). An edit panel leaves
    /// them out, so that a new pick is not refused beside them. A sketch
    /// the last recompute did not reach is not judged.
    pub fn missing_profiles(&self, uid: FeatureUid) -> Vec<ProfileRef> {
        let Some(entry) = self.feature(uid) else {
            return Vec::new();
        };
        entry
            .def
            .info()
            .profiles()
            .iter()
            .filter(|p| {
                self.result
                    .sketches
                    .get(&p.sketch)
                    .is_some_and(|output| output.value.resolve_region(&p.region).is_none())
            })
            .cloned()
            .collect()
    }

    /// Adds a feature at the timeline marker, to the active component.
    /// Numbers in the definition become dimension parameters owned by the
    /// feature.
    pub fn add_feature(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
    ) -> Result<Added, ModelError> {
        self.add_feature_to(def, name, None)
    }

    /// Adds a feature to a component (the active one when None).
    pub fn add_feature_to(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
        component: Option<ComponentUid>,
    ) -> Result<Added, ModelError> {
        let component = component.unwrap_or(self.state.assembly.active);
        self.state.editable(component)?;
        // Faceted Convert Mesh hides its mesh body (mitcad#1082).
        if let Some(meshes) = mesh_convert::hidden_mesh(def) {
            return self.add_hiding_mesh(def, name, component, None, meshes);
        }
        self.check_profiles(def)?;
        // Which areas make a body or a component of each (mitcad#7513).
        let numbered = self.with_area_numbers(def, None, component);
        let def = numbered.as_ref();
        // Where an assembly cut lies against what it machines (mitcad#2131).
        let framed = self.with_machined_frames(def, None);
        let def = framed.as_ref();
        // A rigid group holds its members where they are (mitcad#2946).
        let grouped = self.with_group_placements(def, None);
        let def = grouped.as_ref();
        // A new component of a component that takes none goes beside it
        // (mitcad#292).
        let beside = self.component_parent_beside(component);
        // An Envelope's body takes its source's appearance (mitcad#1271).
        let appearance = self.made_appearance(def, component);
        // Setback Corners the geometry refuses refuse the command
        // (mitcad#4000).
        let checked = setback_refusal::lists_setbacks(def);
        let added_uid = std::cell::Cell::new(None);
        self.apply_checked(
            |state| {
                let added = state.add_feature_in(def, name, component)?;
                state.place_made_beside(added.uid, &[], beside);
                state.take_appearance(added.uid, appearance.as_deref());
                added_uid.set(Some(added.uid));
                Ok((format!("Add {}", added.name), added))
            },
            |state, result| match added_uid.get() {
                Some(uid) if checked => setback_refusal::refuse_failed_setbacks(state, result, uid),
                _ => Ok(()),
            },
        )
    }

    /// Adds two features to a component (the active one when None) in one
    /// undo step named `label`, computed once; the second's definition may
    /// name the first. When either is refused nothing of the pair stays and
    /// the undo and redo steps stay as they were (mitcad#758). Made for
    /// gear pairs and belt drives: only the first's profiles are checked.
    pub fn add_feature_pair(
        &mut self,
        label: &str,
        first: &FeatureDef<ValueInput>,
        second: impl FnOnce(FeatureUid) -> FeatureDef<ValueInput>,
        names: [Option<&str>; 2],
        component: Option<ComponentUid>,
    ) -> Result<(Added, Added), ModelError> {
        let component = component.unwrap_or(self.state.assembly.active);
        self.state.editable(component)?;
        self.check_profiles(first)?;
        let beside = self.component_parent_beside(component);
        self.apply(|state| {
            let a = state.add_feature_in(first, names[0], component)?;
            state.place_made_beside(a.uid, &[], beside);
            let b = state.add_feature_in(&second(a.uid), names[1], component)?;
            state.place_made_beside(b.uid, &[], beside);
            Ok((label.to_owned(), (a, b)))
        })
    }

    /// Replaces a feature's definition; the features after it recompute.
    /// Returns the parameters it created.
    pub fn edit_feature(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<Vec<String>, ModelError> {
        self.edit_feature_keeping(uid, def)
            .map(|(created, _)| created)
    }

    /// [`Document::edit_feature`], also returning the slots' own parameters
    /// it kept as user parameters because their new values use them
    /// (mitcad#1536), in the same undo step.
    pub fn edit_feature_keeping(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<(Vec<String>, Vec<KeptSlotParameter>), ModelError> {
        self.edit_feature_naming(uid, def, false, None)
    }

    /// [`Document::edit_feature_keeping`]; with `follow_kind`, a Joint or a
    /// Motion Link whose type the edit changes is renamed after its new
    /// type while its name is automatic, in the same undo step
    /// (mitcad#5485, `kind_names.rs`). With `name` the feature takes that
    /// name in the same undo step (mitcad#6699), whatever its type's name;
    /// an empty one refuses the edit, as [`Document::rename_feature`] does.
    pub fn edit_feature_naming(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
        follow_kind: bool,
        name: Option<&str>,
    ) -> Result<(Vec<String>, Vec<KeptSlotParameter>), ModelError> {
        if let Some(entry) = self.state.entry(uid) {
            self.state.editable(entry.component)?;
        }
        if let Some(name) = name {
            self.state.check_feature_name(name)?;
        }
        // The type's word before the edit (mitcad#5485).
        let kind_before = self
            .state
            .entry(uid)
            .and_then(|entry| kind_names::kind_word(&entry.def));
        self.check_profiles(def)?;
        let (made, beside) = self.made_and_beside(uid);
        // Which areas make a body or a component of each (mitcad#7513).
        let active = self.state.assembly.active;
        let numbered = self.with_area_numbers(def, Some(uid), active);
        let def = numbered.as_ref();
        // Where an assembly cut lies against what it machines (mitcad#2131).
        let framed = self.with_machined_frames(def, Some(uid));
        let def = framed.as_ref();
        // A rigid group holds its members where they are (mitcad#2946).
        let grouped = self.with_group_placements(def, Some(uid));
        let def = grouped.as_ref();
        // What works only on its geometry when the operation changes
        // (mitcad#2185).
        let follow = self.operation_follow(uid, def);
        // Setback Corners the geometry refuses refuse the edit
        // (mitcad#4000).
        let checked = setback_refusal::lists_setbacks(def);
        self.apply_checked(
            |state| {
                let edited = state.edit_feature_following(uid, def, follow.as_ref())?;
                state.place_made_beside(uid, &made, beside);
                if let Some(name) = name {
                    let position = state.require(uid)?;
                    Arc::make_mut(&mut state.features[position]).name = name.to_owned();
                } else if follow_kind {
                    state.follow_kind_name(uid, kind_before);
                }
                let name = state.entry(uid).expect("edited").name.clone();
                Ok((format!("Edit {name}"), edited))
            },
            |state, result| {
                if checked {
                    setback_refusal::refuse_failed_setbacks(state, result, uid)
                } else {
                    Ok(())
                }
            },
        )
    }

    /// Deletes a feature and the parameters it owned. Features that use it
    /// make the command fail, unless `with_dependents` deletes them too.
    /// Returns the deleted features in timeline order.
    ///
    /// A Panelize takes the sheet rules of its Sheet Parts with it unless
    /// another feature uses them (mitcad#3471,
    /// `DocState::panel_rules_going`), in the same undo step.
    ///
    /// A joint that goes as a dependent (one on a face, an edge or a frame
    /// of what goes) leaves what it placed where it is (mitcad#1820), with
    /// what other joints and rigid groups join to it (mitcad#7950), as
    /// `build_remove` and `delete_occurrence` do (mitcad#1811); a free part
    /// of a flexible occurrence it placed stays as that occurrence's own
    /// placement of it (mitcad#2017, [`Document::held_free_parts`]). A
    /// joint deleted itself lets its parts go back where they were placed
    /// (a free part where a drag left it, else where its component places
    /// it).
    pub fn delete_feature(
        &mut self,
        uid: FeatureUid,
        with_dependents: bool,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        if let Some(entry) = self.state.entry(uid) {
            self.state.editable(entry.component)?;
        }
        // Where what the joints place is now.
        let held = if with_dependents {
            self.held_sides()
        } else {
            HeldSides::default()
        };
        self.apply_deletion(|state| {
            let position = state.require(uid)?;
            let name = state.features[position].name.clone();
            let dependents = state.dependents(&BTreeSet::from([uid]));
            if !dependents.is_empty() && !with_dependents {
                return Err(ModelError::Dependents {
                    feature: name,
                    dependents: state.names_of(&dependents),
                });
            }
            let mut removed: BTreeSet<FeatureUid> =
                dependents.iter().copied().chain([uid]).collect();
            // A Panelize's sheet rules go with it (mitcad#3471).
            removed.extend(state.panel_rules_going(&removed));
            let order = state.remove_features(&removed);
            // What the joints that went with it placed stays where it is
            // (mitcad#1820), with what is joined to it (mitcad#7950).
            state.hold_sides(order.iter().copied(), &BTreeSet::from([uid]), &held);
            // What the deleted features made is no longer left alone
            // (mitcad#1236).
            state.drop_gone_exclusions();
            Ok((format!("Delete {name}"), order))
        })
    }

    /// Suppressed features are skipped by recompute. A condition the
    /// suppression followed (mitcad#800) is removed in the same undo step.
    pub fn set_suppressed(&mut self, uid: FeatureUid, suppressed: bool) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        if self.state.features[position].suppressed == suppressed
            && !self.state.bindings.suppressed_when.contains_key(&uid)
        {
            return Ok(());
        }
        self.apply(|state| {
            state.bindings.suppressed_when.remove(&uid);
            let entry = Arc::make_mut(&mut state.features[position]);
            entry.suppressed = suppressed;
            let verb = if suppressed { "Suppress" } else { "Unsuppress" };
            Ok((format!("{verb} {}", entry.name), ()))
        })
    }

    /// Suppresses or unsuppresses several features in one undo step and
    /// one recompute (mitcad#4532: the import's runs of items suppressed in
    /// the file, changed one at a time, recomputed every feature after each
    /// of them again). A condition a feature's suppression followed is
    /// removed, as [`Document::set_suppressed`] does. Nothing changes, and
    /// no undo step is added, where every feature already is so.
    pub fn set_suppressed_many(
        &mut self,
        uids: &[FeatureUid],
        suppressed: bool,
    ) -> Result<(), ModelError> {
        let mut positions = Vec::with_capacity(uids.len());
        for uid in uids {
            positions.push((*uid, self.state.require(*uid)?));
        }
        let changes = positions.iter().any(|(uid, position)| {
            self.state.features[*position].suppressed != suppressed
                || self.state.bindings.suppressed_when.contains_key(uid)
        });
        if !changes {
            return Ok(());
        }
        let verb = if suppressed { "Suppress" } else { "Unsuppress" };
        let label = match positions[..] {
            [(_, position)] => format!("{verb} {}", self.state.features[position].name),
            _ => format!("{verb} {} features", positions.len()),
        };
        self.apply(|state| {
            for (uid, position) in &positions {
                state.bindings.suppressed_when.remove(uid);
                Arc::make_mut(&mut state.features[*position]).suppressed = suppressed;
            }
            Ok((label, ()))
        })
    }

    /// Suppresses a feature and every active feature that refers to it,
    /// directly or through others (the `dependents` query's list), in one
    /// undo step (mitcad#2314). A dependent whose suppression follows a
    /// condition is left to it; the feature's own condition is removed, as
    /// [`Document::set_suppressed`] does. Returns the features whose
    /// suppression changed, in timeline order (empty: nothing changed).
    pub fn suppress_with_dependents(
        &mut self,
        uid: FeatureUid,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let position = self.state.require(uid)?;
        let own = &self.state.features[position];
        let bound = &self.state.bindings.suppressed_when;
        let own_changes = !own.suppressed || bound.contains_key(&uid);
        let changed: Vec<FeatureUid> = own_changes
            .then_some(uid)
            .into_iter()
            .chain(
                self.state
                    .dependents(&BTreeSet::from([uid]))
                    .into_iter()
                    .filter(|d| {
                        !bound.contains_key(d)
                            && self.state.entry(*d).is_some_and(|entry| !entry.suppressed)
                    }),
            )
            .collect();
        if changed.is_empty() {
            return Ok(changed);
        }
        let name = own.name.clone();
        self.apply(|state| {
            state.bindings.suppressed_when.remove(&uid);
            for feature in &changed {
                let at = state.require(*feature)?;
                Arc::make_mut(&mut state.features[at]).suppressed = true;
            }
            let label = if changed.as_slice() == [uid] {
                format!("Suppress {name}")
            } else {
                format!("Suppress {name} and the features that use it")
            };
            Ok((label, changed.clone()))
        })
    }

    /// Moves a feature to a new timeline index. Every feature must still
    /// come after the features it refers to.
    pub fn move_feature(&mut self, uid: FeatureUid, index: usize) -> Result<(), ModelError> {
        self.apply(|state| {
            let moved = state.moved(uid, index)?;
            let name = state.entry(uid).expect("moved").name.clone();
            *state = moved;
            Ok((format!("Move {name}"), ()))
        })
    }

    /// Moves the timeline marker: features from `position` on are rolled
    /// back. `position` is the number of features before the marker.
    pub fn set_marker(&mut self, position: usize) -> Result<(), ModelError> {
        if position > self.state.features.len() {
            return Err(invalid(format!(
                "marker position {position} is past the end of the timeline ({})",
                self.state.features.len()
            )));
        }
        if position == self.state.marker {
            return Ok(());
        }
        // After the entries there, or on the side an edit rolled it back
        // from (mitcad#6671).
        let left = self.state.marker_side();
        let held = self.marker_side.clone();
        self.apply(|state| {
            state.put_marker(position, None, held.as_ref());
            Ok(("Move Timeline Marker".to_owned(), ()))
        })?;
        self.keep_marker_side(left);
        Ok(())
    }

    /// Moves the marker for a command's preview without adding a history
    /// step, clearing redo or changing the saved revision. The caller must
    /// restore the original marker before committing or saving a command.
    /// A cancelled computation leaves the state and its results unchanged.
    pub fn set_temporary_marker(&mut self, position: usize) -> Result<(), ModelError> {
        if position > self.state.features.len() {
            return Err(invalid(format!(
                "marker position {position} is past the end of the timeline ({})",
                self.state.features.len()
            )));
        }
        if position == self.state.marker {
            return Ok(());
        }
        let mut next = self.state.clone();
        // While what moves the bodies is still before the marker.
        self.settle_body_directions(&mut next);
        let left = next.marker_side();
        next.put_marker(position, None, self.marker_side.as_ref());
        let result = self.compute_after(&next)?;
        next.follow_set_body_transfers(Some((&self.state, &self.result)), &result);
        self.state = next;
        self.keep_marker_side(left);
        self.clear_preview();
        self.set_result(result);
        Ok(())
    }

    pub fn rename_feature(&mut self, uid: FeatureUid, name: &str) -> Result<(), ModelError> {
        self.apply(|state| {
            let position = state.require(uid)?;
            state.check_feature_name(name)?;
            // One of a linked design keeps it when the design is read again
            // (mitcad#7367).
            state.keep_own_feature_name(uid, name);
            let entry = Arc::make_mut(&mut state.features[position]);
            let label = format!("Rename {} to {name}", entry.name);
            entry.name = name.to_owned();
            Ok((label, ()))
        })
    }

    pub fn rename_body(&mut self, uid: BodyUid, name: &str) -> Result<(), ModelError> {
        let names = display_names(&self.state, &self.result);
        let owners = self.result.owners.clone();
        self.apply(|state| {
            if state.position(uid.feature).is_none() {
                return Err(invalid(format!("body {uid} does not exist")));
            }
            if name.trim().is_empty() {
                return Err(invalid("the body name is empty"));
            }
            // Unique within its component (mitcad#1802: the bodies of
            // different components may share a name, as an imported
            // design's do).
            let component = owners.get(&uid);
            if names
                .iter()
                .any(|(other, n)| n == name && *other != uid && owners.get(other) == component)
            {
                return Err(invalid(format!("a body is already named {name}")));
            }
            state.body_names.insert(uid, name.to_owned());
            // A literal name takes a formula's place (mitcad#3861).
            state.name_formulas.bodies.remove(&uid);
            Ok((format!("Rename Body to {name}"), ()))
        })
    }

    /// Adds a user parameter with a value in millimetres.
    pub fn add_parameter(
        &mut self,
        name: &str,
        value: f64,
        comment: &str,
    ) -> Result<(), ModelError> {
        if !value.is_finite() {
            return Err(ParameterError::NotFinite {
                name: name.to_owned(),
                value,
            }
            .into());
        }
        let unit = Unit::of_length(self.state.parameters.context().default_length_unit);
        self.add_parameter_expression(name, &value_to_expression(value, unit), Some(unit), comment)
    }

    /// Adds a user parameter with an expression, such as `d1 * 2 + 5 mm`.
    /// Without a unit, it gets one for the expression's value: the
    /// document's length unit, degrees, none, or `Text` for a text
    /// (`'6qt'`, mitcad#664).
    pub fn add_parameter_expression(
        &mut self,
        name: &str,
        expression: &str,
        unit: Option<Unit>,
        comment: &str,
    ) -> Result<(), ModelError> {
        self.add_parameter_with_limits(name, expression, unit, comment, ParamLimits::default())
    }

    /// [`Document::add_parameter_expression`] with limits (mitcad#665):
    /// the parameter's value is its expression's result clamped to them,
    /// or, strict, refused outside them.
    pub fn add_parameter_with_limits(
        &mut self,
        name: &str,
        expression: &str,
        unit: Option<Unit>,
        comment: &str,
        limits: ParamLimits,
    ) -> Result<(), ModelError> {
        self.add_parameter_in_group(name, expression, unit, comment, limits, "")
    }

    /// [`Document::add_parameter_with_limits`] into a parameter group
    /// (mitcad#2180), made with its parents when it does not exist; `""`
    /// for none. One undo step.
    pub fn add_parameter_in_group(
        &mut self,
        name: &str,
        expression: &str,
        unit: Option<Unit>,
        comment: &str,
        limits: ParamLimits,
        group: &str,
    ) -> Result<(), ModelError> {
        let group = crate::parameter_groups::group_path(group).map_err(invalid)?;
        self.apply(|state| {
            let unit = match unit {
                Some(unit) => unit,
                // A text expression makes a text parameter (mitcad#664).
                None if mitcad_model_base::internal::parameters::expression_is_text(
                    &state.parameters,
                    expression,
                ) =>
                {
                    Unit::TEXT
                }
                None => {
                    let dims = expression_dims(&state.parameters, expression)?;
                    unit_for(dims, &state.parameters.context())
                        .ok_or_else(|| invalid(format!("“{expression}” has no unit; give one")))?
                }
            };
            let spec = ParamSpec::user(name, expression, unit)
                .with_comment(comment)
                .with_limits(limits);
            let id = state.parameters.add(spec, None)?;
            state.parameter_groups.set(id, &group);
            Ok((format!("Add Parameter {name}"), ()))
        })
    }

    #[doc(hidden)]
    pub fn param_id(&self, name: &str) -> Result<ParamId, ModelError> {
        Ok(self
            .state
            .parameters
            .find(name)
            .ok_or_else(|| ParameterError::Unknown(name.to_owned()))?)
    }

    /// Sets a parameter to a value in millimetres or radians, written in
    /// its unit; the features that use it recompute. An unchanged value is
    /// no command at all.
    pub fn set_parameter(&mut self, name: &str, value: f64) -> Result<(), ModelError> {
        self.set_parameter_value(name, value)?;
        Ok(())
    }

    /// Like [`Document::set_parameter`]; returns the parameters whose
    /// values changed, taken from the table's change set so that the text
    /// parameters that use it are among them (mitcad#758).
    pub fn set_parameter_value(
        &mut self,
        name: &str,
        value: f64,
    ) -> Result<Vec<String>, ModelError> {
        let id = self.param_id(name)?;
        // A limited value is the same only when its result was too.
        let unchanged = self
            .state
            .parameters
            .get(id)
            .is_some_and(|p| p.value() == value && p.unclamped() == value);
        if unchanged {
            return Ok(Vec::new());
        }
        self.apply(|state| {
            let changed = state.parameters.set_value(id, value)?;
            let names = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            Ok((format!("Change {name}"), names))
        })
    }

    /// Changes a parameter's expression (and its unit, if given). Returns
    /// the parameters whose values changed; when none did, only the patterns
    /// whose copies' values it works out are made again (mitcad#6729). The
    /// same expression is no command at all.
    pub fn set_parameter_expression(
        &mut self,
        name: &str,
        expression: &str,
        unit: Option<Unit>,
    ) -> Result<Vec<String>, ModelError> {
        let id = self.param_id(name)?;
        let param = self.state.parameters.get(id).expect("found");
        let unit = unit.unwrap_or(param.unit());
        // Kept with decimal points: `1,5` is the same as `1.5`.
        if param.expression() == with_decimal_points(expression) && param.unit() == unit {
            return Ok(Vec::new());
        }
        if unit != param.unit() {
            self.state.check_unit_change(id, unit)?;
        }
        let changed = self.apply_with(|state| {
            let changed = state.parameters.update(id, expression, unit)?;
            let names = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            let recompute = !changed.is_empty();
            Ok((format!("Change {name}"), names, recompute))
        })?;
        Ok(changed)
    }

    /// Changes a parameter's limits (mitcad#665) and, when given, its
    /// expression and unit in the same undo step, so a new expression is
    /// checked against the new limits. Returns the parameters whose values
    /// changed in the design; when none did, only features that use a saved
    /// Position in which one does are made again (mitcad#6732), as after
    /// [`Document::set_parameter_expression`]. The same limits and
    /// expression are no command at all.
    pub fn set_parameter_limits(
        &mut self,
        name: &str,
        limits: ParamLimits,
        expression: Option<&str>,
        unit: Option<Unit>,
    ) -> Result<Vec<String>, ModelError> {
        let id = self.param_id(name)?;
        let param = self.state.parameters.get(id).expect("found");
        let unit = unit.unwrap_or(param.unit());
        let expression = expression.map_or_else(
            || param.expression().to_owned(),
            |e| with_decimal_points(e).into_owned(),
        );
        if param.limits() == &limits && param.expression() == expression && param.unit() == unit {
            return Ok(Vec::new());
        }
        if unit != param.unit() {
            self.state.check_unit_change(id, unit)?;
        }
        let label = if param.limits() == &limits {
            format!("Change {name}")
        } else {
            format!("Change Limits of {name}")
        };
        self.apply_with(|state| {
            let changed = state
                .parameters
                .redefine(id, &expression, unit, Some(limits))?;
            let names = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            let recompute = !changed.is_empty();
            Ok((label, names, recompute))
        })
    }

    pub fn set_parameter_comment(&mut self, name: &str, comment: &str) -> Result<(), ModelError> {
        let id = self.param_id(name)?;
        self.apply_with(|state| {
            state.parameters.set_comment(id, comment)?;
            Ok((format!("Change Comment of {name}"), (), false))
        })
    }

    /// Renames a parameter; expressions that use it are rewritten and
    /// features follow it (they refer to it by id).
    pub fn rename_parameter(&mut self, name: &str, new_name: &str) -> Result<(), ModelError> {
        let id = self.param_id(name)?;
        self.apply_with(|state| {
            // Configurations follow in `apply_inner`.
            state.parameters.rename(id, new_name)?;
            Ok((format!("Rename {name} to {new_name}"), (), false))
        })
    }

    /// Gives a parameter its automatic name back (mitcad#1577): the next
    /// free `d<n>`, as a new dimension parameter gets one, renamed as
    /// [`Document::rename_parameter`] renames (the expressions that use it
    /// are rewritten, configurations, bindings and comments follow, and
    /// features refer to it by id). A name that is automatic already
    /// (`d3`) stays as it is, with no undo step; a user parameter has no
    /// automatic name and is refused. Returns the name it has now and the
    /// parameters whose expressions or limits were rewritten.
    pub fn remove_parameter_name(
        &mut self,
        name: &str,
    ) -> Result<(String, Vec<String>), ModelError> {
        let id = self.param_id(name)?;
        let user = self
            .state
            .parameters
            .get(id)
            .is_some_and(|p| p.kind() == crate::expr::ParamKind::User);
        if user {
            return Err(invalid(format!(
                "{name} is a user parameter: only the parameter of a dimension or a \
                 feature has an automatic name (rename it instead)"
            )));
        }
        if self.state.parameters.is_linked(id) {
            return Err(ParameterError::Linked(name.to_owned()).into());
        }
        if is_automatic_name(name) {
            return Ok((name.to_owned(), Vec::new()));
        }
        let automatic = self.state.parameters.table().unused_name("d");
        self.apply_with(|state| {
            let rewritten = state.parameters.rename(id, &automatic)?;
            let names = rewritten
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            Ok((
                format!("Remove Name {name}"),
                (automatic.clone(), names),
                false,
            ))
        })
    }

    /// Makes user parameters model parameters of a feature, which then owns
    /// them as if it had made them (an importer recreates the file's model
    /// parameters by name before the feature that owns them). Names that
    /// do not exist or already have an owner are left alone; returns the
    /// names adopted. No recompute: values do not change.
    pub fn adopt_parameters(
        &mut self,
        owner: FeatureUid,
        names: &[String],
    ) -> Result<Vec<String>, ModelError> {
        let feature = self.state.require(owner)?;
        let ids: Vec<ParamId> = names
            .iter()
            .filter_map(|name| self.state.parameters.find(name))
            .filter(|id| self.state.parameters.owner(*id).is_none())
            .filter(|id| !self.state.parameters.is_linked(*id))
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let label = format!("Adopt Parameters to {}", self.state.features[feature].name);
        self.apply_with(|state| {
            for id in &ids {
                state.parameters.set_owner(*id, Some(owner));
            }
            let names = ids.iter().map(|id| state.parameters.name(*id)).collect();
            Ok((label, names, false))
        })
    }

    /// Deletes a parameter that no feature and no other parameter uses.
    pub fn delete_parameter(&mut self, name: &str) -> Result<(), ModelError> {
        let id = self.param_id(name)?;
        // A linked skeleton's goes with it, or when the skeleton drops it
        // (mitcad#6566).
        if self.state.parameters.is_linked(id) {
            return Err(ParameterError::Linked(name.to_owned()).into());
        }
        self.apply_with(|state| {
            let mut users = state.param_users(id);
            // The rules that use it (mitcad#799); an option and a row's
            // parameter are refused by the table's check ("configurations:
            // ... does not exist").
            users.extend(
                state
                    .configurations
                    .rules_using(name)
                    .into_iter()
                    .map(|rule| format!("the rule {rule}")),
            );
            if !users.is_empty() {
                return Err(ParameterError::InUse {
                    name: name.to_owned(),
                    users,
                }
                .into());
            }
            state.parameters.remove(id)?;
            state.parameter_forms.remove(&id);
            Ok((format!("Delete Parameter {name}"), (), false))
        })
    }

    /// Changes the document's default length unit; bare numbers in
    /// expressions are read in it (the document units). With the sketch
    /// lengths' decimal places too:
    /// [`Document::set_units_and_sketch_decimals`] (mitcad#3401).
    pub fn set_units(&mut self, length: LengthUnit) -> Result<Vec<String>, ModelError> {
        self.set_units_and_sketch_decimals(length, &[])
    }

    /// Starts an empty sketch at the marker.
    pub fn add_sketch(&mut self, plane: SketchPlane) -> Result<Added, ModelError> {
        let def = FeatureDef::Sketch(SketchDef::new(plane));
        self.add_feature(&def, None)
    }

    /// Edits a sketch (see [`SketchEdit`]): `edit` changes a copy of its
    /// definition; the sketch is then solved from the edited positions and
    /// the solution stored. `what` names the undo step (`Add Line` gives
    /// `Add Line to Sketch1`). A sketch that no longer solves rejects the
    /// edit.
    pub fn edit_sketch<T>(
        &mut self,
        sketch: FeatureUid,
        what: &str,
        edit: impl FnOnce(&mut SketchEdit<'_>) -> Result<T, String>,
    ) -> Result<(T, EditReport), ModelError> {
        self.edit_sketch_or_check(sketch, what, false, edit)
    }

    /// Runs `edit` as [`Document::edit_sketch`] would, on a copy of the
    /// document's state that is then dropped (mitcad#2184): the edit's
    /// value when the sketch would take it, else the same refusal. Nothing
    /// changes: not the design, its undo history or its results. A sketch
    /// tool asks with it which of two constraints it can add
    /// (`sketch.add_constraint` with `check`).
    pub fn check_sketch_edit<T>(
        &mut self,
        sketch: FeatureUid,
        what: &str,
        edit: impl FnOnce(&mut SketchEdit<'_>) -> Result<T, String>,
    ) -> Result<T, ModelError> {
        self.edit_sketch_or_check(sketch, what, true, edit)
            .map(|(value, _)| value)
    }

    /// [`Document::edit_sketch`], or with `check` its
    /// [`Document::check_sketch_edit`].
    fn edit_sketch_or_check<T>(
        &mut self,
        sketch: FeatureUid,
        what: &str,
        check: bool,
        edit: impl FnOnce(&mut SketchEdit<'_>) -> Result<T, String>,
    ) -> Result<(T, EditReport), ModelError> {
        // A drawing sketch edited with the design sketch's commands
        // (mitcad#5837, `document/sketch_redirect.rs`).
        if self.is_redirected_sketch(sketch) {
            return self.redirected_sketch_edit(sketch, what, check, edit);
        }
        if let Some(entry) = self.state.entry(sketch) {
            self.state.editable(entry.component)?;
        }
        // Edits start from the sketch as it evaluated: linked projections
        // where their sources are now (mitcad#40).
        let moved = self.sketch_output(sketch).map(|o| o.moved.clone());
        let offset_point_aliases = self
            .sketch_output(sketch)
            .map(|o| o.offset_point_aliases.clone())
            .unwrap_or_default();
        // And its offsets made again for what vanishes at their distances
        // now (mitcad#1234), its airfoils and equation curves as their
        // values draw them now (mitcad#6184, mitcad#6210).
        let retrimmed = self.sketch_output(sketch).and_then(|o| o.retrimmed.clone());
        // Where it lies, for the places of its refusals (mitcad#3907).
        let space = self
            .sketch_output(sketch)
            .map(|o| (o.frame, o.developed.clone()));
        // What the edit makes is a step of the running command's kind
        // (mitcad#1750, [`Document::set_sketch_step_kind`]).
        let step_kind = self.sketch_step_kind.clone();
        let step_changes = self.sketch_step_changes.clone();
        // The solve the edit finishes with, which its recompute takes
        // (mitcad#6627).
        let finished = crate::recompute::EditSolve::default();
        let change = |state: &mut DocState| -> Result<(String, (T, EditReport)), ModelError> {
            let position = state.require(sketch)?;
            let entry = state.features[position].clone();
            let FeatureDef::Sketch(def) = &entry.def else {
                // A 3D sketch's own commands take its points with three
                // coordinates (mitcad#1522): none of the planar ones edits
                // it, so none can drop its z or its references.
                if matches!(entry.def, FeatureDef::SpatialSketch(_)) {
                    // The name for a person, the uid for agents
                    // (mitcad#1644).
                    return Err(invalid(crate::notice::said(
                        format!("{} is a 3D sketch, which this does not take", entry.name),
                        format!(
                            "{} ({sketch}) is a 3D sketch: the sketch3d.* commands edit it",
                            entry.name
                        ),
                    )));
                }
                return Err(invalid(format!(
                    "{} ({sketch}) is not a sketch",
                    entry.name
                )));
            };
            let def = match retrimmed.filter(|r| r.from == *def) {
                Some(retrimmed) => retrimmed.def.clone(),
                None => moved
                    .and_then(|m| crate::sketch::project::with_moved(def, &m))
                    .unwrap_or_else(|| def.clone()),
            };
            let before = crate::sketch::steps::Items::of(&def);
            let (value, def, report) = {
                let mut editor = SketchEdit::new(def, &mut state.parameters, sketch, &entry.name);
                editor.set_offset_point_aliases(offset_point_aliases);
                if let Some((frame, developed)) = space {
                    editor.set_space(frame, developed);
                }
                let value = edit(&mut editor).map_err(invalid)?;
                let (mut def, mut report, solve) = editor.finish_with_solve().map_err(invalid)?;
                if let Some(solve) = solve {
                    let _ = finished.set((sketch, *solve));
                }
                // The steps kept to the items there are, and what it made
                // recorded as one (mitcad#1750).
                report.step = crate::sketch::steps::record(
                    &mut def,
                    &before,
                    step_kind.as_deref(),
                    &step_changes,
                );
                (value, def, report)
            };
            let edited = FeatureEntry {
                def: FeatureDef::Sketch(def),
                ..(*entry).clone()
            };
            state
                .check_feature(position, &edited)
                .map_err(ModelError::Invalid)?;
            state.features[position] = Arc::new(edited);
            for later in position + 1..state.features.len() {
                let entry = state.features[later].clone();
                state
                    .check_feature(later, &entry)
                    .map_err(|e| invalid(format!("{} would no longer work: {e}", entry.name)))?;
            }
            state.release_params(sketch);
            let label = if what.contains("{sketch}") {
                what.replace("{sketch}", &entry.name)
            } else {
                format!("{what} in {}", entry.name)
            };
            Ok((label, (value, report)))
        };
        if check {
            // The same edit on a copy, dropped: no undo step, no
            // recompute, no recorded step (mitcad#2184).
            let mut copy = self.state.clone();
            return change(&mut copy).map(|(_, value)| value);
        }
        self.cache.edit_solve = Some(finished.clone());
        let result = self.apply(change);
        self.cache.edit_solve = None;
        if let Ok((_, report)) = &result
            && let Some(step) = report.step
        {
            self.recorded_sketch_step = Some((sketch, step));
        }
        result
    }

    /// The kind of step the sketch edits of the running command record
    /// (mitcad#1750, `sketch/steps.rs`): the api sets it to the command's
    /// name (`rectangle` for `sketch.rectangle`) while a `sketch.*` command
    /// runs, and clears it after. Without one an edit records no step (an
    /// import, an internal edit): its items are listed one by one. Setting
    /// it forgets the step recorded last.
    pub fn set_sketch_step_kind(&mut self, kind: Option<String>) {
        self.sketch_step_kind = kind;
        self.recorded_sketch_step = None;
        self.sketch_step_changes.clear();
    }

    /// The curves the running command changes that other steps made (a
    /// trim's or an extension's curve, mitcad#1750): its step names them as
    /// changed, also when it makes nothing. Set after
    /// [`Self::set_sketch_step_kind`], which clears them.
    pub fn set_sketch_step_changes(&mut self, curves: Vec<EntityUid>) {
        self.sketch_step_changes = curves;
    }

    /// The sketch and id of the step the last sketch edit since
    /// [`Self::set_sketch_step_kind`] recorded.
    pub fn recorded_sketch_step(&self) -> Option<(FeatureUid, u32)> {
        self.recorded_sketch_step
    }

    /// Makes the sketch steps recorded after the undo step `depth` one step
    /// per sketch (mitcad#1750, [`crate::sketch::steps::merge_new`]): what
    /// [`Self::merge_undo`] makes one undo step was made in one go. Only
    /// the steps change, which are no part of what the sketch evaluates
    /// to: nothing is evaluated again.
    fn merge_sketch_steps(&mut self, depth: usize) {
        let Some(before) = self.undo.get(depth).map(|step| &step.state) else {
            return;
        };
        let mut merged: Vec<(usize, FeatureEntry)> = Vec::new();
        for (position, entry) in self.state.features.iter().enumerate() {
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            if def.steps.is_empty() {
                continue;
            }
            let kept = match before.entry(entry.uid).map(|e| &e.def) {
                Some(FeatureDef::Sketch(old)) => old.steps.ids(),
                _ => Default::default(),
            };
            let mut def = def.clone();
            if crate::sketch::steps::merge_new(&mut def, &kept) {
                merged.push((
                    position,
                    FeatureEntry {
                        def: FeatureDef::Sketch(def),
                        ..(**entry).clone()
                    },
                ));
            }
        }
        for (position, entry) in merged {
            self.state.features[position] = Arc::new(entry);
        }
    }

    /// The bodies before a timeline position, from the last recompute.
    fn bodies_before(&self, position: usize) -> BTreeMap<BodyUid, K::Shape> {
        let mut bodies = BTreeMap::new();
        for result in self.result.results.iter().take(position) {
            let Some(output) = &result.output else {
                continue;
            };
            for change in &output.changes {
                match change {
                    crate::recompute::Change::Set(uid, shape) => {
                        bodies.insert(*uid, shape.value.clone());
                    }
                    crate::recompute::Change::Remove(uid) => {
                        bodies.remove(uid);
                    }
                }
            }
        }
        bodies
    }

    /// A body as it was before the feature `uid` (its input), from the
    /// last recompute; none when the body was not there yet.
    pub fn body_before(&self, uid: FeatureUid, body: BodyUid) -> Option<&K::Shape> {
        self.result.body_before(self.state.position(uid)?, body)
    }

    /// The cylinder of a tapped hole's wall on a body whose modelled thread
    /// has its crest off it (leaving no piece of it, or only pieces outside
    /// the thread's part), or whose thread has an undercut's recess
    /// (mitcad#3137) or is a cosmetic tapering one (its cone, mitcad#5137),
    /// as the hole measured it before the thread (mitcad#436, mitcad#628),
    /// with the end of its axis the hole starts at; none for any other
    /// wall.
    pub fn threaded_wall(
        &self,
        uid: FeatureUid,
        body: BodyUid,
        wall: &crate::topo::FaceName,
    ) -> Option<&crate::features::hole::ThreadedWall> {
        let output = self.feature_result(uid)?.output.as_deref()?;
        output
            .threaded_walls
            .iter()
            .find(|w| w.body == body && &w.wall == wall)
    }

    /// What a feature picked, where it was before it (a Fillet's or a
    /// Chamfer's edges as polylines in its component's coordinates,
    /// mitcad#957), as its last build kept it: no geometry is computed
    /// here. None for a feature that kept none: not built (a document
    /// opened without building), failed, suppressed, rolled back, or of a
    /// kind without such inputs.
    pub fn feature_inputs(&self, uid: FeatureUid) -> Option<&crate::features::FeatureInputs> {
        let output = self.feature_result(uid)?.output.as_deref()?;
        if output.result.is_err() {
            return None;
        }
        output.inputs.as_ref()
    }

    /// Projects model geometry into a sketch (Project): the curves
    /// of an edge, a face's boundary or a vertex of the bodies before the
    /// sketch, as fixed reference entities. A linked projection follows
    /// its source when the model changes.
    pub fn project_into_sketch(
        &mut self,
        sketch: FeatureUid,
        source: &crate::topo::TopoName,
        body: Option<BodyUid>,
        linked: bool,
    ) -> Result<EditReport, ModelError> {
        self.project_from(sketch, source, body, linked, None, None, false)
    }

    /// [`Document::project_into_sketch`] of geometry picked where an
    /// occurrence path from the root (`occurrence`) places it, for the
    /// sketch's component seen at `context` (mitcad#100): geometry of
    /// another component is moved into the sketch's coordinates by the
    /// placements at the marker, and a linked projection keeps the
    /// [`crate::links::OccurrenceLink`] to follow it. With `construction`
    /// (mitcad#2786) the new curves are construction geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn project_from(
        &mut self,
        sketch: FeatureUid,
        source: &crate::topo::TopoName,
        body: Option<BodyUid>,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        self.project_or_section(
            sketch,
            Some(source),
            body,
            linked,
            occurrence,
            context,
            false,
            false,
            construction,
        )
    }

    /// Projects the whole body `body` into `sketch` (Project of a body,
    /// mitcad#8213): the outline of all it covers seen along the sketch's
    /// normal, wherever the plane lies ([`Kernel::body_outline`]), closed
    /// loops with those round openings right through it. The other
    /// arguments as [`Document::project_from`]'s; linked, the outline
    /// follows the body and its placement.
    pub fn project_body(
        &mut self,
        sketch: FeatureUid,
        body: BodyUid,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        self.project_or_section(
            sketch,
            None,
            Some(body),
            linked,
            occurrence,
            context,
            false,
            false,
            construction,
        )
    }

    /// Section curves (mitcad#389): where the sketch's plane cuts a face
    /// (every face of a name without `#k`), as [`Document::project_from`]
    /// adds a projection; a linked section is recomputed from the body
    /// when the model changes ([`crate::sketch::Projection::section`]).
    /// Intersect (mitcad#736) also takes an edge, whose crossing points
    /// with the plane come in as points, and a whole body (`source` None,
    /// `body` given): the section of each face the plane cuts is a
    /// projection of its own, all in one edit. With `construction`
    /// (mitcad#2786) the new curves are construction geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn section_from(
        &mut self,
        sketch: FeatureUid,
        source: Option<&crate::topo::TopoName>,
        body: Option<BodyUid>,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        self.project_or_section(
            sketch,
            source,
            body,
            linked,
            occurrence,
            context,
            true,
            false,
            construction,
        )
    }

    /// Projects curves and points of another sketch into a sketch
    /// (mitcad#904): `entities` of the sketch `source` (lines, arcs,
    /// circles, ellipses, splines and points, construction and projected
    /// ones too), or every curve of it when None (a whole sketch picked).
    /// The source sketch comes before `sketch` in the timeline; a later one
    /// is refused, so no sketch follows one that follows it. Its geometry
    /// is projected along the sketch's normal as body edges are: an exact
    /// copy on the same plane, the same shapes on a parallel one, ellipses
    /// and shorter lines on an oblique one. Linked, each entity is a
    /// projection of its own ([`crate::sketch::SketchEntityRef`]) that
    /// follows it when the source sketch changes, and keeps its last
    /// geometry with a warning once the entity is gone; unlinked, they are
    /// fixed copies. Another component's sketch comes through the link of
    /// `occurrence` (seen at `context`), as its bodies' edges do. With
    /// `section` (mitcad#998), each entity gives the points where the
    /// sketch's plane crosses it instead
    /// ([`crate::sketch::project::plane_crossings`]); one the plane does not
    /// cross is refused. With `construction` (mitcad#2786) the new curves
    /// are construction geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn project_sketch_geometry(
        &mut self,
        sketch: FeatureUid,
        source: FeatureUid,
        entities: Option<&[crate::sketch::Ref]>,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        section: bool,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        use crate::sketch::project::SourceCurves;
        use crate::sketch::{ProjectionSource, SketchEntityRef};
        let source_name = match entities {
            Some([one]) => SketchEntityRef {
                sketch: source,
                entity: *one,
            }
            .to_string(),
            _ => source.to_string(),
        };
        let fail = |e: String| invalid(format!("projection of {source_name}: {e}"));
        let target = self.projection_target(sketch, occurrence, context, &fail)?;
        if source == sketch {
            return Err(fail(
                "a sketch does not project its own geometry; pick curves and points of \
                 another sketch"
                    .to_owned(),
            ));
        }
        let at = self.state.require(source)?;
        let entry = &self.state.features[at];
        let target_entry = &self.state.features[target.position];
        // A 3D sketch's points and curves are projected too (mitcad#1543).
        let spatial = matches!(entry.def, FeatureDef::SpatialSketch(_));
        if !matches!(entry.def, FeatureDef::Sketch(_)) && !spatial {
            return Err(fail(format!("{} ({source}) is not a sketch", entry.name)));
        }
        if at > target.position {
            return Err(fail(format!(
                "{} ({source}) comes after {} ({sketch}) in the timeline; only the curves and \
                 points of a sketch before it can be projected",
                entry.name, target_entry.name
            )));
        }
        let assembly = &self.state.assembly;
        if entry.component != target.from {
            return Err(fail(format!(
                "{} is a sketch of {}, not of {}; pick it where an occurrence of {} shows it",
                entry.name,
                assembly.name(entry.component),
                assembly.name(target.from),
                assembly.name(entry.component)
            )));
        }
        let unevaluated = || {
            fail(format!(
                "{} ({source}) does not evaluate; its geometry cannot be projected",
                entry.name
            ))
        };
        // The picked points and curves where the source sketch has them: a
        // planar sketch's solved ones, or a 3D sketch's (mitcad#1543).
        let picked = self
            .sketch_curves_to_project(source, entities)
            .ok_or_else(unevaluated)?;
        if picked.is_empty() {
            return Err(fail(format!("{} has no curves to project", entry.name)));
        }
        // A section's plane where the source sketch is: the sketch's moved
        // back by the link.
        let plane = section.then(|| {
            let normal = target.frame.normal();
            match &target.to_sketch {
                Some(t) => {
                    let back = crate::assembly::inverse(t);
                    (
                        back.apply_point(target.frame.origin),
                        back.apply_vector(normal),
                    )
                }
                None => (target.frame.origin, normal),
            }
        });
        let mut groups = Vec::with_capacity(picked.len());
        for (entity, curve) in picked {
            let curve = curve.ok_or_else(|| fail(format!("{} has no {entity}", entry.name)))?;
            let curves = match plane {
                Some((origin, normal)) => {
                    let crossings: Vec<crate::kernel::Curve3> =
                        crate::sketch::project::plane_crossings(&curve, origin, normal)
                            .into_iter()
                            .map(crate::kernel::Curve3::Point)
                            .collect();
                    if crossings.is_empty() && entities.is_some() {
                        return Err(fail(format!(
                            "the sketch's plane does not cross {entity} of {}",
                            entry.name
                        )));
                    }
                    crossings
                }
                None => vec![curve],
            };
            if curves.is_empty() {
                continue;
            }
            groups.push(SourceCurves {
                source: Some(ProjectionSource::Sketch(SketchEntityRef {
                    sketch: source,
                    entity,
                })),
                chain: Vec::new(),
                curves,
                outline: false,
            });
        }
        if groups.is_empty() {
            return Err(fail(format!(
                "the sketch's plane does not cross {}",
                entry.name
            )));
        }
        let ProjectionTarget {
            frame,
            link,
            to_sketch,
            moved,
            ..
        } = target;
        self.push_projections(
            sketch,
            &frame,
            groups,
            to_sketch.as_ref(),
            Projecting {
                body: None,
                link,
                linked,
                section,
                automatic: false,
                label: if section {
                    "Section Curves to {sketch}"
                } else {
                    "Project to {sketch}"
                },
                construction,
                moved,
            },
        )
    }

    /// The outline of the face a sketch was just made on, projected into
    /// it, linked, as [`Document::project_from`] projects the face, and
    /// marked as the sketch's automatic outline
    /// ([`crate::sketch::Projection::automatic`], mitcad#2197): its curves
    /// do not split an area the sketch's other curves close. What
    /// `sketch.create` with `project_face` does (mitcad#2051). With
    /// `construction` its curves are construction geometry, as
    /// `sketch.project` with `construction` makes them (mitcad#4700,
    /// `sketch.create`'s `project_face_construction`); its points stay
    /// points.
    pub fn project_face_outline(
        &mut self,
        sketch: FeatureUid,
        face: &crate::topo::FaceName,
        body: Option<BodyUid>,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        let source = crate::topo::TopoName::Face(face.clone());
        self.project_or_section(
            sketch,
            Some(&source),
            body,
            true,
            occurrence,
            context,
            false,
            true,
            construction,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn project_or_section(
        &mut self,
        sketch: FeatureUid,
        source: Option<&crate::topo::TopoName>,
        body: Option<BodyUid>,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        section: bool,
        automatic: bool,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        self.project_or_section_in(
            sketch,
            source,
            body,
            linked,
            occurrence,
            context,
            section,
            automatic,
            construction,
            None,
        )
    }

    /// [`Document::project_or_section`], with the source seen in the saved
    /// assembly Position `in_position` when given (mitcad#3395,
    /// `document/assembly_positions.rs`): both occurrences where the
    /// Position places them and the source's bodies as it makes them; the
    /// projection's link names the Position, so that it stays there.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn project_or_section_in(
        &mut self,
        sketch: FeatureUid,
        source: Option<&crate::topo::TopoName>,
        body: Option<BodyUid>,
        linked: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        section: bool,
        automatic: bool,
        construction: bool,
        in_position: Option<u32>,
    ) -> Result<EditReport, ModelError> {
        use crate::sketch::project::SourceCurves;
        use crate::topo::TopoName;
        let what = if section { "section" } else { "projection" };
        // What the messages call the source: a whole body by its uid.
        let source_name = match (source, body) {
            (Some(source), _) => source.to_string(),
            (None, Some(body)) => body.to_string(),
            _ => {
                return Err(invalid("a projection needs a source or a body"));
            }
        };
        let target = self.projection_target(sketch, occurrence, context, &|e| {
            invalid(format!("{what} of {source_name}: {e}"))
        })?;
        let ProjectionTarget {
            position,
            frame,
            from,
            link,
            to_sketch,
            moved,
        } = target;
        // A saved Position places both itself, whatever moves them later.
        let moved = moved && in_position.is_none();
        let (bodies, link, to_sketch) = match in_position {
            None => (self.bodies_before(position), link, to_sketch),
            // In a saved Position (mitcad#3395): where it places the
            // occurrences, the bodies as it makes them.
            Some(id) => {
                let link = link.ok_or_else(|| {
                    invalid(
                        "only geometry of another component can be seen in a saved position: \
                         pick it where its occurrence shows it",
                    )
                })?;
                let (bodies, to_sketch) = self.position_source(id, &link, sketch, from)?;
                let link = crate::links::OccurrenceLink {
                    position: Some(id),
                    ..link
                };
                (bodies, Some(link), Some(to_sketch))
            }
        };
        let assembly = &self.state.assembly;
        if let Some(b) = body
            && let Some(owner) = self.body_component(b)
            && owner != from
        {
            return Err(invalid(format!(
                "{what} of {source_name}: {b} is a body of {}, not of {}; pick it where an \
                 occurrence of {} shows it",
                assembly.name(owner),
                assembly.name(from),
                assembly.name(owner)
            )));
        }
        // A section's plane where the source is: the sketch's moved back
        // by the link.
        let plane = match (section, source) {
            (false, _) => None,
            (true, None | Some(TopoName::Face(_) | TopoName::Edge(_))) => {
                let plane = crate::datum::DatumPlane {
                    origin: frame.origin,
                    x_axis: frame.x_axis,
                    y_axis: frame.y_axis,
                };
                Some(match &to_sketch {
                    Some(t) => {
                        crate::sketch::project::section_plane(&crate::assembly::inverse(t), &plane)
                    }
                    None => plane,
                })
            }
            (true, Some(_)) => {
                return Err(invalid(format!(
                    "section of {source_name}: a section's source is a face, an edge or a body"
                )));
            }
        };
        let one = |curves: Vec<crate::kernel::Curve3>, outline: bool| {
            vec![SourceCurves {
                source: Some(source.cloned().map_or(
                    crate::sketch::ProjectionSource::Body,
                    crate::sketch::ProjectionSource::Topo,
                )),
                chain: Vec::new(),
                curves,
                outline,
            }]
        };
        // The sketch's normal where the source is: a face is projected as
        // it is seen along it, its outline (mitcad#1265).
        let direction = match &to_sketch {
            Some(t) => crate::assembly::inverse(t).apply_vector(frame.normal()),
            None => frame.normal(),
        };
        let error =
            |e: crate::kernel::KernelError| invalid(format!("{what} of {source_name}: {e}"));
        let mut groups: Vec<SourceCurves> = Vec::new();
        for (uid, shape) in &bodies {
            if body.is_some_and(|b| b != *uid)
                || self.body_component(*uid).is_some_and(|c| c != from)
            {
                continue;
            }
            groups = match (&plane, source) {
                // A whole body: each face's section (mitcad#736).
                (Some(plane), None) => crate::sketch::project::section_groups(
                    self.kernel
                        .section_curves(shape, None, plane)
                        .map_err(error)?,
                ),
                (Some(plane), Some(TopoName::Face(face))) => one(
                    self.kernel
                        .section_curves(shape, Some(face), plane)
                        .map_err(error)?
                        .into_iter()
                        .map(|c| c.curve)
                        .collect(),
                    false,
                ),
                // Where the plane crosses an edge: points (mitcad#736).
                (Some(plane), Some(TopoName::Edge(edge))) => one(
                    self.kernel
                        .section_points(shape, edge, plane)
                        .map_err(error)?
                        .into_iter()
                        .map(crate::kernel::Curve3::Point)
                        .collect(),
                    false,
                ),
                (_, Some(source)) => {
                    let (curves, outline) = crate::features::sketch::projected_curves(
                        &self.kernel,
                        shape,
                        source,
                        direction,
                    )
                    .map_err(error)?;
                    // An edge stored as a spline as the circle or line it
                    // runs on (mitcad#7442).
                    let curves = crate::features::sketch::curves_to_project(
                        &self.kernel,
                        curves,
                        to_sketch.as_ref(),
                        &frame,
                    );
                    one(curves, outline)
                }
                // A whole body's outline (mitcad#8213).
                (None, None) => one(
                    self.kernel.body_outline(shape, direction).map_err(error)?,
                    false,
                ),
            };
            groups.retain(|g| !g.curves.is_empty());
            if !groups.is_empty() {
                break;
            }
        }
        if groups.is_empty() {
            return Err(invalid(match (section, source) {
                (true, None) => {
                    format!("section of {source_name}: the sketch's plane does not cut the body")
                }
                (true, Some(_)) => format!(
                    "section of {source_name}: the sketch's plane does not cut it (or nothing \
                     named so is before the sketch)"
                ),
                (false, None) => {
                    format!("projection of {source_name}: the body is not there before the sketch")
                }
                (false, Some(_)) => format!("nothing named {source_name} exists before the sketch"),
            }));
        }
        let label = if section {
            "Section Curves to {sketch}"
        } else {
            "Project to {sketch}"
        };
        self.push_projections(
            sketch,
            &frame,
            groups,
            to_sketch.as_ref(),
            Projecting {
                body,
                link,
                linked,
                section,
                automatic,
                label,
                construction,
                moved,
            },
        )
    }

    /// Where a projection into `sketch` goes and where its source is
    /// (Project and Section Curves, mitcad#100, mitcad#904): the sketch's
    /// place in the timeline and its frame, and the component the source
    /// geometry is in, with the link and the transform into the sketch's
    /// coordinates when `occurrence` places it in another component.
    /// `error` words what goes wrong with the link. Geometry that a feature
    /// rolled back by a sketch edit moves relative to the sketch's component
    /// is where the view shows it, marked `moved` (mitcad#6140).
    #[doc(hidden)]
    pub fn projection_target(
        &self,
        sketch: FeatureUid,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        error: &dyn Fn(String) -> ModelError,
    ) -> Result<ProjectionTarget, ModelError> {
        let position = self.state.require(sketch)?;
        let component = self.state.features[position].component;
        let link = match occurrence {
            Some(path) => crate::links::link_for(&self.state.assembly, component, path, context)
                .map_err(error)?,
            None => None,
        };
        let mut target = self.projection_target_through(sketch, link, error)?;
        // A feature that this sketch edit rolled back moves the geometry
        // relative to the sketch's component (mitcad#6140): it is taken
        // where the view shows it, and no link can follow it there.
        if let (Some(link), Some(evaluated)) = (&target.link, &target.to_sketch)
            && let Some(shown) = self.moved_link_transform(component, link, evaluated)
        {
            target.to_sketch = Some(shown);
            target.moved = true;
        }
        Ok(target)
    }

    /// The picked points and curves of the sketch `source` where it has
    /// them (`entities`, or every curve of it when None: a whole sketch
    /// picked), as Project takes them (mitcad#904): a planar sketch's
    /// solved ones, or a 3D sketch's (mitcad#1543). None when the sketch
    /// does not evaluate.
    #[allow(clippy::type_complexity)]
    #[doc(hidden)]
    pub fn sketch_curves_to_project(
        &self,
        source: FeatureUid,
        entities: Option<&[crate::sketch::Ref]>,
    ) -> Option<Vec<(crate::sketch::Ref, Option<crate::kernel::Curve3>)>> {
        let at = self.state.require(source).ok()?;
        if matches!(self.state.features[at].def, FeatureDef::SpatialSketch(_)) {
            let output = self.spatial_sketch(source).filter(|o| o.is_solved())?;
            let picked: Vec<crate::sketch::Ref> = match entities {
                Some(list) => list.to_vec(),
                None => output
                    .model_curves()
                    .into_iter()
                    .map(|(id, _)| crate::sketch::Ref::Curve(id))
                    .collect(),
            };
            Some(
                picked
                    .into_iter()
                    .map(|entity| (entity, output.entity_curve(entity)))
                    .collect(),
            )
        } else {
            let output = self.sketch_output(source)?;
            let picked: Vec<crate::sketch::Ref> = match entities {
                Some(list) => list.to_vec(),
                None => output
                    .solved
                    .curves
                    .keys()
                    .map(|id| crate::sketch::Ref::Curve(*id))
                    .collect(),
            };
            Some(
                picked
                    .into_iter()
                    .map(|entity| {
                        (
                            entity,
                            crate::features::sketch::sketch_entity_curve(output, entity),
                        )
                    })
                    .collect(),
            )
        }
    }

    /// [`Document::projection_target`] through a link already made (a
    /// recorded projection's, mitcad#4678: Project Sketch Again keeps it).
    #[doc(hidden)]
    pub fn projection_target_through(
        &self,
        sketch: FeatureUid,
        link: Option<crate::links::OccurrenceLink>,
        error: &dyn Fn(String) -> ModelError,
    ) -> Result<ProjectionTarget, ModelError> {
        let position = self.state.require(sketch)?;
        let frame = match (
            self.sketch_output(sketch),
            &self.state.features[position].def,
        ) {
            (Some(output), _) => output.frame,
            (None, FeatureDef::Sketch(def)) => def
                .plane
                .origin_frame()
                .map(|plane| def.place(&plane))
                .ok_or_else(|| invalid("the sketch has no plane yet (it does not evaluate)"))?,
            (None, _) => return Err(invalid(format!("{sketch} is not a sketch"))),
        };
        // The sketch's component's geometry is in its coordinates; another
        // component's is moved there through a link.
        let component = self.state.features[position].component;
        let assembly = &self.state.assembly;
        let (from, to_sketch) = match &link {
            Some(link) => {
                let to_sketch = self
                    .evaluated_link_transform(component, link)
                    .map_err(error)?;
                let from = link.source_component(assembly).map_err(error)?;
                (from, Some(to_sketch))
            }
            None => (component, None),
        };
        Ok(ProjectionTarget {
            position,
            frame,
            from,
            link,
            to_sketch,
            moved: false,
        })
    }

    /// Adds projected curves to a sketch in one edit (`what.label`): each
    /// group's curves, in the sketch's component's coordinates (moved
    /// there by `to_sketch`), projected onto its plane (`frame`), joined to
    /// the projected geometry already there, and for a linked projection
    /// its record. Project and Section Curves of model geometry, and
    /// Project of other sketches' curves and points (mitcad#904).
    #[doc(hidden)]
    pub fn push_projections(
        &mut self,
        sketch: FeatureUid,
        frame: &crate::profile::SketchFrame,
        groups: Vec<crate::sketch::project::SourceCurves>,
        to_sketch: Option<&crate::transform::Transform>,
        what: Projecting<'_>,
    ) -> Result<EditReport, ModelError> {
        let Projecting {
            body,
            link,
            linked,
            section,
            automatic,
            label,
            construction,
            moved,
        } = what;
        // A link would take the geometry to its place before the feature
        // that moves it, off what was picked (mitcad#6140): refused, or the
        // curves made where they are shown without one, which is said.
        if linked && moved && !self.unlink_moved {
            return Err(invalid(held_placements::MOVED_LINK));
        }
        let unlinked = linked && moved;
        let linked = linked && !moved;
        // Joined only to the projections of the same sketch's geometry, or
        // of model geometry (mitcad#904).
        let source_sketch = groups
            .iter()
            .find_map(|g| g.source.as_ref().and_then(|s| s.sketch()).map(|e| e.sketch));
        let projected = self.projected_groups(sketch, frame, &groups, to_sketch);
        // Projection Link off with its source remembered (mitcad#3836); not
        // for a pick of the assembly around a design edited in place
        // (mitcad#3928): that is fixed where it is, and the design, which
        // opens on its own, has no such source to follow later.
        let of_assembly = self.in_place.as_ref().is_some_and(|mode| {
            link.as_ref()
                .is_some_and(|l| l.source.0.first() == Some(&mode.occurrence))
        });
        // Nor for geometry a later feature moves: linked later, it would
        // leave its place (mitcad#6140).
        let keep_source = !linked && self.keep_unlinked_sources && !of_assembly && !moved;
        let how = PushGroup {
            body,
            link: &link,
            linked,
            keep_source,
            section,
            automatic,
            construction,
            source_sketch,
        };
        let ((), mut report) = self.edit_sketch(sketch, label, |edit| {
            for (group, projected) in groups.into_iter().zip(&projected) {
                push_group(edit, group, projected, &how);
            }
            Ok(())
        })?;
        if unlinked && !report.entities.is_empty() {
            report
                .notes
                .push(held_placements::MOVED_UNLINKED.to_owned());
        }
        Ok(report)
    }

    /// The curves of each group, in the sketch's component's coordinates
    /// (moved there by `to_sketch`), projected onto the sketch's plane
    /// (`frame`) without repeats, as [`Document::push_projections`] adds
    /// them.
    #[doc(hidden)]
    pub fn projected_groups(
        &self,
        sketch: FeatureUid,
        frame: &crate::profile::SketchFrame,
        groups: &[crate::sketch::project::SourceCurves],
        to_sketch: Option<&crate::transform::Transform>,
    ) -> Vec<Vec<crate::sketch::project::Projected>> {
        // A sketch on a cylindrical or conical face (mitcad#1768): the
        // curves' developments, as its evaluation follows linked ones, so
        // that a projection is made as it then stays (mitcad#3324: a cone's
        // end circle, whose development is a spline, was a line here and
        // could not follow).
        let developed = self
            .sketch_output(sketch)
            .and_then(|output| output.developed.clone());
        groups
            .iter()
            .map(|group| {
                let mut curves: Vec<crate::kernel::Curve3> = match to_sketch {
                    Some(t) => group
                        .curves
                        .iter()
                        .map(|c| crate::sketch::project::transform_curve(t, c))
                        .collect(),
                    None => group.curves.clone(),
                };
                if let Some(development) = &developed {
                    curves = curves
                        .iter()
                        .filter_map(|c| development.flattened(c))
                        .collect();
                }
                crate::sketch::project::distinct(crate::sketch::project::project(&curves, frame))
            })
            .collect()
    }
}

/// How [`push_group`] adds a group's curves to a sketch
/// ([`Document::push_projections`]).
#[doc(hidden)]
pub struct PushGroup<'a> {
    pub body: Option<BodyUid>,
    pub link: &'a Option<crate::links::OccurrenceLink>,
    pub linked: bool,
    /// Unlinked, its source remembered (mitcad#3836).
    pub keep_source: bool,
    pub section: bool,
    pub automatic: bool,
    pub construction: bool,
    /// Joined only to the projections of this sketch's geometry, or of
    /// model geometry (mitcad#904).
    pub source_sketch: Option<FeatureUid>,
}

/// Adds one group's projected curves (`projected`) to the sketch being
/// edited, joined to the projected geometry already there, and for a
/// linked projection its record; the entities it added.
#[doc(hidden)]
pub fn push_group(
    edit: &mut SketchEdit<'_>,
    group: crate::sketch::project::SourceCurves,
    projected: &[crate::sketch::project::Projected],
    how: &PushGroup<'_>,
) -> Vec<crate::sketch::Ref> {
    use crate::sketch::project;
    let PushGroup {
        body,
        link,
        linked,
        keep_source,
        section,
        automatic,
        construction,
        source_sketch,
    } = *how;
    // Joined to the projected geometry already there (mitcad#741): an edge
    // projected again, or a face after one of its edges, adds no second
    // curve, and ends that meet share a point.
    let joinable = project::joinable(
        &edit.def,
        linked.then_some((body, link.as_ref())),
        source_sketch,
    );
    let mut next = project::FRESH;
    let mut fresh = project::entities(projected, &mut || {
        next += 1;
        EntityUid(next)
    });
    // Construction curves (mitcad#2786) before they are joined: they join
    // only construction curves already there, and a curve already there
    // keeps its flag. Points stay points.
    if construction {
        for e in fresh.iter_mut().filter(|e| !e.is_point()) {
            e.construction = true;
        }
    }
    let joined = project::join_existing(&edit.def, &joinable, fresh, linked);
    // The sketch's entities it uses instead of new ones (mitcad#3836):
    // Project's picks keep them when another pick is taken back.
    for id in &joined.reused {
        if let Some(e) = edit.def.entity(*id) {
            let r = e.as_ref();
            if !edit.report.reused.contains(&r) {
                edit.report.reused.push(r);
            }
        }
    }
    let mut entities = joined.entities;
    let ids = edit.ids(entities.len());
    project::renumber(&mut entities, &ids);
    for (_, kept) in &joined.same {
        // In plain words, the id for agents (mitcad#1612).
        edit.report.warnings.push(
            crate::notice::FeatureError::new(
                "a curve is in the sketch already: not projected again",
            )
            .with_detail(format!(
                "c{} is in the sketch already: not projected again",
                kept.0
            ))
            .text(),
        );
    }
    let refs = project::refs(&entities);
    for entity in entities {
        edit.push(entity);
    }
    // Pieces on faces without names come in unlinked (mitcad#736).
    // Unlinked, the source is remembered when asked (mitcad#3836):
    // Projection Link can turn on later.
    if (linked || keep_source)
        && !refs.is_empty()
        && let Some(source) = group.source
    {
        let record = crate::sketch::Projection {
            source,
            body,
            entities: refs.clone(),
            link: link.clone(),
            by_geometry: true,
            section,
            chain: group.chain,
            after: None,
            outline: group.outline,
            automatic,
            boundaries: Vec::new(),
            part: None,
        };
        if linked {
            edit.def.projections.push(record);
        } else {
            edit.def.unlinked_projections.push(record);
        }
    }
    refs
}

impl<K: Kernel> Document<K> {
    /// Adds a rectangle to a sketch, as V0 did: four lines with new curve
    /// ids, the corner points (the first fixed), horizontal and vertical
    /// constraints and width and height dimensions (new parameters for
    /// numbers).
    pub fn add_rectangle(
        &mut self,
        sketch: FeatureUid,
        corner: [f64; 2],
        width: &ValueInput,
        height: &ValueInput,
    ) -> Result<ShapeAdded, ModelError> {
        let (curves, report) = self.edit_sketch(sketch, "Add Rectangle to {sketch}", |edit| {
            edit.dimensioned_rectangle(corner, width, height)
        })?;
        Ok(self.shape_added(sketch, curves, report))
    }

    /// Adds a circle with a fixed centre, dimensioned by its diameter.
    pub fn add_circle(
        &mut self,
        sketch: FeatureUid,
        center: [f64; 2],
        diameter: &ValueInput,
    ) -> Result<ShapeAdded, ModelError> {
        let (curve, report) = self.edit_sketch(sketch, "Add Circle to {sketch}", |edit| {
            edit.dimensioned_circle(center, diameter)
        })?;
        Ok(self.shape_added(sketch, vec![curve], report))
    }

    /// The region bounded by exactly these curves, or the key they would
    /// have alone.
    fn shape_added(
        &self,
        sketch: FeatureUid,
        curves: Vec<EntityUid>,
        report: EditReport,
    ) -> ShapeAdded {
        let region = self
            .result
            .sketches
            .get(&sketch)
            .and_then(|output| {
                output.value.regions.iter().find(|r| {
                    let mut used: Vec<EntityUid> =
                        r.key.segments().filter_map(|s| s.curve.entity()).collect();
                    used.sort_unstable();
                    used.dedup();
                    used == curves
                })
            })
            .map(|r| r.key.clone())
            .unwrap_or_else(|| {
                let n = curves.len();
                let segments: Vec<SegmentKey> = if n == 1 {
                    vec![SegmentKey::closed(curves[0])]
                } else {
                    (0..n)
                        .map(|i| {
                            SegmentKey::between(
                                curves[i],
                                curves[(i + n - 1) % n],
                                curves[(i + 1) % n],
                            )
                        })
                        .collect()
                };
                RegionKey::new(segments).expect("a shape has segments")
            });
        ShapeAdded {
            curves,
            region,
            parameters: report.parameters.clone(),
            report,
        }
    }

    // Undo and redo.

    /// Retains the definition and exact undo/redo history before a
    /// frontend command. Only one checkpoint may exist per document;
    /// callers discard it after accepting or restoring the command.
    pub fn begin_command(&mut self) -> Result<String, ModelError> {
        if self.command_checkpoint.is_some() {
            return Err(invalid("a command checkpoint is already active"));
        }
        let token = format!("command:{}", self.next_command_token);
        self.next_command_token = self
            .next_command_token
            .checked_add(1)
            .ok_or_else(|| invalid("command checkpoint tokens are exhausted"))?;
        self.command_checkpoint = Some(self.checkpoint(token.clone()));
        Ok(token)
    }

    fn checkpoint(&self, token: String) -> CommandCheckpoint {
        CommandCheckpoint {
            token,
            state: self.state.clone(),
            revision: self.revision,
            saved_revision: self.saved_revision,
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            pose_history: self.pose_history.clone(),
        }
    }

    /// Restores a checkpoint only after computing its scene succeeds.
    /// Cancellation leaves the current definition, history and checkpoint
    /// intact. The token remains valid for failed-commit retries, and
    /// revision numbers allocated since it began are never reused.
    pub fn restore_command(&mut self, token: &str) -> Result<(), ModelError> {
        let checkpoint = self
            .command_checkpoint
            .as_ref()
            .filter(|checkpoint| checkpoint.token == token)
            .ok_or_else(|| invalid("the command checkpoint is not active"))?;
        let state = checkpoint.state.clone();
        let result = self.results_to_go_back(&state)?;
        let checkpoint = self
            .command_checkpoint
            .as_ref()
            .expect("retained checkpoint");
        let before = std::mem::replace(&mut self.state, state);
        self.revision = checkpoint.revision;
        self.saved_revision = checkpoint.saved_revision;
        self.undo = checkpoint.undo.clone();
        self.redo = checkpoint.redo.clone();
        self.pose_history
            .go_back_to(checkpoint.pose_history.clone());
        self.keep_saved_numbers();
        self.clear_preview();
        self.take_results_gone_back(result, &before);
        Ok(())
    }

    /// The results of `state`, an earlier definition a command goes back
    /// to; None when they are the document's: nothing evaluation reads
    /// changed since (mitcad#7018).
    pub(crate) fn results_to_go_back(
        &mut self,
        state: &DocState,
    ) -> Result<Option<Recomputed<K::Shape>>, ModelError> {
        // (Where the session's poses start is not seen by the others.)
        if !self.state.assembly.poses.start_as(&state.assembly.poses) {
            return self.compute(state).map(Some);
        }
        if history_reuse::evaluates_alike(&self.state, state, &self.result) {
            return Ok(None);
        }
        self.compute_after(state).map(Some)
    }

    /// Takes what [`Document::results_to_go_back`] gave, once the state is
    /// the earlier one; `before` is the one it replaced.
    pub(crate) fn take_results_gone_back(
        &mut self,
        result: Option<Recomputed<K::Shape>>,
        before: &DocState,
    ) {
        match result {
            Some(result) => self.set_result(result),
            None => {
                self.keep_result_for_step(&before.assembly);
                import_notes::show_masking(&self.state.masking_stand_ins, &mut self.result);
            }
        }
    }

    /// Releases a matching checkpoint without changing the document or
    /// its history. A stale token cannot affect a newer command.
    pub fn discard_command(&mut self, token: &str) -> Result<(), ModelError> {
        if !self
            .command_checkpoint
            .as_ref()
            .is_some_and(|checkpoint| checkpoint.token == token)
        {
            return Err(invalid("the command checkpoint is not active"));
        }
        self.command_checkpoint = None;
        Ok(())
    }

    /// Restores a matching checkpoint and releases it, for work that takes
    /// itself back when it fails (a script) and has nobody to try again.
    /// Unlike [`Document::restore_command`] it computes the state without
    /// the document's monitor: the cancel that made the work fail (the
    /// user's, the memory guard's) would stop that too and leave the steps
    /// made so far in the design (mitcad#6795).
    pub fn abandon_command(&mut self, token: &str) -> Result<(), ModelError> {
        let monitor = self.monitor.take();
        let restored = self.restore_command(token);
        self.monitor = monitor;
        restored.and(self.discard_command(token))
    }

    /// Runs `command`, a command made of other commands (Standard Box,
    /// Glue Flap), all or nothing (mitcad#2527): when it fails, the
    /// definition, its revision and the undo and redo history are as
    /// before it, as [`Document::restore_command`] leaves them, and its
    /// error is given. It keeps what it restores itself, so it also runs
    /// inside a frontend command's checkpoint, where
    /// [`Document::begin_command`] is refused. A cancelled command goes
    /// back too (mitcad#6792, [`Document::back_to_start`]): the cancel that
    /// made it fail (the user's, the memory guard's) does not leave the
    /// steps made so far in the design.
    pub fn all_or_nothing<T, E: From<ModelError>>(
        &mut self,
        command: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let start = self.command_start();
        let error = match command(self) {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        self.back_to_start(start)?;
        Err(error)
    }

    /// Where a command of several steps starts, for
    /// [`Document::back_to_start`]: what [`Document::all_or_nothing`]
    /// keeps, for a caller whose steps do not run on the document alone.
    pub fn command_start(&self) -> CommandStart {
        CommandStart(self.checkpoint(String::new()))
    }

    /// Takes back everything since `start`: the definition, its revision,
    /// the undo and redo history and the library files the steps wrote are
    /// as they were there, nothing of the steps kept for Redo. After a
    /// cancel too (mitcad#6473): the cancelled monitor would stop the
    /// recompute of the state before as well, so that is then computed
    /// without it (its results are in the cache).
    pub fn back_to_start(&mut self, start: CommandStart) -> Result<(), ModelError> {
        let CommandStart(start) = start;
        let result = match self.results_to_go_back(&start.state) {
            Err(ModelError::Cancelled) => {
                let monitor = self.monitor.take();
                let result = self.results_to_go_back(&start.state);
                self.monitor = monitor;
                result
            }
            computed => computed,
        }?;
        if self.undo.len() > start.undo.len() {
            let files: Vec<library_items::FileWrite> = self.undo[start.undo.len()..]
                .iter_mut()
                .flat_map(|step| std::mem::take(&mut step.files))
                .collect();
            let _ = library_items::write_files(&files, true);
        }
        let before = std::mem::replace(&mut self.state, start.state);
        self.revision = start.revision;
        self.saved_revision = start.saved_revision;
        self.undo = start.undo;
        self.redo = start.redo;
        self.pose_history.go_back_to(start.pose_history);
        self.clear_preview();
        self.take_results_gone_back(result, &before);
        Ok(())
    }

    /// Takes back the steps after the first `depth`, none of them kept for
    /// Redo, as if they had not been made; after a cancel too, as
    /// [`Document::back_to_start`]. For the steps an import tries one after
    /// another: a command goes back with [`Document::all_or_nothing`],
    /// which also brings back the Redo steps its first step cleared.
    pub fn take_back_to(&mut self, depth: usize) {
        let monitor = self.monitor.clone();
        while self.undo.len() > depth {
            match self.try_undo_dropping() {
                Ok(Some(_)) => {}
                // The cancelled monitor stops this too: on without it.
                Err(ModelError::Cancelled) if self.monitor.is_some() => self.monitor = None,
                _ => break,
            }
        }
        self.monitor = monitor;
    }

    /// Restores the state before the last command; returns its label. A
    /// cancelled undo (see [`Document::try_undo`]) gives None.
    pub fn undo(&mut self) -> Option<String> {
        self.try_undo().unwrap_or(None)
    }

    pub fn redo(&mut self) -> Option<String> {
        self.try_redo().unwrap_or(None)
    }

    /// Drops the steps Redo would bring back: those of a command that was
    /// undone because it failed half-way.
    #[doc(hidden)]
    pub fn forget_redo(&mut self) {
        self.redo.clear();
    }

    /// Undo that fails when the monitor cancels it (P7); the steps then
    /// stay where they were. Ok(None) when there is nothing to undo.
    pub fn try_undo(&mut self) -> Result<Option<String>, ModelError> {
        self.step(true)
    }

    pub fn try_redo(&mut self) -> Result<Option<String>, ModelError> {
        self.step(false)
    }

    /// [`Self::try_undo`] whose step is dropped rather than kept for redo
    /// (mitcad#5186): an action taken back as if it had not been made (the
    /// Browser's eye swipe cancelled with Esc). The redo steps there before
    /// stay; a cancelled or refused undo changes neither stack.
    pub fn try_undo_dropping(&mut self) -> Result<Option<String>, ModelError> {
        let label = self.step(true)?;
        if label.is_some() {
            // `step` put the state it replaced on the redo stack, last.
            self.redo.pop();
        }
        Ok(label)
    }

    /// Takes the last undo (or redo) step: computes its state, then makes
    /// it the state and the current state a step on the other stack.
    fn step(&mut self, back: bool) -> Result<Option<String>, ModelError> {
        self.freed_params.clear();
        let from = if back { &mut self.undo } else { &mut self.redo };
        let Some(mut step) = from.pop() else {
            return Ok(None);
        };
        // The session's poses stay as they are (mitcad#3494), but for what
        // the step itself did to them (mitcad#7378: a component deleted with
        // its pose, a drag along joints that took one into the design).
        let mut poses = self.state.assembly.poses.clone();
        pose_history::take_back_kept(&mut poses, &step.poses);
        Arc::make_mut(&mut step.state).assembly.poses = poses;
        // While the design is edited in place (mitcad#2321): only the steps
        // made in the mode.
        if !self.in_place_step_allowed(&step.state) {
            let from = if back { &mut self.undo } else { &mut self.redo };
            from.push(step);
            return Ok(None);
        }
        // The project's enforced design policy holds the root on this route
        // too (mitcad#5176): a step that would loosen it is refused, and the
        // design and both stacks stay as they are.
        if let Some(message) = self.project_history_refusal(&step.state, back) {
            let from = if back { &mut self.undo } else { &mut self.redo };
            from.push(step);
            return Err(invalid(message));
        }
        // A step that changes nothing evaluation reads (a rename, an
        // activation, an empty component made, mitcad#3631) keeps the
        // results; another takes the current results of the features at
        // the start of its timeline that nothing changed for
        // (`Document::compute_after`) and evaluates the rest; one that
        // brings a pose back evaluates all.
        let result = match self.results_to_go_back(&step.state) {
            Ok(result) => result,
            Err(error) => {
                let from = if back { &mut self.undo } else { &mut self.redo };
                from.push(step);
                return Err(error);
            }
        };
        // The library files the step's command wrote go back too
        // (mitcad#655); a file that cannot be written keeps the step.
        if let Err(error) = library_items::write_files(&step.files, back) {
            let from = if back { &mut self.undo } else { &mut self.redo };
            from.push(step);
            return Err(error);
        }
        let label = step.label.clone();
        let current = self.restore(step);
        // The marker is where the step had it, on its side (mitcad#6671).
        self.marker_side = None;
        match result {
            Some(result) => self.set_result(result),
            None => {
                self.keep_result_for_step(&current.state.assembly);
                // The restored state's stand-ins that mask an edit
                // (mitcad#5379).
                import_notes::show_masking(&self.state.masking_stand_ins, &mut self.result);
            }
        }
        let to = if back { &mut self.redo } else { &mut self.undo };
        self.pose_history.design_step_moved(back, to.len());
        to.push(current);
        Ok(Some(label))
    }

    /// Makes a step's state the state again, with its revision; returns the
    /// step back to the state it replaced.
    fn restore(&mut self, step: Step) -> Step {
        self.clear_preview();
        let poses = pose_history::kept_changes(&self.state.assembly, &step.state.assembly);
        let back = Step {
            label: step.label,
            state: Arc::new(std::mem::replace(
                &mut self.state,
                Arc::unwrap_or_clone(step.state),
            )),
            revision: std::mem::replace(&mut self.revision, step.revision),
            files: step.files,
            poses,
        };
        // A parameter's (mitcad#6876), a feature's or an occurrence's
        // (mitcad#6877) or a component's number (mitcad#6879) that a file
        // has had is given to no other.
        self.keep_saved_numbers();
        back
    }

    /// The label of the step Undo takes back; None when there is none, or
    /// while the design is edited in place none made in the mode
    /// (mitcad#2321).
    pub fn undo_label(&self) -> Option<&str> {
        self.undo
            .last()
            .filter(|step| self.in_place_step_allowed(&step.state))
            .map(|step| step.label.as_str())
    }

    /// The definitions a history command would restore, for file-read
    /// auditing before an external client asks to recompute that state.
    pub fn history_state(&self, back: bool) -> Option<&DocState> {
        (if back { &self.undo } else { &self.redo })
            .last()
            .map(|step| &*step.state)
    }

    /// The number of steps that can be undone.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// Merges the undo steps after the first `depth` into one step named
    /// `label`, so that a command made of many (an import) undoes at once.
    pub fn merge_undo(&mut self, depth: usize, label: &str) {
        self.merge_undo_with(depth, label, true);
    }

    /// [`Self::merge_undo`], the sketch work steps the merged commands
    /// recorded made one per sketch when `sketch_steps` is true, as today,
    /// and left as recorded when it is false: a whole sketch edit of
    /// several tools (Finish Sketch, Cancel Sketch) is one undo step and
    /// keeps a step per tool (mitcad#4790).
    ///
    /// The features the steps deleted went together (mitcad#6722): a
    /// parameter of one that only another's used goes too.
    pub fn merge_undo_with(&mut self, depth: usize, label: &str, sketch_steps: bool) {
        self.release_freed_params(depth);
        self.join_undo(depth, label, sketch_steps);
    }

    /// [`Self::merge_undo_with`] of the steps as they are.
    fn join_undo(&mut self, depth: usize, label: &str, sketch_steps: bool) {
        if self.undo.len() <= depth {
            return;
        }
        // The sketch steps of the commands merged are one step too
        // (mitcad#1750), unless asked to stay (mitcad#4790).
        if sketch_steps {
            self.merge_sketch_steps(depth);
        }
        // The state and its revision stay: only the steps in between go,
        // the library files they wrote joining the first (mitcad#655).
        let files: Vec<library_items::FileWrite> = self.undo[depth..]
            .iter_mut()
            .flat_map(|step| std::mem::take(&mut step.files))
            .collect();
        let poses = pose_history::joined_changes(
            self.undo[depth..]
                .iter_mut()
                .flat_map(|step| std::mem::take(&mut step.poses)),
        );
        self.undo.truncate(depth + 1);
        self.undo[depth].label = label.to_owned();
        self.undo[depth].files = files;
        self.undo[depth].poses = poses;
        self.redo.clear();
    }

    /// From now on (`Some((depth, label))`) each command's undo step joins
    /// the step after the first `depth`, named `label`, when the next
    /// command is made, as [`Self::merge_undo_with`] (the sketch steps as
    /// recorded); `None` ends that, the newest one joined too. An
    /// importer's many commands that it never takes back one by one (the
    /// components and occurrences of a large assembly, mitcad#5976) then
    /// keep the state before them, the one before the newest and the state
    /// now, not a copy of the whole definition per command. An undo during
    /// it takes the newest command back alone (a feature that failed,
    /// mitcad#6475), a second one all those before it at once.
    pub fn merge_undo_as_made(&mut self, merged: Option<(usize, &str)>) {
        if let Some((depth, label)) = self.undo_merged.take() {
            self.join_undo(depth, &label, false);
        }
        self.undo_merged = merged.map(|(depth, label)| (depth, label.to_owned()));
        if let Some((depth, label)) = self.undo_merged.clone() {
            self.join_undo(depth, &label, false);
        }
    }

    /// Runs `work`, whose commands join one undo step named `label` as they
    /// are made ([`Self::merge_undo_as_made`]), so that an import's many
    /// commands do not keep a copy of the definition each (mitcad#8130).
    /// Inside other such work they join that one's step. When `work` fails,
    /// what it made is that one step, for the caller to take back
    /// ([`Self::taken_back_if_failed`]).
    pub(crate) fn in_one_undo_step<T>(
        &mut self,
        label: &str,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.undo_merged.is_some() {
            return work(self);
        }
        let depth = self.undo_depth();
        self.merge_undo_as_made(Some((depth, label)));
        let result = work(self);
        self.merge_undo_as_made(None);
        result
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo
            .last()
            .filter(|step| self.in_place_step_allowed(&step.state))
            .map(|step| step.label.as_str())
    }

    /// The revision of the state Redo would bring back, of the step
    /// `redo_label` names; None when there is none (mitcad#4622). No other
    /// state had it, so it tells one redo step from another with the same
    /// label: a Redo offered for a canceled sketch edit checks that it is
    /// still the step Redo takes.
    pub fn redo_revision(&self) -> Option<u64> {
        self.redo
            .last()
            .filter(|step| self.in_place_step_allowed(&step.state))
            .map(|step| step.revision)
    }

    // Revisions and the saved state (P8).

    /// The revision of the definition state. A command gives the state a
    /// new one; undo and redo take back the revision of the state they
    /// restore, so the same number means the same definition.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The definition state is not the one last marked saved (or the
    /// document was never saved).
    pub fn is_modified(&self) -> bool {
        self.saved_revision != Some(self.revision)
    }

    /// Marks the definition state as the one in the design file, after
    /// saving or opening it; no undo step.
    pub fn mark_saved(&mut self) {
        self.saved_revision = Some(self.revision);
        self.opened_renamed = None;
        self.note_saved_numbers(&self.state);
        if self.in_place.is_some() {
            self.in_place_checkpoint = Some(self.checkpoint(String::new()));
        }
    }

    /// Marks the definition state as what opening the design file made of
    /// it; no undo step. It is the file's ([`Document::mark_saved`]) unless
    /// `names_replaced`: a linked design's names took the place of names
    /// the file has (mitcad#7823, `linked_feature_names.rs`), which only a
    /// save puts into it, so the design stays modified.
    pub fn mark_opened(&mut self, names_replaced: bool) {
        if names_replaced {
            self.saved_revision = None;
            self.opened_renamed = Some(self.revision);
        } else {
            self.mark_saved();
        }
    }

    /// The design is modified by nothing but the names its opening replaced
    /// ([`Document::mark_opened`]): nobody edited it, and opening the file
    /// again makes the same of it.
    pub fn only_opening_changed(&self) -> bool {
        self.is_modified() && self.opened_renamed == Some(self.revision)
    }

    /// Binds the release `name` of the design's version history to the
    /// definition state (mitcad#3548): the application gives it when the
    /// saved design, or a version opened from the history, has the content
    /// of a release. Kept only while the state is unchanged and saved, or as
    /// its opening left it (`only_opening_changed`): a
    /// document with unsaved changes gets none, and any change shows none
    /// (an undo back to that very state shows it again, the same
    /// definition) until the application gives it again. None clears it.
    /// Returns the release kept. No undo step, nothing saved.
    pub fn set_version_release(&mut self, name: Option<&str>) -> Option<&str> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        self.version_release = match name {
            Some(name) if !self.is_modified() || self.only_opening_changed() => {
                Some((self.revision, name.to_owned()))
            }
            _ => None,
        };
        self.version_release()
    }

    /// The release the definition state is ([`Document::set_version_release`]):
    /// the name given for this very revision, else none.
    pub fn version_release(&self) -> Option<&str> {
        self.version_release
            .as_ref()
            .filter(|(revision, _)| *revision == self.revision)
            .map(|(_, name)| name.as_str())
    }

    /// The steps between the state last marked saved and this one, oldest
    /// first (P12d: the message of a version): the labels of the undo steps
    /// made since, or `Undo <label>` for the steps undone since, when the
    /// saved state is on the undo or redo stack; steps that changed only what
    /// is isolated (per user, not versioned) are left out. None when the
    /// saved state is on neither (never saved, or its step is gone); empty
    /// when nothing but Isolate changed. The steps since the opening of a
    /// design whose opening replaced names (`mark_opened`).
    pub fn changes_since_saved(&self) -> Option<Vec<String>> {
        let saved = self.saved_revision.or(self.opened_renamed)?;
        if saved == self.revision {
            return Some(Vec::new());
        }
        // An undo step holds the state before its command; a redo step the
        // state after its command, undone since (the first undone is the
        // lowest). Each step's other side is the next step's, or this one.
        let (steps, undone) = match self.undo.iter().rposition(|step| step.revision == saved) {
            Some(at) => (&self.undo[at..], false),
            None => {
                let at = self.redo.iter().rposition(|step| step.revision == saved)?;
                (&self.redo[at..], true)
            }
        };
        let after = steps
            .iter()
            .skip(1)
            .map(|step| &*step.state)
            .chain(std::iter::once(&self.state));
        Some(
            steps
                .iter()
                .zip(after)
                .filter(|(step, after)| !isolation_only(&step.state, after))
                .map(|(step, _)| {
                    if undone {
                        format!("Undo {}", step.label)
                    } else {
                        step.label.clone()
                    }
                })
                .collect(),
        )
    }

    /// A revision number no state of this document has had.
    fn new_revision(&mut self) -> u64 {
        self.next_revision += 1;
        self.next_revision - 1
    }

    /// The state changed without an undo step (linked components updated
    /// on open).
    fn state_changed(&mut self) {
        self.revision = self.new_revision();
        self.clear_preview();
        self.keep_saved_numbers();
    }

    // Preview.

    /// Evaluates an added feature without committing it. Its results stay
    /// in the cache, so committing the same command next does not
    /// evaluate it again.
    pub fn preview_add(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
    ) -> Result<PreviewReport, ModelError> {
        self.preview_add_to(def, name, None)
    }

    /// Evaluates a feature added to a component (the active one when None)
    /// without committing it, as [`Document::add_feature_to`] would add it
    /// (mitcad#1856: a joint made in the component that holds its picks,
    /// the active one staying active).
    pub fn preview_add_to(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: Option<&str>,
        component: Option<ComponentUid>,
    ) -> Result<PreviewReport, ModelError> {
        // A component named is checked as add_feature_to checks it.
        let component = match component {
            Some(component) => {
                self.state.editable(component)?;
                component
            }
            None => self.state.assembly.active,
        };
        self.check_profiles(def)?;
        let beside = self.component_parent_beside(component);
        // Which areas make a body or a component of each (mitcad#7513).
        let numbered = self.with_area_numbers(def, None, component);
        let def = numbered.as_ref();
        // A rigid group holds its members where they are (mitcad#2946).
        let grouped = self.with_group_placements(def, None);
        let def = grouped.as_ref();
        let mut state = self.state_to_edit();
        let added = state.add_feature_in(def, name, component)?;
        state.place_made_beside(added.uid, &[], beside);
        self.preview_state(state, added.uid)
    }

    /// As [`Self::preview_add_to`], for features added one after the other
    /// in one step (mitcad#3829: Fillet and Chamfer on the edges of several
    /// bodies, a feature of their own for each body): all of them are
    /// computed and their bodies shown. The report is `def`'s, its warnings,
    /// infos and remarks those of every feature of the batch, and its
    /// status the first feature's that does not compute, with that
    /// feature's index (0: `def`, 1: the first of `more`).
    pub fn preview_add_batch(
        &mut self,
        def: &FeatureDef<ValueInput>,
        more: &[FeatureDef<ValueInput>],
        name: Option<&str>,
        component: Option<ComponentUid>,
    ) -> Result<(PreviewReport, Option<usize>), ModelError> {
        let component = match component {
            Some(component) => {
                self.state.editable(component)?;
                component
            }
            None => self.state.assembly.active,
        };
        let beside = self.component_parent_beside(component);
        let mut state = self.state_to_edit();
        let mut uids = Vec::with_capacity(more.len() + 1);
        for (index, def) in std::iter::once(def).chain(more).enumerate() {
            self.check_profiles(def)?;
            let grouped = self.with_group_placements(def, None);
            let added =
                state.add_feature_in(grouped.as_ref(), name.filter(|_| index == 0), component)?;
            state.place_made_beside(added.uid, &[], beside);
            uids.push(added.uid);
        }
        let mut report = self.preview_state(state, uids[0])?;
        let mut failed = (!report.status.is_ok()).then_some(0);
        if let Some(preview) = &self.preview {
            for (index, uid) in uids.iter().enumerate().skip(1) {
                // Every body's corners for the panel's Setback Corners
                // (mitcad#4000), after the first's.
                if let Some(corners) =
                    setback_refusal::setback_corners_of(&preview.state, &preview.result, *uid)
                {
                    report
                        .setback_corners
                        .get_or_insert_with(Vec::new)
                        .extend(corners);
                }
                let Some(result) = preview.result.result(*uid) else {
                    continue;
                };
                if failed.is_none() && !result.status.is_ok() {
                    report.status = result.status.clone();
                    failed = Some(index);
                }
                for warning in result.warnings() {
                    if !report.warnings.contains(warning) {
                        report.warnings.push(warning.clone());
                    }
                }
                report
                    .warning_places
                    .extend(result.warning_places().iter().cloned());
                for info in result.infos() {
                    if !report.infos.contains(info) {
                        report.infos.push(info.clone());
                    }
                }
                for remark in result.remarks() {
                    if !report.remarks.contains(remark) {
                        report.remarks.push(remark.clone());
                    }
                }
            }
        }
        Ok((report, failed))
    }

    /// Evaluates an edited feature without committing it.
    pub fn preview_edit(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<PreviewReport, ModelError> {
        self.preview_edit_through(uid, def, None)
    }

    /// As [`Self::preview_edit`], for an editor that rolled the marker back
    /// from `through` (mitcad#1860): the features right after the edited
    /// one that only place occurrences (joints, as-built joints, rigid
    /// groups, constraint sets, motion links, moves and captured positions
    /// of occurrences), up to `through`, are computed too, so that an
    /// assembly's later joints and rigid groups hold in the preview as in
    /// the design. The first other feature and those after it stay rolled
    /// back.
    pub fn preview_edit_through(
        &mut self,
        uid: FeatureUid,
        def: &FeatureDef<ValueInput>,
        through: Option<usize>,
    ) -> Result<PreviewReport, ModelError> {
        self.check_profiles(def)?;
        let (made, beside) = self.made_and_beside(uid);
        // Which areas make a body or a component of each (mitcad#7513).
        let active = self.state.assembly.active;
        let numbered = self.with_area_numbers(def, Some(uid), active);
        let def = numbered.as_ref();
        // A rigid group holds its members where they are (mitcad#2946).
        let grouped = self.with_group_placements(def, Some(uid));
        let def = grouped.as_ref();
        let mut state = self.state.clone();
        self.settle_body_directions(&mut state);
        let (_, kept) = state.edit_feature_keeping(uid, def)?;
        state.place_made_beside(uid, &made, beside);
        // An editor shows the model as the feature finds it, the marker
        // just before the feature: the edit is computed there as a feature
        // added at the marker is, the later ones staying rolled back
        // (mitcad#309).
        if let Some(position) = state.features.iter().position(|f| f.uid == uid) {
            state.marker = state.marker.max(position + 1);
            if let Some(through) = through {
                let end = through.min(state.features.len());
                while state.marker < end && places_only(&state.features[state.marker]) {
                    state.marker += 1;
                }
            }
        }
        // The own parameters OK will keep as user parameters (mitcad#1536),
        // for the panel to say; the preview's state is a copy, so nothing
        // moves before OK.
        let mut report = self.preview_state(state, uid)?;
        report.kept_parameters = kept.into_iter().map(|k| k.note).collect();
        Ok(report)
    }

    /// Computes a previewed state; a cancelled preview (P7) leaves none.
    #[doc(hidden)]
    pub fn preview_state(
        &mut self,
        mut state: DocState,
        uid: FeatureUid,
    ) -> Result<PreviewReport, ModelError> {
        // A preview of what the policy refuses says so at once (mitcad#220).
        if let Err(error) = self.check_policy(&state) {
            self.clear_preview();
            return Err(error);
        }
        // A value slot's `name = expression` renames in the preview too: the
        // features that use a saved Position stay there (mitcad#6737).
        state.follow_renames_in_positions(&self.state.parameters);
        // The feature's preview-only tool too (mitcad#712).
        self.cache.preview = Some(uid);
        let mut computed = self.compute_after(&state);
        // A Mirror of components shows the mirrored component it will make
        // for a source symmetric about none of its own planes, not the
        // turned copy (mitcad#5521), as OK makes it.
        let taken = match &computed {
            Ok(result) => state.take_mirrored_components(result).map(|taken| {
                // And mirrored assemblies follow their sources (mitcad#5590).
                state.follow_mirrored_placements(&result.placements) || taken
            }),
            Err(_) => Ok(false),
        };
        match taken {
            Ok(true) => computed = self.compute_after(&state),
            Ok(false) => {}
            Err(error) => computed = Err(error),
        }
        self.cache.preview = None;
        let result = match computed {
            Ok(result) => result,
            Err(error) => {
                self.clear_preview();
                return Err(error);
            }
        };
        let names = display_names(&state, &result);
        let cut_targets = result
            .result(uid)
            .and_then(|r| r.output.as_ref())
            .and_then(|o| o.cut_targets.clone())
            .map(|mut targets| {
                for row in &mut targets.rows {
                    for body in &mut row.bodies {
                        body.name = names
                            .get(&body.body)
                            .cloned()
                            .unwrap_or_else(|| body.body.to_string());
                    }
                }
                targets
            });
        let current = &self.result.bodies;
        let assembly = state.placed_assembly(&result.placements);
        // A machined occurrence with its pieces (mitcad#2131).
        let mut preview_instances = assembly.instances_at(
            &|o| {
                result
                    .placements
                    .get(&o)
                    .copied()
                    .unwrap_or(crate::transform::Transform::IDENTITY)
            },
            &result.joints.flexed,
            &|path, c| {
                // Through the index of the bodies by component, not
                // through every body for each occurrence (mitcad#6623).
                result.machined.shown(path, result.bodies_of(c))
            },
        );
        for instance in &mut preview_instances {
            let source = result
                .machined
                .replaced_by(instance.body)
                .unwrap_or(instance.body);
            instance.visible &= state
                .body_attributes
                .get(&source)
                .is_none_or(|a| a.visible)
                // A Bodies folder hidden by its eye (mitcad#1771).
                && state
                    .display
                    .bodies_shown(instance.component);
            // View › Show's Surface Bodies and Mesh Bodies (mitcad#5530).
            if instance.visible && state.display.hides_body_kinds() {
                let hidden = state.display.hidden_at(&instance.path);
                if hidden.hides_bodies() {
                    let kind = result
                        .bodies
                        .get(&instance.body)
                        .and_then(|shape| self.kernel.body_kind(&shape.value).ok());
                    instance.visible = !hidden.hides_body(kind);
                }
            }
        }
        let old_instances: BTreeSet<_> = self
            .instances()
            .into_iter()
            .map(|i| (i.path, i.body))
            .collect();
        let new_instances: BTreeSet<_> = preview_instances
            .iter()
            .map(|i| (i.path.clone(), i.body))
            .collect();
        let tool = result
            .result(uid)
            .and_then(|r| r.output.as_ref())
            .is_some_and(|o| o.tool.is_some())
            || result.preview_tool.is_some();
        // The tool's component in each of its occurrences (mitcad#636).
        let tool_component = state.entry(uid).map(|f| f.component).filter(|_| tool);
        let tool_instances = match tool_component {
            Some(component) => assembly
                .instances(
                    &|o| {
                        result
                            .placements
                            .get(&o)
                            .copied()
                            .unwrap_or(crate::transform::Transform::IDENTITY)
                    },
                    &|c| {
                        if c == component {
                            vec![BodyUid::new(uid, 0)]
                        } else {
                            Vec::new()
                        }
                    },
                )
                .into_iter()
                .map(|i| (i.path, i.transform, i.visible))
                .collect(),
            None => Vec::new(),
        };
        // The face looks of the bodies it changes, on their new shapes
        // (mitcad#5759).
        let face_looks: BTreeMap<BodyUid, Vec<PreviewFaceLook>> = result
            .bodies
            .iter()
            .filter(|(body, shape)| {
                current
                    .get(body)
                    .is_none_or(|old| old.version != shape.version)
            })
            .filter_map(|(body, _)| {
                let looks = self.preview_face_looks(&result, *body);
                (!looks.is_empty()).then_some((*body, looks))
            })
            .collect();
        let report = PreviewReport {
            face_looks,
            sheet_states: crate::sheet::state_query(&result, None),
            uid,
            name: state.entry(uid).map(|f| f.name.clone()).unwrap_or_default(),
            status: result
                .result(uid)
                .map_or(FeatureStatus::RolledBack, |r| r.status.clone()),
            warnings: result
                .result(uid)
                .map(|r| r.warnings().to_vec())
                .unwrap_or_default(),
            infos: result
                .result(uid)
                .map(|r| r.infos().to_vec())
                .unwrap_or_default(),
            kept_parameters: Vec::new(),
            warning_places: result
                .result(uid)
                .map(|r| r.warning_places().to_vec())
                .unwrap_or_default(),
            pocket_insert_frame: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.extras.pocket_joint)
                .map(|joint| joint.preview),
            remarks: result
                .result(uid)
                .map(|r| r.remarks().to_vec())
                .unwrap_or_default(),
            elements: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .map(|o| o.elements.clone())
                .unwrap_or_default(),
            element_points: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .map(|o| o.element_points.clone())
                .unwrap_or_default(),
            path_run: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.path_run.clone()),
            flange_sizes: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.flange_sizes.clone()),
            setback_corners: setback_refusal::setback_corners_of(&state, &result, uid),
            anchor: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.pattern_anchor.clone()),
            sweep_place: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.sweep_place),
            move_basis: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.move_basis),
            instances: preview_instances
                .into_iter()
                .filter(|i| !old_instances.contains(&(i.path.clone(), i.body)))
                .collect(),
            removed_instances: old_instances.difference(&new_instances).cloned().collect(),
            cut_targets,
            bodies: result
                .bodies
                .iter()
                .map(|(body, shape)| {
                    let changed = current
                        .get(body)
                        .is_none_or(|old| old.version != shape.version);
                    let name = names.get(body).cloned().unwrap_or_else(|| body.to_string());
                    (*body, name, changed)
                })
                .collect(),
            removed: current
                .keys()
                .filter(|body| !result.bodies.contains_key(body))
                .copied()
                .collect(),
            tool,
            placements: self.moved_occurrences(&state, &result),
            tool_instances,
            // The areas a Support Regions feature marks (mitcad#4406), an
            // Infill Zones feature's zones (mitcad#6068).
            support_outlines: match state.entry(uid).map(|f| &f.def) {
                Some(
                    crate::features::FeatureDef::SupportRegions(_)
                    | crate::features::FeatureDef::InfillZones(_),
                ) => result
                    .result(uid)
                    .and_then(|r| r.output.as_ref())
                    .and_then(|o| o.inputs.as_ref())
                    .map(|inputs| inputs.edges.clone())
                    .unwrap_or_default(),
                _ => Vec::new(),
            },
            // A fillet weld's corner (mitcad#6571).
            weld_corner: result
                .result(uid)
                .and_then(|r| r.output.as_ref())
                .and_then(|o| o.inputs.as_ref())
                .and_then(|inputs| inputs.weld.as_ref())
                .and_then(|weld| weld.corner),
            // A loft's connection lines (mitcad#4669).
            preview_lines: result.preview_lines.clone(),
        };
        self.preview = Some(Preview {
            uid,
            state,
            result,
            removed: None,
        });
        Ok(report)
    }

    /// The occurrences a previewed state places elsewhere in the design
    /// than the document does now: each path from the root with its new
    /// placement in the design. Occurrences the preview adds are left out.
    fn moved_occurrences(
        &self,
        state: &DocState,
        result: &Recomputed<K::Shape>,
    ) -> Vec<(Vec<OccurrenceUid>, crate::transform::Transform)> {
        self.moved_placements(state, &result.placements, &result.joints.flexed)
    }

    /// As [`Self::moved_occurrences`], for the occurrences' placements in
    /// their parents (`placements`, else their own; inside flexible
    /// occurrences `flexed`, mitcad#1793) without a recompute (Animate
    /// Joint's frames, mitcad#1701; drags).
    pub(crate) fn moved_placements(
        &self,
        state: &DocState,
        placements: &BTreeMap<OccurrenceUid, crate::transform::Transform>,
        flexed: &crate::joints::Flexed,
    ) -> Vec<(Vec<OccurrenceUid>, crate::transform::Transform)> {
        use crate::transform::Transform;
        struct Walk<'a, K: Kernel> {
            pub doc: &'a Document<K>,
            pub placements: &'a BTreeMap<OccurrenceUid, Transform>,
            flexed: &'a crate::joints::Flexed,
            /// Every component's occurrences at once: a search of the whole
            /// list for each occurrence placed grew with the square of the
            /// occurrences, at every mouse move of a drag (mitcad#6623).
            pub children: BTreeMap<ComponentUid, Vec<&'a crate::assembly::Occurrence>>,
            pub path: Vec<OccurrenceUid>,
            pub out: Vec<(Vec<OccurrenceUid>, Transform)>,
        }
        impl<K: Kernel> Walk<'_, K> {
            /// `now` and `before`: where the parent component is placed in
            /// the preview and in the document (none when it is new).
            fn visit(&mut self, parent: ComponentUid, now: Transform, before: Option<Transform>) {
                if self.path.len() > 64 {
                    return;
                }
                // (The occurrences are the assembly's, not the walk's: the
                // list is taken so that the walk can go on from each.)
                let children = self.children.get(&parent).cloned().unwrap_or_default();
                for o in children {
                    if o.pattern.is_some() && !self.placements.contains_key(&o.uid) {
                        continue;
                    }
                    let placed = crate::joints::flexed_step(self.flexed, &self.path, o.uid)
                        .or_else(|| self.placements.get(&o.uid).copied())
                        .unwrap_or(o.transform);
                    let world = now.after(&placed);
                    let old = before.and_then(|b| {
                        let current = self.doc.state.assembly.occurrence(o.uid)?;
                        (current.parent == parent).then(|| {
                            b.after(
                                &self
                                    .doc
                                    .placement_after(&self.path, o.uid)
                                    .unwrap_or(current.transform),
                            )
                        })
                    });
                    self.path.push(o.uid);
                    if old.is_some_and(|old| !same_placement(&old, &world)) {
                        self.out.push((self.path.clone(), world));
                    }
                    self.visit(o.component, world, old);
                    self.path.pop();
                }
            }
        }
        let mut walk = Walk {
            doc: self,
            children: state.assembly.children_by_parent(),
            placements,
            flexed,
            path: Vec::new(),
            out: Vec::new(),
        };
        walk.visit(
            ComponentUid::ROOT,
            Transform::IDENTITY,
            Some(Transform::IDENTITY),
        );
        walk.out
    }

    /// Lets the preview go, and the tools its evaluations made
    /// (mitcad#6402): every way that ends a preview goes through here.
    pub fn clear_preview(&mut self) {
        self.preview = None;
        self.cache.previewed_tools.clear();
    }

    /// A body after the previewed command.
    pub fn preview_body(&self, uid: BodyUid) -> Option<&K::Shape> {
        self.preview
            .as_ref()?
            .result
            .bodies
            .get(&uid)
            .map(|b| &b.value)
    }

    /// The tool body of the previewed feature (an extrusion before its
    /// boolean).
    pub fn preview_tool(&self) -> Option<&K::Shape> {
        let preview = self.preview.as_ref()?;
        // A split's or trim's extended tool, made for the preview only
        // (mitcad#712), else the feature's own.
        preview.result.preview_tool.as_ref().or_else(|| {
            preview
                .result
                .result(preview.uid)?
                .output
                .as_ref()?
                .tool
                .as_ref()
        })
    }

    /// The pieces the previewed Split Body made before it kept some
    /// (mitcad#2504), also when it kept none; empty for another feature.
    pub fn preview_piece_choices(&self) -> &[crate::features::split_body::PieceChoice] {
        self.preview
            .as_ref()
            .and_then(|preview| preview.result.result(preview.uid))
            .and_then(|r| r.output.as_deref())
            .map_or(&[], |output| output.piece_choices.as_slice())
    }

    /// The previewed definition state, for queries.
    pub fn preview_feature(&self) -> Option<&FeatureEntry> {
        let preview = self.preview.as_ref()?;
        preview.state.entry(preview.uid)
    }
}

/// Whether a feature only places occurrences, so that an edit's preview
/// computes it after the edited feature (mitcad#1860): a suppressed one, or
/// a joint, an as-built joint, a rigid group, a constraint set, a motion
/// link, a move or a captured position of occurrences.
fn places_only(entry: &FeatureEntry) -> bool {
    entry.suppressed
        || (crate::joints::applies(&entry.def) && !matches!(entry.def, FeatureDef::PocketInsert(_)))
        || matches!(
            entry.def,
            FeatureDef::MoveOccurrence(_) | FeatureDef::CapturePosition(_)
        )
}

/// Whether two placements are the same within rounding.
#[doc(hidden)]
pub fn same_placement(a: &crate::transform::Transform, b: &crate::transform::Transform) -> bool {
    let scale = a
        .translation
        .iter()
        .chain(&b.translation)
        .fold(1.0_f64, |m, v| m.max(v.abs()));
    (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-9))
        && (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= 1e-9 * scale)
}

/// Whether two definition states differ only in what is isolated, which a
/// project does not version (P12d); the rest of the display it does
/// (mitcad#7679).
fn isolation_only(a: &DocState, b: &DocState) -> bool {
    a.display.isolated != b.display.isolated
        && a.display.without_isolation() == b.display.without_isolation()
        && DocState {
            display: b.display.clone(),
            ..a.clone()
        } == *b
}

#[cfg(test)]
thread_local! {
    static NAME_TABLES_MADE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times the names of every body were made on this thread so far
/// ([`display_names`]; tests only, mitcad#6623).
#[cfg(test)]
pub(crate) fn name_tables_made_on_this_thread() -> u64 {
    NAME_TABLES_MADE.with(std::cell::Cell::get)
}

/// Display names of every body the timeline creates: the stored name, or
/// the next free `Body<n>` in the order the bodies first appear (also a
/// derived part's names of its source's bodies, mitcad#2909). A solid
/// weld's bead is `WeldBody<n>` with that number (mitcad#6571): the bodies
/// after it go on from it. Names given before stay, a design's from before
/// this too: its welds' beads are `Body<n>` as they were saved.
#[doc(hidden)]
pub fn display_names<S>(state: &DocState, result: &Recomputed<S>) -> BTreeMap<BodyUid, String> {
    #[cfg(test)]
    NAME_TABLES_MADE.with(|n| n.set(n.get() + 1));
    let mut names = state.body_names.clone();
    let mut used: BTreeSet<String> = names.values().cloned().collect();
    let mut next = 1;
    for feature in &result.results {
        let Some(output) = &feature.output else {
            continue;
        };
        for change in output.changes.heads() {
            let crate::recompute::ChangeHead::Set(uid, _) = change else {
                continue;
            };
            if names.contains_key(uid) {
                continue;
            }
            // A machined piece goes by the body it stands for
            // (mitcad#2131): it takes no name of its own.
            if output.owners.get(uid) == Some(&crate::assembly_cut::MACHINED_HOLDER) {
                continue;
            }
            // An Envelope's body is named after its feature (mitcad#1271),
            // which marks it in the browser; `Envelope1 (2)` when that name
            // is a body's already (a copied Envelope keeps its source's
            // name, mitcad#3831).
            let envelope = state
                .entry(uid.feature)
                .filter(|f| matches!(f.def, FeatureDef::Envelope(_)) && uid.index == 0)
                .map(|f| f.name.clone())
                .filter(|name| !name.trim().is_empty());
            if let Some(name) = envelope {
                let name = crate::exchange::unique_name(&name, &mut used);
                names.insert(*uid, name);
                continue;
            }
            // A Split for the print bed's pieces and pins are named after
            // the body it split (mitcad#2691): `Shelf piece 1`.
            let part =
                bed_split::part_name(state, &names, *uid).filter(|name| !used.contains(name));
            if let Some(name) = part {
                used.insert(name.clone());
                names.insert(*uid, name);
                continue;
            }
            // A Wing Structure's rib or spar by what its definition calls
            // it (mitcad#7196).
            let part = output
                .extras
                .wing_structure
                .as_ref()
                .and_then(|structure| structure.part(*uid));
            if let Some(part) = part {
                let name = crate::exchange::unique_name(&part.name, &mut used);
                names.insert(*uid, name);
                continue;
            }
            // The panels, halves and wingtips of a wing with several bodies
            // (mitcad#7196): `Wing1 Panel 2 (mirrored)`.
            let wing = state.entry(uid.feature).and_then(|f| match &f.def {
                FeatureDef::Wing(def) => crate::features::wing::body_name(def, &f.name, uid.index),
                _ => None,
            });
            if let Some(name) = wing {
                let name = crate::exchange::unique_name(&name, &mut used);
                names.insert(*uid, name);
                continue;
            }
            // A weld's bead, the last body its feature makes (a preparation
            // may cut a part in pieces before it).
            let bead = matches!(
                state.entry(uid.feature).map(|f| &f.def),
                Some(FeatureDef::Weld(_))
            ) && output.changes.heads().iter().all(|head| {
                !matches!(head, crate::recompute::ChangeHead::Set(other, _)
                    if other.feature == uid.feature && other.index > uid.index)
            });
            // A propeller's hub and blades are named as what they are
            // (mitcad#7254): `Hub`, `Blade 1`.
            if let Some(name) = propellers::part_name(state, *uid) {
                let name = crate::exchange::unique_name(&name, &mut used);
                names.insert(*uid, name);
                continue;
            }
            // A fan's (mitcad#8138): `Rotor`, `Housing`, `Lid`.
            if let Some(name) = fans::part_name(state, *uid) {
                let name = crate::exchange::unique_name(name, &mut used);
                names.insert(*uid, name);
                continue;
            }
            // The beads and the other bodies are numbered together.
            while used.contains(&format!("Body{next}")) || used.contains(&format!("WeldBody{next}"))
            {
                next += 1;
            }
            let name = if bead {
                format!("WeldBody{next}")
            } else {
                format!("Body{next}")
            };
            used.insert(name.clone());
            names.insert(*uid, name);
        }
    }
    names
}

/// How `Document::push_projections` adds its curves: the source's body
/// (model geometry), its link to another component, whether the
/// projection is linked or a section, whether it is the sketch's automatic
/// face outline (mitcad#2197), and the edit's undo label.
#[doc(hidden)]
pub struct Projecting<'a> {
    pub body: Option<BodyUid>,
    pub link: Option<crate::links::OccurrenceLink>,
    pub linked: bool,
    pub section: bool,
    pub automatic: bool,
    pub label: &'a str,
    /// The new curves are construction geometry (Project with
    /// Construction on, mitcad#2786): guides that bound no profile.
    pub construction: bool,
    /// [`ProjectionTarget::moved`].
    pub moved: bool,
}

/// Where a projection goes and where its source is
/// (`Document::projection_target`).
#[doc(hidden)]
pub struct ProjectionTarget {
    /// The sketch's place in the timeline.
    pub position: usize,
    pub frame: SketchFrame,
    /// The component the source geometry is in.
    pub from: ComponentUid,
    pub link: Option<crate::links::OccurrenceLink>,
    /// From the source's component's coordinates into the sketch's.
    pub to_sketch: Option<crate::transform::Transform>,
    /// A feature after the sketch, rolled back while the sketch is edited,
    /// moves the source relative to the sketch's component (mitcad#6140):
    /// `to_sketch` is from where the view shows it.
    pub moved: bool,
}

// Read-only BOM grouping (mitcad#1176).
pub(crate) mod bom;
pub use bom::{BomNeed, BomRow, PartSignature};

// Print plates: what goes on each plate with counts, the plates' own print
// settings and the plate a body prints on (mitcad#1050).
mod print_plates;
pub use print_plates::PlateChange;
// The nozzle each filament of a plate prints with, by hand (mitcad#6676).
mod print_nozzles;
// What a print job prints with, before Send (mitcad#6372).
mod print_job;
pub use print_job::{JobContent, JobPrint};

// Find Repeated Parts: the copies among a base feature's bodies as
// occurrences of one component (mitcad#1277).
mod repeated_parts;
pub use repeated_parts::{REPEATED_PARTS_TOLERANCE, RepeatedPart, RepeatedParts};
// Envelope: its body takes its source's appearance when added, and a
// linked component shown by its envelope (mitcad#1271).
mod envelope;
// Print plate items, comment targets and drawings' recorded bodies follow
// moved occurrences and renamed bodies (mitcad#1318).
pub(crate) mod follow_paths;
pub(crate) use follow_paths::Follow;
// Linked designs read again while the design is open, and which of their
// files changed (mitcad#1416).
mod link_updates;
pub use link_updates::{BoardLayersLeftOut, LinkState, LinksUpdated, UnreadLinkFile};
// A linked design whose file is not where its link says, and a link's path
// set in place (mitcad#7826).
mod link_paths;
pub use link_paths::{LinkPathChange, LinkPathCheck, LinkPathsSet, MissingLink};
// 3D sketches: started, read and edited in one step (mitcad#1521).
mod spatial_sketches;
pub use spatial_sketches::SpatialEditError;
// A planar sketch turned into a 3D sketch in place (mitcad#1544).
mod sketch_conversion;
pub use sketch_conversion::{PlanarConversion, SketchConversion, SketchConversionError};
// Filament changes at print heights: the schedules, their query, the 3MF
// events and the print colours of a placement (mitcad#1596).
mod filament_changes;
pub(crate) use filament_changes::PrintColors;
// A sheet-metal flange's profile sketch made on its wall, or moved back
// onto it (mitcad#1648).
mod flange_profile;
// Flex items: their routes, their edits and the end ports of pipes and
// Flex items (mitcad#1713).
mod flex;
pub use flex::{EndPortView, FlexLength, FlexTypeWrite, PortsSeen};
// Bend Boards: their hinges and reports.
mod bend_board;
// A bent board's two shapes: its state and the switch between them.
mod board_switch;
pub use board_switch::{BoardState, Switched};
// The direction of gravity (mitcad#1713, Part B).
mod gravity;
// A Flex item let hang (mitcad#1713).
mod flex_hang;
pub use flex_hang::{
    HANG_MOST_SECONDS, HANG_STEP_SECONDS, HangLocked, HangNode, HangState, hang_tolerance,
};
// Linked designs from outside the project: whether a link would be
// followed, and the file copied into the project to link (mitcad#1719).
pub(crate) mod link_copies;
pub(crate) use link_copies::LinkedCopies;
pub use link_copies::{
    LINK_COPY_FOLDER, LinkCheck, LinkCopy, check_link, copy_link_into_project, designs_linking,
    designs_to_bring, link_back,
};
// Flexible subassemblies: an occurrence whose component's joints move in
// its parent's solve (mitcad#1793).
mod flexible;
pub use flexible::HeldFreePart;
// The materials and appearances a linked design gives the bodies of the
// component that links it, followed when the link is read again
// (mitcad#1921).
mod linked_looks;
// The materials and appearances of BUILD parts' bodies, followed with their
// parts' rows and options (mitcad#6280).
mod build_looks;
// What a linked design's body takes from its source, for a Material edit
// sent to the source (mitcad#3365).
pub use linked_looks::SourceMaterial;
// Acknowledged warnings: a feature's warning the user has seen, no longer
// shown as one until it changes (mitcad#1935).
mod acknowledged_warnings;
// A component's Kind in a Bill of Materials, and the Sheet Metal list
// (mitcad#1980).
mod bom_kind;
pub use bom_kind::{ComponentKind, SheetMetalRow};
// Convert Solids to Sheet Parts: the plates of a design found and converted.
mod sheet_parts;
pub use sheet_parts::{PlateCandidate, PlateLimits, PlateState, SheetPartsConverted};
// A component's BOM Structure and the Bill of Materials' structured and
// parts-only views (mitcad#1985).
mod bom_structure;
pub use bom_structure::{BomStructure, BomView, BomViewList, BomViewRow};
// The components a Bill of Materials counts as one part (mitcad#7319).
mod bom_parts;
pub use bom_parts::{EqualPart, EqualParts};
// Library parts with other values than their row sets (mitcad#8163).
mod modified_parts;
pub use modified_parts::{Modified, ModifiedValues, RowDimension, same_modification};
// Hidden parents of new content: the occurrences that keep a component out
// of sight, shown again by the commands that add to it (mitcad#1995).
mod hidden_parents;
// Panelize's panels: their materials, components and names (mitcad#2005).
mod panelize;
// Sections of a mesh body into sketches, one or a series (mitcad#1871).
mod mesh_sections;
pub use mesh_sections::{MAX_SECTIONS, MeshSectionRequest, MeshSections, SectionTarget};
// Linked parts of a design (mitcad#2130).
mod link_parts;
pub use link_parts::{
    LinkPartNode, LinkPartReads, LinkPartRow, LinkPartsInput, LinkPartsSet, LinkPartsTree,
};
// Selection sets: named links to bodies, occurrences and features
// (mitcad#2192).
mod selection_sets;
pub use selection_sets::{SelectionSet, SetMember};
// Features that follow a feature whose operation an edit changed: a Join
// edited to New Component takes the fillets on its edges along
// (mitcad#2185).
mod operation_follow;
pub use operation_follow::OperationFollow;
// Components not for print services: the library flag a part keeps in the
// design, and which bodies a print service may take (mitcad#2214).
mod print_service;
pub use print_service::PrintServiceBlock;
// Point clouds: scanned points kept as a reference, and Point Cloud
// Deviation (mitcad#2240).
pub(crate) mod point_clouds;
pub use point_clouds::{
    CloudColors, CloudData, CloudInsert, CloudPoints, CloudSource, DEFAULT_DEVIATION_TOLERANCE,
    DEFAULT_MAX_SAMPLES, DEFAULT_WORST, Deviation, DeviationPoint, MAX_SAMPLES, PointCloud,
    PointCloudDeviation, check_deviation_settings,
};
// A whole design linked with its components, joints, rigid groups and
// grounding, read only (mitcad#2209).
mod link_tree;
// A feature added under a uid of the caller's: an exported script's
// features keep their uids (mitcad#2245).
mod feature_uids;
// Sketches' equation curves follow renamed parameters (mitcad#2237).
mod equation_curves;
// Decals: images put on planar, cylindrical and conical faces of bodies,
// following the faces (mitcad#2244).
mod decals;
pub use decals::{DEFAULT_DECAL_OPACITY, Decal, DecalEdit, DecalMesh, DecalSurface, DecalTarget};
// Exploded views of assemblies: their commands, Auto Explode and the
// explode worked out (mitcad#2113).
mod explode;
pub use explode::{ExplodePart, ExplodePlacements, ExplodeState, ExplodeTrail, ResolvedStep};
// Edit in Place: a linked component edited inside the assembly that holds
// it, saved to its design's file (mitcad#2321).
mod edit_in_place;
pub use edit_in_place::{InPlaceContext, InPlaceMode, InPlaceSource};
// The drawing book: drawings of the design and of its linked designs
// printed as one job (mitcad#2448).
mod drawing_book;
pub use drawing_book::{
    BookDrawing, BookEntry, BookSource, DrawingBook, SourceDrawing, SourceView,
};
// Construction sets: named Browser groups of a component that collect new
// sketches, construction geometry and surface bodies while active
// (mitcad#2514).
mod construction_sets;
pub(crate) use construction_sets::check_construction_sets;
pub use construction_sets::{ConstructionMember, ConstructionSet, construction_kind};
// Minimum Distance analyses (mitcad#2519).
pub use analyses::{MinimumDistanceAnalysis, check_clearance, check_distance_pick};
// Surface quality analyses: Zebra, Curvature Map, Isocurve Analysis and
// Environment Map kept in the document (mitcad#2517).
mod surface_analyses;
// Silhouette Curve from a Draft Analysis (mitcad#8108).
mod draft_silhouette;
// Profiles' ends cut to faces: moved after them, left when they go
// (mitcad#8196).
mod end_trims;
pub use surface_analyses::{
    CurvatureAnalysis, DEFAULT_ISOCURVES, DEFAULT_ZEBRA_STRIPES, DEFAULT_ZEBRA_WIDTH,
    EnvironmentAnalysis, IsocurveAnalysis, MAX_ISOCURVES, MAX_ZEBRA_STRIPES, SurfaceTarget,
    ZebraAnalysis, check_isocurve_count, check_limit, check_zebra_settings,
};
// Accessibility Analysis kept in the document (mitcad#2638).
mod accessibility_analyses;
pub use accessibility_analyses::{
    AccessMethod, AccessibilityAnalysis, check_obstacle_pick, check_tool_radius,
};
pub use analyses::approach_json;
// Replace Component: a component swapped for another design, library part
// or component, its joints re-pointed (mitcad#2640).
mod replace_component;
pub use replace_component::{
    PartShape, ReplaceMatch, ReplaceOptions, ReplaceWith, ReplacedComponent, ReplacedReference,
    is_import_replacement_path,
};
// Interference checks kept in the document (mitcad#2664).
pub use analyses::{InterferenceAnalysis, InterferenceBody};
// Typed and published parameters, their form properties and the design's
// form (mitcad#2691).
mod parameter_forms;
pub use parameter_forms::{
    Allowed, AllowedValue, FieldEdit, Form, FormField, FormSection, GroupEdit, TriedForm,
};
// Split for the print bed: the printer's bed it reads, its pieces' names
// and the alike pieces a print plate counts (mitcad#2691).
mod bed_split;
// A design linked with its components and options: a row and values of
// its own, followed in place (mitcad#2695).
mod link_tree_options;
// Inserted configurable components shared by their values, one occurrence
// in other values, values kept per occurrence and the component's form
// (mitcad#2691).
mod component_reuse;
pub use component_reuse::{ComponentForm, OptionsOnce, VariantFamily};
// Thickness Analysis kept in the document (mitcad#2639).
mod thickness_analysis;
pub use thickness_analysis::{
    LimitSource, ThicknessAnalysis, ThicknessLimits, ThicknessScale, check_thickness_limits,
};
// Simulation studies: their commands, checks and solving (mitcad#1335).
mod simulation;
pub use simulation::{
    JobBody, PreparedSimulation, SimulationResults, SimulationSolveJob, SolveReport,
};
// Purchased items of a design: rows of what is bought or cut beside its
// bodies, quantities and lengths by expressions of its parameters
// (mitcad#2913).
mod purchased_items;
pub use purchased_items::{
    EvaluatedItem, MAX_PURCHASED_QUANTITY, PurchasedItem, PurchasedItemEdit, PurchasedRow,
};
// Contacts of simulation studies found on the design (mitcad#3283).
mod simulation_contacts;

/// Whether a feature's result needs the place of an edge its definition
/// names (mitcad#4547, `Document::edge_places_to_save`): it found the
/// name under another name, or as a tie it could not settle. None when
/// the result says nothing about it (suppressed, rolled back).
pub(crate) fn needs_edge_place<S>(
    result: &crate::recompute::FeatureResult<S>,
    edge: &crate::topo::EdgeName,
) -> Option<bool> {
    let name = edge.to_string();
    match &result.status {
        FeatureStatus::Suppressed | FeatureStatus::RolledBack => None,
        FeatureStatus::Failed(error) => {
            // (The texts of `renamed::ambiguous` and `renamed::warning`.)
            let ambiguous = [name.as_str(), crate::notice::AMBIGUOUS_AFTER].concat();
            Some(error.detail.contains(&ambiguous) || error.message.contains(&ambiguous))
        }
        FeatureStatus::Ok => {
            let renamed = ["edge ", name.as_str(), " found as "].concat();
            Some(result.warnings().iter().any(|w| w.starts_with(&renamed)))
        }
    }
}

/// The results of `result`, a recompute of `state`, that `store` takes
/// ([`Document::write_results`]), their shapes as the kernel writes them:
/// with `min_time`, those not written yet whose evaluation took at least
/// that long or that are worth storing although quicker, marked written;
/// without, all. It ends before the next result once `stop` says so.
fn results_to_write<K: Kernel>(
    kernel: &K,
    state: &DocState,
    result: &Recomputed<K::Shape>,
    store: ResultStore,
    min_time: Option<Duration>,
    stop: &dyn Fn() -> bool,
) -> ResultWrites {
    let start = Instant::now();
    let mut writes = ResultWrites::default();
    let params = &state.parameters;
    // (By uid at once: a search per result was quadratic.)
    let entries: HashMap<FeatureUid, &FeatureEntry> =
        state.features.iter().map(|f| (f.uid, &**f)).collect();
    for result in &result.results {
        if stop() {
            break;
        }
        let Some(output) = &result.output else {
            continue;
        };
        if output.result.is_err() || (min_time.is_some() && output.persisted.get()) {
            continue;
        }
        let Some(entry) = entries.get(&result.uid).copied() else {
            continue;
        };
        // A parameter renamed since the evaluation: its version holds
        // the old name, and the file would be found by neither.
        if !store::takes(entry, output) || def_fingerprint(&entry.def, params) != output.def_fp {
            continue;
        }
        // A quick result, when restoring it is cheaper than evaluating
        // it again (mitcad#882).
        let quick = min_time.is_some_and(|min| output.time < min);
        if quick && !store.worth_storing(output.time, store::shape_memory(kernel, output)) {
            continue;
        }
        match store.prepare(kernel, entry, output, params) {
            Ok(pending) => {
                if min_time.is_some() {
                    output.persisted.set(true);
                }
                writes.pending.push((pending, quick));
            }
            Err(error) => {
                writes.report.failed += 1;
                writes.report.errors.push(error);
            }
        }
    }
    writes.report.time = start.elapsed();
    writes.store = Some(store);
    writes
}

/// Results taken from a document for its result store
/// ([`Document::take_results_to_write`], mitcad#1796), written by
/// [`ResultWrites::write`] on any thread.
#[derive(Debug, Default)]
pub struct ResultWrites {
    pub store: Option<ResultStore>,
    /// Each result and whether it is a quick one (mitcad#882).
    pub pending: Vec<(store::PendingResult, bool)>,
    /// What taking them found (results the kernel could not write) and
    /// how long it took.
    pub report: PersistReport,
}

impl ResultWrites {
    /// The results taken, to be written.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Writes the results taken to the store; what was written (its time
    /// that of taking them and writing them).
    pub fn write(self) -> PersistReport {
        self.write_until(&|| false)
    }

    /// [`ResultWrites::write`], stopped before the next result once `stop`
    /// says so (a linked design's read that is cancelled, mitcad#6131).
    fn write_until(self, stop: &dyn Fn() -> bool) -> PersistReport {
        let start = Instant::now();
        let mut report = self.report;
        if let Some(store) = &self.store {
            for (pending, quick) in self.pending {
                if stop() {
                    break;
                }
                match store.finish(pending) {
                    Ok((bytes, shapes)) => {
                        report.results += 1;
                        report.quick += usize::from(quick);
                        report.shapes += shapes;
                        report.bytes += bytes;
                    }
                    Err(error) => {
                        report.failed += 1;
                        report.errors.push(error);
                    }
                }
            }
        }
        report.time += start.elapsed();
        report
    }
}
// Printed circuit boards linked from their .kicad_pcb files (mitcad#2648):
// the board's design built from the file, and the link that reads it.
mod board_design;
mod board_link;
pub use board_link::{BoardInsert, BoardInserted, is_board_path};
// MitCad's folders for the variables of boards' 3D model paths (mitcad#3110).
pub use board_design::{board_model_folders, set_board_model_folders};
// Library designs of several parts (mitcad#2909): a component per part,
// the parts' options shared.
mod design_parts;
// New bodies made from a body (a pattern's copies, Move/Copy's, a split's
// pieces) show and weigh as it does until they get a material or an
// appearance of their own (mitcad#3103).
mod made_from;

// The faces of linked designs followed when their files are read again
// (mitcad#3087): references stay on their faces when a linked body lists
// its faces in another order; by their names in the source first, and
// what a read would leave broken (mitcad#3643).
mod linked_faces;
pub use linked_faces::{BrokenByLink, BuiltPart};

// Bolts of simulation studies resolved on the design: a bolt body's
// pretension section from its shank, a bolt connector's modulus
// (mitcad#3278).
mod simulation_bolts;
// The design's precision of masses, areas and volumes in Physical
// Properties and title blocks (mitcad#3189).
mod physical_decimals;
pub(crate) use physical_decimals::check_physical_decimals;

// Property forms: named, reusable fields that fill in typed properties on
// components and occurrences (mitcad#3247).
mod property_forms;
pub(crate) use property_forms::checked_forms;
pub use property_forms::{FieldProblem, FormEditor, PropertyForm, PropertyFormField};

// How the design shows lengths: decimals, fractional inches or feet and
// fractional inches (mitcad#3252).
mod length_display;
pub use length_display::{
    AlternateUnits, DEFAULT_FRACTION_PRECISION, DIMENSION_UNITS, DimensionDisplay,
    FRACTION_PRECISIONS, LengthDisplay, check_alternate_units, check_fraction_precision,
    fractional_length_text,
};

// The decimal places sketch lengths are shown with, one choice for each
// length unit of the design (mitcad#3401).
mod sketch_length_decimals;
pub(crate) use sketch_length_decimals::{
    MAX_SKETCH_LENGTH_DECIMALS, check_sketch_length_decimals, sketch_decimals_unit,
};
// The starting display of a new design's sketch numbers and a change of
// a design's: lengths and angles, places and trailing zeros (mitcad#3618).
pub(crate) use sketch_length_decimals::{
    DEFAULT_SKETCH_ANGLE_DECIMALS, check_sketch_angle_decimals,
};
pub use sketch_length_decimals::{SketchDisplay, SketchDisplayChange};

// Circular references of assembly projections through other designs
// (mitcad#3557): a placement of the design inside another design, or a
// design whose own projections come back to it.
pub(crate) mod assembly_projection_cycles;

// Designs without bodies linked for their sketches and construction
// geometry (mitcad#3537). Its sketch copy also makes a sketch's section's
// design (mitcad#5762, `build/sketch_section.rs`).
pub(crate) mod link_references;

// Save as Single Body: the solids an assembly or an occurrence shows as
// one body of a design file of its own (mitcad#3421).
mod single_body;
pub use single_body::{SavedSingleBody, SingleBodyPlan};
// Curvature Comb kept in the document (mitcad#3636).
mod curvature_comb_analysis;
pub use curvature_comb_analysis::{
    CombPick, CurvatureCombAnalysis, check_comb_limit, check_comb_settings,
};

// Sketch profiles of other components kept through copies, reparenting,
// moves into components, Save Component and Replace Component
// (mitcad#3585).
pub(crate) mod profile_links;

// A new linked subassembly starts Flexible when its mechanism can move
// (mitcad#3608).
mod flexible_default;

// Undo and redo that keep the results where the step changes nothing
// evaluation reads: names, the active component, empty components
// (mitcad#3631).
mod history_reuse;

// The names a linked design gives its bodies, followed when the link is
// read again (mitcad#3623).
mod linked_names;
// Assembly Pose: occurrences posed for the session apart from the design,
// and their Assembly Pose turned on and off (mitcad#3494).
mod assembly_poses;

// Positions of an assembly: Capture Position, Show Position and
// projections that see their source in a saved Position (mitcad#3395).
mod assembly_positions;
pub(crate) use assembly_positions::position_definition;

// Bolts of simulation studies found on the design: library fasteners and
// bodies with modelled threads through two clamped bodies (mitcad#3355).
mod simulation_bolt_finder;

// Simulation studies' bodies placed in the design as their occurrences
// place them (mitcad#3883).
mod simulation_placement;

// Projection Link of projected geometry turned off and on, and Project
// with Projection Link off that remembers its source (mitcad#3836).
mod projection_link;

// The numbers of a linked design's bodies kept by where each body comes
// from when the file is read again (mitcad#3800).
mod linked_numbers;

// Component and body names given by text formulas of the parameters,
// followed when what they read changes (mitcad#3861).
mod name_formulas;
pub use name_formulas::{NameFormula, NameFormulas};

// Symmetry Check kept in the document: faces by their mirror images in a
// plane (mitcad#3867).
mod symmetry_analysis;
pub use symmetry_analysis::{
    DEFAULT_SYMMETRY_TOLERANCE, MIN_SYMMETRY_TOLERANCE, SymmetryAnalysis, SymmetryPlane,
    SymmetryPlaneMode, check_symmetry_tolerance,
};

// Print Regions' colours as appearances of the bodies it makes
// (mitcad#3837).
mod print_region_looks;

// What the component that holds a joint's picks allows: a linked holder,
// Flexible placements between it and the active component (mitcad#4005).
mod joint_holder_reach;
pub use joint_holder_reach::{FlexRoute, HolderReach, linked_owner};

// An open edge of a surface body projected into a sketch, kept by its
// opening and a point, and the Sketch tab's Blend Curve from a model edge
// (mitcad#4138).
pub(crate) mod free_edge_projection;

// Setback Corners refused with nothing changed when the geometry refuses
// them, and every body's corners for the panel (mitcad#4000).
pub(crate) mod setback_refusal;
pub use setback_refusal::SetbackCorner;

// The texture sets fetched for library appearances, embedded in the
// design without an undo step (mitcad#4092).
mod library_textures;

// Copy and Paste of bodies between designs, and Insert as a Copy of chosen
// parts (mitcad#4094).
mod body_paste;
pub use body_paste::{CopiedBodies, CopiedBody, CopiedFaceMaterial, PastedBodies};
mod copy_parts;
// Copy of components with their history for Paste New in another design
// (mitcad#8101).
mod component_paste;
pub use component_paste::{CopiedComponents, PastedComponents};

// Mount setup of any component: its mount face and holes as mount frames
// (mitcad#4345).
mod mount_setup;
pub use mount_setup::slot_centre;
pub use mount_setup::{
    MOUNT_FACE, MOUNT_HOLE, MOUNT_TOLERANCE, MountFace, MountHole, MountSetupDone, MountSetupInput,
    NEEDS_SOLID, same_hole_diameter,
};
// A shaft mounted into a hole (mitcad#4605).
pub use mount_setup::{MountShaft, SHAFT_FACE, ShaftHole};

// A body's own grain direction, set by picking an edge or an axis
// (mitcad#4366).
mod body_grain;

// Thread libraries of one's own: the design's copies of their sizes, updates,
// conflicts and the Thread Library window's operations (mitcad#4520).
mod thread_library;
pub use thread_library::{
    DuplicateSource, SizeFields, ThreadCopy, ThreadLibraryWrite, ThreadUpdate, export_thread_list,
};

// Where a sketch of a component placed several times was made, saved with
// the design (mitcad#4478).
mod sketch_places;

// A simulation study's supports, loads and contacts drawn in the view
// (mitcad#3881).
mod simulation_glyphs;
// Topology studies: their obstacles' surfaces and the optimised shape made
// a body of the design (mitcad#3281).
mod simulation_topology;
// A study's beams' joints read from BUILD and its shells' mid-surfaces from
// the sheet metal model (mitcad#4809).
mod simulation_joints;
pub use simulation::topology_stopped;
pub use simulation_topology::TopologyBody;
// Property values that refer to parameters and other properties, and a
// linked design's properties on the component that links it
// (mitcad#4504).
mod linked_properties;
mod property_references;
// A linked design's policy on the component that links it (mitcad#6600).
mod linked_policy;
// The name of a component linked from a design file: its design's, or its
// own (mitcad#7917).
mod linked_component_names;

// The caps of an Extrude or a Revolve keep their places when an edit
// changes it between one side and two (mitcad#4560).
mod cap_sides;

// Copies of a component that keep sharing the components placed below
// it that nothing makes differ (mitcad#4905).
mod shared_copies;
// Why such a copy copies a component (mitcad#4979).
pub use shared_copies::SharingBlocker;

// Optimize Design: the resources nothing in the design uses, their sizes
// in the file and their removal in one undo step (mitcad#5143).
mod unused_resources;
pub use unused_resources::{RemovedResources, ResourceKind, ResourceRef, UnusedResource};

// The results a sketch edit rolls back, held until the timeline rolls
// forward again (mitcad#4952, GitHub mitcad/Mitcad#1676).
mod held_results;
// Where the components are shown during a sketch edit (mitcad#6125).
mod held_placements;

// The results a copy of another design takes from it (mitcad#6081).
mod copied_results;
pub(crate) use copy::CopyNames;

// Simulation supports' and loads' directions in a chosen coordinate system
// (mitcad#5178).
mod simulation_frames;

// Movement levels of components (mitcad#5279): the window's level and the
// design policy's `movement`, which the commands that move components keep.
mod movement;

// Paths of a Pipe, a Sweep or a Loft along curves of another component
// frozen when the component is saved as a design (mitcad#5438).
mod path_links;

// Joints and motion links named after their type, and renamed when an edit
// changes it, as the command asks (mitcad#5485).
mod kind_names;
pub(crate) use kind_names::is_joint_kind_name;

// The name a feature takes when none is given, for a panel's name field
// (mitcad#6699).
mod default_names;
pub use default_names::NameWords;

// Mirrored components of Mirror of components (mitcad#5521): a component
// symmetric about none of its own planes gets a new component that is its
// mirror image.
mod mirrored_components;

// Profile hashes kept per sketch evaluation (mitcad#5714): the `profiles`
// query's and the application's profile stamps, made once per sketch output.
mod profile_hashes;
pub use profile_hashes::ProfileHashKind;

// Display States (mitcad#5530): the display saved by name in the design
// file; and View › Show's finer kinds, also in one occurrence and below it.
mod display_states;
pub use display::{HiddenFolders, HiddenKinds, ShowKind};
pub use display_states::{DisplayStateUsers, SavedDisplay};

// The parameters behind driven dimensions of linked projections
// (mitcad#5756): Edit Parameters names the linked design's parameter beside
// the dimension that measures a projection of its sketch's circle.
mod link_parameter_names;
pub use link_parameter_names::SourceParameter;

// The user parameters of linked skeleton designs, read-only here and
// followed on Update Link (mitcad#6566).
mod linked_parameters;
pub use linked_parameters::LinkedParameter;
// Their numbers that saved files have had are not given again after an undo
// (mitcad#6876), nor those of features and occurrences (mitcad#6877) and
// of components (mitcad#6879).
mod parameter_numbers;

// Appearances that follow features' faces (mitcad#5754): the link of a
// feature and an appearance, and the faces the feature identifies at the
// marker, which the Timeline's hover shows too.
mod feature_appearances;
pub use feature_appearances::FeatureFaces;

// The design sketch's commands on a drawing sketch (mitcad#5837): sketch
// edits of a uid no feature has go to a definition the model api holds.
mod sketch_redirect;
pub use sketch_redirect::SketchRedirect;

// When components were made and copied, where no feature says so
// (mitcad#6671): entries between the timeline's features.
mod timeline_entries;
pub(crate) use timeline_entries::TimelineEntryFile;
pub use timeline_entries::{TimelineEntryKind, TimelineEntryView};

// Faces that show the appearance of the body they came from: Combine's
// Keep Appearances (mitcad#5759).
mod kept_looks;
pub use kept_looks::{KeptFaceLook, PreviewFaceLook};

// Where a drag of a joint's offset snaps (mitcad#5789).
pub use joints::{OffsetSnap, OffsetSnaps};

// Drawing Only designs (mitcad#5815): no model geometry on any route, linked
// into an assembly without bodies, no part in its Bill of Materials, and
// the designs that use one, whose drawings its sheets show.
mod drawing_only;
pub use drawing_only::UsingDesign;

// The eye of an occurrence's Origin folder: a component's origin drawn
// where the occurrence places it while the component is not active
// (mitcad#6001).
mod occurrence_origins;
// Design Instructions for AI assistants (mitcad#5776): Markdown kept in the
// design file, apart from the comments.
mod design_instructions;
pub use design_instructions::{
    MAX_DESIGN_INSTRUCTIONS, check_instructions, normalized_instructions,
};
// The Notebook (mitcad#8137): pages, their to-dos and links, Named Places.
mod notebook;
pub use notebook::{
    ChosenLink, ImportedPage, ImportedTodo, LinkItem, LinkNow, LinkedNotebook, LinkedPage, NewFile,
    PageAuthor, PageContent, todo_name,
};
// The computed File name: the design's file name and a linked component's
// (mitcad#6006).
mod file_names;
pub(crate) use file_names::file_stem as file_stem_of;

// A named component's first body takes the component's name and follows
// its renames (mitcad#5791).
mod component_body_names;
// Mass property overrides (mitcad#5822): a measured mass, center and
// inertia for a body, a component's definition or one occurrence, which
// Physical Properties, the Center of Mass marker, Property Sets, the bill
// of materials, drawings and URDF links count instead of the calculated
// values.
pub(crate) mod mass_overrides;
pub(crate) use mass_overrides::MassOverrideFile;
mod linked_masses;
pub use linked_masses::LinkedMass;
pub use mass_overrides::{
    AppliedMass, MassOverride, MassTarget, ResolvedMass, check_center as check_mass_center,
    check_inertia as check_mass_inertia, check_mass, overridden_properties,
    placed_properties as placed_mass_properties, principal as principal_inertia,
};

// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818): the window's runtime context and
// the rows asked about.
mod constraint_questions;
pub use constraint_questions::ConstraintBreak;

// Surface Type Analysis kept in the document: faces by the type of their
// surface (mitcad#5960).
mod surface_type_analysis;
pub use surface_type_analysis::{SurfaceClass, SurfaceTypeAnalysis};

// Linked designs evaluated with the document's result store, and what
// their reads did (mitcad#6131).
mod linked_results;
pub use linked_results::LinkedWork;

// The material a previewed cut removes from each body it changes
// (mitcad#6251): what a display marks as removed, not the whole tool.
mod removed_material;
pub use removed_material::{RemovedFrom, RemovedMaterial};

// Shaft grooves as a ring, a key or a callout meets them (mitcad#6397):
// the groove a pick is on, its standard, and a placed part's options bound
// to its size and length.
mod grooves;
pub use grooves::GroovePlace;

// Print Strength studies (mitcad#5986): the print values a study reads from
// its body's print settings, its material and its solve's inputs.
mod simulation_printed;

// Infill Zones (mitcad#6068): the one that counts for a body, its shares and
// mean density, and Use in Print Settings of a study's optimised infill.
mod infill_zones;
pub use infill_zones::{EffectiveZones, UsedInfill, UsedZone};
// The bodies that print 100 % infill in a pattern that does not work at it
// (mitcad#7719).
mod full_infill;

// Propeller studies (mitcad#6074): their blades, their calculation and their
// load on a strength study.
mod simulation_propeller;
// Aircraft Load: an aircraft study's air loads in a strength study
// (mitcad#8144).
mod simulation_aircraft_load;
pub use simulation_propeller::{
    PreparedPropeller, PreparedRotor, PropellerLoadSource, PropellerReport, PropellerSession,
    PropellerSolveJob, RotorReport, RotorSolveJob,
};
// Wind turbine studies (mitcad#8139): where the wind comes from, and their
// calculation by the propeller studies' job.
mod simulation_wind_turbine;
pub use simulation_wind_turbine::{PreparedWindTurbine, WindTurbineReport, WindTurbineSolveJob};
// Fan studies (mitcad#8138): their fan, their calculation by the same job, and
// their curves in cooling studies.
mod simulation_fan;
pub use simulation_fan::{FanReport, FanSolveJob, PreparedFan};
// Airflow studies (mitcad#6076): the bodies' surfaces, the results' key and
// the solve, with results of their own.
mod simulation_airflow;
pub use simulation_airflow::{AirflowReport, AirflowResults, AirflowSolveJob, PreparedAirflow};

// Cooling studies (mitcad#6431): their bodies, fans and vents, their solve and
// its heat transfer coefficients in a thermal study.
mod simulation_cooling;
pub use simulation_cooling::{
    CoolingReport, CoolingSolveJob, PreparedCooling, StudyCoolingResults, UsedCoefficients,
};

// Pump studies (mitcad#6075): their impeller and their calculation.
mod simulation_pump;
pub use simulation_pump::{PreparedPump, PumpReport, PumpSession, PumpSolveJob};

// Aerodynamics studies (mitcad#6073): the aircraft read off its bodies, its
// balance and its calculation.
mod simulation_aerodynamics;
pub use simulation_aerodynamics::{
    AerodynamicsReport, AerodynamicsSession, AerodynamicsSolveJob, AircraftSkin,
    PreparedAerodynamics, StudyAircraft,
};
// Test flights of a study's aircraft (mitcad#6077).
mod simulation_flight;
// Flow studies' parameters and kept results, and a parameter's range solved
// on a copy of the design (mitcad#6123).
mod simulation_kept;
pub use simulation_kept::{KeptValues, PresentResult};
mod simulation_range;
pub use simulation_range::{
    RangeEnd, RangeEstimate, RangeParameter, RangeProgress, RangeRow, SimulationRangeJob,
    SolveTimes, StudyRange,
};
// Loads that point by the design's geometry, and a study's mesh made and
// estimated before its solve (mitcad#6149).
mod simulation_directions;
mod simulation_job_reading;
mod simulation_mesh;
pub use simulation_mesh::{
    GeneratedMesh, MeshEstimate, MeshEstimateBody, MeshEstimateJob, PreparedMesh, SimulationMeshJob,
};
// A study's areas and liquids in the design (mitcad#6151).
mod simulation_conditions;
// Fatigue studies (mitcad#6150): their static study, its bodies' S-N curves
// and their calculation.
mod simulation_fatigue;
pub use simulation_fatigue::{
    FatigueProgress, FatigueReport, FatigueSession, FatigueSolveJob, PreparedFatigue,
};

// A part sized by the diameter of the hole it is placed in (mitcad#6398),
// or by its thread; what a hole and those in line behind it ask for
// (mitcad#6920).
mod hole_way;
mod mount_size;
// The mount frame that fits what was picked, and what a pick offers at a
// round end (mitcad#7310).
mod mount_choice;
mod mount_ends;
pub use mount_choice::{EndSides, FrameBy, FrameChoice, FrameChosen};

// The threads of the bodies: the `threads` query's list, and mating
// cosmetic threads for the interference check, with those of linked designs
// (mitcad#6575).
mod cosmetic_threads;
// How far threads reach past their ends (mitcad#6703).
mod thread_ends;
mod threads;
pub use cosmetic_threads::{BodyThreads, FaceThreads, LinkedThreads, Unthreaded};
pub use hole_way::HoleFrom;
pub use mount_size::{FittedSize, HOLE_CLEARANCE, MountSize, SizedBy, SizedFrame};
pub use mounts::HoleFrame;

// The axes of a study's supports and loads that follow the design.
mod simulation_axes;

// Loudspeaker studies (mitcad#7998): their drivers, the air of their box, Box
// Response at once, and the longer solves of the air, the walls and the sound
// around the box.
mod simulation_loudspeaker;
mod simulation_loudspeaker_solve;
pub use simulation_loudspeaker::{StudyBox, Tuned};
pub use simulation_loudspeaker_solve::{
    LoudspeakerProgress, LoudspeakerReport, LoudspeakerSolveJob, LoudspeakerStage,
    PreparedLoudspeaker, ResponsePage,
};

// The components' degrees of freedom, kept while what they are worked out
// from stays the same (mitcad#6427).
mod dof_reports;

// Where Undo or Redo would leave a drawing's sheet, asked before the step
// runs (mitcad#6420).
mod sheet_after_step;

// Modeled Threads of library components (mitcad#6716).
mod library_threads;
mod linked_thread_list;
use library_threads::check_modeled_threads;

// A hub spline whose mate is another component's shaft spline, frozen when
// the hub is saved as a design (mitcad#6486).
mod spline_mate;

// A 3D sketch's links to other components frozen when its component is
// saved as a design (mitcad#6459).
mod spatial_links;

// Image references, gravity, the CAM, mass overrides, View › Show per
// occurrence and flexible occurrences' joint values follow the moves
// (mitcad#6507).
mod follow_placed;

// What is kept beside the timeline about occurrences whose bodies become
// bodies of their component: Replace with a Link, Flatten (mitcad#6508).
pub(crate) mod taken_in;

// Remove Component: ending a placement at the timeline marker, and the
// assembly without the placements ended there (mitcad#8216).
mod remove_component;

// Where CAM's picks lie, which the model asks too (mitcad#6669), apart from
// CAM's commands above the model (mitcad#6409).
mod pick_places;

// The material a CAM setup's stock is made of, from the body or picked
// (mitcad#7215): every edit settles the words of older designs.
mod stock_words;
pub use stock_words::StockFound;

// What the analyses name, for all that rewrites it, and the simulation
// studies followed through copies, moves and renames (mitcad#6512).
mod analysis_references;
mod follow_studies;

// Sections and directions on geometry that Move Features into a Component
// builds in other coordinates stay where they were (mitcad#6520).
mod held_analyses;

// The linked, library, BUILD and sheet metal components that Flatten keeps
// placed, one for each of their placements (mitcad#6654).
pub(crate) mod kept_placements;

// The Redo steps kept across an import that may be taken back as a whole
// (mitcad#6674).
mod redo_aside;
pub use redo_aside::RedoAside;

// Which formulas kept beside the parameters read a table of the design, and
// its rename in Equation Curves and linked designs' options (mitcad#6687).
mod table_readers;

// The material new designs start with (mitcad#6570).
mod start_material;
pub use start_material::StartMaterial;

// Keep as Placement: a Move of components taken out of the timeline, its
// place kept as the components' own (mitcad#6688).
mod fold_move;

// Which names' formulas, Equation Curves and linked designs' options use a
// parameter of the design (mitcad#6697).
mod parameter_readers;

// A large design's names and used parameters are looked up once
// (mitcad#6623).
#[cfg(test)]
mod lookups_6623_tests;

// What failed in a linked design when it was read, kept with its link and
// named with the reason (mitcad#6946, mitcad#7658).
mod unbuilt_bodies;

// Sketch blocks another design's sketches bring, and the blocks' numbers
// (mitcad#6935).
mod brought_blocks;

// Trim, Extend, Break and Offset of 3D sketch curves (mitcad#6979).
mod spatial_cuts;
// How a pattern built its copy of a hole, for the copy's callout
// (mitcad#6723).
mod copied_holes;
pub use copied_holes::{CopiedHole, thread_words};
// The bores of tapped holes, and of their copies, as they were before their
// threads (mitcad#7246).
mod threaded_bores;
pub(crate) use threaded_bores::wall_levels;
pub use threaded_bores::{ThreadedBore, wall_under_thread};
// The threads on the walls of holes, for CAM (mitcad#7247).
pub(crate) use threads::{Listing as ThreadListing, Missed as ThreadMissed};
pub use threads::{ThreadStart, WallThread, WallThreads};
// The size of a thread in a body scaled after it (mitcad#7249).
mod scaled_threads;

// What the previewed Rebuild Surface did (mitcad#6976).
mod rebuilt_faces;
// Sheet rules kept in libraries: the design's copies, their updates and
// detaching, and the Sheet Rules Library window's operations (mitcad#6984).
mod sheet_rules_library;
pub use sheet_rules_library::{
    DesignRules, RulesFields, RulesUpdate, RulesWrite, export_sheet_rules,
};
// The names, folders, materials and components of a Wing Structure's
// bodies, and the wings that are only references (mitcad#7196).
mod wing_structures;
pub use wing_structures::{REFERENCE_WING, StructureFit};
pub(crate) use wing_structures::{is_reference, wing_mark};
// A Wing's own parameters, for the edits of its sections (mitcad#7196).
mod wing_slots;

// Edit in Place and Open Linked Design of a component that a linked design
// links in turn: the links followed to the design that owns it
// (mitcad#7205).
mod in_place_chain;
pub use in_place_chain::InPlaceTarget;

// A component's Manufacturing Method, the user's choice or worked out from
// what the design knows (mitcad#7292).
mod manufacturing_method;
pub use manufacturing_method::{
    AUTOMATIC_METHOD, ComponentMethod, ManufacturingMethod, manufacturing_method_choices,
};
pub use properties::is_method_column;
// The Manufacturing Check kept in the document (mitcad#7292).
mod manufacturing_analysis;
pub use manufacturing_analysis::ManufacturingAnalysis;

// The bore a cosmetic taper pipe thread's cone was cut into (mitcad#7229).
mod coned_bores;
pub use coned_bores::ConedBore;

// What names a part on paper, for title blocks and the CNC setup sheet
// (mitcad#7224).
mod title_text;
pub use title_text::SUMMARY_SET;

// The motion an interference check goes over: a joint's range or a motion
// study, and where it puts the bodies (mitcad#7238).
mod checked_motion;
pub use checked_motion::{
    CheckedJoint, CheckedMotion, CheckedStudy, LEAST_STEPS, MOST_STEPS, MotionPose, MotionPoser,
    MotionRange, MotionUnit,
};

// Flow data of components (mitcad#7193): what a design gives a component it
// is inserted as beside its geometry, and the blocks in the document.
mod given_facts;
pub use given_facts::GivenFacts;
mod flow_data;
pub use flow_data::{FlowData, FlowOrigin};
// The design's pipe ends, which of them are free, and what a click is for a
// piping component (mitcad#7161).
mod pipe_ends;
pub use pipe_ends::{EndPick, PlacedEnd, PlacedPiping};

// Tolerance stacks: a gap's chain of dimensions with their tolerances, kept
// as an analysis (mitcad#7237).
mod tolerance_stack;
pub use tolerance_stack::{
    DimensionWay, GeneralTolerance, StackGap, StackSign, StackSource, StackTolerance,
    ToleranceStackAnalysis, ToleranceStackRow,
};

// Export on Save (mitcad#7241): the STEP, STL and 3MF files a save writes
// beside the design, their options and folder, what tells whether a file
// would come out otherwise, and the copy of the document that is written on
// another thread.
mod export_on_save;
pub use export_on_save::{
    EXPORT_ON_SAVE_FORMATS, ExportFolder, ExportFolderProblem, ExportOnSave, check_export_folder,
    export_folder, file_sha256,
};

// Overlaps that are meant: press fits, seals (mitcad#7242).
mod accepted_overlaps;
pub use accepted_overlaps::{AcceptedOverlap, ResolvedOverlap};
// The names of a linked design's joints and other relationships follow the
// design (mitcad#7367).
mod linked_feature_names;
// The origins of components from a library, hidden until the user shows
// them (mitcad#7679).
mod library_origins;
// The files that a linked design links in turn, and whether they changed
// (mitcad#8096).
mod nested_links;
pub use nested_links::NestedLinkState;
// Whether a linked design file changed: what is hidden in it is no change
// (mitcad#7679).
mod design_digest;
pub use design_digest::{is_link_digest_of, same_but_display};

// What deleting a selection of features takes, and what stays because this
// design cannot change it (mitcad#7409).
mod delete_plan;
pub use delete_plan::{DeletePlan, KeptFeature, Protection};
// The deletes of occurrences and features as edits of a state, for a set of
// things deleted together (mitcad#7845).
mod delete_set;
pub use delete_set::HeldSides;

// The 3D sketches' closed flat profiles out of their sketch planes, for a
// click inside one (mitcad#7383).
mod spatial_loops;

// The drags that posed components, taken back and made again beside the
// design's own undo steps (mitcad#7378).
mod pose_history;
pub use pose_history::PoseStepTaken;

// What bodies keep by the names of their faces when Save Component as
// Design freezes bodies made outside the component (mitcad#7676).
mod frozen_faces;

// What many bodies and features show, changed in one command, and a copy of
// the design with its undo steps (mitcad#6827).
mod body_looks;
pub use body_looks::BodyLooks;

// A flat face read for Mount Component: its outline, its edges and the holes
// in it (mitcad#6892).
mod target_face;
pub use target_face::{FaceEdge, FaceFit, FaceHole, FaceHoleThread, TargetFace};

// A body's grain direction and direction down onto the print bed follow the
// body through the features that move it (mitcad#7673).
pub(crate) mod body_directions;

// The components a feature makes, one or one for each selected area, and
// the numbers of the areas (mitcad#7513).
mod made_areas;
pub use made_areas::MadeArea;

// What is kept by a face's name on the wall of a hole cut into a sheet: its
// colour, its print settings (mitcad#7450).
mod cut_wall_faces;

// Picks on walls of a sheet that carry an ordinary feature's names
// (mitcad#7820).
mod sheet_walls;

// Which entries a command on faces' looks acts on: a renamed face's own, by
// either of its names, and none of another face (mitcad#7455).
mod face_look_entries;

// The Wings that the surfaces of aircraft studies are linked to
// (mitcad#7785).
mod linked_wings;

// The guide curves and drawn profiles of wingtips at the marker
// (mitcad#7785).
mod wing_tips;
// Propellers: what one is by its values, and its bodies' names
// (mitcad#7254).
mod propellers;
// Fans: the same (mitcad#8138).
mod fans;

// Folders of a component's Sketches and Construction folders in the
// browser (mitcad#7754).
mod feature_folders;
pub use feature_folders::FeatureFolderKind;

// What the faces of a design's bodies show, of the open design or of one
// read to be linked (mitcad#7687).
mod face_looks;

// The names that faces of bodies made from a renamed body have after Discard
// History and Replace with a Link (mitcad#7702).
pub(crate) mod made_names;

// Several parameters set to plain values with one rebuild (mitcad#7909).
mod parameters_together;

// What joints, rigid groups, constraint sets and motion links join to each
// other, so that it stays in place together when one of them goes
// (mitcad#7950).
mod joined;

// Loudspeaker drivers' data of components (mitcad#7998).
mod driver_cone;
mod driver_data;
pub use driver_cone::ConePick;
pub use driver_data::DriverData;

// Update All Links through linked designs whose files were not saved with what
// they link (mitcad#8165).
mod link_rebuilds;
pub use link_rebuilds::LinkedThrough;

// The order of a component's folders in the browser (mitcad#8211).
mod folder_order;
pub use folder_order::{FolderListKind, FolderOrder};
