// SPDX-License-Identifier: MIT
//! Feature definitions and the interface every feature type implements.
//!
//! Each feature type lives in its own module with its definition struct,
//! generic over how values refer to parameters (`P`): [`ParamId`] in the
//! model, the parameter name in design files and a name or a number
//! ([`ValueInput`]) in commands. The struct's serde form is the file and
//! command form of the feature. A type implements:
//!
//! - `map_params`, which converts between the value forms field by field
//!   and names each field's slot (`"extent.distance"`), used for error
//!   locations, parameter comments and keeping parameters on edits;
//!   `map_params!` (`mapping.rs`) writes it from the list of fields when
//!   every value maps under its field's name;
//! - [`FeatureInfo`]: static references, validation against the features
//!   before it, value checks for new features, and what the feature does to
//!   the design around it: the bodies it changes and whether the result
//!   store takes its results, which every type has to answer (`effects.rs`);
//! - [`Evaluate`]: evaluation against the body state left by the previous
//!   features, through an [`EvalContext`] that records what it reads for the
//!   recompute cache.
//!
//! Adding a feature type means a new module and one line in
//! `feature_types!` below; nothing else lists the types.

pub mod base;
pub mod chamfer;
pub mod construction;
pub mod extrude;
pub mod fillet;
pub mod geom_ref;
pub mod sketch;
// Profile features (F1).
pub mod hole;
pub mod reference;
pub mod revolve;
pub mod thread;
pub use mitcad_model_leaves::features::thread_table;
// Transforms, patterns, mirrors, combine and primitives (F4).
pub mod align;
pub mod bodies;
pub mod combine;
pub mod mirror;
pub mod moves;
pub mod pattern;
pub mod primitive;
pub mod scale;

// Face operations (F2).
pub mod delete_face;
pub mod draft;
#[cfg(test)]
mod f2_tests;
pub mod face_refs;
#[cfg(test)]
mod geometry_notes_tests;
pub mod offset_face;
pub mod replace_face;
pub mod shell;
pub mod split_body;
pub mod split_face;

// Sweeps, lofts, pipes, coils, ribs and webs (F3).
pub mod coil;
pub mod loft;
pub mod path;
pub mod pipe;
pub mod rib;
pub mod sweep;

// Components and occurrences (F6).
pub mod occurrence;

// FreeCAD helices (mitcad#4).
pub mod helix;

// Joints between occurrences (mitcad#55).
pub mod joint;

// Fillets and chamfers repeated by patterns and mirrors (mitcad#105).
pub(crate) mod dressup_copies;

// Assembly constraints (mitcad#148).
pub mod constraint_set;

// Placeholders of imported items that did not come in (mitcad#170).
pub mod placeholder;
// Pattern at independently referenced points (mitcad#197).
pub mod point_pattern;
pub use point_pattern::PointPatternDef;
// Bodies taken out of the design.
pub mod remove_body;
pub use remove_body::RemoveBodyDef;
// Bodies of other components copied, linked to them (mitcad#324).
pub mod derive;
pub use derive::DeriveDef;
// BUILD: derived parts and bound lengths (mitcad#375).
pub mod bound_length;
pub mod derived_part;
// An end cut to a face (mitcad#8196), measured by a bound length or an edge
// frame.
pub mod end_trim;
pub use bound_length::BoundLengthDef;
pub use derived_part::DerivedPartDef;
// Mesh bodies refused by surface operations (mitcad#399).
pub(crate) mod surface_bodies;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub(crate) use base::face_numbers;
pub use base::{BaseBody, BaseDef, Brep, LinkedSource};
pub use chamfer::{ChamferCorner, ChamferDef, ChamferSetDef, ChamferSizeDef};
pub use construction::{ConstructionAxisDef, ConstructionPlaneDef, ConstructionPointDef};
pub use extrude::ProfileRead;
pub use extrude::{Extent, ExtrudeDef, Operation, ProfileRef};
pub use extrude::{Side, Start, Thin, ThinSide};
pub use fillet::{
    Continuity, CurvatureSection, FilletDef, FilletSetDef, FilletSizeDef, MidRadius,
    NarrowFaceRide, VariableLaw,
};
pub use geom_ref::{GeomRef, PathRef, Want};
pub use hole::{HoleDef, HoleExtent, HoleKind, HolePlacement, HoleThread, SketchPoint};
pub use reference::{ExtentObject, FaceRef};
pub use revolve::{RevolveDef, RevolveExtent};
pub use sketch::{FrameDef, SketchDef, SketchOutput, SketchPlane};
pub use thread::{ThreadDef, ThreadEnd, ThreadSize};
pub use thread_table::{ThreadData, ThreadStandard};
pub use {
    align::{AlignDef, AlignRef},
    combine::{CombineDef, CombineOperation, CombineTool},
    mirror::MirrorDef,
    moves::{MoveDef, MoveSpec},
    pattern::{
        CircularAxis, CircularPatternDef, ComputeOption, PathPatternDef, PatternDirection,
        PatternObjects, RectangularLayout, RectangularPatternDef, SpacingType, UnroundedEdges,
    },
    primitive::{BoxDef, CylinderDef, SphereDef, TorusDef, TorusPosition},
    scale::{ScaleDef, ScaleSpec},
};

// Face operations (F2).
pub use delete_face::DeleteFaceDef;
pub use draft::DraftDef;
pub use face_refs::UNSUPPORTED;
pub use offset_face::OffsetFaceDef;
pub use replace_face::ReplaceFaceDef;
pub use shell::ShellDef;
pub use split_body::SplitBodyDef;
pub use split_face::SplitFaceDef;

// Sweeps, lofts, pipes, coils, ribs and webs (F3).
pub use coil::{CoilDef, Helix};
pub use loft::{EndCondition, LoftDef, LoftSectionDef};
pub use path::{CurvePath, SketchCurves};
pub use pipe::PipeDef;
pub use rib::{RibCorners, RibDef, RibDirection, RibExtent, WebDef};
pub use sweep::{PathExtent, SweepDef, SweptCurves};

// Components and occurrences (F6).
pub use occurrence::{CapturePositionDef, ComponentFromBodiesDef, MoveOccurrenceDef, Position};
// FreeCAD helices (mitcad#4).
pub use helix::{HelixConstruction, HelixDef};
// Joints between occurrences (mitcad#55).
pub use joint::{
    AsBuiltJointDef, FrameOverride, JointDef, JointOrigin, JointOriginDef, JointPosition, Limit,
    Limits, OccurrencePath, RelativeFrame, RigidGroupDef,
};
// A joint origin's direction on a point (mitcad#3185).
pub use joint::OriginDirection;
// Assembly constraints (mitcad#148).
pub use constraint_set::{ConstraintRow, ConstraintSetDef, ConstraintType};
// Placeholders of imported items that did not come in (mitcad#170).
pub use placeholder::PlaceholderDef;
// Assembly-scoped Extrude Cut (mitcad#200).
pub mod extrude_scope;
pub mod sheet;
pub use sheet::{SheetFaceDef, SheetRulesDef};
// The Sheet Rules' values for the Manufacturing Check (mitcad#7292).
pub mod sheet_folded;
pub mod sheet_limits;
pub use sheet_folded::{
    SheetBendDef, SheetCornerChamferDef, SheetCornerRoundDef, SheetFlangeDef, SheetFoldDef,
};
// Sheet-metal Unfold, Refold and the minimal Cut (mitcad#208).
pub mod sheet_unfold;
pub use sheet_unfold::{SheetRefoldDef, SheetUnfoldDef};
pub mod sheet_cut;
pub use sheet_cut::SheetCutDef;
// Sheet-metal corner relief (mitcad#209).
pub mod sheet_relief;
pub use sheet_relief::SheetCornerReliefDef;
// The faces a pattern's optimized compute option copies.
mod face_copy;
// Patterns of identical copies built once and combined at once (mitcad#2694).
mod copy_once;
// Faces, edges and vertices found again after a sketch change (mitcad#272).
pub(crate) mod renamed;
// The walls of ordinary cuts in a sheet a later feature builds again
// (mitcad#7447).
pub(crate) mod cut_walls;
// The ends of a sweep turned about a bend's axis, by their names in saved
// designs (mitcad#7053).
mod turned_ends;
// Body ids of a split's pieces kept by matching remembered pieces (mitcad#408).
pub mod pieces;
pub use pieces::{PieceGroup, PieceMark, SplitPieces};
// Sheet-metal Contour Flange, Convert to Sheet Metal and Perforate (mitcad#461).
pub mod sheet_contour;
pub use sheet_contour::SheetContourDef;
pub mod sheet_perforate;
pub use sheet_perforate::SheetPerforateDef;
pub mod sheet_convert;
pub use sheet_convert::SheetConvertDef;
// Motion links between joints (mitcad#466).
pub mod motion_link;
pub use motion_link::{Coupling, Follower, LinkSize, LinkedMotion, MotionLinkDef};
// Emboss: profiles raised or sunk on faces, wrapped on cylinders (mitcad#458).
pub mod emboss;
pub use emboss::{EmbossDef, EmbossMode};
// Bounding solids: a box around bodies grown by a margin (mitcad#460).
pub mod bounding_solid;
pub use bounding_solid::BoundingSolidDef;
// Boundary Fill: solids of the cells tool bodies enclose (mitcad#457).
pub mod boundary_fill;
pub use boundary_fill::BoundaryFillDef;
// Convert Mesh: mesh bodies rebuilt as planes and cylinders (mitcad#462).
pub mod mesh_convert;
pub use mesh_convert::MeshConvertDef;
// Patch, Stitch and Thicken: surface bodies filled, sewn and made solid (mitcad#456).
pub mod patch;
pub mod stitch;
pub mod thicken;
pub use patch::{EdgeContinuity, Opening, PatchDef, PatchLoop};
pub use stitch::StitchDef;
pub use thicken::ThickenDef;
// Surface modelling: surface bodies and their features (mitcad#455).
pub mod extend_surface;
pub mod offset_surface;
pub mod ruled_surface;
pub mod surface_sweeps;
pub use extend_surface::ExtendSurfaceDef;
pub use offset_surface::OffsetSurfaceDef;
pub use ruled_surface::RuledSurfaceDef;
pub mod sheet_edges;
pub use sheet_edges::OpeningEdgesRef;
pub mod reverse_normal;
pub mod trim_surface;
pub mod unstitch;
pub mod untrim_surface;
pub use reverse_normal::ReverseNormalDef;
pub use trim_surface::TrimSurfaceDef;
pub use unstitch::UnstitchDef;
pub use untrim_surface::UntrimSurfaceDef;
pub mod blend_surface;
pub mod boundary_surface;
pub mod fair_surface;
pub mod match_surface;
pub use blend_surface::BlendSurfaceDef;
pub use boundary_surface::BoundarySurfaceDef;
pub use fair_surface::FairSurfaceDef;
pub use match_surface::MatchSurfaceDef;
// Plastic part features and plastic rules (mitcad#459).
pub mod plastic;
pub use plastic::{BossDef, GrooveDef, LipDef, PlasticRuleDef, RestDef, SnapFitDef};
// Bodies moved into another component on the timeline (mitcad#465).
pub mod body_transfer;
pub use body_transfer::BodyTransferDef;
// Gears: spur, helical, herringbone, ring, rack and bevel (mitcad#472).
pub mod gear;
pub use gear::{GearDef, GearKind};
pub use mitcad_model_leaves::features::gear_profile;
// Faces moved by a rigid motion (mitcad#343).
pub mod move_face;
pub use move_face::MoveFaceDef;
// Scale patterns: copies scaled where they are (mitcad#539).
pub mod scale_pattern;
pub use scale_pattern::ScalePatternDef;
// Timing belt pulleys and idlers (mitcad#562).
pub mod pulley;
pub use mitcad_model_leaves::features::pulley_profile;
pub use pulley::{PulleyDef, PulleyKind};
// Printable bearings: print-in-place and airsoft-ball bearings (mitcad#577).
pub use mitcad_model_leaves::features::bearing_sizes;
pub mod printable_bearing;
pub use printable_bearing::{Element, PrintableBearingDef};
// Seats on shafts and in holes: pulleys and gears placed by a shaft (mitcad#578).
pub mod seat;
pub use seat::{Seat, SeatFrame};
// `map_params!`: the regular `map_params` written from the fields
// (mitcad#586).
mod mapping;
// Placement by picked geometry; Gear Pair and Belt Drive (mitcad#656).
pub use mitcad_model_leaves::features::drives;
pub mod place_at;
pub use place_at::{PlaceAt, Placed};
// Clearance holes and head recesses by screw size (mitcad#903).
pub use mitcad_model_leaves::features::hole_sizes;
// Feature inputs drawn where they were: a Fillet's or Chamfer's picked
// edges kept with its result (mitcad#957).
pub mod inputs;
pub use inputs::FeatureInputs;
// What a Join touches in child occurrences when it touches none of its
// participants (mitcad#958).
mod join_elsewhere;
// Dogbone: relief cuts at a body's inside corners for a router bit
// (mitcad#1011).
pub mod dogbone;
pub use dogbone::{DogboneDef, DogboneKind};
// Mortise and Tenon: a tenon on one body and its mortise in another (mitcad#1012).
pub mod mortise_tenon;
pub use mortise_tenon::MortiseTenonDef;
// Envelope: a light outer skin of bodies, gaps and holes smaller than a
// detail size closed over (mitcad#1271).
pub mod envelope;
pub use envelope::EnvelopeDef;
// The control cages imported Form bodies keep (mitcad#1365).
pub mod cage;
pub use cage::ControlCage;
// Intersection Curve: a 3D curve from the curves of two sketches, a path
// (mitcad#1405).
pub mod intersection_curve;
pub use intersection_curve::IntersectionCurveDef;
// 3D Sketch: points and lines in a frame that follows a support
// (mitcad#1521).
pub mod spatial_sketch;
pub use spatial_sketch::{SpatialSketchDef, SpatialSketchOutput};
// Pipe and Sweep along curves of 3D sketches (mitcad#1523).
pub mod spatial_path;
pub use spatial_path::SpatialPath;
// Flex: flexible items routed through the model (mitcad#1713).
pub mod flex;
pub use flex::{FlexDef, FlexNode, FlexOutput};
// Coordinate System: a frame at a point with axes along edges, for
// sketches, joints and exports in a chosen frame (mitcad#1775).
pub mod coordinate_system;
pub use coordinate_system::CoordinateSystemDef;
// Helix Curve: a helical 3D curve about an axis, a path (mitcad#1777).
pub mod helix_curve;
pub use helix_curve::HelixCurveDef;
// Start and End Setback of a Coil and a Helix Curve (mitcad#8169).
pub mod setback;
pub use setback::Setback;
// The edges that may have taken a lost projection source's place
// (mitcad#1784).
pub(crate) mod projection_successors;
// Form: subdivision surfaces from an editable control cage (mitcad#1757).
pub mod form;
pub use form::FormDef;
// Edge frame: BUILD's frames along a straight edge on a face, for a member
// along an edge (mitcad#1814).
pub mod edge_frame;
pub use edge_frame::EdgeFrameDef;
// Fill Cavity: a closed pocket of a body filled up to a plane (mitcad#1818).
pub mod fill_cavity;
pub use fill_cavity::FillCavityDef;
// Sketches on cylindrical and conical faces: their development, curves
// and profiles on the face (mitcad#1768).
pub(crate) mod developed;
// Press Pull on a face continued Straight or Along the walls, tapered
// (mitcad#1850).
pub mod press_pull;
pub use press_pull::{Continuation, PressPullDef, TaperType};
// Sheet parts by material and process (mitcad#1939): Finger Joint, T-Nut
// Slot and Flat Pack of laser sheet.
pub mod finger_joint;
pub use finger_joint::FingerJointDef;
pub mod t_nut_slot;
pub use t_nut_slot::TNutSlotDef;
pub mod flat_pack;
pub use flat_pack::FlatPackDef;
// Panelize: a body's faces split off as panels of one thickness, step by
// step (mitcad#2005).
pub mod panelize;
pub use panelize::{PanelResult, PanelizeDef};
// Mesh tools for reverse engineering: Decimate, Repair, Remove Region,
// Segment and Fit Surface (mitcad#1871).
pub mod mesh_tools;
pub use mesh_tools::{
    FitKind, MeshDecimateDef, MeshFitSurfaceDef, MeshLasso, MeshRemoveDef, MeshRepairDef,
    MeshSegmentDef,
};
// Cell Grid: sketch profiles filled with cells cut from bodies (mitcad#2238).
pub mod cell_grid;
pub use cell_grid::CellGridDef;
// Cone: a cone or a frustum beside the other primitives (mitcad#2239).
pub use primitive::ConeDef;
// End caps: a plate closing a tube's or a profile's open end (mitcad#2243).
pub mod end_cap;
pub use end_cap::EndCapDef;
// Isoparametric Curve: a face's u or v curves as 3D curves (mitcad#2522).
pub mod isoparametric_curve;
pub use isoparametric_curve::IsoparametricCurveDef;
// Lofted Flange: a sheet transition between two profiles (mitcad#2512).
pub mod sheet_lofted;
pub use sheet_lofted::SheetLoftedFlangeDef;
// Mesh tools that change a mesh's shape: Smooth, Combine, Offset and Shell,
// Align and Plane Cut (mitcad#2515).
pub mod mesh_shape_tools;
pub use mesh_shape_tools::{
    MeshAlignDef, MeshCombineDef, MeshCombineOp, MeshCutKeep, MeshOffsetDef, MeshOffsetMode,
    MeshOffsetSide, MeshPlaneCutDef, MeshPointPair, MeshRegion, MeshSmoothDef,
};
// Wood Joint: woodworking joints between two parts, on Mortise and
// Tenon's model (mitcad#2604).
pub mod wood_joint;
pub use wood_joint::{WoodJointDef, WoodJointKind};
// Bead: ribs pressed into a sheet along sketch lines (mitcad#2645).
pub mod sheet_bead;
pub use sheet_bead::SheetBeadDef;
// Split for the print bed: a body cut into pieces that fit the printer's
// bed, joined by pins or dovetails (mitcad#2691).
pub mod split_for_bed;
pub use split_for_bed::{BedCuts, Connector, SplitForBedDef};
// Table Pattern: a copy of features for each row of a design table, at
// the row's place and with the row's values (mitcad#2691).
pub mod table_pattern;
pub use table_pattern::{TablePatternDef, TablePlacement};
// Shaft Spline: ISO 4156, DIN 5480 and ISO 14 splines on shafts and in
// bores (mitcad#2646).
pub mod shaft_spline;
pub use shaft_spline::{ShaftSplineDef, SplineFit, SplineRoot, SplineStandard};
// Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).
pub mod midsurface;
pub use midsurface::{FacePair, MidsurfaceDef};
// Weld: fillet, groove, spot and stake welds between two parts, their
// beads solid bodies or cosmetic curves (mitcad#2644).
pub mod weld;
pub use weld::{WeldBead, WeldDef, WeldGap, WeldPiece, WeldRuns, WeldSides, WeldType};
// Kerf Cuts: kerfs cut into a board so that it bends to a radius
// (mitcad/Mitcad#964).
pub mod kerf_cuts;
pub use kerf_cuts::{KerfCutsDef, KerfCutsOutput};
// Blend Curve: a 3D curve between two sketch curve ends, G1 or G2 at each
// (mitcad#3116).
pub mod blend_curve;
pub use blend_curve::{BlendCurveDef, BlendEndRef, CurveEnd, EndCurve};
// Contour Roll: a rolled sheet from an open profile turned about an axis
// (mitcad#3126).
pub mod sheet_contour_roll;
pub use sheet_contour_roll::{RollUnroll, SheetContourRollDef};
// Extend: a free edge of a sheet's flat panel moved outward in its plane
// (mitcad#3117).
pub mod sheet_extend;
pub use sheet_extend::SheetExtendDef;
// Punch: library forms (louver, dimple, knockout, lance, flanged hole)
// placed at points of a flat panel of a sheet (mitcad#3121).
pub mod sheet_punch;
pub use sheet_punch::SheetPunchDef;
// Contour Flange on an edge of a sheet: a cross-section's bends and walls
// added to the sheet (mitcad#3127).
pub mod sheet_contour_flange;
pub use sheet_contour_flange::{SheetContourExtent, SheetContourFlangeDef};
// Corner Seam and Rip on an existing sheet (mitcad#3123).
pub mod sheet_seam;
pub use sheet_seam::{SheetCornerSeamDef, SheetRipDef, SheetRipMode, SheetSeamType};
// Curves of one sketch or several cut at the joins that close them, for
// Boundary Surface's loop and profiles of curves (mitcad#3212).
pub mod curve_loop;
pub use curve_loop::{CurvePortion, ProfileCurves};
// Keep Pieces: Split Body's Separate Pieces, the picked solids and sheets
// of a body kept without a splitting tool (mitcad#3208).
pub mod keep_pieces;
pub use keep_pieces::KeepPiecesDef;
// Reference Faces and Reference Edges: faces or an edge chain of bodies,
// also of other components, reused linked to their sources and detachable
// (mitcad#3200).
pub mod reference_geometry;
pub use reference_geometry::{
    DetachedEdges, DetachedFaces, ReferenceEdgesDef, ReferenceFacesDef, ReferenceSource,
};
// Profile offsets of a solid Extrude or Revolve: its profiles offset in
// their sketch plane before the solid is built (mitcad#3211).
pub mod profile_offset;
pub use profile_offset::ProfileOffset;
// Components in Rectangular, Circular and Path Pattern and Mirror, and sets
// of components that follow a pattern of holes (mitcad#3111).
pub mod component_pattern;
pub use component_pattern::FollowPattern;
// 3D Equation Curve: a feature curve of formulas x(t), y(t), z(t) in a
// frame, without a sketch (mitcad#3222).
pub mod equation_curve;
pub use equation_curve::EquationCurveDef;
// Router Edge: a router bit's profile along edges of a face or along a
// path on it (mitcad#2604, step 6).
pub mod router_edge;
pub use router_edge::{RouterChain, RouterEdgeDef, RouterEnds, RouterRun};
// Curve on Face and Offset Curve: a free curve through points on a face
// and a curve offset along a face (mitcad#3532).
pub mod curve_on_face;
pub use curve_on_face::CurveOnFaceDef;
pub mod offset_curve;
pub use offset_curve::OffsetCurveDef;
// Pocket Insert (mitcad#3672): one seated joint and its pocket and slot.
pub mod pocket_insert;
pub use pocket_insert::PocketInsertDef;
// Composite Curve: curves of sketches, edges and curve features joined end
// to end into one curve feature (mitcad#3866).
pub mod composite_curve;
pub use composite_curve::{CompositeCurveDef, CompositePick, CurveRun, JoinedPath, curve_run};
// Print Regions (mitcad#3837): areas painted for multicolour printing, or
// split into closed pieces.
pub mod print_regions;
pub use print_regions::{AngleGrowth, HeightBand, PrintRegion, PrintRegionPick, PrintRegionsDef};

