// SPDX-License-Identifier: MIT
//! Mitcad parametric model: parameters, features in a timeline, the body
//! state they build, topological names, recompute with a cache, undo and
//! redo, the design file and the JSON command interface.
//!
//! The model does not depend on any geometry kernel. Solid operations go
//! through the [`Kernel`] trait, so the timeline and recompute logic is
//! tested without OCCT (see the mock kernel, the crate
//! `mitcad-model-testkit`).

pub use mitcad_model_base::analysis;
// Appearances: physically based looks of bodies (mitcad#46).
pub use mitcad_model_base::appearance;
pub mod assembly;
// Base64, fingerprints and SHA-256 of the model base, at the paths the
// model names them by; other Mitcad crates reach them through `internal`.
pub use mitcad_model_base::datum;
// Solids given face by face (mitcad#6787).
pub use mitcad_model_base::exact_body;
use mitcad_model_base::internal::base64;
mod document;
pub mod exchange;
pub mod notebook;
// Parameter expressions with units: the crate mitcad-expr (mitcad#777).
pub use mitcad_expr as expr;
pub mod features;
pub mod file;
pub use mitcad_model_base::ids;
// Items other Mitcad crates use; not part of this crate's API (mitcad#811).
pub mod internal;
pub use mitcad_model_base::kernel;
// Materials as objects: density, appearance and filament (mitcad#640).
pub use mitcad_model_base::parameters;
pub use mitcad_model_leaves::material;
use mitcad_model_leaves::print_fits;
// The print settings' key map: printer, process and filament keys and
// their slicer dialects (mitcad#640); the crate mitcad-print-keys
// (mitcad#777).
pub use mitcad_model_base::profile;
pub use mitcad_print_keys as print_keys;
// The functions that every command needs, called through a table (W-156).
pub use mitcad_model_base::instances;
mod model_table;
pub use model_table::ModelTable;
mod recompute;
// Features found by uid without a search (mitcad#841).
mod feature_index;
pub mod sheet;
// The general sketch, a crate below the core (mitcad#780).
pub use mitcad_model_base::topo;
pub use mitcad_model_base::transform;
pub use mitcad_sketch as sketch;

// Components and occurrences (F6).
#[cfg(test)]
mod document_tests;
/// Fixtures the model's tests share (the block document, feature
/// definitions, face and edge names); test crates use them through the
/// `testing` feature (mitcad#777).
#[cfg(any(test, feature = "testing"))]
pub mod test_support;
/// The mock kernel of the model tests; other crates' tests use it through
/// the `testing` feature (the .f3d importer, T1). The crate
/// mitcad-model-testkit (mitcad#777).
#[cfg(any(test, feature = "testing"))]
pub use mitcad_model_testkit as testing;

pub use document::{
    Added, BodyView, ComponentCopy, CopiedResults, DocState, Document, FirstFailure, ModelError,
    PreviewReport, ProfileView, RecomputeStats, ShapeAdded, TimelineItem,
};
// A slot's own parameter kept as a user parameter (mitcad#1536).
pub use document::KeptSlotParameter;
// The linked parameter a driven dimension of a linked projection measures
// (mitcad#5756).
pub use document::SourceParameter;
// What a linked skeleton's parameter follows (mitcad#6566).
pub use document::LinkedParameter;
// What New Bodies and New Components made of each area (mitcad#7513).
pub use document::MadeArea;
// How a pattern built its copy of a hole (mitcad#6723).
pub use document::{CopiedHole, thread_words};
// A drag's pose taken back or made again (mitcad#7378).
pub use document::PoseStepTaken;
// A tapped hole's bore before its thread (mitcad#7246).
pub use document::{ThreadedBore, wall_under_thread};
// The threads on the walls of holes (mitcad#7247).
pub use document::{ThreadStart, WallThread, WallThreads};
// Design Instructions for AI assistants (mitcad#5776).
pub use document::{MAX_DESIGN_INSTRUCTIONS, check_instructions, normalized_instructions};
pub use exchange::{BaseInput, BodyKind, ImportBody, Imported};
pub use features::{FeatureDef, FeatureEntry, ValueInput};
pub use file::FileError;
pub use ids::{BodyUid, EntityUid, FeatureUid, IdError};
pub use kernel::{
    BooleanOp, BooleanOutput, BooleanPiece, BoundingBox, Chamfer, ChamferSize, Curve3, EdgeInfo,
    ExtrudeSpec, FaceInfo, Kernel, KernelError, MassProperties,
};
// .f3d import (T1d).
pub use kernel::EdgeMiddle;
// The faces a run of features made, copied by a pattern.
pub use kernel::{AddedMaterial, FeatureChanges};
// Replace face of curved faces (P5).
pub use kernel::FacePoints;
// FreeCAD import (.FCStd).
pub use kernel::{ElementKind, IndexedElement};
// Profile features (F1).
pub use kernel::{
    Axis, Bound, Cylinder, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, HoleEnd, HoleShape,
    HoleSpec, Plane, RevolveSpec, SheetLean, SideEnd, Target, ThinWall, ThreadSpec, WallLocation,
};
pub use parameters::{ChangeSet, ParamId, Parameter, ParameterError, Parameters};
pub use profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
pub use recompute::FeatureStatus;
// Bodies handed out as soon as no later feature changes them (mitcad#881).
pub use recompute::{FinalBodies, FinalBody};
pub use topo::{EdgeName, FaceName, RegionKey, SegmentEnd, SegmentKey, TopoName, VertexName};
pub use transform::{Instance, PrimitiveShape, PrimitiveSpec, Transform};

