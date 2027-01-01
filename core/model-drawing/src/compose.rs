// SPDX-License-Identifier: MIT
//! The layout of a sheet: the views in their places after the projection
//! method at a scale that fits (or the one given), their overall
//! dimensions, the diameters of round holes with leaders, the hole table
//! and the title block (ISO 5457 frame, ISO 7200 title block, ISO 129
//! dimensions, ISO 128 lines).
//!
//! Two steps: [`layout`] places an export's views in a grid at one scale,
//! and [`render`] draws placed views with their marks (section lines,
//! detail circles, breaks), the automatic annotations, the frame and the
//! title block. A drawing kept in the design places its views itself
//! (mitcad#707) and is drawn by [`render`] alone; [`compose`] is the two
//! together.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

// The 2D helpers under names apart from the 3D `dot`, `cross` and `unit`.
use mitcad_vec3::vec2::{self, perp};
use mitcad_vec3::vec2::{add as add2, dot as dot2, norm as len2, scale as mul2, sub as sub2};
use mitcad_vec3::{cross, dot, unit_div as unit};

use super::annotate::ValueText;
use super::clip::ViewMap;
use super::def::Annotations;
use super::hatching::HatchPattern;
use super::shade::Gradient;
use super::sheet::{Anchor, Group, Item, LineWidths, Pen, Sheet, text_width};
use super::{
    CutPath, CutPlane, DrawingOptions, Orientation, P2, Projection, RoundHole, ScaleChoice,
    SheetSize, Standard, Units, ViewCurve, ViewEdge, ViewEdgeKind, ViewName, ViewProjection,
    ViewSpec, ViewSpline, scale_text,
};
use mitcad_model::Tolerance;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::annotate_def::AnnotationColor;
use mitcad_model::internal::drawing::DIMENSION_TEXT;

/// A view to lay out.
#[derive(Debug, Clone)]
pub struct ViewInput {
    /// None: the section view.
    pub name: Option<ViewName>,
    pub spec: ViewSpec,
    pub projection: ViewProjection,
}

/// A round hole with its thread's designation (the `threads` query).
#[derive(Debug, Clone)]
pub struct HoleInput {
    pub hole: RoundHole,
    pub thread: Option<String>,
    /// The depth of a thread along part of the wall, from the hole's start
    /// (the `threads` query's `depth`, mitcad#3310); None for a thread over
    /// the whole wall and for a hole without one.
    pub thread_depth: Option<f64>,
    /// The diameter as the model writes it where its hole feature gives it
    /// a tolerance (mitcad#8219, `Ø6.6 ±0.1`); None: `Ø` and the diameter.
    pub size_words: Option<String>,
}

impl HoleInput {
    /// Its diameter in words, with its tolerance where it has one.
    fn size(&self, units: Units) -> String {
        self.size_words
            .clone()
            .unwrap_or_else(|| format!("Ø{}", units.length(self.hole.diameter)))
    }
}

/// A dimension of a sketch, in model coordinates, drawn in a view that
/// looks along its sketch's normal, with its own tolerance if it has one.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchDimension {
    /// Between two points, measured along `along` (a sketch axis, or
    /// across the line a distance or a linear diameter is measured from)
    /// or aligned with them.
    Linear {
        a: Vec3,
        b: Vec3,
        along: Option<Vec3>,
        text: Option<Vec3>,
        value: f64,
        /// A linear diameter, written with Ø: `b` is the mirror image of `a`
        /// across its axis.
        diameter: bool,
        normal: Vec3,
        /// Its own tolerance (mitcad#8219).
        tolerance: Option<Tolerance>,
    },
    /// A circle's or arc's radius or diameter.
    Radial {
        center: Vec3,
        radius: f64,
        diameter: bool,
        text: Option<Vec3>,
        value: f64,
        normal: Vec3,
        /// Its own tolerance (mitcad#8219).
        tolerance: Option<Tolerance>,
    },
}

impl SketchDimension {
    /// Its own tolerance, if it has one (mitcad#8219).
    pub fn tolerance(&self) -> Option<&Tolerance> {
        match self {
            Self::Linear { tolerance, .. } | Self::Radial { tolerance, .. } => tolerance.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SheetInput {
    /// The design's name.
    pub title: String,
    pub bodies: Vec<String>,
    pub date: String,
    pub views: Vec<ViewInput>,
    pub holes: Vec<HoleInput>,
    pub sketch_dimensions: Vec<SketchDimension>,
}

/// A laid out sheet and what it holds.
#[derive(Debug, Clone)]
pub struct Composed {
    pub sheet: Sheet,
    pub scale: f64,
    pub views: usize,
    pub dimensions: usize,
    pub holes: usize,
    pub hole_rows: usize,
    pub polygonal: bool,
    pub warnings: Vec<String>,
    /// The model strokes of the shaded views drawn without their edges
    /// (mitcad#4621, Edges off): left off `sheet` (the sheet, the PDF, the
    /// SVG and the print show the faces alone), put back by
    /// [`Composed::line_work_sheet`] for the DXF and the DWG, which draw no
    /// shading.
    pub kept_strokes: Vec<KeptStrokes>,
}

/// A shaded view's model strokes left off its sheet (mitcad#4621): the id
/// of its view group, where in the group's items they go and the items.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptStrokes {
    pub group: String,
    pub at: usize,
    pub items: Vec<Item>,
}

impl Composed {
    /// The sheet as line work (mitcad#4621): `sheet` with the model strokes
    /// of shaded views drawn without edges back in their view groups, as
    /// they would be drawn with edges; the DXF's and the DWG's, which leave
    /// the shading out.
    pub fn line_work_sheet(&self) -> Sheet {
        let mut sheet = self.sheet.clone();
        for kept in &self.kept_strokes {
            let group = sheet
                .groups
                .iter_mut()
                .find(|g| g.class == "view" && g.id.as_deref() == Some(kept.group.as_str()));
            if let Some(group) = group {
                let at = kept.at.min(group.items.len());
                group.items.splice(at..at, kept.items.iter().cloned());
            }
        }
        sheet
    }
}

// Sheet lengths, mm.
const MARGIN_LEFT: f64 = 20.0; // ISO 5457: the filing margin
const MARGIN: f64 = 10.0;
const TITLE_WIDTH: f64 = 180.0;
const TITLE_HEIGHT: f64 = 32.0;
const CALLOUT_TEXT: f64 = 3.0;
const SMALL_TEXT: f64 = 2.5;
const LABEL_TEXT: f64 = 2.0;
pub(crate) const ARROW_LENGTH: f64 = 3.0;
// ISO 129-1: a closed filled arrowhead of 30 degrees.
const ARROW_HALF_WIDTH: f64 = 0.8;
/// How far an extension line stands off what it starts from unless its
/// drawing's Extension Line Gap says otherwise (mitcad#4359).
pub const EXTENSION_GAP: f64 = mitcad_model::drawing::def::EXTENSION_GAP;
pub(crate) const EXTENSION_BEYOND: f64 = 2.0;
// How far a dimension's text keeps clear of its line or arc.
pub(crate) const TEXT_GAP: f64 = 1.0;

/// The sizes a dimension of the 2D drafting is laid out with
/// (mitcad#4745): its style's DIMASZ, DIMGAP and DIMEXE in paper
/// millimetres, in force while [`with_dimension_sizes`] lays it out; the
/// sheets' own sizes ([`ARROW_LENGTH`], [`TEXT_GAP`],
/// [`EXTENSION_BEYOND`]) at every other time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DimensionSizes {
    pub arrow: f64,
    pub text_gap: f64,
    pub extension_beyond: f64,
}

thread_local! {
    static DIMENSION_SIZES: std::cell::Cell<Option<DimensionSizes>> =
        const { std::cell::Cell::new(None) };
}

/// Runs `f` with a drafting dimension's sizes in force on this thread.
pub(crate) fn with_dimension_sizes<T>(sizes: DimensionSizes, f: impl FnOnce() -> T) -> T {
    let before = DIMENSION_SIZES.with(|s| s.replace(Some(sizes)));
    let out = f();
    DIMENSION_SIZES.with(|s| s.set(before));
    out
}

fn dimension_sizes() -> Option<DimensionSizes> {
    DIMENSION_SIZES.with(std::cell::Cell::get)
}

/// An arrowhead's length, mm.
pub(crate) fn arrow_length() -> f64 {
    dimension_sizes().map_or(ARROW_LENGTH, |s| s.arrow)
}

/// An arrowhead's half width: 30 degrees whatever its length.
fn arrow_half_width() -> f64 {
    ARROW_HALF_WIDTH * arrow_length() / ARROW_LENGTH
}

/// How far an extension line runs past its dimension line, mm.
pub(crate) fn extension_beyond() -> f64 {
    dimension_sizes().map_or(EXTENSION_BEYOND, |s| s.extension_beyond)
}

/// How far a dimension's text keeps clear of its line or arc, mm.
pub(crate) fn text_gap() -> f64 {
    dimension_sizes().map_or(TEXT_GAP, |s| s.text_gap)
}
const DIMENSION_OFFSET: f64 = 10.0;
// The room around a view for its dimensions (left, below) and leaders.
const ROOM_LEFT: f64 = 16.0;
const ROOM_BELOW: f64 = 16.0;
const ROOM_RIGHT: f64 = 14.0;
const ROOM_ABOVE: f64 = 14.0;
const ROW_HEIGHT: f64 = 5.0;
/// Under the hole table: where its X and Y are measured from.
const TABLE_NOTE: [&str; 2] = ["X, Y FROM THE LOWER LEFT", "CORNER OF THE VIEW"];
/// How far a break line reaches beyond its view's box, mm.
const BREAK_BEYOND: f64 = 3.0;

/// ISO 5455's scales, largest first.
pub const SCALES: [f64; 15] = [
    50.0, 20.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001,
];

/// Coordinates from here on are no design's: a kernel gives the open sides
/// of an unbounded shape's box as 1e100 (mitcad#6948).
const UNBOUNDED: f64 = 1e50;

/// Whether a coordinate is one a design can have: a number, and no open
/// side of an unbounded shape (mitcad#6948).
pub fn measurable(v: f64) -> bool {
    v.abs() < UNBOUNDED
}

/// The least part of a length that is room for views (mitcad#6948): what is
/// left beside the title block, the callouts or the hole table chooses no
/// scale when it is less.
const LEAST_ROOM: f64 = 0.1;

/// A standard scale chosen for views on their sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FittedScale {
    pub scale: f64,
    /// Whether the views fit at it, in the room kept for them; the user is
    /// told when they do not ([`FittedScale::warning`]).
    pub fits: bool,
}

impl FittedScale {
    /// What the user is told of a scale at which the views do not fit.
    pub fn warning(&self) -> Option<String> {
        (!self.fits).then(|| {
            format!(
                "at {} the views do not fit on the sheet",
                scale_text(self.scale)
            )
        })
    }
}

/// The largest scale at which `size` fits in `room`, whatever the scale
/// (infinite for a size of nothing).
fn largest_scale(size: P2, room: P2) -> f64 {
    let along = |k: usize| {
        if size[k] > 1e-9 {
            room[k] / size[k]
        } else {
            f64::INFINITY
        }
    };
    along(0).min(along(1))
}

/// The largest of [`SCALES`] not above `fit`; None when none is, as for a
/// `fit` that is not above zero.
fn standard_scale(fit: f64) -> Option<f64> {
    SCALES.iter().copied().find(|&s| s <= fit * (1.0 + 1e-9))
}

/// The largest of [`SCALES`] at which `size` alone fits in `room`, the
/// smallest when it fits at none; whether it does.
fn scale_alone(size: P2, room: P2) -> (f64, bool) {
    match standard_scale(largest_scale(size, room)) {
        Some(s) => (s, true),
        None => (SCALES[SCALES.len() - 1], false),
    }
}

/// The first of `spans` along a side of the sheet `side` long that leaves
/// room for views ([`LEAST_ROOM`]); the whole side when none does.
fn roomy_span(spans: &[P2], side: f64) -> P2 {
    spans
        .iter()
        .copied()
        .find(|s| s[1] - s[0] >= LEAST_ROOM * side)
        .unwrap_or([0.0, side])
}

/// The scale at which one view's box fits its sheet (mitcad#6948): the
/// largest of [`SCALES`] at which it takes at most two fifths of the
/// sheet's area for views (`area`, its lower left and upper right corners)
/// each way, else the largest at which it fits in that area. A title block
/// that leaves no area for views chooses no scale: the box then has the
/// whole `sheet`, and does not fit. None for a box of nothing.
pub fn view_scale(sheet: P2, area: (P2, P2), b: &Bounds) -> Option<FittedScale> {
    if b.is_empty() {
        return None;
    }
    let size = [b.width(), b.height()];
    let spans: [P2; 2] = std::array::from_fn(|k| roomy_span(&[[area.0[k], area.1[k]]], sheet[k]));
    let room = spans.map(|s| s[1] - s[0]);
    let roomy = (0..2).all(|k| spans[k] == [area.0[k], area.1[k]]);
    let part = SCALES
        .iter()
        .copied()
        .find(|s| s * size[0] <= room[0] * 0.4 && s * size[1] <= room[1] * 0.4);
    if roomy && let Some(scale) = part {
        return Some(FittedScale { scale, fits: true });
    }
    let (scale, fits) = scale_alone(size, room);
    Some(FittedScale {
        scale,
        fits: fits && roomy,
    })
}

/// The frame's corners on a sheet of this size.
pub fn frame(width: f64, height: f64) -> (P2, P2) {
    ([MARGIN_LEFT, MARGIN], [width - MARGIN, height - MARGIN])
}

/// The title block's box on a sheet of this size.
pub fn title_box(width: f64, height: f64) -> (P2, P2) {
    let (min, max) = frame(width, height);
    (
        [max[0] - TITLE_WIDTH.min(max[0] - min[0]), min[1]],
        [max[0], min[1] + TITLE_HEIGHT],
    )
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: P2,
    pub max: P2,
}

impl Bounds {
    pub fn empty() -> Self {
        Self {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        }
    }
    /// Widens it to hold `p`; a point that is not a number or lies on an
    /// unbounded shape's open side ([`measurable`]) widens nothing.
    pub fn add(&mut self, p: P2) {
        if !p.into_iter().all(measurable) {
            return;
        }
        for (i, v) in p.into_iter().enumerate() {
            self.min[i] = self.min[i].min(v);
            self.max[i] = self.max[i].max(v);
        }
    }
    pub fn is_empty(&self) -> bool {
        !(self.min[0] <= self.max[0] && self.min[1] <= self.max[1])
    }
    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }
    pub fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }
    pub fn center(&self) -> P2 {
        [
            (self.min[0] + self.max[0]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
        ]
    }
}

/// Whether the angle lies in the counter-clockwise range from `start` to
/// `end`.
fn in_sweep(angle: f64, start: f64, end: f64) -> bool {
    let t = (angle - start).rem_euclid(TAU);
    t <= end - start + 1e-12
}

/// A projection without the lines and cut faces that have a point no design
/// can have ([`measurable`]), as an unbounded shape's (mitcad#6948): no sheet
/// can show them.
pub fn without_unbounded(mut projection: ViewProjection) -> ViewProjection {
    let bounded = |p: &P2| p.iter().all(|v| measurable(*v));
    projection.edges.retain(|edge| match &edge.curve {
        ViewCurve::Line(p, q) => bounded(p) && bounded(q),
        ViewCurve::Arc { center, radius, .. } => bounded(center) && measurable(*radius),
        ViewCurve::Polyline(points) => points.iter().all(bounded),
        ViewCurve::Spline(spline) => spline.points.iter().chain(&spline.poles).all(bounded),
    });
    let kept: Vec<bool> = projection
        .cuts
        .iter()
        .map(|face| face.iter().flatten().all(bounded))
        .collect();
    if kept.contains(&false) {
        // Each cut face's source stays beside it.
        let mut kept_cuts = kept.iter();
        projection
            .cuts
            .retain(|_| *kept_cuts.next().unwrap_or(&true));
        let mut kept_sources = kept.iter();
        projection
            .cut_sources
            .retain(|_| *kept_sources.next().unwrap_or(&true));
    }
    projection
}

/// The box of a view's edges and cut faces, in view coordinates.
pub fn view_bounds(projection: &ViewProjection) -> Bounds {
    let mut b = Bounds::empty();
    for edge in &projection.edges {
        match &edge.curve {
            ViewCurve::Line(p, q) => {
                b.add(*p);
                b.add(*q);
            }
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                b.add(at(*start));
                b.add(at(*end));
                for k in 0..4 {
                    let a = f64::from(k) * PI / 2.0;
                    if in_sweep(a, *start, *end) {
                        b.add(at(a));
                    }
                }
            }
            ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                for p in points {
                    b.add(*p);
                }
            }
        }
    }
    for face in &projection.cuts {
        for lp in face {
            for p in lp {
                b.add(*p);
            }
        }
    }
    b
}

