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
use mitcad_model_base::internal::base64;
mod document;
pub mod exchange;
// Parameter expressions with units: the crate mitcad-expr (mitcad#777).
pub use mitcad_expr as expr;
pub mod features;
pub mod file;
pub use mitcad_model_base::ids;
// Items other Mitcad crates use; not part of this crate's API (mitcad#811).
pub mod internal;
pub use mitcad_model_base::kernel;
// Materials as objects: density, appearance and filament (mitcad#640).
pub mod material;
pub use mitcad_model_base::parameters;
mod print_fits;
// The print settings' key map: printer, process and filament keys and
// their slicer dialects (mitcad#640); the crate mitcad-print-keys
// (mitcad#777).
pub use mitcad_model_base::profile;
pub use mitcad_print_keys as print_keys;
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
// What a sketch block command did (mitcad#2110).
pub use document::BlockEdit;
// What Explode Text did (mitcad#2163).
pub use document::TextExploded;
// The linked parameter a driven dimension of a linked projection measures
// (mitcad#5756).
pub use document::SourceParameter;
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
    HoleSpec, Plane, RevolveSpec, SideEnd, Target, ThinWall, ThreadSpec, WallLocation,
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

// Geometry of other components in sketches (mitcad#100).
pub mod links;
pub use links::OccurrenceLink;

// An operation's new faces (the .f3d import's geometric check, mitcad#138).
pub use kernel::NewFace;

// Assembly constraints (mitcad#148).
pub mod constraints;

// Move Features into a Component (mitcad#171).
pub use document::AutoselectProfiles;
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
pub use document::AutoOperation;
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
    EdgePlace, GridPlace, GridZones, Inserted, MountAt, MountFrame, MountInput, MountOptions,
    MountPlan, MountPreview, MountSource,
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
pub mod print_analysis;
pub use document::{EstimateCheck, MinGapCheck, OverhangCheck, PrintAnalysis, ThinWallCheck};
// Draft Analysis (mitcad#2166).
pub use document::DraftAnalysis;
// Minimum Radius (mitcad#2518).
pub use document::MinRadiusAnalysis;
#[cfg(test)]
mod print_analysis_tests;
// The print time of a print's estimate (mitcad#5986).
pub mod print_time;
// Materials as objects and components' default materials (mitcad#640).
pub use document::{AppearanceChoice, DeletedMaterial, MaterialSource};
// What a linked design's body takes from its source (mitcad#3365).
pub use document::SourceMaterial;
// Printer and process profiles and what a body prints with (mitcad#640,
// part 3).
pub mod print_profile;
pub use document::{EffectivePrint, PrintFrom, PrintTarget};
// Libraries of materials and print profiles: base, user and project
// (mitcad#640, part 4).
pub mod print_library;
pub use document::LibraryUpdate;
// Slicers' settings files: import and export by dialect (mitcad#640, part
// 5).
pub mod print_files;
pub use document::read_print_file;
// Purge volumes on filament changes: the materials' values, the computed
// table and the design's overrides (mitcad#705).
pub mod print_purge;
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
pub mod parameters_csv;
pub use document::{CsvAction, CsvImport, CsvLimits, CsvRowOutcome};
#[cfg(test)]
mod parameters_csv_tests;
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
// The user presets of an installed Bambu-family slicer: what a ticked
// preset of a name the target has does (mitcad#830).
pub use document::{PresetChoice, SameName};
// Options of inserted components: library parts, linked designs and BUILD
// parts as expressions of the design's parameters (mitcad#801).
pub mod part_options;
pub use document::{ComponentOptions, OptionsChange, OptionsChanged};
// Tables of data that parameter expressions look values up in
// (mitcad#667, `docs/table-lookups.md`).
pub mod tables;
pub use tables::{Table, TableCell, TableColumn, Tables};
#[cfg(test)]
mod tables_tests;
// A table of the design as CSV: one file per table, units in the header
// (mitcad#804).
pub mod tables_csv;
pub use document::{TableCsvChange, TableCsvFailure, TableCsvImport};
#[cfg(test)]
mod tables_csv_tests;
// A configuration table's rows as CSV (mitcad#1044).
pub use document::{RowsCsvColumn, RowsCsvImport, RowsCsvRole};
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
pub use document::{SUMMARY_KEYS, SUMMARY_SET};
pub use file::{DesignStatistics, SaveStamp, SessionTime};
// Comments pinned to the model for an AI agent (mitcad#1119).
pub use document::{
    AttachmentSource, COMMENT_USER, Comment, CommentAttachment, CommentEdit, CommentEdited,
    CommentFound, CommentReply, CommentSketchItem, CommentStatus, CommentTarget, CommentTargetKind,
    MAX_COMMENT_IMAGE, attachment_number, comment_number,
};

