// SPDX-License-Identifier: MIT
//! Drawings kept in the design (mitcad#707, `mitcad_model_drawing::def`,
//! `document/drawings.rs`; reference/drawing-views.md, "Drawings in the design"): the
//! commands that add, change and delete drawings, sheets and views, and
//! the `drawings` and `drawing` queries.
//!
//! A drawing keeps definitions only. Its views are worked out here
//! whenever they are asked for: each base view's subject is found in the
//! drawing's component at the timeline marker, the kernel projects it
//! ([`mitcad_model::Kernel::project_view`], kept by what it showed in the
//! document's projection cache), a detail cuts its parent's lines to its
//! circle and breaks take bands out ([`mitcad_model_drawing::clip`]), and the
//! sheet is drawn as an export is ([`mitcad_model_drawing::compose::render`]).
//! A view whose subject is gone is not drawn; the query says why.
//!
//! Points the application picks on a sheet come in sheet millimetres; the
//! commands turn them into the view's coordinates through its place,
//! scale and breaks, so the application keeps no geometry of its own.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::annotations::present;
use super::assembly_instructions;
use super::cut_sheets::PartEdit;
use super::dispatch::named_enum;
use super::drafting_viewports::{locked, set_frame};
use super::drawing::ThreadOf;
use super::drawing_annotations::{
    AddAnnotationCommand, EditAnnotationCommand, KeepModelItemsCommand, ModelItemsCommand,
    PickInput, auxiliary_edge,
};
use super::drawing_explode_step::{self, Exploded};
use super::drawing_hidden_bodies::{self, HiddenEdit};
use super::drawing_hidden_edges;
use super::drawing_linked::{self, AddLinkedViewCommand};
use super::drawing_local_depth::{self, LocalDepthInput};
use super::drawing_local_shading;
use super::drawing_move_views;
use super::drawing_review;
use super::drawing_templates::{RevisionCommand, SaveTemplateCommand, TitleBlockCommand};
use super::drawing_view_zones::{self, SheetMarks};
use super::prelude::*;
use mitcad_model::assembly::{Assembly, inverse};
use mitcad_model::datum::Vec3;
use mitcad_model::drafting::Turn;
use mitcad_model::drafting::render::faded_alpha;
use mitcad_model::exchange::{BodyKind, FaceMeshes, MeshTolerance};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};
use mitcad_model_build::prelude::*;
use mitcad_model_drawing::annotate::{AnnotationColor, SketchItem, turned, turned_with_view};
use mitcad_model_drawing::clip::{self, Band, ViewMap};
use mitcad_model_drawing::compose::{
    self, BodyLines, Bounds, Composed, FittedScale, HoleInput, PlacedView, SheetContent,
    SheetSetup, TitleInfo, ViewRole, view_bounds,
};
use mitcad_model_drawing::convention::ThreadInput;
use mitcad_model_drawing::def::{
    ARROW_REACH, Annotations, BreakDirection, Drawing, DrawingDefaults, DrawingSheet, DrawingView,
    HiddenPlacement, LocalSection, NO_VIEW_OF_DRAFTING, SectionPath, SectionPathKind,
    SectionPlacement, SectionType, SheetScale, Side, StandardView, Subject, ViewBreak,
    ViewDirection, ViewFrame, ViewKind, ViewStyle, check_section_depth, section_plane,
};
use mitcad_model_drawing::internal::{LinkedDrawn, Shading};
use mitcad_model_drawing::local_boundary::{
    BoundaryShape, SKETCH_JOIN, linked_loop, sketched_loop_linked,
};
use mitcad_model_drawing::model_space_look::QUARTER_TURNS_ONLY;
use mitcad_model_drawing::shade::{self, Gradient};
use mitcad_model_drawing::shade_order;
use mitcad_model_drawing::sheet::{Anchor, Group, Item, Pen, Sheet, text_width_in};
use mitcad_model_drawing::sheet_copy::{PasteSource, SheetItems};
use mitcad_model_drawing::template::SheetTemplate;
use mitcad_model_drawing::{
    CutPath, DrawingOptions, LegPart, Orientation, P2, Projection, SheetSize, Standard, Units,
    ViewProjection, ViewSpec, parse_scale, scale_text, segment_pieces, today, triangle_enters,
    triangle_pieces,
};
use mitcad_vec3::{cross, dot};

/// The title block's fields a command sets: left out, a field stays; `""`
/// clears it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TitleFields {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    number: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    date: Option<String>,
    /// The sheet's values of named properties (mitcad#4505: a template's
    /// own, Sheet…): each one given set, an empty one cleared; the others
    /// kept.
    #[serde(default)]
    properties: Option<std::collections::BTreeMap<String, String>>,
}

/// `add_drawing`: a drawing in a component's Drawings folder (the root's
/// when left out), with one sheet, or the sheets File › Export Drawing
/// lays out (`layout`: its options and bodies).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddDrawingCommand {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    size: Option<SheetSize>,
    #[serde(default)]
    orientation: Option<Orientation>,
    #[serde(default)]
    projection: Option<Projection>,
    #[serde(default)]
    title_block: Option<TitleFields>,
    #[serde(default)]
    units: Option<String>,
    #[serde(default)]
    annotations: Option<Annotations>,
    #[serde(default)]
    layout: Option<Value>,
    /// Its first sheet's template: a built-in one's id (`iso`, `ansi`), a
    /// template's data, or `""` or null for the simple title block.
    #[serde(default, deserialize_with = "present")]
    template: Option<Option<Value>>,
    /// The decimals and the letters' height (mm) of its dimensions and
    /// annotations without their own (mitcad#729).
    #[serde(default)]
    decimals: Option<u8>,
    #[serde(default)]
    text_height: Option<f64>,
    /// The standard its dimensions are written to (mitcad#2047): the
    /// template's when left out, else ISO.
    #[serde(default)]
    standard: Option<Standard>,
    /// Its New Dimension Color (mitcad#6704): the template's when left out,
    /// `null` none.
    #[serde(default, deserialize_with = "present")]
    dimension_color: Option<Option<AnnotationColor>>,
}

/// `edit_drawing`: its name, and the decimals and the letters' height of
/// its dimensions and annotations without their own (mitcad#729; `null`:
/// none of the drawing's).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditDrawingCommand {
    drawing: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    decimals: Option<Option<u8>>,
    #[serde(default, deserialize_with = "present")]
    text_height: Option<Option<f64>>,
    /// The standard its dimensions are written to (mitcad#2047).
    #[serde(default)]
    standard: Option<Standard>,
    /// Its Drawing Settings (mitcad#3466): the pattern and the extra reach
    /// (paper mm) of its center marks and centerlines added by hand
    /// without their own, its sections' letters' gap behind their arrows
    /// (paper mm), whether new sections cut only along their line, and
    /// whether a dimension dragged shows its whole box; `null`: the
    /// default.
    #[serde(default, deserialize_with = "present")]
    center_pattern: Option<Option<mitcad_model_drawing::annotate::PenPattern>>,
    #[serde(default, deserialize_with = "present")]
    center_reach: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    letter_gap: Option<Option<f64>>,
    #[serde(default)]
    sections_along_line: Option<bool>,
    #[serde(default)]
    drag_box: Option<bool>,
    /// Its Decimal Separator (mitcad#4118): `point` or `comma`.
    #[serde(default)]
    decimal_separator: Option<mitcad_model_drawing::DecimalSeparator>,
    /// Its grid's step, paper mm (mitcad#4137); `null`: 5 mm.
    #[serde(default, deserialize_with = "present")]
    grid: Option<Option<f64>>,
    /// Snap to Grid (mitcad#4137).
    #[serde(default)]
    snap_grid: Option<bool>,
    /// Its View Label Height, paper mm (mitcad#4360); `null`: 5 mm.
    #[serde(default, deserialize_with = "present")]
    label_height: Option<Option<f64>>,
    /// Its Extension Line Gap (mitcad#4359), paper mm, 0 to 10; `null`:
    /// 1 mm.
    #[serde(default, deserialize_with = "present")]
    extension_gap: Option<Option<f64>>,
    /// Its Paper Units (mitcad#4580): the length unit its Drawing
    /// settings' paper lengths are shown in; `null` (or "") follows the
    /// shown sheet's Units.
    #[serde(default, deserialize_with = "present")]
    paper_units: Option<Option<String>>,
    /// Its Line Widths (mitcad#4683): `iso_128`, `asme_y14_2` or
    /// `custom`.
    #[serde(default)]
    line_widths: Option<mitcad_model::drawing::def::LineWidthSet>,
    /// Its Custom Thin, Thick and Extra Thick Line Width, paper mm, 0.05 to
    /// 2; `null`: ISO 128's (0.18, 0.35, 0.7 mm).
    #[serde(default, deserialize_with = "present")]
    thin_width: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    thick_width: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    extra_thick_width: Option<Option<f64>>,
    /// Its Length Display (mitcad#5022): `decimal`, `fractional_inches`
    /// or `feet_inches`, on its inch and foot sheets.
    #[serde(default)]
    length_display: Option<mitcad_model::LengthDisplay>,
    /// Its Fraction Precision (mitcad#5022): 2, 4, 8, 16, 32 or 64;
    /// `null`: 64.
    #[serde(default, deserialize_with = "present")]
    fraction_precision: Option<Option<u8>>,
    /// Its New Dimension Color (mitcad#6704): the color of dimensions added
    /// without their own; `null`: none, new dimensions are Auto.
    #[serde(default, deserialize_with = "present")]
    dimension_color: Option<Option<AnnotationColor>>,
    /// Center Dimension Text (mitcad#7441): while Snap to Grid is on, a
    /// linear dimension's text kept in the middle, its line's middle on
    /// the grid.
    #[serde(default)]
    center_dimension_text: Option<bool>,
    /// Its Alternate Units (mitcad#8119): `fractional_inches`,
    /// `feet_inches`, `mm`, `cm`, `m`, `in` or `ft`; `null`: off.
    #[serde(default, deserialize_with = "present")]
    alternate_units: Option<Option<mitcad_model::DimensionDisplay>>,
}

impl EditDrawingCommand {
    /// Whether it changes any of the drawing's defaults (not only its
    /// name).
    fn changes_defaults(&self) -> bool {
        self.decimals.is_some()
            || self.text_height.is_some()
            || self.standard.is_some()
            || self.center_pattern.is_some()
            || self.center_reach.is_some()
            || self.letter_gap.is_some()
            || self.sections_along_line.is_some()
            || self.drag_box.is_some()
            || self.decimal_separator.is_some()
            || self.grid.is_some()
            || self.snap_grid.is_some()
            || self.label_height.is_some()
            || self.extension_gap.is_some()
            || self.paper_units.is_some()
            || self.line_widths.is_some()
            || self.thin_width.is_some()
            || self.thick_width.is_some()
            || self.extra_thick_width.is_some()
            || self.length_display.is_some()
            || self.fraction_precision.is_some()
            || self.dimension_color.is_some()
            || self.center_dimension_text.is_some()
            || self.alternate_units.is_some()
    }
}

/// `add_drawing_sheet` and `edit_drawing_sheet`: a sheet's fields (`sheet`: where a new one
/// goes, the end when left out; the one to edit).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetCommand {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    size: Option<SheetSize>,
    #[serde(default)]
    orientation: Option<Orientation>,
    #[serde(default)]
    projection: Option<Projection>,
    #[serde(default)]
    title_block: Option<TitleFields>,
    /// `""` for the design's.
    #[serde(default)]
    units: Option<String>,
    #[serde(default)]
    annotations: Option<Annotations>,
    /// The sheet's scale (mitcad#8198): as a view's, or `"fit"` for none.
    #[serde(default)]
    scale: Option<Value>,
    /// As `add_drawing`'s; a new sheet takes the last one's when left out.
    #[serde(default, deserialize_with = "present")]
    template: Option<Option<Value>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ViewType {
    Base,
    Projected,
    Section,
    Detail,
    /// Square to a straight edge of its parent (mitcad#5184).
    Auxiliary,
}

/// `add_drawing_view`: points in sheet millimetres.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddViewCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    #[serde(rename = "type")]
    kind: ViewType,
    /// A base view's: a standard view's name, `{"toward_eye", "x_axis"}`
    /// or `{"toward_eye", "up"}` (the camera's); the front when left out.
    #[serde(default)]
    direction: Option<Value>,
    #[serde(default)]
    subject: Option<Subject>,
    /// The view it comes from (projected, section and detail views).
    #[serde(default)]
    parent: Option<u32>,
    /// A projected view's side of its parent; from `at` when left out.
    #[serde(default)]
    side: Option<Side>,
    /// Where the view's middle goes (a detail's centre); beside its parent
    /// or in the sheet's middle when left out.
    #[serde(default)]
    at: Option<P2>,
    /// A section's line on its parent, two sheet points.
    #[serde(default)]
    line: Option<[P2; 2]>,
    /// An auxiliary view's straight edge on its parent (mitcad#5184): a
    /// model edge as `drawing_pick` answers it, or a sheet point where the
    /// parent's straight edge nearest it is found.
    #[serde(default)]
    edge: Option<PickInput>,
    /// A section's cutting line of more than one leg on its parent
    /// (mitcad#3954), in place of `line`: its corners, sheet points, of
    /// the kind `cut` says.
    #[serde(default)]
    path: Option<Vec<P2>>,
    /// What `path` makes: `offset` (Offset Section, when left out) or
    /// `angled` (Angled Section).
    #[serde(default)]
    cut: Option<SectionPathKind>,
    /// A section (or an auxiliary view, mitcad#5184) seen the other way.
    #[serde(default)]
    flip: bool,
    /// A section limited to its line (mitcad#2479); when left out, as the
    /// drawing's settings say (mitcad#3466: `sections_along_line`), else
    /// of the whole plane.
    #[serde(default)]
    bounded: Option<bool>,
    #[serde(default)]
    letter: Option<String>,
    #[serde(default)]
    hatch: Option<bool>,
    /// A section view (left out) or a cross-section (mitcad#3892).
    #[serde(default)]
    section_type: Option<SectionType>,
    /// A cross-section removed (left out) or revolved onto its line.
    #[serde(default)]
    placement: Option<SectionPlacement>,
    /// A section view's depth behind the cut (mitcad#6983), model
    /// millimetres; everything behind it when left out.
    #[serde(default)]
    depth: Option<f64>,
    /// A detail's circle on its parent: its centre and radius on the sheet.
    #[serde(default)]
    center: Option<P2>,
    #[serde(default)]
    radius: Option<f64>,
    /// `"1:2"`, `"2:1"` or a number; the parent's (a detail twice its
    /// parent's), or one that fits for a base view, when left out.
    #[serde(default)]
    scale: Option<Value>,
    #[serde(default)]
    style: Option<ViewStyle>,
    #[serde(default)]
    label: Option<String>,
    /// Centre marks and centrelines worked out from the model (on when
    /// left out).
    #[serde(default)]
    center_marks: Option<bool>,
    /// The sketch dimensions it sees square on (off when left out).
    #[serde(default)]
    retrieved_dimensions: Option<bool>,
    /// The model's annotations it sees square on (off when left out,
    /// mitcad#1406).
    #[serde(default)]
    model_annotations: Option<bool>,
    /// A base view's explode view, by name (mitcad#2113): its subject at
    /// the explode's places with its trail lines; assembled when left out.
    #[serde(default)]
    explode: Option<String>,
    /// One step of it alone (mitcad#7285), by its number in the assembly
    /// instructions: 1 is the first thing put in place, the explode view's
    /// last step. Every step done when left out.
    #[serde(default)]
    explode_step: Option<usize>,
    /// Whose coordinates a base view's direction is taken in (mitcad#3661):
    /// `component` (a view of one occurrence: its own) or `assembly` (the
    /// drawing's component's); left out, a view of one occurrence takes
    /// its own, any other the assembly's.
    #[serde(default)]
    frame: Option<ViewFrame>,
    /// A base view's direction from the 3D view's camera (Current View,
    /// mitcad#3661): `{"toward_eye", "up"}` in the design's coordinates,
    /// turned into the view's frame; in place of `direction`.
    #[serde(default)]
    camera: Option<Camera>,
    /// Snap to Grid (mitcad#4137): the place the view gets snaps to the
    /// nearest point of the drawing's grid while the drawing's Snap to
    /// Grid is on (an aligned view's along its parent only); as worked
    /// out when left out or false (the application's Alt).
    #[serde(default)]
    on_grid: bool,
    /// Inherit Break (mitcad#4712): a projected view beside, above or
    /// below its parent takes the parent's breaks across the axis both
    /// share; on when left out. Refused for another view.
    #[serde(default)]
    inherit_breaks: Option<bool>,
    /// Its threads drawn by convention (mitcad#4690: Show Thread
    /// Symbols); left out, off for a view that is isometric or shaded,
    /// on for the others.
    #[serde(default)]
    thread_symbols: Option<bool>,
}

/// The 3D view's camera as Current View takes it (mitcad#3661): toward the
/// eye and up, in the design's coordinates.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Camera {
    toward_eye: Vec3,
    up: Vec3,
}

/// A break picked on a view: two sheet points whose coordinates along the
/// view's axis (`direction`) bound the band taken out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BreakInput {
    direction: BreakDirection,
    from: P2,
    to: P2,
    #[serde(default)]
    gap: Option<f64>,
}

/// A local section drawn on a view (mitcad#3519): the corners of its closed
/// boundary as sheet points (the last not repeated) and its depth, model
/// millimetres from the front of what the view shows.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalSectionInput {
    #[serde(default)]
    boundary: Vec<P2>,
    depth: f64,
    /// How the boundary runs between its corners (mitcad#3589): straight
    /// when not given, `freehand` or `spline`; `sketched` with `sketch_at`.
    #[serde(default)]
    shape: Option<BoundaryShape>,
    /// A sheet point on a line or an arc drawn in the view (mitcad#3589):
    /// the boundary the closed loop of the lines and arcs drawn there,
    /// in place of corners.
    #[serde(default)]
    sketch_at: Option<P2>,
    /// The lines and arcs drawn in the view that a sketched boundary runs
    /// along, by their ids (mitcad#3614: as the `drawing` query lists a
    /// linked one's `sketch`): the closed loop of those, from the first,
    /// in place of corners or `sketch_at`.
    #[serde(default)]
    sketch: Option<Vec<u32>>,
    /// What its depth is measured to (mitcad#3854): an edge, an axis or a
    /// hole's centre picked on a view across it; `depth` then cuts only
    /// while the pick is lost.
    #[serde(default)]
    depth_from: Option<LocalDepthInput>,
}

/// How near a line or an arc drawn in a view `sketch_at` finds it, paper
/// mm (mitcad#3589).
const SKETCH_PICK: f64 = 3.0;

/// A local section's new depth (mitcad#3519): which (`index` among the
/// view's) and the depth, model mm. Since mitcad#3854 a depth reference it
/// had is given up: the value sets its depth again.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalSectionDepth {
    index: usize,
    depth: f64,
}

/// A local section changed in place (mitcad#3854): which (`index` among
/// the view's), and what is given of it. Its boundary drawn again
/// (`boundary` with `shape`, `sketch_at` or `sketch`, as
/// `add_local_section` takes them; `shape` alone runs its corners another
/// way); its depth value (`depth`); its depth reference (`depth_from`, a
/// pick on a view across it; `null` gives the reference up, the depth value
/// cutting again). What is left out stays as it was.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalSectionEdit {
    index: usize,
    #[serde(default)]
    boundary: Option<Vec<P2>>,
    #[serde(default)]
    shape: Option<BoundaryShape>,
    #[serde(default)]
    sketch_at: Option<P2>,
    #[serde(default)]
    sketch: Option<Vec<u32>>,
    #[serde(default)]
    depth: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    depth_from: Option<Option<LocalDepthInput>>,
}

impl LocalSectionEdit {
    /// Whether it draws the boundary again.
    fn redraws(&self) -> bool {
        self.boundary.is_some() || self.sketch_at.is_some() || self.sketch.is_some()
    }
}

/// A section's letter dragged on its parent's cutting line (mitcad#3466):
/// which (`end`: 0 the one at the line's start, 1 at its end) and by how
/// much on the sheet (`by`, mm).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LetterMove {
    end: usize,
    by: P2,
}

/// A section's arrow moved along its end leg (mitcad#3954): which (`end`:
/// 0 the one at the line's start, 1 at its end) and how far (`by`, sheet
/// mm, away from the view positive).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ArrowMove {
    end: usize,
    by: f64,
}

/// `edit_drawing_view`: what is given changes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditViewCommand {
    drawing: String,
    view: u32,
    /// Its anchor's new place on the sheet.
    #[serde(default)]
    place: Option<P2>,
    /// Moved by this on the sheet (a drag).
    #[serde(default, rename = "move")]
    shift: Option<P2>,
    /// `"1:2"`, `"2:1"`, a number, or `"parent"` for its parent's (a base
    /// view's: one that fits the sheet, as `"fit"`).
    #[serde(default)]
    scale: Option<Value>,
    #[serde(default)]
    style: Option<ViewStyle>,
    /// `""` for the default.
    #[serde(default)]
    label: Option<String>,
    /// Where its label goes from under the middle of its box, sheet mm
    /// (mitcad#1909); `[0, 0]` puts it back.
    #[serde(default)]
    label_offset: Option<P2>,
    /// Its label moved by this on the sheet (a drag, mitcad#1909).
    #[serde(default)]
    label_move: Option<P2>,
    /// A section's letter on its parent's cutting line moved on the sheet
    /// (a drag, mitcad#3466), the other letter staying.
    #[serde(default)]
    letter_move: Option<LetterMove>,
    /// A section's letter put back behind its arrow (Reset Label
    /// Position, mitcad#3466): 0 the one at the line's start, 1 at its end.
    #[serde(default)]
    letter_reset: Option<usize>,
    /// A section's arrow moved along its end leg, its letter following
    /// (mitcad#3954); the cut stays as it is.
    #[serde(default)]
    arrow_move: Option<ArrowMove>,
    /// A section's arrow put back to its place (mitcad#3954): 0 the one at
    /// the line's start, 1 at its end.
    #[serde(default)]
    arrow_reset: Option<usize>,
    /// A section's cutting line drawn again on its parent (mitcad#3954):
    /// its two ends, sheet points; the section is then straight. It keeps
    /// looking the way it looked, its letters and arrows as they were.
    #[serde(default)]
    line: Option<[P2; 2]>,
    /// Or its corners, sheet points, of the kind `cut` says (the section's
    /// own when left out, else `offset`).
    #[serde(default)]
    path: Option<Vec<P2>>,
    #[serde(default)]
    cut: Option<SectionPathKind>,
    #[serde(default)]
    direction: Option<Value>,
    #[serde(default)]
    subject: Option<Subject>,
    #[serde(default)]
    side: Option<Side>,
    #[serde(default)]
    letter: Option<String>,
    #[serde(default)]
    hatch: Option<bool>,
    /// A section (or an auxiliary view, mitcad#5184) seen the other way.
    #[serde(default)]
    flip: bool,
    /// A section limited to its line, or of the whole plane (mitcad#2479).
    #[serde(default)]
    bounded: Option<bool>,
    /// A section view or a cross-section (mitcad#3892).
    #[serde(default)]
    section_type: Option<SectionType>,
    /// A cross-section removed or revolved onto its line (mitcad#3892).
    #[serde(default)]
    placement: Option<SectionPlacement>,
    /// A section view's depth behind the cut (mitcad#6983): model
    /// millimetres, or where its depth line was dragged to on its parent;
    /// null shows everything behind the cut again.
    #[serde(default, deserialize_with = "given_depth")]
    depth: Option<Option<SectionDepthInput>>,
    /// A detail's circle: its centre and radius on the sheet.
    #[serde(default)]
    center: Option<P2>,
    #[serde(default)]
    radius: Option<f64>,
    /// The breaks, all of them (an empty list removes them).
    #[serde(default)]
    breaks: Option<Vec<BreakInput>>,
    #[serde(default)]
    add_break: Option<BreakInput>,
    /// Its local sections, all of them (mitcad#3519; an empty list
    /// removes them).
    #[serde(default)]
    local_sections: Option<Vec<LocalSectionInput>>,
    /// A local section cut in it (mitcad#3519).
    #[serde(default)]
    add_local_section: Option<LocalSectionInput>,
    /// A local section's new depth, by its index among the view's.
    #[serde(default)]
    local_section_depth: Option<LocalSectionDepth>,
    /// A local section taken out, by its index among the view's.
    #[serde(default)]
    remove_local_section: Option<usize>,
    /// A local section changed in place (mitcad#3854): its boundary drawn
    /// again, its depth value or its depth reference.
    #[serde(default)]
    edit_local_section: Option<LocalSectionEdit>,
    #[serde(default)]
    aligned: Option<bool>,
    #[serde(default)]
    center_marks: Option<bool>,
    #[serde(default)]
    retrieved_dimensions: Option<bool>,
    #[serde(default)]
    model_annotations: Option<bool>,
    /// How far it is turned on the sheet, degrees counter-clockwise
    /// (mitcad#729).
    #[serde(default)]
    rotation: Option<f64>,
    /// A base view's explode view by name (mitcad#2113); `""` shows the
    /// design assembled. Another one shows every step done.
    #[serde(default)]
    explode: Option<String>,
    /// One step of it alone (mitcad#7285), by its number in the assembly
    /// instructions; 0 shows every step done.
    #[serde(default)]
    explode_step: Option<usize>,
    /// A Flat Pattern view's bend notes on or off (mitcad#2280).
    #[serde(default)]
    bend_notes: Option<bool>,
    /// A Flat Pattern view's Flip (mitcad#4696): seen from the other side
    /// of the body's Seen From, or following it again.
    #[serde(default)]
    flipped: Option<bool>,
    /// Hidden on the sheet, or shown again (mitcad#2620).
    #[serde(default)]
    hidden: Option<bool>,
    /// Warn When View Is Out of Date (mitcad#3649), of a base view placed
    /// with the whole component.
    #[serde(default)]
    warn_out_of_date: Option<bool>,
    /// A base view's frame (mitcad#3661): `component` (a view of one
    /// occurrence) or `assembly`.
    #[serde(default)]
    frame: Option<ViewFrame>,
    /// A base view's direction from the 3D view's camera, in the design's
    /// coordinates (Current View, mitcad#3661).
    #[serde(default)]
    camera: Option<Camera>,
    /// Inherit Break on or off (mitcad#4712), of a projected view in line
    /// with its parent. On, its own breaks across the shared axis give way
    /// to the parent's; off, the parent's it took stay as its own, so that
    /// it looks as it did until they are edited or removed.
    #[serde(default)]
    inherit_breaks: Option<bool>,
    /// One of its own breaks edited in place (mitcad#4712).
    #[serde(default)]
    edit_break: Option<BreakEdit>,
    /// Its threads drawn by convention, or as their edges show them
    /// (mitcad#4690: Thread Symbols); its own only.
    #[serde(default)]
    thread_symbols: Option<bool>,
    /// Show Zone in Label (mitcad#6959), of a section or a detail view: its
    /// label also names the sheet and the zone of its line or circle.
    #[serde(default)]
    show_zone: Option<bool>,
    /// The bodies and occurrences it alone hides, all of them (mitcad#6258;
    /// an empty list shows them all again).
    #[serde(default)]
    hidden_placements: Option<Vec<HiddenPlacement>>,
    /// Bodies and occurrences hidden in it, or in the views `in_views` says.
    #[serde(default)]
    hide_placements: Option<Vec<HiddenPlacement>>,
    /// Hidden bodies and occurrences shown again, an occurrence with what is
    /// hidden within it.
    #[serde(default)]
    show_placements: Option<Vec<HiddenPlacement>>,
    /// The views `hide_placements` and `show_placements` change: this one
    /// (left out), every view of the drawing that draws what is named, on
    /// all its sheets, or all of them but this one.
    #[serde(default)]
    in_views: Option<drawing_hidden_bodies::InViews>,
}

/// One of a view's own breaks edited in place by its index among them
/// (mitcad#4712): where its band starts and ends, view millimetres along
/// its direction (the model's millimetres from the component's origin as
/// the view sees it, which a view in line with it shares), and its gap,
/// paper millimetres; what is left out stays.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BreakEdit {
    index: usize,
    #[serde(default)]
    from: Option<f64>,
    #[serde(default)]
    to: Option<f64>,
    #[serde(default)]
    gap: Option<f64>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum DrawingCommand {
        "add_drawing" => AddDrawing(Box<AddDrawingCommand>),
        "edit_drawing" => EditDrawing(Box<EditDrawingCommand>),
        "delete_drawing" => DeleteDrawing {
            drawing: String,
        },
        "add_drawing_sheet" => AddSheet(Box<SheetCommand>),
        "edit_drawing_sheet" => EditSheet(Box<SheetCommand>),
        "delete_drawing_sheet" => DeleteSheet {
            drawing: String,
            sheet: usize,
        },
        "add_drawing_view" => AddView(Box<AddViewCommand>),
        "edit_drawing_view" => EditView(Box<EditViewCommand>),
        "delete_drawing_view" => DeleteView {
            drawing: String,
            view: u32,
        },
        // Annotations on views and text notes (mitcad#707 phase 2,
        // `drawing_annotations.rs`).
        "add_drawing_annotation" => AddAnnotation(Box<AddAnnotationCommand>),
        "edit_drawing_annotation" => EditAnnotation(Box<EditAnnotationCommand>),
        "delete_drawing_annotation" => DeleteAnnotation {
            drawing: String,
            #[serde(default)]
            annotation: Option<u32>,
            #[serde(default)]
            annotations: Option<Vec<u32>>,
        },
        // Revisions and templates (mitcad#707 phase 4,
        // `drawing_templates.rs`).
        "add_drawing_revision" => AddRevision(Box<RevisionCommand>),
        "edit_drawing_revision" => EditRevision(Box<RevisionCommand>),
        "delete_drawing_revision" => DeleteRevision {
            drawing: String,
            revision: String,
        },
        "save_drawing_template" => SaveTemplate(Box<SaveTemplateCommand>),
        // The model's items in views, and kept as the drawing's own
        // (mitcad#1406, `drawing_annotations.rs`).
        "drawing_model_items" => ModelItems(Box<ModelItemsCommand>),
        "keep_drawing_model_items" => KeepModelItems(Box<KeepModelItemsCommand>),
        // Line styles in views (mitcad#1546, `drawing_lines.rs`).
        "edit_drawing_line" => EditLine(Box<super::drawing_lines::EditLineCommand>),
        // A sheet's title block edited on the sheet (mitcad#1625,
        // `drawing_templates.rs`).
        "edit_drawing_title_block" => EditTitleBlock(Box<TitleBlockCommand>),
        // Weld symbols proposed from BUILD's joints (mitcad#2350,
        // `drawing_welds.rs`).
        "propose_drawing_welds" => ProposeWelds(Box<super::drawing_welds::ProposeWeldsCommand>),
        // Section hatching per body (mitcad#3135, `drawing_hatches.rs`).
        "edit_drawing_hatch" => EditHatch(Box<super::drawing_hatches::EditHatchCommand>),
        // A sheet moved to another place in its drawing, as its tab is
        // dragged (mitcad#3187).
        "move_drawing_sheet" => MoveSheet {
            drawing: String,
            sheet: usize,
            to: usize,
        },
        // The default sheet names numbered again in the sheets' order
        // (mitcad#3650).
        "renumber_drawing_sheets" => RenumberSheets {
            drawing: String,
        },
        // A sheet duplicated after itself with everything on it, and a
        // group of a sheet's items pasted as `copy_drawing_items` gave them
        // (mitcad#3651).
        "duplicate_drawing_sheet" => DuplicateSheet {
            drawing: String,
            sheet: usize,
        },
        "paste_drawing_items" => PasteItems(Box<PasteItemsCommand>),
        // A view of a linked design's drawing placed on a sheet
        // (mitcad#3661, `drawing_linked.rs`).
        "add_linked_drawing_view" => AddLinkedView(Box<AddLinkedViewCommand>),
        // A template made from a drawing of one, checked or saved to a
        // library (mitcad#3855, `drawing_templates.rs`).
        "import_drawing_template" => ImportTemplate(Box<super::drawing_templates::ImportTemplateCommand>),
        // Hidden and tangent edges per body in a view (mitcad#5158,
        // `drawing_body_edges.rs`).
        "edit_drawing_body_edges" => EditBodyEdges(Box<super::drawing_body_edges::EditBodyEdgesCommand>),
        // Tables' formats kept in a sheet's template (mitcad#5676,
        // `drawing_table_formats.rs`).
        "save_drawing_table_format" => SaveTableFormat(Box<super::drawing_table_formats::TableFormatCommand>),
        "apply_drawing_table_format" => ApplyTableFormat(Box<super::drawing_table_formats::TableFormatCommand>),
        // Parametric sketches under a view (mitcad#5811,
        // `drawing_sketches.rs`).
        "add_drawing_sketch" => AddSketch(Box<super::drawing_sketches::AddSketchCommand>),
        "edit_drawing_sketch" => EditSketch(Box<super::drawing_sketches::EditSketchCommand>),
        "delete_drawing_sketch" => DeleteSketch(Box<super::drawing_sketches::DeleteSketchCommand>),
        // Lines and automatic centre marks hidden in views (mitcad#5933,
        // `drawing_lines.rs`).
        "show_drawing_lines" => ShowLines(Box<super::drawing_lines::ViewOnlyCommand>),
        "hide_drawing_center_mark" => HideCenterMark(Box<super::drawing_lines::HideCenterMarkCommand>),
        "show_drawing_center_marks" => ShowCenterMarks(Box<super::drawing_lines::ViewOnlyCommand>),
        // Inspection balloons, fiducials and inspection tables
        // (mitcad#6963, `drawing_annotations/inspection.rs`).
        "add_inspection_balloons" => AddInspectionBalloons(Box<super::drawing_annotations::AddInspectionBalloonsCommand>),
        "renumber_inspection_balloons" => RenumberInspectionBalloons {
            drawing: String,
        },
        "add_fiducial" => AddFiducial(Box<super::drawing_annotations::AddFiducialCommand>),
        "add_inspection_table" => AddInspectionTable(Box<super::drawing_annotations::AddInspectionTableCommand>),
        // A projected view made a base view, or a base view a projected view
        // of another (mitcad#6966, `drawing_convert_view.rs`).
        "convert_drawing_view" => ConvertView(super::drawing_convert_view::ConvertViewCommand),
        // Views moved to another sheet of their drawing (mitcad#6961,
        // `drawing_move_views.rs`).
        "move_drawing_views" => MoveViews(Box<super::drawing_move_views::MoveViewsCommand>),
    }
}

/// `paste_drawing_items` (mitcad#3651): the `items` of a
/// `copy_drawing_items` answer pasted onto a sheet of the same drawing,
/// another drawing or another design's drawing (mitcad#3893, `from` and
/// `other_design`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PasteItemsCommand {
    drawing: String,
    sheet: usize,
    items: SheetItems,
    /// Where the group's anchor goes on the sheet (mm).
    #[serde(default)]
    at: Option<P2>,
    /// Instead of `at`: how far the group moves from where it was (mm).
    #[serde(default)]
    offset: Option<P2>,
    /// The drawing the items were copied from (mitcad#3893), as the copy
    /// answer's `drawing`; left out, this one.
    #[serde(default)]
    from: Option<String>,
    /// Whether they were copied from another design (mitcad#3893): then
    /// only what does not refer to the model is pasted.
    #[serde(default)]
    other_design: bool,
}

/// The `copy_drawing_items` query (mitcad#3651): a sheet's views (whole)
/// and annotations, text notes and drawn items, as `paste_drawing_items`
/// takes them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CopyItemsQuery {
    drawing: String,
    sheet: usize,
    #[serde(default)]
    views: Vec<u32>,
    #[serde(default)]
    annotations: Vec<u32>,
}

/// The answer of `copy_drawing_items`: the drawing, the sheet and the
/// items.
pub(super) fn copy_items_json<K: Kernel>(
    doc: &Document<K>,
    query: &CopyItemsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    if drawing.cut_sheet.is_some() {
        return Err(ApiError(format!(
            "{} is a cut sheet: its components are not copied as drawing items",
            drawing.name
        )));
    }
    let items = drawing
        .sheet_items(query.sheet, &query.views, &query.annotations)
        .map_err(ApiError)?;
    Ok(json!({"drawing": drawing.uid, "sheet": query.sheet, "items": items}))
}

/// The `drawing` query: a drawing with each sheet's views; the one sheet
/// asked for (the first by default) drawn, with its items unless
/// `geometry` is false. `title`: the design's name, for the root's
/// drawings without a title of their own. `cached` (mitcad#1997): drawn
/// only from what the projection cache holds; a sheet with a view the
/// kernel would have to project (or shade) is not drawn and says so
/// (`uncached`), so that the application draws it in a job of its own.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DrawingQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    #[serde(default = "yes")]
    geometry: bool,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    cached: bool,
    /// A cut sheet's cutting paths drawn over its parts (mitcad#2553).
    #[serde(default)]
    cutting_paths: bool,
    /// The shaded views the asker holds (mitcad#4558): each group's id
    /// with the `shade_key` of the shaded areas it keeps of it. Given (an
    /// empty object too), each group that starts with shaded areas says
    /// their `shade_key` and `shade_count`, and a group whose areas have
    /// the key held comes without them (`shades_kept`).
    #[serde(default)]
    known_shading: Option<BTreeMap<String, String>>,
    /// With `cached` (mitcad#4558): a sheet that would send more shaded
    /// areas than this (those not held, `known_shading`) is not drawn
    /// (`uncached`, with their number in `shaded_areas`), so that the
    /// application draws it in a job of its own.
    #[serde(default)]
    shade_limit: Option<usize>,
    /// The asker draws the drafting content itself (mitcad#4737, the
    /// `drafting_view` query): a model space viewport's group comes without
    /// its lines (`drafting`: true), so that an edit of the model space
    /// leaves the sheet's answer as it was.
    #[serde(default)]
    drafting_drawn: bool,
}

fn yes() -> bool {
    true
}

/// The side of the box a view that cannot be drawn keeps on its sheet, mm.
pub(super) const BROKEN_BOX: f64 = 30.0;

/// Why a linked drawing view takes no views or annotations here
/// (mitcad#3661).
pub(super) const LINKED_IS_ITS_DRAWINGS: &str = "a view of a linked design's drawing takes its views and \
                                      annotations in its own drawing: open it with Edit in Source \
                                      Drawing";

/// Why a view other than one of a single occurrence cannot be oriented in
/// its component (mitcad#3661).
const ORIENT_IN_COMPONENT: &str = "a view is oriented in its component only when it shows one \
                                   occurrence: choose the occurrence to show, or orient it in \
                                   the assembly";