// Chamfer's vertex form: corners cut off (mitcad#3943).
pub use chamfer::{ChamferEdgeDistanceDef, ChamferVertexDef, ChamferVertexSizeDef};
// Curve Through Points: a spline or a straight path with corner radii
// through points picked in order, without a sketch (mitcad#4130).
pub mod curve_through_points;
pub use curve_through_points::{
    CurveThroughPointsDef, PointsEnd, ThroughEnd, ThroughForm, ThroughPoint,
};
// Open sketch curves of a split's or a trim's tool lengthened by Extend
// Splitting Tool (mitcad#4509).
pub(crate) use mitcad_model_leaves::features::tool_curves;
// Measured Parameter: a value Measure measures kept in a read-only
// parameter at its place in the timeline (mitcad#4708).
pub mod measured_parameter;
pub use measured_parameter::{MeasuredParameterDef, MeasuredPick, MeasuredValue};
// Knurl: a knurled band of DIN 82 / ISO 13444 on cylindrical faces
// (mitcad#4614).
pub mod knurl;
pub use knurl::{KnurlDef, KnurlForm};
// Support Regions: areas of a body marked as support enforcers or
// blockers for the slicer (mitcad#4406).
pub mod support_regions;
pub use support_regions::{SupportRegion, SupportRegionsDef};
// Wrap Body: bodies bent round an axis parallel to a neutral face
// (mitcad#5024).
pub mod wrap_body;
pub use wrap_body::WrapBodyDef;
// The curves of a surface Extrude or Revolve: a sketch's curves or a curve
// feature's curve (mitcad#5021).
pub mod sheet_curves;
pub use sheet_curves::{FeatureCurveRef, SheetCurves};
// The tool of Trim and Split Face: a face operation's tool or a curve
// feature's curve on the surface (mitcad#5358).
pub mod cut_tool;
pub use cut_tool::CutTool;
// The tool a feature's cutter sizes were taken from (mitcad#7226).
pub mod cutter;
pub use cutter::CutterOrigin;
// Increments, a boundary and copies placed by hand of Rectangular,
// Circular and Path Pattern (mitcad#5440).
pub mod pattern_steps;
pub use pattern_steps::{CopyOverride, ParamStep, PatternBoundary};
// Tube: a cylinder less a coaxial cylinder, beside the other primitives
// (mitcad#5761).
pub use primitive::TubeDef;
// Flatten: faces laid flat as one net, a surface body in one plane
// (mitcad#6260).
pub mod flatten;
pub use flatten::{FlattenDef, FlattenPlacement};
// A Sweep's, Pipe's or Loft's path that meets itself or passes closer to
// itself than the profile is wide, across its pieces (mitcad#5639).
pub(crate) mod path_meets;
// Faces that keep the appearance of the body they came from: Combine's
// Keep Appearances (mitcad#5759).
pub mod kept_faces;
pub use kept_faces::{FaceSource, KeptFace};
// A joint's offsets measured from faces (mitcad#5789).
pub use joint::{OffsetFrom, OffsetReference};
// What a joint is turned towards: a pipe between two ends a little aside.
pub use joint::JointAim;
// Thread Conversion: a modelled thread's grooves replaced by the plain face
// a cosmetic thread goes on (mitcad#5749).
pub mod thread_conversion;
pub use thread_conversion::ThreadConversionDef;
// Bump Bending: a smooth turn of a sheet as small parallel bends
// (mitcad#5823).
pub mod sheet_bump;
pub use sheet_bump::SheetBumpBendDef;
// What single feature types give besides bodies, carried whole to their
// results (mitcad#6462).
pub mod extras;
pub use extras::Extras;
// What a feature does to the design around it, by its definition
// (mitcad#6462).
pub mod effects;
pub use effects::{ChangedBodies, Reach, RecomputeRole};
// Shaft Groove: retaining ring grooves and keyways cut to the size of the
// shaft or the bore (mitcad#6397).
pub mod shaft_groove;
pub use shaft_groove::{GrooveKind, GrooveStandard, KeyFit, KeywayEnds, OffsetTo, ShaftGrooveDef};
// Infill Zones: closed meshes of a body printed with their own infill
// densities (mitcad#6068).
pub mod infill_zones;
pub use infill_zones::{InfillZone, InfillZonesDef};
// Swept Flange: a profile carried along edges of a sheet's flat face
// (mitcad#6670).
pub mod sheet_swept_flange;
pub use sheet_swept_flange::SheetSweptFlangeDef;
// Every link of a feature to geometry of other components (mitcad#6459).
pub(crate) mod feature_links;
// A wing panel from a root and a tip airfoil (mitcad#6185).
pub mod wing;
pub use wing::{WingBodies, WingDef, WingSection, WingSymmetry, Wingtip};
// Rebuild Surface: B-spline faces with fewer control points (mitcad#6976).
pub mod rebuild_surface;
pub use rebuild_surface::RebuildSurfaceDef;
// A connection point's threaded end (mitcad#6756).
pub mod mount_thread;
pub use mount_thread::{MountThread, MountThreadSide, NominalThread};
// References to a coil's faces saved while each was one face, and planes on
// a thread's flat end that is the body's end face now (mitcad#7056).
mod coil_sides;
mod thread_ends;
pub(crate) use coil_sides::{in_whole_faces, tell_elsewhere, tell_unsure, unsure_joined};
// The pipe end of a connection point (mitcad#7161).
pub mod mount_port;
pub use mount_port::{MountPort, PortBolts, PortJoint};
// Paths and curve lists along a curve Break split (mitcad#6979).
pub(crate) mod broken_curves;
// Bend Board: bends a board cut by Kerf Cuts around its kerfs.
pub mod bend_board;
pub use bend_board::{BendBoardDef, BendBoardOutput};
// Flatten Board: lays a board that Bend Boards bent flat again.
pub mod flatten_board;
pub use flatten_board::FlattenBoardDef;
// Whether a board is bent or flat, and its frames, through the timeline.
pub mod board_state;
// Bend Again: bends a board that a Flatten Board laid flat back.
pub mod bend_again;
pub use bend_again::BendAgainDef;
// Silhouette Curve: where faces turn away from a direction, or have a draft
// angle along it (mitcad#7003).
pub mod silhouette_curve;
pub use silhouette_curve::SilhouetteCurveDef;
// Living Hinge (mitcad#7214).
pub mod living_hinge;
pub use living_hinge::LivingHingeDef;
// Jog: a step in a sheet along a sketch line (mitcad#7240).
pub mod sheet_jog;
pub use sheet_jog::{JogMeasure, SheetJogDef};
// Wing Structure: the ribs and spars inside a wing (mitcad#7196).
pub mod wing_structure;
pub use wing_structure::WingStructureDef;
// A sweep's path that ends along its own profile (mitcad#7408).
pub(crate) mod path_on_profile;
// Where a Rigid joint's origin lies on a flat face (mitcad#6892).
pub mod joint_place;
pub use joint_place::JointPlace;
// A propeller: a hub and equal blades from stations of round sections and
// airfoils (mitcad#7254).
pub mod propeller;
pub use propeller::PropellerDef;
// Linear Dimension and Radial Dimension: a distance between two faces, or a
// bore's or a boss's radius, set to a value (mitcad#7919).
pub mod face_dimension;
pub use face_dimension::{LinearDimensionDef, RadialDimensionDef};

// New Bodies and New Components of Extrude and Revolve: a body or a
// component of its own for each selected area (mitcad#7513).
pub mod areas;
pub use areas::{AreaDef, Pick, area_body, area_of};

// What a Measured Parameter keeps of a wing and its structure (mitcad#7785).
pub mod wing_values;
// Fillet Radius: a rounding's radius set to a value (mitcad#8202).
pub mod rounding_radius;
pub use rounding_radius::RoundingRadiusDef;
// Remove Component: a placement ended on the timeline (mitcad#8216).
pub mod remove_component;
pub use remove_component::RemoveComponentDef;
// Steel frames (mitcad#7286): base plates, end plates, splice plates and
// gussets, what they cut out of their members, and member ends coped to
// others.
pub mod cope;
pub mod frame_plate;
pub mod plate_cut;
pub use cope::CopeDef;
pub use frame_plate::{FramePlateDef, PlateKind};
pub use plate_cut::PlateCutDef;
// One run of a curve in several runs apart, as an end refers to it
// (mitcad#8128).
pub mod curve_runs;
pub use curve_runs::{CurveRunRef, RunAt};
// Fan: axial fans, ducted fans and blowers on the propeller's blades
// (mitcad#8138).
pub mod fan;
pub use fan::FanDef;

use crate::assembly::Assembly;
use crate::datum::Datum;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLinkExt;
use crate::parameters::{ParamId, Parameters};
use crate::recompute::{BodyState, FeatureResult, Pending, Read, Version, Versioned};
use crate::topo::EdgeName;
use crate::transform::Transform;

// A value in a command (moved down to the base, mitcad#780).
pub use mitcad_model_base::values::ValueInput;

macro_rules! feature_types {
    ($($variant:ident($def:ident)),* $(,)?) => {
        /// The definition of a feature; the serde tag `type` is the type name.
        /// Reading it first brings earlier forms up to date ([`migrate`]).
        #[derive(Debug, Clone, PartialEq, Serialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        pub enum FeatureDef<P = ParamId> {
            $($variant($def<P>),)*
        }

        /// [`FeatureDef`] as it is read, after [`migrate`].
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum FeatureDefIn<P> {
            $($variant($def<P>),)*
        }

        impl<'de, P: Deserialize<'de>> Deserialize<'de> for FeatureDef<P> {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let mut value = serde_json::Value::deserialize(deserializer)?;
                migrate(&mut value);
                refuse_per_area(&value).map_err(serde::de::Error::custom)?;
                Ok(match FeatureDefIn::<P>::deserialize(value).map_err(serde::de::Error::custom)? {
                    $(FeatureDefIn::$variant(def) => Self::$variant(def),)*
                })
            }
        }

        impl<P> FeatureDef<P> {
            /// The type name in files and commands, e.g. `extrude`.
            pub fn type_name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $def::<P>::TYPE,)*
                }
            }

            /// The base of default feature names, e.g. `Extrude` for `Extrude1`.
            pub fn base_name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $def::<P>::BASE_NAME,)*
                }
            }

            /// Converts the value fields; `f` gets each field's slot and value.
            pub fn map_params<Q, E>(
                &self,
                f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
            ) -> Result<FeatureDef<Q>, E> {
                Ok(match self {
                    $(Self::$variant(def) => FeatureDef::$variant(def.map_params(f)?),)*
                })
            }
        }

        impl FeatureDef {
            /// Every feature type's name, in the order of the types (what
            /// MCP lists, mitcad#714).
            pub const TYPE_NAMES: &'static [&'static str] = &[$($def::<ParamId>::TYPE,)*];

            /// [`FeatureDef::base_name`] by the type's name, for a
            /// definition still incomplete (mitcad#6699); None for no such
            /// type.
            pub fn base_name_of(type_name: &str) -> Option<&'static str> {
                $(if type_name == $def::<ParamId>::TYPE {
                    return Some($def::<ParamId>::BASE_NAME);
                })*
                None
            }

            pub fn info(&self) -> &dyn FeatureInfo {
                match self {
                    $(Self::$variant(def) => def,)*
                }
            }

            /// The evaluation of its type; through the table, since a
            /// `dyn Evaluate` brings every type's.
            pub(crate) fn evaluator<K: Kernel>(&self) -> &dyn Evaluate<K> {
                (crate::model_table::ModelTable::<K>::of().evaluator)(self)
            }

            /// [`FeatureDef::evaluator`] itself, for the table.
            pub(crate) fn evaluator_here<K: Kernel>(&self) -> &dyn Evaluate<K> {
                match self {
                    $(Self::$variant(def) => def,)*
                }
            }
        }
    };
}

