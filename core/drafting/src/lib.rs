// SPDX-License-Identifier: MIT
//! 2D drafting of MitCad's Drawing workspace (mitcad#4729): pure 2D, no
//! OCCT. See `README.md`.
//!
//! - The entity store of a drafting space (mitcad#4732): entities in draw
//!   order in copy-on-write chunks with a content token each ([`store`],
//!   adapted from CADCraft), a spatial index per chunk on `rstar` and the
//!   pick, window, crossing and view queries ([`query`]).
//! - The entities, the tables and the saved form (mitcad#4733): DXF's
//!   entity types and groups ([`entity`]) with what each takes on the
//!   plane ([`outline`]), layers, line types, text and dimension styles
//!   and blocks ([`tables`]), a drawing of a model space and paper spaces
//!   ([`space`]) and its chunked saved form ([`save`]).
//! - Full file fidelity: what a drawing keeps of a file as the file has
//!   it ([`raw`]: handles, extended data, unknown entities and objects),
//!   the further entity kinds ([`kinds`]) and their tables ([`styles`]).

pub mod entity;
pub mod handle;
mod index;
pub mod outline;
pub mod query;
pub mod rect;
pub mod save;
pub mod space;
#[path = "../../../third_party/cadcraft/store.rs"]
pub mod store;
pub mod tables;

pub use entity::{
    Color, Common, Entity, EntityKind, LinetypeRef, Lineweight, PlotStyleRef, Transparency,
};
pub use handle::{Handle, HandleSeed};
pub use outline::Outline;
pub use query::{Pick, Spatial, ViewChunk, ViewQuery};
pub use rect::{Extent, Rect};
pub use save::{
    ChunkStore, FileError, MemoryChunkStore, SaveCache, SaveReport, SavedDrafting, chunk_path,
};
pub use space::{Drafting, SpaceId};
pub use store::{CHUNK_MAX, ChunkToken, ChunkView, DrawPos, Store, StoreItem};
pub use tables::{
    BlockDef, DimStyle, Layer, Linetype, LinetypeElement, LinetypeMark, Table, TableEntry, Tables,
    TextStyle,
};

// The store's own tests, with a small entity of lines, arcs, circles and
// construction lines.
#[cfg(test)]
mod query_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod test_shapes;
// The entities', tables' and saved form's tests.
#[cfg(test)]
mod entity_tests;
#[cfg(test)]
mod save_tests;

// The command state machine and the command line's typed input
// (mitcad#4735), with its tests.
pub mod command;
// The drafting DXF reader, first cut (mitcad#4736), with its tests and the
// 2D DXF corpus test.
pub mod dxf;

// Full file fidelity and the further entity kinds (follow-up of
// mitcad#4733): raw groups, unknown entities and objects, the kinds and
// their tables.
pub mod kinds;
pub mod raw;
pub mod styles;

pub use kinds::{
    ArcDimension, AttDef, Image, MLeader, MLeaderBranch, MLeaderContent, MLine, MLineParams,
    MLineVertex, Region, Solid, TableCell, TableEntity, Tolerance, Viewport,
};
pub use raw::{Attached, RawEntity, RawGroup, RawObject, XData};
pub use styles::{
    Group, ImageDef, MLeaderStyle, MLineElement, MLineStyle, TableCellStyle, TableStyle,
};

// The drawing's units and header variables (mitcad#4900): the unit its
// coordinates are in, its length and angle formats, the line type scales
// and the other header variables of its file.
pub mod header;
pub mod units;

pub use header::{Header, HeaderVar, Measurement};
pub use units::{AngleFormat, DrawingUnits, LengthFormat, Units};

// Snaps, tracking, polar and ortho as one query over the spatial index
// (mitcad#4738).
pub mod snap;

pub use snap::{
    Acquired, Guide, GuideLine, OnCurve, SnapAsk, SnapKind, SnapSettings, Snapped, Tracker,
};

// Layers and the properties they drive (mitcad#4743): by-layer and
// by-block resolution, the layer table's edits and tools, and the
// Properties palette's common properties and geometry values.
pub mod layers;
pub mod properties;