/// A body where a drawing's view shows it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shown {
    pub(super) body: BodyUid,
    pub(super) name: String,
    /// From the body's component into the drawing's.
    pub(super) transform: Transform,
    /// The occurrences from the drawing's component down to the body's
    /// (empty: drawn where it is).
    pub(super) path: Vec<OccurrenceUid>,
    /// Its Flat Pattern's developed blank in place of the body
    /// (mitcad#2280, [`Subject::FlatPattern`]): what the view projects,
    /// and what its picks, holes and lines are of.
    pub(super) flat: bool,
    /// Its Flat Pattern seen from the other side of the body's Seen From
    /// (mitcad#4696, the view's Flip); only with `flat`.
    pub(super) flipped: bool,
}

impl Shown {
    /// Into its occurrence's own coordinates, for a view oriented in it
    /// (mitcad#3661): `back` the inverse of the occurrence's placement. The
    /// one body of a Flat Pattern view lies in its own component's
    /// (mitcad#7661), as [`DrawingFlatOps::flat_shown`] has it for the
    /// view's direction.
    fn turn_back(&mut self, back: &Transform) {
        self.transform = if self.flat {
            Transform::IDENTITY
        } else {
            back.after(&self.transform)
        };
    }
}

/// A body of the subject of a view that alone hides some of them
/// (mitcad#6258).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ListedBody {
    pub(super) shown: Shown,
    /// The view hides it: not projected.
    pub(super) hidden: bool,
    /// A section of the view leaves it whole.
    pub(super) uncut: bool,
}

/// A body placed under a drawing's component.
struct Placement {
    /// The occurrences from the drawing's component down to the body's.
    path: Vec<OccurrenceUid>,
    body: BodyUid,
    name: String,
    transform: Transform,
}

/// A view worked out: as it is placed, and the bodies it shows (indices
/// into [`Evaluated::shown`]); every body of its subject when it alone
/// hides some ([`Evaluated::view_listed`]).
type Worked = (PlacedView, Vec<usize>, Vec<ListedBody>);

/// A sheet's views worked out.
pub(super) struct Evaluated {
    pub(super) views: Vec<PlacedView>,
    /// The index in `views` of each view drawn.
    pub(super) index_of: BTreeMap<u32, usize>,
    /// Why a view is not drawn.
    pub(super) errors: BTreeMap<u32, String>,
    /// The bodies its views show, each once, in the order they come.
    pub(super) shown: Vec<Shown>,
    /// The bodies each view drawn shows (indices into `shown`).
    pub(super) view_shown: BTreeMap<u32, Vec<usize>>,
    /// Every body of the subject, in its order, of each view that alone
    /// hides some of them (mitcad#6258): what its Bill of Materials counts
    /// and its annotations hold on to.
    pub(super) view_listed: BTreeMap<u32, Vec<ListedBody>>,
    /// The chosen bodies and occurrences of each view that are gone
    /// (`the body F9.b0 is gone`, mitcad#1293): the view's warnings, and
    /// the sheet's.
    pub(super) missing: BTreeMap<u32, Vec<String>>,
    /// The views that see a thread their symbols draw (mitcad#4690), the
    /// ones whose Thread Symbols setting changes what they draw.
    pub(super) threaded: BTreeSet<u32>,
}

/// A sheet drawn.
pub(super) struct SheetDrawn {
    pub(super) composed: Composed,
    pub(super) evaluated: Evaluated,
    /// The annotations of its views and its text notes as the `drawing`
    /// query lists them.
    pub(super) annotations: Vec<Value>,
    /// Its title block's fields as drawn: each label with its text.
    pub(super) title_fields: Vec<Value>,
    /// The model's annotations its views brought in (mitcad#1406), each
    /// once, with the view that draws it.
    pub(super) model_items: Vec<Value>,
    /// Each section view's two letters on its parent's cutting line
    /// (mitcad#3466): their anchors on the sheet, the line's start's
    /// first.
    pub(super) letters: BTreeMap<u32, [P2; 2]>,
    /// Each detail view's letter beside its circle on its parent
    /// (mitcad#4635): its anchor on the sheet.
    pub(super) detail_letters: BTreeMap<u32, P2>,
    /// Each section view's line on its parent as a drag edits it
    /// (mitcad#3954): its cut's corners and its arrows' ends on the sheet.
    pub(super) handles: BTreeMap<u32, compose::SectionHandles>,
    /// Each auxiliary view's viewing arrow on its parent (mitcad#5184):
    /// its tip, its way out along it and its letter's anchor on the sheet.
    pub(super) view_arrows: BTreeMap<u32, compose::ViewArrowPlace>,
    /// The zone each section or detail view with Show Zone in Label names
    /// (mitcad#6959), `A2`: its line's or its circle's, on its parent's
    /// sheet.
    pub(super) zones: BTreeMap<u32, String>,
    /// Each linked drawing view shown (mitcad#3661) drawn in its design,
    /// or why it cannot be.
    pub(super) linked: BTreeMap<u32, Result<Arc<LinkedDrawn>, String>>,
}

/// A scale a command asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ScaleInput {
    /// After its parent (`"parent"` or null).
    Parent,
    /// One of ISO 5455's that fits the sheet (`"fit"`, a base view's).
    Fit,
    /// The sheet's (`"sheet"`, mitcad#6965): its title-scale view's,
    /// changing with it.
    Sheet,
    Given(f64),
}

/// The architectural notation of a scale a command gives as one
/// (mitcad#5022), as the drawing writes it: `5/8" = 1'-0"`.
pub(super) fn scale_notation_of(value: &Value) -> Option<String> {
    value
        .as_str()
        .and_then(mitcad_model_drawing::parse_architectural_scale)
        .map(|(_, text)| text)
}

/// A scale in a command: `"1:2"`, `"2:1"`, an architectural scale
/// (`"3/4\" = 1'"`, mitcad#5022) or a number; `"parent"` or null for the
/// parent's; `"sheet"` for the sheet's (mitcad#6965); `"fit"` for one that
/// fits the sheet.
pub(super) fn scale_value(value: &Value) -> Result<ScaleInput, ApiError> {
    let scale = match value {
        Value::Null => return Ok(ScaleInput::Parent),
        Value::String(s) if s == "parent" => return Ok(ScaleInput::Parent),
        Value::String(s) if s == "fit" => return Ok(ScaleInput::Fit),
        Value::String(s) if s == "sheet" => return Ok(ScaleInput::Sheet),
        Value::String(s) => parse_scale(s),
        Value::Number(n) => n.as_f64(),
        _ => None,
    };
    match scale {
        Some(s) if s.is_finite() && s > 0.0 => Ok(ScaleInput::Given(s)),
        _ => Err(ApiError(format!(
            "a scale is \"1:2\", \"2:1\", an architectural scale such as 3/4\" = 1', a positive \
             number, \"parent\", \"sheet\" or \"fit\", not {value}"
        ))),
    }
}

/// A base view's direction in a command.
fn direction_value(value: &Value) -> Result<ViewDirection, ApiError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Looking {
        toward_eye: [f64; 3],
        up: [f64; 3],
    }
    if let Ok(looking) = serde_json::from_value::<Looking>(value.clone()) {
        return ViewDirection::looking(looking.toward_eye, looking.up).ok_or_else(|| {
            ApiError("a view's direction and its up direction must not be parallel".to_owned())
        });
    }
    serde_json::from_value(value.clone()).map_err(|e| ApiError(format!("invalid direction: {e}")))
}

/// Whether a view looks along an axis of its component's coordinates (an
/// orthographic view) rather than from an angle.
pub(super) fn along_an_axis(spec: &ViewSpec) -> bool {
    spec.toward_eye.iter().any(|v| (v.abs() - 1.0).abs() < 1e-9)
}

/// Whether the occurrences of a path lead down from a component.
/// Whether an edit changed nothing of a drawing but the subject of its
/// view `id` on sheet `si`.
fn only_subject(old: &Drawing, changed: &Drawing, si: usize, id: u32) -> bool {
    let mut probe = old.clone();
    let subject = changed.sheets[si]
        .view(id)
        .map(|v| (v.subject.clone(), v.scope.clone()));
    if let (Some(i), Some((subject, scope))) = (probe.sheets[si].view_index(id), subject) {
        probe.sheets[si].views[i].subject = subject;
        // What it stands for goes with it (mitcad#3649).
        probe.sheets[si].views[i].scope = scope;
    }
    probe.link_sheets();
    probe == *changed
}

pub(super) fn path_from(
    assembly: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
) -> bool {
    let mut at = component;
    for o in path {
        match assembly.occurrence(*o) {
            Some(occurrence) if occurrence.parent == at => at = occurrence.component,
            _ => return false,
        }
    }
    true
}

/// Whether `MITCAD_DRAWING_TRACE` asks for the drawings' trace (mitcad#962):
/// `drawing-trace:` lines on standard error, as the kernel prints one per
/// projected view, about the kernel's projections (the bodies placed, the
/// kernel's milliseconds), each sheet's views worked out (how many were
/// projected and how many taken from the projection cache) and the phases
/// of drawing a sheet and adding a view.
pub(super) fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MITCAD_DRAWING_TRACE").is_some())
}

/// Whether the trace asks for each view's lines too (`MITCAD_DRAWING_TRACE`
/// naming `strokes`, mitcad#2539): one `drawing-trace: stroke` line per
/// line as the kernel projected it (`kernel`), as the view shows it after
/// its threads, detail circle and breaks (`shown`) and as the sheet draws
/// it at the view's scale, its details smaller than the pen simplified
/// (`sheet`), each in the view's millimetres, so that a line missing on
/// the sheet is traced to where it was lost.
fn tracing_strokes() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("MITCAD_DRAWING_TRACE").is_ok_and(|v| v.contains("strokes")))
}

/// Whether the trace asks for the lines each sheet draws
/// (`MITCAD_DRAWING_TRACE` naming `drawn`, mitcad#6056): the `sheet` lines
/// of `strokes` alone, once for each view of a sheet drawn or exported, not
/// each time a command works its views out.
fn tracing_drawn() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("MITCAD_DRAWING_TRACE").is_ok_and(|v| v.contains("drawn")))
}

fn trace_strokes(view: u32, stage: &str, edges: &[mitcad_model::drawing::ViewEdge]) {
    use mitcad_model::drawing::{ViewCurve, ViewSpline};
    for edge in edges {
        let points: Vec<P2> = match &edge.curve {
            ViewCurve::Line(a, b) => vec![*a, *b],
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => (0..=16)
                .map(|k| {
                    let t = start + (end - start) * f64::from(k) / 16.0;
                    [center[0] + radius * t.cos(), center[1] + radius * t.sin()]
                })
                .collect(),
            ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                points.clone()
            }
        };
        let text: Vec<String> = points
            .iter()
            .map(|p| format!("{:.4},{:.4}", p[0], p[1]))
            .collect();
        // The curve's kind (mitcad#4653): a thread's convention takes a
        // straight line by its ends' radii, a curve by how it runs. Last on
        // the line, so readers of the fields before it are unchanged.
        let curve = match &edge.curve {
            ViewCurve::Line(..) => "line",
            ViewCurve::Arc { .. } => "arc",
            ViewCurve::Polyline(_) => "polyline",
            ViewCurve::Spline(_) => "spline",
        };
        eprintln!(
            "drawing-trace: stroke {stage} view={view} seen={} kind={:?} source={} \
             points={} curve={curve}",
            u8::from(edge.visible),
            edge.kind,
            edge.source.map_or(-1, |s| s as i64),
            text.join(";")
        );
    }
}

thread_local! {
    /// The kernel's projections made on this thread and their
    /// milliseconds, for the trace's line per sheet.
    static PROJECTIONS: std::cell::Cell<(u64, f64)> = const { std::cell::Cell::new((0, 0.0)) };
    /// The views' projections a drawing command or the `drawing` query
    /// asked for on this thread ([`noting`], mitcad#1033); none while
    /// nothing collects them.
    static NOTES: std::cell::RefCell<Option<Vec<ProjectionNote>>> =
        const { std::cell::RefCell::new(None) };
    /// While the `drawing` query draws only from the cache ([`from_cache`],
    /// mitcad#1997): whether a view would have needed the kernel; none
    /// while the kernel may be asked.
    static CACHE_ONLY: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// What a view's projection or shading says while the `drawing` query
/// draws only from the cache and the cache does not have it (mitcad#1997).
pub(super) const NOT_CACHED: &str = "not projected yet";

/// Runs `work` without asking the kernel for projections or shadings that
/// the cache does not hold (mitcad#1997): those fail with [`NOT_CACHED`];
/// gives whether any did.
fn from_cache<T>(work: impl FnOnce() -> T) -> (T, bool) {
    let outer = CACHE_ONLY.with(|c| c.replace(Some(false)));
    let out = work();
    let missed = CACHE_ONLY.with(|c| c.replace(outer)).unwrap_or(false);
    (out, missed)
}

/// Whether a projection or shading the cache does not hold must not be
/// made now ([`from_cache`]); noted as missed when so.
pub(super) fn cache_only() -> bool {
    CACHE_ONLY.with(|c| match c.get() {
        Some(_) => {
            c.set(Some(true));
            true
        }
        None => false,
    })
}

/// A view's projection as a drawing command or the `drawing` query asked
/// for it (mitcad#1033): the view, how many bodies it shows, whether the
/// kernel projected them (its milliseconds) or the projection came from
/// the cache, and whether it was made from a triangulation (the quick
/// path or the polygonal style) instead of the exact edges. The
/// application writes one line of each to its log.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ProjectionNote {
    pub(super) view: u32,
    pub(super) bodies: usize,
    pub(super) ms: f64,
    pub(super) cached: bool,
    pub(super) polygonal: bool,
}

impl ProjectionNote {
    fn json(&self) -> Value {
        json!({
            "view": self.view,
            "bodies": self.bodies,
            "ms": (self.ms * 10.0).round() / 10.0,
            "cached": self.cached,
            "polygonal": self.polygonal,
        })
    }
}

/// Notes a view's projection while [`noting`] collects them: one per
/// view, projected when any of its projections ran the kernel (their
/// milliseconds added up), else from the cache.
fn note_projection(note: ProjectionNote) {
    NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let Some(notes) = notes.as_mut() else {
            return;
        };
        match notes.iter_mut().find(|n| n.view == note.view) {
            Some(n) => {
                n.bodies = note.bodies;
                n.polygonal = note.polygonal;
                if !note.cached {
                    if n.cached {
                        n.ms = 0.0;
                    }
                    n.cached = false;
                    n.ms += note.ms;
                }
            }
            None => notes.push(note),
        }
    });
}

/// Runs `work` and gives the views' projections it asked for
/// ([`ProjectionNote`]); a collection that was running goes on after it.
pub(super) fn noting<T>(work: impl FnOnce() -> T) -> (T, Vec<ProjectionNote>) {
    let outer = NOTES.with(|notes| notes.borrow_mut().replace(Vec::new()));
    let out = work();
    let notes = NOTES.with(|notes| std::mem::replace(&mut *notes.borrow_mut(), outer));
    (out, notes.unwrap_or_default())
}

/// An answer with the views' projections its work asked for
/// (`projections`, mitcad#1033), when there are any.
pub(super) fn with_projections(mut answer: Value, notes: &[ProjectionNote]) -> Value {
    if !notes.is_empty()
        && let Some(object) = answer.as_object_mut()
    {
        object.insert(
            "projections".to_owned(),
            Value::Array(notes.iter().map(ProjectionNote::json).collect()),
        );
    }
    answer
}

/// The phases of one step for the trace, printed when it ends.
pub(super) struct Phases {
    what: Option<String>,
    start: std::time::Instant,
    last: std::time::Instant,
    line: String,
}

impl Phases {
    pub(super) fn new(what: impl FnOnce() -> String) -> Self {
        let now = std::time::Instant::now();
        Self {
            what: tracing().then(what),
            start: now,
            last: now,
            line: String::new(),
        }
    }

    pub(super) fn mark(&mut self, phase: &str) {
        if self.what.is_some() {
            let now = std::time::Instant::now();
            let ms = (now - self.last).as_secs_f64() * 1e3;
            self.line.push_str(&format!(" {phase}={ms:.1}"));
            self.last = now;
        }
    }
}

impl Drop for Phases {
    fn drop(&mut self) {
        if let Some(what) = &self.what {
            let ms = self.start.elapsed().as_secs_f64() * 1e3;
            eprintln!("drawing-trace: {what} total={ms:.1} ms{}", self.line);
        }
    }
}

/// The cache key of a view's projection or shading.
pub(super) fn view_key(tag: &str, shown: &[(BodyUid, u128, Transform)], spec: &ViewSpec) -> u128 {
    let mut fp = Fingerprint::new(tag);
    for v in spec.toward_eye.iter().chain(&spec.x_axis) {
        fp.f64(*v);
    }
    fp.bool(spec.hidden)
        .bool(spec.smooth)
        .bool(spec.exact)
        .bool(spec.quick)
        .f64(spec.deflection);
    fp.option(spec.section.as_ref(), |fp, plane| {
        for v in plane.origin.iter().chain(&plane.normal) {
            fp.f64(*v);
        }
        // A section limited to its line (mitcad#2479); nothing for one of
        // the whole plane, whose key stays as it was.
        if let Some(bound) = &plane.bound {
            fp.str("bound");
            for v in bound.along.iter().chain(&[bound.from, bound.to]) {
                fp.f64(*v);
            }
        }
        // A cross-section (mitcad#3892); nothing for a section view,
        // whose key stays as it was.
        if plane.cross_section {
            fp.str("cross-section");
        }
        // Its Section Depth (mitcad#6983); nothing without one, whose key
        // stays as it was.
        if let Some(depth) = plane.depth {
            fp.str("depth").f64(depth);
        }
    });
    // A cutting line of more than one leg (mitcad#3954); nothing for a
    // straight one, whose key stays as it was.
    match &spec.section_path {
        Some(CutPath::Offset { along, legs }) => {
            fp.str("offset");
            for v in along {
                fp.f64(*v);
            }
            for leg in legs {
                fp.f64(leg.depth).f64(leg.from).f64(leg.to);
            }
        }
        Some(CutPath::Aligned(a)) => {
            fp.str("aligned");
            for v in &a.axis {
                fp.f64(*v);
            }
            for leg in &a.legs {
                for v in leg
                    .start
                    .iter()
                    .chain(&leg.along)
                    .chain(&leg.normal)
                    .chain(&[leg.from, leg.to])
                {
                    fp.f64(*v);
                }
            }
        }
        None => {}
    }
    // The bodies a section leaves whole (mitcad#3135); nothing when it
    // cuts them all, whose key stays as it was.
    if !spec.uncut.is_empty() {
        fp.str("uncut").u64(spec.uncut.len() as u64);
        for i in &spec.uncut {
            fp.u64(*i as u64);
        }
    }
    // Its local sections (mitcad#3519); nothing without them, whose key
    // stays as it was.
    if !spec.local.is_empty() {
        fp.str("local").u64(spec.local.len() as u64);
        for local in &spec.local {
            fp.f64(local.depth).u64(local.boundary.len() as u64);
            for p in &local.boundary {
                fp.f64(p[0]).f64(p[1]);
            }
            // Its own sides (mitcad#3589); a straight one's key as before.
            if !local.sides.is_empty() {
                fp.str("sides")
                    .str(&serde_json::to_string(&local.sides).unwrap_or_default());
            }
            // Its plane set by a model reference (mitcad#3854); a key
            // without one as before.
            if let Some(level) = local.level {
                fp.str("level").f64(level);
            }
        }
    }
    fp.u64(shown.len() as u64);
    for (body, version, t) in shown {
        fp.str(&body.to_string()).u128(*version);
        for row in &t.linear {
            for v in row {
                fp.f64(*v);
            }
        }
        for v in &t.translation {
            fp.f64(*v);
        }
    }
    fp.finish()
}

/// The area of a sheet the views go in: inside the frame, above the title
/// block and its revision table's room (mitcad#722), under a revision table
/// in the frame's corner (mitcad#6259); a template without a
/// title block gives the whole frame, one without a frame too the whole
/// sheet within its margins (mitcad#2325): the views keep 4 mm off the
/// lines drawn, and only off them.
pub(super) fn view_area(sheet: &DrawingSheet) -> (P2, P2) {
    const GAP: f64 = 4.0;
    let (width, height) = sheet.dimensions();
    let Some(t) = &sheet.template else {
        let (min, max) = compose::frame(width, height);
        let bottom = compose::title_box(width, height).1[1];
        return ([min[0] + GAP, bottom + GAP], [max[0] - GAP, max[1] - GAP]);
    };
    let (min, max) = t.frame(width, height);
    let (bottom, top) = t.free_band(width, height);
    let gap = if t.show_frame { GAP } else { 0.0 };
    let bottom_gap = if t.show_title_block { GAP } else { gap };
    let top_gap = if t.corner_table(width, height).is_some() {
        GAP
    } else {
        gap
    };
    (
        [min[0] + gap, bottom + bottom_gap],
        [max[0] - gap, top - top_gap],
    )
}

/// A section's plane's origin and normal, its span along its line and its
/// path when it has more than one leg.
type SectionLine = (Vec3, Vec3, [f64; 2], Option<SectionPath>);

/// A section's depth as a command gives it (mitcad#6983): model
/// millimetres above 0, or the sheet point `to` on the parent its depth
/// line was dragged to, measured behind the plane of its cutting leg `leg`
/// (0 the first, and a straight line's only one).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum SectionDepthInput {
    Mm(f64),
    To { leg: usize, to: P2 },
}

/// A depth given (`Some`), given as null (`Some(None)`: none again) or left
/// out (`None`).
fn given_depth<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<SectionDepthInput>>, D::Error> {
    Option::<SectionDepthInput>::deserialize(d).map(Some)
}

/// Why a cross-section is given no depth (mitcad#6983).
const CROSS_SECTION_DEPTH: &str =
    "a cross-section shows nothing behind its plane: only a section view has a depth";

/// How far behind the plane of a section's cutting leg `leg` a point of its
/// parent (`p`, the coordinates of the parent's view `spec`) lies
/// (mitcad#6983): the section's plane for a straight line (`cut` None).
fn depth_behind_leg(
    spec: &ViewSpec,
    plane: (Vec3, Vec3),
    cut: Option<&CutPath>,
    leg: usize,
    p: P2,
) -> Result<f64, ApiError> {
    let (origin, normal) = plane;
    let found = match cut {
        None => (leg == 0).then_some((origin, normal, 0.0)),
        Some(CutPath::Offset { legs, .. }) => legs.get(leg).map(|l| (origin, normal, l.depth)),
        Some(CutPath::Aligned(cut)) => cut.legs.get(leg).map(|l| (l.start, l.normal, 0.0)),
    };
    let (at, normal, ahead) =
        found.ok_or_else(|| ApiError("the section line has no such leg".to_owned()))?;
    let (x, y) = (spec.x_axis, spec.y_axis());
    let point: Vec3 = std::array::from_fn(|k| p[0] * x[k] + p[1] * y[k] - at[k]);
    Ok(ahead - dot(point, normal))
}

/// A section along a cutting line of more than one leg clicked on its
/// parent (mitcad#3954): the sheet points `points` in the parent's view
/// (`spec`, `map`) squared to `kind` (an offset path along `along`, a
/// direction of the parent's view, when given), and its line.
fn section_path_of(
    spec: &ViewSpec,
    map: &ViewMap,
    kind: SectionPathKind,
    points: &[P2],
    along: Option<P2>,
    flip: bool,
) -> Result<SectionLine, ApiError> {
    use mitcad_model_drawing::section_path;
    let points: Vec<P2> = points.iter().map(|p| map.view_point(*p)).collect();
    let points = section_path::squared(kind, &points, along).map_err(ApiError)?;
    let (origin, normal, span, path) =
        section_path::plane_of(spec, kind, &points, flip).map_err(ApiError)?;
    Ok((origin, normal, span, Some(path)))
}

/// A view's map onto its sheet from its definition alone: with the breaks
/// it is drawn with, its own and those it takes from its parent
/// (mitcad#4712, [`DrawingSheet::breaks`]), so that the sheet, the print
/// and every export close the same bands.
pub(super) fn view_map(sheet: &DrawingSheet, view: &DrawingView) -> ViewMap {
    ViewMap {
        scale: sheet.scale(view.id),
        anchor: sheet.anchor(view.id),
        place: view.place,
        breaks: sheet
            .breaks(view.id)
            .iter()
            .map(|b| Band {
                axis: b.direction.axis(),
                from: b.from,
                to: b.to,
                gap: b.gap,
            })
            .collect(),
    }
}

/// How near a break's sides lie to a band of its parent's to be that band
/// (mitcad#4712), view mm.
const SAME_BAND: f64 = 1e-6;

/// Inherit Break asked of a view that cannot take its parent's breaks
/// (mitcad#4712).
const NO_INHERITED_BREAKS: &str = "only a projected view in line with its parent beside, above or \
                                   below it takes its parent's breaks";

/// A break of its own asked across the axis along which a view takes its
/// parent's, together with Inherit Break on (mitcad#4712).
const BREAKS_INHERITED: &str = "a view with Inherit Break on takes its breaks across this \
                                direction from its parent, not breaks of its own";

/// A break picked on the sheet as the view's band. Given without a gap,
/// one whose two sides are those of a band of its parent's (`parent`, the
/// parent's breaks as drawn) takes that band's gap (mitcad#4712), so that
/// the two views stay the same length.
fn break_of(
    map: &ViewMap,
    input: &BreakInput,
    parent: &[ViewBreak],
) -> Result<ViewBreak, ApiError> {
    let k = input.direction.axis();
    let a = map.view_point(input.from)[k];
    let b = map.view_point(input.to)[k];
    if !(a.is_finite() && b.is_finite()) || (a - b).abs() < 1e-9 {
        return Err(ApiError(
            "a break runs from one place to another".to_owned(),
        ));
    }
    let (from, to) = (a.min(b), a.max(b));
    let gap = input.gap.unwrap_or_else(|| {
        parent
            .iter()
            .find(|p| {
                p.direction == input.direction
                    && (p.from - from).abs() <= SAME_BAND
                    && (p.to - to).abs() <= SAME_BAND
            })
            .map_or(mitcad_model_drawing::def::BREAK_GAP, |p| p.gap)
    });
    Ok(ViewBreak {
        direction: input.direction,
        from,
        to,
        gap,
    })
}

/// A local section asked for by an index the view does not have.
const NO_SUCH_LOCAL_SECTION: &str = "the view has no such local section";

/// A local section drawn on the sheet as the view's (mitcad#3519): its
/// corners in the view's coordinates, checked.
/// Its shape (mitcad#3589): corners joined straight, in a freehand line or
/// a spline; or the loop of the view's drawn lines and arcs (`sketch`, in
/// the view's coordinates) through the one at `sketch_at`, linked to them
/// (mitcad#3614: its `sketch`, so that their later edits move it), or the
/// loop of the lines and arcs `input.sketch` names (an existing one given
/// again).
fn local_section_of(
    map: &ViewMap,
    sketch: &[SketchItem],
    input: &LocalSectionInput,
) -> Result<LocalSection, ApiError> {
    let sketched = input.sketch_at.is_some() || input.sketch.is_some();
    let shape = input.shape.unwrap_or(if sketched {
        BoundaryShape::Sketched
    } else {
        BoundaryShape::Straight
    });
    if shape == BoundaryShape::Sketched && !input.boundary.is_empty() {
        return Err(ApiError(
            "a sketched boundary takes its lines and arcs, not corners".to_owned(),
        ));
    }
    if shape != BoundaryShape::Sketched && sketched {
        return Err(ApiError(
            "a point on a drawn line or arc gives a sketched boundary only".to_owned(),
        ));
    }
    let join = SKETCH_JOIN / map.scale.max(1e-9);
    let local = match (shape, input.sketch_at, &input.sketch) {
        (BoundaryShape::Sketched, Some(_), Some(_)) => {
            return Err(ApiError(
                "a sketched boundary is picked on a line or arc drawn in the view, or given by \
                 its lines and arcs, not both"
                    .to_owned(),
            ));
        }
        (BoundaryShape::Sketched, Some(at), None) => {
            let reach = SKETCH_PICK / map.scale.max(1e-9);
            let found =
                sketched_loop_linked(sketch, map.view_point(at), reach, join).map_err(ApiError)?;
            LocalSection {
                boundary: Vec::new(),
                depth: input.depth,
                shape,
                sides: found.sides,
                sketch: found.items,
                depth_from: None,
            }
        }
        (BoundaryShape::Sketched, None, Some(ids)) => {
            let drawn = |id: &u32| {
                sketch.iter().any(|k| {
                    k.id() == *id && matches!(k, SketchItem::Line { .. } | SketchItem::Arc { .. })
                })
            };
            if ids.is_empty() || !ids.iter().all(drawn) {
                return Err(ApiError(
                    "a sketched boundary runs along lines and arcs drawn in its view".to_owned(),
                ));
            }
            if ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) {
                return Err(ApiError(
                    "a sketched boundary runs along each drawn line or arc once".to_owned(),
                ));
            }
            let found = linked_loop(sketch, ids, join)
                .map_err(|fault| ApiError(fault.words().to_owned()))?;
            if found.items.len() != ids.len() {
                return Err(ApiError(
                    "the lines and arcs given for a sketched boundary close it before the last \
                     one: give only those of one closed loop"
                        .to_owned(),
                ));
            }
            LocalSection {
                boundary: Vec::new(),
                depth: input.depth,
                shape,
                sides: found.sides,
                sketch: found.items,
                depth_from: None,
            }
        }
        (BoundaryShape::Sketched, None, None) => {
            return Err(ApiError(
                "a sketched boundary is picked on a line or arc drawn in the view".to_owned(),
            ));
        }
        _ => LocalSection {
            boundary: input.boundary.iter().map(|p| map.view_point(*p)).collect(),
            depth: input.depth,
            shape,
            sides: Vec::new(),
            sketch: Vec::new(),
            depth_from: None,
        },
    };
    local.check().map_err(ApiError)?;
    Ok(local)
}

/// The parent a new view names.
fn parent_view(sheet: &DrawingSheet, parent: Option<u32>) -> Result<&DrawingView, ApiError> {
    let parent = parent.ok_or_else(|| ApiError("the view needs a parent".to_owned()))?;
    sheet
        .view(parent)
        .ok_or_else(|| ApiError(format!("there is no view {parent} on the sheet")))
}

/// A view's frame: its x and y axes and the direction to the eye.
fn frame_of((e, x): (Vec3, Vec3)) -> [Vec3; 3] {
    [x, cross(e, x), e]
}

/// Whether two vectors are the same.
fn same_vector(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// A view's breaks carried over a quarter turn (`quarters` of 90 degrees
/// counter-clockwise) of its coordinates: a band along x becomes one
/// along y and the other way, mirrored where the axis turned over.
pub(crate) fn turned_breaks(breaks: &mut [ViewBreak], quarters: i64) {
    for b in breaks {
        let flip = |b: &mut ViewBreak| {
            (b.from, b.to) = (-b.to, -b.from);
        };
        match (quarters.rem_euclid(4), b.direction) {
            (1, BreakDirection::Horizontal) => b.direction = BreakDirection::Vertical,
            (1, BreakDirection::Vertical) => {
                b.direction = BreakDirection::Horizontal;
                flip(b);
            }
            (2, _) => flip(b),
            (3, BreakDirection::Horizontal) => {
                b.direction = BreakDirection::Vertical;
                flip(b);
            }
            (3, BreakDirection::Vertical) => b.direction = BreakDirection::Horizontal,
            _ => {}
        }
    }
}

/// Carries what views keep in their coordinates over a change of their
/// axes (mitcad#729: a view turned on the sheet, a base view's direction,
/// a projected view's side, a section looking the other way, the sheet's
/// projection method), parents first, so that the views from a view
/// changed and their annotations follow it:
///
/// - a view turned in its own plane (its eye the same): its annotations,
///   what is drawn in it, its breaks (by quarter turns only) and the
///   circles of its details turn with it;
/// - a view that looks along another direction: what is kept on it stays
///   where it is on it: a section drawn on it is turned with it, so that
///   its line stays where it was drawn (the section then cuts what the
///   view shows there now), a detail keeps its circle; annotations follow
///   their picks, and are broken where the view no longer sees them.
///
/// The views made from them on other sheets follow too (mitcad#6961); `si`
/// is the sheet changed.
fn follow_turns(before: &Drawing, after: &mut Drawing, si: usize) -> Result<(), ApiError> {
    if !after.has_views_apart() {
        for i in 0..after.sheets[si].views.len() {
            follow_turn(&before.sheets[si], &mut after.sheets[si], i)?;
        }
        return Ok(());
    }
    after.link_sheets();
    for id in after.parents_first() {
        let Some((k, view)) = after.find_view(id) else {
            continue;
        };
        let Some(was) = before.sheets.get(k) else {
            continue;
        };
        // One that looks as it did, on a view that does, is left alone, and
        // so its sheet shared.
        let now = &after.sheets[k];
        let as_it_was = |of: u32| match (was.axes(of), now.axes(of)) {
            (Ok(a), Ok(b)) => same_vector(a.0, b.0) && same_vector(a.1, b.1),
            _ => false,
        };
        if as_it_was(id) && view.kind.parent().is_none_or(as_it_was) {
            continue;
        }
        let Some(i) = now.view_index(id) else {
            continue;
        };
        if let Some(angle) = follow_turn(was, &mut after.sheets[k], i)? {
            // Its details on other sheets keep showing what they showed.
            for (other, sheet) in after.sheets.iter_mut().enumerate() {
                let enlarges = |v: &DrawingView| matches!(&v.kind, ViewKind::Detail { parent, .. } if *parent == id);
                if other == k || !sheet.views.iter().any(enlarges) {
                    continue;
                }
                for detail in &mut sheet.views {
                    if let ViewKind::Detail { parent, center, .. } = &mut detail.kind
                        && *parent == id
                    {
                        *center = turned(*center, Some(angle));
                    }
                }
            }
        }
        after.link_sheets();
    }
    Ok(())
}

/// [`follow_turns`] for the view at `i` of a sheet, its parents followed
/// already: how far it was turned in its own plane, degrees, when it was.
fn follow_turn(
    before: &DrawingSheet,
    after: &mut DrawingSheet,
    i: usize,
) -> Result<Option<f64>, ApiError> {
    let id = after.views[i].id;
    // A view the sheet did not have, or that could not be worked out.
    let Ok(old) = before.axes(id) else {
        return Ok(None);
    };
    // A section on a view that turned to another direction: its plane
    // turned with the view, its line where it is on it.
    if let ViewKind::Section {
        parent: Some(parent),
        ..
    } = after.views[i].kind
        && let (Ok(po), Ok(pn)) = (before.axes(parent), after.axes(parent))
        && !same_vector(po.0, pn.0)
    {
        let (from, to) = (frame_of(po), frame_of(pn));
        let carry = |v: Vec3| -> Vec3 {
            let c = [dot(v, from[0]), dot(v, from[1]), dot(v, from[2])];
            std::array::from_fn(|k| c[0] * to[0][k] + c[1] * to[1][k] + c[2] * to[2][k])
        };
        if let ViewKind::Section {
            origin,
            normal,
            path,
            ..
        } = &mut after.views[i].kind
        {
            *origin = carry(*origin);
            *normal = carry(*normal);
            // Its path's corners with it (mitcad#3954).
            if let Some(path) = path {
                for corner in &mut path.corners {
                    *corner = carry(*corner);
                }
            }
        }
    }
    // An auxiliary view of a view that turned to another direction
    // (mitcad#5184): its direction and its arrow's point turned with
    // the view, so that it still looks square to the line it was taken
    // from.
    if let ViewKind::Auxiliary { parent, .. } = after.views[i].kind
        && let (Ok(po), Ok(pn)) = (before.axes(parent), after.axes(parent))
        && !same_vector(po.0, pn.0)
    {
        let (from, to) = (frame_of(po), frame_of(pn));
        let carry = |v: Vec3| -> Vec3 {
            let c = [dot(v, from[0]), dot(v, from[1]), dot(v, from[2])];
            std::array::from_fn(|k| c[0] * to[0][k] + c[1] * to[1][k] + c[2] * to[2][k])
        };
        if let ViewKind::Auxiliary {
            origin, toward_eye, ..
        } = &mut after.views[i].kind
        {
            *origin = carry(*origin);
            *toward_eye = carry(*toward_eye);
        }
    }
    let Ok(new) = after.axes(id) else {
        return Ok(None);
    };
    if !same_vector(old.0, new.0) || same_vector(old.1, new.1) {
        return Ok(None);
    }
    // Turned in its own plane: what it shows turns `angle` degrees.
    let y = cross(old.0, old.1);
    let angle = (-dot(new.1, y)).atan2(dot(new.1, old.1)).to_degrees();
    let quarters = (angle / 90.0).round();
    let view = &mut after.views[i];
    if !view.breaks.is_empty() {
        if (angle - 90.0 * quarters).abs() > 1e-6 {
            return Err(ApiError(format!(
                "view {id} has breaks: it turns by quarter turns only while it has them \
                     (Remove Breaks first)"
            )));
        }
        turned_breaks(&mut view.breaks, quarters as i64);
    }
    for annotation in &mut view.annotations {
        turned_with_view(annotation, angle);
    }
    for item in &mut view.sketch {
        item.carried(&|p| turned(p, Some(angle)), angle.to_radians(), 1.0);
    }
    // Its parametric sketches turn with it as a whole (mitcad#5811):
    // their own coordinates, and so their Horizontal and Vertical,
    // stay as they were drawn.
    for sketch in &mut view.sketches {
        sketch.turn = (sketch.turn + angle).rem_euclid(360.0);
    }
    // Its local sections cut where they did (mitcad#3519).
    // Their sketched sides too, an arc's angles turned (mitcad#3589).
    for local in &mut view.local_sections {
        local.carried(&|p| turned(p, Some(angle)), angle.to_radians());
    }
    // Its details keep showing what they showed.
    for detail in &mut after.views {
        if let ViewKind::Detail { parent, center, .. } = &mut detail.kind
            && *parent == id
        {
            *center = turned(*center, Some(angle));
        }
    }
    // Its auxiliary views (mitcad#5184) turn about it with their
    // projection lines, which turn with it.
    let pivot = after.views[i].place;
    for aux in &mut after.views {
        if matches!(&aux.kind, ViewKind::Auxiliary { parent, .. } if *parent == id) {
            let d = turned(
                [aux.place[0] - pivot[0], aux.place[1] - pivot[1]],
                Some(angle),
            );
            aux.place = [pivot[0] + d[0], pivot[1] + d[1]];
        }
    }
    Ok(Some(angle))
}

/// Keeps each aligned view in line with its parent, parents first; the
/// views at the sheet's scale take it first, as it is now (mitcad#6965).
pub(super) fn align(sheet: &mut DrawingSheet) {
    sheet.settle_sheet_scale();
    for i in 0..sheet.views.len() {
        let id = sheet.views[i].id;
        if place_revolved_at(sheet, i) {
            continue;
        }
        // An auxiliary view on its projection line (mitcad#5184).
        if let Some(place) = on_projection_line(sheet, id) {
            sheet.views[i].place = place;
            continue;
        }
        let Some(k) = sheet.aligned_axis(id) else {
            continue;
        };
        if let Some(p) = aligned_place(sheet, id, k) {
            sheet.views[i].place[k] = p;
        }
    }
}

/// [`align`] on every sheet that has a view at another scale than in `old`,
/// or looking another way: the views made from a changed view can be on
/// another sheet than it (mitcad#6961), with views in line with them there,
/// and the view whose scale its sheet has can be gone or new (mitcad#6965).
/// The other sheets stay shared.
pub(super) fn align_followers(changed: &mut Drawing, old: &Drawing) {
    changed.link_sheets();
    let mut views = changed.sheets.iter().flat_map(|s| &s.views);
    if !views.any(|v| v.sheet_scale) && !changed.has_views_apart() {
        return;
    }
    for k in 0..changed.sheets.len() {
        let sheet = &changed.sheets[k];
        let differs = |id: u32| {
            let Some((was, _)) = old.find_view(id) else {
                return false;
            };
            let was = &old.sheets[was];
            was.scale(id) != sheet.scale(id)
                || match (was.axes(id), sheet.axes(id)) {
                    (Ok(a), Ok(b)) => !same_vector(a.0, b.0) || !same_vector(a.1, b.1),
                    _ => false,
                }
        };
        if sheet.views.iter().any(|v| differs(v.id)) {
            align(&mut changed.sheets[k]);
        }
    }
}

/// Puts the view at index `i` on its line if it is a revolved
/// cross-section (mitcad#3892): its anchor (its plane's origin) where the
/// parent draws that point. Whether it is one.
fn place_revolved_at(sheet: &mut DrawingSheet, i: usize) -> bool {
    let id = sheet.views[i].id;
    let Some((parent, at)) = sheet.revolved_anchor_on_parent(id) else {
        return false;
    };
    if let Some(p) = sheet.view(parent) {
        let place = view_map(sheet, p).at(at);
        sheet.views[i].place = place;
    }
    true
}

/// Every revolved cross-section of the sheet on its line, parents first
/// (mitcad#3892).
pub(super) fn place_revolved(sheet: &mut DrawingSheet) {
    for i in 0..sheet.views.len() {
        place_revolved_at(sheet, i);
    }
}

/// A revolved cross-section's axis moved, along the parent's direction to
/// the eye, into the middle of its cut faces' depth as `placed` shows them
/// (mitcad#3892): it then turns about its own middle onto its line, not
/// about the plane through the model's origin. Its plane and its line on
/// the parent stay. The outline's when it has no cut faces (a surface
/// body); nothing when it shows nothing.
fn centre_revolved(sheet: &mut DrawingSheet, id: u32, placed: &PlacedView) {
    let Some(parent) = sheet.view(id).and_then(|v| v.kind.parent()) else {
        return;
    };
    let Ok((pe, _)) = sheet.axes(parent) else {
        return;
    };
    let (x, y) = (placed.spec.x_axis, placed.spec.y_axis());
    let (dx, dy) = (dot(x, pe), dot(y, pe));
    let mut points: Vec<P2> = placed
        .projection
        .cuts
        .iter()
        .flatten()
        .flatten()
        .copied()
        .collect();
    if points.is_empty() && !placed.bounds.is_empty() {
        let b = &placed.bounds;
        points = vec![b.min, b.max, [b.min[0], b.max[1]], [b.max[0], b.min[1]]];
    }
    let depths = points.iter().map(|p| p[0] * dx + p[1] * dy);
    let (low, high) = depths.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
        (l.min(d), h.max(d))
    });
    if !(low.is_finite() && high.is_finite()) {
        return;
    }
    let middle = (low + high) / 2.0;
    let Some(i) = sheet.view_index(id) else {
        return;
    };
    if let ViewKind::Section { origin, .. } = &mut sheet.views[i].kind {
        let shift = middle - dot(*origin, pe);
        *origin = std::array::from_fn(|k| origin[k] + shift * pe[k]);
    }
}