/// What a view is for the automatic annotations: an orthographic view
/// gets its overall sizes and tags the holes it sees end on; a pictorial
/// (isometric) view, a section and a detail get none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewRole {
    Orthographic,
    Pictorial,
    Section,
    Detail,
}

impl ViewRole {
    /// An export's view by its name (None: the section).
    pub fn of(name: Option<ViewName>) -> Self {
        match name {
            None => Self::Section,
            Some(ViewName::Iso) => Self::Pictorial,
            Some(_) => Self::Orthographic,
        }
    }
}

/// A view placed on a sheet.
#[derive(Debug, Clone)]
pub struct PlacedView {
    /// The id of its group (`view-front`).
    pub id: String,
    pub role: ViewRole,
    pub spec: ViewSpec,
    /// In view coordinates, cut to a detail's circle and its breaks.
    pub projection: ViewProjection,
    pub map: ViewMap,
    /// Its box in view coordinates.
    pub bounds: Bounds,
    /// Written under it (`SECTION A-A`).
    pub label: Option<String>,
    /// How far its label is moved from under the middle of its box, sheet
    /// mm (mitcad#1909: dragged).
    pub label_offset: P2,
    /// Its label's letters' height, sheet mm (mitcad#4360: the drawing's
    /// View Label Height; [`LABEL_HEIGHT`] by default).
    pub label_height: f64,
    /// Its cut faces hatched.
    pub hatch: bool,
    /// Each cut face's hatch pattern (mitcad#3135), by its index in
    /// `projection.cuts`: its body's on the sheet; the plain one past the
    /// end.
    pub cut_patterns: Vec<HatchPattern>,
    /// Faces shaded under the lines, each a polygon in view coordinates
    /// with its gradient in its body's colour (mitcad#2660), the farthest
    /// first.
    /// Shared with the drawing cache's shading where the view has no
    /// breaks (mitcad#4558: not copied for every sheet drawn).
    pub shading: std::sync::Arc<Vec<(Vec<P2>, Gradient)>>,
    /// Its projected model strokes drawn on the sheet (mitcad#4621): false
    /// for a shaded view with Edges off, whose sharp edges, outlines,
    /// tangent and hidden edges and thread roots [`render`] keeps for the
    /// line work alone ([`Composed::kept_strokes`]); a local section's
    /// boundary, an explode's trail lines and a Flat Pattern's bend lines
    /// are drawn all the same.
    pub edges: bool,
    /// The holes of the bodies it shows (indices into the sheet's holes);
    /// all of them when None.
    pub holes: Option<Vec<usize>>,
    /// The pens chosen in it for edges and bodies (mitcad#1546).
    pub pens: LinePens,
    /// Texts it writes beside its lines: a Flat Pattern's bend notes
    /// (mitcad#2280).
    pub notes: Vec<ViewNote>,
    /// Which of its bodies draw their hidden and tangent lines when the
    /// view chose that per body (mitcad#5158); None: every body as its
    /// `spec` says, as before.
    pub body_lines: Option<BodyLines>,
}

/// Whether each body a view shows draws its hidden lines and its tangent
/// lines, where the view chose that per body (mitcad#5158). The view is
/// projected with hidden (tangent) lines when any body wants them, so that
/// every body it shows still hides the others' lines; then only the bodies
/// that want them keep theirs ([`BodyLines::keep`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyLines {
    /// The view's own Hidden Edges and Tangent Edges: what a line of no
    /// known body follows (a weld bead's outline the drawing adds).
    pub hidden: bool,
    pub tangent: bool,
    /// Each body's (hidden, tangent), by its index among those projected
    /// ([`ViewEdge::source`]).
    pub bodies: Vec<(bool, bool)>,
}

impl BodyLines {
    /// Whether the hidden lines of the body `source` are drawn.
    pub fn hidden_of(&self, source: Option<usize>) -> bool {
        source
            .and_then(|k| self.bodies.get(k))
            .map_or(self.hidden, |b| b.0)
    }

    /// Whether the tangent lines of the body `source` are drawn.
    pub fn tangent_of(&self, source: Option<usize>) -> bool {
        source
            .and_then(|k| self.bodies.get(k))
            .map_or(self.tangent, |b| b.1)
    }

    /// Whether any body draws its hidden lines: what the view is projected
    /// with.
    pub fn any_hidden(&self) -> bool {
        self.bodies.iter().any(|b| b.0)
    }

    /// Whether any body draws its tangent lines.
    pub fn any_tangent(&self) -> bool {
        self.bodies.iter().any(|b| b.1)
    }

    /// Whether a line is drawn: a hidden one only of a body that draws its
    /// hidden lines, a tangent one (seen or hidden) only of a body that
    /// draws its tangent lines; every other line.
    pub fn draws(&self, edge: &ViewEdge) -> bool {
        (edge.visible || self.hidden_of(edge.source))
            && (edge.kind != ViewEdgeKind::Smooth || self.tangent_of(edge.source))
    }

    /// A projection with only the lines it draws ([`BodyLines::draws`]);
    /// its cut faces as they are.
    pub fn keep(&self, projection: &ViewProjection) -> ViewProjection {
        ViewProjection {
            edges: projection
                .edges
                .iter()
                .filter(|e| self.draws(e))
                .cloned()
                .collect(),
            ..projection.clone()
        }
    }
}

/// A text a view writes beside one of its lines (mitcad#2280: a Flat
/// Pattern's bend note): along the line through `at` (view coordinates)
/// in the direction `angle` (radians in the view's plane), just above it
/// as it is read. One in a band a break takes out is not written.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewNote {
    pub at: P2,
    pub angle: f64,
    pub text: String,
}

/// The letters' height of a Flat Pattern's bend notes, paper mm
/// (mitcad#2280).
pub const BEND_NOTE_TEXT: f64 = 2.5;

/// How far a bend note stands off its line, paper mm.
const BEND_NOTE_GAP: f64 = 1.0;

/// A bend note's baseline as it is read (mitcad#2280): the direction of its
/// line turned to read from left to right or from below, and its anchor
/// just above the line's point `at` (sheet mm).
pub fn bend_note_place(at: P2, angle: f64) -> (P2, f64) {
    let mut a = angle.rem_euclid(TAU);
    // Read from the left, or upwards on an upright line.
    if a > PI / 2.0 + 1e-9 && a <= 1.5 * PI + 1e-9 {
        a -= PI;
    }
    if a > PI {
        a -= TAU;
    }
    let (s, c) = a.sin_cos();
    // Above the line as it is read: its left normal.
    ([at[0] - s * BEND_NOTE_GAP, at[1] + c * BEND_NOTE_GAP], a)
}

/// A Flat Pattern's bend note (mitcad#2280): the bend's direction, its
/// angle (degrees, as the bend table gives it, without its sign) and its
/// inside radius in the sheet's unit: `UP 90° R3`.
pub fn bend_note_text(up: bool, angle_degrees: f64, radius: f64, units: Units) -> String {
    format!(
        "{} {}° R{}",
        if up { "UP" } else { "DOWN" },
        units.number(angle_degrees.abs(), 2),
        units.length(radius)
    )
}

/// The note of a curved fold's crease on a Flat Pattern (mitcad#6787): its
/// direction and angle; it is sharp and has no radius: `UP 60°`.
pub fn crease_note_text(up: bool, angle_degrees: f64, units: Units) -> String {
    format!(
        "{} {}°",
        if up { "UP" } else { "DOWN" },
        units.number(angle_degrees.abs(), 2)
    )
}

/// A model edge as a view sees it, to find its lines among the projected
/// ones (mitcad#1546): a line or a circle as a pick sees it, or a curve of
/// another kind by the points along it (mitcad#6952: every piece of it the
/// view draws, a closed one too), or by its two ends where the kernel
/// samples none.
#[derive(Debug, Clone, PartialEq)]
pub enum EdgeSeen {
    Seen(super::annotate::Seen),
    Along(Vec<P2>),
    Ends(P2, P2),
}

/// How far (view mm) a line of a curved edge may lie from the chords
/// between the points along the edge, beyond the lines' own tolerance:
/// twice the 0.01 mm the kernel samples them within.
const SAMPLED: f64 = 0.02;

/// The pens a view's own choices give its visible lines (mitcad#1546,
/// `DrawingView::lines`): an edge's lines (those of its body that lie on
/// it) its pen, else a body's lines its body's pen, else the view's
/// (wide; tangent edges and threads' roots narrow). The hidden lines keep
/// the view's dashes. Bodies by their index among those the view
/// projected (an edge's `source`).
///
/// A choice also leaves its lines out of the view (mitcad#5933: `shown`
/// false, its hidden lines too) or draws its visible lines in a color of
/// their own (`color`; [`LinePens::look`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinePens {
    pub bodies: Vec<(usize, LineChoice)>,
    pub edges: Vec<(usize, EdgeSeen, LineChoice)>,
    /// How far (view mm) a projected line may lie from an edge and be one
    /// of its lines.
    pub tolerance: f64,
    /// The view's wide lines narrow (mitcad#4013): a revolved
    /// cross-section, which ISO 128-44 draws with continuous narrow lines
    /// over the view it lies on. The view's own choices still apply.
    pub narrow: bool,
}

/// Points that stand for a projected line: its ends and its middle, a
/// polyline's points.
fn line_points(curve: &ViewCurve) -> Vec<P2> {
    match curve {
        ViewCurve::Line(a, b) => vec![*a, *b, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]],
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => [*start, *end, (start + end) / 2.0]
            .iter()
            .map(|t| [center[0] + radius * t.cos(), center[1] + radius * t.sin()])
            .collect(),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            points.clone()
        }
    }
}

impl EdgeSeen {
    /// Whether a projected line lies on this edge, within `tolerance`.
    pub fn holds(&self, curve: &ViewCurve, tolerance: f64) -> bool {
        let points = line_points(curve);
        if points.is_empty() {
            return false;
        }
        match self {
            // An edge seen end on draws no line of its own.
            Self::Seen(super::annotate::Seen::Point(_)) => false,
            Self::Seen(seen) => points.iter().all(|p| seen.distance(*p) <= tolerance),
            Self::Along(along) => points.iter().all(|p| {
                along.windows(2).any(|w| {
                    super::annotate::segment_distance(*p, w[0], w[1]) <= tolerance + SAMPLED
                })
            }),
            Self::Ends(a, b) => {
                let (first, last) = match curve {
                    ViewCurve::Arc { .. } => (points[0], points[1]),
                    _ => (points[0], points[points.len() - 1]),
                };
                let near = |p: P2, q: P2| len2(sub2(p, q)) <= tolerance;
                (near(first, *a) && near(last, *b)) || (near(first, *b) && near(last, *a))
            }
        }
    }
}

/// What a view's choice of an edge, a body or an occurrence gives its
/// lines (mitcad#1546, mitcad#5933): the visible lines' pen and color, and
/// whether its lines are drawn at all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineChoice {
    pub pen: Pen,
    /// None: the sheet's ink.
    pub color: Option<AnnotationColor>,
    pub shown: bool,
    /// Its pen is not chosen (mitcad#6952, `LineStyle::plain`): its lines
    /// keep the view's own.
    pub plain: bool,
}

impl From<Pen> for LineChoice {
    fn from(pen: Pen) -> Self {
        Self {
            pen,
            color: None,
            shown: true,
            plain: false,
        }
    }
}

/// How a view draws one of its projected lines ([`LinePens::look`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineLook {
    pub pen: Pen,
    /// None: the sheet's ink.
    pub color: Option<AnnotationColor>,
    /// False: left out of the view (mitcad#5933).
    pub shown: bool,
}

impl LinePens {
    /// The choice that names a projected line of body `source`: its edge's
    /// (the line lies on the edge), else its body's.
    fn choice(&self, edge: &super::ViewEdge) -> Option<&LineChoice> {
        self.choice_of(&edge.curve, edge.source?, self.tolerance)
    }

    /// [`Self::choice`] of a line `curve` of body `source` that may lie
    /// `tolerance` from its edge.
    fn choice_of(&self, curve: &ViewCurve, source: usize, tolerance: f64) -> Option<&LineChoice> {
        self.edges
            .iter()
            .find(|(s, seen, _)| *s == source && seen.holds(curve, tolerance))
            .map(|(.., choice)| choice)
            .or_else(|| {
                self.bodies
                    .iter()
                    .find(|(s, _)| *s == source)
                    .map(|(_, choice)| choice)
            })
    }

    /// How the view draws a projected line: the pen and color of its
    /// choice for a visible line (a hidden line keeps the view's dashes and
    /// ink), and whether it is drawn: not where its choice leaves it out,
    /// visible or hidden.
    pub fn look(&self, edge: &super::ViewEdge) -> LineLook {
        let plain = match edge_pen(edge.visible, edge.kind) {
            // A revolved cross-section's outline (mitcad#4013).
            Pen::Thick if self.narrow => Pen::Thin,
            pen => pen,
        };
        let mut look = LineLook {
            pen: plain,
            color: None,
            shown: true,
        };
        if self.bodies.is_empty() && self.edges.is_empty() {
            return look;
        }
        if let Some(choice) = self.choice(edge) {
            look.shown = choice.shown;
            if edge.visible {
                if !choice.plain {
                    look.pen = choice.pen;
                }
                look.color = choice.color;
            }
        }
        look
    }

    /// The pen of a projected line of the view.
    pub fn pen(&self, edge: &super::ViewEdge) -> Pen {
        self.look(edge).pen
    }

    /// Whether the view draws a projected line (mitcad#5933): false where
    /// its choice leaves it out.
    pub fn shows(&self, edge: &super::ViewEdge) -> bool {
        self.look(edge).shown
    }

    /// Whether a choice leaves out a line of the body `source` that another
    /// projection of the view's bodies has (mitcad#6952: one with every
    /// line, which a pick asks why the view draws nothing there), a line of
    /// which may lie `tolerance` from its edge.
    pub fn leaves_out(&self, curve: &ViewCurve, source: Option<usize>, tolerance: f64) -> bool {
        source
            .and_then(|source| self.choice_of(curve, source, tolerance))
            .is_some_and(|choice| !choice.shown)
    }

    /// Whether any of its choices leaves lines out.
    pub fn hides_any(&self) -> bool {
        self.bodies.iter().any(|(_, c)| !c.shown) || self.edges.iter().any(|(.., c)| !c.shown)
    }
}

impl PlacedView {
    /// Whether it draws the hidden lines of the body `source` (its index
    /// among those projected; None, a line of no known body): its own per
    /// body choice where it has one (mitcad#5158), else its spec's.
    pub fn draws_hidden(&self, source: Option<usize>) -> bool {
        self.body_lines
            .as_ref()
            .map_or(self.spec.hidden, |b| b.hidden_of(source))
    }

    /// Whether it draws the tangent lines of the body `source`, as
    /// [`PlacedView::draws_hidden`].
    pub fn draws_tangent(&self, source: Option<usize>) -> bool {
        self.body_lines
            .as_ref()
            .map_or(self.spec.smooth, |b| b.tangent_of(source))
    }

    /// Whether it draws every body's hidden and tangent lines: then no
    /// edge it projects is left out of it.
    pub fn draws_all_hidden_and_tangent(&self) -> bool {
        match &self.body_lines {
            None => self.spec.hidden && self.spec.smooth,
            Some(b) => b.hidden && b.tangent && b.bodies.iter().all(|(h, t)| *h && *t),
        }
    }

    /// Its box on the sheet.
    pub fn sheet_box(&self) -> Bounds {
        let mut b = Bounds::empty();
        if !self.bounds.is_empty() {
            b.add(self.map.at(self.bounds.min));
            b.add(self.map.at(self.bounds.max));
        }
        b
    }

    /// Its label as the sheet draws it (mitcad#1909): its text under the
    /// middle of its box, moved by its `label_offset`; None without a label
    /// or when it shows nothing. Its letters are `label_height` high, and
    /// their tops stand [`LABEL_CLEAR`] under the box at any height
    /// (mitcad#4360).
    pub fn label_group(&self) -> Option<Group> {
        let text = self.label.as_ref()?;
        let at = self.label_at()?;
        let mut label = Group::new("view-label");
        label.text(at, self.label_height, 0.0, Anchor::Middle, text.clone());
        Some(label)
    }

    /// Where its label stands on the sheet (mitcad#4635: what Snap to Grid
    /// puts on the sheet's grid when the label is dragged): its text's
    /// anchor, the middle of its baseline, moved by its `label_offset`;
    /// None without a label or when the view shows nothing.
    pub fn label_at(&self) -> Option<P2> {
        self.label.as_ref()?;
        if self.bounds.is_empty() {
            return None;
        }
        let lo = self.map.at(self.bounds.min);
        let hi = self.map.at(self.bounds.max);
        Some([
            (lo[0] + hi[0]) / 2.0 + self.label_offset[0],
            lo[1] - LABEL_CLEAR - self.label_height + self.label_offset[1],
        ])
    }
}

