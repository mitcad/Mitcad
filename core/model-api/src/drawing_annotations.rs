// SPDX-License-Identifier: MIT
//! Annotations on drawings' views (mitcad#707 phase 2,
//! `mitcad_model_drawing::annotate`; reference/drawing-annotations.md, "Annotations on drawing
//! views"): the commands `add_drawing_annotation`,
//! `edit_drawing_annotation` and `delete_drawing_annotation`, the
//! `drawing_pick` query, and the annotations worked out when a sheet is
//! drawn.
//!
//! A pick names model topology through its view: a body the view shows
//! (with the occurrence that places it) and one of its edges or faces by
//! its topological name. A click on a sheet is turned into such a pick
//! here: the kernel lists the body's named edges, round faces and planar
//! faces (`Kernel::edge_geometries`, `Kernel::face_geometries`, kept per
//! shape version in the projection cache), each is projected as the view
//! sees it, and the one nearest the click is taken. A view sees what it
//! shows (mitcad#717): a section what lies behind its plane (and a planar
//! face where its plane cuts it, the piece of its cut line under the click,
//! mitcad#1361), a detail what lies in its circle, a
//! broken view what lies beside its bands; of picks as near as one
//! another, one the view draws as a visible line goes first, then the one
//! nearest the eye. When the sheet is drawn each pick is looked up again
//! by its name (`Kernel::edge_geometry`, `Kernel::face_geometry`), so the
//! annotation follows the model; a pick that is gone makes it broken.
//!
//! Values are written by #702's engine (`annotations.rs`): the same
//! prefixes, decimals, own texts, tolerances and fit codes as the
//! dimensions of the model. On a pictorial view (an isometric one) a
//! length seen along the view's x or y, an ordinate and an angle would be
//! foreshortened: they are refused there, and an aligned dimension
//! measures the true distance of its picks in 3D.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::annotations::{
    FormatEdit, ModelItem, ModelShape, Units as WordUnits, frame_words, present, value_text,
    value_text_as,
};
use super::drawing_silhouettes::{self as silhouettes, SeenOutline};
use super::drawing_tables::{PartsList, RowKey, TableEdit, own_title, row_of};
use super::drawing_templates::TitleContext;
use super::drawing_view_sketch as view_sketch;
use super::drawings::{Evaluated, ListedBody, Shown};
use super::face_lists::{recognise_listed_edges, recognise_listed_faces};
use super::prelude::*;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use mitcad_model::drawing::ViewEdgeKind;
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::drawing::DIMENSION_TEXT;
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::{Curve3, Kernel, KernelError};
use mitcad_model::notice::Notice;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Transform;
use mitcad_model::{
    AnnotationFormat, Document, GeometricTolerance, MeasureKind, MeasurePick, Tolerance,
};
use mitcad_model_drawing::annotate::{
    self, Along, AnnotationColor, AnnotationType, BodyGeometry, CenterReach, CurvedFace, Drawn,
    FlatFace, Frame, MarkArm, PenPattern, PenWidth, PickPoint, RoundFace, Seen, SheetNote,
    SketchItem, SketchPen, SketchPenName, SurfaceFinish, Terminator, TorusFace, ViewAnnotation,
    ViewPick, Want, WeldKind, WeldSide, WeldSymbol,
};
// Edge break symbols (mitcad#3793).
use mitcad_model_drawing::annotate::{EdgeBreak, EdgeDeviation};
// Dimension arrows inside or outside by choice (mitcad#4120).
use mitcad_model_drawing::annotate::ArrowSide;
// One end of a dimension hidden (mitcad#5481).
use mitcad_model_drawing::annotate::{DimensionEnd, HIDE_END_TAKEN};
// A hole callout's pitch circle and placeholders (mitcad#6706).
use mitcad_model_drawing::annotate::HOLE_CIRCLE_TAKEN;
// An outline around a dimension's value (mitcad#7749).
use mitcad_model_drawing::annotate::OUTLINE_TAKEN;
use mitcad_model_drawing::compose::sketch_dimension_words;
// Snap to Grid (mitcad#4276, mitcad#7441).
use mitcad_model_drawing::grid;
use mitcad_model_drawing::hole_words::HoleWords;
// Colors of texts, symbols and tables, texts apart from lines (mitcad#5680).
use mitcad_model_drawing::annotate::{COLOR_TAKEN, TextColor};
// A circle seen tilted, the ellipse the view draws (mitcad#6148).
use mitcad_model_drawing::annotate::SeenEllipse;
// Surface finish symbols square to their pick (mitcad#4170).
use mitcad_model_drawing::annotate::FinishSide;
// The ends of centre lines as a dimension's points (mitcad#4289;
// reference/drawing-annotations.md, "Picks of drawn lines").
use mitcad_model_drawing::annotate::is_center_end;
use mitcad_model_drawing::annotate::is_view_line_end;
// Circles and arcs drawn in a view as a dimension's picks (mitcad#6705).
use mitcad_model_drawing::annotate::is_view_arc;
use mitcad_model_drawing::clip::ViewMap;
// Bold, Italic and Underline, and custom tables of the sheet (mitcad#5430).
use mitcad_model_drawing::compose::{
    Bounds, EdgeSeen, PlacedView, SketchDimension, ViewRole, view_bounds,
};
use mitcad_model_drawing::custom_table_def::{CellEdit, CustomTable, TableChange};
use mitcad_model_drawing::def::{
    BreakDirection, Drawing, DrawingDefaults, DrawingSheet, DrawingUid, HiddenMark, Subject,
    ViewKind,
};
use mitcad_model_drawing::internal::BodyInView;
use mitcad_model_drawing::sheet::{Group, Item, Pen};
use mitcad_model_drawing::tables::CellAlign;
use mitcad_model_drawing::tables::{
    BEND_COLUMNS, HOLE_COLUMNS, Levels, PARTS_COLUMNS, TableData, TableEdges, TableSettings,
    check_fit, header, lay_out_table, place_keeping_corner, table_block_edges, title_room,
};
use mitcad_model_drawing::text_style::TextStyle;
use mitcad_model_drawing::{
    CutFace, CutPlane, P2, Standard, Units, ViewCurve, ViewSpec, ViewSpline, clip,
};

// A parts list's missing balloons, added once (mitcad#3646).
mod balloon_fill;
use balloon_fill::BalloonFill;
// Round faces whose ends are no circles, and their cut lines on a section
// (mitcad#4047: a cross hole of a turned part).
mod cross_holes;
// Tangent Near and Tangent Far of circles and arcs for a dimension from a
// straight edge (mitcad#4285).
mod tangents;
// The circles where a section's plane cuts a torus face through its axis
// or a sphere face (mitcad#4324: a fillet round a turned part).
mod round_cuts;
// The two outlines of a round face seen from the side as its diameter
// (mitcad#4356).
mod round_outlines;
// Edges a detail view's circle cuts: picked where the view draws them,
// and the points where the circle cuts them (mitcad#4411).
mod detail_cuts;
// A thread's lines as a dimension's pick, its designation as the value
// (mitcad#4573).
mod thread_picks;
// Where two edges a view draws cross, as a dimension's point
// (mitcad#4626; reference/drawing-annotations.md, "Picks on drawing views").
mod edge_crossings;
// A Flat Pattern view seen from its other side: its details and
// annotations follow the mirrored projection (mitcad#4781).
mod flat_flip;
pub(crate) use flat_flip::FlatFlipOps;
// What a view's picks are found among kept between picks, and the hidden
// and tangent lines near a pick from the bodies there (mitcad#4888).
mod pick_cache;
// The lists a click compares a view's candidates with, looked up by each
// pick's body, edge and face (mitcad#5041).
mod pick_index;
use pick_index::PickIndex;
// The straight edge an auxiliary view is taken square to, picked on its
// parent (mitcad#5184).
mod auxiliary_edge;
pub(crate) use auxiliary_edge::auxiliary_edge;
// Edges that are no lines and no circles seen as the circle they lie on
// (mitcad#5409: a bend's edge where a cut wrapped over the bend meets it).
mod curved_edges;
// The straight lines drawn in a view, each found once per draw of the view
// whatever refers to it (mitcad#6724).
mod drawn_lines;
pub use drawn_lines::drawn_lines_found;
// Which of them lead back to themselves, found in one pass (mitcad#6825).
mod line_loops;
pub use line_loops::drawn_lines_looked_at;
// A table docked to the sheet's frame or title block: where the sheet
// draws it, and its drag's snap onto them (mitcad#5473).
mod table_dock;
pub(crate) use table_dock::{drawn_table_place, snap_table_drag};

// Annotations of what is drawn on the sheet: its lines, arcs and circles
// picked, snapped to and dimensioned (mitcad#5553).
mod sheet_drawn;
pub(crate) use sheet_drawn::{adds_on_sheet, snap_new_drawn};
// A drag of one snaps as a view's (mitcad#5682).
pub(crate) use sheet_drawn::snap_moved_drawn;
// Circles and arcs drawn in a view as a dimension's picks (mitcad#6705).
mod view_arcs;
// Inspection balloons, fiducials and inspection tables (mitcad#6963).
mod inspection;
// A page of the Notebook on a sheet (mitcad#8137).
mod notebook_page;
// A table of the design's parameters on a sheet (mitcad#8220).
mod parameter_table;
pub(crate) use inspection::{
    AddFiducialCommand, AddInspectionBalloonsCommand, AddInspectionTableCommand, add_balloons,
    add_fiducial, add_table, apply_format as apply_inspection_format,
    items_json as inspection_items_json, renumber as renumber_inspection_balloons,
    save_format as save_inspection_format, snap_drag as snap_inspection_drag,
};
pub(crate) use parameter_table::{
    apply_format as apply_parameter_format, save_format as save_parameter_format,
    snap_drag as snap_parameter_drag,
};
// Free-form edges picked and marked along the curve the view draws, for
// Edit Line and Hide Edge (mitcad#6952).
mod free_form_picks;
pub(crate) use curved_edges::sampled_edge;
// Picks on a section view of more than one leg: each leg by its own plane,
// an angled section's where the view draws it turned (mitcad#6999).
mod legs;
use legs::{ANOTHER_LEG, CutAt, Gone, Legs, OnLeg, Whole, same_place};
pub(super) use legs::{edge_turns, leaves_some, points_turns};
// The ends and the middles of the straight lines a view draws for circles
// seen edge on and round faces seen from the side (mitcad#7745).
mod line_ends;
// The near and the far sides of two rounds measured along one direction
// (mitcad#7829).
mod tangent_sides;

/// A pick as a command gives it: model topology, or a point on the sheet
/// (mm) where the nearest pick of the view is found; or a line, an arc or
/// a circle drawn on the sheet (mitcad#5553, an annotation of what is drawn
/// there).
// Read from a command and gone with it: one value, so a boxed pick would
// save nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum PickInput {
    Pick(ViewPick),
    Point(P2),
    Drawn(mitcad_model_drawing::drawn_def::DrawnPick),
}

/// Linear dimensions made at once: from the first pick to each other one
/// (baseline, stacked) or from each to the next (chain, in a row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Series {
    Baseline,
    Chain,
}

/// The view's x and y, either way: the directions a click finds extreme
/// points along (mitcad#1909).
const AXES: [P2; 4] = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
/// The paper between the dimension lines of a baseline series, mm.
const BASELINE_STEP: f64 = 7.0;
/// How far a model point may lie in front of a section's plane and still
/// be seen, mm.
const CUT_TOLERANCE: f64 = 1e-6;
/// How far a section's cut edge may lie from a planar face to be its cut,
/// mm.
const PLANE_TOLERANCE: f64 = 1e-3;
/// Picks within this of the nearest (paper mm) are as near as it: the one
/// drawn as a visible line goes first, then the one nearest the eye.
const PICK_TIE: f64 = 0.25;
/// How far a corner on a circle seen edge on, drawn as a straight line,
/// comes before that circle (mitcad#7653), as a share of the line from the
/// corner to its end past the click. Less than a quarter, from where a
/// whole line's centre is the nearer point: between the two the circle is
/// picked.
const CORNER_SHARE: f64 = 1.0 / 6.0;
/// How near a visible line of the view a pick's point must lie to count as
/// seen on it, paper mm.
const VISIBLE_NEAR: f64 = 0.05;
/// How far a chord of the mark of a circle seen tilted (mitcad#6148) may
/// lie from the ellipse the view draws, paper mm.
const MARK_DEFLECTION: f64 = 0.01;
/// A parts list's balloons (mitcad#725): their column's distance right
/// of the view's box and the room of each, paper mm.
const BALLOON_COLUMN: f64 = 15.0;
const BALLOON_ROW: f64 = 12.0;
/// How near a drawn line's or arc's point must lie to the point of the
/// model it refers to (mitcad#3323), view mm: the snap's own place, given
/// back on the sheet.
const REF_NEAR: f64 = 1e-6;

/// Why an annotation other than an angle takes no sector (mitcad#4500).
const SECTOR_OF_ANGLE: &str = "only an angle dimension measures another corner of its lines";

/// Why another annotation takes no Center Text (mitcad#7441).
const CENTER_TEXT_OF_LINEAR: &str =
    "only a linear dimension's text goes back to the middle between its extension lines";

/// Why a line, an arc or a text drawn outside the model takes no new type
/// or view (mitcad#5246).
const REATTACHED_ON_VIEW: &str =
    "only an annotation on a view drawn from its picks is re-attached to another type or view";

/// Why an item takes no rectangle's corners (mitcad#5357).
const NOT_A_RECTANGLE: &str = "only a rectangle drawn with the Rectangle tool takes its corners";
/// What takes a style of its own (mitcad#5430).
const STYLED_TEXTS: &str =
    "only a note, a text, a title block field or a table's cell has a style of its own";
/// What a custom table's edit is for (mitcad#5430).
const NOT_A_CUSTOM_TABLE: &str = "only a custom table has rows, columns and cells to edit";

/// A rectangle's corners from two opposite ones (mitcad#4685,
/// mitcad#5357): `a` first, `b` third, its sides along the sheet's axes.
fn rectangle_corners(a: P2, b: P2) -> [P2; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}

/// The types a dimension re-attached may take (mitcad#5246): the Dimension
/// tool's.
fn retypes(kind: AnnotationType) -> bool {
    matches!(
        kind,
        AnnotationType::Linear
            | AnnotationType::Angle
            | AnnotationType::Radius
            | AnnotationType::Diameter
    )
}

/// Whether a balloon may point at a pick (mitcad#725): a straight edge,
/// not a point of one, that the view sees; with whether the view draws it
/// as a visible line, which a balloon takes first.
fn balloon_edge(view: &ViewAt<'_>, c: &Candidate) -> Option<bool> {
    let point = c.found.seen.point();
    (c.pick.point.is_none() && matches!(c.found.seen, Seen::Line(..)) && view.sees(point))
        .then(|| view.on_visible(point))
}

/// Whether a line's or an arc's point `i` is where it was (mitcad#3323):
/// an arc's end by its direction from its centre, which stays put.
fn same_point(before: &SketchItem, after: &SketchItem, i: usize) -> bool {
    if let (
        SketchItem::Arc {
            center: c0,
            end: e0,
            ..
        },
        SketchItem::Arc {
            center: c1,
            end: e1,
            ..
        },
    ) = (before, after)
        && i == 2
    {
        let turned = (e1 - e0).rem_euclid(TAU);
        return (c1[0] - c0[0]).hypot(c1[1] - c0[1]) <= REF_NEAR
            && (turned <= 1e-9 || TAU - turned <= 1e-9);
    }
    match (before.points().get(i), after.points().get(i)) {
        (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]) <= REF_NEAR,
        _ => false,
    }
}

/// `add_drawing_annotation`: an annotation on a view, or (`"type":
/// "text"`) a text note on a sheet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddAnnotationCommand {
    pub(super) drawing: String,
    #[serde(default)]
    pub(super) view: Option<u32>,
    /// A text note's sheet.
    #[serde(default)]
    sheet: usize,
    #[serde(rename = "type")]
    pub(super) kind: String,
    #[serde(default)]
    picks: Vec<PickInput>,
    #[serde(default)]
    along: Option<Along>,
    /// Where its dimension line or text goes on the sheet; a text note's
    /// place.
    #[serde(default)]
    pub(super) at: Option<P2>,
    #[serde(default)]
    format: Option<AnnotationFormat>,
    #[serde(default)]
    tolerance: Option<Tolerance>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    letter: Option<String>,
    #[serde(default)]
    frame: Option<GeometricTolerance>,
    #[serde(default)]
    finish: Option<SurfaceFinish>,
    /// A weld symbol's welds, sizes and tail (mitcad#2350); a fillet on
    /// the arrow side when left out.
    #[serde(default)]
    weld: Option<WeldSymbol>,
    /// Its letters' height, mm (a text note's, mitcad#707; every
    /// annotation's own, mitcad#729).
    #[serde(default)]
    height: Option<f64>,
    #[serde(default)]
    series: Option<Series>,
    /// A hole table's or a parts list's settings (`at`: its place).
    #[serde(default)]
    table: Option<TableEdit>,
    /// A parts list's balloons (mitcad#725): one on each row's bodies the
    /// view shows, as the Balloon tool places them.
    #[serde(default)]
    balloons: bool,
    /// A line's two ends, an arc's centre, start and end, on the sheet
    /// (mm; mitcad#729).
    #[serde(default)]
    points: Vec<P2>,
    /// A line's or an arc's pen by its name of before mitcad#1447 (its
    /// width and pattern).
    #[serde(default)]
    pen: Option<SketchPenName>,
    /// A line's or an arc's width and pattern (mitcad#1447), over `pen`.
    #[serde(default)]
    width: Option<PenWidth>,
    #[serde(default)]
    pattern: Option<PenPattern>,
    /// A datum label's terminator (mitcad#1296); left out: by its pick.
    #[serde(default)]
    terminator: Option<Terminator>,
    /// What a line's or an arc's points in a view refer to (mitcad#3323):
    /// one per point of `points`, the pick its click snapped to (an edge's
    /// end, a straight edge's middle, a circle's centre) or null.
    #[serde(default)]
    refs: Vec<Option<ViewPick>>,
    /// A hatch's angle, 45 or 135 degrees, and spacing, paper mm
    /// (mitcad#3323); 45 and 2.5 when left out.
    #[serde(default)]
    angle: Option<mitcad_model::drawing::hatch_def::HatchAngle>,
    #[serde(default)]
    spacing: Option<f64>,
    /// An edge break symbol's type of edge and limits (ISO 13715,
    /// mitcad#3793); an undercut's sign alone when left out.
    #[serde(default)]
    edge_break: Option<EdgeBreak>,
    /// Where on the sheet its first pick was clicked (mitcad#4109), when
    /// its picks are given as the model's picks rather than as points: a
    /// leader's arrow (a note's, a datum label's, a frame's, a surface
    /// finish's, a balloon's, a weld symbol's, an edge break's) on a round
    /// face seen from the side goes to the outline clicked. Only there: on
    /// a straight edge or a circle the arrow stays where it was. Left out:
    /// where a first pick given as a point was, else the pick's point
    /// nearest its middle.
    #[serde(default)]
    picked_at: Option<P2>,
    /// Snap to Grid (mitcad#4276): while the drawing's Snap to Grid is on,
    /// a linear dimension's line through the point of its view's grid
    /// nearest `at`, and its text, left in the middle, along its line to
    /// the grid's line across it nearest the middle between its extension
    /// lines; the other annotations take `at` as given. While Center
    /// Dimension Text is on too (mitcad#7441), its text in the middle and
    /// its line's middle on the grid. As placed today when left out or
    /// false (the application's Alt).
    #[serde(default)]
    on_grid: bool,
    /// An angle's sector (mitcad#4500): its first or its second line's ray
    /// from the corner away from its pick's far end. Both left out: the
    /// sector `at` is in, else towards both far ends.
    #[serde(default)]
    reverse_a: Option<bool>,
    #[serde(default)]
    reverse_b: Option<bool>,
    /// A text's or a note's Bold, Italic and Underline (mitcad#5430);
    /// Normal when left out.
    #[serde(default)]
    style: Option<TextStyle>,
    /// A custom table's rows, columns and cells (mitcad#5430, `"type":
    /// "custom_table"`); 2 x 2 empty cells of the default sizes when left
    /// out.
    #[serde(default)]
    custom_table: Option<CustomTable>,
    /// Which page of the Notebook it shows, and in what frame (mitcad#8137,
    /// `"type": "notebook_page"`).
    #[serde(default)]
    notebook_page: Option<notebook_page::PageIn>,
    /// Which of the design's parameters it lists (mitcad#8220, `"type":
    /// "parameter_table"`); the user parameters when left out.
    #[serde(default)]
    parameter_table: Option<parameter_table::RowsEdit>,
    /// A linear dimension's reference edge (mitcad#5429), with `along`
    /// `parallel_to_edge` or `perpendicular_to_edge`: a straight edge of
    /// the same view, as a pick or a sheet point on it.
    #[serde(default)]
    reference: Option<PickInput>,
    /// One end hidden (mitcad#5481): a linear's, a diameter's or a side-on
    /// radius's first or second end, by its picks' order; left out: both
    /// shown.
    #[serde(default)]
    hide_end: Option<DimensionEnd>,
    /// A hole callout's line of the circle its holes lie on (mitcad#6706):
    /// its diameter, and how the holes are spaced on it.
    #[serde(default)]
    pitch_circle: bool,
    #[serde(default)]
    angular_spacing: bool,
    /// An outline around a dimension's value, its tolerance and its own
    /// texts (mitcad#7749).
    #[serde(default)]
    inspection_outline: bool,
    /// Its own color (mitcad#6704), as its edit sets it; `null`: Auto, the
    /// sheet's ink. Left out: a dimension takes the drawing's New Dimension
    /// Color, anything else is Auto.
    #[serde(default, deserialize_with = "present")]
    color: Option<Option<AnnotationColor>>,
}

impl AddAnnotationCommand {
    /// The color a new annotation of this kind gets (mitcad#6704): the one
    /// given, else what the drawing's settings give its kind.
    fn color_of(
        &self,
        kind: AnnotationType,
        defaults: &DrawingDefaults,
    ) -> Option<AnnotationColor> {
        self.color
            .unwrap_or_else(|| defaults.new_annotation_color(kind))
    }

    /// Whether a line's or an arc's pen is given: `pen`, `width` or
    /// `pattern`.
    fn has_pen(&self) -> bool {
        self.pen.is_some() || self.width.is_some() || self.pattern.is_some()
    }

    /// Whether it gives what only a line, an arc or a hatch drawn in a
    /// view takes (mitcad#3323): references, an angle or a spacing.
    fn has_drawn_fields(&self) -> bool {
        !self.refs.is_empty() || self.angle.is_some() || self.spacing.is_some()
    }
}

/// `edit_drawing_annotation`: what is given changes; `null` sets a field
/// back to its default.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditAnnotationCommand {
    pub(super) drawing: String,
    pub(super) annotation: u32,
    /// A drag on the sheet: its line or text moves.
    #[serde(default, rename = "move")]
    pub(super) shift: Option<P2>,
    /// A drag of a datum label's triangle or a frame's arrow on the sheet
    /// (mitcad#1295): its tip slides along its pick, the square or the
    /// frame following.
    #[serde(default)]
    slide: Option<P2>,
    /// Its dimension line or text through this sheet point; a text note's
    /// new place.
    #[serde(default)]
    at: Option<P2>,
    #[serde(default)]
    picks: Option<Vec<PickInput>>,
    #[serde(default)]
    along: Option<Along>,
    #[serde(default)]
    format: Option<FormatEdit>,
    #[serde(default, deserialize_with = "present")]
    tolerance: Option<Option<Tolerance>>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    letter: Option<String>,
    #[serde(default)]
    frame: Option<GeometricTolerance>,
    #[serde(default, deserialize_with = "present")]
    finish: Option<Option<SurfaceFinish>>,
    /// A weld symbol's welds, sizes and tail as a whole (mitcad#2350).
    #[serde(default)]
    weld: Option<WeldSymbol>,
    #[serde(default, deserialize_with = "present")]
    line_offset: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    text_offset: Option<Option<P2>>,
    /// Its letters' height, mm; `null`: the drawing's (mitcad#729).
    #[serde(default, deserialize_with = "present")]
    height: Option<Option<f64>>,
    #[serde(default)]
    table: Option<TableEdit>,
    /// A line's or an arc's points on the sheet, as when it was added
    /// (mitcad#729).
    #[serde(default)]
    points: Option<Vec<P2>>,
    #[serde(default)]
    pen: Option<SketchPenName>,
    /// A line's or an arc's width and pattern (mitcad#1447): each changes
    /// alone, over `pen`. A center mark's or a centerline's pattern
    /// (mitcad#3466); `null`: Auto, the drawing's.
    #[serde(default)]
    width: Option<PenWidth>,
    #[serde(default, deserialize_with = "present")]
    pattern: Option<Option<PenPattern>>,
    /// A center mark's or a centerline's ends (mitcad#3466): each end
    /// given changes, the others stay; `null`: every end where it always
    /// ended (the drawing's reach), Link Ends off.
    #[serde(default, deserialize_with = "present")]
    reach: Option<Option<ReachEdit>>,
    /// A datum label's terminator (mitcad#1296); `null`: by its pick.
    #[serde(default, deserialize_with = "present")]
    terminator: Option<Option<Terminator>>,
    /// Hidden on the sheet, or shown again (mitcad#2620): an annotation
    /// on a view only.
    #[serde(default)]
    hidden: Option<bool>,
    /// Its own color (mitcad#3188; every annotation, a text, a surface
    /// finish symbol and a table on the sheet since mitcad#5680); `null`:
    /// Auto, the sheet's ink.
    #[serde(default, deserialize_with = "present")]
    color: Option<Option<AnnotationColor>>,
    /// Its texts' color apart from its lines (mitcad#5680): `auto` (the
    /// sheet's ink) or a drafting color; `null`: Same as Color.
    #[serde(default, deserialize_with = "present")]
    text_color: Option<Option<TextColor>>,
    /// What a line's or an arc's points refer to, with its `points`
    /// (mitcad#3323): one per point, a pick or null.
    #[serde(default)]
    refs: Option<Vec<Option<ViewPick>>>,
    /// A hatch's angle and spacing (mitcad#3323).
    #[serde(default)]
    angle: Option<mitcad_model::drawing::hatch_def::HatchAngle>,
    #[serde(default)]
    spacing: Option<f64>,
    /// A parts list's missing balloons added once (mitcad#3646): one on
    /// each of its rows that no balloon of its view shows, given alone.
    #[serde(default)]
    add_missing_balloons: bool,
    /// An edge break symbol's type of edge and limits as a whole
    /// (mitcad#3793).
    #[serde(default)]
    edge_break: Option<EdgeBreak>,
    /// A linear, a diameter's or an angle's arrows inside or outside by
    /// choice (mitcad#4120); `null`: Auto, by its room.
    #[serde(default, deserialize_with = "present")]
    arrows: Option<Option<ArrowSide>>,
    /// An angle's sector (mitcad#4500): its first or its second line's ray
    /// from the corner away from its pick's far end.
    #[serde(default)]
    reverse_a: Option<bool>,
    #[serde(default)]
    reverse_b: Option<bool>,
    /// Flip to Supplementary Angle (mitcad#4500): an angle's sector turned
    /// to the one beside it nearer its value, one ray reversed
    /// ([`annotate::flip_supplementary`]).
    #[serde(default)]
    supplementary: bool,
    /// With `picks`, re-attached (mitcad#5246): a dimension's new type,
    /// `dimension` (its picks choose it, as a new one's Auto) or a linear,
    /// an angle, a radius or a diameter dimension.
    #[serde(default, rename = "type")]
    kind: Option<String>,
    /// With `picks`, re-attached (mitcad#5246): the view of its sheet the
    /// picks are on; another than its own, the annotation moves to it.
    #[serde(default)]
    view: Option<u32>,
    /// A drawn rectangle's two opposite corners on the sheet (mitcad#5357):
    /// its first side's start and its third side's. Given on any of its
    /// four sides, all four are drawn anew along the sheet's axes in one
    /// step; with `refs` alone, one per corner.
    #[serde(default)]
    rectangle: Option<[P2; 2]>,
    /// A text's or a note's Bold, Italic and Underline as a whole
    /// (mitcad#5430); `null`: Normal.
    #[serde(default, deserialize_with = "present")]
    style: Option<Option<TextStyle>>,
    /// A custom table's rows, columns and cells changed (mitcad#5430), in
    /// one undo step.
    #[serde(default)]
    custom_table_edit: Option<CustomTableEdit>,
    /// Another page, section or frame of a page on the sheet (mitcad#8137).
    #[serde(default)]
    notebook_page: Option<notebook_page::PageEdit>,
    /// Other rows of a parameter table (mitcad#8220).
    #[serde(default)]
    parameter_table: Option<parameter_table::RowsEdit>,
    /// A linear dimension's new reference edge (mitcad#5429), with
    /// Parallel to Edge or Perpendicular to Edge: a straight edge of its
    /// view, as a pick or a sheet point on it. `along` set to another
    /// direction drops the one it has.
    #[serde(default)]
    reference: Option<PickInput>,
    /// One end hidden (mitcad#5481): a linear's, a diameter's or a side-on
    /// radius's first or second end; `null`: both shown again.
    #[serde(default, deserialize_with = "present")]
    hide_end: Option<Option<DimensionEnd>>,
    /// An inspection balloon's typed cells, an inspection table's own
    /// columns and its sign-off row (mitcad#6963).
    #[serde(default)]
    inspection: Option<inspection::InspectionEdit>,
    /// A hole callout's line of the circle its holes lie on (mitcad#6706):
    /// its diameter, and how the holes are spaced on it.
    #[serde(default)]
    pitch_circle: Option<bool>,
    #[serde(default)]
    angular_spacing: Option<bool>,
    /// An outline around a dimension's value, its tolerance and its own
    /// texts (mitcad#7749).
    #[serde(default)]
    inspection_outline: Option<bool>,
    /// A note's Width, paper mm, and its Alignment (mitcad#8119); `null`:
    /// as wide as its text, Auto (by the side of its leader).
    #[serde(default, deserialize_with = "present")]
    text_width: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    text_align: Option<Option<mitcad_model::drawing::tables_def::CellAlign>>,
    /// With `move`, `at` or `picks` (mitcad#7441): while the drawing's Snap
    /// to Grid and Center Dimension Text are both on, a linear dimension
    /// keeps its text in the middle between its extension lines and its
    /// line's middle goes to the grid; another annotation, or with either
    /// off, as without it.
    #[serde(default)]
    pub(super) on_grid: bool,
    /// Center Text (mitcad#7441): a linear dimension's text back in the
    /// middle between its extension lines, and its line's middle to the
    /// grid while Snap to Grid and Center Dimension Text are on.
    #[serde(default)]
    pub(super) center_text: bool,
    /// The undo step's name when another command edits through this one
    /// (mitcad#5676: Apply Template Format); never read from a command.
    #[serde(skip)]
    step: Option<String>,
}

impl EditAnnotationCommand {
    /// A table's settings and letters' height set as a whole (mitcad#5676,
    /// `apply_drawing_table_format`), in one undo step of this name.
    pub(super) fn table_format(
        drawing: &str,
        annotation: u32,
        table: TableEdit,
        height: Option<f64>,
        step: String,
    ) -> Result<Self, ApiError> {
        let mut c: Self =
            serde_json::from_value(json!({"drawing": drawing, "annotation": annotation}))
                .map_err(|e| ApiError(e.to_string()))?;
        c.table = Some(table);
        c.height = Some(height);
        c.step = Some(step);
        Ok(c)
    }
}

/// `custom_table_edit` of `edit_drawing_annotation` (mitcad#5430): a row
/// or a column added before an index (the count: after the last) or
/// removed, at most one of the four; then the columns', rows' and cells'
/// changes by their indices after it, each changing what it gives.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CustomTableEdit {
    #[serde(default)]
    insert_row: Option<usize>,
    #[serde(default)]
    insert_column: Option<usize>,
    #[serde(default)]
    remove_row: Option<usize>,
    #[serde(default)]
    remove_column: Option<usize>,
    #[serde(default)]
    columns: Vec<CustomColumnEdit>,
    #[serde(default)]
    rows: Vec<CustomRowEdit>,
    #[serde(default)]
    cells: Vec<CustomCellEdit>,
}

/// A column's width (mm on the sheet) or alignment.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CustomColumnEdit {
    index: usize,
    #[serde(default)]
    width: Option<f64>,
    #[serde(default)]
    align: Option<CellAlign>,
}

/// A row's height (mm on the sheet).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CustomRowEdit {
    index: usize,
    height: f64,
}

/// A cell's text, alignment (`null`: its column's) or style (`null`:
/// Normal).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CustomCellEdit {
    row: usize,
    column: usize,
    #[serde(default)]
    text: Option<String>,
    #[serde(default, deserialize_with = "present")]
    align: Option<Option<CellAlign>>,
    #[serde(default, deserialize_with = "present")]
    style: Option<Option<TextStyle>>,
}

impl CustomTableEdit {
    /// Applied to a table: its one change of rows or columns first, then
    /// the columns', rows' and cells' own; refused in words, the table
    /// then as it was.
    fn apply(&self, table: &mut CustomTable) -> Result<String, String> {
        let changes: Vec<TableChange> = [
            self.insert_row.map(TableChange::InsertRow),
            self.insert_column.map(TableChange::InsertColumn),
            self.remove_row.map(TableChange::RemoveRow),
            self.remove_column.map(TableChange::RemoveColumn),
        ]
        .into_iter()
        .flatten()
        .collect();
        if changes.len() > 1 {
            return Err(
                "a table's edit adds or removes one row or one column at a time".to_owned(),
            );
        }
        let mut verb = "Edit";
        if let Some(change) = changes.first() {
            table.apply(*change)?;
            verb = match change {
                TableChange::InsertRow(_) => "Add a row to",
                TableChange::InsertColumn(_) => "Add a column to",
                TableChange::RemoveRow(_) => "Remove a row of",
                TableChange::RemoveColumn(_) => "Remove a column of",
            };
        }
        for edit in &self.columns {
            let column = table
                .columns
                .get_mut(edit.index)
                .ok_or_else(|| format!("the table has no column {} to change", edit.index + 1))?;
            if let Some(width) = edit.width {
                column.width = width;
            }
            if let Some(align) = edit.align {
                column.align = align;
            }
        }
        for edit in &self.rows {
            let row = table
                .rows
                .get_mut(edit.index)
                .ok_or_else(|| format!("the table has no row {} to change", edit.index + 1))?;
            row.height = edit.height;
        }
        for edit in &self.cells {
            table.edit_cell(&CellEdit {
                row: edit.row,
                column: edit.column,
                text: edit.text.clone(),
                align: edit.align,
                style: edit.style.map(Option::unwrap_or_default),
            })?;
        }
        table.check()?;
        Ok(verb.to_owned())
    }
}

impl EditAnnotationCommand {
    /// Whether it sets an angle's sector (mitcad#4500): its rays' ways or
    /// Flip to Supplementary Angle.
    fn sets_sector(&self) -> bool {
        self.reverse_a.is_some() || self.reverse_b.is_some() || self.supplementary
    }

    /// Whether a line's or an arc's pen is given: `pen`, `width` or
    /// `pattern`.
    fn has_pen(&self) -> bool {
        self.pen.is_some() || self.width.is_some() || self.pattern.is_some()
    }

    /// Whether it gives what only a line, an arc or a hatch drawn in a
    /// view takes (mitcad#3323): references, an angle or a spacing.
    fn has_drawn_fields(&self) -> bool {
        self.refs.is_some() || self.angle.is_some() || self.spacing.is_some()
    }

    /// Whether it sets a hole callout's line of the circle its holes lie
    /// on (mitcad#6706).
    fn sets_hole_circle(&self) -> bool {
        self.pitch_circle.is_some() || self.angular_spacing.is_some()
    }

    /// Whether it sets a note's width or its alignment (mitcad#8119).
    fn sets_note_box(&self) -> bool {
        self.text_width.is_some() || self.text_align.is_some()
    }

    /// A note's width and alignment set (mitcad#8119); its check refuses
    /// them on another type.
    fn apply_note_box(&self, annotation: &mut ViewAnnotation) {
        if let Some(width) = self.text_width {
            annotation.text_width = width;
        }
        if let Some(align) = self.text_align {
            annotation.text_align = align;
        }
    }

    /// Whether it sets the annotation's color (mitcad#3188) or its texts'
    /// (mitcad#5680).
    fn sets_color(&self) -> bool {
        self.color.is_some() || self.text_color.is_some()
    }

    /// Whether it hides or shows the annotation (mitcad#2620) or sets its
    /// colors (mitcad#3188, mitcad#5680) and changes nothing else.
    fn only_appearance(&self) -> bool {
        (self.hidden.is_some() || self.sets_color())
            && self.shift.is_none()
            && self.slide.is_none()
            && self.at.is_none()
            && self.picks.is_none()
            && self.along.is_none()
            && self.reference.is_none()
            && self.format.is_none()
            && self.tolerance.is_none()
            && self.text.is_none()
            && self.letter.is_none()
            && self.frame.is_none()
            && self.finish.is_none()
            && self.weld.is_none()
            && self.line_offset.is_none()
            && self.text_offset.is_none()
            && self.height.is_none()
            && self.table.is_none()
            && self.points.is_none()
            && !self.has_pen()
            && self.reach.is_none()
            && self.terminator.is_none()
            && !self.has_drawn_fields()
            && !self.add_missing_balloons
            && self.edge_break.is_none()
            && self.arrows.is_none()
            && !self.sets_sector()
            && self.rectangle.is_none()
            && self.hide_end.is_none()
            && !self.sets_hole_circle()
            && self.inspection_outline.is_none()
            && !self.sets_note_box()
            && self.style.is_none()
            && self.custom_table_edit.is_none()
            && self.notebook_page.is_none()
            && self.parameter_table.is_none()
            && self.inspection.is_none()
            && !self.center_text
    }

    /// Whether it asks for a parts list's missing balloons (mitcad#3646)
    /// and nothing else.
    fn only_fill(&self) -> bool {
        self.add_missing_balloons
            && self.shift.is_none()
            && self.slide.is_none()
            && self.at.is_none()
            && self.picks.is_none()
            && self.along.is_none()
            && self.reference.is_none()
            && self.format.is_none()
            && self.tolerance.is_none()
            && self.text.is_none()
            && self.letter.is_none()
            && self.frame.is_none()
            && self.finish.is_none()
            && self.weld.is_none()
            && self.line_offset.is_none()
            && self.text_offset.is_none()
            && self.height.is_none()
            && self.table.is_none()
            && self.points.is_none()
            && !self.has_pen()
            && self.reach.is_none()
            && self.terminator.is_none()
            && self.hidden.is_none()
            && self.color.is_none()
            && !self.has_drawn_fields()
            && self.edge_break.is_none()
            && self.arrows.is_none()
            && !self.sets_sector()
            && self.rectangle.is_none()
            && self.hide_end.is_none()
            && !self.sets_hole_circle()
            && self.inspection_outline.is_none()
            && !self.sets_note_box()
            && self.style.is_none()
            && self.custom_table_edit.is_none()
            && self.inspection.is_none()
            && self.parameter_table.is_none()
            && !self.center_text
    }
}

/// A center mark's or a centerline's ends in `edit_drawing_annotation`
/// (mitcad#3466), paper mm each, signed: how far it runs on beyond (or
/// stops short of) where it would end. With Link Ends (`linked`, as it is
/// after this edit), an end given moves the opposite end on its axis by as
/// much, unless that one is given too.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReachEdit {
    #[serde(default)]
    start: Option<f64>,
    #[serde(default)]
    end: Option<f64>,
    #[serde(default)]
    left: Option<f64>,
    #[serde(default)]
    right: Option<f64>,
    #[serde(default)]
    top: Option<f64>,
    #[serde(default)]
    bottom: Option<f64>,
    #[serde(default)]
    linked: Option<bool>,
}

impl ReachEdit {
    pub(super) fn apply(&self, reach: &mut CenterReach) {
        if let Some(linked) = self.linked {
            reach.linked = linked;
        }
        let CenterReach {
            start,
            end,
            left,
            right,
            top,
            bottom,
            linked,
        } = reach;
        let linked = *linked;
        // One end given: set, its opposite moved by as much when linked.
        let pair =
            |given: Option<f64>, other_given: Option<f64>, own: &mut f64, other: &mut f64| {
                if let Some(value) = given {
                    let delta = value - *own;
                    *own = value;
                    if linked && other_given.is_none() {
                        *other += delta;
                    }
                }
            };
        pair(self.start, self.end, start, end);
        pair(self.end, self.start, end, start);
        pair(self.left, self.right, left, right);
        pair(self.right, self.left, right, left);
        pair(self.top, self.bottom, top, bottom);
        pair(self.bottom, self.top, bottom, top);
    }
}

/// The `drawing_pick` query: what a click at a sheet point (mm) picks on
/// a view (the one given, else the smallest drawn view there), for an
/// annotation of a type or what is wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PickQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    #[serde(default)]
    view: Option<u32>,
    /// The click's sheet point; not asked with `pick`.
    #[serde(default)]
    at: Option<P2>,
    #[serde(default, rename = "type")]
    kind: Option<AnnotationType>,
    #[serde(default)]
    want: Option<Want>,
    /// The visible lines the view draws of the picked body, and its name
    /// (mitcad#1691: an annotation tool's hover outlines the body a
    /// corner or an edge belongs to).
    #[serde(default)]
    outline: bool,
    /// A dimension's first pick's point on the sheet (mitcad#1909): the
    /// extreme points of circles and round faces are found too, and those
    /// along the line from it.
    #[serde(default)]
    from: Option<P2>,
    /// A dimension's first pick's straight edge on the sheet, its two ends
    /// (mitcad#4285): the extreme points of circles, arcs and round faces
    /// along its normal are found too, their near and far tangent points.
    #[serde(default)]
    from_edge: Option<[P2; 2]>,
    /// The right-click menu's choice over a circle, an arc or a round face
    /// (mitcad#4285): the one a click at `at` finds, as its centre or its
    /// near or far tangent point against `from_edge`, else `from`.
    #[serde(default)]
    tangent: Option<tangents::Tangent>,
    /// The other pick of `tangent`'s dimension (mitcad#7829): with another
    /// circle, arc or round face the answer's pick keeps its near or far
    /// side alone, as it does with neither this, `from_edge` nor `from`; the
    /// dimension's direction then finds both contact points.
    #[serde(default)]
    other: Option<ViewPick>,
    /// Every reference a press held still there can choose (mitcad#3190,
    /// the pick list): the distinct points, edges, circles and round faces
    /// within reach that the type or want takes, the pick first, each as
    /// the answer gives its pick (`choices`).
    #[serde(default)]
    choices: bool,
    /// A Break's click along this direction (mitcad#4712), with `want`
    /// `snap`: the sides of the bands its parent takes out across the axis
    /// both share snap first, then the view's points, then the drawing's
    /// grid while its Snap to Grid is on.
    #[serde(default, rename = "break")]
    break_snap: Option<BreakDirection>,
    /// A snap of a line, an arc, a circle or a rectangle drawn outside the
    /// model (`"want": "snap"`, mitcad#4685): the points of circles and
    /// arcs seen end on along the view's x and y (their quadrants) are
    /// points too.
    #[serde(default)]
    quadrants: bool,
    /// An annotation's pick (one of its `picks`, mitcad#4574: the one
    /// Re-attach asks for is marked on the sheet): answered as the view
    /// `view` shows it now, in place of a click's; `"pick": null` when the
    /// view does not find it (a broken one).
    #[serde(default)]
    pick: Option<ViewPick>,
    /// The picks of the sheet's views (of `view` alone when it is given)
    /// worked out ahead and kept (mitcad#4888): what an annotation tool
    /// asks in a job when it starts, so that its first hover and click do
    /// not work them out. No `at`; answers how many views it prepared.
    #[serde(default)]
    prepare: bool,
    /// With `"view": 0` (mitcad#5553): the ids of lines, arcs and circles
    /// drawn on the sheet that are left out (the line whose end is
    /// dragged, a dragged rectangle's sides).
    #[serde(default)]
    except: Vec<u32>,
}

/// The most references a held press lists (mitcad#3190).
const MAX_CHOICES: usize = 20;
/// How near two picks of one body a view sees on one another are one
/// choice of a held press (mitcad#3190), view mm.
const CHOICE_SAME: f64 = 1e-6;

/// The `drawing_corners` query (mitcad#1338): the corners each drawn view
/// of a sheet shows, sheet mm.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CornersQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
}

/// `drawing_model_items` (mitcad#1406), the Drawing tab's Model Items: the
/// views given of a sheet (all its views when none are) retrieve the
/// sketch dimensions (`sketch_dimensions`) and the model's annotations
/// (`model_annotations`) they see square on; each `true` (the default)
/// switches its own on, `false` leaves it as it is. One undo step.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModelItemsCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    #[serde(default)]
    views: Option<Vec<u32>>,
    #[serde(default)]
    sketch_dimensions: Option<bool>,
    #[serde(default)]
    model_annotations: Option<bool>,
}

/// `keep_drawing_model_items` (mitcad#1406): the model's annotations a view
/// draws (`names`; all of them when left out) kept as the drawing's own
/// annotations of that view, to be moved and edited without changing the
/// model. One undo step.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KeepModelItemsCommand {
    drawing: String,
    view: u32,
    #[serde(default)]
    names: Option<Vec<String>>,
}

/// A sheet's annotations worked out: their groups to draw, their entries
/// for the `drawing` query, why those that are broken are, the sketch
/// dimensions its views retrieved (indices into the list given), and the
/// model's annotations its views brought in (mitcad#1406: `view`, `name`,
/// `kind`, `label`, `box`).
pub(super) struct Annotated {
    pub(super) groups: Vec<Group>,
    pub(super) entries: Vec<Value>,
    pub(super) warnings: Vec<String>,
    pub(super) retrieved: Vec<usize>,
    pub(super) model_items: Vec<Value>,
}

/// How a view sees a pick: in its plane, and the model point (the
/// drawing's coordinates) that stands for it there (its point, a line's
/// middle, a circle's centre, a round face's axis' middle).
#[derive(Debug, Clone, Copy)]
struct Found {
    seen: Seen,
    at: Vec3,
}

/// A pick a click can find and how its view sees it.
#[derive(Debug, Clone)]
struct Candidate {
    pick: ViewPick,
    found: Found,
    /// A centre's pick made on the line of its centre mark (mitcad#1338):
    /// that line (view mm), shown under the pointer with the centre.
    line: Option<[P2; 2]>,
}

/// A centre pattern annotation's circle as its view sees it now
/// (mitcad#1693), view mm: its circles' picks found, its centre and radius,
/// its arc as drawn (none for the whole circle) and the model point that
/// stands for its centre.
struct PatternSeen {
    holes: Vec<Found>,
    center: P2,
    radius: f64,
    arc: Option<(f64, f64)>,
    at: Vec3,
}

/// A line of a centre mark or a centre pattern's radial line that a view
/// draws through a circle's centre (mitcad#1338, #1693): the centre a
/// click on it picks for a point (none where no centre is pickable
/// there), the line (sheet mm) and the line as a pick of its own.
struct MarkLine<'c> {
    centre: Option<&'c Candidate>,
    line: [P2; 2],
    pick: ViewPick,
}

/// The radius of a circle seen end on (view mm); 0 for anything else.
fn rim_of(seen: &Seen) -> f64 {
    match *seen {
        Seen::Circle {
            radius,
            end_on: true,
            ..
        } => radius,
        _ => 0.0,
    }
}

/// A pick without the centre line or circle drawn for it: the circle (or
/// the first pick) it names, picked whole.
fn plain_pick(pick: &ViewPick) -> ViewPick {
    ViewPick {
        drawn: None,
        ..pick.clone()
    }
}

/// A pick of a line or a circle drawn for a pick (mitcad#1693): the
/// pick's body, occurrence, edge or face, whole.
fn drawn_pick(pick: &ViewPick, drawn: Drawn) -> ViewPick {
    ViewPick {
        point: None,
        on_face: None,
        on_cut: None,
        drawn: Some(drawn),
        ..pick.clone()
    }
}

/// A pick of a straight line drawn in a view (mitcad#4500,
/// [`Drawn::ViewLine`]): on the body and the edge or face of the first of
/// its points' references to the model; None for a line none of whose
/// points refers to an edge or a face.
fn view_line_pick(item: &SketchItem) -> Option<ViewPick> {
    let SketchItem::Line { id, refs, .. } = item else {
        return None;
    };
    ref_pick(refs, Drawn::ViewLine { line: *id })
}

/// The pick of an item drawn in a view by what it is (`drawn`), on the body
/// and the edge or face of the first of its points' references `refs`; None
/// when none refers to an edge or a face.
fn ref_pick(refs: &[Option<ViewPick>], drawn: Drawn) -> Option<ViewPick> {
    refs.iter()
        .flatten()
        .find(|r| r.edge.is_some() != r.face.is_some())
        .map(|r| ViewPick {
            body: r.body,
            occurrence: r.occurrence.clone(),
            edge: r.edge.clone(),
            face: r.face.clone(),
            point: None,
            on_face: None,
            on_cut: None,
            drawn: Some(drawn),
            side: None,
            outline: None,
            extreme: None,
            bend: None,
            crossing: None,
            along: None,
            leg: None,
            tangent: None,
        })
}

/// The lines an angle's click takes besides the model's edges and the
/// centre lines the view draws (mitcad#4500): its edge extensions' lines
/// and the straight lines drawn in it that refer to the model, each as it
/// is drawn (`line`, view mm).
fn sheet_line_candidates<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>) -> Vec<Candidate> {
    let mut picks: Vec<ViewPick> = Vec::new();
    for extension in view
        .drawn_by
        .iter()
        .filter(|a| a.kind == AnnotationType::EdgeExtension)
    {
        for edge in &extension.picks {
            picks.push(drawn_pick(
                edge,
                Drawn::ExtensionLine {
                    extension: extension.id,
                },
            ));
        }
    }
    picks.extend(view.view_lines.iter().filter_map(view_line_pick));
    picks
        .into_iter()
        .filter_map(|pick| {
            let found = doc.resolve_found(view, &pick).ok()?;
            let Seen::Line(a, b) = found.seen else {
                return None;
            };
            Some(Candidate {
                pick,
                found,
                line: Some([a, b]),
            })
        })
        .collect()
}

/// How far a view point is from a candidate as it is drawn (view mm): a
/// centre line drawn for it along its drawn line (mitcad#1693), else from
/// how the view sees it.
fn drawn_distance(c: &Candidate, q: P2) -> f64 {
    match c.line {
        Some([a, b]) if c.pick.drawn.is_some() => annotate::segment_distance(q, a, b),
        _ => c.found.seen.distance(q),
    }
}

/// Whether a pick is of a seam edge (mitcad#3175): an edge between a face
/// and itself (a hole's side where its round face closes), or a point of
/// one. A view never draws a seam.
fn seam(pick: &ViewPick) -> bool {
    pick.edge
        .as_ref()
        .is_some_and(|e| e.faces()[0] == e.faces()[1])
}

/// Where the time of a view's picks' build went (mitcad#5041), each kind
/// of work over all its bodies, ms, for `MITCAD_DRAWING_TRACE`.
#[derive(Default)]
struct BuildPhases {
    /// The bodies' edges and faces as the kernel lists them.
    geometry: f64,
    /// Each edge whole and its points, as the view sees them.
    edges: f64,
    /// A Flat Pattern's bend lines.
    bends: f64,
    /// Round faces and tori seen from the side.
    rounds: f64,
    /// The curved faces' silhouettes, from the kernel or the cache.
    silhouettes: f64,
    /// Those silhouettes as the view sees them, and those on an edge left
    /// out.
    outlines: f64,
    /// A section's cut lines.
    cuts: f64,
    /// How many curved faces, and how many silhouettes they have.
    curved: usize,
    outlines_found: usize,
}

impl BuildPhases {
    /// Writes the phases, the time of the cut lines' ends (`ends`, ms) and
    /// the five slowest bodies (index, ms, candidates) to the trace;
    /// `from`: the bodies a cancelled build had done.
    fn trace(&self, ends: f64, slowest: &mut [(usize, f64, usize)], from: usize) {
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let bodies: Vec<String> = slowest
            .iter()
            .take(5)
            .map(|(i, ms, n)| format!("body {i} {ms:.1} ms ({n} candidates)"))
            .collect();
        eprintln!(
            "drawing-trace: picks' build: geometry {:.1} ms, edges {:.1} ms, bend lines {:.1} ms, \
             round faces {:.1} ms, silhouettes {:.1} ms ({} curved faces, {} silhouettes), \
             outlines {:.1} ms, section cuts {:.1} ms, cut ends {ends:.1} ms; {from} bodies kept \
             from a cancelled build; slowest: {}",
            self.geometry,
            self.edges,
            self.bends,
            self.rounds,
            self.silhouettes,
            self.curved,
            self.outlines_found,
            self.outlines,
            self.cuts,
            bodies.join(", ")
        );
    }
}

/// Why a view does not draw an edge where a click is (mitcad#3499): the
/// edge lies there on a hidden line of a view without hidden lines, on a
/// tangent line of a view without tangent edges, or on a line the view's
/// own choice leaves out (mitcad#6952: Hide Edge, *Show line* cleared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Undrawn {
    Hidden,
    Tangent,
    LeftOut,
}

impl Undrawn {
    /// Its key in a `drawing_pick` answer.
    fn key(self) -> &'static str {
        match self {
            Undrawn::Hidden => "hidden",
            Undrawn::Tangent => "tangent",
            Undrawn::LeftOut => "left_out",
        }
    }
}

/// Whether a pick is an edge or one of its end or extreme points, as the
/// kernel lists the body's edges (mitcad#3499): what may lie on a hidden
/// or a tangent line. Not a line or a circle drawn for an annotation, a
/// section's cut piece, a bend line, a round face's outline, a point on a
/// face nor a centre.
fn edge_line_pick(pick: &ViewPick) -> bool {
    pick.edge.is_some()
        && pick.drawn.is_none()
        && pick.on_cut.is_none()
        && pick.bend.is_none()
        && pick.outline.is_none()
        && pick.on_face.is_none()
        && pick.point != Some(PickPoint::Center)
        && pick.crossing.is_none()
}

/// Whether a pick is a round face picked whole, as a view sees a cylinder
/// from the side (mitcad#3615): by its axis and its outlines. Not a point
/// of it, an outline of a curved face, a torus' side nor a centre line
/// drawn for it.
fn round_face_pick(pick: &ViewPick) -> bool {
    pick.face.is_some()
        && pick.edge.is_none()
        && whole(pick)
        && pick.drawn.is_none()
        && pick.on_cut.is_none()
        && pick.bend.is_none()
        && pick.outline.is_none()
        && pick.on_face.is_none()
        && pick.side.is_none()
}

type PickTopology<'a> = (BodyUid, Option<&'a EdgeName>, Option<&'a FaceName>);

fn pick_topology(pick: &ViewPick) -> PickTopology<'_> {
    (pick.body, pick.edge.as_ref(), pick.face.as_ref())
}

/// What a plain click takes of a view's picks (mitcad#3175, GitHub
/// mitcad/Mitcad#1098): only what the view draws. Not a seam or a point of
/// one, unless the seam lies on a line the view draws (a revolved body's
/// outline, mitcad#1909); not an edge seen end on nor its ends (a corner
/// there is still taken as the drawn edges' ends that meet there); not a
/// rim point of a whole circle seen end on (an extreme point of a hole's
/// circle: the circle is taken, and a dimension measures to its centre; an
/// arc's extreme point, the top of a bend's outline, stays, mitcad#1909);
/// a centre only where the view draws a centre mark or a centre line
/// through it; and an edge or its end or extreme point not where it lies
/// on a hidden line of a view without hidden lines or on a tangent line of
/// a view without tangent edges (mitcad#3499, [`Undrawn`]: before, these
/// only came after the visible ones) or on a line the view's own choice
/// leaves out (mitcad#6952); nor a round face seen from the side
/// none of whose outlines lies on a line the view draws while one lies on
/// such an undrawn line (mitcad#3615: a pocket's rounding the
/// part hides was taken by its axis under its hidden tangent edge). A
/// press held still lists them all
/// ([`DrawingAnnotationsLocal::pick_choices`]). Its lists are looked up by
/// each pick's body, edge and face ([`PickIndex`], mitcad#5041; the
/// undrawn ones by their topology, mitcad#5189).
struct ClickDrawn<'a> {
    /// The edges the view sees end on, picked whole.
    end_on: PickIndex,
    /// The whole circles it sees end on, picked whole.
    rims: PickIndex,
    /// The seams that lie on a line it draws, picked whole.
    drawn_seams: PickIndex,
    /// The edges and their points within the click's reach that lie there
    /// on a hidden or a tangent line it does not draw (mitcad#3499), and
    /// the round faces seen from the side within reach that it leaves out
    /// so (mitcad#3615). Grouped by topology so each candidate needs to
    /// compare only picks of its own edge or face (mitcad#5189).
    undrawn: HashMap<PickTopology<'a>, Vec<&'a ViewPick>>,
    /// The centre lines it draws (view mm): its automatic centre marks and
    /// centrelines, its centre marks', centre patterns' and centrelines'
    /// lines. None when no centre is within the click's reach: then none
    /// is taken by its distance, and each stays for a click on its centre
    /// mark's line (mitcad#1338), which finds it where the mark is.
    centre_lines: Option<Vec<[P2; 2]>>,
    /// How near a centre line a centre lies to be drawn, view mm.
    near: f64,
}

impl<'a> ClickDrawn<'a> {
    /// Whether a plain click may take a candidate.
    fn takes(&self, c: &'a Candidate) -> bool {
        if seam(&c.pick) && !self.drawn_seams.holds_base(&c.pick) {
            return false;
        }
        if self
            .undrawn
            .get(&pick_topology(&c.pick))
            .is_some_and(|picks| picks.contains(&&c.pick))
        {
            return false;
        }
        if c.pick.extreme.is_some() && c.pick.outline.is_none() && self.rims.holds_base(&c.pick) {
            return false;
        }
        if whole(&c.pick) && c.pick.edge.is_some() && matches!(c.found.seen, Seen::Point(_)) {
            return false;
        }
        match c.pick.point {
            Some(PickPoint::Start | PickPoint::End) => !self.end_on.holds_base(&c.pick),
            // A section's cut piece and a bend line have no centre.
            Some(PickPoint::Center) if c.pick.on_cut.is_none() && c.pick.bend.is_none() => {
                let p = c.found.seen.point();
                self.centre_lines.as_ref().is_none_or(|lines| {
                    lines
                        .iter()
                        .any(|[a, b]| annotate::segment_distance(p, *a, *b) <= self.near)
                })
            }
            _ => true,
        }
    }
}

/// A view drawn, with what its annotations need: its index among the
/// sheet's drawn views and the bodies it shows.
pub(super) struct ViewAt<'a> {
    pub(super) component: ComponentUid,
    pub(super) placed: &'a PlacedView,
    pub(super) shown: Vec<Shown>,
    /// Every body of its subject in its order, those it alone hides too
    /// (mitcad#6258): what its Bill of Materials counts; empty for a view
    /// that hides none.
    pub(super) listed: Vec<ListedBody>,
    /// A detail's circle (view mm): picks outside it are not seen.
    pub(super) circle: Option<(P2, f64)>,
    /// It looks at the model from an angle (an isometric view, a detail of
    /// one): its lengths along x and y are foreshortened.
    pictorial: bool,
    /// Along no axis and not a section, whatever faces it looks square at:
    /// an aligned dimension measures its picks' true distance in 3D, as it
    /// always has there (mitcad#722).
    angled: bool,
    /// On a view along a given direction, the bodies (with their
    /// placements) that have a planar face it looks square at
    /// (mitcad#718): their annotations take the view as orthographic.
    square: Vec<(BodyUid, Vec<OccurrenceUid>)>,
    /// How many occurrences below the drawing's component its subject lies
    /// (an occurrence's path; 0 for the design or chosen bodies).
    pub(super) subject_depth: usize,
    /// Its drawing's dimensioning standard (mitcad#2047): how its
    /// dimensions' values are laid out, placed and dragged.
    pub(super) standard: Standard,
    /// Its drawing's decimal separator (mitcad#4118): the numbers its
    /// tables work out written with it.
    pub(super) separator: mitcad_model_drawing::DecimalSeparator,
    /// Its drawing's Extension Line Gap (mitcad#4359), paper mm.
    pub(super) extension_gap: f64,
    /// The centre marks it draws, each centre with its arms' tips (sheet,
    /// mitcad#4359): an extension line from a marked centre along an arm
    /// starts past its tip. Worked out by
    /// [`DrawingAnnotations::marks_drawn`] when a dimension is laid out;
    /// its frames take none until then.
    mark_tips: std::cell::OnceCell<Vec<annotate::MarkTips>>,
    /// Whether it draws its automatic centre marks, and the picks of its
    /// centre mark annotations (mitcad#1338: a click on a mark's line
    /// picks its circle's centre), each with its arms' reach as the sheet
    /// draws it (mitcad#3466).
    center_marks: bool,
    marked: Vec<(ViewPick, CenterReach)>,
    /// Its centre mark, centre pattern and centreline annotations: what a
    /// pick of a line or a circle they draw is found again by
    /// (mitcad#1693); with the drawing's defaults applied, as the sheet
    /// draws them (mitcad#3466: their ends). Its edge extensions too
    /// (mitcad#4117: where the lines of one of two edges cross).
    drawn_by: Vec<ViewAnnotation>,
    /// The straight lines drawn in it (mitcad#4500): what an angle's pick
    /// of one ([`Drawn::ViewLine`]) is found again by.
    view_lines: Vec<SketchItem>,
    /// The circles and arcs drawn in it (mitcad#6705): what a dimension's
    /// pick of one ([`Drawn::ViewArc`]) is found again by.
    view_arcs: Vec<SketchItem>,
    /// Whether a click offers where its edge extensions' lines cross as
    /// points (mitcad#4117): for a dimension's picks (a linear, an
    /// ordinate, a baseline or a chain dimension, the Dimension tool's
    /// Auto), set by what picks for one; not for other annotations. The
    /// ends of the centre lines it draws too (mitcad#4289: a centre mark's
    /// arm's outer end, a centreline's ends).
    pub(super) crossings: bool,
    /// A dimension's first pick's straight edge (view mm, `drawing_pick`'s
    /// `from_edge`, mitcad#4285): a second pick finds the extreme points of
    /// circles, arcs and round faces along its normal too, their near and
    /// far tangent points.
    pub(super) from_edge: Option<[P2; 2]>,
    /// Whether a snap offers the quadrants of the circles and arcs it sees
    /// end on as points (`drawing_pick`'s `quadrants`, mitcad#4685): for
    /// a line, an arc, a circle or a rectangle drawn outside the model.
    pub(super) quadrants: bool,
    /// Its automatic centre marks and centrelines hidden one by one
    /// (mitcad#5933): not drawn, picked or offered.
    hidden_marks: Vec<HiddenMark>,
    /// Its visible lines by where they lie, made when first asked
    /// ([`NearLines`], mitcad#1997); a pick's those kept with the view's
    /// picks (mitcad#5041).
    visible_lines: std::cell::OnceCell<Arc<NearLines>>,
    /// Its hidden lines by where they lie, the same way (mitcad#5041: each
    /// edge near a click measured every hidden line of the view).
    hidden_lines: std::cell::OnceCell<Arc<NearLines>>,
    /// What its picks are found among (mitcad#4888,
    /// [`pick_cache::PickCandidates`]), from the drawing cache or worked
    /// out when first asked.
    picks: std::cell::OnceCell<Arc<pick_cache::PickCandidates>>,
    /// Its projection with every line, hidden and tangent ones too
    /// (mitcad#3499): where an edge the view does not draw lies on one of
    /// them. Of the bodies near the points asked about (mitcad#4888,
    /// [`pick_cache::lines_near`]), by their indices among those it shows,
    /// made when first asked for them; None when it cannot be made.
    near_lines: std::cell::RefCell<Vec<pick_cache::NearLines>>,
    /// What the straight lines drawn in it are found as, each worked out
    /// once (mitcad#6724), and which lead back to themselves (mitcad#6825).
    lines_found: drawn_lines::LinesFound,
    /// Where the legs of its section draw the model, when its line has more
    /// than one (mitcad#6999).
    legs: Option<Legs>,
    /// Where its section draws the bodies it leaves whole (mitcad#7007).
    whole: Option<Whole>,
}

impl ViewAt<'_> {
    /// Whether an annotation of these picks sees the model from an angle:
    /// the view does, unless it looks square at a planar face of each
    /// pick's body (mitcad#722: not of any body it shows).
    fn pictorial_for(&self, picks: &[ViewPick]) -> bool {
        if !self.angled {
            return false;
        }
        if picks.is_empty() {
            return self.pictorial;
        }
        !picks.iter().all(|p| {
            self.square
                .iter()
                .any(|(body, path)| *body == p.body && path.as_slice() == p.path())
        })
    }

    /// Whether an annotation takes its picks as points and its value as
    /// their true distance in 3D: on a view from an angle for its picks,
    /// and an aligned dimension on any view along no axis (one square to a
    /// face too, so that files' aligned dimensions keep their values,
    /// mitcad#722). Only a dimension, which measures a value, takes them
    /// so (mitcad#4333): a note, a balloon, a datum label, a feature
    /// control frame, a surface finish symbol, a weld symbol and the
    /// others keep the edge the view shows, so that their tips slide along
    /// it.
    fn true_distance(
        &self,
        kind: AnnotationType,
        along: Option<Along>,
        picks: &[ViewPick],
    ) -> bool {
        kind.is_dimension()
            && (self.pictorial_for(picks)
                || (self.angled && kind == AnnotationType::Linear && along == Some(Along::Aligned)))
    }

    pub(super) fn frame(&self) -> Frame<'_> {
        self.frame_with(DIMENSION_TEXT)
    }

    /// Its frame for letters `text` high (mitcad#729).
    pub(super) fn frame_with(&self, text: f64) -> Frame<'_> {
        Frame {
            map: &self.placed.map,
            view_box: self.placed.sheet_box(),
            text,
            standard: self.standard,
            separator: self.separator,
            // Its drawing's gap and the centre marks it draws, once worked
            // out (mitcad#4359).
            extension_gap: self.extension_gap,
            marks: self.mark_tips.get().map_or(&[], Vec::as_slice),
        }
    }

    /// The body placed at `path` as the view places it, one it alone hides
    /// too (mitcad#6258): what refers to a hidden body still finds it.
    pub(super) fn placement(&self, body: BodyUid, path: &[OccurrenceUid]) -> Option<&Shown> {
        self.shown
            .iter()
            .chain(self.listed.iter().filter(|l| l.hidden).map(|l| &l.shown))
            .find(|s| s.body == body && s.path.as_slice() == path)
    }

    /// Whether a pick is on a body the view alone hides (mitcad#6258), one
    /// of the two edges of a crossing too.
    pub(super) fn hides(&self, pick: &ViewPick) -> bool {
        let hidden = |body: BodyUid, path: &[OccurrenceUid]| {
            self.listed
                .iter()
                .any(|l| l.hidden && l.shown.body == body && l.shown.path.as_slice() == path)
        };
        hidden(pick.body, pick.path())
            || pick
                .crossing
                .as_ref()
                .is_some_and(|c| hidden(c.body, c.path()))
    }

    /// Whether an annotation holds on to a body the view alone hides
    /// (mitcad#6258): it is not drawn until the body is shown again.
    pub(super) fn hides_annotation(&self, annotation: &ViewAnnotation) -> bool {
        annotation.all_picks().any(|p| self.hides(p))
    }

    /// Whether a view point is seen: inside a detail's circle, outside a
    /// break's band.
    pub(super) fn sees(&self, p: P2) -> bool {
        let inside = self.circle.is_none_or(|(c, r)| {
            let d = [p[0] - c[0], p[1] - c[1]];
            (d[0] * d[0] + d[1] * d[1]).sqrt() <= r + 1e-9
        });
        inside && !self.placed.map.in_break(p)
    }

    /// A section view's plane.
    fn cut(&self) -> Option<CutPlane> {
        self.placed.spec.section
    }

    /// Whether a model point is not taken away by the section's plane
    /// (within its bound, mitcad#2479; of a line of more than one leg, the
    /// leg's that shows it, mitcad#6999), nor lies beyond its depth
    /// (mitcad#6983).
    pub(super) fn kept(&self, p: Vec3) -> bool {
        let spec = &self.placed.spec;
        let left = if spec.section_path.is_some() {
            !spec.taken(p)
        } else {
            self.cut()
                .is_none_or(|c| side(&c, p) <= CUT_TOLERANCE || !within_bound(&c, p))
        };
        left && !spec.beyond_depth(p)
    }

    /// Whether a view point lies on a line the view draws as visible (its
    /// visible edges and the outlines of its cut faces).
    pub(super) fn on_visible(&self, p: P2) -> bool {
        self.on_visible_within(p, VISIBLE_NEAR / self.placed.map.scale)
    }

    /// Whether a view point lies within `near` (view mm) of a line the
    /// view draws as visible.
    fn on_visible_within(&self, p: P2, near: f64) -> bool {
        let projection = &self.placed.projection;
        self.visible_grid().any_within(&projection.edges, p, near)
            || projection.cuts.iter().flatten().any(|lp| {
                (0..lp.len())
                    .any(|i| annotate::segment_distance(p, lp[i], lp[(i + 1) % lp.len()]) <= near)
            })
    }

    /// Whether a view point lies within `near` (view mm) of a line the
    /// view draws: a visible one, a cut face's outline or a hidden line it
    /// draws dashed (mitcad#3499).
    fn on_drawn_within(&self, p: P2, near: f64) -> bool {
        self.on_visible_within(p, near)
            || self
                .hidden_grid()
                .any_within(&self.placed.projection.edges, p, near)
    }

    /// Its visible lines by where they lie, made once for the view's picks
    /// (mitcad#5041: a view of tens of thousands of lines made them again on
    /// every pick).
    fn visible_grid(&self) -> &NearLines {
        let edges = &self.placed.projection.edges;
        self.visible_lines.get_or_init(|| match self.picks.get() {
            Some(picks) => picks.visible_lines(edges),
            None => Arc::new(NearLines::new(edges)),
        })
    }

    /// Its hidden lines by where they lie, kept with the view's picks
    /// (mitcad#5041: every hidden line of a view of tens of thousands was
    /// measured for each edge near a click).
    fn hidden_grid(&self) -> &NearLines {
        let edges = &self.placed.projection.edges;
        self.hidden_lines.get_or_init(|| match self.picks.get() {
            Some(picks) => picks.hidden_lines(edges),
            None => Arc::new(NearLines::hidden(edges)),
        })
    }

    /// Whether a line the view draws (as [`Self::on_drawn_within`] takes
    /// them) within `near` (view mm) of `p` runs there across the direction
    /// `u` (unit, mitcad#7745).
    fn draws_across(&self, p: P2, near: f64, u: P2) -> bool {
        let projection = &self.placed.projection;
        let across =
            |edge: &mitcad_model::drawing::ViewEdge| line_ends::runs_across(edge, p, near, u);
        self.visible_grid()
            .any_within_matching(&projection.edges, p, near, across)
            || self
                .hidden_grid()
                .any_within_matching(&projection.edges, p, near, across)
            || projection.cuts.iter().flatten().any(|lp| {
                (0..lp.len()).any(|i| {
                    let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                    annotate::segment_distance(p, a, b) <= near
                        && line_ends::segment_across(a, b, u)
                })
            })
    }

    /// Whether the view draws a round feature's lines (mitcad#1286): at
    /// least half of `points` (view points along a circle seen end on, or
    /// along a round face's outlines seen from the side) lie on its visible
    /// lines, within a tenth of the feature's `radius` (a thread's crest,
    /// drawn by convention, is not quite the hole's own circle) or
    /// `VISIBLE_NEAR` on the sheet. A hole inside the part, which a view
    /// without hidden lines leaves out, is not drawn: where its outline
    /// crosses another line is not enough.
    fn draws(&self, points: &[P2], radius: f64) -> bool {
        let near = (VISIBLE_NEAR / self.placed.map.scale).max(0.1 * radius);
        let on = points
            .iter()
            .filter(|p| self.on_visible_within(**p, near))
            .count();
        !points.is_empty() && 2 * on >= points.len()
    }
}

/// A view's visible lines by where they lie (mitcad#1997): whether a point
/// lies near a visible line asked thousands of times over a view of
/// thousands of lines (its automatic centre marks, each circle's points)
/// took seconds when every line was measured each time. The lines whose
/// boxes come near the point are those measured, so a point is near the
/// same lines as before. A grid over the lines' boxes; few lines are
/// measured always, and a line across many cells is in the cells its
/// pieces pass through (mitcad#5041), a polyline's with only those of its
/// segments, which are all that is measured there. [`NearLines::every`]
/// holds every line, hidden and tangent ones too (mitcad#4888: the lines
/// near a pick's edges, asked about for each edge near a click),
/// [`NearLines::hidden`] the hidden ones.
pub(super) struct NearLines {
    /// The lines measured whatever the point.
    always: Vec<usize>,
    /// The grid: its lower left corner, its cells' size and count, and the
    /// lines (or their pieces) whose boxes touch each cell (row after row).
    origin: P2,
    cell: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<LinePiece>>,
    /// Every line it holds (the visible ones of [`NearLines::new`]), for a
    /// point near most of the grid.
    visible: Vec<usize>,
}

/// Below this many visible lines a view measures each.
const NEAR_LINES_GRID: usize = 64;
/// A line whose box takes more cells than this is kept in the cells its
/// pieces pass through rather than in every cell of its box.
const NEAR_LINES_SPREAD: usize = 64;
/// A sampled curve with more points is split even across a few cells.
const NEAR_LINES_DENSE_POINTS: usize = 64;

/// A line a [`NearLines`] cell holds: the whole line, or of a polyline (a
/// spline's points) its segments `from..to` that pass through the cell
/// (mitcad#5041: a thread's line of thousands of points was measured whole
/// for each point near any part of it, a second on a repeated hover).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LinePiece {
    line: usize,
    from: u32,
    /// `u32::MAX` for the whole line.
    to: u32,
}

impl LinePiece {
    fn whole(line: usize) -> Self {
        LinePiece {
            line,
            from: 0,
            to: u32::MAX,
        }
    }

    /// Whether this piece of its line among `edges` comes within `near`
    /// of `p`, stopping at the first qualifying polyline segment.
    fn within(self, edges: &[mitcad_model::drawing::ViewEdge], p: P2, near: f64) -> bool {
        let curve = &edges[self.line].curve;
        let (ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. })) = curve
        else {
            return curve_distance(curve, p) <= near;
        };
        // Segment k runs from point k to point k + 1.
        let last = points.len().saturating_sub(1);
        let to = if self.to == u32::MAX {
            last
        } else {
            (self.to as usize).min(last)
        };
        let from = (self.from as usize).min(to);
        near == f64::INFINITY
            || points.get(from..=to).is_some_and(|points| {
                points
                    .windows(2)
                    .any(|w| annotate::segment_distance(p, w[0], w[1]) <= near)
            })
    }
}

impl NearLines {
    /// The visible ones of `edges`.
    pub(super) fn new(edges: &[mitcad_model::drawing::ViewEdge]) -> Self {
        Self::holding(
            edges,
            (0..edges.len()).filter(|i| edges[*i].visible).collect(),
        )
    }

    /// Every one of `edges`, hidden and tangent ones too.
    pub(super) fn every(edges: &[mitcad_model::drawing::ViewEdge]) -> Self {
        Self::holding(edges, (0..edges.len()).collect())
    }

    /// The hidden ones of `edges`.
    pub(super) fn hidden(edges: &[mitcad_model::drawing::ViewEdge]) -> Self {
        Self::holding(
            edges,
            (0..edges.len()).filter(|i| !edges[*i].visible).collect(),
        )
    }

    /// Those of `edges` at the indices `visible`.
    fn holding(edges: &[mitcad_model::drawing::ViewEdge], visible: Vec<usize>) -> Self {
        let mut out = NearLines {
            always: Vec::new(),
            origin: [0.0, 0.0],
            cell: 0.0,
            columns: 0,
            rows: 0,
            cells: Vec::new(),
            visible,
        };
        if out.visible.len() < NEAR_LINES_GRID {
            out.always = out.visible.clone();
            return out;
        }
        let boxes: Vec<Option<(P2, P2)>> = out
            .visible
            .iter()
            .map(|i| curve_box(&edges[*i].curve))
            .collect();
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for (lo, hi) in boxes.iter().flatten() {
            for k in 0..2 {
                low[k] = low[k].min(lo[k]);
                high[k] = high[k].max(hi[k]);
            }
        }
        let size = (high[0] - low[0]).max(high[1] - low[1]);
        if !size.is_finite() || size <= 0.0 {
            out.always = out.visible.clone();
            return out;
        }
        // About as many cells as lines, at most 1024 along a side.
        let side = (out.visible.len() as f64).sqrt().ceil().min(1024.0);
        out.cell = size / side;
        out.origin = low;
        out.columns = (((high[0] - low[0]) / out.cell).floor() as usize + 1).min(1025);
        out.rows = (((high[1] - low[1]) / out.cell).floor() as usize + 1).min(1025);
        out.cells = vec![Vec::new(); out.columns * out.rows];
        for (k, b) in boxes.iter().enumerate() {
            let i = out.visible[k];
            let Some((lo, hi)) = b else {
                out.always.push(i);
                continue;
            };
            let (c0, r0) = out.cell_of(*lo);
            let (c1, r1) = out.cell_of(*hi);
            let cells = (c1 - c0 + 1) * (r1 - r0 + 1);
            let curve = &edges[i].curve;
            let dense_polyline = match curve {
                ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                    cells > 1 && points.len() > NEAR_LINES_DENSE_POINTS
                }
                _ => false,
            };
            if cells > NEAR_LINES_SPREAD || dense_polyline {
                // A line across many cells (mitcad#5041: a modelled
                // thread's line seen from the side, a long straight edge)
                // in the cells its pieces pass through, not measured for
                // every point: a view of threads measured hundreds of
                // them, thousands of points each, for each point asked,
                // seconds on a click's hover. A densely sampled thread
                // can have the same cost even across only a few cells.
                if !out.add_along(i, curve) {
                    out.always.push(i);
                }
                continue;
            }
            for r in r0..=r1 {
                for c in c0..=c1 {
                    out.cells[r * out.columns + c].push(LinePiece::whole(i));
                }
            }
        }
        out
    }

    /// Puts line `i` into the cells the boxes of its pieces touch, each
    /// piece no longer than a cell (an arc's chords with their bulge), so
    /// that a point within a distance of the line finds it in a cell within
    /// that distance, as its whole box did (mitcad#5041); a polyline's (a
    /// spline's points) with the segments that pass through each cell, all
    /// that is measured there. False, nothing kept, where it cannot be cut
    /// so (a point that is not finite).
    fn add_along(&mut self, i: usize, curve: &ViewCurve) -> bool {
        // Each piece's ends, its bulge and its polyline segment (none: the
        // whole line is measured).
        let mut pieces: Vec<(P2, P2, f64, Option<u32>)> = Vec::new();
        match curve {
            ViewCurve::Line(a, b) => pieces.push((*a, *b, 0.0, None)),
            ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                pieces.extend(points.windows(2).enumerate().map(|(k, w)| {
                    // `u32::MAX` stands for the whole line.
                    let segment = u32::try_from(k).ok().filter(|k| *k < u32::MAX - 1);
                    (w[0], w[1], 0.0, segment)
                }));
            }
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let r = *radius;
                if !(r >= 0.0 && r.is_finite() && start.is_finite() && end.is_finite()) {
                    return false;
                }
                let at = |t: f64| [center[0] + r * t.cos(), center[1] + r * t.sin()];
                if end < start {
                    // No sweep: [`curve_distance`] measures to its ends.
                    pieces.push((at(*start), at(*start), 0.0, None));
                    pieces.push((at(*end), at(*end), 0.0, None));
                } else {
                    // The sweep [`curve_distance`] measures along.
                    let sweep = (end - start).min(TAU);
                    let n = ((r * sweep / self.cell).ceil() as usize).clamp(1, 1 << 16);
                    let step = sweep / n as f64;
                    // How far the arc bulges past each chord.
                    let bulge = r * (1.0 - (step / 2.0).cos());
                    pieces.extend((0..n).map(|k| {
                        (
                            at(start + step * k as f64),
                            at(start + step * (k + 1) as f64),
                            bulge,
                            None,
                        )
                    }));
                }
            }
        }
        if pieces
            .iter()
            .any(|(a, b, _, _)| !(a.iter().chain(b).all(|v| v.is_finite())))
        {
            return false;
        }
        for (a, b, bulge, segment) in pieces {
            // A little more all round: rounding never drops a cell.
            let grow =
                bulge + 1e-9 * (1.0 + a[0].abs().max(a[1].abs()).max(b[0].abs()).max(b[1].abs()));
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            let n = ((length / self.cell).ceil() as usize).clamp(1, 1 << 16);
            for k in 0..n {
                let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                let p = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
                let q = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
                let (c0, r0) = self.cell_of([p[0].min(q[0]) - grow, p[1].min(q[1]) - grow]);
                let (c1, r1) = self.cell_of([p[0].max(q[0]) + grow, p[1].max(q[1]) + grow]);
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let cell = &mut self.cells[r * self.columns + c];
                        // The segments come in order: one that follows the
                        // cell's last piece of the line lengthens it.
                        match (cell.last_mut(), segment) {
                            (Some(last), _) if last.line == i && last.to == u32::MAX => {}
                            (Some(last), Some(k)) if last.line == i && last.to >= k => {
                                last.to = last.to.max(k + 1);
                            }
                            (Some(last), None) if last.line == i => *last = LinePiece::whole(i),
                            (_, Some(k)) => cell.push(LinePiece {
                                line: i,
                                from: k,
                                to: k + 1,
                            }),
                            (_, None) => cell.push(LinePiece::whole(i)),
                        }
                    }
                }
            }
        }
        true
    }

    /// The cell a point lies in, the grid's nearest for one outside it.
    fn cell_of(&self, p: P2) -> (usize, usize) {
        let at = |v: f64, from: f64, count: usize| {
            let k = ((v - from) / self.cell).floor();
            if k.is_nan() || k < 0.0 {
                0
            } else {
                (k as usize).min(count - 1)
            }
        };
        (
            at(p[0], self.origin[0], self.columns),
            at(p[1], self.origin[1], self.rows),
        )
    }

    /// The lines and pieces of lines it holds that may lie within `near`
    /// of `p`: of every line that does, a piece with its points nearest
    /// `p`; others that do not (a line may come more than once).
    fn pieces_near(&self, p: P2, near: f64) -> Box<dyn Iterator<Item = LinePiece> + '_> {
        fn whole(lines: &[usize]) -> impl Iterator<Item = LinePiece> + '_ {
            lines.iter().map(|i| LinePiece::whole(*i))
        }
        if self.cells.is_empty() {
            return Box::new(whole(&self.always));
        }
        // A little more than `near` all round: rounding never drops a line.
        let reach = near + 1e-9 * (1.0 + p[0].abs().max(p[1].abs()) + near.abs());
        if !(reach.is_finite() && p[0].is_finite() && p[1].is_finite()) {
            return Box::new(whole(&self.visible));
        }
        let (c0, r0) = self.cell_of([p[0] - reach, p[1] - reach]);
        let (c1, r1) = self.cell_of([p[0] + reach, p[1] + reach]);
        if (c1 - c0 + 1) * (r1 - r0 + 1) * 2 > self.cells.len() {
            return Box::new(whole(&self.visible));
        }
        let around = (r0..=r1).flat_map(move |r| {
            (c0..=c1).flat_map(move |c| self.cells[r * self.columns + c].iter().copied())
        });
        Box::new(whole(&self.always).chain(around))
    }

    /// Whether one of the lines it holds of `edges` (those it was made of)
    /// lies within `near` (view mm) of `p`.
    pub(super) fn any_within(
        &self,
        edges: &[mitcad_model::drawing::ViewEdge],
        p: P2,
        near: f64,
    ) -> bool {
        self.any_within_matching(edges, p, near, |_| true)
    }

    /// Visits the lines within reach until one satisfies `matches`. A
    /// line can visit more than once if it has pieces in several cells.
    pub(super) fn any_within_matching(
        &self,
        edges: &[mitcad_model::drawing::ViewEdge],
        p: P2,
        near: f64,
        mut matches: impl FnMut(&mitcad_model::drawing::ViewEdge) -> bool,
    ) -> bool {
        self.pieces_near(p, near)
            .any(|piece| piece.within(edges, p, near) && matches(&edges[piece.line]))
    }

    /// The lines it holds of `edges` (those it was made of) within `near`
    /// (view mm) of `p`, by their indices, each once, in order.
    #[cfg(test)]
    fn within(&self, edges: &[mitcad_model::drawing::ViewEdge], p: P2, near: f64) -> Vec<usize> {
        let mut lines: Vec<usize> = self
            .pieces_near(p, near)
            .filter(|piece| piece.within(edges, p, near))
            .map(|piece| piece.line)
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }
}

/// The box a projected curve lies in; none when it is not finite. An arc's
/// is its whole circle's.
fn curve_box(curve: &ViewCurve) -> Option<(P2, P2)> {
    let (lo, hi) = match curve {
        ViewCurve::Line(a, b) => (
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        ),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for p in points {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            (lo, hi)
        }
        ViewCurve::Arc { center, radius, .. } => {
            let r = radius.abs();
            (
                [center[0] - r, center[1] - r],
                [center[0] + r, center[1] + r],
            )
        }
    };
    (lo.iter().chain(&hi).all(|v| v.is_finite())).then_some((lo, hi))
}

/// How far a point is from a projected curve.
fn curve_distance(curve: &ViewCurve, p: P2) -> f64 {
    match curve {
        ViewCurve::Line(a, b) => annotate::segment_distance(p, *a, *b),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => points
            .windows(2)
            .map(|w| annotate::segment_distance(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let d = [p[0] - center[0], p[1] - center[1]];
            let angle = d[1].atan2(d[0]);
            if (angle - start).rem_euclid(TAU) <= end - start + 1e-12 {
                ((d[0] * d[0] + d[1] * d[1]).sqrt() - radius).abs()
            } else {
                let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                let (s, e) = (at(*start), at(*end));
                ((p[0] - s[0]).hypot(p[1] - s[1])).min((p[0] - e[0]).hypot(p[1] - e[1]))
            }
        }
    }
}

/// A pick's body as its view draws it (mitcad#1691): its name (`body`) and
/// the visible lines of it (`lines`, each a list of sheet points, an arc's
/// in steps of at most 10 degrees); no lines when the view does not know
/// which body a line is of.
fn body_outline(view: &ViewAt<'_>, pick: &ViewPick) -> Value {
    let Some((index, shown)) = view
        .shown
        .iter()
        .enumerate()
        .find(|(_, s)| s.body == pick.body && s.path.as_slice() == pick.path())
    else {
        return Value::Null;
    };
    let map = &view.placed.map;
    let lines: Vec<Value> = view
        .placed
        .projection
        .edges
        .iter()
        .filter(|e| e.visible && e.source == Some(index))
        .map(|e| {
            let points: Vec<P2> = match &e.curve {
                ViewCurve::Line(a, b) => vec![*a, *b],
                ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                    points.clone()
                }
                ViewCurve::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    let sweep = (end - start).abs();
                    let steps = ((sweep / 10f64.to_radians()).ceil() as usize).max(1);
                    (0..=steps)
                        .map(|i| {
                            let a = start + (end - start) * i as f64 / steps as f64;
                            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
                        })
                        .collect()
                }
            };
            json!(points.iter().map(|p| map.at(*p)).collect::<Vec<_>>())
        })
        .collect();
    json!({"body": shown.name, "lines": lines})
}

/// The pen of the lines a pick's mark lies along (mitcad#1618), so that the
/// application draws the mark as wide as them: of the view's projected
/// lines on `along` (view mm), the widest one's pen (an edge partly hidden
/// is marked as wide as its visible part); None when the view draws no line
/// there.
fn marked_pen(placed: &PlacedView, along: Seen) -> Option<Pen> {
    marked_pen_on(placed, &EdgeSeen::Seen(along))
}

/// [`marked_pen`] along an edge as its lines are found (mitcad#6952).
fn marked_pen_on(placed: &PlacedView, on: &EdgeSeen) -> Option<Pen> {
    let tolerance = (VISIBLE_NEAR / placed.map.scale).max(placed.pens.tolerance);
    placed
        .projection
        .edges
        .iter()
        .filter(|e| on.holds(&e.curve, tolerance))
        .map(|e| placed.pens.pen(e))
        .max_by(|a, b| a.width().total_cmp(&b.width()))
}

/// How far a model point lies on the normal's side of a section's plane
/// (the side taken away).
fn side(cut: &CutPlane, p: Vec3) -> f64 {
    mitcad_vec3::dot(sub3(p, cut.origin), cut.normal)
}

/// Whether a model point lies inside the strip a section is limited to
/// (mitcad#2479), its edges left out; anywhere for a section of the whole
/// plane.
fn within_bound(cut: &CutPlane, p: Vec3) -> bool {
    cut.bound.is_none_or(|b| {
        let u = mitcad_vec3::dot(sub3(p, cut.origin), b.along);
        u > b.from + CUT_TOLERANCE && u < b.to - CUT_TOLERANCE
    })
}

/// The part `span` (parameters from 0 to 1) of a segment where a value
/// running linearly from `v0` to `v1` is at least `least`; None when it
/// is nowhere.
fn at_least(span: (f64, f64), v0: f64, v1: f64, least: f64) -> Option<(f64, f64)> {
    let d = v1 - v0;
    if d.abs() < 1e-15 {
        return (v0 >= least).then_some(span);
    }
    let t = (least - v0) / d;
    let (lo, hi) = if d > 0.0 {
        (span.0.max(t), span.1)
    } else {
        (span.0, span.1.min(t))
    };
    (lo < hi).then_some((lo, hi))
}

/// The stretch of the segment from `a` to `b` (parameters from 0 to 1) a
/// section limited to a strip takes away (mitcad#2479): on the normal side
/// of its plane, inside the strip; None when it takes none of it.
fn removed_span(cut: &CutPlane, a: Vec3, b: Vec3) -> Option<(f64, f64)> {
    let mut span = at_least((0.0, 1.0), side(cut, a), side(cut, b), CUT_TOLERANCE)?;
    if let Some(bound) = cut.bound {
        let along = |p: Vec3| mitcad_vec3::dot(sub3(p, cut.origin), bound.along);
        let (u0, u1) = (along(a), along(b));
        span = at_least(span, u0, u1, bound.from + CUT_TOLERANCE)?;
        span = at_least(span, -u0, -u1, CUT_TOLERANCE - bound.to)?;
    }
    Some(span)
}

/// What is left of the stretch from `lo` to `hi` along a line (`point` its
/// model point at a parameter) by a section limited to a strip: the
/// stretch cut back to where the section takes it away from one end, kept
/// whole when the section takes away a part in its middle (as a curve
/// whole while some of it is seen); None when it takes it all.
fn bounded_stretch(
    cut: &CutPlane,
    lo: f64,
    hi: f64,
    point: impl Fn(f64) -> Vec3,
) -> Option<(f64, f64)> {
    let Some((t0, t1)) = removed_span(cut, point(lo), point(hi)) else {
        return Some((lo, hi));
    };
    let at = |t: f64| lo + (hi - lo) * t;
    let (from_start, to_end) = (t0 <= 1e-12, t1 >= 1.0 - 1e-12);
    match (from_start, to_end) {
        (true, true) => None,
        (true, false) => Some((at(t1), hi)),
        (false, true) => Some((lo, at(t0))),
        (false, false) => Some((lo, hi)),
    }
}

/// A curve of a body moved by its placement into the drawing's
/// coordinates.
pub(super) fn placed_curve(curve: &CurveGeometry, t: &Transform) -> CurveGeometry {
    match curve {
        CurveGeometry::Line { start, end } => CurveGeometry::Line {
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => CurveGeometry::Circle {
            center: t.apply_point(*center),
            normal: t.apply_vector(*normal),
            radius: *radius,
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
        CurveGeometry::Other { kind, start, end } => CurveGeometry::Other {
            kind: kind.clone(),
            start: t.apply_point(*start),
            end: t.apply_point(*end),
        },
    }
}

/// A sketch dimension of a component where a placement puts it: its
/// points and directions taken through `t` (mitcad#744).
pub(super) fn placed_dimension(dim: &SketchDimension, t: &Transform) -> SketchDimension {
    match dim {
        SketchDimension::Linear {
            a,
            b,
            along,
            text,
            value,
            diameter,
            normal,
            tolerance,
        } => SketchDimension::Linear {
            a: t.apply_point(*a),
            b: t.apply_point(*b),
            along: along.map(|v| t.apply_vector(v)),
            text: text.map(|p| t.apply_point(p)),
            value: *value,
            diameter: *diameter,
            normal: t.apply_vector(*normal),
            tolerance: tolerance.clone(),
        },
        SketchDimension::Radial {
            center,
            radius,
            diameter,
            text,
            value,
            normal,
            tolerance,
        } => SketchDimension::Radial {
            center: t.apply_point(*center),
            radius: *radius,
            diameter: *diameter,
            text: text.map(|p| t.apply_point(p)),
            value: *value,
            normal: t.apply_vector(*normal),
            tolerance: tolerance.clone(),
        },
    }
}

/// A sketch dimension's words on a sheet: its value with the drawing's
/// decimals and alternate units, and its own tolerance, written as an
/// annotation's (mitcad#8219).
pub(super) fn retrieved_words(
    dim: &SketchDimension,
    units: WordUnits,
    defaults: &DrawingDefaults,
) -> mitcad_model_drawing::annotate::ValueText {
    let (kind, value) = match dim {
        SketchDimension::Linear {
            diameter: false,
            value,
            ..
        } => (MeasureKind::Distance, value.abs()),
        SketchDimension::Linear { value, .. }
        | SketchDimension::Radial {
            diameter: true,
            value,
            ..
        } => (MeasureKind::Diameter, *value),
        SketchDimension::Radial { value, .. } => (MeasureKind::Radius, *value),
    };
    let format = AnnotationFormat {
        decimals: defaults.decimals,
        alternate_units: defaults.alternate_units(None),
        ..AnnotationFormat::default()
    };
    value_text(kind, &format, dim.tolerance(), value, units).0
}

/// One retrieved sketch dimension (in the drawing's coordinates) laid out
/// on a view, when the view sees it square on and shows where it is; its
/// value with the drawing's decimals (mitcad#729) and alternate units
/// (mitcad#8119).
fn retrieved_dimension(
    view: &ViewAt<'_>,
    dim: &SketchDimension,
    units: WordUnits,
    defaults: &DrawingDefaults,
) -> Option<Group> {
    let spec = &view.placed.spec;
    let (normal, points) = match dim {
        SketchDimension::Linear { a, b, normal, .. } => (*normal, vec![*a, *b]),
        SketchDimension::Radial { center, normal, .. } => (*normal, vec![*center]),
    };
    // Where the view draws it: turned with the leg of an angled section
    // that shows it (mitcad#6999).
    let turn = view.turn_of_all(&points)?;
    let square = mitcad_vec3::dot(spec.toward_eye, turn.apply_vector(normal)).abs();
    if square <= 1.0 - 1e-9
        || !points
            .iter()
            .all(|p| view.sees(spec.project(turn.apply_point(*p))))
    {
        return None;
    }
    let dim = &placed_dimension(dim, &turn);
    let words = retrieved_words(dim, units, defaults);
    // Its extension lines the drawing's gap off (mitcad#4359).
    let mut g = sketch_dimension_words(
        dim,
        spec,
        &view.placed.map,
        &words,
        view.standard,
        view.extension_gap,
    )?;
    g.class = "retrieved-dimension";
    Some(g)
}

fn sub3(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mid3(a: Vec3, b: Vec3) -> Vec3 {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}

fn ends(curve: &CurveGeometry) -> (Vec3, Vec3) {
    match curve {
        CurveGeometry::Line { start, end }
        | CurveGeometry::Circle { start, end, .. }
        | CurveGeometry::Other { start, end, .. } => (*start, *end),
    }
}

/// What a section's plane leaves of a curve: a straight edge cut where it
/// crosses the plane, a circle or another curve whole while some of it
/// lies behind the plane; none when all of it lies in front.
fn kept_curve(curve: &CurveGeometry, cut: &CutPlane) -> Option<CurveGeometry> {
    if cut.bound.is_some() {
        // A section limited to a strip (mitcad#2479).
        let kept = |p: Vec3| side(cut, p) <= CUT_TOLERANCE || !within_bound(cut, p);
        return match curve {
            CurveGeometry::Line { start, end } => {
                let (start, end) = (*start, *end);
                let point = |t: f64| mitcad_vec3::add_scaled(start, sub3(end, start), t);
                bounded_stretch(cut, 0.0, 1.0, point).map(|(a, b)| CurveGeometry::Line {
                    start: point(a),
                    end: point(b),
                })
            }
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => annotate::arc_points3(*center, *normal, *radius, *start, *end)
                .into_iter()
                .any(kept)
                .then(|| curve.clone()),
            CurveGeometry::Other { start, end, .. } => {
                (kept(*start) || kept(*end)).then(|| curve.clone())
            }
        };
    }
    let kept = |p: Vec3| side(cut, p) <= CUT_TOLERANCE;
    match curve {
        CurveGeometry::Line { start, end } => {
            let (s, e) = (side(cut, *start), side(cut, *end));
            match (s <= CUT_TOLERANCE, e <= CUT_TOLERANCE) {
                (false, false) => None,
                (true, true) => Some(curve.clone()),
                (from_start, _) => {
                    let at = mitcad_vec3::add_scaled(*start, sub3(*end, *start), s / (s - e));
                    Some(if from_start {
                        CurveGeometry::Line {
                            start: *start,
                            end: at,
                        }
                    } else {
                        CurveGeometry::Line {
                            start: at,
                            end: *end,
                        }
                    })
                }
            }
        }
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => annotate::arc_points3(*center, *normal, *radius, *start, *end)
            .into_iter()
            .any(kept)
            .then(|| curve.clone()),
        CurveGeometry::Other { start, end, .. } => {
            (kept(*start) || kept(*end)).then(|| curve.clone())
        }
    }
}

/// What of a stretch from `lo` to `hi` along a line (`point` its model
/// point at a parameter) lies within a section's depth (mitcad#6983), as
/// [`bounded_stretch`] keeps it: cut back where one end lies beyond it,
/// from its first piece seen to its last; None when all of it lies beyond.
fn stretch_within_depth(
    spec: &ViewSpec,
    lo: f64,
    hi: f64,
    point: impl Fn(f64) -> Vec3,
) -> Option<(f64, f64)> {
    let pieces = spec.within_depth(point(lo), point(hi));
    let (first, last) = (pieces.first()?, pieces.last()?);
    let at = |t: f64| lo + (hi - lo) * t;
    Some((at(first.0), at(last.1)))
}

/// What of a curve lies within a section's depth (mitcad#6983), as
/// [`kept_curve`] keeps what its plane leaves: a straight edge cut where it
/// passes the depth, a circle or another curve whole while some of it is
/// seen; None when all of it lies beyond.
fn curve_within_depth(curve: &CurveGeometry, spec: &ViewSpec) -> Option<CurveGeometry> {
    match curve {
        CurveGeometry::Line { start, end } => {
            let (start, end) = (*start, *end);
            let point = |t: f64| mitcad_vec3::add_scaled(start, sub3(end, start), t);
            let (a, b) = stretch_within_depth(spec, 0.0, 1.0, point)?;
            Some(CurveGeometry::Line {
                start: if a > 0.0 { point(a) } else { start },
                end: if b < 1.0 { point(b) } else { end },
            })
        }
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => annotate::arc_points3(*center, *normal, *radius, *start, *end)
            .into_iter()
            .any(|p| !spec.beyond_depth(p))
            .then(|| curve.clone()),
        CurveGeometry::Other { start, end, .. } => {
            (!spec.beyond_depth(*start) || !spec.beyond_depth(*end)).then(|| curve.clone())
        }
    }
}

/// How a view sees an edge (in the drawing's coordinates) or a point of
/// it: a section's what lies behind its plane, a detail's what lies in its
/// circle (mitcad#4411: an edge picked whole is the piece the view draws,
/// and a point may be where the circle cuts it); a detail of a section
/// both, the section's cut first.
///
/// An edge that is no line and no circle, picked whole, is the circle it
/// lies on where the view sees it on one (`on`: its points and the round
/// faces it bounds, mitcad#5409), after a section's cut and before a
/// detail's.
///
/// `placing`: where the view draws the edge's body, and `curve` and `on`
/// with it (mitcad#6999: turned with the leg of an angled section).
fn seen_edge(
    view: &ViewAt<'_>,
    placing: &OnLeg<'_>,
    curve: &CurveGeometry,
    point: Option<PickPoint>,
    on: Option<&curved_edges::OnCircle>,
) -> Result<Found, String> {
    seen_edge_as(view, placing, curve, point, false, on)
}

/// [`seen_edge`], with a point where a detail's circle cuts the edge only
/// where it does (`strict`, the points offered to a click): not its end
/// inside the circle, which a kept pick falls back to (mitcad#4411).
fn seen_edge_as(
    view: &ViewAt<'_>,
    placing: &OnLeg<'_>,
    curve: &CurveGeometry,
    point: Option<PickPoint>,
    strict: bool,
    on: Option<&curved_edges::OnCircle>,
) -> Result<Found, String> {
    let spec = &view.placed.spec;
    let (start, end) = ends(curve);
    let curve = if view.cut().is_some() {
        let picked = match point {
            Some(PickPoint::Start) => Some(start),
            Some(PickPoint::End) => Some(end),
            _ => None,
        };
        if let Some(p) = picked.filter(|p| !placing.shows(view, *p)) {
            return Err(match placing.gone(view, p) {
                Gone::Beyond => "the point lies beyond the section's depth".to_owned(),
                Gone::InFront => "the point lies in front of the section's plane".to_owned(),
            });
        }
        placing.left_of(view, curve).map_err(|gone| match gone {
            Gone::Beyond => "the edge lies beyond the section's depth".to_owned(),
            Gone::InFront => "the edge lies in front of the section's plane".to_owned(),
        })?
    } else {
        curve.clone()
    };
    // Picked whole, an edge that is no line and no circle on a circle in
    // the view (mitcad#5409): that circle.
    let curve = if point.is_none() {
        curved_edges::seen_as_circle(curve, on, spec.toward_eye)
    } else {
        curve
    };
    if let Some(p) = point.filter(|p| p.on_detail_circle()) {
        let circle = view
            .circle
            .ok_or_else(|| "only a detail view's circle cuts an edge".to_owned())?;
        let entering = p == PickPoint::DetailStart;
        let at = detail_cuts::circle_cut_point(spec, &curve, circle, entering, strict)?;
        return Ok(Found {
            seen: Seen::Point(spec.project(at)),
            at,
        });
    }
    let curve = match view.circle {
        Some(circle) if point.is_none() => detail_cuts::edge_in_circle(spec, &curve, circle)?,
        _ => curve,
    };
    let seen = annotate::seen_curve(&curve, point, |p| spec.project(p), spec.toward_eye)?;
    let at = match (point, &curve) {
        (Some(PickPoint::Start), _) => start,
        (Some(PickPoint::End), _) => end,
        (_, CurveGeometry::Circle { center, .. }) => *center,
        (_, CurveGeometry::Line { start, end } | CurveGeometry::Other { start, end, .. }) => {
            mid3(*start, *end)
        }
    };
    Ok(Found { seen, at })
}

/// How far a round face reaches along its axis (from its axis point), the
/// lowest and the highest, how far it turns round its axis (2 pi all the
/// way) and its widest circle: by the circles that bound it
/// ([`circle_extent`]), or where a curve that is no line and no circle
/// bounds it (mitcad#4047: a cross hole meeting a round outside or a bore)
/// by the points along all its bounding edges, its turn its circles' when
/// it has any, else all the way with a seam, else what the points' angles
/// cover. None when it has neither.
fn round_extent(
    geometry: &BodyGeometry,
    face: &RoundFace,
) -> Option<(f64, f64, f64, Option<CurveGeometry>)> {
    let circles = circle_extent(geometry, face);
    let Some((points, seam)) = cross_holes::curved_ends(geometry, face) else {
        return circles.map(|(lo, hi, sweep, widest)| (lo, hi, sweep, Some(widest)));
    };
    let (lo, hi) = cross_holes::reach_along(face, &points)?;
    Some(match circles {
        Some((_, _, sweep, widest)) => (lo, hi, sweep, Some(widest)),
        None => (lo, hi, cross_holes::turn_round(face, &points, seam), None),
    })
}

/// How far a round face reaches along its axis (from its axis point): the
/// circles that bound it (its own edges, mitcad#717: not another face's
/// on the same axis) with its radius, by their centres; how far the widest
/// of them turns (2 pi for a whole circle) and that circle; none when it
/// has none.
fn circle_extent(
    geometry: &BodyGeometry,
    face: &RoundFace,
) -> Option<(f64, f64, f64, CurveGeometry)> {
    let tolerance = 1e-6 * face.radius.max(1.0);
    let bounds = |edge: &EdgeName| {
        edge.faces()
            .iter()
            .any(|f| *f == face.face || face.names.contains(f))
    };
    let mut out: Option<(f64, f64, f64, CurveGeometry)> = None;
    for (name, curve) in &geometry.edges {
        let CurveGeometry::Circle {
            center,
            normal,
            radius: r,
            start,
            end,
        } = curve
        else {
            continue;
        };
        if !bounds(name) {
            continue;
        }
        let along = mitcad_vec3::dot(sub3(*center, face.origin), face.axis);
        let off = mitcad_vec3::norm(sub3(
            sub3(*center, face.origin),
            mitcad_vec3::scale(face.axis, along),
        ));
        let n = mitcad_vec3::unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
        if off > tolerance
            || (r - face.radius).abs() > tolerance
            || mitcad_vec3::dot(n, face.axis).abs() < 1.0 - 1e-6
        {
            continue;
        }
        let sweep = annotate::arc_sweep(*center, n, *r, *start, *end);
        out = Some(match out {
            None => (along, along, sweep, curve.clone()),
            Some((lo, hi, widest, arc)) => {
                let (widest, arc) = if sweep > widest {
                    (sweep, curve.clone())
                } else {
                    (widest, arc)
                };
                (lo.min(along), hi.max(along), widest, arc)
            }
        });
    }
    out
}

/// How a view sees a round face: end on, as its circle (an arc of it where
/// its ends are arcs); from the side, as its axis over the face's length
/// (none when it is seen at a slant; mitcad#4047: its ends need not be
/// circles, [`round_extent`]); a section's what lies behind its plane.
/// With how far its widest end turns. End on, a face that does not turn
/// all the way is an arc of its widest circle: none without one.
fn seen_round(
    view: &ViewAt<'_>,
    geometry: &BodyGeometry,
    face: &RoundFace,
    placing: &OnLeg<'_>,
) -> Option<(Found, f64)> {
    let spec = &view.placed.spec;
    let transform = &placing.transform;
    let (lo, hi, sweep, widest) = round_extent(geometry, face)?;
    let placed_axis = mitcad_vec3::unit(transform.apply_vector(face.axis))?;
    let point3 = |t: f64| transform.apply_point(mitcad_vec3::add_scaled(face.origin, face.axis, t));
    // What a section leaves of it.
    let (lo, hi) = placing.stretch(view, lo, hi, point3)?;
    let facing = mitcad_vec3::dot(placed_axis, spec.toward_eye);
    if facing.abs() > 1.0 - 1e-6 {
        // The end nearer the eye stands for it.
        let near = if facing > 0.0 { hi } else { lo };
        let arc = if sweep < TAU - 1e-9 {
            match widest.as_ref() {
                Some(widest) => match annotate::seen_curve(
                    &placed_curve(widest, transform),
                    None,
                    |p| spec.project(p),
                    spec.toward_eye,
                ) {
                    Ok(Seen::Circle { arc, .. }) => arc,
                    _ => None,
                },
                // No circle bounds it (mitcad#5409: a bend at both of
                // whose ends a cut wrapped over it ends in curves that are
                // no circles): the angles the points along its edges cover
                // in the view.
                None => {
                    let (points, _) = cross_holes::curved_ends(geometry, face)?;
                    let c = spec.project(point3(near));
                    let covered = curved_edges::arc_covered(
                        c,
                        points
                            .iter()
                            .map(|p| spec.project(transform.apply_point(*p))),
                    )?;
                    Some(covered)
                }
            }
        } else {
            None
        };
        return Some((
            Found {
                seen: Seen::Circle {
                    center: spec.project(point3(near)),
                    radius: face.radius,
                    end_on: true,
                    across: [1.0, 0.0],
                    arc,
                },
                at: point3(near),
            },
            sweep,
        ));
    }
    if facing.abs() > 1e-6 || hi - lo < 1e-9 {
        return None;
    }
    Some((
        Found {
            seen: Seen::Axis {
                a: spec.project(point3(lo)),
                b: spec.project(point3(hi)),
                radius: face.radius,
            },
            at: point3((lo + hi) / 2.0),
        },
        sweep,
    ))
}

/// The tube's angles at a torus face's two ends (mitcad#1694), in its
/// body's coordinates: from the circles round its axis that bound it (its
/// own edges), each at the angle about the tube's centre circle where its
/// radius and height put it (0 out from the axis, a quarter along the
/// axis). None unless there are two such ends (a fillet's).
fn torus_span(geometry: &BodyGeometry, torus: &TorusFace) -> Option<(f64, f64)> {
    let tolerance = 1e-6 * torus.major.max(1.0);
    let mut ends: Vec<f64> = Vec::new();
    for (name, curve) in &geometry.edges {
        let CurveGeometry::Circle {
            center,
            normal,
            radius,
            ..
        } = curve
        else {
            continue;
        };
        if !name
            .faces()
            .iter()
            .any(|f| *f == torus.face || torus.names.contains(f))
        {
            continue;
        }
        let n = mitcad_vec3::unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
        let along = mitcad_vec3::dot(sub3(*center, torus.center), torus.axis);
        let off = mitcad_vec3::norm(sub3(
            sub3(*center, torus.center),
            mitcad_vec3::scale(torus.axis, along),
        ));
        if off > tolerance || mitcad_vec3::dot(n, torus.axis).abs() < 1.0 - 1e-6 {
            continue;
        }
        let v = along.atan2(radius - torus.major);
        let same = |w: &f64| {
            let d = (v - w).rem_euclid(TAU);
            d.min(TAU - d) < 1e-6
        };
        if !ends.iter().any(same) {
            ends.push(v);
        }
    }
    match ends.as_slice() {
        [a, b] => Some((*a, *b)),
        _ => None,
    }
}

/// Whether a torus face reaches round its axis to the side `toward` (a
/// unit direction from the axis, the body's coordinates): each circle that
/// bounds it there passes that way (a whole circle always does).
fn torus_reaches(geometry: &BodyGeometry, torus: &TorusFace, toward: Vec3) -> bool {
    geometry.edges.iter().all(|(name, curve)| {
        let CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } = curve
        else {
            return true;
        };
        if !name
            .faces()
            .iter()
            .any(|f| *f == torus.face || torus.names.contains(f))
            || mitcad_vec3::dot(
                mitcad_vec3::unit(*normal).unwrap_or([0.0, 0.0, 1.0]),
                torus.axis,
            )
            .abs()
                < 1.0 - 1e-6
        {
            return true;
        }
        let there = mitcad_vec3::add_scaled(*center, toward, *radius);
        if mitcad_vec3::distance(*start, there) < 1e-6 * radius.max(1.0) {
            return true;
        }
        let sweep = annotate::arc_sweep(*center, *normal, *radius, *start, *end);
        sweep >= TAU - 1e-9
            || annotate::arc_sweep(*center, *normal, *radius, *start, there) <= sweep + 1e-9
    })
}

/// A point of the drawing's coordinates in a body's (its placement undone,
/// as [`body_direction`] undoes its turn; mitcad#1909: a silhouette's point
/// kept in its body's coordinates).
fn body_point(transform: &Transform, p: Vec3) -> Vec3 {
    body_direction(transform, sub3(p, transform.translation))
}

/// Whether a pick names its edge, face or silhouette whole: no point of it,
/// no extreme point (mitcad#1909) and no side (mitcad#7829), nor where an
/// edge extension's lines cross (mitcad#4117: a point, named by its first
/// edge), nor where two edges cross (mitcad#4626), nor a point along a
/// centre line (mitcad#5003).
fn whole(pick: &ViewPick) -> bool {
    pick.point.is_none()
        && pick.extreme.is_none()
        && pick.tangent.is_none()
        && pick.along.is_none()
        && !extension_crossing(pick)
        && pick.crossing.is_none()
}

/// Whether a pick is where the lines of an edge extension of two edges
/// cross (mitcad#4117, [`Drawn::EdgeExtension`]).
fn extension_crossing(pick: &ViewPick) -> bool {
    matches!(pick.drawn, Some(Drawn::EdgeExtension { .. }))
}

/// Whether two picks a held press lists are one choice (mitcad#3190): the
/// same pick, or picks of one body (in one occurrence) that its view sees
/// as the same point, line, circle or axis within `tolerance` (view mm): a
/// corner where several edges end and an edge seen end on there, the
/// edges of a top and a bottom face seen on one another. A body's pick
/// never merges with another body's, nor a centre line the view draws
/// with the model's.
fn same_choice(a: &Candidate, b: &Candidate, tolerance: f64) -> bool {
    if a.pick == b.pick {
        return true;
    }
    // Where two edges cross (mitcad#4626) is a point of both edges: never
    // one choice with a rim point, a corner or another pair's crossing
    // that lies there too.
    if a.pick.crossing.is_some() || b.pick.crossing.is_some() {
        return false;
    }
    if a.pick.body != b.pick.body
        || a.pick.path() != b.pick.path()
        || a.pick.drawn.is_some()
        || b.pick.drawn.is_some()
    {
        return false;
    }
    let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) <= tolerance;
    let same_ends = |a0: P2, a1: P2, b0: P2, b1: P2| {
        (near(a0, b0) && near(a1, b1)) || (near(a0, b1) && near(a1, b0))
    };
    match (a.found.seen, b.found.seen) {
        (Seen::Point(p), Seen::Point(q)) => near(p, q),
        (Seen::Line(a0, a1), Seen::Line(b0, b1)) => same_ends(a0, a1, b0, b1),
        (
            Seen::Circle {
                center: c,
                radius: r,
                end_on: e,
                arc: x,
                ..
            },
            Seen::Circle {
                center: d,
                radius: s,
                end_on: f,
                arc: y,
                ..
            },
        ) => {
            let same_arc = match (x, y) {
                (None, None) => true,
                (Some((x0, x1)), Some((y0, y1))) => {
                    (x0 - y0).abs() <= tolerance && (x1 - y1).abs() <= tolerance
                }
                _ => false,
            };
            e == f && near(c, d) && (r - s).abs() <= tolerance && same_arc
        }
        // Circles seen tilted (mitcad#6148): one ellipse.
        (Seen::Ellipse(p), Seen::Ellipse(q)) => p.same_outline(&q, tolerance),
        (
            Seen::Axis {
                a: a0,
                b: a1,
                radius: r,
            },
            Seen::Axis {
                a: b0,
                b: b1,
                radius: s,
            },
        ) => same_ends(a0, a1, b0, b1) && (r - s).abs() <= tolerance,
        _ => false,
    }
}

/// Whether a pick is a free-form edge picked whole (mitcad#3178) that the
/// view draws curved: an edge on no line and no circle (as the drawing's
/// body geometry reads it, splines on lines and circles recognised). A view
/// sees its chord as a line, but it is no straight edge to measure an angle
/// on, unless the view draws the edge as just that chord (mitcad#6832: an
/// ellipse or a spline in a plane along the line of sight).
fn free_form<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>, pick: &ViewPick) -> bool {
    whole_edge_is(doc, view, pick, |geometry, edge, curve, transform| {
        matches!(curve, CurveGeometry::Other { .. })
            && !curved_edges::seen_as_chord(geometry, edge, transform, &view.placed.spec)
    })
}

/// Whether a circle (its curve in its body's coordinates, `transform` its
/// body's placement) is seen edge on: its plane along the line of sight.
/// One seen tilted is drawn as an ellipse.
fn circle_edge_on(view: &ViewAt<'_>, curve: &CurveGeometry, transform: &Transform) -> bool {
    let CurveGeometry::Circle { normal, .. } = curve else {
        return false;
    };
    mitcad_vec3::unit(transform.apply_vector(*normal)).is_some_and(|n| {
        mitcad_vec3::dot(n, view.placed.spec.toward_eye).abs() <= annotate::EDGE_ON
    })
}

/// Whether the view draws a pick, which it sees as `seen`, as a straight
/// line an angle can be measured on (mitcad#6126): a line that is no chord
/// of a free-form edge drawn curved (mitcad#3178), or a circle's or an
/// arc's edge picked whole and seen edge on.
fn straight_as_drawn<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    seen: &Seen,
) -> bool {
    match seen {
        Seen::Line(..) => !free_form(doc, view, pick),
        Seen::Circle { end_on: false, .. } => {
            whole_edge_is(doc, view, pick, |_, _, curve, transform| {
                circle_edge_on(view, curve, transform)
            })
        }
        _ => false,
    }
}

/// Whether a click at `q` near a corner `p` takes the corner rather than
/// the nearer `round` (mitcad#7653): a circle or an arc seen edge on, which
/// the view draws as a straight line through the corner. The corner reaches
/// `most` far, but no farther than [`CORNER_SHARE`] of the shortest such
/// line from it past the click (a small hole's rim lies on the line of a
/// larger circle of its plane), so that the rest of the line picks the
/// circle. `near`: how far off a line the corner still lies on it. All in
/// view mm.
fn corner_before_edge_on(
    candidates: &[Candidate],
    round: &Seen,
    p: P2,
    q: P2,
    near: f64,
    most: f64,
) -> bool {
    use mitcad_vec3::vec2::{dot as dot2, norm as len2, sub as sub2};
    let through_corner = |seen: &Seen| {
        seen.edge_on_line()
            .filter(|[a, b]| annotate::segment_distance(p, *a, *b) <= near)
    };
    if through_corner(round).is_none() {
        return false;
    }
    let reach = candidates
        .iter()
        .filter(|c| whole(&c.pick))
        .filter_map(|c| {
            let [a, b] = through_corner(&c.found.seen)?;
            let toward = sub2(c.found.seen.nearest(q), p);
            // It ends at the corner, on the click's other side.
            if len2(toward) <= near {
                return None;
            }
            let end = if dot2(sub2(b, p), toward) > 0.0 { b } else { a };
            Some(len2(sub2(end, p)) * CORNER_SHARE)
        })
        .fold(most, f64::min);
    len2(sub2(q, p)) <= reach
}

/// Whether a pick is a body's edge picked whole that is what `is` says of
/// its body's geometry, its name there, its curve (as that geometry reads
/// it) and its body's placement.
fn whole_edge_is<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    is: impl Fn(&BodyGeometry, &EdgeName, &CurveGeometry, &Transform) -> bool,
) -> bool {
    let Some(edge) = pick.edge.as_ref() else {
        return false;
    };
    if !whole(pick) || pick.drawn.is_some() || pick.outline.is_some() {
        return false;
    }
    view.shown
        .iter()
        .filter(|s| s.body == pick.body && s.path.as_slice() == pick.path())
        .any(|s| {
            let transform = view.placing_of(s, pick).transform;
            doc.shown_geometry(s).is_ok_and(|geometry| {
                geometry
                    .edges
                    .iter()
                    .any(|(name, curve)| name == edge && is(&geometry, name, curve, &transform))
            })
        })
}

/// A direction of the drawing's coordinates in a body's (its placement's
/// turn undone: the transpose of a rigid one's).
fn body_direction(transform: &Transform, d: Vec3) -> Vec3 {
    let m = &transform.linear;
    [
        m[0][0] * d[0] + m[1][0] * d[1] + m[2][0] * d[2],
        m[0][1] * d[0] + m[1][1] * d[1] + m[2][1] * d[2],
        m[0][2] * d[0] + m[1][2] * d[1] + m[2][2] * d[2],
    ]
}

/// How a view sees a torus face from the side (mitcad#1694: a fillet round
/// a turned part), its axis in the view's plane: its outline either side
/// of the axis, the arc of its tube (its minor radius) in the plane of the
/// axis and the view's across, between the tube's angles at the face's
/// ends ([`torus_span`]; the shorter way round), where the face reaches
/// round its axis. Each with its side as a direction in the body's
/// coordinates ([`ViewPick::side`]); none when it is seen otherwise or its
/// ends are not two circles round its axis.
fn seen_torus(
    view: &ViewAt<'_>,
    geometry: &BodyGeometry,
    torus: &TorusFace,
    placing: &OnLeg<'_>,
) -> Vec<(Vec3, Found)> {
    let spec = &view.placed.spec;
    let transform = &placing.transform;
    let Some(axis) = mitcad_vec3::unit(transform.apply_vector(torus.axis)) else {
        return Vec::new();
    };
    if mitcad_vec3::dot(axis, spec.toward_eye).abs() > 1e-6 {
        return Vec::new();
    }
    let Some(across) = mitcad_vec3::unit(mitcad_vec3::cross(axis, spec.toward_eye)) else {
        return Vec::new();
    };
    let Some((v1, v2)) = torus_span(geometry, torus) else {
        return Vec::new();
    };
    let center = transform.apply_point(torus.center);
    let mut out = Vec::new();
    for sign in [1.0, -1.0] {
        let e = mitcad_vec3::scale(across, sign);
        let Some(side) = mitcad_vec3::unit(body_direction(transform, e)) else {
            continue;
        };
        if !torus_reaches(geometry, torus, side) {
            continue;
        }
        let tube = mitcad_vec3::add_scaled(center, e, torus.major);
        if !placing.shows(view, tube) {
            continue;
        }
        // The view angle of the tube's direction at angle v about its
        // centre.
        let angle = |v: f64| {
            let d = spec.project(mitcad_vec3::add(
                mitcad_vec3::scale(e, v.cos()),
                mitcad_vec3::scale(axis, v.sin()),
            ));
            d[1].atan2(d[0])
        };
        let (a1, a2) = (angle(v1), angle(v2));
        let forward = (a2 - a1).rem_euclid(TAU);
        let arc = if forward <= PI {
            (a1, a1 + forward)
        } else {
            (a2, a2 + (a1 - a2).rem_euclid(TAU))
        };
        out.push((
            side,
            Found {
                seen: Seen::Circle {
                    center: spec.project(tube),
                    radius: torus.minor,
                    end_on: true,
                    across: [1.0, 0.0],
                    arc: Some(arc),
                },
                at: tube,
            },
        ));
    }
    out
}

/// What a view's automatic marks are made of (view mm): the circles they
/// mark, each centre with its largest radius, and the axes of the round
/// faces they draw centrelines on, before they are joined (mitcad#3526).
type MarkParts = (Vec<(P2, f64)>, Vec<(P2, P2)>);

/// A marked circle's centre and largest radius with the circle edges it
/// marks, each by its body's index among those the view shows
/// (mitcad#5933).
type NamedCircle = (P2, f64, Vec<(usize, EdgeName)>);

/// [`MarkParts`] with what each part is drawn on (mitcad#5933): each
/// circle's centre and largest radius with the circle edges it marks, and
/// each axis with its round face, each by its body's index among those the
/// view shows.
pub(super) struct NamedMarks {
    circles: Vec<NamedCircle>,
    axes: Vec<(P2, P2, (usize, FaceName))>,
}

/// A view's automatic marks but those it hides one by one (mitcad#5933): a
/// centre mark any of whose circles it names, and a centreline along which
/// any of its round faces it names lies (the centreline as drawn, its
/// axes joined, goes whole).
fn shown_marks(view: &ViewAt<'_>, named: NamedMarks) -> NamedMarks {
    let hides_edge = |k: usize, edge: &EdgeName| {
        view.shown.get(k).is_some_and(|s| {
            view.hidden_marks
                .iter()
                .any(|m| m.names_edge(s.body, &s.path, edge))
        })
    };
    let hides_face = |k: usize, face: &FaceName| {
        view.shown.get(k).is_some_and(|s| {
            view.hidden_marks
                .iter()
                .any(|m| m.names_face(s.body, &s.path, face))
        })
    };
    let circles = named
        .circles
        .into_iter()
        .filter(|(.., names)| !names.iter().any(|(k, e)| hides_edge(*k, e)))
        .collect();
    let hidden: Vec<(P2, P2)> = named
        .axes
        .iter()
        .filter(|(.., (k, f))| hides_face(*k, f))
        .map(|(a, b, _)| (*a, *b))
        .collect();
    if hidden.is_empty() {
        return NamedMarks {
            circles,
            axes: named.axes,
        };
    }
    // The centrelines as the view joins them: those a hidden axis lies on
    // go, with every axis along them.
    let all: Vec<(P2, P2)> = named.axes.iter().map(|(a, b, _)| (*a, *b)).collect();
    let join = 2.0 * annotate::CENTER_BEYOND / view.placed.map.scale.max(1e-12);
    let on = |(a, b): (P2, P2), (p, q): (P2, P2)| {
        let tolerance = 1e-6 * (q[0] - p[0]).hypot(q[1] - p[1]).max(1.0);
        annotate::segment_distance(a, p, q) <= tolerance
            && annotate::segment_distance(b, p, q) <= tolerance
    };
    let gone: Vec<(P2, P2)> = annotate::join_axes(&all, join)
        .into_iter()
        .filter(|line| hidden.iter().any(|h| on(*h, *line)))
        .collect();
    let axes = named
        .axes
        .into_iter()
        .filter(|(a, b, _)| !gone.iter().any(|line| on((*a, *b), *line)))
        .collect();
    NamedMarks { circles, axes }
}

/// A view's automatic marks drawn from their parts (view mm, `map` onto
/// the sheet): a centre mark on each circle, and the spans of one axis (a
/// stepped shaft's faces, its bore) joined into one centreline with its
/// pattern fitted to it (mitcad#3526); the sheet, the files and the picks
/// all take these lines.
fn automatic_groups(circles: &[(P2, f64)], axes: &[(P2, P2)], map: &ViewMap) -> Vec<Group> {
    let mut out = Vec::new();
    for &(c, r) in circles {
        let mut g = Group::new("center-mark");
        annotate::center_mark(&mut g, map.at(c), r * map.scale);
        out.push(g);
    }
    out.extend(annotate::automatic_centerlines(axes, map));
    out
}

/// Whether a view draws a round face it sees from the side, its axis from
/// `a` to `b` (view mm): one of its outlines, `radius` either side of the
/// axis, lies on the view's visible lines (mitcad#1286). A hole across a
/// bar, inside it, is not drawn by a view without hidden lines: its
/// centreline would cross the bar alone, past the outline, between the
/// holes the view sees end on.
fn draws_outline(view: &ViewAt<'_>, a: P2, b: P2, radius: f64) -> bool {
    outline_points(a, b, radius)
        .iter()
        .any(|along| view.draws(along, radius))
}

/// Points along the two outlines of a round face seen from the side, its
/// axis from `a` to `b` and `radius` either side of it (view mm): four on
/// each, a fifth of the axis apart, off its ends. Both empty when the axis
/// has no length.
fn outline_points(a: P2, b: P2, radius: f64) -> [Vec<P2>; 2] {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]);
    if length < 1e-12 {
        return [Vec::new(), Vec::new()];
    }
    let across = [-d[1] / length * radius, d[0] / length * radius];
    [1.0, -1.0].map(|side: f64| {
        [0.2, 0.4, 0.6, 0.8]
            .into_iter()
            .map(|t: f64| {
                [
                    a[0] + d[0] * t + across[0] * side,
                    a[1] + d[1] * t + across[1] * side,
                ]
            })
            .collect()
    })
}

/// How near a line a round face's outline lies to lie on it, as a share of
/// its radius ([`ViewAt::draws`]: a thread's crest, drawn by convention,
/// is not quite the hole's own outline).
const OUTLINE_NEAR: f64 = 0.1;

/// Whether at least half of `points` (and one) are `on` something, as
/// [`ViewAt::draws`] counts a round feature's points.
fn mostly(points: &[P2], on: impl Fn(P2) -> bool) -> bool {
    let count = points.iter().filter(|p| on(**p)).count();
    !points.is_empty() && 2 * count >= points.len()
}

/// What [`DrawingAnnotationsLocal::undrawn`] asks the view's lines with
/// every line about, for a candidate the view does not draw where it lies
/// nearest a click ([`undrawn_asked`]).
struct UndrawnAsk {
    /// A round face seen from the side (mitcad#3615), asked about by its
    /// outlines wherever the click is.
    round: bool,
    /// The candidate's point nearest the click (view mm).
    foot: P2,
    /// How near a line `foot` lies to lie on it (view mm).
    near: f64,
    /// A round face's two outlines' points and how near a line they lie to
    /// lie on it.
    outlines: Option<([Vec<P2>; 2], f64)>,
}

impl UndrawnAsk {
    /// The points asked about.
    fn points(&self) -> Vec<P2> {
        match &self.outlines {
            Some((sides, _)) => sides.iter().flatten().copied().collect(),
            None => vec![self.foot],
        }
    }

    /// How near a line they lie to lie on it.
    fn reach(&self) -> f64 {
        match &self.outlines {
            Some((_, near)) => *near,
            None => self.near,
        }
    }
}

/// What to ask about a candidate `c` the view does not draw where it lies
/// nearest the view point `q` (mitcad#3499); none for a candidate the view
/// draws there, of a kind never asked about, or in a view with hidden and
/// tangent lines both that leaves out none by its own choice.
fn undrawn_asked(view: &ViewAt<'_>, c: &Candidate, q: P2) -> Option<UndrawnAsk> {
    undrawn_asked_by(view, c, q, &mut |p: P2, near: f64| {
        view.on_drawn_within(p, near)
    })
}

/// The bits of a view point and a distance, as a click's answers about a
/// place are kept by (mitcad#5041: the ends of edges that meet are the
/// same point, asked about once).
fn place_key(p: P2, near: f64) -> [u64; 3] {
    [p[0].to_bits(), p[1].to_bits(), near.to_bits()]
}

/// [`undrawn_asked`], whether the view draws a line within a distance of an
/// edge's point answered by `drawn_at` (a click keeps those answers by
/// place).
fn undrawn_asked_by(
    view: &ViewAt<'_>,
    c: &Candidate,
    q: P2,
    drawn_at: &mut dyn FnMut(P2, f64) -> bool,
) -> Option<UndrawnAsk> {
    // Every body's hidden and tangent lines drawn (mitcad#5158: chosen per
    // body too).
    if view.placed.draws_all_hidden_and_tangent() && !view.placed.pens.hides_any() {
        return None;
    }
    // A round face seen from the side (mitcad#3615): by its outlines,
    // wherever the click is.
    let round = match c.found.seen {
        Seen::Axis { a, b, radius } if round_face_pick(&c.pick) => Some((a, b, radius)),
        _ => None,
    };
    if round.is_none() && !edge_line_pick(&c.pick) {
        return None;
    }
    let foot = c.found.seen.nearest(q);
    let near = VISIBLE_NEAR / view.placed.map.scale;
    let outlines = round.map(|(a, b, radius)| {
        (
            outline_points(a, b, radius),
            near.max(OUTLINE_NEAR * radius),
        )
    });
    let drawn = match &outlines {
        Some((sides, near)) => sides
            .iter()
            .any(|side| mostly(side, |p| view.on_drawn_within(p, *near))),
        None => drawn_at(foot, near),
    };
    (!drawn).then_some(UndrawnAsk {
        round: round.is_some(),
        foot,
        near,
        outlines,
    })
}

/// How far apart along their line two cut edges' ends may lie and still be
/// joined end to end into one piece of a cut line (mitcad#1361), view mm.
const CUT_JOIN: f64 = 1e-4;

/// Where a section's plane cuts a planar face, as the view draws it: the
/// edges of the cut faces that lie in the face's plane, along one line
/// (mitcad#717: the cut edges are picked as the faces they cut), joined end
/// to end into pieces (mitcad#1361: a face the plane cuts beside a hole is
/// cut in two, and a piece is picked alone).
struct CutLine {
    /// A view point of the line and its unit direction (view): the line's
    /// points are `first + along * t`.
    first: P2,
    along: P2,
    /// The pieces as ranges of `t`, each from its lower to its higher, in
    /// order along the line, with gaps between them.
    pieces: Vec<(f64, f64)>,
    /// The section's plane along the view's eye.
    depth: f64,
}

impl CutLine {
    fn at(&self, t: f64) -> P2 {
        [
            self.first[0] + self.along[0] * t,
            self.first[1] + self.along[1] * t,
        ]
    }

    /// How far along the line a view point lies.
    fn t(&self, p: P2) -> f64 {
        (p[0] - self.first[0]) * self.along[0] + (p[1] - self.first[1]) * self.along[1]
    }

    /// A view point of the cut, in the model: on the section's plane, which
    /// the view looks at square on.
    fn lift(&self, spec: &ViewSpec, p: P2) -> Vec3 {
        mitcad_vec3::add(
            mitcad_vec3::add(
                mitcad_vec3::scale(spec.x_axis, p[0]),
                mitcad_vec3::scale(spec.y_axis(), p[1]),
            ),
            mitcad_vec3::scale(spec.toward_eye, self.depth),
        )
    }

    /// The line from `low` to `high` as the view sees it.
    fn found(&self, spec: &ViewSpec, low: f64, high: f64) -> Found {
        let (a, b) = (self.at(low), self.at(high));
        Found {
            seen: Seen::Line(a, b),
            at: self.lift(spec, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]),
        }
    }

    /// The point `t` along the line as the view sees it.
    fn point(&self, spec: &ViewSpec, t: f64) -> Found {
        let p = self.at(t);
        Found {
            seen: Seen::Point(p),
            at: self.lift(spec, p),
        }
    }

    /// The whole line, from its first piece's start to its last piece's
    /// end across its gaps: a pick of the face alone (`{"body", "face"}`,
    /// mitcad#717).
    fn span(&self, spec: &ViewSpec) -> Option<Found> {
        let low = self.pieces.first()?.0;
        let high = self.pieces.last()?.1;
        Some(self.found(spec, low, high))
    }

    /// How far a view point lies from the line.
    fn off(&self, p: P2) -> f64 {
        ((p[0] - self.first[0]) * self.along[1] - (p[1] - self.first[1]) * self.along[0]).abs()
    }

    /// The piece a view point lies on (within `CUT_JOIN` along the line).
    fn piece_at(&self, p: P2) -> Option<(f64, f64)> {
        let t = self.t(p);
        self.pieces
            .iter()
            .copied()
            .find(|(low, high)| t >= low - CUT_JOIN && t <= high + CUT_JOIN)
    }
}

/// Where a section's plane cuts a planar face as the view draws it
/// ([`CutLine`]). `cuts`: the cut faces of the face's own body as the view
/// shows them (mitcad#718: another body's coplanar cut faces made the line
/// longer). None off a section, for a face parallel to the plane or one it
/// does not cut. One for each plane of a section of more than one leg that
/// cuts it (mitcad#6999), one for all of them where the cut runs on from
/// leg to leg.
fn cut_lines(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &FlatFace,
    placing: &OnLeg<'_>,
) -> Vec<CutLine> {
    let Some(n) = mitcad_vec3::unit(placing.transform.apply_vector(face.normal)) else {
        return Vec::new();
    };
    placing
        .cuts_of_plane(view, n)
        .iter()
        .filter_map(|at| cut_line(view, cuts, face, &placing.transform, at))
        .collect()
}

/// [`cut_lines`]' one of the plane `at`.
fn cut_line(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &FlatFace,
    transform: &Transform,
    at: &CutAt,
) -> Option<CutLine> {
    let cut = &at.plane;
    let spec = &view.placed.spec;
    let n = mitcad_vec3::unit(transform.apply_vector(face.normal))?;
    let o = transform.apply_point(face.origin);
    let direction = mitcad_vec3::cross(n, cut.normal);
    if mitcad_vec3::norm(direction) < 1e-9 {
        return None;
    }
    let along = spec.project(direction);
    let length = (along[0] * along[0] + along[1] * along[1]).sqrt();
    if length < 1e-12 {
        return None;
    }
    let mut line = CutLine {
        first: [0.0, 0.0],
        along: [along[0] / length, along[1] / length],
        pieces: Vec::new(),
        depth: mitcad_vec3::dot(cut.origin, spec.toward_eye),
    };
    let on = |p: P2| mitcad_vec3::dot(sub3(line.lift(spec, p), o), n).abs() <= PLANE_TOLERANCE;
    let mut edges: Vec<(P2, P2)> = Vec::new();
    for lp in cuts.iter().flatten() {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9 && at.holds(a, b) && on(a) && on(b) {
                edges.push((a, b));
            }
        }
    }
    line.first = edges.first()?.0;
    let mut ranges: Vec<(f64, f64)> = edges
        .iter()
        .map(|(a, b)| {
            let (ta, tb) = (line.t(*a), line.t(*b));
            (ta.min(tb), ta.max(tb))
        })
        .collect();
    ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (low, high) in ranges {
        match line.pieces.last_mut() {
            Some(last) if low <= last.1 + CUT_JOIN => last.1 = last.1.max(high),
            _ => line.pieces.push((low, high)),
        }
    }
    Some(line)
}

/// A planar face's plane where an occurrence places it (mitcad#1296): its
/// origin and unit normal, and the images of the face's own axes
/// (`annotate::face_axes`, in its body's coordinates).
struct WorldPlane {
    origin: Vec3,
    normal: Vec3,
    x: Vec3,
    y: Vec3,
}

impl WorldPlane {
    /// The model point of a point in the face's own coordinates.
    fn point(&self, on: [f64; 2]) -> Vec3 {
        mitcad_vec3::add(
            self.origin,
            mitcad_vec3::add(
                mitcad_vec3::scale(self.x, on[0]),
                mitcad_vec3::scale(self.y, on[1]),
            ),
        )
    }

    /// A model point's coordinates along the face's own axes.
    fn coordinates(&self, p: Vec3) -> [f64; 2] {
        let d = sub3(p, self.origin);
        let along = |axis: Vec3| {
            let length = mitcad_vec3::dot(axis, axis);
            if length > 1e-24 {
                mitcad_vec3::dot(d, axis) / length
            } else {
                0.0
            }
        };
        [along(self.x), along(self.y)]
    }
}

fn world_plane(face: &FlatFace, transform: &Transform) -> Option<WorldPlane> {
    let (x, y) = annotate::face_axes(face.normal);
    Some(WorldPlane {
        origin: transform.apply_point(face.origin),
        normal: mitcad_vec3::unit(transform.apply_vector(face.normal))?,
        x: transform.apply_vector(x),
        y: transform.apply_vector(y),
    })
}

/// Points along a face's boundary curve, closely enough to tell a click
/// inside the face from one outside (mitcad#1296): a line's ends, a
/// circle's or an ellipse's points every 7.5 degrees, a B-spline's control
/// polygon.
fn curve3_points(curve: &Curve3) -> Vec<Vec3> {
    match curve {
        Curve3::Point(_) => Vec::new(),
        Curve3::Line { start, end } => vec![*start, *end],
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let (from, to) = if *closed {
                (*start, *start + TAU)
            } else {
                (*start, *end)
            };
            let y_axis = mitcad_vec3::cross(*normal, *x_axis);
            let n = (((to - from).abs() / (TAU / 48.0)).ceil() as usize).max(2);
            (0..=n)
                .map(|i| {
                    let t = from + (to - from) * i as f64 / n as f64;
                    mitcad_vec3::add(
                        *center,
                        mitcad_vec3::add(
                            mitcad_vec3::scale(*x_axis, major * t.cos()),
                            mitcad_vec3::scale(y_axis, minor * t.sin()),
                        ),
                    )
                })
                .collect()
        }
        Curve3::BSpline { poles, .. } => poles.clone(),
        Curve3::Helix { .. } => Vec::new(),
    }
}

/// Whether a view point lies inside an outline of polylines (its loops in
/// any order and direction; a hole's loop takes its area out).
fn inside_outline(q: P2, outline: &[Vec<P2>]) -> bool {
    let mut inside = false;
    for line in outline {
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (a[1] > q[1]) != (b[1] > q[1]) {
                let x = a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > q[0] {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

/// Its name in undo steps: a dimension, a centre mark, a note, ….
/// The `drawing` query's entry of an annotation that is not drawn
/// (mitcad#2620): hidden itself (`hidden`), or on a hidden view. Not laid
/// out, so without a box: the sheet neither draws nor picks it, and it is
/// selected from the Drawings card's rows.
fn hidden_entry(annotation: &ViewAnnotation, view: u32) -> Value {
    let mut entry = serde_json::to_value(annotation).unwrap_or(Value::Null);
    entry["view"] = json!(view);
    entry["broken"] = json!(false);
    entry["hidden"] = json!(annotation.hidden);
    entry["shown"] = json!(false);
    entry["box"] = Value::Null;
    color_rows(&mut entry, Some(annotation.kind));
    entry
}

/// What the Drawing panel's Color and Text Color rows offer (mitcad#5680),
/// in a `drawing` query's entry: `takes_color` and `takes_text_color` of an
/// annotation of `kind`, or of a text, a surface finish symbol or a table
/// on the sheet (None), which take both.
pub(super) fn color_rows(entry: &mut Value, kind: Option<AnnotationType>) {
    entry["takes_color"] = json!(kind.is_none_or(AnnotationType::takes_color));
    entry["takes_text_color"] = json!(kind.is_none_or(AnnotationType::takes_text_color));
}

fn noun(kind: AnnotationType) -> &'static str {
    match kind {
        AnnotationType::CenterMark => "center mark",
        AnnotationType::Centerline => "centerline",
        AnnotationType::Note => "note",
        AnnotationType::Datum => "datum label",
        AnnotationType::Frame => "feature control frame",
        AnnotationType::Finish => "surface finish symbol",
        AnnotationType::HoleTable => "hole table",
        AnnotationType::PartsList => "parts list",
        AnnotationType::Balloon => "balloon",
        AnnotationType::CenterPattern => "center pattern",
        AnnotationType::EdgeExtension => "edge extension",
        AnnotationType::HoleCallout => "hole callout",
        AnnotationType::Weld => "weld symbol",
        AnnotationType::BendTable => "bend table",
        AnnotationType::EdgeBreak => "edge break symbol",
        _ => "dimension",
    }
}

/// A new annotation's words without a format of its own: a diameter of a
/// centre pattern's circle reads as the bolt circle's, `Ø60 B.C.`
/// (mitcad#1693), its `after` editable as any dimension's.
fn default_format(kind: AnnotationType, picks: &[ViewPick]) -> AnnotationFormat {
    match (kind, picks) {
        (AnnotationType::Diameter, [pick])
            if matches!(pick.drawn, Some(Drawn::PatternCircle { .. })) =>
        {
            AnnotationFormat {
                after: "B.C.".to_owned(),
                ..AnnotationFormat::default()
            }
        }
        _ => AnnotationFormat::default(),
    }
}

/// The `type` of a dimension whose picks choose its type (mitcad#1272).
pub(super) const CHOSEN: &str = "dimension";

/// What `add_drawing_annotation` is asked for: an annotation of a type, or
/// a dimension whose picks choose its type ([`CHOSEN`], mitcad#1272).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    Type(AnnotationType),
    Dimension,
}

impl Asked {
    /// The type of a command's `type`; None for an unknown one (and for
    /// a text, a line or an arc, which are no annotation types).
    pub(super) fn of(key: &str) -> Option<Self> {
        if key == CHOSEN {
            return Some(Self::Dimension);
        }
        serde_json::from_value(json!(key)).ok().map(Self::Type)
    }

    /// Its type before its picks choose one: a dimension's checks and
    /// words are a linear one's.
    pub(super) fn kind(self) -> AnnotationType {
        match self {
            Self::Type(kind) => kind,
            Self::Dimension => AnnotationType::Linear,
        }
    }

    /// What a click for it picks: anything for a dimension, a centre
    /// pattern's circle too (mitcad#1693).
    pub(super) fn wants(self) -> Want {
        match self {
            Self::Type(kind) => kind.wants(),
            Self::Dimension => Want::Dimension,
        }
    }
}

/// A dimension whose picks chose its type (mitcad#1272): the type, the
/// picks it keeps (a straight edge alone: its two ends) with how the view
/// sees them, and the direction a linear one measures along.
struct Chosen {
    kind: AnnotationType,
    picks: Vec<ViewPick>,
    found: Vec<Found>,
    along: Option<Along>,
}

/// Whether a view looks along none of its component's axes and is no
/// section: seen from an angle unless it looks square at a face.
fn angled(spec: &ViewSpec) -> bool {
    spec.section.is_none() && !super::drawings::along_an_axis(spec)
}

/// Why an annotation of this type, along this direction, is not made on a
/// pictorial view (its value would be foreshortened), if it is not.
fn pictorial_refusal(kind: AnnotationType, along: Option<Along>) -> Option<String> {
    let refused = match kind {
        AnnotationType::Linear => along != Some(Along::Aligned),
        AnnotationType::Ordinate | AnnotationType::Angle => true,
        _ => false,
    };
    refused.then(|| {
        "the view looks at the model from an angle: its lengths along x and y, ordinates and \
         angles would be foreshortened; an aligned dimension measures the true length"
            .to_owned()
    })
}

/// A dimension's measured value as the sheet writes it without its own
/// texts: its prefix, value and tolerance, what a `format.replace` takes
/// the place of (mitcad#1292: the panel's Replace Value shows it).
fn measured_text(
    annotation: &ViewAnnotation,
    value: f64,
    units: WordUnits,
    defaults: &DrawingDefaults,
    thread: Option<&str>,
) -> String {
    let format = AnnotationFormat {
        decimals: annotation.format.decimals.or(defaults.decimals),
        prefix: annotation.format.prefix.clone(),
        // Its own Length Display, Fraction Precision and alternate units
        // (mitcad#5022), as the sheet writes them.
        length_display: annotation.format.length_display,
        fraction_precision: annotation.format.fraction_precision,
        alternate_units: defaults.alternate_units(annotation.format.alternate_units),
        ..AnnotationFormat::default()
    };
    let (words, _) = value_text_as(
        annotation.kind.measure_kind(),
        &format,
        annotation.tolerance.as_ref(),
        value,
        units,
        thread,
    );
    words.text
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DrawingAnnotationsOps<K: Kernel> {
    /// A body's named edges, round faces and planar faces, kept by its
    /// shape version.
    fn body_geometry(&self, body: BodyUid) -> Result<Arc<BodyGeometry>, String>;

    /// [`DrawingAnnotationsOps::body_geometry`] of what a view shows of a
    /// body: on a Flat Pattern view the developed solid's (mitcad#2280),
    /// kept by what the blank is made of; its curved faces' silhouettes
    /// are not looked for (the blank has none).
    fn shown_geometry(&self, s: &Shown) -> Result<Arc<BodyGeometry>, String>;

    /// A shape's geometry as [`DrawingAnnotationsOps::body_geometry`]
    /// gives it, kept by `key` (for `body`'s entry `own` of the cache);
    /// its curved faces with `curved`.
    fn geometry_kept(
        &self,
        shape: &K::Shape,
        body: BodyUid,
        own: u128,
        key: u128,
        curved: bool,
    ) -> Result<Arc<BodyGeometry>, String>;

    /// The bodies a view looks square at a planar face of (mitcad#718):
    /// their lengths in that face's plane are true, so a view along a
    /// given direction straight at an inclined face is drawn and
    /// dimensioned as an orthographic one. Only on a view along a given
    /// direction (`along_a_given_direction`) that is no section and along
    /// no axis (mitcad#722: the isometric presets and the corner views
    /// stay pictorial whatever faces they happen to look square at).
    fn square_bodies(
        &self,
        sheet: &DrawingSheet,
        id: u32,
        shown: &[Shown],
        spec: &ViewSpec,
    ) -> Vec<(BodyUid, Vec<OccurrenceUid>)>;

    /// What one body of a view shows there, from its own projection cut
    /// to the detail's circle and beside the breaks (`own_cuts`,
    /// `bodies_seen`). Kept in a bounded cache of its own by the body's
    /// version and placement and the view, apart from the views'
    /// projections (mitcad#722: an assembly's section with a parts list
    /// projected each body again on every draw and pushed the views'
    /// projections out). A failed projection is not kept.
    fn body_in_view(&self, view: &ViewAt<'_>, s: &Shown) -> Result<Arc<BodyInView>, String>;

    /// Whether a view is seen from an angle: neither along an axis of its
    /// component nor square to a face it shows (`square_bodies`), and not
    /// a section.
    fn seen_from_an_angle(
        &self,
        sheet: &DrawingSheet,
        id: u32,
        shown: &[Shown],
        spec: &ViewSpec,
    ) -> bool;

    /// The view `id` of a sheet as drawn, with its bodies; why not, when
    /// it is not drawn.
    fn view_at<'e>(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &'e Evaluated,
        id: u32,
    ) -> Result<ViewAt<'e>, String>;

    /// The picks of a command found on a view: model topology as given,
    /// a sheet point as the pick nearest it; with the view point of the
    /// first one clicked (a leader's arrow goes nearest it).
    fn picks_of(
        &self,
        view: &ViewAt<'_>,
        inputs: &[PickInput],
        want: Want,
    ) -> Result<(Vec<ViewPick>, Option<P2>), ApiError>;

    fn add_drawing_annotation(&mut self, c: AddAnnotationCommand) -> Result<Value, ApiError>;

    fn edit_drawing_annotation(&mut self, c: EditAnnotationCommand) -> Result<Value, ApiError>;

    fn delete_drawing_annotations(
        &mut self,
        drawing: &str,
        one: Option<u32>,
        several: Option<Vec<u32>>,
    ) -> Result<Value, ApiError>;

    /// `drawing_pick`: what a click picks on a view, with what to show of
    /// it on the sheet (`items`, sheet mm), or `"pick": null`.
    fn drawing_pick_json(&self, query: &PickQuery) -> Result<Value, ApiError>;

    /// `drawing_corners` (mitcad#1338): the corners each drawn view of a
    /// sheet shows on its visible lines, the points a click there picks.
    fn drawing_corners_json(&self, query: &CornersQuery) -> Result<Value, ApiError>;

    /// A sheet's annotations worked out for drawing it: each view's (and
    /// its automatic centre marks and retrieved dimensions) and the text
    /// notes. `sketches`: the design's sketch dimensions (what views
    /// retrieve), when the sheet's views retrieve any. `title`: the
    /// design's file title, which the texts' `{title}` and `{name}` show
    /// as the title block does (mitcad#5145).
    fn annotate_sheet(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        units: Units,
        sketches: &[(FeatureUid, SketchDimension)],
        title: Option<&str>,
    ) -> Annotated;

    /// [`DrawingAnnotationsOps::annotate_sheet`] without the sheet's
    /// inspection items (mitcad#6963): what those stand beside, and what an
    /// inspection table on another sheet lists of this one.
    fn annotate_items(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        units: Units,
        sketches: &[(FeatureUid, SketchDimension)],
        title: Option<&str>,
    ) -> Annotated;

    /// Where the dimensions of the sketches that shape the shown bodies
    /// are drawn (mitcad#744): each sketch with the transforms from its
    /// component into the drawing's (`component`), one per occurrence
    /// path. A sketch of the body's own component goes where the body's
    /// placement puts it; one of the drawing's component (a body it made
    /// into another component) where it is.
    fn sketch_placements(
        &self,
        component: ComponentUid,
        shown: &[Shown],
    ) -> Vec<(FeatureUid, Transform)>;

    // Dimension spacing (mitcad#1173, `drawing_spacing.rs`).

    /// The annotation an `add_drawing_annotation` asked for `asked` would
    /// make first (the first of a series; of a dimension whose picks
    /// choose its type, the type they and the placing click choose,
    /// mitcad#1272), not yet placed, and how its view sees its picks.
    fn placing_annotation(
        &self,
        view: &ViewAt<'_>,
        c: &AddAnnotationCommand,
        asked: Asked,
        id: u32,
    ) -> Result<(ViewAnnotation, Vec<Seen>), ApiError>;

    /// An annotation's preview as the sheet will draw it, with its value
    /// when it measures one and its words; None when it would be broken.
    fn placed_layout(
        &self,
        drawing: &Drawing,
        si: usize,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Option<(annotate::Laid, Option<f64>, String)>;

    /// A dimension's value in words as the sheet writes it (mitcad#2669: a
    /// drag of an ASME value drawn past its line's end starts where it is
    /// drawn, `annotate::moved`); None for what measures nothing or is
    /// broken.
    fn value_words(
        &self,
        drawing: &Drawing,
        si: usize,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Option<annotate::ValueText>;

    /// How its view sees an annotation's picks now; why not, when one is
    /// gone.
    fn annotation_seen(
        &self,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Result<Vec<Seen>, String>;

    // The model's items in views (mitcad#1406).

    /// `drawing_model_items`: the Drawing tab's Model Items on views of a
    /// sheet.
    fn drawing_model_items(&mut self, c: ModelItemsCommand) -> Result<Value, ApiError>;

    /// `keep_drawing_model_items`: the model's annotations a view draws,
    /// kept as the drawing's own annotations of the view.
    fn keep_drawing_model_items(&mut self, c: KeepModelItemsCommand) -> Result<Value, ApiError>;

    /// The model edge a click at a sheet point picks on a view, whole
    /// (mitcad#1546: the edge whose line `edit_drawing_line` changes).
    fn edge_pick_at(&self, view: &ViewAt<'_>, at: P2) -> Option<ViewPick>;

    /// The edge whose lines a click at `at` (sheet mm) changes, whatever
    /// its curve (mitcad#6952): as [`Self::edge_pick_at`], but a free-form
    /// edge along the curve the view draws, not on its chord.
    fn line_pick_at(&self, view: &ViewAt<'_>, at: P2) -> Option<ViewPick>;

    /// Whether a pick is a whole edge the view sees as no line, no circle
    /// and no arc (mitcad#6952).
    fn sees_free_form(&self, view: &ViewAt<'_>, pick: &ViewPick) -> bool;

    /// The body a view draws under a sheet point (mitcad#6258): of the edge
    /// a click there picks, else of the cut face there, else of the face
    /// nearest the eye.
    fn body_at(&self, view: &ViewAt<'_>, at: P2) -> Option<Shown>;

    /// The automatic centre mark or centreline a view draws nearest a
    /// sheet point, within `within` sheet mm (mitcad#5933: what
    /// `hide_drawing_center_mark` hides), named as the view keeps it
    /// hidden; None when it draws none there.
    fn automatic_mark_at(&self, view: &ViewAt<'_>, at: P2, within: f64) -> Option<HiddenMark>;
}

impl<K: Kernel> DrawingAnnotationsOps<K> for Document<K> {
    fn body_geometry(&self, body: BodyUid) -> Result<Arc<BodyGeometry>, String> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| format!("the body {body} is gone"))?;
        let mut fp = Fingerprint::new("drawing-body-geometry-v4");
        fp.str(&body.to_string());
        let own = fp.finish();
        fp.u128(self.body_version(body).unwrap_or(0));
        let key = fp.finish();
        self.geometry_kept(shape, body, own, key, true)
    }

    fn shown_geometry(&self, s: &Shown) -> Result<Arc<BodyGeometry>, String> {
        if !s.flat {
            return self.body_geometry(s.body);
        }
        let shape = self.shown_shape(s)?;
        let mut fp = Fingerprint::new("drawing-flat-geometry-v2");
        fp.str(&s.body.to_string());
        let own = fp.finish();
        fp.u128(self.shown_version(s));
        let key = fp.finish();
        self.geometry_kept(&shape, s.body, own, key, false)
    }

    fn geometry_kept(
        &self,
        shape: &K::Shape,
        body: BodyUid,
        own: u128,
        key: u128,
        curved: bool,
    ) -> Result<Arc<BodyGeometry>, String> {
        if let Some(geometry) = self.drawing_cache().geometry(key) {
            return Ok(geometry);
        }
        let mut geometry = BodyGeometry::default();
        // Edges and faces stored as splines that lie on lines, circles,
        // planes and cylinders read as those, as the `edges` and `faces`
        // queries read them (mitcad#3178: a folded sheet's holes, bends and
        // flanges, in a Flat Pattern's blank too, picked for a diameter, a
        // radius or an angle); a genuinely free-form one stays `Other`.
        match self.kernel().edge_geometries(shape) {
            Ok(mut edges) => {
                recognise_listed_edges(self.kernel(), shape, &mut edges);
                for (name, curve) in edges {
                    if let Some(name) = name.and_then(|n| n.parse::<EdgeName>().ok()) {
                        geometry.edges.push((name, curve));
                    }
                }
            }
            Err(KernelError::Unsupported(_)) => {}
            Err(e) => return Err(format!("the edges of {body}: {e}")),
        }
        match self.kernel().face_geometries(shape) {
            Ok(mut faces) => {
                recognise_listed_faces(self.kernel(), shape, &mut faces);
                for (names, surface) in faces {
                    let names: Vec<FaceName> = names
                        .iter()
                        .filter_map(|n| n.parse::<FaceName>().ok())
                        .collect();
                    let Some(face) = names.first().cloned() else {
                        continue;
                    };
                    // The curved faces that are no cylinders, whose
                    // silhouettes are picked (mitcad#1909).
                    if curved
                        && matches!(
                            surface,
                            SurfaceGeometry::Cone { .. }
                                | SurfaceGeometry::Sphere { .. }
                                | SurfaceGeometry::Torus { .. }
                                | SurfaceGeometry::Other { .. }
                        )
                    {
                        geometry.curved.push(CurvedFace {
                            face: face.clone(),
                            names: names.clone(),
                            surface: surface.clone(),
                        });
                    }
                    match surface {
                        SurfaceGeometry::Cylinder {
                            origin,
                            axis,
                            radius,
                        } => {
                            if let Some(axis) = mitcad_vec3::unit(axis) {
                                geometry.cylinders.push(RoundFace {
                                    face,
                                    names,
                                    origin,
                                    axis,
                                    radius,
                                });
                            }
                        }
                        SurfaceGeometry::Plane { origin, normal } => {
                            if let Some(normal) = mitcad_vec3::unit(normal) {
                                geometry.planes.push(FlatFace {
                                    face,
                                    names,
                                    origin,
                                    normal,
                                });
                            }
                        }
                        // A fillet round a turned part (mitcad#1694).
                        SurfaceGeometry::Torus {
                            center,
                            axis,
                            major_radius,
                            minor_radius,
                        } => {
                            if let Some(axis) = mitcad_vec3::unit(axis) {
                                geometry.tori.push(TorusFace {
                                    face,
                                    names,
                                    center,
                                    axis,
                                    major: major_radius,
                                    minor: minor_radius,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Err(KernelError::Unsupported(_)) => {}
            Err(e) => return Err(format!("the faces of {body}: {e}")),
        }
        // How far round faces with curved ends reach (mitcad#4047: a cross
        // hole meeting a round outside or a bore).
        geometry.round_ends = cross_holes::round_end_points(self.kernel(), shape, &geometry);
        // The points along its edges that are no lines and no circles, which
        // a view may see on a circle (mitcad#5409: a bend's edge where a cut
        // wrapped over the bend meets it).
        geometry.curve_points = curved_edges::curve_points(self.kernel(), shape, &geometry);
        let geometry = Arc::new(geometry);
        self.drawing_cache()
            .keep_geometry(own, key, Arc::clone(&geometry));
        Ok(geometry)
    }

    fn square_bodies(
        &self,
        sheet: &DrawingSheet,
        id: u32,
        shown: &[Shown],
        spec: &ViewSpec,
    ) -> Vec<(BodyUid, Vec<OccurrenceUid>)> {
        // A Flat Pattern view looks along its pattern's frame, given or
        // not (mitcad#2280).
        if !angled(spec) || !(sheet.along_a_given_direction(id) || shown.iter().any(|s| s.flat)) {
            return Vec::new();
        }
        shown
            .iter()
            .filter(|s| {
                // A Flat Pattern's blank is seen square on (mitcad#2280).
                s.flat
                    || self.body_geometry(s.body).is_ok_and(|geometry| {
                        geometry.planes.iter().any(|plane| {
                            mitcad_vec3::unit(s.transform.apply_vector(plane.normal)).is_some_and(
                                |n| mitcad_vec3::dot(n, spec.toward_eye).abs() > 1.0 - 1e-9,
                            )
                        })
                    })
            })
            .map(|s| (s.body, s.path.clone()))
            .collect()
    }

    fn body_in_view(&self, view: &ViewAt<'_>, s: &Shown) -> Result<Arc<BodyInView>, String> {
        let placed = view.placed;
        // Alone, left whole where the view leaves it whole (mitcad#3135).
        let mut spec = placed.spec.clone();
        let whole = match view.shown.iter().position(|o| o == s) {
            Some(i) => placed.spec.uncut.contains(&i),
            // One the view alone hides (mitcad#6258), which its Bill of
            // Materials counts.
            None => view.listed.iter().any(|l| l.uncut && l.shown == *s),
        };
        spec.uncut = if whole { vec![0] } else { Vec::new() };
        // A Flat Pattern's blank by what it is made of (mitcad#2280).
        let version = self.shown_version(s);
        let mut fp = Fingerprint::new("drawing-body-in-view-v1");
        fp.u128(super::drawings::view_key(
            "drawing-body-in-view-v1",
            &[(s.body, version, s.transform)],
            &spec,
        ));
        fp.option(view.circle, |fp, (center, radius)| {
            fp.f64(center[0]).f64(center[1]).f64(radius);
        });
        fp.u64(placed.map.breaks.len() as u64);
        for band in &placed.map.breaks {
            fp.u64(band.axis as u64)
                .f64(band.from)
                .f64(band.to)
                .f64(band.gap);
        }
        let key = fp.finish();
        if let Some(own) = self.drawing_cache().body_view(key) {
            return Ok(own);
        }
        let projection = self.project_now(std::slice::from_ref(s), &spec)?;
        let inside = match view.circle {
            Some((center, radius)) => clip::inside_circle(&projection, center, radius),
            None => projection,
        };
        let shown = clip::without_bands(&inside, &placed.map.breaks);
        let own = Arc::new(BodyInView {
            seen: !view_bounds(&shown).is_empty(),
            cuts: shown.cuts,
        });
        self.drawing_cache().keep_body_view(key, Arc::clone(&own));
        Ok(own)
    }

    fn seen_from_an_angle(
        &self,
        sheet: &DrawingSheet,
        id: u32,
        shown: &[Shown],
        spec: &ViewSpec,
    ) -> bool {
        angled(spec) && self.square_bodies(sheet, id, shown, spec).is_empty()
    }

    fn view_at<'e>(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &'e Evaluated,
        id: u32,
    ) -> Result<ViewAt<'e>, String> {
        if let Some(error) = evaluated.errors.get(&id) {
            return Err(format!("view {id} is not drawn: {error}"));
        }
        let index = *evaluated
            .index_of
            .get(&id)
            .ok_or_else(|| format!("there is no view {id} on the sheet"))?;
        let shown: Vec<Shown> = evaluated
            .view_shown
            .get(&id)
            .map(|own| own.iter().map(|i| evaluated.shown[*i].clone()).collect())
            .unwrap_or_default();
        let circle = match drawing.sheets[si].view(id).map(|v| &v.kind) {
            Some(ViewKind::Detail { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        };
        let placed = &evaluated.views[index];
        let sheet = &drawing.sheets[si];
        // What it alone hides (mitcad#6258) changes nothing of how it looks
        // at the others.
        let listed = evaluated.view_listed.get(&id).cloned().unwrap_or_default();
        let hidden: Vec<Shown> = listed
            .iter()
            .filter(|l| l.hidden)
            .map(|l| l.shown.clone())
            .collect();
        let square = if hidden.is_empty() {
            self.square_bodies(sheet, id, &shown, &placed.spec)
        } else {
            let every: Vec<Shown> = shown.iter().chain(&hidden).cloned().collect();
            self.square_bodies(sheet, id, &every, &placed.spec)
        };
        let on_hidden = |a: &ViewAnnotation| {
            a.all_picks().any(|p| {
                hidden
                    .iter()
                    .any(|s| s.body == p.body && s.path.as_slice() == p.path())
            })
        };
        let from_an_angle = angled(&placed.spec);
        let def = sheet.view(id);
        // The annotations that draw centre lines (mitcad#1693: their lines
        // and a centre pattern's circle are picked too).
        let drawn_by: Vec<ViewAnnotation> = def
            .map(|v| {
                v.annotations
                    .iter()
                    .filter(|a| {
                        matches!(
                            a.kind,
                            AnnotationType::CenterMark
                                | AnnotationType::CenterPattern
                                | AnnotationType::Centerline
                                | AnnotationType::EdgeExtension
                        ) && !on_hidden(a)
                    })
                    // Their ends as the sheet draws them (mitcad#3466).
                    .map(|a| a.with_drawing_defaults(&drawing.defaults).into_owned())
                    .collect()
            })
            .unwrap_or_default();
        // A centre pattern draws radial lines through its circles, not
        // their centre marks (mitcad#1693).
        let marked = drawn_by
            .iter()
            .filter(|a| a.kind == AnnotationType::CenterMark)
            .flat_map(|a| a.picks.iter().map(|p| (p.clone(), a.reach)))
            .collect();
        // Its straight lines drawn in it (mitcad#4500), its circles and
        // arcs (mitcad#6705).
        let drawn_in_it = |keep: fn(&SketchItem) -> bool| -> Vec<SketchItem> {
            def.map(|v| v.sketch.iter().filter(|i| keep(i)).cloned().collect())
                .unwrap_or_default()
        };
        let view_lines = drawn_in_it(|i| matches!(i, SketchItem::Line { .. }));
        let view_arcs = drawn_in_it(|i| matches!(i, SketchItem::Arc { .. }));
        Ok(ViewAt {
            center_marks: def.is_some_and(|v| v.center_marks),
            hidden_marks: def.map(|v| v.hidden_marks.clone()).unwrap_or_default(),
            marked,
            drawn_by,
            view_lines,
            view_arcs,
            crossings: false,
            from_edge: None,
            quadrants: false,
            component: drawing.component,
            placed,
            shown,
            listed,
            circle,
            pictorial: from_an_angle && square.is_empty(),
            angled: from_an_angle,
            square,
            subject_depth: match drawing.sheets[si].subject(id) {
                Subject::Occurrence { occurrence } => occurrence.0.len(),
                _ => 0,
            },
            visible_lines: std::cell::OnceCell::new(),
            hidden_lines: std::cell::OnceCell::new(),
            picks: std::cell::OnceCell::new(),
            near_lines: std::cell::RefCell::new(Vec::new()),
            standard: drawing.defaults.standard,
            separator: drawing.defaults.decimal_separator,
            extension_gap: drawing.defaults.extension_gap(),
            mark_tips: std::cell::OnceCell::new(),
            lines_found: drawn_lines::LinesFound::default(),
            legs: Legs::of(&placed.spec),
            whole: Whole::of(&placed.spec),
        })
    }

    fn picks_of(
        &self,
        view: &ViewAt<'_>,
        inputs: &[PickInput],
        want: Want,
    ) -> Result<(Vec<ViewPick>, Option<P2>), ApiError> {
        let mut picks = Vec::with_capacity(inputs.len());
        let mut clicked = None;
        for (i, input) in inputs.iter().enumerate() {
            match input {
                PickInput::Pick(pick) if view.hides(pick) => {
                    return Err(ApiError(
                        "the view hides the body this is on: show the body in the view first"
                            .to_owned(),
                    ));
                }
                PickInput::Pick(pick) => picks.push(legs::with_leg(self, view, pick.clone())),
                PickInput::Drawn(_) => return Err(ApiError(sheet_drawn::NOT_ON_VIEW.to_owned())),
                PickInput::Point(at) => {
                    let found = self.pick_at(view, *at, want).ok_or_else(|| {
                        ApiError(format!(
                            "nothing to pick at [{:.1}, {:.1}] on the view",
                            at[0], at[1]
                        ))
                    })?;
                    if i == 0 {
                        clicked = Some(view.placed.map.view_point(*at));
                    }
                    picks.push(found.pick);
                }
            }
        }
        // A side of a round against a straight edge or a corner is its
        // tangent point there (mitcad#7829).
        let picks = tangent_sides::settled(self, view, picks).map_err(ApiError)?;
        Ok((picks, clicked))
    }

    fn add_drawing_annotation(&mut self, c: AddAnnotationCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let first = old.next_annotation_id();
        // A page of the Notebook (mitcad#8137), as a text note.
        if c.kind == notebook_page::KIND {
            return notebook_page::add(self, &old, &c, first);
        }
        if c.notebook_page.is_some() {
            return Err(ApiError(
                "only an annotation of the type notebook_page shows a page".to_owned(),
            ));
        }
        // A table of the design's parameters (mitcad#8220).
        if c.kind == parameter_table::KIND {
            return parameter_table::add(self, &old, &c, first);
        }
        if c.parameter_table.is_some() {
            return Err(ApiError(
                "only an annotation of the type parameter_table lists parameters".to_owned(),
            ));
        }
        // Lines, arcs and texts drawn outside the model (mitcad#729): a
        // text in a view, a line or an arc on the sheet or in a view.
        // A hatch in a view (mitcad#3323).
        // A rectangle (mitcad#4685): four lines in one step.
        if c.kind == "line"
            || c.kind == "arc"
            || c.kind == "rectangle"
            || c.kind == "hatch"
            || (c.kind == "text" && c.view.is_some())
        {
            return self.add_sketch_item(old, c, first);
        }
        // A dimension, a center mark or a centerline of what is drawn on
        // the sheet (mitcad#5553): no view, its picks drawn there.
        if sheet_drawn::adds_on_sheet(&c) {
            return sheet_drawn::add_drawn_annotation(self, old, &c, first);
        }
        if c.has_drawn_fields() {
            return Err(ApiError(
                "only a line or an arc drawn in a view takes references, and only a hatch an \
                 angle and a spacing"
                    .to_owned(),
            ));
        }
        // A surface finish symbol of the sheet (mitcad#4170) and a custom
        // table (mitcad#5430), as a text note.
        if c.kind == "text" || c.kind == "custom_table" || (c.kind == "finish" && c.view.is_none())
        {
            return self.add_text_note(old, c, first);
        }
        if c.custom_table.is_some() {
            return Err(ApiError(
                "only a custom table takes its rows, columns and cells".to_owned(),
            ));
        }
        let asked = Asked::of(&c.kind).ok_or_else(|| {
            ApiError(format!(
                "unknown annotation type {}: {}, {CHOSEN}, text, line, arc or hatch",
                c.kind,
                AnnotationType::ALL.map(AnnotationType::key).join(", ")
            ))
        })?;
        let kind = asked.kind();
        if !c.points.is_empty() || c.has_pen() {
            return Err(ApiError(format!(
                "a {} is drawn from its picks: it takes no points or pen",
                noun(kind)
            )));
        }
        let view_id = c
            .view
            .ok_or_else(|| ApiError(format!("a {} is on a view", noun(kind))))?;
        if c.table.is_some() && !kind.is_table() {
            return Err(ApiError(format!("a {} has no table settings", noun(kind))));
        }
        if c.balloons && kind != AnnotationType::PartsList {
            return Err(ApiError(format!("a {} places no balloons", noun(kind))));
        }
        let (si, _) = old
            .find_view(view_id)
            .ok_or_else(|| ApiError(format!("{} has no view {view_id}", old.name)))?;
        let evaluated = self.evaluate_views(&old, si);
        let mut view = self
            .view_at(&old, si, &evaluated, view_id)
            .map_err(ApiError)?;
        // A dimension's clicks find where edge extensions' lines cross
        // (mitcad#4117).
        view.crossings = asked.kind().is_dimension();
        let (mut picks, clicked) = self.picks_of(&view, &c.picks, asked.wants())?;
        // A centre pattern of one circle: every circle of its pattern
        // (mitcad#729).
        if kind == AnnotationType::CenterPattern && picks.len() == 1 {
            picks = self.pattern_of(&view, &picks[0]).map_err(ApiError)?;
        }
        // A round face's cut line is the face (mitcad#4047).
        picks = cross_holes::round_cut_picks(self, &view, kind, picks).map_err(ApiError)?;
        let mut found: Vec<Found> = picks
            .iter()
            .map(|p| self.resolve_found(&view, p))
            .collect::<Result<_, _>>()
            .map_err(ApiError)?;
        // A dimension whose picks choose its type (mitcad#1272); a series
        // is of linear ones.
        let (kind, given) = match asked {
            Asked::Dimension if c.series.is_none() => {
                let chosen = self
                    .chosen_dimension(&view, picks, found, c.at)
                    .map_err(ApiError)?;
                picks = chosen.picks;
                found = chosen.found;
                (chosen.kind, c.along.or(chosen.along))
            }
            _ => (kind, c.along),
        };
        // Where the first pick was clicked, sent with the model's picks
        // (mitcad#4109): a round face seen from the side keeps the outline
        // clicked, not always the same one of its two. Only there: on a
        // straight edge or a circle the arrow stays where it was (the
        // edge's middle, the circle's first point).
        let clicked = clicked.or_else(|| {
            c.picked_at
                .filter(|_| {
                    matches!(
                        found.first(),
                        Some(Found {
                            seen: Seen::Axis { .. },
                            ..
                        })
                    )
                })
                .map(|at| view.placed.map.view_point(at))
        });
        // Measured on these picks below, not through `measured`
        // (mitcad#3178).
        angle_on_straight_edges(self, &view, kind, &picks).map_err(ApiError)?;
        view_arcs::sized(&view, kind, &picks).map_err(ApiError)?;
        let frame = view.frame();
        let mut template = ViewAnnotation::new(first, kind, Vec::new());
        template.height = c.height;
        template.format = c
            .format
            .clone()
            .unwrap_or_else(|| default_format(kind, &picks));
        template.tolerance = c.tolerance.clone();
        template.text = c.text.clone();
        // A note's style (mitcad#5430); its check refuses one elsewhere.
        template.style = c.style.unwrap_or_default();
        template.frame = c.frame.clone();
        template.terminator = c.terminator;
        // One end hidden (mitcad#5481); its check refuses it where its kind
        // takes none.
        template.hide_end = c.hide_end;
        // The line of the circle its holes lie on (mitcad#6706); its check
        // refuses one on another type.
        template.pitch_circle = c.pitch_circle;
        template.angular_spacing = c.angular_spacing;
        // An outline around its value (mitcad#7749); its check refuses one
        // on what is no dimension.
        template.inspection_outline = c.inspection_outline;
        // Its color, or the drawing's New Dimension Color (mitcad#6704).
        template.color = c.color_of(kind, &old.defaults);
        // A new hole callout keeps its text from its hole's centre
        // (mitcad#2212).
        template.text_from_center = kind == AnnotationType::HoleCallout;
        template.finish = match kind {
            AnnotationType::Finish => Some(c.finish.clone().unwrap_or_default()),
            _ => c.finish.clone(),
        };
        // A weld symbol: a fillet on the arrow side unless given
        // (mitcad#2350); its check refuses welds on another type.
        template.weld = match kind {
            AnnotationType::Weld => Some(
                c.weld
                    .clone()
                    .unwrap_or_else(|| WeldSymbol::arrow(WeldSide::new(WeldKind::Fillet))),
            ),
            _ => c.weld.clone(),
        };
        // An edge break symbol: an undercut's sign alone unless given
        // (mitcad#3793); its check refuses one on another type.
        template.edge_break = match kind {
            AnnotationType::EdgeBreak => Some(
                c.edge_break
                    .clone()
                    .unwrap_or_else(|| EdgeBreak::sign_only(EdgeDeviation::Undercut)),
            ),
            _ => c.edge_break.clone(),
        };
        template.at = clicked.filter(|_| {
            matches!(
                kind,
                AnnotationType::Note
                    | AnnotationType::Datum
                    | AnnotationType::Frame
                    | AnnotationType::Finish
                    | AnnotationType::Balloon
                    | AnnotationType::HoleCallout
                    | AnnotationType::Weld
                    | AnnotationType::EdgeBreak
            )
        });
        // A table: its place on the sheet and its settings.
        match (kind.is_table(), &c.table) {
            (true, edit) => {
                let at = c.at.ok_or_else(|| {
                    ApiError(format!(
                        "a {} needs its place on the sheet, `at`",
                        noun(kind)
                    ))
                })?;
                if kind == AnnotationType::HoleTable && view.pictorial {
                    return Err(ApiError(
                        "a hole table lists the holes its view sees end on: this view looks \
                         at the model from an angle"
                            .to_owned(),
                    ));
                }
                // The bends of a Flat Pattern (mitcad#3124).
                if kind == AnnotationType::BendTable && !view.shown.iter().any(|s| s.flat) {
                    return Err(ApiError(
                        "a bend table lists the bends of a Flat Pattern: this view shows no \
                         Flat Pattern; pick a view of a sheet's Flat Pattern"
                            .to_owned(),
                    ));
                }
                // The format its sheet's template keeps for its kind
                // (mitcad#5676), its rows from its own view; the settings
                // and the letters' height given override it.
                let format = old.sheets[si]
                    .template
                    .as_ref()
                    .and_then(|t| t.table_formats.get(kind));
                let mut settings = match format {
                    Some(format) => {
                        if c.height.is_none() {
                            template.height = format.height;
                        }
                        format.placed(at)
                    }
                    None => TableSettings::at(at),
                };
                if format.is_some() {
                    let scale = old.defaults.text(template.height) / DIMENSION_TEXT;
                    check_fit(&settings, scale).map_err(|e| {
                        ApiError(format!(
                            "the sheet template's format for a {} does not fit its text: {e}",
                            noun(kind)
                        ))
                    })?;
                }
                if let Some(edit) = edit {
                    edit.apply(&mut settings);
                    // Its widths and row height fit its text (mitcad#4704).
                    if edit.sizes() {
                        let scale = old.defaults.text(template.height) / DIMENSION_TEXT;
                        check_fit(&settings, scale).map_err(ApiError)?;
                    }
                }
                template.table = Some(settings);
            }
            (false, Some(_)) => {
                return Err(ApiError(format!("a {} has no table settings", noun(kind))));
            }
            (false, None) => {}
        }
        if kind == AnnotationType::Datum {
            let letter = match &c.letter {
                Some(letter) => letter.trim().to_owned(),
                // One helper for the model's letters and the drawings'.
                None => self.next_datum_letter().map_err(ApiError)?,
            };
            if let Some(why) = self.datum_taken(&letter, old.uid) {
                return Err(ApiError(why));
            }
            template.letter = Some(letter);
        } else {
            template.letter = c.letter.clone();
        }
        // One annotation of the picks, or a series of linear ones.
        let sets: Vec<Vec<usize>> = match c.series {
            None => vec![(0..picks.len()).collect()],
            Some(_) if kind != AnnotationType::Linear => {
                return Err(ApiError(
                    "a baseline or chain is of linear dimensions".to_owned(),
                ));
            }
            Some(_) if picks.len() < 2 => {
                return Err(ApiError(
                    "a baseline or chain takes two picks at least".to_owned(),
                ));
            }
            Some(Series::Baseline) => (1..picks.len()).map(|i| vec![0, i]).collect(),
            Some(Series::Chain) => (1..picks.len()).map(|i| vec![i - 1, i]).collect(),
        };
        // On a pictorial view, aligned unless given: its picks' true
        // distance.
        let along = along_of(kind, given, &view, &picks, &found);
        if view.pictorial_for(&picks)
            && let Some(why) = pictorial_refusal(kind, along)
        {
            return Err(ApiError(why));
        }
        // Parallel to Edge or Perpendicular to Edge (mitcad#5429): its
        // reference edge, a straight edge of the same view.
        let reference = c
            .reference
            .as_ref()
            .map(|input| reference_pick(self, &view, input))
            .transpose()?;
        let mut added: Vec<ViewAnnotation> = Vec::new();
        // Snap to Grid (mitcad#4276): a linear dimension's line and text
        // on its view's grid, of the drawing's step through the view's
        // place.
        let grid = c
            .on_grid
            .then(|| old.defaults.snapping_grid())
            .flatten()
            .filter(|_| kind == AnnotationType::Linear)
            .map(|step| {
                let origin = old.find_view(view_id).map_or([0.0, 0.0], |(_, v)| v.place);
                (step, origin)
            });
        // Its text kept in the middle, its line's middle on the grid
        // (mitcad#7441).
        let centers = old.defaults.center_dimension_text;
        // A series' first line on the sheet (across it) and the side away
        // from its picks: the others stacked beyond it or in a row with it.
        let mut base: Option<(f64, f64)> = None;
        for (k, set) in sets.iter().enumerate() {
            let mut annotation = template.clone();
            annotation.id = first + k as u32;
            annotation.picks = set.iter().map(|i| picks[*i].clone()).collect();
            annotation.along = along;
            annotation.reference = reference.as_ref().map(|(pick, _)| pick.clone());
            // An angle's sector as given (mitcad#4500).
            annotation.reverse_a = c.reverse_a.unwrap_or(false);
            annotation.reverse_b = c.reverse_b.unwrap_or(false);
            if (c.reverse_a.is_some() || c.reverse_b.is_some()) && kind != AnnotationType::Angle {
                return Err(ApiError(SECTOR_OF_ANGLE.to_owned()));
            }
            // Its picks and fields first: what follows takes them as they
            // are.
            annotation.check().map_err(ApiError)?;
            let points = view.true_distance(kind, along, &annotation.picks);
            // Two rounds' near and far sides along its direction
            // (mitcad#7829).
            let own: Vec<Found> = set.iter().map(|i| found[*i]).collect();
            let own: Vec<Seen> = tangent_sides::bound(self, &view, &annotation, own)
                .map_err(ApiError)?
                .iter()
                .map(|f| shown_seen(points, f))
                .collect();
            // Its reference edge after its picks (mitcad#5429).
            let own = annotate::seen_with_reference(own, reference.as_ref().map(|(_, seen)| *seen));
            // A radius of a circle seen end on has one end only
            // (mitcad#5481).
            if annotation.hide_end.is_some()
                && kind == AnnotationType::Radius
                && own.first().is_some_and(radius_end_on)
            {
                return Err(ApiError(HIDE_END_TAKEN.to_owned()));
            }
            // Its place: through `at`, or after the first of a series.
            if k == 0
                && let Some(at) = c.at
            {
                let at = match grid {
                    Some((step, origin)) if centers => {
                        grid::place_centered(&annotation, &own, &frame, at, origin, step)
                    }
                    Some((step, origin)) => grid::on_grid(at, origin, step),
                    None => at,
                };
                // An angle measures the sector its placing click is in
                // (mitcad#4500), unless its rays' ways are given.
                if c.reverse_a.is_none() && c.reverse_b.is_none() {
                    annotate::place_sector(&mut annotation, &own, &frame, at);
                }
                annotate::placed_at(&mut annotation, &own, &frame, at);
            }
            // A datum's or a frame's tip kept as its place along its edge
            // (mitcad#1295).
            annotate::keep_tip_along(&mut annotation, &own);
            // A finish symbol stands square to its pick, away from the
            // material, unless it is given a rotation or a side
            // (mitcad#4170).
            if kind == AnnotationType::Finish
                && annotation
                    .finish
                    .as_ref()
                    .is_some_and(|f| f.rotation.is_none() && f.stand.is_none())
            {
                let stand = finish_stand(self, &view, &annotation);
                if let Some(finish) = annotation.finish.as_mut() {
                    finish.stand = stand;
                }
            }
            if c.series.is_some() {
                match base {
                    None => {
                        // The first one's line, as it is drawn.
                        if let Some((position, offset)) =
                            annotate::line_position(&annotation, &own, &frame)
                        {
                            annotation.line_offset = Some(offset);
                            base = Some((position, if offset < 0.0 { -1.0 } else { 1.0 }));
                        }
                    }
                    Some((position, away)) => {
                        let step = match c.series {
                            Some(Series::Baseline) => BASELINE_STEP * k as f64,
                            _ => 0.0,
                        };
                        if let Some(offset) =
                            annotate::offset_for(&annotation, &own, &frame, position + away * step)
                        {
                            annotation.line_offset = Some(offset);
                        }
                    }
                }
            }
            annotate::measure(&annotation, &own).map_err(ApiError)?;
            // Its text on its view's grid nearest its middle (mitcad#4276),
            // from where its words are drawn.
            if let Some((step, origin)) = grid.filter(|_| !centers) {
                let words = self.value_words(&old, si, &view, &annotation);
                let lettered = view.frame_with(old.defaults.text(annotation.height));
                grid::linear_text(
                    &mut annotation,
                    &own,
                    &lettered,
                    words.as_ref(),
                    origin,
                    step,
                );
            }
            // A hole callout writes its hole (mitcad#2054): refused when its
            // pick gives no hole or circle.
            if kind == AnnotationType::HoleCallout {
                let units = sheet_units(self, &old, si).map_err(ApiError)?;
                hole_words_of(self, &annotation.picks[0], units).map_err(ApiError)?;
            }
            // Drawn from its picks alone: refused when they cannot draw it
            // (mitcad#729: parallel edges meet nowhere).
            if matches!(
                kind,
                AnnotationType::CenterPattern | AnnotationType::EdgeExtension
            ) {
                annotate::lay_out(&annotation, &own, &frame, None, &[]).map_err(ApiError)?;
            }
            annotation.check().map_err(ApiError)?;
            added.push(annotation);
        }
        // A parts list's balloons (mitcad#725), in the same undo step.
        let balloons = if c.balloons {
            let levels = template
                .table
                .as_ref()
                .map(|t| t.levels)
                .unwrap_or_default();
            self.balloons_for(&view, levels, first + added.len() as u32)
        } else {
            Vec::new()
        };
        let ids: Vec<u32> = added.iter().map(|a| a.id).collect();
        let balloon_ids: Vec<u32> = balloons.iter().map(|a| a.id).collect();
        let mut changed = old.clone();
        let i = changed.sheets[si].view_index(view_id).expect("found above");
        changed.sheets[si].views[i].annotations.extend(added);
        changed.sheets[si].views[i].annotations.extend(balloons);
        let label = match ids.as_slice() {
            [id] if balloon_ids.is_empty() => format!("Add {} {id} to {}", noun(kind), old.name),
            [id] => format!(
                "Add {} {id} and {} balloons to {}",
                noun(kind),
                balloon_ids.len(),
                old.name
            ),
            _ => format!("Add {} dimensions to {}", ids.len(), old.name),
        };
        self.set_drawing(old.uid, label, changed)?;
        Ok(
            json!({"drawing": old.uid, "annotation": ids[0], "annotations": ids,
                  "balloons": balloon_ids}),
        )
    }

    fn edit_drawing_annotation(&mut self, c: EditAnnotationCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let id = c.annotation;
        // A page's fields, and what a page on the sheet does not take
        // (mitcad#8137).
        if let Some(why) = notebook_page::refused(&old, &c) {
            return Err(ApiError(why.to_owned()));
        }
        // A dimension's new type and another view go with the picks it is
        // re-attached to (mitcad#5246).
        if (c.kind.is_some() || c.view.is_some()) && c.picks.is_none() {
            return Err(ApiError(
                "a new type or another view is given with the picks it is re-attached to"
                    .to_owned(),
            ));
        }
        // A table of the design's parameters (mitcad#8220).
        if let Some(si) = old.find_parameter_table(id) {
            return parameter_table::edit(self, &old, &c, si);
        }
        if c.parameter_table.is_some() {
            return Err(ApiError(
                "only a parameter table takes other rows of the design's parameters".to_owned(),
            ));
        }
        // An inspection balloon, a fiducial or an inspection table
        // (mitcad#6963).
        if let Some((si, kind)) = old.find_inspection(id) {
            return inspection::edit(self, &old, &c, si, kind);
        }
        if c.inspection.is_some() {
            return Err(ApiError(
                "only an inspection balloon or an inspection table takes typed cells, own columns \
                 or a sign-off row"
                    .to_owned(),
            ));
        }
        // An annotation of what is drawn on the sheet (mitcad#5553).
        if let Some(si) = old.find_drawn_annotation(id) {
            return sheet_drawn::edit_drawn_annotation(self, old, &c, si);
        }
        // A parts list's missing balloons, added once (mitcad#3646).
        if c.add_missing_balloons {
            if !c.only_fill() {
                return Err(ApiError(
                    "add_missing_balloons is given alone: nothing else changes with it".to_owned(),
                ));
            }
            return match old.find_annotation(id) {
                Some((si, Some(view_id))) => self.add_missing_balloons(old, si, view_id, id),
                Some(_) => Err(ApiError(
                    "only a parts list adds its missing balloons".to_owned(),
                )),
                None => Err(ApiError(format!("{} has no annotation {id}", old.name))),
            };
        }
        // A line, an arc or a text drawn outside the model (mitcad#729).
        if let Some((si, view)) = old.find_sketch(id) {
            if c.custom_table_edit.is_some() {
                return Err(ApiError(NOT_A_CUSTOM_TABLE.to_owned()));
            }
            // Its pattern is one of its four, and its ends are its points
            // (mitcad#3466: Auto and a reach are a center line's).
            if c.pattern == Some(None) || c.reach.is_some() {
                return Err(ApiError(
                    "a line's or an arc's pattern is one of its own, and its ends are its points"
                        .to_owned(),
                ));
            }
            if c.hidden.is_some() {
                return Err(ApiError(
                    "only an annotation on a view is hidden or shown again".to_owned(),
                ));
            }
            // A line, an arc, a hatch or a text drawn in a view keeps the
            // sheet's ink (mitcad#5680).
            if c.sets_color() {
                return Err(ApiError(COLOR_TAKEN.to_owned()));
            }
            if c.arrows.is_some() {
                return Err(ApiError(
                    "only a linear, a diameter or an angle dimension has its arrows inside or \
                     outside by choice"
                        .to_owned(),
                ));
            }
            if c.hide_end.is_some() {
                return Err(ApiError(HIDE_END_TAKEN.to_owned()));
            }
            if c.sets_hole_circle() {
                return Err(ApiError(HOLE_CIRCLE_TAKEN.to_owned()));
            }
            if c.inspection_outline.is_some() {
                return Err(ApiError(OUTLINE_TAKEN.to_owned()));
            }
            if c.sets_note_box() {
                return Err(ApiError(annotate::NOTE_BOX_TAKEN.to_owned()));
            }
            if c.sets_sector() {
                return Err(ApiError(SECTOR_OF_ANGLE.to_owned()));
            }
            if c.kind.is_some() || c.view.is_some() {
                return Err(ApiError(REATTACHED_ON_VIEW.to_owned()));
            }
            // A drawn rectangle's corners (mitcad#5357): its four sides.
            if let Some(corners) = c.rectangle {
                return self.edit_sketch_rectangle(old, &c, corners, si, view);
            }
            return self.edit_sketch_item(old, &c, si, view);
        }
        let (si, view_id) = old
            .find_annotation(id)
            .ok_or_else(|| ApiError(format!("{} has no annotation {id}", old.name)))?;
        if c.rectangle.is_some() {
            return Err(ApiError(NOT_A_RECTANGLE.to_owned()));
        }
        if view_id.is_some() && c.custom_table_edit.is_some() {
            return Err(ApiError(NOT_A_CUSTOM_TABLE.to_owned()));
        }
        if c.has_drawn_fields() {
            return Err(ApiError(
                "only a line or an arc drawn in a view takes references, and only a hatch an \
                 angle and a spacing"
                    .to_owned(),
            ));
        }
        // Hidden or shown again, or its color set (mitcad#2620,
        // mitcad#3188), nothing else: its view is not worked out, so that
        // one that cannot be drawn hides and takes a color too.
        if let Some(view_id) = view_id
            && c.only_appearance()
        {
            let mut changed = old.clone();
            let annotation = changed.sheets[si]
                .views
                .iter_mut()
                .filter(|v| v.id == view_id)
                .flat_map(|v| v.annotations.iter_mut())
                .find(|a| a.id == id)
                .expect("found above");
            if let Some(color) = c.color {
                annotation.color = color;
            }
            if let Some(text_color) = c.text_color {
                annotation.text_color = text_color;
            }
            // Its check refuses a text color on what writes no text.
            if c.sets_color() {
                annotation.check().map_err(ApiError)?;
            }
            if let Some(hidden) = c.hidden {
                annotation.hidden = hidden;
            }
            let label = match c.hidden {
                Some(hidden) => {
                    let verb = if hidden { "Hide" } else { "Show" };
                    format!("{verb} {} {id} of {}", noun(annotation.kind), old.name)
                }
                None => format!("Color {} {id} of {}", noun(annotation.kind), old.name),
            };
            self.set_drawing(old.uid, label, changed)?;
            return Ok(json!({"drawing": old.uid, "annotation": id}));
        }
        // A center mark's or a centerline's pattern (mitcad#3466), not its
        // width or points.
        let takes_reach = view_id
            .and_then(|v| old.sheets[si].view(v))
            .and_then(|v| v.annotations.iter().find(|a| a.id == id))
            .is_some_and(ViewAnnotation::takes_reach);
        if c.points.is_some()
            || c.pen.is_some()
            || c.width.is_some()
            || (c.pattern.is_some() && !takes_reach)
        {
            return Err(ApiError(format!(
                "annotation {id} is drawn from its picks: it has no points or pen"
            )));
        }
        if c.reach.is_some() && !takes_reach {
            return Err(ApiError(
                "only a center mark or a centerline has ends of its own".to_owned(),
            ));
        }
        let mut changed = old.clone();
        let only_moved = c.picks.is_none()
            && c.reach.is_none()
            && c.pattern.is_none()
            && c.along.is_none()
            && c.reference.is_none()
            && c.format.is_none()
            && c.tolerance.is_none()
            && c.text.is_none()
            && c.letter.is_none()
            && c.frame.is_none()
            && c.finish.is_none()
            && c.weld.is_none()
            && c.height.is_none()
            // A table's drag dropped on a dock is a move (mitcad#5473).
            && c.table.as_ref().is_none_or(TableEdit::only_docks)
            && c.terminator.is_none()
            && c.hidden.is_none()
            && !c.sets_color()
            && c.edge_break.is_none()
            && c.arrows.is_none()
            && c.hide_end.is_none()
            && !c.sets_hole_circle()
            && c.inspection_outline.is_none()
            && !c.sets_note_box()
            && !c.sets_sector()
            && c.style.is_none()
            && c.custom_table_edit.is_none()
            && c.notebook_page.is_none()
            && !c.center_text;
        let Some(view_id) = view_id else {
            // A note, a symbol or a table on the sheet (mitcad#8119,
            // mitcad#7441).
            if c.sets_note_box() {
                return Err(ApiError(annotate::NOTE_BOX_TAKEN.to_owned()));
            }
            if c.center_text {
                return Err(ApiError(CENTER_TEXT_OF_LINEAR.to_owned()));
            }
            // A text note, or a surface finish symbol of the sheet
            // (mitcad#4170), or a custom table (mitcad#5430).
            let note = changed.sheets[si]
                .notes
                .iter_mut()
                .find(|n| n.id == id)
                .expect("found above");
            let mut table_verb: Option<String> = None;
            if let Some(edit) = &c.notebook_page {
                notebook_page::edit(self, note, edit)?;
            }
            if let Some(table) = &mut note.table {
                if c.text.is_some() || c.finish.is_some() || c.style.is_some() {
                    return Err(ApiError(
                        "a table has its cells' texts and styles, no text or style of its own"
                            .to_owned(),
                    ));
                }
                if let Some(edit) = &c.custom_table_edit {
                    table_verb = Some(edit.apply(table).map_err(ApiError)?);
                }
            } else if c.custom_table_edit.is_some() {
                return Err(ApiError(NOT_A_CUSTOM_TABLE.to_owned()));
            }
            // A text note's style as a whole (mitcad#5430); its check
            // refuses one on a surface finish symbol.
            if let Some(style) = c.style {
                note.style = style.unwrap_or_default();
            }
            if note.finish.is_some() {
                if c.text.is_some() {
                    return Err(ApiError(
                        "a surface finish symbol has no text of its own: its requirement is \
                         its finish's text"
                            .to_owned(),
                    ));
                }
                if let Some(finish) = &c.finish {
                    note.finish = Some(finish.clone().unwrap_or_default());
                }
            } else if c.finish.is_some() {
                return Err(ApiError(
                    "a text note has a text, a place and a height only".to_owned(),
                ));
            }
            if c.picks.is_some()
                || c.along.is_some()
                || c.reference.is_some()
                || c.format.is_some()
                || c.tolerance.is_some()
                || c.letter.is_some()
                || c.frame.is_some()
                || c.weld.is_some()
                || c.line_offset.is_some()
                || c.text_offset.is_some()
                || c.table.is_some()
                || c.slide.is_some()
                || c.terminator.is_some()
                || c.hidden.is_some()
                || c.edge_break.is_some()
                || c.arrows.is_some()
                || c.hide_end.is_some()
                || c.sets_hole_circle()
                || c.inspection_outline.is_some()
                || c.sets_sector()
            {
                return Err(ApiError(if note.finish.is_some() {
                    "a surface finish symbol on the sheet has its finish, a place, a height and \
                     its colors only"
                        .to_owned()
                } else if note.table.is_some() {
                    "a table on the sheet has its rows, columns and cells, a place, a text \
                     height and its colors only"
                        .to_owned()
                } else if note.notebook_page.is_some() {
                    "a page on the sheet has its page, a frame, a place, a text height, a style \
                     and its colors only"
                        .to_owned()
                } else {
                    "a text note has a text, a place, a height, a style and its colors only"
                        .to_owned()
                }));
            }
            // Its own color and its texts' (mitcad#5680): `null` back to
            // Auto and to Same as Color.
            if let Some(color) = c.color {
                note.color = color;
            }
            if let Some(text_color) = c.text_color {
                note.text_color = text_color;
            }
            if let Some(text) = &c.text {
                note.text.clone_from(text);
            }
            if let Some(at) = c.at {
                note.at = at;
            }
            if let Some(d) = c.shift {
                note.at = [note.at[0] + d[0], note.at[1] + d[1]];
            }
            if let Some(height) = c.height {
                // `null`: the drawing's (mitcad#729).
                note.height = height;
            }
            note.check().map_err(ApiError)?;
            // Its colors alone: colored, as an annotation on a view is
            // (mitcad#5680).
            let verb = if only_moved {
                "Move"
            } else if c.only_appearance() {
                "Color"
            } else {
                "Edit"
            };
            let label = if note.table.is_some() {
                // One step per edit of a custom table (mitcad#5430).
                format!(
                    "{} table {id} of {}",
                    table_verb.as_deref().unwrap_or(verb),
                    old.name
                )
            } else if note.finish.is_some() {
                format!(
                    "{verb} {} {id} of {}",
                    noun(AnnotationType::Finish),
                    old.name
                )
            } else if let Some(placed) = &note.notebook_page {
                let name = notebook_page::name(self, placed);
                format!("{verb} page {name} of {}", old.name)
            } else {
                format!("{verb} note {id} of {}", old.name)
            };
            self.set_drawing(old.uid, label, changed)?;
            return Ok(json!({"drawing": old.uid, "annotation": id}));
        };
        let evaluated = self.evaluate_views(&old, si);
        // Re-attached to another view of its sheet (mitcad#5246): its picks
        // are found on that view, its old ones on its own.
        let target = c.view.filter(|v| *v != view_id);
        if let Some(to) = target
            && old.sheets[si].view(to).is_none()
        {
            return Err(ApiError(
                "an annotation is re-attached to a view of its own sheet: the sheet has no such \
                 view"
                    .to_owned(),
            ));
        }
        let home = match target {
            Some(_) => Some(
                self.view_at(&old, si, &evaluated, view_id)
                    .map_err(ApiError)?,
            ),
            None => None,
        };
        let mut view = self
            .view_at(&old, si, &evaluated, target.unwrap_or(view_id))
            .map_err(ApiError)?;
        let vi = changed.sheets[si].view_index(view_id).expect("found");
        // An unchanged letter is no new claim (mitcad#718: files where a
        // letter is shared refused every edit that named it).
        let current = changed.sheets[si].views[vi]
            .annotations
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.letter.clone());
        if let Some(letter) = &c.letter
            && current.as_deref() != Some(letter.trim())
            && let Some(why) = self.datum_taken(letter.trim(), old.uid)
        {
            return Err(ApiError(why));
        }
        // Moved to the other view's annotations, its id, letter and
        // settings kept (a datum's letter is no new claim): the view's
        // moves, scale and hiding take it along from now on.
        let vi = match target {
            Some(to) => {
                let ti = changed.sheets[si].view_index(to).expect("checked above");
                let own = &mut changed.sheets[si].views[vi].annotations;
                let at = own.iter().position(|a| a.id == id).expect("found above");
                if own[at].kind.is_table() {
                    return Err(ApiError(
                        "a table lists what its own view shows: it stays on its view".to_owned(),
                    ));
                }
                let moved = own.remove(at);
                changed.sheets[si].views[ti].annotations.push(moved);
                ti
            }
            None => vi,
        };
        // Its view's grid while Center Dimension Text keeps its text in the
        // middle (mitcad#7441).
        let centering = old
            .defaults
            .centering_grid()
            .map(|step| (step, changed.sheets[si].views[vi].place));
        let annotation = changed.sheets[si].views[vi]
            .annotations
            .iter_mut()
            .find(|a| a.id == id)
            .expect("found above");
        let mut kind = annotation.kind;
        // A dimension re-attached with a type (mitcad#5246): `dimension`,
        // its picks choose it as a new one's Auto, or the type given.
        let asked = match c.kind.as_deref() {
            None => None,
            Some(key) => {
                if !retypes(kind) {
                    return Err(ApiError(format!(
                        "only a linear, an angle, a radius or a diameter dimension takes \
                         another type when it is re-attached, not a {}",
                        noun(kind)
                    )));
                }
                match Asked::of(key) {
                    Some(Asked::Type(to)) if !retypes(to) => None,
                    other => other,
                }
                .map(Some)
                .ok_or_else(|| {
                    ApiError(format!(
                        "a dimension re-attached is a linear, an angle, a radius or a diameter \
                         dimension, or {CHOSEN} for the one its picks choose, not {key}"
                    ))
                })?
            }
        };
        // A dimension's clicks find where edge extensions' lines cross
        // (mitcad#4117).
        view.crossings = kind.is_dimension();
        // Hidden or shown again with other changes (mitcad#2620).
        if let Some(hidden) = c.hidden {
            annotation.hidden = hidden;
        }
        // Its own color with other changes (mitcad#3188); its check refuses
        // one on what takes none.
        if let Some(color) = c.color {
            annotation.color = color;
        }
        // Its texts' color with other changes (mitcad#5680); its check
        // refuses one on what writes no text.
        if let Some(text_color) = c.text_color {
            annotation.text_color = text_color;
        }
        if let Some(inputs) = &c.picks {
            let wants = asked.map_or_else(|| kind.wants(), Asked::wants);
            let (picks, clicked) = self.picks_of(&view, inputs, wants)?;
            // Re-attached (mitcad#4574): a note's text and a balloon's
            // circle stay where they are on the sheet, found while the old
            // first pick still is (not on a broken one), on its own view
            // when it moves to another (mitcad#5246).
            let own = home.as_ref().unwrap_or(&view);
            let label = matches!(kind, AnnotationType::Note | AnnotationType::Balloon)
                .then(|| {
                    let first = annotation.picks.first()?;
                    let points = own.true_distance(kind, annotation.along, &annotation.picks);
                    let seen = self
                        .resolve_found(own, first)
                        .ok()
                        .map(|f| shown_seen(points, &f))?;
                    annotate::kept_label(annotation, &[seen], &own.frame())
                })
                .flatten();
            // A round face's cut line is the face (mitcad#4047).
            let picks =
                cross_holes::round_cut_picks(self, &view, asked.map_or(kind, Asked::kind), picks)
                    .map_err(ApiError)?;
            match asked {
                Some(asked) => {
                    retyped(self, &view, annotation, asked, picks, c.along)?;
                    kind = annotation.kind;
                }
                None => annotation.picks = picks,
            }
            if target.is_some() || clicked.is_some() {
                // On another view, along its x or y as a new one's, and
                // the arrow at its new pick's point nearest the click
                // there, if any (the old click is the old view's).
                if target.is_some() {
                    annotation.turn = None;
                }
                annotation.at = clicked;
            }
            // The tip along the new picks; the dimension line's and the
            // text's place are kept (mitcad#4574: re-attached, an
            // annotation keeps where it was put).
            annotation.tip_along = None;
            if let Some(label) = label {
                let points = view.true_distance(kind, annotation.along, &annotation.picks);
                if let Some(first) = annotation.picks.first()
                    && let Ok(found) = self.resolve_found(&view, first)
                {
                    let seen = shown_seen(points, &found);
                    annotate::keep_label(annotation, &[seen], &view.frame(), label);
                }
            }
        }
        if let Some(along) = c.along {
            if along != annotation.along.unwrap_or(along) {
                annotation.line_offset = None;
                annotation.text_offset = None;
            }
            // Along the view's x or y as it is now (mitcad#729).
            annotation.turn = None;
            annotation.along = Some(along);
            // Horizontal, Vertical or Aligned drops its reference edge;
            // switched between Parallel to Edge and Perpendicular to Edge
            // it keeps it (mitcad#5429).
            if !along.by_edge() {
                annotation.reference = None;
            }
        }
        // A new reference edge (mitcad#5429), a straight edge of its view.
        if let Some(input) = &c.reference {
            let (pick, _) = reference_pick(self, &view, input)?;
            annotation.reference = Some(pick);
        }
        if let Some(format) = &c.format {
            format.apply(&mut annotation.format);
        }
        if let Some(tolerance) = &c.tolerance {
            annotation.tolerance.clone_from(tolerance);
        }
        if let Some(text) = &c.text {
            annotation.text = Some(text.clone());
        }
        // A note's style as a whole (mitcad#5430); its check refuses one
        // elsewhere.
        if let Some(style) = c.style {
            annotation.style = style.unwrap_or_default();
        }
        c.apply_note_box(annotation);
        // A datum's new letter: the frames referring to its old one follow
        // it, the model's and every drawing's (mitcad#745).
        let mut relettered: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        if let Some(letter) = &c.letter {
            let new = letter.trim().to_owned();
            if kind == AnnotationType::Datum
                && let Some(before) = &current
                && *before != new
            {
                relettered.insert(before.clone(), new.clone());
            }
            annotation.letter = Some(new);
        }
        if let Some(frame) = &c.frame {
            annotation.frame = Some(frame.clone());
        }
        if let Some(finish) = &c.finish {
            annotation.finish = match kind {
                AnnotationType::Finish => Some(finish.clone().unwrap_or_default()),
                _ => finish.clone(),
            };
        }
        if let Some(weld) = &c.weld {
            // Its welds as a whole (mitcad#2350); another type's check
            // refuses them.
            annotation.weld = Some(weld.clone());
        }
        if let Some(edge) = &c.edge_break {
            // Its type of edge and limits as a whole (mitcad#3793); another
            // type's check refuses them.
            annotation.edge_break = Some(edge.clone());
        }
        if let Some(offset) = c.line_offset {
            // An angle's arc keeps a radius, as a drag and a place keep it
            // (mitcad#717).
            annotation.line_offset = match kind {
                AnnotationType::Angle => offset.map(|v| v.max(2.0)),
                _ => offset,
            };
        }
        if let Some(offset) = c.text_offset {
            annotation.text_offset = offset;
            // A hole callout's given from its hole's centre (mitcad#2212).
            annotation.text_from_center |= kind == AnnotationType::HoleCallout;
        }
        // Center Text (mitcad#7441): the middle; its line to the grid
        // below, where its picks are seen.
        if c.center_text {
            if kind != AnnotationType::Linear {
                return Err(ApiError(CENTER_TEXT_OF_LINEAR.to_owned()));
            }
            annotation.text_offset = None;
        }
        let centering = centering.filter(|_| kind == AnnotationType::Linear);
        let on_grid = centering.filter(|_| c.on_grid);
        if let Some(height) = c.height {
            // Its own letters' height; `null`: the drawing's (mitcad#729).
            annotation.height = height;
        }
        if let Some(terminator) = c.terminator {
            // A datum label's (mitcad#1296; the others refuse it in their
            // check); `null`: by its pick.
            annotation.terminator = terminator;
        }
        // A docked table moved, docked anew or set free (mitcad#5473): from
        // where the sheet draws it now, so that it does not jump.
        if kind.is_table()
            && (c.at.is_some()
                || c.shift.is_some()
                || c.table.as_ref().is_some_and(TableEdit::sets_dock))
            && annotation.table.as_ref().is_some_and(|t| t.dock.is_some())
            && let Some(place) = table_dock::drawn_table_place(self, &old, si, &evaluated, id)
            && let Some(table) = annotation.table.as_mut()
        {
            table.place = place;
        }
        if let Some(edit) = &c.table {
            let letters = old.defaults.text(annotation.height) / DIMENSION_TEXT;
            let table = annotation
                .table
                .as_mut()
                .ok_or_else(|| ApiError(format!("a {} has no table settings", noun(kind))))?;
            // Its header row put on the other side (mitcad#5247): its grid's
            // lower left corner stays where the sheet draws it now, so that
            // the table does not jump. One that cannot be drawn keeps its
            // place.
            let side = edit.header_row().filter(|side| *side != table.header_row);
            let edges = side.and_then(|_| drawn_table_edges(self, &old, si, &evaluated, id));
            let titled = table.has_title();
            let header_row = table.header_row;
            edit.apply(table);
            if let (Some(side), Some(edges)) = (side, edges) {
                // The title's room counts as the table is after the edit.
                table.place = place_keeping_corner(&edges, side, table.has_title(), letters);
            } else if titled != table.has_title()
                && header_row == mitcad_model_drawing::tables::HeaderRow::Top
            {
                // Its title cleared or set again (mitcad#5427): its place
                // moves by the title's room, so that its grid stays where
                // it is on the sheet and the table does not jump. With the
                // header row at the bottom `place` is the grid's lower left
                // corner and nothing moves.
                let room = title_room(true, letters);
                table.place[1] += if titled { -room } else { room };
            }
            // A column's width or the rows' height typed: refused where its
            // text and padding at the table's text height would not fit
            // (mitcad#4704); a text height changed later widens them.
            if edit.sizes() {
                let scale = old.defaults.text(annotation.height) / DIMENSION_TEXT;
                check_fit(table, scale).map_err(ApiError)?;
            }
        }
        // A center mark's or a centerline's ends and pattern (mitcad#3466).
        if let Some(reach) = &c.reach {
            match reach {
                Some(edit) => edit.apply(&mut annotation.reach),
                None => annotation.reach = CenterReach::default(),
            }
        }
        if let Some(pattern) = c.pattern {
            annotation.pattern = pattern;
        }
        // Its arrows inside or outside by choice (mitcad#4120); `null`:
        // Auto. Refused where its kind takes no choice.
        if let Some(arrows) = c.arrows {
            if arrows.is_some() && !kind.takes_arrows() {
                return Err(ApiError(
                    "only a linear, a diameter or an angle dimension has its arrows inside or \
                     outside by choice"
                        .to_owned(),
                ));
            }
            annotation.arrows = arrows;
        }
        // One end hidden (mitcad#5481); `null`: both shown again. Its check
        // refuses it on a kind that takes none; a radius seen end on below,
        // where its pick is seen.
        if let Some(hide_end) = c.hide_end {
            annotation.hide_end = hide_end;
        }
        // A hole callout's line of the circle its holes lie on
        // (mitcad#6706); its check refuses one on another type.
        if let Some(on) = c.pitch_circle {
            annotation.pitch_circle = on;
        }
        if let Some(on) = c.angular_spacing {
            annotation.angular_spacing = on;
        }
        // An outline around its value (mitcad#7749); its check refuses one
        // on what is no dimension.
        if let Some(on) = c.inspection_outline {
            annotation.inspection_outline = on;
        }
        // An angle's sector (mitcad#4500): its rays' ways as given, or Flip
        // to Supplementary Angle (with its picks as seen, below).
        if c.sets_sector() {
            if kind != AnnotationType::Angle {
                return Err(ApiError(SECTOR_OF_ANGLE.to_owned()));
            }
            if c.supplementary && (c.reverse_a.is_some() || c.reverse_b.is_some()) {
                return Err(ApiError(
                    "the supplementary angle is flipped from the sector it measures: give \
                     it without the rays' ways"
                        .to_owned(),
                ));
            }
            if let Some(reverse) = c.reverse_a {
                annotation.reverse_a = reverse;
            }
            if let Some(reverse) = c.reverse_b {
                annotation.reverse_b = reverse;
            }
        }
        annotation.check().map_err(ApiError)?;
        // Two rounds' sides (mitcad#7829) along the new direction: refused
        // where it has none (Aligned between concentric circles).
        if c.along.is_some() && tangent_sides::sided(&annotation.picks) {
            tangent_sides::found_of(self, &view, annotation).map_err(ApiError)?;
        }
        // A radius of a circle seen end on has one end only (mitcad#5481).
        if matches!(c.hide_end, Some(Some(_)))
            && kind == AnnotationType::Radius
            && annotation
                .picks
                .first()
                .and_then(|p| self.resolve_found(&view, p).ok())
                .is_some_and(|f| radius_end_on(&f.seen))
        {
            return Err(ApiError(HIDE_END_TAKEN.to_owned()));
        }
        // Its ends as the sheet would draw them: refused where an arm or a
        // line would be shortened past its centre or its other end.
        if c.reach.is_some() {
            let points = view.true_distance(kind, annotation.along, &annotation.picks);
            let seen: Vec<Seen> = annotation
                .picks
                .iter()
                .map(|p| self.resolve_found(&view, p).map(|f| shown_seen(points, &f)))
                .collect::<Result<_, _>>()
                .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?;
            let seen = with_reference(self, &view, annotation, seen)
                .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?;
            let drawn = annotation.with_drawing_defaults(&old.defaults);
            annotate::lay_out(&drawn, &seen, &view.frame(), None, &[]).map_err(ApiError)?;
        }
        if view.pictorial_for(&annotation.picks)
            && let Some(why) = pictorial_refusal(kind, annotation.along)
        {
            return Err(ApiError(why));
        }
        if c.slide.is_some()
            && !matches!(
                kind,
                AnnotationType::Datum
                    | AnnotationType::Frame
                    | AnnotationType::Finish
                    | AnnotationType::Weld
                    | AnnotationType::Note
                    | AnnotationType::Balloon
            )
        {
            return Err(ApiError(format!(
                "a {} has no tip to slide along its edge: a datum label's triangle, a \
                 feature control frame's arrow, a surface finish symbol's tip, a weld \
                 symbol's arrow and a note's or a balloon's arrow slide",
                noun(kind)
            )));
        }
        if kind.is_table() {
            // Moved without a dock of its own: free (mitcad#5473).
            if (c.at.is_some() || c.shift.is_some())
                && !c.table.as_ref().is_some_and(TableEdit::sets_dock)
                && let Some(table) = annotation.table.as_mut()
            {
                table.dock = None;
            }
            // A table is placed on the sheet, whatever its picks.
            if let Some(at) = c.at {
                annotate::placed_at(annotation, &[], &view.frame(), at);
            }
            if let Some(d) = c.shift {
                annotate::moved(annotation, &[], &view.frame(), None, d);
            }
        }
        let mut slide_warning: Option<String> = None;
        if !kind.is_table()
            && (c.at.is_some()
                || c.shift.is_some()
                || c.slide.is_some()
                || c.picks.is_some()
                || c.supplementary
                || (c.center_text && centering.is_some()))
        {
            let points = view.true_distance(kind, annotation.along, &annotation.picks);
            let seen: Vec<Seen> = tangent_sides::found_of(self, &view, annotation)
                .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?
                .iter()
                .map(|f| shown_seen(points, f))
                .collect();
            // Its reference edge after its picks (mitcad#5429).
            let seen = with_reference(self, &view, annotation, seen)
                .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?;
            let frame = view.frame();
            // New picks: the tip's place along the new one (mitcad#1295).
            if c.picks.is_some() {
                annotate::keep_tip_along(annotation, &seen);
            }
            if let Some(at) = c.at {
                let at = match on_grid {
                    Some((step, origin)) => {
                        grid::place_centered(annotation, &seen, &frame, at, origin, step)
                    }
                    None => at,
                };
                annotate::placed_at(annotation, &seen, &frame, at);
            }
            // Flip to Supplementary Angle (mitcad#4500): the sector beside
            // it nearer its value.
            if c.supplementary {
                annotate::flip_supplementary(annotation, &seen, &frame).map_err(ApiError)?;
            }
            if let Some(d) = c.slide {
                let before = annotation.clone();
                // A dot on a face slides over the face's plane (mitcad#1296).
                let on_face = annotation
                    .picks
                    .first()
                    .and_then(|p| self.slid_on_face(&view, p, d));
                match on_face {
                    Some(on) => {
                        // A note's text and a balloon's circle stay where
                        // they are (mitcad#3186).
                        let label = annotate::kept_label(annotation, &seen, &frame);
                        annotation.picks[0].on_face = Some(on);
                        if let Some(label) = label {
                            let moved = self
                                .resolve_found(&view, &annotation.picks[0])
                                .map(|f| shown_seen(points, &f))
                                .map_err(|e| ApiError(format!("annotation {id} is broken: {e}")))?;
                            annotate::keep_label(annotation, &[moved], &frame, label);
                        }
                    }
                    None => annotate::slid(annotation, &seen, &frame, d),
                }
                // A slide that cannot move the tip says so (mitcad#4333):
                // the edit stands, unchanged, with a warning in words.
                if *annotation == before {
                    slide_warning = Some(match seen.first() {
                        Some(Seen::Point(_)) => {
                            "the arrow is on a point and cannot slide".to_owned()
                        }
                        _ => "the arrow cannot slide further along its edge".to_owned(),
                    });
                }
            }
            if let Some(d) = c.shift {
                // A linear, radius or diameter dimension's with its value
                // in its own letters, as the sheet lays it out: an ASME
                // value drawn past its line's end starts its drag where it
                // is (mitcad#2669; a side-on radius's or diameter's too,
                // mitcad#3710).
                let words = matches!(
                    kind,
                    AnnotationType::Linear | AnnotationType::Radius | AnnotationType::Diameter
                )
                .then(|| self.value_words(&old, si, &view, annotation))
                .flatten();
                let lettered = view.frame_with(old.defaults.text(annotation.height));
                // Its text kept in the middle, its line on the grid
                // (mitcad#7441).
                let centered = on_grid.and_then(|(step, origin)| {
                    let words = words.as_ref();
                    grid::move_centered(annotation, &seen, &lettered, words, d, origin, step)
                });
                match &words {
                    _ if centered.is_some() => {}
                    Some(words) => annotate::moved(annotation, &seen, &lettered, Some(words), d),
                    None => annotate::moved(annotation, &seen, &frame, None, d),
                }
            }
            // Re-attached, or Center Text (mitcad#7441): from where its line
            // is now.
            if let Some((step, origin)) = centering
                && (c.center_text
                    || (c.on_grid && c.picks.is_some() && c.at.is_none() && c.shift.is_none()))
            {
                grid::center_text(annotation, &seen, &frame, origin, step);
            }
        }
        // A finish symbol stands square to its new pick, away from the
        // material; so does one an edit leaves neither a rotation nor a
        // side (its Rotation back to Auto, one of an older file edited;
        // mitcad#4170).
        if kind == AnnotationType::Finish
            && let Some(finish) = annotation.finish.as_ref()
            && finish.rotation.is_none()
            && (c.picks.is_some() || (c.finish.is_some() && finish.stand.is_none()))
        {
            let stand = finish_stand(self, &view, annotation);
            if let Some(finish) = annotation.finish.as_mut() {
                finish.stand = stand;
            }
        }
        annotation.check().map_err(ApiError)?;
        let verb = if only_moved && (c.at.is_some() || c.shift.is_some() || c.slide.is_some()) {
            "Move"
        } else {
            "Edit"
        };
        // A datum label moved (its square dragged, its tip slid) is named
        // by its letter (mitcad#1294, mitcad#1295: `Move datum A of
        // Drawing1`).
        let what = match (&annotation.letter, kind, verb) {
            (Some(letter), AnnotationType::Datum, "Move") => format!("datum {letter}"),
            _ => format!("{} {id}", noun(kind)),
        };
        let step = c
            .step
            .clone()
            .unwrap_or_else(|| format!("{verb} {what} of {}", old.name));
        self.set_drawing_relettered(old.uid, step, changed, &relettered)?;
        let mut out = json!({"drawing": old.uid, "annotation": id});
        if let Some(warning) = slide_warning {
            out["warning"] = json!(warning);
        }
        Ok(out)
    }

    fn delete_drawing_annotations(
        &mut self,
        drawing: &str,
        one: Option<u32>,
        several: Option<Vec<u32>>,
    ) -> Result<Value, ApiError> {
        let ids: Vec<u32> = match (one, several) {
            (Some(id), None) => vec![id],
            (None, Some(ids)) if !ids.is_empty() => ids,
            _ => {
                return Err(ApiError(
                    "give the `annotation` to delete, or the `annotations`".to_owned(),
                ));
            }
        };
        let old = self.find_drawing(drawing)?.clone();
        for id in &ids {
            if old.find_annotation(*id).is_none() {
                return Err(ApiError(format!("{} has no annotation {id}", old.name)));
            }
        }
        let mut changed = old.clone();
        // The annotations of what is drawn on the sheet (mitcad#5553) that
        // pick a line or a circle deleted go with it, in the same step.
        let mut ids = ids;
        for sheet in old.sheets.iter() {
            for drawn in &sheet.drawn_annotations {
                if !ids.contains(&drawn.id()) && drawn.drawn.iter().any(|p| ids.contains(&p.item)) {
                    ids.push(drawn.id());
                }
            }
        }
        for sheet in &mut changed.sheets {
            sheet.notes.retain(|n| !ids.contains(&n.id));
            sheet.drawn_annotations.retain(|a| !ids.contains(&a.id()));
            // Inspection items (mitcad#6963).
            let own = &mut sheet.inspection;
            own.balloons.retain(|b| !ids.contains(&b.id));
            own.fiducials.retain(|f| !ids.contains(&f.id));
            own.tables.retain(|t| !ids.contains(&t.id));
            sheet.parameter_tables.retain(|t| !ids.contains(&t.id));
            for view in &mut sheet.views {
                view.annotations.retain(|a| !ids.contains(&a.id));
                view.sketch.retain(|k| !ids.contains(&k.id()));
            }
        }
        // What is drawn on the sheets, from their paper spaces
        // (mitcad#4734).
        for si in 0..changed.sheets.len() {
            changed.remove_sheet_sketch(si, &ids).map_err(ApiError)?;
        }
        // An inspection balloon's fiducials go with it (mitcad#6963).
        ids.extend(changed.drop_lost_fiducials());
        let label = match ids.as_slice() {
            [id] => format!("Delete annotation {id} of {}", old.name),
            _ => format!("Delete {} annotations of {}", ids.len(), old.name),
        };
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "deleted": ids}))
    }

    fn drawing_pick_json(&self, query: &PickQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&query.drawing)?;
        let si = query.sheet;
        if si >= drawing.sheets.len() {
            return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
        }
        let started = std::time::Instant::now();
        // The views' picks worked out ahead (mitcad#4888), each drawn view
        // of the sheet's or the one given; a Cancel stops between views.
        if query.prepare {
            let evaluated = self.evaluate_views(drawing, si);
            let mut prepared = 0;
            for v in drawing.sheets[si]
                .views
                .iter()
                .filter(|v| !v.hidden && query.view.is_none_or(|id| id == v.id))
            {
                if self.monitor().is_some_and(|m| m.is_cancelled()) {
                    break;
                }
                if let Ok(view) = self.view_at(drawing, si, &evaluated, v.id) {
                    self.candidates_and_outlines(&view);
                    prepared += 1;
                }
            }
            if super::drawings::tracing() {
                eprintln!(
                    "drawing-trace: picks of {prepared} views prepared, {:.1} ms",
                    started.elapsed().as_secs_f64() * 1e3
                );
            }
            return Ok(json!({"prepared": prepared}));
        }
        // A click's point, or an annotation's pick on its view
        // (mitcad#4574).
        let at = match (&query.pick, query.at) {
            (None, Some(at)) => at,
            (None, None) => {
                return Err(ApiError(
                    "a drawing pick is asked at a sheet point (at) or of a pick".to_owned(),
                ));
            }
            (Some(_), _) if query.view.is_none() => {
                return Err(ApiError(
                    "a pick is answered on its view: the view is needed".to_owned(),
                ));
            }
            // With `tangent` (mitcad#5674): a round picked first, as its
            // tangent point against the pick after it.
            (Some(_), _) if query.choices => {
                return Err(ApiError(
                    "a pick asked of is answered alone: no list".to_owned(),
                ));
            }
            (Some(_), _) => query.at.unwrap_or_default(),
        };
        let evaluated = self.evaluate_views(drawing, si);
        if super::drawings::tracing() {
            eprintln!(
                "drawing-trace: pick's views worked out in {:.1} ms",
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        // On what is drawn on the sheet (mitcad#5553): `"view": 0`.
        if query.view == Some(0) {
            if query.pick.is_some() || query.tangent.is_some() {
                return Err(ApiError(
                    "what is drawn on the sheet is picked by a click: no pick of a view and no \
                     tangent side"
                        .to_owned(),
                ));
            }
            return Ok(sheet_drawn::drawn_pick_json(
                drawing,
                si,
                &evaluated,
                at,
                (query.kind, query.want),
                &query.except,
            ));
        }
        // The view given, else the smallest drawn one there; a hidden view
        // is not drawn (mitcad#2620).
        let id = match query.view {
            Some(id) => Some(id),
            None => drawing.sheets[si]
                .views
                .iter()
                .filter(|v| !v.hidden)
                .filter_map(|v| {
                    let i = *evaluated.index_of.get(&v.id)?;
                    let b = evaluated.views[i].sheet_box();
                    let inside = !b.is_empty()
                        && (0..2).all(|k| at[k] >= b.min[k] - 2.0 && at[k] <= b.max[k] + 2.0);
                    inside.then_some((b.width() * b.height(), v.id))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id)| id),
        };
        let Some(id) = id else {
            return Ok(json!({"pick": null}));
        };
        // A Break's click (mitcad#4712): a side of a band its parent takes
        // out first.
        let break_snap = query.break_snap.filter(|_| query.want == Some(Want::Snap));
        if let Some(direction) = break_snap
            && let Some(answer) = super::drawing_break_snap::parent_side(
                &drawing.sheets[si],
                id,
                direction,
                at,
                annotate::PICK_REACH,
            )
        {
            return Ok(answer);
        }
        let mut view = self
            .view_at(drawing, si, &evaluated, id)
            .map_err(ApiError)?;
        // No type and no want: the Dimension tool's Auto, which also picks
        // a centre pattern's circle (mitcad#1693).
        let want = query
            .want
            .or_else(|| query.kind.map(AnnotationType::wants))
            .unwrap_or(Want::Dimension);
        // Where an edge extension's lines cross (mitcad#4117): a point for a
        // dimension's clicks (its type's, or none for the Auto).
        view.crossings = query.kind.is_none_or(AnnotationType::is_dimension);
        // The first pick's straight edge (mitcad#4285), as the view sees it.
        let placed = view.placed;
        view.from_edge = query
            .from_edge
            .map(|[a, b]| [placed.map.view_point(a), placed.map.view_point(b)]);
        // A drawn line's, arc's, circle's or rectangle's snap: circles' and
        // arcs' quadrants too (mitcad#4685).
        view.quadrants = query.quadrants && want == Want::Snap;
        let from_view = query.from.map(|f| placed.map.view_point(f));
        // A plain click takes only what the view draws (mitcad#3175); a held
        // press's list may still have what it does not draw there. The
        // right-click menu's choice (mitcad#4285): the round there as its
        // centre or its near or far tangent point, or with that side kept
        // (mitcad#7829: against nothing yet, or another round).
        let against = match query.tangent {
            Some(tangents::Tangent::Near | tangents::Tangent::Far) => {
                tangent_sides::against(self, &view, from_view, query.other.as_ref())
                    .map_err(ApiError)?
            }
            _ => None,
        };
        let found = match (&query.pick, query.tangent) {
            // A round picked first (mitcad#5674): its centre, or its near
            // or far tangent point against `from_edge`, else `from`; none
            // for a pick that is no whole round.
            (Some(pick), Some(side)) => match self.resolve_found(&view, pick) {
                Ok(found) => tangents::stored_tangent_pick(
                    self,
                    &view,
                    Candidate {
                        pick: pick.clone(),
                        found,
                        line: None,
                    },
                    side,
                    against.as_ref(),
                    query.at.map(|at| placed.map.view_point(at)),
                )
                .map_err(ApiError)?,
                Err(_) => None,
            },
            // An annotation's own pick (mitcad#4574), as its view finds it.
            (Some(pick), None) => self.resolve_found(&view, pick).ok().map(|found| Candidate {
                pick: pick.clone(),
                found,
                line: None,
            }),
            (None, Some(_)) if query.choices => {
                return Err(ApiError(
                    "a pick's tangent side is asked of one pick, not of a list".to_owned(),
                ));
            }
            (None, Some(side)) => {
                tangents::tangent_pick(self, &view, at, side, against.as_ref()).map_err(ApiError)?
            }
            // The edge whose line Edit Line and Hide Edge change, where the
            // view draws it (mitcad#6952).
            (None, None) if want == Want::Edge => self.line_at(&view, at),
            (None, None) => self.pick_at_from(&view, at, want, query.from),
        };
        // Where a pick's time goes (mitcad#4888): the sheet's views worked
        // out and the pick found among the view's candidates.
        if super::drawings::tracing() {
            eprintln!(
                "drawing-trace: pick on view {id}: {} after {:.1} ms",
                if found.is_some() { "found" } else { "nothing" },
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        if found.is_none() && !query.choices {
            // A Break's click near nothing: on the view's grid while the
            // drawing's Snap to Grid is on (mitcad#4712).
            if let Some(direction) = break_snap
                && let Some(step) = drawing.defaults.snapping_grid()
                && let Some(answer) = super::drawing_break_snap::grid_side(
                    &drawing.sheets[si],
                    id,
                    direction,
                    at,
                    step,
                )
            {
                return Ok(answer);
            }
            return Ok(json!({"view": id, "pick": null}));
        }
        let map = &view.placed.map;
        let scale = map.scale;
        // The answer for one pick: the click's, and each choice of a held
        // press (mitcad#3190).
        let answer_of = |found: &Candidate| -> Value {
            let seen = found.found.seen;
            // A line's, a circle's or an arc's mark with the pen of the lines
            // it lies on (mitcad#1618): the application draws it as wide.
            let marked = |mut item: Value, along: Seen| {
                if let Some(pen) = marked_pen(view.placed, along) {
                    item["pen"] = json!(pen.name());
                }
                item
            };
            // An edge's lines asked for (mitcad#6952): a free-form edge
            // marked along the curve the view draws.
            let curve = (want == Want::Edge)
                .then(|| free_form_picks::outline(self, &view, &found.pick))
                .flatten();
            let (what, items) = match seen {
                _ if curve.is_some() => {
                    let (pieces, closed) = curve.unwrap_or_default();
                    let items: Vec<Value> = pieces
                        .into_iter()
                        .map(|piece| {
                            let points: Vec<P2> = piece.iter().map(|p| map.at(*p)).collect();
                            let mut item = json!({"polyline": points, "closed": closed});
                            if let Some(pen) = marked_pen_on(view.placed, &EdgeSeen::Along(piece)) {
                                item["pen"] = json!(pen.name());
                            }
                            item
                        })
                        .collect();
                    ("curve", items)
                }
                Seen::Point(p) => ("point", vec![json!({"point": map.at(p)})]),
                Seen::Line(a, b) => (
                    "line",
                    vec![marked(json!({"line": [map.at(a), map.at(b)]}), seen)],
                ),
                Seen::Circle {
                    center,
                    radius,
                    end_on: true,
                    arc,
                    ..
                } => (
                    "circle",
                    vec![
                        marked(
                            match arc {
                                Some((start, end)) => json!({"arc": {"center": map.at(center),
                                "radius": radius * scale, "start": start, "end": end}}),
                                None => json!({"circle": {"center": map.at(center),
                                "radius": radius * scale}}),
                            },
                            seen,
                        ),
                        // Its centre, which a click there picks (mitcad#1272).
                        json!({"point": map.at(center)}),
                    ],
                ),
                Seen::Circle {
                    center,
                    radius,
                    across,
                    arc,
                    ..
                } => {
                    let (low, high) = arc.unwrap_or((-radius, radius));
                    let a = [center[0] + across[0] * low, center[1] + across[1] * low];
                    let b = [center[0] + across[0] * high, center[1] + across[1] * high];
                    (
                        "circle",
                        vec![marked(
                            json!({"line": [map.at(a), map.at(b)]}),
                            Seen::Line(a, b),
                        )],
                    )
                }
                // Seen tilted (mitcad#6148): the outline the view draws.
                Seen::Ellipse(ellipse) => {
                    let points: Vec<P2> = ellipse
                        .outline(MARK_DEFLECTION / scale)
                        .into_iter()
                        .map(|p| map.at(p))
                        .collect();
                    (
                        "circle",
                        vec![marked(
                            json!({"polyline": points, "closed": ellipse.arc.is_none()}),
                            seen,
                        )],
                    )
                }
                Seen::Axis { a, b, radius } => {
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let length = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
                    let n = [-d[1] / length * radius, d[0] / length * radius];
                    let edge = |s: f64| {
                        let from = [a[0] + s * n[0], a[1] + s * n[1]];
                        let to = [b[0] + s * n[0], b[1] + s * n[1]];
                        marked(
                            json!({"line": [map.at(from), map.at(to)]}),
                            Seen::Line(from, to),
                        )
                    };
                    ("axis", vec![edge(1.0), edge(-1.0)])
                }
            };
            // A point on a planar face seen face on (mitcad#1296): the face.
            let what = if found.pick.on_face.is_some() {
                "face"
            } else {
                what
            };
            let mut answer = json!({
                "view": id,
                "pick": found.pick,
                "seen": what,
                "at": map.at(seen.point()),
                "items": items,
            });
            // The near or the far side of a round (mitcad#7829): the round
            // marked without its centre, which is not measured; where it was
            // clicked, until the direction finds its contact point.
            if let Some(tangent) = found.pick.tangent {
                answer["tangent"] = json!(tangent.side.key());
                answer["at"] =
                    json!(map.at(tangent_sides::clicked_point(&view, &found.pick, &seen)));
                if let Some(items) = answer["items"].as_array_mut() {
                    items.retain(|item| item.get("point").is_none());
                }
            }
            // A circle seen edge on, drawn as a straight line (mitcad#5416):
            // the words say so, as a centerline takes it as that line beside
            // a parallel one. One seen tilted, an ellipse, is a circle
            // (mitcad#6139).
            if matches!(seen, Seen::Circle { end_on: false, .. }) && found.pick.face.is_none() {
                answer["edge_on"] = json!(true);
            }
            // What the words name (mitcad#3175): a seam or a point of one, a
            // circle's rim point, and the feature that made a round face
            // its circle, centre, rim point or seam are of ("Center of
            // Hole1").
            if seam(&found.pick) {
                answer["seam"] = json!(true);
            }
            // An edge or a point of one on a hidden or a tangent line the
            // view does not draw (mitcad#3499): only a held press's list
            // offers it, named so.
            if query.pick.is_none()
                && let Some(undrawn) = self.undrawn(&view, found, map.view_point(at))
            {
                answer["undrawn"] = json!(undrawn.key());
            }
            if found.pick.extreme.is_some() && found.pick.outline.is_none() {
                let base = ViewPick {
                    extreme: None,
                    ..found.pick.clone()
                };
                let base = self.resolve_found(&view, &base).ok().map(|f| f.seen);
                let rim = matches!(
                    base,
                    Some(Seen::Circle {
                        end_on: true,
                        arc: None,
                        ..
                    })
                );
                if rim {
                    answer["rim"] = json!(true);
                }
                // The end or the middle of the line drawn for a circle seen
                // edge on or a round face seen from the side (mitcad#7745):
                // a corner in words, as a straight edge's end.
                if let Some(name) = base
                    .as_ref()
                    .and_then(|base| line_ends::point_name(base, seen.point()))
                {
                    answer[name] = json!(true);
                }
            }
            // The near or the far tangent point of a round from the first
            // pick (mitcad#4285).
            if let Some(side) = tangents::tangent_of(self, &view, &found.pick, from_view) {
                answer["tangent"] = json!(side.key());
            }
            // Not of a circle or an arc drawn in the view (mitcad#6705): the
            // edge its pick is on is only what it refers to.
            if !is_view_arc(&found.pick)
                && let Some(feature) = self.round_feature(&view, &found.pick)
            {
                answer["feature"] = json!(feature);
            }
            // For a dimension whose picks choose its type (no type or want
            // asked): whether this pick makes one alone (mitcad#1361), else
            // what a second pick is wanted for.
            if query.want.is_none() && query.kind.is_none() {
                let alone =
                    self.chosen_dimension(&view, vec![found.pick.clone()], vec![found.found], None);
                answer["alone"] = json!(alone.is_ok());
                if let Err(why) = alone {
                    answer["next"] = json!(why);
                }
            }
            // The picked body as the view draws it (mitcad#1691): its visible
            // lines, so that the hover shows which of bodies that touch a
            // corner or an edge is on.
            if query.outline {
                answer["outline"] = body_outline(&view, &found.pick);
            }
            // A centre pattern's circle picked as a circle (mitcad#1693).
            if matches!(found.pick.drawn, Some(Drawn::PatternCircle { .. })) {
                answer["pattern_circle"] = json!(true);
            }
            // A thread's lines picked as the thread (mitcad#4573): its
            // designation, which the words name it by.
            if let Some(thread) = thread_picks::designation_of(self, &view, &found.pick) {
                answer["thread"] = json!(thread);
                // The line across its end (mitcad#5472), named so in words.
                if matches!(found.pick.drawn, Some(Drawn::ThreadEnd { .. })) {
                    answer["thread_end"] = json!(true);
                }
            }
            // Where an edge extension's lines cross (mitcad#4117), named so
            // in words.
            if extension_crossing(&found.pick) {
                answer["extension_crossing"] = json!(true);
            }
            // Where two edges the view draws cross (mitcad#4626): what each
            // is and the second's body, for the words; both edges shown
            // under the point.
            if let Some((words, marks)) = edge_crossings::answer(self, &view, &found.pick) {
                answer["intersection"] = words;
                if let Some(items) = answer["items"].as_array_mut() {
                    for (i, mark) in marks.into_iter().enumerate() {
                        items.insert(i, mark);
                    }
                }
            }
            // The outer end of a centre mark's line or an end of a
            // centreline (mitcad#4289), named so in words: `center_mark` or
            // `centerline` (a centre mark on a round face seen from the
            // side draws one).
            if is_center_end(&found.pick) {
                answer["center_end"] = json!(match found.pick.drawn {
                    Some(Drawn::CenterMark { .. }) => "center_mark",
                    _ => "centerline",
                });
            }
            // A centre picked on its centre mark's line (mitcad#1338), or the
            // line itself picked (mitcad#1693: a centre mark's, a centre
            // pattern's radial line, a centreline): the line shown with it.
            // An edge extension's line or a line drawn in the view
            // (mitcad#4500): `drawn_line`, `edge_extension` or `line`, the
            // line shown thin.
            // An end of a line drawn in the view (mitcad#5003): `line_end`.
            let sheet_line = match found.pick.drawn {
                Some(Drawn::ExtensionLine { .. }) => Some("edge_extension"),
                Some(Drawn::ViewLine { .. }) if is_view_line_end(&found.pick) => Some("line_end"),
                Some(Drawn::ViewLine { .. }) => Some("line"),
                // A circle or an arc drawn in the view (mitcad#6705), its
                // centre or its tangent point.
                _ => view_arcs::word(&view, &found.pick),
            };
            if let Some(kind) = sheet_line {
                answer["drawn_line"] = json!(kind);
            }
            // Marked along itself, thin, as a line drawn in the view.
            if is_view_arc(&found.pick) && whole(&found.pick.without_side()) {
                answer["items"][0]["pen"] = json!(Pen::Thin.name());
            }
            if let Some([a, b]) = found.line {
                if sheet_line.is_none() {
                    answer["center_line"] = json!(true);
                }
                if let Some(items) = answer["items"].as_array_mut() {
                    // A centre mark's lines are narrow (chain or thin, one
                    // width), a round face's axis too where it is drawn.
                    let pen = match sheet_line {
                        Some(_) => Pen::Thin,
                        None => marked_pen(view.placed, Seen::Line(a, b)).unwrap_or(Pen::Chain),
                    };
                    items.insert(
                        0,
                        json!({"line": [map.at(a), map.at(b)], "pen": pen.name()}),
                    );
                }
            }
            answer
        };
        let mut answer = match &found {
            Some(found) => answer_of(found),
            None => json!({"view": id, "pick": null}),
        };
        // A press held still (mitcad#3190): every distinct reference within
        // reach the click could take, its own pick first, each answered as
        // the click's is and named by its body as the view shows it; those
        // the view does not draw, which a plain click never takes, too
        // (mitcad#3175).
        if query.choices {
            let mut listed: Vec<Candidate> = found.iter().cloned().collect();
            for c in self.pick_choices(&view, at, want, query.from) {
                if listed.len() >= MAX_CHOICES {
                    break;
                }
                if !listed.iter().any(|o| same_choice(o, &c, CHOICE_SAME)) {
                    listed.push(c);
                }
            }
            // Nothing there at all: no pick and no list, as before.
            if listed.is_empty() {
                return Ok(answer);
            }
            let choices: Vec<Value> = listed
                .iter()
                .map(|c| {
                    let mut choice = answer_of(c);
                    if let Some(shown) = view
                        .shown
                        .iter()
                        .find(|s| s.body == c.pick.body && s.path.as_slice() == c.pick.path())
                    {
                        choice["name"] = json!(shown.name);
                    }
                    choice
                })
                .collect();
            answer["choices"] = Value::Array(choices);
        }
        if super::drawings::tracing() {
            eprintln!(
                "drawing-trace: pick on view {id} answered in {:.1} ms",
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        Ok(answer)
    }

    fn drawing_corners_json(&self, query: &CornersQuery) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&query.drawing)?;
        let si = query.sheet;
        if si >= drawing.sheets.len() {
            return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
        }
        let evaluated = self.evaluate_views(drawing, si);
        let mut views = Vec::new();
        for v in &drawing.sheets[si].views {
            // A view the model could not draw shows no corners.
            let Ok(view) = self.view_at(drawing, si, &evaluated, v.id) else {
                continue;
            };
            let map = &view.placed.map;
            // The ends of edges, as a click picks them (the same candidates
            // as `drawing_pick`'s), each place once: the ends of the edges
            // that meet there are one corner.
            let mut taken = HashSet::new();
            let mut points = Vec::new();
            for c in self.candidates(&view) {
                // Where a detail's circle cuts a drawn edge too
                // (mitcad#4411).
                if !matches!(
                    c.pick.point,
                    Some(
                        PickPoint::Start
                            | PickPoint::End
                            | PickPoint::DetailStart
                            | PickPoint::DetailEnd
                    )
                ) {
                    continue;
                }
                let p = c.found.seen.point();
                if !view.sees(p) || !view.on_visible(p) {
                    continue;
                }
                let at = map.at(p);
                let key = ((at[0] * 1e4).round() as i64, (at[1] * 1e4).round() as i64);
                if taken.insert(key) {
                    points.push(json!(at));
                }
            }
            // Where the lines of circles seen edge on and round faces seen
            // from the side end (mitcad#7745).
            for p in self
                .candidates_and_outlines(&view)
                .lines
                .corners(&view, None)
            {
                if !view.on_visible(p) {
                    continue;
                }
                let at = map.at(p);
                let key = ((at[0] * 1e4).round() as i64, (at[1] * 1e4).round() as i64);
                if taken.insert(key) {
                    points.push(json!(at));
                }
            }
            views.push(json!({"view": v.id, "points": points}));
        }
        Ok(json!({"views": views}))
    }

    fn annotate_sheet(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        units: Units,
        sketches: &[(FeatureUid, SketchDimension)],
        title: Option<&str>,
    ) -> Annotated {
        let mut out = self.annotate_items(drawing, si, evaluated, units, sketches, title);
        inspection::lay_out(self, drawing, si, title, &mut out);
        out
    }

    fn annotate_items(
        &self,
        drawing: &Drawing,
        si: usize,
        evaluated: &Evaluated,
        units: Units,
        sketches: &[(FeatureUid, SketchDimension)],
        title: Option<&str>,
    ) -> Annotated {
        let sheet = &drawing.sheets[si];
        // The annotations inspection balloons number (mitcad#6963).
        let inspected = inspection::inspected(drawing, si);
        // The values in the drawing's standard (mitcad#2047).
        let units = units.for_drawing(&drawing.defaults);
        let words_units = WordUnits::of_sheet(units);
        // What the names in braces of its notes and texts show: what its
        // title block's fields show for them (mitcad#5145).
        let names = TitleContext::new(drawing, si, title, units);
        // What the drawing's dimensions and annotations take without their
        // own (mitcad#729).
        let defaults = &drawing.defaults;
        let mut out = Annotated {
            groups: Vec::new(),
            entries: Vec::new(),
            warnings: Vec::new(),
            retrieved: Vec::new(),
            model_items: Vec::new(),
        };
        // The datum letters a frame may refer to: the model's and every
        // drawing's, as the frame dialog offers them.
        let letters = self.all_datum_letters();
        let datums: Vec<&str> = letters.iter().map(String::as_str).collect();
        // The model's annotations, when a view brings them in (mitcad#1406):
        // the root's drawings only, as the sketch dimensions. Each is drawn
        // once on the sheet, in the first view that sees it, and not where
        // the drawing keeps it as its own.
        let model_items =
            if drawing.component.is_root() && sheet.views.iter().any(|v| v.model_annotations) {
                self.model_items(words_units)
            } else {
                Vec::new()
            };
        let mut drawn_items: HashSet<String> = sheet
            .views
            .iter()
            .flat_map(|v| v.annotations.iter())
            .filter_map(|a| a.kept_from.clone())
            .collect();
        // The sketch dimensions retrieved, each once on the sheet too.
        let mut drawn_dimensions: HashSet<(usize, [i64; 3])> = HashSet::new();
        // The sheet's parts lists first: its balloons take their numbers
        // (mitcad#707 phase 3).
        let mut parts_lists: Vec<(u32, Result<PartsList, String>)> = Vec::new();
        for view in &sheet.views {
            for a in view
                .annotations
                .iter()
                .filter(|a| a.kind == AnnotationType::PartsList)
            {
                let list = self
                    .view_at(drawing, si, evaluated, view.id)
                    .and_then(|v| self.parts_list_of(a, view.id, &v));
                parts_lists.push((a.id, list));
            }
        }
        // The holes' threads, once, when a hole table asks.
        let mut threads: Option<Vec<super::drawing::ThreadOf>> = None;
        for view in &sheet.views {
            // A hidden view (mitcad#2620) draws nothing of its own: no
            // centre marks, retrieved dimensions or model items, and its
            // annotations are listed without being laid out.
            let drawn = if view.hidden {
                Err(String::new())
            } else {
                self.view_at(drawing, si, evaluated, view.id)
            };
            // Where the broken ones are listed: beside the view's box, or
            // its place.
            let mut broken_at = match &drawn {
                Ok(v) => {
                    let b = v.placed.sheet_box();
                    if b.is_empty() {
                        view.place
                    } else {
                        [b.max[0] + 2.0, b.max[1]]
                    }
                }
                Err(_) => view.place,
            };
            if let Ok(v) = &drawn {
                if view.center_marks {
                    out.groups.extend(self.automatic_marks(v));
                }
                if view.retrieved_dimensions
                    && !v.shown.iter().any(|s| s.flat)
                    && drawing.component.is_root()
                    && v.placed.role != ViewRole::Pictorial
                    && !v.pictorial
                {
                    for (key, g) in self.retrieved_dimensions(v, sketches, words_units, defaults) {
                        // Drawn in a view before it on the sheet: not again
                        // (mitcad#1406).
                        if !drawn_dimensions.insert(key) {
                            continue;
                        }
                        out.groups.push(g);
                        if !out.retrieved.contains(&key.0) {
                            out.retrieved.push(key.0);
                        }
                    }
                }
                if view.model_annotations
                    && !v.shown.iter().any(|s| s.flat)
                    && drawing.component.is_root()
                    && v.placed.role != ViewRole::Pictorial
                    && !v.pictorial
                {
                    for item in &model_items {
                        let name = &item.annotation.name;
                        if drawn_items.contains(name) {
                            continue;
                        }
                        let Some((annotation, seen)) = model_item_in_view(self, v, item) else {
                            continue;
                        };
                        // Its extension lines past a centre mark's arm
                        // (mitcad#4359), as the view's own dimensions.
                        if annotation.kind == AnnotationType::Linear {
                            self.marks_drawn(v);
                        }
                        // Laid out by the drawing's engine with the model's
                        // value and words; one it cannot lay out here is left
                        // to the views after it.
                        let Ok((mut laid, _, label, _)) = written(
                            &annotation,
                            v,
                            &seen,
                            item.value,
                            None,
                            words_units,
                            &datums,
                            defaults,
                            None,
                        ) else {
                            continue;
                        };
                        laid.group.class = "model-annotation";
                        // Not `A<id>`: no annotation of the drawing's.
                        laid.group.id = Some(format!("M:{name}"));
                        out.model_items.push(json!({
                            "view": view.id,
                            "name": name,
                            "kind": item.annotation.kind.key(),
                            "type": annotation.kind.key(),
                            "label": label,
                            "box": bounds_json(&laid.bounds),
                        }));
                        out.groups.push(laid.group);
                        drawn_items.insert(name.clone());
                    }
                }
            }
            // Whose properties its leader notes and texts show
            // (mitcad#5049): what the view shows, with what it alone hides
            // (mitcad#6258).
            let every: Option<Vec<Shown>> = drawn.as_ref().ok().map(|v| {
                let hidden = v.listed.iter().filter(|l| l.hidden).map(|l| &l.shown);
                v.shown.iter().chain(hidden).cloned().collect()
            });
            let shows = view_component(self, drawing, sheet, view.id, every.as_deref());
            for annotation in &view.annotations {
                // Hidden, or on a hidden view (mitcad#2620): listed, not
                // drawn.
                // So is one on a body the view alone hides (mitcad#6258).
                if annotation.hidden
                    || view.hidden
                    || drawn.as_ref().is_ok_and(|v| v.hides_annotation(annotation))
                {
                    out.entries.push(hidden_entry(annotation, view.id));
                    continue;
                }
                // The entry keeps the note's text as written, its
                // references (mitcad#2483) for its editor.
                let mut entry = serde_json::to_value(annotation).unwrap_or(Value::Null);
                entry["view"] = json!(view.id);
                entry["hidden"] = json!(false);
                entry["shown"] = json!(true);
                color_rows(&mut entry, Some(annotation.kind));
                // A leader note is drawn with its parameters' values, the
                // view's component's properties (mitcad#5049) and the
                // sheet's values (mitcad#5145).
                let mut missing: Vec<String> = Vec::new();
                let filled;
                let annotation = match (annotation.kind, annotation.text.as_deref()) {
                    (AnnotationType::Note, Some(text)) if text.contains('{') => {
                        let mut own = annotation.clone();
                        own.text = Some(self.with_parameters(text, &names, shows, &mut missing));
                        filled = own;
                        &filled
                    }
                    _ => annotation,
                };
                let laid = match &drawn {
                    Err(e) => Err(e.clone()),
                    Ok(v) => match annotation.kind {
                        // The bends of the view's Flat Pattern in their
                        // order (mitcad#3124).
                        AnnotationType::BendTable => {
                            self.bend_table_data(annotation, v, units).map(|data| {
                                bend_table_entry(&mut entry, annotation, &data);
                                let label = if data.rows.is_empty() {
                                    "no bends".to_owned()
                                } else {
                                    data.rows
                                        .iter()
                                        .map(|r| r.join(" "))
                                        .collect::<Vec<_>>()
                                        .join("; ")
                                };
                                let scale = defaults.text(annotation.height) / DIMENSION_TEXT;
                                // Docked: where its dock puts it (mitcad#5473).
                                let place = table_dock::drawn_place(
                                    sheet,
                                    annotation.table.as_ref(),
                                    &data,
                                    scale,
                                    &mut entry,
                                );
                                grid_entry(&mut entry, &data, place, scale);
                                title_entry(&mut entry, annotation.kind, &data, units);
                                let laid =
                                    lay_out_table(annotation.id, "bend-table", &data, place, scale);
                                (laid, None, label, None)
                            })
                        }
                        AnnotationType::HoleTable => {
                            let threads = threads.get_or_insert_with(|| {
                                super::drawing::threads_of(&self.threads_json())
                            });
                            let scale = defaults.text(annotation.height) / DIMENSION_TEXT;
                            self.lay_out_hole_table(
                                annotation,
                                v,
                                units,
                                threads,
                                &mut entry,
                                (sheet, scale),
                            )
                            .map(|(laid, label, warnings)| {
                                out.warnings.extend(warnings);
                                (laid, None, label, None)
                            })
                        }
                        AnnotationType::PartsList => {
                            match parts_lists.iter().find(|(id, _)| *id == annotation.id) {
                                Some((_, Ok(list))) => {
                                    table_entry(
                                        &mut entry,
                                        annotation,
                                        false,
                                        list.data.rows.len(),
                                    );
                                    entry["empty_columns"] =
                                        json!(empty_identity_columns(annotation, &list.data.rows));
                                    let scale = defaults.text(annotation.height) / DIMENSION_TEXT;
                                    // Docked: where its dock puts it
                                    // (mitcad#5473).
                                    let place = table_dock::drawn_place(
                                        sheet,
                                        annotation.table.as_ref(),
                                        &list.data,
                                        scale,
                                        &mut entry,
                                    );
                                    grid_entry(&mut entry, &list.data, place, scale);
                                    title_entry(&mut entry, annotation.kind, &list.data, units);
                                    let laid = lay_out_table(
                                        annotation.id,
                                        "parts-list",
                                        &list.data,
                                        place,
                                        scale,
                                    );
                                    Ok((laid, None, list.label.clone(), None))
                                }
                                Some((_, Err(e))) => Err(e.clone()),
                                None => Err("the parts list is not worked out".to_owned()),
                            }
                        }
                        AnnotationType::Balloon => {
                            let number = annotation.picks.first().and_then(|pick| {
                                let own = parts_lists
                                    .iter()
                                    .filter(|(_, l)| l.as_ref().is_ok_and(|l| l.view == view.id));
                                let others = parts_lists
                                    .iter()
                                    .filter(|(_, l)| l.as_ref().is_ok_and(|l| l.view != view.id));
                                own.chain(others)
                                    .filter_map(|(_, l)| l.as_ref().ok())
                                    .find_map(|l| {
                                        let (key, placement) =
                                            l.row_of(self.assembly(), pick.body, pick.path())?;
                                        l.item(key, &placement)
                                    })
                            });
                            // A Reference's balloon: listed, without a
                            // number (mitcad#1985).
                            let reference = number.is_none()
                                && annotation.picks.first().is_some_and(|pick| {
                                    parts_lists.iter().filter_map(|(_, l)| l.as_ref().ok()).any(
                                        |l| {
                                            l.row_of(self.assembly(), pick.body, pick.path())
                                                .is_some_and(|(key, _)| l.references.contains(&key))
                                        },
                                    )
                                });
                            match number {
                                Some(n) => self.lay_out_annotation(
                                    annotation,
                                    v,
                                    words_units,
                                    &datums,
                                    Some(n.to_string().as_str()),
                                    defaults,
                                ),
                                // Gone, or listed nowhere: why.
                                None => self
                                    .lay_out_annotation(
                                        annotation,
                                        v,
                                        words_units,
                                        &datums,
                                        Some("?"),
                                        defaults,
                                    )
                                    .and_then(|_| Err(self.unlisted(annotation, reference))),
                            }
                        }
                        // The hole's lines in the entry, what Replace Value
                        // takes the place of (mitcad#2054).
                        AnnotationType::HoleCallout => hole_words_of(
                            self,
                            &annotation.picks[0],
                            words_units,
                        )
                        .and_then(|words| {
                            let written = WrittenCallout::of(annotation, &words, words_units);
                            written.add_to(&mut entry, &words);
                            self.lay_out_annotation(
                                annotation,
                                v,
                                words_units,
                                &datums,
                                Some(written.text.as_str()),
                                defaults,
                            )
                            .map(|(laid, value, text, warning)| {
                                (laid, value, text, warning.or(written.warning))
                            })
                        }),
                        _ => self.lay_out_annotation(
                            annotation,
                            v,
                            words_units,
                            &datums,
                            None,
                            defaults,
                        ),
                    },
                };
                match laid {
                    Ok((mut laid, value, text, warning)) => {
                        entry["broken"] = json!(false);
                        if inspected.contains(&annotation.id) {
                            let thread = drawn
                                .as_ref()
                                .ok()
                                .and_then(|v| thread_picks::designation(self, v, annotation));
                            inspection::write_entry(
                                &mut entry,
                                annotation,
                                value,
                                &text,
                                words_units,
                                defaults,
                                thread.as_deref(),
                                &datums,
                            );
                        }
                        if let Some(value) = value {
                            entry["value"] = json!(value);
                            // A thread's designation (mitcad#4573), what
                            // Replace Value takes the place of.
                            let thread = drawn
                                .as_ref()
                                .ok()
                                .and_then(|v| thread_picks::designation(self, v, annotation));
                            entry["measured"] = json!(measured_text(
                                annotation,
                                value,
                                words_units,
                                defaults,
                                thread.as_deref(),
                            ));
                        }
                        entry["label"] = json!(text);
                        if let Some(warning) = warning {
                            entry["warning"] = json!(warning);
                            add_annotation_notice(&mut entry, &annotation.id, &warning);
                        }
                        entry["box"] = bounds_json(&laid.bounds);
                        // A dimension's ends as the sheet shows them, what
                        // its Ends choice names (mitcad#5481).
                        if let Some(ends) = laid.ends {
                            entry["end_names"] = json!(ends);
                        }
                        // The box a note's width is dragged on
                        // (mitcad#8119).
                        if let Some(text_box) = &laid.text_box {
                            entry["text_box"] = bounds_json(text_box);
                        }
                        // Its colors, a table's too (mitcad#3188,
                        // mitcad#5680).
                        annotate::paint(&mut laid.group, annotation);
                        out.groups.push(laid.group);
                    }
                    Err(error) => {
                        entry["broken"] = json!(true);
                        // A broken annotation is a warning (mitcad#1040):
                        // `error` keeps the reason for its readers.
                        entry["error"] = json!(error);
                        add_annotation_notice(&mut entry, &annotation.id, &error);
                        let at = broken_at;
                        entry["box"] = json!([[at[0], at[1] - 6.0], [at[0] + 14.0, at[1]]]);
                        broken_at = [at[0], at[1] - 8.0];
                        out.warnings.push(format!(
                            "annotation {} on view {}: {error}",
                            annotation.id, view.id
                        ));
                    }
                }
                note_missing_parameters(
                    &mut entry,
                    annotation.id,
                    &missing,
                    &mut out.warnings,
                    &format!("annotation {} on view {}", annotation.id, view.id),
                );
                out.entries.push(entry);
            }
            // Lines, arcs and texts drawn in it (mitcad#729): placed by its
            // definition, so drawn whatever the model does; a line's or an
            // arc's points that refer to the model (mitcad#3323) where the
            // view sees what they refer to now, else where they were
            // placed, broken.
            let map = super::drawings::view_map(sheet, view);
            let followed: Vec<Result<SketchItem, String>> = view
                .sketch
                .iter()
                .map(|item| {
                    if !item.refers() || view.hidden {
                        return Ok(item.clone());
                    }
                    match &drawn {
                        // On a body the view alone hides (mitcad#6258):
                        // where it was placed when it is not found there.
                        Ok(v) if item.refs().iter().flatten().any(|p| v.hides(p)) => {
                            Ok(drawn_item(self, v, item))
                        }
                        Ok(v) => drawn_lines::followed(self, v, item),
                        Err(_) => Err(VIEW_NOT_DRAWN.to_owned()),
                    }
                })
                .collect();
            let drawn_items: Vec<SketchItem> = view
                .sketch
                .iter()
                .zip(&followed)
                .map(|(item, f)| f.clone().unwrap_or_else(|_| item.clone()))
                .collect();
            // Its parametric sketches solved (mitcad#5811): their curves,
            // hidden ones too, bound its hatches and theirs.
            let on = super::drawing_sketches::SketchOn {
                drawing,
                si,
                view: view.id,
            };
            let sketches =
                super::drawing_sketches::drawn_sketches(self, on, view, drawn.as_ref().ok());
            let drawn_items: Vec<SketchItem> = if sketches.is_empty() {
                drawn_items
            } else {
                drawn_items.into_iter().chain(sketches.bounds()).collect()
            };
            // Its hatches (mitcad#3323): the closed areas its visible edges
            // and its lines and arcs as drawn bound, found once per view.
            let mut hatch_curves: Option<Vec<mitcad_model::sketch::regions::RegionCurve>> = None;
            let mut areas = None;
            for (k, item) in view.sketch.iter().enumerate() {
                let (shown, missing) = sketch_shown(self, &drawn_items[k], &names, shows);
                let mut broken = followed[k].as_ref().err().cloned();
                let laid = match (&shown, &drawn) {
                    (
                        SketchItem::Hatch {
                            at, angle, spacing, ..
                        },
                        Ok(v),
                    ) => {
                        let curves = hatch_curves.get_or_insert_with(|| {
                            view_sketch::bounding_curves(&v.placed.projection.edges, &drawn_items)
                        });
                        match view_sketch::hatch_area(curves, &mut areas, *at) {
                            Some(loops) => {
                                annotate::lay_out_hatch(item.id(), &loops, &map, *angle, *spacing)
                            }
                            None => {
                                broken = Some(view_sketch::NO_AREA.to_owned());
                                annotate::lay_out_sketch(&shown, &map, defaults.text(None))
                            }
                        }
                    }
                    (SketchItem::Hatch { .. }, Err(_)) => {
                        if !view.hidden {
                            broken = Some(VIEW_NOT_DRAWN.to_owned());
                        }
                        annotate::lay_out_sketch(&shown, &map, defaults.text(None))
                    }
                    _ => annotate::lay_out_sketch(&shown, &map, defaults.text(None)),
                };
                let mut entry = sketch_entry(item, Some(view.id), &laid);
                entry["label"] = json!(shown.label());
                // In a hidden view (mitcad#2620): listed, not drawn.
                if view.hidden {
                    entry["box"] = Value::Null;
                    entry["shown"] = json!(false);
                    out.entries.push(entry);
                    continue;
                }
                // Broken (mitcad#3323): a warning in words, as a broken
                // annotation's; a hatch with nothing to hatch listed beside
                // the view, as one is.
                if let Some(why) = broken {
                    entry["broken"] = json!(true);
                    entry["error"] = json!(why);
                    add_annotation_notice(&mut entry, &item.id(), &why);
                    if laid.bounds.is_empty() {
                        let at = broken_at;
                        entry["box"] = json!([[at[0], at[1] - 6.0], [at[0] + 14.0, at[1]]]);
                        broken_at = [at[0], at[1] - 8.0];
                    }
                    out.warnings.push(format!(
                        "{} {} on view {}: {why}",
                        item.key(),
                        item.id(),
                        view.id
                    ));
                }
                note_missing_parameters(
                    &mut entry,
                    item.id(),
                    &missing,
                    &mut out.warnings,
                    &format!("text {} on view {}", item.id(), view.id),
                );
                out.entries.push(entry);
                out.groups.push(laid.group);
            }
            // Its parametric sketches' curves and hatches (mitcad#5811).
            if !sketches.is_empty() {
                let edges = drawn
                    .as_ref()
                    .ok()
                    .map(|v| v.placed.projection.edges.as_slice());
                super::drawing_sketches::lay_out_sketches(
                    &sketches,
                    view,
                    &map,
                    edges,
                    &drawn_items,
                    &mut out,
                );
            }
        }
        for note in &sheet.notes {
            // A page (mitcad#8137), with its values as they are now.
            if let Some(placed) = &note.notebook_page {
                notebook_page::draw(self, note, placed, defaults, units.separator, &mut out);
                continue;
            }
            // Drawn with its parameters' values (mitcad#2483), the
            // drawing's component's properties (mitcad#5049) and the
            // sheet's values (mitcad#5145), as the title block's fields;
            // its entry keeps its text as written.
            let mut missing: Vec<String> = Vec::new();
            let mut shown = note.clone();
            shown.text =
                self.with_parameters(&note.text, &names, Some(drawing.component), &mut missing);
            let laid = annotate::lay_out_note(&shown, defaults.text(None));
            let mut entry = serde_json::to_value(note).unwrap_or(Value::Null);
            entry["view"] = Value::Null;
            entry["broken"] = json!(false);
            color_rows(&mut entry, None);
            match (&note.finish, &note.table) {
                // A custom table (mitcad#5430): its first texts its label,
                // its columns by their indices and its borders, which a
                // drag of a column's or a row's border takes.
                (_, Some(table)) => {
                    entry["type"] = json!("custom_table");
                    let texts: Vec<&str> = table
                        .rows
                        .iter()
                        .flat_map(|r| &r.cells)
                        .map(|c| c.text.trim())
                        .filter(|t| !t.is_empty())
                        .take(4)
                        .collect();
                    entry["label"] = json!(texts.join(" / ").replace('\n', " "));
                    entry["columns"] = json!(
                        (0..table.columns.len())
                            .map(|i| i.to_string())
                            .collect::<Vec<_>>()
                    );
                    let edges = mitcad_model_drawing::custom_table::edges(table, note.at);
                    entry["grid"] = json!({
                        "x": edges.x,
                        "y": edges.y,
                        "top": edges.y.first(),
                        "bottom": edges.y.last(),
                    });
                }
                // A surface finish symbol of the sheet (mitcad#4170): its
                // requirement its label.
                (Some(finish), None) => {
                    entry["type"] = json!("finish");
                    entry["label"] = json!(finish.text.clone().unwrap_or_default());
                }
                (None, None) => {
                    entry["type"] = json!("text");
                    entry["label"] = json!(shown.text.replace('\n', " / "));
                }
            }
            entry["box"] = bounds_json(&laid.bounds);
            note_missing_parameters(
                &mut entry,
                note.id,
                &missing,
                &mut out.warnings,
                &format!("text {}", note.id),
            );
            out.groups.push(laid.group);
            out.entries.push(entry);
        }
        // Its tables of the design's parameters (mitcad#8220).
        parameter_table::lay_out(self, drawing, si, units.separator, &mut out);
        let on_sheet = ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]);
        // The lines, arcs, texts and hatches of its paper space
        // (mitcad#4734); its other entities are the drafting renderer's
        // (mitcad#4737). On the screen those on a locked layer or beside
        // an edit in place on the sheet are faded, as the renderer's are
        // (mitcad#6137).
        let faded = drawing.sheet_sketch_faded(si);
        for item in &drawing.sheet_sketch(si) {
            let (shown, missing) = sketch_shown(self, item, &names, Some(drawing.component));
            let mut laid = annotate::lay_out_sketch(&shown, &on_sheet, defaults.text(None));
            laid.group.faded = faded.contains(&item.id());
            let mut entry = sketch_entry(item, None, &laid);
            entry["label"] = json!(shown.label());
            note_missing_parameters(
                &mut entry,
                item.id(),
                &missing,
                &mut out.warnings,
                &format!("text {}", item.id()),
            );
            out.entries.push(entry);
            out.groups.push(laid.group);
        }
        // Dimensions, center marks and centerlines of what is drawn on the
        // sheet (mitcad#5553), from the items as they are drawn now.
        sheet_drawn::lay_out_drawn(
            drawing,
            si,
            words_units,
            &mut out.groups,
            &mut out.entries,
            &mut out.warnings,
        );
        // Leaders between views, from their ends as they are now
        // (mitcad#5816).
        super::view_links::lay_out_links(
            self,
            drawing,
            si,
            evaluated,
            &mut out.groups,
            &mut out.warnings,
        );
        out
    }

    fn sketch_placements(
        &self,
        component: ComponentUid,
        shown: &[Shown],
    ) -> Vec<(FeatureUid, Transform)> {
        let component_of: HashMap<FeatureUid, ComponentUid> =
            self.features().map(|e| (e.uid, e.component)).collect();
        let mut placements: Vec<(FeatureUid, &[OccurrenceUid], Transform)> = Vec::new();
        for s in shown {
            let body_component = self.body_component(s.body);
            for sketch in self.sketches_shaping(&[s.body]) {
                let own = component_of.get(&sketch).copied();
                let (path, transform) = if own == body_component {
                    (s.path.as_slice(), s.transform)
                } else if own == Some(component) {
                    (&[][..], Transform::IDENTITY)
                } else {
                    continue;
                };
                if !placements
                    .iter()
                    .any(|(f, p, _)| *f == sketch && *p == path)
                {
                    placements.push((sketch, path, transform));
                }
            }
        }
        placements
            .into_iter()
            .map(|(sketch, _, transform)| (sketch, transform))
            .collect()
    }

    fn placing_annotation(
        &self,
        view: &ViewAt<'_>,
        c: &AddAnnotationCommand,
        asked: Asked,
        id: u32,
    ) -> Result<(ViewAnnotation, Vec<Seen>), ApiError> {
        let (picks, _) = self.picks_of(view, &c.picks, asked.wants())?;
        // A round face's cut line is the face (mitcad#4047).
        let mut picks =
            cross_holes::round_cut_picks(self, view, asked.kind(), picks).map_err(ApiError)?;
        let mut found: Vec<Found> = picks
            .iter()
            .map(|p| self.resolve_found(view, p))
            .collect::<Result<_, _>>()
            .map_err(ApiError)?;
        let (kind, given) = match asked {
            Asked::Dimension if c.series.is_none() => {
                let chosen = self
                    .chosen_dimension(view, picks, found, c.at)
                    .map_err(ApiError)?;
                picks = chosen.picks;
                found = chosen.found;
                (chosen.kind, c.along.or(chosen.along))
            }
            _ => (asked.kind(), c.along),
        };
        // As add_drawing_annotation makes it: its direction from all the
        // picks, a series' first of its first two.
        let along = along_of(kind, given, view, &picks, &found);
        let count = if c.series.is_some() {
            picks.len().min(2)
        } else {
            picks.len()
        };
        let mut annotation = ViewAnnotation::new(id, kind, picks[..count].to_vec());
        annotation.along = along;
        // Parallel to Edge or Perpendicular to Edge (mitcad#5429): measured
        // as the placed one will be, along or square to its reference edge.
        let reference = c
            .reference
            .as_ref()
            .map(|input| reference_pick(self, view, input))
            .transpose()?;
        annotation.reference = reference.as_ref().map(|(pick, _)| pick.clone());
        // Its words as add_drawing_annotation gives them (mitcad#1691: the
        // preview writes its value; mitcad#1693: a bolt circle's `B.C.`
        // when no format is given).
        annotation.height = c.height;
        annotation.format = c
            .format
            .clone()
            .unwrap_or_else(|| default_format(kind, &annotation.picks));
        annotation.tolerance = c.tolerance.clone();
        annotation.text = c.text.clone();
        let points = view.true_distance(kind, along, &annotation.picks);
        // Two rounds' near and far sides along its direction (mitcad#7829).
        let seen: Vec<Seen> =
            tangent_sides::bound(self, view, &annotation, found[..count].to_vec())
                .map_err(ApiError)?
                .iter()
                .map(|f| shown_seen(points, f))
                .collect();
        let seen = annotate::seen_with_reference(seen, reference.map(|(_, seen)| seen));
        // An angle's sector (mitcad#4500): as given, else the one its
        // placing click is in, as add_drawing_annotation takes it.
        if kind == AnnotationType::Angle {
            if c.reverse_a.is_some() || c.reverse_b.is_some() {
                annotation.reverse_a = c.reverse_a.unwrap_or(false);
                annotation.reverse_b = c.reverse_b.unwrap_or(false);
            } else if let Some(at) = c.at {
                annotate::place_sector(&mut annotation, &seen, &view.frame(), at);
            }
        }
        // One end hidden as given (mitcad#5481), where its kind takes one.
        annotation.hide_end = c.hide_end.filter(|_| kind.takes_hide_end());
        // A hole callout's line of its holes' circle (mitcad#6706).
        let callout = kind == AnnotationType::HoleCallout;
        annotation.pitch_circle = c.pitch_circle && callout;
        annotation.angular_spacing = c.angular_spacing && callout;
        // An outline around a dimension's value (mitcad#7749).
        annotation.inspection_outline = c.inspection_outline && kind.is_dimension();
        Ok((annotation, seen))
    }

    fn placed_layout(
        &self,
        drawing: &Drawing,
        si: usize,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Option<(annotate::Laid, Option<f64>, String)> {
        let words_units = sheet_word_units(self, drawing, si)?;
        let letters = self.all_datum_letters();
        let datums: Vec<&str> = letters.iter().map(String::as_str).collect();
        let (laid, value, text, _) = self
            .lay_out_annotation(
                annotation,
                view,
                words_units,
                &datums,
                None,
                &drawing.defaults,
            )
            .ok()?;
        Some((laid, value, text))
    }

    fn value_words(
        &self,
        drawing: &Drawing,
        si: usize,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Option<annotate::ValueText> {
        let units = sheet_word_units(self, drawing, si)?;
        let (_, value) = measured(self, annotation, view).ok()?;
        let thread = thread_picks::designation(self, view, annotation);
        Some(
            dimension_words(
                annotation,
                value?,
                units,
                &drawing.defaults,
                thread.as_deref(),
            )
            .0,
        )
    }

    fn annotation_seen(
        &self,
        view: &ViewAt<'_>,
        annotation: &ViewAnnotation,
    ) -> Result<Vec<Seen>, String> {
        angle_on_straight_edges(self, view, annotation.kind, &annotation.picks)?;
        view_arcs::sized(view, annotation.kind, &annotation.picks)?;
        let points = view.true_distance(annotation.kind, annotation.along, &annotation.picks);
        let seen = tangent_sides::found_of(self, view, annotation)?
            .iter()
            .map(|f| shown_seen(points, f))
            .collect();
        // Its reference edge after its picks (mitcad#5429).
        with_reference(self, view, annotation, seen)
    }

    fn drawing_model_items(&mut self, c: ModelItemsCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if old.cut_sheet.is_some() {
            return Err(ApiError(
                "a cut sheet's parts bring in no items of the model".to_owned(),
            ));
        }
        let sheet = old
            .sheets
            .get(c.sheet)
            .ok_or_else(|| ApiError(format!("{} has no sheet {}", old.name, c.sheet)))?;
        let sketch = c.sketch_dimensions.unwrap_or(true);
        let annotations = c.model_annotations.unwrap_or(true);
        if !sketch && !annotations {
            return Err(ApiError(
                "Model Items switches on the sketch dimensions, the model's annotations or both: \
                 neither was asked for"
                    .to_owned(),
            ));
        }
        // The views given, else all the sheet's.
        let ids: Vec<u32> = match &c.views {
            Some(ids) if !ids.is_empty() => {
                if let Some(id) = ids.iter().find(|id| sheet.view_index(**id).is_none()) {
                    return Err(ApiError(format!(
                        "{} of {} has no view {id}",
                        sheet.name, old.name
                    )));
                }
                ids.clone()
            }
            _ => sheet.views.iter().map(|v| v.id).collect(),
        };
        if ids.is_empty() {
            return Err(ApiError(format!(
                "{} of {} has no views",
                sheet.name, old.name
            )));
        }
        let mut changed = old.clone();
        let mut switched = Vec::new();
        for view in &mut changed.sheets[c.sheet].views {
            if !ids.contains(&view.id) {
                continue;
            }
            let before = (view.retrieved_dimensions, view.model_annotations);
            view.retrieved_dimensions |= sketch;
            view.model_annotations |= annotations;
            if (view.retrieved_dimensions, view.model_annotations) != before {
                switched.push(view.id);
            }
        }
        let label = format!("Model Items on {} of {}", sheet.name, old.name);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "views": ids, "switched": switched}))
    }

    fn keep_drawing_model_items(&mut self, c: KeepModelItemsCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if !old.component.is_root() {
            return Err(ApiError(
                "only the design's drawings bring in the model's annotations".to_owned(),
            ));
        }
        let (si, _) = old
            .find_view(c.view)
            .ok_or_else(|| ApiError(format!("{} has no view {}", old.name, c.view)))?;
        let units = match &old.sheets[si].units {
            Some(symbol) => Units::by_symbol(symbol)
                .ok_or_else(|| ApiError(format!("unknown length unit “{symbol}”")))?,
            None => Units::of(self.parameters().context().default_length_unit),
        }
        .for_drawing(&old.defaults);
        let evaluated = self.evaluate_views(&old, si);
        // What the sheet draws now: the model's annotations this view
        // brings in.
        let drawn = self.annotate_sheet(&old, si, &evaluated, units, &[], None);
        let here: Vec<String> = drawn
            .model_items
            .iter()
            .filter(|e| e["view"] == c.view)
            .filter_map(|e| e["name"].as_str().map(str::to_owned))
            .collect();
        let names = match c.names {
            Some(names) if !names.is_empty() => {
                if let Some(name) = names.iter().find(|n| !here.contains(n)) {
                    return Err(ApiError(format!(
                        "view {} of {} does not draw {name}",
                        c.view, old.name
                    )));
                }
                names
            }
            _ if here.is_empty() => {
                return Err(ApiError(format!(
                    "view {} of {} draws no annotations of the model",
                    c.view, old.name
                )));
            }
            _ => here,
        };
        let view = self
            .view_at(&old, si, &evaluated, c.view)
            .map_err(ApiError)?;
        let words = WordUnits::of_sheet(units);
        let items = self.model_items(words);
        // A datum's letter once on the drawing.
        let mut letters: Vec<String> = old
            .sheets
            .iter()
            .flat_map(|s| s.views.iter())
            .flat_map(|v| v.annotations.iter())
            .filter_map(|a| a.letter.clone())
            .collect();
        let mut kept: Vec<ViewAnnotation> = Vec::new();
        for (next, name) in (old.next_annotation_id()..).zip(names.iter()) {
            let refused = |why: String| ApiError(format!("{name} cannot be kept: {why}"));
            let item = items
                .iter()
                .find(|i| i.annotation.name == *name)
                .ok_or_else(|| refused("the model has no such annotation".to_owned()))?;
            let (mut annotation, _) = model_item_in_view(self, &view, item)
                .ok_or_else(|| refused(format!("view {} does not see it", c.view)))?;
            // A hole callout is kept as the drawing's own hole callout, not
            // as a note of its words, so that it follows the hole
            // (mitcad#2054).
            if item.annotation.kind == MeasureKind::HoleCallout {
                annotation.kind = AnnotationType::HoleCallout;
                annotation.text = None;
            }
            annotation.picks = kept_picks(self, &view, item).map_err(refused)?;
            if let Some(letter) = &annotation.letter {
                if letters.contains(letter) {
                    return Err(refused(format!(
                        "datum {letter} is on {} already",
                        old.name
                    )));
                }
                letters.push(letter.clone());
            }
            annotation.id = next;
            annotation.kept_from = Some(name.clone());
            // A dimension of the drawing's own from now on: a new one, in
            // the drawing's New Dimension Color (mitcad#6704).
            annotation.color = old.defaults.new_annotation_color(annotation.kind);
            annotation.check().map_err(refused)?;
            // Drawn from its own picks from now on: they must draw it.
            let seen = self.annotation_seen(&view, &annotation).map_err(refused)?;
            annotate::measure(&annotation, &seen).map_err(refused)?;
            if annotation.kind == AnnotationType::HoleCallout {
                hole_words_of(self, &annotation.picks[0], words).map_err(refused)?;
            }
            annotate::keep_tip_along(&mut annotation, &seen);
            kept.push(annotation);
        }
        let ids: Vec<u32> = kept.iter().map(|a| a.id).collect();
        let label = match names.as_slice() {
            [name] => format!("Keep {name} in {}", old.name),
            _ => format!("Keep {} model annotations in {}", names.len(), old.name),
        };
        let mut changed = old.clone();
        let i = changed.sheets[si].view_index(c.view).expect("found above");
        changed.sheets[si].views[i].annotations.extend(kept);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "annotations": ids, "kept": names}))
    }

    fn edge_pick_at(&self, view: &ViewAt<'_>, at: P2) -> Option<ViewPick> {
        self.pick_at(view, at, Want::Edge).map(|c| c.pick)
    }

    fn line_pick_at(&self, view: &ViewAt<'_>, at: P2) -> Option<ViewPick> {
        self.line_at(view, at).map(|c| c.pick)
    }

    fn sees_free_form(&self, view: &ViewAt<'_>, pick: &ViewPick) -> bool {
        free_form_picks::outline(self, view, pick).is_some()
    }

    fn body_at(&self, view: &ViewAt<'_>, at: P2) -> Option<Shown> {
        if let Some(pick) = self.line_pick_at(view, at) {
            return view
                .shown
                .iter()
                .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
                .cloned();
        }
        let q = view.placed.map.view_point(at);
        if !view.sees(q) {
            return None;
        }
        if let Some(cut) = super::drawing_hatches::cut_body_at(view, q) {
            return Some(cut.clone());
        }
        let spec = &view.placed.spec;
        // A cross-section draws what lies in its plane alone.
        if spec.section.is_some_and(|plane| plane.cross_section) {
            return None;
        }
        // Only the bodies whose boxes hold the point are meshed; a local
        // section measures its depth from the front of them all.
        if !spec.local.is_empty() {
            return super::drawings::body_facing(self, &view.shown, spec, q)
                .and_then(|i| view.shown.get(i).cloned());
        }
        let picks = self.candidates_and_outlines(view);
        let chosen = pick_cache::bodies_at(self, view, &picks, q);
        let near: Vec<Shown> = chosen
            .iter()
            .filter_map(|i| view.shown.get(*i).cloned())
            .collect();
        // The bodies a section leaves whole, by their indices among these.
        let own = ViewSpec {
            uncut: spec
                .uncut
                .iter()
                .filter_map(|i| chosen.iter().position(|j| j == i))
                .collect(),
            ..spec.clone()
        };
        super::drawings::body_facing(self, &near, &own, q).and_then(|i| near.get(i).cloned())
    }

    fn automatic_mark_at(&self, view: &ViewAt<'_>, at: P2, within: f64) -> Option<HiddenMark> {
        self.automatic_mark_near(view, at, within)
    }
}

/// The unit a sheet writes its lengths in: its own, else the design's.
fn sheet_units<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
) -> Result<WordUnits, String> {
    let units = match drawing.sheets.get(si).and_then(|s| s.units.as_ref()) {
        Some(symbol) => Units::by_symbol(symbol)
            .ok_or_else(|| format!("the sheet's length unit “{symbol}” is not known"))?,
        None => Units::of(doc.parameters().context().default_length_unit),
    };
    Ok(WordUnits::new(units.symbol, units.mm))
}

/// A drawing's hole callout as its sheet writes it.
struct WrittenCallout {
    /// The hole's lines, with the line of the circle its holes lie on
    /// while the callout asks for it: what Replace Value takes the place of.
    lines: Vec<String>,
    /// All it writes, its lines split at line breaks.
    text: String,
    /// The placeholders of its Replace Value that MitCad does not know, and
    /// those the holes have no value for, as typed (mitcad#6706).
    unknown: Vec<String>,
    missing: Vec<String>,
    warning: Option<String>,
}

impl WrittenCallout {
    fn of(annotation: &ViewAnnotation, words: &HoleWords, units: WordUnits) -> Self {
        let units = units.drawing();
        let mut lines = words.lines.clone();
        let (diameter, spacing) = (annotation.pitch_circle, annotation.angular_spacing);
        lines.extend(
            words
                .circle
                .and_then(|circle| circle.line(diameter, spacing, units)),
        );
        // Its Replace Value filled from the hole as it is now.
        let mut format = annotation.format.clone();
        let filled = match &format.replace {
            Some(replace) => words.fill(replace, units),
            None => Default::default(),
        };
        let replaced = format
            .replace
            .as_ref()
            .is_some_and(|text| !text.trim().is_empty());
        if replaced {
            format.replace = Some(filled.text);
        }
        let warning = if !filled.missing.is_empty() {
            Some(
                "Replace Value has a placeholder these holes have no value for: a pitch circle \
                 needs three or more holes on one circle, an angle even spacing on it"
                    .to_owned(),
            )
        } else if diameter && !replaced && words.circle.is_none() {
            Some(
                "the holes are on no one circle, so the callout has no pitch circle line"
                    .to_owned(),
            )
        } else if spacing && !replaced && words.circle.is_none_or(|c| c.spacing.is_none()) {
            Some(
                "the holes are not evenly spaced on one circle, so the callout has no angular \
                 spacing"
                    .to_owned(),
            )
        } else {
            None
        };
        Self {
            text: annotate::hole_callout_text(&lines, &format).join("\n"),
            lines,
            unknown: filled.unknown,
            missing: filled.missing,
            warning,
        }
    }

    /// Its entry in the `drawing` query: the hole's lines, the circle its
    /// holes lie on (`null`: none) and the placeholders left as typed.
    fn add_to(&self, entry: &mut Value, words: &HoleWords) {
        entry["measured"] = json!(self.lines.join("\n"));
        entry["lines"] = json!(self.lines);
        entry["quantity"] = json!(words.count);
        entry["hole_circle"] = json!(words.circle.map(|circle| {
            json!({
                "diameter": circle.diameter,
                "angle": circle.spacing.map(|even| even.angle.to_degrees()),
                "full": circle.spacing.is_some_and(|even| even.full),
            })
        }));
        if !self.unknown.is_empty() {
            entry["unknown_placeholders"] = json!(self.unknown);
        }
        if !self.missing.is_empty() {
            entry["missing_placeholders"] = json!(self.missing);
        }
    }
}

/// What a drawing's hole callout writes of its hole (mitcad#2054): the
/// model's hole callout's lines of the hole or circle its pick names,
/// worked out now, so that they follow the hole's size, depth, thread,
/// copies and circle. Why there are none, in words, when the pick gives no
/// hole or circle.
fn hole_words_of<K: Kernel>(
    doc: &Document<K>,
    pick: &ViewPick,
    units: WordUnits,
) -> Result<HoleWords, String> {
    if pick.edge.is_none() && pick.face.is_none() {
        return Err("a hole callout points at a hole: a circle or a round face".to_owned());
    }
    let mut measured = MeasurePick {
        body: Some(pick.body),
        face: pick.face.clone(),
        edge: pick.edge.clone(),
        occurrence: pick.occurrence.clone(),
        ..MeasurePick::default()
    };
    // The drawing's occurrence path where the design's places it, else the
    // body as it is.
    let picks = match doc.measure_picks(&measured, None) {
        Ok(picks) => picks,
        Err(_) => {
            measured.occurrence = None;
            doc.measure_picks(&measured, None).map_err(|_| {
                "the hole or circle the hole callout points at is not in the model".to_owned()
            })?
        }
    };
    doc.hole_callout_words(&measured, &picks, units.drawing())
}

/// The picks of the drawing's own annotation a model annotation is kept as
/// (mitcad#1406), in the view that draws it: a length's two ends, a
/// circle's edge or round face, an angle's two straight edges, a leader's
/// feature at its arrow's point ([`kept_pick`]).
fn kept_picks<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    item: &ModelItem,
) -> Result<Vec<ViewPick>, String> {
    let model = &item.annotation;
    let second = || {
        model
            .b
            .as_ref()
            .ok_or_else(|| "it has no second pick".to_owned())
    };
    match item.shape {
        ModelShape::Ends([p, q]) => Ok(vec![
            kept_pick(doc, view, &model.a, p, true)?,
            kept_pick(doc, view, second()?, q, true)?,
        ]),
        ModelShape::Circle { center, .. } => {
            Ok(vec![kept_pick(doc, view, &model.a, center, false)?])
        }
        ModelShape::Arc { center, .. } => Ok(vec![
            kept_pick(doc, view, &model.a, center, false)?,
            kept_pick(doc, view, second()?, center, false)?,
        ]),
        ModelShape::Point { at, .. } => Ok(vec![kept_pick(doc, view, &model.a, at, false)?]),
    }
}

/// A model annotation's pick as its view picks it (mitcad#1406): an edge by
/// its name (with `point`, its end or middle at `at` where one is there),
/// a round face by its name (its centre with `point`), a planar face at
/// `at` on it (`on_face`, so the point stays on the face), a vertex as the
/// end of an edge the view sees there. Construction geometry and a whole
/// body are no picks of a view.
fn kept_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &MeasurePick,
    at: Vec3,
    point: bool,
) -> Result<ViewPick, String> {
    let body = pick.body.ok_or_else(|| {
        "a construction plane, axis or point is no pick of a drawing's view".to_owned()
    })?;
    let s = view
        .shown
        .iter()
        .find(|s| s.body == body && pick.occurrence.as_ref().is_none_or(|o| o.0 == s.path))
        .ok_or_else(|| format!("the view does not show the body {body}"))?;
    let base = ViewPick {
        body,
        occurrence: (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone())),
        edge: None,
        face: None,
        point: None,
        on_face: None,
        on_cut: None,
        drawn: None,
        side: None,
        outline: None,
        extreme: None,
        bend: None,
        crossing: None,
        along: None,
        leg: None,
        tangent: None,
    };
    if let Some(edge) = &pick.edge {
        let whole = ViewPick {
            edge: Some(edge.clone()),
            ..base
        };
        if point {
            // Where the view draws the point (mitcad#6999).
            let drawn = view.placing_at(s, at).drawn(at);
            for p in [PickPoint::Start, PickPoint::End, PickPoint::Center] {
                let one = ViewPick {
                    point: Some(p),
                    ..whole.clone()
                };
                if doc
                    .resolve_found(view, &one)
                    .is_ok_and(|f| mitcad_vec3::distance(f.at, drawn) <= KEPT_NEAR)
                {
                    return Ok(one);
                }
            }
        }
        doc.resolve_found(view, &whole)?;
        return Ok(whole);
    }
    if let Some(face) = &pick.face {
        let shape = doc
            .body_shape(body)
            .ok_or_else(|| format!("the body {} is gone", s.name))?;
        let surface = doc
            .kernel()
            .face_geometry(shape, face)
            .map_err(|_| format!("the face {face} of {} is gone", s.name))?;
        let one = match surface {
            SurfaceGeometry::Plane { origin, normal } => {
                let flat = FlatFace {
                    face: face.clone(),
                    names: vec![face.clone()],
                    origin,
                    normal: mitcad_vec3::unit(normal)
                        .ok_or_else(|| format!("the face {face} has no normal"))?,
                };
                let plane = world_plane(&flat, &s.transform)
                    .ok_or_else(|| format!("the face {face} of {} has no plane", s.name))?;
                ViewPick {
                    face: Some(face.clone()),
                    on_face: Some(plane.coordinates(at)),
                    ..base
                }
            }
            _ => ViewPick {
                face: Some(face.clone()),
                point: point.then_some(PickPoint::Center),
                ..base
            },
        };
        doc.resolve_found(view, &one)?;
        return Ok(one);
    }
    if pick.vertex.is_some() {
        let geometry = doc.body_geometry(body)?;
        for (edge, curve) in &geometry.edges {
            let (start, end) = ends(&placed_curve(curve, &s.transform));
            for (p, q) in [(PickPoint::Start, start), (PickPoint::End, end)] {
                if mitcad_vec3::distance(q, at) > KEPT_NEAR {
                    continue;
                }
                let one = ViewPick {
                    edge: Some(edge.clone()),
                    point: Some(p),
                    ..base.clone()
                };
                if doc.resolve_found(view, &one).is_ok() {
                    return Ok(one);
                }
            }
        }
        return Err(format!(
            "no edge of {} that the view sees ends at its vertex",
            s.name
        ));
    }
    Err(format!(
        "a whole body is no pick of a drawing's view: {}",
        s.name
    ))
}

/// The direction a new dimension of these picks measures along (as
/// `add_drawing_annotation` gives it): the one given, else on a pictorial
/// view aligned (its picks' true distance), else as its picks lie.
fn along_of(
    kind: AnnotationType,
    given: Option<Along>,
    view: &ViewAt<'_>,
    picks: &[ViewPick],
    found: &[Found],
) -> Option<Along> {
    match kind {
        AnnotationType::Linear => Some(given.unwrap_or_else(|| {
            if view.pictorial_for(picks) {
                Along::Aligned
            } else if let Some(along) = tangents::tangent_along(view, picks, found) {
                along
            } else if let ([a, b], true) = (found, tangent_sides::sided(picks)) {
                tangent_sides::auto_along(view, picks, a.seen.point(), b.seen.point(), None)
            } else if let [a, .., b] = found {
                annotate::default_along(&[a.seen, b.seen])
            } else {
                Along::Horizontal
            }
        })),
        AnnotationType::Ordinate => Some(given.unwrap_or(Along::Horizontal)),
        _ => given,
    }
}

/// Whether a radius's pick is seen as a circle end on (mitcad#5481): one
/// end only, none to hide.
fn radius_end_on(seen: &Seen) -> bool {
    matches!(seen, Seen::Circle { end_on: true, .. })
}

/// A dimension re-attached with a type (mitcad#5246): its new picks, and
/// the type `asked`, which its picks choose for [`CHOSEN`] as a new
/// one's Auto. The same type keeps its settings, a linear one its
/// direction too while it measures something between the new picks.
/// Another type keeps what it has of them (format, tolerance, height,
/// color, the text's place) and drops what it lacks or reads otherwise:
/// the dimension line's place, the direction (a linear one's as a new
/// one's), the arrows' side where it takes none, an angle's sector; the
/// old type's own words (a bolt circle's `B.C.`) go with it.
fn retyped<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &mut ViewAnnotation,
    asked: Asked,
    picks: Vec<ViewPick>,
    given: Option<Along>,
) -> Result<(), ApiError> {
    let found: Vec<Found> = picks
        .iter()
        .map(|p| doc.resolve_found(view, p))
        .collect::<Result<_, _>>()
        .map_err(ApiError)?;
    let (kind, picks, found, chosen) = match asked {
        Asked::Dimension => {
            let chosen = doc
                .chosen_dimension(view, picks, found, None)
                .map_err(ApiError)?;
            (chosen.kind, chosen.picks, chosen.found, chosen.along)
        }
        Asked::Type(kind) => (kind, picks, found, None),
    };
    angle_on_straight_edges(doc, view, kind, &picks).map_err(ApiError)?;
    view_arcs::sized(view, kind, &picks).map_err(ApiError)?;
    let old = annotation.kind;
    if kind == old {
        // Aligned, the sides of two concentric rounds (mitcad#7829) have no
        // direction: the new picks' own, as a new one's.
        if kind == AnnotationType::Linear
            && given.is_none()
            && annotation.along == Some(Along::Aligned)
            && tangent_sides::sided(&picks)
            && tangent_sides::concentric(&found)
        {
            annotation.along = along_of(kind, chosen, view, &picks, &found);
            annotation.turn = None;
        }
        // A linear one's direction where it measures nothing between the
        // new picks (two vertical sides' horizontal distance re-attached
        // to one of them): the new picks' own, as a new one's. Two rounds'
        // sides measure something there with their centres level too.
        if kind == AnnotationType::Linear
            && given.is_none()
            && !tangent_sides::sided(&picks)
            && let (Some(Along::Horizontal | Along::Vertical), [a, .., b]) =
                (annotation.along, found.as_slice())
        {
            let axis = match annotation.along {
                Some(Along::Vertical) => [0.0, 1.0],
                _ => [1.0, 0.0],
            };
            let d = annotate::turned(axis, annotation.turn);
            let (p, q) = (a.seen.point(), b.seen.point());
            let apart = (q[0] - p[0]) * d[0] + (q[1] - p[1]) * d[1];
            if apart.abs() <= 1e-6 {
                annotation.along = along_of(kind, chosen, view, &picks, &found);
                annotation.turn = None;
            }
        }
        annotation.picks = picks;
        return Ok(());
    }
    if annotation.format == default_format(old, &annotation.picks) {
        annotation.format = default_format(kind, &picks);
    }
    annotation.kind = kind;
    annotation.line_offset = None;
    annotation.turn = None;
    annotation.along = along_of(kind, chosen, view, &picks, &found);
    if !kind.takes_arrows() {
        annotation.arrows = None;
    }
    // A hidden end where the new type takes one, the radius's half where it
    // stays a radius (mitcad#5481).
    if !kind.takes_hide_end() {
        annotation.hide_end = None;
    }
    annotation.other_half = false;
    annotation.reverse_a = false;
    annotation.reverse_b = false;
    // Its direction is a new one's: no reference edge (mitcad#5429).
    annotation.reference = None;
    annotation.picks = picks;
    Ok(())
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait DrawingAnnotationsLocal<K: Kernel> {
    /// The cut faces of one body of a section as the view shows them (in a
    /// detail's circle, beside breaks); the view's own when it shows that
    /// body alone or the body's projection fails.
    fn own_cuts(&self, view: &ViewAt<'_>, s: &Shown) -> Vec<CutFace>;

    /// Everything a click on a view can pick: each shown body's named
    /// edges (and their ends and a circle's centre), its round faces seen
    /// from the side or end on, and on a section the pieces of the cut
    /// lines of the planar faces its plane cuts (and their ends where no
    /// edge's end is seen, mitcad#1361); what the section takes away left
    /// out; and the silhouettes of its curved faces that are lines or
    /// circles (mitcad#1909).
    fn candidates(&self, view: &ViewAt<'_>) -> Vec<Candidate>;

    /// [`Self::candidates`], with every silhouette the view sees of its
    /// bodies' curved faces (mitcad#1909: those of other curves too, which
    /// are picked by their extreme points), each with its pick (the face
    /// and a point of the outline); one that lies on an edge's line is that
    /// edge's and none of them. Kept in the drawing cache by the view's
    /// bodies, spec and projection (mitcad#4888): a second pick on an
    /// unchanged view works them out no more.
    fn candidates_and_outlines(&self, view: &ViewAt<'_>) -> Arc<pick_cache::PickCandidates>;

    /// [`Self::candidates_and_outlines`] worked out, and whether they are
    /// all there (no body's geometry failed, nothing was cancelled), so
    /// that they may be kept. Goes on from a build of the view kept by
    /// `key` that a cancel stopped, and keeps what it worked out when a
    /// cancel stops it (mitcad#5041).
    fn made_candidates(&self, view: &ViewAt<'_>, key: u128) -> (pick_cache::PickCandidates, bool);

    /// The pick nearest a sheet point on a view, of what is wanted: a
    /// point within 2 mm of paper first, else an edge or a face within
    /// 3 mm; where the view shows it (its part nearest the click inside a
    /// detail's circle, beside a break's bands); only what the view draws
    /// (mitcad#3175, [`ClickDrawn`]; a snap takes any point). Of picks as
    /// near, the one the view draws as a visible line, then the one
    /// nearest the eye.
    fn pick_at(&self, view: &ViewAt<'_>, at: P2, want: Want) -> Option<Candidate>;

    /// [`DrawingAnnotationsOps::line_pick_at`] with how the view sees it
    /// (a free-form edge by its point nearest the click).
    fn line_at(&self, view: &ViewAt<'_>, at: P2) -> Option<Candidate>;

    /// [`Self::pick_at`] of a dimension's second pick when `from` (a sheet
    /// point) is its first's (mitcad#1909): a point, a corner or a snap
    /// also finds the extreme points of curves, of silhouettes always
    /// along the view's x and y, and with `from` those of circles and
    /// round faces too and along the line from it.
    fn pick_at_from(
        &self,
        view: &ViewAt<'_>,
        at: P2,
        want: Want,
        from: Option<P2>,
    ) -> Option<Candidate>;

    /// What a click for `want` chooses among: [`Self::candidates`], with
    /// the extreme points of curves where a point may be picked
    /// (mitcad#1909) and straight edges' middles for a snap (mitcad#1272).
    /// For a press held still (`held`, mitcad#3175), the rim points of
    /// circles and round faces along the view's x and y too, without a
    /// first pick.
    fn pickable(
        &self,
        view: &ViewAt<'_>,
        want: Want,
        from: Option<P2>,
        held: bool,
    ) -> Vec<Candidate>;

    /// What a plain click takes of `candidates` (mitcad#3175,
    /// [`ClickDrawn`]): the centre lines the view draws are found only when
    /// a centre lies within `within` (view mm) of the click at `q`.
    fn click_drawn<'a>(
        &self,
        view: &ViewAt<'_>,
        candidates: &'a [Candidate],
        q: P2,
        within: f64,
    ) -> ClickDrawn<'a>;

    /// Why the view does not draw a candidate where it lies nearest the
    /// view point `q` (mitcad#3499): an edge or its end or extreme point
    /// that lies there on a hidden line of a view without hidden lines or
    /// on a tangent line of a view without tangent edges, as the view's
    /// projection with every line ([`ViewAt::all_lines`]) has them. None
    /// for what the view draws there, and for an edge on no line of that
    /// projection either. A round face seen from the side (mitcad#3615)
    /// by its outlines wherever `q` is: none when one of them lies on a
    /// line the view draws (hidden ones with its hidden lines shown), else
    /// why where one lies on that projection's lines, hidden before
    /// tangent (its outline is what the part hides); none on no line.
    fn undrawn(&self, view: &ViewAt<'_>, c: &Candidate, q: P2) -> Option<Undrawn>;

    /// [`Self::undrawn`] of what [`undrawn_asked`] found to ask the lines
    /// near a pick about.
    fn undrawn_answer(&self, view: &ViewAt<'_>, ask: &UndrawnAsk) -> Option<Undrawn>;

    /// The name of the feature that made the round face (a cylinder or a
    /// torus) a pick is of or bounds (mitcad#3175: the hole whose centre,
    /// rim point, circle or seam it is), for the pick's words; none for a
    /// pick of no round face.
    fn round_feature(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Option<String>;

    /// The pick list of a press held still at a sheet point (mitcad#3190):
    /// every pick `want` takes within the click's reach there (a point
    /// within 2 mm of paper, an edge, a circle or a face within 3 mm; a
    /// round's centre for a point; the centre lines and centre pattern
    /// circles the view draws where the click finds them), where the view
    /// shows it, nearest first, then those drawn as visible lines, then
    /// those nearest the eye; one of each set the view sees as one
    /// ([`same_choice`]), at most [`MAX_CHOICES`].
    fn pick_choices(
        &self,
        view: &ViewAt<'_>,
        at: P2,
        want: Want,
        from: Option<P2>,
    ) -> Vec<Candidate>;

    /// The extreme points a click may pick (mitcad#1909) of what the view
    /// sees: of its silhouettes along the view's x and y (and from `from`,
    /// a view point, the farthest and the nearest), and with `from` (or
    /// with `rims`, for a held press's list, mitcad#3175) of its circles
    /// seen end on and round faces seen from the side likewise; those
    /// where a pick's point already is left out.
    fn extreme_candidates(
        &self,
        view: &ViewAt<'_>,
        candidates: &[Candidate],
        outlines: &[(ViewPick, SeenOutline)],
        from: Option<P2>,
        rims: bool,
    ) -> Vec<Candidate>;

    /// A silhouette picked (`outline`, mitcad#1909) as its view sees it
    /// now: of the face's silhouettes seen along the view's direction, the
    /// one nearest the point it was picked at; why not, when the face has
    /// none there any more.
    fn resolve_outline(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<SeenOutline, String>;

    /// A planar face the view sees face on with the view point `q` inside
    /// its outline (the one nearest the eye), picked at `q`: its pick the
    /// face with the point in the face's own coordinates (mitcad#1296, a
    /// datum label on the face).
    fn face_on_at(&self, view: &ViewAt<'_>, q: P2) -> Option<Candidate>;

    /// Where a drag by `delta` (sheet) takes a point picked on a planar
    /// face (`on_face`), in the face's own coordinates: on the face's
    /// plane (mitcad#1296); None for another pick.
    fn slid_on_face(&self, view: &ViewAt<'_>, pick: &ViewPick, delta: P2) -> Option<[f64; 2]>;

    /// How a view sees a pick now, found again by its name; why not, when
    /// it is gone (or, on a section, in front of its plane).
    fn resolve_found(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<Found, String>;

    /// [`Self::resolve_found`] of a pick of the body `s` itself (not of a
    /// line drawn for it, nor of a crossing) where the view draws the body
    /// at `placing` (mitcad#6999): on an angled section, as that leg shows
    /// it; why not, when it shows nothing of it.
    fn resolve_placed(
        &self,
        view: &ViewAt<'_>,
        s: &Shown,
        placing: &OnLeg<'_>,
        pick: &ViewPick,
    ) -> Result<Found, String>;

    /// The dimension picks choose (`"type": "dimension"`, mitcad#1272),
    /// `at` its placing click on the sheet: the same pick twice is one;
    /// one circle a diameter, one arc a radius, one round face seen from
    /// the side a diameter, one straight edge or one piece of a section's
    /// cut line (mitcad#1361) its length (from its start to its end; on a
    /// detail, between the ends the view draws, mitcad#4411); two
    /// lines along the two outlines of one round face seen from the side
    /// its diameter (mitcad#4356, [`round_outlines::across`]); two
    /// straight edges that are not parallel an angle,
    /// any other two a linear dimension, horizontal, vertical or aligned
    /// as the placing click chooses ([`annotate::placed_along`]; aligned
    /// on a pictorial view, where an angle is a linear one too). Refused
    /// when the picks lie on one point (never 0 mm), for a point alone,
    /// and for more than two picks. A diameter of a threaded face's own
    /// lines is the thread's (mitcad#4573, [`thread_picks::threaded`]).
    fn chosen_dimension(
        &self,
        view: &ViewAt<'_>,
        picks: Vec<ViewPick>,
        found: Vec<Found>,
        at: Option<P2>,
    ) -> Result<Chosen, String>;

    /// [`DrawingAnnotationsLocal::chosen_dimension`] of the picks as they
    /// are, a threaded face's as any other.
    fn chosen_as_picked(
        &self,
        view: &ViewAt<'_>,
        picks: Vec<ViewPick>,
        found: Vec<Found>,
        at: Option<P2>,
    ) -> Result<Chosen, String>;

    /// Why a datum label of this letter cannot go on a drawing, if it
    /// cannot: the model or another drawing has one (mitcad#717).
    fn datum_taken(&self, letter: &str, drawing: DrawingUid) -> Option<String>;

    /// A balloon on each parts list row's bodies a view shows (mitcad#725):
    /// the bodies the list counts (`bodies_seen`), on a straight edge of
    /// them the view draws as a visible line, the first one found, numbered
    /// from `first`. Their circles stand in one column right of the view's
    /// box, from its top down, in the order of their arrows' heights, so
    /// that they cover neither one another nor the view. A row whose bodies
    /// show no such edge gets none.
    fn balloons_for(&self, view: &ViewAt<'_>, levels: Levels, first: u32) -> Vec<ViewAnnotation>;

    fn add_text_note(
        &mut self,
        old: Drawing,
        c: AddAnnotationCommand,
        id: u32,
    ) -> Result<Value, ApiError>;

    /// A line or an arc on a sheet or in a view, or a text in a view,
    /// drawn outside the model (mitcad#729): its points given on the sheet,
    /// kept in the view's coordinates so that it moves, scales and turns
    /// with the view.
    fn add_sketch_item(
        &mut self,
        old: Drawing,
        c: AddAnnotationCommand,
        id: u32,
    ) -> Result<Value, ApiError>;

    /// A rectangle drawn outside the model (mitcad#4685): four lines from
    /// its two opposite corners given on the sheet, its sides along the
    /// sheet's axes, ids from `id` on, in one undo step. Each line has
    /// the command's pen; in a view, a corner's reference is kept by the
    /// two lines that meet there. The four are tied as one rectangle
    /// (mitcad#5357), the first line's id its own.
    fn add_sketch_rectangle(
        &mut self,
        old: Drawing,
        c: &AddAnnotationCommand,
        id: u32,
        si: usize,
        map: &ViewMap,
    ) -> Result<Value, ApiError>;

    /// A line, an arc or a text drawn outside the model changed: its
    /// points or place, pen, text, height, or moved by a drag
    /// (mitcad#729). A side of a rectangle given new points alone
    /// (mitcad#5357) is a line of its own from then on.
    fn edit_sketch_item(
        &mut self,
        old: Drawing,
        c: &EditAnnotationCommand,
        si: usize,
        view: Option<u32>,
    ) -> Result<Value, ApiError>;

    /// A drawn rectangle's corners set (mitcad#5357): `corners` its first
    /// and third corner on the sheet, given on any of its four sides; all
    /// four drawn anew along the sheet's axes, each keeping its id and
    /// pen, in one undo step. A corner left where it was keeps its
    /// reference, a moved one drops it; `refs`, one per corner, sets them.
    fn edit_sketch_rectangle(
        &mut self,
        old: Drawing,
        c: &EditAnnotationCommand,
        corners: [P2; 2],
        si: usize,
        view: Option<u32>,
    ) -> Result<Value, ApiError>;

    /// Where a view sees the points a drawn line's or arc's references
    /// stand for (mitcad#3323), view coordinates: one per point, None
    /// where it refers to nothing; Err with the first point whose
    /// reference is not found or not seen.
    fn drawn_points_found(
        &self,
        view: &ViewAt<'_>,
        item: &SketchItem,
    ) -> Result<Vec<Option<P2>>, usize>;

    /// A line or an arc drawn in a view as the view draws it now
    /// (mitcad#3323): through what its references find, or why it is
    /// drawn where it was placed (a reference that leads back to the item
    /// itself too, mitcad#6719).
    fn drawn_followed(&self, view: &ViewAt<'_>, item: &SketchItem) -> Result<SketchItem, String>;

    /// The references given for a new line's or arc's points, checked on
    /// its view (mitcad#3323): each a point of the model the view sees at
    /// that point.
    fn checked_refs(
        &self,
        drawing: &Drawing,
        si: usize,
        view: u32,
        item: &SketchItem,
        refs: &[Option<ViewPick>],
    ) -> Result<(), ApiError>;

    /// The circles of the pattern a circle picked on a view is one of
    /// (mitcad#729): those of its body, where the same occurrence places
    /// it, that the view sees end on, as large and where it shows them,
    /// picked as it was (edges or round faces); each centre once, the one
    /// picked first, the others along the view's x and then y.
    fn pattern_of(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<Vec<ViewPick>, String>;

    /// The sketch dimensions a view retrieves (mitcad#717): of the
    /// sketches that shape its bodies, those it sees square on, where it
    /// shows them (behind a section's plane, in a detail's circle, beside
    /// breaks); written by #702's engine. Each with its index in
    /// `sketches` and where it is placed (`retrieved_key`).
    ///
    /// A sketch's dimensions are in its component's coordinates: each
    /// placement of its shaped bodies the view shows (one per occurrence
    /// path) draws them where that placement puts them (mitcad#744), so a
    /// component placed twice gives them twice.
    fn retrieved_dimensions(
        &self,
        view: &ViewAt<'_>,
        sketches: &[(FeatureUid, SketchDimension)],
        units: WordUnits,
        defaults: &DrawingDefaults,
    ) -> Vec<((usize, [i64; 3]), Group)>;

    /// An annotation laid out on its view: its group and box, its value,
    /// its words on one line and a warning of its words (a fit code out of
    /// range, a datum referred to that no label has). `number`: a
    /// balloon's.
    #[allow(clippy::type_complexity)]
    fn lay_out_annotation(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: WordUnits,
        datums: &[&str],
        number: Option<&str>,
        defaults: &DrawingDefaults,
    ) -> Result<(annotate::Laid, Option<f64>, String, Option<String>), String>;

    /// A hole table laid out with its rows (its entry given its columns),
    /// its words on one line (its rows, `no holes`) and the warnings of
    /// finding its holes.
    fn lay_out_hole_table(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: Units,
        threads: &[super::drawing::ThreadOf],
        entry: &mut Value,
        sheet_scale: (&DrawingSheet, f64),
    ) -> Result<(annotate::Laid, String, Vec<String>), String>;

    /// Why a balloon has no number: no parts list on its sheet lists what
    /// it picks.
    fn unlisted(&self, annotation: &ViewAnnotation, reference: bool) -> String;

    /// A view's automatic centre marks: on each circle it sees end on that
    /// turns half way round at least (concentric ones once, the largest;
    /// mitcad#717: a half-cylinder hole's too), and a centreline on each
    /// round face it sees from the side whose ends turn half way round at
    /// least; inside a detail's circle, beside breaks and behind a
    /// section's plane; on a view without hidden lines, only of what it
    /// draws (mitcad#1286: not of the holes inside the part).
    fn automatic_marks(&self, view: &ViewAt<'_>) -> Vec<Group>;

    /// What [`Self::automatic_marks`] draws, worked out (view mm;
    /// mitcad#3526): the circles it marks (each centre once, with its
    /// largest radius) and the axes of the round faces it draws
    /// centrelines on, before they are joined.
    fn automatic_mark_parts(&self, view: &ViewAt<'_>) -> MarkParts;

    /// [`Self::automatic_mark_parts`] worked out from the view's bodies.
    fn mark_parts_of(&self, view: &ViewAt<'_>) -> MarkParts;

    /// The lines of the centre marks a view draws (mitcad#1338), sheet mm,
    /// each from its circle's centre outward, with the pick of that centre
    /// among `candidates`: its automatic marks while they are on, and its
    /// centre mark annotations' (each arm whole, as
    /// `annotate::center_mark_arms` gives it, over its dashes and gaps).
    fn center_mark_lines<'c>(
        &self,
        view: &ViewAt<'_>,
        candidates: &'c [Candidate],
    ) -> Vec<MarkLine<'c>>;

    /// A centre pattern annotation's circle as its view sees it now
    /// (mitcad#1693); why not, when its circles are gone or stand on no
    /// one circle.
    fn pattern_seen(
        &self,
        view: &ViewAt<'_>,
        pattern: &ViewAnnotation,
    ) -> Result<PatternSeen, String>;

    /// How a view sees a pick of a centre line or a centre pattern's
    /// circle it draws (mitcad#1693): a centre pattern's circle (its arc
    /// where it draws one) as a circle seen end on; a radial line from the
    /// pattern's centre out past the pick's circle, a centre mark's line
    /// from the circle's centre out past its rim, a centreline as drawn,
    /// as lines. Why not, when the annotation drawing it or a pick is gone.
    /// A line drawn in the view is worked out once (mitcad#6724).
    fn resolve_drawn(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        drawn: Drawn,
    ) -> Result<Found, String>;

    /// [`Self::resolve_drawn`] worked out now, whatever is kept.
    fn work_out_drawn(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        drawn: Drawn,
    ) -> Result<Found, String>;

    /// The centre lines a view draws as picks of their own (mitcad#1693):
    /// its centre marks' lines, its centre patterns' radial lines and its
    /// centrelines, each with its drawn line (view mm); with `circles`, its
    /// centre patterns' circles instead, and for a dimension the circles and
    /// arcs drawn in it (mitcad#6705).
    fn drawn_candidates(
        &self,
        view: &ViewAt<'_>,
        candidates: &[Candidate],
        circles: bool,
    ) -> Vec<Candidate>;

    /// Where the lines of each edge extension of two edges a view draws
    /// cross (mitcad#4117), as points of their own where the view shows
    /// them: the theoretical sharp corners a dimension picks.
    fn crossing_candidates(&self, view: &ViewAt<'_>) -> Vec<Candidate>;

    /// The centreline a view draws along the axis of a round face seen
    /// from the side (mitcad#4289, [`Drawn::AxisCenterline`]): the center
    /// mark annotation `mark`'s, else the view's automatic one through the
    /// pick's face; from the end beyond the face's axis start to the one
    /// beyond its end, its reach included.
    fn axis_centerline(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        mark: Option<u32>,
    ) -> Result<Found, String>;

    /// Why the circle of a centre mark line's pick has no centre mark the
    /// view draws (mitcad#4289: its automatic marks off and its center
    /// mark annotation deleted); fine when it has one.
    fn check_center_marked(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<(), String>;

    /// The ends of the centre lines a view draws (mitcad#4289) as points
    /// a dimension picks, where the view shows them: each arm's outer end
    /// of its centre marks, automatic and annotations, both ends of its
    /// centreline annotations, of its center mark annotations on round
    /// faces seen from the side and of its automatic centrelines (each
    /// end once, by the face whose axis ends nearest it); and both ends of
    /// the lines drawn in the view that refer to the model (mitcad#5003).
    fn center_end_candidates(&self, view: &ViewAt<'_>, candidates: &[Candidate]) -> Vec<Candidate>;

    /// The centre marks a view draws worked out into its frames
    /// (mitcad#4359, once a view): each centre and its arms' tips on the
    /// sheet, its automatic marks' while they are on and its shown center
    /// mark annotations' on circles seen end on (their own reach and the
    /// drawing's). An extension line of a dimension from a marked centre
    /// along an arm starts past its tip ([`annotate::extension_start`]).
    fn marks_drawn(&self, view: &ViewAt<'_>);

    /// [`Self::mark_parts_of`] with the names each part is drawn on
    /// (mitcad#5933), those hidden one by one still in.
    fn named_mark_parts(&self, view: &ViewAt<'_>) -> NamedMarks;

    /// [`DrawingAnnotationsOps::automatic_mark_at`].
    fn automatic_mark_near(&self, view: &ViewAt<'_>, at: P2, within: f64) -> Option<HiddenMark>;
}

/// An end of a centre line as the view sees it (mitcad#4289): of `line`
/// (a centre mark's from its centre out, a centreline's from its start),
/// a point; in the model in the view's plane through the line's own point.
fn line_end(view: &ViewAt<'_>, line: Found, point: PickPoint) -> Result<Found, String> {
    let Seen::Line(a, b) = line.seen else {
        return Err("its center line is not straight".to_owned());
    };
    let end = if point == PickPoint::Start { a } else { b };
    Ok(Found {
        seen: Seen::Point(end),
        at: in_view_plane(view, line.at, end),
    })
}

/// The line a centre line's pick stands for as a view sees it (a round
/// face's axis seen from the side, a centre mark's line, a centreline;
/// mitcad#5003), view mm, from its start to its end; None for anything
/// else or one seen as a point.
fn line_of(seen: Seen) -> Option<(P2, P2)> {
    let (a, b) = match seen {
        Seen::Line(a, b) | Seen::Axis { a, b, .. } => (a, b),
        _ => return None,
    };
    ((b[0] - a[0]).hypot(b[1] - a[1]) >= 1e-9).then_some((a, b))
}

/// How far `p` (view mm) lies along the line from `a` to `b` from `a`,
/// view mm (mitcad#5003).
fn distance_along(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]).max(1e-12);
    ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length
}

/// Where a view's pick lies on the sheet now (mitcad#5816, an end of a
/// leader or an offset between views): the point that stands for it, as
/// `drawing_pick` answers it (a point, a line's middle, a circle's centre,
/// a point along a centre line); why not, when it is gone.
pub(crate) fn pick_on_sheet<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<P2, String> {
    let found = DrawingAnnotationsLocal::resolve_found(doc, view, pick)?;
    Ok(view.placed.map.at(found.seen.point()))
}

/// The point `along` view mm from the start of the line a centre line's
/// pick finds (`line`; mitcad#5003, [`ViewPick::along`]), in the view and in
/// the model (in the view's plane through the line's own point).
fn point_along(view: &ViewAt<'_>, line: Found, along: f64) -> Result<Found, String> {
    let (a, b) = line_of(line.seen)
        .ok_or_else(|| "the center line it lies on is no longer seen as a line".to_owned())?;
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]);
    let p = [a[0] + d[0] / length * along, a[1] + d[1] / length * along];
    Ok(Found {
        seen: Seen::Point(p),
        at: in_view_plane(view, line.at, p),
    })
}

/// The model point the view sees at `p` (view mm) in its plane through
/// `through`.
fn in_view_plane(view: &ViewAt<'_>, through: Vec3, p: P2) -> Vec3 {
    let spec = &view.placed.spec;
    let seen = spec.project(through);
    mitcad_vec3::add(
        mitcad_vec3::add(through, mitcad_vec3::scale(spec.x_axis, p[0] - seen[0])),
        mitcad_vec3::scale(spec.y_axis(), p[1] - seen[1]),
    )
}

/// Of a view's automatic centrelines (`lines`, sheet mm, as
/// [`annotate::automatic_centerline_ends`] gives them), the one a round
/// face seen from the side (`face`) lies on (mitcad#4289), in view mm,
/// from its end beyond the face's axis start to the one beyond its end.
fn automatic_axis_line(map: &ViewMap, face: &Found, lines: &[(P2, P2)]) -> Option<Found> {
    let Seen::Axis { a, b, .. } = face.seen else {
        return None;
    };
    let (sa, sb) = (map.at(a), map.at(b));
    let d = [sb[0] - sa[0], sb[1] - sa[1]];
    // Within a micrometre of paper: the same axes, joined.
    let on = |p: P2, from: P2, to: P2| annotate::segment_distance(p, from, to) <= 1e-3;
    let &(p, q) = lines
        .iter()
        .find(|(from, to)| on(sa, *from, *to) && on(sb, *from, *to))?;
    let forward = (q[0] - p[0]) * d[0] + (q[1] - p[1]) * d[1] >= 0.0;
    let (p, q) = if forward { (p, q) } else { (q, p) };
    Some(Found {
        seen: Seen::Line(map.view_point(p), map.view_point(q)),
        at: face.at,
    })
}

impl<K: Kernel> DrawingAnnotationsLocal<K> for Document<K> {
    fn own_cuts(&self, view: &ViewAt<'_>, s: &Shown) -> Vec<CutFace> {
        let placed = view.placed;
        if view.shown.len() < 2 {
            return placed.projection.cuts.clone();
        }
        match self.body_in_view(view, s) {
            Ok(own) => own.cuts.clone(),
            Err(_) => placed.projection.cuts.clone(),
        }
    }

    fn candidates(&self, view: &ViewAt<'_>) -> Vec<Candidate> {
        self.candidates_and_outlines(view).candidates.clone()
    }

    fn candidates_and_outlines(&self, view: &ViewAt<'_>) -> Arc<pick_cache::PickCandidates> {
        let picks = view.picks.get_or_init(|| {
            let started = std::time::Instant::now();
            let key = pick_cache::pick_key(self, view);
            let cache = self.drawing_cache();
            if let Some(kept) = cache
                .pick_data(key)
                .and_then(|kept| kept.downcast::<pick_cache::PickCandidates>().ok())
            {
                if super::drawings::tracing() {
                    eprintln!(
                        "drawing-trace: picks of a view of {} bodies: {} from the cache, {:.1} ms",
                        view.shown.len(),
                        kept.candidates.len(),
                        started.elapsed().as_secs_f64() * 1e3
                    );
                }
                return kept;
            }
            let (made, complete) = self.made_candidates(view, key);
            let made = Arc::new(made);
            // Not kept when a body's geometry failed or a cancel stopped
            // them: asked again on the next pick.
            if complete && !self.monitor().is_some_and(|m| m.is_cancelled()) {
                cache.keep_pick_data(
                    key,
                    Arc::clone(&made) as Arc<mitcad_model_drawing::PickData>,
                );
            }
            if super::drawings::tracing() {
                eprintln!(
                    "drawing-trace: picks of a view of {} bodies: {} worked out{}, {:.1} ms",
                    view.shown.len(),
                    made.candidates.len(),
                    if complete { "" } else { " (not all)" },
                    started.elapsed().as_secs_f64() * 1e3
                );
            }
            made
        });
        Arc::clone(picks)
    }

    fn made_candidates(&self, view: &ViewAt<'_>, key: u128) -> (pick_cache::PickCandidates, bool) {
        let cache = self.drawing_cache();
        let partial = pick_cache::partial_key(key);
        // What a cancelled build of the view worked out (mitcad#5041).
        let (from, mut out, mut ends, mut outlines, mut lines, mut complete) = match cache
            .partial_picks(partial)
            .and_then(|kept| kept.downcast::<pick_cache::PartialPicks>().ok())
        {
            Some(kept) => (
                kept.bodies,
                kept.candidates.clone(),
                kept.ends.clone(),
                kept.outlines.clone(),
                kept.lines.clone(),
                kept.complete,
            ),
            None => (
                0,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                line_ends::LinePoints::default(),
                true,
            ),
        };
        // Where the time goes (mitcad#5041), for the trace: each kind of
        // work over all bodies, and each body's own.
        let mut phases = BuildPhases::default();
        let mut slowest: Vec<(usize, f64, usize)> = Vec::new();
        for (si, s) in view.shown.iter().enumerate().skip(from) {
            // A job's Cancel (the picks prepared in a job, mitcad#4888)
            // stops between bodies; what is done is kept for the next
            // build (mitcad#5041).
            if self.monitor().is_some_and(|m| m.is_cancelled()) {
                cache.keep_partial_picks(
                    partial,
                    Arc::new(pick_cache::PartialPicks {
                        bodies: si,
                        candidates: out.clone(),
                        ends: ends.clone(),
                        outlines: outlines.clone(),
                        lines: lines.clone(),
                        complete,
                    }) as Arc<mitcad_model_drawing::PickData>,
                );
                if super::drawings::tracing() {
                    eprintln!(
                        "drawing-trace: picks' build cancelled after {si} of {} bodies, kept",
                        view.shown.len()
                    );
                }
                complete = false;
                break;
            }
            let body_started = std::time::Instant::now();
            let body_from = out.len() + ends.len();
            let mut clock = std::time::Instant::now();
            let mut lap = |phase: &mut f64| {
                let now = std::time::Instant::now();
                *phase += (now - clock).as_secs_f64() * 1e3;
                clock = now;
            };
            // Where its own candidates start (mitcad#4888: a silhouette is
            // an edge's only of its own body, not measured against every
            // body's); all of them where the view shows it twice.
            let own_from = if view.shown[..si]
                .iter()
                .any(|o| o.body == s.body && o.path == s.path)
            {
                0
            } else {
                out.len()
            };
            let Ok(geometry) = self.shown_geometry(s) else {
                complete = false;
                continue;
            };
            lap(&mut phases.geometry);
            // Where the view draws it: once, or on each leg of an angled
            // section (mitcad#6999); a body left whole that a section takes
            // all away, nowhere.
            let placings = view.drawn_placings(self, s);
            let occurrence = (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone()));
            let pick = |edge: Option<&EdgeName>, face: Option<&FaceName>, point| ViewPick {
                body: s.body,
                occurrence: occurrence.clone(),
                edge: edge.cloned(),
                face: face.cloned(),
                point,
                on_face: None,
                on_cut: None,
                drawn: None,
                side: None,
                outline: None,
                extreme: None,
                bend: None,
                crossing: None,
                along: None,
                leg: None,
                tangent: None,
            };
            // The points of its edges that are no lines and no circles, to
            // see them on a circle where the view does (mitcad#5409).
            let sampled = curved_edges::points_by_edge(&geometry);
            // How the legs before show an edge: one on a bend, which two of
            // them draw in one place, is a pick once (mitcad#6999).
            let mut seen_before: Vec<(Option<PickPoint>, Seen)> = Vec::new();
            let lines_from = lines.count();
            for ((edge, curve), placing) in geometry
                .edges
                .iter()
                .flat_map(|edge| placings.iter().map(move |placing| (edge, placing)))
            {
                let on = sampled.get(edge).map(|points| {
                    curved_edges::on_circle_with(&geometry, edge, points, &placing.transform)
                });
                if placing.number() == 0 {
                    seen_before.clear();
                }
                let curve = placed_curve(curve, &placing.transform);
                let points: &[Option<PickPoint>] = match &curve {
                    CurveGeometry::Circle {
                        center,
                        normal,
                        radius,
                        start,
                        end,
                    } => {
                        // A whole circle has no ends to pick (mitcad#717).
                        if annotate::arc_sweep(*center, *normal, *radius, *start, *end)
                            >= TAU - 1e-9
                        {
                            &[None, Some(PickPoint::Center)]
                        } else {
                            &[
                                None,
                                Some(PickPoint::Start),
                                Some(PickPoint::End),
                                Some(PickPoint::Center),
                            ]
                        }
                    }
                    _ => &[None, Some(PickPoint::Start), Some(PickPoint::End)],
                };
                // Where a detail's circle cuts a straight edge, an arc or
                // a circle (mitcad#4411): points of their own.
                let cut: &[Option<PickPoint>] = match (&view.circle, &curve) {
                    (Some(_), CurveGeometry::Line { .. } | CurveGeometry::Circle { .. }) => {
                        &[Some(PickPoint::DetailStart), Some(PickPoint::DetailEnd)]
                    }
                    _ => &[],
                };
                let made_from = out.len();
                for point in points.iter().chain(cut) {
                    let Ok(found) = seen_edge_as(view, placing, &curve, *point, true, on.as_ref())
                    else {
                        continue;
                    };
                    if placings.len() > 1 {
                        if seen_before
                            .iter()
                            .any(|(p, seen)| p == point && same_place(seen, &found.seen))
                        {
                            continue;
                        }
                        seen_before.push((*point, found.seen));
                    }
                    out.push(Candidate {
                        pick: ViewPick {
                            leg: placing.pick_leg(),
                            ..pick(Some(edge), None, *point)
                        },
                        found,
                        line: None,
                    });
                }
                // The ends and the middle of its line where the view sees a
                // circle or an arc edge on (mitcad#7745).
                lines.add_edge(view, placing, &out[made_from..]);
            }
            lap(&mut phases.edges);
            // A Flat Pattern's bend lines (mitcad#2280): each whole and by
            // its ends, as a straight edge is.
            for line in self.bend_lines(s).unwrap_or_default() {
                let bend = mitcad_model_drawing::annotate::BendLinePick {
                    bend: line.bend,
                    piece: line.piece,
                };
                for point in [None, Some(PickPoint::Start), Some(PickPoint::End)] {
                    let picked = ViewPick {
                        bend: Some(bend),
                        ..pick(None, None, point)
                    };
                    if let Ok(found) = self.resolve_found(view, &picked) {
                        out.push(Candidate {
                            pick: picked,
                            found,
                            line: None,
                        });
                    }
                }
            }
            lap(&mut phases.bends);
            let edge_lines = lines.places(lines_from);
            for face in &geometry.cylinders {
                // One whose axis is a bend's is drawn by both legs in one
                // place (mitcad#6999).
                let mut before: Vec<Seen> = Vec::new();
                for placing in &placings {
                    let Some((found, _)) = seen_round(view, &geometry, face, placing) else {
                        continue;
                    };
                    if before.iter().any(|seen| same_place(seen, &found.seen)) {
                        continue;
                    }
                    before.push(found.seen);
                    let round = Candidate {
                        pick: ViewPick {
                            leg: placing.pick_leg(),
                            ..pick(None, Some(&face.face), None)
                        },
                        found,
                        line: None,
                    };
                    // The ends and the middles of its outlines (mitcad#7745).
                    lines.add_round(view, &geometry, face, placing, &round, &edge_lines);
                    out.push(round);
                }
            }
            // A torus face seen from the side (mitcad#1694: a fillet round
            // a turned part): its outline's arc either side of its axis.
            for (torus, placing) in geometry
                .tori
                .iter()
                .flat_map(|torus| placings.iter().map(move |placing| (torus, placing)))
            {
                for (side, found) in seen_torus(view, &geometry, torus, placing) {
                    out.push(Candidate {
                        pick: ViewPick {
                            side: Some(side),
                            leg: placing.pick_leg(),
                            ..pick(None, Some(&torus.face), None)
                        },
                        found,
                        line: None,
                    });
                }
            }
            lap(&mut phases.rounds);
            // The silhouettes of its curved faces (mitcad#1909): one on an
            // edge's line or a face's outline is that pick; lines and
            // circles are picked whole, as edges are, the others by their
            // extreme points.
            let spec = &view.placed.spec;
            for placing in &placings {
                let toward = mitcad_vec3::unit(body_direction(&placing.transform, spec.toward_eye));
                let Some(toward) = toward.filter(|_| !geometry.curved.is_empty()) else {
                    continue;
                };
                let found = silhouettes::body_silhouettes(self, s.body, &geometry, toward);
                lap(&mut phases.silhouettes);
                phases.curved += geometry.curved.len();
                phases.outlines_found +=
                    found.iter().map(|(_, curves)| curves.len()).sum::<usize>();
                for (face, curves) in found.iter() {
                    let Some(curved) = silhouettes::curved_face(&geometry, face) else {
                        continue;
                    };
                    for curve in curves {
                        let Some(seen) =
                            SeenOutline::of(curve, &placing.transform, spec, &curved.surface)
                        else {
                            continue;
                        };
                        let (middle, depth) = seen.middle();
                        let at = silhouettes::lift(spec, middle, depth);
                        if !placing.shows(view, at) || !view.sees(middle) {
                            continue;
                        }
                        let taken = out[own_from..].iter().any(|c: &Candidate| {
                            c.pick.body == s.body
                                && c.pick.path() == s.path.as_slice()
                                && c.pick.point.is_none()
                                && c.pick.on_cut.is_none()
                                && seen.lies_on(&c.found.seen, silhouettes::ON_EDGE)
                        });
                        if taken {
                            continue;
                        }
                        let picked = ViewPick {
                            outline: Some(body_point(&placing.transform, at)),
                            leg: placing.pick_leg(),
                            ..pick(None, Some(face), None)
                        };
                        if seen.whole {
                            out.push(Candidate {
                                pick: picked.clone(),
                                found: Found {
                                    seen: seen.seen,
                                    at,
                                },
                                line: None,
                            });
                        }
                        outlines.push((picked, seen));
                    }
                }
            }
            lap(&mut phases.outlines);
            if view.cut().is_some() {
                // Each piece of a planar face's cut line, picked at its
                // middle (mitcad#1361), and its ends.
                let cuts = self.own_cuts(view, s);
                let spec = &view.placed.spec;
                for face in &geometry.planes {
                    let Some(plane) = world_plane(face, &s.transform) else {
                        continue;
                    };
                    let lines: Vec<CutLine> = placings
                        .iter()
                        .flat_map(|placing| cut_lines(view, &cuts, face, placing))
                        .collect();
                    for (line, &(low, high)) in lines
                        .iter()
                        .flat_map(|line| line.pieces.iter().map(move |piece| (line, piece)))
                    {
                        let found = line.found(spec, low, high);
                        let (lying, leg) = view.lying_on_cut(found.at);
                        let piece = ViewPick {
                            on_cut: Some(plane.coordinates(lying)),
                            leg,
                            ..pick(None, Some(&face.face), None)
                        };
                        for (point, t) in [(PickPoint::Start, low), (PickPoint::End, high)] {
                            ends.push(Candidate {
                                pick: ViewPick {
                                    point: Some(point),
                                    ..piece.clone()
                                },
                                found: line.point(spec, t),
                                line: None,
                            });
                        }
                        out.push(Candidate {
                            pick: piece,
                            found,
                            line: None,
                        });
                    }
                }
                // Each piece of a round face's cut lines where the plane
                // runs along its axis (mitcad#4047: a cross hole), and its
                // ends, as a planar face's.
                let base_on = |placing: &OnLeg<'_>| ViewPick {
                    leg: placing.pick_leg(),
                    ..pick(None, None, None)
                };
                for (face, placing) in geometry
                    .cylinders
                    .iter()
                    .flat_map(|face| placings.iter().map(move |placing| (face, placing)))
                {
                    let base = base_on(placing);
                    for (piece, found, piece_ends) in
                        cross_holes::round_cut_candidates(view, &cuts, face, placing, &base)
                    {
                        ends.extend(piece_ends.into_iter().map(|(pick, found)| Candidate {
                            pick,
                            found,
                            line: None,
                        }));
                        out.push(Candidate {
                            pick: piece,
                            found,
                            line: None,
                        });
                    }
                }
                // Each piece of the circles where the plane cuts a torus
                // face through its axis or a sphere face (mitcad#4324: a
                // fillet round a turned part), and an arc's ends, as a
                // planar face's cut line. They stand for the torus' outline
                // arc seen from the side (mitcad#1694) where that lies on
                // one of them.
                for (face, round) in round_cuts::cut_rounds(&geometry) {
                    let pieces: Vec<round_cuts::ArcPiece> = placings
                        .iter()
                        .flat_map(|placing| {
                            round_cuts::round_arc_candidates(
                                view,
                                &cuts,
                                &face,
                                &round,
                                placing,
                                &base_on(placing),
                            )
                        })
                        .collect();
                    if pieces.is_empty() {
                        continue;
                    }
                    let centres: Vec<(P2, f64)> = pieces
                        .iter()
                        .filter_map(|(_, found, _)| match found.seen {
                            Seen::Circle { center, radius, .. } => Some((center, radius)),
                            _ => None,
                        })
                        .collect();
                    out.retain(|c| {
                        let Seen::Circle { center, radius, .. } = c.found.seen else {
                            return true;
                        };
                        !(c.pick.body == s.body
                            && c.pick.path() == s.path.as_slice()
                            && c.pick.face.as_ref() == Some(&face)
                            && c.pick.side.is_some()
                            && whole(&c.pick)
                            && centres.iter().any(|(q, r)| {
                                (q[0] - center[0]).hypot(q[1] - center[1]) <= PLANE_TOLERANCE
                                    && (r - radius).abs() <= PLANE_TOLERANCE
                            }))
                    });
                    for (piece, found, piece_ends) in pieces {
                        ends.extend(piece_ends.into_iter().map(|(pick, found)| Candidate {
                            pick,
                            found,
                            line: None,
                        }));
                        out.push(Candidate {
                            pick: piece,
                            found,
                            line: None,
                        });
                    }
                }
            }
            lap(&mut phases.cuts);
            let ms = body_started.elapsed().as_secs_f64() * 1e3;
            slowest.push((si, ms, (out.len() + ends.len()).saturating_sub(body_from)));
        }
        let ends_started = std::time::Instant::now();
        // A cut line's ends where no edge's end is seen (mitcad#1361: the
        // corners of a section's cut faces, beside a hole too), each once;
        // an edge's end there stays the pick it was. The points by where
        // they lie (mitcad#5041), not every end measured against every
        // candidate.
        let mut points = pick_cache::PointCells::default();
        for (i, c) in out.iter().enumerate() {
            if let Seen::Point(q) = c.found.seen {
                points.add(i, q);
            }
        }
        for end in ends {
            let p = end.found.seen.point();
            let taken = points.near(p).any(|i| {
                let Seen::Point(q) = out[i].found.seen else {
                    return false;
                };
                (q[0] - p[0]).hypot(q[1] - p[1]) <= 1e-6
            });
            if !taken {
                if let Seen::Point(q) = end.found.seen {
                    points.add(out.len(), q);
                }
                out.push(end);
            }
        }
        if super::drawings::tracing() {
            phases.trace(
                ends_started.elapsed().as_secs_f64() * 1e3,
                &mut slowest,
                from,
            );
        }
        (
            pick_cache::PickCandidates::new(out, outlines, lines),
            complete,
        )
    }

    fn pick_at(&self, view: &ViewAt<'_>, at: P2, want: Want) -> Option<Candidate> {
        self.pick_at_from(view, at, want, None)
    }

    fn line_at(&self, view: &ViewAt<'_>, at: P2) -> Option<Candidate> {
        let map = &view.placed.map;
        let q = map.view_point(at);
        let free = free_form_picks::nearest(self, view, q, annotate::PICK_REACH / map.scale);
        match (self.pick_at(view, at, Want::Edge), free) {
            // As near as one another: the edge the view sees as itself.
            (Some(c), Some((d, _))) if c.found.seen.distance(q) <= d + PICK_TIE / map.scale => {
                Some(c)
            }
            (c, free) => free.map(|(_, c)| c).or(c),
        }
    }

    fn pick_at_from(
        &self,
        view: &ViewAt<'_>,
        at: P2,
        want: Want,
        from: Option<P2>,
    ) -> Option<Candidate> {
        let map = &view.placed.map;
        let q = map.view_point(at);
        let reach = annotate::PICK_REACH / map.scale;
        let point_reach = annotate::POINT_REACH / map.scale;
        // A snap (mitcad#1272) goes to the nearest point, whatever its kind
        // and however it is drawn: points as near as one another are one
        // place there (the ends of edges seen on one another).
        let tie = if want == Want::Snap {
            1e-9
        } else {
            PICK_TIE / map.scale
        };
        let eye = view.placed.spec.toward_eye;
        let started = std::time::Instant::now();
        let candidates = self.pickable(view, want, from, false);
        let pickable_ms = started.elapsed().as_secs_f64() * 1e3;
        // Only what the view draws (mitcad#3175, GitHub mitcad/Mitcad#1098:
        // a hole's rim point beside its centre, its seam's point on its
        // rim); a press held still lists the rest. A snap of a line drawn
        // outside the model takes any point, as before.
        // What keeping them takes, of the time of what the view draws, for
        // the trace (mitcad#5041).
        let mut taken_ms = 0.0;
        let mut candidates: Vec<Candidate> = if want == Want::Snap {
            candidates
        } else {
            let drawn = self.click_drawn(view, &candidates, q, point_reach.max(reach));
            let taking = std::time::Instant::now();
            let keep: Vec<bool> = candidates.iter().map(|c| drawn.takes(c)).collect();
            taken_ms = taking.elapsed().as_secs_f64() * 1e3;
            candidates
                .into_iter()
                .zip(keep)
                .filter_map(|(c, keep)| keep.then_some(c))
                .collect()
        };
        // The ends of the lines drawn for circles seen edge on and round
        // faces seen from the side (mitcad#7745), corners as any other.
        let corners =
            self.candidates_and_outlines(view)
                .lines
                .offered(view, &candidates, want, q, false);
        let corner_picks: Vec<ViewPick> = corners.iter().map(|c| c.pick.clone()).collect();
        candidates.retain(|c| !corners.iter().any(|end| line_ends::gives_way(c, end)));
        candidates.extend(corners);
        let drawn_ms = started.elapsed().as_secs_f64() * 1e3 - pickable_ms;
        // The centres and tangent points of the circles and arcs drawn in
        // the view (mitcad#6705), for a dimension's clicks.
        let from_view = from.map(|f| map.view_point(f));
        let candidates = view_arcs::with_points(self, view, candidates, want, from_view, false);
        // Within reach first, so that a costlier test (a free-form edge's,
        // mitcad#3178) runs on the few within reach.
        let nearest = |keep: &dyn Fn(&Candidate) -> bool, within: f64| {
            let mut found: Vec<(f64, &Candidate)> = candidates
                .iter()
                .filter_map(|c| {
                    let d = c.found.seen.distance(q);
                    (d <= within && view.sees(c.found.seen.nearest(q))).then_some((d, c))
                })
                .filter(|(_, c)| keep(c))
                .collect();
            let best = found.iter().map(|(d, _)| *d).fold(f64::INFINITY, f64::min);
            found.retain(|(d, _)| *d <= best + tie);
            found
                .into_iter()
                .map(|(d, c)| {
                    let visible = view.on_visible(c.found.seen.nearest(q));
                    let depth = mitcad_vec3::dot(c.found.at, eye);
                    (visible, depth, d, c)
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then(a.1.total_cmp(&b.1))
                        .then(b.2.total_cmp(&a.2))
                })
                .map(|(.., c)| c.clone())
        };
        let is_point = |c: &Candidate| !whole(&c.pick);
        // The chord of a free-form edge drawn curved is no straight edge
        // (mitcad#3178).
        let is_line = |c: &Candidate| {
            whole(&c.pick)
                && matches!(c.found.seen, Seen::Line(..))
                && !free_form(self, view, &c.pick)
        };
        // What an angle is between: a straight edge, or a circle seen edge
        // on, which the view draws as a straight line (mitcad#6126).
        let is_straight =
            |c: &Candidate| whole(&c.pick) && straight_as_drawn(self, view, &c.pick, &c.found.seen);
        let is_round = |c: &Candidate| whole(&c.pick) && c.found.seen.is_round();
        // A centre mark's line (mitcad#1338): a click on a line of a centre
        // mark the view draws (its automatic ones, or a centre mark
        // annotation's) picks that circle's or arc's centre, so that a
        // corner is dimensioned to a hole's centre line. Only when no edge
        // or point is within reach (a round face seen from the side is
        // picked on its axis anyway).
        let center_line = || {
            let marks = self.center_mark_lines(view, &candidates);
            let (_, centre, [a, b]) = marks
                .into_iter()
                .filter_map(|m| Some((m.centre?, m.line)))
                .map(|(c, line)| (annotate::segment_distance(at, line[0], line[1]), c, line))
                .filter(|(d, ..)| *d <= annotate::PICK_REACH)
                .min_by(|x, y| x.0.total_cmp(&y.0))?;
            let mut centre = centre.clone();
            centre.line = Some([map.view_point(a), map.view_point(b)]);
            Some(centre)
        };
        // A section's line through a hole (mitcad#1362): a snap that finds
        // no point within reach goes onto the nearest centre line within
        // reach, a round face's axis seen from the side or a centre mark's
        // line, at the click's foot on it (the line shown with it).
        // The pick is that point by its distance along the line
        // (mitcad#5003, `along`), which a line or an arc drawn in the view
        // keeps as its reference and finds again as the model changes; a
        // drawn item's snap (`quadrants`) also goes onto a centreline
        // annotation's line. Where the line's pick cannot say so, the
        // centre or the face picked whole, as before.
        let on_centre_line = || {
            // Each line: the pick a click on it took before, the line as a
            // pick of its own, and the line on the sheet.
            let mut lines: Vec<(Candidate, ViewPick, [P2; 2])> = candidates
                .iter()
                .filter_map(|c| match c.found.seen {
                    Seen::Axis { a, b, .. } if whole(&c.pick) => {
                        Some((c.clone(), c.pick.clone(), [map.at(a), map.at(b)]))
                    }
                    _ => None,
                })
                .collect();
            lines.extend(
                self.center_mark_lines(view, &candidates)
                    .into_iter()
                    .filter_map(|m| Some((m.centre?.clone(), m.pick, m.line))),
            );
            if view.quadrants {
                lines.extend(
                    self.drawn_candidates(view, &candidates, false)
                        .into_iter()
                        .filter(|c| matches!(c.pick.drawn, Some(Drawn::Centerline { .. })))
                        .filter_map(|c| {
                            let [a, b] = c.line?;
                            let pick = c.pick.clone();
                            Some((c, pick, [map.at(a), map.at(b)]))
                        }),
                );
            }
            let (_, hit, line_pick, [a, b], foot) = lines
                .into_iter()
                .map(|(c, pick, [a, b])| {
                    let foot = Seen::Line(a, b).nearest(at);
                    (annotate::segment_distance(at, a, b), c, pick, [a, b], foot)
                })
                .filter(|(d, .., foot)| {
                    *d <= annotate::PICK_REACH && view.sees(map.view_point(*foot))
                })
                .min_by(|x, y| x.0.total_cmp(&y.0))?;
            let foot = map.view_point(foot);
            let along = self
                .resolve_found(view, &line_pick)
                .ok()
                .and_then(|line| line_of(line.seen))
                .map(|(s, e)| ViewPick {
                    along: Some(distance_along(s, e, foot)),
                    ..line_pick
                })
                .and_then(|pick| {
                    let found = self.resolve_found(view, &pick).ok()?;
                    let p = found.seen.point();
                    ((p[0] - foot[0]).hypot(p[1] - foot[1]) <= REF_NEAR).then_some(Candidate {
                        pick,
                        found,
                        line: None,
                    })
                });
            let mut hit = along.unwrap_or(hit);
            hit.found.seen = Seen::Point(foot);
            hit.line = Some([map.view_point(a), map.view_point(b)]);
            Some(hit)
        };
        // A line the view draws is its own straight edge's (mitcad#1691): a
        // round face seen from the side whose outline is that line (a
        // rounded tube's corner, its outline on the tube's long line beside
        // the edge where the round meets the flat) gives way to the straight
        // edge along that outline, drawn and within reach; a click on the
        // face's axis rather than its outline keeps the face (and a Radius
        // or a Diameter wants it anyway), unless the view draws a straight
        // edge along the axis there (mitcad#3615: a rounding's tangent edge
        // with the view's tangent edges shown, which lies over its axis
        // seen from that side): the click takes that line, as drawn.
        let own_edge = |c: Candidate| {
            let Seen::Axis { a, b, radius } = c.found.seen else {
                return c;
            };
            let d = [b[0] - a[0], b[1] - a[1]];
            let length = d[0].hypot(d[1]);
            if !whole(&c.pick) || length < 1e-12 {
                return c;
            }
            if annotate::segment_distance(q, a, b) <= radius / 2.0 {
                let near = VISIBLE_NEAR / map.scale;
                let off_axis = |p: P2| ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / length;
                return candidates
                    .iter()
                    .filter(|e| whole(&e.pick) && e.pick.edge.is_some())
                    .filter_map(|e| {
                        let Seen::Line(p, r) = e.found.seen else {
                            return None;
                        };
                        let foot = e.found.seen.nearest(q);
                        let distance = e.found.seen.distance(q);
                        (off_axis(p) <= near
                            && off_axis(r) <= near
                            && distance <= reach
                            && view.sees(foot)
                            && view.on_drawn_within(foot, near)
                            && !free_form(self, view, &e.pick))
                        .then(|| (mitcad_vec3::dot(e.found.at, eye), distance, e))
                    })
                    .max_by(|x, y| x.0.total_cmp(&y.0).then(y.1.total_cmp(&x.1)))
                    .map_or(c, |(.., e)| e.clone());
            }
            let outline = c.found.seen.nearest(q);
            let near = VISIBLE_NEAR / map.scale;
            candidates
                .iter()
                .filter(|e| whole(&e.pick) && e.pick.edge.is_some())
                .filter_map(|e| {
                    let Seen::Line(p, r) = e.found.seen else {
                        return None;
                    };
                    let along = [r[0] - p[0], r[1] - p[1]];
                    let long = along[0].hypot(along[1]);
                    let foot = e.found.seen.nearest(q);
                    let distance = e.found.seen.distance(q);
                    let parallel = long > 1e-12
                        && (d[0] * along[1] - d[1] * along[0]).abs() <= 1e-6 * length * long;
                    (parallel
                        && distance <= reach
                        && annotate::segment_distance(outline, p, r) <= near
                        && view.sees(foot)
                        && view.on_visible(foot))
                    .then(|| (mitcad_vec3::dot(e.found.at, eye), distance, e))
                })
                .max_by(|x, y| x.0.total_cmp(&y.0).then(y.1.total_cmp(&x.1)))
                .map_or(c, |(.., e)| e.clone())
        };
        // A centre line or a centre pattern's circle the view draws
        // (mitcad#1693): the nearest within reach, as it is drawn.
        let drawn_nearest = |circles: bool| {
            let mut drawn = self.drawn_candidates(view, &candidates, circles);
            // An angle's lines (mitcad#4500): an edge extension's line or
            // a line drawn in the view too.
            if !circles {
                drawn.extend(sheet_line_candidates(self, view));
            }
            drawn
                .into_iter()
                .filter_map(|c| {
                    let d = drawn_distance(&c, q);
                    let foot = match c.line {
                        Some([a, b]) => Seen::Line(a, b).nearest(q),
                        None => c.found.seen.nearest(q),
                    };
                    (d <= reach && view.sees(foot)).then_some((d, c))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        // A line drawn in the view that refers to the model (mitcad#5003),
        // as it is drawn: for a dimension's clicks only (Auto and Linear;
        // an angle's come with `drawn_nearest`).
        let view_line_nearest = || {
            if !view.crossings {
                return None;
            }
            sheet_line_candidates(self, view)
                .into_iter()
                .filter(|c| matches!(c.pick.drawn, Some(Drawn::ViewLine { .. })))
                .filter_map(|c| {
                    let d = drawn_distance(&c, q);
                    let foot = match c.line {
                        Some([a, b]) => Seen::Line(a, b).nearest(q),
                        None => c.found.seen.nearest(q),
                    };
                    (d <= reach && view.sees(foot)).then_some((d, c))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        // A circle or an arc drawn in the view that refers to the model
        // (mitcad#6705), for a dimension's clicks only.
        let view_arc_nearest = || view_arcs::nearest(self, view, q, reach);
        // The nearer of the model's pick and the one drawn, the model's
        // when they are as near.
        let either =
            |model: Option<Candidate>, drawn: Option<(f64, Candidate)>| match (model, drawn) {
                (Some(m), Some((d, c))) => {
                    if m.found.seen.distance(q) <= d + tie {
                        Some(m)
                    } else {
                        Some(c)
                    }
                }
                (m, d) => m.or(d.map(|(_, c)| c)),
            };
        // A point within reach first, unless an arc or a circle is nearer
        // the click than an edge's end (mitcad#1694: a small fillet's arc
        // lies within reach of its edges' ends almost everywhere, and a
        // click on it picks the arc); a centre stays the point it is. A
        // circle or an arc seen edge on is drawn as a straight line: close
        // to a corner on it the corner comes first, as on a straight edge
        // (mitcad#7653).
        let point_first = || {
            let point = nearest(&is_point, point_reach)?;
            // An extreme point (mitcad#1909) lies on its curve: a click near
            // it picks it, not the curve, however the click falls on the
            // screen's pixels. One that is a corner (mitcad#7745) is weighed
            // as a corner.
            if point.pick.point == Some(PickPoint::Center)
                || (point.pick.extreme.is_some() && !corner_picks.contains(&point.pick))
            {
                return Some(point);
            }
            let round = nearest(
                &|c: &Candidate| whole(&c.pick) && c.found.seen.is_circle(),
                reach,
            );
            match round {
                Some(round)
                    if round.found.seen.distance(q) + tie < point.found.seen.distance(q)
                        && !corner_before_edge_on(
                            &candidates,
                            &round.found.seen,
                            point.found.seen.point(),
                            q,
                            VISIBLE_NEAR / map.scale,
                            point_reach,
                        ) =>
                {
                    Some(round)
                }
                _ => Some(point),
            }
        };
        let chosen = match want {
            // A line drawn in the view (mitcad#5003) when nearer than the
            // model's, for a dimension's clicks.
            Want::Any => point_first()
                .or_else(|| {
                    let model = either(
                        nearest(&|c: &Candidate| whole(&c.pick), reach).map(own_edge),
                        view_line_nearest(),
                    );
                    // A circle or an arc drawn there (mitcad#6705): a linear
                    // dimension measures from its centre.
                    let model = either(model, view_arc_nearest());
                    // The line across a thread's end (mitcad#5472) when
                    // nearer, for a dimension's clicks: a straight line a
                    // linear dimension measures from.
                    let thread_end = view
                        .crossings
                        .then(|| thread_picks::nearest_end(self, view, q, reach))
                        .flatten();
                    either(model, thread_end)
                })
                .or_else(center_line),
            // The Dimension tool's Auto (mitcad#1693): as Any, a drawn line
            // its own edge's (mitcad#1691), or a centre pattern's circle
            // the view draws when nearer.
            // A thread's line the view draws (mitcad#4573) when nearer
            // still: its root line beside a bore's, its root circle; on
            // its crest line, which is the face's own, the face's pick
            // (`chosen_dimension` makes the thread's diameter of it).
            Want::Dimension => point_first()
                .or_else(|| {
                    let model = either(
                        nearest(&|c: &Candidate| whole(&c.pick), reach).map(own_edge),
                        drawn_nearest(true),
                    );
                    // A line drawn in the view (mitcad#5003) when nearer.
                    let model = either(model, view_line_nearest());
                    let thread = thread_picks::nearest(self, view, q, reach);
                    match (model, thread) {
                        (Some(m), Some((d, t))) => {
                            let md = match m.line {
                                Some([a, b]) if m.pick.drawn.is_some() => {
                                    annotate::segment_distance(q, a, b)
                                }
                                _ => m.found.seen.distance(q),
                            };
                            Some(if md <= d + tie { m } else { t })
                        }
                        (m, t) => m.or(t.map(|(_, t)| t)),
                    }
                })
                .or_else(center_line),
            Want::Round => either(nearest(&is_round, reach), drawn_nearest(true)),
            Want::Straight => either(nearest(&is_straight, reach), drawn_nearest(false)),
            Want::Point => nearest(&is_point, point_reach.max(reach))
                .or_else(|| {
                    // A circle's rim or a round face: its centre; of a
                    // circle or an arc drawn in the view too (mitcad#6705).
                    either(nearest(&is_round, reach), view_arc_nearest()).map(view_arcs::centre_of)
                })
                .or_else(center_line),
            Want::Line => nearest(&is_line, reach),
            // The right-click menu's round (mitcad#4285), one drawn in the
            // view too (mitcad#6705); a center mark's click, no dimension's,
            // takes none drawn.
            Want::Circle => either(nearest(&is_round, reach), view_arc_nearest()),
            Want::Snap => nearest(&is_point, point_reach.max(reach)).or_else(on_centre_line),
            // A datum label (mitcad#1296): as Any, else a planar face seen
            // face on under the click.
            Want::Datum => nearest(&is_point, point_reach)
                .or_else(|| nearest(&|c: &Candidate| whole(&c.pick), reach).map(own_edge))
                .or_else(|| self.face_on_at(view, q)),
            // The edge whose line Edit Line changes (mitcad#1546): an edge,
            // whole, whatever its curve.
            // A free-form edge is not its chord (mitcad#6952: `line_at`).
            Want::Edge => nearest(
                &|c: &Candidate| {
                    whole(&c.pick) && c.pick.edge.is_some() && !self.sees_free_form(view, &c.pick)
                },
                reach,
            ),
        };
        // Where a pick's time goes (mitcad#4888): its candidates with the
        // extreme points and crossings, what the view draws of them, the
        // nearest chosen.
        if super::drawings::tracing() {
            eprintln!(
                "drawing-trace: pick among {} candidates: pickable {pickable_ms:.1} ms, drawn \
                 {drawn_ms:.1} ms ({taken_ms:.1} ms of it keeping what the view draws), chosen \
                 {:.1} ms",
                candidates.len(),
                started.elapsed().as_secs_f64() * 1e3 - pickable_ms - drawn_ms
            );
        }
        chosen
    }

    fn pickable(
        &self,
        view: &ViewAt<'_>,
        want: Want,
        from: Option<P2>,
        held: bool,
    ) -> Vec<Candidate> {
        let map = &view.placed.map;
        let picks = self.candidates_and_outlines(view);
        let mut candidates = picks.candidates.clone();
        // The extreme points of curves are points too (mitcad#1909).
        if matches!(want, Want::Any | Want::Dimension | Want::Point | Want::Snap) {
            let from = from.map(|f| map.view_point(f));
            // Without a first pick, a held press or a quadrant's snap, the
            // outlines' along the view's axes alone: the same on every
            // pick, kept with the view's picks (mitcad#5041).
            if from.is_none() && !held && !view.quadrants && tangents::edge_normals(view).is_empty()
            {
                let extremes = picks.plain_extremes(|| {
                    self.extreme_candidates(view, &picks.candidates, &picks.outlines, None, false)
                });
                candidates.extend(extremes.iter().cloned());
            } else {
                let extremes =
                    self.extreme_candidates(view, &candidates, &picks.outlines, from, held);
                candidates.extend(extremes);
            }
        }
        // Where an edge extension's lines cross (mitcad#4117): a point a
        // dimension picks, the theoretical sharp corner of its edges; where
        // a point of the model lies there (a sharp corner), that point.
        // The ends of the centre lines the view draws too (mitcad#4289: a
        // centre mark's arm's outer end, a centreline's ends).
        if view.crossings && matches!(want, Want::Any | Want::Dimension | Want::Point) {
            let mut drawn_points = self.crossing_candidates(view);
            drawn_points.extend(self.center_end_candidates(view, &candidates));
            let crossings: Vec<Candidate> = drawn_points
                .into_iter()
                .filter(|x| {
                    let p = x.found.seen.point();
                    !candidates.iter().any(|c| {
                        !whole(&c.pick)
                            && matches!(c.found.seen, Seen::Point(_))
                            && (c.found.seen.point()[0] - p[0])
                                .hypot(c.found.seen.point()[1] - p[1])
                                <= 1e-6
                    })
                })
                .collect();
            candidates.extend(crossings);
        }
        if want == Want::Snap {
            // A line or an arc drawn outside the model snaps to straight
            // edges' middles too (mitcad#1272).
            let middles: Vec<Candidate> = candidates
                .iter()
                .filter(|c| whole(&c.pick) && matches!(c.found.seen, Seen::Line(..)))
                .map(|c| {
                    let mut middle = c.clone();
                    middle.pick.point = Some(PickPoint::Center);
                    middle.found.seen = Seen::Point(c.found.seen.point());
                    middle
                })
                .collect();
            candidates.extend(middles);
        }
        candidates
    }

    fn pick_choices(
        &self,
        view: &ViewAt<'_>,
        at: P2,
        want: Want,
        from: Option<P2>,
    ) -> Vec<Candidate> {
        let map = &view.placed.map;
        let q = map.view_point(at);
        let reach = annotate::PICK_REACH / map.scale;
        let point_reach = annotate::POINT_REACH / map.scale;
        let tie = PICK_TIE / map.scale;
        let eye = view.placed.spec.toward_eye;
        // Every one, those a plain click does not take too (mitcad#3175).
        let mut candidates = self.pickable(view, want, from, true);
        // The corners where circles and round faces end (mitcad#7745).
        let picks = self.candidates_and_outlines(view);
        let corners = picks.lines.offered(view, &candidates, want, q, true);
        candidates.retain(|c| !corners.iter().any(|end| line_ends::gives_way(c, end)));
        candidates.extend(corners);
        // The points of the circles and arcs drawn in the view
        // (mitcad#6705).
        let from_view = from.map(|f| map.view_point(f));
        let candidates = view_arcs::with_points(self, view, candidates, want, from_view, true);
        let is_line = |c: &Candidate| whole(&c.pick) && matches!(c.found.seen, Seen::Line(..));
        let is_round = |c: &Candidate| whole(&c.pick) && c.found.seen.is_round();
        // How far from the press a pick of what is wanted is taken, as a
        // click takes it; none: not wanted.
        let within = |c: &Candidate| -> Option<f64> {
            match want {
                Want::Any | Want::Dimension | Want::Datum => {
                    Some(if whole(&c.pick) { reach } else { point_reach })
                }
                Want::Round | Want::Circle => is_round(c).then_some(reach),
                Want::Line => is_line(c).then_some(reach),
                // A circle seen edge on too (mitcad#6126).
                Want::Straight => (whole(&c.pick)
                    && annotate::drawn_straight(&c.found.seen).is_some())
                .then_some(reach),
                Want::Point | Want::Snap => (!whole(&c.pick)).then_some(point_reach.max(reach)),
                Want::Edge => (whole(&c.pick) && c.pick.edge.is_some()).then_some(reach),
            }
        };
        // Each with how far it is, whether it lies on a visible line there
        // and how near the eye.
        let mut found: Vec<(f64, bool, f64, Candidate)> = Vec::new();
        let mut take = |c: Candidate, distance: f64, foot: P2| {
            if view.sees(foot) {
                let visible = view.on_visible(foot);
                let depth = mitcad_vec3::dot(c.found.at, eye);
                found.push((distance, visible, depth, c));
            }
        };
        for c in &candidates {
            let Some(limit) = within(c) else {
                continue;
            };
            let distance = c.found.seen.distance(q);
            // The chord of a free-form edge drawn curved is no straight edge
            // (mitcad#3178), nor a circle seen tilted (mitcad#6126), as for
            // the click; tested within reach only, being costlier.
            if distance <= limit
                && (!matches!(want, Want::Straight | Want::Line)
                    || straight_as_drawn(self, view, &c.pick, &c.found.seen))
            {
                take(c.clone(), distance, c.found.seen.nearest(q));
            }
        }
        // A point's click on a circle's rim or a round face takes its
        // centre.
        if want == Want::Point {
            for c in candidates.iter().filter(|c| is_round(c)) {
                let distance = c.found.seen.distance(q);
                if distance <= reach {
                    let mut centre = c.clone();
                    centre.pick.point = Some(PickPoint::Center);
                    centre.found.seen = Seen::Point(c.found.seen.point());
                    take(centre, distance, c.found.seen.nearest(q));
                }
            }
        }
        // The centre lines and centre pattern circles the view draws
        // (mitcad#1693), for what takes them.
        let drawn = match want {
            Want::Dimension | Want::Round => Some(true),
            Want::Straight => Some(false),
            _ => None,
        };
        if let Some(circles) = drawn {
            let mut lines = self.drawn_candidates(view, &candidates, circles);
            // An angle's lines too (mitcad#4500).
            if want == Want::Straight {
                lines.extend(sheet_line_candidates(self, view));
            }
            // A dimension's lines drawn in the view (mitcad#5003).
            if want == Want::Dimension && view.crossings {
                lines.extend(
                    sheet_line_candidates(self, view)
                        .into_iter()
                        .filter(|c| matches!(c.pick.drawn, Some(Drawn::ViewLine { .. }))),
                );
            }
            for c in lines {
                let distance = drawn_distance(&c, q);
                let foot = match c.line {
                    Some([a, b]) => Seen::Line(a, b).nearest(q),
                    None => c.found.seen.nearest(q),
                };
                if distance <= reach {
                    take(c, distance, foot);
                }
            }
        }
        // A linear dimension's lines drawn in the view (mitcad#5003).
        if want == Want::Any && view.crossings {
            for c in sheet_line_candidates(self, view)
                .into_iter()
                .filter(|c| matches!(c.pick.drawn, Some(Drawn::ViewLine { .. })))
            {
                let distance = drawn_distance(&c, q);
                let foot = match c.line {
                    Some([a, b]) => Seen::Line(a, b).nearest(q),
                    None => c.found.seen.nearest(q),
                };
                if distance <= reach {
                    take(c, distance, foot);
                }
            }
        }
        // The circles and arcs drawn in the view (mitcad#6705), for a linear
        // dimension and the right-click menu; for a point's click by their
        // centres. The Auto's, a radius's and a diameter's are above.
        if matches!(want, Want::Any | Want::Circle | Want::Point) {
            for (distance, c) in view_arcs::within(self, view, q, reach) {
                let foot = c.found.seen.nearest(q);
                let c = if want == Want::Point {
                    view_arcs::centre_of(c)
                } else {
                    c
                };
                take(c, distance, foot);
            }
        }
        // A thread's line the view draws (mitcad#4573), for the Dimension
        // tool's Auto.
        if want == Want::Dimension
            && let Some((distance, c)) = thread_picks::nearest(self, view, q, reach)
        {
            let foot = c.found.seen.nearest(q);
            take(c, distance, foot);
        }
        // The line across a thread's end (mitcad#5472), for a linear
        // dimension's clicks.
        if want == Want::Any
            && view.crossings
            && let Some((distance, c)) = thread_picks::nearest_end(self, view, q, reach)
        {
            let foot = c.found.seen.nearest(q);
            take(c, distance, foot);
        }
        // Where two edges the view draws cross (mitcad#4626): a point a
        // dimension measures from, which only this list offers.
        if view.crossings && matches!(want, Want::Any | Want::Dimension | Want::Point) {
            let within = if want == Want::Point {
                point_reach.max(reach)
            } else {
                point_reach
            };
            for c in edge_crossings::near(self, view, &candidates, &picks.lines, q, within) {
                let p = c.found.seen.point();
                let distance = c.found.seen.distance(q);
                take(c, distance, p);
            }
        }
        // Nearest first (those as near as the click's tie are as near),
        // then on a visible line, then nearest the eye.
        let bucket = |d: f64| (d / tie).floor();
        found.sort_by(|a, b| {
            bucket(a.0)
                .total_cmp(&bucket(b.0))
                .then(b.1.cmp(&a.1))
                .then(b.2.total_cmp(&a.2))
                .then(a.0.total_cmp(&b.0))
        });
        let mut out: Vec<Candidate> = Vec::new();
        for (.., c) in found {
            if out.len() >= MAX_CHOICES {
                break;
            }
            if !out.iter().any(|o| same_choice(o, &c, CHOICE_SAME)) {
                out.push(c);
            }
        }
        out
    }

    fn click_drawn<'a>(
        &self,
        view: &ViewAt<'_>,
        candidates: &'a [Candidate],
        q: P2,
        within: f64,
    ) -> ClickDrawn<'a> {
        let map = &view.placed.map;
        // Where its time goes (mitcad#5041), for the trace.
        let started = std::time::Instant::now();
        let whole_seen = |c: &Candidate, round: bool| {
            whole(&c.pick)
                && c.pick.drawn.is_none()
                && if round {
                    matches!(
                        c.found.seen,
                        Seen::Circle {
                            end_on: true,
                            arc: None,
                            ..
                        }
                    )
                } else {
                    c.pick.edge.is_some() && matches!(c.found.seen, Seen::Point(_))
                }
        };
        let end_on = candidates
            .iter()
            .filter(|c| whole_seen(c, false))
            .map(|c| c.pick.clone())
            .collect();
        let rims = candidates
            .iter()
            .filter(|c| whole_seen(c, true))
            .map(|c| c.pick.clone())
            .collect();
        // A seam the view sees along a line it draws where the click is
        // nearest it (a revolved body's outline); never one seen end on, nor
        // one whose end alone lies on a line, as a hole's seam ends on the
        // rim of the hole seen tilted (mitcad#6148): further along it the
        // view draws nothing.
        let along_a_line = |seen: &Seen| {
            let foot = seen.nearest(q);
            if !view.on_visible(foot) {
                return false;
            }
            if !matches!(seen, Seen::Line(..)) {
                return true;
            }
            let middle = seen.point();
            let on = [middle[0] - foot[0], middle[1] - foot[1]];
            let share = (annotate::PICK_REACH / map.scale / on[0].hypot(on[1]).max(1e-12)).min(1.0);
            view.on_visible([foot[0] + on[0] * share, foot[1] + on[1] * share])
        };
        let drawn_seams = candidates
            .iter()
            .filter(|c| {
                whole(&c.pick)
                    && seam(&c.pick)
                    && !matches!(c.found.seen, Seen::Point(_))
                    && along_a_line(&c.found.seen)
            })
            .map(|c| c.pick.clone())
            .collect();
        let seams_ms = started.elapsed().as_secs_f64() * 1e3;
        // The centre lines only when a centre is near the click: the
        // automatic marks are worked out from the whole view.
        let centre_near = candidates
            .iter()
            .any(|c| c.pick.point == Some(PickPoint::Center) && c.found.seen.distance(q) <= within);
        let centre_lines = centre_near.then(|| {
            let mut lines: Vec<[P2; 2]> = Vec::new();
            if view.center_marks {
                let (circles, axes) = self.automatic_mark_parts(view);
                for g in automatic_groups(&circles, &axes, map) {
                    for item in &g.items {
                        if let Item::Line { a, b, .. } = item {
                            lines.push([map.view_point(*a), map.view_point(*b)]);
                        }
                    }
                }
                // Each automatic centreline whole, its gaps and dots too
                // (mitcad#3526): a centre in a gap lies on it.
                lines.extend(
                    annotate::automatic_centerline_ends(&axes, map)
                        .into_iter()
                        .map(|(a, b)| [map.view_point(a), map.view_point(b)]),
                );
                // Each automatic centre mark's arms whole, over their gaps
                // and dots (mitcad#4238).
                for (c, r) in &circles {
                    let centre = map.at(*c);
                    if let Ok(arms) =
                        annotate::center_mark_arms(centre, r * map.scale, &CenterReach::default())
                    {
                        lines.extend(arms.map(|(_, tip)| [*c, map.view_point(tip)]));
                    }
                }
            }
            lines.extend(
                self.drawn_candidates(view, candidates, false)
                    .into_iter()
                    .filter_map(|c| c.line),
            );
            lines
        });
        let centres_ms = started.elapsed().as_secs_f64() * 1e3 - seams_ms;
        // The edges and their points within reach that lie there on a
        // hidden or a tangent line the view does not draw (mitcad#3499).
        // What is asked of an edge's point depends on that point alone, and
        // the ends of the edges that meet at a corner are one point: each
        // place is asked once (mitcad#5041: 1500 to 2600 edges near a click
        // on a view of threaded fasteners, a fifth to half a second on
        // every pick).
        let mut drawn_at: HashMap<[u64; 3], bool> = HashMap::new();
        let asks: Vec<(&Candidate, UndrawnAsk)> = candidates
            .iter()
            .filter(|c| c.found.seen.distance(q) <= within)
            .filter_map(|c| {
                undrawn_asked_by(view, c, q, &mut |p: P2, near: f64| {
                    *drawn_at
                        .entry(place_key(p, near))
                        .or_insert_with(|| view.on_drawn_within(p, near))
                })
                .map(|ask| (c, ask))
            })
            .collect();
        // The lines near all of them made at once (mitcad#4888: one
        // projection of the bodies near any of them, not one per edge of a
        // view of many bodies); each finds its own among them.
        if asks.len() > 1 {
            let points: Vec<P2> = asks.iter().flat_map(|(_, ask)| ask.points()).collect();
            let reach = asks.iter().map(|(_, ask)| ask.reach()).fold(0.0, f64::max);
            let picks = self.candidates_and_outlines(view);
            pick_cache::lines_near(self, view, &picks, &points, reach);
        }
        let asked = asks.len();
        // An edge's point's answer kept by its place; a round face's
        // depends on its outlines.
        let mut answers: HashMap<[u64; 3], bool> = HashMap::new();
        let mut answer = |ask: &UndrawnAsk| {
            if ask.round {
                return self.undrawn_answer(view, ask).is_some();
            }
            *answers
                .entry(place_key(ask.foot, ask.near))
                .or_insert_with(|| self.undrawn_answer(view, ask).is_some())
        };
        let mut undrawn = HashMap::<_, Vec<_>>::new();
        for (c, ask) in asks {
            if answer(&ask) {
                undrawn
                    .entry(pick_topology(&c.pick))
                    .or_default()
                    .push(&c.pick);
            }
        }
        let places = answers.len();
        if super::drawings::tracing() {
            let total = started.elapsed().as_secs_f64() * 1e3;
            eprintln!(
                "drawing-trace: pick's drawn lines: end on and seams {seams_ms:.1} ms, centre \
                 lines {centres_ms:.1} ms ({}), {asked} edges near on lines not drawn at \
                 {places} places {:.1} ms",
                if centre_lines.is_some() {
                    "a centre near"
                } else {
                    "no centre near"
                },
                total - seams_ms - centres_ms
            );
        }
        ClickDrawn {
            end_on,
            rims,
            drawn_seams,
            undrawn,
            centre_lines,
            near: VISIBLE_NEAR / map.scale,
        }
    }

    fn undrawn(&self, view: &ViewAt<'_>, c: &Candidate, q: P2) -> Option<Undrawn> {
        let ask = undrawn_asked(view, c, q)?;
        self.undrawn_answer(view, &ask)
    }

    fn undrawn_answer(&self, view: &ViewAt<'_>, ask: &UndrawnAsk) -> Option<Undrawn> {
        let UndrawnAsk {
            round,
            foot,
            near,
            ref outlines,
        } = *ask;
        // The view's lines with every line there, hidden and tangent ones
        // too: of the bodies that reach the points asked about
        // (mitcad#4888), made once for them (kept in the drawing cache;
        // [`Self::click_drawn`] makes those of all the edges near a click
        // at once). None when it cannot be made (a drawing drawn from the
        // cache only): the click takes the edge as before.
        let picks = self.candidates_and_outlines(view);
        let all = pick_cache::lines_near(self, view, &picks, &ask.points(), ask.reach())?;
        // A round face is left out where one of its outlines lies on the
        // lines of that projection (a pocket's rounding the part hides:
        // its outline on the pocket's hidden edge); on none of them, not
        // known why, taken as before.
        let (points, near) = match outlines {
            Some((sides, near)) => {
                let on_all = |p: P2| all.any_within(p, *near);
                let lying: Vec<P2> = sides
                    .iter()
                    .filter(|side| mostly(side, on_all))
                    .flatten()
                    .copied()
                    .collect();
                if lying.is_empty() {
                    return None;
                }
                (lying, *near)
            }
            None => (vec![foot], near),
        };
        let (mut hidden, mut tangent, mut left_out) = (false, false, false);
        // The lines the view's own choices leave out (mitcad#6952), among
        // these lines, which know nothing of them: their edges were taken
        // where nothing is drawn.
        let pens = Some(&view.placed.pens).filter(|pens| pens.hides_any());
        let tolerance = super::drawing_lines::line_tolerance(&view.placed.spec, all.polygonal());
        // Each line near any of the points (a line near two of them comes
        // twice: what it says is said again).
        let on_visible = points.iter().any(|p| {
            all.any_within_matching(*p, near, |e| {
                // As the view draws the lines of the line's body
                // (mitcad#5158: hidden and tangent lines chosen per body).
                let body = all.body_of(e);
                if pens.is_some_and(|pens| pens.leaves_out(&e.curve, body, tolerance)) {
                    left_out = true;
                    return false;
                }
                let (draws_hidden, draws_tangent) = (
                    view.placed.draws_hidden(body),
                    view.placed.draws_tangent(body),
                );
                match (e.visible, e.kind) {
                    // Hidden, tangent or not: undrawn without hidden lines.
                    (false, ViewEdgeKind::Smooth) => {
                        hidden |= !draws_hidden;
                        tangent |= !draws_tangent;
                    }
                    (false, _) => hidden |= !draws_hidden,
                    (true, ViewEdgeKind::Smooth) => tangent |= !draws_tangent,
                    // A thread's convention may draw its own line. The
                    // reason this edge is absent is unknown; keep it.
                    (true, _) => return true,
                }
                false
            })
        });
        if on_visible {
            return None;
        }
        // A round face the part hides is named so whether or not tangent
        // lines lie on its outline too: its outline is what is hidden.
        if round && hidden {
            Some(Undrawn::Hidden)
        } else if tangent {
            Some(Undrawn::Tangent)
        } else if hidden {
            Some(Undrawn::Hidden)
        } else if left_out {
            Some(Undrawn::LeftOut)
        } else {
            None
        }
    }

    fn round_feature(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Option<String> {
        let s = view
            .shown
            .iter()
            .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())?;
        let geometry = self.shown_geometry(s).ok()?;
        let round = |f: &FaceName| {
            geometry
                .cylinders
                .iter()
                .any(|c| c.face == *f || c.names.contains(f))
                || geometry
                    .tori
                    .iter()
                    .any(|t| t.face == *f || t.names.contains(f))
        };
        let face = match (&pick.face, &pick.edge) {
            (Some(face), _) => round(face).then_some(face),
            (None, Some(edge)) => edge.faces().iter().find(|&f| round(f)),
            _ => None,
        }?;
        self.feature(face.feature).map(|f| f.name.clone())
    }

    fn extreme_candidates(
        &self,
        view: &ViewAt<'_>,
        candidates: &[Candidate],
        outlines: &[(ViewPick, SeenOutline)],
        from: Option<P2>,
        rims: bool,
    ) -> Vec<Candidate> {
        use mitcad_vec3::vec2::{norm as len2, sub as sub2, unit as unit2};
        let spec = &view.placed.spec;
        let shown = |pick: &ViewPick| {
            view.shown
                .iter()
                .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
        };
        // Each pick tried, its body's placement, the direction of the view,
        // the point it gives, that point in the drawing's coordinates and
        // how far from square to the direction the curve runs there.
        let mut tried: Vec<(&ViewPick, OnLeg<'_>, P2, P2, Vec3, f64)> = Vec::new();
        let slant =
            |along: Option<P2>, d: P2| along.map_or(1.0, |t| (t[0] * d[0] + t[1] * d[1]).abs());
        for (pick, outline) in outlines {
            let Some(s) = shown(pick) else {
                continue;
            };
            let placing = view.placing_of(s, pick);
            let mut directions = AXES.to_vec();
            // Square to the first pick's straight edge (mitcad#4285).
            directions.extend(tangents::edge_normals(view));
            if let Some(f) = from {
                let (far, near) = outline.farthest_and_nearest(f);
                directions.extend(unit2(sub2(far, f)));
                directions.extend(unit2(sub2(f, near)));
            }
            for d in directions {
                let (p, depth) = outline.extreme(d);
                let at = silhouettes::lift(spec, p, depth);
                tried.push((pick, placing, d, p, at, slant(outline.along(p), d)));
            }
        }
        // With a first pick, a circle's and a round face's too; for a held
        // press's list along the view's x and y without one (mitcad#3175).
        // Square to a first pick's straight edge, their near and far tangent
        // points (mitcad#4285).
        let normals = tangents::edge_normals(view);
        // A drawn sketch item's snap: along the view's x and y, a circle's
        // or an arc's quadrants (mitcad#4685).
        if from.is_some() || rims || !normals.is_empty() || view.quadrants {
            for c in candidates {
                // A piece of a section's cut (mitcad#4324: a fillet's arc)
                // has its ends, no extreme point of its own.
                if !whole(&c.pick)
                    || c.pick.drawn.is_some()
                    || c.pick.outline.is_some()
                    || c.pick.on_cut.is_some()
                {
                    continue;
                }
                let mut directions = AXES.to_vec();
                directions.extend(normals.iter().copied());
                match c.found.seen {
                    Seen::Circle {
                        center,
                        end_on: true,
                        ..
                    } => {
                        if let Some(u) = from.and_then(|f| unit2(sub2(center, f))) {
                            directions.push(u);
                            directions.push([-u[0], -u[1]]);
                        }
                    }
                    Seen::Axis { a, b, radius } => {
                        if let Some(f) = from {
                            let n =
                                mitcad_vec3::vec2::perp(unit2(sub2(b, a)).unwrap_or([1.0, 0.0]));
                            let corners =
                                [1.0, -1.0].map(|k: f64| [n[0] * k * radius, n[1] * k * radius]);
                            let far = [a, b]
                                .into_iter()
                                .flat_map(|e| corners.map(|o| [e[0] + o[0], e[1] + o[1]]))
                                .max_by(|x, y| len2(sub2(*x, f)).total_cmp(&len2(sub2(*y, f))));
                            directions.extend(far.and_then(|p| unit2(sub2(p, f))));
                            directions.extend(unit2(sub2(f, c.found.seen.nearest(f))));
                        }
                    }
                    _ => continue,
                }
                let Some(s) = shown(&c.pick) else {
                    continue;
                };
                let placing = view.placing_of(s, &c.pick);
                let q = c.found.seen.point();
                for d in directions {
                    let p = c.found.seen.extreme(d);
                    let shift = silhouettes::in_plane(spec, sub2(p, q));
                    let at = mitcad_vec3::add(c.found.at, shift);
                    tried.push((&c.pick, placing, d, p, at, slant(c.found.seen.along(p), d)));
                }
            }
        }
        // Of the directions that give one point, the one the curve runs
        // square to there: the top of an arc that ends at its top is its
        // extreme point along y, not along x, which only reaches its end.
        // The points of the candidates and of those found, by where they
        // lie (mitcad#4888: every point found was measured against every
        // candidate, seconds on a view of tens of thousands).
        let mut points = pick_cache::PointCells::default();
        for (i, c) in candidates.iter().enumerate() {
            if !whole(&c.pick) {
                points.add(i, c.found.seen.point());
            }
        }
        let mut kept = pick_cache::PointCells::default();
        let mut out: Vec<(Candidate, f64)> = Vec::new();
        for (pick, placing, d, p, at, slanted) in tried {
            if !view.sees(p) || !placing.shows(view, at) {
                continue;
            }
            // A pick's point there stands for it.
            let there = |q: P2| len2(sub2(q, p)) <= 1e-7;
            if points
                .near(p)
                .any(|i| there(candidates[i].found.seen.point()))
            {
                continue;
            }
            // The first found there, as the list holds them.
            let same = kept
                .near(p)
                .filter(|&i| there(out[i].0.found.seen.point()))
                .min();
            if same.is_some_and(|i| out[i].1 <= slanted + 1e-9) {
                continue;
            }
            let direction = body_direction(&placing.transform, silhouettes::in_plane(spec, d));
            let Some(toward) = mitcad_vec3::unit(direction) else {
                continue;
            };
            let found = Candidate {
                pick: ViewPick {
                    extreme: Some(toward),
                    ..pick.clone()
                },
                found: Found {
                    seen: Seen::Point(p),
                    at,
                },
                line: None,
            };
            // Kept where it lies now (one replaced may lie in the next
            // cell; where it lay before, it is measured and not taken).
            match same {
                Some(i) => {
                    out[i] = (found, slanted);
                    kept.add(i, p);
                }
                None => {
                    kept.add(out.len(), p);
                    out.push((found, slanted));
                }
            }
        }
        out.into_iter().map(|(c, _)| c).collect()
    }

    fn resolve_outline(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<SeenOutline, String> {
        let gone = || {
            "the outline of a curved face it was picked on is gone: the view no longer sees the \
             face turn away there"
                .to_owned()
        };
        let s = view.placement(pick.body, pick.path()).ok_or_else(|| {
            "the view does not show the body the outline was picked on".to_owned()
        })?;
        let (Some(face), Some(point)) = (&pick.face, pick.outline) else {
            return Err("an outline is a pick of a curved face with a point of it".to_owned());
        };
        let geometry = self.shown_geometry(s)?;
        let curved = silhouettes::curved_face(&geometry, face).ok_or_else(gone)?;
        let spec = &view.placed.spec;
        // Where the view draws that point of it (mitcad#6999).
        let transform = view.placing_at(s, s.transform.apply_point(point)).transform;
        let toward =
            mitcad_vec3::unit(body_direction(&transform, spec.toward_eye)).ok_or_else(gone)?;
        let found = silhouettes::body_silhouettes(self, s.body, &geometry, toward);
        let q = spec.project(transform.apply_point(point));
        found
            .iter()
            .filter(|(f, _)| *f == curved.face)
            .flat_map(|(_, curves)| curves.iter())
            .filter_map(|curve| SeenOutline::of(curve, &transform, spec, &curved.surface))
            .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
            .ok_or_else(gone)
    }

    fn face_on_at(&self, view: &ViewAt<'_>, q: P2) -> Option<Candidate> {
        if !view.sees(q) {
            return None;
        }
        let spec = &view.placed.spec;
        let eye = spec.toward_eye;
        let mut best: Option<(f64, Candidate)> = None;
        for s in &view.shown {
            let Ok(owned) = self.shown_shape(s) else {
                continue;
            };
            let shape = &owned;
            // The kernel's planar faces as they are now (a click inside a
            // face is rarer than one on an edge: not worth a cache).
            let Ok(surfaces) = self.kernel().face_geometries(shape) else {
                continue;
            };
            let planes = surfaces.into_iter().filter_map(|(names, surface)| {
                let SurfaceGeometry::Plane { origin, normal } = surface else {
                    return None;
                };
                let face = names.first()?.parse::<FaceName>().ok()?;
                Some(FlatFace {
                    names: vec![face.clone()],
                    face,
                    origin,
                    normal: mitcad_vec3::unit(normal)?,
                })
            });
            let placings = view.drawn_placings(self, s);
            let planes: Vec<FlatFace> = planes.collect();
            for (face, placing) in planes
                .iter()
                .flat_map(|face| placings.iter().map(move |placing| (face, placing)))
            {
                let Some(plane) = world_plane(face, &placing.transform) else {
                    continue;
                };
                if mitcad_vec3::dot(plane.normal, eye).abs() < 1.0 - 1e-6 {
                    continue;
                }
                let depth = mitcad_vec3::dot(plane.origin, eye);
                if best.as_ref().is_some_and(|(d, _)| *d >= depth) {
                    continue;
                }
                let Ok(boundary) = self.kernel().face_boundary(shape, &face.face) else {
                    continue;
                };
                let outline: Vec<Vec<P2>> = boundary
                    .iter()
                    .map(|(_, curve)| {
                        curve3_points(curve)
                            .into_iter()
                            .map(|p| spec.project(placing.transform.apply_point(p)))
                            .collect()
                    })
                    .collect();
                if !inside_outline(q, &outline) {
                    continue;
                }
                // The click on the face's plane, in the face's own
                // coordinates.
                let at = mitcad_vec3::add(
                    mitcad_vec3::add(
                        mitcad_vec3::scale(spec.x_axis, q[0]),
                        mitcad_vec3::scale(spec.y_axis(), q[1]),
                    ),
                    mitcad_vec3::scale(eye, depth),
                );
                // Only where a leg of a longer section line shows it
                // (mitcad#6999), or a section what it leaves whole.
                if placing.by_parts() && !placing.shows(view, at) {
                    continue;
                }
                let on = plane.coordinates(at);
                let occurrence = (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone()));
                best = Some((
                    depth,
                    Candidate {
                        pick: ViewPick {
                            body: s.body,
                            occurrence,
                            edge: None,
                            face: Some(face.face.clone()),
                            point: None,
                            on_face: Some(on),
                            on_cut: None,
                            drawn: None,
                            side: None,
                            outline: None,
                            extreme: None,
                            bend: None,
                            crossing: None,
                            along: None,
                            leg: placing.pick_leg(),
                            tangent: None,
                        },
                        found: Found {
                            seen: Seen::Point(spec.project(at)),
                            at,
                        },
                        line: None,
                    },
                ));
            }
        }
        best.map(|(_, c)| c)
    }

    fn slid_on_face(&self, view: &ViewAt<'_>, pick: &ViewPick, delta: P2) -> Option<[f64; 2]> {
        let on = pick.on_face?;
        let face = pick.face.as_ref()?;
        let s = view
            .shown
            .iter()
            .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())?;
        let owned = self.shown_shape(s).ok()?;
        let shape = &owned;
        let SurfaceGeometry::Plane { origin, normal } =
            self.kernel().face_geometry(shape, face).ok()?
        else {
            return None;
        };
        let flat = FlatFace {
            face: face.clone(),
            names: vec![face.clone()],
            origin,
            normal: mitcad_vec3::unit(normal)?,
        };
        // Where the view draws the face at that point (mitcad#6999).
        let lying = world_plane(&flat, &s.transform)?.point(on);
        let plane = world_plane(&flat, &view.placing_at(s, lying).transform)?;
        let spec = &view.placed.spec;
        // The drag on the sheet, in the model: along the view's axes, at
        // the paper's scale, onto the face's plane.
        let scale = view.placed.map.scale;
        let shift = mitcad_vec3::add(
            mitcad_vec3::scale(spec.x_axis, delta[0] / scale),
            mitcad_vec3::scale(spec.y_axis(), delta[1] / scale),
        );
        let moved = mitcad_vec3::add(plane.point(on), shift);
        let off = mitcad_vec3::dot(sub3(moved, plane.origin), plane.normal);
        Some(plane.coordinates(mitcad_vec3::add(
            moved,
            mitcad_vec3::scale(plane.normal, -off),
        )))
    }

    fn resolve_found(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<Found, String> {
        // The near or the far side of a round (mitcad#7829): the round
        // whole. Its contact point is known with the other pick and the
        // direction only (`tangent_sides::bound`).
        if pick.tangent.is_some() {
            return self.resolve_found(view, &pick.without_side());
        }
        // A point along a centre line (mitcad#5003): the line as the view
        // sees it now, and the point that far along it from its start.
        if let Some(along) = pick.along {
            pick.check_along()?;
            let line = self.resolve_found(
                view,
                &ViewPick {
                    along: None,
                    ..pick.clone()
                },
            )?;
            return point_along(view, line, along);
        }
        // Where two edges the view draws cross (mitcad#4626).
        if pick.crossing.is_some() {
            return edge_crossings::resolve(self, view, pick);
        }
        // A centre line or a centre pattern's circle the view draws
        // (mitcad#1693).
        if let Some(drawn) = pick.drawn {
            return self.resolve_drawn(view, pick, drawn);
        }
        let s = view.placement(pick.body, pick.path()).ok_or_else(|| {
            let at = pick
                .occurrence
                .as_ref()
                .map_or(String::new(), |p| format!(" in {p}"));
            format!("the view does not show the body {}{at}", pick.body)
        })?;
        // On an angled section, on the leg it was picked on, else on the
        // first that shows it (mitcad#6999).
        let mut why: Option<String> = None;
        for placing in view.placings_for(s, pick) {
            match self.resolve_placed(view, s, &placing, pick) {
                Ok(found) => return Ok(found),
                // What lies beyond a leg's depth is said so, not that the
                // other legs do not show it.
                Err(e) => {
                    let first = why.as_deref().is_none_or(|w| w == ANOTHER_LEG);
                    if first || e.contains("beyond the section's depth") {
                        why = Some(e);
                    }
                }
            }
        }
        Err(why.unwrap_or_default())
    }

    fn resolve_placed(
        &self,
        view: &ViewAt<'_>,
        s: &Shown,
        placing: &OnLeg<'_>,
        pick: &ViewPick,
    ) -> Result<Found, String> {
        let spec = &view.placed.spec;
        // An outline's leg is the one that shows the point it was picked at
        // (mitcad#6999).
        if let Some(point) = pick.outline
            && view.placing_at(s, s.transform.apply_point(point)).number() != placing.number()
        {
            return Err(ANOTHER_LEG.to_owned());
        }
        if view.takes_whole(self, s) {
            return Err("the body lies in front of the section's plane".to_owned());
        }
        // Where a detail's circle cuts an edge (mitcad#4411) is a point of
        // an edge only.
        if pick.point.is_some_and(PickPoint::on_detail_circle) && pick.edge.is_none() {
            return Err(
                "where a detail's circle cuts an edge is picked by the edge alone".to_owned(),
            );
        }
        // A Flat Pattern's bend line (mitcad#2280): where its bend lies
        // now, or a point of it.
        if let Some(bend) = pick.bend {
            let line = self
                .bend_lines(s)?
                .into_iter()
                .find(|l| l.bend == bend.bend && l.piece == bend.piece)
                .ok_or_else(|| {
                    format!(
                        "the bend line it was picked on is gone from the Flat Pattern of {}",
                        s.name
                    )
                })?;
            let (a, b) = (spec.project(line.start), spec.project(line.end));
            let middle = line.middle();
            return Ok(match pick.point {
                Some(PickPoint::Start) => Found {
                    seen: Seen::Point(a),
                    at: line.start,
                },
                Some(PickPoint::End) => Found {
                    seen: Seen::Point(b),
                    at: line.end,
                },
                Some(PickPoint::Center) => Found {
                    seen: Seen::Point(spec.project(middle)),
                    at: middle,
                },
                Some(PickPoint::DetailStart | PickPoint::DetailEnd) => {
                    return Err(
                        "where a detail's circle cuts an edge is picked by the edge alone"
                            .to_owned(),
                    );
                }
                None => Found {
                    seen: match line.seen_arc(|p| spec.project(p)) {
                        // An arc of a curved fold's crease (mitcad#6787).
                        Some((center, radius, [start, end])) => Seen::Circle {
                            center,
                            radius,
                            end_on: true,
                            across: [1.0, 0.0],
                            arc: Some((start, end)),
                        },
                        None => Seen::Line(a, b),
                    },
                    at: middle,
                },
            });
        }
        // A Flat Pattern's developed solid on its view (mitcad#2280).
        let owned = self.shown_shape(s)?;
        let shape = &owned;
        // An extreme point (mitcad#1909): of what the rest of the pick
        // names as the view sees it now, the point furthest along its
        // direction.
        if let Some(toward) = pick.extreme {
            let d = silhouettes::view_direction(spec, placing.transform.apply_vector(toward))
                .ok_or_else(|| {
                    "an extreme point's direction is the view's own: nothing lies furthest that \
                     way"
                    .to_owned()
                })?;
            let rest = ViewPick {
                extreme: None,
                ..pick.clone()
            };
            if rest.outline.is_some() {
                let (p, depth) = self.resolve_outline(view, &rest)?.extreme(d);
                return Ok(Found {
                    seen: Seen::Point(p),
                    at: silhouettes::lift(spec, p, depth),
                });
            }
            let found = self.resolve_placed(view, s, placing, &rest)?;
            let p = found.seen.extreme(d);
            let q = found.seen.point();
            let shift = silhouettes::in_plane(spec, [p[0] - q[0], p[1] - q[1]]);
            return Ok(Found {
                seen: Seen::Point(p),
                at: mitcad_vec3::add(found.at, shift),
            });
        }
        if let Some(edge) = &pick.edge {
            let curve = self
                .kernel()
                .edge_geometry(shape, edge)
                .map_err(|_| format!("the edge {edge} of {} is gone", s.name))?;
            // An edge that is no line and no circle, seen on a circle
            // (mitcad#5409): its points with the body's geometry.
            let on = match (&curve, pick.point) {
                (CurveGeometry::Other { .. }, None) => {
                    self.shown_geometry(s).ok().and_then(|geometry| {
                        curved_edges::on_circle(&geometry, edge, &placing.transform)
                    })
                }
                _ => None,
            };
            return seen_edge(
                view,
                placing,
                &placed_curve(&curve, &placing.transform),
                pick.point,
                on.as_ref(),
            )
            .map_err(|e| format!("the edge {edge} of {}: {e}", s.name));
        }
        // A silhouette of a curved face (mitcad#1909): the face's outline
        // nearest the point it was picked at.
        if pick.outline.is_some() {
            let outline = self.resolve_outline(view, pick)?;
            let (middle, depth) = outline.middle();
            let at = silhouettes::lift(spec, middle, depth);
            // A circle's centre (a point picked on its rim).
            return Ok(match (pick.point, outline.seen) {
                (Some(PickPoint::Center), Seen::Circle { center, .. }) => {
                    let shift = [center[0] - middle[0], center[1] - middle[1]];
                    Found {
                        seen: Seen::Point(center),
                        at: mitcad_vec3::add(at, silhouettes::in_plane(spec, shift)),
                    }
                }
                _ => Found {
                    seen: outline.seen,
                    at,
                },
            });
        }
        let face = pick
            .face
            .as_ref()
            .ok_or_else(|| "a pick is a body's edge or face".to_owned())?;
        let surface = self
            .kernel()
            .face_geometry(shape, face)
            .map_err(|_| format!("the face {face} of {} is gone", s.name))?;
        // A point on a planar face (mitcad#1296: a datum label on it): where
        // the face's own coordinates put it now, seen as a point.
        if let Some(on) = pick.on_face {
            let SurfaceGeometry::Plane { origin, normal } = surface else {
                return Err(format!("the face {face} of {} is not planar", s.name));
            };
            let flat = FlatFace {
                face: face.clone(),
                names: vec![face.clone()],
                origin,
                normal: mitcad_vec3::unit(normal)
                    .ok_or_else(|| format!("the face {face} has no normal"))?,
            };
            let plane = world_plane(&flat, &s.transform)
                .ok_or_else(|| format!("the face {face} of {} has no plane", s.name))?;
            let lying = plane.point(on);
            // On an angled section, as the leg that shows it draws it
            // (mitcad#6999).
            if view.placing_at(s, lying).number() != placing.number() {
                return Err(ANOTHER_LEG.to_owned());
            }
            let at = placing.drawn(lying);
            return Ok(Found {
                seen: Seen::Point(view.placed.spec.project(at)),
                at,
            });
        }
        let geometry = self.shown_geometry(s)?;
        let found = match surface {
            // A piece of the circles where a section's plane cuts a torus
            // face through its axis or a sphere face, or one of its ends
            // (mitcad#4324: a fillet round a turned part).
            SurfaceGeometry::Torus { .. } | SurfaceGeometry::Sphere { .. }
                if pick.on_cut.is_some() =>
            {
                let round = round_cuts::CutRound::of(&surface)
                    .ok_or_else(|| "the rounded face has no axis".to_owned())?;
                return round_cuts::round_arc_found(
                    view,
                    &self.own_cuts(view, s),
                    &round,
                    placing,
                    &s.transform,
                    pick,
                );
            }
            // A piece of a round face's cut line on a section, or one of
            // its ends (mitcad#4047: a cross hole cut along its axis).
            SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            } if pick.on_cut.is_some() => {
                let round = RoundFace {
                    face: face.clone(),
                    names: geometry
                        .cylinder(face)
                        .map_or_else(|| vec![face.clone()], |c| c.names.clone()),
                    origin,
                    axis: mitcad_vec3::unit(axis)
                        .ok_or_else(|| "the round face has no axis".to_owned())?,
                    radius,
                };
                return cross_holes::round_cut_found(
                    view,
                    &self.own_cuts(view, s),
                    &round,
                    placing,
                    &s.transform,
                    pick,
                );
            }
            SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            } => {
                let axis = mitcad_vec3::unit(axis)
                    .ok_or_else(|| format!("the face {face} has no axis"))?;
                let round = RoundFace {
                    face: face.clone(),
                    names: geometry
                        .cylinder(face)
                        .map_or_else(|| vec![face.clone()], |c| c.names.clone()),
                    origin,
                    axis,
                    radius,
                };
                seen_round(view, &geometry, &round, placing)
                    .map(|(found, _)| found)
                    .ok_or_else(|| {
                        format!(
                            "the face {face} of {} is seen neither end on nor from the side",
                            s.name
                        )
                    })?
            }
            SurfaceGeometry::Plane { origin, normal } if view.cut().is_some() => {
                let flat = FlatFace {
                    face: face.clone(),
                    names: vec![face.clone()],
                    origin,
                    normal: mitcad_vec3::unit(normal).unwrap_or([0.0, 0.0, 1.0]),
                };
                let not_cut = || {
                    format!(
                        "the section's plane does not cut the face {face} of {}",
                        s.name
                    )
                };
                let spec = &view.placed.spec;
                let lines = cut_lines(view, &self.own_cuts(view, s), &flat, placing);
                let Some(on) = pick.on_cut else {
                    return lines
                        .first()
                        .and_then(|line| line.span(spec))
                        .ok_or_else(not_cut);
                };
                // The piece of the cut line its point lies on (mitcad#1361),
                // or one of its ends.
                let plane = world_plane(&flat, &s.transform)
                    .ok_or_else(|| format!("the face {face} of {} has no plane", s.name))?;
                let lying = plane.point(on);
                if !placing.cuts_at(view, placing.drawn_vector(plane.normal), lying) {
                    return Err(ANOTHER_LEG.to_owned());
                }
                if lines.is_empty() {
                    return Err(not_cut());
                }
                let q = spec.project(view.turn_at(lying).apply_point(lying));
                let (_, line, (low, high)) = lines
                    .iter()
                    .filter_map(|line| Some((line.off(q), line, line.piece_at(q)?)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .ok_or_else(|| {
                        format!(
                            "the point picked on the cut of the face {face} of {} lies on no \
                             piece of it",
                            s.name
                        )
                    })?;
                match pick.point {
                    Some(PickPoint::Start) => return Ok(line.point(spec, low)),
                    Some(PickPoint::End) => return Ok(line.point(spec, high)),
                    _ => line.found(spec, low, high),
                }
            }
            // A fillet round a turned part seen from the side (mitcad#1694):
            // its outline's arc on the side picked.
            SurfaceGeometry::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            } => {
                let side = pick
                    .side
                    .and_then(mitcad_vec3::unit)
                    .ok_or_else(|| "a rounded face is picked on one side of its axis".to_owned())?;
                let torus = TorusFace {
                    face: face.clone(),
                    names: geometry
                        .tori
                        .iter()
                        .find(|t| t.face == *face || t.names.contains(face))
                        .map_or_else(|| vec![face.clone()], |t| t.names.clone()),
                    center,
                    axis: mitcad_vec3::unit(axis)
                        .ok_or_else(|| "the rounded face has no axis".to_owned())?,
                    major: major_radius,
                    minor: minor_radius,
                };
                seen_torus(view, &geometry, &torus, placing)
                    .into_iter()
                    .map(|(d, found)| (mitcad_vec3::dot(d, side), found))
                    .filter(|(toward, _)| *toward > 1e-6)
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, found)| found)
                    .ok_or_else(|| {
                        "the rounded face is not seen from the side on that side of its axis"
                            .to_owned()
                    })?
            }
            _ => return Err(format!("the face {face} of {} is not round", s.name)),
        };
        Ok(match pick.point {
            Some(PickPoint::Center) => Found {
                seen: Seen::Point(found.seen.point()),
                at: found.at,
            },
            _ => found,
        })
    }

    fn chosen_dimension(
        &self,
        view: &ViewAt<'_>,
        picks: Vec<ViewPick>,
        found: Vec<Found>,
        at: Option<P2>,
    ) -> Result<Chosen, String> {
        // The line across a thread's end alone (mitcad#5472): the thread's
        // dimension.
        if let Some(chosen) = thread_picks::end_alone(self, view, &picks) {
            return chosen;
        }
        let chosen = self
            .chosen_as_picked(view, picks, found, at)
            .map(|chosen| thread_picks::threaded(self, view, chosen))?;
        view_arcs::sized(view, chosen.kind, &chosen.picks)?;
        Ok(chosen)
    }

    fn chosen_as_picked(
        &self,
        view: &ViewAt<'_>,
        picks: Vec<ViewPick>,
        found: Vec<Found>,
        at: Option<P2>,
    ) -> Result<Chosen, String> {
        // The same pick twice is one pick.
        let mut kept: Vec<ViewPick> = Vec::new();
        let mut seen: Vec<Found> = Vec::new();
        for (pick, f) in picks.into_iter().zip(found) {
            if !kept.contains(&pick) {
                kept.push(pick);
                seen.push(f);
            }
        }
        // A round face's cut line on a section, or both of them
        // (mitcad#4047: a cross hole cut along its axis): the face's
        // diameter, measured on the face seen from the side.
        if let Some(whole) = cross_holes::round_cut_whole(self, view, &kept) {
            let (pick, found) = whole?;
            return Ok(Chosen {
                kind: AnnotationType::Diameter,
                picks: vec![pick],
                found: vec![found],
                along: None,
            });
        }
        let pictorial = view.pictorial_for(&kept);
        // The near or the far side of a round (mitcad#7829): between two
        // picks, whose centres may lie on one point.
        let sided = tangent_sides::sided(&kept);
        if sided && kept.len() == 1 {
            return Err(
                "a tangent point alone measures nothing: pick a second edge, circle or point"
                    .to_owned(),
            );
        }
        let clicked = at.map(|a| view.placed.map.view_point(a));
        // Between two picks: horizontal, vertical or aligned as the click
        // chooses; never between two picks on one point.
        let linear = |picks: Vec<ViewPick>, found: Vec<Found>| -> Result<Chosen, String> {
            let (a, b) = (found[0].seen.point(), found[1].seen.point());
            let apart = if pictorial {
                mitcad_vec3::distance(found[0].at, found[1].at)
            } else {
                (b[0] - a[0]).hypot(b[1] - a[1])
            };
            if apart < 1e-9 && !sided {
                return Err(
                    "the picks lie on one point: nothing to measure between them".to_owned(),
                );
            }
            // Tangent dimensions measure square to the reference edge at every placement.
            let along = if pictorial {
                Along::Aligned
            } else if sided {
                tangent_sides::auto_along(view, &picks, a, b, clicked)
            } else {
                tangents::tangent_along(view, &picks, &found)
                    .unwrap_or_else(|| annotate::placed_along(a, b, clicked))
            };
            Ok(Chosen {
                kind: AnnotationType::Linear,
                picks,
                found,
                along: Some(along),
            })
        };
        let alone = |kind: AnnotationType, picks: Vec<ViewPick>, found: Vec<Found>| Chosen {
            kind,
            picks,
            found,
            along: None,
        };
        match kept.len() {
            1 => {
                let pick = kept[0].clone();
                let first = seen[0].seen;
                // A straight edge, a piece of a section's cut line
                // (mitcad#1361) or a Flat Pattern's bend line
                // (mitcad#2280).
                let has_length =
                    (pick.edge.is_some() || pick.on_cut.is_some() || pick.bend.is_some())
                        && pick.point.is_none()
                        && pick.drawn.is_none();
                match first {
                    // A centre pattern's circle (mitcad#1693): its
                    // diameter, the bolt circle's, on an arc too.
                    Seen::Circle { .. }
                        if matches!(pick.drawn, Some(Drawn::PatternCircle { .. })) =>
                    {
                        Ok(alone(AnnotationType::Diameter, kept, seen))
                    }
                    // A line drawn in the view alone (mitcad#5003): its
                    // length, between its ends as drawn.
                    Seen::Line(..)
                        if matches!(pick.drawn, Some(Drawn::ViewLine { .. })) && whole(&pick) =>
                    {
                        let ends: Vec<ViewPick> = [PickPoint::Start, PickPoint::End]
                            .into_iter()
                            .map(|end| ViewPick {
                                point: Some(end),
                                ..pick.clone()
                            })
                            .collect();
                        let found = ends
                            .iter()
                            .map(|p| self.resolve_found(view, p))
                            .collect::<Result<Vec<_>, _>>()?;
                        linear(ends, found)
                    }
                    Seen::Line(..) if pick.drawn.is_some() => Err(
                        "a center line alone measures nothing: pick a second center line or \
                         edge to make an angle"
                            .to_owned(),
                    ),
                    Seen::Circle { arc: Some(_), .. }
                    | Seen::Ellipse(SeenEllipse { arc: Some(_), .. }) => {
                        Ok(alone(AnnotationType::Radius, kept, seen))
                    }
                    Seen::Circle { .. } | Seen::Ellipse(_) | Seen::Axis { .. } => {
                        Ok(alone(AnnotationType::Diameter, kept, seen))
                    }
                    // A straight silhouette (mitcad#1909: a cone's side seen
                    // from the side): its length, between its extreme points
                    // along it.
                    Seen::Line(a, b) if pick.outline.is_some() && whole(&pick) => {
                        let s = view
                            .shown
                            .iter()
                            .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
                            .ok_or_else(|| {
                                "the view does not show the body the outline was picked on"
                                    .to_owned()
                            })?;
                        let spec = &view.placed.spec;
                        let along = silhouettes::in_plane(spec, [b[0] - a[0], b[1] - a[1]]);
                        let transform = view.placing_of(s, &pick).transform;
                        let along = mitcad_vec3::unit(body_direction(&transform, along))
                            .ok_or_else(|| "the outline has no length".to_owned())?;
                        let ends: Vec<ViewPick> = [mitcad_vec3::scale(along, -1.0), along]
                            .into_iter()
                            .map(|toward| ViewPick {
                                extreme: Some(toward),
                                ..pick.clone()
                            })
                            .collect();
                        let found = ends
                            .iter()
                            .map(|p| self.resolve_found(view, p))
                            .collect::<Result<Vec<_>, _>>()?;
                        linear(ends, found)
                    }
                    Seen::Line(..) if has_length => {
                        // Its length: from its start to its end. On a
                        // detail, an end its circle cuts off is where the
                        // circle cuts it (mitcad#4411): the piece the view
                        // draws, as a dimension between two edges takes.
                        let ends: Vec<ViewPick> = [
                            (PickPoint::Start, PickPoint::DetailStart),
                            (PickPoint::End, PickPoint::DetailEnd),
                        ]
                        .into_iter()
                        .map(|(end, cut)| {
                            let at_end = ViewPick {
                                point: Some(end),
                                ..pick.clone()
                            };
                            let at_cut = ViewPick {
                                point: Some(cut),
                                ..pick.clone()
                            };
                            if view.circle.is_none() || pick.edge.is_none() {
                                return at_end;
                            }
                            // A cut point that falls back to the end (the
                            // end inside the circle) is that end.
                            let seen = |p: &ViewPick| {
                                self.resolve_found(view, p).ok().map(|f| f.seen.point())
                            };
                            match (seen(&at_cut), seen(&at_end)) {
                                (Some(c), Some(e)) if (c[0] - e[0]).hypot(c[1] - e[1]) <= 1e-9 => {
                                    at_end
                                }
                                (Some(_), _) => at_cut,
                                _ => at_end,
                            }
                        })
                        .collect();
                        let found = ends
                            .iter()
                            .map(|p| self.resolve_found(view, p))
                            .collect::<Result<Vec<_>, _>>()?;
                        linear(ends, found)
                    }
                    // A cut face picked whole (no point on its cut line):
                    // its line runs across its gaps.
                    Seen::Line(..) => Err(
                        "a cut face picked whole spans its gaps: pick one piece of its cut \
                         line, or a second edge or point to dimension it from"
                            .to_owned(),
                    ),
                    Seen::Point(_) => Err(
                        "a point alone measures nothing: pick a second edge, circle or point"
                            .to_owned(),
                    ),
                }
            }
            2 if sided => linear(kept, seen),
            2 => {
                // The two outlines of one round face seen from the side (a
                // seam or a split along it, a section's cut line, the face
                // itself; mitcad#4356): its diameter, written with Ø.
                if let Some((pick, found)) = round_outlines::across(self, view, &kept, &seen) {
                    return Ok(alone(AnnotationType::Diameter, vec![pick], vec![found]));
                }
                // The chord of a free-form edge drawn curved makes no angle
                // (mitcad#3178); one drawn as its chord (mitcad#6832) and a
                // circle seen edge on (mitcad#6126) do, as the straight line
                // the view draws.
                let lines = kept
                    .iter()
                    .zip(&seen)
                    .all(|(p, f)| p.point.is_none() && straight_as_drawn(self, view, p, &f.seen));
                let drawn = |f: &Found| annotate::drawn_straight(&f.seen);
                let crossing = match (drawn(&seen[0]), drawn(&seen[1])) {
                    (Some((a1, b1)), Some((a2, b2))) => {
                        let d1 = [b1[0] - a1[0], b1[1] - a1[1]];
                        let d2 = [b2[0] - a2[0], b2[1] - a2[1]];
                        let cross = d1[0] * d2[1] - d1[1] * d2[0];
                        cross.abs() > 1e-6 * d1[0].hypot(d1[1]) * d2[0].hypot(d2[1])
                    }
                    _ => false,
                };
                if lines && crossing && !pictorial {
                    Ok(alone(AnnotationType::Angle, kept, seen))
                } else {
                    linear(kept, seen)
                }
            }
            0 => Err("a dimension takes one pick or two".to_owned()),
            _ => Err(
                "a dimension takes one pick (a circle, an arc or a straight edge) or two; a \
                 baseline or a chain takes more"
                    .to_owned(),
            ),
        }
    }

    fn datum_taken(&self, letter: &str, drawing: DrawingUid) -> Option<String> {
        if let Some(datum) = self.datum_named(letter) {
            return Some(format!("datum {letter} exists: {}", datum.name));
        }
        self.drawing_with_datum(letter, Some(drawing))
            .map(|d| format!("datum {letter} exists: a datum label of {}", d.name))
    }

    fn balloons_for(&self, view: &ViewAt<'_>, levels: Levels, first: u32) -> Vec<ViewAnnotation> {
        let assembly = self.assembly();
        let depth = view.subject_depth;
        let candidates = self.candidates(view);
        let map = &view.placed.map;
        // The BOM Structures act on the rows; a Reference gets no balloon
        // (mitcad#1985).
        let structures = self.bom_structures();
        let row_key = |body: BodyUid, path: &[OccurrenceUid]| {
            row_of(assembly, &structures, body, path, levels, depth).map(|(key, _)| key)
        };
        let mut done: Vec<RowKey> = Vec::new();
        // Each row's pick with its arrow's point on the sheet.
        let mut found: Vec<(ViewPick, P2, P2)> = Vec::new();
        for s in &self.bodies_seen(view) {
            let Some(key) = row_key(s.body, &s.path) else {
                continue;
            };
            if done.contains(&key) {
                continue;
            }
            if let RowKey::Component(component) = key
                && structures.get(&component) == Some(&mitcad_model::BomStructure::Reference)
            {
                done.push(key);
                continue;
            }
            // A line of the row's bodies, a visible one if there is one.
            let line_of = |visible: bool| {
                candidates.iter().find(|c| {
                    row_key(c.pick.body, c.pick.path()) == Some(key)
                        && balloon_edge(view, c).is_some_and(|drawn| drawn || !visible)
                })
            };
            let Some(c) = line_of(true).or_else(|| line_of(false)) else {
                continue;
            };
            done.push(key);
            let point = c.found.seen.point();
            found.push((c.pick.clone(), point, map.at(point)));
        }
        // The highest arrow gets the top place of the column.
        found.sort_by(|a, b| b.2[1].total_cmp(&a.2[1]));
        let bounds = &view.placed.bounds;
        let (low, high) = (map.at(bounds.min), map.at(bounds.max));
        let right = low[0].max(high[0]) + BALLOON_COLUMN;
        let top = low[1].max(high[1]) - BALLOON_ROW / 2.0;
        found
            .into_iter()
            .enumerate()
            .map(|(k, (pick, at, tip))| {
                let mut balloon =
                    ViewAnnotation::new(first + k as u32, AnnotationType::Balloon, vec![pick]);
                balloon.at = Some(at);
                let row = top - BALLOON_ROW * k as f64;
                // A view with nothing drawn has no box: beside the arrows.
                balloon.text_offset = Some(if right.is_finite() && top.is_finite() {
                    [right - tip[0], row - tip[1]]
                } else {
                    [12.0, 10.0 + BALLOON_ROW * k as f64]
                });
                balloon
            })
            .collect()
    }

    fn add_text_note(
        &mut self,
        old: Drawing,
        c: AddAnnotationCommand,
        id: u32,
    ) -> Result<Value, ApiError> {
        // A surface finish symbol of the sheet (mitcad#4170): a general
        // requirement, a legend's symbol.
        let finish = c.kind == "finish";
        // A custom table (mitcad#5430): on the sheet, its upper left corner
        // at `at`.
        let table = c.kind == "custom_table";
        if table {
            if c.view.is_some() || !c.picks.is_empty() || !c.points.is_empty() || c.has_pen() {
                return Err(ApiError(
                    "a custom table is on the sheet: give its `sheet` and `at`, no view, picks, \
                     points or pen"
                        .to_owned(),
                ));
            }
        } else if c.custom_table.is_some() {
            return Err(ApiError(
                "only a custom table takes its rows, columns and cells".to_owned(),
            ));
        }
        if finish {
            if c.view.is_some() || !c.picks.is_empty() || !c.points.is_empty() || c.has_pen() {
                return Err(ApiError(
                    "a surface finish symbol on the sheet takes its `sheet` and `at`, no picks, \
                     points or pen; one on a view its `view` and its pick"
                        .to_owned(),
                ));
            }
            if c.text.is_some() {
                return Err(ApiError(
                    "a surface finish symbol has no text of its own: its requirement is its \
                     finish's text"
                        .to_owned(),
                ));
            }
        } else if c.view.is_some() || !c.picks.is_empty() || !c.points.is_empty() || c.has_pen() {
            return Err(ApiError(
                "a text note is on the sheet: give its `sheet` and `at`, no picks, points or pen"
                    .to_owned(),
            ));
        }
        let si = c.sheet;
        if si >= old.sheets.len() {
            return Err(ApiError(format!("{} has no sheet {si}", old.name)));
        }
        let label = if finish {
            format!("Add {} {id} to {}", noun(AnnotationType::Finish), old.name)
        } else if table {
            format!("Add table {id} to {}", old.name)
        } else {
            format!("Add note {id} to {}", old.name)
        };
        let note = SheetNote {
            id,
            text: c.text.clone().unwrap_or_default(),
            at: c.at.ok_or_else(|| {
                ApiError(if finish {
                    "a surface finish symbol on the sheet needs its place, `at`".to_owned()
                } else if table {
                    "a custom table needs the place of its upper left corner, `at`".to_owned()
                } else {
                    "a text note needs its place, `at`".to_owned()
                })
            })?,
            height: c.height,
            finish: finish.then(|| c.finish.clone().unwrap_or_default()),
            // Its style (mitcad#5430); the check refuses one on a symbol or
            // a table.
            style: c.style.unwrap_or_default(),
            table: table.then(|| c.custom_table.clone().unwrap_or_default()),
            notebook_page: None,
            // Auto unless given (mitcad#5680, mitcad#6704).
            color: c.color.flatten(),
            text_color: None,
        };
        note.check().map_err(ApiError)?;
        let mut changed = old.clone();
        changed.sheets[si].notes.push(note);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "annotation": id, "annotations": [id]}))
    }

    fn add_sketch_item(
        &mut self,
        old: Drawing,
        c: AddAnnotationCommand,
        id: u32,
    ) -> Result<Value, ApiError> {
        // It keeps the sheet's ink, as its edit says (mitcad#5680).
        if c.color.is_some() {
            return Err(ApiError(COLOR_TAKEN.to_owned()));
        }
        if !c.picks.is_empty()
            || c.along.is_some()
            || c.reference.is_some()
            || c.format.is_some()
            || c.tolerance.is_some()
            || c.letter.is_some()
            || c.frame.is_some()
            || c.finish.is_some()
            || c.weld.is_some()
            || c.edge_break.is_some()
            || c.series.is_some()
            || c.table.is_some()
            || c.balloons
        {
            return Err(ApiError(format!(
                "a {} is drawn outside the model: it takes its points (a text its place, \
                 `at`), its pen, text and height only",
                c.kind
            )));
        }
        let (si, map) = match c.view {
            Some(v) => {
                let (si, view) = old
                    .find_view(v)
                    .ok_or_else(|| ApiError(format!("{} has no view {v}", old.name)))?;
                (si, super::drawings::view_map(&old.sheets[si], view))
            }
            None => {
                if c.sheet >= old.sheets.len() {
                    return Err(ApiError(format!("{} has no sheet {}", old.name, c.sheet)));
                }
                (c.sheet, ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]))
            }
        };
        if c.kind == "text" && c.has_pen() {
            return Err(ApiError("a text has no pen".to_owned()));
        }
        if c.kind == "rectangle" {
            return self.add_sketch_rectangle(old, &c, id, si, &map);
        }
        let mut item = if c.kind == "hatch" {
            // A hatch (mitcad#3323): in a view, at the point clicked.
            if c.view.is_none() {
                return Err(ApiError(
                    "a hatch is drawn in a view: click inside a closed area of one".to_owned(),
                ));
            }
            if !c.points.is_empty() || c.has_pen() || c.text.is_some() || c.height.is_some() {
                return Err(ApiError(
                    "a hatch takes its place, `at`, its angle and its spacing only".to_owned(),
                ));
            }
            let at =
                c.at.ok_or_else(|| ApiError("a hatch needs its place, `at`".to_owned()))?;
            SketchItem::Hatch {
                id,
                at: map.view_point(at),
                angle: c.angle.unwrap_or_default(),
                spacing: c.spacing.unwrap_or(annotate::DRAWN_HATCH_SPACING),
            }
        } else {
            if c.angle.is_some() || c.spacing.is_some() {
                return Err(ApiError(format!(
                    "a {} has no hatch angle or spacing",
                    c.kind
                )));
            }
            sketch_item(
                &c.kind,
                id,
                &c.points,
                c.at,
                c.text.as_deref(),
                c.height,
                SketchPen::default().chosen(c.pen, c.width, c.pattern),
                &map,
            )?
        };
        // A text's style (mitcad#5430).
        if let Some(chosen) = c.style {
            match &mut item {
                SketchItem::Text { style, .. } => *style = chosen,
                _ => return Err(ApiError(STYLED_TEXTS.to_owned())),
            }
        }
        item.check().map_err(ApiError)?;
        // What its points refer to (mitcad#3323): each checked on its view.
        if !c.refs.is_empty() {
            let Some(view) = c.view else {
                return Err(ApiError(
                    "only a line or an arc drawn in a view refers to the model".to_owned(),
                ));
            };
            if !matches!(item, SketchItem::Line { .. } | SketchItem::Arc { .. }) {
                return Err(ApiError(format!(
                    "a {} has no points that refer to the model",
                    c.kind
                )));
            }
            if c.refs.len() != c.points.len() {
                return Err(ApiError(
                    "`refs` gives one reference, or null, for each of its points".to_owned(),
                ));
            }
            item.set_refs(c.refs.clone());
            check_ref_loops(&old, si, view, std::slice::from_ref(&item))?;
            self.checked_refs(&old, si, view, &item, &c.refs)?;
        }
        let mut changed = old.clone();
        let id = match c.view {
            Some(v) => {
                let sheet = &mut changed.sheets[si];
                let i = sheet.view_index(v).expect("found above");
                sheet.views[i].sketch.push(item);
                id
            }
            // Into the sheet's paper space (mitcad#4734), its id its handle.
            None => changed.push_sheet_sketch(si, [item]).map_err(ApiError)?[0],
        };
        self.set_drawing(
            old.uid,
            format!("Add {} {id} to {}", c.kind, old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "annotation": id, "annotations": [id]}))
    }

    fn add_sketch_rectangle(
        &mut self,
        old: Drawing,
        c: &AddAnnotationCommand,
        id: u32,
        si: usize,
        map: &ViewMap,
    ) -> Result<Value, ApiError> {
        if c.at.is_some()
            || c.text.is_some()
            || c.height.is_some()
            || c.angle.is_some()
            || c.spacing.is_some()
        {
            return Err(ApiError(
                "a rectangle takes its two opposite corners, `points`, and its pen only".to_owned(),
            ));
        }
        let &[a, b] = c.points.as_slice() else {
            return Err(ApiError(
                "a rectangle takes its two opposite corners on the sheet, `points`".to_owned(),
            ));
        };
        if (b[0] - a[0]).abs() < 1e-9 || (b[1] - a[1]).abs() < 1e-9 {
            return Err(ApiError(
                "a rectangle has a width and a height: its two corners lie on one side".to_owned(),
            ));
        }
        // Its corners on the sheet counter-clockwise from the first or
        // clockwise, the clicked ones first and third: its sides along the
        // sheet's axes, in a turned view too.
        let corners = rectangle_corners(a, b);
        let pen = SketchPen::default().chosen(c.pen, c.width, c.pattern);
        let mut lines = Vec::with_capacity(4);
        for k in 0..4u32 {
            let i = k as usize;
            let mut line = sketch_item(
                "line",
                id + k,
                &[corners[i], corners[(i + 1) % 4]],
                None,
                None,
                None,
                pen,
                map,
            )?;
            line.check().map_err(ApiError)?;
            // Its four sides tied as one rectangle (mitcad#5357), its
            // first side's id its own.
            line.set_rectangle(Some(id));
            lines.push(line);
        }
        // What its corners refer to: the first's by the first and the last
        // line, the second's by the second and the third.
        if !c.refs.is_empty() {
            let Some(view) = c.view else {
                return Err(ApiError(
                    "only a line or an arc drawn in a view refers to the model".to_owned(),
                ));
            };
            if c.refs.len() != 2 {
                return Err(ApiError(
                    "`refs` gives one reference, or null, for each of its two corners".to_owned(),
                ));
            }
            let (first, second) = (c.refs[0].clone(), c.refs[1].clone());
            let sides = [
                vec![first.clone(), None],
                vec![None, second.clone()],
                vec![second, None],
                vec![None, first],
            ];
            for (line, refs) in lines.iter_mut().zip(sides) {
                line.set_refs(refs);
            }
            check_ref_loops(&old, si, view, &lines)?;
            for line in &lines {
                self.checked_refs(&old, si, view, line, line.refs())?;
            }
        }
        let mut changed = old.clone();
        let ids: Vec<u32> = match c.view {
            Some(v) => {
                let ids = lines.iter().map(SketchItem::id).collect();
                let sheet = &mut changed.sheets[si];
                let i = sheet.view_index(v).expect("found by the caller");
                sheet.views[i].sketch.extend(lines);
                ids
            }
            // Into the sheet's paper space (mitcad#4734), each id its handle.
            None => changed.push_sheet_sketch(si, lines).map_err(ApiError)?,
        };
        // The first line's number as kept.
        let id = ids.first().copied().unwrap_or(id);
        self.set_drawing(
            old.uid,
            format!("Add rectangle {id} to {}", old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "annotation": id, "annotations": ids}))
    }

    fn edit_sketch_item(
        &mut self,
        old: Drawing,
        c: &EditAnnotationCommand,
        si: usize,
        view: Option<u32>,
    ) -> Result<Value, ApiError> {
        let id = c.annotation;
        if c.picks.is_some()
            || c.along.is_some()
            || c.reference.is_some()
            || c.format.is_some()
            || c.tolerance.is_some()
            || c.letter.is_some()
            || c.frame.is_some()
            || c.finish.is_some()
            || c.weld.is_some()
            || c.edge_break.is_some()
            || c.line_offset.is_some()
            || c.text_offset.is_some()
            || c.table.is_some()
            || c.slide.is_some()
            || c.terminator.is_some()
            || c.center_text
        {
            return Err(ApiError(
                "a line, an arc or a text drawn outside the model has its points (a text its \
                 place), pen, text and height only"
                    .to_owned(),
            ));
        }
        let identity = ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]);
        let map = match view.and_then(|v| old.sheets[si].view(v)) {
            Some(v) => super::drawings::view_map(&old.sheets[si], v),
            None => identity,
        };
        let stored = {
            let sheet = &old.sheets[si];
            match view.and_then(|v| sheet.view(v)) {
                Some(v) => v.sketch.iter().find(|k| k.id() == id).cloned(),
                // From the sheet's paper space (mitcad#4734), by its handle.
                None => old.sheet_sketch_item(si, id),
            }
            .ok_or_else(|| ApiError(format!("{} has no annotation {id}", old.name)))?
        };
        let kind = stored.key();
        // A hatch's angle and spacing, a line's or an arc's references
        // (mitcad#3323).
        if (c.angle.is_some() || c.spacing.is_some()) && !matches!(stored, SketchItem::Hatch { .. })
        {
            return Err(ApiError(format!("a {kind} has no hatch angle or spacing")));
        }
        if c.refs.is_some() {
            if !matches!(stored, SketchItem::Line { .. } | SketchItem::Arc { .. }) {
                return Err(ApiError(format!(
                    "a {kind} has no points that refer to the model"
                )));
            }
            if view.is_none() {
                return Err(ApiError(
                    "only a line or an arc drawn in a view refers to the model".to_owned(),
                ));
            }
            if c.points.is_none() {
                return Err(ApiError(
                    "references come with the points they are for, `points`".to_owned(),
                ));
            }
        }
        // One that follows its references is edited where it is drawn now
        // (mitcad#3323), its references kept.
        let mut item = stored.clone();
        if let Some(v) = view
            && stored.refers()
            && (c.points.is_some() || c.shift.is_some())
        {
            let evaluated = self.evaluate_views(&old, si);
            if let Ok(at) = self.view_at(&old, si, &evaluated, v)
                && let Ok(shown) = self.drawn_followed(&at, &stored)
            {
                item = shown;
            }
        }
        if let Some(points) = &c.points {
            let pen = match &item {
                SketchItem::Line { pen, .. } | SketchItem::Arc { pen, .. } => *pen,
                SketchItem::Text { .. } => {
                    return Err(ApiError(
                        "a text has its place, `at`, not points".to_owned(),
                    ));
                }
                SketchItem::Hatch { .. } => {
                    return Err(ApiError(
                        "a hatch has its place, `at`, not points".to_owned(),
                    ));
                }
            };
            let mut edited = sketch_item(kind, id, points, None, None, None, pen, &map)?;
            // A circle (mitcad#4685) stays one: it ends where it starts.
            if let (
                SketchItem::Arc {
                    start: was_start,
                    end: was_end,
                    ..
                },
                SketchItem::Arc { start, end, .. },
            ) = (&item, &mut edited)
                && *was_end - *was_start >= TAU - 1e-9
            {
                *end = *start + TAU;
            }
            let refs = match &c.refs {
                Some(given) => {
                    if given.len() != points.len() {
                        return Err(ApiError(
                            "`refs` gives one reference, or null, for each of its points"
                                .to_owned(),
                        ));
                    }
                    given.clone()
                }
                // A point left where it was keeps its reference; one moved
                // to a new place drops its own (mitcad#3323).
                None => item
                    .refs()
                    .iter()
                    .enumerate()
                    .map(|(i, r)| r.clone().filter(|_| same_point(&item, &edited, i)))
                    .collect(),
            };
            edited.set_refs(refs);
            if let (Some(v), Some(given)) = (view, &c.refs) {
                edited.check().map_err(ApiError)?;
                check_ref_loops(&old, si, v, std::slice::from_ref(&edited))?;
                self.checked_refs(&old, si, v, &edited, given)?;
            }
            item = edited;
        }
        // Its pen: a name sets its width and pattern, `width` and `pattern`
        // each their own (mitcad#1447).
        if c.has_pen() {
            match &mut item {
                SketchItem::Line { pen, .. } | SketchItem::Arc { pen, .. } => {
                    *pen = pen.chosen(c.pen, c.width, c.pattern.flatten());
                }
                SketchItem::Text { .. } | SketchItem::Hatch { .. } => {
                    return Err(ApiError(format!("a {kind} has no pen")));
                }
            }
        }
        if let Some(words) = &c.text {
            match &mut item {
                SketchItem::Text { text, .. } => text.clone_from(words),
                _ => return Err(ApiError(format!("a {kind} has no text"))),
            }
        }
        if let Some(own) = c.height {
            match &mut item {
                SketchItem::Text { height, .. } => *height = own,
                _ => return Err(ApiError(format!("a {kind} has no letters"))),
            }
        }
        // Its style as a whole (mitcad#5430); `null`: Normal.
        if let Some(chosen) = c.style {
            match &mut item {
                SketchItem::Text { style, .. } => *style = chosen.unwrap_or_default(),
                _ => return Err(ApiError(STYLED_TEXTS.to_owned())),
            }
        }
        if let Some(place) = c.at {
            match &mut item {
                SketchItem::Text { at, .. } | SketchItem::Hatch { at, .. } => {
                    *at = map.view_point(place);
                }
                _ => {
                    return Err(ApiError(format!(
                        "a {kind} is moved by `move` or given its `points`"
                    )));
                }
            }
        }
        if let SketchItem::Hatch { angle, spacing, .. } = &mut item {
            if let Some(chosen) = c.angle {
                *angle = chosen;
            }
            if let Some(chosen) = c.spacing {
                *spacing = chosen;
            }
        }
        if let Some(d) = c.shift {
            item.carried(
                &|p| {
                    let on = map.at(p);
                    map.view_point([on[0] + d[0], on[1] + d[1]])
                },
                0.0,
                1.0,
            );
            // Every point moved to a new place: none refers any more
            // (mitcad#3323).
            if d[0] != 0.0 || d[1] != 0.0 {
                item.set_refs(Vec::new());
            }
        }
        item.check().map_err(ApiError)?;
        let mut changed = old.clone();
        match view {
            Some(v) => {
                let sheet = &mut changed.sheets[si];
                let i = sheet.view_index(v).expect("found above");
                let list = &mut sheet.views[i].sketch;
                *list.iter_mut().find(|k| k.id() == id).expect("found above") = item;
            }
            // In the sheet's paper space (mitcad#4734), at its place in the
            // draw order.
            None => {
                changed.replace_sheet_sketch(si, &item).map_err(ApiError)?;
            }
        }
        let moved_only = c.points.is_none()
            && !c.has_pen()
            && c.text.is_none()
            && c.height.is_none()
            && !c.has_drawn_fields()
            && (c.at.is_some() || c.shift.is_some());
        let verb = if moved_only { "Move" } else { "Edit" };
        self.set_drawing(
            old.uid,
            format!("{verb} {kind} {id} of {}", old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "annotation": id}))
    }

    fn edit_sketch_rectangle(
        &mut self,
        old: Drawing,
        c: &EditAnnotationCommand,
        corners: [P2; 2],
        si: usize,
        view: Option<u32>,
    ) -> Result<Value, ApiError> {
        let id = c.annotation;
        if c.points.is_some()
            || c.shift.is_some()
            || c.slide.is_some()
            || c.at.is_some()
            || c.picks.is_some()
            || c.has_pen()
            || c.text.is_some()
            || c.height.is_some()
            || c.angle.is_some()
            || c.spacing.is_some()
        {
            return Err(ApiError(
                "a rectangle's corners are given with their references only".to_owned(),
            ));
        }
        let [a, b] = corners;
        if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
            return Err(ApiError("a rectangle's corners are points".to_owned()));
        }
        if (b[0] - a[0]).abs() < 1e-9 || (b[1] - a[1]).abs() < 1e-9 {
            return Err(ApiError(
                "a rectangle has a width and a height: its two corners lie on one side".to_owned(),
            ));
        }
        let sheet = &old.sheets[si];
        // A sheet's own items are in its paper space (mitcad#4734).
        let sheet_items;
        let list: &[SketchItem] = match view.and_then(|v| sheet.view(v)) {
            Some(v) => &v.sketch,
            None => {
                sheet_items = old.sheet_sketch(si);
                &sheet_items
            }
        };
        let Some(rectangle) = list
            .iter()
            .find(|k| k.id() == id)
            .and_then(SketchItem::rectangle)
        else {
            return Err(ApiError(NOT_A_RECTANGLE.to_owned()));
        };
        let mut sides: Vec<SketchItem> = list
            .iter()
            .filter(|k| k.rectangle() == Some(rectangle))
            .cloned()
            .collect();
        sides.sort_by_key(SketchItem::id);
        if sides.len() != 4 {
            return Err(ApiError(
                "the rectangle has lost a side: its lines are edited one by one".to_owned(),
            ));
        }
        if let Some(given) = &c.refs {
            if view.is_none() {
                return Err(ApiError(
                    "only a line or an arc drawn in a view refers to the model".to_owned(),
                ));
            }
            if given.len() != 4 {
                return Err(ApiError(
                    "`refs` gives one reference, or null, for each of its four corners".to_owned(),
                ));
            }
        }
        let map = match view.and_then(|v| sheet.view(v)) {
            Some(v) => super::drawings::view_map(sheet, v),
            None => ViewMap::new(1.0, [0.0, 0.0], [0.0, 0.0]),
        };
        // Sides that follow their references are where they are drawn now
        // (mitcad#3323): a corner kept is kept there.
        if let Some(v) = view
            && sides.iter().any(SketchItem::refers)
        {
            let evaluated = self.evaluate_views(&old, si);
            if let Ok(at) = self.view_at(&old, si, &evaluated, v) {
                for side in &mut sides {
                    if side.refers()
                        && let Ok(shown) = self.drawn_followed(&at, side)
                    {
                        *side = shown;
                    }
                }
            }
        }
        let corners = rectangle_corners(a, b);
        let mut edited = Vec::with_capacity(4);
        for (k, side) in sides.iter().enumerate() {
            let SketchItem::Line { pen, .. } = side else {
                return Err(ApiError(NOT_A_RECTANGLE.to_owned()));
            };
            let mut line = sketch_item(
                "line",
                side.id(),
                &[corners[k], corners[(k + 1) % 4]],
                None,
                None,
                None,
                *pen,
                &map,
            )?;
            line.set_rectangle(Some(rectangle));
            let refs: Vec<Option<ViewPick>> = match &c.refs {
                Some(given) => vec![given[k].clone(), given[(k + 1) % 4].clone()],
                None => side
                    .refs()
                    .iter()
                    .enumerate()
                    .map(|(i, r)| r.clone().filter(|_| same_point(side, &line, i)))
                    .collect(),
            };
            line.set_refs(refs);
            line.check().map_err(ApiError)?;
            if let (Some(v), Some(_)) = (view, &c.refs) {
                self.checked_refs(&old, si, v, &line, line.refs())?;
            }
            edited.push(line);
        }
        if let (Some(v), Some(_)) = (view, &c.refs) {
            check_ref_loops(&old, si, v, &edited)?;
        }
        let ids: Vec<u32> = edited.iter().map(SketchItem::id).collect();
        let mut changed = old.clone();
        match view {
            Some(v) => {
                let sheet = &mut changed.sheets[si];
                let i = sheet.view_index(v).expect("found above");
                let list = &mut sheet.views[i].sketch;
                for line in edited {
                    let place = list
                        .iter_mut()
                        .find(|k| k.id() == line.id())
                        .expect("found above");
                    *place = line;
                }
            }
            None => {
                for line in &edited {
                    changed.replace_sheet_sketch(si, line).map_err(ApiError)?;
                }
            }
        }
        self.set_drawing(
            old.uid,
            format!("Edit rectangle {rectangle} of {}", old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "annotation": id, "annotations": ids}))
    }

    fn drawn_points_found(
        &self,
        view: &ViewAt<'_>,
        item: &SketchItem,
    ) -> Result<Vec<Option<P2>>, usize> {
        if matches!(item, SketchItem::Line { .. }) {
            drawn_lines::note_found();
        }
        item.refs()
            .iter()
            .enumerate()
            .map(|(i, r)| match r {
                None => Ok(None),
                Some(pick) => {
                    let found = self.resolve_found(view, pick).map_err(|_| i)?;
                    let p = found.seen.point();
                    if view.sees(p) { Ok(Some(p)) } else { Err(i) }
                }
            })
            .collect()
    }

    fn drawn_followed(&self, view: &ViewAt<'_>, item: &SketchItem) -> Result<SketchItem, String> {
        // A file's line that refers back to itself (mitcad#6719) is found
        // from nothing: asked before its references are followed.
        if let Some(i) = drawn_lines::leads_back(view, item) {
            return Err(view_sketch::loop_message(item, i));
        }
        let found = self
            .drawn_points_found(view, item)
            .map_err(|i| view_sketch::lost_message(item, i))?;
        view_sketch::followed(item, &found)
    }

    fn checked_refs(
        &self,
        drawing: &Drawing,
        si: usize,
        view: u32,
        item: &SketchItem,
        refs: &[Option<ViewPick>],
    ) -> Result<(), ApiError> {
        if refs.iter().all(Option::is_none) {
            return Ok(());
        }
        let evaluated = self.evaluate_views(drawing, si);
        let at = self.view_at(drawing, si, &evaluated, view).map_err(|_| {
            ApiError("its view cannot be drawn, so nothing in it can be referred to".to_owned())
        })?;
        let points = item.points();
        for (i, pick) in refs.iter().enumerate() {
            let Some(pick) = pick else {
                continue;
            };
            let what = view_sketch::point_words(item, i);
            // A point along a centre line (mitcad#5003): on the line alone.
            pick.check_along()
                .map_err(|e| ApiError(format!("its {what} is not a point of the model: {e}")))?;
            if whole(&pick.without_side()) {
                return Err(ApiError(format!(
                    "its {what} refers to a point of the model: an edge's end, a straight \
                     edge's middle or a circle's center"
                )));
            }
            let not_seen = || {
                ApiError(format!(
                    "its {what} refers to a point the view does not show"
                ))
            };
            let found = self.resolve_found(&at, pick).map_err(|_| not_seen())?;
            let p = found.seen.point();
            if !at.sees(p) {
                return Err(not_seen());
            }
            // An arc's end gives its direction from the centre only.
            let on = match item {
                SketchItem::Arc { center, end, .. } if i == 2 => {
                    let d = [p[0] - center[0], p[1] - center[1]];
                    let along = [end.cos(), end.sin()];
                    d[0].hypot(d[1]) > REF_NEAR
                        && (d[0] * along[1] - d[1] * along[0]).abs() <= REF_NEAR
                        && d[0] * along[0] + d[1] * along[1] > 0.0
                }
                _ => {
                    let q = points[i];
                    (p[0] - q[0]).hypot(p[1] - q[1]) <= REF_NEAR
                }
            };
            if !on {
                return Err(ApiError(format!(
                    "its {what} is not at the point it refers to"
                )));
            }
        }
        Ok(())
    }

    fn pattern_of(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<Vec<ViewPick>, String> {
        let found = self.resolve_found(view, pick)?;
        let Seen::Circle {
            center,
            radius,
            end_on: true,
            ..
        } = found.seen
        else {
            return Err("a center pattern starts from a circle the view sees end on".to_owned());
        };
        let tolerance = 1e-6 * radius.max(1.0);
        let mut centers = vec![center];
        let mut more: Vec<(P2, ViewPick)> = Vec::new();
        for c in self.candidates(view) {
            if c.pick.point.is_some()
                || c.pick.outline.is_some()
                || c.pick.body != pick.body
                || c.pick.path() != pick.path()
                || c.pick.face.is_some() != pick.face.is_some()
            {
                continue;
            }
            let Seen::Circle {
                center: other,
                radius: r,
                end_on: true,
                ..
            } = c.found.seen
            else {
                continue;
            };
            if (r - radius).abs() > tolerance
                || !view.sees(other)
                || centers
                    .iter()
                    .any(|p| (p[0] - other[0]).hypot(p[1] - other[1]) < 1e-6)
            {
                continue;
            }
            centers.push(other);
            more.push((other, c.pick));
        }
        more.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.0[1].total_cmp(&b.0[1])));
        let mut out = vec![pick.clone()];
        out.extend(
            more.into_iter()
                .map(|(_, p)| p)
                .take(annotate::MAX_PATTERN - 1),
        );
        Ok(out)
    }

    fn retrieved_dimensions(
        &self,
        view: &ViewAt<'_>,
        sketches: &[(FeatureUid, SketchDimension)],
        units: WordUnits,
        defaults: &DrawingDefaults,
    ) -> Vec<((usize, [i64; 3]), Group)> {
        let placements = self.sketch_placements(ComponentUid::ROOT, &view.shown);
        let mut out = Vec::new();
        for (i, (sketch, dim)) in sketches.iter().enumerate() {
            for (_, transform) in placements.iter().filter(|(f, _)| f == sketch) {
                let placed = placed_dimension(dim, transform);
                if let Some(g) = retrieved_dimension(view, &placed, units, defaults) {
                    out.push((retrieved_key(i, &placed), g));
                }
            }
        }
        out
    }

    #[allow(clippy::type_complexity)]
    fn lay_out_annotation(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: WordUnits,
        datums: &[&str],
        number: Option<&str>,
        defaults: &DrawingDefaults,
    ) -> Result<(annotate::Laid, Option<f64>, String, Option<String>), String> {
        if view.pictorial_for(&annotation.picks)
            && let Some(why) = pictorial_refusal(annotation.kind, annotation.along)
        {
            return Err(why);
        }
        let (seen, value) = measured(self, annotation, view)?;
        // A linear or an ordinate dimension's extension lines start past
        // the arm of a centre mark they run along (mitcad#4359).
        if matches!(
            annotation.kind,
            AnnotationType::Linear | AnnotationType::Ordinate
        ) {
            self.marks_drawn(view);
        }
        // A hole callout's lines from its hole, with its own texts
        // (mitcad#2054), unless the caller has them.
        let own: String;
        let number = match (annotation.kind, number) {
            (AnnotationType::HoleCallout, None) => {
                let words = hole_words_of(self, &annotation.picks[0], units)?;
                own = WrittenCallout::of(annotation, &words, units).text;
                Some(own.as_str())
            }
            (_, number) => number,
        };
        // A diameter of a thread's lines writes its designation
        // (mitcad#4573).
        let thread = thread_picks::designation(self, view, annotation);
        written(
            annotation,
            view,
            &seen,
            value,
            number,
            units,
            datums,
            defaults,
            thread.as_deref(),
        )
    }

    fn lay_out_hole_table(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: Units,
        threads: &[super::drawing::ThreadOf],
        entry: &mut Value,
        (sheet, scale): (&DrawingSheet, f64),
    ) -> Result<(annotate::Laid, String, Vec<String>), String> {
        // Its origin pick, found again: the origin follows the model.
        let origin = annotation
            .picks
            .first()
            .map(|pick| self.resolve_found(view, pick).map(|f| f.seen.point()))
            .transpose()?;
        let (data, warnings) = self.hole_table(annotation, origin, view, units, threads)?;
        table_entry(entry, annotation, true, data.rows.len());
        let label = if data.rows.is_empty() {
            "no holes".to_owned()
        } else {
            data.rows
                .iter()
                .map(|r| r.join(" "))
                .collect::<Vec<_>>()
                .join("; ")
        };
        // Docked: where its dock puts it (mitcad#5473).
        let place = table_dock::drawn_place(sheet, annotation.table.as_ref(), &data, scale, entry);
        grid_entry(entry, &data, place, scale);
        title_entry(entry, annotation.kind, &data, units);
        Ok((
            lay_out_table(annotation.id, "hole-table", &data, place, scale),
            label,
            warnings,
        ))
    }

    fn unlisted(&self, annotation: &ViewAnnotation, reference: bool) -> String {
        let what = annotation.picks.first().map_or_else(String::new, |pick| {
            match pick
                .path()
                .first()
                .and_then(|o| self.assembly().occurrence(*o))
            {
                Some(o) => self.assembly().name(o.component),
                None => self.body_name(pick.body),
            }
        });
        if reference {
            return format!("{what} is a reference: its parts list gives it no number");
        }
        format!("no parts list on the sheet lists {what}")
    }

    fn automatic_marks(&self, view: &ViewAt<'_>) -> Vec<Group> {
        let (circles, axes) = self.automatic_mark_parts(view);
        automatic_groups(&circles, &axes, &view.placed.map)
    }

    fn automatic_mark_parts(&self, view: &ViewAt<'_>) -> MarkParts {
        // A pick's, kept with the view's picks (mitcad#5041: worked out
        // from every body of the view two or three times on each pick near
        // a centre); a sheet drawn works them out without them.
        match view.picks.get() {
            Some(picks) => picks.mark_parts(|| self.mark_parts_of(view)),
            None => self.mark_parts_of(view),
        }
    }

    fn mark_parts_of(&self, view: &ViewAt<'_>) -> MarkParts {
        let named = self.named_mark_parts(view);
        // Those hidden one by one left out (mitcad#5933).
        let named = if view.hidden_marks.is_empty() {
            named
        } else {
            shown_marks(view, named)
        };
        (
            named.circles.into_iter().map(|(c, r, _)| (c, r)).collect(),
            named.axes.into_iter().map(|(a, b, _)| (a, b)).collect(),
        )
    }

    fn named_mark_parts(&self, view: &ViewAt<'_>) -> NamedMarks {
        let spec = &view.placed.spec;
        let mut circles: Vec<NamedCircle> = Vec::new();
        let mut axes: Vec<(P2, P2, (usize, FaceName))> = Vec::new();
        for (k, s) in view.shown.iter().enumerate() {
            let Ok(geometry) = self.shown_geometry(s) else {
                continue;
            };
            // Whether the view draws this body's hidden lines (mitcad#5158:
            // chosen per body too).
            let hidden = view.placed.draws_hidden(Some(k));
            let placings = view.drawn_placings(self, s);
            for ((name, curve), placing) in geometry
                .edges
                .iter()
                .flat_map(|edge| placings.iter().map(move |placing| (edge, placing)))
            {
                let CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    start,
                    end,
                } = placed_curve(curve, &placing.transform)
                else {
                    continue;
                };
                let half = annotate::arc_sweep(center, normal, radius, start, end) >= PI - 1e-6;
                let n = mitcad_vec3::unit(normal).unwrap_or([0.0, 0.0, 1.0]);
                if !half
                    || mitcad_vec3::dot(n, spec.toward_eye).abs() < 1.0 - 1e-6
                    || !placing.shows(view, center)
                {
                    continue;
                }
                let c = spec.project(center);
                if !view.sees(c) {
                    continue;
                }
                // Only a circle the view draws (mitcad#1286); points off
                // its ends, eight along it.
                if !hidden {
                    let along: Vec<P2> = annotate::arc_points3(center, normal, radius, start, end)
                        .into_iter()
                        .skip(1)
                        .step_by(4)
                        .map(|p| spec.project(p))
                        .collect();
                    if !view.draws(&along, radius) {
                        continue;
                    }
                }
                match circles
                    .iter_mut()
                    .find(|(o, ..)| (o[0] - c[0]).abs() < 1e-6 && (o[1] - c[1]).abs() < 1e-6)
                {
                    Some(found) => {
                        found.1 = found.1.max(radius);
                        // Once for a circle on a bend, which two legs draw.
                        if !found.2.iter().any(|(j, other)| *j == k && other == name) {
                            found.2.push((k, name.clone()));
                        }
                    }
                    None => circles.push((c, radius, vec![(k, name.clone())])),
                }
            }
            for (face, placing) in geometry
                .cylinders
                .iter()
                .flat_map(|face| placings.iter().map(move |placing| (face, placing)))
            {
                if let Some((
                    Found {
                        seen: seen @ Seen::Axis { a, b, radius },
                        ..
                    },
                    sweep,
                )) = seen_round(view, &geometry, face, placing)
                    && sweep >= PI - 1e-6
                    && view.sees(a)
                    && view.sees(b)
                    && (hidden || draws_outline(view, a, b, radius))
                    && !axes.iter().any(|(c, d, (j, other))| {
                        // Drawn there by the leg before, on their bend.
                        placing.number() > 0
                            && *j == k
                            && *other == face.face
                            && same_place(
                                &seen,
                                &Seen::Axis {
                                    a: *c,
                                    b: *d,
                                    radius,
                                },
                            )
                    })
                {
                    axes.push((a, b, (k, face.face.clone())));
                }
            }
        }
        NamedMarks { circles, axes }
    }

    fn automatic_mark_near(&self, view: &ViewAt<'_>, at: P2, within: f64) -> Option<HiddenMark> {
        if !view.center_marks {
            return None;
        }
        let map = &view.placed.map;
        let named = shown_marks(view, self.named_mark_parts(view));
        let mut best: Option<(f64, HiddenMark)> = None;
        let mut offer = |d: f64, k: usize, edge: Option<EdgeName>, face: Option<FaceName>| {
            let Some(s) = view.shown.get(k) else {
                return;
            };
            if d > within || best.as_ref().is_some_and(|(e, _)| *e <= d) {
                return;
            }
            best = Some((
                d,
                HiddenMark {
                    body: s.body,
                    occurrence: (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone())),
                    edge,
                    face,
                },
            ));
        };
        // A centre mark: its arms from the centre out to their tips.
        for (c, r, names) in &named.circles {
            let centre = map.at(*c);
            let Ok(arms) =
                annotate::center_mark_arms(centre, r * map.scale, &CenterReach::default())
            else {
                continue;
            };
            let d = arms
                .iter()
                .map(|(_, tip)| annotate::segment_distance(at, centre, *tip))
                .fold(f64::INFINITY, f64::min);
            if let Some((k, name)) = names.first() {
                offer(d, *k, Some(name.clone()), None);
            }
        }
        // A centreline: the joined axes, run on past the part; named by a
        // face along it.
        let axes: Vec<(P2, P2)> = named.axes.iter().map(|(a, b, _)| (*a, *b)).collect();
        for (from, to) in annotate::automatic_centerline_ends(&axes, map) {
            let d = annotate::segment_distance(at, from, to);
            let along = named.axes.iter().find(|(a, b, _)| {
                annotate::segment_distance(map.at(*a), from, to) <= 1e-3
                    && annotate::segment_distance(map.at(*b), from, to) <= 1e-3
            });
            if let Some((.., (k, face))) = along {
                offer(d, *k, None, Some(face.clone()));
            }
        }
        best.map(|(_, mark)| mark)
    }

    fn center_mark_lines<'c>(
        &self,
        view: &ViewAt<'_>,
        candidates: &'c [Candidate],
    ) -> Vec<MarkLine<'c>> {
        let map = &view.placed.map;
        // Each mark's centre and its arms' tips (sheet): whole, from the
        // centre out, whatever dashes, gaps and dots the sheet draws them
        // in (mitcad#4238).
        let mut marks: Vec<(P2, [(MarkArm, P2); 4])> = Vec::new();
        if view.center_marks {
            let (circles, _) = self.automatic_mark_parts(view);
            for (c, r) in circles {
                let centre = map.at(c);
                if let Ok(arms) =
                    annotate::center_mark_arms(centre, r * map.scale, &CenterReach::default())
                {
                    marks.push((centre, arms));
                }
            }
        }
        // A centre mark annotation's circle, as it is seen now.
        for (pick, reach) in &view.marked {
            let rim = candidates.iter().find(|c| {
                c.pick.point.is_none()
                    && c.pick
                        == ViewPick {
                            point: None,
                            // One kept without its leg (mitcad#6999).
                            leg: pick.leg.or(c.pick.leg),
                            ..pick.clone()
                        }
            });
            if let Some(Candidate {
                found:
                    Found {
                        seen:
                            Seen::Circle {
                                center,
                                radius,
                                end_on: true,
                                ..
                            },
                        ..
                    },
                ..
            }) = rim
            {
                // Its arms as the sheet draws them (mitcad#3466); none
                // where it cannot be drawn.
                let centre = map.at(*center);
                if let Ok(arms) = annotate::center_mark_arms(centre, radius * map.scale, reach) {
                    marks.push((centre, arms));
                }
            }
        }
        // The centres a click picks, where they are on the sheet; a mark's
        // arms are lines from one.
        let centres: Vec<(&Candidate, P2)> = candidates
            .iter()
            .filter(|c| c.pick.point == Some(PickPoint::Center))
            .map(|c| (c, map.at(c.found.seen.point())))
            .collect();
        let centre_at = |a: P2| {
            centres
                .iter()
                .find(|(_, p)| (p[0] - a[0]).abs() < 1e-6 && (p[1] - a[1]).abs() < 1e-6)
                .map(|(c, _)| *c)
        };
        let mut out = Vec::new();
        for (centre, arms) in &marks {
            let Some(c) = centre_at(*centre) else {
                continue;
            };
            for (arm, tip) in arms {
                // The mark's line as a pick of its own (mitcad#1693):
                // which of its four lines it is.
                out.push(MarkLine {
                    centre: Some(c),
                    line: [*centre, *tip],
                    pick: drawn_pick(&c.pick, Drawn::CenterMark { arm: *arm }),
                });
            }
        }
        // A centre pattern's radial lines (mitcad#1693), as it draws them:
        // through each of its circles' centres, past its rim.
        for pattern in view
            .drawn_by
            .iter()
            .filter(|a| a.kind == AnnotationType::CenterPattern)
        {
            let Ok(seen) = self.pattern_seen(view, pattern) else {
                continue;
            };
            for (hole, found) in pattern.picks.iter().zip(&seen.holes) {
                let h = found.seen.point();
                let d = [h[0] - seen.center[0], h[1] - seen.center[1]];
                let length = d[0].hypot(d[1]);
                if length < 1e-9 {
                    continue;
                }
                let reach = (rim_of(&found.seen) + annotate::CENTER_BEYOND / map.scale) / length;
                let from = [h[0] - d[0] * reach, h[1] - d[1] * reach];
                let to = [h[0] + d[0] * reach, h[1] + d[1] * reach];
                out.push(MarkLine {
                    centre: centre_at(map.at(h)),
                    line: [map.at(from), map.at(to)],
                    pick: drawn_pick(
                        hole,
                        Drawn::PatternLine {
                            pattern: pattern.id,
                        },
                    ),
                });
            }
        }
        out
    }

    fn pattern_seen(
        &self,
        view: &ViewAt<'_>,
        pattern: &ViewAnnotation,
    ) -> Result<PatternSeen, String> {
        // Their own picks whole (never a line drawn for one: no loop).
        let holes = pattern
            .picks
            .iter()
            .map(|p| self.resolve_found(view, &plain_pick(p)))
            .collect::<Result<Vec<Found>, String>>()?;
        if !holes
            .iter()
            .all(|f| matches!(f.seen, Seen::Circle { end_on: true, .. } | Seen::Point(_)))
        {
            return Err("a center pattern is of circles seen end on".to_owned());
        }
        let scale = view.placed.map.scale;
        let centres: Vec<P2> = holes.iter().map(|f| f.seen.point()).collect();
        // As the sheet draws it: within 0.01 mm of paper.
        let (center, radius) = annotate::pattern_circle(&centres, 0.01 / scale)
            .ok_or_else(|| "the center pattern's circles stand on no one circle".to_owned())?;
        let widest = holes.iter().map(|f| rim_of(&f.seen)).fold(0.0, f64::max);
        let arc = annotate::pattern_span(&centres, center).map(|(start, end)| {
            let beyond = (widest + annotate::CENTER_BEYOND / scale) / radius.max(1e-9);
            let start = start - beyond;
            (start, (end + beyond).min(start + TAU))
        });
        // Its centre in the model: in the plane of its first circle's.
        let spec = &view.placed.spec;
        let first = holes[0].at;
        let seen = spec.project(first);
        let at = mitcad_vec3::add(
            mitcad_vec3::add(first, mitcad_vec3::scale(spec.x_axis, center[0] - seen[0])),
            mitcad_vec3::scale(spec.y_axis(), center[1] - seen[1]),
        );
        Ok(PatternSeen {
            holes,
            center,
            radius,
            arc,
            at,
        })
    }

    fn resolve_drawn(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        drawn: Drawn,
    ) -> Result<Found, String> {
        match drawn {
            Drawn::ViewLine { line } if pick.point.is_none() => {
                drawn_lines::found(self, view, pick, line)
            }
            _ => self.work_out_drawn(view, pick, drawn),
        }
    }

    fn work_out_drawn(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        drawn: Drawn,
    ) -> Result<Found, String> {
        let map = &view.placed.map;
        let beyond = annotate::CENTER_BEYOND / map.scale;
        let drawn_by = |id: u32, kind: AnnotationType| {
            view.drawn_by
                .iter()
                .find(|a| a.id == id && a.kind == kind)
                .ok_or_else(|| format!("the {} it is drawn by is gone", noun(kind)))
        };
        // The outer end of a centre mark's line or an end of a centreline
        // (mitcad#4289): the line as the sheet draws it now, its reach
        // included, and that end of it, a point. A point it does not have
        // is refused in the words of the pick's check, which a dimension's
        // picks meet only after they are resolved.
        // A round face's centerline seen from the side has no whole pick.
        // A line drawn in the view by an end too (mitcad#5003).
        if matches!(drawn, Drawn::AxisCenterline { .. })
            || (pick.point.is_some()
                && matches!(
                    drawn,
                    Drawn::CenterMark { .. } | Drawn::Centerline { .. } | Drawn::ViewLine { .. }
                ))
        {
            pick.check_drawn_point()?;
        }
        // A circle's or an arc's centre is no end (mitcad#6705, below).
        if let Some(point) = pick
            .point
            .filter(|p| *p != PickPoint::Center && drawn.takes_end(*p))
        {
            let line = match drawn {
                Drawn::AxisCenterline { mark } => self.axis_centerline(view, pick, mark)?,
                _ => {
                    if let Drawn::CenterMark { .. } = drawn {
                        self.check_center_marked(view, pick)?;
                    }
                    let whole = ViewPick {
                        point: None,
                        ..pick.clone()
                    };
                    self.resolve_drawn(view, &whole, drawn)?
                }
            };
            return line_end(view, line, point);
        }
        match drawn {
            Drawn::AxisCenterline { mark } => self.axis_centerline(view, pick, mark),
            // A thread's lines (mitcad#4573): the thread on the face now.
            Drawn::Thread => thread_picks::resolve(self, view, pick),
            // The line across a thread's end (mitcad#5472).
            Drawn::ThreadEnd { end } => thread_picks::resolve_end(self, view, pick, end),
            // A circle or an arc drawn in the view (mitcad#6705).
            Drawn::ViewArc { arc } => view_arcs::resolve(self, view, pick, arc),
            Drawn::PatternCircle { pattern } => {
                let seen =
                    self.pattern_seen(view, drawn_by(pattern, AnnotationType::CenterPattern)?)?;
                Ok(Found {
                    seen: Seen::Circle {
                        center: seen.center,
                        radius: seen.radius,
                        end_on: true,
                        across: [1.0, 0.0],
                        arc: seen.arc,
                    },
                    at: seen.at,
                })
            }
            Drawn::PatternLine { pattern } => {
                let seen =
                    self.pattern_seen(view, drawn_by(pattern, AnnotationType::CenterPattern)?)?;
                // From the pattern's centre out through the circle's.
                let circle = self.resolve_found(view, &plain_pick(pick))?;
                let h = circle.seen.point();
                let d = [h[0] - seen.center[0], h[1] - seen.center[1]];
                let length = d[0].hypot(d[1]);
                if length < 1e-9 {
                    return Err("the circle lies on its center pattern's center".to_owned());
                }
                let reach = (rim_of(&circle.seen) + beyond) / length;
                Ok(Found {
                    seen: Seen::Line(seen.center, [h[0] + d[0] * reach, h[1] + d[1] * reach]),
                    at: circle.at,
                })
            }
            Drawn::CenterMark { arm } => {
                let circle = self.resolve_found(view, &plain_pick(pick))?;
                let Seen::Circle {
                    center,
                    radius,
                    end_on: true,
                    ..
                } = circle.seen
                else {
                    return Err("a center mark's line is of a circle seen end on".to_owned());
                };
                // As the sheet draws it: from the centre along the sheet's
                // axis, past the rim, as far as its center mark's arm
                // reaches (mitcad#3466).
                let whole = |p: &ViewPick| ViewPick {
                    point: None,
                    on_face: None,
                    on_cut: None,
                    drawn: None,
                    ..p.clone()
                };
                let own = view
                    .marked
                    .iter()
                    .find(|(p, _)| whole(p) == whole(pick))
                    .map_or(0.0, |(_, reach)| reach.arm(arm));
                let c = map.at(center);
                let d = arm.direction();
                let reach = radius * map.scale + annotate::CENTER_BEYOND + own;
                if reach < annotate::MIN_CENTER_LINE {
                    return Err("its center mark's arm is shortened past its center".to_owned());
                }
                let tip = map.view_point([c[0] + d[0] * reach, c[1] + d[1] * reach]);
                Ok(Found {
                    seen: Seen::Line(center, tip),
                    at: circle.at,
                })
            }
            Drawn::Centerline { centerline } => {
                let line = drawn_by(centerline, AnnotationType::Centerline)?;
                let found = line
                    .picks
                    .iter()
                    .map(|p| self.resolve_found(view, &plain_pick(p)))
                    .collect::<Result<Vec<Found>, String>>()?;
                let seen: Vec<Seen> = found.iter().map(|f| f.seen).collect();
                // Its ends as far as they reach (mitcad#3466; paper mm on
                // the sheet, view mm here).
                let more = [line.reach.start / map.scale, line.reach.end / map.scale];
                let (a, b) = annotate::centerline_ends_reaching(&seen, beyond, more)
                    .ok_or_else(|| "its centerline draws no straight line".to_owned())?;
                let n = found.len().max(1) as f64;
                let at = found.iter().fold([0.0; 3], |sum, f| {
                    mitcad_vec3::add(sum, mitcad_vec3::scale(f.at, 1.0 / n))
                });
                Ok(Found {
                    seen: Seen::Line(a, b),
                    at,
                })
            }
            // An edge extension's line along the pick's edge (mitcad#4500):
            // as the sheet draws it from its edges now.
            Drawn::ExtensionLine { extension } => {
                let extension = view
                    .drawn_by
                    .iter()
                    .find(|a| a.id == extension && a.kind == AnnotationType::EdgeExtension)
                    .ok_or_else(|| "the edge extension whose line it is is gone".to_owned())?;
                let own = plain_pick(pick);
                let which = extension
                    .picks
                    .iter()
                    .position(|p| plain_pick(p) == own)
                    .ok_or_else(|| "its edge is not one of its edge extension's".to_owned())?;
                let edges = extension
                    .picks
                    .iter()
                    .map(|p| match self.resolve_found(view, &plain_pick(p))?.seen {
                        Seen::Line(a, b) => Ok((a, b)),
                        _ => Err("an edge of its edge extension is no longer straight".to_owned()),
                    })
                    .collect::<Result<Vec<(P2, P2)>, String>>()?;
                let reach = extension.line_offset.unwrap_or(annotate::EXTENSION_LENGTH);
                let (a, b) =
                    annotate::extension_line(&edges, which, reach, view.extension_gap, map.scale)?;
                Ok(Found {
                    seen: Seen::Line(a, b),
                    at: self.resolve_found(view, &own)?.at,
                })
            }
            // A straight line drawn in the view (mitcad#4500): where its
            // references take it now, else where it was placed, as the
            // sheet draws it.
            Drawn::ViewLine { line } => {
                let item = drawn_lines::line(view, line)
                    .ok_or_else(|| "the line drawn in the view is gone".to_owned())?;
                let drawn = drawn_item(self, view, item);
                let SketchItem::Line { from, to, .. } = drawn else {
                    return Err("the line drawn in the view is gone".to_owned());
                };
                // In the model: at the first point of it that refers to one
                // the view sees. A reference that leads back to the line
                // (mitcad#6719) is of no point of the model.
                let at = item
                    .refs()
                    .iter()
                    .flatten()
                    .filter(|r| !drawn_lines::leads_to(view, item, r))
                    .find_map(|r| self.resolve_found(view, r).ok())
                    .map(|f| f.at)
                    .ok_or_else(|| {
                        "the points the line drawn in the view refers to are no longer in the view"
                            .to_owned()
                    })?;
                Ok(Found {
                    seen: Seen::Line(from, to),
                    at,
                })
            }
            Drawn::EdgeExtension { extension } => {
                let extension = view
                    .drawn_by
                    .iter()
                    .find(|a| a.id == extension && a.kind == AnnotationType::EdgeExtension)
                    .ok_or_else(|| {
                        "the edge extension whose lines crossed there is gone".to_owned()
                    })?;
                let [first, second] = extension.picks.as_slice() else {
                    return Err(
                        "its edge extension runs one edge on: no two lines cross".to_owned()
                    );
                };
                // Its edges as the view sees them now, as the sheet draws the
                // extension from them.
                let line = |p: &ViewPick| -> Result<(P2, P2), String> {
                    match self.resolve_found(view, &plain_pick(p))?.seen {
                        Seen::Line(a, b) => Ok((a, b)),
                        _ => Err("an edge of its edge extension is no longer straight".to_owned()),
                    }
                };
                let (a1, b1) = line(first)?;
                let (a2, b2) = line(second)?;
                let corner = annotate::extension_crossing([a1, b1], [a2, b2])?;
                // In the model: on the first edge's line (its ends' points,
                // which a view from an angle sees too), else in the view's
                // plane through the edge.
                let end = |point: PickPoint| {
                    self.resolve_found(
                        view,
                        &ViewPick {
                            point: Some(point),
                            ..plain_pick(first)
                        },
                    )
                };
                use mitcad_vec3::vec2::{dot as dot2, sub as sub2};
                let at = match (end(PickPoint::Start), end(PickPoint::End)) {
                    (Ok(s), Ok(e)) => {
                        let (s2, e2) = (s.seen.point(), e.seen.point());
                        let d = sub2(e2, s2);
                        let t = dot2(sub2(corner, s2), d) / dot2(d, d).max(1e-24);
                        mitcad_vec3::add(s.at, mitcad_vec3::scale(sub3(e.at, s.at), t))
                    }
                    _ => {
                        let edge = self.resolve_found(view, &plain_pick(first))?.at;
                        let spec = &view.placed.spec;
                        let seen = spec.project(edge);
                        mitcad_vec3::add(
                            mitcad_vec3::add(
                                edge,
                                mitcad_vec3::scale(spec.x_axis, corner[0] - seen[0]),
                            ),
                            mitcad_vec3::scale(spec.y_axis(), corner[1] - seen[1]),
                        )
                    }
                };
                Ok(Found {
                    seen: Seen::Point(corner),
                    at,
                })
            }
        }
    }

    fn crossing_candidates(&self, view: &ViewAt<'_>) -> Vec<Candidate> {
        view.drawn_by
            .iter()
            .filter(|a| a.kind == AnnotationType::EdgeExtension && a.picks.len() == 2)
            .filter_map(|extension| {
                let pick = drawn_pick(
                    &extension.picks[0],
                    Drawn::EdgeExtension {
                        extension: extension.id,
                    },
                );
                // Where the view shows it (beside a break's bands, in a
                // detail's circle).
                let found = self.resolve_found(view, &pick).ok()?;
                view.sees(found.seen.point()).then_some(Candidate {
                    pick,
                    found,
                    line: None,
                })
            })
            .collect()
    }

    fn axis_centerline(
        &self,
        view: &ViewAt<'_>,
        pick: &ViewPick,
        mark: Option<u32>,
    ) -> Result<Found, String> {
        let map = &view.placed.map;
        match mark {
            // A center mark annotation on the face: its line as the sheet
            // draws it, from its own pick, as a centreline of the face's
            // axis with its ends' reach (mitcad#3466).
            Some(id) => {
                let mark = view
                    .drawn_by
                    .iter()
                    .find(|a| a.id == id && a.kind == AnnotationType::CenterMark)
                    .ok_or_else(|| {
                        format!(
                            "the {} it is drawn by is gone",
                            noun(AnnotationType::CenterMark)
                        )
                    })?;
                let first = mark.picks.first().ok_or_else(|| {
                    format!(
                        "the {} it is drawn by is gone",
                        noun(AnnotationType::CenterMark)
                    )
                })?;
                let face = self.resolve_found(view, &plain_pick(first))?;
                if !matches!(face.seen, Seen::Axis { .. }) {
                    return Err(
                        "its center mark is no longer on a round face seen from the side"
                            .to_owned(),
                    );
                }
                let beyond = annotate::CENTER_BEYOND / map.scale;
                let more = [mark.reach.start / map.scale, mark.reach.end / map.scale];
                let (a, b) = annotate::centerline_ends_reaching(&[face.seen], beyond, more)
                    .ok_or_else(|| "its centerline draws no straight line".to_owned())?;
                Ok(Found {
                    seen: Seen::Line(a, b),
                    at: face.at,
                })
            }
            // The view's automatic centreline through the face's axis.
            None => {
                if !view.center_marks {
                    return Err("the view no longer draws its automatic centerlines".to_owned());
                }
                // The face whole: the pick's point is the centreline's end.
                let whole = ViewPick {
                    point: None,
                    ..plain_pick(pick)
                };
                let face = self.resolve_found(view, &whole)?;
                if !matches!(face.seen, Seen::Axis { .. }) {
                    return Err(
                        "its round face is no longer seen from the side: no centerline runs \
                         along it"
                            .to_owned(),
                    );
                }
                let (_, axes) = self.automatic_mark_parts(view);
                let lines = annotate::automatic_centerline_ends(&axes, map);
                automatic_axis_line(map, &face, &lines).ok_or_else(|| {
                    "the view no longer draws a centerline along its round face's axis".to_owned()
                })
            }
        }
    }

    fn check_center_marked(&self, view: &ViewAt<'_>, pick: &ViewPick) -> Result<(), String> {
        let bare = |p: &ViewPick| ViewPick {
            point: None,
            on_face: None,
            on_cut: None,
            drawn: None,
            ..p.clone()
        };
        // A center mark annotation on its circle.
        if view.marked.iter().any(|(p, _)| bare(p) == bare(pick)) {
            return Ok(());
        }
        // An automatic one: on a circle the view marks itself.
        // Its circle whole (the pick's own point is the mark's end, not
        // the circle's): its centre where the view draws it.
        if view.center_marks {
            let circle = self.resolve_found(view, &bare(pick))?;
            let Seen::Circle {
                center: c,
                end_on: true,
                ..
            } = circle.seen
            else {
                return Err("a center mark's line is of a circle seen end on".to_owned());
            };
            let (circles, _) = self.automatic_mark_parts(view);
            if circles
                .iter()
                .any(|(o, _)| (o[0] - c[0]).abs() < 1e-6 && (o[1] - c[1]).abs() < 1e-6)
            {
                return Ok(());
            }
        }
        Err(format!(
            "the {} it is drawn by is gone",
            noun(AnnotationType::CenterMark)
        ))
    }

    fn center_end_candidates(&self, view: &ViewAt<'_>, candidates: &[Candidate]) -> Vec<Candidate> {
        let map = &view.placed.map;
        let mut out: Vec<Candidate> = Vec::new();
        let offer = |out: &mut Vec<Candidate>, pick: ViewPick, found: Found| {
            if view.sees(found.seen.point()) && !out.iter().any(|c| c.pick == pick) {
                out.push(Candidate {
                    pick,
                    found,
                    line: None,
                });
            }
        };
        // Each arm's outer end of the centre marks it draws: its line as a
        // pick of it finds it (the mark's own reach where an annotation
        // draws it), without asking again whether the view marks it.
        for mark in self.center_mark_lines(view, candidates) {
            let Some(drawn @ Drawn::CenterMark { .. }) = mark.pick.drawn else {
                continue;
            };
            let Ok(found) = self
                .resolve_drawn(view, &mark.pick, drawn)
                .and_then(|line| line_end(view, line, PickPoint::End))
            else {
                continue;
            };
            let pick = ViewPick {
                point: Some(PickPoint::End),
                ..mark.pick
            };
            offer(&mut out, pick, found);
        }
        // Both ends of its centreline annotations, and of its center mark
        // annotations on round faces seen from the side.
        for annotation in &view.drawn_by {
            let drawn = match annotation.kind {
                AnnotationType::Centerline => Drawn::Centerline {
                    centerline: annotation.id,
                },
                AnnotationType::CenterMark => Drawn::AxisCenterline {
                    mark: Some(annotation.id),
                },
                _ => continue,
            };
            let Some(first) = annotation.picks.first() else {
                continue;
            };
            for point in [PickPoint::Start, PickPoint::End] {
                let pick = ViewPick {
                    point: Some(point),
                    ..drawn_pick(first, drawn)
                };
                if let Ok(found) = self.resolve_found(view, &pick) {
                    offer(&mut out, pick, found);
                }
            }
        }
        // Both ends of its automatic centrelines, each by the face whose
        // axis ends nearest it.
        let faces: Vec<&Candidate> = candidates
            .iter()
            .filter(|c| round_face_pick(&c.pick) && matches!(c.found.seen, Seen::Axis { .. }))
            .collect();
        if view.center_marks && !faces.is_empty() {
            let (_, axes) = self.automatic_mark_parts(view);
            let lines = annotate::automatic_centerline_ends(&axes, map);
            let mut ends: Vec<(f64, ViewPick, Found)> = Vec::new();
            for face in faces {
                let Some(line) = automatic_axis_line(map, &face.found, &lines) else {
                    continue;
                };
                let (Seen::Axis { a, b, .. }, Seen::Line(p, q)) = (face.found.seen, line.seen)
                else {
                    continue;
                };
                for (point, own, end) in [(PickPoint::Start, a, p), (PickPoint::End, b, q)] {
                    let gap = (own[0] - end[0]).hypot(own[1] - end[1]);
                    let pick = ViewPick {
                        point: Some(point),
                        ..drawn_pick(&face.pick, Drawn::AxisCenterline { mark: None })
                    };
                    let Ok(found) = line_end(view, line, point) else {
                        continue;
                    };
                    let same = ends.iter_mut().find(|(_, _, f)| {
                        let e = f.seen.point();
                        (e[0] - end[0]).hypot(e[1] - end[1]) <= 1e-9
                    });
                    match same {
                        Some(slot) if slot.0 <= gap => {}
                        Some(slot) => *slot = (gap, pick, found),
                        None => ends.push((gap, pick, found)),
                    }
                }
            }
            for (_, pick, found) in ends {
                offer(&mut out, pick, found);
            }
        }
        // Both ends of the lines drawn in the view that refer to the model
        // (mitcad#5003), where they are drawn now.
        for line in view.view_lines.iter().filter_map(view_line_pick) {
            for point in [PickPoint::Start, PickPoint::End] {
                let pick = ViewPick {
                    point: Some(point),
                    ..line.clone()
                };
                if let Ok(found) = self.resolve_found(view, &pick) {
                    offer(&mut out, pick, found);
                }
            }
        }
        out
    }

    fn drawn_candidates(
        &self,
        view: &ViewAt<'_>,
        candidates: &[Candidate],
        circles: bool,
    ) -> Vec<Candidate> {
        let found = |pick: ViewPick, line: Option<[P2; 2]>| {
            self.resolve_found(view, &pick)
                .ok()
                .map(|found| Candidate { pick, found, line })
        };
        let mut out = Vec::new();
        if circles {
            for pattern in view
                .drawn_by
                .iter()
                .filter(|a| a.kind == AnnotationType::CenterPattern)
            {
                let Some(first) = pattern.picks.first() else {
                    continue;
                };
                let pick = drawn_pick(
                    first,
                    Drawn::PatternCircle {
                        pattern: pattern.id,
                    },
                );
                out.extend(found(pick, None));
            }
            // The circles and arcs drawn in the view (mitcad#6705).
            if view.crossings {
                out.extend(view_arcs::candidates(self, view));
            }
            return out;
        }
        let map = &view.placed.map;
        for mark in self.center_mark_lines(view, candidates) {
            let line = [map.view_point(mark.line[0]), map.view_point(mark.line[1])];
            out.extend(found(mark.pick, Some(line)));
        }
        for centerline in view
            .drawn_by
            .iter()
            .filter(|a| a.kind == AnnotationType::Centerline)
        {
            let Some(first) = centerline.picks.first() else {
                continue;
            };
            let pick = drawn_pick(
                first,
                Drawn::Centerline {
                    centerline: centerline.id,
                },
            );
            if let Some(mut c) = found(pick, None)
                && let Seen::Line(a, b) = c.found.seen
            {
                c.line = Some([a, b]);
                out.push(c);
            }
        }
        out
    }

    fn marks_drawn(&self, view: &ViewAt<'_>) {
        view.mark_tips.get_or_init(|| {
            let map = &view.placed.map;
            let mut tips: Vec<annotate::MarkTips> = Vec::new();
            // Its automatic marks, as `automatic_marks` draws them.
            if view.center_marks {
                let (circles, _) = self.automatic_mark_parts(view);
                for (c, r) in circles {
                    let centre = map.at(c);
                    if let Ok(arms) =
                        annotate::center_mark_arms(centre, r * map.scale, &CenterReach::default())
                    {
                        tips.push((centre, arms));
                    }
                }
            }
            // Its center mark annotations on a circle seen end on, shown,
            // their reach with the drawing's (`drawn_by` has it).
            for mark in view
                .drawn_by
                .iter()
                .filter(|a| a.kind == AnnotationType::CenterMark && !a.hidden)
            {
                let Some(pick) = mark.picks.first() else {
                    continue;
                };
                if let Ok(Found {
                    seen:
                        Seen::Circle {
                            center,
                            radius,
                            end_on: true,
                            ..
                        },
                    ..
                }) = self.resolve_found(view, pick)
                {
                    let centre = map.at(center);
                    if let Ok(arms) =
                        annotate::center_mark_arms(centre, radius * map.scale, &mark.reach)
                    {
                        tips.push((centre, arms));
                    }
                }
            }
            tips
        });
    }
}

/// A line, an arc or a text as the sheet shows it (mitcad#2483): a text's
/// parameter references filled in, and its other names in braces as the
/// title block's fields of its `sheet` show them, with `component`'s
/// properties (mitcad#5049, mitcad#5145), with the drawing's decimal
/// separator (mitcad#4118); with the parameters it refers to that the
/// design lacks.
fn sketch_shown<K: Kernel>(
    doc: &Document<K>,
    item: &SketchItem,
    sheet: &TitleContext<'_>,
    component: Option<ComponentUid>,
) -> (SketchItem, Vec<String>) {
    let mut missing: Vec<String> = Vec::new();
    let mut shown = item.clone();
    if let SketchItem::Text { text, .. } = &mut shown
        && text.contains('{')
    {
        *text = doc.with_parameters(text, sheet, component, &mut missing);
    }
    (shown, missing)
}

/// The component whose properties a text in a view and a leader note on
/// it show (mitcad#5049), as `{Mass}` or `{Identity/Customer}`: what the
/// view shows. A view of the whole design or component, the drawing's
/// component; of one occurrence, that occurrence's component; of chosen
/// bodies or a Flat Pattern, the component of the deepest occurrence
/// that holds every body it shows (`shown`: the bodies the view draws,
/// none when it is not drawn), else the drawing's. None when that cannot
/// be told (a view of chosen bodies not drawn, an occurrence gone).
pub(super) fn view_component<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheet: &DrawingSheet,
    view: u32,
    shown: Option<&[Shown]>,
) -> Option<ComponentUid> {
    let at_path = |path: &[OccurrenceUid]| match path.last() {
        None => Some(drawing.component),
        Some(last) => doc.assembly().occurrence(*last).map(|o| o.component),
    };
    match sheet.subject(view) {
        // A model space viewport shows the drawing's own 2D drafting: the
        // drawing's component.
        Subject::Design | Subject::ModelSpace { .. } => Some(drawing.component),
        Subject::Occurrence { occurrence } => at_path(&occurrence.0),
        Subject::Bodies { .. } | Subject::FlatPattern { .. } | Subject::DisplayState { .. } => {
            let shown = shown?;
            let (first, rest) = shown.split_first()?;
            let mut common: &[OccurrenceUid] = &first.path;
            for s in rest {
                let same = common
                    .iter()
                    .zip(&s.path)
                    .take_while(|(a, b)| a == b)
                    .count();
                common = &common[..same];
            }
            at_path(common)
        }
    }
}

/// Why a line or an arc that refers to the model, or a hatch, in a view
/// that cannot be drawn is broken (mitcad#3323).
const VIEW_NOT_DRAWN: &str =
    "its view cannot be drawn, so what it refers to is not found; it is drawn where it was placed";

/// The message of a text whose parameters the design lacks (mitcad#2483).
pub(crate) fn missing_parameters_message(missing: &[String]) -> String {
    match missing {
        [one] => format!("the design has no parameter {one}: its reference is shown as written"),
        _ => format!(
            "the design has no parameters {}: their references are shown as written",
            missing.join(", ")
        ),
    }
}

/// A note's or a text's entry and the sheet's warnings when it refers to
/// parameters the design lacks (mitcad#2483): a warning about it, `what`
/// naming it in the sheet's list.
fn note_missing_parameters(
    entry: &mut Value,
    id: u32,
    missing: &[String],
    warnings: &mut Vec<String>,
    what: &str,
) {
    if missing.is_empty() {
        return;
    }
    let message = missing_parameters_message(missing);
    if entry.get("warning").is_none() {
        entry["warning"] = json!(message);
    }
    entry["missing_parameters"] = json!(missing);
    add_annotation_notice(entry, &id, &message);
    warnings.push(format!("{what}: {message}"));
}

/// Gives an annotation's entry in the `drawing` query its notice
/// (mitcad#1040): a broken annotation, or one laid out with a caveat, is a
/// warning about it (`level` and `notices`).
pub(crate) fn add_annotation_notice(
    entry: &mut Value,
    id: &impl ToString,
    message: &impl ToString,
) {
    let notice = Notice::warning(message.to_string()).with_target(id.to_string());
    entry["level"] = json!(notice.level.as_str());
    let mut notices = entry["notices"].as_array().cloned().unwrap_or_default();
    notices.push(notice.to_json());
    entry["notices"] = Value::Array(notices);
}

/// A line's, an arc's or a text's entry in the `drawing` query
/// (mitcad#729): its file form with its view (null on the sheet), its
/// words and its box; a line's or an arc's `width` and `pattern` always
/// (mitcad#1447: the file form leaves them out or gives the pen's name).
fn sketch_entry(item: &SketchItem, view: Option<u32>, laid: &annotate::Laid) -> Value {
    let mut entry = serde_json::to_value(item).unwrap_or(Value::Null);
    if let SketchItem::Line { pen, .. } | SketchItem::Arc { pen, .. } = item {
        entry["width"] = json!(pen.width);
        entry["pattern"] = json!(pen.pattern);
    }
    // A whole turn is a circle (mitcad#4685, the Circle tool's).
    if let SketchItem::Arc { start, end, .. } = item
        && end - start >= TAU - 1e-9
    {
        entry["circle"] = json!(true);
    }
    entry["view"] = json!(view);
    entry["broken"] = json!(false);
    entry["label"] = json!(item.label());
    entry["box"] = bounds_json(&laid.bounds);
    entry
}

/// A line, an arc or a text of a command (mitcad#729), its sheet points
/// taken into the coordinates `map` puts on the sheet: a line from its two
/// points, an arc about its first from the second counter-clockwise to the
/// third (a whole circle when the third lies the way the second does), a
/// text at `at`.
#[allow(clippy::too_many_arguments)]
fn sketch_item(
    kind: &str,
    id: u32,
    points: &[P2],
    at: Option<P2>,
    text: Option<&str>,
    height: Option<f64>,
    pen: SketchPen,
    map: &ViewMap,
) -> Result<SketchItem, ApiError> {
    let local = |p: P2| map.view_point(p);
    match kind {
        "line" => {
            let [from, to] = points else {
                return Err(ApiError(
                    "a line takes its two ends on the sheet, `points`".to_owned(),
                ));
            };
            Ok(SketchItem::Line {
                id,
                from: local(*from),
                to: local(*to),
                pen,
                refs: Vec::new(),
                rectangle: None,
            })
        }
        "arc" => {
            let [center, start, end] = points else {
                return Err(ApiError(
                    "an arc takes its center, start and end on the sheet, `points`".to_owned(),
                ));
            };
            let c = local(*center);
            let (radius, from, to) = annotate::arc_through(c, local(*start), local(*end));
            Ok(SketchItem::Arc {
                id,
                center: c,
                radius,
                start: from,
                end: to,
                pen,
                refs: Vec::new(),
            })
        }
        _ => {
            if !points.is_empty() {
                return Err(ApiError(
                    "a text has its place, `at`, not points".to_owned(),
                ));
            }
            let at = at.ok_or_else(|| ApiError("a text needs its place, `at`".to_owned()))?;
            Ok(SketchItem::Text {
                id,
                text: text.unwrap_or_default().to_owned(),
                at: local(at),
                height,
                style: TextStyle::NORMAL,
            })
        }
    }
}

/// A table's entry in the `drawing` query: the columns it shows, those it
/// can show (its type's own, and a parts list's property columns) with
/// their headers, and how many rows it has.
/// A bend table's entry in the `drawing` query (mitcad#3124): as a hole
/// table's, with its rows' cells, which the bends' numbers order.
fn bend_table_entry(entry: &mut Value, annotation: &ViewAnnotation, data: &TableData) {
    let Some(table) = &annotation.table else {
        return;
    };
    entry["columns"] = json!(table.shown_bend_columns());
    entry["available"] = json!(
        BEND_COLUMNS
            .iter()
            .map(|c| available_column(table, c))
            .collect::<Vec<_>>()
    );
    entry["sort"] = json!(table.bend_sort_column());
    entry["rows"] = json!(data.rows.len());
    entry["cells"] = json!(data.rows);
}

/// A column a table can show as its entry lists it: its key, its header as
/// the table shows it and its own header (mitcad#4704: a header typed for it
/// replaces its own).
fn available_column(table: &TableSettings, column: &str) -> Value {
    let own = header(column);
    let shown = table
        .column_format(column)
        .header
        .unwrap_or_else(|| own.clone());
    json!({"column": column, "header": shown, "default_header": own})
}

/// Where a table's grid lies on the sheet, in its entry (mitcad#4704): the
/// x of its columns' borders from left to right and the y of its top and
/// bottom, sheet mm, so that the sheet can drag a column's border.
/// A split table's (mitcad#5522): its first block's, and every block's in
/// `grid.blocks` (the first block's first) when it is drawn in more than
/// one, so that the sheet can drag a column's border in any of them.
fn grid_entry(entry: &mut Value, data: &TableData, place: P2, scale: f64) {
    let blocks = table_block_edges(data, place, scale);
    let edges = &blocks[0];
    entry["grid"] = json!({"x": edges.x, "top": edges.top, "bottom": edges.bottom});
    if blocks.len() > 1 {
        entry["grid"]["blocks"] = blocks
            .iter()
            .map(|b| json!({"x": b.x, "top": b.top, "bottom": b.bottom}))
            .collect();
    }
}

/// A table's title in its entry (mitcad#5427): the title the sheet draws
/// over it (`shown_title`, empty when it has none) and its type's own
/// (`default_title`), which it draws while its title is left out, so that
/// the panel's Title field holds what the sheet shows.
fn title_entry(entry: &mut Value, kind: AnnotationType, data: &TableData, units: Units) {
    entry["shown_title"] = json!(data.title.trim());
    entry["default_title"] = json!(own_title(kind, units));
}

fn table_entry(entry: &mut Value, annotation: &ViewAnnotation, holes: bool, rows: usize) {
    let Some(table) = &annotation.table else {
        return;
    };
    let shown = table.shown_columns(holes);
    let own: &[&str] = if holes { &HOLE_COLUMNS } else { &PARTS_COLUMNS };
    let mut available: Vec<String> = own.iter().map(|c| (*c).to_owned()).collect();
    for column in &shown {
        if !available.contains(column) {
            available.push(column.clone());
        }
    }
    entry["columns"] = json!(shown);
    entry["available"] = json!(
        available
            .iter()
            .map(|c| available_column(table, c))
            .collect::<Vec<_>>()
    );
    entry["sort"] = json!(table.sort_column(holes));
    entry["rows"] = json!(rows);
}

/// A parts list's shown Part Number and Description columns with an empty
/// cell (mitcad#2138): the table's panel then says where they are set.
fn empty_identity_columns(annotation: &ViewAnnotation, rows: &[Vec<String>]) -> Vec<&'static str> {
    let Some(table) = &annotation.table else {
        return Vec::new();
    };
    let shown = table.shown_columns(false);
    ["part_number", "description"]
        .into_iter()
        .filter(|column| {
            shown.iter().position(|c| c == column).is_some_and(|i| {
                rows.iter()
                    .any(|cells| cells.get(i).is_none_or(|cell| cell.trim().is_empty()))
            })
        })
        .collect()
}

/// A pick as an annotation of a pictorial view takes it: its point, so
/// that an aligned dimension runs from one to the other; as seen elsewhere.
/// `points`: [`ViewAt::true_distance`].
fn shown_seen(points: bool, found: &Found) -> Seen {
    if points {
        match found.seen {
            Seen::Line(..) | Seen::Axis { .. } => Seen::Point(found.seen.point()),
            other => other,
        }
    } else {
        found.seen
    }
}

/// The side a surface finish symbol stands on, square to its pick
/// (mitcad#4170, [`annotate::finish_side`]): away from the material its
/// view shows beside its tip, inside a section's cut face or a planar face
/// the view sees face on; else away from the view's middle. None where its
/// pick is not found or runs no way at its tip (a point).
fn finish_stand<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
) -> Option<FinishSide> {
    let pick = annotation.picks.first()?;
    let points = view.true_distance(annotation.kind, annotation.along, &annotation.picks);
    let seen = shown_seen(points, &doc.resolve_found(view, pick).ok()?);
    let cuts = &view.placed.projection.cuts;
    annotate::finish_side(annotation, &seen, &view.frame(), |q| {
        cuts.iter().any(|cut| inside_outline(q, cut)) || doc.face_on_at(view, q).is_some()
    })
}

pub(super) fn bounds_json(b: &Bounds) -> Value {
    if b.is_empty() {
        Value::Null
    } else {
        json!([b.min, b.max])
    }
}

/// A dimension's value `value` in words, with the drawing's decimals where
/// it has none of its own (mitcad#729), and why a fit code's deviations are
/// not shown, if they are not: as the sheet writes it.
fn dimension_words(
    annotation: &ViewAnnotation,
    value: f64,
    units: WordUnits,
    defaults: &DrawingDefaults,
    thread: Option<&str>,
) -> (annotate::ValueText, Option<String>) {
    let mut format = annotation.format.clone();
    if format.decimals.is_none() {
        format.decimals = defaults.decimals;
    }
    // Its alternate units, else the drawing's (mitcad#8119).
    format.alternate_units = defaults.alternate_units(format.alternate_units);
    value_text_as(
        annotation.kind.measure_kind(),
        &format,
        annotation.tolerance.as_ref(),
        value,
        units,
        thread,
    )
}

/// The units a sheet writes its values in: its own, else the document's
/// default length unit, under the drawing's standard. None for a sheet the
/// drawing does not have or a unit it does not know.
fn sheet_word_units<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
) -> Option<WordUnits> {
    let units = match &drawing.sheets.get(si)?.units {
        Some(symbol) => Units::by_symbol(symbol)?,
        None => Units::of(doc.parameters().context().default_length_unit),
    }
    .for_drawing(&drawing.defaults);
    Some(WordUnits::of_sheet(units))
}

/// A table's grid as the sheet draws it now (mitcad#5247: its header row
/// put on the other side keeps the grid's lower left corner): its entry's
/// `grid`, None while the table cannot be drawn.
fn drawn_table_edges<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    id: u32,
) -> Option<TableEdges> {
    let units = match &drawing.sheets.get(si)?.units {
        Some(symbol) => Units::by_symbol(symbol)?,
        None => Units::of(doc.parameters().context().default_length_unit),
    }
    .for_drawing(&drawing.defaults);
    let drawn = doc.annotate_sheet(drawing, si, evaluated, units, &[], None);
    let entry = drawn.entries.iter().find(|e| e["id"] == id)?;
    let grid = entry.get("grid")?;
    Some(TableEdges {
        x: grid["x"]
            .as_array()?
            .iter()
            .map(Value::as_f64)
            .collect::<Option<Vec<f64>>>()?,
        top: grid["top"].as_f64()?,
        bottom: grid["bottom"].as_f64()?,
    })
}

/// A balloon laid out as a drag puts it (mitcad#4558: the sheet draws it
/// there while it is dragged), with its number as the sheet draws it: the
/// row of the first parts list of the sheet that lists what it picks, its
/// own view's lists first; `?` when none does. `view_id`: its view's id.
pub(super) fn dragged_balloon<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    view_id: u32,
    view: &ViewAt<'_>,
    balloon: &ViewAnnotation,
) -> Option<annotate::Laid> {
    let sheet = drawing.sheets.get(si)?;
    let words_units = sheet_word_units(doc, drawing, si)?;
    let letters = doc.all_datum_letters();
    let datums: Vec<&str> = letters.iter().map(String::as_str).collect();
    let mut lists: Vec<PartsList> = Vec::new();
    for v in &sheet.views {
        for a in v
            .annotations
            .iter()
            .filter(|a| a.kind == AnnotationType::PartsList)
        {
            if let Ok(list) = doc
                .view_at(drawing, si, evaluated, v.id)
                .and_then(|at| doc.parts_list_of(a, v.id, &at))
            {
                lists.push(list);
            }
        }
    }
    let number = balloon.picks.first().and_then(|pick| {
        let own = lists.iter().filter(|l| l.view == view_id);
        let others = lists.iter().filter(|l| l.view != view_id);
        own.chain(others).find_map(|l| {
            let (key, placement) = l.row_of(doc.assembly(), pick.body, pick.path())?;
            l.item(key, &placement)
        })
    });
    let number = number.map_or_else(|| "?".to_owned(), |n| n.to_string());
    doc.lay_out_annotation(
        balloon,
        view,
        words_units,
        &datums,
        Some(number.as_str()),
        &drawing.defaults,
    )
    .ok()
    .map(|(laid, _, _, _)| laid)
}

/// What its view sees of an annotation's picks now and the value it
/// measures there (none for what measures nothing): on a pictorial view,
/// or on a view along no axis, an aligned dimension's value is the true
/// distance of its picks. Why not, when a pick is gone.
/// Why an angle cannot be measured on its picks, if it cannot: an angle
/// is between straight edges, and a free-form edge's chord is none
/// (mitcad#3178) unless the view draws the edge as it (mitcad#6832), nor is
/// a circle unless the view sees it edge on (mitcad#6126).
fn angle_on_straight_edges<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    kind: AnnotationType,
    picks: &[ViewPick],
) -> Result<(), String> {
    if kind == AnnotationType::Angle && picks.iter().any(|p| free_form(doc, view, p)) {
        return Err(
            "an angle is between two straight edges: a curved edge has no straight line to \
             measure it on"
                .to_owned(),
        );
    }
    if kind == AnnotationType::Angle
        && picks.iter().any(|p| {
            whole_edge_is(doc, view, p, |_, _, curve, transform| {
                matches!(curve, CurveGeometry::Circle { .. })
                    && !circle_edge_on(view, curve, transform)
            })
        })
    {
        return Err("an angle is between two straight edges".to_owned());
    }
    Ok(())
}

/// How its view sees a linear dimension's reference edge (mitcad#5429),
/// None for an annotation without one; why not, when the edge is gone or
/// is no straight line there.
fn reference_seen<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
) -> Result<Option<Seen>, String> {
    let Some(reference) = &annotation.reference else {
        return Ok(None);
    };
    let found = doc
        .resolve_found(view, reference)
        .map_err(|e| format!("its reference edge is not found: {e}"))?;
    straight_reference(&found.seen)?;
    Ok(Some(found.seen))
}

/// Why a reference edge (mitcad#5429) as the view sees it sets no
/// direction, if it does not: it is a straight line of some length.
fn straight_reference(seen: &Seen) -> Result<(), String> {
    match seen {
        Seen::Line(a, b) if (b[0] - a[0]).hypot(b[1] - a[1]) > 1e-9 => Ok(()),
        Seen::Line(..) => {
            Err("the reference edge is seen end on: it sets no direction in this view".to_owned())
        }
        _ => Err(
            "the reference edge is not straight: only a straight edge sets the direction"
                .to_owned(),
        ),
    }
}

/// A linear dimension's reference edge (mitcad#5429) as a command gives
/// it, a pick or a sheet point on it, with how its view sees it: a
/// straight edge of that view, picked whole; why not.
fn reference_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    input: &PickInput,
) -> Result<(ViewPick, Seen), ApiError> {
    let pick = match input {
        PickInput::Pick(pick) => pick.clone(),
        PickInput::Drawn(_) => return Err(ApiError(sheet_drawn::NOT_ON_VIEW.to_owned())),
        PickInput::Point(at) => {
            doc.pick_at(view, *at, Want::Line)
                .ok_or_else(|| {
                    ApiError(
                        "no straight edge there to set the direction: click a straight edge of \
                         the same view"
                            .to_owned(),
                    )
                })?
                .pick
        }
    };
    let found = doc
        .resolve_found(view, &pick)
        .map_err(|e| ApiError(format!("the reference edge is not found on the view: {e}")))?;
    straight_reference(&found.seen).map_err(ApiError)?;
    Ok((pick, found.seen))
}

/// What its view sees of an annotation's picks (`seen`) as its layout
/// takes them: its reference edge after them (mitcad#5429), as
/// `annotate::linear_axes` takes them.
fn with_reference<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
    seen: Vec<Seen>,
) -> Result<Vec<Seen>, String> {
    Ok(annotate::seen_with_reference(
        seen,
        reference_seen(doc, view, annotation)?,
    ))
}

fn measured<K: Kernel>(
    doc: &Document<K>,
    annotation: &ViewAnnotation,
    view: &ViewAt<'_>,
) -> Result<(Vec<Seen>, Option<f64>), String> {
    let found = tangent_sides::found_of(doc, view, annotation)?;
    angle_on_straight_edges(doc, view, annotation.kind, &annotation.picks)?;
    view_arcs::sized(view, annotation.kind, &annotation.picks)?;
    let points = view.true_distance(annotation.kind, annotation.along, &annotation.picks);
    let seen: Vec<Seen> = found.iter().map(|f| shown_seen(points, f)).collect();
    // Its reference edge after its picks (mitcad#5429).
    let seen = with_reference(doc, view, annotation, seen)?;
    let mut value = annotate::measure(annotation, &seen)?;
    if points && annotation.kind == AnnotationType::Linear && found.len() == 2 {
        value = Some(mitcad_vec3::distance(found[0].at, found[1].at));
    }
    Ok((seen, value))
}

/// An annotation laid out on its view from what the view sees of its picks
/// and its value (measured on the view, a model annotation's own,
/// mitcad#1406, or a balloon's `number`): its words with the drawing's
/// decimals where it has none of its own (mitcad#729), a frame's cells,
/// the group, its words on one line and a warning of its words.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn written(
    annotation: &ViewAnnotation,
    view: &ViewAt<'_>,
    seen: &[Seen],
    value: Option<f64>,
    number: Option<&str>,
    units: WordUnits,
    datums: &[&str],
    defaults: &DrawingDefaults,
    thread: Option<&str>,
) -> Result<(annotate::Laid, Option<f64>, String, Option<String>), String> {
    let frame = view.frame_with(defaults.text(annotation.height));
    written_in(
        annotation, &frame, seen, value, number, units, datums, defaults, thread,
    )
}

/// [`written`] in a frame of its own (mitcad#5553: on the sheet at 1:1 for
/// an annotation of what is drawn there), its letters' height the frame's.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn written_in(
    annotation: &ViewAnnotation,
    frame: &Frame<'_>,
    seen: &[Seen],
    value: Option<f64>,
    number: Option<&str>,
    units: WordUnits,
    datums: &[&str],
    defaults: &DrawingDefaults,
    thread: Option<&str>,
) -> Result<(annotate::Laid, Option<f64>, String, Option<String>), String> {
    let (words, mut warning) = match (value, number) {
        (Some(v), _) => {
            let (words, warning) = dimension_words(annotation, v, units, defaults, thread);
            (Some(words), warning)
        }
        (None, Some(n)) => (
            Some(annotate::ValueText {
                text: n.to_owned(),
                main: n.to_owned(),
                ..annotate::ValueText::default()
            }),
            None,
        ),
        (None, None) => (None, None),
    };
    let (cells, text) = match (&annotation.frame, annotation.kind) {
        (Some(frame), AnnotationType::Frame) => {
            let (cells, text, frame_warning) = frame_words(frame, units, datums);
            warning = warning.or(frame_warning);
            (cells, text)
        }
        _ => (
            Vec::new(),
            match annotation.kind {
                AnnotationType::Note => annotation
                    .text
                    .as_deref()
                    .unwrap_or("")
                    .lines()
                    .map(str::trim_end)
                    .collect::<Vec<_>>()
                    .join(" / "),
                AnnotationType::Datum => annotation.letter.clone().unwrap_or_default(),
                // Its lines on one (mitcad#2054).
                AnnotationType::HoleCallout => words
                    .as_ref()
                    .map(|w| {
                        w.text
                            .lines()
                            .map(str::trim_end)
                            .collect::<Vec<_>>()
                            .join(" / ")
                    })
                    .unwrap_or_default(),
                AnnotationType::Finish => annotation
                    .finish
                    .as_ref()
                    .and_then(|f| f.text.clone())
                    .unwrap_or_default(),
                // Its welds in words (mitcad#2350).
                AnnotationType::Weld => annotation
                    .weld
                    .as_ref()
                    .map(WeldSymbol::label)
                    .unwrap_or_default(),
                // Its type of edge and limits in words (mitcad#3793).
                AnnotationType::EdgeBreak => annotation
                    .edge_break
                    .as_ref()
                    .map(EdgeBreak::label)
                    .unwrap_or_default(),
                // A dimension's lines on one (mitcad#3664), as a hole
                // callout's.
                _ => words
                    .as_ref()
                    .map(|w| w.text.replace('\n', " / "))
                    .unwrap_or_default(),
            },
        ),
    };
    // A center mark's or a centerline's ends and pattern with the
    // drawing's defaults (mitcad#3466).
    let drawn = annotation.with_drawing_defaults(defaults);
    let laid = annotate::lay_out(&drawn, seen, frame, words.as_ref(), &cells)?;
    Ok((laid, value, text, warning))
}

/// How far apart (model mm) a model annotation's point and a pick of its
/// view may be and still be one point, when the annotation is kept as the
/// drawing's own (mitcad#1406).
const KEPT_NEAR: f64 = 1e-6;

/// A model annotation as a view brings it in (mitcad#1406): the view's
/// annotation of its type that draws it (a length a linear dimension,
/// horizontal, vertical or aligned as its ends lie in the view; a radius,
/// a diameter and an angle their own; a datum label, a feature control
/// frame and the other leaders, a hole callout among them, notes of the
/// model's words) and what the view sees of it. None where the view does
/// not show the bodies it is on (an annotation of construction geometry
/// alone has none), does not see its plane square on (a hole callout's
/// hole end on), or does not see where it is (in front of a section's plane,
/// unless the section leaves its body whole and draws it; outside a
/// detail's circle, in a break).
fn model_item_in_view<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    item: &ModelItem,
) -> Option<(ViewAnnotation, Vec<Seen>)> {
    let model = &item.annotation;
    let shown_of = |pick: &MeasurePick| {
        let body = pick.body?;
        view.shown
            .iter()
            .find(|s| s.body == body && pick.occurrence.as_ref().is_none_or(|o| o.0 == s.path))
    };
    if !model
        .picks()
        .all(|p| p.body.is_none() || shown_of(p).is_some())
    {
        return None;
    }
    // Construction geometry goes with the first body it is measured to;
    // one of construction geometry alone has none.
    let any = model.picks().find_map(shown_of)?;
    let first = shown_of(&model.a).unwrap_or(any);
    let second = model.b.as_ref().and_then(shown_of).unwrap_or(any);
    let spec = &view.placed.spec;
    // Where the view draws it: with its bodies, turned with the leg of an
    // angled section that shows it (mitcad#6999), and on both sides of the
    // section's planes on one left whole (mitcad#7008).
    let on: Vec<(&Shown, Vec3)> = match item.shape {
        ModelShape::Ends([p, q]) => vec![(first, p), (second, q)],
        ModelShape::Arc { center, .. } => vec![(first, center), (second, center)],
        ModelShape::Circle { center: p, .. } | ModelShape::Point { at: p, .. } => vec![(first, p)],
    };
    let turn = view.turn_of_points(doc, &on)?;
    let project = |p: Vec3| spec.project(turn.apply_point(p));
    let square =
        |n: Vec3| mitcad_vec3::dot(spec.toward_eye, turn.apply_vector(n)).abs() > 1.0 - 1e-9;
    let seen_at = |p: Vec3| {
        let q = project(p);
        view.sees(q).then_some(q)
    };
    let mut annotation = ViewAnnotation::new(0, AnnotationType::Note, Vec::new());
    let seen = match item.shape {
        ModelShape::Ends([p, q]) => {
            if !square(item.normal) {
                return None;
            }
            let (a, b) = (seen_at(p)?, seen_at(q)?);
            if (b[0] - a[0]).hypot(b[1] - a[1]) < 1e-9 {
                return None;
            }
            annotation.kind = AnnotationType::Linear;
            // Along the direction its dimension line runs in the model, as
            // the view sees it: level, plumb or neither.
            let o = project(p);
            let t = project(mitcad_vec3::add_scaled(p, item.x, 1.0));
            let d = mitcad_vec3::vec2::unit([t[0] - o[0], t[1] - o[1]])
                .unwrap_or([b[0] - a[0], b[1] - a[1]]);
            annotation.along = Some(if d[1].abs() <= 1e-6 * d[0].hypot(d[1]) {
                Along::Horizontal
            } else if d[0].abs() <= 1e-6 * d[0].hypot(d[1]) {
                Along::Vertical
            } else {
                Along::Aligned
            });
            vec![Seen::Point(a), Seen::Point(b)]
        }
        ModelShape::Circle {
            center,
            axis,
            radius,
        } => {
            if !square(item.normal) {
                return None;
            }
            let c = seen_at(center)?;
            annotation.kind = if model.kind == MeasureKind::Radius {
                AnnotationType::Radius
            } else {
                AnnotationType::Diameter
            };
            if square(axis) {
                vec![Seen::Circle {
                    center: c,
                    radius,
                    end_on: true,
                    across: [1.0, 0.0],
                    arc: None,
                }]
            } else {
                // Seen from the side: across its axis as the view sees it.
                let tip = project(mitcad_vec3::add_scaled(center, axis, 1.0));
                let along = mitcad_vec3::vec2::unit([tip[0] - c[0], tip[1] - c[1]])?;
                vec![Seen::Circle {
                    center: c,
                    radius,
                    end_on: false,
                    across: [-along[1], along[0]],
                    arc: None,
                }]
            }
        }
        ModelShape::Arc { center, from, to } => {
            if !square(item.normal) {
                return None;
            }
            let c = seen_at(center)?;
            // Its rays as straight edges from its corner.
            let ray = |d: Vec3| project(mitcad_vec3::add_scaled(center, d, 10.0));
            annotation.kind = AnnotationType::Angle;
            vec![Seen::Line(c, ray(from)), Seen::Line(c, ray(to))]
        }
        ModelShape::Point { at, axis } => {
            let facing = match axis {
                Some(axis) => square(axis),
                None => square(item.normal),
            };
            if !facing {
                return None;
            }
            let p = seen_at(at)?;
            match model.kind {
                MeasureKind::Datum => {
                    annotation.kind = AnnotationType::Datum;
                    annotation.letter = model.letter.clone();
                }
                MeasureKind::Frame => {
                    annotation.kind = AnnotationType::Frame;
                    annotation.frame = model.frame.clone();
                }
                _ => {
                    let text = item.lines.join("\n");
                    if text.trim().is_empty() {
                        return None;
                    }
                    annotation.text = Some(text);
                }
            }
            annotation.at = Some(p);
            vec![Seen::Point(p)]
        }
    };
    if annotation.kind.is_dimension() {
        annotation.format = model.format.clone();
        annotation.tolerance = model.tolerance.clone();
    }
    Some((annotation, seen))
}

/// A dimension retrieved from a sketch, told apart from the others on a
/// sheet (mitcad#1406: each drawn in one view): its sketch dimension's
/// index and where a placement puts its first point, to a micrometre's
/// thousandth.
fn retrieved_key(i: usize, dim: &SketchDimension) -> (usize, [i64; 3]) {
    let p = match dim {
        SketchDimension::Linear { a, .. } => *a,
        SketchDimension::Radial { center, .. } => *center,
    };
    (i, p.map(|v| (v * 1e6).round() as i64))
}

/// Refuses references of `items`, drawn or edited on a view, that lead back
/// to their own item, directly or through other lines drawn there
/// (mitcad#6719): `items` in the place of the view's own with their ids.
fn check_ref_loops(
    drawing: &Drawing,
    si: usize,
    view: u32,
    items: &[SketchItem],
) -> Result<(), ApiError> {
    let all: Vec<SketchItem> = drawing.sheets[si]
        .view(view)
        .into_iter()
        .flat_map(|v| v.sketch.iter())
        .filter(|k| items.iter().all(|i| i.id() != k.id()))
        .chain(items)
        .cloned()
        .collect();
    let loops = line_loops::LineLoops::of(&all);
    for item in items {
        if let Some(i) = loops.leads_back(&all, item) {
            return Err(ApiError(view_sketch::loop_refused(item, i)));
        }
    }
    Ok(())
}

/// How a view sees a pick now (mitcad#5811: the edge a drawing sketch's
/// projected curve follows), or why it does not.
pub(super) fn seen_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<Seen, String> {
    doc.resolve_found(view, pick).map(|found| found.seen)
}

/// A line or an arc drawn in a view where the view draws it now
/// (mitcad#6157: what bounds a drawing sketch's hatches): through what its
/// references find, else where it was placed. One of the view's lines is
/// worked out once (mitcad#6724).
pub(super) fn drawn_item<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    item: &SketchItem,
) -> SketchItem {
    drawn_lines::followed(doc, view, item).unwrap_or_else(|_| item.clone())
}

#[cfg(test)]
mod near_lines_tests {
    use super::{NearLines, curve_distance};
    use mitcad_model::drawing::{ViewCurve, ViewEdge, ViewEdgeKind};

    fn edge(curve: ViewCurve, visible: bool) -> ViewEdge {
        ViewEdge {
            visible,
            kind: ViewEdgeKind::Sharp,
            curve,
            source: None,
        }
    }

    /// A point is near the same visible lines with the grid as when each
    /// line is measured (mitcad#1997): short and long lines, arcs,
    /// polylines and hidden lines, points on, beside and far off them.
    #[test]
    fn the_grid_finds_what_measuring_every_line_finds() {
        let mut edges = Vec::new();
        let mut seed = 12345u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 11) as f64) / ((1u64 << 53) as f64)
        };
        for k in 0..400 {
            let a = [next() * 300.0 - 50.0, next() * 200.0];
            let short = [a[0] + next() * 4.0 - 2.0, a[1] + next() * 4.0 - 2.0];
            let curve = match k % 5 {
                0 => ViewCurve::Line(a, [next() * 300.0, next() * 200.0]),
                1 | 2 => ViewCurve::Line(a, short),
                3 => ViewCurve::Arc {
                    center: a,
                    radius: next() * 6.0,
                    start: next() * 3.0,
                    end: 3.0 + next() * 3.0,
                },
                _ => ViewCurve::Polyline(vec![a, short, [short[0] + 1.0, short[1] - 0.5]]),
            };
            edges.push(edge(curve, k % 7 != 0));
        }
        let lines = NearLines::new(&edges);
        assert!(!lines.cells.is_empty(), "a view of 400 lines has a grid");
        let mut near_some = 0;
        for _ in 0..3000 {
            let p = [next() * 320.0 - 60.0, next() * 220.0 - 10.0];
            for near in [0.0, 0.05, 0.5, 3.0, 40.0] {
                let every = edges
                    .iter()
                    .filter(|e| e.visible)
                    .any(|e| curve_distance(&e.curve, p) <= near);
                let grid = lines.any_within(&edges, p, near);
                assert_eq!(grid, every, "point {p:?} within {near}");
                near_some += usize::from(every);
            }
        }
        assert!(near_some > 1000, "the points come near lines often enough");
        // On a line's end and on a hidden line only.
        for e in &edges {
            if let ViewCurve::Line(a, _) = e.curve {
                let every = edges
                    .iter()
                    .filter(|e| e.visible)
                    .any(|e| curve_distance(&e.curve, a) <= 0.0);
                let grid = lines.any_within(&edges, a, 0.0);
                assert_eq!(grid, every);
            }
        }
    }

    /// Lines across many cells (mitcad#5041: a modelled thread's lines
    /// seen from the side, thousands of points each, long straight edges,
    /// a large arc) are kept in the cells they pass through, not measured
    /// for every point; a point is near the same lines as when each line
    /// is measured, and a point away from them is offered few lines.
    #[test]
    fn long_lines_are_found_where_they_pass_not_measured_always() {
        let mut edges = Vec::new();
        // Short lines all over, so that the grid's cells are small.
        for k in 0..900 {
            let x = f64::from(k % 30) * 4.0;
            let y = f64::from(k / 30) * 4.0;
            edges.push(edge(ViewCurve::Line([x, y], [x + 1.0, y + 0.7]), true));
        }
        // Thread-like zigzags along x, each of 600 points.
        let mut threads = Vec::new();
        for t in 0..20 {
            let y0 = 5.0 + f64::from(t) * 5.5;
            let points: Vec<[f64; 2]> = (0..600)
                .map(|i| [f64::from(i) * 0.2, y0 + if i % 2 == 0 { 0.0 } else { 1.2 }])
                .collect();
            threads.push(edges.len());
            edges.push(edge(ViewCurve::Polyline(points), t % 4 != 0));
        }
        // A long diagonal line, a large arc, an arc without sweep and a
        // spline's points.
        edges.push(edge(ViewCurve::Line([-3.0, -2.0], [118.0, 117.0]), true));
        edges.push(edge(
            ViewCurve::Arc {
                center: [60.0, 60.0],
                radius: 45.0,
                start: 0.3,
                end: 4.5,
            },
            true,
        ));
        edges.push(edge(
            ViewCurve::Arc {
                center: [30.0, 90.0],
                radius: 30.0,
                start: 2.0,
                end: 1.0,
            },
            true,
        ));
        edges.push(edge(
            ViewCurve::Spline(mitcad_model_drawing::ViewSpline {
                degree: 3,
                knots: Vec::new(),
                poles: Vec::new(),
                weights: Vec::new(),
                points: (0..300)
                    .map(|i| {
                        let t = f64::from(i) * 0.4;
                        [t, 60.0 + 30.0 * (t / 9.0).sin()]
                    })
                    .collect(),
            }),
            true,
        ));
        // A polyline of two turns round a circle: it comes back to the
        // cells it passed through.
        let turns = edges.len();
        edges.push(edge(
            ViewCurve::Polyline(
                (0..=800)
                    .map(|i| {
                        let a = f64::from(i) * std::f64::consts::TAU / 400.0;
                        let r = 25.0 + f64::from(i) * 0.002;
                        [85.0 + r * a.cos(), 85.0 + r * a.sin()]
                    })
                    .collect(),
            ),
            true,
        ));
        let grids = [NearLines::new(&edges), NearLines::every(&edges)];
        for i in 0..2500 {
            let p = [
                f64::from(i % 50) * 2.47 - 4.0,
                f64::from(i / 50) * 2.53 - 4.0,
            ];
            // Every line measured once per point, for both grids and each
            // distance.
            let distances: Vec<f64> = edges.iter().map(|e| curve_distance(&e.curve, p)).collect();
            for lines in &grids {
                for near in [0.0, 0.05, 0.6, 2.5] {
                    let mut every: Vec<usize> = lines
                        .visible
                        .iter()
                        .copied()
                        .filter(|k| distances[*k] <= near)
                        .collect();
                    every.sort_unstable();
                    assert_eq!(
                        lines.within(&edges, p, near),
                        every,
                        "point {p:?} within {near}"
                    );
                    assert_eq!(lines.any_within(&edges, p, near), !every.is_empty());
                }
            }
        }
        for lines in &grids {
            assert!(!lines.cells.is_empty(), "a grid");
            assert!(
                lines.always.is_empty(),
                "no line is measured for every point: {:?}",
                lines.always
            );
            // On a thread's points and the turns' points: found.
            for &t in threads.iter().chain([&turns]) {
                if let ViewCurve::Polyline(points) = &edges[t].curve {
                    for p in points.iter().step_by(37) {
                        let found = lines.within(&edges, *p, 0.0).contains(&t);
                        assert_eq!(found, lines.visible.contains(&t), "{p:?}");
                    }
                }
            }
            // The turns' line comes back to cells: pieces of it there apart.
            assert!(
                lines
                    .cells
                    .iter()
                    .any(|cell| { cell.iter().filter(|piece| piece.line == turns).count() >= 2 })
            );
        }
        // A point between the threads' lines is offered a few lines, not
        // every thread, and of a thread only its segments near there, not
        // its 599.
        let lines = NearLines::new(&edges);
        let offered: Vec<super::LinePiece> = lines.pieces_near([33.3, 8.9], 0.1).collect();
        let mut near_threads: Vec<usize> = offered
            .iter()
            .map(|piece| piece.line)
            .filter(|k| threads.contains(k))
            .collect();
        near_threads.sort_unstable();
        near_threads.dedup();
        assert!(near_threads.len() <= 2, "{offered:?}");
        let segments: u32 = offered
            .iter()
            .filter(|piece| threads.contains(&piece.line))
            .map(|piece| {
                assert_ne!(piece.to, u32::MAX, "a thread's piece, not all of it");
                piece.to - piece.from
            })
            .sum();
        assert!(segments <= 100, "{segments} segments measured");

        // A densely sampled thread can span only a few cells and still
        // have hundreds of segments to measure on every pick.
        let short = edges.len();
        let points: Vec<_> = (0..600)
            .map(|i| [18.0 + f64::from(i) * 0.02, 119.5 + f64::from(i % 2) * 0.1])
            .collect();
        let at = points[200];
        edges.push(edge(ViewCurve::Polyline(points), true));
        let lines = NearLines::new(&edges);
        let offered: Vec<_> = lines
            .pieces_near(at, 0.01)
            .filter(|piece| piece.line == short)
            .collect();
        assert_eq!(offered.len(), 1);
        assert!(offered[0].to <= 599 && offered[0].to - offered[0].from < 300);
        let is_short = |edge: &mitcad_model::drawing::ViewEdge| std::ptr::eq(edge, &edges[short]);
        assert!(lines.any_within_matching(&edges, at, 0.01, is_short));
        assert!(!lines.any_within_matching(&edges, [at[0], at[1] - 0.5], 0.01, is_short));
    }
}