/// Where a view of this size (sheet mm) goes near `target` without
/// overlapping the boxes of the other views: moved on in steps along
/// `away` while it does, then (`both_ways`) the other way, as long as it
/// stays inside the sheet's area for views (`area`); at `target`,
/// overlapping, when no way finds room. A view beside its parent moves
/// away from it only: the other way would take it past its parent, to
/// the wrong side.
pub(super) fn clear_of(
    boxes: &[Bounds],
    area: (P2, P2),
    target: P2,
    size: P2,
    away: P2,
    both_ways: bool,
) -> P2 {
    const MARGIN: f64 = 5.0;
    const STEP: f64 = 5.0;
    let hits = |t: P2| {
        boxes.iter().any(|b| {
            (0..2).all(|k| {
                t[k] - size[k] / 2.0 < b.max[k] + MARGIN && t[k] + size[k] / 2.0 > b.min[k] - MARGIN
            })
        })
    };
    let (lo, hi) = area;
    // Inside the area along the way it moves (a view larger than the area
    // stays where it is put).
    let inside = |t: P2| {
        (0..2).all(|k| {
            away[k] == 0.0 || (t[k] - size[k] / 2.0 >= lo[k] && t[k] + size[k] / 2.0 <= hi[k])
        })
    };
    if away == [0.0, 0.0] || !hits(target) {
        return target;
    }
    let ways: &[f64] = if both_ways { &[1.0, -1.0] } else { &[1.0] };
    for &way in ways {
        let mut t = target;
        loop {
            t = [t[0] + way * away[0] * STEP, t[1] + way * away[1] * STEP];
            if !inside(t) {
                break;
            }
            if !hits(t) {
                return t;
            }
        }
    }
    target
}

/// Where an aligned auxiliary view (mitcad#5184) goes on its projection
/// line: its place moved square to the line onto it, so that its parent's
/// anchor and the same point of the view lie on one line along it (both
/// see that point at the same place across the line). None for a view
/// that is not kept on one.
pub(crate) fn on_projection_line(sheet: &DrawingSheet, id: u32) -> Option<P2> {
    let d = sheet.aligned_direction(id)?;
    let view = sheet.view(id)?;
    let parent = sheet.view(view.kind.parent()?)?;
    let across = [-d[1], d[0]];
    let s = sheet.scale(id);
    let a_p = sheet.anchor(parent.id);
    let a_c = sheet.anchor(id);
    let across_of = |p: P2| p[0] * across[0] + p[1] * across[1];
    let target = across_of(parent.place) - s * (across_of(a_p) - across_of(a_c));
    let off = target - across_of(view.place);
    Some([
        view.place[0] + off * across[0],
        view.place[1] + off * across[1],
    ])
}

/// The place along `k` that keeps a view in line with its parent: the
/// parent's anchor and the same point of the view on one line (a view of
/// a detail lines up with the detail's centre).
pub(super) fn aligned_place(sheet: &DrawingSheet, id: u32, k: usize) -> Option<f64> {
    let view = sheet.view(id)?;
    let parent = sheet.view(view.kind.parent()?)?;
    let s = sheet.scale(id);
    let a_p = sheet.anchor(parent.id);
    let a_c = sheet.anchor(id);
    // Taking its parent's breaks (mitcad#4712) at its parent's scale: its
    // anchor where the parent draws that coordinate, so that both close
    // the same bands from the same place and every point lies in line.
    if sheet.inherited_break_axis(id) == Some(k)
        && (sheet.scale(parent.id) - s).abs() <= 1e-12 * s.abs().max(1.0)
    {
        let mut at = a_p;
        at[k] = a_c[k];
        return Some(view_map(sheet, parent).at(at)[k]);
    }
    Some(parent.place[k] - s * (a_p[k] - a_c[k]))
}

/// A sheet's fields set from a command.
#[allow(clippy::too_many_arguments)]
fn set_fields(
    sheet: &mut DrawingSheet,
    name: &Option<String>,
    size: Option<SheetSize>,
    orientation: Option<Orientation>,
    projection: Option<Projection>,
    title: &Option<TitleFields>,
    units: &Option<String>,
    annotations: Option<Annotations>,
    template: Option<Option<SheetTemplate>>,
) -> Result<(), ApiError> {
    if let Some(template) = template {
        sheet.template = template;
    }
    if let Some(name) = name {
        sheet.name = name.trim().to_owned();
    }
    if let Some(size) = size {
        sheet.size = size;
    }
    if let Some(orientation) = orientation {
        sheet.orientation = orientation;
    }
    if let Some(projection) = projection {
        sheet.projection = projection;
    }
    if let Some(t) = title {
        let set = |field: &mut Option<String>, value: &Option<String>| {
            if let Some(value) = value {
                let value = value.trim();
                *field = (!value.is_empty()).then(|| value.to_owned());
            }
        };
        set(&mut sheet.title_block.title, &t.title);
        set(&mut sheet.title_block.number, &t.number);
        set(&mut sheet.title_block.author, &t.author);
        set(&mut sheet.title_block.date, &t.date);
        // A template's own properties (mitcad#4505), by their names as
        // trimmed; another spelling of a name kept replaces it.
        for (name, value) in t.properties.iter().flatten() {
            let name = name.trim();
            // One the sheet or its template has already is kept, though its
            // name is filled in by itself since (mitcad#8131).
            let had = sheet
                .title_block
                .properties
                .keys()
                .any(|k| k.trim().eq_ignore_ascii_case(name))
                || sheet
                    .template
                    .as_ref()
                    .is_some_and(|t| t.property(name).is_some());
            if !had {
                mitcad_model_drawing::template::property_name_problem(name).map_err(ApiError)?;
            }
            sheet
                .title_block
                .properties
                .retain(|k, _| !k.trim().eq_ignore_ascii_case(name));
            let value = value.trim();
            if !value.is_empty() {
                sheet
                    .title_block
                    .properties
                    .insert(name.to_owned(), value.to_owned());
            }
        }
    }
    if let Some(units) = units {
        let units = units.trim();
        if !units.is_empty() && Units::by_symbol(units).is_none() {
            return Err(ApiError(format!("unknown length unit “{units}”")));
        }
        sheet.units = (!units.is_empty()).then(|| units.to_owned());
    }
    if let Some(annotations) = annotations {
        sheet.annotations = annotations;
    }
    Ok(())
}

/// A sheet's `scale` in a command (mitcad#8198): a ratio, a number or an
/// architectural scale is the sheet's from now on, the view that gives the
/// sheet's scale taking it where there is one; `"fit"` chooses none, for a
/// sheet whose first base view is to fit it.
fn scale_sheet(drawing: &mut Drawing, si: usize, value: &Value) -> Result<(), ApiError> {
    let title = drawing.sheets[si]
        .title_scale_view()
        .map(|v| (v.id, v.is_model_space(), v.hidden));
    match scale_value(value)? {
        ScaleInput::Given(scale) => {
            if let Some((id, true, _)) = title
                && locked(drawing, si, id)
            {
                return Err(ApiError(
                    "the display of the view that gives the sheet's scale is locked: unlock it \
                     first (Display Locked in its Properties)"
                        .to_owned(),
                ));
            }
            drawing.sheets[si]
                .choose_scale(SheetScale {
                    scale,
                    notation: scale_notation_of(value),
                })
                .map_err(ApiError)?;
            // A model space view's frame is as large as it shows.
            if let Some((id, true, false)) = title {
                set_frame(drawing, si, id, None)?;
            }
            Ok(())
        }
        ScaleInput::Fit if title.is_none() => {
            drawing.sheets[si].chosen_scale = None;
            Ok(())
        }
        ScaleInput::Fit => Err(ApiError(
            "the sheet has views already: give its scale, or fit the view it is taken from"
                .to_owned(),
        )),
        ScaleInput::Parent | ScaleInput::Sheet => Err(ApiError(
            "a sheet's scale is \"1:2\", \"2:1\", an architectural scale such as 3/4\" = 1', a \
             positive number, or \"fit\" on a sheet without views"
                .to_owned(),
        )),
    }
}

/// A command's `template`, when given: the template, or none (`""`, null).
fn resolve_template(
    value: &Option<Option<Value>>,
) -> Result<Option<Option<SheetTemplate>>, ApiError> {
    match value {
        None => Ok(None),
        Some(None) => Ok(Some(None)),
        Some(Some(v)) => super::drawing_templates::template_choice(v).map(Some),
    }
}

/// The threads of the bodies an angled section shows (`placed`, each on its
/// body's index in `whole`, which tells whether the section leaves the body
/// whole) where the view draws them (mitcad#6999): on each leg its axis runs
/// on, turned with it, whichever side of the leg's plane the axis is on, as
/// a straight section takes them; one of a body left whole where it lies.
fn threads_on_legs<'t>(
    placed: Vec<(ThreadInput, &'t ThreadOf)>,
    whole: &[bool],
    spec: &ViewSpec,
) -> Vec<(ThreadInput, &'t ThreadOf)> {
    let legs: Vec<(Transform, Vec<LegPart>)> = (0..spec.turned_legs())
        .map(|leg| (spec.leg_turn(leg), spec.leg_parts(leg, false)))
        .collect();
    let mut out: Vec<(ThreadInput, &'t ThreadOf)> = Vec::new();
    for (thread, of) in placed {
        let left_whole = thread.source.and_then(|i| whole.get(i));
        if left_whole.is_some_and(|w| *w) {
            out.push((thread, of));
            continue;
        }
        let from = out.len();
        for (turn, parts) in &legs {
            if segment_pieces(parts, thread.start, thread.end).is_empty() {
                continue;
            }
            let start = turn.apply_point(thread.start);
            let end = turn.apply_point(thread.end);
            // One on a bend is drawn by both its legs in one place.
            let near = |p: Vec3, q: Vec3| mitcad_vec3::distance(p, q) <= 1e-6;
            if out[from..]
                .iter()
                .any(|(t, _)| near(t.start, start) && near(t.end, end))
            {
                continue;
            }
            out.push((
                ThreadInput {
                    start,
                    end,
                    ..thread.clone()
                },
                of,
            ));
        }
    }
    out
}

/// A projection with its local sections' boundaries (mitcad#3589): each a
/// closed thin line along the boundary as the cut follows it (its corners,
/// or the points along its freehand, spline or sketched sides), over the
/// view.
fn with_local_boundaries(projection: &ViewProjection, spec: &ViewSpec) -> ViewProjection {
    use mitcad_model::drawing::{ViewCurve, ViewEdge, ViewEdgeKind};
    let mut out = projection.clone();
    for local in &spec.local {
        let Some(&first) = local.boundary.first() else {
            continue;
        };
        let mut points = local.boundary.clone();
        points.push(first);
        out.edges.push(ViewEdge {
            visible: true,
            kind: ViewEdgeKind::LocalBoundary,
            curve: ViewCurve::Polyline(points),
            source: None,
        });
    }
    out
}

/// A drawing view's explode view (mitcad#2113): None for none or `""`;
/// the view must explode the drawing's component.
fn drawing_explode<K: Kernel>(
    doc: &Document<K>,
    name: Option<&str>,
    component: ComponentUid,
) -> Result<Option<String>, ApiError> {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let view = doc.explode_view(name)?;
    if view.component != component {
        return Err(ApiError(format!(
            "{} explodes {}, not the drawing's {}",
            view.name,
            doc.assembly().name(view.component),
            doc.assembly().name(component)
        )));
    }
    Ok(Some(view.name.clone()))
}

/// A body's display colours: its own, and its faces' own by their index
/// (`Document::body_display_colors`, mitcad#2660).
type BodyColors = ([f64; 3], BTreeMap<usize, [f64; 3]>);

/// The polygons of a shading inside a detail's circle.
fn shading_inside_circle(shading: &[(Vec<P2>, Gradient)], center: P2, radius: f64) -> Shading {
    clip::polygons_inside_circle(shading, center, radius)
}

/// The display colours of the bodies a shaded view shows (mitcad#2660); a
/// Flat Pattern's blank has faces of its own, so its body's colour only.
fn shading_colors<K: Kernel>(doc: &Document<K>, shown: &[Shown]) -> Vec<BodyColors> {
    shown
        .iter()
        .map(|s| {
            let (base, faces) = doc.body_display_colors(s.body);
            (base, if s.flat { BTreeMap::new() } else { faces })
        })
        .collect()
}

/// The triangles of a shaded view, each with its gradient and the index of
/// its body among those shown.
type Facets = Vec<(shade_order::Facet, Gradient, usize)>;

/// The triangles of [`Facets`] alone, as [`shade_order`] takes them.
fn bare(facets: &[(shade_order::Facet, Gradient, usize)]) -> Vec<shade_order::Facet> {
    facets.iter().map(|(facet, ..)| *facet).collect()
}

/// The triangles a shaded view paints, each with its gradient
/// (mitcad#2660): the bodies' faces meshed with the surface's normals at
/// their corners, each face its own corners, so that a curved face's light
/// runs on smoothly across its triangles and an edge between faces stays
/// sharp; those turned away, those a section takes away and those a local
/// section takes away left out. In no order: [`shade_order::visible`]
/// orders them (mitcad#5141).
///
/// A section cuts each triangle to what its legs show, a straight one's its
/// plane (mitcad#7142), and draws an angled section's each turned with its
/// leg (mitcad#6999). A body any section leaves whole is painted whole
/// (mitcad#7007).
fn shade_facets<K: Kernel>(
    doc: &Document<K>,
    shown: &[Shown],
    spec: &ViewSpec,
    colors: &[BodyColors],
) -> Result<Facets, String> {
    let eye = spec.toward_eye;
    let mut facets: Facets = Vec::new();
    // The front of what the view shows, which local sections measure
    // their depths from (mitcad#3519).
    let mut front = f64::NEG_INFINITY;
    // The bodies they leave whole: those not sectioned, and those of mesh
    // faces, which the kernel does not cut there either.
    let mut whole = spec.uncut.clone();
    let legs = shaded_legs(spec);
    for (owner, (s, (base, own))) in shown.iter().zip(colors).enumerate() {
        // A Flat Pattern's developed solid (mitcad#2280).
        let shape = doc.shown_shape(s)?;
        let mesh = match doc.kernel().face_meshes(&shape, &SHADING_MESH) {
            Ok(mesh) => mesh,
            Err(mitcad_model::kernel::KernelError::Unsupported(_)) => continue,
            Err(e) => return Err(format!("{}: {e}", s.name)),
        };
        let lying: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| s.transform.apply_point(*v))
            .collect();
        if !spec.local.is_empty() {
            front = lying.iter().fold(front, |f, p| f.max(dot(*p, eye)));
            if matches!(doc.kernel().body_kind(&shape), Ok(BodyKind::Mesh)) {
                whole.push(owner);
            }
        }
        let painted = leg_facets(&mesh, &lying, s, (base, own), spec, &legs, owner);
        facets.extend(painted.into_iter().map(|(f, paint)| (f, paint, owner)));
    }
    // Without what a local section takes away (mitcad#3519): inside its
    // boundary, nearer the eye than its depth behind the front.
    if !spec.local.is_empty() && front.is_finite() {
        facets = drawing_local_shading::cut(facets, &spec.local, front, &whole);
    }
    Ok(facets)
}

/// How finely a shaded view meshes the bodies' faces.
const SHADING_MESH: MeshTolerance = MeshTolerance {
    deviation: 0.1,
    angle: 0.2,
    face_triangles: 0,
    max_edge: 0.0,
};

/// Whether a section leaves something of a body it does not cut, by its
/// faces: `left` what its planes leave of the model's space
/// ([`ViewSpec::left_parts`]), `transform` where the body lies.
fn mesh_enters(mesh: &FaceMeshes, transform: &Transform, left: &[LegPart]) -> bool {
    mesh.triangles.iter().any(|t| {
        let corners = t.map(|i| transform.apply_point(mesh.vertices[i as usize]));
        triangle_enters(left, &corners)
    })
}

/// [`mesh_enters`] of a body a view shows, meshed as a shaded view meshes
/// it; None where the kernel gives no faces of it.
pub(super) fn faces_enter<K: Kernel>(
    doc: &Document<K>,
    s: &Shown,
    left: &[LegPart],
) -> Option<bool> {
    let shape = doc.shown_shape(s).ok()?;
    let mesh = doc.kernel().face_meshes(&shape, &SHADING_MESH).ok()?;
    (!mesh.triangles.is_empty()).then(|| mesh_enters(&mesh, &s.transform, left))
}

/// What the legs of a section's line show of the bodies, and where the view
/// draws it (mitcad#6999); a straight section's one leg is its plane, and
/// any other view's shows everything.
struct ShadedLegs {
    /// Each place it draws the bodies it cuts in: the turn there and what
    /// it shows, where the model lies.
    cut: Vec<(Transform, Vec<LegPart>)>,
    /// What it shows of a body it leaves whole, which it draws where it
    /// lies.
    whole: Vec<LegPart>,
    /// What its planes leave: nothing is drawn of a body it leaves whole
    /// that has nothing there.
    left: Vec<LegPart>,
}

/// Those of a view.
fn shaded_legs(spec: &ViewSpec) -> ShadedLegs {
    ShadedLegs {
        cut: (0..spec.turned_legs())
            .map(|leg| (spec.leg_turn(leg), spec.leg_parts(leg, true)))
            .collect(),
        whole: spec.whole_parts(),
        left: spec.left_parts(),
    }
}

/// The triangles a shaded view paints of a body's `mesh` (mitcad#6999), its
/// corners `lying` where the view has the body, each with its gradient: the
/// pieces of the body's triangles that a leg shows, turned with that leg,
/// facing the eye there; of a body a section leaves whole (`owner` among
/// [`ViewSpec::uncut`]) all of them, where it lies (mitcad#7007), unless its
/// legs would take all of the body.
fn leg_facets(
    mesh: &FaceMeshes,
    lying: &[Vec3],
    s: &Shown,
    (base, own): (&[f64; 3], &BTreeMap<usize, [f64; 3]>),
    spec: &ViewSpec,
    legs: &ShadedLegs,
    owner: usize,
) -> Vec<(shade_order::Facet, Gradient)> {
    let eye = spec.toward_eye;
    let whole;
    let places = if spec.uncut.contains(&owner) {
        if !mesh_enters(mesh, &s.transform, &legs.left) {
            return Vec::new();
        }
        whole = [(Transform::IDENTITY, legs.whole.clone())];
        &whole[..]
    } else {
        &legs.cut[..]
    };
    // Each triangle's face, for its colour.
    let mut face_of = Vec::with_capacity(mesh.triangles.len());
    for (face, count) in mesh.face_triangles.iter().enumerate() {
        face_of.extend(std::iter::repeat_n(face, *count as usize));
    }
    let mut out = Vec::new();
    for (turn, parts) in places {
        let drawn: Vec<Vec3> = lying.iter().map(|p| turn.apply_point(*p)).collect();
        // A mirroring placement turns the triangles' winding over.
        let transform = turn.after(&s.transform);
        let m = &transform.linear;
        let outward = if transform.determinant() < 0.0 {
            -1.0
        } else {
            1.0
        };
        // The normals turned by the placement's inverse transpose, up to a
        // positive factor: the cofactors.
        let cofactors = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
        let facing: Vec<f64> = mesh
            .normals
            .iter()
            .map(|n| {
                let turned = cofactors.map(|c| dot(c, *n) * outward);
                let length = dot(turned, turned).sqrt();
                if length < 1e-12 {
                    0.0
                } else {
                    (dot(turned, eye) / length).clamp(0.0, 1.0)
                }
            })
            .collect();
        for (k, t) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = t.map(|i| drawn[i as usize]);
            let n = cross(mitcad_vec3::sub(b, a), mitcad_vec3::sub(c, a)).map(|v| v * outward);
            let length = dot(n, n).sqrt();
            if length < 1e-12 {
                continue;
            }
            // Faces turned away are hidden; the triangle's own facing
            // stands in for a corner without a normal.
            let facing_flat = dot(n, eye) / length;
            if facing_flat <= 0.0 {
                continue;
            }
            let facing = t.map(|i| facing.get(i as usize).copied().unwrap_or(facing_flat));
            let color = face_of
                .get(k)
                .and_then(|face| own.get(face))
                .unwrap_or(base);
            for piece in triangle_pieces(parts, &t.map(|i| lying[i as usize])) {
                // Each corner of the piece: where it is drawn, and how it
                // faces the eye.
                let at: Vec<(Vec3, f64)> = piece
                    .iter()
                    .map(|w| {
                        let p = std::array::from_fn(|i| w[0] * a[i] + w[1] * b[i] + w[2] * c[i]);
                        (p, w[0] * facing[0] + w[1] * facing[1] + w[2] * facing[2])
                    })
                    .collect();
                for i in 1..at.len().saturating_sub(1) {
                    let part = [at[0], at[i], at[i + 1]];
                    let points = part.map(|(p, _)| spec.project(p));
                    let facet = shade_order::Facet {
                        points,
                        depths: part.map(|(p, _)| dot(p, eye)),
                    };
                    out.push((facet, shade::triangle(points, part.map(|(_, f)| f), *color)));
                }
            }
        }
    }
    out
}

/// The body of `shown` whose face lies nearest the eye at the view point
/// `q`, as a shaded view paints it (mitcad#6258: the body a right click on
/// a face means), by its index; none where no face is.
pub(super) fn body_facing<K: Kernel>(
    doc: &Document<K>,
    shown: &[Shown],
    spec: &ViewSpec,
    q: P2,
) -> Option<usize> {
    let colors = shading_colors(doc, shown);
    let facets = shade_facets(doc, shown, spec, &colors).ok()?;
    let nearest = shade_order::nearest_at(&bare(&facets), q)?;
    facets.get(nearest).map(|(_, _, owner)| *owner)
}

thread_local! {
    /// While the `drawing_shading_check` query draws a sheet on this
    /// thread (mitcad#5141): the sample points along a view and each
    /// shaded view's check.
    static SHADING_CHECKS: std::cell::RefCell<Option<ShadingChecks>> =
        const { std::cell::RefCell::new(None) };
}

/// The sample points along a view and each shaded view's check, while
/// `drawing_shading_check` collects them.
type ShadingChecks = (usize, Vec<(u32, ShadingCheck)>);

/// What `drawing_shading_check` says of one shaded view.
#[derive(Debug, Clone, Copy)]
struct ShadingCheck {
    triangles: usize,
    polygons: usize,
    order: shade_order::OrderCheck,
}

/// A shaded view's paint order checked while `drawing_shading_check`
/// asks for it (mitcad#5141): its triangles in the order the view paints
/// them, sampled against the nearest triangle at each point.
fn note_shading_check<K: Kernel>(
    doc: &Document<K>,
    id: u32,
    shown: &[Shown],
    spec: &ViewSpec,
) -> Result<(), String> {
    let Some(across) = SHADING_CHECKS.with(|c| c.borrow().as_ref().map(|(across, _)| *across))
    else {
        return Ok(());
    };
    let colors = shading_colors(doc, shown);
    let facets = bare(&shade_facets(doc, shown, spec, &colors)?);
    let painted = shade_order::visible(&facets);
    let check = ShadingCheck {
        triangles: facets.len(),
        polygons: painted.len(),
        order: shade_order::check(&facets, &painted, across),
    };
    SHADING_CHECKS.with(|c| {
        if let Some((_, checks)) = c.borrow_mut().as_mut() {
            checks.push((id, check));
        }
    });
    Ok(())
}

/// The `drawing_shading_check` query (mitcad#5141): whether a sheet's
/// shaded views paint the nearest face at each point.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShadingCheckQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// One view only; all shaded views of the sheet when left out.
    #[serde(default)]
    view: Option<u32>,
    /// Sample points along the longer side of each view's faces.
    #[serde(default = "default_check_samples")]
    samples: usize,
}

fn default_check_samples() -> usize {
    400
}