/// The class of the group of a view's lines drawn in a color of their own
/// (mitcad#5933, [`LineChoice::color`]): after the view's own group, with
/// its id; in a DXF or DWG file on the layers `VIEW_LINES_<COLOR>_<pen>`.
pub const COLORED_LINES: &str = "view-lines";

/// The letters' height of a view's label and of its section and detail
/// letters by default, sheet mm (mitcad#4360: the drawing's View Label
/// Height).
pub const LABEL_HEIGHT: f64 = mitcad_model::drawing::def::LABEL_HEIGHT;
/// How far below a view's box the top of its label's letters stands,
/// sheet mm: their baseline 9 mm under the box at the default height, and
/// further under it as the letters grow (mitcad#4360).
const LABEL_CLEAR: f64 = 4.0;

/// A section's cutting plane drawn across a view.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionMark {
    /// The view it is drawn on (an index into the sheet's views).
    pub on: usize,
    pub plane: CutPlane,
    /// From and to along the line (view millimetres from the projection of
    /// the plane's origin); across the view's box when None.
    pub span: Option<[f64; 2]>,
    pub letter: String,
    /// Its two letters moved by hand (mitcad#3466): each one's offset on
    /// the sheet (mm) from its place behind its own arrow, the line's
    /// start's first; zero where it stands as always.
    pub letter_offsets: [P2; 2],
    /// How far each letter stands behind its arrow, sheet mm (mitcad#3466:
    /// the drawing's; [`LETTER_GAP`] by default).
    pub letter_gap: f64,
    /// Its letters' height, sheet mm (mitcad#4360: the drawing's View
    /// Label Height, so that they match the section's label;
    /// [`SECTION_LETTER`] by default).
    pub letter_height: f64,
    /// Where its line was drawn on the view, along it as `span` measures
    /// (mitcad#3954: the ends a drag moves); None for a section without a
    /// parent.
    pub line: Option<[f64; 2]>,
    /// The corners of a cutting line of more than one leg (mitcad#3954),
    /// in the model's coordinates, its start's first; empty for a straight
    /// line, which `plane` and `span` tell. Across the whole view unless
    /// `span` is given.
    pub corners: Vec<Vec3>,
    /// The normal of the direction of sight at the line's end when it
    /// differs from the plane's (an angled section's second leg's).
    pub end_normal: Option<Vec3>,
    /// Its arrows moved along their end legs (mitcad#3954): sheet mm from
    /// their places [`ARROW_REACH`] past the cut, away from the view
    /// positive, the line's start's first; each letter follows its arrow.
    pub arrow_offsets: [f64; 2],
    /// How the sheet the view made here is on is named beside its letter,
    /// when that is another sheet than this one (mitcad#6961).
    pub reference: Option<String>,
    /// Its Section Depth (mitcad#6983), model mm behind the cut; None:
    /// everything behind it.
    pub depth: Option<f64>,
    /// Its cutting legs when its line has more than one (`corners`), as the
    /// kernel cuts them: where its depth lies behind each.
    pub path: Option<CutPath>,
}

/// How far a section's letter stands behind its arrow by default, sheet
/// mm (mitcad#3466).
pub const LETTER_GAP: f64 = mitcad_model::drawing::def::LETTER_GAP;
/// A section letter's height on its parent's cutting line by default,
/// sheet mm (mitcad#4360: the drawing's View Label Height).
pub const SECTION_LETTER: f64 = LABEL_HEIGHT;

/// A detail's circle drawn on its parent.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailMark {
    pub on: usize,
    /// View coordinates.
    pub center: P2,
    pub radius: f64,
    pub letter: String,
    /// Its letter's height, sheet mm (mitcad#4360: the drawing's View
    /// Label Height; [`LABEL_HEIGHT`] by default).
    pub letter_height: f64,
    /// Its letter moved by hand (mitcad#4635): its offset on the sheet
    /// (mm) from its place up and right of the circle; zero where it
    /// stands as always.
    pub letter_offset: P2,
    /// How the sheet the view made here is on is named beside its letter,
    /// when that is another sheet than this one (mitcad#6961).
    pub reference: Option<String>,
}

/// An auxiliary view's viewing arrow on its parent (mitcad#5184): a thin
/// arrow pointing along the direction of sight at the middle of the edge
/// the view was taken square to, standing off it on the side the view
/// looks from, with the view's letter behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewArrowMark {
    /// The view it is drawn on (an index into the sheet's views).
    pub on: usize,
    /// The model point it points at: the edge's middle.
    pub origin: Vec3,
    /// The auxiliary view's direction to its eye (in the parent's plane).
    pub toward_eye: Vec3,
    pub letter: String,
    /// How far its letter stands behind the arrow, sheet mm (the drawing's
    /// letter gap, as a section's).
    pub letter_gap: f64,
    /// Its letter's height, sheet mm (the drawing's View Label Height).
    pub letter_height: f64,
    /// Its letter moved by hand: its offset on the sheet (mm) from its
    /// place behind the arrow.
    pub letter_offset: P2,
    /// The arrow moved by hand along its line of sight, sheet mm from its
    /// place [`ARROW_REACH`] off the edge, away from the edge positive; its
    /// letter follows it.
    pub arrow_offset: f64,
    /// How the sheet the view made here is on is named beside its letter,
    /// when that is another sheet than this one (mitcad#6961).
    pub reference: Option<String>,
}

/// Where an auxiliary view's viewing arrow stands on the sheet
/// (mitcad#5184): its tip, the way out from the edge along it (a unit
/// vector, what a drag of the arrow moves along) and its letter's anchor
/// (the middle of its baseline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewArrowPlace {
    pub tip: P2,
    pub outward: P2,
    pub letter: P2,
}

/// How long a viewing arrow's shaft is, sheet mm (as a section arrow's).
const VIEW_ARROW_SHAFT: f64 = 8.0;

/// A viewing arrow's place on the sheet; None when the view it is drawn on
/// is not drawn or does not see the direction of sight across its plane.
pub fn view_arrow_place(views: &[PlacedView], mark: &ViewArrowMark) -> Option<ViewArrowPlace> {
    let view = views.get(mark.on)?;
    let x = view.spec.x_axis;
    let y = view.spec.y_axis();
    let out = [dot(mark.toward_eye, x), dot(mark.toward_eye, y)];
    if len2(out) < 1e-9 {
        return None;
    }
    let outward = unit2(out);
    let at = view.map.at(view.spec.project(mark.origin));
    let tip = add2(at, mul2(outward, ARROW_REACH + mark.arrow_offset));
    let tail = add2(tip, mul2(outward, VIEW_ARROW_SHAFT));
    // As a section's letter behind its arrow (mitcad#4360: a taller
    // letter further from it, its baseline lower).
    let grown = (mark.letter_height - SECTION_LETTER) / 2.0;
    let drop = mark.letter_height * DIMENSION_TEXT / (2.0 * SECTION_LETTER);
    let label = add2(tail, mul2(outward, mark.letter_gap + grown));
    Some(ViewArrowPlace {
        tip,
        outward,
        letter: add2([label[0], label[1] - drop], mark.letter_offset),
    })
}

/// An auxiliary view's viewing arrow with its letter (mitcad#5184).
fn view_arrow(views: &[PlacedView], mark: &ViewArrowMark) -> Option<Group> {
    let place = view_arrow_place(views, mark)?;
    let mut g = Group::new("view-arrow");
    let tail = add2(place.tip, mul2(place.outward, VIEW_ARROW_SHAFT));
    let sight = mul2(place.outward, -1.0);
    g.line(Pen::Thin, tail, sub2(place.tip, mul2(sight, 0.5)));
    arrow(&mut g, place.tip, sight);
    g.text(
        place.letter,
        mark.letter_height,
        0.0,
        Anchor::Middle,
        mark.letter.clone(),
    );
    letter_reference(
        &mut g,
        mark.reference.as_deref(),
        place.letter,
        mark.letter_height,
        sight,
    );
    Some(g)
}

/// The letters' height of another sheet named beside a letter `height`
/// high, sheet mm (mitcad#6961): half of it, not under ISO 3098's smallest,
/// 2.5 mm, unless the letter itself is smaller.
fn reference_height(height: f64) -> f64 {
    (height / 2.0).max(2.5).min(height)
}

/// The sheet a view is on named under its letter at `at` (the middle of the
/// letter's baseline), or over it where the arrow, whose direction of sight
/// is `sight`, stands under the letter (mitcad#6961); nothing for a view of
/// this sheet.
fn letter_reference(g: &mut Group, reference: Option<&str>, at: P2, height: f64, sight: P2) {
    let Some(reference) = reference else {
        return;
    };
    let small = reference_height(height);
    let gap = 0.4 * small;
    let y = if sight[1] < -0.5 {
        at[1] + height + gap
    } else {
        at[1] - gap - small
    };
    g.text([at[0], y], small, 0.0, Anchor::Middle, reference);
}

/// A sheet's size, orientation and projection method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetSetup {
    pub size: SheetSize,
    pub orientation: Orientation,
    pub projection: Projection,
    /// Its drawing's Line Widths (mitcad#4683): what its lines are drawn
    /// and written with, and what a detail smaller than the pen is
    /// measured by.
    pub widths: LineWidths,
}

impl SheetSetup {
    pub fn of(options: &DrawingOptions) -> Self {
        Self {
            size: options.sheet,
            orientation: options.orientation,
            projection: options.projection,
            widths: LineWidths::ISO_128,
        }
    }

    /// Width and height, mm (a size of the user's as it is given,
    /// mitcad#1625).
    pub fn dimensions(&self) -> (f64, f64) {
        self.size.oriented(self.orientation)
    }
}

/// The fields of the title block.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleInfo {
    pub title: String,
    /// The drawing number; without one the block names the bodies.
    pub number: Option<String>,
    pub author: Option<String>,
    pub bodies: Vec<String>,
    pub date: String,
    /// The sheet's number of how many (`1/2`), for a drawing of several.
    pub page: Option<String>,
    /// A sheet template's frame, title block and revision table with their
    /// fields filled in (mitcad#707 phase 4): drawn instead of the simple
    /// title block above.
    pub template: Option<super::template::Filled>,
    /// The scale as an architectural scale (mitcad#5022), `3/4" = 1'-0"`,
    /// written in place of its ratio; None writes the ratio.
    pub scale_text: Option<String>,
}

/// What a sheet shows.
#[derive(Debug, Clone, Default)]
pub struct SheetContent {
    pub views: Vec<PlacedView>,
    pub sections: Vec<SectionMark>,
    pub details: Vec<DetailMark>,
    /// The auxiliary views' viewing arrows on their parents (mitcad#5184).
    pub arrows: Vec<ViewArrowMark>,
    /// In the coordinates of the views' model.
    pub holes: Vec<HoleInput>,
    pub sketch_dimensions: Vec<SketchDimension>,
    /// The words of those of them that have a tolerance (mitcad#8219), by
    /// their index: the model's writer's. The others are their value alone.
    pub sketch_words: BTreeMap<usize, ValueText>,
    /// Drawn after the views and their marks: the annotations of a kept
    /// drawing's views and sheet (mitcad#707, `annotate`).
    pub annotations: Vec<Group>,
}

/// The unit vector along `a`, or the sheet's x axis when `a` has no length.
fn unit2(a: P2) -> P2 {
    vec2::unit(a).unwrap_or([1.0, 0.0])
}

/// A filled arrowhead whose tip is at `tip`, pointing along `direction`.
pub(crate) fn arrow(group: &mut Group, tip: P2, direction: P2) {
    let d = unit2(direction);
    let base = sub2(tip, mul2(d, arrow_length()));
    let side = mul2(perp(d), arrow_half_width());
    group.items.push(Item::Fill {
        points: vec![tip, add2(base, side), sub2(base, side)],
    });
}

/// A text's baseline direction that reads from below or from the right
/// (ISO 129-1), and the side its text goes to.
pub(crate) fn upright(direction: P2) -> f64 {
    let mut angle = direction[1].atan2(direction[0]);
    if angle > PI / 2.0 + 1e-9 {
        angle -= PI;
    } else if angle <= -PI / 2.0 + 1e-9 {
        angle += PI;
    }
    angle
}

/// How far a horizontal text's box, `half` its half width and half
/// height, reaches from its middle along the unit direction `d`.
pub(crate) fn reach_along(d: P2, half: P2) -> f64 {
    d[0].abs() * half[0] + d[1].abs() * half[1]
}