feature_types! {
    Sketch(SketchDef),
    Extrude(ExtrudeDef),
    Fillet(FilletDef),
    Chamfer(ChamferDef),
    // Face operations (F2).
    Shell(ShellDef),
    Draft(DraftDef),
    OffsetFace(OffsetFaceDef),
    DeleteFace(DeleteFaceDef),
    ReplaceFace(ReplaceFaceDef),
    SplitBody(SplitBodyDef),
    SplitFace(SplitFaceDef),
    ConstructionPlane(ConstructionPlaneDef),
    ConstructionAxis(ConstructionAxisDef),
    ConstructionPoint(ConstructionPointDef),
    Base(BaseDef),
    Revolve(RevolveDef), Hole(HoleDef), Thread(ThreadDef),
    // Transforms, patterns, mirrors, combine and primitives (F4).
    RectangularPattern(RectangularPatternDef), CircularPattern(CircularPatternDef), PathPattern(PathPatternDef), Mirror(MirrorDef), Combine(CombineDef), Move(MoveDef), Align(AlignDef), Scale(ScaleDef), Box(BoxDef), Cylinder(CylinderDef), Sphere(SphereDef), Torus(TorusDef),
    // Sweeps, lofts, pipes, coils, ribs and webs (F3).
    Sweep(SweepDef), Loft(LoftDef), Pipe(PipeDef), Coil(CoilDef), Rib(RibDef), Web(WebDef),
    // Components and occurrences (F6).
    ComponentFromBodies(ComponentFromBodiesDef), MoveOccurrence(MoveOccurrenceDef), CapturePosition(CapturePositionDef),
    // FreeCAD helices (mitcad#4).
    Helix(HelixDef),
    // Joints between occurrences (mitcad#55).
    Joint(JointDef), AsBuiltJoint(AsBuiltJointDef), JointOrigin(JointOriginDef), RigidGroup(RigidGroupDef),
    // Assembly constraints (mitcad#148).
    ConstraintSet(ConstraintSetDef),
    // Placeholders of imported items that did not come in (mitcad#170).
    Placeholder(PlaceholderDef),
    PatternAtPoints(PointPatternDef),
    SheetRules(SheetRulesDef), SheetFace(SheetFaceDef),
    SheetFlange(SheetFlangeDef), SheetBend(SheetBendDef), SheetFold(SheetFoldDef), SheetCornerRound(SheetCornerRoundDef), SheetCornerChamfer(SheetCornerChamferDef),
    // Sheet-metal Unfold, Refold and the minimal Cut (mitcad#208).
    SheetUnfold(SheetUnfoldDef), SheetRefold(SheetRefoldDef), SheetCut(SheetCutDef),
    // Bodies taken out of the design.
    RemoveBody(RemoveBodyDef),
    // Sheet-metal corner relief (mitcad#209).
    SheetCornerRelief(SheetCornerReliefDef),
    // Bodies of other components copied, linked to them (mitcad#324).
    Derive(DeriveDef),
    // BUILD: derived parts and bound lengths (mitcad#375).
    DerivedPart(DerivedPartDef), BoundLength(BoundLengthDef),
    // Sheet-metal Contour Flange, Convert to Sheet Metal and Perforate (mitcad#461).
    SheetContour(SheetContourDef), SheetPerforate(SheetPerforateDef), SheetConvert(SheetConvertDef),
    // Motion links between joints (mitcad#466).
    MotionLink(MotionLinkDef),
    // Emboss: profiles raised or sunk on faces, wrapped on cylinders (mitcad#458).
    Emboss(EmbossDef),
    // Bounding solids (mitcad#460).
    BoundingSolid(BoundingSolidDef),
    // Boundary Fill: solids of the cells tool bodies enclose (mitcad#457).
    BoundaryFill(BoundaryFillDef),
    // Convert Mesh (mitcad#462).
    MeshConvert(MeshConvertDef),
    // Patch, Stitch and Thicken: surface bodies filled, sewn and made solid (mitcad#456).
    Patch(PatchDef), Stitch(StitchDef), Thicken(ThickenDef),
    // Surface modelling: surface bodies and their features (mitcad#455).
    OffsetSurface(OffsetSurfaceDef), RuledSurface(RuledSurfaceDef), ExtendSurface(ExtendSurfaceDef),
    TrimSurface(TrimSurfaceDef), UntrimSurface(UntrimSurfaceDef), Unstitch(UnstitchDef),
    ReverseNormal(ReverseNormalDef),
    BlendSurface(BlendSurfaceDef), BoundarySurface(BoundarySurfaceDef), MatchSurface(MatchSurfaceDef),
    FairSurface(FairSurfaceDef),
    // Plastic part features and plastic rules (mitcad#459).
    PlasticRule(PlasticRuleDef), Boss(BossDef), Lip(LipDef), Groove(GrooveDef), SnapFit(SnapFitDef), Rest(RestDef),
    // Bodies moved into another component on the timeline (mitcad#465).
    BodyTransfer(BodyTransferDef),
    // Gears: spur, helical, herringbone, ring, rack and bevel (mitcad#472).
    Gear(GearDef),
    // Faces moved by a rigid motion (mitcad#343).
    MoveFace(MoveFaceDef),
    // Scale patterns: copies scaled where they are (mitcad#539).
    ScalePattern(ScalePatternDef),
    // Timing belt pulleys and idlers (mitcad#562).
    Pulley(PulleyDef),
    // Printable bearings (mitcad#577).
    PrintableBearing(PrintableBearingDef),
    // Dogbone: relief cuts at a body's inside corners (mitcad#1011).
    Dogbone(DogboneDef),
    // Mortise and Tenon (mitcad#1012).
    MortiseTenon(MortiseTenonDef),
    // Envelope (mitcad#1271).
    Envelope(EnvelopeDef),
    // Intersection Curve (mitcad#1405).
    IntersectionCurve(IntersectionCurveDef),
    // 3D Sketch (mitcad#1521).
    SpatialSketch(SpatialSketchDef),
    // Flex (mitcad#1713).
    Flex(FlexDef),
    // Coordinate System (mitcad#1775).
    CoordinateSystem(CoordinateSystemDef),
    // Helix Curve (mitcad#1777).
    HelixCurve(HelixCurveDef),
    // Form (mitcad#1757).
    Form(FormDef),
    // Edge frame: a member along an edge (mitcad#1814).
    EdgeFrame(EdgeFrameDef),
    // Fill Cavity (mitcad#1818).
    FillCavity(FillCavityDef),
    // Press Pull continued Straight or Along the walls (mitcad#1850).
    PressPull(PressPullDef),
    // Finger Joint, T-Nut Slot and Flat Pack of laser sheet (mitcad#1939).
    FingerJoint(FingerJointDef), TNutSlot(TNutSlotDef), FlatPack(FlatPackDef),
    // Panelize (mitcad#2005).
    Panelize(PanelizeDef),
    // Mesh tools for reverse engineering (mitcad#1871).
    MeshDecimate(MeshDecimateDef), MeshRepair(MeshRepairDef), MeshRemove(MeshRemoveDef),
    MeshSegment(MeshSegmentDef), MeshFitSurface(MeshFitSurfaceDef),
    // Cell Grid (mitcad#2238).
    CellGrid(CellGridDef),
    // Cone (mitcad#2239).
    Cone(ConeDef),
    // End caps of tubes and profiles (mitcad#2243).
    EndCap(EndCapDef),
    // Isoparametric Curve (mitcad#2522).
    IsoparametricCurve(IsoparametricCurveDef),
    // Lofted Flange (mitcad#2512).
    SheetLoftedFlange(SheetLoftedFlangeDef),
    // Mesh Smooth, Combine, Offset and Shell, Align, Plane Cut (mitcad#2515).
    MeshSmooth(MeshSmoothDef), MeshCombine(MeshCombineDef), MeshOffset(MeshOffsetDef),
    MeshAlign(MeshAlignDef), MeshPlaneCut(MeshPlaneCutDef),
    // Wood Joint (mitcad#2604).
    WoodJoint(WoodJointDef),
    // Bead (mitcad#2645).
    SheetBead(SheetBeadDef),
    // Split for the print bed (mitcad#2691).
    SplitForBed(SplitForBedDef),
    // Table Pattern (mitcad#2691).
    TablePattern(TablePatternDef),
    // Shaft Spline (mitcad#2646).
    ShaftSpline(ShaftSplineDef),
    // Midsurface (mitcad#2643).
    Midsurface(MidsurfaceDef),
    // Weld: welds between parts in the 3D model (mitcad#2644).
    Weld(WeldDef),
    // Kerf Cuts (mitcad/Mitcad#964).
    KerfCuts(KerfCutsDef),
    // Blend Curve between sketch curve ends (mitcad#3116).
    BlendCurve(BlendCurveDef),
    // Contour Roll (mitcad#3126).
    SheetContourRoll(SheetContourRollDef),
    // Extend of a sheet's edge (mitcad#3117).
    SheetExtend(SheetExtendDef),
    // Punch (mitcad#3121).
    SheetPunch(SheetPunchDef),
    // Contour Flange on an edge (mitcad#3127).
    SheetContourFlange(SheetContourFlangeDef),
    // Corner Seam and Rip (mitcad#3123).
    SheetCornerSeam(SheetCornerSeamDef), SheetRip(SheetRipDef),
    // Keep Pieces, Split Body's Separate Pieces (mitcad#3208).
    KeepPieces(KeepPiecesDef),
    // Reference Faces and Reference Edges (mitcad#3200).
    ReferenceFaces(ReferenceFacesDef), ReferenceEdges(ReferenceEdgesDef),
    // 3D Equation Curve (mitcad#3222).
    EquationCurve(EquationCurveDef),
    // Router Edge (mitcad#2604, step 6).
    RouterEdge(RouterEdgeDef),
    // Curve on Face and Offset Curve (mitcad#3532).
    CurveOnFace(CurveOnFaceDef), OffsetCurve(OffsetCurveDef),
    PocketInsert(PocketInsertDef),
    // Composite Curve (mitcad#3866).
    CompositeCurve(CompositeCurveDef),
    // Print Regions (mitcad#3837).
    PrintRegions(PrintRegionsDef),
    // Curve Through Points (mitcad#4130).
    CurveThroughPoints(CurveThroughPointsDef),
    // Measured Parameter (mitcad#4708).
    MeasuredParameter(MeasuredParameterDef),
    // Knurl (mitcad#4614).
    Knurl(KnurlDef),
    // Support Regions (mitcad#4406).
    SupportRegions(SupportRegionsDef),
    // Wrap Body (mitcad#5024).
    WrapBody(WrapBodyDef),
    // Tube (mitcad#5761).
    Tube(TubeDef),
    // Thread Conversion of a modelled thread (mitcad#5749).
    ThreadConversion(ThreadConversionDef),
    // Bump Bending (mitcad#5823).
    SheetBumpBend(SheetBumpBendDef),
    // Shaft Groove (mitcad#6397).
    ShaftGroove(ShaftGrooveDef),
    // Flatten (mitcad#6260).
    Flatten(FlattenDef),
    // Infill Zones (mitcad#6068).
    InfillZones(InfillZonesDef),
    // Swept Flange (mitcad#6670).
    SheetSweptFlange(SheetSweptFlangeDef),
    // A wing panel from its airfoils (mitcad#6185).
    Wing(WingDef),
    // Bend Board: a board cut by Kerf Cuts bent around its kerfs.
    BendBoard(BendBoardDef),
    // Flatten Board: a bent board laid flat with the changes made to it since.
    FlattenBoard(FlattenBoardDef),
    // Bend Again: a flattened board bent back with the changes made to it since.
    BendAgain(BendAgainDef),
    // Rebuild Surface (mitcad#6976).
    RebuildSurface(RebuildSurfaceDef),
    // Silhouette Curve (mitcad#7003).
    SilhouetteCurve(SilhouetteCurveDef),
    // Living Hinge (mitcad#7214).
    LivingHinge(LivingHingeDef),
    // Jog: a step in a sheet (mitcad#7240).
    SheetJog(SheetJogDef),
    // Ribs and spars inside a wing (mitcad#7196).
    WingStructure(WingStructureDef),
    // Propeller (mitcad#7254).
    Propeller(PropellerDef),
    // Linear Dimension and Radial Dimension of faces (mitcad#7919).
    LinearDimension(LinearDimensionDef), RadialDimension(RadialDimensionDef),
    // Frame plates, what they cut out of members, and coped ends (mitcad#7286).
    FramePlate(FramePlateDef), PlateCut(PlateCutDef), Cope(CopeDef),
    // Fan: axial, ducted and radial (mitcad#8138).
    Fan(FanDef),
    // Fillet Radius (mitcad#8202).
    RoundingRadius(RoundingRadiusDef),
    // Remove Component (mitcad#8216).
    RemoveComponent(RemoveComponentDef),
}

/// Brings a feature definition in an earlier form up to date before it is
/// read: what a reference cannot carry by itself moves to the feature
/// (F2's tools, see [`face_refs::migrate_tool`]). References in earlier
/// forms are read by [`GeomRef`] and [`PathRef`] themselves. A propeller's
/// stations written without ids get theirs here (mitcad#7254).
fn migrate(value: &mut serde_json::Value) {
    if let serde_json::Value::Object(def) = value {
        face_refs::migrate_tool(def);
        propeller::number_stations(def);
    }
}

/// Refuses New Bodies and New Components (mitcad#7513) for a feature other
/// than an Extrude or a Revolve, in words: only they make a body or a
/// component of each selected area.
fn refuse_per_area(value: &serde_json::Value) -> Result<(), String> {
    let text = |field: &str| value.get(field).and_then(serde_json::Value::as_str);
    let (single, plural) = match text("operation").or_else(|| text("mode")) {
        Some("new_bodies") => ("New Body (new_body)", "New Bodies (new_bodies)"),
        Some("new_components") => (
            "New Component (new_component)",
            "New Components (new_components)",
        ),
        _ => return Ok(()),
    };
    if matches!(text("type"), Some("extrude" | "revolve")) {
        return Ok(());
    }
    Err(format!(
        "only Extrude and Revolve have the operation {plural}, one for each selected area: use \
         {single}"
    ))
}

impl<P> FeatureDef<P> {
    /// The cut scope of an Extrude, Revolve or Hole that cuts with one
    /// (mitcad#200; Revolve and Hole since mitcad#2131): it decides the
    /// bodies the feature cuts across components. None for every other
    /// feature, and for an Extrude or Revolve whose operation is no Cut.
    pub fn active_cut_scope(&self) -> Option<&extrude_scope::CutScope> {
        match self {
            FeatureDef::Extrude(e) => e.active_cut_scope(),
            FeatureDef::Revolve(r) => r.active_cut_scope(),
            FeatureDef::Hole(h) => h.cut_scope.as_ref(),
            // A Combine cut across components (mitcad#3176).
            FeatureDef::Combine(c) => c.active_cut_scope(),
            _ => None,
        }
    }

    /// The stored cut scope of an Extrude, Revolve or Hole, active or not
    /// (mitcad#2131), and of a Combine (mitcad#3176).
    #[doc(hidden)]
    pub fn stored_cut_scope(&self) -> Option<&extrude_scope::CutScope> {
        match self {
            FeatureDef::Extrude(e) => e.cut_scope.as_ref(),
            FeatureDef::Revolve(r) => r.cut_scope.as_ref(),
            FeatureDef::Hole(h) => h.cut_scope.as_ref(),
            FeatureDef::Combine(c) => c.cut_scope.as_ref(),
            _ => None,
        }
    }

    /// The stored cut scope of an Extrude, Revolve or Hole, active or not,
    /// to rewrite (mitcad#2131): what moves occurrences or features moves
    /// its places.
    #[doc(hidden)]
    pub fn cut_scope_mut(&mut self) -> Option<&mut Option<extrude_scope::CutScope>> {
        match self {
            FeatureDef::Extrude(e) => Some(&mut e.cut_scope),
            FeatureDef::Revolve(r) => Some(&mut r.cut_scope),
            FeatureDef::Hole(h) => Some(&mut h.cut_scope),
            FeatureDef::Combine(c) => Some(&mut c.cut_scope),
            _ => None,
        }
    }
}

impl FeatureDef {
    /// Gives `f` each value field's slot and parameter, in the order of
    /// [`FeatureDef::map_params`] (mitcad#6623). A sketch, which may hold
    /// tens of thousands of entities, is read where it is; the other
    /// definitions are small and go through `map_params`, which makes a new
    /// definition. A type given a visitor of its own here gets one that
    /// `visit_params_tests.rs` compares with its `map_params`.
    pub fn visit_params(&self, f: &mut dyn FnMut(&str, &ParamId)) {
        match self {
            FeatureDef::Sketch(def) => def.visit_params(f),
            FeatureDef::SpatialSketch(def) => def.visit_params(f),
            _ => {
                #[cfg(test)]
                DEFINITIONS_COPIED.with(|n| n.set(n.get() + 1));
                let _ = self.map_params(&mut |slot, id: &ParamId| {
                    f(slot, id);
                    Ok::<_, ()>(*id)
                });
            }
        }
    }