// Face operations (F2).
pub use kernel::{DraftSpec, FilletSet, FilletSize, ShellFace, ShellSpec, ToolInput};
// Construction geometry, analysis and body attributes (F5).
pub use datum::{Datum, DatumAxis, DatumKind, DatumPlane, DatumPoint, OriginDatum};
pub use document::{BodyAttributes, DatumView, DeletedAppearance, FaceAppearance};
// The faces of a feature an appearance follows (mitcad#5754).
pub use document::FeatureFaces;
// A face's own filament material (mitcad#5758).
pub use document::FaceMaterial;
// Mass property overrides (mitcad#5822).
pub use document::{
    AppliedMass, MassOverride, MassTarget, ResolvedMass, check_mass, check_mass_center,
    check_mass_inertia, overridden_properties, placed_mass_properties, principal_inertia,
};
// Appearance, material, suppression and visibility from expressions
// (mitcad#800).
pub use document::{BindingKind, Bindings};
pub use features::geom_ref::{GeomRef, PathRef};
// Sweeps, lofts, pipes, coils, ribs and webs (F3).
pub use mitcad_model_base::sweeps;
pub use sweeps::{
    CoilPosition, CoilSection, CoilSpec, LoftEnd, LoftEndKind, LoftSection, LoftSpec, PathCurve,
    PipeSection, PipeSpec, ProfileScaling, RibSpec, SweepGuide, SweepOrientation, SweepSpec,
    ThicknessLocation,
};
// FreeCAD helices (mitcad#4).
pub use sweeps::HelixSpec;
// Sweeps' rail points (mitcad#469).
pub use sweeps::RailPoint;
// Pipes' corners (mitcad#1448).
pub use sweeps::PipeCorners;
// A rib's far side grown Normal to Curves (mitcad#2398).
pub use sweeps::RibFarCurve;
// Flex: flexible items routed through the model (mitcad#1713).
pub use mitcad_model_base::flex;
// Flex drape: a Flex item let hang (mitcad#1713).
pub use mitcad_model_base::flex_drape;
// The library of Flex types: built-in, the user's and the project's.
pub mod flex_library;
// Components and occurrences (F6).
pub use document::{InsertOptions, InstanceView};
pub use ids::{ComponentUid, OccurrenceUid};
// Named views (U5).
pub use document::NamedView;
// Analyses kept in the document (mitcad#41).
pub use document::{Analysis, AnalysisDef, SectionAnalysis, SectionPlane};
// Sketch text (P3).
pub use kernel::{ConeFace, FontGlyphs, FontRequest, FontSource, Glyph};
pub use topo::CurveId;
// Sweeps along guide surfaces (mitcad#157).
pub use sweeps::GuideSurface;
// Progress and cancellation of recomputes (P7).
pub use mitcad_model_base::monitor;
pub use monitor::{Cancelled, Progress, RecomputeMonitor};
// Kernel calls given up by a Cancel or the time limit (mitcad#1917,
// mitcad#4444).
pub use mitcad_model_base::abandon;
// Deterministic result versions and the result store (P7d).
use mitcad_model_base::internal::fingerprint;
pub mod store;
pub use store::{GcReport, PersistReport, ResultStore, StoreStats};
#[cfg(test)]
mod version_tests;
// Design files of version 3 and their projects' B-rep store (P12a).
pub use file::{BlobStore, DesignError, FileFormat, FsStore, MemoryStore, Project, Sha256};
use mitcad_model_base::internal::sha256;
// Render settings of the document (mitcad#47).
pub use mitcad_model_base::render_settings;
pub use render_settings::RenderSettings;
// Joints between occurrences (mitcad#55).
pub mod joints;

// Configuration tables and library components (mitcad#64, mitcad#63).
pub use mitcad_model_base::configurations;
pub mod library;
pub use configurations::{ConfigurationRow, ConfigurationRule, Configurations, RuleAction};
pub use document::{ConfigurationsSet, LibraryChange, LibraryPart, PartsListRow};
pub use library::{LibraryRef, LibraryRequest, LibrarySource, LinkResolver, set_link_resolver};
// The region a standard is of, and the one a Build part is named by
// (mitcad#7938).
pub mod standards_region;

// Geometry of other components in sketches (mitcad#100).
pub mod links;
pub use links::OccurrenceLink;

// An operation's new faces (the .f3d import's geometric check, mitcad#138).
pub use kernel::NewFace;

// Assembly constraints (mitcad#148).
pub mod constraints;

// Move Features into a Component (mitcad#171).
pub use document::{MoveConflict, MoveGroup, MovePlan, MovedGroup, PlannedGroup};