/// Where the segment from `a` to `b` runs through the box `c ± half`: its
/// parameters (0 at `a`, 1 at `b`) in and out; None when it misses.
pub(crate) fn box_crossing(a: P2, b: P2, c: P2, half: P2) -> Option<(f64, f64)> {
    let d = sub2(b, a);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..2 {
        let (lo, hi) = (c[k] - half[k], c[k] + half[k]);
        if d[k].abs() < 1e-12 {
            if a[k] < lo || a[k] > hi {
                return None;
            }
        } else {
            let (s0, s1) = ((lo - a[k]) / d[k], (hi - a[k]) / d[k]);
            t0 = t0.max(s0.min(s1));
            t1 = t1.min(s0.max(s1));
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((t0, t1))
}

/// A thin line from `a` to `b` broken where it passes a horizontal text
/// (its box `c ± half`, the text gap around it): ASME's dimension line with
/// its value in a break (mitcad#2047).
pub(crate) fn broken_line(g: &mut Group, a: P2, b: P2, c: P2, half: P2) {
    let clear = [half[0] + text_gap(), half[1] + text_gap()];
    match box_crossing(a, b, c, clear) {
        None => g.line(Pen::Thin, a, b),
        Some((t0, t1)) => {
            let d = sub2(b, a);
            if t0 > 1e-9 {
                g.line(Pen::Thin, a, add2(a, mul2(d, t0)));
            }
            if t1 < 1.0 - 1e-9 {
                g.line(Pen::Thin, add2(a, mul2(d, t1)), b);
            }
        }
    }
}

/// Where a horizontal text (`half` its half extents) of a dimension line
/// from `fa` to `fb` (`length` long, along the unit `towards`) has its
/// middle under ASME (mitcad#2047): in the line's middle when it fits
/// between the feet with the text gap on each side (the arrows outside
/// when it leaves them no room, [`arrows_outside`], mitcad#2621), else
/// beyond `fb`, past an arrow outside.
pub(crate) fn unidirectional_middle(fa: P2, fb: P2, towards: P2, half: P2) -> P2 {
    if fits_in_line(fa, fb, towards, half) {
        mul2(add2(fa, fb), 0.5)
    } else {
        let reach = reach_along(towards, half) + text_gap();
        add2(fb, mul2(towards, arrow_length() + 2.0 + reach))
    }
}

/// Whether a horizontal text (`half` its half extents) fits on a dimension
/// line from `fa` to `fb` (along the unit `towards`) between its feet, the
/// text gap on each side (ASME, mitcad#2621): with the arrows outside when
/// they have no room beside it.
pub(crate) fn fits_in_line(fa: P2, fb: P2, towards: P2, half: P2) -> bool {
    2.0 * (reach_along(towards, half) + text_gap()) <= len2(sub2(fb, fa)) + 1e-9
}

/// Whether a dimension line from `fa` to `fb` has its arrows outside,
/// pointing in: when it is too short for two arrows, and under ASME when
/// its value, a horizontal text whose box is `c ± half`, sits on the line
/// so near an end that the arrow there would run into it (mitcad#2621):
/// the value stays in line and the line stays clear of both.
pub(crate) fn arrows_outside(fa: P2, fb: P2, text: Option<(P2, P2)>) -> bool {
    let length = len2(sub2(fb, fa));
    if too_short_for_arrows(length) {
        return true;
    }
    let Some((c, half)) = text else {
        return false;
    };
    let clear = [half[0] + text_gap(), half[1] + text_gap()];
    match box_crossing(fa, fb, c, clear) {
        Some((t0, t1)) => {
            t0 * length < arrow_length() - 1e-9 || (1.0 - t1) * length < arrow_length() - 1e-9
        }
        None => false,
    }
}

/// Whether a dimension line `length` long on the sheet (paper mm) is too
/// short for its two arrows inside (an arrow's length each and 1 mm
/// between): they go outside, pointing in ([`arrows_outside`]; a circle's
/// diameter seen end on too, mitcad#4120).
pub(crate) fn too_short_for_arrows(length: f64) -> bool {
    length < 2.0 * arrow_length() + 1.0
}

/// A dimension line's arrows at its feet `fa` and `fb` (the line along
/// the unit `towards` from `fa`): inside pointing out, or `outside`
/// pointing in, each with a short line on beyond its foot.
pub(crate) fn dimension_arrows(g: &mut Group, fa: P2, fb: P2, towards: P2, outside: bool) {
    if outside {
        g.line(Pen::Thin, fa, sub2(fa, mul2(towards, arrow_length() + 2.0)));
        g.line(Pen::Thin, fb, add2(fb, mul2(towards, arrow_length() + 2.0)));
        arrow(g, fa, towards);
        arrow(g, fb, mul2(towards, -1.0));
    } else {
        arrow(g, fa, mul2(towards, -1.0));
        arrow(g, fb, towards);
    }
}

/// One arrow of a dimension line at its foot (mitcad#5481: the other end
/// hidden), `out` (unit) the way out of the line there: inside pointing
/// out, or `outside` pointing in with a short line on beyond the foot, as
/// [`dimension_arrows`] draws each.
pub(crate) fn dimension_arrow(g: &mut Group, foot: P2, out: P2, outside: bool) {
    if outside {
        g.line(Pen::Thin, foot, add2(foot, mul2(out, arrow_length() + 2.0)));
        arrow(g, foot, mul2(out, -1.0));
    } else {
        arrow(g, foot, out);
    }
}

/// ASME's horizontal shoulder from a leader's bend to beside its text
/// (mitcad#2621): a radius's or a diameter's callout and a short vertical
/// dimension's value outside, paper mm.
pub(crate) const ASME_SHOULDER: f64 = 3.0;

/// How far from upright a dimension line may lean and still take its value
/// outside on a shoulder (ASME, mitcad#2621): the sine of 15 degrees.
const ELBOW_LEAN: f64 = 0.2588;

/// Whether an ASME dimension line from `fa` to `fb` (along the unit
/// `towards`) takes its value (a horizontal text, `half` its half
/// extents) outside on an elbow (mitcad#2621): an upright line (within
/// [`ELBOW_LEAN`]) too short for the value between its feet.
pub(crate) fn elbowed(fa: P2, fb: P2, towards: P2, half: P2) -> bool {
    towards[0].abs() <= ELBOW_LEAN && !fits_in_line(fa, fb, towards, half)
}

/// A short upright ASME dimension line from `fa` to `fb` with its value
/// outside on an elbow (mitcad#2621): the line between the feet (its
/// arrows outside, drawn by the caller), run on beyond the end ahead along
/// `along` (the way the text offset runs: up the sheet) to a bend at
/// `along_offset` from the line's middle, or beyond the other end when that
/// is below minus the reach the bend has, then a horizontal shoulder to
/// the `side` (+1 right, -1 left) whose end is `beside` from the bend, at
/// least [`ASME_SHOULDER`]. Returns where the text's box has its middle:
/// beside the shoulder's end, the text gap between, `half` its half
/// extents.
#[allow(clippy::too_many_arguments)]
pub(crate) fn elbow_line(
    g: &mut Group,
    fa: P2,
    fb: P2,
    along: P2,
    along_offset: Option<f64>,
    side: f64,
    beside: f64,
    half: P2,
) -> P2 {
    let length = len2(sub2(fb, fa));
    let middle = mul2(add2(fa, fb), 0.5);
    g.line(Pen::Thin, fa, fb);
    // The bend at least past the arrow's short line beyond its foot.
    let reach = length / 2.0 + arrow_length() + 2.0;
    let u = along_offset.unwrap_or(reach);
    let u = if u < -reach { u } else { u.max(reach) };
    let out = if u >= 0.0 { along } else { mul2(along, -1.0) };
    let knee = add2(middle, mul2(along, u));
    let tail = add2(middle, mul2(out, reach));
    if len2(sub2(knee, tail)) > 1e-9 {
        g.line(Pen::Thin, tail, knee);
    }
    let shoulder = beside.max(ASME_SHOULDER);
    let end = add2(knee, [side * shoulder, 0.0]);
    g.line(Pen::Thin, knee, end);
    add2(end, [side * (text_gap() + half[0]), 0.0])
}

/// A linear dimension between `a` and `b` (sheet points) measured along
/// `direction`, its dimension line `offset` away on the side of
/// `perp(direction)` (negative: the other side); its value written to
/// `standard` (mitcad#2047), its extension lines `gap` off the points
/// (mitcad#4359: the drawing's Extension Line Gap).
fn linear_dimension(
    a: P2,
    b: P2,
    direction: P2,
    offset: f64,
    words: &ValueText,
    standard: Standard,
    gap: f64,
) -> Group {
    let mut g = Group::new("dimension");
    let d = unit2(direction);
    let n = perp(d);
    // The feet on the dimension line: both points moved across to it.
    let base = add2(a, mul2(n, offset));
    let along = dot2(sub2(b, a), d);
    let fa = base;
    let fb = add2(base, mul2(d, along));
    let side = if offset >= 0.0 { 1.0 } else { -1.0 };
    for (from, foot) in [(a, fa), (b, fb)] {
        let reach = dot2(sub2(foot, from), n) * side;
        if reach > gap {
            g.line(
                Pen::Thin,
                add2(from, mul2(n, side * gap)),
                add2(foot, mul2(n, side * extension_beyond())),
            );
        }
    }
    let towards = unit2(sub2(fb, fa));
    if standard.unidirectional() {
        // ASME: the value horizontal in a break of the line (the arrows
        // outside when they have no room beside it), beyond its end with
        // the line run on to it, or on an upright line too short for it on
        // a shoulder outside, away from the picks (mitcad#2621).
        let (half, lift) = words.half_box(DIMENSION_TEXT);
        let outside = if elbowed(fa, fb, towards, half) {
            let up = upright(towards);
            let ahead = [up.cos(), up.sin()];
            let away = n[0] * side;
            let to = if away.abs() > 1e-9 {
                away.signum()
            } else {
                1.0
            };
            let c = elbow_line(&mut g, fa, fb, ahead, None, to, 0.0, half);
            write_words(&mut g, [c[0], c[1] - lift], 0.0, Anchor::Middle, words);
            true
        } else {
            let c = unidirectional_middle(fa, fb, towards, half);
            broken_line(&mut g, fa, fb, c, half);
            if len2(sub2(c, mul2(add2(fa, fb), 0.5))) > 1e-9 {
                broken_line(&mut g, fb, c, c, half);
            }
            write_words(&mut g, [c[0], c[1] - lift], 0.0, Anchor::Middle, words);
            arrows_outside(fa, fb, Some((c, half)))
        };
        dimension_arrows(&mut g, fa, fb, towards, outside);
        return g;
    }
    g.line(Pen::Thin, fa, fb);
    dimension_arrows(&mut g, fa, fb, towards, arrows_outside(fa, fb, None));
    let angle = upright(towards);
    let up = [-angle.sin(), angle.cos()];
    let middle = mul2(add2(fa, fb), 0.5);
    // The lower of two stacked deviations hangs under the baseline.
    let below = words.rise(DIMENSION_TEXT).0;
    write_words(
        &mut g,
        add2(middle, mul2(up, text_gap() - below)),
        angle,
        Anchor::Middle,
        words,
    );
    g
}

/// A value alone as a dimension's words.
fn plain_words(text: &str) -> ValueText {
    ValueText {
        text: text.to_owned(),
        main: text.to_owned(),
        ..ValueText::default()
    }
}

/// Writes a dimension's words on a baseline: one text, or with two
/// deviations over each other as the annotations have them (mitcad#8219).
fn write_words(g: &mut Group, at: P2, angle: f64, anchor: Anchor, words: &ValueText) {
    if words.upper.is_some() {
        words.write(g, at, angle, anchor, DIMENSION_TEXT);
    } else {
        g.text(at, DIMENSION_TEXT, angle, anchor, words.text.clone());
    }
}

/// The height of a callout's text lines.
fn callout_height(lines: usize) -> f64 {
    lines as f64 * CALLOUT_TEXT * 1.6
}

/// A leader from a circle to text lines on a shoulder at `knee`, the arrow
/// on the circle; the shoulder and the text run to the right when `side`
/// is positive, else to the left.
fn leader(center: P2, radius: f64, knee: P2, side: f64, lines: &[String]) -> Group {
    let mut g = Group::new("dimension");
    let d = unit2(sub2(knee, center));
    let on = add2(center, mul2(d, radius));
    let width = lines
        .iter()
        .map(|l| text_width(l, CALLOUT_TEXT))
        .fold(0.0, f64::max);
    g.line(Pen::Thin, on, knee);
    g.line(Pen::Thin, knee, add2(knee, [side * (width + 2.0), 0.0]));
    arrow(&mut g, on, mul2(d, -1.0));
    let (x, anchor) = if side > 0.0 {
        (knee[0] + 1.0, Anchor::Start)
    } else {
        (knee[0] - 1.0, Anchor::End)
    };
    for (i, line) in lines.iter().rev().enumerate() {
        let y = knee[1] + 1.0 + i as f64 * CALLOUT_TEXT * 1.6;
        g.text([x, y], CALLOUT_TEXT, 0.0, anchor, line.clone());
    }
    g
}

/// A view's place in the grid of views: (row from the top, column).
fn cell(name: Option<ViewName>, projection: super::Projection) -> (usize, usize) {
    use super::Projection::{FirstAngle, ThirdAngle};
    match (projection, name) {
        (ThirdAngle, Some(ViewName::Top)) => (0, 0),
        (ThirdAngle, Some(ViewName::Iso)) => (0, 1),
        (ThirdAngle, Some(ViewName::Front)) => (1, 0),
        (ThirdAngle, Some(ViewName::Right)) => (1, 1),
        (ThirdAngle, None) => (1, 2),
        (FirstAngle, Some(ViewName::Right)) => (0, 0),
        (FirstAngle, Some(ViewName::Front)) => (0, 1),
        (FirstAngle, None) => (0, 2),
        (FirstAngle, Some(ViewName::Iso)) => (1, 0),
        (FirstAngle, Some(ViewName::Top)) => (1, 1),
    }
}

/// The text lines of a hole's callout (without the count) and its row of
/// the hole table.
#[doc(hidden)]
pub struct HoleText {
    pub size: String,
    pub depth: String,
    pub extra: Option<String>,
    pub thread: Option<String>,
}

#[doc(hidden)]
pub fn hole_text(h: &HoleInput, units: Units) -> HoleText {
    let hole = &h.hole;
    let extra = match (hole.counterbore, hole.countersink) {
        (Some((d, depth)), _) => Some(format!(
            "CBORE Ø{} DEPTH {}",
            units.length(d),
            units.length(depth)
        )),
        (None, Some((d, angle))) => Some(format!(
            "CSK Ø{} × {}°",
            units.length(d),
            units.number(angle.to_degrees(), 1)
        )),
        (None, None) => None,
    };
    HoleText {
        size: h.size(units),
        depth: if hole.through {
            "THRU".to_owned()
        } else {
            units.length(hole.depth)
        },
        extra,
        thread: h.thread.clone(),
    }
}

/// How a hole callout writes its depths and its counterbore or countersink
/// (mitcad#902): in the exported drawing's words (`10`, `CBORE Ø11 DEPTH
/// 6.8`, `CSK Ø12 × 90°`), or in ISO 129-1's symbols as the annotations on
/// the model have them (`↧ 10`, `⌴ Ø11 ↧ 6.8`, `⌵ Ø12 × 90°`). `THRU` either
/// way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutStyle {
    Words,
    Symbols,
}

/// A hole callout's lines, one engine for the exported drawing and the
/// annotations on the model (mitcad#902): the count of equal holes (`4x`,
/// none for one), the thread's designation of a tapped hole or else `Ø`
/// and the diameter, then `THRU` or the depth; a tapped hole whose thread
/// ends before the hole does (`thread_depth`) has the thread's depth on the
/// first line and the drill's size and depth on the second; then the
/// counterbore or countersink.
pub fn hole_callout(
    h: &HoleInput,
    count: usize,
    thread_depth: Option<f64>,
    units: Units,
    style: CalloutStyle,
) -> Vec<String> {
    let hole = &h.hole;
    let symbols = style == CalloutStyle::Symbols;
    let depth = |d: f64| {
        if symbols {
            format!("↧ {}", units.length(d))
        } else {
            units.length(d)
        }
    };
    let through_or_depth = if hole.through {
        "THRU".to_owned()
    } else {
        depth(hole.depth)
    };
    let size = h.size(units);
    let count = if count > 1 {
        format!("{count}x ")
    } else {
        String::new()
    };
    let mut lines = Vec::new();
    match (&h.thread, thread_depth) {
        // The thread ends before the hole: its depth, then the drill's.
        (Some(thread), Some(t)) if hole.through || (t - hole.depth).abs() > 1e-6 => {
            lines.push(format!("{count}{thread} {}", depth(t)));
            lines.push(format!("{size} {through_or_depth}"));
        }
        (Some(thread), _) => lines.push(format!("{count}{thread} {through_or_depth}")),
        (None, _) => lines.push(format!("{count}{size} {through_or_depth}")),
    }
    let extra = match (hole.counterbore, hole.countersink, symbols) {
        (Some((d, depth)), _, false) => Some(format!(
            "CBORE Ø{} DEPTH {}",
            units.length(d),
            units.length(depth)
        )),
        (Some((d, depth)), _, true) => {
            Some(format!("⌴ Ø{} ↧ {}", units.length(d), units.length(depth)))
        }
        (None, Some((d, angle)), false) => Some(format!(
            "CSK Ø{} × {}°",
            units.length(d),
            units.number(angle.to_degrees(), 1)
        )),
        (None, Some((d, angle)), true) => Some(format!(
            "⌵ Ø{} × {}°",
            units.length(d),
            units.number(angle.to_degrees(), 1)
        )),
        (None, None, _) => None,
    };
    lines.extend(extra);
    lines
}

/// A callout of a hole size in a view.
struct Callout {
    view: usize,
    lines: Vec<String>,
    /// View coordinates of the hole it points at, and its radius.
    at: P2,
    radius: f64,
}

/// A hole as one view shows it.
struct ViewHole<'a> {
    input: &'a HoleInput,
    /// View coordinates of the axis.
    at: P2,
    tag: String,
}

/// The automatic annotations of views: the holes each orthographic view
/// sees end on with their tags, the callouts of their sizes and the rows
/// of the hole table with its columns.
struct Plan<'a> {
    tagged: Vec<(usize, Vec<ViewHole<'a>>)>,
    callouts: Vec<Callout>,
    table_rows: Vec<[String; 6]>,
    header: [String; 6],
    columns: [f64; 6],
    table_width: f64,
}

/// A view as the automatic annotations see it.
struct PlanView<'a> {
    role: ViewRole,
    spec: &'a ViewSpec,
    bounds: Bounds,
    /// The holes of the bodies it shows (indices); all when None.
    holes: Option<&'a [usize]>,
    /// Its breaks: a hole inside one is not shown.
    map: Option<&'a ViewMap>,
}

impl<'a> PlanView<'a> {
    fn of(view: &'a PlacedView) -> Self {
        Self {
            role: view.role,
            spec: &view.spec,
            bounds: view.bounds,
            holes: view.holes.as_deref(),
            map: Some(&view.map),
        }
    }
}