// Read-only BOM grouping (mitcad#1176).
pub use document::{BomNeed, BomRow, PartSignature};

// Print plates: bodies and occurrences on plates with counts, plate-level
// print settings, 3MF files of several plates (mitcad#1050).
pub mod print_plates;
pub use document::PlateChange;

// Materials' mechanical and thermal properties shown in the design's
// units, the bundled material dataset and the materials' JSON and CSV
// files (mitcad#1213).
pub mod material_dataset;
pub mod material_exchange;
pub mod material_units;
pub use document::{DatasetMaterials, MaterialImport, NameConflict};
// Auto Fix of references a warning found again (mitcad#1223).
pub use document::{AutoFix, AutoFixLeft, Repair};
// The rolled-back features evaluated in the background (mitcad#1267).
pub use document::RolledBackRun;
// Find Repeated Parts (mitcad#1277).
pub use document::{REPEATED_PARTS_TOLERANCE, RepeatedPart, RepeatedParts};
// The suppliers' shops by region and the product links made from the
// rows' part numbers (mitcad#950).
pub mod supplier_shops;
// Linked designs' files: which changed, and read again (mitcad#1416).
pub use document::{BoardLayersLeftOut, BrokenByLink, LinkState, LinksUpdated};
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
// Sketch blocks in a design (mitcad#2110).
#[cfg(test)]
mod sketch_block_tests;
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
// A thread's face fitted to the thread (mitcad#1632).
pub use document::{AutoFixFit, NoFit, SharedChoice};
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
    LINK_COPY_FOLDER, LinkCheck, LinkCopy, check_link, copy_link_into_project, designs_to_bring,
    link_back,
};
// Form: control cages, their edits and Catmull-Clark subdivision to the
// limit surface's patches, the crate mitcad-subdiv (mitcad#1757).
pub use mitcad_subdiv as subdiv;
// The design and the files it refers to packed into a zip for a report
// (mitcad#1795).
pub use document::{DesignPackage, PackageExtra, UNSAVED_DESIGN_NAME};
// Results taken from a document for its result store and written on
// another thread (an autosave's, mitcad#1796).
pub use document::ResultWrites;
// Convert to Features: a placed library part replaced by its source's
// features, every reference to it rewritten (mitcad#1815).
pub use document::{CONVERT_LABEL, ConvertedPart};
// Sketches on cylindrical and conical faces: the face's development and
// the map between the sketch and the face (mitcad#1768).
pub use mitcad_model_base::developed;
// Assembly paths: where a body slid or turned into place first runs into
// others (mitcad#1737; the assembly_path query).
pub mod assembly_path;
#[cfg(test)]
mod assembly_path_tests;
// A component's Kind, and the Sheet Metal list (mitcad#1980).
pub use document::{ComponentKind, SheetMetalRow};
// A component's BOM Structure and the Bill of Materials' views (mitcad#1985).
pub use document::{BomStructure, BomView, BomViewList, BomViewRow};
// Free parts of flexible occurrences kept where the joints that placed
// them left them when those joints go (mitcad#2017).
pub use document::HeldFreePart;
// Mesh tools for reverse engineering: sections, decimation, repair, region
// removal, segmentation and surface fitting (mitcad#1871).
pub mod mesh_tools;
pub use document::{MAX_SECTIONS, MeshSectionRequest, MeshSections, SectionTarget};
// Assembly cuts: an Extrude, Revolve or Hole cut made in an assembly that
// machines the linked and multiply placed components it reaches there only
// (mitcad#2131).
pub mod assembly_cut;
// Linked parts of a design (mitcad#2130).
pub use document::{
    LinkPartNode, LinkPartReads, LinkPartRow, LinkPartsInput, LinkPartsSet, LinkPartsTree,
};
// Groups of user parameters, nested by path (mitcad#2180).
pub mod parameter_groups;
// Selection sets: named links to bodies, occurrences and features
// (mitcad#2192).
pub use document::{SelectionSet, SetMember};
// What an edit that changes a feature's operation takes along (mitcad#2185).
pub use document::OperationFollow;
// Why a body may not go to a print service (mitcad#2214).
pub use document::PrintServiceBlock;
// Point clouds: their files, the item kept in the design and Point Cloud
// Deviation (mitcad#2240).
pub mod point_cloud_files;
pub use document::{
    CloudColors, CloudData, CloudInsert, CloudPoints, CloudSource, DEFAULT_DEVIATION_TOLERANCE,
    DEFAULT_MAX_SAMPLES, DEFAULT_WORST, Deviation, DeviationPoint, MAX_SAMPLES, PointCloud,
    PointCloudDeviation, check_deviation_settings,
};
// Decals: images put on faces of bodies (mitcad#2244).
pub use document::{DEFAULT_DECAL_OPACITY, Decal, DecalEdit, DecalMesh, DecalSurface, DecalTarget};
// Exploded views of assemblies (mitcad#2113).
pub mod explode;
pub use document::{ExplodePart, ExplodePlacements, ExplodeState, ExplodeTrail, ResolvedStep};
// Edit in Place: a linked component edited inside the assembly that holds
// it (mitcad#2321).
pub use document::{InPlaceContext, InPlaceMode, InPlaceSource};
// Projections of the assembly linked to its file (mitcad#3496).
pub use document::{
    AssemblyProjectionList, AssemblyProjectionRequest, AssemblyProjectionSource,
    AssemblyProjectionsUpdated,
};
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
pub mod point_cloud_tools;
pub use document::{
    AlignSettings, AlignStart, AlignTarget, Alignment, CloudFilter, CloudFiltered,
    CloudReconstructed, DEFAULT_ALIGN_SAMPLES,
};
// Surface quality analyses: Zebra, Curvature Map, Isocurve Analysis and
// Environment Map (mitcad#2517): what the kernel gives of the faces, the
// values worked out of it and the analyses kept in the document.
pub use mitcad_model_base::surface_quality;
pub mod surface_analysis;
#[cfg(test)]
mod surface_analysis_tests;
pub use document::{
    CurvatureAnalysis, DEFAULT_ISOCURVES, DEFAULT_ZEBRA_STRIPES, DEFAULT_ZEBRA_WIDTH,
    EnvironmentAnalysis, IsocurveAnalysis, MAX_ISOCURVES, MAX_ZEBRA_STRIPES, SurfaceTarget,
    ZebraAnalysis, check_isocurve_count, check_limit, check_zebra_settings,
};
// Curvature combs of sketch curves and edges, with their inflections
// (mitcad#2520).
pub mod curvature_comb;
// Accessibility Analysis: the faces a tool reaches from a direction or a
// plane, the rest of the design in the way, on triangle meshes, and the
// analysis kept in the document (mitcad#2638).
pub mod accessibility;
#[cfg(test)]
mod accessibility_tests;
pub use document::{
    AccessMethod, AccessibilityAnalysis, approach_json, check_obstacle_pick, check_tool_radius,
};
// Replace Component (mitcad#2640).
pub use document::{
    ReplaceMatch, ReplaceOptions, ReplaceWith, ReplacedComponent, ReplacedReference,
    is_import_replacement_path,
};
// Interference checks kept in the document (mitcad#2664).
pub use document::{InterferenceAnalysis, InterferenceBody};
// Typed and published parameters, their form properties and the design's
// form (mitcad#2691).
pub mod parameter_forms;
pub use document::{Allowed, AllowedValue, FieldEdit, Form, FormField, FormSection, GroupEdit};
// The form of an inserted configurable component, or of a library's
// component before it is inserted, and a component with its variants
// (mitcad#2691).
pub use document::{ComponentForm, VariantFamily};
// Thickness Analysis kept in the document (mitcad#2639).
pub use document::{
    LimitSource, ThicknessAnalysis, ThicknessLimits, ThicknessScale, check_thickness_limits,
};
// The kernel inputs of a pattern's fillet and chamfer copies that fail, for
// the import's failure dump (mitcad#2722).
pub mod dressup_record;
// Simulation studies: structural analyses set up with the design, solved
// by the crate mitcad-fea (mitcad#1335).
pub mod simulation;
pub use document::{
    JobBody, PreparedSimulation, SimulationResults, SimulationSolveJob, SolveReport,
};
// Propeller studies (mitcad#6074), calculated by the crate mitcad-propeller.
pub use document::{
    PreparedPropeller, PropellerLoadSource, PropellerReport, PropellerSession, PropellerSolveJob,
};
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
// Printed circuit boards linked from their .kicad_pcb files (mitcad#2648).
pub use document::{BoardInsert, BoardInserted, is_board_path};
// Trace Image: an image reference traced into a sketch's curves, its
// pixels decoded and traced below the model (mitcad#2674).
pub use document::{ImageTrace, TraceMode, TraceOutcome, TracePreview, TraceRegion, TraceSettings};
pub use mitcad_image_trace as image_trace;
// Purchased items of a design: quantities and lengths by expressions of its
// parameters, listed by the bill of materials (mitcad#2913).
pub use document::{
    EvaluatedItem, MAX_PURCHASED_QUANTITY, PurchasedItem, PurchasedItemEdit, PurchasedRow,
};
// MitCad's folders for the variables of boards' 3D model paths, set by the
// application's preference (mitcad#3110).
pub use document::{board_model_folders, set_board_model_folders};
// Where Used: every use of one parameter in the design, read-only
// (mitcad#3112).
pub use document::{ParameterUse, ParameterUseKind};
// Every parameter's references with their model paths (mitcad#3255).
pub use document::{ModelPlace, ModelPlaceKind, ParameterLocation};
// Survey-scale point clouds (mitcad#3363): every point of a full import
// kept on disk in a point data file, and the contours and volumes of the
// ground worked out of it.
pub mod point_cloud_store;
pub use document::{ContourRequest, ContoursMade, TerrainRequest, TerrainVolume};
// Property forms: named, reusable fields that fill in typed properties
// (mitcad#3247).
pub use document::{FieldProblem, FormEditor, PropertyForm, PropertyFormField};
// How the design shows lengths (mitcad#3252).
pub use document::LengthDisplay;
// Drawings write lengths as fractions too, and a dimension may show its own
// display and alternate units (mitcad#5022).
pub use document::{
    DEFAULT_FRACTION_PRECISION, DIMENSION_UNITS, DimensionDisplay, FRACTION_PRECISIONS,
    check_fraction_precision, fractional_length_text,
};
// Save as Single Body (mitcad#3421).
pub use document::{SavedSingleBody, SingleBodyPlan};
// Which features hide a shown sketch when they start to use it: the
// user's preference (mitcad#2393, mitcad#3414).
pub use document::UsedSketchHiding;
// A feature's direct references to other components' geometry, for the
// Browser's markers on both ends (mitcad#3288).
pub mod geometry_links;
pub use geometry_links::GeometryLink;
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
// Discard History, with Flatten (mitcad#3720).
pub use document::{DiscardHistoryOptions, DiscardHistoryPlan};
// Component and body names given by text formulas (mitcad#3861).
pub use document::{NameFormula, NameFormulas};
// Symmetry Check kept in the document (mitcad#3867).
pub use document::{
    DEFAULT_SYMMETRY_TOLERANCE, MIN_SYMMETRY_TOLERANCE, SymmetryAnalysis, SymmetryPlane,
    SymmetryPlaneMode, check_symmetry_tolerance,
};
// Clone Body and a body's own timeline (mitcad#3834).
pub use document::{BodyTimeline, ClonedBody};
// What the component that holds a joint's picks allows: a linked holder,
// Flexible placements between it and the active component (mitcad#4005).
pub use document::{FlexRoute, HolderReach, linked_owner};
// Copy and Paste of bodies between designs (mitcad#4094).
pub use document::{CopiedBodies, CopiedBody, PastedBodies};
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
// The face and the holes a component is mounted by (mitcad#6095).
pub use document::mount_frames_used;
// Topology studies' optimised shapes made bodies of the design
// (mitcad#3281).
pub use document::{TopologyBody, topology_stopped};
// Thread libraries of one's own in My library and This project
// (mitcad#4520).
pub mod thread_library;
pub use document::{
    DuplicateSource, SizeFields, ThreadCopy, ThreadLibraryWrite, ThreadUpdate, export_thread_list,
};
// Project Sketch Again: what it did with a whole sketch's projection
// (mitcad#4678).
pub use document::SketchAgain;
// Move to User Parameters of any model parameter (mitcad#4788).
pub use document::MovedParameter;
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
pub mod measure_axes;
// Profile hashes kept per sketch evaluation (mitcad#5714).
pub use document::ProfileHashKind;