// Design policy: per-component creation and link permissions (mitcad#220).
pub mod policy;
pub use document::{PolicyItem, PolicyReport};
pub use policy::{Policy, Setting};
// Bodies from their boundaries and from triangles (the IFC import,
// mitcad#273).
pub use document::FeatureBatch;
pub use mitcad_model_base::boundary;
// Extrude's automatic operation: the contacts of its tool (mitcad#289).
pub use kernel::ToolContact;
// The BUILD tab: library sources, derived parts, bound lengths and the
// placement rules of slot-profile assemblies (mitcad#375).
pub mod build;
// Section curves of sketches (mitcad#389).
pub use kernel::SectionCurve;
// Body ids of a split's pieces after upstream edits (mitcad#408).
#[cfg(test)]
mod piece_ids_tests;
// Motion studies and contact sets of assemblies (mitcad#454).
pub mod contact;
pub mod motion;
pub use contact::{ContactBody, ContactHit};
pub use document::{Driven, JointPose, JointValues, MotionOutcome};
pub use kernel::PlacedPair;
pub use motion::{ContactSet, MotionStudy, StudyKey};
// Motion links between joints: gears, racks, screws and cams (mitcad#466).
pub mod motion_links;
pub use motion_links::LinkResult;
// Emboss: profiles raised or sunk on faces, wrapped on cylinders (mitcad#458).
#[cfg(test)]
mod emboss_tests;
pub use kernel::EmbossWrapSpec;
// Boundary Fill: solids of the cells tool bodies enclose (mitcad#457).
pub use kernel::BoundaryCell;
pub use kernel::{BoundaryPlace, BoundaryRegion, BoundaryRegions};
#[cfg(test)]
mod boundary_fill_tests;
// Patch, Stitch and Thicken: surface bodies filled, sewn and made solid
// (mitcad#456).
pub use mitcad_model_base::surfaces;
pub use surfaces::{OpenBoundary, PatchBoundary, PatchContinuity, PatchLoopSpec};
#[cfg(test)]
mod surface_tests;
// Surface modelling: surface bodies and their features (mitcad#455).
pub use kernel::Unstitched;
pub use mitcad_model_base::surface_modelling;
pub use surface_modelling::{
    BlendEnd, BlendSpec, BodyEdges, BoundaryCurve, BoundaryCurves, BoundarySpec, ExtendMode,
    Fairing, OpeningEdges, RuledCorners, RuledMode, RuledSpec, TrimSpec, TrimTool,
};
// A network's outer curve meets a face (mitcad#4571).
pub use surface_modelling::CurveFace;
// A boundary surface leaves a plane at right angles (mitcad#6981).
pub use surface_modelling::NormalPlane;
// Plastic part features and plastic rules (mitcad#459).
pub use features::plastic::PlasticValues;
pub use kernel::RimBandSpec;
// Bodies moved into another component on the timeline (mitcad#465).
pub use document::TransferDestination;
// Drawings: views with dimensions and a hole table as PDF, SVG or DXF
// (mitcad#471).
pub mod drawing;
// Gears: spur, helical, herringbone, ring, rack and bevel (mitcad#472).
pub use kernel::{GearConeSpec, GearStep, GearSweepSpec};
// Crown gears' teeth lofted through sections (mitcad#2607).
pub use kernel::{GearLoftSection, GearLoftSpec};
// Typed property sets on components, occurrences and bodies (mitcad#496).
pub use document::PropertyTypeChange;
pub use mitcad_model_base::properties;
// Reorient Design: the whole design turned by quarter turns (mitcad#502).
pub mod reorient;
pub use document::ReorientReport;
// Mount frames of any part and placing a part by one (mitcad#525).
pub use document::{
    EdgePlace, GridPlace, GridZones, GroovePlace, Inserted, MountAim, MountAt, MountFrame,
    MountInput, MountOptions, MountPlan, MountPreview, MountSource, PlacedLook,
};
pub use features::joint::{MountKind, MountSpec, MountText, MountValue};
// Extrude: a planar body face as the profile (mitcad#535).
pub use kernel::FaceExtrudeSpec;
// Revolve: a planar body face as the profile (mitcad#539).
pub use kernel::FaceRevolveSpec;
#[cfg(test)]
mod face_revolve_tests;
// Local replay of modern scoped Extrude Cuts (mitcad#569).
#[cfg(test)]
mod scoped_cut_replay_tests;
// Print Analysis: overhangs, thin walls and a print estimate on the
// bodies' triangle meshes (mitcad#620).
pub use document::{EstimateCheck, MinGapCheck, OverhangCheck, PrintAnalysis, ThinWallCheck};
pub use mitcad_model_leaves::print_analysis;
// Draft Analysis (mitcad#2166).
pub use document::DraftAnalysis;
// Minimum Radius (mitcad#2518).
pub use document::MinRadiusAnalysis;
// The print time of a print's estimate (mitcad#5986).
pub mod print_time;
// Materials as objects and components' default materials (mitcad#640).
pub use document::{AppearanceChoice, DeletedMaterial, MaterialSource};
// What a linked design's body takes from its source (mitcad#3365).
pub use document::SourceMaterial;
// Printer and process profiles and what a body prints with (mitcad#640,
// part 3).
pub use document::{EffectivePrint, JobContent, JobPrint, PrintFrom, PrintTarget};
pub use mitcad_model_leaves::print_profile;
// Libraries of materials and print profiles: base, user and project
// (mitcad#640, part 4).
pub use document::LibraryUpdate;
pub use mitcad_model_leaves::print_library;
// Slicers' settings files: import and export by dialect (mitcad#640, part
// 5).
pub mod print_files;
pub use document::read_print_file;
// Purge volumes on filament changes: the materials' values, the computed
// table and the design's overrides (mitcad#705).
pub use mitcad_model_leaves::print_purge;
// Annotations kept in the design (mitcad#702), grown from the measurement
// objects of mitcad#649, and the ISO 286 fit codes of their tolerances.
pub use document::{
    AUTO_COLOR, Annotation, AnnotationFormat, AnnotationPlane, Characteristic, DatumNeed,
    GeometricTolerance, MAX_DECIMALS, MaterialCondition, MeasureKind, MeasurePick, Measurement,
    NewMeasurement, OLD_DEFAULT_COLORS, ShownBodies, TEXT_HEIGHTS, Tolerance,
    automatic_text_height, check_text_height, datum_letter,
};
pub use mitcad_model_base::iso286;
// The parameters as CSV: Mitcad's table and the `.f3d` application's
// parameter table (mitcad#666).
pub use mitcad_model_leaves::parameters_csv;
// A body's print bed face, which the 3D print export turns down onto the
// plate (mitcad#731).
pub use document::PrintBedFace;
// A body's print orientation as a direction (mitcad#2910).
pub use document::{PrintBedDown, PrintDown, PrintOrientation};
// Types of the document's methods that other crates name (mitcad#811).
pub use document::{Folder, Isolated, PlaneShape, PurgeChange, SketchPlaneChange};
// A body or a sketch the view does not pick (mitcad#3244).
pub use document::Unselectable;
// Image references: images placed on planes and faces (mitcad#782), and
// the sizes of image files from their headers.
pub use document::{
    CalibrationPoint, EmbeddedImage, ImageEdit, ImageReference, ImageSize, ImageSource, ImageTarget,
};
pub use mitcad_model_base::image_header;
// Options of inserted components: library parts, linked designs and BUILD
// parts as expressions of the design's parameters (mitcad#801).
pub mod part_options;
pub use document::{ComponentOptions, OptionsChange, OptionsChanged};
// Tables of data that parameter expressions look values up in
// (mitcad#667, `docs/table-lookups.md`).
pub use mitcad_model_leaves::tables;
pub use tables::{Table, TableCell, TableColumn, Tables};
#[cfg(test)]
mod tables_tests;
// A table of the design as CSV: one file per table, units in the header
// (mitcad#804).
pub use mitcad_model_leaves::tables_csv;
// Readers of files the user chose, a panic of theirs an error, not an
// abort of the application (mitcad#922).
pub use mitcad_model_base::reader_guard;
// Notices and their severity levels (mitcad#1040): what a feature, a
// command, an import, an annotation or a sketch tells the user.
pub use mitcad_model_base::notice;
pub use mitcad_model_base::notice::{Notice, NoticeLevel};
// Save Component as Design (mitcad#1057).
pub use document::{CutKind, CutReference, SaveComponentOptions, SavedComponent};
// The design's summary and statistics (mitcad#1088).
pub use file::{DesignStatistics, SaveStamp, SessionTime};
// Comments pinned to the model for an AI agent (mitcad#1119).
pub use document::{
    AttachmentSource, COMMENT_USER, Comment, CommentAttachment, CommentEdit, CommentEdited,
    CommentFound, CommentReply, CommentSketchItem, CommentStatus, CommentTarget, CommentTargetKind,
    MAX_COMMENT_IMAGE, attachment_number, cam_target_name, comment_number,
};
// The Notebook's pages, links and files (mitcad#8137).
pub use document::{
    ChosenLink, ImportedPage, ImportedTodo, LinkItem, LinkNow, LinkedNotebook, LinkedPage, NewFile,
    PageAuthor, PageContent, todo_name,
};