fn plan<'a>(
    views: &[PlanView<'_>],
    holes: &'a [HoleInput],
    annotations: &Annotations,
    units: Units,
) -> Plan<'a> {
    // The holes each orthographic view shows end on, tagged per view.
    let mut tagged: Vec<(usize, Vec<ViewHole<'_>>)> = Vec::new();
    let mut letter = b'A';
    for (index, view) in views.iter().enumerate() {
        if view.role != ViewRole::Orthographic {
            continue;
        }
        let eye = view.spec.toward_eye;
        let spec = view.spec;
        let mut shown: Vec<ViewHole<'_>> = holes
            .iter()
            .enumerate()
            .filter(|(i, _)| view.holes.is_none_or(|own| own.contains(i)))
            .map(|(_, h)| h)
            .filter(|h| {
                let along = dot(h.hole.direction, eye);
                along.abs() > 1.0 - 1e-6 && (h.hole.through || along < 0.0)
            })
            .filter(|h| {
                view.map
                    .is_none_or(|m| !m.in_break(spec.project(h.hole.opening)))
            })
            .map(|h| ViewHole {
                input: h,
                at: spec.project(h.hole.opening),
                tag: String::new(),
            })
            .collect();
        if shown.is_empty() {
            continue;
        }
        shown.sort_by(|a, b| {
            (a.at[0], a.at[1])
                .partial_cmp(&(b.at[0], b.at[1]))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (k, h) in shown.iter_mut().enumerate() {
            h.tag = format!("{}{}", letter as char, k + 1);
        }
        letter = letter.saturating_add(1);
        tagged.push((index, shown));
    }

    // The diameters of round holes, once per size ("4x Ø6.6 THRU"), each
    // on a leader from the first hole of its size in the first view that
    // shows it end on.
    let mut callouts: Vec<Callout> = Vec::new();
    if annotations.dimensions {
        let mut labelled: Vec<String> = Vec::new();
        for (index, holes) in &tagged {
            let mut sizes: Vec<(String, Vec<&ViewHole<'_>>)> = Vec::new();
            for h in holes {
                // A tapped hole by its thread, others by their diameter: the
                // engine of the model's hole callouts too (mitcad#902). A
                // thread along part of the wall has its own depth on the
                // first line and the drill's below (mitcad#3310).
                let lines =
                    hole_callout(h.input, 1, h.input.thread_depth, units, CalloutStyle::Words);
                let key = lines.join("\n");
                match sizes.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, members)) => members.push(h),
                    None => sizes.push((key, vec![h])),
                }
            }
            for (key, members) in sizes {
                if labelled.contains(&key) {
                    continue;
                }
                let mut lines: Vec<String> = key.split('\n').map(str::to_owned).collect();
                if members.len() > 1 {
                    lines[0] = format!("{}x {}", members.len(), lines[0]);
                }
                callouts.push(Callout {
                    view: *index,
                    lines,
                    at: members[0].at,
                    radius: members[0].input.hole.diameter / 2.0,
                });
                labelled.push(key);
            }
        }
    }

    // The hole table's columns and rows.
    let table_rows: Vec<[String; 6]> = if annotations.hole_table {
        tagged
            .iter()
            .flat_map(|(index, holes)| {
                let bounds = views[*index].bounds;
                holes.iter().map(move |h| {
                    let text = hole_text(h.input, units);
                    let mut size = text.size.clone();
                    if let Some(extra) = &text.extra {
                        size = format!("{size} {extra}");
                    }
                    [
                        h.tag.clone(),
                        units.length(h.at[0] - bounds.min[0]),
                        units.length(h.at[1] - bounds.min[1]),
                        size,
                        text.depth.clone(),
                        text.thread.clone().unwrap_or_else(|| "-".to_owned()),
                    ]
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let header = ["TAG", "X", "Y", "SIZE", "DEPTH", "THREAD"].map(str::to_owned);
    let mut columns = [0.0f64; 6];
    for row in std::iter::once(&header).chain(table_rows.iter()) {
        for (i, cell) in row.iter().enumerate() {
            columns[i] = columns[i].max(text_width(cell, SMALL_TEXT) + 3.0);
        }
    }
    // As wide as its note at least.
    let note_width = text_width(TABLE_NOTE[0], SMALL_TEXT) + 1.0;
    let sum: f64 = columns.iter().sum();
    if sum < note_width {
        columns[3] += note_width - sum;
    }
    let table_width: f64 = if table_rows.is_empty() {
        0.0
    } else {
        columns.iter().sum()
    };
    Plan {
        tagged,
        callouts,
        table_rows,
        header,
        columns,
        table_width,
    }
}

/// The views of an export with something to show, and their boxes.
pub fn shown_views<'a>(
    views: &'a [ViewInput],
    warnings: &mut Vec<String>,
) -> Vec<(&'a ViewInput, Bounds)> {
    views
        .iter()
        .filter_map(|v| {
            let b = view_bounds(&v.projection);
            if b.is_empty() {
                warnings.push(format!(
                    "the {} view shows nothing",
                    v.name.map_or("section", ViewName::as_str)
                ));
                None
            } else {
                Some((v, b))
            }
        })
        .collect()
}

/// Where an export's views go: each view's map (by the index of `views`),
/// the scale and the warnings.
#[derive(Debug, Clone)]
pub struct Layout {
    pub scale: f64,
    pub maps: Vec<Option<ViewMap>>,
    pub warnings: Vec<String>,
}

/// An export's views in a grid after the projection method, at a scale
/// that fits beside the hole table and the callouts (or the one given),
/// each view's box centred in its cell, the grid centred above the title
/// block. When the callouts, the dimensions and the hole table leave no
/// room for the views, the scale is the largest at which the views' own
/// boxes fit, that room drawn together, with a warning (mitcad#6948).
pub fn layout(
    options: &DrawingOptions,
    units: Units,
    views: &[(&ViewInput, Bounds)],
    holes: &[HoleInput],
) -> Layout {
    let (width, height) = SheetSetup::of(options).dimensions();
    let (frame_min, frame_max) = frame(width, height);
    let mut warnings = Vec::new();
    let specs: Vec<PlanView<'_>> = views
        .iter()
        .map(|(v, b)| PlanView {
            role: ViewRole::of(v.name),
            spec: &v.spec,
            bounds: *b,
            holes: None,
            map: None,
        })
        .collect();
    let plan = plan(&specs, holes, &Annotations::of(options), units);
    // The room above a view for its callouts.
    let above = |view: usize| {
        let needed: f64 = plan
            .callouts
            .iter()
            .filter(|c| c.view == view)
            .map(|c| callout_height(c.lines.len()) + 2.0)
            .sum();
        if needed > 0.0 {
            ROOM_ABOVE.max(needed + 6.0)
        } else {
            ROOM_ABOVE
        }
    };

    // The area of the views.
    let table_width = plan.table_width;
    let mut area_min = [frame_min[0] + 4.0, frame_min[1] + TITLE_HEIGHT + 4.0];
    let mut area_max = [
        frame_max[0]
            - 4.0
            - if table_width > 0.0 {
                table_width + 6.0
            } else {
                0.0
            },
        frame_max[1] - 4.0,
    ];

    // The grid: rows and columns of the views present.
    let mut cells: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (i, (view, _)) in views.iter().enumerate() {
        cells.insert(cell(view.name, options.projection), i);
    }
    let mut rows: Vec<usize> = cells.keys().map(|(r, _)| *r).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut cols: Vec<usize> = cells.keys().map(|(_, c)| *c).collect();
    cols.sort_unstable();
    cols.dedup();
    let col_width: Vec<f64> = cols
        .iter()
        .map(|c| {
            cells
                .iter()
                .filter(|((_, cc), _)| cc == c)
                .map(|(_, &i)| views[i].1.width())
                .fold(0.0, f64::max)
        })
        .collect();
    let row_height: Vec<f64> = rows
        .iter()
        .map(|r| {
            cells
                .iter()
                .filter(|((rr, _), _)| rr == r)
                .map(|(_, &i)| views[i].1.height())
                .fold(0.0, f64::max)
        })
        .collect();
    let mut row_above: Vec<f64> = rows
        .iter()
        .map(|r| {
            cells
                .iter()
                .filter(|((rr, _), _)| rr == r)
                .map(|(_, &i)| above(i))
                .fold(ROOM_ABOVE, f64::max)
        })
        .collect();
    let room_x = (ROOM_LEFT + ROOM_RIGHT) * cols.len() as f64;
    let room_y = ROOM_BELOW * rows.len() as f64 + row_above.iter().sum::<f64>();
    let sum_w: f64 = col_width.iter().sum();
    let sum_h: f64 = row_height.iter().sum();
    let sums = [sum_w, sum_h];
    let mut avail_w = area_max[0] - area_min[0];
    let mut avail_h = area_max[1] - area_min[1];
    let left_over = [avail_w - room_x, avail_h - room_y];
    let fit = largest_scale(sums, left_over);
    // Whether the room kept around the views leaves any for them.
    let roomy = [avail_w, avail_h]
        .into_iter()
        .zip(left_over)
        .zip(sums)
        .all(|((avail, left), sum)| sum <= 1e-9 || left >= LEAST_ROOM * avail.max(0.0));
    // How much of the room around the views is kept.
    let mut kept = [1.0f64; 2];
    let scale = match options.scale {
        ScaleChoice::Fixed(s) => {
            if s > fit * (1.0 + 1e-9) && !views.is_empty() {
                warnings.push(format!(
                    "at {} the views do not fit on the sheet",
                    scale_text(s)
                ));
            }
            s
        }
        ScaleChoice::Fit => match standard_scale(fit).filter(|_| roomy) {
            Some(s) => s,
            // The room kept around them leaves the views none, or they are
            // larger than the sheet at every scale: the scale of their own
            // boxes, beside the hole table, else over it, else on the whole
            // sheet (mitcad#6948).
            None => {
                let across = roomy_span(
                    &[
                        [area_min[0], area_max[0]],
                        [area_min[0], frame_max[0] - 4.0],
                    ],
                    width,
                );
                let up = roomy_span(&[[area_min[1], area_max[1]]], height);
                area_min = [across[0], up[0]];
                area_max = [across[1], up[1]];
                avail_w = across[1] - across[0];
                avail_h = up[1] - up[0];
                let (scale, _) = scale_alone(sums, [avail_w, avail_h]);
                kept = [
                    ((avail_w - scale * sum_w) / room_x).clamp(0.0, 1.0),
                    ((avail_h - scale * sum_h) / room_y).clamp(0.0, 1.0),
                ];
                warnings.extend(FittedScale { scale, fits: false }.warning());
                scale
            }
        },
    };
    let [room_left, room_right] = [ROOM_LEFT, ROOM_RIGHT].map(|r| r * kept[0]);
    let room_below = ROOM_BELOW * kept[1];
    for a in &mut row_above {
        *a *= kept[1];
    }

    // Each view's place: centred in its cell, the grid centred in the area.
    let col_sheet: Vec<f64> = col_width
        .iter()
        .map(|w| scale * w + room_left + room_right)
        .collect();
    let row_sheet: Vec<f64> = row_height
        .iter()
        .zip(&row_above)
        .map(|(h, a)| scale * h + room_below + a)
        .collect();
    let total_w: f64 = col_sheet.iter().sum();
    let total_h: f64 = row_sheet.iter().sum();
    let left = area_min[0] + ((avail_w - total_w) / 2.0).max(0.0);
    let top = area_max[1] - ((avail_h - total_h) / 2.0).max(0.0);
    let mut maps: Vec<Option<ViewMap>> = vec![None; views.len()];
    for (&(r, c), &i) in &cells {
        let ci = cols.iter().position(|x| *x == c).unwrap_or(0);
        let ri = rows.iter().position(|x| *x == r).unwrap_or(0);
        let x =
            left + col_sheet[..ci].iter().sum::<f64>() + room_left + scale * col_width[ci] / 2.0;
        let y = top
            - row_sheet[..ri].iter().sum::<f64>()
            - row_above[ri]
            - scale * row_height[ri] / 2.0;
        maps[i] = Some(ViewMap::new(scale, views[i].1.center(), [x, y]));
    }
    Layout {
        scale,
        maps,
        warnings,
    }
}

/// The first orthographic view that sees a plane edge on: where the
/// cutting plane of a section without a parent is drawn.
pub fn edge_on_view(views: &[PlacedView], plane: &CutPlane) -> Option<usize> {
    views.iter().position(|v| {
        v.role == ViewRole::Orthographic && dot(v.spec.toward_eye, plane.normal).abs() < 1e-9
    })
}

/// Gives the cut faces of a sheet's hatched views their bodies' patterns
/// (mitcad#3135, [`super::hatching::assign`]): one per body for all the
/// views, touching bodies apart. `body_of(view, source)` is the sheet's
/// body of a face of `views[view]` whose shape is `source` among those the
/// view projected; `fixed` what the sheet's choices fix, by body.
pub fn hatch_views(
    views: &mut [PlacedView],
    body_of: impl Fn(usize, usize) -> Option<usize>,
    fixed: &BTreeMap<usize, super::hatching::Fixed>,
) {
    let bodies: Vec<Vec<Option<usize>>> = views
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (0..v.projection.cuts.len())
                .map(|k| v.projection.cut_source(k).and_then(|s| body_of(i, s)))
                .collect()
        })
        .collect();
    let cut: Vec<super::hatching::CutView<'_>> = views
        .iter()
        .zip(&bodies)
        .filter(|(v, _)| v.hatch)
        .map(|(v, bodies)| super::hatching::CutView {
            faces: &v.projection.cuts,
            bodies: bodies.clone(),
            scale: v.map.scale,
        })
        .collect();
    let patterns = super::hatching::assign(&cut, fixed);
    drop(cut);
    for (view, bodies) in views.iter_mut().zip(bodies) {
        view.cut_patterns = bodies
            .iter()
            .map(|b| {
                b.and_then(|b| patterns.get(&b).copied())
                    .unwrap_or_default()
            })
            .collect();
    }
}

pub fn compose(options: &DrawingOptions, units: Units, input: &SheetInput) -> Composed {
    let mut warnings = Vec::new();
    let shown = shown_views(&input.views, &mut warnings);
    let laid = layout(options, units, &shown, &input.holes);
    warnings.extend(laid.warnings);
    let mut views = Vec::new();
    for ((view, bounds), map) in shown.iter().zip(laid.maps) {
        let Some(map) = map else { continue };
        views.push(PlacedView {
            id: format!("view-{}", view.name.map_or("section", ViewName::as_str)),
            role: ViewRole::of(view.name),
            spec: view.spec.clone(),
            projection: view.projection.clone(),
            map,
            bounds: *bounds,
            label: view.name.is_none().then(|| "SECTION A-A".to_owned()),
            label_offset: [0.0, 0.0],
            label_height: LABEL_HEIGHT,
            hatch: true,
            shading: Default::default(),
            edges: true,
            holes: None,
            pens: LinePens::default(),
            notes: Vec::new(),
            cut_patterns: Vec::new(),
            body_lines: None,
        });
    }
    // Touching bodies hatched apart (mitcad#3135): every view projects the
    // same bodies, so a face's source is its body.
    hatch_views(&mut views, |_, source| Some(source), &BTreeMap::new());
    // The section's cutting plane in a view that sees it edge on.
    let sections = views
        .iter()
        .find(|v| v.role == ViewRole::Section)
        .and_then(|v| v.spec.section)
        .and_then(|plane| {
            edge_on_view(&views, &plane).map(|on| SectionMark {
                on,
                plane,
                span: None,
                letter: "A".to_owned(),
                letter_offsets: [[0.0; 2]; 2],
                letter_gap: LETTER_GAP,
                letter_height: SECTION_LETTER,
                line: None,
                corners: Vec::new(),
                end_normal: None,
                arrow_offsets: [0.0; 2],
                reference: None,
                depth: None,
                path: None,
            })
        })
        .into_iter()
        .collect();
    let content = SheetContent {
        views,
        sections,
        details: Vec::new(),
        arrows: Vec::new(),
        holes: input.holes.clone(),
        sketch_dimensions: input.sketch_dimensions.clone(),
        sketch_words: BTreeMap::new(),
        annotations: Vec::new(),
    };
    let title = TitleInfo {
        title: input.title.clone(),
        bodies: input.bodies.clone(),
        date: input.date.clone(),
        ..TitleInfo::default()
    };
    render(
        &SheetSetup::of(options),
        &Annotations::of(options),
        units,
        &title,
        laid.scale,
        &content,
        warnings,
    )
}

/// The pen of an edge: a thread's roots (ISO 6410) and tangent edges
/// narrow, other visible edges wide; a Flat Pattern's bend lines
/// (mitcad#2280) narrow, up bends long dash dotted, down bends long dash
/// double dotted; an explode's trail lines narrow phantom (mitcad#2113).
pub fn edge_pen(visible: bool, kind: ViewEdgeKind) -> Pen {
    match (visible, kind) {
        (_, ViewEdgeKind::Bend { up: true }) => Pen::Chain,
        (_, ViewEdgeKind::Bend { up: false }) => Pen::Phantom,
        (_, ViewEdgeKind::Trail) => Pen::Phantom,
        // A local section's boundary (mitcad#3589) and a trail line's
        // arrowhead (mitcad#7285): continuous narrow, never hidden.
        (_, ViewEdgeKind::LocalBoundary | ViewEdgeKind::TrailArrow) => Pen::Thin,
        (false, _) => Pen::Hidden,
        (true, ViewEdgeKind::Smooth | ViewEdgeKind::ThreadRoot) => Pen::Thin,
        (true, _) => Pen::Thick,
    }
}

/// Draws placed views on a sheet: each view (shading, hatching, edges,
/// break lines) with its label, the section lines and detail circles, the
/// automatic annotations, the hole table, the frame and the title block
/// (`scale` the one it gives).
pub fn render(
    setup: &SheetSetup,
    annotations: &Annotations,
    units: Units,
    title: &TitleInfo,
    scale: f64,
    content: &SheetContent,
    mut warnings: Vec<String>,
) -> Composed {
    let (width, height) = setup.dimensions();
    let (frame_min, frame_max) = match &title.template {
        Some(filled) => filled.template.frame(width, height),
        None => frame(width, height),
    };
    // The height for the hole table and its top: above a template's block
    // with its revision table's room (mitcad#722), none when it draws no
    // block (mitcad#2325); under a revision table in the frame's corner
    // (mitcad#6259).
    let (room, room_top) = match title.template.as_ref().map(|filled| &filled.template) {
        Some(t) if t.corner_table(width, height).is_some() => {
            let (bottom, top) = t.free_band(width, height);
            (top - bottom, top)
        }
        Some(t) => (frame_max[1] - frame_min[1] - t.title_room(), frame_max[1]),
        None => (frame_max[1] - frame_min[1] - TITLE_HEIGHT, frame_max[1]),
    };
    let mut groups = Vec::new();
    let views = &content.views;
    let specs: Vec<PlanView<'_>> = views.iter().map(PlanView::of).collect();
    let plan = plan(&specs, &content.holes, annotations, units);
    let hole_count: usize = plan.tagged.iter().map(|(_, h)| h.len()).sum();
    // Rows that fit beside the views, above the title block.
    let room_rows = ((room - 12.0) / ROW_HEIGHT).floor() as usize;
    let shown_rows = plan.table_rows.len().min(room_rows.saturating_sub(3));
    if shown_rows < plan.table_rows.len() {
        warnings.push(format!(
            "the hole table shows {shown_rows} of {} holes: the sheet has no room for more",
            plan.table_rows.len()
        ));
    }

    // The views.
    let mut polygonal = false;
    let mut dimensions = 0;
    let mut kept_strokes = Vec::new();
    for view in views {
        let place = &view.map;
        polygonal |= view.projection.polygonal;
        let mut g = Group::new("view");
        g.id = Some(view.id.clone());
        for (polygon, paint) in view.shading.iter() {
            let Some(&first) = polygon.first() else {
                continue;
            };
            // The gradient's ends by the map of the polygon's own part of
            // the view (a broken view moves each part on its own): they
            // may lie outside it.
            let on_sheet = place.at(first);
            let local = |p: P2| {
                [
                    on_sheet[0] + place.scale * (p[0] - first[0]),
                    on_sheet[1] + place.scale * (p[1] - first[1]),
                ]
            };
            g.items.push(Item::Shade {
                points: polygon.iter().map(|p| place.at(*p)).collect(),
                paint: paint.mapped(local),
            });
        }
        if view.hatch {
            for (k, face) in view.projection.cuts.iter().enumerate() {
                let loops: Vec<Vec<P2>> = face
                    .iter()
                    .map(|l| l.iter().map(|p| place.at(*p)).collect())
                    .collect();
                // Its body's own pattern (mitcad#3135).
                let pattern = view.cut_patterns.get(k).copied().unwrap_or_default();
                super::hatching::draw(&mut g, &loops, pattern);
            }
        }
        // Details smaller than the pen as sharp corners (mitcad#1112); a
        // local section's boundary drawn as it runs (mitcad#3589).
        let (boundaries, model): (Vec<ViewEdge>, Vec<ViewEdge>) = view
            .projection
            .edges
            .iter()
            .cloned()
            .partition(|e| e.kind == ViewEdgeKind::LocalBoundary);
        // Measured by the drawing's own pens (mitcad#4683).
        let mut drawn = super::convention::simplified_with(&model, place.scale, &setup.widths);
        drawn.extend(boundaries);
        // A shaded view drawn without its edges (mitcad#4621): its model
        // strokes kept for the line work alone, where they would go.
        let mut kept = Vec::new();
        let kept_at = g.items.len();
        // The lines of a color of their own (mitcad#5933), each color's in
        // a group after the view's, with the view's id: drawn, exported and
        // printed in it as an annotation's color is.
        let mut colored: Vec<Group> = Vec::new();
        for edge in &drawn {
            // The view's own pens of edges and bodies (mitcad#1546), their
            // colors and the lines left out (mitcad#5933).
            let look = view.pens.look(edge);
            if !look.shown {
                continue;
            }
            let pen = look.pen;
            let items = if !view.edges && model_stroke(edge.kind) {
                &mut kept
            } else if let Some(color) = look.color {
                let k = match colored.iter().position(|c| c.color == Some(color)) {
                    Some(k) => k,
                    None => {
                        let mut c = Group::new(COLORED_LINES);
                        c.id = Some(view.id.clone());
                        c.color = Some(color);
                        colored.push(c);
                        colored.len() - 1
                    }
                };
                &mut colored[k].items
            } else {
                &mut g.items
            };
            items.push(match &edge.curve {
                ViewCurve::Line(p, q) => Item::Line {
                    pen,
                    a: place.at(*p),
                    b: place.at(*q),
                },
                ViewCurve::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => Item::Arc {
                    pen,
                    center: place.at(*center),
                    radius: radius * place.scale,
                    start: *start,
                    end: *end,
                },
                // A B-spline drawn as its polyline (mitcad#853).
                ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
                    Item::Polyline {
                        pen,
                        points: points.iter().map(|p| place.at(*p)).collect(),
                        closed: false,
                    }
                }
            });
        }
        if !kept.is_empty() {
            kept_strokes.push(KeptStrokes {
                group: view.id.clone(),
                at: kept_at,
                items: kept,
            });
        }
        // A Flat Pattern's bend notes (mitcad#2280), but in a band a break
        // takes out.
        for note in &view.notes {
            if place
                .breaks
                .iter()
                .any(|b| note.at[b.axis] > b.from && note.at[b.axis] < b.to)
            {
                continue;
            }
            let (at, angle) = bend_note_place(place.at(note.at), note.angle);
            g.text(at, BEND_NOTE_TEXT, angle, Anchor::Middle, note.text.clone());
        }
        if !view.bounds.is_empty() {
            break_lines(&mut g, view);
        }
        groups.push(g);
        groups.extend(colored);
        if view.bounds.is_empty() {
            continue;
        }
        let lo = place.at(view.bounds.min);
        let hi = place.at(view.bounds.max);
        // Moved where it was dragged (mitcad#1909).
        if let Some(label) = view.label_group() {
            groups.push(label);
        }
        // Overall dimensions of the orthographic views.
        if annotations.dimensions && view.role == ViewRole::Orthographic {
            groups.push(linear_dimension(
                lo,
                [hi[0], lo[1]],
                [1.0, 0.0],
                -DIMENSION_OFFSET,
                &plain_words(&units.length(view.bounds.width())),
                units.standard,
                EXTENSION_GAP,
            ));
            groups.push(linear_dimension(
                lo,
                [lo[0], hi[1]],
                [0.0, 1.0],
                DIMENSION_OFFSET,
                &plain_words(&units.length(view.bounds.height())),
                units.standard,
                EXTENSION_GAP,
            ));
            dimensions += 2;
        }
    }

    // The sections' cutting planes and the details' circles.
    for mark in &content.sections {
        if let Some(g) = section_line(views, mark) {
            groups.push(g);
        }
    }
    for mark in &content.details {
        if let Some(view) = views.get(mark.on) {
            groups.push(detail_circle(view, mark));
        }
    }
    // The auxiliary views' viewing arrows (mitcad#5184).
    for mark in &content.arrows {
        if let Some(g) = view_arrow(views, mark) {
            groups.push(g);
        }
    }
    // The annotations placed on the views and the sheet.
    for g in &content.annotations {
        if g.class == "dimension" {
            dimensions += 1;
        }
        groups.push(g.clone());
    }

    // The callouts above their views, stacked, each shoulder pointing away
    // from the view's middle.
    let mut stacked: BTreeMap<usize, f64> = BTreeMap::new();
    for callout in &plan.callouts {
        let view = &views[callout.view];
        let place = &view.map;
        let lo = place.at(view.bounds.min);
        let hi = place.at(view.bounds.max);
        let middle = place.at(view.bounds.center());
        let rise = stacked.entry(callout.view).or_insert(4.0);
        let center = place.at(callout.at);
        let knee_y = hi[1] + *rise;
        let width = callout
            .lines
            .iter()
            .map(|l| text_width(l, CALLOUT_TEXT))
            .fold(0.0, f64::max)
            + 2.0;
        let knee_x = |side: f64| {
            (center[0] + side * (0.25 * (knee_y - center[1])).max(3.0))
                .clamp(lo[0] - 4.0, hi[0] + 4.0)
        };
        // Away from the view's middle, unless the text would leave the frame.
        let mut side = if center[0] >= middle[0] { 1.0 } else { -1.0 };
        if (side < 0.0 && knee_x(side) - width < frame_min[0] + 2.0)
            || (side > 0.0 && knee_x(side) + width > frame_max[0] - 2.0)
        {
            side = -side;
        }
        let knee = [knee_x(side), knee_y];
        *rise += callout_height(callout.lines.len()) + 2.0;
        groups.push(leader(
            center,
            callout.radius * place.scale,
            knee,
            side,
            &callout.lines,
        ));
        dimensions += 1;
    }

    // The holes' tags, below right of each, and the origin of the table's
    // X and Y: the view's lower left corner.
    for (index, holes) in &plan.tagged {
        let view = &views[*index];
        let place = &view.map;
        if !annotations.hole_table {
            continue;
        }
        for h in holes {
            let at = place.at(h.at);
            let r = h.input.hole.diameter / 2.0 * place.scale;
            let mut tag = Group::new("hole-tag");
            tag.id = Some(h.tag.clone());
            tag.text(
                [
                    at[0] + r * FRAC_1_SQRT_2 + 0.5,
                    at[1] - r * FRAC_1_SQRT_2 - 0.5 - SMALL_TEXT,
                ],
                SMALL_TEXT,
                0.0,
                Anchor::Start,
                h.tag.clone(),
            );
            groups.push(tag);
        }
        let corner = place.at(view.bounds.min);
        let mut datum = Group::new("hole-datum");
        datum.items.push(Item::Arc {
            pen: Pen::Thin,
            center: corner,
            radius: 1.2,
            start: 0.0,
            end: TAU,
        });
        datum.line(
            Pen::Thin,
            add2(corner, [-2.0, 0.0]),
            add2(corner, [2.0, 0.0]),
        );
        datum.line(
            Pen::Thin,
            add2(corner, [0.0, -2.0]),
            add2(corner, [0.0, 2.0]),
        );
        groups.push(datum);
    }

    // Sketch dimensions in the views that look along their sketches.
    if annotations.sketch_dimensions {
        for (i, dim) in content.sketch_dimensions.iter().enumerate() {
            let normal = match dim {
                SketchDimension::Linear { normal, .. } | SketchDimension::Radial { normal, .. } => {
                    *normal
                }
            };
            let target = views.iter().find(|v| {
                v.role == ViewRole::Orthographic
                    && dot(v.spec.toward_eye, normal).abs() > 1.0 - 1e-9
            });
            let Some(view) = target else {
                continue;
            };
            let words = match content.sketch_words.get(&i) {
                Some(words) => words.clone(),
                None => plain_words(&sketch_text(dim, units)),
            };
            if let Some(g) = sketch_dimension_words(
                dim,
                &view.spec,
                &view.map,
                &words,
                units.standard,
                EXTENSION_GAP,
            ) {
                groups.push(g);
                dimensions += 1;
            }
        }
    }

    // The hole table, top right.
    let mut hole_rows = 0;
    if shown_rows > 0 {
        let table_width = plan.table_width;
        let columns = plan.columns;
        let x0 = frame_max[0] - 4.0 - table_width;
        let mut y = room_top - 4.0;
        let mut table = Group::new("hole-table");
        table.text(
            [x0, y - 3.0],
            SMALL_TEXT,
            0.0,
            Anchor::Start,
            format!("HOLES ({})", units.symbol),
        );
        y -= 5.0;
        let bottom = y - ROW_HEIGHT * (shown_rows + 1) as f64;
        table.rect(Pen::Thin, [x0, bottom], [x0 + table_width, y]);
        let mut x = x0;
        for (i, w) in columns.iter().enumerate() {
            if i > 0 {
                table.line(Pen::Thin, [x, bottom], [x, y]);
            }
            table.text(
                [x + 1.5, y - ROW_HEIGHT + 1.5],
                SMALL_TEXT,
                0.0,
                Anchor::Start,
                plan.header[i].clone(),
            );
            x += w;
        }
        groups.push(table);
        for row in plan.table_rows.iter().take(shown_rows) {
            y -= ROW_HEIGHT;
            let mut g = Group::new("hole-row");
            g.id = Some(row[0].clone());
            g.line(Pen::Thin, [x0, y], [x0 + table_width, y]);
            let mut x = x0;
            for (i, w) in columns.iter().enumerate() {
                g.text(
                    [x + 1.5, y - ROW_HEIGHT + 1.5],
                    SMALL_TEXT,
                    0.0,
                    Anchor::Start,
                    row[i].clone(),
                );
                x += w;
            }
            groups.push(g);
            hole_rows += 1;
        }
        let mut note = Group::new("hole-table");
        for (i, line) in TABLE_NOTE.iter().enumerate() {
            note.text(
                [x0, y - ROW_HEIGHT - 3.5 - i as f64 * SMALL_TEXT * 1.5],
                SMALL_TEXT,
                0.0,
                Anchor::Start,
                *line,
            );
        }
        groups.push(note);
    }

    // The frame and the title block: a template's, or the simple one.
    match &title.template {
        Some(filled) => groups.extend(super::template::draw(filled, setup.size, width, height)),
        None => {
            let mut frame_group = Group::new("frame");
            frame_group.rect(Pen::Frame, frame_min, frame_max);
            groups.push(frame_group);
            let (title_min, title_max) = title_box(width, height);
            groups.push(title_block(
                setup,
                units,
                title,
                scale,
                title_min,
                title_max[0],
            ));
        }
    }

    Composed {
        sheet: Sheet {
            width,
            height,
            title: title.title.clone(),
            groups,
            widths: setup.widths,
        },
        scale,
        views: views.len(),
        dimensions,
        holes: hole_count,
        hole_rows,
        polygonal,
        warnings,
        kept_strokes,
    }
}

/// Whether an edge of a view is one of its projected model strokes
/// (mitcad#4621: what a shaded view without Edges leaves off its sheet):
/// sharp edges, outlines, tangent edges and thread roots, seen or hidden;
/// not what the drawing adds over the view (a local section's boundary,
/// an explode's trail lines, a Flat Pattern's bend lines).
pub fn model_stroke(kind: ViewEdgeKind) -> bool {
    match kind {
        ViewEdgeKind::Sharp
        | ViewEdgeKind::Smooth
        | ViewEdgeKind::Outline
        | ViewEdgeKind::ThreadRoot => true,
        ViewEdgeKind::Trail
        | ViewEdgeKind::TrailArrow
        | ViewEdgeKind::Bend { .. }
        | ViewEdgeKind::LocalBoundary => false,
    }
}

/// The break lines of a view: a thin line with a zigzag across the view
/// at each side of each break, in the view's group.
fn break_lines(group: &mut Group, view: &PlacedView) {
    let place = &view.map;
    let b = view.sheet_box();
    for band in &place.breaks {
        let k = band.axis;
        let across = 1 - k;
        if band.from > view.bounds.max[k] || band.to < view.bounds.min[k] {
            continue;
        }
        // The two sides of the gap on the sheet.
        let mut at = [0.0; 2];
        at[across] = view.bounds.min[across];
        at[k] = band.from;
        let near = place.at(at)[k];
        let far = near + band.gap;
        for side in [near, far] {
            let (low, high) = (b.min[across] - BREAK_BEYOND, b.max[across] + BREAK_BEYOND);
            let middle = (low + high) / 2.0;
            let zig = 1.5;
            let along = [
                (low, 0.0),
                (middle - zig, 0.0),
                (middle - zig / 2.0, zig),
                (middle + zig / 2.0, -zig),
                (middle + zig, 0.0),
                (high, 0.0),
            ];
            let points = along
                .iter()
                .map(|(t, off)| {
                    let mut p = [0.0; 2];
                    p[k] = side + off;
                    p[across] = *t;
                    p
                })
                .collect();
            group.items.push(Item::Polyline {
                pen: Pen::Thin,
                points,
                closed: false,
            });
        }
    }
}

/// A section's cutting plane as a chain line across a view that sees it
/// edge on, thick at its ends and where it turns (mitcad#3954), with arrows
/// in the direction of sight and the section's letter; None when the view
/// does not see it edge on.
fn section_line(views: &[PlacedView], mark: &SectionMark) -> Option<Group> {
    let line = mark_line(views, mark)?;
    let points = &line.points;
    let n = points.len();
    let mut g = Group::new("section-line");
    for w in points.windows(2) {
        g.line(Pen::Chain, w[0], w[1]);
    }
    g.line(
        Pen::Thick,
        points[0],
        sub2(points[0], mul2(line.outward[0], 5.0)),
    );
    g.line(
        Pen::Thick,
        points[n - 1],
        sub2(points[n - 1], mul2(line.outward[1], 5.0)),
    );
    // Each corner of a line of more than one leg thick a little along both
    // legs (ISO 128-44: thick where the cutting plane changes direction).
    for k in 1..n - 1 {
        let c = points[k];
        let back = unit2(sub2(points[k - 1], c));
        let on = unit2(sub2(points[k + 1], c));
        g.line(Pen::Thick, add2(c, mul2(back, BEND_MARK)), c);
        g.line(Pen::Thick, c, add2(c, mul2(on, BEND_MARK)));
    }
    // Each letter behind its own arrow, moved by hand on its own
    // (mitcad#3466).
    let letters = section_letters_at(&line, mark);
    for ((end, sight), at) in [points[0], points[n - 1]]
        .into_iter()
        .zip(line.sight)
        .zip(letters)
    {
        let start = sub2(end, mul2(sight, 8.0));
        g.line(Pen::Thin, start, sub2(end, mul2(sight, 0.5)));
        arrow(&mut g, sub2(end, mul2(sight, 0.5)), sight);
        g.text(
            at,
            mark.letter_height,
            0.0,
            Anchor::Middle,
            mark.letter.clone(),
        );
        letter_reference(
            &mut g,
            mark.reference.as_deref(),
            at,
            mark.letter_height,
            sight,
        );
    }
    Some(g)
}

/// How far the thick part of a section line runs along each leg from a
/// corner where it turns, sheet mm (mitcad#3954).
const BEND_MARK: f64 = 3.0;

/// How far a section line runs on past the cut to its arrow by default,
/// sheet mm (mitcad#3954: each arrow moved from there on its own).
pub const ARROW_REACH: f64 = super::def::ARROW_REACH;

/// Where a section's two letters stand on the sheet (mitcad#3466): each
/// text's anchor (the middle of its baseline), behind its own arrow and
/// moved by its offset, the line's start's first; None when no view sees
/// its plane edge on.
pub fn section_letters(views: &[PlacedView], mark: &SectionMark) -> Option<[P2; 2]> {
    let line = mark_line(views, mark)?;
    Some(section_letters_at(&line, mark))
}

/// The middle of a section's line as it is drawn on its parent, halfway
/// along it from arrow to arrow (mitcad#6959: the zone its label names);
/// None when no view sees its plane edge on.
pub fn section_middle(views: &[PlacedView], mark: &SectionMark) -> Option<P2> {
    let points = mark_line(views, mark)?.points;
    let mut left = points
        .windows(2)
        .map(|w| len2(sub2(w[1], w[0])))
        .sum::<f64>()
        / 2.0;
    for w in points.windows(2) {
        let leg = sub2(w[1], w[0]);
        let length = len2(leg);
        if left <= length {
            return Some(add2(w[0], mul2(unit2(leg), left)));
        }
        left -= length;
    }
    points.last().copied()
}

/// The box of a section's letter `height` high on the sheet whose anchor
/// is `at` (mitcad#3466, mitcad#4360): its lower left and upper right
/// corners.
pub fn section_letter_box(letter: &str, at: P2, height: f64) -> [P2; 2] {
    let half = text_width(letter, height) / 2.0;
    [[at[0] - half, at[1]], [at[0] + half, at[1] + height]]
}

fn section_letters_at(line: &MarkLine, mark: &SectionMark) -> [P2; 2] {
    let n = line.points.len();
    // A letter taller or shorter than the default stands as much further
    // from or nearer to its arrow as half its height grows, and its
    // baseline as far under its place in proportion (mitcad#4360): the
    // default height as always.
    let grown = (mark.letter_height - SECTION_LETTER) / 2.0;
    let drop = mark.letter_height * DIMENSION_TEXT / (2.0 * SECTION_LETTER);
    let place = |end: P2, sight: P2, offset: P2| {
        let start = sub2(end, mul2(sight, 8.0));
        let label = sub2(start, mul2(sight, mark.letter_gap + grown));
        add2([label[0], label[1] - drop], offset)
    };
    [
        place(line.points[0], line.sight[0], mark.letter_offsets[0]),
        place(line.points[n - 1], line.sight[1], mark.letter_offsets[1]),
    ]
}

/// What a drag edits of a section's mark on the sheet (mitcad#3954): the
/// corners of its cut (a straight line's two ends as it was drawn), and
/// each end of the line where its arrow stands with its direction outward
/// along its end leg, the line's start's first.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionHandles {
    pub corners: Vec<P2>,
    pub ends: [P2; 2],
    pub outward: [P2; 2],
    /// Where the section's depth ends (mitcad#6983), a line behind each
    /// cutting leg; empty without a depth. For the selection's handles
    /// only: never drawn on the sheet, printed or exported.
    pub depth_lines: Vec<DepthLine>,
}