    /// The parameters the definition uses, in slot order.
    pub fn params(&self) -> Vec<ParamId> {
        let mut params = Vec::new();
        self.visit_params(&mut |_, id| params.push(*id));
        params
    }

    /// The features and the parameters it refers to. A caller that needs
    /// only the features asks `info().references()`, which reads no
    /// parameters.
    pub fn references(&self) -> References {
        let mut references = self.info().references();
        references.params = self.params();
        references
    }

    /// The links of the sketch profiles it takes from sketches of other
    /// components (mitcad#3553), each with its sketch: its profile
    /// references' (`FeatureInfo::profiles`), a loft's profile sections',
    /// a Flex item's custom profile's and a rectangular pattern's
    /// boundary's.
    pub fn profile_links(&self) -> Vec<(FeatureUid, &crate::links::OccurrenceLink)> {
        let mut out: Vec<(FeatureUid, &crate::links::OccurrenceLink)> = self
            .info()
            .profiles()
            .iter()
            .filter_map(|p| p.link.as_ref().map(|link| (p.sketch, link)))
            .collect();
        match self {
            FeatureDef::Loft(loft) => {
                out.extend(loft.sections.iter().filter_map(|section| match section {
                    LoftSectionDef::Profile {
                        sketch,
                        link: Some(link),
                        ..
                    } => Some((*sketch, link)),
                    _ => None,
                }));
            }
            FeatureDef::Flex(flex) => {
                out.extend(
                    flex.profile
                        .iter()
                        .filter_map(|p| p.link.as_ref().map(|link| (p.sketch, link))),
                );
            }
            // A Cell Grid's Keep-Out Profiles (mitcad#4775).
            FeatureDef::CellGrid(grid) => {
                out.extend(
                    grid.keepouts
                        .iter()
                        .filter_map(|p| p.link.as_ref().map(|link| (p.sketch, link))),
                );
            }
            // The profile that keeps its copies inside (mitcad#7076).
            FeatureDef::RectangularPattern(pattern) => {
                if let Some(PatternBoundary::Profile { profile }) = pattern.boundary.as_deref()
                    && let Some(link) = &profile.link
                {
                    out.push((profile.sketch, link));
                }
            }
            _ => {}
        }
        out
    }

    /// The motion of a Move, a Move of occurrences or a Move Face, whose
    /// points and axes may be picked in occurrences (mitcad#699).
    pub(crate) fn move_spec(&self) -> Option<&MoveSpec> {
        match self {
            FeatureDef::Move(m) => Some(&m.transform),
            FeatureDef::MoveOccurrence(m) => Some(&m.transform),
            FeatureDef::MoveFace(m) => Some(&m.transform),
            _ => None,
        }
    }

    /// [`FeatureDef::move_spec`], to change.
    pub(crate) fn move_spec_mut(&mut self) -> Option<&mut MoveSpec> {
        match self {
            FeatureDef::Move(m) => Some(&mut m.transform),
            FeatureDef::MoveOccurrence(m) => Some(&mut m.transform),
            FeatureDef::MoveFace(m) => Some(&mut m.transform),
            _ => None,
        }
    }

    /// The occurrence of its component a Move, a Move Face (`context`,
    /// mitcad#6481) or a Move of occurrences (`parent_occurrence`,
    /// mitcad#2307) takes its points through when their own paths pass
    /// through none.
    pub(crate) fn move_context(&self) -> Option<&OccurrencePath> {
        match self {
            FeatureDef::Move(m) => m.context.as_ref(),
            FeatureDef::MoveOccurrence(m) => m.parent_occurrence.as_ref(),
            FeatureDef::MoveFace(m) => m.context.as_ref(),
            _ => None,
        }
    }

    /// [`FeatureDef::move_context`], to change.
    pub(crate) fn move_context_mut(&mut self) -> Option<&mut OccurrencePath> {
        match self {
            FeatureDef::Move(m) => m.context.as_mut(),
            FeatureDef::MoveOccurrence(m) => m.parent_occurrence.as_mut(),
            FeatureDef::MoveFace(m) => m.context.as_mut(),
            _ => None,
        }
    }

    /// Whether the feature makes a 3D curve ([`Extras::curve`]) that
    /// later features take as a path, project or grow from: an Intersection
    /// Curve (mitcad#1405), a Helix Curve (mitcad#1777), an Isoparametric
    /// Curve (mitcad#2522), a Blend Curve (mitcad#3116), a Reference Edges
    /// (mitcad#3200), a 3D Equation Curve (mitcad#3222), a Curve on Face or
    /// an Offset Curve (mitcad#3532), a Composite Curve (mitcad#3866), a
    /// Curve Through Points (mitcad#4130), a Silhouette Curve
    /// (mitcad#7003): the curve features
    /// ([`FeatureDef::curve_feature`]); also a cosmetic weld and a Move of
    /// curves.
    pub fn makes_curve(&self) -> bool {
        self.curve_feature() || self.cosmetic_weld()
            // A Move of curves (mitcad#3223): the moved curves are its own.
            || matches!(self, FeatureDef::Move(m) if !m.curves.is_empty())
    }

    /// The types whose every feature is a curve feature
    /// ([`FeatureDef::curve_feature`]): the one list the application's
    /// curve features follow (mitcad#5358, the timeline's `curve_feature`).
    pub const CURVE_FEATURE_TYPES: &'static [&'static str] = &[
        IntersectionCurveDef::<ParamId>::TYPE,
        HelixCurveDef::<ParamId>::TYPE,
        IsoparametricCurveDef::<ParamId>::TYPE,
        BlendCurveDef::<ParamId>::TYPE,
        ReferenceEdgesDef::<ParamId>::TYPE,
        EquationCurveDef::<ParamId>::TYPE,
        CurveOnFaceDef::<ParamId>::TYPE,
        OffsetCurveDef::<ParamId>::TYPE,
        CompositeCurveDef::<ParamId>::TYPE,
        CurveThroughPointsDef::<ParamId>::TYPE,
        SilhouetteCurveDef::<ParamId>::TYPE,
    ];

    /// Whether it is a curve feature: one whose output is its 3D curve
    /// alone, construction geometry with a light bulb of its own (the
    /// application's Construction folder, its picks in the view and the
    /// inputs that take a curve feature's curve; mitcad#5358). Every type
    /// of [`FeatureDef::CURVE_FEATURE_TYPES`]; a cosmetic weld and a Move
    /// of curves make curves too ([`FeatureDef::makes_curve`]) but are not
    /// curve features.
    pub fn curve_feature(&self) -> bool {
        Self::CURVE_FEATURE_TYPES.contains(&self.type_name())
    }

    /// Whether it is construction geometry as the Browser files it in its
    /// Construction folder (`isConstruction` of the application's document
    /// snapshot): construction planes, axes and points, coordinate systems
    /// and every curve feature ([`FeatureDef::curve_feature`]). What
    /// keeps a sketch shown and what a construction set holds go by it
    /// (mitcad#6473), so a new curve feature needs no list of its own.
    pub fn construction_feature(&self) -> bool {
        self.type_name().starts_with("construction_")
            || matches!(self, FeatureDef::CoordinateSystem(_))
            || self.curve_feature()
    }

    /// Whether it is a weld whose bead is cosmetic: its runs drawn as
    /// curves (mitcad#2644).
    pub fn cosmetic_weld(&self) -> bool {
        matches!(self, FeatureDef::Weld(w) if w.bead == WeldBead::Cosmetic)
    }
}

/// A feature in the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureEntry {
    pub uid: FeatureUid,
    pub name: String,
    pub suppressed: bool,
    /// The component it belongs to (F6): it works on that component's
    /// bodies, in its coordinates. The root component unless made in
    /// another.
    pub component: ComponentUid,
    pub def: FeatureDef,
}

/// What a definition refers to. Every feature in `features` must come
/// before the referring feature in the timeline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct References {
    pub params: Vec<ParamId>,
    /// Sketches, the creators of referenced bodies and the features named
    /// in topological names.
    pub features: BTreeSet<FeatureUid>,
    /// Those of `features` whose mount frames are named (`F7:mount(end_b)`):
    /// a frame is in its part's component's coordinates, a body's name says
    /// nothing of the kind (mitcad#6939).
    pub frames: BTreeSet<FeatureUid>,
}

impl References {
    /// A sketch or curve feature that profiles or curves are of; none for
    /// one a replacement does not have ([`FeatureUid::MISSING`]).
    pub fn feature(&mut self, uid: FeatureUid) {
        if !uid.is_missing() {
            self.features.insert(uid);
        }
    }

    pub fn body(&mut self, body: BodyUid) {
        self.features.insert(body.feature);
    }

    pub fn edges<'a>(&mut self, edges: impl IntoIterator<Item = &'a EdgeName>) {
        for edge in edges {
            self.features.extend(edge.features());
        }
    }
}

/// Static behaviour of a feature type.
pub trait FeatureInfo {
    /// The features it refers to; parameters come from `map_params`.
    fn references(&self) -> References;

    /// Checks the references against the features before it and the
    /// definition's own consistency.
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String>;

    /// Rejects values a new or edited feature must not start with, as the
    /// commands do (a zero width); recompute reports them later, when a
    /// parameter change brings them in.
    fn check_values(&self, _value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        Ok(())
    }

    /// True when evaluating it can create bodies.
    fn creates_bodies(&self) -> bool {
        false
    }

    /// The sketch profiles it sweeps (they are then hidden).
    fn profiles(&self) -> &[ProfileRef] {
        &[]
    }

    /// True when it makes a new component (F6), which then holds the
    /// bodies it creates or changes; the component is placed in the
    /// feature's own component.
    fn new_component(&self) -> bool {
        false
    }

    /// The numbers of the areas it makes a component of each for (New
    /// Components, mitcad#7513); None for a feature that makes one
    /// component, or none.
    fn component_areas(&self) -> Option<Vec<u32>> {
        None
    }

    /// The name of the component a new-component operation makes, from
    /// the definition and its values (mitcad#577: `Bearing 608 (8x22x7)`);
    /// None: `Component<n>`.
    fn component_name(&self, _value: &dyn Fn(ParamId) -> f64) -> Option<String> {
        None
    }
    /// How the tool body the feature leaves in [`FeatureOutput::tool`]
    /// combines with bodies, so that patterns and mirrors of the feature can
    /// repeat it (a patterned feature's tool is applied again at each
    /// instance). None: the feature cannot be patterned or mirrored.
    fn tool_use(&self) -> Option<ToolUse> {
        None
    }

    /// Keep Appearances of a join (mitcad#5765): whether the feature joins
    /// with the option on, so that where its join merges several bodies
    /// into the first, the faces those bodies bring keep their looks. The
    /// recompute then records them in [`FeatureOutput::kept_faces`]
    /// (`kept_faces::kept_merged`), as an extrusion's join does
    /// (mitcad#5763). False: the joined body shows its own look alone.
    fn keeps_merged_appearances(&self) -> bool {
        false
    }

    // What it does to the design around it (`effects.rs`, mitcad#6462). The
    // first two have no default: a new type answers them itself.

    /// Which bodies before it it changes.
    fn changed_bodies(&self) -> ChangedBodies;

    /// Whether the result store takes its results (`store.rs`): false for
    /// one whose value has no stored form or depends on the assembly. A
    /// result with a value the store does not hold is passed by in any case
    /// ([`Extras::is_stored`]).
    fn stored(&self) -> bool;

    /// How it takes part in a recompute with workers, by its definition;
    /// what its links and last result tell comes on top.
    fn role(&self) -> RecomputeRole {
        RecomputeRole::Ahead
    }

    /// Whether every body it reads or changes is one its definition names
    /// ([`Self::references`]): the features an import builds its elements
    /// of. Any other feature is taken as reading every body of its
    /// component.
    fn names_its_bodies(&self) -> bool {
        false
    }
}

/// What patterns and mirrors of a feature repeat at each instance: its tool
/// body combined with bodies by its operation.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolUse {
    pub operation: Operation,
    /// The bodies a join, cut or intersection works on; empty for all
    /// bodies at the pattern.
    pub participants: Vec<BodyUid>,
}

/// Evaluation of a feature type with a kernel.
pub trait Evaluate<K: Kernel> {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String>;

    /// The tool of feature `feature` (this definition) rebuilt with its own
    /// placement (sketch frame, plane) moved by `placement`, faces named
    /// after `feature`; extents that depend on bodies are found again
    /// against the bodies `ctx` sees. Patterns use it for the Adjust
    /// option. `placement` is rigid, or for a mirror (mitcad#2430) and a
    /// pattern's copy of a mirror's image (mitcad#2432) a reflection,
    /// possibly followed by a rigid motion (orthogonal, determinant -1):
    /// a definition that cannot
    /// rebuild its tool reflected returns None for it. None: patterns
    /// move (or reflect) the tool the feature left instead.
    fn placed_tool(
        &self,
        _ctx: &mut EvalContext<'_, K>,
        _feature: FeatureUid,
        _placement: &Transform,
    ) -> Option<Result<K::Shape, String>> {
        None
    }

    /// What the open command's preview of this feature shows besides its
    /// result, made only for that preview and never cached (mitcad#712:
    /// a split's or trim's tool as it extends it), with `ctx` as the
    /// feature's evaluation sees the design. None: the preview shows the
    /// feature's own `tool`, if any.
    fn preview_tool(&self, _ctx: &mut EvalContext<'_, K>) -> Option<K::Shape> {
        None
    }

    /// Lines the open command's preview of this feature draws besides its
    /// result (mitcad#4669: a loft's connection lines), made only for that
    /// preview and never cached, as [`Evaluate::preview_tool`], from the
    /// feature's `tool` as it built it; each line its points in the
    /// coordinates of the feature's component. Empty: none.
    fn preview_lines(&self, _ctx: &mut EvalContext<'_, K>, _tool: &K::Shape) -> Vec<Vec<[f64; 3]>> {
        Vec::new()
    }

    // Scaled copies of a feature's tool (mitcad#5626).

    /// The point where feature `feature`'s tool meets the face or sketch
    /// plane it starts on: a hole's start on its face, an extrusion's
    /// middle on its start plane. A Size per Step scales the copies of a
    /// pattern of features about it carried to each copy, so that a
    /// smaller cut still opens its face and a smaller boss still stands on
    /// it. None: the tool's centre of mass.
    fn scale_anchor(
        &self,
        _ctx: &mut EvalContext<'_, K>,
        _feature: FeatureUid,
    ) -> Option<Result<[f64; 3], String>> {
        None
    }

    /// The tool of feature `feature` (this definition) built again as its
    /// copy at `placement`, a rigid motion with a uniform `factor` (a Size
    /// per Step's copy scaled about [`Evaluate::scale_anchor`]), or with
    /// `factor` within a plane only (a Size per Step across the pattern
    /// only, mitcad#5710): a hole
    /// keeps its start on the face, its depth and its extent, and only its
    /// diameters take the factor. None: patterns move the tool scaled.
    fn scaled_tool(
        &self,
        _ctx: &mut EvalContext<'_, K>,
        _feature: FeatureUid,
        _placement: &Transform,
        _factor: f64,
    ) -> Option<Result<K::Shape, String>> {
        None
    }
}

/// What a feature produced. A failed feature produces nothing and the body
/// state passes it by.
#[derive(Debug)]
pub struct FeatureOutput<S> {
    pub sheet_rules: Option<SheetRulesDef<f64>>,
    pub sheets: BTreeMap<BodyUid, crate::sheet::SheetChange>,
    pub sketch: Option<SketchOutput>,
    pub changes: Vec<BodyChange<S>>,
    /// Explicit ownership for cross-component results, including split pieces.
    /// Missing entries retain each feature's existing implicit ownership rules.
    pub owners: BTreeMap<BodyUid, ComponentUid>,
    /// The tool body before a boolean, for previews.
    pub tool: Option<S>,
    /// The plane, axis or point of a construction feature.
    pub datum: Option<Datum>,
    /// Occurrences it moves (F6).
    pub placements: Vec<PlacementChange>,
    /// A tapped hole's walls whose modelled thread has its crest off them
    /// (leaving no piece of them, or only pieces outside the thread's
    /// part), or with a thread undercut's recess (mitcad#3137), as they were
    /// before the thread (mitcad#436, mitcad#628): the threads query lists
    /// the thread from them. (A pattern's: [`EvalContext::threaded_walls`].)
    pub threaded_walls: Vec<hole::ThreadedWall>,
    /// A thread's faces whose diameter does not fit it, with what sets
    /// each (mitcad#1632): Auto Fix changes that.
    pub thread_fits: Vec<thread::ThreadFitMiss>,
    /// What the feature picked, drawn where it was (a Fillet's or a
    /// Chamfer's edges, mitcad#957); None when the kernel gave nothing.
    pub inputs: Option<FeatureInputs>,
    /// The occurrences an assembly cut machined (mitcad#2131): the pieces
    /// it set (in `changes`, owned by `assembly_cut::MACHINED_HOLDER`) and
    /// the definition bodies they stand for there.
    pub machined: Vec<crate::assembly_cut::MachinedChange>,
    /// The body each new body was made from (mitcad#3103): a pattern's or
    /// mirror's copies, Move/Copy's copies, a split's or a combine's
    /// further pieces, by the body they came from. A body without a
    /// material or appearance of its own shows and weighs as that body
    /// does (`Document::made_from`).
    pub made_from: BTreeMap<BodyUid, BodyUid>,
    /// What the feature moved its bodies by: the rigid motion of a Move or
    /// an Align, or that it placed their copies with (Move/Copy), or that
    /// converted them into its component's coordinates (a body transfer),
    /// and the scale of a Scale, alike in every direction or not
    /// (mitcad#7248). A later feature can follow it back; one that needs a
    /// rigid motion asks [`Transform::is_rigid`].
    pub moved: Option<Transform>,
    /// The faces of its result bodies that keep the appearance of the
    /// bodies they came from, by result body (Combine's Keep Appearances,
    /// mitcad#5759; `kept_faces`).
    pub kept_faces: BTreeMap<BodyUid, Vec<KeptFace>>,
    /// What only its type gives: a new value of a single type goes there.
    pub extras: Extras,
}