// Read-only BOM grouping (mitcad#1176).
pub use document::{BomNeed, BomRow, EqualPart, EqualParts, PartSignature};
// Library parts with other values than their row sets (mitcad#8163).
pub use document::{Modified, ModifiedValues, RowDimension, same_modification};

// Print plates: bodies and occurrences on plates with counts, plate-level
// print settings, 3MF files of several plates (mitcad#1050).
pub mod print_plates;
pub use document::PlateChange;
// The nozzle each filament of a plate prints with, by hand (mitcad#6676).
pub mod print_nozzles;

// Materials' mechanical and thermal properties shown in the design's
// units, the bundled material dataset and the materials' JSON and CSV
// files (mitcad#1213).
pub use mitcad_model_leaves::material_dataset;
pub use mitcad_model_leaves::material_exchange;
pub use mitcad_model_leaves::material_units;
// Find Repeated Parts (mitcad#1277).
pub use document::{REPEATED_PARTS_TOLERANCE, RepeatedPart, RepeatedParts};
// The suppliers' shops by region and the product links made from the
// rows' part numbers (mitcad#950).
pub use mitcad_model_leaves::supplier_shops;
// Linked designs' files: which changed, and read again (mitcad#1416).
pub use document::{
    BoardLayersLeftOut, BrokenByLink, LinkState, LinksUpdated, NestedLinkState, UnreadLinkFile,
};
pub use document::{LinkPathChange, LinkPathCheck, LinkPathsSet, MissingLink};
// Preview images of the design without a GPU or a display, the MCP tool
// model_render (mitcad#1486).
pub mod preview;
// 3D sketches: a refused edit with its failed solve (mitcad#1521).
pub use document::SpatialEditError;
// A planar sketch turned into a 3D sketch in place (mitcad#1544).
pub use document::{PlanarConversion, SketchConversion, SketchConversionError};
#[cfg(test)]
mod spatial_sketch_tests;
// 3D sketches' linked reference geometry (mitcad#1543).
#[cfg(test)]
mod spatial_links_tests;
// Pipe and Sweep along curves of 3D sketches (mitcad#1523).
#[cfg(test)]
mod spatial_path_tests;
// A planar sketch turned into a 3D sketch in place (mitcad#1544).
#[cfg(test)]
mod sketch_conversion_tests;
// A 3D sketch's Fillet of corners between lines (mitcad#1548).
#[cfg(test)]
mod spatial_fillet_tests;
// Closed paths of 3D sketches and every curve input (mitcad#1550).
#[cfg(test)]
mod spatial_consumers_tests;
// Points of 3D sketches on faces of bodies (mitcad#1549).
#[cfg(test)]
mod spatial_faces_tests;
// Ribs, webs, thin walls and surfaces of a 3D sketch's curves in its
// sketch plane (mitcad#1550).
#[cfg(test)]
mod spatial_plane_curves_tests;
// Filament changes and pauses at print heights, written into slicers' 3MF
// projects and shown as print colours (mitcad#1596).
pub mod print_changes;
// End ports of pipes and Flex items (mitcad#1713).
pub use document::{EndPortView, FlexLength, FlexTypeWrite, PortsSeen};
// The direction of gravity and the hanging slack of a Flex item, and a
// Flex item let hang (mitcad#1713, Part B).
pub mod gravity;
pub use document::{
    HANG_MOST_SECONDS, HANG_STEP_SECONDS, HangLocked, HangNode, HangState, hang_tolerance,
};
// CAM setups, operations and machines kept with the design, not on the
// timeline; toolpaths by the crate mitcad-cam (mitcad#1013).
pub mod cam;
// Linked designs from outside the project: whether a link would be
// followed, and the file copied into the project to link (mitcad#1719).
pub use document::{
    LINK_COPY_FOLDER, LinkCheck, LinkCopy, check_link, copy_link_into_project, designs_linking,
    designs_to_bring, link_back,
};
// Form: control cages, their edits and Catmull-Clark subdivision to the
// limit surface's patches, the crate mitcad-subdiv (mitcad#1757).
pub use mitcad_subdiv as subdiv;
// Results taken from a document for its result store and written on
// another thread (an autosave's, mitcad#1796).
pub use document::ResultWrites;
// Sketches on cylindrical and conical faces: the face's development and
// the map between the sketch and the face (mitcad#1768).
pub use mitcad_model_base::developed;
// Assembly paths: where a body slid or turned into place first runs into
// others (mitcad#1737; the assembly_path query).
pub use mitcad_model_leaves::assembly_path;
// A component's Kind, and the Sheet Metal list (mitcad#1980).
pub use document::{ComponentKind, SheetMetalRow};
// A component's BOM Structure and the Bill of Materials' views (mitcad#1985).
pub use document::{BomStructure, BomView, BomViewList, BomViewRow};
// Free parts of flexible occurrences kept where the joints that placed
// them left them when those joints go (mitcad#2017).
pub use document::HeldFreePart;
// Mesh tools for reverse engineering: sections, decimation, repair, region
// removal, segmentation and surface fitting (mitcad#1871).
pub use document::{MAX_SECTIONS, MeshSectionRequest, MeshSections, SectionTarget};
pub use mitcad_model_leaves::mesh_tools;
// Assembly cuts: an Extrude, Revolve or Hole cut made in an assembly that
// machines the linked and multiply placed components it reaches there only
// (mitcad#2131).
pub use mitcad_model_leaves::assembly_cut;
// Linked parts of a design (mitcad#2130).
pub use document::{
    LinkPartNode, LinkPartReads, LinkPartRow, LinkPartsInput, LinkPartsSet, LinkPartsTree,
};
// Groups of user parameters, nested by path (mitcad#2180).
pub use mitcad_model_leaves::parameter_groups;
// Selection sets: named links to bodies, occurrences and features
// (mitcad#2192).
pub use document::{SelectionSet, SetMember};
// What an edit that changes a feature's operation takes along (mitcad#2185).
pub use document::OperationFollow;
// Why a body may not go to a print service (mitcad#2214).
pub use document::PrintServiceBlock;
// Point clouds: their files, the item kept in the design and Point Cloud
// Deviation (mitcad#2240).
pub use document::{
    CloudColors, CloudData, CloudInsert, CloudPoints, CloudSource, DEFAULT_DEVIATION_TOLERANCE,
    DEFAULT_MAX_SAMPLES, DEFAULT_WORST, Deviation, DeviationPoint, MAX_SAMPLES, PointCloud,
    PointCloudDeviation, check_deviation_settings,
};
pub use mitcad_model_leaves::point_cloud_files;
// Decals: images put on faces of bodies (mitcad#2244).
pub use document::{DEFAULT_DECAL_OPACITY, Decal, DecalEdit, DecalMesh, DecalSurface, DecalTarget};
// Exploded views of assemblies (mitcad#2113).
pub mod explode;
pub use document::{ExplodePart, ExplodePlacements, ExplodeState, ExplodeTrail, ResolvedStep};
// Edit in Place: a linked component edited inside the assembly that holds
// it (mitcad#2321).
pub use document::{InPlaceContext, InPlaceMode, InPlaceSource, InPlaceTarget};
// The drawing book: drawings of the design and of its linked designs
// printed as one job (mitcad#2448).
pub use document::{BookDrawing, BookEntry, BookSource, DrawingBook, SourceDrawing, SourceView};
// Construction sets: named Browser groups of a component that collect new
// sketches, construction geometry and surface bodies while active
// (mitcad#2514).
pub use document::{ConstructionMember, ConstructionSet, construction_kind};
// Minimum Distance analyses (mitcad#2519).
pub use document::{MinimumDistanceAnalysis, check_clearance, check_distance_pick};
// Point cloud tools: align, filter and reconstruct (mitcad#2516).
pub use mitcad_model_leaves::point_cloud_tools;
// Surface quality analyses: Zebra, Curvature Map, Isocurve Analysis and
// Environment Map (mitcad#2517): what the kernel gives of the faces, the
// values worked out of it and the analyses kept in the document.
pub use document::{
    CurvatureAnalysis, DEFAULT_ISOCURVES, DEFAULT_ZEBRA_STRIPES, DEFAULT_ZEBRA_WIDTH,
    EnvironmentAnalysis, IsocurveAnalysis, MAX_ISOCURVES, MAX_ZEBRA_STRIPES, SurfaceTarget,
    ZebraAnalysis, check_isocurve_count, check_limit, check_zebra_settings,
};
pub use mitcad_model_base::surface_quality;
pub use mitcad_model_leaves::surface_analysis;
// Curvature combs of sketch curves and edges, with their inflections
// (mitcad#2520).
pub use mitcad_model_leaves::curvature_comb;
// Accessibility Analysis: the faces a tool reaches from a direction or a
// plane, the rest of the design in the way, on triangle meshes, and the
// analysis kept in the document (mitcad#2638).
pub use document::{
    AccessMethod, AccessibilityAnalysis, approach_json, check_obstacle_pick, check_tool_radius,
};
pub use mitcad_model_leaves::accessibility;
// Replace Component (mitcad#2640).
pub use document::{
    PartShape, ReplaceMatch, ReplaceOptions, ReplaceWith, ReplacedComponent, ReplacedReference,
    is_import_replacement_path,
};
// Interference checks kept in the document (mitcad#2664).
pub use document::{InterferenceAnalysis, InterferenceBody};
// Typed and published parameters, their form properties and the design's
// form (mitcad#2691).
pub use document::{
    Allowed, AllowedValue, FieldEdit, Form, FormField, FormSection, GroupEdit, TriedForm,
};
pub use mitcad_model_leaves::parameter_forms;
// The form of an inserted configurable component, or of a library's
// component before it is inserted, and a component with its variants
// (mitcad#2691).
pub use document::{ComponentForm, OptionsOnce, VariantFamily};
// Thickness Analysis kept in the document (mitcad#2639).
pub use document::{
    LimitSource, ThicknessAnalysis, ThicknessLimits, ThicknessScale, check_thickness_limits,
};
// The kernel inputs of a pattern's fillet and chamfer copies that fail, for
// the import's failure dump (mitcad#2722).
pub use mitcad_model_leaves::dressup_record;
// Simulation studies: structural analyses set up with the design, solved
// by the crate mitcad-fea (mitcad#1335).
pub mod simulation;
pub use document::{
    JobBody, PreparedSimulation, SimulationResults, SimulationSolveJob, SolveReport,
};
// Propeller studies (mitcad#6074), calculated by the crate mitcad-propeller.
pub use document::{
    PreparedPropeller, PreparedRotor, PropellerLoadSource, PropellerReport, PropellerSession,
    PropellerSolveJob, RotorReport, RotorSolveJob,
};
// Wind turbine studies (mitcad#8139), calculated by the same crate.
pub use document::{PreparedWindTurbine, WindTurbineReport, WindTurbineSolveJob};
// Fan studies (mitcad#8138), calculated by it and by the crate mitcad-pump.
pub use document::{FanReport, FanSolveJob, PreparedFan};
// Pump studies (mitcad#6075), calculated by the crate mitcad-pump.
pub use document::{PreparedPump, PumpReport, PumpSession, PumpSolveJob};
// Aerodynamics studies (mitcad#6073), calculated by the crate mitcad-aero.
pub use document::{
    AerodynamicsReport, AerodynamicsSession, AerodynamicsSolveJob, AircraftSkin,
    PreparedAerodynamics, StudyAircraft,
};
// Flow studies' parameters, kept results and ranges (mitcad#6123).
pub use document::{
    KeptValues, PresentResult, RangeEnd, RangeEstimate, RangeParameter, RangeProgress, RangeRow,
    SimulationRangeJob, SolveTimes, StudyRange,
};
// A study's mesh made and estimated before its solve (mitcad#6149).
pub use document::{
    GeneratedMesh, MeshEstimate, MeshEstimateBody, MeshEstimateJob, PreparedMesh, SimulationMeshJob,
};
// Fatigue studies (mitcad#6150), calculated by the crate mitcad-fea.
pub use document::{
    FatigueProgress, FatigueReport, FatigueSession, FatigueSolveJob, PreparedFatigue,
};
// Loudspeaker studies (mitcad#7998), calculated by the crate mitcad-acoustics.
pub use document::{
    LoudspeakerProgress, LoudspeakerReport, LoudspeakerSolveJob, LoudspeakerStage,
    PreparedLoudspeaker, ResponsePage, StudyBox, Tuned,
};
pub use mitcad_acoustics as acoustics;
// Printed circuit boards linked from their .kicad_pcb files (mitcad#2648).
pub use document::{BoardInsert, BoardInserted, is_board_path};
// Trace Image: an image reference traced into a sketch's curves, its
// pixels decoded and traced below the model (mitcad#2674).
pub use mitcad_image_trace as image_trace;
// Purchased items of a design: quantities and lengths by expressions of its
// parameters, listed by the bill of materials (mitcad#2913).
pub use document::{
    EvaluatedItem, MAX_PURCHASED_QUANTITY, PurchasedItem, PurchasedItemEdit, PurchasedRow,
};
// MitCad's folders for the variables of boards' 3D model paths, set by the
// application's preference (mitcad#3110).
pub use document::{board_model_folders, set_board_model_folders};
// Survey-scale point clouds (mitcad#3363): every point of a full import
// kept on disk in a point data file, and the contours and volumes of the
// ground worked out of it.
pub use mitcad_model_leaves::point_cloud_store;
// Property forms: named, reusable fields that fill in typed properties
// (mitcad#3247).
pub use document::{FieldProblem, FormEditor, PropertyForm, PropertyFormField};
// How the design shows lengths (mitcad#3252).
pub use document::LengthDisplay;
// Drawings write lengths as fractions too, and a dimension may show its own
// display and alternate units (mitcad#5022).
pub use document::{
    AlternateUnits, DEFAULT_FRACTION_PRECISION, DIMENSION_UNITS, DimensionDisplay,
    FRACTION_PRECISIONS, check_alternate_units, check_fraction_precision, fractional_length_text,
};
// Save as Single Body (mitcad#3421).
pub use document::{SavedSingleBody, SingleBodyPlan};
// Which features hide a shown sketch when they start to use it: the
// user's preference (mitcad#2393, mitcad#3414).
pub use document::UsedSketchHiding;
// Curvature Comb kept in the document (mitcad#3636).
pub use document::{CombPick, CurvatureCombAnalysis, check_comb_limit, check_comb_settings};
// Assembly Pose: occurrences posed for the session apart from the design
// (mitcad#3494).
pub mod assembly_pose;
// How a design's sketch readouts show numbers, the starting display of a
// new design and a change of a design's (mitcad#3618).
pub use document::{SketchDisplay, SketchDisplayChange};
// Positions of an assembly: saved states of its joints and parameters that
// references see it in (mitcad#3395).
pub mod assembly_positions;
// Component and body names given by text formulas (mitcad#3861).
pub use document::{NameFormula, NameFormulas};
// Symmetry Check kept in the document (mitcad#3867).
pub use document::{
    DEFAULT_SYMMETRY_TOLERANCE, MIN_SYMMETRY_TOLERANCE, SymmetryAnalysis, SymmetryPlane,
    SymmetryPlaneMode, check_symmetry_tolerance,
};
// What the component that holds a joint's picks allows: a linked holder,
// Flexible placements between it and the active component (mitcad#4005).
pub use document::{FlexRoute, HolderReach, linked_owner};
// Copy and Paste of bodies between designs (mitcad#4094).
pub use document::{CopiedBodies, CopiedBody, CopiedFaceMaterial, PastedBodies};
// Copy of components with their history for another design (mitcad#8101).
pub use document::{CopiedComponents, PastedComponents};
// Mount setup of any component (mitcad#4345).
pub use document::{
    MOUNT_FACE, MOUNT_HOLE, MOUNT_TOLERANCE, MountFace, MountHole, MountSetupDone, MountSetupInput,
    NEEDS_SOLID, same_hole_diameter,
};
// A slot's centre among a body's edges (mitcad#4533).
pub use document::slot_centre;
// A shaft mounted into a hole (mitcad#4605).
pub use document::{MountShaft, SHAFT_FACE, ShaftHole};
// A mount frame at the marker below a component, as `frames_under` lists
// them (Build's Mount Component reads them, mitcad#4345).
pub use document::FrameAt;
// Topology studies' optimised shapes made bodies of the design
// (mitcad#3281).
pub use document::{TopologyBody, topology_stopped};
// Thread libraries of one's own in My library and This project
// (mitcad#4520).
pub use document::{
    DuplicateSource, SizeFields, ThreadCopy, ThreadLibraryWrite, ThreadUpdate, export_thread_list,
};
pub use mitcad_model_leaves::thread_library;
// 2D drafting (mitcad#4729): a drawing's model space and its sheets' paper
// spaces (mitcad#4734).
pub use mitcad_drafting as drafting;
// Why a copy that shares the components below it copies one of them
// (mitcad#4979).
pub use document::SharingBlocker;
// A project's design policy and the user's own design presets
// (mitcad#4973).
pub mod project_policy;
// Optimize Design: unused resources and their removal (mitcad#5143).
pub use document::{RemovedResources, ResourceKind, ResourceRef, UnusedResource};
// Measure's axes, axis distances and farthest points of round picks,
// shared by the measure query and the measured parameter (mitcad#5597).
pub use mitcad_model_leaves::measure_axes;
// Profile hashes kept per sketch evaluation (mitcad#5714).
pub use document::ProfileHashKind;