/// The answer of `drawing_shading_check`: per shaded view of the sheet,
/// its triangles, the polygons it paints and the sample points where the
/// polygon painted last is of a face behind the nearest one.
pub(super) fn shading_check_json<K: Kernel>(
    doc: &Document<K>,
    query: &ShadingCheckQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let si = query.sheet;
    if si >= drawing.sheets.len() {
        return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
    }
    if let Some(id) = query.view
        && drawing.sheets[si].view(id).is_none()
    {
        return Err(ApiError(format!("{} has no view {id}", drawing.name)));
    }
    if !(1..=4000).contains(&query.samples) {
        return Err(ApiError(
            "samples must be from 1 to 4000 points along a view".to_owned(),
        ));
    }
    let outer = SHADING_CHECKS.with(|c| c.replace(Some((query.samples, Vec::new()))));
    let evaluated = doc.evaluate_views(drawing, si);
    let checks = SHADING_CHECKS
        .with(|c| c.replace(outer))
        .map(|(_, checks)| checks)
        .unwrap_or_default();
    let mut views = Vec::new();
    for (id, check) in checks {
        if query.view.is_some_and(|v| v != id) {
            continue;
        }
        views.push(json!({
            "view": id,
            "triangles": check.triangles,
            "polygons": check.polygons,
            "samples": check.order.samples,
            "hidden_shown": check.order.hidden_shown,
            "unpainted": check.order.unpainted,
            "worst": check.order.worst,
        }));
    }
    let errors: BTreeMap<String, &String> = evaluated
        .errors
        .iter()
        .filter(|(id, _)| query.view.is_none_or(|v| v == **id))
        .map(|(id, e)| (id.to_string(), e))
        .collect();
    Ok(json!({"views": views, "errors": errors}))
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DrawingsOps<K: Kernel> {
    /// A drawing command, its answer with the views' projections it asked
    /// for (`projections`, mitcad#1033).
    fn run_drawing_command(&mut self, command: DrawingCommand) -> Result<Value, ApiError>;

    /// A drawing command alone.
    fn drawing_command_now(&mut self, command: DrawingCommand) -> Result<Value, ApiError>;

    /// The bodies a subject shows in a drawing's component: the bodies of
    /// the component shown in the 3D view now (`design`), every body of an
    /// occurrence below it, or chosen bodies where their occurrences place
    /// them (wherever the design places them, when none is given); a
    /// chosen body or occurrence that is gone is an error.
    fn subject_bodies(
        &self,
        component: ComponentUid,
        subject: &Subject,
    ) -> Result<Vec<Shown>, String>;

    /// [`DrawingsOps::subject_bodies`] with the chosen bodies and
    /// occurrences that are gone left out, each named once (mitcad#1293);
    /// an error only when nothing of the subject is left.
    fn subject_shown(
        &self,
        component: ComponentUid,
        subject: &Subject,
    ) -> Result<(Vec<Shown>, Vec<String>), String>;

    /// The bodies a drawing's views show (mitcad#1293: what its base views
    /// recorded, each body where it is placed once), or, with no view,
    /// those its component shows in the 3D view; for its title block's
    /// material and mass.
    fn drawing_shown(&self, drawing: &Drawing) -> Vec<Shown>;

    /// What a view records as its subject when it is placed (or updated)
    /// with the whole component (mitcad#1293): the bodies the 3D view
    /// shows now, refused when it shows none (`refuse_empty`).
    fn recorded_subject(
        &self,
        component: ComponentUid,
        subject: &Subject,
        refuse_empty: bool,
    ) -> Result<Subject, ApiError>;

    /// The shapes of the bodies where a view shows them.
    fn placed_shapes(&self, shown: &[Shown]) -> Result<Vec<K::Shape>, String>;

    /// The kernel's projection of the bodies, kept by what it showed.
    fn projected(&self, shown: &[Shown], spec: &ViewSpec) -> Result<Arc<ViewProjection>, String>;

    /// The kernel's projection of the bodies, not kept: for answers kept
    /// on their own (`body_in_view`, mitcad#722).
    fn project_now(&self, shown: &[Shown], spec: &ViewSpec) -> Result<ViewProjection, String>;

    /// A sheet's views worked out, parents first.
    fn evaluate_views(&self, drawing: &Drawing, si: usize) -> Evaluated {
        self.evaluate_some_views(drawing, si, None)
    }

    /// [`Self::evaluate_views`] of the views in `only` alone, where their
    /// lines, places and boxes are what is asked for (mitcad#7114): without
    /// their shading and the sheet's hatching. A view's parents on the sheet
    /// are to be in `only` too: it is not drawn without them.
    fn evaluate_some_views(
        &self,
        drawing: &Drawing,
        si: usize,
        only: Option<&BTreeSet<u32>>,
    ) -> Evaluated;

    /// The title of a drawing's sheets without one of their own: the
    /// component's name, or the design's (`title`, else the root's name).
    fn drawing_title(&self, drawing: &Drawing, title: Option<&str>) -> String;

    /// Draws a sheet of a drawing: its views, marks and annotations on the
    /// sheet with its title block.
    fn draw_sheet(
        &self,
        drawing: &Drawing,
        si: usize,
        title: Option<&str>,
    ) -> Result<SheetDrawn, ApiError>;

    /// `drawings`: every drawing with its component and sheets.
    fn drawings_json(&self) -> Value;

    /// `drawing`: a drawing's sheets and views, one sheet drawn.
    fn drawing_json(&self, query: &DrawingQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> DrawingsOps<K> for Document<K> {
    fn run_drawing_command(&mut self, command: DrawingCommand) -> Result<Value, ApiError> {
        let (answer, notes) = noting(|| self.drawing_command_now(command));
        answer.map(|answer| with_projections(answer, &notes))
    }

    fn drawing_command_now(&mut self, command: DrawingCommand) -> Result<Value, ApiError> {
        match command {
            DrawingCommand::AddDrawing(c) => self.add_drawing_command(*c),
            DrawingCommand::EditDrawing(c) => {
                let old = self.find_drawing(&c.drawing)?.clone();
                let mut changed = old.clone();
                if let Some(name) = &c.name {
                    changed.name.clone_from(name);
                }
                // The drawing's defaults (mitcad#729): `null` none.
                if let Some(decimals) = c.decimals {
                    changed.defaults.decimals = decimals;
                }
                if let Some(height) = c.text_height {
                    changed.defaults.text_height = height;
                }
                // Its standard (mitcad#2047): every dimension follows.
                if let Some(standard) = c.standard {
                    changed.defaults.standard = standard;
                }
                // Its Drawing Settings (mitcad#3466).
                if let Some(pattern) = c.center_pattern {
                    changed.defaults.center_pattern = pattern;
                }
                if let Some(reach) = c.center_reach {
                    changed.defaults.center_reach = reach.filter(|r| *r != 0.0);
                }
                if let Some(gap) = c.letter_gap {
                    changed.defaults.letter_gap = gap;
                }
                if let Some(along) = c.sections_along_line {
                    changed.defaults.sections_along_line = along;
                }
                if let Some(shown) = c.drag_box {
                    changed.defaults.drag_box = shown;
                }
                // Its Decimal Separator (mitcad#4118): every number it
                // writes follows.
                if let Some(separator) = c.decimal_separator {
                    changed.defaults.decimal_separator = separator;
                }
                // Its grid and Snap to Grid (mitcad#4137).
                if let Some(step) = c.grid {
                    changed.defaults.grid = step;
                }
                if let Some(on) = c.snap_grid {
                    changed.defaults.snap_grid = on;
                }
                // Center Dimension Text (mitcad#7441): for the dimensions
                // placed, dragged, re-attached or centered from now on.
                if let Some(on) = c.center_dimension_text {
                    changed.defaults.center_dimension_text = on;
                }
                // Its View Label Height (mitcad#4360): every view's label
                // and its section and detail letters follow.
                if let Some(height) = c.label_height {
                    changed.defaults.label_height = height;
                }
                // Its Extension Line Gap (mitcad#4359): `null` the
                // default.
                if let Some(gap) = c.extension_gap {
                    changed.defaults.extension_gap = gap;
                }
                // Its Paper Units (mitcad#4580): `null` or "" follows the
                // sheet's Units; an unknown unit is refused in words.
                if let Some(units) = &c.paper_units {
                    changed.defaults.paper_units = units
                        .as_deref()
                        .map(str::trim)
                        .filter(|u| !u.is_empty())
                        .map(DrawingDefaults::paper_unit)
                        .transpose()
                        .map_err(ApiError)?;
                }
                // Its Line Widths (mitcad#4683): every line of every sheet,
                // in print and in its files, follows; one undo step.
                if let Some(set) = c.line_widths {
                    changed.defaults.line_widths = set;
                }
                if let Some(width) = c.thin_width {
                    changed.defaults.thin_width = width;
                }
                if let Some(width) = c.thick_width {
                    changed.defaults.thick_width = width;
                }
                if let Some(width) = c.extra_thick_width {
                    changed.defaults.extra_thick_width = width;
                }
                // Its Length Display and Fraction Precision (mitcad#5022):
                // every length on its inch and foot sheets follows; a
                // precision not offered is refused in words when kept.
                if let Some(display) = c.length_display {
                    changed.defaults.length_display = display;
                }
                if let Some(precision) = c.fraction_precision {
                    changed.defaults.fraction_precision = precision;
                }
                // Its Alternate Units (mitcad#8119): every length dimension
                // without a choice of its own follows.
                if let Some(alternate) = c.alternate_units {
                    changed.defaults.alternate_units = alternate;
                }
                // Its New Dimension Color (mitcad#6704): for dimensions
                // added from now on, those there keep theirs.
                if let Some(color) = c.dimension_color {
                    changed.defaults.dimension_color = color;
                }
                let label = if c.changes_defaults() {
                    format!("Edit {}", old.name)
                } else {
                    format!("Rename {}", old.name)
                };
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid}))
            }
            DrawingCommand::DeleteDrawing { drawing } => {
                let uid = self.find_drawing(&drawing)?.uid;
                self.delete_drawing(uid)?;
                Ok(json!({"drawing": uid}))
            }
            DrawingCommand::AddSheet(c) => {
                let old = self.find_drawing(&c.drawing)?.clone();
                let mut changed = old.clone();
                // The last sheet's setup, without its views, its linked
                // views, its text notes and what is drawn on it (their ids
                // are the drawing's, mitcad#742).
                let mut sheet = old
                    .sheets
                    .last()
                    .map(|s| DrawingSheet::clone(s))
                    .unwrap_or_else(|| DrawingSheet::new(""));
                sheet.views.clear();
                sheet.linked.clear();
                sheet.notes.clear();
                sheet.page = None;
                sheet.legacy_sketch.clear();
                // A paper space of its own (mitcad#4734), given when
                // something is drawn on it.
                sheet.paper = None;
                sheet.name = (1..)
                    .map(|n| format!("Sheet{n}"))
                    .find(|n| !old.sheets.iter().any(|s| s.name == *n))
                    .expect("a free name");
                set_fields(
                    &mut sheet,
                    &c.name,
                    c.size,
                    c.orientation,
                    c.projection,
                    &c.title_block,
                    &c.units,
                    c.annotations,
                    resolve_template(&c.template)?,
                )?;
                let at = c
                    .sheet
                    .unwrap_or(changed.sheets.len())
                    .min(changed.sheets.len());
                let label = format!("Add {} to {}", sheet.name, old.name);
                changed.sheets.insert(at, sheet.into());
                if let Some(scale) = &c.scale {
                    scale_sheet(&mut changed, at, scale)?;
                }
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid, "sheet": at}))
            }
            DrawingCommand::EditSheet(c) => {
                let old = self.find_drawing(&c.drawing)?.clone();
                let index = c.sheet.unwrap_or(0);
                let mut changed = old.clone();
                let sheet = changed
                    .sheets
                    .get_mut(index)
                    .ok_or_else(|| ApiError(format!("{} has no sheet {index}", old.name)))?;
                let label = format!("Edit {} of {}", sheet.name, old.name);
                set_fields(
                    sheet,
                    &c.name,
                    c.size,
                    c.orientation,
                    c.projection,
                    &c.title_block,
                    &c.units,
                    c.annotations,
                    resolve_template(&c.template)?,
                )?;
                if let Some(scale) = &c.scale {
                    scale_sheet(&mut changed, index, scale)?;
                }
                // A changed projection method turns the projected views:
                // the sections and details drawn on them follow
                // (mitcad#729), and they stay in line with their parents.
                follow_turns(&old, &mut changed, index)?;
                align(&mut changed.sheets[index]);
                align_followers(&mut changed, &old);
                // The views turned projected in this command's job
                // (mitcad#1997).
                if changed.sheets[index].views != old.sheets[index].views {
                    self.project_sheet(&changed, index)?;
                }
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid, "sheet": index}))
            }
            DrawingCommand::DeleteSheet { drawing, sheet } => {
                let old = self.find_drawing(&drawing)?.clone();
                if sheet >= old.sheets.len() {
                    return Err(ApiError(format!("{} has no sheet {sheet}", old.name)));
                }
                if old.sheets.len() == 1 {
                    return Err(ApiError(
                        "a drawing keeps one sheet at least: delete the drawing instead".to_owned(),
                    ));
                }
                let mut changed = old.clone();
                // Its paper space goes with it (mitcad#4734).
                changed.clear_sheet_sketch(sheet).map_err(ApiError)?;
                let gone = changed.sheets.remove(sheet);
                // And the views of other sheets made from its views
                // (mitcad#6961), as Delete takes them.
                let from: BTreeSet<u32> = gone
                    .views
                    .iter()
                    .flat_map(|v| old.views_from(v.id))
                    .filter(|v| gone.view(*v).is_none())
                    .collect();
                let from: Vec<u32> = from.into_iter().collect();
                changed.remove_views(&from);
                align_followers(&mut changed, &old);
                // The fiducials of its inspection items on the other sheets
                // go with it (mitcad#6963).
                changed.drop_lost_fiducials();
                self.set_drawing(
                    old.uid,
                    format!("Delete {} of {}", gone.name, old.name),
                    changed,
                )?;
                let mut answer = json!({"drawing": old.uid});
                if !from.is_empty() {
                    answer["deleted"] = json!(from);
                }
                Ok(answer)
            }
            DrawingCommand::AddView(c) => {
                if self.find_drawing(&c.drawing)?.cut_sheet.is_some() {
                    return Err(ApiError(format!(
                        "{} is a cut sheet: it takes parts (add_cut_sheet_parts), not views",
                        c.drawing
                    )));
                }
                // A linked drawing view's views are its own drawing's
                // (mitcad#3661).
                if let Some(parent) = c.parent
                    && self.find_drawing(&c.drawing)?.find_linked(parent).is_some()
                {
                    return Err(ApiError(LINKED_IS_ITS_DRAWINGS.to_owned()));
                }
                self.add_view_command(*c)
            }
            DrawingCommand::EditView(c) => {
                // A linked drawing view (mitcad#3661) is moved, scaled,
                // hidden and shown here; the rest is its own drawing's.
                let drawing = self.find_drawing(&c.drawing)?;
                if drawing.find_linked(c.view).is_some() {
                    let old = drawing.clone();
                    let other = c.style.is_some()
                        || c.label.is_some()
                        || c.label_offset.is_some()
                        || c.label_move.is_some()
                        || c.letter_move.is_some()
                        || c.letter_reset.is_some()
                        || c.arrow_move.is_some()
                        || c.arrow_reset.is_some()
                        || c.line.is_some()
                        || c.path.is_some()
                        || c.cut.is_some()
                        || c.direction.is_some()
                        || c.subject.is_some()
                        || c.side.is_some()
                        || c.letter.is_some()
                        || c.hatch.is_some()
                        || c.flip
                        || c.bounded.is_some()
                        || c.section_type.is_some()
                        || c.depth.is_some()
                        || c.placement.is_some()
                        || c.center.is_some()
                        || c.radius.is_some()
                        || c.breaks.is_some()
                        || c.add_break.is_some()
                        || c.edit_break.is_some()
                        || c.inherit_breaks.is_some()
                        || c.local_sections.is_some()
                        || c.add_local_section.is_some()
                        || c.local_section_depth.is_some()
                        || c.remove_local_section.is_some()
                        || c.edit_local_section.is_some()
                        || c.aligned.is_some()
                        || c.center_marks.is_some()
                        || c.retrieved_dimensions.is_some()
                        || c.model_annotations.is_some()
                        || c.rotation.is_some()
                        || c.explode.is_some()
                        || c.explode_step.is_some()
                        || c.bend_notes.is_some()
                        || c.flipped.is_some()
                        || c.frame.is_some()
                        || c.camera.is_some()
                        || c.thread_symbols.is_some()
                        || c.show_zone.is_some()
                        || c.hidden_placements.is_some()
                        || c.hide_placements.is_some()
                        || c.show_placements.is_some()
                        || c.in_views.is_some();
                    return drawing_linked::edit_linked_view(
                        self,
                        &old,
                        c.view,
                        c.place,
                        c.shift,
                        c.scale.as_ref(),
                        c.hidden,
                        other,
                    );
                }
                // A cut sheet's parts (mitcad#853) move and turn as views do.
                if self.find_drawing(&c.drawing)?.cut_sheet.is_none() {
                    return self.edit_view_command(*c);
                }
                let other = c.scale.is_some()
                    || c.style.is_some()
                    || c.label.is_some()
                    || c.label_offset.is_some()
                    || c.label_move.is_some()
                    || c.letter_move.is_some()
                    || c.letter_reset.is_some()
                    || c.arrow_move.is_some()
                    || c.arrow_reset.is_some()
                    || c.line.is_some()
                    || c.path.is_some()
                    || c.cut.is_some()
                    || c.direction.is_some()
                    || c.subject.is_some()
                    || c.side.is_some()
                    || c.letter.is_some()
                    || c.hatch.is_some()
                    || c.flip
                    || c.bounded.is_some()
                    || c.section_type.is_some()
                    || c.depth.is_some()
                    || c.placement.is_some()
                    || c.center.is_some()
                    || c.radius.is_some()
                    || c.breaks.is_some()
                    || c.add_break.is_some()
                    || c.edit_break.is_some()
                    || c.inherit_breaks.is_some()
                    || c.local_sections.is_some()
                    || c.add_local_section.is_some()
                    || c.local_section_depth.is_some()
                    || c.remove_local_section.is_some()
                    || c.edit_local_section.is_some()
                    || c.aligned.is_some()
                    || c.center_marks.is_some()
                    || c.retrieved_dimensions.is_some()
                    || c.model_annotations.is_some()
                    || c.explode.is_some()
                    || c.explode_step.is_some()
                    || c.hidden.is_some()
                    || c.thread_symbols.is_some()
                    || c.show_zone.is_some()
                    || c.hidden_placements.is_some()
                    || c.hide_placements.is_some()
                    || c.show_placements.is_some()
                    || c.in_views.is_some();
                if other {
                    return Err(ApiError(
                        "a cut sheet's part is moved and turned only (place, move, rotation)"
                            .to_owned(),
                    ));
                }
                self.edit_cut_part(
                    &c.drawing,
                    c.view,
                    PartEdit {
                        place: c.place,
                        shift: c.shift,
                        rotation: c.rotation,
                        ..PartEdit::default()
                    },
                )
            }
            DrawingCommand::DeleteView { drawing, view } => {
                if self.find_drawing(&drawing)?.cut_sheet.is_some() {
                    return self.delete_cut_parts(&drawing, &[view]);
                }
                let old = self.find_drawing(&drawing)?.clone();
                if old.find_linked(view).is_some() {
                    return drawing_linked::delete_linked_view(self, &old, view);
                }
                old.find_view(view)
                    .ok_or_else(|| ApiError(format!("{} has no view {view}", old.name)))?;
                let mut changed = old.clone();
                // With the views made from it, on whichever sheets they are
                // (mitcad#6961).
                let mut gone = vec![view];
                gone.extend(old.views_from(view));
                changed.remove_views(&gone);
                // A sheet's first base view gone, it has another scale
                // (mitcad#6965): the views at it are drawn at that one, the
                // views from them in line with them.
                align_followers(&mut changed, &old);
                // Its fiducials go with it (mitcad#6963).
                changed.drop_lost_fiducials();
                let label = match old.model_space_number(view) {
                    Some(n) => format!("Delete Model Space View {n} of {}", old.name),
                    None => format!("Delete view {view} of {}", old.name),
                };
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid, "deleted": gone}))
            }
            DrawingCommand::AddAnnotation(c) => {
                if let Some(view) = c.view
                    && self.find_drawing(&c.drawing)?.find_linked(view).is_some()
                {
                    return Err(ApiError(LINKED_IS_ITS_DRAWINGS.to_owned()));
                }
                self.add_drawing_annotation(*c)
            }
            DrawingCommand::EditAnnotation(c) => self.edit_drawing_annotation(*c),
            DrawingCommand::DeleteAnnotation {
                drawing,
                annotation,
                annotations,
            } => self.delete_drawing_annotations(&drawing, annotation, annotations),
            DrawingCommand::AddRevision(c) => self.add_drawing_revision(*c),
            DrawingCommand::EditRevision(c) => self.edit_drawing_revision(*c),
            DrawingCommand::DeleteRevision { drawing, revision } => {
                self.delete_drawing_revision(&drawing, &revision)
            }
            DrawingCommand::SaveTemplate(c) => self.save_drawing_template(*c),
            DrawingCommand::ModelItems(c) => self.drawing_model_items(*c),
            DrawingCommand::KeepModelItems(c) => self.keep_drawing_model_items(*c),
            DrawingCommand::EditLine(c) => self.edit_drawing_line(*c),
            DrawingCommand::EditTitleBlock(c) => self.edit_drawing_title_block(*c),
            DrawingCommand::ProposeWelds(c) => self.propose_drawing_welds(*c),
            DrawingCommand::EditHatch(c) => self.edit_drawing_hatch(*c),
            // The whole sheet with its views, notes, template and title
            // block; the other sheets keep their order around it. One
            // undo step; the same place is no change and no step.
            DrawingCommand::MoveSheet { drawing, sheet, to } => {
                let old = self.find_drawing(&drawing)?.clone();
                let count = old.sheets.len();
                if let Some(missing) = [sheet, to].into_iter().find(|&i| i >= count) {
                    return Err(ApiError(format!("{} has no sheet {missing}", old.name)));
                }
                let mut changed = old.clone();
                let moved = changed.sheets.remove(sheet);
                let label = format!("Move {} of {}", moved.name, old.name);
                changed.sheets.insert(to, moved);
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid, "sheet": to}))
            }
            // `Sheet<n>` names follow the sheets' places, custom names
            // stay (mitcad#3650). One undo step; none when every default
            // name already matches its place.
            DrawingCommand::RenumberSheets { drawing } => {
                let old = self.find_drawing(&drawing)?.clone();
                let mut changed = old.clone();
                let renamed = changed.renumber_sheets();
                if renamed > 0 {
                    let label = format!("Renumber Sheets of {}", old.name);
                    self.set_drawing(old.uid, label, changed)?;
                }
                Ok(json!({"drawing": old.uid, "renamed": renamed}))
            }
            // The duplicate right after its sheet, its items with fresh
            // ids (mitcad#3651). One undo step.
            DrawingCommand::DuplicateSheet { drawing, sheet } => {
                let old = self.find_drawing(&drawing)?.clone();
                let mut changed = old.clone();
                let at = changed
                    .duplicate_sheet(sheet, &mut |also: &[String]| {
                        self.next_datum_letter_besides(also)
                    })
                    .map_err(ApiError)?;
                let label = format!("Duplicate {} of {}", old.sheets[sheet].name, old.name);
                align(&mut changed.sheets[at]);
                let name = changed.sheets[at].name.clone();
                if !changed.sheets[at].views.is_empty() {
                    self.project_sheet(&changed, at)?;
                }
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({"drawing": old.uid, "sheet": at, "name": name}))
            }
            // Copied items pasted with fresh ids, at `at` (the group's
            // anchor there) or moved by `offset` (mitcad#3651). One undo
            // step.
            DrawingCommand::PasteItems(c) => {
                let old = self.find_drawing(&c.drawing)?.clone();
                let offset = match (c.at, c.offset) {
                    (Some(at), _) => [at[0] - c.items.anchor[0], at[1] - c.items.anchor[1]],
                    (None, Some(by)) => by,
                    (None, None) => [0.0, 0.0],
                };
                if !offset.iter().all(|v| v.is_finite()) {
                    return Err(ApiError("the place to paste at is not a point".to_owned()));
                }
                // Another drawing's view ids are not this one's, another
                // design's model not this one's (mitcad#3893); a drawing
                // copied from and since deleted is another drawing.
                let source = if c.other_design {
                    PasteSource::OtherDesign
                } else {
                    match &c.from {
                        Some(from) => match self.find_drawing(from) {
                            Ok(found) if found.uid == old.uid => PasteSource::SameDrawing,
                            _ => PasteSource::OtherDrawing,
                        },
                        None => PasteSource::SameDrawing,
                    }
                };
                let mut changed = old.clone();
                let pasted = changed
                    .paste_items_from(
                        c.sheet,
                        &c.items,
                        offset,
                        source,
                        &mut |also: &[String]| self.next_datum_letter_besides(also),
                    )
                    .map_err(ApiError)?;
                let count = pasted.views.len() + pasted.annotations.len();
                if count == 0 {
                    return Err(ApiError("nothing was copied to paste".to_owned()));
                }
                align(&mut changed.sheets[c.sheet]);
                align_followers(&mut changed, &old);
                if !c.items.views.is_empty() {
                    self.project_sheet(&changed, c.sheet)?;
                }
                let label = format!("Paste {count} items into {}", old.name);
                self.set_drawing(old.uid, label, changed)?;
                Ok(json!({
                    "drawing": old.uid,
                    "sheet": c.sheet,
                    "views": pasted.views,
                    "annotations": pasted.annotations,
                }))
            }
            DrawingCommand::AddLinkedView(c) => drawing_linked::add_linked_view(self, *c),
            DrawingCommand::ImportTemplate(c) => {
                super::drawing_templates::import_drawing_template(*c)
            }
            DrawingCommand::EditBodyEdges(c) => self.edit_drawing_body_edges(*c),
            DrawingCommand::SaveTableFormat(c) => self.save_drawing_table_format(*c),
            DrawingCommand::ApplyTableFormat(c) => self.apply_drawing_table_format(*c),
            DrawingCommand::AddSketch(c) => self.add_drawing_sketch(*c),
            DrawingCommand::EditSketch(c) => self.edit_drawing_sketch(*c),
            DrawingCommand::DeleteSketch(c) => self.delete_drawing_sketch(*c),
            DrawingCommand::ShowLines(c) => self.show_drawing_lines(*c),
            DrawingCommand::HideCenterMark(c) => self.hide_drawing_center_mark(*c),
            DrawingCommand::ShowCenterMarks(c) => self.show_drawing_center_marks(*c),
            DrawingCommand::AddInspectionBalloons(c) => {
                super::drawing_annotations::add_balloons(self, &c)
            }
            DrawingCommand::RenumberInspectionBalloons { drawing } => {
                super::drawing_annotations::renumber_inspection_balloons(self, &drawing)
            }
            DrawingCommand::AddFiducial(c) => super::drawing_annotations::add_fiducial(self, &c),
            DrawingCommand::AddInspectionTable(c) => {
                super::drawing_annotations::add_table(self, &c)
            }
            DrawingCommand::ConvertView(c) => super::drawing_convert_view::convert_view(self, &c),
            DrawingCommand::MoveViews(c) => drawing_move_views::move_views(self, &c),
        }
    }

    fn subject_bodies(
        &self,
        component: ComponentUid,
        subject: &Subject,
    ) -> Result<Vec<Shown>, String> {
        let (shown, gone) = self.subject_shown(component, subject)?;
        match gone.into_iter().next() {
            Some(first) => Err(first),
            None => Ok(shown),
        }
    }

    fn subject_shown(
        &self,
        component: ComponentUid,
        subject: &Subject,
    ) -> Result<(Vec<Shown>, Vec<String>), String> {
        let all = self.placements_in(component)?;
        let assembly = self.assembly();
        let shown = |p: &Placement| Shown {
            body: p.body,
            name: p.name.clone(),
            transform: p.transform,
            path: p.path.clone(),
            flat: false,
            flipped: false,
        };
        let mut out: Vec<Shown> = Vec::new();
        let mut gone: Vec<String> = Vec::new();
        match subject {
            // A model space viewport (mitcad#4734) shows no body: its curves
            // come from the drawing's model space.
            Subject::ModelSpace { .. } => {}
            // A body's Flat Pattern (mitcad#2280): the body where its
            // occurrence places it, as a chosen body's; its developed blank
            // in its place. A body whose pattern cannot be made keeps the
            // view, not drawn, with the reason in words.
            // Flipped (mitcad#4696): seen from the other side of the body's
            // Seen From.
            Subject::FlatPattern {
                body,
                occurrence,
                flipped,
                ..
            } => {
                let placed = all.iter().find(|(p, _)| {
                    p.body == *body && occurrence.as_ref().is_none_or(|o| p.path == o.0)
                });
                let mut one = match (placed, occurrence) {
                    (Some((p, _)), _) => shown(p),
                    (None, None) if self.body_shape(*body).is_some() => Shown {
                        body: *body,
                        name: self.body_name(*body),
                        transform: Transform::IDENTITY,
                        path: Vec::new(),
                        flat: false,
                        flipped: false,
                    },
                    (None, Some(o)) if !o.is_empty() && !path_from(assembly, component, &o.0) => {
                        return Err(notice::FeatureError::new("an occurrence is gone")
                            .with_detail(format!("the occurrence {o} is gone"))
                            .text());
                    }
                    _ => {
                        return Err(notice::FeatureError::new("a body is gone")
                            .with_detail(format!("the body {body} is gone"))
                            .text());
                    }
                };
                self.flat_pattern_of(*body, *flipped)?;
                one.flat = true;
                one.flipped = *flipped;
                out.push(one);
            }
            // What the 3D view shows now: a command's `design` (mitcad#1293;
            // a view records it as its bodies).
            Subject::Design => {
                out.extend(all.iter().filter(|(_, s)| *s).map(|(p, _)| shown(p)));
            }
            // What a Display State shows (mitcad#5538), worked out without
            // applying it; one that is gone leaves what the 3D view shows,
            // said in words.
            Subject::DisplayState { name } => match self.display_state_instances(name) {
                Ok(state) => {
                    let prefix = assembly
                        .paths_to(component)
                        .into_iter()
                        .next()
                        .unwrap_or_default();
                    let by_state: std::collections::HashSet<(BodyUid, Vec<OccurrenceUid>)> = state
                        .into_iter()
                        .filter(|i| i.path.starts_with(&prefix))
                        .map(|i| (i.body, i.path[prefix.len()..].to_vec()))
                        .collect();
                    out.extend(
                        all.iter()
                            .filter(|(p, _)| by_state.contains(&(p.body, p.path.clone())))
                            .map(|(p, _)| shown(p)),
                    );
                }
                Err(_) => {
                    gone.push(
                        notice::FeatureError::new(
                            "its display state is gone: the view shows what the 3D view shows",
                        )
                        .with_detail(format!("the display state {name} is gone"))
                        .text(),
                    );
                    out.extend(all.iter().filter(|(_, s)| *s).map(|(p, _)| shown(p)));
                }
            },
            // Visibility in the 3D view decides nothing here (mitcad#1293).
            Subject::Occurrence { occurrence } => {
                let path = &occurrence.0;
                if path.is_empty() || !path_from(assembly, component, path) {
                    // In words for a person, the id for agents (mitcad#1741).
                    return Err(notice::FeatureError::new("the occurrence is gone")
                        .with_detail(format!("the occurrence {occurrence} is gone"))
                        .text());
                }
                out.extend(
                    all.iter()
                        .filter(|(p, _)| p.path.starts_with(path))
                        .map(|(p, _)| shown(p)),
                );
            }
            Subject::Bodies { bodies } => {
                // The placements by body, for lists of many (a view of a
                // whole assembly records each of its bodies).
                let mut by_body: HashMap<BodyUid, Vec<&Placement>> = HashMap::new();
                for (p, _) in &all {
                    by_body.entry(p.body).or_default().push(p);
                }
                let mut note = |text: String| {
                    if !gone.contains(&text) {
                        gone.push(text);
                    }
                };
                for b in bodies {
                    let mine: Vec<&Placement> = by_body
                        .get(&b.body)
                        .map(|placed| {
                            placed
                                .iter()
                                .filter(|p| b.occurrence.as_ref().is_none_or(|o| p.path == o.0))
                                .copied()
                                .collect()
                        })
                        .unwrap_or_default();
                    if !mine.is_empty() {
                        out.extend(mine.into_iter().map(shown));
                        continue;
                    }
                    match &b.occurrence {
                        // A body no occurrence places is drawn where it is.
                        None if self.body_shape(b.body).is_some() => out.push(Shown {
                            body: b.body,
                            name: self.body_name(b.body),
                            transform: Transform::IDENTITY,
                            path: Vec::new(),
                            flat: false,
                            flipped: false,
                        }),
                        // Its occurrence deleted (mitcad#1293): named once.
                        Some(o) if !o.is_empty() && !path_from(assembly, component, &o.0) => {
                            note(
                                notice::FeatureError::new("an occurrence is gone")
                                    .with_detail(format!("the occurrence {o} is gone"))
                                    .text(),
                            );
                        }
                        _ => note(
                            notice::FeatureError::new("a body is gone")
                                .with_detail(format!("the body {} is gone", b.body))
                                .text(),
                        ),
                    }
                }
                // Nothing of it left: the view is not drawn.
                if out.is_empty()
                    && let Some(first) = gone.first()
                {
                    return Err(first.clone());
                }
            }
        }
        // Empty bodies show nothing.
        out.retain(|s| {
            !self
                .body_shape(s.body)
                .is_some_and(|shape| matches!(self.kernel().body_kind(shape), Ok(BodyKind::Empty)))
        });
        Ok((out, gone))
    }

    fn drawing_shown(&self, drawing: &Drawing) -> Vec<Shown> {
        let subjects: Vec<&Subject> = drawing
            .sheets
            .iter()
            .flat_map(|s| &s.views)
            .filter_map(|v| v.subject.as_ref())
            .collect();
        if subjects.is_empty() {
            return self
                .subject_shown(drawing.component, &Subject::Design)
                .map(|(shown, _)| shown)
                .unwrap_or_default();
        }
        let mut out: Vec<Shown> = Vec::new();
        let mut seen: std::collections::HashSet<(BodyUid, Vec<OccurrenceUid>)> =
            std::collections::HashSet::new();
        for subject in subjects {
            if let Ok((shown, _)) = self.subject_shown(drawing.component, subject) {
                for mut s in shown {
                    // A Flat Pattern view's body is the drawing's body
                    // (mitcad#2280): its name, material and mass.
                    s.flat = false;
                    s.flipped = false;
                    if seen.insert((s.body, s.path.clone())) {
                        out.push(s);
                    }
                }
            }
        }
        out
    }

    fn recorded_subject(
        &self,
        component: ComponentUid,
        subject: &Subject,
        refuse_empty: bool,
    ) -> Result<Subject, ApiError> {
        // A Display State's (mitcad#5538): one the design has.
        if let Subject::DisplayState { name } = subject {
            let name = name.trim();
            if self.display_state(name).is_none() {
                return Err(ApiError(format!("there is no display state {name}")));
            }
            return Ok(Subject::DisplayState {
                name: name.to_owned(),
            });
        }
        if *subject != Subject::Design {
            return Ok(subject.clone());
        }
        // A component not placed in the design shows nothing.
        let bodies = self.shown_subject_bodies(component).unwrap_or_default();
        if refuse_empty && bodies.is_empty() {
            let what = if component.is_root() {
                "the design".to_owned()
            } else {
                self.assembly().name(component)
            };
            return Err(ApiError(format!(
                "nothing of {what} is shown in the 3D view: show what the view is to draw, \
                 or choose its bodies"
            )));
        }
        Ok(Subject::Bodies { bodies })
    }

    fn placed_shapes(&self, shown: &[Shown]) -> Result<Vec<K::Shape>, String> {
        // A Flat Pattern's developed solid in place of its body
        // (mitcad#2280).
        let owned: Vec<K::Shape> = shown
            .iter()
            .map(|s| self.shown_shape(s))
            .collect::<Result<_, _>>()?;
        let shapes: Vec<&K::Shape> = owned.iter().collect();
        // The bodies an occurrence moves are transformed beside each other
        // where the kernel can (mitcad#2021: 884 bodies one after another
        // took 3 s), each the copy made alone; else, and to name the body
        // that failed, one after another.
        let moved: Vec<(&K::Shape, &Transform)> = shown
            .iter()
            .zip(&shapes)
            .filter(|(s, _)| !s.transform.is_identity())
            .map(|(s, shape)| (*shape, &s.transform))
            .collect();
        let mut together = match self.kernel().transform_shapes(&moved) {
            Ok(placed) if placed.len() == moved.len() => Some(placed.into_iter()),
            _ => None,
        };
        shown
            .iter()
            .zip(shapes)
            .map(|(s, shape)| {
                if s.transform.is_identity() {
                    return Ok(shape.clone());
                }
                if let Some(placed) = together.as_mut().and_then(Iterator::next) {
                    return Ok(placed);
                }
                self.kernel()
                    .transform_shape(shape, &s.transform, None)
                    .map_err(|e| format!("{}: {e}", s.name))
            })
            .collect()
    }

    fn projected(&self, shown: &[Shown], spec: &ViewSpec) -> Result<Arc<ViewProjection>, String> {
        if shown.is_empty() {
            return Ok(Arc::new(ViewProjection::default()));
        }
        // An exact projection is the same at any scale, kept by the view
        // alone; one from a triangulation follows the view's scale
        // (mitcad#1671), kept by it too, so that a view's details and its
        // scale's changes project again only then.
        let exact_key = view_key("drawing-view-v1", &self.keyed(shown), spec);
        if let Some(projection) = self.drawing_cache().projection(exact_key) {
            return Ok(projection);
        }
        let mut fp = Fingerprint::new("drawing-view-scaled-v1");
        fp.u128(exact_key).option(spec.quick_deviation(), |fp, d| {
            fp.f64(d);
        });
        let scaled_key = fp.finish();
        if let Some(projection) = self.drawing_cache().projection(scaled_key) {
            return Ok(projection);
        }
        // One that failed fails again until what it shows changes
        // (mitcad#4888: an annotation tool's every pick asked the kernel
        // again for a projection that had failed).
        if let Some(why) = self.drawing_cache().failed_projection(scaled_key) {
            return Err(why);
        }
        if cache_only() {
            return Err(NOT_CACHED.to_owned());
        }
        let projection = match self.project_now(shown, spec) {
            Ok(projection) => Arc::new(projection),
            Err(why) => {
                // A cancelled one is asked again, and one that ran out of
                // memory, which may fit later.
                if !self.monitor().is_some_and(|m| m.is_cancelled())
                    && !mitcad_model::kernel::KernelError::is_out_of_memory(&why)
                {
                    self.drawing_cache()
                        .keep_failed_projection(scaled_key, why.clone());
                }
                return Err(why);
            }
        };
        let key = if projection.polygonal {
            scaled_key
        } else {
            exact_key
        };
        self.drawing_cache()
            .keep_projection(key, Arc::clone(&projection));
        Ok(projection)
    }

    fn project_now(&self, shown: &[Shown], spec: &ViewSpec) -> Result<ViewProjection, String> {
        let started = std::time::Instant::now();
        let shapes = self.placed_shapes(shown)?;
        let placed = started.elapsed().as_secs_f64() * 1e3;
        let refs: Vec<&K::Shape> = shapes.iter().collect();
        // In a job (a command, or the `drawing` query drawn in the
        // background, mitcad#1997) a Cancel gives the kernel's projection
        // up, which can take minutes for a large view: the command is then
        // rejected, the query answers nothing. For tests the job's delay
        // (RecomputeMonitor::set_test_delay) makes each projection that
        // long, ending early on a cancel.
        let projection = match self.monitor() {
            Some(monitor) => {
                monitor.test_pause();
                if monitor.is_cancelled() {
                    Err(ModelError::Cancelled.to_string())
                } else {
                    self.kernel()
                        .interruptible(monitor, || self.kernel().project_view(&refs, spec))
                        .map_err(|e| e.to_string())
                }
            }
            None => self
                .kernel()
                .project_view(&refs, spec)
                .map_err(|e| e.to_string()),
        };
        let ms = started.elapsed().as_secs_f64() * 1e3;
        PROJECTIONS.with(|p| {
            let (n, total) = p.get();
            p.set((n + 1, total + ms));
        });
        if tracing() {
            let how = match &projection {
                Ok(p) if p.polygonal => "polygonal",
                Ok(_) => "exact",
                Err(_) => "failed",
            };
            let bodies: Vec<String> = shown
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{i} {}", s.name))
                .collect();
            eprintln!(
                "drawing-trace: project {} bodies {how}: place={placed:.1} kernel={:.1} total={ms:.1} ms; bodies {}",
                shown.len(),
                ms - placed,
                bodies.join(", ")
            );
        }
        // Nothing of an unbounded body's open sides (mitcad#6948).
        projection.map(compose::without_unbounded)
    }

    fn evaluate_some_views(
        &self,
        drawing: &Drawing,
        si: usize,
        only: Option<&BTreeSet<u32>>,
    ) -> Evaluated {
        let started = std::time::Instant::now();
        let before = PROJECTIONS.with(std::cell::Cell::get);
        // Each Flat Pattern view along its pattern's frame now
        // (mitcad#2280).
        let current = self.current_sheet(drawing.component, &drawing.sheets[si]);
        let sheet: &DrawingSheet = &current;
        let notes_units = self.notes_units(drawing, sheet);
        let mut out = Evaluated {
            views: Vec::new(),
            index_of: BTreeMap::new(),
            errors: BTreeMap::new(),
            shown: Vec::new(),
            view_shown: BTreeMap::new(),
            view_listed: BTreeMap::new(),
            missing: BTreeMap::new(),
            threaded: BTreeSet::new(),
        };
        let mut ids: Vec<String> = Vec::new();
        // Threads drawn by ISO 6410 (mitcad#1112).
        let threads = super::drawing::drawing_threads(self);
        for view in &sheet.views {
            if only.is_some_and(|only| !only.contains(&view.id)) {
                continue;
            }
            let mut work = || -> Result<Worked, String> {
                // One on another sheet (mitcad#6961) is worked out there:
                // the view needs its definition alone.
                if let Some(parent) = view.kind.parent()
                    && !out.index_of.contains_key(&parent)
                    && sheet.view_elsewhere(parent).is_none()
                {
                    return Err(format!("its parent, view {parent}, is not drawn"));
                }
                // A detail is projected in its own style, as the view it
                // enlarges looks, and cut to its circle.
                let mut spec = sheet.spec(view.id)?;
                let style = sheet.style(view.id);
                let (mut shown, gone) = self.view_bodies(drawing.component, sheet, view)?;
                // What of its subject is gone, said by the view that keeps
                // it (mitcad#1293).
                if view.subject.is_some() && !gone.is_empty() {
                    out.missing.insert(view.id, gone);
                }
                // Its base view's explode view (mitcad#2113): the bodies at
                // their explode places, the trail lines drawn after the
                // projection; one that is gone draws it assembled.
                // One step of it alone (mitcad#7285) also leaves out what
                // comes later, and tells what the step adds.
                let mut exploded = match drawing_explode_step::exploded(
                    self,
                    drawing.component,
                    sheet,
                    view,
                    &mut shown,
                ) {
                    Ok(exploded) => exploded,
                    Err(gone) => {
                        let text = notice::FeatureError::new(gone).text();
                        let missing = out.missing.entry(view.id).or_default();
                        if !missing.contains(&text) {
                            missing.push(text);
                        }
                        Exploded::default()
                    }
                };
                // Oriented in its component (mitcad#3661): the bodies, and
                // the explode's trail lines, in its occurrence's own
                // coordinates, so that how the assembly places it changes
                // nothing of the view, its derived views or its picks.
                if let Some(back) = self.frame_back(drawing.component, sheet, view.id) {
                    for s in &mut shown {
                        s.turn_back(&back);
                    }
                    exploded.turn(&back);
                }
                // Local sections whose depth an edge, an axis or a hole's
                // centre sets (mitcad#3854): their planes through it as the
                // model is now; one that is lost said, cut at its depth.
                if !spec.local.is_empty() {
                    let lost = drawing_local_depth::set_levels(
                        self,
                        sheet,
                        view.id,
                        &shown,
                        &mut spec.local,
                    );
                    if !lost.is_empty() {
                        let missing = out.missing.entry(view.id).or_default();
                        for words in lost {
                            let text = notice::FeatureError::new(words).text();
                            if !missing.contains(&text) {
                                missing.push(text);
                            }
                        }
                    }
                }
                // What it alone hides (mitcad#6258) is taken out before it is
                // projected, so that it hides nothing behind it either.
                let listed =
                    if view.hidden_placements.is_empty() || !sheet.hides_placements(view.id) {
                        Vec::new()
                    } else {
                        let uncut = if spec.section.is_some() || !spec.local.is_empty() {
                            self.uncut_of(sheet, &shown)
                        } else {
                            Vec::new()
                        };
                        let listed: Vec<ListedBody> = shown
                            .iter()
                            .enumerate()
                            .map(|(i, s)| ListedBody {
                                shown: s.clone(),
                                hidden: view.hides(s.body, &s.path),
                                uncut: uncut.contains(&i),
                            })
                            .collect();
                        shown.retain(|s| !view.hides(s.body, &s.path));
                        listed
                    };
                // A section (and its details and broken views) leaves
                // whole the bodies not sectioned (mitcad#3135), as a local
                // section does (mitcad#3519).
                if spec.section.is_some() || !spec.local.is_empty() {
                    spec.uncut = self.uncut_of(sheet, &shown);
                }
                // Hidden and tangent edges chosen per body (mitcad#5158):
                // projected with them where any body wants them, every body
                // still hiding the others' lines; each body keeps its own
                // below. A view without such choices as before.
                let body_lines = (!sheet.body_edges(view.id).is_empty()).then(|| {
                    let lines = BodyLines {
                        hidden: spec.hidden,
                        tangent: spec.smooth,
                        bodies: shown
                            .iter()
                            .map(|s| sheet.body_lines(view.id, s.body, &s.path))
                            .collect(),
                    };
                    spec.hidden = lines.any_hidden();
                    spec.smooth = lines.any_tangent();
                    lines
                });
                let mut own: Vec<usize> = Vec::new();
                for s in &shown {
                    let i = match out.shown.iter().position(|o| o == s) {
                        Some(i) => i,
                        None => {
                            out.shown.push(s.clone());
                            out.shown.len() - 1
                        }
                    };
                    own.push(i);
                }
                // Noted for the log (mitcad#1033): the kernel's projection
                // and its milliseconds, or the cache's.
                let asked = std::time::Instant::now();
                let (made, made_ms) = PROJECTIONS.with(std::cell::Cell::get);
                let projection = self.projected(&shown, &spec);
                let (now, now_ms) = PROJECTIONS.with(std::cell::Cell::get);
                if !shown.is_empty() {
                    let cached = now == made;
                    note_projection(ProjectionNote {
                        view: view.id,
                        bodies: shown.len(),
                        ms: if cached {
                            asked.elapsed().as_secs_f64() * 1e3
                        } else {
                            now_ms - made_ms
                        },
                        cached,
                        polygonal: projection.as_ref().is_ok_and(|p| p.polygonal),
                    });
                }
                let mut projection = projection?;
                // A model space viewport (mitcad#4734): the curves of the
                // drawing's model space in its window, straight from the
                // store (its window's query), not projected.
                // A detail of one likewise in its circle (mitcad#6960).
                let of_model_space = drawing.model_space_projection(si, view.id);
                let model_space = of_model_space.is_some();
                if let Some(curves) = of_model_space {
                    projection = Arc::new(curves);
                }
                if tracing_strokes() {
                    trace_strokes(view.id, "kernel", &projection.edges);
                }
                // The threads of its bodies by convention, before a
                // detail's circle or a break cuts the lines; a Flat
                // Pattern's blank has none drawn.
                // A cross-section (mitcad#3892) draws what lies in its plane
                // alone: no thread conventions, trails, weld beads or
                // shading over it.
                let cross = spec.section.is_some_and(|plane| plane.cross_section);
                let folded: Vec<Shown> = shown.iter().filter(|s| !s.flat).cloned().collect();
                // Those of them the section leaves whole.
                let whole: Vec<bool> = shown
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.flat)
                    .map(|(i, _)| spec.uncut.contains(&i))
                    .collect();
                let mut placed = super::drawing::placed_threads(&threads, &folded);
                // None beyond a section's depth (mitcad#6983).
                placed.retain(|(t, _)| !spec.within_depth(t.start, t.end).is_empty());
                // On an angled section, where each leg that shows one draws
                // it (mitcad#6999).
                if spec.turned_legs() > 1 {
                    placed = threads_on_legs(placed, &whole, &spec);
                }
                // The cosmetic threads it leaves out because their faces do
                // not fit them (mitcad#4628), said below where the view
                // still draws the lines that show it.
                let mut misfits = Vec::new();
                // A view with its thread symbols off (mitcad#4690) keeps
                // the kernel's lines: a cosmetic thread's bore or shaft as
                // its edges show it, a modelled thread's projected
                // geometry. The threads' data stays for its annotations.
                // Whether it sees one, on or off, tells its panel to offer
                // the setting.
                if !placed.is_empty() && !cross {
                    out.threaded.insert(view.id);
                }
                if !placed.is_empty() && !cross && view.thread_symbols {
                    let inputs: Vec<_> = placed.iter().map(|(t, _)| t.clone()).collect();
                    let (with, misses) = mitcad_model_drawing::convention::with_threads_noted(
                        &projection,
                        &spec,
                        &inputs,
                    );
                    projection = Arc::new(with);
                    misfits.extend(misses.into_iter().filter_map(|m| {
                        let (_, of) = placed.get(m.thread)?;
                        (!of.modeled).then_some((m, *of))
                    }));
                }
                // An explode's trail lines (mitcad#2113): thin phantom
                // lines, before a detail's circle or a break cuts them.
                if exploded.has_trails() && !cross {
                    let scale = sheet.scale(view.id);
                    projection = Arc::new(exploded.with_trails(&projection, &spec, scale));
                }
                // Its local sections' boundaries (mitcad#3589): thin lines
                // along them, before a detail's circle or a break cuts the
                // lines.
                if !spec.local.is_empty() {
                    projection = Arc::new(with_local_boundaries(&projection, &spec));
                }
                // Cosmetic weld beads' outlines (mitcad#2745), hidden where
                // the parts hide them, before a detail's circle or a break
                // cuts the lines.
                let beads = super::drawing_weld_beads::placed_beads(self, &folded);
                if !beads.is_empty() && !cross {
                    projection = Arc::new(super::drawing_weld_beads::with_beads(
                        self,
                        &projection,
                        &spec,
                        &folded,
                        &whole,
                        &beads,
                    ));
                }
                // A Flat Pattern's bend lines and their notes (mitcad#2280),
                // cut by a detail's circle and breaks as its edges are.
                let bend_notes = matches!(
                    sheet.subject(view.id),
                    Subject::FlatPattern {
                        bend_notes: true,
                        ..
                    }
                );
                let mut notes = Vec::new();
                for (k, s) in shown.iter().enumerate().filter(|(_, s)| s.flat) {
                    let (lines, written) = self.flat_lines(s, &spec, bend_notes, notes_units, k)?;
                    // Each Tear's slit as one cut line (mitcad#4188), in
                    // place of its notch's edges.
                    let tears = self.tear_lines(s, &spec)?;
                    if !lines.is_empty() || !tears.is_empty() {
                        let mut with = (*projection).clone();
                        if !tears.is_empty() {
                            with.edges = super::drawing_flat::with_tears(
                                std::mem::take(&mut with.edges),
                                &tears,
                                k,
                            );
                        }
                        with.edges.extend(lines);
                        projection = Arc::new(with);
                    }
                    notes.extend(written);
                }
                if let ViewKind::Detail { center, radius, .. } = &view.kind {
                    notes.retain(|n: &compose::ViewNote| {
                        (n.at[0] - center[0]).hypot(n.at[1] - center[1]) <= *radius
                    });
                }
                let mut shading = if style.shaded && !cross && only.is_none() {
                    Some(self.shaded(&shown, &spec, &exploded.in_place(&shown))?)
                } else {
                    None
                };
                // Its paint order checked for `drawing_shading_check`
                // (mitcad#5141); nothing otherwise.
                if shading.is_some() {
                    note_shading_check(self, view.id, &shown, &spec)?;
                }
                // Its model strokes over the shading (mitcad#4621): left
                // off only where it is shaded; a cross-section, never
                // shaded, keeps them.
                let edges = style.draws_edges() || shading.is_none();
                // Each body's hidden and tangent lines only where it wants
                // them (mitcad#5158), after the lines the drawing adds of
                // its bodies (threads, weld beads) and before a detail's
                // circle or a break cuts them.
                if let Some(lines) = &body_lines {
                    projection = Arc::new(lines.keep(&projection));
                }
                if let ViewKind::Detail { center, radius, .. } = &view.kind {
                    projection = Arc::new(clip::inside_circle(&projection, *center, *radius));
                    shading =
                        shading.map(|s| Arc::new(shading_inside_circle(&s, *center, *radius)));
                }
                let map = view_map(sheet, view);
                let mut shown_projection = clip::without_bands(&projection, &map.breaks);
                // A thread not drawn because its face does not fit it
                // (mitcad#4628), where a detail's circle and the breaks
                // leave some of the lines that show it.
                for (miss, of) in &misfits {
                    let mut lines = ViewProjection {
                        edges: miss.lines.clone(),
                        ..ViewProjection::default()
                    };
                    if let ViewKind::Detail { center, radius, .. } = &view.kind {
                        lines = clip::inside_circle(&lines, *center, *radius);
                    }
                    if clip::without_bands(&lines, &map.breaks).edges.is_empty() {
                        continue;
                    }
                    let text = notice::FeatureError::new(super::drawing::thread_not_drawn(
                        of,
                        miss.measured,
                        miss.expected,
                        notes_units,
                    ))
                    .text();
                    let missing = out.missing.entry(view.id).or_default();
                    if !missing.contains(&text) {
                        missing.push(text);
                    }
                }
                if tracing_strokes() {
                    trace_strokes(view.id, "shown", &shown_projection.edges);
                    trace_strokes(
                        view.id,
                        "sheet",
                        &mitcad_model_drawing::convention::simplified(
                            &shown_projection.edges,
                            map.scale,
                        ),
                    );
                }
                // The cache's own where nothing is broken out (mitcad#4558:
                // hundreds of thousands of areas not copied for each sheet
                // drawn or each drag's snap).
                let shading_shown: Arc<Shading> = match &shading {
                    Some(s) if map.breaks.is_empty() => Arc::clone(s),
                    Some(s) => Arc::new(clip::polygons_without_bands(s, &map.breaks)),
                    None => Arc::default(),
                };
                let mut bounds = view_bounds(&shown_projection);
                // A detail of a model space view takes its circle's box
                // (mitcad#6960), as a model space view its window's: what
                // it shows may have no curves here (texts, which the
                // drafting renderer draws).
                if let (true, ViewKind::Detail { center, radius, .. }) = (model_space, &view.kind) {
                    bounds = Bounds::empty();
                    bounds.add([center[0] - radius, center[1] - radius]);
                    bounds.add([center[0] + radius, center[1] + radius]);
                }
                // A view that shows nothing gets no annotations.
                let role = match &view.kind {
                    ViewKind::Section { .. } => ViewRole::Section,
                    // Looking square at the face it was taken for
                    // (mitcad#5184): an orthographic view.
                    ViewKind::Auxiliary { .. } if !bounds.is_empty() => ViewRole::Orthographic,
                    ViewKind::Detail { .. } => ViewRole::Detail,
                    // Square to an axis, or to a face it shows (mitcad#718).
                    // What it hides counted too (mitcad#6258): hiding a body
                    // turns no view into a pictorial one.
                    _ if !bounds.is_empty()
                        && !(self.seen_from_an_angle(sheet, view.id, &shown, &spec)
                            && self.seen_from_an_angle(
                                sheet,
                                view.id,
                                &listed.iter().map(|l| l.shown.clone()).collect::<Vec<_>>(),
                                &spec,
                            )) =>
                    {
                        ViewRole::Orthographic
                    }
                    _ => ViewRole::Pictorial,
                };
                // Its group's id: by its direction (however it is turned on
                // the sheet, mitcad#729) or kind, else its id.
                let (own_eye, own_x) = sheet.own_axes(view.id)?;
                let mut id = match &view.kind {
                    ViewKind::Section { .. } => "view-section".to_owned(),
                    ViewKind::Detail { .. } => "view-detail".to_owned(),
                    _ => StandardView::of_axes(own_eye, own_x).map_or_else(
                        || format!("view-V{}", view.id),
                        |v| format!("view-{}", v.key()),
                    ),
                };
                if ids.contains(&id) {
                    id = format!("view-V{}", view.id);
                }
                ids.push(id.clone());
                // A section's hatching, also in its details.
                let hatch = sheet.section_hatch(view.id);
                // Its own widths and patterns of edges and bodies
                // (mitcad#1546); what of them it cannot find, a warning.
                let (mut pens, lost) =
                    self.line_pens(view, &shown, &listed, &spec, projection.polygonal);
                // What is in place before the view's one step in thin
                // lines (mitcad#7285), but where a line was chosen.
                exploded.thin(&shown, &mut pens);
                if !lost.is_empty() {
                    out.missing.entry(view.id).or_default().extend(lost);
                }
                // The lines its choices leave out (mitcad#5933), visible and
                // hidden: not drawn, picked or exported; its box as before.
                if pens.hides_any() {
                    shown_projection.edges.retain(|e| pens.shows(e));
                }
                Ok((
                    PlacedView {
                        id,
                        role,
                        spec,
                        projection: shown_projection,
                        map,
                        bounds,
                        // A detail's scale with the drawing's decimal
                        // separator (mitcad#4118).
                        label: sheet.label_in(view.id, drawing.defaults.decimal_separator),
                        label_offset: view.label_offset.unwrap_or([0.0, 0.0]),
                        // The drawing's View Label Height (mitcad#4360).
                        label_height: drawing.defaults.label_height(),
                        hatch,
                        shading: shading_shown,
                        edges,
                        holes: None,
                        pens,
                        notes,
                        // Given for the whole sheet below (mitcad#3135).
                        cut_patterns: Vec::new(),
                        body_lines,
                    },
                    own,
                    listed,
                ))
            };
            match work() {
                Ok((placed, own, listed)) => {
                    if !listed.is_empty() {
                        out.view_listed.insert(view.id, listed);
                    }
                    out.index_of.insert(view.id, out.views.len());
                    out.views.push(placed);
                    out.view_shown.insert(view.id, own);
                }
                Err(e) => {
                    out.errors.insert(view.id, e);
                }
            }
        }
        // Each body's hatching, the same in every view of the sheet and
        // apart from the bodies it touches (mitcad#3135).
        if only.is_none() {
            self.hatch_sheet(sheet, &mut out);
        }
        if tracing() {
            let (n, ms) = PROJECTIONS.with(std::cell::Cell::get);
            let projected = n - before.0;
            eprintln!(
                "drawing-trace: views of sheet {si} of {}: {} views, {projected} projected ({:.1} ms), {} reused, {} not drawn, {:.1} ms",
                drawing.name,
                out.views.len() + out.errors.len(),
                ms - before.1,
                (out.views.len() as u64).saturating_sub(projected),
                out.errors.len(),
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        out
    }

    fn drawing_title(&self, drawing: &Drawing, title: Option<&str>) -> String {
        if !drawing.component.is_root() {
            return self.assembly().name(drawing.component);
        }
        match title.filter(|t| !t.trim().is_empty()) {
            Some(t) => t.to_owned(),
            None => {
                let root = &self.assembly().root_name;
                if root == mitcad_model::assembly::ROOT_NAME {
                    "Untitled".to_owned()
                } else {
                    root.clone()
                }
            }
        }
    }

    fn draw_sheet(
        &self,
        drawing: &Drawing,
        si: usize,
        title: Option<&str>,
    ) -> Result<SheetDrawn, ApiError> {
        let mut phases = Phases::new(|| format!("draw sheet {si} of {}", drawing.name));
        let sheet = &drawing.sheets[si];
        // In its drawing's standard (mitcad#2047), with its decimal
        // separator (mitcad#4118).
        let units = match &sheet.units {
            Some(symbol) => Units::by_symbol(symbol)
                .ok_or_else(|| ApiError(format!("unknown length unit “{symbol}”")))?,
            None => Units::of(self.parameters().context().default_length_unit),
        }
        .for_drawing(&drawing.defaults);
        let mut evaluated = self.evaluate_views(drawing, si);
        phases.mark("views");
        if tracing_drawn() {
            for (view, i) in &evaluated.index_of {
                let placed = &evaluated.views[*i];
                trace_strokes(
                    *view,
                    "sheet",
                    &mitcad_model_drawing::convention::simplified(
                        &placed.projection.edges,
                        placed.map.scale,
                    ),
                );
            }
            phases.mark("trace");
        }
        let mut warnings: Vec<String> = evaluated
            .errors
            .iter()
            .map(|(id, e)| format!("view {id}: {e}"))
            .collect();
        warnings.extend(
            evaluated
                .missing
                .iter()
                .flat_map(|(id, gone)| gone.iter().map(move |g| format!("view {id}: {g}"))),
        );
        // The views drawn: a hidden one (mitcad#2620) is worked out, so
        // that the views from it follow it, but not drawn; `drawn_at`
        // maps an index into `evaluated.views` to its index among those
        // drawn.
        let drawn_at = drawing_view_zones::drawn_at(sheet, &evaluated);
        // The sections' lines, the details' circles and the auxiliary views'
        // arrows, each on its parent.
        let marks = drawing_view_zones::sheet_marks(drawing, sheet, &evaluated, &drawn_at);
        // The holes of the bodies shown, for the automatic annotations;
        // each view tags those of the bodies it shows.
        let mut holes: Vec<HoleInput> = Vec::new();
        if sheet.annotations.dimensions || sheet.annotations.hole_table {
            let threads = super::drawing::drawing_threads(self);
            // The holes of each body shown (indices into `holes`).
            let mut of_body: Vec<Vec<usize>> = Vec::new();
            for s in &evaluated.shown {
                let start = holes.len();
                holes.extend(self.shown_holes(s, &threads, &mut warnings));
                // The diameters with a tolerance of their own (mitcad#8219);
                // a tapped hole's size is its thread's.
                for h in holes[start..].iter_mut().filter(|h| h.thread.is_none()) {
                    h.size_words = h
                        .hole
                        .face
                        .as_ref()
                        .and_then(|face| self.hole_size_words(face, h.hole.diameter, units));
                }
                of_body.push((start..holes.len()).collect());
            }
            for (id, own) in &evaluated.view_shown {
                if let Some(&i) = evaluated.index_of.get(id) {
                    evaluated.views[i].holes = Some(
                        own.iter()
                            .flat_map(|b| of_body[*b].iter().copied())
                            .collect(),
                    );
                }
            }
        }
        phases.mark("holes");
        let retrieving = sheet.views.iter().any(|v| v.retrieved_dimensions);
        let all_sketch_dimensions =
            if (sheet.annotations.sketch_dimensions || retrieving) && drawing.component.is_root() {
                self.sketch_dimensions()
            } else {
                Vec::new()
            };
        // The views' annotations, centre marks and retrieved dimensions,
        // and the sheet's text notes; a broken one is a warning.
        let annotated = self.annotate_sheet(
            drawing,
            si,
            &evaluated,
            units,
            &all_sketch_dimensions,
            title,
        );
        warnings.extend(annotated.warnings.iter().cloned());
        warnings.extend(assembly_instructions::sheet_warnings(drawing, si));
        phases.mark("annotations");
        // The sheet's own sketch dimensions (File › Export Drawing's), but
        // those a view retrieved already (mitcad#717: once each); each
        // where the placements of the bodies its sketch shapes put it
        // (mitcad#744), as it is when the sheet shows none of them.
        let sketch_dimensions: Vec<compose::SketchDimension> =
            if sheet.annotations.sketch_dimensions {
                let placements = self.sketch_placements(drawing.component, &evaluated.shown);
                let mut out = Vec::new();
                for (i, (sketch, d)) in all_sketch_dimensions.iter().enumerate() {
                    if annotated.retrieved.contains(&i) {
                        continue;
                    }
                    let mut placed = placements
                        .iter()
                        .filter(|(f, _)| f == sketch)
                        .map(|(_, t)| super::drawing_annotations::placed_dimension(d, t))
                        .peekable();
                    if placed.peek().is_none() {
                        out.push(d.clone());
                    } else {
                        out.extend(placed);
                    }
                }
                out
            } else {
                Vec::new()
            };
        // Those with a tolerance of their own in the annotations' words
        // (mitcad#8219).
        let sketch_words = sketch_dimensions
            .iter()
            .enumerate()
            .filter(|(_, d)| d.tolerance().is_some())
            .map(|(i, d)| {
                let units = super::annotations::Units::of_sheet(units);
                let words =
                    super::drawing_annotations::retrieved_words(d, units, &drawing.defaults);
                (i, words)
            })
            .collect();
        let mut bodies: Vec<String> = Vec::new();
        // With those a view alone hides (mitcad#6258): only their lines go.
        let hidden = evaluated
            .view_listed
            .values()
            .flatten()
            .filter(|l| l.hidden)
            .map(|l| &l.shown);
        for s in evaluated.shown.iter().chain(hidden) {
            if !bodies.contains(&s.name) {
                bodies.push(s.name.clone());
            }
        }
        // The title block's scale: the first base view's, or the one chosen
        // for a sheet without views (`sheet_scale`, mitcad#8198), as the
        // notes' `{scale}` (mitcad#5145).
        let scale = super::drawing_templates::title_scale(sheet);
        let mut info = TitleInfo {
            // An architectural scale as it was chosen (mitcad#5022).
            scale_text: sheet.sheet_scale_notation(),
            title: sheet
                .title_block
                .title
                .clone()
                .unwrap_or_else(|| self.drawing_title(drawing, title)),
            number: sheet.title_block.number.clone(),
            author: sheet.title_block.author.clone(),
            bodies,
            date: sheet.title_block.date.clone().unwrap_or_else(today),
            page: (drawing.sheets.len() > 1)
                .then(|| format!("{}/{}", si + 1, drawing.sheets.len())),
            template: None,
        };
        // A template's fields filled in from the design (mitcad#707 phase
        // 4, `drawing_templates.rs`).
        info.template = self.filled_template(drawing, si, title, scale, units);
        // Its fields' parameters the design lacks (mitcad#2483): their
        // references stand on the sheet as written.
        let missing = self.missing_title_parameters(sheet);
        if !missing.is_empty() {
            warnings.push(format!(
                "title block: {}",
                super::drawing_annotations::missing_parameters_message(&missing)
            ));
        }
        phases.mark("title");
        let title_fields = super::drawing_templates::title_fields(&info);
        // The views drawn, with the holes they tag.
        let mut drawn_views: Vec<PlacedView> = evaluated
            .views
            .iter()
            .zip(&drawn_at)
            .filter(|(_, at)| at.is_some())
            .map(|(v, _)| v.clone())
            .collect();
        // Show Zone in Label (mitcad#6959): each label that names a zone, as
        // drawn and as the `drawing` query gives its box.
        let zones = drawing_view_zones::label_zones(self, drawing, sheet, &drawn_views, &marks);
        for (id, zone) in &zones {
            let Some(&i) = evaluated.index_of.get(id) else {
                continue;
            };
            let label = sheet.label_in_zone(*id, &drawing.defaults, si, zone);
            let drawn = drawn_at[i].and_then(|at| drawn_views.get_mut(at));
            for view in evaluated.views.get_mut(i).into_iter().chain(drawn) {
                view.label.clone_from(&label);
            }
        }
        let SheetMarks {
            sections,
            section_views,
            details,
            detail_views,
            arrows,
            arrow_views,
        } = marks;
        let content = SheetContent {
            views: drawn_views,
            sections,
            details,
            arrows,
            holes,
            sketch_dimensions,
            sketch_words,
            // Under the views' annotations, the boxes of a page of assembly
            // instructions (mitcad#7285).
            annotations: assembly_instructions::boxes(sheet)
                .into_iter()
                .chain(annotated.groups)
                .collect(),
        };
        // Where each section's letters stand on the sheet (mitcad#3466: a
        // drag picks and moves one).
        let letters: BTreeMap<u32, [P2; 2]> = content
            .sections
            .iter()
            .zip(&section_views)
            .filter_map(|(mark, id)| {
                compose::section_letters(&content.views, mark).map(|at| (*id, at))
            })
            .collect();
        // Where each detail's letter stands (mitcad#4635: a drag moves it
        // as a section's).
        let detail_letters: BTreeMap<u32, P2> = content
            .details
            .iter()
            .zip(&detail_views)
            .filter_map(|(mark, id)| {
                content
                    .views
                    .get(mark.on)
                    .map(|v| (*id, compose::detail_letter_at(v, mark)))
            })
            .collect();
        // And its line's corners and arrows, which a drag moves
        // (mitcad#3954).
        let handles: BTreeMap<u32, compose::SectionHandles> = content
            .sections
            .iter()
            .zip(&section_views)
            .filter_map(|(mark, id)| {
                compose::section_handles(&content.views, mark).map(|h| (*id, h))
            })
            .collect();
        // Each auxiliary view's viewing arrow and its letter on its parent
        // (mitcad#5184), which a drag moves as a section's.
        let view_arrows: BTreeMap<u32, compose::ViewArrowPlace> = content
            .arrows
            .iter()
            .zip(&arrow_views)
            .filter_map(|(mark, id)| {
                compose::view_arrow_place(&content.views, mark).map(|a| (*id, a))
            })
            .collect();
        let setup = SheetSetup {
            size: sheet.size,
            orientation: sheet.orientation,
            projection: sheet.projection,
            // Its Line Widths (mitcad#4683): the sheet, print and every
            // export draw its pens with them.
            widths: mitcad_model_drawing::sheet::LineWidths::of_drawing(&drawing.defaults),
        };
        let mut composed = compose::render(
            &setup,
            &sheet.annotations,
            units,
            &info,
            scale,
            &content,
            warnings,
        );
        // The views of linked designs' drawings (mitcad#3661), drawn in
        // their designs and moved to their places; one that cannot be
        // keeps its place and says why.
        let mut linked = BTreeMap::new();
        for view in sheet.linked.iter().filter(|l| !l.hidden) {
            let drawn = drawing_linked::linked_drawn(self, view, None);
            match &drawn {
                Ok(d) => {
                    composed
                        .sheet
                        .groups
                        .extend(drawing_linked::placed_groups(view, d));
                    // Its strokes left off where it is shaded with Edges
                    // off, for the DXF's and the DWG's line work
                    // (mitcad#4720).
                    composed
                        .kept_strokes
                        .extend(drawing_linked::placed_kept_strokes(view, d));
                    for w in &d.warnings {
                        composed.warnings.push(format!("view {}: {w}", view.id));
                    }
                }
                Err(e) if e != NOT_CACHED => {
                    composed.warnings.push(format!("view {}: {e}", view.id));
                }
                Err(_) => {}
            }
            linked.insert(view.id, drawn);
        }
        phases.mark("compose");
        Ok(SheetDrawn {
            composed,
            evaluated,
            annotations: annotated.entries,
            title_fields,
            model_items: annotated.model_items,
            letters,
            detail_letters,
            handles,
            view_arrows,
            zones,
            linked,
        })
    }

    fn drawings_json(&self) -> Value {
        let list: Vec<Value> = self
            .drawings()
            .iter()
            .map(|d| {
                // Its views out of date with what they stand for
                // (mitcad#3649), for the rows and the sheets' tabs.
                let reviews = drawing_review::drawing_reviews(self, d);
                // A cut sheet (mitcad#853): its material's size and its
                // parts as its sheet's views.
                let sheets: Vec<Value> = match &d.cut_sheet {
                    Some(cut) if let Some(plan) = &cut.saw => {
                        super::cut_sheets::saw::listed(self, plan)
                    }
                    Some(cut) => vec![json!({
                        "name": d.sheets.first().map_or("Sheet1", |s| s.name.as_str()),
                        "size": super::cut_sheets::listed_size(self, cut),
                        "views": cut.parts.len(),
                    })],
                    None => d.sheets.iter().enumerate().map(|(si, s)| {
                        let mut contents: Vec<Value> = s
                            .views
                            .iter()
                            .map(|v| {
                                let mut row =
                                    sheet_view_row(s, v, d.defaults.decimal_separator);
                                // A base view of a Display State
                                // (mitcad#5547): its name, and whether
                                // the design no longer has it, for the
                                // Drawings card's mark.
                                match &v.subject {
                                    Some(Subject::DisplayState { name }) => {
                                        row["display_state"] = json!(name);
                                        if self.display_state(name).is_none() {
                                            row["display_state_gone"] = json!(true);
                                        }
                                    }
                                    // A model space view (mitcad#5591):
                                    // the Drawings card names it Model
                                    // Space View, as its panel does, by
                                    // its number (mitcad#6105).
                                    Some(Subject::ModelSpace { .. }) => {
                                        row["model_space"] = json!(true);
                                        row["model_space_number"] = json!(v.model_space_number);
                                    }
                                    // Of a Flat Pattern: no projected view
                                    // (mitcad#6966).
                                    Some(Subject::FlatPattern { .. }) => {
                                        row["flat_pattern"] = json!(true);
                                    }
                                    _ => {}
                                }
                                row
                            })
                            .collect();
                        drawing_review::add_review(&mut contents, s, &reviews);
                        contents.extend(s.linked.iter().map(|l| json!({
                            // A linked drawing view (mitcad#3661).
                            "view": l.id,
                            "type": "linked",
                            "parent": Value::Null,
                            "letter": Value::Null,
                            "label": l.label(),
                            "hidden": l.hidden,
                            "annotations": [],
                        })));
                        json!({
                            "name": s.name,
                            "size": s.size.name(),
                            "views": s.views.len() + s.linked.len(),
                            // What the sheet holds, for the Drawings card's
                            // rows under it (mitcad#2620): whether its frame
                            // and its title block are drawn, and its views
                            // with their annotations.
                            "frame": s.template.as_ref().is_none_or(|t| t.show_frame),
                            "title_block": s.template.as_ref().is_none_or(|t| t.show_title_block),
                            "contents": contents,
                            // Its own texts, tables and drawn lines, on no
                            // view (mitcad#7451).
                            "items": super::drawing_sheet_rows::sheet_items(d, si),
                            // Its views marked out of date (mitcad#3649).
                            "out_of_date_views": drawing_review::sheet_summary(s, &reviews),
                        })
                    }).collect(),
                };
                json!({
                    "drawing": d.uid,
                    "name": d.name,
                    "kind": if d.cut_sheet.is_some() { "cut_sheet" } else { "drawing" },
                    "saw_plan": d.cut_sheet.as_ref().is_some_and(|c| c.saw.is_some()),
                    "component": d.component,
                    "component_name": self.assembly().name(d.component),
                    "exported": d.exported,
                    "sheets": sheets,
                })
            })
            .collect();
        json!(list)
    }

    fn drawing_json(&self, query: &DrawingQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&query.drawing)?;
        // A cut sheet (mitcad#853): its parts as views.
        if let Some(plan) = drawing.cut_sheet.as_ref().and_then(|c| c.saw.as_ref()) {
            return super::cut_sheets::saw::drawing_json(
                self,
                drawing,
                plan,
                query.sheet,
                query.geometry,
            );
        }
        if drawing.cut_sheet.is_some() {
            if query.sheet > 0 {
                return Err(ApiError(format!(
                    "{} has no sheet {}",
                    drawing.name, query.sheet
                )));
            }
            return Ok(self.cut_sheet_drawing_json(drawing, query.geometry, query.cutting_paths));
        }
        if query.sheet >= drawing.sheets.len() {
            return Err(ApiError(format!(
                "{} has no sheet {}",
                drawing.name, query.sheet
            )));
        }
        let draw = || noting(|| self.draw_sheet(drawing, query.sheet, query.title.as_deref()));
        // Only from the cache (mitcad#1997): a sheet that needs the kernel
        // is not drawn; its drawing and sheets are listed all the same.
        let ((drawn, notes), missed) = if query.cached {
            from_cache(draw)
        } else {
            (draw(), false)
        };
        let drawn = if missed { None } else { Some(drawn?) };
        // The shaded areas each view group starts with (mitcad#4558): by
        // their key, those the asker holds are not sent again; a cached
        // drawing that would send more than its limit goes to a job.
        let runs = match (&drawn, &query.known_shading) {
            (Some(d), Some(_)) if query.geometry => shade_runs(&d.composed.sheet),
            _ => Vec::new(),
        };
        let unsent = match (&drawn, &query.known_shading) {
            (Some(d), Some(known)) => unsent_shading(&d.composed.sheet, &runs, known),
            _ => 0,
        };
        let heavy = query.cached && query.shade_limit.is_some_and(|limit| unsent > limit);
        let (drawn, missed) = if heavy { (None, true) } else { (drawn, missed) };
        // Its views out of date with what they stand for (mitcad#3649), on
        // every sheet: worked out from the definitions and the design's
        // placements, nothing projected.
        let reviews = drawing_review::drawing_reviews(self, drawing);
        let sheets: Vec<Value> = drawing
            .sheets
            .iter()
            .enumerate()
            .map(|(si, sheet)| {
                let (width, height) = sheet.dimensions();
                // A Flat Pattern view's direction as it is drawn
                // (mitcad#2280).
                let current = self.current_sheet(drawing.component, sheet);
                let mut value = json!({
                    "name": sheet.name,
                    "size": sheet.size.key(),
                    "orientation": sheet.orientation,
                    "projection": sheet.projection,
                    "width": width,
                    "height": height,
                    "title_block": sheet.title_block,
                    "template": sheet.template.as_ref().map(|t| json!({
                        "id": t.id,
                        "name": t.name,
                        "library": t.library,
                        "choice": t.choice(),
                        // What it draws (mitcad#2325).
                        "show_frame": t.show_frame,
                        "show_title_block": t.show_title_block,
                        // Its frame marked with zones (mitcad#6959).
                        "zones": t.zones_shown(),
                        // Its own properties (mitcad#4505): Sheet… and
                        // the title block editor list them.
                        "properties": t.properties,
                        // Its revision table, null for none (mitcad#5159:
                        // Add Revision… says when it draws none).
                        "revision_table": t.revision_table,
                        // Its tables' formats by kind (mitcad#5676): a
                        // table's Apply Template Format is offered where
                        // its kind has one.
                        "table_formats": t.table_formats,
                    })),
                    "units": sheet.units,
                    // The scale chosen for the sheet itself (mitcad#8198), as
                    // it is while no base view gives it; null for none.
                    "chosen_scale": sheet.chosen_scale.as_ref().map(|c| json!({
                        "scale": c.scale,
                        "scale_text": c.text(),
                    })),
                    "annotations": sheet.annotations,
                    "views": current
                        .views
                        .iter()
                        .map(|v| view_json(&current, v, drawing.defaults.decimal_separator))
                        .collect::<Vec<_>>(),
                    // Its views marked out of date, for its tab (mitcad#3649).
                    "out_of_date_views": drawing_review::sheet_summary(sheet, &reviews),
                });
                // What page of assembly instructions it is (mitcad#7285).
                if let Some(page) = assembly_instructions::page_json(self, drawing, sheet) {
                    value["page"] = page;
                }
                // The views of linked designs' drawings (mitcad#3661) among
                // its views: drawn, or why not, on the sheet drawn.
                if let Some(views) = value["views"].as_array_mut() {
                    drawing_review::add_review(views, sheet, &reviews);
                    drawing_hidden_bodies::add_names(self, drawing.component, views);
                    // Each one's step of its explode view (mitcad#7285).
                    drawing_explode_step::add_numbers(self, views);
                    // The edges they leave out one by one (mitcad#6952).
                    let units = self.notes_units(drawing, &current);
                    drawing_hidden_edges::add_hidden_edges(self, drawing, &current, units, views);
                    for view in &sheet.linked {
                        let state = drawn
                            .as_ref()
                            .filter(|_| si == query.sheet)
                            .and_then(|d| d.linked.get(&view.id));
                        views.push(drawing_linked::linked_view_json(self, view, state));
                    }
                }
                // The views on other sheets whose line, circle or arrow it
                // draws (mitcad#6961), when there are any: each as on its own
                // sheet (`sheet`), with its marks here.
                let callouts: Vec<Value> = sheet
                    .children_elsewhere()
                    .filter_map(|e| {
                        let home =
                            self.current_sheet(drawing.component, drawing.sheets.get(e.sheet)?);
                        let view = home.view(e.view.id)?;
                        let mut row = view_json(&home, view, drawing.defaults.decimal_separator);
                        row["sheet"] = json!(e.sheet);
                        row["box"] = Value::Null;
                        if si == query.sheet
                            && let Some(drawn) = &drawn
                        {
                            callout_fields(&mut row, view, drawn, drawing.defaults.label_height());
                        }
                        Some(row)
                    })
                    .collect();
                if !callouts.is_empty() {
                    value["callouts"] = json!(callouts);
                }
                // Its hatching per body and occurrence (mitcad#3135), when
                // it chose any.
                if !sheet.hatches.is_empty() {
                    value["hatches"] = json!(sheet.hatches);
                }
                if si == query.sheet
                    && let Some(drawn) = &drawn
                {
                    let evaluated = &drawn.evaluated;
                    if let Some(views) = value["views"].as_array_mut() {
                        for view in views {
                            let id = view["id"].as_u64().unwrap_or(0) as u32;
                            // A hidden view (mitcad#2620) has no box on
                            // the sheet: nothing of it is drawn or picked.
                            let hidden = sheet.view(id).is_some_and(|v| v.hidden);
                            if let Some(e) = evaluated.errors.get(&id) {
                                // A view that cannot be drawn keeps a box
                                // at its place, to be picked and deleted.
                                view["error"] = json!(e);
                                view["broken"] = json!(true);
                                if !hidden {
                                    let p = sheet.view(id).map_or([0.0, 0.0], |v| v.place);
                                    let h = BROKEN_BOX / 2.0;
                                    view["box"] =
                                        json!([[p[0] - h, p[1] - h], [p[0] + h, p[1] + h]]);
                                }
                            }
                            // What of its chosen bodies is gone
                            // (mitcad#1293).
                            if let Some(gone) = evaluated.missing.get(&id) {
                                view["warnings"] = json!(gone);
                            }
                            if hidden {
                                view["box"] = Value::Null;
                                continue;
                            }
                            if let Some(i) = evaluated.index_of.get(&id) {
                                let b = evaluated.views[*i].sheet_box();
                                // One that hides all it would draw
                                // (mitcad#6258) keeps a box at its place, as
                                // a broken one, so that its menu shows it
                                // again.
                                view["box"] =
                                    if b.is_empty() && evaluated.view_listed.contains_key(&id) {
                                        let p = sheet.view(id).map_or([0.0, 0.0], |v| v.place);
                                        let h = BROKEN_BOX / 2.0;
                                        json!([[p[0] - h, p[1] - h], [p[0] + h, p[1] + h]])
                                    } else if b.is_empty() {
                                        Value::Null
                                    } else {
                                        json!([b.min, b.max])
                                    };
                                // The id of the group of its lines
                                // (mitcad#1997: drawn scaled while its
                                // new scale is worked out).
                                view["group"] = json!(evaluated.views[*i].id);
                                // Whether it sees a thread its symbols draw
                                // (mitcad#4690): its panel offers Thread
                                // Symbols only then.
                                view["threaded"] = json!(evaluated.threaded.contains(&id));
                                // Its label's box, which a drag moves
                                // (mitcad#1909).
                                if let Some(label) = evaluated.views[*i].label_group() {
                                    let b = mitcad_model_drawing::annotate::group_bounds(&label);
                                    view["label_box"] = json!([b.min, b.max]);
                                }
                                // The zone it names (mitcad#6959), null
                                // when it names none.
                                view["zone"] = json!(drawn.zones.get(&id));
                                // And its anchor, which Snap to Grid puts
                                // on the sheet's grid (mitcad#4635).
                                if let Some(at) = evaluated.views[*i].label_at() {
                                    view["label_at"] = json!(at);
                                }
                                // Its letters, line and arrow on its parent.
                                if let Some(v) = sheet.view(id) {
                                    callout_fields(view, v, drawn, drawing.defaults.label_height());
                                }
                                // A Flat Pattern view's blank, bends and
                                // bend lines (mitcad#2280).
                                let flat = evaluated.view_shown.get(&id).and_then(|own| {
                                    own.iter()
                                        .filter_map(|k| evaluated.shown.get(*k))
                                        .find(|s| s.flat)
                                });
                                if let Some(s) = flat {
                                    let placed = &evaluated.views[*i];
                                    let notes = matches!(
                                        sheet.subject(id),
                                        Subject::FlatPattern {
                                            bend_notes: true,
                                            ..
                                        }
                                    );
                                    view["flat_pattern"] = self.flat_view_json(
                                        s,
                                        &placed.spec,
                                        &placed.map,
                                        [placed.bounds.width(), placed.bounds.height()],
                                        notes,
                                        self.notes_units(drawing, sheet),
                                        // Its body's Tangent Edges in the
                                        // view (mitcad#5719, mitcad#5158).
                                        sheet.body_lines(id, s.body, &s.path).1,
                                    );
                                }
                            }
                        }
                    }
                    // An architectural scale as it was chosen (mitcad#5022).
                    value["scale"] = json!(
                        sheet
                            .sheet_scale_notation()
                            .unwrap_or_else(|| scale_text(drawn.composed.scale))
                    );
                    value["warnings"] = json!(drawn.composed.warnings);
                    value["annotations"] = json!(drawn.annotations);
                    value["model_items"] = json!(drawn.model_items);
                    value["title_fields"] = json!(drawn.title_fields);
                    // What the title block editor edits (mitcad#1625): the
                    // template's frame, the block's box on the sheet and its
                    // layout (the ISO template's for the simple block).
                    let editable = super::drawing_templates::editable_template(sheet);
                    let (frame_min, frame_max) = editable.frame(width, height);
                    let (box_min, box_max) = editable.title_box(width, height);
                    value["frame"] = json!([frame_min, frame_max]);
                    value["title_box"] = json!([box_min, box_max]);
                    value["title_block_layout"] = json!(editable.title_block);
                    // Its revision table, or null (mitcad#5159): the
                    // editor's Revision table starts from it.
                    value["revision_table_layout"] = json!(editable.revision_table);
                    if query.geometry {
                        value["groups"] = match &query.known_shading {
                            Some(known) => groups_json_known(&drawn.composed.sheet, &runs, known),
                            None => groups_json(&drawn.composed.sheet),
                        };
                        value["pens"] = pens_json(&drawn.composed.sheet.widths);
                        value["annotation_colors"] = annotation_colors_json();
                        if query.drafting_drawn {
                            drafting_groups_left_empty(&mut value);
                        }
                    }
                }
                value
            })
            .collect();
        let mut answer = json!({
            "drawing": drawing.uid,
            "name": drawing.name,
            "component": drawing.component,
            "component_name": self.assembly().name(drawing.component),
            "sheet": query.sheet,
            "sheets": sheets,
            // Its revision table (mitcad#707 phase 4).
            "revisions": drawing.revisions,
            "next_revision": mitcad_model_drawing::template::next_revision_letter(&drawing.revisions),
            // What a feature control frame can refer to: the letters of the
            // model's datum labels and the drawings' (mitcad#717).
            "datum_letters": self.all_datum_letters(),
            // Its dimensions' and annotations' own unless they have one
            // (mitcad#729): null for the engine's decimals, 3.5 mm.
            "decimals": drawing.defaults.decimals,
            "text_height": drawing.defaults.text_height,
            // Its dimensioning standard (mitcad#2047).
            "standard": drawing.defaults.standard,
            // Its Drawing Settings (mitcad#3466): null for the defaults.
            "center_pattern": drawing.defaults.center_pattern,
            "center_reach": drawing.defaults.center_reach,
            "letter_gap": drawing.defaults.letter_gap,
            "sections_along_line": drawing.defaults.sections_along_line,
            "drag_box": drawing.defaults.drag_box,
            // Its Decimal Separator (mitcad#4118): `point` or `comma`.
            "decimal_separator": drawing.defaults.decimal_separator,
            // Its grid's step and Snap to Grid (mitcad#4137): the step is
            // given even while it is left out.
            "grid": drawing.defaults.grid_step(),
            "snap_grid": drawing.defaults.snap_grid,
            // Its View Label Height (mitcad#4360): null for 5 mm.
            "label_height": drawing.defaults.label_height,
            // Its Extension Line Gap (mitcad#4359): null for 1 mm.
            "extension_gap": drawing.defaults.extension_gap,
            // Its Paper Units (mitcad#4580): null follows the sheet's.
            "paper_units": drawing.defaults.paper_units.map(|u| u.symbol()),
            // Its Line Widths (mitcad#4683): the set, its Custom widths
            // (null for ISO 128's) and the widths it draws with now.
            "line_widths": drawing.defaults.line_widths,
            "thin_width": drawing.defaults.thin_width,
            "thick_width": drawing.defaults.thick_width,
            "extra_thick_width": drawing.defaults.extra_thick_width,
            // Its Length Display and Fraction Precision (mitcad#5022): the
            // precision is given even while it is left out.
            "length_display": drawing.defaults.length_display.name(),
            "fraction_precision": drawing.defaults.fraction_precision(),
            "widths": drawing.defaults.line_widths(),
            // Its Alternate Units (mitcad#8119): null while off.
            "alternate_units": drawing.defaults.alternate_units,
            // Its New Dimension Color (mitcad#6704): null for none.
            "dimension_color": drawing.defaults.dimension_color,
            // Center Dimension Text (mitcad#7441).
            "center_dimension_text": drawing.defaults.center_dimension_text,
            // Its inspection items over all its sheets (mitcad#6963): what
            // a fiducial can show.
            "inspection": super::drawing_annotations::inspection_items_json(drawing),
            // Its 2D drafting's unit and formats (mitcad#4900): the unit
            // the `drafting_*` commands and queries take and give lengths
            // of its model space in.
            "drafting_units": drawing.drafting.units(),
        });
        // The assembly instructions it is (mitcad#7285).
        if let Some(made) = assembly_instructions::instructions_json(drawing) {
            answer["instructions"] = made;
        }
        // Its 2D drafting snaps and guides (`drafting_snap_settings`), read
        // or not: the state of the toggles F3, F8, F10 and F11 and their
        // buttons (owner's decisions of 14.12.2026).
        let drafting_snaps = match (drawing.drafting.get(), drawing.drafting.referring()) {
            (Some(d), _) => d.header.snaps.clone(),
            (None, Some(saved)) => saved.header.snaps.clone(),
            (None, None) => Default::default(),
        };
        answer["drafting_snaps"] = json!(drafting_snaps);
        // The DXF version its 2D drafting is written in by default
        // (mitcad#5131): its own `$ACADVER` (AC1027 for a new drawing);
        // null while it is not read.
        answer["drafting_dxf_version"] = json!(
            drawing
                .drafting
                .get()
                .map(mitcad_model::drafting::dxf::version)
        );
        if missed {
            answer["uncached"] = json!(true);
            // Drawn from the cache but too much shading to send now
            // (mitcad#4558): how many shaded areas, for the log.
            if heavy {
                answer["shaded_areas"] = json!(unsent);
            }
            return Ok(answer);
        }
        // The drawn sheet's views' projections, for the log (mitcad#1033).
        Ok(with_projections(answer, &notes))
    }
}