impl<S> Default for FeatureOutput<S> {
    fn default() -> Self {
        Self {
            sheet_rules: None,
            sheets: BTreeMap::new(),
            sketch: None,
            changes: Vec::new(),
            owners: BTreeMap::new(),
            tool: None,
            datum: None,
            placements: Vec::new(),
            threaded_walls: Vec::new(),
            thread_fits: Vec::new(),
            inputs: None,
            machined: Vec::new(),
            made_from: BTreeMap::new(),
            moved: None,
            kept_faces: BTreeMap::new(),
            extras: Extras::default(),
        }
    }
}

#[derive(Debug)]
pub enum BodyChange<S> {
    /// Creates the body or replaces its shape.
    Set(BodyUid, S),
    Remove(BodyUid),
}

/// A timeline feature's change of an occurrence's placement (F6); the
/// occurrence must be placed in the feature's component and not grounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlacementChange {
    /// Moved by the transform, in the parent component's coordinates.
    Move(OccurrenceUid, Transform),
    /// Put at the transform (a captured position).
    Set(OccurrenceUid, Transform),
}

/// The timeline seen from a feature being checked.
pub struct CheckContext<'a> {
    pub uid: FeatureUid,
    pub earlier: &'a [Arc<FeatureEntry>],
    pub all: &'a [Arc<FeatureEntry>],
    /// Where the features of `all` are (mitcad#841).
    pub index: &'a crate::feature_index::FeatureIndex,
}

impl CheckContext<'_> {
    /// A feature before the one being checked.
    pub fn feature(&self, uid: FeatureUid) -> Result<&FeatureEntry, String> {
        // The feature and whether it comes before this one: `earlier`
        // begins `all`, so the index of `all` tells both.
        let begins_all = self.earlier.len() <= self.all.len()
            && std::ptr::eq(self.earlier.as_ptr(), self.all.as_ptr());
        let found = if begins_all {
            self.index
                .position(self.all, uid)
                .map(|i| (i < self.earlier.len(), &self.all[i]))
        } else {
            self.earlier
                .iter()
                .find(|f| f.uid == uid)
                .map(|f| (true, f))
                .or_else(|| self.all.iter().find(|f| f.uid == uid).map(|f| (false, f)))
        };
        match found {
            Some((true, entry)) => Ok(&**entry),
            _ if uid == self.uid => Err("a feature cannot refer to itself".to_owned()),
            Some((false, later)) => Err(format!(
                "{} ({uid}) does not come before this feature in the timeline",
                later.name
            )),
            None => Err(format!("feature {uid} does not exist")),
        }
    }

    pub fn sketch(&self, uid: FeatureUid) -> Result<(&FeatureEntry, &SketchDef), String> {
        let entry = self.feature(uid)?;
        match &entry.def {
            FeatureDef::Sketch(sketch) => Ok((entry, sketch)),
            // Its profiles are taken through `profile_sketch` (mitcad#1550).
            // The name for a person, the uid for agents (mitcad#1644).
            FeatureDef::SpatialSketch(_) => Err(crate::notice::said(
                format!("{} is a 3D sketch, which this does not take", entry.name),
                format!(
                    "{} ({uid}) is a 3D sketch, which this does not take",
                    entry.name
                ),
            )),
            _ => Err(format!("{} ({uid}) is not a sketch", entry.name)),
        }
    }

    /// A sketch before this feature whose profile regions it uses: a planar
    /// sketch, or a 3D sketch, whose closed loops in its sketch plane bound
    /// regions as a planar sketch's do (mitcad#1550).
    ///
    /// One a replaced component had and its replacement does not
    /// ([`FeatureUid::MISSING`], mitcad#7075) is taken too: the feature stays
    /// on the timeline, and its evaluation says what it lacks.
    pub fn profile_sketch(&self, uid: FeatureUid) -> Result<(), String> {
        if uid.is_missing() {
            return Ok(());
        }
        let entry = self.feature(uid)?;
        match &entry.def {
            FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_) => Ok(()),
            _ => Err(format!("{} ({uid}) is not a sketch", entry.name)),
        }
    }

    /// A body whose creator comes before this feature. Whether the body
    /// exists is only known when the timeline is evaluated.
    pub fn body(&self, body: BodyUid) -> Result<(), String> {
        let entry = self.feature(body.feature)?;
        if entry.def.info().creates_bodies() {
            Ok(())
        } else {
            Err(format!(
                "{} ({}) does not create bodies",
                entry.name, entry.uid
            ))
        }
    }

    /// The features named in the edges come before this feature.
    pub fn edges(&self, edges: &[EdgeName]) -> Result<(), String> {
        if edges.is_empty() {
            return Err("no edges selected".to_owned());
        }
        for (i, edge) in edges.iter().enumerate() {
            if edges[..i].contains(edge) {
                return Err(crate::notice::placed(
                    "an edge is listed more than once",
                    crate::notice::NoticePlace::edge(edge.to_string()),
                    format!("edge {edge} is listed more than once"),
                ));
            }
            for feature in edge.features() {
                self.feature(feature).map_err(|e| {
                    crate::notice::about_place(
                        crate::notice::NoticePlace::edge(edge.to_string()),
                        &e.to_string(),
                    )
                })?;
            }
        }
        Ok(())
    }
}

/// The error of a pick of a body a replaced component had and its
/// replacement does not ([`BodyUid::is_missing`], mitcad#2707), in words.
const MISSING_BODY: &str = "it uses a body of a replaced component that the replacement does not have; give it another body";

/// The error of profiles or curves that a replaced component had and its
/// replacement does not ([`FeatureUid::MISSING`], mitcad#7075), in words.
pub(crate) const MISSING_PROFILE: &str = "its profiles or curves are of a replaced component and the replacement does not have them; give it others";

/// What evaluation reads besides the kernel.
#[doc(hidden)]
pub struct Env<'a, S> {
    pub sheets: &'a crate::sheet::SheetStates,
    pub sheet_rules: &'a crate::sheet::SheetRules,
    pub params: &'a Parameters,
    /// The bodies of the feature's component.
    pub bodies: &'a BodyState<S>,
    /// The bodies whose states hold a stand-in, with the restored results
    /// that set them (mitcad#858): a body read is unpacked as it is read
    /// (mitcad#886, [`EvalContext::body`] and the other readers).
    pub pending: &'a Pending<S>,
    /// The component of every body at this point, for messages about the
    /// bodies of other components.
    pub owners: &'a BTreeMap<BodyUid, ComponentUid>,
    pub assembly: &'a Assembly,
    pub sketches: &'a BTreeMap<FeatureUid, Versioned<Arc<SketchOutput>>>,
    pub datums: &'a BTreeMap<FeatureUid, Versioned<Datum>>,
    pub features: &'a [Arc<FeatureEntry>],
    /// Where the features of `features` are (mitcad#841).
    pub index: &'a crate::feature_index::FeatureIndex,
    /// Results of the features before this one.
    pub history: &'a [FeatureResult<S>],
    /// Every component's bodies, for linked geometry (mitcad#100).
    pub components: &'a BTreeMap<ComponentUid, Arc<BodyState<S>>>,
    /// Every occurrence's placement at this point of the timeline: where
    /// it is built, also while it is posed, except for a feature that
    /// places occurrences, which sees the poses (mitcad#4340,
    /// `assembly_pose::reads_pose`).
    pub placements: &'a BTreeMap<OccurrenceUid, Transform>,
    /// Where the occurrences inside flexible occurrences are at this point
    /// (mitcad#1793), read by linked geometry (mitcad#1805).
    pub flexed: &'a crate::joints::Flexed,
    /// B-rep data of base features being added and the shapes it was
    /// written from (mitcad#244, `recompute::Cache::written_from`).
    pub written_from: &'a [(Brep, S)],
    /// The join tolerance of the feature's component (the document's or its
    /// own, `DocState::join_tolerance_in`, mitcad#298, mitcad#7119), read
    /// through [`EvalContext::join_tolerance`].
    pub join_tolerance: Option<f64>,
    /// The design's library sources, read by derived parts (mitcad#375).
    pub sources: &'a crate::build::LibrarySources,
    /// The pieces each feature remembers of the bodies it split, and the
    /// bodies that are other pieces than before or pieces no longer made,
    /// at this point (mitcad#408, `pieces.rs`).
    pub split_pieces: &'a SplitPieces,
    pub changed_pieces: &'a BTreeMap<BodyUid, String>,
    pub gone_pieces: &'a BTreeMap<BodyUid, FeatureUid>,
    /// The bodies' attributes (`DocState::body_attributes`): print-shaped
    /// holes read their bodies' print orientations (mitcad#1515,
    /// mitcad#2910), through [`EvalContext::print_orientation`].
    pub body_attributes: &'a BTreeMap<BodyUid, crate::document::BodyAttributes>,
    /// The layer height the design prints with
    /// (`DocState::design_layer_height`), None without one: print-bridged
    /// holes read it (mitcad#1516), through
    /// [`EvalContext::print_layer_height`].
    pub layer_height: Option<f64>,
    /// The design's direction of gravity in its coordinates, None
    /// without one: a Flex item with a fixed length hangs its slack that
    /// way (mitcad#1713), through [`EvalContext::gravity`].
    pub gravity: Option<[f64; 3]>,
    /// The design's materials (mitcad#7785): the mass of a wing's structure
    /// is made of them, through [`EvalContext::density`].
    pub densities: wing_values::Densities<'a>,
    /// The design's printer's bed, X and Y, and its height (0 without
    /// one), mm (`DocState::design_print_volume`), None without a bed
    /// size: Split for the print bed reads it (mitcad#2691), through
    /// [`EvalContext::print_volume`].
    pub print_volume: Option<[f64; 3]>,
    /// The occurrences assembly cuts machined before this point
    /// (mitcad#2131): a cut that reaches one cuts its pieces, which are in
    /// `components` under `assembly_cut::MACHINED_HOLDER`.
    pub machined: &'a crate::assembly_cut::Machined,
    /// The design's tables (mitcad#2691): a table pattern's rows, read
    /// through [`EvalContext::table`].
    pub tables: &'a crate::tables::Tables,
    /// The conditions under which features are suppressed
    /// (`Bindings::suppressed_when`): a table pattern's row evaluates its
    /// features' conditions with its own values (mitcad#2691), through
    /// [`EvalContext::suppression_condition`].
    pub conditions: &'a BTreeMap<FeatureUid, String>,
    /// The edges each feature found by their names in the recomputes
    /// before this one (`recompute::Cache::found_edges`, mitcad#3673): a
    /// refusal of an edge the feature found before whose faces no longer
    /// meet says so ([`EvalContext::missing_edge`]).
    pub found_edges: &'a crate::recompute::FoundEdges,
    /// The saved assembly Positions the features see geometry in
    /// (mitcad#3395, `recompute/positions.rs`), read through
    /// [`EvalContext::linked`] for a link that names one.
    pub positions: &'a crate::recompute::PositionStates<S>,
    /// The bodies' names as the browser shows them (`DocState::
    /// body_names`; a body gets its default name, `Body57`, after the
    /// command that made it), read through [`EvalContext::body_label`]
    /// for messages that name a body (mitcad#4219). Not a read: a
    /// rename does not evaluate a feature again.
    pub body_names: &'a BTreeMap<BodyUid, String>,
    /// Where each feature's edges were when their names last found them
    /// (`recompute::Cache::edge_places`, mitcad#4547): a name that ties
    /// between edges after a sketch change takes the one nearest to its
    /// place ([`EvalContext::edge_on`]). Not a read: a place is written
    /// only by an evaluation whose name found its edge, and read only by
    /// one whose name did not, which a change of the feature's inputs
    /// made; the same inputs give the same places again.
    pub edge_places: &'a crate::recompute::EdgePlaces,
    /// What the kernel answered of the symmetry of mirrored components'
    /// contents before (`recompute::Cache::symmetry`, mitcad#6117). Not a
    /// read: an answer is kept by all it depends on.
    pub symmetry: &'a component_pattern::SymmetryAnswers,
    /// The thread conversions Recognize Threads tried
    /// (`recompute::Cache::tried_conversions`, mitcad#6806). Not a read: a
    /// conversion is kept by all it depends on.
    pub tried_conversions: &'a thread_conversion::TriedConversions<S>,
    /// The tools the open Extrude's preview made last
    /// (`recompute::Cache::previewed_tools`, mitcad#6402), for the feature
    /// it previews ([`Self::lists_targets`]). Not a read: a tool is kept by
    /// all it is made from.
    pub(crate) previewed_tools: &'a extrude::PreviewedTools<S>,
    /// The library sources this recompute has evaluated for derived parts
    /// (mitcad#6088). Not a read: an evaluation is kept by all it depends
    /// on, which the parts read themselves.
    pub source_evaluations: &'a derived_part::SourceEvaluations<S>,
    /// The solve the sketch edit being applied finished with, and the
    /// sketch it is of (`recompute::Cache::edit_solve`, mitcad#6627). Not a
    /// read: it is taken only where it is what the evaluation would solve.
    pub edit_solve: Option<&'a (FeatureUid, crate::sketch::known_solve::KnownSolve)>,
    /// The open command previews this feature (mitcad#4588): a saved
    /// explicit cut scope then finds every component its cut reaches, for
    /// the Affected components list, where a recompute reads only what the
    /// scope names (`extrude_scope::CutScope::discover`). A Split Body then
    /// lists its pieces for the panel, which a recompute leaves out
    /// (mitcad#5920, [`crate::recompute::Read::PiecesUnlisted`]).
    pub lists_targets: bool,
}

// (References only: an evaluation and its preview's extra see the same,
// mitcad#712.)
impl<S> Clone for Env<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Env<'_, S> {}

impl<'a, S> Env<'a, S> {
    /// The feature `uid` (mitcad#841: by the index, not a search).
    pub(crate) fn feature(&self, uid: FeatureUid) -> Option<&'a Arc<FeatureEntry>> {
        self.index.find(self.features, uid)
    }

    /// The result of the earlier feature `uid`: a recompute's results are
    /// in timeline order, one per feature, so it is where the feature is
    /// in the timeline; else (results of another kind) searched for.
    pub(crate) fn result_of(&self, uid: FeatureUid) -> Option<&'a FeatureResult<S>> {
        let history = self.history;
        if let Some(i) = self.index.position(self.features, uid)
            && let Some(result) = history.get(i)
            && result.uid == uid
        {
            return Some(result);
        }
        history.iter().find(|r| r.uid == uid)
    }

    /// The placements the Remove Component steps before this point have
    /// ended (mitcad#8216). Such a step ends a recompute's window
    /// ([`RecomputeRole::Barrier`]), so every one before the feature is
    /// among the results, also for a feature evaluated ahead.
    pub(crate) fn ended(&self) -> crate::ended_placements::EndedPlacements {
        let done = self.history.len().min(self.features.len());
        crate::ended_placements::EndedPlacements::after(&self.features[..done])
    }
}

/// Where `flexed` has `o` after `prefix` in a path, as
/// `joints::flexed_step` finds it; each placement looked for is recorded
/// as read, those not there too.
fn read_flexed(
    flexed: &crate::joints::Flexed,
    reads: &mut Vec<Read>,
    prefix: &[OccurrenceUid],
    o: OccurrenceUid,
) -> Option<Transform> {
    for i in 0..prefix.len() {
        let key = (prefix[i..].to_vec(), o);
        let placed = flexed.get(&key).copied();
        reads.push(Read::Flexed(
            key,
            placed.as_ref().map(crate::recompute::placement_bits),
        ));
        if placed.is_some() {
            return placed;
        }
    }
    None
}