// View › Show's kinds and Display States (mitcad#5530).
pub use document::{DisplayStateUsers, HiddenFolders, HiddenKinds, SavedDisplay, ShowKind};
// The display, which a comparison of two designs tells of (mitcad#7679).
pub use document::DisplayState;

// The design sketch's commands on a drawing sketch (mitcad#5837).
pub use document::SketchRedirect;

// Faces that keep the look of the body they came from (mitcad#5759).
pub use document::{KeptFaceLook, PreviewFaceLook};

// Where a drag of a joint's offset snaps flush (mitcad#5789).
pub use document::{OffsetSnap, OffsetSnaps};

// The designs that use a Drawing Only design (mitcad#5815).
pub use document::UsingDesign;

// Recognize Threads: threads modelled as grooves found and matched to the
// thread table, and their conversion to cosmetic threads (mitcad#5749).
pub use mitcad_model_leaves::thread_recognition;

// Infill Zones of a body and Use in Print Settings of a study's optimised
// infill (mitcad#6068).
pub use document::{EffectiveZones, UsedInfill, UsedZone};

// A design kept only for its copies: its evaluated geometry dropped
// (mitcad#5976, `Document::keep_for_copies`).
#[cfg(test)]
mod copy_source_tests;

// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818).
pub use document::ConstraintBreak;