// View › Show's kinds and Display States (mitcad#5530).
pub use document::{DisplayStateUsers, HiddenFolders, HiddenKinds, SavedDisplay, ShowKind};

// Dependencies of a design object both ways and the impact of a change
// (mitcad#5752).
pub use document::{
    DependencyBranch, DependencyChange, DependencyDirection, DependencyEdge, DependencyImpact,
    DependencyNode, DependencyReason, DependencyStart, DependencyTarget, EdgeState, ImpactItem,
    TrialOutcome, dependency_tree,
};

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
pub mod thread_recognition;
pub use document::{ConvertedThread, ThreadPick};

// Infill Zones of a body and Use in Print Settings of a study's optimised
// infill (mitcad#6068).
pub use document::{EffectiveZones, UsedInfill, UsedZone};

// A design kept only for its copies: its evaluated geometry dropped
// (mitcad#5976, `Document::keep_for_copies`).
#[cfg(test)]
mod copy_source_tests;

// The first occurrence an interactive insert places in an empty parent,
// grounded as the base (mitcad#5831).
pub use document::FirstPlacement;

// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818).
pub use document::ConstraintBreak;

// Surface Type Analysis kept in the document (mitcad#5960).
pub use document::{SurfaceClass, SurfaceTypeAnalysis};

// What reading linked designs took: restored from the result store,
// evaluated, stored (mitcad#6131).
pub use document::LinkedWork;

// A supplier's order list from a Bill of Materials' rows (mitcad#6166).
pub mod order_list;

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
pub use document::{LoneInstance, PlacedSketchSymbol, SketchSymbolForm};

// A part placed on a hole mount frame, and sized by the hole (mitcad#6398).
pub use document::{FittedSize, HOLE_CLEARANCE, HoleFrame, MountSize};

// The names of faces copied by patterns and mirrors, read by the threads
// query and by Print Appearance (mitcad#6169).
pub mod copied_faces;
// The relief of the appearances' height images in the 3D print
// (mitcad#6169).
pub use document::{
    DEFAULT_PRINT_DETAIL, MAX_PRINT_DEPTH, PRINT_DETAIL, PrintAppearance, PrintAppearanceFaces,
    PrintFaceScope, PrintSmooth,
};
// The bundled materials' values against published ones.
#[cfg(test)]
mod material_values_tests;

// A bent board's two shapes: its state and `switch_board`.
pub use document::{BoardState, Switched};