/// The view `add_drawing_view` would add, worked out as the command does
/// it and placed, nothing kept (mitcad#5931).
pub(super) struct AddedView {
    /// The drawing with the view in it.
    pub(super) drawing: Drawing,
    pub(super) id: u32,
    /// Its place before the grid and its line: where its box's middle at
    /// `at` puts it.
    pub(super) raw_place: P2,
    /// The grid step its place was snapped to, when it was.
    pub(super) grid: Option<f64>,
    pub(super) motion: AddedMotion,
    /// Said when it does not fit the sheet at the scale chosen for it
    /// (mitcad#6948).
    pub(super) unfit: Option<String>,
}

impl AddViewCommand {
    /// The sheet it adds to.
    pub(super) fn sheet_index(&self) -> usize {
        self.sheet
    }

    /// Where it asks the view's middle (a detail's centre) to go.
    pub(super) fn asked_at(&self) -> Option<P2> {
        self.at
    }
}

/// How a view about to be added moves with the place asked for
/// (mitcad#5931).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum AddedMotion {
    /// Wherever it is asked for.
    Free,
    /// Along a line through its place only (a unit direction on the
    /// sheet): kept in line with its parent.
    Along(P2),
    /// Not at all: a revolved cross-section on its line.
    Fixed,
}

/// The view `command` would add (mitcad#5931, `drawing_view_preview`):
/// worked out and placed as `add_drawing_view` does it, with its projection
/// (from the cache when it is there, so that the command after it projects
/// nothing again) and the projections asked for; nothing is kept. Nothing
/// of the sheet is shaded for it: a view's shading is no part of its
/// projection's key. With `cached`, None when a projection the cache does
/// not hold would be needed.
pub(super) fn preview_added_view<K: Kernel>(
    doc: &Document<K>,
    command: &AddViewCommand,
    cached: bool,
) -> Result<Option<(AddedView, PlacedView, Vec<ProjectionNote>)>, ApiError> {
    // The command's own refusals.
    let drawing = doc.find_drawing(&command.drawing)?;
    if drawing.cut_sheet.is_some() {
        return Err(ApiError(format!(
            "{} is a cut sheet: it takes parts (add_cut_sheet_parts), not views",
            command.drawing
        )));
    }
    if let Some(parent) = command.parent
        && drawing.find_linked(parent).is_some()
    {
        return Err(ApiError(LINKED_IS_ITS_DRAWINGS.to_owned()));
    }
    let work = || -> Result<(AddedView, PlacedView), ApiError> {
        let mut phases = Phases::new(|| format!("preview a view on {}", command.drawing));
        let mut added = doc.define_added_view(command, &mut phases)?;
        let si = command.sheet;
        for view in &mut added.drawing.sheets[si].views {
            if let Some(style) = view.style.as_mut() {
                style.shaded = false;
            }
        }
        let placed = doc.placed_view(&added.drawing, si, added.id)?;
        phases.mark("project");
        Ok((added, placed))
    };
    let ((worked, missed), notes) = noting(|| {
        if cached {
            from_cache(work)
        } else {
            (work(), false)
        }
    });
    if missed {
        return Ok(None);
    }
    let (added, placed) = worked?;
    Ok(Some((added, placed, notes)))
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait DrawingsLocal<K: Kernel> {
    /// A drawing laid out as File › Export Drawing lays one out (`layout`:
    /// `export_drawing`'s fields without `path` and `format`), numbered as
    /// the one laid out last (`exported`, mitcad#725), with the layout's
    /// warnings.
    fn laid_out(&self, layout: &Value) -> Result<(Drawing, Vec<String>), ApiError>;

    fn add_drawing_command(&mut self, c: AddDrawingCommand) -> Result<Value, ApiError>;

    fn add_view_command(&mut self, c: AddViewCommand) -> Result<Value, ApiError>;

    /// `add_drawing_view`'s view worked out as the command places it, on
    /// the grid and in line with its parent, nothing kept (mitcad#5931):
    /// the command, the `drawing_view_preview` query and `drawing_snap`'s
    /// answer for a placing click (mitcad#5970) share it.
    fn define_added_view(
        &self,
        c: &AddViewCommand,
        phases: &mut Phases,
    ) -> Result<AddedView, ApiError>;

    /// Where a new projected or section view's middle goes when no point
    /// is given, and the way away from its parent: beside its parent on its
    /// side, 15 mm of paper apart. A section goes on the side it is seen
    /// from in third angle projection, on the other side in first angle.
    fn beside_parent(
        &self,
        drawing: &Drawing,
        si: usize,
        id: u32,
        size: P2,
    ) -> Result<(P2, P2), ApiError>;

    fn edit_view_command(&mut self, c: EditViewCommand) -> Result<Value, ApiError>;

    /// A view worked out with its sheet (its box in view coordinates and,
    /// through its map, on the sheet).
    fn placed_view(&self, drawing: &Drawing, si: usize, id: u32) -> Result<PlacedView, ApiError>;

    /// The instances of the bodies under a component, in its coordinates,
    /// with whether each is shown there (the body and the occurrences
    /// below the component).
    fn placements_in(&self, component: ComponentUid) -> Result<Vec<(Placement, bool)>, String>;

    fn keyed(&self, shown: &[Shown]) -> Vec<(BodyUid, u128, Transform)>;

    /// A shaded view's faces: the bodies' triangles seen along the view,
    /// the farthest first, each in its body's (or face's) display colour
    /// lit by how squarely the surface faces the eye at its corners
    /// (mitcad#2660); a section's without what its plane takes away.
    /// The bodies `light` tells (none when it is empty) shaded light: what
    /// is in place already in a view of one step of an explode view
    /// (mitcad#7285).
    fn shaded(
        &self,
        shown: &[Shown],
        spec: &ViewSpec,
        light: &[bool],
    ) -> Result<Arc<Shading>, String>;

    /// The scale of ISO 5455 at which a base view fits its sheet
    /// ([`fitting_scale`]) from the boxes of its bodies seen along it
    /// (mitcad#1997), at their explode places in a view of an explode view:
    /// nothing is projected, so that the view is projected once, at that
    /// scale. An empty body's box and an unbounded one (mitcad#6948) count
    /// for nothing. None for another view, one with breaks, one without a
    /// box to measure, or a kernel that measures none.
    fn box_fitting_scale(&self, drawing: &Drawing, si: usize, id: u32) -> Option<FittedScale>;

    /// A sheet's views worked out inside the command that changed them
    /// (mitcad#1997): their projections at their final scales are then in
    /// the cache for the sheet drawn after it, and the work is the
    /// command's job (its progress, its Cancel). A Cancel meanwhile
    /// rejects the command.
    fn project_sheet(&self, drawing: &Drawing, si: usize) -> Result<(), ApiError>;

    /// Rejects the command whose job was cancelled (mitcad#1997).
    fn drawing_stop(&self) -> Result<(), ApiError>;

    /// The placement of the occurrences `path` (from the drawing's
    /// component) in that component's coordinates (mitcad#3661); the
    /// identity for the component itself, None when it is not placed.
    fn frame_of_path(&self, component: ComponentUid, path: &[OccurrenceUid]) -> Option<Transform>;

    /// What turns a view's bodies from the drawing's component's
    /// coordinates into its frame's (mitcad#3661): the inverse of its
    /// occurrence's placement for a view oriented in its component, None
    /// for one in the assembly's.
    fn frame_back(
        &self,
        component: ComponentUid,
        sheet: &DrawingSheet,
        id: u32,
    ) -> Option<Transform>;

    /// A base view's direction from the 3D view's camera (mitcad#3661):
    /// its vectors in the design's coordinates turned into those of the
    /// frame `frame` of a view of `subject` in the drawing's component.
    fn camera_direction(
        &self,
        component: ComponentUid,
        subject: &Subject,
        frame: ViewFrame,
        camera: Camera,
    ) -> Result<ViewDirection, ApiError>;
}

impl<K: Kernel> DrawingsLocal<K> for Document<K> {
    fn laid_out(&self, layout: &Value) -> Result<(Drawing, Vec<String>), ApiError> {
        let (options, bodies) = layout_options(layout)?;
        let auto = self.auto_drawing(&options, &bodies)?;
        let mut drawing = auto.drawing;
        // What its views' bodies stand for (mitcad#3649): the whole design
        // as shown, or the bodies chosen (one sheet per body is a choice).
        let whole = bodies.is_empty() && !options.per_body;
        drawing_review::laid_out_scopes(self, &mut drawing, whole);
        // A kept drawing is dated when it is drawn, unless dated.
        if options.date.is_none() {
            for sheet in &mut drawing.sheets {
                sheet.title_block.date = None;
            }
        }
        drawing.exported = self
            .drawings()
            .iter()
            .map(|d| d.exported)
            .max()
            .unwrap_or(0)
            + 1;
        Ok((drawing, auto.warnings))
    }

    fn add_drawing_command(&mut self, c: AddDrawingCommand) -> Result<Value, ApiError> {
        let component = match &c.component {
            Some(text) => self.component_by_ref(text)?,
            None => ComponentUid::ROOT,
        };
        let mut warnings = Vec::new();
        let mut drawing = match &c.layout {
            Some(layout) => {
                if !component.is_root() {
                    return Err(ApiError(
                        "an export's layout is of the design: add it to the root's drawings"
                            .to_owned(),
                    ));
                }
                let (drawing, laid_out_warnings) = self.laid_out(layout)?;
                warnings = laid_out_warnings;
                drawing
            }
            None => Drawing {
                uid: mitcad_model_drawing::def::DrawingUid(0),
                name: String::new(),
                component,
                sheets: vec![DrawingSheet::new("Sheet1").into()],
                revisions: Vec::new(),
                exported: 0,
                defaults: DrawingDefaults::default(),
                cut_sheet: None,
                instructions: None,
                drafting: Default::default(),
            },
        };
        drawing.component = component;
        drawing.defaults.decimals = c.decimals;
        drawing.defaults.text_height = c.text_height;
        if let Some(name) = &c.name {
            drawing.name = name.clone();
        }
        // A template's own sheet size and projection method unless they
        // are given (mitcad#725: ISO first angle, ANSI third angle).
        let template = resolve_template(&c.template)?;
        let size = c.size.or_else(|| {
            template
                .as_ref()
                .and_then(|t| t.as_ref().and_then(|t| t.size))
        });
        // A laid out drawing keeps its layout's projection: its views are
        // placed by it.
        let projection = c.projection.or_else(|| {
            template
                .as_ref()
                .filter(|_| c.layout.is_none())
                .and_then(|t| t.as_ref().and_then(|t| t.projection))
        });
        // The standard given, else the template's (mitcad#2047: ANSI's is
        // ASME), else ISO.
        drawing.defaults.standard = c
            .standard
            .or_else(|| {
                template
                    .as_ref()
                    .and_then(|t| t.as_ref().and_then(|t| t.standard))
            })
            .unwrap_or_default();
        // The New Dimension Color given, else the template's (mitcad#6704),
        // else none.
        drawing.defaults.dimension_color = c.dimension_color.unwrap_or_else(|| {
            template
                .as_ref()
                .and_then(|t| t.as_ref().and_then(|t| t.dimension_color))
        });
        for sheet in &mut drawing.sheets {
            set_fields(
                sheet,
                &None,
                size,
                c.orientation,
                projection,
                &c.title_block,
                &c.units,
                c.annotations,
                template.clone(),
            )?;
        }
        let uid = self.add_drawing(drawing)?;
        let added = self.find_drawing(&uid.to_string())?;
        Ok(json!({
            "drawing": uid,
            "name": added.name,
            "component": component,
            "sheets": added.sheets.len(),
            "warnings": warnings,
        }))
    }

    fn add_view_command(&mut self, c: AddViewCommand) -> Result<Value, ApiError> {
        let mut phases = Phases::new(|| format!("add view to {}", c.drawing));
        let added = self.define_added_view(&c, &mut phases)?;
        let si = c.sheet;
        let id = added.id;
        let changed = added.drawing;
        // Its sheet worked out as it is drawn next, in this command's job
        // (mitcad#1997).
        self.project_sheet(&changed, si)?;
        phases.mark("sheet");
        let uid = changed.uid;
        let label = match changed.model_space_number(id) {
            Some(n) => format!("Add Model Space View {n} to {}", changed.name),
            None => format!("Add view {id} to {}", changed.name),
        };
        self.set_drawing(uid, label, changed)?;
        phases.mark("store");
        let mut answer = json!({"drawing": uid, "sheet": si, "view": id});
        // Fit the Sheet found no scale at which it fits (mitcad#6948).
        if let Some(unfit) = added.unfit {
            answer["warnings"] = json!([unfit]);
        }
        Ok(answer)
    }

    fn define_added_view(
        &self,
        c: &AddViewCommand,
        phases: &mut Phases,
    ) -> Result<AddedView, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let si = c.sheet;
        let sheet = old
            .sheets
            .get(si)
            .ok_or_else(|| ApiError(format!("{} has no sheet {si}", old.name)))?;
        let id = old.next_view_id();
        if c.subject.is_some() && c.kind != ViewType::Base {
            return Err(ApiError("only a base view has a subject".to_owned()));
        }
        if c.edge.is_some() && c.kind != ViewType::Auxiliary {
            return Err(ApiError(
                "only an auxiliary view is taken square to an edge".to_owned(),
            ));
        }
        if (c.frame.is_some() || c.camera.is_some()) && c.kind != ViewType::Base {
            return Err(ApiError(
                "only a base view is oriented in a frame of its own; the others take their base \
                 view's"
                    .to_owned(),
            ));
        }
        if c.camera.is_some() && c.direction.is_some() {
            return Err(ApiError(
                "a base view takes either a direction or the camera's, not both".to_owned(),
            ));
        }
        let mut frame = ViewFrame::Assembly;
        let parent_of = |parent: Option<u32>| parent_view(sheet, parent);
        let asked = c
            .scale
            .as_ref()
            .map(scale_value)
            .transpose()?
            .unwrap_or(ScaleInput::Parent);
        if asked == ScaleInput::Fit && c.kind != ViewType::Base {
            return Err(ApiError(
                "only a base view's scale fits the sheet: give a scale or \"parent\"".to_owned(),
            ));
        }
        // A model space viewport (mitcad#4734) is drawn at its subject's
        // scale.
        let viewport = c
            .subject
            .as_ref()
            .is_some_and(|s| s.model_space().is_some());
        // At the sheet's scale (mitcad#6965).
        let at_sheet = asked == ScaleInput::Sheet;
        // The first base view takes the scale chosen for the sheet
        // (mitcad#8198) as its own, asked for or with no scale given: it is
        // the sheet's scale from then on. A model space viewport has a scale
        // already, so only when asked for.
        let chosen = sheet
            .first_base_scale()
            .filter(|_| c.kind == ViewType::Base)
            .filter(|_| at_sheet || (c.scale.is_none() && !viewport))
            .cloned();
        let at_sheet = at_sheet && chosen.is_none();
        // Of a view of the drafting only a detail is made (mitcad#6960).
        let of_drafting = c.kind != ViewType::Base
            && c.parent
                .is_some_and(|p| sheet.subject(p).model_space().is_some());
        if of_drafting && c.kind != ViewType::Detail {
            return Err(ApiError(NO_VIEW_OF_DRAFTING.to_owned()));
        }
        if viewport && c.scale.is_some() && asked != ScaleInput::Sheet {
            return Err(ApiError(
                "a model space viewport is drawn at its subject's `scale`: give no other"
                    .to_owned(),
            ));
        }
        let scale = match (asked, &chosen) {
            (ScaleInput::Given(s), _) => Some(s),
            (_, Some(chosen)) if !viewport => Some(chosen.scale),
            _ => None,
        };
        // An architectural scale keeps its notation (mitcad#5022).
        let scale_notation = c
            .scale
            .as_ref()
            .and_then(scale_notation_of)
            .or_else(|| chosen.as_ref()?.notation.clone())
            .filter(|_| scale.is_some());
        // Where it goes: its anchor's place, or where its middle goes; with
        // no place given, away from the other views in this direction.
        let mut place: Option<P2> = None;
        let mut middle: Option<P2> = c.at;
        let mut away: Option<P2> = None;
        // What a base view's recorded bodies stand for (mitcad#3649).
        let mut placed_scope = None;
        let (kind, mut subject) = match c.kind {
            ViewType::Base => {
                let direction = match &c.direction {
                    Some(d) => direction_value(d)?,
                    None => ViewDirection::Named(StandardView::Front),
                };
                if middle.is_none() {
                    let (lo, hi) = view_area(sheet);
                    middle = Some([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
                    away = Some([1.0, 0.0]);
                }
                // The whole component: the bodies shown now, recorded
                // (mitcad#1293), so that hiding, showing or adding
                // components later leaves the view as it is; with what
                // else the component holds (mitcad#3649), so that it can
                // say when components are added.
                let asked = c.subject.clone().unwrap_or_default();
                let subject = self.recorded_subject(old.component, &asked, false)?;
                let (subject, scope) =
                    drawing_review::placed_scope(self, old.component, &asked, subject);
                placed_scope = scope;
                // Oriented in its component when it shows one occurrence,
                // else in the assembly (mitcad#3661); the component's frame
                // only for one occurrence.
                frame = c.frame.unwrap_or_else(|| ViewFrame::default_for(&subject));
                if frame.effective(&subject) != frame {
                    return Err(ApiError(ORIENT_IN_COMPONENT.to_owned()));
                }
                // Current View: the camera's direction in the view's frame.
                let direction = match c.camera {
                    Some(camera) => {
                        self.camera_direction(old.component, &subject, frame, camera)?
                    }
                    None => direction,
                };
                // A Flat Pattern's view looks along its pattern's frame
                // (mitcad#2280), whatever direction is given; a body whose
                // pattern cannot be made is refused with the reason.
                let direction = match &subject {
                    Subject::FlatPattern { .. } => {
                        let s = self
                            .flat_shown(old.component, &subject, frame)
                            .map_err(ApiError)?;
                        let (toward_eye, x_axis) = self.flat_axes(&s).map_err(ApiError)?;
                        ViewDirection::Given { toward_eye, x_axis }
                    }
                    _ => direction,
                };
                (ViewKind::Base { direction }, Some(subject))
            }
            ViewType::Projected => {
                let parent = parent_of(c.parent)?;
                let side = match (c.side, c.at) {
                    (Some(side), _) => side,
                    (None, Some(at)) => {
                        let b = self.placed_view(&old, si, parent.id)?.sheet_box();
                        Side::towards(b.center(), at)
                    }
                    (None, None) => match sheet.projection {
                        Projection::ThirdAngle => Side::Right,
                        Projection::FirstAngle => Side::Left,
                    },
                };
                (
                    ViewKind::Projected {
                        parent: parent.id,
                        side,
                    },
                    None,
                )
            }
            ViewType::Section => {
                // Its depth behind the cut (mitcad#6983).
                if let Some(depth) = c.depth {
                    check_section_depth(depth).map_err(ApiError)?;
                    if c.section_type == Some(SectionType::CrossSection)
                        || c.placement == Some(SectionPlacement::Revolved)
                    {
                        return Err(ApiError(CROSS_SECTION_DEPTH.to_owned()));
                    }
                }
                let parent = parent_of(c.parent)?;
                let map = view_map(sheet, parent);
                let spec = sheet.spec(parent.id).map_err(ApiError)?;
                let (origin, normal, span, path) = match (&c.line, &c.path) {
                    (Some(_), Some(_)) => {
                        return Err(ApiError(
                            "a section's line is two points or a path, not both".to_owned(),
                        ));
                    }
                    // An offset or an angled section (mitcad#3954).
                    (None, Some(points)) => section_path_of(
                        &spec,
                        &map,
                        c.cut.unwrap_or(SectionPathKind::Offset),
                        points,
                        None,
                        c.flip,
                    )?,
                    (Some([a, b]), None) => {
                        let (origin, normal, span) =
                            section_plane(&spec, map.view_point(*a), map.view_point(*b), c.flip)
                                .ok_or_else(|| {
                                    ApiError("a section line has a length".to_owned())
                                })?;
                        (origin, normal, span, None)
                    }
                    (None, None) => {
                        return Err(ApiError(
                            "a section view needs its line on the parent".to_owned(),
                        ));
                    }
                };
                (
                    ViewKind::Section {
                        parent: Some(parent.id),
                        origin,
                        normal,
                        span: Some(span),
                        letter: c.letter.clone().unwrap_or_else(|| old.next_letter()),
                        hatch: c.hatch.unwrap_or(true),
                        bounded: c.bounded.unwrap_or(old.defaults.sections_along_line),
                        path,
                        // Revolved: a cross-section when its type is left
                        // out (mitcad#3892).
                        section_type: c.section_type.unwrap_or(
                            if c.placement == Some(SectionPlacement::Revolved) {
                                SectionType::CrossSection
                            } else {
                                SectionType::View
                            },
                        ),
                        placement: c.placement.unwrap_or_default(),
                        depth: c.depth,
                    },
                    None,
                )
            }
            // Square to a straight edge of its parent (mitcad#5184): it
            // looks along the parent's plane square to the edge, from the
            // side of the edge where it is placed (third angle; first angle
            // the other side, as a projected view).
            ViewType::Auxiliary => {
                let parent = parent_of(c.parent)?;
                // A Flat Pattern's view, or a detail of it, has no views
                // from its sides (mitcad#5235): refused as the drawing's
                // check refuses it, before an edge is looked for on it.
                if sheet.subject(parent.id).flat_pattern().is_some() {
                    let at = format!("{} sheet {}: view {id}", old.name, si + 1);
                    return Err(ApiError(format!(
                        "{at}: a Flat Pattern view has no projected, auxiliary or section views"
                    )));
                }
                let edge = c.edge.as_ref().ok_or_else(|| {
                    ApiError(
                        "an auxiliary view needs the straight edge on its parent it is taken \
                         square to"
                            .to_owned(),
                    )
                })?;
                let picked = auxiliary_edge(self, &old, si, parent.id, edge)?;
                let (pe, px) = sheet.axes(parent.id).map_err(ApiError)?;
                let py = cross(pe, px);
                let [a, b] = picked.line;
                let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                let mut side = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
                // Towards where it is placed; else away from the middle of
                // what the parent shows.
                let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let towards = match c.at {
                    Some(at) => Some(view_map(sheet, parent).view_point(at)),
                    None => {
                        let shown = self.placed_view(&old, si, parent.id)?.bounds;
                        (!shown.is_empty()).then(|| {
                            let c = shown.center();
                            [2.0 * middle[0] - c[0], 2.0 * middle[1] - c[1]]
                        })
                    }
                };
                if let Some(q) = towards
                    && (q[0] - middle[0]) * side[0] + (q[1] - middle[1]) * side[1] < 0.0
                {
                    side = [-side[0], -side[1]];
                }
                if c.flip {
                    side = [-side[0], -side[1]];
                }
                // The eye on the side it stands on in third angle, on the
                // other in first angle.
                let sign = match sheet.projection {
                    Projection::ThirdAngle => 1.0,
                    Projection::FirstAngle => -1.0,
                };
                let toward_eye: Vec3 =
                    std::array::from_fn(|k| sign * (side[0] * px[k] + side[1] * py[k]));
                (
                    ViewKind::Auxiliary {
                        parent: parent.id,
                        origin: picked.at,
                        toward_eye,
                        letter: c.letter.clone().unwrap_or_else(|| old.next_letter()),
                    },
                    None,
                )
            }
            ViewType::Detail => {
                let parent = parent_of(c.parent)?;
                let map = view_map(sheet, parent);
                let center = c.center.ok_or_else(|| {
                    ApiError("a detail view needs its circle's center on the parent".to_owned())
                })?;
                let radius = c.radius.unwrap_or(10.0);
                if !(radius.is_finite() && radius > 0.0) {
                    return Err(ApiError("a detail's circle has a size".to_owned()));
                }
                let center = map.view_point(center);
                place = c.at;
                (
                    ViewKind::Detail {
                        parent: parent.id,
                        center,
                        radius: radius / map.scale,
                        letter: c.letter.clone().unwrap_or_else(|| old.next_letter()),
                    },
                    None,
                )
            }
        };
        if let (Some(Subject::ModelSpace { scale, .. }), Some(chosen)) = (&mut subject, &chosen) {
            *scale = chosen.scale;
        }
        // Its explode view, and one step of it alone (mitcad#7285).
        drawing_explode_step::check_kind(&kind, c.explode_step)?;
        let explode = drawing_explode(self, c.explode.as_deref(), old.component)?;
        let explode_step_id =
            drawing_explode_step::step_id(self, explode.as_deref(), c.explode_step.unwrap_or(0))?;
        let mut changed = old.clone();
        changed.sheets[si].views.push(DrawingView {
            id,
            kind,
            place: place.unwrap_or([0.0, 0.0]),
            scale,
            scale_notation,
            // A view of one step tells what it adds by its shading.
            style: c
                .style
                .or_else(|| explode_step_id.map(|_| drawing_explode_step::STYLE)),
            label: c.label.clone().filter(|l| !l.trim().is_empty()),
            label_offset: None,
            letter_offsets: [[0.0; 2]; 2],
            arrow_offsets: [0.0; 2],
            subject,
            breaks: Vec::new(),
            local_sections: Vec::new(),
            aligned: true,
            center_marks: c.center_marks.unwrap_or(!of_drafting),
            retrieved_dimensions: c.retrieved_dimensions.unwrap_or(false),
            model_annotations: c.model_annotations.unwrap_or(false),
            annotations: Vec::new(),
            rotation: 0.0,
            sketch: Vec::new(),
            lines: Vec::new(),
            explode,
            explode_step_id,
            hidden: false,
            scope: placed_scope,
            frame,
            isometric_hidden_lines: false,
            inherit_breaks: false,
            thread_symbols: true,
            body_edges: Vec::new(),
            sketches: Vec::new(),
            hidden_marks: Vec::new(),
            hidden_placements: Vec::new(),
            show_zone: false,
            given_direction: None,
            // Given by the document (mitcad#6105).
            model_space_number: None,
            sheet_scale: at_sheet,
        });
        if at_sheet {
            changed.sheets[si].check_sheet_scale(id).map_err(ApiError)?;
            changed.sheets[si].settle_sheet_scale();
        }
        // Its Hidden Edges given on: drawn though it is isometric
        // (mitcad#4116); one without a style of its own starts with it off.
        changed.sheets[si].mark_isometric_hidden_lines(id);
        // Inherit Break (mitcad#4712): on for a projected view beside,
        // above or below its parent unless asked off, before it is placed,
        // so that it is placed as short as its parent.
        if changed.sheets[si].can_inherit_breaks(id) {
            let view = changed.sheets[si].views.last_mut().expect("added");
            view.inherit_breaks = c.inherit_breaks.unwrap_or(true);
        } else if c.inherit_breaks == Some(true) {
            return Err(ApiError(NO_INHERITED_BREAKS.to_owned()));
        }
        // Its thread symbols (mitcad#4690): as given, else off for an
        // isometric or a shaded view, on for the others; its own from now
        // on.
        let symbols = c
            .thread_symbols
            .unwrap_or_else(|| changed.sheets[si].thread_symbols_at_start(id));
        if let Some(view) = changed.sheets[si].views.iter_mut().find(|v| v.id == id) {
            view.thread_symbols = symbols;
        }
        changed.check().map_err(ApiError)?;
        phases.mark("define");
        // Clear of the views already on the sheet, inside its area (their
        // boxes worked out only when a place is to be found).
        let clear = |target: P2, size: P2, away: P2, both_ways: bool| {
            let boxes: Vec<Bounds> = self
                .evaluate_views(&old, si)
                .views
                .iter()
                .map(PlacedView::sheet_box)
                .filter(|b| !b.is_empty())
                .collect();
            clear_of(
                &boxes,
                view_area(&old.sheets[si]),
                target,
                size,
                away,
                both_ways,
            )
        };
        let mut unfit = None;
        if c.kind == ViewType::Detail {
            if place.is_none() {
                // Beside its parent, on the right.
                let parent = c.parent.expect("checked");
                let pb = self.placed_view(&changed, si, parent)?.sheet_box();
                let sheet = &changed.sheets[si];
                let reach = match &sheet.view(id).expect("added").kind {
                    ViewKind::Detail { radius, .. } => radius * sheet.scale(id),
                    _ => 0.0,
                };
                let target = [pb.max[0] + 15.0 + reach, pb.center()[1]];
                let view = changed.sheets[si].views.last_mut().expect("added");
                view.place = clear(target, [2.0 * reach, 2.0 * reach], [1.0, 0.0], false);
            }
        } else {
            // A base view's scale that fits the sheet, from its bodies'
            // boxes first (mitcad#1997): it is then projected once, at the
            // scale it keeps.
            let mut fit_later = false;
            if scale.is_none() && c.kind == ViewType::Base && !viewport && !at_sheet {
                match self.box_fitting_scale(&changed, si, id) {
                    Some(fit) => {
                        unfit = fit.warning();
                        changed.sheets[si].views.last_mut().expect("added").scale = Some(fit.scale);
                    }
                    None => fit_later = true,
                }
            }
            phases.mark("fit");
            // Its box is known once it is projected; a Cancel meanwhile
            // rejects the command.
            let placed = self.placed_view(&changed, si, id);
            self.drawing_stop()?;
            let placed = placed?;
            let b = placed.bounds;
            phases.mark("project");
            if b.is_empty() {
                return Err(ApiError(format!("view {id} would show nothing")));
            }
            // A revolved cross-section (mitcad#3892) is turned about the
            // middle of its cut faces; `align` below puts it on its line.
            let revolved = changed.sheets[si]
                .view(id)
                .is_some_and(|v| v.kind.is_revolved());
            if revolved {
                centre_revolved(&mut changed.sheets[si], id, &placed);
            } else {
                let sheet = &mut changed.sheets[si];
                if fit_later && let Some(fit) = fitting_scale(sheet, &b) {
                    unfit = fit.warning();
                    sheet.views.last_mut().expect("added").scale = Some(fit.scale);
                }
                let s = sheet.scale(id);
                let size = [b.width() * s, b.height() * s];
                let target = match middle {
                    Some(m) => match away {
                        Some(d) => clear(m, size, d, true),
                        None => m,
                    },
                    None => {
                        let (target, d) = self.beside_parent(&changed, si, id, size)?;
                        clear(target, size, d, false)
                    }
                };
                // The box's middle at the target: place + s * (centre - anchor).
                let sheet = &mut changed.sheets[si];
                let anchor = sheet.anchor(id);
                let center = b.center();
                let view = sheet.views.last_mut().expect("added");
                view.place = [
                    target[0] - s * (center[0] - anchor[0]),
                    target[1] - s * (center[1] - anchor[1]),
                ];
            }
        }
        phases.mark("place");
        // Where it went before the grid and its line (mitcad#5931: a
        // preview moved with the pointer starts from there).
        let raw_place = changed.sheets[si].view(id).map_or([0.0, 0.0], |v| v.place);
        // On the drawing's grid (mitcad#4137): its place, then `align`
        // keeps an aligned view in line with its parent; a revolved
        // cross-section stays on its line as it was put.
        let mut grid = None;
        if c.on_grid
            && let Some(step) = changed.defaults.snapping_grid()
        {
            let sheet = &mut changed.sheets[si];
            if !sheet.view(id).is_some_and(|v| v.kind.is_revolved()) {
                let view = sheet.views.last_mut().expect("added");
                view.place = mitcad_model_drawing::grid::on_grid(view.place, [0.0, 0.0], step);
                grid = Some(step);
            }
        }
        align(&mut changed.sheets[si]);
        align_followers(&mut changed, &old);
        // How it may move with the pointer (mitcad#5931): a revolved
        // cross-section stays on its line, a view kept in line with its
        // parent moves along that line only.
        let sheet = &changed.sheets[si];
        let motion = if sheet.view(id).is_some_and(|v| v.kind.is_revolved()) {
            AddedMotion::Fixed
        } else if let Some(d) = sheet.aligned_direction(id) {
            AddedMotion::Along(d)
        } else if let Some(k) = sheet.aligned_axis(id) {
            AddedMotion::Along(if k == 0 { [0.0, 1.0] } else { [1.0, 0.0] })
        } else {
            AddedMotion::Free
        };
        Ok(AddedView {
            drawing: changed,
            id,
            raw_place,
            grid,
            motion,
            unfit,
        })
    }

    fn beside_parent(
        &self,
        drawing: &Drawing,
        si: usize,
        id: u32,
        size: P2,
    ) -> Result<(P2, P2), ApiError> {
        let sheet = &drawing.sheets[si];
        let view = sheet.view(id).expect("added");
        let parent = view
            .kind
            .parent()
            .ok_or_else(|| ApiError("a base view needs a place".to_owned()))?;
        let pb = self.placed_view(drawing, si, parent)?.sheet_box();
        // An auxiliary view (mitcad#5184) along its projection line, clear
        // of its parent's box.
        if let Some(d) = sheet.auxiliary_side(id) {
            let c = pb.center();
            let reach = (pb.width() + size[0]) / 2.0 * d[0].abs()
                + (pb.height() + size[1]) / 2.0 * d[1].abs()
                + 15.0;
            return Ok(([c[0] + d[0] * reach, c[1] + d[1] * reach], d));
        }
        let (sx, sy) = match &view.kind {
            ViewKind::Projected { side, .. } => side.steps(),
            ViewKind::Section { normal, .. } => {
                // Where the eye is: the normal's side in the parent's plane.
                let spec = sheet.spec(parent).map_err(ApiError)?;
                let x = dot(*normal, spec.x_axis);
                let y = dot(*normal, spec.y_axis());
                let mirror = match sheet.projection {
                    Projection::ThirdAngle => 1.0,
                    Projection::FirstAngle => -1.0,
                };
                if x.abs() >= y.abs() {
                    (mirror * x.signum(), 0.0)
                } else {
                    (0.0, mirror * y.signum())
                }
            }
            _ => (1.0, 0.0),
        };
        let c = pb.center();
        let gap = 15.0;
        Ok((
            [
                c[0] + sx * (pb.width() / 2.0 + gap + size[0] / 2.0),
                c[1] + sy * (pb.height() / 2.0 + gap + size[1] / 2.0),
            ],
            [sx, sy],
        ))
    }

    fn edit_view_command(&mut self, c: EditViewCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let id = c.view;
        let (si, _) = old
            .find_view(id)
            .ok_or_else(|| ApiError(format!("{} has no view {id}", old.name)))?;
        let mut changed = old.clone();
        let mut moved = false;
        let mut fit = false;
        // The whole component: what the 3D view shows now, recorded
        // (Update from Model, mitcad#1293); nothing shown is refused.
        let subject = c
            .subject
            .as_ref()
            .map(|s| self.recorded_subject(old.component, s, true))
            .transpose()?;
        let update = c.subject == Some(Subject::Design);
        // An explode view by name, `""` for none (mitcad#2113).
        let explode = match c.explode.as_deref() {
            None => None,
            Some(name) => Some(drawing_explode(self, Some(name), old.component)?),
        };
        // One step of it alone (mitcad#7285), 0 for every step; another
        // explode view starts with every step.
        if let Some(view) = old.sheets[si].view(id) {
            drawing_explode_step::check_kind(&view.kind, c.explode_step)?;
        }
        let explode_step = match (c.explode_step, &explode) {
            (Some(number), given) => {
                let name = match given {
                    Some(name) => name.clone(),
                    None => old.sheets[si].view(id).and_then(|v| v.explode.clone()),
                };
                Some(drawing_explode_step::step_id(
                    self,
                    name.as_deref(),
                    number,
                )?)
            }
            (None, Some(name)) if *name != old.sheets[si].explode(id) => Some(None),
            (None, _) => None,
        };
        // Turned on the sheet (mitcad#729): about the middle of its box,
        // which stays where it is (its box's middle on the sheet and in
        // the view's coordinates, before).
        let turn = match c.rotation {
            Some(r) if !r.is_finite() => {
                return Err(ApiError("a rotation is a number of degrees".to_owned()));
            }
            Some(r) => {
                let mut r = r.rem_euclid(360.0);
                if r > 180.0 {
                    r -= 360.0;
                }
                let current = old.sheets[si].view(id).map_or(0.0, |v| v.rotation);
                (r != current).then_some(r)
            }
            None => None,
        };
        let pivot = match turn {
            Some(_) => self.placed_view(&old, si, id).ok().and_then(|placed| {
                (!placed.bounds.is_empty())
                    .then(|| (placed.sheet_box().center(), placed.bounds.center()))
            }),
            None => None,
        };
        {
            let sheet = &mut changed.sheets[si];
            // Its parent as its own sheet draws it, which may be another
            // sheet than the view's (mitcad#6961): a point of its line or
            // its circle is given there.
            let parent = old
                .find_view(id)
                .and_then(|(_, v)| v.kind.parent())
                .and_then(|p| old.find_view(p));
            let parent_map = parent.map(|(k, p)| view_map(&old.sheets[k], p));
            let own_map = view_map(sheet, sheet.view(id).expect("found"));
            // Its parent's breaks as drawn, whose gap a band picked on
            // their sides takes, and the axis along which it takes them
            // (mitcad#4712).
            let parent_breaks = sheet
                .view(id)
                .and_then(|v| v.kind.parent())
                .map(|p| sheet.breaks(p))
                .unwrap_or_default();
            let inherited_axis = match c.inherit_breaks {
                Some(false) => None,
                _ => sheet.inherited_break_axis(id),
            };
            // What it takes of its parent's breaks now, kept as its own
            // when it starts breaking on its own.
            let taken_breaks = sheet.inherited_breaks(id);
            // The parent's view, which a section's line drawn again lies
            // in (mitcad#3954), and its depth line dragged (mitcad#6983).
            let parent_spec = match parent {
                Some((k, p)) if c.line.is_some() || c.path.is_some() || c.depth.is_some() => {
                    Some(old.sheets[k].spec(p.id).map_err(ApiError)?)
                }
                _ => None,
            };
            let apart = sheet.parent_elsewhere(id).is_some();
            let i = sheet.view_index(id).expect("found");
            // Whether it can take the sheet's scale (mitcad#6965).
            let sheet_scale = sheet.check_sheet_scale(id);
            let view = &mut sheet.views[i];
            // Where it was: a turn and a move take the views from it along.
            let before = view.place;
            if let Some(r) = turn {
                if matches!(view.kind, ViewKind::Detail { .. }) {
                    return Err(ApiError(
                        "a detail turns with its parent: turn its parent".to_owned(),
                    ));
                }
                let by = r - view.rotation;
                view.rotation = r;
                // The middle of its box stays where it was: the view
                // point there turns about the view's origin. A model space
                // view turns about its frame's middle, its place.
                if let Some((on_sheet, in_view)) = pivot
                    && !view.is_model_space()
                {
                    let s = own_map.scale;
                    let p = turned(in_view, Some(by));
                    view.place = [on_sheet[0] - s * p[0], on_sheet[1] - s * p[1]];
                }
            }
            if let Some(scale) = &c.scale {
                // An architectural scale keeps its notation (mitcad#5022);
                // any other scale writes its ratio.
                view.scale_notation = scale_notation_of(scale);
                let asked = scale_value(scale)?;
                // Any other scale is its own, or its parent's.
                view.sheet_scale = asked == ScaleInput::Sheet;
                match asked {
                    // A base view has no parent: its automatic scale is
                    // the one that fits the sheet, as when it was added.
                    ScaleInput::Parent if matches!(view.kind, ViewKind::Base { .. }) => fit = true,
                    ScaleInput::Parent => view.scale = None,
                    ScaleInput::Given(s) => view.scale = Some(s),
                    // The sheet's, written into it by `align` below.
                    ScaleInput::Sheet => sheet_scale.map_err(ApiError)?,
                    ScaleInput::Fit => {
                        if !matches!(view.kind, ViewKind::Base { .. }) {
                            return Err(ApiError(
                                "only a base view's scale fits the sheet".to_owned(),
                            ));
                        }
                        fit = true;
                    }
                }
            }
            if let Some(style) = c.style {
                view.style = Some(style);
            }
            if let Some(label) = &c.label {
                view.label = (!label.trim().is_empty()).then(|| label.trim().to_owned());
            }
            // Its label dragged, or put where it is given (mitcad#1909):
            // kept as an offset from its own place, so that it moves with
            // the view; none where it is not moved at all.
            if c.label_offset.is_some() || c.label_move.is_some() {
                let mut offset = c
                    .label_offset
                    .unwrap_or_else(|| view.label_offset.unwrap_or([0.0, 0.0]));
                if let Some(d) = c.label_move {
                    offset = [offset[0] + d[0], offset[1] + d[1]];
                }
                if offset.iter().any(|v| !v.is_finite()) {
                    return Err(ApiError(
                        "a label's place is two numbers of millimeters".to_owned(),
                    ));
                }
                view.label_offset = (offset != [0.0, 0.0]).then_some(offset);
            }
            // A section's letter dragged or put back (mitcad#3466): kept as
            // its offset from behind its own arrow, so that it follows the
            // line as the parent moves or the cut flips; the other letter,
            // the line and the arrows stay.
            // A detail's one letter beside its circle likewise (mitcad#4635):
            // kept as its offset from its place, so that it follows the
            // circle.
            if c.letter_move.is_some() || c.letter_reset.is_some() {
                // An auxiliary view's one letter behind its viewing arrow
                // (mitcad#5184) as a detail's.
                let detail = matches!(
                    view.kind,
                    ViewKind::Detail { .. } | ViewKind::Auxiliary { .. }
                );
                if !detail && !matches!(view.kind, ViewKind::Section { .. }) {
                    return Err(ApiError(
                        "only a section, a detail or an auxiliary view has a letter to move"
                            .to_owned(),
                    ));
                }
                let past_first = c
                    .letter_reset
                    .into_iter()
                    .chain(c.letter_move.as_ref().map(|m| m.end))
                    .any(|end| end != 0);
                if detail && past_first {
                    return Err(ApiError("a detail has one letter, the first".to_owned()));
                }
                if let Some(end) = c.letter_reset {
                    let offset = view.letter_offsets.get_mut(end).ok_or_else(|| {
                        ApiError("a section's letters are its line's start's and end's".to_owned())
                    })?;
                    *offset = [0.0, 0.0];
                }
                if let Some(LetterMove { end, by }) = c.letter_move {
                    let offset = view.letter_offsets.get_mut(end).ok_or_else(|| {
                        ApiError("a section's letters are its line's start's and end's".to_owned())
                    })?;
                    let moved = [offset[0] + by[0], offset[1] + by[1]];
                    if moved.iter().any(|v| !v.is_finite()) {
                        return Err(ApiError(
                            "a letter's place is two numbers of millimeters".to_owned(),
                        ));
                    }
                    *offset = moved;
                }
            }
            // A section's arrow moved along its end leg or put back
            // (mitcad#3954): kept as its distance from its place, so that
            // it follows the line; its letter follows it, the cut stays.
            if c.arrow_move.is_some() || c.arrow_reset.is_some() {
                // An auxiliary view's one viewing arrow (mitcad#5184), along
                // its line of sight.
                let auxiliary = matches!(view.kind, ViewKind::Auxiliary { .. });
                if !auxiliary && !matches!(view.kind, ViewKind::Section { .. }) {
                    return Err(ApiError(
                        "only a section view has arrows on a cutting line".to_owned(),
                    ));
                }
                let past_first = c
                    .arrow_reset
                    .into_iter()
                    .chain(c.arrow_move.as_ref().map(|m| m.end))
                    .any(|end| end != 0);
                if auxiliary && past_first {
                    return Err(ApiError(
                        "an auxiliary view has one viewing arrow, the first".to_owned(),
                    ));
                }
                let ends =
                    || ApiError("a section's arrows are its line's start's and end's".to_owned());
                if let Some(end) = c.arrow_reset {
                    *view.arrow_offsets.get_mut(end).ok_or_else(ends)? = 0.0;
                }
                if let Some(ArrowMove { end, by }) = c.arrow_move {
                    let offset = view.arrow_offsets.get_mut(end).ok_or_else(ends)?;
                    if !by.is_finite() {
                        return Err(ApiError(
                            "an arrow's move is a number of millimeters".to_owned(),
                        ));
                    }
                    // Not into the cut: at its end at the nearest.
                    *offset = (*offset + by).max(-ARROW_REACH);
                }
            }
            if let Some(subject) = subject {
                if !matches!(view.kind, ViewKind::Base { .. }) {
                    return Err(ApiError("only a base view has a subject".to_owned()));
                }
                // A Flat Pattern's view looks along its pattern's frame
                // (mitcad#2280).
                if let Subject::FlatPattern { .. } = &subject {
                    let s = self
                        .flat_shown(old.component, &subject, c.frame.unwrap_or(view.frame))
                        .map_err(ApiError)?;
                    let (toward_eye, x_axis) = self.flat_axes(&s).map_err(ApiError)?;
                    view.kind = ViewKind::Base {
                        direction: ViewDirection::Given { toward_eye, x_axis },
                    };
                }
                // What it stands for (mitcad#3649): Update from Model keeps
                // what was taken out of it on purpose, an edited list of
                // bodies (its Shows) changes that.
                let (recorded, scope) = match &c.subject {
                    Some(asked) => drawing_review::edited_scope(self, old.component, view, asked),
                    None => (None, None),
                };
                let subject = recorded.unwrap_or(subject);
                if update && matches!(&subject, Subject::Bodies { bodies } if bodies.is_empty()) {
                    return Err(ApiError(format!(
                        "view {id} leaves out everything the 3D view shows: check what it is \
                         to show in its Shows"
                    )));
                }
                view.subject = Some(subject);
                view.scope = scope;
            }
            // Warn When View Is Out of Date (mitcad#3649).
            if let Some(on) = c.warn_out_of_date {
                drawing_review::set_warning(view, on).map_err(ApiError)?;
            }
            // Its frame (mitcad#3661): as given, or the assembly's once it
            // no longer shows one occurrence, so that what it looks in is
            // what it keeps and the panel shows.
            if (c.frame.is_some() || c.camera.is_some())
                && !matches!(view.kind, ViewKind::Base { .. })
            {
                return Err(ApiError(
                    "only a base view is oriented in a frame of its own; the others take their \
                     base view's"
                        .to_owned(),
                ));
            }
            if c.camera.is_some() && c.direction.is_some() {
                return Err(ApiError(
                    "a base view takes either a direction or the camera's, not both".to_owned(),
                ));
            }
            let shows = view.subject.clone().unwrap_or_default();
            match c.frame {
                Some(frame) if frame.effective(&shows) != frame => {
                    return Err(ApiError(ORIENT_IN_COMPONENT.to_owned()));
                }
                Some(frame) => view.frame = frame,
                None if view.frame.effective(&shows) != view.frame => {
                    view.frame = ViewFrame::Assembly;
                }
                None => {}
            }
            // Current View: the camera's direction in the view's frame.
            let camera = match c.camera {
                Some(camera) => {
                    Some(self.camera_direction(old.component, &shows, view.frame, camera)?)
                }
                None => None,
            };
            // A Flat Pattern view's bend notes (mitcad#2280).
            if let Some(on) = c.bend_notes {
                match &mut view.subject {
                    Some(Subject::FlatPattern { bend_notes, .. }) => *bend_notes = on,
                    _ => {
                        return Err(ApiError(
                            "only a Flat Pattern view has bend notes".to_owned(),
                        ));
                    }
                }
            }
            // A Flat Pattern view's Flip (mitcad#4696): seen from the other
            // side of the body's Seen From, or following it again; it looks
            // along that side's frame from now on, as it is drawn. A body
            // whose pattern cannot be made keeps its direction until it can.
            if let Some(on) = c.flipped {
                match &mut view.subject {
                    Some(Subject::FlatPattern { flipped, .. }) => *flipped = on,
                    _ => {
                        return Err(ApiError(
                            "only a Flat Pattern view can be flipped".to_owned(),
                        ));
                    }
                }
            }
            // Its pattern's direction is another in another frame too
            // (mitcad#7661).
            if (c.flipped.is_some() || c.frame.is_some())
                && let Some(subject @ Subject::FlatPattern { .. }) = &view.subject
                && let Ok(s) = self.flat_shown(old.component, subject, view.frame)
                && let Ok((toward_eye, x_axis)) = self.flat_axes(&s)
            {
                view.kind = ViewKind::Base {
                    direction: ViewDirection::Given { toward_eye, x_axis },
                };
            }
            if let Some(aligned) = c.aligned {
                view.aligned = aligned;
            }
            if let Some(on) = c.center_marks {
                view.center_marks = on;
            }
            if let Some(on) = c.retrieved_dimensions {
                view.retrieved_dimensions = on;
            }
            if let Some(on) = c.model_annotations {
                view.model_annotations = on;
            }
            // Its own thread symbols on or off (mitcad#4690); the views
            // from it keep theirs.
            if let Some(on) = c.thread_symbols {
                view.thread_symbols = on;
            }
            // Show Zone in Label (mitcad#6959): only a view with a line or a
            // circle on its parent has a zone to name.
            if let Some(on) = c.show_zone {
                if on
                    && !matches!(
                        view.kind,
                        ViewKind::Section { .. } | ViewKind::Detail { .. }
                    )
                {
                    return Err(ApiError(
                        "only a section or a detail view shows its zone in its label".to_owned(),
                    ));
                }
                view.show_zone = on;
            }
            // Hidden on the sheet, or shown again (mitcad#2620).
            if let Some(hidden) = c.hidden {
                view.hidden = hidden;
            }
            // Its explode view (mitcad#2113), or assembled again.
            if let Some(explode) = explode {
                view.explode = explode;
            }
            if let Some(step) = explode_step {
                // Turned on, it is shaded as a new view of one step is: that
                // tells what the step adds (mitcad#7285).
                if step.is_some() && view.explode_step_id.is_none() && c.style.is_none() {
                    let style = view.style.unwrap_or(drawing_explode_step::STYLE);
                    view.style = Some(ViewStyle {
                        shaded: true,
                        edges: true,
                        ..style
                    });
                }
                view.explode_step_id = step;
            }
            // A Flat Pattern view's direction is its pattern's (mitcad#2280).
            let flat = matches!(view.subject, Some(Subject::FlatPattern { .. }));
            // A view turned another way takes the views from it and their
            // annotations along (`follow_turns` below, mitcad#729).
            match &mut view.kind {
                ViewKind::Base { direction } => {
                    if c.direction.is_some() || camera.is_some() {
                        if flat {
                            return Err(ApiError(
                                "a Flat Pattern view looks square onto its blank: its \
                                 orientation follows the Flat Pattern"
                                    .to_owned(),
                            ));
                        }
                        *direction = match (&c.direction, camera) {
                            (Some(d), _) => direction_value(d)?,
                            (None, Some(given)) => given,
                            (None, None) => *direction,
                        };
                    }
                }
                ViewKind::Projected { side, .. } => {
                    if let Some(s) = c.side {
                        *side = s;
                    }
                }
                ViewKind::Section {
                    parent,
                    origin,
                    normal,
                    span,
                    letter,
                    hatch,
                    bounded,
                    path,
                    section_type,
                    placement,
                    depth,
                } => {
                    // A section view or a cross-section, removed or
                    // revolved (mitcad#3892): a section view is removed,
                    // a revolved section a cross-section.
                    if let Some(t) = c.section_type {
                        *section_type = t;
                        if t == SectionType::View && c.placement.is_none() {
                            *placement = SectionPlacement::Removed;
                        }
                    }
                    if let Some(p) = c.placement {
                        if p == SectionPlacement::Revolved && parent.is_none() {
                            return Err(ApiError(format!(
                                "view {id} has no line on a parent view to revolve onto"
                            )));
                        }
                        if p == SectionPlacement::Revolved && apart {
                            return Err(ApiError(
                                "a section lies on its line only on its parent view's sheet: \
                                 move it there first"
                                    .to_owned(),
                            ));
                        }
                        *placement = p;
                        if p == SectionPlacement::Revolved && c.section_type.is_none() {
                            *section_type = SectionType::CrossSection;
                        }
                    }
                    // Its cutting line drawn again on its parent
                    // (mitcad#3954): the same view, so that its details and
                    // annotations stay with it (a pick that is gone is
                    // broken, as always). It keeps looking the way it
                    // looked: the side of the new line its old normal lies
                    // on.
                    if c.line.is_some() || c.path.is_some() {
                        let (Some(map), Some(spec)) = (&parent_map, &parent_spec) else {
                            return Err(ApiError(format!(
                                "view {id} has no line on a parent view to draw again"
                            )));
                        };
                        let kind = c
                            .cut
                            .or(path.as_ref().map(|p| p.kind))
                            .unwrap_or(SectionPathKind::Offset);
                        // An offset path squared along its line as it ran.
                        let along = matches!(path, Some(p) if p.kind == SectionPathKind::Offset)
                            .then(|| spec.project(cross(*normal, spec.toward_eye)));
                        let drawn = |flip: bool| -> Result<SectionLine, ApiError> {
                            match (&c.line, &c.path) {
                                (Some(_), Some(_)) => Err(ApiError(
                                    "a section's line is two points or a path, not both".to_owned(),
                                )),
                                (Some([a, b]), None) => {
                                    let (o, n, s) = section_plane(
                                        spec,
                                        map.view_point(*a),
                                        map.view_point(*b),
                                        flip,
                                    )
                                    .ok_or_else(|| {
                                        ApiError("a section line has a length".to_owned())
                                    })?;
                                    Ok((o, n, s, None))
                                }
                                (None, Some(points)) => {
                                    section_path_of(spec, map, kind, points, along, flip)
                                }
                                (None, None) => unreachable!("a line or a path"),
                            }
                        };
                        let mut line = drawn(false)?;
                        if dot(line.1, *normal) < 0.0 {
                            line = drawn(true)?;
                        }
                        (*origin, *normal) = (line.0, line.1);
                        *span = Some(line.2);
                        *path = line.3;
                    }
                    if let Some(limit) = c.bounded {
                        if limit && (parent.is_none() || span.is_none()) {
                            return Err(ApiError(format!(
                                "view {id} has no line on a parent view to limit its section to"
                            )));
                        }
                        *bounded = limit;
                    }
                    if c.flip {
                        *normal = normal.map(|v| -v);
                        // The line runs the other way along itself.
                        if let Some([a, b]) = *span {
                            *span = Some([-b, -a]);
                        }
                        // Each letter dragged and each arrow moved stays at
                        // its own end, which on a straight line is now at
                        // its other end (mitcad#3466); a path keeps its
                        // start where it was (mitcad#3954).
                        if path.is_none() {
                            view.letter_offsets.swap(0, 1);
                            view.arrow_offsets.swap(0, 1);
                        }
                    }
                    // Its depth behind the cut (mitcad#6983), behind its
                    // line as this command leaves it.
                    if let Some(given) = c.depth {
                        let mm = match given {
                            None => None,
                            Some(_) if !section_type.is_view() => {
                                return Err(ApiError(CROSS_SECTION_DEPTH.to_owned()));
                            }
                            Some(SectionDepthInput::Mm(mm)) => Some(mm),
                            Some(SectionDepthInput::To { leg, to }) => {
                                let (Some(map), Some(spec)) = (&parent_map, &parent_spec) else {
                                    return Err(ApiError(format!(
                                        "view {id} has no line on a parent view to measure its \
                                         depth from"
                                    )));
                                };
                                let cut = path
                                    .as_ref()
                                    .map(|p| p.cut(*origin, *normal, spec.toward_eye, *bounded))
                                    .transpose()
                                    .map_err(ApiError)?;
                                let p = map.view_point(to);
                                Some(depth_behind_leg(
                                    spec,
                                    (*origin, *normal),
                                    cut.as_ref(),
                                    leg,
                                    p,
                                )?)
                            }
                        };
                        if let Some(mm) = mm {
                            check_section_depth(mm).map_err(ApiError)?;
                        }
                        *depth = mm;
                    }
                    if let Some(l) = &c.letter {
                        *letter = l.trim().to_owned();
                    }
                    if let Some(h) = c.hatch {
                        *hatch = h;
                    }
                }
                ViewKind::Detail {
                    center,
                    radius,
                    letter,
                    ..
                } => {
                    if let Some(map) = &parent_map {
                        if let Some(at) = c.center {
                            *center = map.view_point(at);
                        }
                        if let Some(r) = c.radius {
                            if !(r.is_finite() && r > 0.0) {
                                return Err(ApiError("a detail's circle has a size".to_owned()));
                            }
                            *radius = r / map.scale;
                        }
                    }
                    if let Some(l) = &c.letter {
                        *letter = l.trim().to_owned();
                    }
                }
                // Its letter, and seen from the other side of its edge
                // (mitcad#5184).
                ViewKind::Auxiliary {
                    toward_eye, letter, ..
                } => {
                    if c.flip {
                        *toward_eye = toward_eye.map(|v| -v);
                    }
                    if let Some(l) = &c.letter {
                        *letter = l.trim().to_owned();
                    }
                }
            }
            // Looking another way, it is what its kind says again
            // (mitcad#6966: kept as it was by a conversion).
            if c.direction.is_some() || c.camera.is_some() || c.side.is_some() {
                view.given_direction = None;
            }
            let wrong = |what: &str| ApiError(format!("view {id} has no {what}"));
            match &view.kind {
                ViewKind::Base { .. } => {
                    if c.side.is_some() || c.letter.is_some() || c.hatch.is_some() || c.flip {
                        return Err(wrong("side, letter or hatching"));
                    }
                }
                ViewKind::Projected { .. } => {
                    if c.direction.is_some() || c.letter.is_some() || c.hatch.is_some() || c.flip {
                        return Err(wrong("direction, letter or hatching"));
                    }
                }
                ViewKind::Section { .. } => {
                    if c.direction.is_some() || c.side.is_some() {
                        return Err(wrong("direction or side"));
                    }
                }
                ViewKind::Detail { .. } => {
                    if c.direction.is_some() || c.side.is_some() || c.hatch.is_some() || c.flip {
                        return Err(wrong("direction, side or hatching"));
                    }
                }
                ViewKind::Auxiliary { .. } => {
                    if c.direction.is_some() || c.side.is_some() || c.hatch.is_some() {
                        return Err(wrong("direction, side or hatching"));
                    }
                }
            }
            if (c.bounded.is_some() || c.line.is_some() || c.path.is_some() || c.cut.is_some())
                && !matches!(view.kind, ViewKind::Section { .. })
            {
                return Err(wrong("section line"));
            }
            if (c.section_type.is_some() || c.placement.is_some())
                && !matches!(view.kind, ViewKind::Section { .. })
            {
                return Err(wrong("section type"));
            }
            if c.depth.is_some() && !matches!(view.kind, ViewKind::Section { .. }) {
                return Err(wrong("section depth"));
            }
            if (c.center.is_some() || c.radius.is_some())
                && !matches!(view.kind, ViewKind::Detail { .. })
            {
                return Err(wrong("circle"));
            }
            // Its own breaks (mitcad#4712). One across the axis along which
            // it takes its parent's makes it break on its own from now on,
            // as Inherit Break turned off does: the parent's bands it took
            // stay as its own (where `breaks` does not give them all
            // again), so that a Break on it works as on any view. Asked
            // together with Inherit Break on, it is refused.
            let inherited = |b: &BreakInput| inherited_axis == Some(b.direction.axis());
            let across = c
                .breaks
                .as_ref()
                .is_some_and(|all| all.iter().any(inherited))
                || c.add_break.as_ref().is_some_and(inherited);
            if across {
                if c.inherit_breaks == Some(true) {
                    return Err(ApiError(BREAKS_INHERITED.to_owned()));
                }
                view.breaks.extend(taken_breaks.iter().copied());
                view.inherit_breaks = false;
            }
            if let Some(breaks) = &c.breaks {
                view.breaks = Vec::new();
                let mut map = own_map.clone();
                map.breaks.clear();
                for b in breaks {
                    view.breaks.push(break_of(&map, b, &parent_breaks)?);
                }
            }
            if let Some(b) = &c.add_break {
                view.breaks.push(break_of(&own_map, b, &parent_breaks)?);
            }
            // One of its own edited in place (mitcad#4712): its start, end
            // and gap; the drawing's check refuses one that overlaps another.
            if let Some(e) = &c.edit_break {
                let edited = view
                    .breaks
                    .get_mut(e.index)
                    .ok_or_else(|| ApiError("the view has no such break".to_owned()))?;
                let from = e.from.unwrap_or(edited.from);
                let to = e.to.unwrap_or(edited.to);
                if !(from.is_finite() && to.is_finite() && from < to) {
                    return Err(ApiError("a break's start lies before its end".to_owned()));
                }
                let gap = e.gap.unwrap_or(edited.gap);
                if !(gap.is_finite() && gap >= 0.0) {
                    return Err(ApiError(
                        "a break's gap is a length of paper, not negative".to_owned(),
                    ));
                }
                (edited.from, edited.to, edited.gap) = (from, to, gap);
            }
            // Local sections (mitcad#3519): in a base, projected or auxiliary view.
            let edits_local = c.local_sections.is_some()
                || c.add_local_section.is_some()
                || c.local_section_depth.is_some()
                || c.remove_local_section.is_some()
                || c.edit_local_section.is_some();
            if edits_local
                && !matches!(
                    view.kind,
                    ViewKind::Base { .. } | ViewKind::Projected { .. } | ViewKind::Auxiliary { .. }
                )
            {
                return Err(ApiError(
                    "a local section is cut in a base, projected or auxiliary view".to_owned(),
                ));
            }
            // A depth reference given (mitcad#3854): checked on the drawing
            // as it was, where its view is drawn.
            let depth_ref = |input: &LocalDepthInput| {
                drawing_local_depth::depth_ref_of(&*self, &old, si, id, input)
            };
            if let Some(all) = &c.local_sections {
                view.local_sections = all
                    .iter()
                    .map(|l| {
                        let mut local = local_section_of(&own_map, &view.sketch, l)?;
                        local.depth_from = l.depth_from.as_ref().map(depth_ref).transpose()?;
                        Ok(local)
                    })
                    .collect::<Result<_, ApiError>>()?;
            }
            if let Some(l) = &c.add_local_section {
                let mut added = local_section_of(&own_map, &view.sketch, l)?;
                if view.local_sections.iter().any(|o| o.overlaps(&added)) {
                    return Err(ApiError(
                        "the local section overlaps another of the view".to_owned(),
                    ));
                }
                added.depth_from = l.depth_from.as_ref().map(depth_ref).transpose()?;
                view.local_sections.push(added);
            }
            if let Some(d) = c.local_section_depth {
                let local = view
                    .local_sections
                    .get_mut(d.index)
                    .ok_or_else(|| ApiError(NO_SUCH_LOCAL_SECTION.to_owned()))?;
                local.depth = d.depth;
                // The value sets its depth again (mitcad#3854).
                local.depth_from = None;
                local.check().map_err(ApiError)?;
            }
            // Changed in place (mitcad#3854): its boundary drawn again, its
            // depth value or its reference.
            if let Some(e) = &c.edit_local_section {
                let current = view
                    .local_sections
                    .get(e.index)
                    .cloned()
                    .ok_or_else(|| ApiError(NO_SUCH_LOCAL_SECTION.to_owned()))?;
                let mut edited = if e.redraws() {
                    let input = LocalSectionInput {
                        boundary: e.boundary.clone().unwrap_or_default(),
                        depth: current.depth,
                        shape: e.shape,
                        sketch_at: e.sketch_at,
                        sketch: e.sketch.clone(),
                        depth_from: None,
                    };
                    let mut redrawn = local_section_of(&own_map, &view.sketch, &input)?;
                    redrawn.depth_from = current.depth_from.clone();
                    redrawn
                } else if let Some(shape) = e.shape {
                    // The same corners run another way.
                    if shape == BoundaryShape::Sketched || current.shape == BoundaryShape::Sketched
                    {
                        return Err(ApiError(
                            "a sketched boundary runs along the lines drawn in the view: draw \
                             its boundary again to change how it runs"
                                .to_owned(),
                        ));
                    }
                    LocalSection {
                        shape,
                        ..current.clone()
                    }
                } else {
                    current.clone()
                };
                if let Some(depth) = e.depth {
                    edited.depth = depth;
                }
                match &e.depth_from {
                    None => {}
                    Some(None) => edited.depth_from = None,
                    Some(Some(input)) => edited.depth_from = Some(depth_ref(input)?),
                }
                edited.check().map_err(ApiError)?;
                if view
                    .local_sections
                    .iter()
                    .enumerate()
                    .any(|(k, o)| k != e.index && o.overlaps(&edited))
                {
                    return Err(ApiError(
                        "the local section overlaps another of the view".to_owned(),
                    ));
                }
                view.local_sections[e.index] = edited;
            }
            if let Some(k) = c.remove_local_section {
                if k >= view.local_sections.len() {
                    return Err(ApiError(NO_SUCH_LOCAL_SECTION.to_owned()));
                }
                view.local_sections.remove(k);
            }
            // Moving: by a drag, or to a place.
            if let Some(place) = c.place {
                view.place = place;
            }
            if let Some(d) = c.shift {
                view.place = [view.place[0] + d[0], view.place[1] + d[1]];
            }
            let delta = [view.place[0] - before[0], view.place[1] - before[1]];
            if delta != [0.0, 0.0] {
                moved = true;
                // An aligned view moves along its parent only; an auxiliary
                // view along its projection line (mitcad#5184).
                if let Some(p) = on_projection_line(sheet, id) {
                    sheet.views[i].place = p;
                } else if let Some(k) = sheet.aligned_axis(id)
                    && let Some(p) = aligned_place(sheet, id, k)
                {
                    sheet.views[i].place[k] = p;
                }
                let delta = [
                    sheet.views[i].place[0] - before[0],
                    sheet.views[i].place[1] - before[1],
                ];
                // The views from it move with it.
                for dependent in sheet.moving_along(id) {
                    if let Some(j) = sheet.view_index(dependent) {
                        let p = &mut sheet.views[j].place;
                        *p = [p[0] + delta[0], p[1] + delta[1]];
                    }
                }
            }
            // Turned: the views from it, their annotations and its own
            // follow (mitcad#729).
            follow_turns(&old, &mut changed, si)?;
            let sheet = &mut changed.sheets[si];
            // Inherit Break (mitcad#4712), once its side and its line are
            // as edited: turned off, what it took of its parent's stays as
            // its own (it looks as it did); on, or kept on, its own breaks
            // across the shared axis give way to its parent's.
            if let Some(on) = c.inherit_breaks {
                if on && !sheet.can_inherit_breaks(id) {
                    return Err(ApiError(NO_INHERITED_BREAKS.to_owned()));
                }
                let taken = if on {
                    Vec::new()
                } else {
                    sheet.inherited_breaks(id)
                };
                let view = &mut sheet.views[i];
                view.breaks.extend(taken);
                view.inherit_breaks = on;
            }
            if let Some(k) = sheet.inherited_break_axis(id) {
                sheet.views[i].breaks.retain(|b| b.direction.axis() != k);
            }
            align(sheet);
            // Its style given: an isometric view's Hidden Edges counts
            // from now on (mitcad#4116).
            if c.style.is_some() {
                sheet.mark_isometric_hidden_lines(id);
            }
        }
        // A model space view turns by quarter turns only, its frame with it
        // (mitcad#6837).
        let turned_view = changed.sheets[si]
            .view(id)
            .filter(|v| v.is_model_space() && (turn.is_some() || c.subject.is_some()))
            .map(|v| (Turn::of(v.rotation), v.hidden));
        if let Some((by, hidden)) = turned_view {
            if !by.is_quarters() {
                return Err(ApiError(QUARTER_TURNS_ONLY.to_owned()));
            }
            if turn.is_some() && !hidden && changed.drafting.get().is_some() {
                set_frame(&mut changed, si, id, None)?;
            }
        }
        // A model space view given another window: a drawing sketch that
        // follows the drafting stays on it (mitcad#6831).
        if let Some((window, ..)) = old.sheets[si]
            .view(id)
            .and_then(|v| v.subject.as_ref())
            .and_then(Subject::model_space)
        {
            changed.keep_sketches_on_drafting(si, id, window);
        }
        // A Flat Pattern view flipped (mitcad#4781): its details, breaks
        // and annotations follow the mirrored projection.
        if c.flipped.is_some() {
            let flipped = |d: &Drawing| match d.sheets[si].view(id).map(|v| &v.subject) {
                Some(Some(Subject::FlatPattern { flipped, .. })) => Some(*flipped),
                _ => None,
            };
            if flipped(&old) != flipped(&changed) {
                self.follow_flat_flip(&old, &mut changed, si, id)?;
            }
        }
        // Oriented in another frame (mitcad#3661): the sections drawn from
        // it keep cutting where they cut, their planes turned into the new
        // frame's coordinates.
        // On every sheet that has views made from it (mitcad#6961).
        changed.link_sheets();
        let (was, now) = (old.sheets[si].frame(id), changed.sheets[si].frame(id));
        if was != now {
            let path = |sheet: &DrawingSheet| sheet.subject(id).oriented_in().map(|o| o.0.clone());
            let map = match now {
                ViewFrame::Component => path(&changed.sheets[si])
                    .and_then(|p| self.frame_of_path(old.component, &p))
                    .map(|placed| inverse(&placed)),
                ViewFrame::Assembly => {
                    path(&old.sheets[si]).and_then(|p| self.frame_of_path(old.component, &p))
                }
            };
            if let Some(map) = map {
                let from = changed.views_from(id);
                let turns = |v: &DrawingView| {
                    from.contains(&v.id) && matches!(v.kind, ViewKind::Section { .. })
                };
                for view in changed
                    .sheets
                    .iter_mut()
                    .filter(|s| s.views.iter().any(turns))
                    .flat_map(|s| s.views.iter_mut())
                    .filter(|v| from.contains(&v.id))
                {
                    if let ViewKind::Section {
                        origin,
                        normal,
                        path,
                        ..
                    } = &mut view.kind
                    {
                        *origin = map.apply_point(*origin);
                        *normal = map.apply_vector(*normal);
                        // Its path's corners with it (mitcad#3954).
                        if let Some(path) = path {
                            for corner in &mut path.corners {
                                *corner = map.apply_point(*corner);
                            }
                        }
                    }
                }
                // And the details keep enlarging what they enlarged: each
                // circle's centre, a point of its parent's view, taken into
                // the model, turned into the new frame and seen again in the
                // parent's view as it is now.
                changed.link_sheets();
                let mut centers: Vec<(usize, u32, P2)> = Vec::new();
                let views = changed
                    .sheets
                    .iter()
                    .enumerate()
                    .flat_map(|(k, s)| s.views.iter().map(move |v| (k, v)))
                    .filter(|(_, v)| from.contains(&v.id));
                for (k, view) in views {
                    let ViewKind::Detail { parent, center, .. } = &view.kind else {
                        continue;
                    };
                    // A Flat Pattern view's as it is drawn (mitcad#7661).
                    let axes =
                        |d: &Drawing| self.current_sheet(d.component, &d.sheets[k]).axes(*parent);
                    let (Ok((eye, x)), Ok((new_eye, new_x))) = (axes(&old), axes(&changed)) else {
                        continue;
                    };
                    let y = cross(eye, x);
                    let point: Vec3 = std::array::from_fn(|k| center[0] * x[k] + center[1] * y[k]);
                    let point = map.apply_point(point);
                    centers.push((
                        k,
                        view.id,
                        [dot(point, new_x), dot(point, cross(new_eye, new_x))],
                    ));
                }
                for (k, id, moved) in centers {
                    if let Some(ViewKind::Detail { center, .. }) = changed.sheets[k]
                        .views
                        .iter_mut()
                        .find(|v| v.id == id)
                        .map(|v| &mut v.kind)
                    {
                        *center = moved;
                    }
                }
            }
        }
        let mut unfit = None;
        if fit {
            // One of ISO 5455's scales that fits its box on the sheet: from
            // its bodies' boxes where it can (mitcad#1997), else from its
            // lines as they are.
            let fitted = match self.box_fitting_scale(&changed, si, id) {
                Some(s) => Some(s),
                None => {
                    let placed = self.placed_view(&changed, si, id);
                    self.drawing_stop()?;
                    fitting_scale(&changed.sheets[si], &placed?.bounds)
                }
            };
            let sheet = &mut changed.sheets[si];
            let i = sheet.view_index(id).expect("found");
            match fitted {
                Some(fitted) => {
                    unfit = fitted.warning();
                    sheet.views[i].scale = Some(fitted.scale);
                    sheet.views[i].scale_notation = None;
                }
                // Nothing of it to measure, as when it hides all it would
                // draw: the scale it has (mitcad#6948).
                None => {
                    sheet.views[i].scale_notation = old.sheets[si]
                        .view(id)
                        .and_then(|v| v.scale_notation.clone());
                }
            }
            align(sheet);
        }
        // A section made a revolved cross-section turns about the middle
        // of its cut faces, and one made removed again goes beside its
        // parent (mitcad#3892); so does a revolved one whose line is drawn
        // again (mitcad#3954).
        let revolved = |d: &Drawing| d.sheets[si].view(id).is_some_and(|v| v.kind.is_revolved());
        let (was_revolved, now_revolved) = (revolved(&old), revolved(&changed));
        if now_revolved && (!was_revolved || c.flip || c.bounded.is_some() || c.line.is_some()) {
            let placed = self.placed_view(&changed, si, id);
            self.drawing_stop()?;
            centre_revolved(&mut changed.sheets[si], id, &placed?);
        } else if was_revolved && !now_revolved {
            let placed = self.placed_view(&changed, si, id);
            self.drawing_stop()?;
            let b = placed?.bounds;
            if !b.is_empty() {
                let s = changed.sheets[si].scale(id);
                let size = [b.width() * s, b.height() * s];
                let (target, _) = self.beside_parent(&changed, si, id, size)?;
                let sheet = &mut changed.sheets[si];
                let anchor = sheet.anchor(id);
                let center = b.center();
                let i = sheet.view_index(id).expect("found");
                sheet.views[i].place = [
                    target[0] - s * (center[0] - anchor[0]),
                    target[1] - s * (center[1] - anchor[1]),
                ];
                align(sheet);
            }
        }
        // Every revolved cross-section on its line, whatever moved, turned
        // or was scaled (mitcad#3892).
        place_revolved(&mut changed.sheets[si]);
        align_followers(&mut changed, &old);
        // What the views alone hide (mitcad#6258), here and on the other
        // sheets; alone, a step of its own, and none when nothing changes.
        let placements = HiddenEdit {
            all: c.hidden_placements.as_deref(),
            hide: c.hide_placements.as_deref(),
            show: c.show_placements.as_deref(),
            in_views: c.in_views,
        };
        let mut hiding = None;
        let mut hidden_in: Vec<u32> = Vec::new();
        if placements.asked() {
            let alone = changed == old;
            let views = self.change_hidden(&mut changed, id, &placements)?;
            if alone {
                if views.is_empty() {
                    return Ok(drawing_hidden_bodies::answer(&changed, id, &views));
                }
                hiding = Some(placements.label(id, &old.name));
            }
            // The other sheets' views projected in this command's job, as
            // this sheet's below.
            for (k, sheet) in changed.sheets.iter().enumerate() {
                if k != si && sheet.views != old.sheets[k].views {
                    self.project_sheet(&changed, k)?;
                }
            }
            hidden_in = views;
        }
        // As the document keeps it (mitcad#6961), to be told apart below.
        changed.link_sheets();
        // Hidden or shown again, nothing else changed (mitcad#2620).
        let only_hidden = c.hidden.is_some() && {
            let mut back = changed.clone();
            let was = old.sheets[si].view(id).is_some_and(|v| v.hidden);
            if let Some(v) = back.sheets[si].views.iter_mut().find(|v| v.id == id) {
                v.hidden = was;
            }
            back.link_sheets();
            back == old
        };
        // A model space view is named by its own number (mitcad#6224).
        let number = old.model_space_number(id);
        let label = if let Some(label) = hiding {
            label
        } else if only_hidden {
            match (c.hidden == Some(true), number) {
                (true, Some(n)) => format!("Hide Model Space View {n} of {}", old.name),
                (true, None) => format!("Hide view {id} of {}", old.name),
                (false, Some(n)) => format!("Show Model Space View {n} of {}", old.name),
                (false, None) => format!("Show view {id} of {}", old.name),
            }
        } else if moved
            && c.scale.is_none()
            && c.style.is_none()
            && c.label.is_none()
            && c.direction.is_none()
            && c.subject.is_none()
            && c.side.is_none()
            && c.breaks.is_none()
            && c.add_break.is_none()
            && c.edit_break.is_none()
            && c.inherit_breaks.is_none()
            && c.local_sections.is_none()
            && c.add_local_section.is_none()
            && c.local_section_depth.is_none()
            && c.remove_local_section.is_none()
            && c.edit_local_section.is_none()
            && c.frame.is_none()
            && c.camera.is_none()
            && turn.is_none()
        {
            match number {
                Some(n) => format!("Move Model Space View {n} of {}", old.name),
                None => format!("Move view {id} of {}", old.name),
            }
        } else if (c.label_offset.is_some() || c.label_move.is_some())
            && !moved
            && c.scale.is_none()
            && c.style.is_none()
            && c.label.is_none()
            && c.direction.is_none()
            && c.subject.is_none()
            && turn.is_none()
        {
            // Its label dragged (mitcad#1909).
            match number {
                Some(n) => format!("Move the label of Model Space View {n} of {}", old.name),
                None => format!("Move the label of view {id} of {}", old.name),
            }
        } else if (c.letter_move.is_some() || c.letter_reset.is_some())
            && !moved
            && c.scale.is_none()
            && c.style.is_none()
            && c.label.is_none()
            && c.direction.is_none()
            && c.subject.is_none()
            && turn.is_none()
        {
            // A section's letter dragged or put back (mitcad#3466).
            let verb = if c.letter_move.is_some() {
                "Move"
            } else {
                "Reset"
            };
            format!("{verb} a letter of view {id} of {}", old.name)
        } else if (c.arrow_move.is_some() || c.arrow_reset.is_some())
            && !moved
            && c.scale.is_none()
            && c.style.is_none()
            && c.label.is_none()
            && c.direction.is_none()
            && c.subject.is_none()
            && turn.is_none()
        {
            // A section's arrow moved or put back (mitcad#3954).
            let verb = if c.arrow_move.is_some() {
                "Move"
            } else {
                "Reset"
            };
            format!("{verb} an arrow of view {id} of {}", old.name)
        } else if c.line.is_some() || c.path.is_some() {
            // Its cutting line drawn again (mitcad#3954).
            format!("Edit the section line of view {id} of {}", old.name)
        } else if update && only_subject(&old, &changed, si, id) {
            // Nothing else changed: Update from Model (mitcad#1293).
            match number {
                Some(n) => format!("Update Model Space View {n} of {}", old.name),
                None => format!("Update view {id} of {}", old.name),
            }
        } else {
            match number {
                Some(n) => format!("Edit Model Space View {n} of {}", old.name),
                None => format!("Edit view {id} of {}", old.name),
            }
        };
        // What it changed projected at the scales it keeps, in this
        // command's job (mitcad#1997): a new scale, direction, style or
        // subject, and the views that follow it. A move projects nothing.
        let moved_only = changed.sheets[si]
            .views
            .iter()
            .zip(&old.sheets[si].views)
            .all(|(a, b)| {
                let mut a = a.clone();
                a.place = b.place;
                a.label_offset = b.label_offset;
                // Its letters moved (mitcad#3466) or its arrows
                // (mitcad#3954): nothing to project.
                a.letter_offsets = b.letter_offsets;
                a.arrow_offsets = b.arrow_offsets;
                // Hidden or shown again: its projection is as it was.
                a.hidden = b.hidden;
                // Its label's zone (mitcad#6959): words only.
                a.show_zone = b.show_zone;
                a == *b
            });
        if !moved_only {
            self.project_sheet(&changed, si)?;
        }
        let mut answer = if placements.asked() {
            drawing_hidden_bodies::answer(&changed, id, &hidden_in)
        } else {
            json!({"drawing": old.uid, "view": id})
        };
        // Fit the Sheet found no scale at which it fits (mitcad#6948).
        if let Some(unfit) = unfit {
            answer["warnings"] = json!([unfit]);
        }
        self.set_drawing(old.uid, label, changed)?;
        Ok(answer)
    }

    fn placed_view(&self, drawing: &Drawing, si: usize, id: u32) -> Result<PlacedView, ApiError> {
        let mut evaluated = self.evaluate_views(drawing, si);
        if let Some(error) = evaluated.errors.remove(&id) {
            return Err(ApiError(format!("view {id}: {error}")));
        }
        let i = *evaluated
            .index_of
            .get(&id)
            .ok_or_else(|| ApiError(format!("there is no view {id}")))?;
        Ok(evaluated.views.swap_remove(i))
    }

    fn placements_in(&self, component: ComponentUid) -> Result<Vec<(Placement, bool)>, String> {
        let assembly = self.live_assembly();
        let prefix = assembly
            .paths_to(component)
            .into_iter()
            .next()
            .ok_or_else(|| format!("{} is not placed in the design", assembly.name(component)))?;
        let back = inverse(&self.path_transform(&prefix));
        let shown_path = |path: &[OccurrenceUid]| {
            path.iter()
                .all(|o| assembly.occurrence(*o).is_some_and(|o| o.visible))
        };
        Ok(self
            .instances()
            .into_iter()
            .filter(|i| i.path.starts_with(&prefix))
            .map(|i| {
                let path = i.path[prefix.len()..].to_vec();
                let shown = self.body_attributes(i.body).visible && shown_path(&path);
                (
                    Placement {
                        path,
                        body: i.body,
                        name: i.name,
                        transform: back.after(&i.transform),
                    },
                    shown,
                )
            })
            .collect())
    }

    fn keyed(&self, shown: &[Shown]) -> Vec<(BodyUid, u128, Transform)> {
        shown
            .iter()
            // A Flat Pattern's blank by what it is made of (mitcad#2280).
            .map(|s| (s.body, self.shown_version(s), s.transform))
            .collect()
    }

    fn shaded(
        &self,
        shown: &[Shown],
        spec: &ViewSpec,
        light: &[bool],
    ) -> Result<Arc<Shading>, String> {
        // Each body's display colours (mitcad#2660), so that a new
        // appearance shades the view anew.
        let colors = shading_colors(self, shown);
        // v3: painted in a visible order, not by the triangles' middles
        // (mitcad#5141). Whether hidden and tangent lines are drawn changes
        // nothing of the faces: a view's Hidden Edges, Tangent Edges or
        // per-body choices (mitcad#5158) shade nothing anew.
        let faces_only = ViewSpec {
            hidden: false,
            smooth: false,
            ..spec.clone()
        };
        let mut fp = Fingerprint::new("drawing-shade-v3");
        // Cut to what each leg shows (mitcad#6999), a straight section's
        // plane too (mitcad#7142).
        if spec.section.is_some() {
            fp.u64(1);
        }
        // And along a local section's boundary.
        if !spec.local.is_empty() {
            fp.u64(2);
        }
        fp.u128(view_key(
            "drawing-shade-v3",
            &self.keyed(shown),
            &faces_only,
        ));
        for (base, faces) in &colors {
            for v in base {
                fp.f64(*v);
            }
            fp.u64(faces.len() as u64);
            for (face, color) in faces {
                fp.u64(*face as u64);
                for v in color {
                    fp.f64(*v);
                }
            }
        }
        // And which of them are light (mitcad#7285).
        if light.contains(&true) {
            fp.u64(3);
            for light in light {
                fp.u64(u64::from(*light));
            }
        }
        let key = fp.finish();
        if let Some(shading) = self.drawing_cache().shading(key) {
            return Ok(shading);
        }
        if cache_only() {
            return Err(NOT_CACHED.to_owned());
        }
        let mut facets = shade_facets(self, shown, spec, &colors)?;
        // The tones a face is lit in, not its colour before that: a face
        // aslant to the eye is light too (mitcad#7285).
        for (_, paint, owner) in &mut facets {
            if light.get(*owner) == Some(&true) {
                paint.colors = paint.colors.map(drawing_explode_step::light);
            }
        }
        // Painted so that the nearest face shows at each point, hidden
        // triangles under the faces in front of them (mitcad#5141), each
        // polygon (a triangle or a piece of one) in its triangle's
        // gradient.
        let shading: Shading = shade_order::visible(&bare(&facets))
            .into_iter()
            .map(|(polygon, k)| (polygon, facets[k].1))
            .collect();
        let shading = Arc::new(shading);
        self.drawing_cache().keep_shading(key, Arc::clone(&shading));
        Ok(shading)
    }

    fn box_fitting_scale(&self, drawing: &Drawing, si: usize, id: u32) -> Option<FittedScale> {
        let sheet = drawing.sheets.get(si)?;
        let view = sheet.view(id)?;
        if !matches!(view.kind, ViewKind::Base { .. }) || !view.breaks.is_empty() {
            return None;
        }
        // A Flat Pattern view along its pattern's frame now (mitcad#2280).
        let spec = self.current_sheet(drawing.component, sheet).spec(id).ok()?;
        let (mut shown, _) = self.view_bodies(drawing.component, sheet, view).ok()?;
        // Its explode view's places and trail lines (mitcad#6948).
        let mut exploded =
            drawing_explode_step::exploded(self, drawing.component, sheet, view, &mut shown)
                .unwrap_or_default();
        if sheet.hides_placements(id) {
            // As large as what it draws (mitcad#6258).
            shown.retain(|s| !view.hides(s.body, &s.path));
        }
        // In its component's own coordinates (mitcad#3661).
        if let Some(back) = self.frame_back(drawing.component, sheet, id) {
            for s in &mut shown {
                s.turn_back(&back);
            }
            exploded.turn(&back);
        }
        // The corners of each body's box where the view shows it, in the
        // view's coordinates: a box that holds the view's lines. The
        // bodies' boxes measured beside each other where the kernel can
        // (mitcad#1997: 884 bodies one after another took 5 s), else body
        // by body.
        let owned: Vec<K::Shape> = shown
            .iter()
            .map(|s| self.shown_shape(s).ok())
            .collect::<Option<_>>()?;
        let shapes: Vec<&K::Shape> = owned.iter().collect();
        let boxes = match self.kernel().bounding_boxes(&shapes) {
            Ok(boxes) if boxes.len() == shapes.len() => boxes,
            _ => shapes
                .iter()
                .map(|shape| self.kernel().bounding_box(shape))
                .collect::<Result<_, _>>()
                .ok()?,
        };
        let mut b = Bounds::empty();
        for (s, boxed) in shown.iter().zip(boxes) {
            // An empty body has no box, and an unbounded one's says nothing
            // of a size (mitcad#6948): the others' alone.
            let Some(boxed) =
                boxed.filter(|b| b.min.iter().chain(&b.max).all(|v| compose::measurable(*v)))
            else {
                continue;
            };
            for corner in boxed.corners() {
                b.add(spec.project(s.transform.apply_point(corner)));
            }
        }
        if b.is_empty() {
            return None;
        }
        for (from, to) in exploded.trails() {
            b.add(spec.project(*from));
            b.add(spec.project(*to));
        }
        fitting_scale(sheet, &b)
    }

    fn project_sheet(&self, drawing: &Drawing, si: usize) -> Result<(), ApiError> {
        self.evaluate_views(drawing, si);
        self.drawing_stop()
    }

    fn drawing_stop(&self) -> Result<(), ApiError> {
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            Err(ModelError::Cancelled.into())
        } else {
            Ok(())
        }
    }

    fn frame_of_path(&self, component: ComponentUid, path: &[OccurrenceUid]) -> Option<Transform> {
        let prefix = self.assembly().paths_to(component).into_iter().next()?;
        let mut full = prefix.clone();
        full.extend_from_slice(path);
        Some(inverse(&self.path_transform(&prefix)).after(&self.path_transform(&full)))
    }

    fn frame_back(
        &self,
        component: ComponentUid,
        sheet: &DrawingSheet,
        id: u32,
    ) -> Option<Transform> {
        if sheet.frame(id) != ViewFrame::Component {
            return None;
        }
        let subject = sheet.subject(id);
        self.frame_of_path(component, &subject.oriented_in()?.0)
            .map(|placed| inverse(&placed))
    }

    fn camera_direction(
        &self,
        component: ComponentUid,
        subject: &Subject,
        frame: ViewFrame,
        camera: Camera,
    ) -> Result<ViewDirection, ApiError> {
        // The design's coordinates into the drawing's component's, then
        // into the occurrence's own for a view oriented in it.
        let prefix = self
            .assembly()
            .paths_to(component)
            .into_iter()
            .next()
            .unwrap_or_default();
        let mut placed = self.path_transform(&prefix);
        if let (ViewFrame::Component, Subject::Occurrence { occurrence }) =
            (frame.effective(subject), subject)
        {
            let mut full = prefix;
            full.extend_from_slice(&occurrence.0);
            placed = self.path_transform(&full);
        }
        let back = inverse(&placed);
        ViewDirection::looking(
            back.apply_vector(camera.toward_eye),
            back.apply_vector(camera.up),
        )
        .ok_or_else(|| {
            ApiError("a view's direction and its up direction must not be parallel".to_owned())
        })
    }
}

/// What a drag edits of a section's, a detail's or an auxiliary view's
/// marks on its parent, as the parent's sheet draws them, into the view's
/// `drawing` query fields; nothing for a view without them there.
fn callout_fields(value: &mut Value, view: &DrawingView, drawn: &SheetDrawn, letter_height: f64) {
    let id = view.id;
    let letter = view.kind.letter();
    // A section's two letters on its parent's line, which a drag moves each
    // on its own (mitcad#3466), the line's start's first.
    if let (Some(at), Some(letter)) = (drawn.letters.get(&id), letter) {
        value["letter_boxes"] =
            json!(at.map(|p| compose::section_letter_box(letter, p, letter_height)));
        // Their anchors, for Snap to Grid (mitcad#4635).
        value["letter_at"] = json!(at);
    }
    // A detail's letter beside its circle, which a drag moves as a
    // section's (mitcad#4635): one box and one anchor.
    if let (Some(at), Some(letter)) = (drawn.detail_letters.get(&id), letter) {
        value["letter_boxes"] = json!([compose::detail_letter_box(letter, *at, letter_height)]);
        value["letter_at"] = json!([at]);
    }
    // An auxiliary view's viewing arrow on its parent (mitcad#5184): its
    // letter's box, which a drag moves as a detail's, and the arrow's tip as
    // a section arrow's end, which a drag moves along its line of sight.
    if let (Some(a), Some(letter)) = (drawn.view_arrows.get(&id), letter) {
        value["letter_boxes"] =
            json!([compose::section_letter_box(letter, a.letter, letter_height)]);
        value["letter_at"] = json!([a.letter]);
        value["cut_line"] = json!({
            "kind": "view_arrow",
            "corners": [],
            "ends": [a.tip],
            "outward": [a.outward],
        });
    }
    // Its line on its parent as a drag edits it (mitcad#3954): the corners
    // of its cut, and each arrow's end with the way along its end leg away
    // from the view.
    if let Some(h) = drawn.handles.get(&id) {
        let kind = match &view.kind {
            ViewKind::Section {
                path: Some(path), ..
            } => path.kind.key(),
            _ => "straight",
        };
        value["cut_line"] = json!({
            "kind": kind,
            "corners": h.corners,
            "ends": h.ends,
            "outward": h.outward,
            // Its depth behind each leg (mitcad#6983): empty without one.
            "depth_lines": h
                .depth_lines
                .iter()
                .map(|d| {
                    json!({
                        "leg": d.leg,
                        "line": d.line,
                        "behind": d.behind,
                    })
                })
                .collect::<Vec<_>>(),
        });
    }
}

/// A view as the `drawings` query lists it under its sheet (mitcad#2620):
/// its id, type, parent, letter, label (what the view is called by, a
/// default one with the drawing's decimal separator) and whether it is
/// hidden, with its annotations (`annotation`, `type`, `hidden`) in the
/// order they were added. Worked out from the definition alone: nothing is
/// projected.
fn sheet_view_row(
    sheet: &DrawingSheet,
    view: &DrawingView,
    separator: mitcad_model_drawing::DecimalSeparator,
) -> Value {
    // A label of the user's stays as typed.
    let label = match &view.label {
        Some(own) => Some(own.clone()),
        None => sheet.named_label(view.id).map(|l| separator.write(&l)),
    };
    json!({
        "view": view.id,
        "type": view.kind.key(),
        "parent": view.kind.parent(),
        // Its parent's sheet, from 0, when that is another one
        // (mitcad#6961); null on its own.
        "parent_sheet": sheet.parent_elsewhere(view.id).map(|p| p.sheet),
        "letter": view.kind.letter(),
        "label": label,
        "hidden": view.hidden,
        "annotations": view
            .annotations
            .iter()
            .map(|a| json!({"annotation": a.id, "type": a.kind.key(), "hidden": a.hidden}))
            .collect::<Vec<_>>(),
        // What is drawn in it, outside the model (mitcad#7451).
        "items": super::drawing_sheet_rows::view_items(view),
        // Its parametric sketches (mitcad#5811), rows under its row.
        "sketches": view
            .sketches
            .iter()
            .map(|s| json!({"sketch": s.id, "name": s.name, "hidden": s.off}))
            .collect::<Vec<_>>(),
    })
}

/// A view's definition and what follows from it, for the `drawing` query;
/// its label as the drawing writes it, with its decimal separator.
fn view_json(
    sheet: &DrawingSheet,
    view: &DrawingView,
    separator: mitcad_model_drawing::DecimalSeparator,
) -> Value {
    let mut value = json!({
        "id": view.id,
        "type": view.kind.key(),
        "parent": view.kind.parent(),
        // Its parent's sheet, from 0, when that is another one
        // (mitcad#6961: its line, circle or arrow is drawn there); null on
        // its own.
        "parent_sheet": sheet.parent_elsewhere(view.id).map(|p| p.sheet),
        "place": view.place,
        "scale": sheet.scale(view.id),
        // An architectural scale as it was chosen (mitcad#5022), else 1:n.
        "scale_text": sheet.scale_text(view.id),
        "own_scale": view.scale.is_some() && !view.sheet_scale,
        // Whether it follows the sheet's scale (mitcad#6965), and that
        // scale as the sheet writes it; null where the view cannot take it:
        // the view whose scale it is, a revolved cross-section.
        "sheet_scale": sheet.follows_sheet_scale(view.id),
        "sheet_scale_text": sheet.check_sheet_scale(view.id).ok().and_then(|()| {
            sheet.title_scale_view().map(|title| sheet.scale_text(title.id))
        }),
        // What it would be without its own: its parent's (twice that for
        // a detail), 1:1 for a base view.
        "automatic_scale": match &view.kind {
            ViewKind::Base { .. } => scale_text(1.0),
            ViewKind::Detail { parent, .. } => scale_text(2.0 * sheet.scale(*parent)),
            kind => kind
                .parent()
                .map_or_else(|| scale_text(1.0), |p| sheet.scale_text(p)),
        },
        "style": sheet.style(view.id),
        "own_style": view.style.is_some(),
        // Why its style's hidden_lines draws nothing (mitcad#2447):
        // "isometric", "section", or null.
        "no_hidden_lines": sheet.no_hidden_lines(view.id).map(|why| why.key()),
        "label": sheet.label_in(view.id, separator),
        // Where its label was dragged (mitcad#1909), null when it was not.
        "label_offset": view.label_offset,
        // Where a section's letters were dragged from behind their arrows
        // (mitcad#3466), the line's start's first; zero where they were not.
        "letter_offsets": view.letter_offsets,
        // How far its arrows were moved along their end legs (mitcad#3954),
        // sheet mm, the line's start's first; zero where they were not.
        "arrow_offsets": view.arrow_offsets,
        // The sheet axis it shares with its parent, or an auxiliary view's
        // projection line (mitcad#5184) as a direction on the sheet.
        "aligned": match (sheet.aligned_axis(view.id), sheet.aligned_direction(view.id)) {
            (Some(k), _) => json!(if k == 0 { "x" } else { "y" }),
            (None, Some(d)) => json!(d),
            (None, None) => Value::Null,
        },
        // Its own breaks, in the view's coordinates (mitcad#4712: edited
        // in place by their index).
        "breaks": view.breaks,
        // Inherit Break (mitcad#4712): whether it can take its parent's
        // breaks (a projected view in line with its parent), whether it
        // is set, and the parent's breaks it draws with its own.
        "can_inherit_breaks": sheet.can_inherit_breaks(view.id),
        "inherit_breaks": view.inherit_breaks,
        "inherited_breaks": sheet.inherited_breaks(view.id),
        // Its local sections (mitcad#3519): each boundary in the view's
        // coordinates and its depth.
        "local_sections": view.local_sections,
        "center_marks": view.center_marks,
        "retrieved_dimensions": view.retrieved_dimensions,
        "model_annotations": view.model_annotations,
        "annotations": view.annotations.iter().map(|a| a.id).collect::<Vec<_>>(),
        // Turned on the sheet, and what is drawn in it (mitcad#729).
        "rotation": view.rotation,
        "sketch": view.sketch.iter().map(|k| k.id()).collect::<Vec<_>>(),
        // Its own widths and patterns of edges, bodies and occurrences
        // (mitcad#1546).
        "lines": view.lines,
        // How many of its choices leave their lines out, and its automatic
        // centre marks hidden one by one (mitcad#5933).
        "lines_hidden": view.lines.iter().filter(|l| !l.shown).count(),
        "hidden_marks": view.hidden_marks,
        // Its own hidden and tangent edges chosen per body or occurrence
        // (mitcad#5158), which the Shows list's Hidden and Tangent columns
        // show; a view that takes its parent's style follows its parent's.
        "body_edges": view.body_edges,
        // The bodies and occurrences it alone hides (mitcad#6258).
        "hidden_placements": view.hidden_placements,
        // The explode view it shows, its base view's (mitcad#2113); null:
        // assembled.
        "explode": sheet.explode(view.id),
        // The one step of it the view shows (mitcad#7285), by its identity;
        // the listing gives its number, `explode_step`. Null: every step.
        "explode_step_id": sheet.explode_step(view.id),
        // Hidden on the sheet (mitcad#2620): listed, not drawn.
        "hidden": view.hidden,
        // Whose coordinates it looks in (mitcad#3661): `component` (its one
        // occurrence's own) or `assembly`; its base view's.
        "frame": sheet.frame(view.id).key(),
        // Its threads drawn by convention (mitcad#4690), its own.
        "thread_symbols": view.thread_symbols,
        // Its parametric sketches (mitcad#5811), as the Drawings panel
        // lists them under it.
        "sketches": view.sketches.iter().map(|s| json!({
            "id": s.id,
            "name": s.name,
            "shown": !s.off,
        })).collect::<Vec<_>>(),
    });
    // Show Zone in Label (mitcad#6959), its own; the drawn sheet gives the
    // `zone` named.
    value["show_zone"] = json!(view.show_zone);
    match &view.kind {
        ViewKind::Base { direction } => {
            value["direction"] = serde_json::to_value(direction).unwrap_or(Value::Null);
            value["subject"] = serde_json::to_value(sheet.subject(view.id)).unwrap_or(Value::Null);
            // What a model space view is named by (mitcad#6105).
            if let Some(number) = view.model_space_number {
                value["model_space_number"] = json!(number);
            }
        }
        ViewKind::Projected { side, .. } => value["side"] = json!(side),
        ViewKind::Section {
            letter,
            hatch,
            span,
            bounded,
            path,
            section_type,
            placement,
            depth,
            ..
        } => {
            value["letter"] = json!(letter);
            value["hatch"] = json!(hatch);
            value["span"] = json!(span);
            // Limited to its line, or of the whole plane (mitcad#2479).
            value["bounded"] = json!(bounded);
            // Its cutting line's kind (mitcad#3954): straight, offset or
            // angled.
            value["cut"] = json!(path.as_ref().map_or("straight", |p| p.kind.key()));
            // A section view or a cross-section, removed or revolved
            // (mitcad#3892).
            value["section_type"] = json!(section_type.key());
            value["placement"] = json!(placement.key());
            // Its Section Depth (mitcad#6983); null: everything behind the
            // cut.
            value["depth"] = json!(depth);
        }
        // Its letter, the direction to its eye and its arrow's point
        // (mitcad#5184).
        ViewKind::Auxiliary {
            letter,
            origin,
            toward_eye,
            ..
        } => {
            value["letter"] = json!(letter);
            value["toward_eye"] = json!(toward_eye);
            value["origin"] = json!(origin);
        }
        ViewKind::Detail {
            letter,
            center,
            radius,
            parent,
        } => {
            value["letter"] = json!(letter);
            // A detail of a model space view (mitcad#6960): drawn from
            // `drafting_view` as its parent is.
            if sheet.is_model_space_detail(view.id) {
                value["model_space"] = json!(true);
            }
            // The circle on the parent, on the parent's sheet.
            if let Some(p) = sheet.known_view(*parent) {
                let map = view_map(sheet, p);
                value["circle"] = json!({
                    "center": map.at(*center),
                    "radius": radius * map.scale,
                });
            }
        }
    }
    value
}

fn pen_name(pen: Pen) -> &'static str {
    pen.name()
}