pub use layers::{
    CommonProperties, LayerEdit, LayerSnapshot, LayerState, MatchProperty, PropertyChange, Resolved,
};

// The drafting renderer (mitcad#4737): a view's window of a space,
// tessellated at its pixel size, as tiles by chunk token.
pub mod render;

pub use render::{PenGroup, TextRun, Tile, ViewSpec, ViewTiles, render_view};

// Selection and grips (mitcad#4739): window and crossing over the spatial
// index, the two click rules, cycling and previous; each kind's grips,
// stretching them; the hot grip's move, rotation, scaling and mirror are
// the modify commands' transforms.
pub mod grips;
pub mod select;

pub use grips::{GRIP_LIMIT, Grip, GripKind};
pub use render::{HIGHLIGHT_LIMIT, Highlight, render_entities, render_selected};
pub use select::{ClickRule, Modifiers, Selection, WindowKind};
// The modify commands' transforms (mitcad#4741): the similarities of the
// plane and what they do to each entity kind, and what Move, Rotate,
// Scale, Mirror, Stretch, Erase, Array and Draw Order do to a space. The
// one set of per-kind transforms: grips, blocks' placements and the
// clipboard use them too.
pub mod modify;
pub mod transform;

pub use modify::Order;
pub use transform::Similarity;

// Texts (mitcad#4744): text styles, fonts, formatting codes and the
// layout of single-line and multiline texts.
pub mod text;

pub use text::{FontKind, FontMetrics, Laid, Look, TextStyleEdit, TextStyleUse};

// Hatching (mitcad#4746): the pattern library and its `.pat` files, a
// hatch's boundary around a picked point or of selected objects, the
// associative hatch that follows its boundary.
pub mod hatch;

pub use hatch::boundary::Islands;

// Blocks (mitcad#4747): define, insert with attributes, explode, nested
// blocks and the block edited in place.
pub mod blocks;

pub use blocks::{BlockEdit, InsertSpec, Originals, Placement};

// Measure, inquiry and the clipboard (mitcad#4750): distances, angles,
// radii, areas and List as reports in the drawing's formats; entities
// copied and pasted with their tables' entries, handles remapped.
pub mod clipboard;
pub mod inquiry;

pub use clipboard::{Clip, ClipSource};
pub use inquiry::{Report, ReportGroup, ReportRow};

// Annotation scaling (mitcad#4901): the scale list, annotative objects'
// scales with a representation each, and the representation a view
// shows.
pub mod annotation;

pub use annotation::{AnnoScale, Annotate, Annotative, ScaleEdit, ScaleEntry, ScaleRep};

// User coordinate systems (mitcad#4902): the current one of each space and
// model space viewport, the named ones (DXF's `UCS` table), the UCS icon's
// setting and the UCS an entity gives.
pub mod ucs;

pub use ucs::{NamedUcs, PlaceUcs, UcsIcon, UcsPlace, UcsSet, UcsState};

// Shape fonts and shape files, and the substitution of a missing font
// (mitcad#4903): the reader of compiled `.shx` fonts and `.shp` sources,
// the pen that draws their shapes, a text style's text outlines and the
// font library with MitCad's own font.
pub mod shx;

// Dimensions and dimension styles (mitcad#4745): the dimension variables
// with a dimension's overrides, the value measured and written, the
// layout through the sheets' dimension drawing, the dimensions the
// commands make, their grips' points and their associativity.
pub mod dimension;

pub use dimension::layout::{DimInput, DimShape, Drawn, DrawnArc, DrawnText, TextAnchor};
pub use dimension::style::DimVars;
pub use dimension::value::DimValue;
pub use entity::{DimLink, LinkAt};

// Plotting (mitcad#4749): a plot's pens (plot style tables, color-dependent
// and named, and line weights) applied through the renderer, a sheet's plot
// settings and a file's page setups.
pub mod plot;

pub use plot::{PageSetup, PlotPens, PlotSettings, PlotStyleTable, plot_view};

// A `.dwg` drawing's 2D content (mitcad#4752): decoded by `mitcad-dwg` into
// DXF's groups and read by the DXF reader, layouts as sheets.
pub mod dwg;