// Surface Type Analysis kept in the document (mitcad#5960).
pub use document::{SurfaceClass, SurfaceTypeAnalysis};

// What reading linked designs took: restored from the result store,
// evaluated, stored (mitcad#6131).
pub use document::LinkedWork;

// A supplier's order list from a Bill of Materials' rows (mitcad#6166).
pub use mitcad_model_leaves::order_list;

// The user's own list of suppliers' part numbers for the sizes of library
// components (mitcad#6168).
pub mod part_numbers;

// The material a previewed cut removes from each body it changes
// (mitcad#6251).
pub use document::{RemovedFrom, RemovedMaterial};

// Airflow studies: their solves and results (mitcad#6076).
pub use document::{AirflowReport, AirflowResults, AirflowSolveJob, PreparedAirflow};

// My Library's symbols, on this computer for every design (mitcad#6225).
pub mod symbol_library;

// A part placed on a hole mount frame, and sized by the hole (mitcad#6398).
pub use document::{
    FittedSize, HOLE_CLEARANCE, HoleFrame, HoleFrom, MountSize, SizedBy, SizedFrame,
};
// The frame a part is placed by, chosen by what was picked (mitcad#7310).
pub use document::{FrameBy, FrameChoice, FrameChosen};

// A definition through its JSON form, its parameters as markers: which of
// its strings are references and which are texts (mitcad#6460).
mod def_json;