/// The pens' widths and dashes (sheet millimetres) by their names, as the
/// writers draw them (mitcad#1112): the application draws the sheet with
/// these instead of a copy of its own; the widths by the drawing's Line
/// Widths (mitcad#4683).
pub(super) fn pens_json(widths: &mitcad_model_drawing::sheet::LineWidths) -> Value {
    let pens: serde_json::Map<String, Value> = Pen::ALL
        .iter()
        .map(|p| {
            (
                p.name().to_owned(),
                json!({"width": p.width_in(widths), "dashes": p.dashes()}),
            )
        })
        .collect();
    Value::Object(pens)
}

/// A sheet's groups for the application to draw: each item with its pen,
/// points in sheet millimetres.
/// A sheet's model space viewports' groups without their lines, marked
/// `drafting` (mitcad#4737): the asker draws them from `drafting_view`.
fn drafting_groups_left_empty(sheet: &mut Value) {
    let ids: Vec<Value> = sheet["views"]
        .as_array()
        .map(|views| {
            views
                .iter()
                // And their details (mitcad#6960).
                .filter(|v| v["subject"]["type"] == "model_space" || v["model_space"] == true)
                .filter_map(|v| v.get("group").cloned())
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    if let Some(groups) = sheet["groups"].as_array_mut() {
        for group in groups.iter_mut().filter(|g| ids.contains(&g["id"])) {
            group["items"] = json!([]);
            group["drafting"] = json!(true);
        }
    }
}

pub(super) fn groups_json(sheet: &Sheet) -> Value {
    Value::Array(sheet.groups.iter().map(group_json).collect())
}

/// A sheet's groups as [`groups_json`] gives them, for an asker that holds
/// shaded views (mitcad#4558, the `drawing` query's `known_shading`): each
/// group that starts with shaded areas with their `shade_key` and
/// `shade_count`; one whose key the asker holds without those areas
/// (`shades_kept`), its other items as they are. `runs`: [`shade_runs`].
pub(super) fn groups_json_known(
    sheet: &Sheet,
    runs: &[Option<(String, usize)>],
    known: &BTreeMap<String, String>,
) -> Value {
    Value::Array(
        sheet
            .groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let Some((key, count)) = runs.get(i).and_then(Option::as_ref) else {
                    return group_json(group);
                };
                let kept = group.id.as_ref().and_then(|id| known.get(id)) == Some(key);
                let mut out = group_json_from(group, if kept { *count } else { 0 });
                out["shade_key"] = json!(key);
                out["shade_count"] = json!(count);
                if kept {
                    out["shades_kept"] = json!(true);
                }
                out
            })
            .collect(),
    )
}