// Optional constraints (mitcad#4753): geometric and dimensional constraints
// on the entities picked, solved group by group by the sketch's solver
// through a drafting adapter of their own, kept through edits, their
// dimensional constraints driven by expressions of the design's
// parameters.
pub mod constraint;

pub use constraint::{
    Constraint, Dimensional, Form as ConstraintForm, GroupStatus, Kind as ConstraintKind,
    NewConstraint, Part as ConstraintPart, Ref as ConstraintRef,
};

// A proxy entity's graphics (mitcad#4752): the drawing a file stores with an
// entity of a class not decoded, drawn and found as plain curves, read only.
pub mod proxy;

// Sketch interop (mitcad#4754): a sketch's curves as a clip of drafting
// entities, and a clip's entities as the drawing the sketch's DXF import
// takes; both through `mitcad-geom2d`'s curves.
pub mod sketch_interop;

pub use sketch_interop::{SketchDrawing, SketchPiece, clip_drawing, kind_of_curve, sketch_clip};
// Dynamic blocks and external references (mitcad#4755): a dynamic
// block's parameters, actions, grips and visibility states read where the
// sample drawings show their layout, and the state a reference shows;
// external references attached, reloaded, bound and detached, their paths
// stored relative to the design's folder.
pub mod dynamic;
pub mod xref;

pub use dynamic::{DynamicBlock, DynamicReference, NodeKind};
pub use xref::BindMode;

// Purge, Audit and Overkill (mitcad#4757): unused table entries and blocks
// removed, a drawing's defects found and fixed, duplicate and overlapping
// entities removed.
pub mod audit;
pub mod overkill;
pub mod purge;

// The command line's input history, Undo and Redo typed, Line Type, Match
// Properties, Units and the header variables (mitcad#5228): the drawing's
// variables as typed by name, and Match Properties' special properties.
pub mod matching;
pub mod variables;

pub use matching::match_entity;

// Quick Select and Select Similar (mitcad#5216): the entities of a space
// selected by their type and properties, through each chunk's summary.
pub mod quick_select;

// Regions (mitcad#5218): Boundary, Region and the region booleans, a
// region's loops drawn, measured and transformed, and its body as a file
// keeps it read and written.
pub mod region;

// Raster images and PDF underlays (mitcad#5219): attached, clipped,
// adjusted, their files found and PDF pages read as vectors.
pub mod underlay;

// Edit Spline (mitcad#5220): a spline's fit data and control data
// changed, its fit points worked out again after each change.
pub mod spline_edit;

pub use spline_edit::{SplineEdit, SplineEdited, edit_spline};

// Edit Polyline (mitcad#5221): a polyline closed, opened, joined, widened,
// its vertices edited, fitted with arcs or a B-spline and the fit taken off,
// reversed; the polyline grips' add and remove vertex.
pub mod pedit;

pub use entity::{PolylineCurve, PolylineFit};

// Recover (mitcad#5229): a damaged DXF or DWG file read as far as it can
// be, then audited with its defects fixed.
pub mod recover;

// External references clipped and edited in place (mitcad#5215): a
// reference's clip boundary and the text runs a clip cuts.
pub use render::RunClip;
pub use xref::clip::{ClipFrame, XClip};

// Named views (mitcad#5226): saved windows of the model space and of the
// sheets' paper spaces (DXF's `VIEW` table) and the model space's active
// view (the `*ACTIVE` viewport).
pub mod named_views;

pub use named_views::{NamedView, ViewWindow};

// The area a polyline's width covers (mitcad#6196).
mod wide;

// The Symbol Library (mitcad#6225): blocks kept in This Design, My Library
// and the library that comes with MitCad, placed as block references that
// know their symbol and are updated on request.
pub mod symbols;

pub use symbols::{Symbol, SymbolLabel, SymbolLibrary, SymbolMark, SymbolSize};

// The lines, arcs and circles a view of the model space shows, each with
// what finds it again, for a drawing sketch on a model space view
// (mitcad#6831).
pub mod drafted_curves;

pub use drafted_curves::{CurveView, DraftedItem, ReferenceCopy};

// How far a sheet's view of the model space is turned, quarter turns exact
// (mitcad#6837).
pub mod turn;

pub use turn::Turn;