// Cooling studies: their solves and results (mitcad#6431).
pub use document::{
    CoolingReport, CoolingSolveJob, PreparedCooling, StudyCoolingResults, UsedCoefficients,
};

// The names of faces copied by patterns and mirrors, read by the threads
// query and by Print Appearance (mitcad#6169).
pub mod copied_faces;
// The relief of the appearances' height images in the 3D print
// (mitcad#6169).
pub use document::{
    DEFAULT_PRINT_DETAIL, MAX_PRINT_DEPTH, PRINT_DETAIL, PrintAppearance, PrintAppearanceFaces,
    PrintFaceScope, PrintSmooth,
};

// Mating cosmetic threads for the interference check (mitcad#6575).
pub mod thread_mates;
pub use document::{BodyThreads, FaceThreads, LinkedThreads, Unthreaded};

// References kept beside the timeline with the occurrence they were picked
// at (mitcad#6507).
mod placed_references;

// Joints of threaded ends (mitcad#6756): the depth, the Gap and whether the
// threads go together.
pub mod thread_seat;
pub use features::mount_port::{MountPort, PortBolts, PortJoint};
pub use features::mount_thread::{MountThread, MountThreadSide};
// A threaded end in or on an ordinary body (mitcad#6920).
mod thread_bore;

// Pipe ends: which go together and how far apart they stand (mitcad#7161).
pub mod pipe_fit;

// The libraries' piping components and their ends in every size (mitcad#7161).
pub mod piping_parts;