/// Each group of a sheet (by its index) that has an id and starts with
/// shaded areas (mitcad#4558: a shaded view's, under its lines): the key of
/// those areas, which any change of their points or paints changes, and
/// how many there are; None for the other groups.
pub(super) fn shade_runs(sheet: &Sheet) -> Vec<Option<(String, usize)>> {
    sheet
        .groups
        .iter()
        .map(|group| {
            group.id.as_ref()?;
            let count = group
                .items
                .iter()
                .take_while(|item| matches!(item, Item::Shade { .. }))
                .count();
            (count > 0).then(|| (shade_key(&group.items[..count]), count))
        })
        .collect()
}

/// How many shaded areas of a sheet's groups ([`shade_runs`]) the asker
/// does not hold (`known`: the `drawing` query's `known_shading`).
pub(super) fn unsent_shading(
    sheet: &Sheet,
    runs: &[Option<(String, usize)>],
    known: &BTreeMap<String, String>,
) -> usize {
    sheet
        .groups
        .iter()
        .zip(runs)
        .filter_map(|(group, run)| {
            let (key, count) = run.as_ref()?;
            let held = group.id.as_ref().and_then(|id| known.get(id)) == Some(key);
            (!held).then_some(*count)
        })
        .sum()
}

/// The key of a run of shaded areas (mitcad#4558): 128 bits of their
/// points and paints, in hex. Two lanes of a multiply and rotate hash over
/// the numbers' bits: quick over hundreds of thousands of areas, and not a
/// cryptographic hash (it tells apart the shadings a document draws).
pub(super) fn shade_key(items: &[Item]) -> String {
    const SEEDS: [u64; 2] = [0x243f_6a88_85a3_08d3, 0x1319_8a2e_0370_7344];
    const PRIMES: [u64; 2] = [0x517c_c1b7_2722_0a95, 0x9e37_79b9_7f4a_7c15];
    let mut lanes = SEEDS;
    let mut word = |w: u64| {
        for (lane, prime) in lanes.iter_mut().zip(PRIMES) {
            *lane = (lane.rotate_left(5) ^ w).wrapping_mul(prime);
        }
    };
    word(items.len() as u64);
    for item in items {
        if let Item::Shade { points, paint } = item {
            word(points.len() as u64);
            for p in points {
                word(p[0].to_bits());
                word(p[1].to_bits());
            }
            for v in paint.from.iter().chain(&paint.to) {
                word(v.to_bits());
            }
            for color in &paint.colors {
                for v in color {
                    word(v.to_bits());
                }
            }
        }
    }
    format!("{:016x}{:016x}", lanes[0], lanes[1])
}