/// Inputs of an evaluating feature. Every read is recorded, so the
/// recompute cache can tell whether a stored result still applies.
pub struct EvalContext<'a, K: Kernel> {
    pub(crate) sheet_footprint: BTreeSet<BodyUid>,
    pub kernel: &'a K,
    /// The feature being evaluated.
    pub uid: FeatureUid,
    pub env: Env<'a, K::Shape>,
    pub reads: Vec<Read>,
    /// What the feature built with caveats (P9: yellow in the timeline).
    pub warnings: Vec<String>,
    /// What is worth knowing of how it was built, needing no action
    /// (mitcad#1106: information in the feature's details).
    pub(crate) infos: Vec<String>,
    /// Where its warnings are about, by message (mitcad#1327): the places
    /// the geometry gave with its notes ([`Kernel::note_places`]).
    pub(crate) warning_places: crate::notice::WarningPlaces,
    /// What its panel points out while it is open but the user accepts
    /// with the result, with their places (mitcad#1914: a fillet's tangent
    /// chain that stops short): no warning, nothing marks it once accepted.
    pub(crate) remarks: crate::notice::WarningPlaces,
    /// A pattern's elements, suppressed ones too (P9: the panel shows a
    /// toggle at each), by element number; element 0 is the original.
    pub(crate) elements: Vec<Transform>,
    pub(crate) pattern_anchor: Option<point_pattern::PatternAnchor>,
    pub(crate) cut_targets: Option<extrude_scope::CutTargets>,
    /// Where a sweep's profile lies on its path (mitcad#795).
    pub(crate) sweep_place: Option<sweep::SweepPlace>,
    /// What a move's motion was worked out from (mitcad#838).
    pub(crate) move_basis: Option<moves::MotionBasis>,
    /// A pattern's copy of this feature (its tool rebuilt in place): an
    /// object that is no longer in its body is found in the body as it was
    /// before this feature, as the original found it.
    pub(crate) objects_before: Option<FeatureUid>,
    /// A pattern's copy of this feature (Adjust, mitcad#2380): the bodies
    /// as the pattern has made them so far, its copies of the features
    /// before this one in them. A side through all reaches past these at
    /// the copy, as the original's reaches past the bodies before it.
    pub(crate) pattern_bodies: Option<Vec<(BodyUid, K::Shape)>>,
    /// What a 3D sketch's evaluation gave (mitcad#1521): kept with its
    /// result also when it failed (its frame and failure, no geometry).
    pub(crate) spatial: Option<spatial_sketch::SpatialSketchOutput>,
    /// What a Flex item's evaluation found (mitcad#1713): kept with its
    /// result also when its solid failed (the nodes and the route).
    pub(crate) flex: Option<flex::FlexOutput>,
    /// The bodies of other components that the geometry the feature refers
    /// to is on, by their links (a construction plane's, mitcad#196): read
    /// in their components and moved into the feature's coordinates.
    pub(crate) geom_links: std::collections::BTreeMap<BodyUid, crate::links::OccurrenceLink>,
    /// The construction features and sketches of other components that the
    /// feature's references name, by their links (a construction feature's
    /// `datum_links`, mitcad#1035, mitcad#1039), and the parts whose mount
    /// frames they name (mitcad#6939): their datums, sketch frames and mount
    /// frames are moved into the feature's coordinates.
    pub(crate) datum_links: std::collections::BTreeMap<FeatureUid, crate::links::OccurrenceLink>,
    /// The origin datums of other components that the feature's references
    /// name, by their links (a construction plane's `origin_links`,
    /// mitcad#5112): moved into the feature's coordinates.
    pub(crate) origin_links:
        std::collections::BTreeMap<crate::datum::OriginDatum, crate::links::OccurrenceLink>,
    next_body: u32,
    /// The pieces of bodies it splits (mitcad#408).
    pub pieces: pieces::PieceState,
    /// How long unpacking the restored shapes it read took (mitcad#886):
    /// not part of the evaluation's time.
    pub(crate) unpack_time: std::time::Duration,
    /// How long making the shapes it took as they were made before it took
    /// (mitcad#6806: a thread conversion tried beforehand): part of the
    /// evaluation's time, which tells the result store what evaluating the
    /// feature again would cost.
    pub(crate) kept_time: std::time::Duration,
    /// The pieces a Split Body made before it kept some (mitcad#2504), for
    /// its panel's dots: kept with its result also when it failed (no
    /// piece left to keep).
    pub(crate) piece_choices: Vec<split_body::PieceChoice>,
    /// A table pattern's rows' values, by element (mitcad#2691): Adjust
    /// builds each copy's tool with its row's (`table_pattern::row_tool`).
    pub(crate) table_rows: Option<Arc<table_pattern::Rows>>,
    /// A table pattern's row (mitcad#2691): [`Evaluate::placed_tool`]
    /// builds the tool again even where moving the finished one would do,
    /// since the row's values may change it.
    pub(crate) rebuild_tools: bool,
    /// A Midsurface's patches with their walls' thicknesses (mitcad#2643):
    /// the `midsurface_patches` query.
    pub midsurface: Vec<crate::kernel::MidsurfacePatch>,
    /// A pattern's copies Adjust made (mitcad#3050): the box around each
    /// element's copies, by element number, as built there (a tool rebuilt
    /// at the copy's place), for [`Self::element_points`].
    pub(crate) copy_boxes: BTreeMap<u32, crate::kernel::BoundingBox>,
    /// A pattern of faces' original faces' box (mitcad#3050), for
    /// [`Self::element_points`].
    pub(crate) faces_box: Option<crate::kernel::BoundingBox>,
    /// Where a pattern's elements are, by element number as
    /// [`Self::elements`] (mitcad#3050: its panel's dots): None where the
    /// originals have no box to place one by.
    pub(crate) element_points: Vec<Option<[f64; 3]>>,
    /// Where a path pattern's copies run along its path (mitcad#3419): its
    /// panel's Start Point, run and bend markers.
    pub(crate) path_run: Option<pattern::PathRun>,
    /// Where a flange's sizes are drawn while its panel is open
    /// (mitcad#3717), also when it failed after its bend was placed.
    pub(crate) flange_sizes: Option<crate::features::sheet_folded::FlangeSizes>,
    /// What a Kerf Cuts feature's evaluation found (mitcad/Mitcad#964): kept with
    /// its result also when the cut failed (the layout and the board).
    pub kerf_cuts: Option<kerf_cuts::KerfCutsOutput>,
    /// The edges of bodies it found by their names, as the definition
    /// names them (mitcad#3673, [`EvalContext::edge_on`]): the cache keeps
    /// them for a later recompute's refusal of one that is gone.
    pub(crate) found_edges: Vec<EdgeName>,
    /// Previously found edges whose faces no longer meet (mitcad#3694).
    pub(crate) gone_edges: Vec<EdgeName>,
    /// The saved Position the last link [`Self::linked`] resolved names,
    /// with its source component (mitcad#3395): that component's bodies
    /// are read in the Position until another link is resolved.
    in_position: Option<(u32, ComponentUid)>,
    /// The corners a Fillet or Chamfer sets back, each with its worked-out
    /// setback (mitcad#3952): its panel starts a listed corner's distance
    /// at it; kept also when the fillet or chamfer failed.
    pub(crate) setback_corners: Option<Vec<crate::kernel::CornerSetback>>,
    /// The middles of the edges it found by their names, each as the
    /// definition names it (mitcad#4547, [`EvalContext::edge_on`]): the
    /// cache keeps them for a later evaluation whose name ties.
    pub(crate) edge_places: Vec<(EdgeName, [f64; 3])>,
    /// What a pattern with a Boundary or increments made of its elements
    /// (mitcad#5454): kept with its result, for the patterns and mirrors
    /// of it and its panel's dots.
    pub(crate) copy_steps: Option<pattern_steps::CopySteps>,
    /// The parameters a pattern's copies set to values of their own (a
    /// table pattern's rows, parameter steps), and those whose formulas are
    /// read for them (mitcad#6729, `table_pattern::read_copy_inputs`).
    pub(crate) copy_params: BTreeSet<ParamId>,
    pub(crate) copy_formulas: BTreeSet<ParamId>,
    /// What a Bend Board's evaluation found: its hinges, segment
    /// transforms and reports.
    pub(crate) bend_board: Option<bend_board::BendBoardOutput>,
    /// The board on both sides of each bend in effect after a Bend Board, a
    /// Flatten Board or a Bend Again.
    pub(crate) board_pairs: Option<bend_board::pairs::BoardPairs<K::Shape>>,
    /// The copies of faces a pattern or mirror cut the cone of a cosmetic
    /// tapering thread into, as they were before it (mitcad#6736): kept
    /// with its result beside [`FeatureOutput::threaded_walls`].
    pub(crate) threaded_walls: Vec<hole::ThreadedWall>,
    /// The faces a pattern or mirror put a cosmetic Thread feature on by
    /// their places (mitcad#6742): kept with its result.
    pub(crate) placed_threads: Vec<thread::PlacedThread>,
}

impl<'a, K: Kernel> EvalContext<'a, K> {
    pub(crate) fn new(kernel: &'a K, uid: FeatureUid, env: Env<'a, K::Shape>) -> Self {
        let pieces = pieces::PieceState::new(uid, env.split_pieces.get(&uid).cloned());
        // The sketches whose profiles it takes from other components
        // (mitcad#3553), so that its other picks in them follow them too
        // (`EvalContext::linked_sketch`). A construction feature's or
        // Flex item's own `datum_links` replace these when it evaluates.
        let mut datum_links = std::collections::BTreeMap::new();
        if let Some(entry) = env.feature(uid) {
            for (sketch, link) in entry.def.profile_links() {
                datum_links.entry(sketch).or_insert_with(|| link.clone());
            }
        }
        Self {
            pieces,
            sheet_footprint: BTreeSet::new(),
            kernel,
            uid,
            env,
            reads: Vec::new(),
            warnings: Vec::new(),
            infos: Vec::new(),
            warning_places: Vec::new(),
            remarks: Vec::new(),
            elements: Vec::new(),
            pattern_anchor: None,
            cut_targets: None,
            sweep_place: None,
            move_basis: None,
            objects_before: None,
            pattern_bodies: None,
            spatial: None,
            flex: None,
            geom_links: std::collections::BTreeMap::new(),
            datum_links,
            origin_links: std::collections::BTreeMap::new(),
            next_body: 0,
            unpack_time: std::time::Duration::ZERO,
            kept_time: std::time::Duration::ZERO,
            piece_choices: Vec::new(),
            table_rows: None,
            rebuild_tools: false,
            midsurface: Vec::new(),
            copy_boxes: BTreeMap::new(),
            faces_box: None,
            element_points: Vec::new(),
            path_run: None,
            flange_sizes: None,
            kerf_cuts: None,
            found_edges: Vec::new(),
            gone_edges: Vec::new(),
            in_position: None,
            setback_corners: None,
            edge_places: Vec::new(),
            copy_steps: None,
            copy_params: BTreeSet::new(),
            copy_formulas: BTreeSet::new(),
            bend_board: None,
            board_pairs: None,
            threaded_walls: Vec::new(),
            placed_threads: Vec::new(),
        }
    }

    /// Unpacks the shapes of the bodies about to be read (each with the
    /// version its state holds) whose states hold a stand-in: the restored
    /// results that set them, on the machine's threads (mitcad#886). The
    /// bodies the feature does not read stay packed.
    fn unpack_read(&mut self, read: impl IntoIterator<Item = (BodyUid, Version)>) {
        if self.env.pending.is_empty() {
            return;
        }
        let start = std::time::Instant::now();
        if crate::recompute::unpack_read(self.env.pending, read) {
            self.unpack_time += start.elapsed();
        }
    }

    /// The feature succeeded with a caveat: it is shown as a warning.
    pub(crate) fn sheet_rules(
        &mut self,
        uid: FeatureUid,
    ) -> Result<Versioned<SheetRulesDef<f64>>, String> {
        let rules = self.env.sheet_rules.get(&uid);
        self.reads
            .push(Read::SheetRules(uid, rules.map(|r| r.version)));
        rules
            .cloned()
            .ok_or_else(|| format!("sheet rules {uid} are unavailable"))
    }

    pub(crate) fn sheet(&mut self, body: BodyUid) -> Option<Versioned<crate::sheet::SheetState>> {
        let state = self.env.sheets.get(&body);
        self.reads.push(Read::Sheet(body, state.map(|s| s.version)));
        state.cloned()
    }

    /// Reads valid material domains; blocked retained geometry cannot be used
    /// as a successful upstream sheet result by a later sheet operation.
    pub fn require_sheet(&mut self, body: BodyUid) -> Result<crate::sheet::SheetState, String> {
        let state = self
            .sheet(body)
            .ok_or_else(|| format!("sheet {body} is unavailable"))?;
        if state.value.status() != "valid" {
            return Err(self.sheet_refusal(&state.value));
        }
        let owner = self.env.owners.get(&body).copied();
        let shape = owner
            .and_then(|c| self.env.components.get(&c))
            .and_then(|b| b.get(&body));
        if owner != Some(state.value.owner)
            || shape.is_none_or(|b| format!("{:032x}", b.version) != state.value.shape_generation)
        {
            return Err(format!("sheet {body} does not match current geometry"));
        }
        Ok(state.value)
    }

    /// Why a sheet that is not valid cannot be used, in the user's terms
    /// (mitcad#1628): the text the Flat Pattern's reason says too
    /// (`sheet::refusal`, mitcad#1636).
    fn sheet_refusal(&self, state: &crate::sheet::SheetState) -> String {
        crate::sheet::refusal(state, &|feature| self.feature_name(feature))
    }