/// The line on the parent where a section's depth ends behind one of its
/// cutting legs (mitcad#6983), parallel to the leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthLine {
    /// The leg's index among the section's cutting legs (0 for a straight
    /// line).
    pub leg: usize,
    /// Its two ends on the sheet.
    pub line: [P2; 2],
    /// The way behind the leg on the sheet, a unit vector: the depth grows
    /// that way.
    pub behind: P2,
}

/// A section mark's handles on the sheet (mitcad#3954); None when no view
/// sees its plane edge on.
pub fn section_handles(views: &[PlacedView], mark: &SectionMark) -> Option<SectionHandles> {
    let line = mark_line(views, mark)?;
    let view = views.get(mark.on)?;
    let corners = if !mark.corners.is_empty() {
        mark.corners
            .iter()
            .map(|c| view.map.at(view.spec.project(*c)))
            .collect()
    } else if let Some([t0, t1]) = mark.line {
        let along3 = cross(mark.plane.normal, view.spec.toward_eye);
        let along = unit2([
            dot(along3, view.spec.x_axis),
            dot(along3, view.spec.y_axis()),
        ]);
        let through = view.spec.project(mark.plane.origin);
        vec![
            view.map.at(add2(through, mul2(along, t0))),
            view.map.at(add2(through, mul2(along, t1))),
        ]
    } else {
        Vec::new()
    };
    let n = line.points.len();
    Some(SectionHandles {
        corners,
        ends: [line.points[0], line.points[n - 1]],
        outward: line.outward,
        depth_lines: depth_lines(view, mark),
    })
}