// An importer's commands one undo step as they are made, the newest still
// taken back alone (mitcad#6475, `Document::merge_undo_as_made`).
#[cfg(test)]
mod merged_undo_6475_tests;

// The Redo steps set aside during an import (mitcad#6674).
pub use document::RedoAside;

// Ratios entered and shown as percentages (mitcad#6184).
pub use mitcad_model_base::ratio;

// A material's rubber law, its fit and its estimate (mitcad#6434).
pub use mitcad_model_leaves::material_rubber;
// Modeled Threads, an inserted library component's choice (mitcad#6716).
pub mod modeled_threads;

// The material new designs start with (mitcad#6570).
pub use document::StartMaterial;

// What a copied component keeps besides its features (mitcad#6935).
pub use document::{CopiedItems, LeftOut};

// When components were made and copied, in the timeline (mitcad#6671).
pub use document::{TimelineEntryKind, TimelineEntryView};
// A bent board's two shapes: its state and `switch_board`.
pub use document::{BoardState, Switched};

// The words of a feature's default name, for the name field of a command's
// panel (mitcad#6699).
pub use document::NameWords;
// Sheet rules kept in My library and This project, and MitCad's own
// (mitcad#6984).
pub mod sheet_rules_library;
pub use document::{DesignRules, RulesFields, RulesUpdate, RulesWrite, export_sheet_rules};
// What later moves, scales and joins of bodies made of their threads
// (mitcad#7249).
mod body_history;
pub use body_history::BodyStretch;
// The set of the design's summary (mitcad#7224).
pub use document::SUMMARY_SET;

// Why a wing is left out of masses, bills of materials and exports, and a
// Wing Structure worked out for a query (mitcad#7196).
pub use document::{REFERENCE_WING, StructureFit};

// The European grades of the bundled material dataset (mitcad#7235).
pub use mitcad_model_leaves::european_materials;

// What a design shows in groups that no view can show together (mitcad#7093).
pub use mitcad_model_base::far_groups;

// A component's Manufacturing Method (mitcad#7292).
pub use document::{
    AUTOMATIC_METHOD, ComponentMethod, ManufacturingAnalysis, ManufacturingMethod,
    is_method_column, manufacturing_method_choices,
};
// What the Manufacturing Check measures, and its limits (mitcad#7292).
pub use mitcad_model_leaves::manufacturing;

// The bore a cosmetic taper pipe thread's cone was cut into (mitcad#7229).
pub use document::ConedBore;

// The material a CAM setup's stock is made of (mitcad#7215).
pub use document::StockFound;

// The 3D annotations of STEP AP242 files (mitcad#7236).
pub use mitcad_model_base::step_annotations;

// Bodies over a motion: the search of a pair, and the joint's range or the
// motion study an interference check goes over (mitcad#7238).
pub use document::{
    CheckedJoint, CheckedMotion, CheckedStudy, LEAST_STEPS, MOST_STEPS, MotionPose, MotionPoser,
    MotionRange, MotionUnit,
};
pub use mitcad_model_leaves::motion_search;

// Flow data of components (mitcad#7193): their format, their values and what
// a library's check says of them; the reference calculation that reads them.
pub mod flow_data;
pub use document::{FlowData, FlowOrigin, GivenFacts};
pub use mitcad_pipe_flow as pipe_flow;
// The design's pipe ends and what a placed piping component is (mitcad#7161).
pub use document::{EndPick, EndSides, PlacedEnd, PlacedPiping};

// Tolerance stacks kept in the document, their calculation and ISO 2768-1
// general tolerances (mitcad#7237).
pub use document::{
    DimensionWay, GeneralTolerance, StackGap, StackSign, StackSource, StackTolerance,
    ToleranceStackAnalysis, ToleranceStackRow,
};
pub use mitcad_model_base::{iso2768, tolerance_stack};

// Export on Save (mitcad#7241): what a save writes besides the design.
pub use document::{
    EXPORT_ON_SAVE_FORMATS, ExportFolder, ExportFolderProblem, ExportOnSave, check_export_folder,
    export_folder, file_sha256,
};

// Overlaps that are meant, and what an overlap is measured by (mitcad#7242).
pub use document::{AcceptedOverlap, ResolvedOverlap};
pub use mitcad_model_leaves::overlap_extent;

// What deleting a selection of features takes, and what stays because this
// design cannot change it (mitcad#7409).
pub use document::{DeletePlan, KeptFeature, Protection};
// Where joints' parts are held while a set of things goes (mitcad#7845).
pub use document::HeldSides;

// A 3D sketch's closed flat profile out of its sketch plane (mitcad#7383).
pub use features::curve_loop::spatial_loops::SpatialLoop;

// The bolts, nuts and washers of the component libraries (mitcad#7429).
pub mod fasteners;

// Many bodies' visibility, appearances and materials in one command, for an
// import (mitcad#6827).
pub use document::BodyLooks;

// A flat face's outline and middle, for a component placed on it, and the
// face read for Mount Component (mitcad#6892).
mod face_outline;
pub use document::{FaceEdge, FaceFit, FaceHole, FaceHoleThread, TargetFace};

// The features of a placed part's or linked design's source that failed
// while other geometry of it remains (mitcad#7658).
pub mod source_failures;
// Folders of a component's Sketches and Construction folders in the
// browser (mitcad#7754).
pub use document::FeatureFolderKind;
// The design's solids that are plates, and those made sheet parts.
pub use document::{PlateCandidate, PlateLimits, PlateState, SheetPartsConverted};

// Loudspeaker drivers' data of components (mitcad#7998).
pub mod driver_data;
/// The unfinished features only `--experimental` shows.
pub use mitcad_appinfo::unfinished;
pub mod driver_values;
pub use document::{ConePick, DriverData};
// The order of a component's folders in the browser (mitcad#8211).
pub use document::{FolderListKind, FolderOrder};

// The placements Remove Component steps have ended (mitcad#8216).
pub mod ended_placements;