    pub fn warn(&mut self, message: impl Into<String>) {
        let message = message.into();
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    /// A warning with the places it is about (mitcad#1327): faces, edges
    /// and vertices of the body the feature makes, points; its notice
    /// gives them, its message says what is wrong without their names.
    pub fn warn_at(&mut self, message: impl Into<String>, places: Vec<crate::notice::NoticePlace>) {
        let message = message.into();
        if !places.is_empty() {
            match self.warning_places.iter_mut().find(|(m, _)| *m == message) {
                Some((_, known)) => {
                    for place in places {
                        if !known.contains(&place) {
                            known.push(place);
                        }
                    }
                }
                None => self.warning_places.push((message.clone(), places)),
            }
        }
        self.warn(message);
    }

    /// A body's print orientation: its print bed face as it was assigned
    /// (mitcad#731) or its direction (mitcad#2910) as it is on the body
    /// before this feature (mitcad#7673), None without one; a
    /// read, so that a result that used it is evaluated again when it
    /// changes (print-shaped holes, mitcad#1515). The read is of what is
    /// kept: what moved the body since is in the body, which the feature
    /// reads. A piece of a Split for
    /// the print bed without one of its own has its body's as a direction
    /// (mitcad#2942, [`EvalContext::bed_piece_down`]).
    pub(crate) fn print_orientation(
        &mut self,
        body: BodyUid,
    ) -> Option<crate::document::PrintOrientation> {
        self.print_orientation_after(body, self.env.history.len())
            .map(|(orientation, _)| orientation)
    }

    /// [`Self::print_orientation`] as it is after the first `count` features
    /// of the timeline, and whether it is a direction no move turns
    /// (`PrintDown::is_as_it_lies`).
    pub(crate) fn print_orientation_after(
        &mut self,
        body: BodyUid,
        count: usize,
    ) -> Option<(crate::document::PrintOrientation, bool)> {
        use crate::document::PrintOrientation;
        use crate::document::body_directions::{body_turn, turned};
        let attributes = self.env.body_attributes.get(&body);
        let orientation = attributes.and_then(PrintOrientation::of);
        let kept = crate::recompute::print_bed_of(self.env.body_attributes, body);
        let read = Read::PrintBed(body, kept);
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
        let before = &self.env.history[..count];
        if let Some(face @ PrintOrientation::Face(_)) = orientation {
            return Some((face, false));
        }
        if let Some(down) = attributes.and_then(|a| a.print_down) {
            let shown = down.shown(&body_turn(before, body));
            return Some((PrintOrientation::Down(shown), down.is_as_it_lies()));
        }
        // A piece of a Split for the print bed without one of its own takes
        // its body's (mitcad#2942), turned by what moved the piece.
        let (down, lies) = self.bed_piece_down(body)?;
        let down = if lies {
            down
        } else {
            turned(down, &body_turn(before, body))
        };
        Some((PrintOrientation::Down(down), lies))
    }

    /// The layer height the design prints with, its print process's
    /// (mitcad#1516), else the 0.2 mm of the standard printer (mitcad#1498
    /// D5); a read, so that a result that used it is evaluated again when
    /// it changes (print-bridged holes).
    pub(crate) fn print_layer_height(&mut self) -> f64 {
        let height = self.env.layer_height;
        let read = Read::PrintLayer(height.map(f64::to_bits));
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
        height.unwrap_or(crate::print_changes::DEFAULT_LAYER)
    }

    /// The design's direction of gravity in the design's coordinates, None
    /// without one (mitcad#1713); a read, so that a result that used it is
    /// evaluated again when it changes (a Flex item's hanging slack).
    pub(crate) fn gravity(&mut self) -> Option<[f64; 3]> {
        let gravity = self.env.gravity;
        let read = Read::Gravity(gravity.map(|g| g.map(f64::to_bits)));
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
        gravity
    }

    /// The density (g/cm³) a body is made with (mitcad#7785); a read, so
    /// that a mass is worked out again when a material changes.
    pub(crate) fn density(&mut self, of: wing_values::DensityOf) -> f64 {
        let density = self.env.densities.density(&of);
        self.reads
            .push(Read::Density(Box::new(of), density.to_bits()));
        density
    }

    /// The design's printer's bed, X and Y, and its height (0 without
    /// one), mm, None without a bed size (mitcad#2691); a read, so that a
    /// result that used it is evaluated again when it changes (Split for
    /// the print bed).
    pub(crate) fn print_volume(&mut self) -> Option<[f64; 3]> {
        let volume = self.env.print_volume;
        let read = Read::PrintVolume(volume.map(|v| v.map(f64::to_bits)));
        if !self.reads.contains(&read) {
            self.reads.push(read);
        }
        volume
    }

    /// Information about the feature that needs no action (mitcad#1106).
    pub fn inform(&mut self, message: impl Into<String>) {
        let message = message.into();
        if !self.infos.contains(&message) {
            self.infos.push(message);
        }
    }

    /// A remark with the places it is about (mitcad#1914): what the
    /// feature's panel points out while it is open, no warning.
    pub fn remark(&mut self, message: impl Into<String>, places: Vec<crate::notice::NoticePlace>) {
        let message = message.into();
        match self.remarks.iter_mut().find(|(m, _)| *m == message) {
            Some((_, known)) => {
                for place in places {
                    if !known.contains(&place) {
                        known.push(place);
                    }
                }
            }
            None => self.remarks.push((message, places)),
        }
    }

    /// Warns about what the geometry gave up to build a shape
    /// ([`Kernel::notes`]), and tells what else is worth knowing of how it
    /// was built ([`Kernel::infos`]) and what its panel points out while it
    /// is open ([`Kernel::remarks`], mitcad#1914).
    pub fn warn_notes(&mut self, shape: &K::Shape) {
        let mut places = self.kernel.note_places(shape).into_iter();
        for note in self.kernel.notes(shape) {
            self.warn_at(note, places.next().unwrap_or_default());
        }
        for info in self.kernel.infos(shape) {
            self.inform(info);
        }
        for (remark, places) in self.kernel.remarks(shape) {
            self.remark(remark, places);
        }
    }

    /// [`Kernel::boolean`]; a join or a cut within the document's join
    /// tolerance where it has one ([`Kernel::join_within`], mitcad#298, and
    /// [`Kernel::cut_within`], mitcad#235: an importer's bodies that match a
    /// file's only within its geometric tolerance). A kernel without them
    /// joins and cuts exactly.
    pub(crate) fn boolean(
        &mut self,
        op: crate::kernel::BooleanOp,
        targets: &[&K::Shape],
        tool: &K::Shape,
    ) -> Result<crate::kernel::BooleanOutput<K::Shape>, crate::kernel::KernelError> {
        if op != crate::kernel::BooleanOp::Intersect
            && let Some(tolerance) = self.join_tolerance()
        {
            let widened = if op == crate::kernel::BooleanOp::Join {
                self.kernel.join_within(targets, tool, tolerance)
            } else {
                self.kernel.cut_within(targets, tool, tolerance)
            };
            match widened {
                Err(crate::kernel::KernelError::Unsupported(_)) => {}
                result => return result,
            }
        }
        self.kernel.boolean(op, targets, tool)
    }

    /// [`Kernel::unite`]; within the document's join tolerance where it has
    /// one ([`Kernel::unite_within`], mitcad#397: a Combine's join of an
    /// importer's bodies whose faces lie on each other only within the
    /// file's geometric tolerance). A kernel without it unites exactly.
    pub(crate) fn unite(
        &mut self,
        shapes: &[&K::Shape],
    ) -> Result<K::Shape, crate::kernel::KernelError> {
        if let Some(tolerance) = self.join_tolerance() {
            match self.kernel.unite_within(shapes, tolerance) {
                Err(crate::kernel::KernelError::Unsupported(_)) => {}
                result => return result,
            }
        }
        self.kernel.unite(shapes)
    }

    /// The join tolerance of its component (mitcad#298), read: a result that
    /// used it is evaluated again when it changes (a Combine's test of
    /// whether it left its target unchanged, mitcad#2810).
    pub(crate) fn join_tolerance(&mut self) -> Option<f64> {
        let bits = self.env.join_tolerance.map(f64::to_bits);
        let known = |read: &Read| matches!(read, Read::JoinTolerance(_, b) if *b == bits);
        if !self.reads.iter().any(known) {
            self.reads.push(Read::JoinTolerance(self.component(), bits));
        }
        self.env.join_tolerance
    }

    pub fn param(&mut self, id: ParamId) -> Result<f64, String> {
        let value = self.env.params.value(id);
        self.reads
            .push(Read::Param(id, self.env.params.read_bits(id)));
        // A text parameter (mitcad#664) gives no number.
        if self.env.params.text(id).is_some() {
            return Err(format!(
                "parameter {} is a text, not a number",
                self.env.params.name(id)
            ));
        }
        value.ok_or_else(|| format!("parameter {} does not exist", self.env.params.name(id)))
    }

    /// The text of a text parameter (mitcad#664), such as a sketch text's.
    pub fn param_text(&mut self, id: ParamId) -> Result<String, String> {
        self.reads
            .push(Read::Param(id, self.env.params.read_bits(id)));
        let params = self.env.params;
        match (params.get(id), params.text(id)) {
            (_, Some(text)) => Ok(text.to_owned()),
            (Some(_), None) => Err(format!(
                "parameter {} is a number, not a text",
                params.name(id)
            )),
            (None, None) => Err(format!("parameter {} does not exist", params.name(id))),
        }
    }

    /// A parameter that must be greater than zero.
    pub fn positive(&mut self, id: ParamId) -> Result<f64, String> {
        let value = self.param(id)?;
        if value > 0.0 {
            Ok(value)
        } else {
            Err(format!(
                "{} must be greater than zero, got {value}",
                self.env.params.name(id)
            ))
        }
    }

    pub fn param_name(&self, id: ParamId) -> String {
        self.env.params.name(id)
    }

    /// The design's table `name` (mitcad#2691); a read, so that a result
    /// that used it is evaluated again when it changes.
    pub(crate) fn table(&mut self, name: &str) -> Result<&'a crate::tables::Table, String> {
        let tables = self.env.tables;
        let table = tables.get(name);
        self.reads.push(Read::Table(
            name.to_owned(),
            crate::tables::fingerprint(table),
        ));
        table.ok_or_else(|| {
            if tables.is_empty() {
                format!("the design has no table {name}")
            } else {
                format!("the design has no table {name} (its tables: {tables})")
            }
        })
    }

    /// The condition under which feature `uid` is suppressed, None without
    /// one (mitcad#2691: a table pattern's rows evaluate it with their
    /// values).
    pub(crate) fn suppression_condition(&mut self, uid: FeatureUid) -> Option<&'a str> {
        let conditions = self.env.conditions;
        let text = conditions.get(&uid).map(String::as_str);
        self.reads
            .push(Read::Condition(uid, crate::recompute::condition_key(text)));
        text
    }

    /// The evaluated output of a sketch before this feature.
    pub fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        let output = self.env.sketches.get(&uid);
        self.reads
            .push(Read::Sketch(uid, output.map(|o| o.version)));
        output.map(|o| o.value.clone()).ok_or_else(|| {
            if uid.is_missing() {
                MISSING_PROFILE.to_owned()
            } else {
                format!("{} has no result", self.feature_name(uid))
            }
        })
    }

    /// The current shape of a body of the feature's component.
    pub fn body(&mut self, uid: BodyUid) -> Result<K::Shape, String> {
        let env = self.env;
        let body = env.bodies.get(&uid);
        self.reads.push(Read::Body(uid, body.map(|b| b.version)));
        if let Some(body) = body {
            self.unpack_read([(uid, body.version)]);
            let shape = crate::recompute::held_shape(env.pending, uid, body)
                .value
                .clone();
            // Another piece of a split than before (mitcad#408).
            self.warn_changed_piece(uid);
            return Ok(shape);
        }
        if uid.is_missing() {
            return Err(MISSING_BODY.to_owned());
        }
        let creator = self.feature_name(uid.feature);
        Err(match self.env.owners.get(&uid) {
            Some(owner) => format!(
                "body {uid} (from {creator}) belongs to {}; a feature works on the bodies \
                 of its own component (activate that component)",
                self.env.assembly.name(*owner)
            ),
            None => match self.gone_piece(uid).or_else(|| self.away_part_body(uid)) {
                Some(gone) => gone,
                None => format!(
                    "body {uid} (from {creator}) does not exist at this point of the timeline"
                ),
            },
        })
    }

    /// Why the body `uid` is not there when it is one of a component linked
    /// with options whose design does not show it in the options it has now
    /// (mitcad#6305): its number waits for it. None for any other body.
    fn away_part_body(&self, uid: BodyUid) -> Option<String> {
        let part = self.env.feature(uid.feature)?;
        let link = self.env.assembly.component(part.component)?.link.as_ref()?;
        let recorded = matches!(part.def, FeatureDef::DerivedPart(_))
            && link.feature == uid.feature
            && link
                .given
                .get(uid.index as usize)
                .is_some_and(|look| look.body.is_some());
        let built = self
            .env
            .result_of(uid.feature)
            .is_some_and(|r| r.status.is_ok() && r.output.is_some());
        (recorded && built).then(|| {
            crate::notice::FeatureError::new(
                "a body it uses is not in the linked component with the options it has now",
            )
            .with_detail(format!(
                "body {uid} (from {}) is not in the linked component with the options it has now",
                part.name
            ))
            .text()
        })
    }

    /// All bodies of the feature's component, in order of their ids.
    pub fn bodies(&mut self) -> Vec<(BodyUid, K::Shape)> {
        let env = self.env;
        let read: Vec<(BodyUid, Version)> =
            env.bodies.iter().map(|(u, b)| (*u, b.version)).collect();
        self.unpack_read(read.iter().copied());
        self.reads.push(Read::AllBodies(read));
        env.bodies
            .iter()
            .map(|(u, b)| {
                (
                    *u,
                    crate::recompute::held_shape(env.pending, *u, b)
                        .value
                        .clone(),
                )
            })
            .collect()
    }

    /// The component the feature belongs to.
    pub fn component(&self) -> ComponentUid {
        self.env
            .features
            .iter()
            .find(|f| f.uid == self.uid)
            .map_or(ComponentUid::ROOT, |f| f.component)
    }

    /// Where linked geometry is (mitcad#100, `links.rs`): its component
    /// and the transform from that component's coordinates into this
    /// feature's, by the placements at this point of the timeline.
    pub fn linked(
        &mut self,
        link: &crate::links::OccurrenceLink,
    ) -> Result<(ComponentUid, Transform), String> {
        self.in_position = None;
        if let Some(id) = link.position {
            return self.linked_in_position(link, id);
        }
        let assembly = self.env.assembly;
        // Whether each occurrence is there is read of all of them, so that
        // one going away evaluates the feature again; where it is placed
        // only of those after the part both paths share (below), as the
        // others cancel out (mitcad#7018).
        for uid in link.source.0.iter().chain(&link.target.0) {
            self.available(*uid);
        }
        let source = link.source_component(assembly)?;
        let component = self.component();
        let target = link.target_path(assembly, component)?;
        for uid in link.source.0.iter().chain(&target) {
            self.available(*uid);
            if assembly
                .occurrence(*uid)
                .is_some_and(|o| o.pattern.is_some())
                && !self.env.placements.contains_key(uid)
            {
                return Err(format!(
                    "pattern occurrence {uid} is unavailable at this timeline position"
                ));
            }
        }
        let transform = link.transform(assembly, component, &mut |o| self.placement(o))?;
        // Inside flexible occurrences (mitcad#1805): an occurrence where
        // they have it, as the design shows it, after the part of the paths
        // both share (`links::flexed_transform`); each placement looked for
        // is recorded as read, like a placement.
        let (placements, flexed) = (self.env.placements, self.env.flexed);
        let reads = &mut self.reads;
        let inside = crate::links::flexed_transform(
            &link.source.0,
            &target,
            &mut |o| {
                placements
                    .get(&o)
                    .copied()
                    .or_else(|| assembly.occurrence(o).map(|o| o.transform))
                    .unwrap_or(Transform::IDENTITY)
            },
            &mut |prefix, o| read_flexed(flexed, reads, prefix, o),
        );
        Ok((source, inside.unwrap_or(transform)))
    }

    /// [`Self::linked`] of a link that names a saved Position
    /// (mitcad#3395, `recompute/positions.rs`): both occurrences where the
    /// Position places them, inside flexible ones too, each read recorded
    /// as one in the Position. The source component's bodies are then read
    /// in the Position ([`Self::body_in`], [`Self::bodies_in`]). Refused
    /// in words when the Position is gone or cannot be evaluated, and when
    /// an occurrence of the link is gone.
    fn linked_in_position(
        &mut self,
        link: &crate::links::OccurrenceLink,
        id: u32,
    ) -> Result<(ComponentUid, Transform), String> {
        let positions = self.env.positions;
        self.reads.push(Read::PositionProblem(
            id,
            crate::recompute::position_problem_key(positions, id),
        ));
        let state = match positions.get(&id) {
            None => return Err(crate::assembly_positions::MISSING_POSITION.to_owned()),
            Some(Err(problem)) => return Err(problem.clone()),
            Some(Ok(state)) => state,
        };
        let assembly = self.env.assembly;
        let gone = |e: String| {
            crate::notice::FeatureError::new(
                "the occurrence it is projected from, or the one of this sketch, is no longer \
                 in the design",
            )
            .with_detail(e)
            .text()
        };
        let source = link.source_component(assembly).map_err(gone)?;
        let component = self.component();
        let target = link.target_path(assembly, component).map_err(gone)?;
        for uid in link.source.0.iter().chain(&target) {
            // (Where it is only after the part both paths share, below.)
            self.reads.push(Read::InPosition(
                id,
                Box::new(Read::Available(*uid, state.placements.contains_key(uid))),
            ));
            if assembly
                .occurrence(*uid)
                .is_some_and(|o| o.pattern.is_some())
                && !state.placements.contains_key(uid)
            {
                return Err(crate::notice::FeatureError::new(
                    "a copy of a pattern that it uses is not placed in the saved position",
                )
                .with_detail(format!("pattern occurrence {uid}, position {id}"))
                .text());
            }
        }
        let reads = &mut self.reads;
        let placed_in = |o: OccurrenceUid| {
            state
                .placements
                .get(&o)
                .copied()
                .or_else(|| assembly.occurrence(o).map(|o| o.transform))
                .unwrap_or(Transform::IDENTITY)
        };
        let transform = link.transform(assembly, component, &mut |o| {
            let placed = state.placements.get(&o);
            reads.push(Read::InPosition(
                id,
                Box::new(Read::Placement(
                    o,
                    placed.map(crate::recompute::placement_bits),
                )),
            ));
            placed_in(o)
        })?;
        // Inside flexible occurrences where the Position has them
        // (mitcad#1805), as `linked` reads the design's.
        let inside = crate::links::flexed_transform(
            &link.source.0,
            &target,
            &mut |o| placed_in(o),
            &mut |prefix, o| {
                for i in 0..prefix.len() {
                    let key = (prefix[i..].to_vec(), o);
                    let placed = state.flexed.get(&key).copied();
                    reads.push(Read::InPosition(
                        id,
                        Box::new(Read::Flexed(
                            key,
                            placed.as_ref().map(crate::recompute::placement_bits),
                        )),
                    ));
                    if placed.is_some() {
                        return placed;
                    }
                }
                None
            },
        );
        self.in_position = Some((id, source));
        Ok((source, inside.unwrap_or(transform)))
    }

    /// The bodies of `component` in the saved Position the last link
    /// resolved names (mitcad#3395), when it is that link's source: None
    /// otherwise, and the design's are read.
    fn position_of(&self, component: ComponentUid) -> Option<u32> {
        match self.in_position {
            Some((id, from)) if from == component && component != self.component() => Some(id),
            _ => None,
        }
    }

    /// A body of `component` in the saved Position `id` (mitcad#3395).
    fn body_in_position(
        &mut self,
        id: u32,
        component: ComponentUid,
        uid: BodyUid,
    ) -> Result<K::Shape, String> {
        let body = match self.env.positions.get(&id) {
            Some(Ok(state)) => state.components.get(&component).and_then(|b| b.get(&uid)),
            _ => None,
        };
        self.reads.push(Read::InPosition(
            id,
            Box::new(Read::BodyIn(component, uid, body.map(|b| b.version))),
        ));
        body.map(|b| b.value.clone()).ok_or_else(|| {
            crate::notice::FeatureError::new(
                "the body it is projected from is not there in the saved position",
            )
            .with_detail(format!(
                "body {uid} is not in {} in position {id}",
                self.env.assembly.name(component)
            ))
            .text()
        })
    }

    /// All bodies of `component` in the saved Position `id` (mitcad#3395).
    fn bodies_in_position(&mut self, id: u32, component: ComponentUid) -> Vec<(BodyUid, K::Shape)> {
        let bodies: Vec<(BodyUid, &Versioned<K::Shape>)> = match self.env.positions.get(&id) {
            Some(Ok(state)) => state
                .components
                .get(&component)
                .into_iter()
                .flat_map(|b| b.iter())
                .map(|(uid, b)| (*uid, b))
                .collect(),
            _ => Vec::new(),
        };
        let read: Vec<(BodyUid, Version)> =
            bodies.iter().map(|(uid, b)| (*uid, b.version)).collect();
        self.reads.push(Read::InPosition(
            id,
            Box::new(Read::BodiesIn(component, read)),
        ));
        bodies
            .into_iter()
            .map(|(uid, b)| (uid, b.value.clone()))
            .collect()
    }

    /// An occurrence's placement at this point of the timeline: its own
    /// transform, moved by the features before this one. A posed
    /// occurrence is where it is built (mitcad#4340: a pose changes no
    /// shape), except for a feature that places occurrences
    /// ([`Env::placements`]).
    pub fn placement(&mut self, uid: OccurrenceUid) -> Transform {
        let placed = self.env.placements.get(&uid).copied();
        self.reads.push(Read::Placement(
            uid,
            placed.as_ref().map(crate::recompute::placement_bits),
        ));
        placed
            .or_else(|| self.env.assembly.occurrence(uid).map(|o| o.transform))
            .unwrap_or(Transform::IDENTITY)
    }

    /// Where the design shows the occurrence `o` in its parent when the
    /// occurrences `above` place that parent (mitcad#7778): where a flexible
    /// one of them has it, else its own placement ([`Self::placement`]).
    /// What [`crate::Document::path_transform`] gives a step of a path, at
    /// this point of the timeline.
    pub(crate) fn step_placement(
        &mut self,
        above: &[OccurrenceUid],
        o: OccurrenceUid,
    ) -> Transform {
        let flexed = self.env.flexed;
        for i in 0..above.len() {
            let key = (above[i..].to_vec(), o);
            let placed = flexed.get(&key).copied();
            self.reads.push(Read::Flexed(
                key,
                placed.as_ref().map(crate::recompute::placement_bits),
            ));
            if let Some(placed) = placed {
                return placed;
            }
        }
        self.placement(o)
    }

    /// Reads whether an occurrence is placed at this point, not where: for
    /// one whose placement cancels out of what the feature takes
    /// (mitcad#7018).
    fn available(&mut self, uid: OccurrenceUid) {
        self.reads
            .push(Read::Available(uid, self.env.placements.contains_key(&uid)));
    }

    /// Where the occurrence at the end of a path from the root is in the
    /// design at this point of the timeline (mitcad#7286: a frame's
    /// members), as [`crate::Document::path_transform`] gives it for the
    /// design as it is.
    pub(crate) fn path_placed(&mut self, path: &[OccurrenceUid]) -> Transform {
        let mut placed = Transform::IDENTITY;
        for (i, o) in path.iter().enumerate() {
            placed = placed.after(&self.step_placement(&path[..i], *o));
        }
        placed
    }

    /// A body of `component` at this point (linked geometry).
    pub fn body_in(&mut self, component: ComponentUid, uid: BodyUid) -> Result<K::Shape, String> {
        if component == self.component() {
            return self.body(uid);
        }
        if let Some(id) = self.position_of(component) {
            return self.body_in_position(id, component, uid);
        }
        let env = self.env;
        let body = env.components.get(&component).and_then(|b| b.get(&uid));
        self.reads
            .push(Read::BodyIn(component, uid, body.map(|b| b.version)));
        if let Some(body) = body {
            self.unpack_read([(uid, body.version)]);
            self.warn_changed_piece(uid);
        }
        body.map(|b| {
            crate::recompute::held_shape(env.pending, uid, b)
                .value
                .clone()
        })
        .ok_or_else(|| {
            if uid.is_missing() {
                return MISSING_BODY.to_owned();
            }
            if let Some(away) = self.away_part_body(uid) {
                return away;
            }
            format!(
                "body {uid} (from {}) is not in {} at this point of the timeline",
                self.feature_name(uid.feature),
                self.env.assembly.name(component)
            )
        })
    }

    /// All bodies of `component` at this point, in order of their ids.
    pub fn bodies_in(&mut self, component: ComponentUid) -> Vec<(BodyUid, K::Shape)> {
        if component == self.component() {
            return self.bodies();
        }
        if let Some(id) = self.position_of(component) {
            return self.bodies_in_position(id, component);
        }
        let env = self.env;
        let bodies: Vec<(BodyUid, &Versioned<K::Shape>)> = env
            .components
            .get(&component)
            .into_iter()
            .flat_map(|b| b.iter())
            .map(|(uid, b)| (*uid, b))
            .collect();
        let read: Vec<(BodyUid, Version)> =
            bodies.iter().map(|(uid, b)| (*uid, b.version)).collect();
        self.unpack_read(read.iter().copied());
        self.reads.push(Read::BodiesIn(component, read));
        bodies
            .into_iter()
            .map(|(uid, b)| {
                (
                    uid,
                    crate::recompute::held_shape(env.pending, uid, b)
                        .value
                        .clone(),
                )
            })
            .collect()
    }

    /// The bodies the occurrence at `path` (from the root) of `component`
    /// shows at this point (mitcad#2131): the component's, those an
    /// assembly cut machined there replaced by its pieces.
    pub fn bodies_at(
        &mut self,
        component: ComponentUid,
        path: &[OccurrenceUid],
    ) -> Vec<(BodyUid, K::Shape)> {
        let bodies = self.bodies_in(component);
        let env = self.env;
        let Some(machined) = env.machined.at(path) else {
            return bodies;
        };
        let mut shown = Vec::with_capacity(bodies.len());
        for (uid, shape) in bodies {
            match machined.replaced.get(&uid) {
                None => shown.push((uid, shape)),
                Some(pieces) => {
                    for piece in pieces {
                        if let Ok(shape) =
                            self.body_in(crate::assembly_cut::MACHINED_HOLDER, *piece)
                        {
                            shown.push((*piece, shape));
                        }
                    }
                }
            }
        }
        shown
    }

    /// The id of the next body this feature creates; ids of pieces it
    /// remembers are passed by (mitcad#408).
    pub fn new_body(&mut self) -> BodyUid {
        if !self.pieces.reserved.is_empty() {
            self.pieces.used = true;
        }
        loop {
            self.next_body += 1;
            let index = self.next_body - 1;
            if !self.pieces.reserved.contains(&index) {
                return BodyUid::new(self.uid, index);
            }
        }
    }

    pub fn feature_name(&self, uid: FeatureUid) -> String {
        self.env
            .feature(uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    }

    /// The body's name as the browser shows it (mitcad#4219), None while
    /// it has none yet (a body the same command made) or an empty one:
    /// a message then says what the body is to the feature instead.
    pub fn body_label(&self, uid: BodyUid) -> Option<String> {
        self.env
            .body_names
            .get(&uid)
            .filter(|name| !name.trim().is_empty())
            .cloned()
    }

    /// Explains why the body has no such edge, naming the feature after
    /// which it disappeared (mitcad#1612: the person reads "an edge no
    /// longer exists after Extrude2", the edge painted; agents read its
    /// name). An edge the feature found in an earlier recompute whose two
    /// faces are still on `shape` but no longer meet is gone because of
    /// that (mitcad#3673): the person reads so, the two faces painted.
    pub fn missing_edge(&mut self, body: BodyUid, shape: &K::Shape, edge: &EdgeName) -> String {
        let place = crate::notice::NoticePlace::edge(edge.to_string()).in_body(&body.to_string());
        if let Some((said, named)) = self.missing_edge_said(body, edge) {
            return crate::notice::placed(said, place, named);
        }
        if let Some(apart) = self.faces_apart(body, shape, edge) {
            self.gone_edges.push(edge.clone());
            return apart;
        }
        crate::notice::placed(
            "the body has no such edge",
            place,
            format!("the body has no edge {edge}"),
        )
    }

    /// The refusal of an edge that is gone because its faces no longer
    /// meet (mitcad#3673): the feature found it in an earlier recompute
    /// (`recompute::Cache::found_edges`), and both its faces are on the
    /// body, by their names or found again by them (`renamed::find_face`),
    /// with no edge between them. None otherwise: an edge between faces
    /// that never met, a name that was never an edge, keeps the general
    /// refusal. (One the timeline lost after an earlier feature, or of a
    /// feature that failed, is told so before: [`Self::missing_edge_said`].)
    fn faces_apart(&self, body: BodyUid, shape: &K::Shape, edge: &EdgeName) -> Option<String> {
        let found_before = self
            .env
            .found_edges
            .get(&self.uid)
            .is_some_and(|found| found.contains(edge));
        if !found_before {
            return None;
        }
        let on_body = |face: &crate::topo::FaceName| -> Option<crate::topo::FaceName> {
            if self.kernel.count_faces(shape, face).is_ok_and(|n| n > 0) {
                return Some(face.clone());
            }
            match renamed::find_face_in(self.kernel, shape, self.cut_walls_on(body), face) {
                Ok(Some(found)) => Some(found),
                _ => None,
            }
        };
        let [a, b] = edge.faces();
        let (a, b) = (on_body(a)?, on_body(b)?);
        // They meet nowhere on the body now (a name found again may meet
        // the other under another index).
        let between = crate::topo::EdgeName::new(a.clone(), b.clone());
        if self.kernel.count_edges(shape, &between) > 0 {
            return None;
        }
        let in_body = body.to_string();
        Some(
            crate::notice::FeatureError::new(
                "an edge is gone: the two faces it ran between no longer meet",
            )
            .at(crate::notice::NoticePlace::edge(edge.to_string()).in_body(&in_body))
            .at(crate::notice::NoticePlace::face(a.to_string()).in_body(&in_body))
            .at(crate::notice::NoticePlace::face(b.to_string()).in_body(&in_body))
            .with_detail(format!(
                "edge {edge} is gone: its faces {a} and {b} are on the body but no longer meet"
            ))
            .text(),
        )
    }

    /// What the person reads and what agents read, each a whole message
    /// (mitcad#1626), of an edge the timeline lost after an earlier
    /// feature or of a feature that failed; None for any other.
    fn missing_edge_said(&self, body: BodyUid, edge: &EdgeName) -> Option<(String, String)> {
        let mut existed = false;
        let mut lost_after = None;
        for result in self.env.history {
            let Some(shape) = result.shape_set(body) else {
                continue;
            };
            let present = self.kernel.count_edges(shape, edge) > 0;
            if existed && !present {
                lost_after = Some(result.uid);
            }
            existed = present;
        }
        if let Some(feature) = lost_after {
            let name = self.feature_name(feature);
            return Some((
                format!("an edge no longer exists after {name}"),
                format!("edge {edge} no longer exists after {name}"),
            ));
        }
        for feature in edge.features() {
            let failed = self
                .env
                .history
                .iter()
                .find(|r| r.uid == feature)
                .is_some_and(|r| !r.status.is_ok());
            if failed {
                let name = self.feature_name(feature);
                return Some((
                    format!("an edge does not exist because {name} failed"),
                    format!("edge {edge} does not exist because {name} failed"),
                ));
            }
        }
        None
    }

    /// Checks that every edge resolves on the shape and gives the names
    /// the kernel gets: each edge's own, or that of the edge between the
    /// faces a sketch change renamed, with a warning (`renamed.rs`,
    /// mitcad#272).
    pub fn require_edges(
        &mut self,
        body: BodyUid,
        shape: &K::Shape,
        edges: &[EdgeName],
    ) -> Result<Vec<EdgeName>, String> {
        self.edges_on(body, shape, edges)
    }
}