/// The lines where a section's depth ends on the view its line is drawn on
/// (mitcad#6983), one behind each cutting leg: as long as the leg's stretch,
/// across the view's box where it is open, and between an angled section's
/// bends' planes (none for a leg whose stretch closes before the depth).
fn depth_lines(view: &PlacedView, mark: &SectionMark) -> Vec<DepthLine> {
    let Some(depth) = mark.depth else {
        return Vec::new();
    };
    // A leg in the view's plane: a point of its plane, its direction, the
    // way behind it, and its stretch along it.
    struct Leg {
        at: P2,
        along: P2,
        behind: P2,
        from: f64,
        to: f64,
    }
    let spec = &view.spec;
    let flat = |v: Vec3| [dot(v, spec.x_axis), dot(v, spec.y_axis())];
    let normal = mark.plane.normal;
    let behind = |normal: Vec3| flat(normal.map(|v| -v));
    let origin = spec.project(mark.plane.origin);
    let mut legs: Vec<Leg> = match &mark.path {
        None => {
            let [from, to] = mark.span.unwrap_or([f64::NEG_INFINITY, f64::INFINITY]);
            vec![Leg {
                at: origin,
                along: unit2(flat(cross(normal, spec.toward_eye))),
                behind: behind(normal),
                from,
                to,
            }]
        }
        Some(CutPath::Offset { along, legs }) => legs
            .iter()
            .map(|leg| Leg {
                at: sub2(origin, mul2(behind(normal), leg.depth)),
                along: flat(*along),
                behind: behind(normal),
                from: leg.from,
                to: leg.to,
            })
            .collect(),
        Some(CutPath::Aligned(cut)) => cut
            .legs
            .iter()
            .map(|leg| Leg {
                at: spec.project(leg.start),
                along: flat(leg.along),
                behind: behind(leg.normal),
                from: leg.from,
                to: leg.to,
            })
            .collect(),
    };
    // At an angled section's bends the lines meet on the planes between the
    // legs, longer or shorter than the legs themselves.
    if matches!(mark.path, Some(CutPath::Aligned(_))) {
        for k in 1..legs.len() {
            let between = add2(legs[k - 1].along, legs[k].along);
            let shift = |leg: &Leg| {
                depth * dot2(leg.behind, between) / dot2(leg.along, between).max(f64::EPSILON)
            };
            let (before, after) = (shift(&legs[k - 1]), shift(&legs[k]));
            legs[k - 1].to -= before;
            legs[k].from -= after;
        }
    }
    let b = view.bounds;
    let corners = [b.min, [b.max[0], b.min[1]], b.max, [b.min[0], b.max[1]]];
    legs.iter()
        .enumerate()
        .filter_map(|(k, leg)| {
            let reach = corners.map(|c| dot2(sub2(c, leg.at), leg.along));
            let from = if leg.from.is_finite() {
                leg.from
            } else {
                reach.into_iter().fold(leg.to, f64::min)
            };
            let to = if leg.to.is_finite() {
                leg.to
            } else {
                reach.into_iter().fold(from, f64::max)
            };
            let at = add2(leg.at, mul2(leg.behind, depth));
            let end = |t: f64| view.map.at(add2(at, mul2(leg.along, t)));
            (to > from).then(|| DepthLine {
                leg: k,
                line: [end(from), end(to)],
                behind: leg.behind,
            })
        })
        .collect()
}

/// A section line as it is drawn on the sheet: its points from its start
/// (where its first arrow stands, past the cut) through its corners to its
/// end, each end's direction outward along its leg and each end's
/// direction of sight, the start's first.
struct MarkLine {
    points: Vec<P2>,
    outward: [P2; 2],
    sight: [P2; 2],
}