/// One such group, also sent on its own as an annotation's drag preview.
pub(super) fn group_json(group: &Group) -> Value {
    group_json_from(group, 0)
}

/// A group as [`group_json`] gives it, its first `skip` items left out
/// (mitcad#4558: the shaded areas the asker holds).
fn group_json_from(group: &Group, skip: usize) -> Value {
    let items: Vec<Value> = group
        .items
        .iter()
        .enumerate()
        .skip(skip)
        .map(|(index, item)| match item {
            // A title block line's Pattern Scale (mitcad#6007): its pen's
            // dashes and gaps `dash_scale` times as long; left out at 1.
            Item::Line { pen, a, b } => {
                let mut line = json!({"line": [a, b], "pen": pen_name(*pen)});
                let scale = group.dash_scale(index);
                if scale != 1.0 {
                    line["dash_scale"] = json!(scale);
                }
                line
            }
            Item::Arc {
                pen,
                center,
                radius,
                start,
                end,
            } => json!({"arc": {"center": center, "radius": radius, "start": start,
                        "end": end}, "pen": pen_name(*pen)}),
            Item::Polyline {
                pen,
                points,
                closed,
            } => json!({"polyline": points, "closed": closed, "pen": pen_name(*pen)}),
            Item::Fill { points } => json!({ "fill": points }),
            // Its gradient (mitcad#2660): `colors[0]` at `from`, `colors[1]`
            // at `to`, sRGB 0 to 1.
            Item::Shade { points, paint } => json!({"shade": points, "from": paint.from,
                        "to": paint.to, "colors": paint.colors}),
            // A title block's image (mitcad#1625): the file as
            // base64, stretched over its box.
            Item::Image {
                at,
                size,
                kind,
                data,
            } => json!({"image": data.base64(), "format": kind.name(), "at": at,
                        "size": size}),
            // Its `width` as the layout measures it (mitcad#4412): the
            // application paints the text that wide, whatever font the
            // platform gives it, so that it ends where the PDF's does.
            // A table's styled header (mitcad#5247): `bold` and `italic`
            // when set, its width the bold letters'.
            Item::Text {
                at,
                height,
                angle,
                anchor,
                text,
                face,
            } => {
                let mut item = json!({"text": text, "at": at, "height": height, "angle": angle,
                "width": text_width_in(text, *height, *face),
                "anchor": match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                }});
                if face.bold {
                    item["bold"] = json!(true);
                }
                if face.italic {
                    item["italic"] = json!(true);
                }
                item
            }
        })
        .collect();
    let mut out = json!({"class": group.class, "id": group.id, "items": items});
    // An annotation's own color (mitcad#3188): its lines, arrows and texts
    // drawn in it, `#rrggbb`.
    if let Some(color) = group.color {
        out["color"] = json!(color.hex());
    }
    // Its texts' ink apart from its lines (mitcad#5680), `#rrggbb`, the
    // sheet's black for Auto; left out while its texts are in `color`.
    if group.text_color != group.color {
        out["text_color"] = json!(group.text_color.map_or("#000000", |c| c.hex()));
    }
    // Faded on the screen (mitcad#6137): its opacity, 0 to 255, as the
    // drafting view's tiles give a faded pen's; left out while opaque.
    if group.faded {
        out["alpha"] = json!(faded_alpha(None));
    }
    out
}

/// The colors a drawing annotation takes (mitcad#3188), in the panel's
/// order: each one's name, its `#rrggbb` on the sheet and its color index
/// in a DXF or DWG file.
pub(super) fn annotation_colors_json() -> Value {
    Value::Array(
        AnnotationColor::ALL
            .iter()
            .map(|c| json!({"color": c.key(), "rgb": c.hex(), "index": c.index()}))
            .collect(),
    )
}

/// The scale of ISO 5455 at which a view's box fits the sheet's area for
/// views ([`compose::view_scale`]); None for a box of nothing.
fn fitting_scale(sheet: &DrawingSheet, b: &Bounds) -> Option<FittedScale> {
    compose::view_scale(sheet.dimensions().into(), view_area(sheet), b)
}

/// An export's options and bodies from a `layout`: export_drawing's fields
/// without `path` and `format`.
pub(super) fn layout_options(layout: &Value) -> Result<(DrawingOptions, Vec<String>), ApiError> {
    let mut map = match layout {
        Value::Object(map) => map.clone(),
        _ => return Err(ApiError("a layout is export_drawing's options".to_owned())),
    };
    let bodies: Vec<String> = match map.remove("bodies") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => serde_json::from_value(value)
            .map_err(|e| ApiError(format!("invalid layout bodies: {e}")))?,
    };
    let options = serde_json::from_value(Value::Object(map))
        .map_err(|e| ApiError(format!("invalid layout: {e}")))?;
    Ok((options, bodies))
}

/// `drawing_snap` of an `add_drawing_view` with its `at` (mitcad#5970): the
/// view its placing click adds, worked out as the command works it out,
/// with `on_grid` unless `free`, and not stored. Answer: its `place` (on
/// the sheet's grid while the drawing's Snap to Grid is on, an aligned
/// view's along its parent only), its `box` on the sheet and the box's
/// middle `at`, `snapped` whether the grid took part and then its `grid`.
pub(super) fn view_landing_json<K: Kernel>(
    doc: &Document<K>,
    fields: serde_json::Map<String, Value>,
    free: bool,
) -> Result<Value, ApiError> {
    let mut c: AddViewCommand = super::parse(Value::Object(fields), "command")?;
    if c.at.is_none() {
        return Err(ApiError(
            "drawing_snap snaps a placing click: the command has no `at`".to_owned(),
        ));
    }
    c.on_grid = !free;
    let mut phases = Phases::new(|| format!("add view to {}", c.drawing));
    let added = doc.define_added_view(&c, &mut phases)?;
    let (si, id, grid) = (c.sheet, added.id, added.grid);
    let changed = added.drawing;
    let place = changed.sheets[si].view(id).expect("added").place;
    let b = doc.placed_view(&changed, si, id)?.sheet_box();
    phases.mark("box");
    let mut value = json!({"place": place, "snapped": grid.is_some()});
    if !b.is_empty() {
        value["box"] = json!([b.min, b.max]);
        value["at"] = json!(b.center());
    }
    if let Some(step) = grid {
        value["grid"] = json!(step);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{Bounds, P2, clear_of};

    fn bounds(min: P2, max: P2) -> Bounds {
        let mut b = Bounds::empty();
        b.add(min);
        b.add(max);
        b
    }

    #[test]
    fn a_new_view_goes_clear_of_the_others_inside_the_sheet() {
        let area = ([0.0, 0.0], [100.0, 100.0]);
        let size = [10.0, 10.0];
        let right = [1.0, 0.0];
        let middle = [bounds([40.0, 40.0], [60.0, 60.0])];
        // Free: where asked.
        assert_eq!(
            clear_of(&middle, area, [20.0, 20.0], size, right, true),
            [20.0, 20.0]
        );
        // On a view: moved on past it.
        let t = clear_of(&middle, area, [50.0, 50.0], size, right, true);
        assert!(t[0] - 5.0 >= 65.0 - 1e-9 && t[0] + 5.0 <= 100.0, "{t:?}");
        // No room that way inside the sheet: the other way.
        let wide = [bounds([40.0, 40.0], [100.0, 60.0])];
        let t = clear_of(&wide, area, [50.0, 50.0], size, right, true);
        assert!(t[0] + 5.0 <= 35.0 + 1e-9 && t[0] - 5.0 >= 0.0, "{t:?}");
        // No room at all: where asked, overlapping, never off the sheet.
        let across = [bounds([0.0, 40.0], [100.0, 60.0])];
        assert_eq!(
            clear_of(&across, area, [50.0, 50.0], size, right, true),
            [50.0, 50.0]
        );
        // A view beside its parent never goes back past it: with no room
        // the way it moves, it stays where it would go.
        assert_eq!(
            clear_of(&wide, area, [50.0, 50.0], size, right, false),
            [50.0, 50.0]
        );
        let t = clear_of(&middle, area, [50.0, 50.0], size, right, false);
        assert!(t[0] - 5.0 >= 65.0 - 1e-9, "{t:?}");
    }
}