/// Serde helper for `skip_serializing_if`.
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

/// The last component of a slot path: `extent.distance` -> `distance`.
#[doc(hidden)]
pub fn slot_label(slot: &str) -> &str {
    slot.rsplit('.').next().unwrap_or(slot)
}

#[cfg(test)]
thread_local! {
    static DEFINITIONS_COPIED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many definitions were copied on this thread to read their
/// parameters so far ([`FeatureDef::visit_params`]; tests only,
/// mitcad#6623).
#[cfg(test)]
pub(crate) fn definitions_copied_on_this_thread() -> u64 {
    DEFINITIONS_COPIED.with(std::cell::Cell::get)
}

// Reading a definition's parameters without copying it (mitcad#6623).
#[cfg(test)]
mod visit_params_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_in_commands_are_names_or_numbers() {
        let def: FeatureDef<ValueInput> = serde_json::from_str(
            r#"{"type": "fillet", "body": "F2.b0", "edges": ["E{F2:a|F2:b}"], "radius": 2.5}"#,
        )
        .unwrap();
        let mut seen = Vec::new();
        def.map_params(&mut |slot, value| {
            seen.push((slot.to_owned(), value.clone()));
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(seen, vec![("radius".to_owned(), ValueInput::Number(2.5))]);
        let named: FeatureDef<ValueInput> = serde_json::from_str(
            r#"{"type": "fillet", "body": "F2.b0", "edges": ["E{F2:a|F2:b}"], "radius": "d4"}"#,
        )
        .unwrap();
        let FeatureDef::Fillet(fillet) = named else {
            panic!("a fillet");
        };
        assert_eq!(
            fillet.sets[0].size,
            FilletSizeDef::Constant {
                radius: ValueInput::Name("d4".to_owned())
            }
        );
    }

    #[test]
    fn unknown_fields_and_types_are_rejected() {
        for (json, expected) in [
            (r#"{"type": "warp"}"#, "unknown variant `warp`"),
            (
                r#"{"type": "fillet", "body": "F2.b0", "edges": [], "radius": "d2", "radus": 1}"#,
                "unknown field `radus`",
            ),
            (
                r#"{"type": "fillet", "body": "Extrude1", "edges": [], "radius": "d2"}"#,
                "invalid body id Extrude1",
            ),
        ] {
            let error = serde_json::from_str::<FeatureDef<String>>(json).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    /// Every curve feature is construction geometry (mitcad#6473: a
    /// Composite Curve and a Curve Through Points hid their sketch as an
    /// Extrude does, and most of them were refused by a construction set).
    #[test]
    fn every_curve_feature_is_construction_geometry() {
        let line = r#"{"sketch": "F1", "curve": "c3"}"#;
        let face = r#"{"body": "F2.b0", "face": "F2:top"}"#;
        let side = r#"{"sketch": "F1", "curves": ["c3"]}"#;
        let fields = |name: &str| match name {
            "intersection_curve" => format!(r#""first": {side}, "second": {side}"#),
            "helix_curve" => {
                format!(r#""axis": {line}, "radius": "d1", "pitch": "d2", "revolutions": "d3""#)
            }
            "isoparametric_curve" => format!(r#""face": {face}, "position": "d1""#),
            "blend_curve" => {
                format!(r#""first": {{"curve": {line}}}, "second": {{"curve": {line}}}"#)
            }
            "reference_edges" => {
                r#""sources": [{"body": "F2.b0", "edges": ["E{F2:side0|F2:top}"]}]"#.to_owned()
            }
            "equation_curve" => {
                r#""x": "t", "y": "t", "z": "0", "start": "0", "end": "1""#.to_owned()
            }
            "curve_on_face" => format!(r#""face": {face}, "points": [[0, 0, 10], [5, 5, 10]]"#),
            "offset_curve" => {
                format!(r#""source": {{"feature": "F3"}}, "face": {face}, "distance": "d1""#)
            }
            "composite_curve" => format!(r#""curves": [{line}]"#),
            "curve_through_points" => r#""points": [{"at": "F3"}, {"at": "F4"}]"#.to_owned(),
            "silhouette_curve" => format!(r#""faces": [{face}], "direction": "z""#),
            other => panic!("{other}: a new curve feature needs its fields here"),
        };
        let constructs = |json: &str| {
            let def: FeatureDef<String> =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"));
            def.map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(1)))
                .unwrap()
                .construction_feature()
        };
        for name in FeatureDef::CURVE_FEATURE_TYPES {
            let json = format!(r#"{{"type": "{name}", {}}}"#, fields(name));
            assert!(constructs(&json), "{json}");
        }
        assert!(!constructs(r#"{"type": "sketch", "shapes": []}"#));
    }

    /// The application's curve features follow the model's (mitcad#5358,
    /// GitHub mitcad/Mitcad#1727: an Offset Curve and a Curve on Face were
    /// missing there): the timeline marks each `curve_feature`, and the
    /// application's own list of their types
    /// (`DocumentSnapshot::Feature::makesCurve` in
    /// `app/browser/DocumentSnapshot.hpp`, for the places that have only a
    /// type) names every type of [`FeatureDef::CURVE_FEATURE_TYPES`].
    #[test]
    fn the_application_lists_every_curve_feature_type() {
        for name in FeatureDef::CURVE_FEATURE_TYPES {
            assert!(FeatureDef::TYPE_NAMES.contains(name), "{name}");
        }
        for (json, curve) in [
            (
                r#"{"type": "offset_curve", "source": {"feature": "F2"},
                    "face": {"body": "F1.b0", "face": "F1:side0"}, "distance": "d1"}"#,
                true,
            ),
            (
                r#"{"type": "curve_on_face", "face": {"body": "F1.b0", "face": "F1:top"},
                    "points": [[0, 0, 10], [5, 5, 10]]}"#,
                true,
            ),
            (r#"{"type": "sketch", "shapes": []}"#, false),
        ] {
            let def: FeatureDef<String> = serde_json::from_str(json).unwrap();
            let def = def
                .map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(1)))
                .unwrap();
            assert_eq!(def.curve_feature(), curve, "{json}");
            assert_eq!(def.makes_curve(), curve, "{json}");
        }
        let header = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../app/browser/DocumentSnapshot.hpp");
        let Ok(source) = std::fs::read_to_string(&header) else {
            // The crate without the application's sources.
            return;
        };
        let start = source
            .find("static bool makesCurve(const QString& featureType)")
            .unwrap_or_else(|| panic!("{}: no makesCurve", header.display()));
        let body = &source[start..];
        let body = &body[..body.find("\n    }").expect("the end of makesCurve")];
        for name in FeatureDef::CURVE_FEATURE_TYPES {
            assert!(
                body.contains(&format!("QStringLiteral(\"{name}\")")),
                "{}: makesCurve does not list {name}",
                header.display()
            );
        }
    }
}