/// A section's line on the sheet; None when the view it is on does not see
/// its plane edge on.
fn mark_line(views: &[PlacedView], mark: &SectionMark) -> Option<MarkLine> {
    let view = views.get(mark.on)?;
    let section = &mark.plane;
    if dot(view.spec.toward_eye, section.normal).abs() >= 1e-9 || view.bounds.is_empty() {
        return None;
    }
    let place = &view.map;
    let bounds = view.bounds;
    let corners = [
        bounds.min,
        [bounds.max[0], bounds.min[1]],
        bounds.max,
        [bounds.min[0], bounds.max[1]],
    ];
    // The direction of sight: against the normal, at the end of an angled
    // section's second leg against its own (mitcad#3954).
    let sight_of = |normal: Vec3| {
        let s = normal.map(|v| -v);
        unit2([dot(s, view.spec.x_axis), dot(s, view.spec.y_axis())])
    };
    let sight = sight_of(section.normal);
    let end_sight = mark.end_normal.map_or(sight, sight_of);
    // A line of more than one leg (mitcad#3954): through its corners, its
    // end legs run on across the view unless it is limited to its line.
    if mark.corners.len() >= 2 {
        let mut points: Vec<P2> = mark.corners.iter().map(|c| view.spec.project(*c)).collect();
        let n = points.len();
        if mark.span.is_none() {
            let reach = |from: P2, d: P2| {
                corners
                    .iter()
                    .map(|c| dot2(sub2(*c, from), d))
                    .fold(0.0, f64::max)
            };
            let d0 = unit2(sub2(points[0], points[1]));
            points[0] = add2(points[0], mul2(d0, reach(points[0], d0)));
            let d1 = unit2(sub2(points[n - 1], points[n - 2]));
            points[n - 1] = add2(points[n - 1], mul2(d1, reach(points[n - 1], d1)));
        }
        let mut sheet: Vec<P2> = points.iter().map(|p| place.at(*p)).collect();
        let out0 = unit2(sub2(sheet[0], sheet[1]));
        let out1 = unit2(sub2(sheet[n - 1], sheet[n - 2]));
        sheet[0] = add2(sheet[0], mul2(out0, ARROW_REACH + mark.arrow_offsets[0]));
        sheet[n - 1] = add2(
            sheet[n - 1],
            mul2(out1, ARROW_REACH + mark.arrow_offsets[1]),
        );
        return Some(MarkLine {
            points: sheet,
            outward: [out0, out1],
            sight: [sight, end_sight],
        });
    }
    let along3 = cross(section.normal, view.spec.toward_eye);
    let along = unit2([
        dot(along3, view.spec.x_axis),
        dot(along3, view.spec.y_axis()),
    ]);
    let through = view.spec.project(section.origin);
    let (t0, t1) = match mark.span {
        Some([t0, t1]) => (t0, t1),
        None => {
            // The line's run across the view's box.
            let ts: Vec<f64> = corners
                .iter()
                .map(|c| dot2(sub2(*c, through), along))
                .collect();
            (
                ts.iter().copied().fold(f64::INFINITY, f64::min),
                ts.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        }
    };
    let a = place.at(add2(through, mul2(along, t0)));
    let b = place.at(add2(through, mul2(along, t1)));
    // Each arrow where it was moved along the line (mitcad#3954).
    let a = sub2(a, mul2(along, ARROW_REACH + mark.arrow_offsets[0]));
    let b = add2(b, mul2(along, ARROW_REACH + mark.arrow_offsets[1]));
    Some(MarkLine {
        points: vec![a, b],
        outward: [mul2(along, -1.0), along],
        sight: [sight, sight],
    })
}

/// A detail's circle on its parent, thin, with its letter beside it.
pub fn detail_circle(view: &PlacedView, mark: &DetailMark) -> Group {
    let mut g = Group::new("detail-circle");
    let center = view.map.at(mark.center);
    let radius = mark.radius * view.map.scale;
    g.items.push(Item::Arc {
        pen: Pen::Thin,
        center,
        radius,
        start: 0.0,
        end: TAU,
    });
    let at = detail_letter_at(view, mark);
    g.text(
        at,
        mark.letter_height,
        0.0,
        Anchor::Start,
        mark.letter.clone(),
    );
    // The sheet the detail is on, after its letter (mitcad#6961).
    if let Some(reference) = &mark.reference {
        let small = reference_height(mark.letter_height);
        let x = at[0] + text_width(&mark.letter, mark.letter_height) + 0.6 * small;
        g.text([x, at[1]], small, 0.0, Anchor::Start, reference.clone());
    }
    g
}

/// Where a detail's letter stands on the sheet (mitcad#4635): its text's
/// anchor (the start of its baseline), up and right of its circle and
/// moved by its `letter_offset`.
pub fn detail_letter_at(view: &PlacedView, mark: &DetailMark) -> P2 {
    let center = view.map.at(mark.center);
    let radius = mark.radius * view.map.scale;
    add2(
        add2(center, mul2([FRAC_1_SQRT_2, FRAC_1_SQRT_2], radius + 2.0)),
        mark.letter_offset,
    )
}

/// The box of a detail's letter `height` high on the sheet whose anchor
/// is `at` (mitcad#4635): its lower left and upper right corners, the
/// text starting at its anchor.
pub fn detail_letter_box(letter: &str, at: P2, height: f64) -> [P2; 2] {
    [at, [at[0] + text_width(letter, height), at[1] + height]]
}

/// A sketch dimension's value as File › Export Drawing writes it.
pub(crate) fn sketch_text(dim: &SketchDimension, units: Units) -> String {
    match dim {
        SketchDimension::Linear {
            diameter: false,
            value,
            ..
        } => units.length(value.abs()),
        SketchDimension::Linear { value, .. }
        | SketchDimension::Radial {
            diameter: true,
            value,
            ..
        } => format!("Ø{}", units.length(*value)),
        SketchDimension::Radial { value, .. } => format!("R{}", units.length(*value)),
    }
}

/// A dimension of a sketch in a view that looks along its normal, its
/// value written `text` to `standard` (mitcad#2047), its extension lines
/// `gap` off its points (mitcad#4359: the drawing's Extension Line Gap).
#[doc(hidden)]
pub fn sketch_dimension(
    dim: &SketchDimension,
    spec: &ViewSpec,
    place: &ViewMap,
    text: &str,
    standard: Standard,
    gap: f64,
) -> Option<Group> {
    sketch_dimension_words(dim, spec, place, &plain_words(text), standard, gap)
}

/// [`sketch_dimension`] with its value's words, a tolerance's deviations
/// among them (mitcad#8219).
#[doc(hidden)]
pub fn sketch_dimension_words(
    dim: &SketchDimension,
    spec: &ViewSpec,
    place: &ViewMap,
    words: &ValueText,
    standard: Standard,
    gap: f64,
) -> Option<Group> {
    let to_sheet = |p: Vec3| place.at(spec.project(p));
    match dim {
        SketchDimension::Linear {
            a,
            b,
            along,
            text: at,
            ..
        } => {
            let pa = to_sheet(*a);
            let pb = to_sheet(*b);
            let direction = match along {
                Some(v) => [dot(*v, spec.x_axis), dot(*v, spec.y_axis())],
                None => sub2(pb, pa),
            };
            if len2(direction) < 1e-9 {
                return None;
            }
            let d = unit2(direction);
            let n = perp(d);
            // The dimension line through the text, or 8 mm off.
            let mut offset = match at {
                Some(t) => dot2(sub2(to_sheet(*t), pa), n),
                None => 8.0,
            };
            if offset.abs() < 6.0 {
                offset = if offset < 0.0 { -6.0 } else { 6.0 };
            }
            let mut g = linear_dimension(pa, pb, d, offset, words, standard, gap);
            g.class = "sketch-dimension";
            Some(g)
        }
        SketchDimension::Radial {
            center,
            radius,
            text: at,
            ..
        } => {
            let c = to_sheet(*center);
            let r = radius * place.scale;
            let direction = match at {
                Some(t) => unit2(sub2(to_sheet(*t), c)),
                None => [FRAC_1_SQRT_2, FRAC_1_SQRT_2],
            };
            let on = add2(c, mul2(direction, r));
            let end = add2(on, mul2(direction, 8.0));
            let mut g = Group::new("sketch-dimension");
            g.line(Pen::Thin, on, end);
            arrow(&mut g, on, mul2(direction, -1.0));
            let anchor = if direction[0] >= 0.0 {
                Anchor::Start
            } else {
                Anchor::End
            };
            let shift = if direction[0] >= 0.0 { 1.0 } else { -1.0 };
            write_words(
                &mut g,
                [end[0] + shift, end[1] - DIMENSION_TEXT / 2.0],
                0.0,
                anchor,
                words,
            );
            Some(g)
        }
    }
}

/// A text fitted into a cell's width: smaller down to 2 mm, then cut.
pub(crate) fn fitted(text: &str, height: f64, width: f64) -> (String, f64) {
    fitted_in(text, height, width, super::sheet::TextFace::default())
}

/// [`fitted`] measured in a face (mitcad#5430: a bold value is wider).
pub(crate) fn fitted_in(
    text: &str,
    height: f64,
    width: f64,
    face: super::sheet::TextFace,
) -> (String, f64) {
    let measure = |t: &str, h: f64| super::sheet::text_width_in(t, h, face);
    let w = measure(text, height);
    if w <= width {
        return (text.to_owned(), height);
    }
    let smaller = height * width / w;
    if smaller >= 2.0 {
        return (text.to_owned(), smaller);
    }
    let mut cut: String = text.to_owned();
    while !cut.is_empty() && measure(&format!("{cut}..."), 2.0) > width {
        cut.pop();
    }
    (format!("{cut}..."), 2.0)
}

/// ISO 7200's title block: the title, the drawing number (or the bodies),
/// the scale, the units, the date, the sheet, the projection method and
/// who drew it (or where it was made).
fn title_block(
    setup: &SheetSetup,
    units: Units,
    title: &TitleInfo,
    scale: f64,
    min: P2,
    right: f64,
) -> Group {
    let mut g = Group::new("title-block");
    let x0 = min[0];
    let y0 = min[1];
    let w = right - x0;
    let top = y0 + TITLE_HEIGHT;
    g.rect(Pen::Frame, [x0, y0], [right, top]);
    let split = x0 + w * 2.0 / 3.0;
    let row1 = top - 12.0;
    let row2 = row1 - 10.0;
    g.line(Pen::Thin, [x0, row1], [right, row1]);
    g.line(Pen::Thin, [x0, row2], [right, row2]);
    g.line(Pen::Thin, [split, row2], [split, top]);
    let third = [x0 + w * 0.28, x0 + w * 0.5, x0 + w * 0.78];
    for x in third {
        g.line(Pen::Thin, [x, y0], [x, row2]);
    }
    let mut cell =
        |label: &str, value: &str, from: f64, to: f64, bottom: f64, cell_top: f64, size: f64| {
            g.text(
                [from + 1.5, cell_top - 1.5 - LABEL_TEXT],
                LABEL_TEXT,
                0.0,
                Anchor::Start,
                label,
            );
            let (text, h) = fitted(value, size, to - from - 3.0);
            g.text([from + 1.5, bottom + 2.0], h, 0.0, Anchor::Start, text);
        };
    cell("TITLE", &title.title, x0, split, row1, top, 5.0);
    // With the drawing's decimal separator (mitcad#4118).
    // An architectural scale as it was chosen (mitcad#5022).
    let scale = title
        .scale_text
        .clone()
        .unwrap_or_else(|| units.separator.write(&scale_text(scale)));
    cell("SCALE", &scale, split, right, row1, top, 5.0);
    let (label, value) = match &title.number {
        Some(number) => ("DRAWING NO.", number.clone()),
        None => ("BODY", title.bodies.join(", ")),
    };
    cell(label, &value, x0, split, row2, row1, DIMENSION_TEXT);
    cell(
        "UNITS",
        units.symbol,
        split,
        right,
        row2,
        row1,
        DIMENSION_TEXT,
    );
    cell("DATE", &title.date, x0, third[0], y0, row2, DIMENSION_TEXT);
    let sheet = match &title.page {
        Some(page) => format!("{} {page}", setup.size.name()),
        None => setup.size.name(),
    };
    cell(
        "SHEET",
        &sheet,
        third[0],
        third[1],
        y0,
        row2,
        DIMENSION_TEXT,
    );
    let method = match setup.projection {
        Projection::ThirdAngle => "THIRD ANGLE",
        Projection::FirstAngle => "FIRST ANGLE",
    };
    cell(
        &format!("PROJECTION: {method}"),
        "",
        third[1],
        third[2],
        y0,
        row2,
        DIMENSION_TEXT,
    );
    let (label, value) = match &title.author {
        Some(author) => ("DRAWN BY", author.as_str()),
        None => ("MADE WITH", "MitCad"),
    };
    cell(label, value, third[2], right, y0, row2, DIMENSION_TEXT);
    projection_symbol(&mut g, setup.projection, [third[1], y0 + 3.5]);
    g
}

/// The symbol of the projection method (ISO 5456-2, drawn as ISO 128-3
/// Figures 5 and 7): a truncated cone's side view, its small end on the
/// left, and its end view, two concentric circles. First angle puts the
/// end view right of the side view (the cone's small end away from it),
/// third angle left of it (the small end towards it). The outlines are
/// wide lines, the title block's own (its frame pen, so that they stay off
/// the views' layer in a DXF file); the cone's axis and the end view's two
/// center lines are narrow chain lines reaching a little past them. `at` is the symbol's
/// reference on its axis: the outlines run from 3 mm to 17 mm right of it
/// and the center lines from 2 mm to 18 mm.
pub(crate) fn projection_symbol(g: &mut Group, projection: Projection, at: P2) {
    // The cone's large and small radius, its length, and how far a center
    // line reaches past the outline it crosses.
    const R_BIG: f64 = 2.2;
    const R_SMALL: f64 = 1.2;
    const LENGTH: f64 = 6.0;
    const OVER: f64 = 1.0;
    // The title block's wide line: `Pen::Thick` is the views' visible
    // edges (the DXF layer `VISIBLE`, mitcad#2120).
    const OUTLINE: Pen = Pen::Frame;
    let cy = at[1];
    // The left end of the cone's side view and the center of its end view.
    let (cone_x, circles_x) = match projection {
        Projection::FirstAngle => (at[0] + 3.0, at[0] + 17.0 - R_BIG),
        Projection::ThirdAngle => (at[0] + 17.0 - LENGTH, at[0] + 3.0 + R_BIG),
    };
    g.items.push(Item::Polyline {
        pen: OUTLINE,
        points: vec![
            [cone_x, cy - R_SMALL],
            [cone_x + LENGTH, cy - R_BIG],
            [cone_x + LENGTH, cy + R_BIG],
            [cone_x, cy + R_SMALL],
        ],
        closed: true,
    });
    for r in [R_BIG, R_SMALL] {
        g.items.push(Item::Arc {
            pen: OUTLINE,
            center: [circles_x, cy],
            radius: r,
            start: 0.0,
            end: TAU,
        });
    }
    g.line(
        Pen::Chain,
        [cone_x - OVER, cy],
        [cone_x + LENGTH + OVER, cy],
    );
    let reach = R_BIG + OVER;
    g.line(Pen::Chain, [circles_x - reach, cy], [circles_x + reach, cy]);
    g.line(Pen::Chain, [circles_x, cy - reach], [circles_x, cy + reach]);
}

/// The axes of a section view of the plane.
pub fn section_spec(plane: &CutPlane, hidden: bool, smooth: bool, exact: bool) -> ViewSpec {
    let (toward_eye, x_axis) = super::section_axes(plane.normal);
    ViewSpec {
        toward_eye,
        x_axis,
        hidden,
        smooth,
        exact,
        quick: true,
        section: Some(*plane),
        deflection: 0.01,
        scale: None,
        uncut: Vec::new(),
        local: Vec::new(),
        section_path: None,
    }
}

/// The unit normal of a plane given by any normal.
pub fn cut_plane(origin: Vec3, normal: Vec3) -> Option<CutPlane> {
    unit(normal).map(|normal| CutPlane {
        origin,
        normal,
        bound: None,
        cross_section: false,
        depth: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hole(diameter: f64, through: bool, depth: f64) -> RoundHole {
        RoundHole {
            face: None,
            opening: [0.0, 0.0, 0.0],
            direction: [0.0, 0.0, -1.0],
            diameter,
            through,
            depth,
            counterbore: None,
            countersink: None,
        }
    }

    /// A Flat Pattern's bend lines are thin, up and down bends in two
    /// patterns; their notes say the direction, the angle without its sign
    /// and the inside radius, and read from the left or from below, just
    /// above their line (mitcad#2280).
    #[test]
    fn bend_lines_are_thin_and_their_notes_read_upright() {
        assert_eq!(edge_pen(true, ViewEdgeKind::Bend { up: true }), Pen::Chain);
        assert_eq!(
            edge_pen(true, ViewEdgeKind::Bend { up: false }),
            Pen::Phantom
        );
        assert_eq!(edge_pen(true, ViewEdgeKind::Sharp), Pen::Thick);
        assert_eq!(bend_note_text(true, -90.0, 3.0, Units::MM), "UP 90° R3");
        assert_eq!(
            bend_note_text(false, 45.5, 1.25, Units::MM),
            "DOWN 45.5° R1.25"
        );
        let inch = Units::by_symbol("in").expect("inches");
        assert_eq!(bend_note_text(false, 90.0, 25.4, inch), "DOWN 90° R1");
        let near = |a: P2, b: P2| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
        // Along x either way: read from the left, above the line.
        for angle in [0.0, PI] {
            let (at, a) = bend_note_place([10.0, 20.0], angle);
            assert!(a.abs() < 1e-9, "{a}");
            assert!(near(at, [10.0, 20.0 + BEND_NOTE_GAP]), "{at:?}");
        }
        // Upright either way: read upwards, left of the line.
        for angle in [PI / 2.0, -PI / 2.0] {
            let (at, a) = bend_note_place([10.0, 20.0], angle);
            assert!((a - PI / 2.0).abs() < 1e-9, "{a}");
            assert!(near(at, [10.0 - BEND_NOTE_GAP, 20.0]), "{at:?}");
        }
    }

    #[test]
    fn hole_callouts_in_words_and_in_symbols() {
        // mitcad#902: one engine for the drawing's words and the model's
        // symbols.
        let mut plain = HoleInput {
            hole: hole(6.6, true, 10.0),
            thread: None,
            thread_depth: None,
            size_words: None,
        };
        plain.hole.counterbore = Some((11.0, 6.8));
        assert_eq!(
            hole_callout(&plain, 4, None, Units::MM, CalloutStyle::Words),
            ["4x Ø6.6 THRU", "CBORE Ø11 DEPTH 6.8"]
        );
        assert_eq!(
            hole_callout(&plain, 4, None, Units::MM, CalloutStyle::Symbols),
            ["4x Ø6.6 THRU", "⌴ Ø11 ↧ 6.8"]
        );
        let mut sunk = HoleInput {
            hole: hole(5.0, false, 12.0),
            thread: None,
            thread_depth: None,
            size_words: None,
        };
        sunk.hole.countersink = Some((10.0, std::f64::consts::FRAC_PI_2));
        assert_eq!(
            hole_callout(&sunk, 1, None, Units::MM, CalloutStyle::Words),
            ["Ø5 12", "CSK Ø10 × 90°"]
        );
        assert_eq!(
            hole_callout(&sunk, 1, None, Units::MM, CalloutStyle::Symbols),
            ["Ø5 ↧ 12", "⌵ Ø10 × 90°"]
        );
        // A tapped hole by its thread; one whose thread ends first has the
        // drill's size and depth below.
        let tapped = HoleInput {
            hole: hole(5.0, false, 15.0),
            thread: Some("M6x1 - 6H".to_owned()),
            thread_depth: None,
            size_words: None,
        };
        assert_eq!(
            hole_callout(&tapped, 1, Some(15.0), Units::MM, CalloutStyle::Symbols),
            ["M6x1 - 6H ↧ 15"]
        );
        assert_eq!(
            hole_callout(&tapped, 2, Some(12.0), Units::MM, CalloutStyle::Symbols),
            ["2x M6x1 - 6H ↧ 12", "Ø5 ↧ 15"]
        );
        assert_eq!(
            hole_callout(&tapped, 1, None, Units::MM, CalloutStyle::Words),
            ["M6x1 - 6H 15"]
        );
    }

    #[test]
    fn projection_symbols_as_iso_128_3_draws_them() {
        // mitcad#2073: first angle has the cone left of the circles, third
        // angle right of them; the cone narrows to the left in both; wide
        // outlines and narrow chain center lines.
        const TOL: f64 = 1e-6;
        let at = [100.0, 50.0];
        for projection in [Projection::FirstAngle, Projection::ThirdAngle] {
            let mut g = Group::new("title-block");
            projection_symbol(&mut g, projection, at);
            let cones: Vec<(&Vec<P2>, Pen)> = g
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Polyline { pen, points, .. } => Some((points, *pen)),
                    _ => None,
                })
                .collect();
            assert_eq!(cones.len(), 1, "{projection:?}");
            let (cone, cone_pen) = cones[0];
            let circles: Vec<(P2, f64, Pen)> = g
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Arc {
                        pen,
                        center,
                        radius,
                        start,
                        end,
                    } => {
                        assert!((end - start - TAU).abs() < TOL, "a whole circle");
                        Some((*center, *radius, *pen))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(circles.len(), 2, "{projection:?}");
            let center = circles[0].0;
            assert!(
                (circles[1].0[0] - center[0]).abs() < TOL
                    && (circles[1].0[1] - center[1]).abs() < TOL,
                "concentric"
            );
            assert!((center[1] - at[1]).abs() < TOL, "on the axis");
            let min_x = cone.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let max_x = cone.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            match projection {
                Projection::FirstAngle => assert!(center[0] > max_x + TOL, "circles right"),
                Projection::ThirdAngle => assert!(center[0] < min_x - TOL, "circles left"),
            }
            // The cone's short side is its left side.
            let height = |x: f64| {
                let ys: Vec<f64> = cone
                    .iter()
                    .filter(|p| (p[0] - x).abs() < TOL)
                    .map(|p| p[1])
                    .collect();
                assert_eq!(ys.len(), 2, "two corners at x = {x}");
                (ys[0] - ys[1]).abs()
            };
            assert!(height(min_x) + TOL < height(max_x), "{projection:?}");
            // The end view's circles are the cone's ends.
            let mut radii: Vec<f64> = circles.iter().map(|c| c.1).collect();
            radii.sort_by(f64::total_cmp);
            assert!((2.0 * radii[0] - height(min_x)).abs() < TOL);
            assert!((2.0 * radii[1] - height(max_x)).abs() < TOL);
            // Center lines: the cone's axis and the end view's two.
            let chains: Vec<(P2, P2, Pen)> = g
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Line { pen, a, b } => Some((*a, *b, *pen)),
                    _ => None,
                })
                .collect();
            assert_eq!(chains.len(), 3, "{projection:?}");
            // The outlines on the title block's layer, not the views'
            // (mitcad#2120: a DXF's `VISIBLE` holds the views only).
            assert_ne!(cone_pen.layer(), Pen::Thick.layer());
            for (_, _, circle_pen) in &circles {
                assert_ne!(circle_pen.layer(), Pen::Thick.layer());
            }
            for (_, _, pen) in &chains {
                assert_eq!(*pen, Pen::Chain);
                assert!(cone_pen.width() > pen.width() + TOL);
                for (_, _, circle_pen) in &circles {
                    assert!(circle_pen.width() > pen.width() + TOL);
                }
            }
            let horizontal =
                |a: P2, b: P2| (a[1] - at[1]).abs() < TOL && (b[1] - at[1]).abs() < TOL;
            assert!(
                chains.iter().any(|(a, b, _)| horizontal(*a, *b)
                    && a[0].min(b[0]) < min_x - TOL
                    && a[0].max(b[0]) > max_x + TOL),
                "the cone's axis past both ends, {projection:?}"
            );
            let r = radii[1];
            assert!(
                chains.iter().any(|(a, b, _)| horizontal(*a, *b)
                    && a[0].min(b[0]) < center[0] - r - TOL
                    && a[0].max(b[0]) > center[0] + r + TOL),
                "the end view's horizontal center line, {projection:?}"
            );
            assert!(
                chains.iter().any(|(a, b, _)| (a[0] - center[0]).abs() < TOL
                    && (b[0] - center[0]).abs() < TOL
                    && a[1].min(b[1]) < center[1] - r - TOL
                    && a[1].max(b[1]) > center[1] + r + TOL),
                "the end view's vertical center line, {projection:?}"
            );
            // Its anchor and width as before: from `at` about 18 mm right,
            // no lower than the cell's bottom it sits 3.5 mm above.
            for (a, b, _) in &chains {
                for p in [a, b] {
                    assert!(p[0] > at[0] - TOL && p[0] < at[0] + 18.0 + TOL, "{p:?}");
                    assert!((p[1] - at[1]).abs() < 3.5, "{p:?}");
                }
            }
        }
    }
}
