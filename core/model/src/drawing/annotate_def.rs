// SPDX-License-Identifier: MIT
//! The annotations on a drawing's views as a design keeps them (mitcad#707,
//! phase 2; mitcad#729): their types, picks and settings, the text notes on
//! the sheet and the lines, arcs and texts drawn outside the model, with the
//! checks of what can be kept. They are part of a drawing's definition
//! ([`super::def`]); their layout on the sheet is the drawing crate's
//! (`mitcad-model-drawing`, its `annotate`), above the model (mitcad#777).

use std::f64::consts::TAU;

use mitcad_vec3::vec2::{norm as len2, sub as sub2};
use serde::{Deserialize, Serialize};

use super::P2;
use super::hatch_def::{HATCH_SPACING_MAX, HATCH_SPACING_MIN, HatchAngle};
use super::tables_def::TableSettings;
// Bold, Italic and Underline, and custom tables of the sheet (mitcad#5430).
pub use super::custom_table_def::CustomTable;
use super::notebook_page_def::PlacedPage;
pub use super::text_style::TextStyle;
use crate::document::{AnnotationFormat, GeometricTolerance, MeasureKind, Tolerance, datum_letter};
use crate::features::OccurrencePath;
use crate::ids::BodyUid;
use crate::topo::{EdgeName, FaceName};

// Edge break symbols (ISO 13715, mitcad#3793), with the annotations.
pub use super::edge_break_def::{EdgeBreak, EdgeDeviation, MAX_EDGE_BREAK};

/// The most circles a centre pattern marks (mitcad#729).
pub const MAX_PATTERN: usize = 256;
/// The largest letters a drawing takes, paper mm (mitcad#729).
pub const MAX_TEXT_HEIGHT: f64 = 100.0;
/// The letters' height of dimensions and annotations without their own,
/// paper mm.
#[doc(hidden)]
pub const DIMENSION_TEXT: f64 = 3.5;

/// What an annotation on a view is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationType {
    /// Between two picks, horizontal, vertical or aligned in the view.
    Linear,
    /// Between two straight edges seen in the view.
    Angle,
    /// Of a circle or a round face.
    Radius,
    Diameter,
    /// From an origin pick to another, along the view's x or y.
    Ordinate,
    /// Crossed centre lines of a circle seen end on; the centreline of a
    /// round face seen from the side.
    CenterMark,
    /// Through the centres of two circles, between two edges, or a round
    /// face's axis.
    Centerline,
    /// A leader note: text on an arrow to a pick.
    Note,
    /// A datum label (ISO 5459).
    Datum,
    /// A feature control frame (ISO 1101).
    Frame,
    /// A surface finish symbol (ISO 1302).
    Finish,
    /// The round holes the view sees end on, tagged and listed
    /// (mitcad#707 phase 3, [`super::tables_def`]).
    HoleTable,
    /// The components the view shows, numbered and listed.
    PartsList,
    /// A component's number in a parts list, in a circle on a leader to
    /// it.
    Balloon,
    /// Centre marks on the circles of a pattern, made in one step, with
    /// the circle or the line through their centres (mitcad#729).
    CenterPattern,
    /// Thin lines that run straight edges on beyond their ends: to where
    /// two of them meet (a corner rounded or chamfered away), or one by a
    /// length (mitcad#729).
    EdgeExtension,
    /// A leader note on a hole (mitcad#2054): its count, size, depth or
    /// thread and its counterbore or countersink as the model's hole
    /// callout writes them, worked out whenever the sheet is drawn, with
    /// the drawing's own texts before, after or in place of them
    /// (`format`).
    HoleCallout,
    /// A weld symbol (mitcad#2350): a reference line with its arrow to an
    /// edge, a corner or a joint, the arrow side's and the other side's
    /// symbols with their sizes, and a tail ([`WeldSymbol`]), drawn by the
    /// drawing's standard (ISO 2553 or AWS A2.4).
    Weld,
    /// The bends of the Flat Pattern a view shows, listed in the order
    /// they are made in with their numbers, directions, angles and radii
    /// (mitcad#3124).
    BendTable,
    /// An edge break symbol (ISO 13715, mitcad#3793): an arrow to an edge
    /// or a corner, its reference line with the symbol on it and the
    /// type and limits of the edge's undefined shape beside it
    /// ([`EdgeBreak`]).
    EdgeBreak,
}

impl AnnotationType {
    pub const ALL: [Self; 20] = [
        Self::Linear,
        Self::Angle,
        Self::Radius,
        Self::Diameter,
        Self::Ordinate,
        Self::CenterMark,
        Self::Centerline,
        Self::Note,
        Self::Datum,
        Self::Frame,
        Self::Finish,
        Self::HoleTable,
        Self::PartsList,
        Self::Balloon,
        Self::CenterPattern,
        Self::EdgeExtension,
        Self::HoleCallout,
        Self::Weld,
        Self::BendTable,
        Self::EdgeBreak,
    ];

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Angle => "angle",
            Self::Radius => "radius",
            Self::Diameter => "diameter",
            Self::Ordinate => "ordinate",
            Self::CenterMark => "center_mark",
            Self::Centerline => "centerline",
            Self::Note => "note",
            Self::Datum => "datum",
            Self::Frame => "frame",
            Self::Finish => "finish",
            Self::HoleTable => "hole_table",
            Self::PartsList => "parts_list",
            Self::Balloon => "balloon",
            Self::CenterPattern => "center_pattern",
            Self::EdgeExtension => "edge_extension",
            Self::HoleCallout => "hole_callout",
            Self::Weld => "weld",
            Self::BendTable => "bend_table",
            Self::EdgeBreak => "edge_break",
        }
    }

    /// How many picks it takes, at least and at most: a hole table its
    /// origin or none, a parts list none, a centre pattern its circles.
    pub fn picks(self) -> (usize, usize) {
        match self {
            Self::Linear | Self::Angle | Self::Ordinate => (2, 2),
            Self::Centerline | Self::EdgeExtension => (1, 2),
            Self::CenterPattern => (1, MAX_PATTERN),
            Self::HoleTable => (0, 1),
            Self::PartsList | Self::BendTable => (0, 0),
            _ => (1, 1),
        }
    }

    /// Whether it is a table ([`super::tables_def`]): placed on the sheet, its
    /// rows worked out from the model.
    pub fn is_table(self) -> bool {
        matches!(self, Self::HoleTable | Self::PartsList | Self::BendTable)
    }

    /// Whether it shows a measured value.
    pub fn is_dimension(self) -> bool {
        matches!(
            self,
            Self::Linear | Self::Angle | Self::Radius | Self::Diameter | Self::Ordinate
        )
    }

    /// Whether it takes a color of its own (mitcad#3188): a dimension, a
    /// hole callout, a center mark, a centerline or a center pattern; since
    /// mitcad#5680 also a leader note, a symbol (a datum label, a feature
    /// control frame, a surface finish, a weld or an edge break symbol), a
    /// balloon, an edge extension and a table. Every kind now, listed whole
    /// so that a new kind is decided here.
    pub fn takes_color(self) -> bool {
        match self {
            Self::Linear
            | Self::Angle
            | Self::Radius
            | Self::Diameter
            | Self::Ordinate
            | Self::CenterMark
            | Self::Centerline
            | Self::CenterPattern
            | Self::HoleCallout
            | Self::Note
            | Self::Datum
            | Self::Frame
            | Self::Finish
            | Self::Weld
            | Self::EdgeBreak
            | Self::Balloon
            | Self::EdgeExtension
            | Self::HoleTable
            | Self::PartsList
            | Self::BendTable => true,
        }
    }

    /// Whether it takes a color of its texts apart from its lines
    /// (mitcad#5680, [`ViewAnnotation::text_color`]): what takes a color
    /// and writes a text; not a center mark, a centerline, a center pattern
    /// or an edge extension, which are lines only.
    pub fn takes_text_color(self) -> bool {
        self.takes_color()
            && !matches!(
                self,
                Self::CenterMark | Self::Centerline | Self::CenterPattern | Self::EdgeExtension
            )
    }

    /// Whether its arrows go inside or outside by choice (mitcad#4120): a
    /// linear (an aligned one too), a diameter or an angle dimension.
    pub fn takes_arrows(self) -> bool {
        matches!(self, Self::Linear | Self::Diameter | Self::Angle)
    }

    /// Whether it hides one of its ends by choice, its arrow and its
    /// extension line (mitcad#5481): a linear (an aligned one too), a
    /// diameter or a radius dimension; a radius only where it is seen from
    /// the side (its view decides that, not its type).
    pub fn takes_hide_end(self) -> bool {
        matches!(self, Self::Linear | Self::Diameter | Self::Radius)
    }

    /// The kind of #702's dimensions whose words it takes: its prefix (Ø,
    /// R), whether its value is a length or an angle.
    pub fn measure_kind(self) -> MeasureKind {
        match self {
            Self::Angle => MeasureKind::Angle,
            Self::Radius => MeasureKind::Radius,
            Self::Diameter => MeasureKind::Diameter,
            _ => MeasureKind::Distance,
        }
    }

    /// What a click for it picks: points first, lines, circles or round
    /// faces, or anything.
    pub fn wants(self) -> Want {
        match self {
            Self::Ordinate | Self::HoleTable => Want::Point,
            Self::Angle => Want::Straight,
            Self::EdgeExtension => Want::Line,
            Self::Radius | Self::Diameter => Want::Round,
            Self::CenterMark | Self::CenterPattern | Self::HoleCallout => Want::Circle,
            Self::Datum => Want::Datum,
            _ => Want::Any,
        }
    }

    /// Whether its picks may be a centre line or a centre pattern's
    /// circle the view draws ([`ViewPick::drawn`], mitcad#1693): not for
    /// what draws centre lines itself, an edge extension or a table.
    pub fn takes_drawn(self) -> bool {
        !matches!(
            self,
            Self::CenterMark
                | Self::Centerline
                | Self::CenterPattern
                | Self::EdgeExtension
                | Self::HoleTable
                | Self::PartsList
                | Self::Balloon
                | Self::HoleCallout
                | Self::Weld
                | Self::BendTable
                | Self::EdgeBreak
        )
    }
}

/// What a click on a view picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    /// A point near the click if there is one, else an edge or a face.
    #[default]
    Any,
    /// An edge's end or a circle's centre (a circle's rim gives its
    /// centre).
    Point,
    /// A straight edge.
    Line,
    /// A circle or a round face.
    Circle,
    /// A point a line or an arc drawn outside the model snaps to
    /// (mitcad#1272): an edge's end, a straight edge's middle, or a
    /// circle's or an arc's centre.
    Snap,
    /// What a datum label goes on (mitcad#1296): as `Any`, else a planar
    /// face the view sees face on with the click inside its outline.
    Datum,
    /// A model edge, whole, whatever its curve (mitcad#1546: the edge whose
    /// line Edit Line changes): no point and no face.
    Edge,
    /// What a dimension whose picks choose its type picks (mitcad#1693):
    /// as `Any`, and a centre pattern's circle.
    Dimension,
    /// What a radius or a diameter measures (mitcad#1693): a circle or a
    /// round face, or a centre pattern's circle.
    Round,
    /// What an angle is between (mitcad#1693): a straight edge, or a
    /// centre line the view draws (a centre mark's line, a centre
    /// pattern's radial line, a centreline); an edge extension's line or a
    /// straight line drawn in the view too (mitcad#4500).
    Straight,
}

/// A centre line or a centre pattern's circle that an annotation of the
/// view (or the view's automatic centre marks) draws, picked as a line or
/// a circle of its own (mitcad#1693): what a pick with it stands for in
/// place of its edge or face, which names the circle it is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Drawn {
    /// The circle (an arc over them where they stand on a part of it)
    /// through the centres of the circles of the centre pattern
    /// annotation `pattern` of the same view; the pick one of them.
    PatternCircle { pattern: u32 },
    /// The radial line of the centre pattern annotation `pattern` through
    /// the centre of the pick's circle, one of the pattern's: from the
    /// pattern's centre out past that circle.
    PatternLine { pattern: u32 },
    /// One line of the centre mark of the pick's circle, from its centre
    /// toward `arm` on the sheet, past its rim.
    CenterMark { arm: MarkArm },
    /// The line of the centreline annotation `centerline` of the same
    /// view; the pick its first.
    Centerline { centerline: u32 },
    /// The point where the two lines of the edge extension annotation
    /// `extension` of the same view cross (mitcad#4117): the theoretical
    /// sharp corner of its two straight edges, a corner rounded or
    /// chamfered away, picked as a point; the pick its first edge. Found
    /// again on every draw from the extension's edges, so it follows the
    /// model.
    EdgeExtension { extension: u32 },
    /// The centreline the view draws along the axis of the pick's round
    /// face seen from the side (mitcad#4289): the one the center mark
    /// annotation `mark` of the same view draws on it, else (none) the
    /// view's automatic centreline through it (the round faces of one axis
    /// joined, mitcad#3526). Picked only by an end, `point` `start` (the
    /// end beyond the face's axis start) or `end`, as a point a dimension
    /// measures from; found again on every draw with the line's reach.
    AxisCenterline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark: Option<u32>,
    },
    /// The line of the edge extension annotation `extension` of the same
    /// view along the pick's edge, one of the extension's edges
    /// (mitcad#4500): the edge's line from the edge on as far as the
    /// extension runs it, as the sheet draws it, a straight line an angle
    /// measures from. Found again on every draw from the extension's edges,
    /// so it follows the model.
    ExtensionLine { extension: u32 },
    /// The straight line `line` drawn in the same view (mitcad#4500, a
    /// Line of the Geometry group drawn in the view), a straight line an
    /// angle measures from; the pick (its body, its edge or face) is that
    /// of one of the line's points' references to the model, so a line
    /// none of whose points refers to the model is not picked. Found again
    /// on every draw where its references take it, so it follows the
    /// model.
    ViewLine { line: u32 },
    /// A thread's lines as the view draws them by ISO 6410 (mitcad#4573):
    /// its crest and root lines seen from the side, its crest circle and
    /// its root's three-quarter circle seen end on. The pick is its
    /// threaded face (the face the `threads` query names), picked whole,
    /// and stands for the thread: a diameter on its major diameter, written
    /// as its designation. Found again on every draw from the thread on
    /// that face, so it follows the thread's size and length; gone with
    /// the thread.
    Thread,
    /// The line across a thread's end that a view draws where no face
    /// ends the thread (mitcad#5472, ISO 6410): seen from the side, the
    /// straight line across its major diameter (a tapering thread's
    /// diameter there) at the `end` of the thread's axis, as the `threads`
    /// query gives its `start` and `end`. The pick is its threaded face,
    /// picked whole, and stands for that line, a straight line a linear
    /// dimension or an angle measures from; Auto on it alone makes the
    /// thread's dimension, as [`Drawn::Thread`] does. Found again on every
    /// draw from the thread on that face, so it follows the thread's
    /// length; gone with the thread, or where a face now ends the thread
    /// there (the view draws no line across its end).
    ThreadEnd { end: AxisEnd },
    /// The circle or the arc `arc` drawn in the same view (mitcad#6705, a
    /// Circle or an Arc of the Geometry group drawn in the view), seen end
    /// on: what a radius, a diameter, a linear or an ordinate dimension
    /// measures; with `point` `center` its centre, with `extreme` its near
    /// or far tangent point, points a linear or an ordinate dimension
    /// measures from. The pick (its body, its edge or face) is that of one
    /// of its points' references to the model, as [`Drawn::ViewLine`]'s: one
    /// none of whose points refers to the model is not picked. Found again
    /// on every draw where its references take it, so it follows the model.
    ViewArc { arc: u32 },
}

/// An end of an axis (mitcad#5472, [`Drawn::ThreadEnd`]): where it starts
/// or where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisEnd {
    Start,
    End,
}

impl Drawn {
    /// Whether a pick with it may name an end of its line as a point
    /// (mitcad#4289): a center mark's arm by its outer end (`end`), a
    /// centreline by either end (`start` or `end`); `None` for a line or a
    /// circle that is picked whole only. The automatic centreline of a
    /// round face takes no pick without an end. A circle or an arc drawn in
    /// the view has its centre (`center`, mitcad#6705), no end.
    pub fn takes_end(self, point: PickPoint) -> bool {
        match self {
            Self::CenterMark { .. } => point == PickPoint::End,
            Self::Centerline { .. } | Self::AxisCenterline { .. } => {
                matches!(point, PickPoint::Start | PickPoint::End)
            }
            // A line drawn in the view by either end (mitcad#5003).
            Self::ViewLine { .. } => matches!(point, PickPoint::Start | PickPoint::End),
            // A circle or an arc drawn in the view by its centre (mitcad#6705).
            Self::ViewArc { .. } => point == PickPoint::Center,
            _ => false,
        }
    }
}

/// Whether a pick is the outer end of a center mark's line or an end of a
/// centreline the view draws (mitcad#4289, [`Drawn::takes_end`]): a point
/// a linear or an ordinate dimension measures from. An end of a line drawn
/// in the view is not (mitcad#5003, [`is_view_line_end`]), nor the centre
/// of a circle or an arc drawn in it (mitcad#6705).
pub fn is_center_end(pick: &ViewPick) -> bool {
    !matches!(
        pick.drawn,
        Some(Drawn::ViewLine { .. } | Drawn::ViewArc { .. })
    ) && matches!((pick.drawn, pick.point), (Some(drawn), Some(point)) if drawn.takes_end(point))
}

/// Whether a pick is an end of a line drawn in its view (mitcad#5003,
/// [`Drawn::ViewLine`] with `point` `start` or `end`): a point a linear or
/// an ordinate dimension measures from.
pub fn is_view_line_end(pick: &ViewPick) -> bool {
    matches!(
        (pick.drawn, pick.point),
        (
            Some(Drawn::ViewLine { .. }),
            Some(PickPoint::Start | PickPoint::End)
        )
    )
}

/// Whether a pick is of a circle or an arc drawn in its view (mitcad#6705,
/// [`Drawn::ViewArc`]): whole, its centre or a tangent point of it.
pub fn is_view_arc(pick: &ViewPick) -> bool {
    matches!(pick.drawn, Some(Drawn::ViewArc { .. }))
}

/// Which line of a centre mark, from the circle's centre: toward the
/// sheet's right, top, left or bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkArm {
    Right,
    Up,
    Left,
    Down,
}

impl MarkArm {
    pub const ALL: [Self; 4] = [Self::Right, Self::Up, Self::Left, Self::Down];

    /// Its direction on the sheet (unit).
    pub fn direction(self) -> [f64; 2] {
        match self {
            Self::Right => [1.0, 0.0],
            Self::Up => [0.0, 1.0],
            Self::Left => [-1.0, 0.0],
            Self::Down => [0.0, -1.0],
        }
    }

    /// The one nearest a direction on the sheet.
    pub fn nearest(d: [f64; 2]) -> Self {
        Self::ALL
            .into_iter()
            .max_by(|a, b| {
                let (da, db) = (a.direction(), b.direction());
                (da[0] * d[0] + da[1] * d[1]).total_cmp(&(db[0] * d[0] + db[1] * d[1]))
            })
            .unwrap_or(Self::Right)
    }
}

/// The direction a linear or an ordinate dimension measures along: the
/// view's x, its y, or the line between its picks; a linear one's also
/// along or square to a straight edge of its view that it does not
/// measure (mitcad#5429, its [`ViewAnnotation::reference`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Along {
    Horizontal,
    Vertical,
    Aligned,
    /// Along its reference edge as the view shows it (mitcad#5429): the
    /// distance of its picks projected onto the edge's direction.
    ParallelToEdge,
    /// Square to its reference edge as the view shows it (mitcad#5429):
    /// the distance of its picks projected onto the edge's normal.
    PerpendicularToEdge,
}

impl Along {
    /// Whether it is set by a reference edge (mitcad#5429): Parallel to
    /// Edge or Perpendicular to Edge.
    pub fn by_edge(self) -> bool {
        matches!(self, Self::ParallelToEdge | Self::PerpendicularToEdge)
    }
}

/// A point of an edge or a round face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickPoint {
    Start,
    End,
    /// A circle's or a round face's centre, a straight edge's middle.
    Center,
    /// Where a detail view's circle cuts the edge (mitcad#4411): the
    /// point where the edge first enters the circle along it from its
    /// start, as the view draws it. Found again on every draw from the
    /// edge and the circle, so it follows both.
    DetailStart,
    /// Where the edge last leaves a detail view's circle before its end
    /// (mitcad#4411), as [`PickPoint::DetailStart`].
    DetailEnd,
}

impl PickPoint {
    /// Whether it is where a detail view's circle cuts an edge
    /// (mitcad#4411).
    pub fn on_detail_circle(self) -> bool {
        matches!(self, Self::DetailStart | Self::DetailEnd)
    }
}

/// Model topology picked on a view: a body where an occurrence places it
/// (a path from the drawing's component; its own placement when left
/// out) and an edge or a face of it, or a point of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewPick {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<PickPoint>,
    /// A point of a planar face (mitcad#1296: a datum label on the face,
    /// picked inside its outline where the view sees it face on), in the
    /// face's own coordinates: millimetres from its plane's origin along
    /// the plane's own axes ([`face_axes`]), in its body's coordinates; so
    /// it keeps its place on the face when the model or the view changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_face: Option<[f64; 2]>,
    /// A point of a planar face a section's plane cuts, on its cut line
    /// (mitcad#1361), in the face's own coordinates as `on_face`: the pick
    /// is then the piece of the cut line under it (the cut edges joined end
    /// to end that it lies on), not the line across the face's gaps; its
    /// `point` that piece's start, end or middle. On a round face the
    /// section's plane cuts along its axis (mitcad#4047: a cross hole), a
    /// point of one of its two cut lines in the face's own coordinates: mm
    /// along its axis from its axis point, and its angle round the axis in
    /// radians from the first of [`face_axes`]`(axis)` towards the second.
    /// On a torus face the plane cuts through its axis, or a sphere face
    /// (mitcad#4324: a fillet round a turned part), a point of one of its
    /// cut circles: on a torus its angle round the axis (as a round
    /// face's) and the tube's angle there (0 out from the axis, a quarter
    /// turn along it); on a sphere its longitude and latitude about its
    /// body's z axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_cut: Option<[f64; 2]>,
    /// A centre line or a centre pattern's circle the view draws for this
    /// pick's circle, picked as a line or a circle of its own
    /// (mitcad#1693): the pick then stands for that, found again on every
    /// draw from the circle (or the centreline's first pick) and the
    /// annotation drawing it, so it follows the model as they do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Drawn>,
    /// Which side of a torus face's axis it is picked on (mitcad#1694: a
    /// fillet round a turned part seen from the side, whose outline is an
    /// arc of its tube either side of the axis): a direction from the axis
    /// that way, in its body's coordinates. The pick is then that arc. Of a
    /// round face with a `crossing` (mitcad#7745) the side of the outline
    /// that crosses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<[f64; 3]>,
    /// A silhouette of a curved face (mitcad#1909): the outline a view
    /// draws where the face turns away from the eye (a torus seen along
    /// its axis, a sphere, a cone, a free-form face), picked by a point of
    /// it in its body's coordinates. The pick is then that outline: of the
    /// face's silhouettes seen along the view's direction, the one nearest
    /// the point, so it follows the model while the face keeps an outline
    /// there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<[f64; 3]>,
    /// An extreme point (mitcad#1909): a direction in its body's
    /// coordinates. The pick is then the point of what the rest of it
    /// names (an edge, a round face, a torus face's side, a silhouette)
    /// that lies furthest that way as its view sees it: the top of a
    /// curved outline for an overall size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extreme: Option<[f64; 3]>,
    /// A bend line of a Flat Pattern view (mitcad#2280): the pick is then
    /// that line of the body's developed blank (no edge and no face), or
    /// its `point`, found again on every draw from the pattern, so it
    /// follows the model while the bend is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<BendLinePick>,
    /// Where this pick's edge and a second edge the view draws cross
    /// (mitcad#4626, [`EdgeCrossing`]): the pick is then that point, its
    /// edge (picked whole) the first of the two, or a round face with the
    /// `side` its outline lies on (mitcad#7745). Found again on every draw
    /// from both edges, so it follows the model; broken when they no
    /// longer cross so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossing: Option<Box<EdgeCrossing>>,
    /// A point on a centre line (mitcad#5003): the pick names the line
    /// whole (a round face seen from the side, by its axis; a centre mark's
    /// line or a centreline, by `drawn`) and this is how far along it the
    /// point lies from the line's start as the view sees it, view mm
    /// (the model's), negative before it. Found again on every draw from
    /// the line, so it follows the model. Only what a line or an arc drawn
    /// in a view refers to takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<f64>,
    /// On an angled section, the leg of its line that shows what is picked
    /// (mitcad#6999), from 1 for the leg after the first bend; none for the
    /// first leg and on any other view. An edge that runs across a bend is
    /// drawn once on each leg, turned as that leg is, and this tells which
    /// of its pieces is meant. Where that leg no longer shows it (or none
    /// is given), the first leg that does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leg: Option<u32>,
    /// The near or the far side of a circle, an arc or a round face
    /// (mitcad#7829, [`TangentPick`]): the rest of the pick names it whole.
    /// A linear dimension to another circle, arc or round face then runs
    /// from its contact point that way along the dimension's direction,
    /// found again whenever that direction, the model or the view changes.
    /// A tangent point against a straight edge or a corner is an `extreme`
    /// point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent: Option<TangentPick>,
}

/// Which side of a round a linear dimension between two of them runs to
/// (mitcad#7829, [`ViewPick::tangent`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TangentPick {
    pub side: TangentSide,
    /// Where on it was clicked: a direction from its centre, in its body's
    /// coordinates. While neither round's centre lies before the other's
    /// along the dimension's direction (concentric circles), this side is
    /// the near one.
    pub toward: [f64; 3],
}

/// The side of a round toward the other pick of a dimension, or away from
/// it (mitcad#7829).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TangentSide {
    Near,
    Far,
}

impl TangentSide {
    /// The word an answer and a file give it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Near => "near",
            Self::Far => "far",
        }
    }
}

/// The second edge of a pick where two edges a view draws cross
/// (mitcad#4626, [`ViewPick::crossing`]): its body (in its occurrence) and
/// its name, and which of the points where the two cross as the view sees
/// them it is. Straight edges and circles or arcs, as the view draws them
/// (a circle seen end on, or from the side as a line), and the outlines of
/// round faces seen from the side (mitcad#7745).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeCrossing {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// Its edge; none for a round face's outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeName>,
    /// The round face whose outline it is (mitcad#7745), with the side of
    /// its axis that lies on, a direction in its body's coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<[f64; 3]>,
    /// Which way the second edge crosses the first there, each followed
    /// from its start as the view sees it (an arc counter-clockwise): 1
    /// from the first's right to its left, -1 from its left to its right,
    /// 0 where it touches the first without crossing it.
    pub sense: i8,
    /// Which of the points of that `sense`, from 0, in order along the
    /// first edge from its start: two crossings of one pair of edges are
    /// told apart, and one that is gone is not taken for another.
    #[serde(default, skip_serializing_if = "is_first_crossing")]
    pub index: u32,
}

fn is_first_crossing(index: &u32) -> bool {
    *index == 0
}

impl EdgeCrossing {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[crate::ids::OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }
}

/// A bend line of a Flat Pattern (mitcad#2280): a bend of the sheet and
/// which piece of its centre line (a bend whose material is cut across has
/// one piece each side), from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BendLinePick {
    pub bend: crate::sheet::BendId,
    #[serde(default, skip_serializing_if = "is_first")]
    pub piece: usize,
}

fn is_first(piece: &usize) -> bool {
    *piece == 0
}

impl ViewPick {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[crate::ids::OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether it is an edge extension's line or a line drawn in its view
    /// (mitcad#4500, [`Drawn::ExtensionLine`], [`Drawn::ViewLine`]).
    pub fn drawn_sheet_line(&self) -> bool {
        matches!(
            self.drawn,
            Some(Drawn::ExtensionLine { .. } | Drawn::ViewLine { .. })
        )
    }

    /// Whether the point of a pick of a center line is one it has
    /// (mitcad#4289): a center mark's line has its outer end, a centerline
    /// its start and its end, a round face's centerline seen from the side
    /// is picked by one of them; a center pattern's lines and circles have
    /// none. Picks resolved before their annotation's check (a dimension's
    /// clicks and picks as added) ask it first, for these words.
    pub fn check_drawn_point(&self) -> Result<(), String> {
        let Some(drawn) = self.drawn else {
            return Ok(());
        };
        if self.point.is_none() && !matches!(drawn, Drawn::AxisCenterline { .. }) {
            return Ok(());
        }
        if self.point.is_some_and(|p| drawn.takes_end(p)) {
            return Ok(());
        }
        Err(match drawn {
            Drawn::CenterMark { .. } => {
                "a center mark's line is picked whole or by its outer end".to_owned()
            }
            Drawn::Centerline { .. } => {
                "a centerline is picked whole or by its start or its end".to_owned()
            }
            Drawn::AxisCenterline { .. } => {
                "the centerline of a round face seen from the side is picked by its start or its \
                 end"
                .to_owned()
            }
            Drawn::ViewLine { .. } => {
                "a line drawn in the view is picked whole or by its start or its end".to_owned()
            }
            Drawn::ViewArc { .. } => {
                "a circle or an arc drawn in the view is picked whole or by its center".to_owned()
            }
            _ => "a center line or a center pattern's circle is picked whole: no point".to_owned(),
        })
    }

    /// Whether a point along a centre line (mitcad#5003, [`ViewPick::along`])
    /// is one: a finite distance on a round face picked whole (its axis) or
    /// on a centre mark's line or a centreline, nothing more (Ok for any
    /// other pick).
    pub fn check_along(&self) -> Result<(), String> {
        let Some(along) = self.along else {
            return Ok(());
        };
        if !along.is_finite() {
            return Err("a point along a center line needs its distance along it".to_owned());
        }
        let line = match self.drawn {
            None => self.face.is_some() && self.edge.is_none(),
            Some(
                Drawn::CenterMark { .. } | Drawn::Centerline { .. } | Drawn::PatternLine { .. },
            ) => true,
            Some(_) => false,
        };
        if !line
            || self.point.is_some()
            || self.on_face.is_some()
            || self.on_cut.is_some()
            || self.side.is_some()
            || self.outline.is_some()
            || self.extreme.is_some()
            || self.bend.is_some()
            || self.crossing.is_some()
        {
            return Err(
                "a point along a center line is picked by the line alone: a round face's axis, a \
                 center mark's line or a centerline"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Whether a pick where two edges cross (mitcad#4626) is one: its first
    /// edge whole and a second edge, either of them a round face's outline
    /// by the face and its side (mitcad#7745), nothing more (Ok for any
    /// other pick). A pick is resolved before its annotation's check, which
    /// asks it too.
    pub fn check_crossing(&self) -> Result<(), String> {
        if let Some(crossing) = &self.crossing {
            // A line of the view: an edge, or a round face's outline.
            let line = |edge: bool, face: bool, side: Option<[f64; 3]>| {
                edge != face
                    && face == side.is_some()
                    && side.is_none_or(|d| {
                        d.iter().all(|v| v.is_finite()) && d.iter().any(|v| *v != 0.0)
                    })
            };
            if !line(self.edge.is_some(), self.face.is_some(), self.side)
                || !line(
                    crossing.edge.is_some(),
                    crossing.face.is_some(),
                    crossing.side,
                )
                || self.point.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.drawn.is_some()
                || self.outline.is_some()
                || self.extreme.is_some()
                || self.bend.is_some()
            {
                return Err("where two edges cross is picked by the two edges alone".to_owned());
            }
            if crossing.body == self.body
                && crossing.path() == self.path()
                && self.edge == crossing.edge
                && self.face == crossing.face
            {
                return Err("where two edges cross is picked by two different edges".to_owned());
            }
            if !(-1..=1).contains(&crossing.sense) {
                return Err(
                    "which way one edge crosses the other is 1, -1, or 0 where they touch"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Whether a pick of a circle or an arc drawn in the view (mitcad#6705)
    /// is one: whole, by its centre or by a tangent point (`extreme`), on
    /// the one edge or face it is drawn from (Ok for any other pick).
    fn check_view_arc(&self) -> Result<(), String> {
        if !is_view_arc(self) {
            return Ok(());
        }
        self.check_drawn_point()?;
        if (self.point.is_some() && self.extreme.is_some())
            || self.on_face.is_some()
            || self.on_cut.is_some()
            || self.side.is_some()
            || self.outline.is_some()
        {
            return Err(
                "a circle or an arc drawn in the view is picked whole, by its center or by a \
                 tangent point"
                    .to_owned(),
            );
        }
        if self
            .extreme
            .is_some_and(|d| d.iter().any(|v| !v.is_finite()) || d.iter().all(|v| *v == 0.0))
        {
            return Err("the direction of an extreme point is three numbers".to_owned());
        }
        if self.edge.is_some() == self.face.is_some() {
            return Err("a pick is a body's edge or face".to_owned());
        }
        Ok(())
    }

    /// This pick without its near or far side (mitcad#7829): the circle, the
    /// arc or the round face whole.
    #[must_use]
    pub fn without_side(&self) -> Self {
        Self {
            tangent: None,
            ..self.clone()
        }
    }

    fn check(&self) -> Result<(), String> {
        // The near or the far side of a round (mitcad#7829): the round
        // picked whole.
        if let Some(tangent) = self.tangent {
            if self.point.is_some()
                || self.extreme.is_some()
                || self.on_face.is_some()
                || self.along.is_some()
                || self.crossing.is_some()
            {
                return Err(
                    "a near or a far side is of a circle, an arc or a round face picked whole"
                        .to_owned(),
                );
            }
            if tangent.toward.iter().any(|v| !v.is_finite())
                || tangent.toward.iter().all(|v| *v == 0.0)
            {
                return Err("where a near or a far side was clicked is three numbers".to_owned());
            }
            return self.without_side().check();
        }
        // Where two edges cross (mitcad#4626): the first edge whole and
        // the second, nothing more.
        if self.crossing.is_some() {
            return self.check_crossing();
        }
        // Where a detail's circle cuts an edge (mitcad#4411): a point of
        // the edge alone.
        if self.point.is_some_and(PickPoint::on_detail_circle)
            && (self.edge.is_none()
                || self.face.is_some()
                || self.bend.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.drawn.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some())
        {
            return Err(
                "where a detail's circle cuts an edge is picked by the edge alone".to_owned(),
            );
        }
        // A Flat Pattern's bend line (mitcad#2280): the line or a point of
        // it, nothing else.
        if self.bend.is_some() {
            if self.edge.is_some()
                || self.face.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.drawn.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some()
            {
                return Err("a bend line is picked alone: no edge or face with it".to_owned());
            }
            return Ok(());
        }
        // A thread's lines (mitcad#4573): its threaded face, picked whole.
        if matches!(self.drawn, Some(Drawn::Thread))
            && (self.face.is_none()
                || self.edge.is_some()
                || self.point.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some())
        {
            return Err("a thread's lines are picked by its threaded face alone".to_owned());
        }
        // The line across a thread's end (mitcad#5472): its threaded face,
        // picked whole.
        if matches!(self.drawn, Some(Drawn::ThreadEnd { .. }))
            && (self.face.is_none()
                || self.edge.is_some()
                || self.point.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some())
        {
            return Err(
                "the line across a thread's end is picked by its threaded face alone".to_owned(),
            );
        }
        // Where an edge extension's lines cross (mitcad#4117) is a point
        // of its own, not of its first edge.
        if matches!(self.drawn, Some(Drawn::EdgeExtension { .. }))
            && (self.point.is_some() || self.on_face.is_some() || self.on_cut.is_some())
        {
            return Err(
                "where an edge extension's lines cross is picked by its first edge alone"
                    .to_owned(),
            );
        }
        // A point along a centre line (mitcad#5003).
        if self.along.is_some() {
            return self.check_along();
        }
        // An edge extension's line or a line drawn in the view
        // (mitcad#4500): picked whole, by its edge or face alone; a line
        // drawn in the view by an end too (mitcad#5003).
        if self.drawn_sheet_line()
            && ((self.point.is_some() && !is_view_line_end(self))
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some())
        {
            return Err(
                "an edge extension's line or a line drawn in the view is picked whole".to_owned(),
            );
        }
        // A circle or an arc drawn in the view (mitcad#6705).
        if is_view_arc(self) {
            return self.check_view_arc();
        }
        // The end of a center mark's line or of a centreline (mitcad#4289):
        // the line's pick with its end, nothing more.
        if let Some(drawn) = self.drawn
            && (self.point.is_some() || matches!(drawn, Drawn::AxisCenterline { .. }))
        {
            self.check_drawn_point()?;
            if self.on_face.is_some()
                || self.on_cut.is_some()
                || self.side.is_some()
                || self.outline.is_some()
                || self.extreme.is_some()
            {
                return Err("the end of a center line is picked by its line alone".to_owned());
            }
            if matches!(drawn, Drawn::AxisCenterline { .. })
                && (self.face.is_none() || self.edge.is_some())
            {
                return Err(
                    "the centerline of a round face seen from the side is picked by its face"
                        .to_owned(),
                );
            }
            return Ok(());
        }
        if self.drawn.is_some()
            && (self.point.is_some() || self.on_face.is_some() || self.on_cut.is_some())
        {
            return Err(
                "a center line or a center pattern's circle is picked whole: no point".to_owned(),
            );
        }
        if let Some(side) = self.side {
            if self.face.is_none()
                || self.edge.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
            {
                return Err("a side of an axis is a pick of a round face alone".to_owned());
            }
            if side.iter().any(|v| !v.is_finite()) {
                return Err("a side of an axis is three numbers".to_owned());
            }
        }
        if let Some(on) = self.outline {
            if self.face.is_none()
                || self.edge.is_some()
                || self.side.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || matches!(self.point, Some(PickPoint::Start | PickPoint::End))
            {
                return Err("an outline is a pick of a curved face alone".to_owned());
            }
            if on.iter().any(|v| !v.is_finite()) {
                return Err("a point of an outline is three numbers".to_owned());
            }
        }
        if let Some(toward) = self.extreme {
            if self.point.is_some()
                || self.on_face.is_some()
                || self.on_cut.is_some()
                || self.drawn.is_some()
            {
                return Err(
                    "an extreme point is of an edge, a round face or an outline picked whole"
                        .to_owned(),
                );
            }
            if toward.iter().any(|v| !v.is_finite()) || toward.iter().all(|v| *v == 0.0) {
                return Err("the direction of an extreme point is three numbers".to_owned());
            }
        }
        if let Some(on) = self.on_face {
            if self.face.is_none() || self.edge.is_some() || self.point.is_some() {
                return Err("a point on a face is a pick of the face alone".to_owned());
            }
            if on.iter().any(|v| !v.is_finite()) {
                return Err("a point on a face is two numbers".to_owned());
            }
        }
        if let Some(on) = self.on_cut {
            if self.face.is_none() || self.edge.is_some() || self.on_face.is_some() {
                return Err("a point on a cut line is a pick of the face it cuts".to_owned());
            }
            if on.iter().any(|v| !v.is_finite()) {
                return Err("a point on a cut line is two numbers".to_owned());
            }
        }
        match (&self.edge, &self.face, self.point) {
            (Some(_), None, _) => Ok(()),
            (None, Some(_), None | Some(PickPoint::Center)) => Ok(()),
            // A piece of a section's cut line has ends (mitcad#1361).
            (None, Some(_), Some(_)) if self.on_cut.is_some() => Ok(()),
            (None, Some(_), Some(_)) => Err("a face's point is its center".to_owned()),
            _ => Err("a pick is a body's edge or face".to_owned()),
        }
    }
}

/// A planar face's own axes (mitcad#1296): two unit vectors at right
/// angles to each other and to its unit `normal`, chosen from the normal
/// alone, so that a point kept in them ([`ViewPick::on_face`]) stays on
/// the face as long as its plane keeps its direction.
pub fn face_axes(normal: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let n = mitcad_vec3::unit(normal).unwrap_or([0.0, 0.0, 1.0]);
    let other = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = mitcad_vec3::unit(mitcad_vec3::cross(other, n)).unwrap_or([0.0, 1.0, 0.0]);
    (x, mitcad_vec3::cross(n, x))
}

/// How a datum label's leader ends on its feature (ISO 5459,
/// mitcad#1296): a filled triangle on an edge or its extension line, a
/// filled dot on a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terminator {
    Triangle,
    Dot,
}

impl Terminator {
    pub fn key(self) -> &'static str {
        match self {
            Self::Triangle => "triangle",
            Self::Dot => "dot",
        }
    }
}

/// How a surface finish symbol says the surface is made (ISO 1302): any
/// way, by removing material (a bar across the symbol) or without (a
/// circle in it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishProcess {
    #[default]
    Any,
    Removal,
    NoRemoval,
}

/// A surface finish symbol's requirements: the process and the text over
/// it (`Ra 1.6`); how it turns on the sheet (mitcad#4170).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceFinish {
    #[serde(default, skip_serializing_if = "is_any")]
    pub process: FinishProcess,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Its turn on the sheet, degrees counter-clockwise from upright
    /// (mitcad#4170): its own, over standing square to its pick (`stand`).
    /// None: square to its pick where it stands so, else upright.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// The side of its pick it stands on, square to the pick at its tip
    /// (mitcad#4170): set when it is added on a view (the side away from
    /// the material), and when its pick changes. None (a finish of an
    /// older file, one on the sheet, one on a point): upright.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<FinishSide>,
}

fn is_any(process: &FinishProcess) -> bool {
    *process == FinishProcess::Any
}

/// Which side of its pick a surface finish symbol stands on, square to
/// it (mitcad#4170): left or right of the pick's own direction at its tip
/// (an edge's from its start to its end, a circle's counter-clockwise, a
/// round face's outline along its axis), as its view shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishSide {
    Left,
    Right,
}

impl SurfaceFinish {
    /// Why it cannot be so, if it cannot: its rotation a number of
    /// degrees, one turn either way at most.
    pub fn check(&self) -> Result<(), String> {
        if let Some(rotation) = self.rotation
            && !(rotation.is_finite() && rotation.abs() <= 360.0)
        {
            return Err(
                "a surface finish symbol turns by a number of degrees, at most a whole turn \
                 either way"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

// --- Weld symbols (mitcad#2350) ---------------------------------------------

/// The most a weld symbol's sizes may be, in the drawing's length unit.
pub const MAX_WELD_SIZE: f64 = 100_000.0;
/// The most welds of an intermittent weld a symbol counts.
pub const MAX_WELD_COUNT: u32 = 10_000;
/// The longest tail text and joint key of a weld symbol, characters.
pub const MAX_WELD_TEXT: usize = 200;

/// A weld symbol's basic symbol (ISO 2553, AWS A2.4; mitcad#2350): the
/// weld's kind, drawn on its side of the reference line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldKind {
    /// A triangle, its upright leg on the left.
    Fillet,
    /// Square butt (I): two upright lines.
    Square,
    /// Single V butt.
    V,
    /// Single bevel butt (half V): its upright leg on the left.
    Bevel,
    /// Single V butt with a broad root face (Y).
    Y,
    /// Single U butt.
    U,
    /// Single J butt: its upright leg on the left.
    J,
    /// Flare V: two arcs back to back.
    FlareV,
    /// Flare bevel: an upright line and an arc.
    FlareBevel,
    /// Plug or slot: a rectangle on the line.
    Plug,
    /// Spot: a circle.
    Spot,
    /// Seam: a circle with two lines through it.
    Seam,
    /// Back or backing weld (a back run): a half circle.
    BackWeld,
    /// A backing strip: a rectangle closed on the line.
    Backing,
    /// Surfacing: two arcs side by side.
    Surfacing,
    /// Single bevel butt with a broad root face, its chamfer on the left
    /// (mitcad#4710): a full-height upright on the right, the sloping
    /// branch leaving it partway up toward the left.
    BevelRootFaceLeft,
    /// Single bevel butt with a broad root face, its chamfer on the right
    /// (mitcad#4710; ISO 2553's form): a full-height upright on the left,
    /// the sloping branch leaving it partway up toward the right.
    BevelRootFaceRight,
}

impl WeldKind {
    pub const ALL: [Self; 17] = [
        Self::Fillet,
        Self::Square,
        Self::V,
        Self::Bevel,
        Self::Y,
        Self::U,
        Self::J,
        Self::FlareV,
        Self::FlareBevel,
        Self::Plug,
        Self::Spot,
        Self::Seam,
        Self::BackWeld,
        Self::Backing,
        Self::Surfacing,
        Self::BevelRootFaceLeft,
        Self::BevelRootFaceRight,
    ];

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Fillet => "fillet",
            Self::Square => "square",
            Self::V => "v",
            Self::Bevel => "bevel",
            Self::Y => "y",
            Self::U => "u",
            Self::J => "j",
            Self::FlareV => "flare_v",
            Self::FlareBevel => "flare_bevel",
            Self::Plug => "plug",
            Self::Spot => "spot",
            Self::Seam => "seam",
            Self::BackWeld => "back_weld",
            Self::Backing => "backing",
            Self::Surfacing => "surfacing",
            Self::BevelRootFaceLeft => "bevel_root_face_left",
            Self::BevelRootFaceRight => "bevel_root_face_right",
        }
    }

    /// Its words in the `drawing` query's label.
    pub fn words(self) -> &'static str {
        match self {
            Self::Fillet => "fillet",
            Self::Square => "square butt",
            Self::V => "V butt",
            Self::Bevel => "bevel butt",
            Self::Y => "Y butt",
            Self::U => "U butt",
            Self::J => "J butt",
            Self::FlareV => "flare V",
            Self::FlareBevel => "flare bevel",
            Self::Plug => "plug",
            Self::Spot => "spot",
            Self::Seam => "seam",
            Self::BackWeld => "back weld",
            Self::Backing => "backing",
            Self::Surfacing => "surfacing",
            Self::BevelRootFaceLeft => "left-chamfer bevel butt with broad root face",
            Self::BevelRootFaceRight => "right-chamfer bevel butt with broad root face",
        }
    }

    /// Whether it is a groove (butt) weld: its size the depth of its
    /// preparation, its penetration written with it.
    pub fn is_groove(self) -> bool {
        matches!(
            self,
            Self::Square
                | Self::V
                | Self::Bevel
                | Self::Y
                | Self::U
                | Self::J
                | Self::FlareV
                | Self::FlareBevel
                | Self::BevelRootFaceLeft
                | Self::BevelRootFaceRight
        )
    }
}

/// What a fillet weld's size measures (ISO 2553): its throat (`a`, the
/// default) or its leg (`z`). AWS A2.4 writes a leg bare and a throat in
/// parentheses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilletMeasure {
    #[default]
    Throat,
    Leg,
}

/// The weld's face: flush (flat), convex or concave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldContour {
    Flush,
    Convex,
    Concave,
}

/// How a weld's face is finished, written as its letter beyond its
/// contour: chipped (C), ground (G), hammered (H), machined (M), rolled
/// (R), by any way (U).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldFinish {
    Chip,
    Grind,
    Hammer,
    Machine,
    Roll,
    Unspecified,
}

impl WeldFinish {
    /// Its letter on the drawing.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Chip => "C",
            Self::Grind => "G",
            Self::Hammer => "H",
            Self::Machine => "M",
            Self::Roll => "R",
            Self::Unspecified => "U",
        }
    }
}

/// One side's weld of a weld symbol: its basic symbol and its sizes, in
/// the drawing's length unit as given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeldSide {
    pub symbol: WeldKind,
    /// A fillet's throat or leg (`measure`), a groove's depth of
    /// preparation, a spot's or a plug's diameter, a seam's width, a
    /// surfacing's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// What a fillet's size measures; the throat when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<FilletMeasure>,
    /// A fillet's second leg where its two legs differ (mitcad#6571):
    /// written after the first, `z6×4`. With a size that measures the leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leg2: Option<f64>,
    /// The depth of penetration (ISO's `s`; AWS's effective throat in
    /// parentheses).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub penetration: Option<f64>,
    /// How many welds an intermittent weld (or spots, plugs) has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Each weld's length (a continuous weld's when no pitch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// An intermittent weld's pitch, from one weld's middle to the next:
    /// more than its length. ISO 2553 writes the gap between them (`e`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour: Option<WeldContour>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<WeldFinish>,
    /// The weld's toes blended smoothly into the parts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub toes_blended: bool,
}

impl WeldSide {
    /// A weld of this kind without sizes.
    pub fn new(symbol: WeldKind) -> Self {
        Self {
            symbol,
            size: None,
            measure: None,
            leg2: None,
            penetration: None,
            count: None,
            length: None,
            pitch: None,
            contour: None,
            finish: None,
            toes_blended: false,
        }
    }

    fn check(&self) -> Result<(), String> {
        let size = |value: Option<f64>, what: &str| match value {
            Some(v) if !(v.is_finite() && v > 0.0 && v <= MAX_WELD_SIZE) => Err(format!(
                "a weld's {what} is more than 0 and at most {MAX_WELD_SIZE}"
            )),
            _ => Ok(()),
        };
        size(self.size, "size")?;
        size(self.leg2, "second leg")?;
        size(self.penetration, "penetration")?;
        size(self.length, "length")?;
        size(self.pitch, "pitch")?;
        if self.measure.is_some() && self.symbol != WeldKind::Fillet {
            return Err("only a fillet weld's size measures its throat or its leg".to_owned());
        }
        if self.leg2.is_some()
            && (self.symbol != WeldKind::Fillet
                || self.measure != Some(FilletMeasure::Leg)
                || self.size.is_none())
        {
            return Err(
                "a second leg goes with a fillet weld's size that measures its leg".to_owned(),
            );
        }
        if let Some(count) = self.count
            && !(1..=MAX_WELD_COUNT).contains(&count)
        {
            return Err(format!("a weld symbol counts 1 to {MAX_WELD_COUNT} welds"));
        }
        if let (Some(length), Some(pitch)) = (self.length, self.pitch)
            && pitch <= length
        {
            return Err("an intermittent weld's pitch is more than each weld's length".to_owned());
        }
        if self.pitch.is_some() && self.length.is_none() {
            return Err("an intermittent weld's pitch goes with each weld's length".to_owned());
        }
        Ok(())
    }
}

/// A weld symbol (ISO 2553 or AWS A2.4 by the drawing's standard,
/// mitcad#2350): the arrow side's weld and the other side's, each with its
/// own symbol and sizes, the supplementary symbols at the arrow's end of
/// the reference line (all around, field weld), and the tail's text (a
/// process number or a note). A weld proposed for a BUILD joint keeps the
/// joint's key (`joint`), so that proposing again finds it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeldSymbol {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow_side: Option<WeldSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_side: Option<WeldSide>,
    /// Welded all around: a circle where the arrow meets the reference
    /// line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub all_around: bool,
    /// Welded on site (a field weld): a flag where the arrow meets the
    /// reference line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub field: bool,
    /// The two sides' intermittent welds staggered: ISO 2553's staggered
    /// mark drawn between their lengths and gaps (mitcad#2379), by AWS
    /// A2.4 the other side's symbol offset along the line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub staggered: bool,
    /// The tail's text: a process number (ISO 4063), a specification or a
    /// note; no tail when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
    /// The BUILD joint it was proposed for (`build_junctions`' id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint: Option<String>,
}

impl WeldSymbol {
    /// A symbol of one weld on the arrow side.
    pub fn arrow(side: WeldSide) -> Self {
        Self {
            arrow_side: Some(side),
            ..Self::default()
        }
    }

    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        if self.arrow_side.is_none() && self.other_side.is_none() {
            return Err(
                "a weld symbol has a weld on the arrow side, the other side or both".to_owned(),
            );
        }
        for side in [&self.arrow_side, &self.other_side].into_iter().flatten() {
            side.check()?;
        }
        if self.staggered && (self.arrow_side.is_none() || self.other_side.is_none()) {
            return Err("staggered welds are on both sides".to_owned());
        }
        if let Some(tail) = &self.tail
            && (tail.trim().is_empty() || tail.chars().count() > MAX_WELD_TEXT)
        {
            return Err(format!(
                "a weld symbol's tail has a text of 1 to {MAX_WELD_TEXT} characters"
            ));
        }
        if let Some(joint) = &self.joint
            && (joint.trim().is_empty()
                || joint.trim() != joint.as_str()
                || joint.chars().count() > MAX_WELD_TEXT)
        {
            return Err("a weld symbol's joint is a BUILD joint's key".to_owned());
        }
        Ok(())
    }

    /// Its words in the `drawing` query: each side's weld and sizes, then
    /// all around, field weld and the tail.
    pub fn label(&self) -> String {
        let number = |v: f64| {
            let text = format!("{v:.3}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        let side = |s: &WeldSide, which: &str| {
            let mut words = vec![s.symbol.words().to_owned()];
            if let Some(size) = s.size {
                let prefix = match (s.symbol, s.measure.unwrap_or_default()) {
                    (WeldKind::Fillet, FilletMeasure::Throat) => "a",
                    (WeldKind::Fillet, FilletMeasure::Leg) => "z",
                    _ => "",
                };
                let second = s
                    .leg2
                    .map(|leg| format!("×{}", number(leg)))
                    .unwrap_or_default();
                words.push(format!("{prefix}{}{second}", number(size)));
            }
            if let Some(p) = s.penetration {
                words.push(format!("s{}", number(p)));
            }
            match (s.count, s.length, s.pitch) {
                (count, Some(l), Some(p)) => words.push(format!(
                    "{}{}-{}",
                    count.map(|n| format!("{n}×")).unwrap_or_default(),
                    number(l),
                    number(p)
                )),
                (count, Some(l), None) => words.push(format!(
                    "{}{}",
                    count.map(|n| format!("{n}×")).unwrap_or_default(),
                    number(l)
                )),
                (Some(n), None, _) => words.push(format!("{n}×")),
                (None, None, _) => {}
            }
            format!("{} ({which})", words.join(" "))
        };
        let mut parts = Vec::new();
        if let Some(s) = &self.arrow_side {
            parts.push(side(s, "arrow side"));
        }
        if let Some(s) = &self.other_side {
            parts.push(side(s, "other side"));
        }
        if self.staggered {
            parts.push("staggered".to_owned());
        }
        if self.all_around {
            parts.push("all around".to_owned());
        }
        if self.field {
            parts.push("field weld".to_owned());
        }
        if let Some(tail) = &self.tail {
            parts.push(tail.trim().to_owned());
        }
        parts.join(" / ")
    }
}

/// An annotation on a view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewAnnotation {
    /// Unique among the drawing's annotations and text notes, from 1.
    pub id: u32,
    #[serde(rename = "type")]
    pub kind: AnnotationType,
    pub picks: Vec<ViewPick>,
    /// A linear dimension's (and an ordinate's: horizontal or vertical).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<Along>,
    /// A dimension line's place across it from its default one's anchor
    /// (paper mm, signed): a linear dimension's from the middle of its
    /// picks, an ordinate's from its origin, an angle's arc radius; the
    /// default (beyond the view's box) when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_offset: Option<f64>,
    /// The text's shift from its default place, paper mm (along and across
    /// a dimension line); a leader's text, a datum's square, a frame, a
    /// finish symbol from the arrow's point; a hole callout's on a circle
    /// seen end on from the circle's centre (`text_from_center`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_offset: Option<P2>,
    /// Where on the view (view mm) a leader's pick was clicked: its arrow
    /// points at the pick's point nearest it (not a hole callout's on a
    /// circle seen end on kept from its centre: `text_from_center`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<P2>,
    #[serde(default, skip_serializing_if = "AnnotationFormat::is_default")]
    pub format: AnnotationFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
    /// A note's text, lines split at `\n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A datum label's letter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<GeometricTolerance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<SurfaceFinish>,
    /// A weld symbol's welds, sizes and tail (mitcad#2350).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weld: Option<WeldSymbol>,
    /// A hole table's or a parts list's settings (its place on the sheet,
    /// columns, sort, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableSettings>,
    /// Its letters' height, paper mm: its own over the drawing's
    /// (mitcad#729); the drawing's (3.5 mm unless it has one) when left
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// How far a horizontal or vertical dimension's direction has turned
    /// with its view (degrees, counter-clockwise; mitcad#729): it keeps
    /// measuring along the same direction of the model when its view is
    /// rotated. None: along the view's x or y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f64>,
    /// Where a datum label's triangle, a frame's arrow or a surface
    /// finish's tip (mitcad#4109) sits along its pick (mitcad#1295), or a
    /// note's or a balloon's arrow once its tip was dragged (mitcad#3186):
    /// the fraction of the way from the pick's start,
    /// by its own direction (an edge from its start to its end, an arc
    /// from its first end to its second, a round face along its axis), 0
    /// to 1; so it keeps its place on the edge when the model or the view
    /// changes. None (older files, a point, a whole circle): the pick's
    /// point nearest `at`. A datum label on a straight edge may sit on the
    /// edge's line beyond its ends (below 0 or above 1, mitcad#1296): it
    /// then draws its own extension line; so may a frame's arrow, a
    /// surface finish symbol's tip and a weld symbol's arrow once slid
    /// there (mitcad#4170).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_along: Option<f64>,
    /// A datum label's terminator (mitcad#1296); left out: a dot on a
    /// face picked face on ([`ViewPick::on_face`]), else a triangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminator: Option<Terminator>,
    /// The model annotation it was kept from (mitcad#1406), by its name
    /// (`Distance1`): a copy the drawing owns, moved and edited without
    /// changing the model. While it is on a view of a sheet, the model's
    /// annotation is not brought into that sheet's views again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_from: Option<String>,
    /// A hole callout's text kept from its hole's centre (mitcad#2212):
    /// on a circle seen end on, `text_offset` is the leader's shoulder from
    /// the circle's centre and the arrow lands where the line from the
    /// shoulder to the centre crosses the circle. Unset (a callout written
    /// before, one kept from the model): `text_offset` is from where its
    /// arrow was (the circle's point nearest `at`, else its point at 0°),
    /// read so when laid out (the text stays where it was drawn, the arrow
    /// points at the centre) and stored from the centre at its next move.
    #[serde(default, skip_serializing_if = "is_false")]
    pub text_from_center: bool,
    /// Hidden on the sheet (mitcad#2620): kept with its picks and places,
    /// but not drawn, picked, exported or printed; shown again as it was.
    /// An annotation of a hidden view is not drawn either, whatever this.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Its own color on the sheet and in the exported files (mitcad#3188,
    /// every kind since mitcad#5680, [`AnnotationType::takes_color`]): its
    /// strokes, leaders, arrows and grid, and its texts while its
    /// `text_color` is Same as Color. None (Auto, older files, the model's
    /// annotations brought in): the sheet's own ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    /// Its texts' color apart from its lines (mitcad#5680,
    /// [`AnnotationType::takes_text_color`]): Auto (the sheet's ink) or a
    /// drafting color. None (Same as Color, older files): its `color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
    /// A center mark's or a centerline's ends moved by hand (mitcad#3466):
    /// how far each runs on beyond, or stops short of, where it would
    /// end. All zero (older files): where it always ended.
    #[serde(default, skip_serializing_if = "CenterReach::is_default")]
    pub reach: CenterReach,
    /// A center mark's or a centerline's pattern (mitcad#3466); None
    /// (Auto, older files): the drawing's, else long dash dotted (a small
    /// circle's cross continuous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<PenPattern>,
    /// An edge break symbol's type of edge and limits (ISO 13715,
    /// mitcad#3793).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_break: Option<EdgeBreak>,
    /// A linear (aligned too), a diameter's or an angle's arrows inside or
    /// outside by choice (mitcad#4120, [`AnnotationType::takes_arrows`]).
    /// None (Auto, older files): outside, pointing in, where the line is
    /// too short for two arrows (a circle's diameter too), else inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrows: Option<ArrowSide>,
    /// An angle's sector (mitcad#4500): of the four the lines of its two
    /// picks make, the one between the ray from their crossing towards
    /// its first pick's far end (`reverse_a`: away from it, along the
    /// line's extension beyond the crossing) and the ray towards its
    /// second pick's far end (`reverse_b`). Both false (older files): the
    /// sector towards both far ends, as always. Set by the placing click's
    /// sector and by Flip to Supplementary Angle; a drag keeps it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reverse_a: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reverse_b: bool,
    /// One end hidden (mitcad#5481, [`AnnotationType::takes_hide_end`]):
    /// its arrow and its extension line not drawn, its dimension line run
    /// from the other end's arrow to its value and 2 mm past it; its value
    /// the whole measure. The first or the second end by its picks' order
    /// (a radius seen from the side: its centre's end first, the rim's
    /// second; a diameter of a circle seen end on: the end away from its
    /// value first). None (older files): both ends shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_end: Option<DimensionEnd>,
    /// A radius seen from the side on the other half of its circle or its
    /// round face (mitcad#5481): its line from the axis to the rim the
    /// other way across, as its placing click or a drag across the axis
    /// puts it. False (older files): the half it was always drawn on; an
    /// arc seen from the side keeps its radius on a half the arc reaches,
    /// whatever this.
    #[serde(default, skip_serializing_if = "is_false")]
    pub other_half: bool,
    /// A note's text Bold, Italic or Underline (mitcad#5430); Normal (left
    /// out, older files) for every other annotation.
    #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
    pub style: TextStyle,
    /// A linear dimension's reference edge (mitcad#5429): the straight
    /// edge of its view whose direction it measures along (Parallel to
    /// Edge) or square to (Perpendicular to Edge), picked whole and found
    /// again on every draw, so the direction follows the model and the
    /// view. None (older files, every other direction).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<ViewPick>,
    /// Pitch Circle (mitcad#6706): a hole callout's line with the diameter
    /// of the circle its holes lie on (`@ Ø190 PCD`, under ASME `Ø190
    /// B.C.`), worked out on every draw; no line while they lie on none.
    /// False (older files): no such line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pitch_circle: bool,
    /// Angular Spacing (mitcad#6706): how its holes are spaced on that
    /// circle, on the same line (`EQSP` all the way round, `30°` between
    /// neighbors on a part of it). False (older files): not written.
    #[serde(default, skip_serializing_if = "is_false")]
    pub angular_spacing: bool,
    /// Inspection outline (mitcad#7749): a rounded capsule drawn around a
    /// dimension's value, its tolerance and its own texts, whatever the
    /// drawing's inspection balloons. False (older files): none.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inspection_outline: bool,
    /// A note's Width (mitcad#8119), paper mm: its typed lines are broken
    /// between words to fit it, its height growing with them. None (older
    /// files): as wide as its widest typed line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_width: Option<f64>,
    /// A note's Alignment (mitcad#8119): its lines at the left, in the
    /// middle or at the right of its text's box. None (Auto, older files):
    /// at the leader's end, left right of its arrow and right left of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<super::tables_def::CellAlign>,
}

impl ViewAnnotation {
    /// Its picks and then its reference edge, if it has one (mitcad#5429):
    /// every pick it keeps of the model.
    pub fn all_picks(&self) -> impl Iterator<Item = &ViewPick> {
        self.picks.iter().chain(self.reference.as_ref())
    }

    /// [`ViewAnnotation::all_picks`], to change in place (a body renamed,
    /// an occurrence path followed, a copy's ids).
    pub fn all_picks_mut(&mut self) -> impl Iterator<Item = &mut ViewPick> {
        self.picks.iter_mut().chain(self.reference.as_mut())
    }

    /// Why its reference edge (mitcad#5429) is not one it can keep, if it
    /// is not: one only with Parallel to Edge or Perpendicular to Edge, of
    /// a linear dimension, which needs one; a model edge picked whole.
    fn check_reference(&self) -> Result<(), String> {
        let by_edge = self.along.is_some_and(Along::by_edge);
        match (&self.reference, by_edge) {
            (None, false) => Ok(()),
            (None, true) => Err(
                "a dimension parallel or perpendicular to an edge needs that edge: pick a \
                 straight edge of its view"
                    .to_owned(),
            ),
            (Some(_), false) => Err(
                "only a dimension parallel or perpendicular to an edge keeps a reference edge"
                    .to_owned(),
            ),
            (Some(reference), true) => {
                if reference.point.is_some()
                    || reference.along.is_some()
                    || reference.crossing.is_some()
                    || reference.drawn.is_some()
                    || reference.extreme.is_some()
                    || reference.tangent.is_some()
                {
                    return Err(
                        "the reference edge is a straight edge of the model, picked whole"
                            .to_owned(),
                    );
                }
                reference.check()
            }
        }
    }
}

/// One end of a dimension (mitcad#5481): the first or the second, by its
/// picks' order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimensionEnd {
    First,
    Second,
}

impl DimensionEnd {
    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }
}

/// Why what is drawn takes no color of its own (mitcad#3188, mitcad#5680):
/// a line, an arc, a hatch or a text drawn in a view keeps the sheet's
/// ink with its pen.
pub const COLOR_TAKEN: &str = "only an annotation, a text on the sheet, a symbol or a table has a \
                               color of its own: a line, an arc, a hatch or a text drawn in a \
                               view keeps the sheet's ink";

/// Why an annotation takes no text color (mitcad#5680): it writes no text.
pub const TEXT_COLOR_TAKEN: &str = "a center mark, a centerline or an edge extension writes no \
                                    text: it has no text color of its own";

/// A drawing annotation's text color apart from its lines (mitcad#5680):
/// Auto, the sheet's ink, or one of the drafting colors
/// ([`AnnotationColor`]). Left out of an annotation (Same as Color, files
/// written before): its texts in its own color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextColor {
    Auto,
    Red,
    Yellow,
    Green,
    Cyan,
    Blue,
    Magenta,
    Gray,
}

impl TextColor {
    /// The drafting color it is, None for Auto.
    pub fn color(self) -> Option<AnnotationColor> {
        match self {
            Self::Auto => None,
            Self::Red => Some(AnnotationColor::Red),
            Self::Yellow => Some(AnnotationColor::Yellow),
            Self::Green => Some(AnnotationColor::Green),
            Self::Cyan => Some(AnnotationColor::Cyan),
            Self::Blue => Some(AnnotationColor::Blue),
            Self::Magenta => Some(AnnotationColor::Magenta),
            Self::Gray => Some(AnnotationColor::Gray),
        }
    }

    /// The ink of texts of an annotation of `color` and this text color
    /// (None: Same as Color): None for the sheet's ink.
    pub fn ink(text: Option<Self>, color: Option<AnnotationColor>) -> Option<AnnotationColor> {
        text.map_or(color, Self::color)
    }
}

/// Why an annotation hides none of its ends (mitcad#5481): its type, or a
/// radius of a circle seen end on, which has one end only.
pub const HIDE_END_TAKEN: &str = "only a linear or a diameter dimension, or a radius seen from the \
                                  side, hides one of its ends";

/// Why an annotation has no line of a pitch circle (mitcad#6706): its type.
pub const HOLE_CIRCLE_TAKEN: &str =
    "only a hole callout writes the pitch circle and the angular spacing of its holes";

/// Why an annotation has no inspection outline (mitcad#7749): its type.
pub const OUTLINE_TAKEN: &str = "only a dimension has an inspection outline around its value";

/// What takes a width and an alignment of its text (mitcad#8119).
pub const NOTE_BOX_TAKEN: &str =
    "only a note with a leader has a width and an alignment of its text";
/// The narrowest and the widest a note's text is made, paper mm
/// (mitcad#8119).
pub const MIN_NOTE_WIDTH: f64 = 5.0;
pub const MAX_NOTE_WIDTH: f64 = 1500.0;

/// Where a dimension's arrows are drawn (mitcad#4120): inside, between its
/// extension lines or a circle's rim, pointing out, or outside them,
/// pointing in, the dimension line run on beyond each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrowSide {
    Inside,
    Outside,
}

impl ArrowSide {
    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Inside => "inside",
            Self::Outside => "outside",
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// The most a center mark's or a centerline's end moves from where it
/// would end (mitcad#3466), paper mm.
pub const MAX_CENTER_REACH: f64 = 500.0;

/// How far a center mark's or a centerline's ends reach (mitcad#3466),
/// paper mm, each signed: positive runs it on beyond where it would end,
/// negative stops it short; zero ends it where it always ended (the
/// circle's rim, or the line's last pick, and 2.5 mm more). A line or an
/// arc takes `start` and `end` (its first and its second end: a
/// centerline's by its picks, an arc's counter-clockwise start and its
/// end, a round face's axis seen from the side from its start); a cross
/// the four arms on the sheet's axes it draws them along.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CenterReach {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub end: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub right: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub top: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bottom: f64,
    /// Link Ends: an edit of one end moves the opposite end on its axis
    /// by as much (the start with the end, left with right, top with
    /// bottom). Off by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub linked: bool,
}

impl CenterReach {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether every end ends where it always did (whether linked or not).
    pub fn is_zero(&self) -> bool {
        self.values().iter().all(|v| *v == 0.0)
    }

    /// Its six ends: start, end, left, right, top, bottom.
    pub fn values(&self) -> [f64; 6] {
        [
            self.start,
            self.end,
            self.left,
            self.right,
            self.top,
            self.bottom,
        ]
    }

    /// A cross's arm along this direction of the sheet.
    pub fn arm(&self, arm: MarkArm) -> f64 {
        match arm {
            MarkArm::Right => self.right,
            MarkArm::Up => self.top,
            MarkArm::Left => self.left,
            MarkArm::Down => self.bottom,
        }
    }

    /// Every end run on `more` further (a drawing's default reach,
    /// mitcad#3466).
    pub fn run_on(&self, more: f64) -> Self {
        Self {
            start: self.start + more,
            end: self.end + more,
            left: self.left + more,
            right: self.right + more,
            top: self.top + more,
            bottom: self.bottom + more,
            linked: self.linked,
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if self
            .values()
            .iter()
            .any(|v| !v.is_finite() || v.abs() > MAX_CENTER_REACH)
        {
            return Err(format!(
                "a center line's end moves at most {MAX_CENTER_REACH} mm either way"
            ));
        }
        Ok(())
    }
}

/// A drawing annotation's own color (mitcad#3188): one of the indexed
/// drafting colors, the same on the screen, in the print, the PDF and the
/// SVG ([`AnnotationColor::rgb`]) and as the color index of its layer in
/// the DXF and the DWG ([`AnnotationColor::index`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationColor {
    Red,
    Yellow,
    Green,
    Cyan,
    Blue,
    Magenta,
    Gray,
}

impl AnnotationColor {
    /// Every color, in the order the panel lists them.
    pub const ALL: [Self; 7] = [
        Self::Red,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Magenta,
        Self::Gray,
    ];

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Magenta => "magenta",
            Self::Gray => "gray",
        }
    }

    /// Its color index in a DXF or DWG file: the standard indices 1 to 6
    /// and 8.
    pub fn index(self) -> i16 {
        match self {
            Self::Red => 1,
            Self::Yellow => 2,
            Self::Green => 3,
            Self::Cyan => 4,
            Self::Blue => 5,
            Self::Magenta => 6,
            Self::Gray => 8,
        }
    }

    /// Its sRGB color (0 to 1 each): the true color of its index.
    pub fn rgb(self) -> [f64; 3] {
        match self {
            Self::Red => [1.0, 0.0, 0.0],
            Self::Yellow => [1.0, 1.0, 0.0],
            Self::Green => [0.0, 1.0, 0.0],
            Self::Cyan => [0.0, 1.0, 1.0],
            Self::Blue => [0.0, 0.0, 1.0],
            Self::Magenta => [1.0, 0.0, 1.0],
            Self::Gray => [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0],
        }
    }

    /// Its sRGB color as `#rrggbb`.
    pub fn hex(self) -> &'static str {
        match self {
            Self::Red => "#ff0000",
            Self::Yellow => "#ffff00",
            Self::Green => "#00ff00",
            Self::Cyan => "#00ffff",
            Self::Blue => "#0000ff",
            Self::Magenta => "#ff00ff",
            Self::Gray => "#808080",
        }
    }
}

/// A text note on the sheet, without a leader; or a surface finish symbol
/// of the sheet (`finish`, mitcad#4170: a general requirement, a legend's
/// symbol), its root at `at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetNote {
    /// Unique among the drawing's annotations and text notes.
    pub id: u32,
    /// Lines split at `\n`; none for a surface finish symbol.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Where its first line starts on the sheet, mm; a surface finish
    /// symbol's root.
    pub at: P2,
    /// Its letters' height, mm (3.5 when left out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// A surface finish symbol of the sheet (mitcad#4170): upright, or
    /// turned by its rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<SurfaceFinish>,
    /// Its text Bold, Italic or Underline (mitcad#5430); Normal when left
    /// out.
    #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
    pub style: TextStyle,
    /// A custom table of the sheet (mitcad#5430): its upper left corner at
    /// `at`, its cells' letters `height` high; no text of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<CustomTable>,
    /// A page of the Notebook on the sheet (mitcad#8137): its frame's upper
    /// left corner at `at`; no text of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notebook_page: Option<PlacedPage>,
    /// Its own color (mitcad#5680): a text's letters, a surface finish
    /// symbol's lines, a table's grid; its texts too while `text_color`
    /// is Same as Color. None (Auto, older files): the sheet's ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    /// Its texts' color apart from its lines (mitcad#5680): a surface
    /// finish symbol's requirement, a table's cells' texts, a text's
    /// letters. None (Same as Color, older files): its `color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
}

impl SheetNote {
    /// A text note there, Normal, its height the drawing's.
    pub fn text(id: u32, text: impl Into<String>, at: P2) -> Self {
        Self {
            id,
            text: text.into(),
            at,
            height: None,
            finish: None,
            style: TextStyle::NORMAL,
            table: None,
            notebook_page: None,
            color: None,
            text_color: None,
        }
    }

    pub fn check(&self) -> Result<(), String> {
        let at = format!("note {}", self.id);
        if let Some(page) = &self.notebook_page {
            let at = format!("page on the sheet {}", self.id);
            if !self.text.is_empty() || self.finish.is_some() || self.table.is_some() {
                return Err(format!("{at}: it shows its page, no text of its own"));
            }
            page.check().map_err(|e| format!("{at}: {e}"))?;
        } else if let Some(table) = &self.table {
            let at = format!("table {}", self.id);
            if !self.text.is_empty() || self.finish.is_some() || !self.style.is_normal() {
                return Err(format!(
                    "{at}: a table has its cells' texts and styles, no text or style of its own"
                ));
            }
            table.check().map_err(|e| format!("{at}: {e}"))?;
        } else if let Some(finish) = &self.finish {
            let at = format!("surface finish symbol {}", self.id);
            if !self.text.is_empty() {
                return Err(format!(
                    "{at}: a surface finish symbol has no text of its own: its requirement is \
                     written over it"
                ));
            }
            if !self.style.is_normal() {
                return Err(format!(
                    "{at}: only a note, a text, a title block field or a table's cell has a style \
                     of its own"
                ));
            }
            if finish.stand.is_some() {
                return Err(format!(
                    "{at}: a surface finish symbol on the sheet stands upright or at its \
                     rotation: it has no edge to stand square to"
                ));
            }
            finish.check().map_err(|e| format!("{at}: {e}"))?;
        } else if self.text.trim().is_empty() {
            return Err(format!("{at}: a note needs a text"));
        }
        if !self.at.iter().all(|v| v.is_finite()) {
            return Err(format!("{at}: its place is not a point"));
        }
        if let Some(h) = self.height
            && !(h.is_finite() && h > 0.0)
        {
            return Err(format!("{at}: its height is more than 0"));
        }
        Ok(())
    }
}

impl ViewAnnotation {
    /// An annotation of this type on these picks, every other field left
    /// to its default.
    pub fn new(id: u32, kind: AnnotationType, picks: Vec<ViewPick>) -> Self {
        Self {
            id,
            kind,
            picks,
            along: None,
            line_offset: None,
            text_offset: None,
            at: None,
            format: AnnotationFormat::default(),
            tolerance: None,
            text: None,
            letter: None,
            frame: None,
            finish: None,
            weld: None,
            table: None,
            height: None,
            turn: None,
            tip_along: None,
            terminator: None,
            kept_from: None,
            text_from_center: false,
            hidden: false,
            color: None,
            text_color: None,
            reach: CenterReach::default(),
            pattern: None,
            edge_break: None,
            arrows: None,
            reverse_a: false,
            reverse_b: false,
            hide_end: None,
            other_half: false,
            style: TextStyle::NORMAL,
            reference: None,
            pitch_circle: false,
            angular_spacing: false,
            inspection_outline: false,
            text_width: None,
            text_align: None,
        }
    }

    /// Whether its value has an inspection outline (mitcad#7749), where its
    /// kind shows a measured value.
    pub fn outlined(&self) -> bool {
        self.inspection_outline && self.kind.is_dimension()
    }

    /// The end it hides (mitcad#5481), where its kind takes one.
    pub fn hidden_end(&self) -> Option<DimensionEnd> {
        self.hide_end.filter(|_| self.kind.takes_hide_end())
    }

    /// Whether it takes a reach and a pattern of its own (mitcad#3466): a
    /// center mark or a centerline added by hand.
    pub fn takes_reach(&self) -> bool {
        matches!(
            self.kind,
            AnnotationType::CenterMark | AnnotationType::Centerline
        )
    }

    /// As its drawing draws it (mitcad#3466): a center mark's or a
    /// centerline's pattern the drawing's when it has none of its own
    /// (Auto), and its ends run on by the drawing's reach; anything else as
    /// it is.
    pub fn with_drawing_defaults(
        &self,
        defaults: &super::def::DrawingDefaults,
    ) -> std::borrow::Cow<'_, Self> {
        let more = defaults.center_reach.unwrap_or(0.0);
        let pattern = self.pattern.or(defaults.center_pattern);
        if !self.takes_reach() || (more == 0.0 && pattern == self.pattern) {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut drawn = self.clone();
        drawn.reach = self.reach.run_on(more);
        drawn.pattern = pattern;
        std::borrow::Cow::Owned(drawn)
    }

    /// Whether its arrows go outside, pointing in (mitcad#4120): by its own
    /// choice where its kind takes one, else as `auto` says (the layout's
    /// rule: a line too short for two arrows).
    pub fn outside_arrows(&self, auto: bool) -> bool {
        match self.arrows.filter(|_| self.kind.takes_arrows()) {
            Some(ArrowSide::Outside) => true,
            Some(ArrowSide::Inside) => false,
            None => auto,
        }
    }

    /// A datum label's terminator: its own, else a dot on a face picked
    /// face on and a triangle on anything else (mitcad#1296).
    pub fn terminator(&self) -> Terminator {
        self.terminator.unwrap_or_else(|| {
            if self.picks.first().is_some_and(|p| p.on_face.is_some()) {
                Terminator::Dot
            } else {
                Terminator::Triangle
            }
        })
    }

    /// Why it cannot be kept, if it cannot (not its geometry).
    pub fn check(&self) -> Result<(), String> {
        let at = format!("annotation {}", self.id);
        self.check_fields(self.picks.len())
            .map_err(|e| format!("{at}: {e}"))
    }

    /// [`ViewAnnotation::check`] of one whose picks are kept elsewhere
    /// (mitcad#5553: an annotation of what is drawn on the sheet keeps its
    /// own, [`super::drawn_def::DrawnPick`]): `picks` of them, none of its
    /// own.
    pub fn check_with_picks(&self, picks: usize) -> Result<(), String> {
        let at = format!("annotation {}", self.id);
        if !self.picks.is_empty() || self.reference.is_some() {
            return Err(format!(
                "{at}: an annotation of what is drawn on the sheet has no picks of the model"
            ));
        }
        // A balloon of what is drawn keeps its number as its text, as no
        // component gives it one (mitcad#5682).
        if self.kind == AnnotationType::Balloon
            && let Some(number) = &self.text
        {
            if number.trim().is_empty() {
                return Err(format!("{at}: a balloon's number is not blank"));
            }
            let mut rest = self.clone();
            rest.text = None;
            return rest.check_fields(picks).map_err(|e| format!("{at}: {e}"));
        }
        self.check_fields(picks).map_err(|e| format!("{at}: {e}"))
    }

    fn check_fields(&self, picks: usize) -> Result<(), String> {
        // Whole messages (mitcad#3077): the annotation's kind is no word
        // put in as a value ("this kind of annotation", the panel shows
        // which); one for one pick and for several, the count a plural
        // template's (mitcad#3005).
        let kind = self.kind;
        // Bold, Italic and Underline (mitcad#5430): a note's text.
        if !self.style.is_normal() && kind != AnnotationType::Note {
            return Err(
                "only a note, a text, a title block field or a table's cell has a style of its \
                 own"
                .to_owned(),
            );
        }
        // A color of its own (mitcad#3188, every kind since mitcad#5680).
        if self.color.is_some() && !kind.takes_color() {
            return Err(COLOR_TAKEN.to_owned());
        }
        // Its texts' color (mitcad#5680): what writes a text.
        if self.text_color.is_some() && !kind.takes_text_color() {
            return Err(TEXT_COLOR_TAKEN.to_owned());
        }
        // Its arrows inside or outside by choice (mitcad#4120).
        if self.arrows.is_some() && !kind.takes_arrows() {
            return Err(
                "only a linear, a diameter or an angle dimension has its arrows inside or \
                 outside by choice"
                    .to_owned(),
            );
        }
        // One end hidden (mitcad#5481); a radius seen end on is refused
        // where its view is known.
        if self.hide_end.is_some() && !kind.takes_hide_end() {
            return Err(HIDE_END_TAKEN.to_owned());
        }
        // A radius on the other half of its circle (mitcad#5481).
        if self.other_half && kind != AnnotationType::Radius {
            return Err(
                "only a radius dimension seen from the side lies on either half of its circle"
                    .to_owned(),
            );
        }
        // The line of the circle its holes lie on (mitcad#6706).
        if (self.pitch_circle || self.angular_spacing) && kind != AnnotationType::HoleCallout {
            return Err(HOLE_CIRCLE_TAKEN.to_owned());
        }
        // An outline around its value (mitcad#7749).
        if self.inspection_outline && !kind.is_dimension() {
            return Err(OUTLINE_TAKEN.to_owned());
        }
        // A note's width and alignment (mitcad#8119).
        if (self.text_width.is_some() || self.text_align.is_some()) && kind != AnnotationType::Note
        {
            return Err(NOTE_BOX_TAKEN.to_owned());
        }
        if let Some(width) = self.text_width
            && !(MIN_NOTE_WIDTH..=MAX_NOTE_WIDTH).contains(&width)
        {
            return Err(format!(
                "a note's width is {MIN_NOTE_WIDTH} to {MAX_NOTE_WIDTH} mm"
            ));
        }
        // An angle's sector (mitcad#4500).
        if (self.reverse_a || self.reverse_b) && kind != AnnotationType::Angle {
            return Err("only an angle dimension measures another corner of its lines".to_owned());
        }
        // A line drawn in the view or an edge extension's line as a
        // reference (mitcad#4500): what an angle measures from; a line
        // drawn in the view also what a linear dimension measures from or
        // to, and its ends points a linear or an ordinate dimension
        // measures from (mitcad#5003). A circle or an arc drawn in the view
        // is measured by a radius or a diameter, and from its centre, which
        // it stands for whole, by a linear or an ordinate dimension
        // (mitcad#6705).
        let sheet_line_taken = |p: &ViewPick| match p.drawn {
            Some(Drawn::ViewArc { .. }) => {
                matches!(kind, AnnotationType::Linear | AnnotationType::Ordinate)
                    || (matches!(kind, AnnotationType::Radius | AnnotationType::Diameter)
                        && p.point.is_none()
                        && p.extreme.is_none())
            }
            Some(Drawn::ViewLine { .. }) if is_view_line_end(p) => {
                matches!(kind, AnnotationType::Linear | AnnotationType::Ordinate)
            }
            Some(Drawn::ViewLine { .. }) => {
                matches!(kind, AnnotationType::Angle | AnnotationType::Linear)
            }
            _ => kind == AnnotationType::Angle || !p.drawn_sheet_line(),
        };
        if let Some(p) = self.picks.iter().find(|p| !sheet_line_taken(p)) {
            return Err(if is_view_arc(p) && p.point.is_some() {
                "the center of a circle or an arc drawn in the view is a point a linear or an \
                 ordinate dimension measures from"
                    .to_owned()
            } else if is_view_arc(p) && p.extreme.is_some() {
                "a tangent point of a circle or an arc drawn in the view is a point a linear or \
                 an ordinate dimension measures from"
                    .to_owned()
            } else if is_view_arc(p) {
                "a circle or an arc drawn in the view is a reference of a radius, a diameter, a \
                 linear or an ordinate dimension only"
                    .to_owned()
            } else if is_view_line_end(p) {
                "the end of a line drawn in the view is a point a linear or an ordinate \
                 dimension measures from"
                    .to_owned()
            } else if matches!(p.drawn, Some(Drawn::ViewLine { .. })) {
                "a line drawn in the view is a reference of an angle or a linear dimension only"
                    .to_owned()
            } else {
                "a line drawn in the view or an edge extension's line is a reference of an \
                 angle dimension only"
                    .to_owned()
            });
        }
        // A point along a centre line (mitcad#5003) is what a line or an
        // arc drawn in the view refers to, not an annotation's pick.
        if self.picks.iter().any(|p| p.along.is_some()) {
            return Err(
                "a point along a center line is what a line drawn in the view refers to, not a \
                 pick of an annotation"
                    .to_owned(),
            );
        }
        // Its own reach and pattern (mitcad#3466).
        if !self.takes_reach() && (!self.reach.is_default() || self.pattern.is_some()) {
            return Err(
                "only a center mark or a centerline has ends and a pattern of its own".to_owned(),
            );
        }
        self.reach.check()?;
        let (least, most) = kind.picks();
        if !(least..=most).contains(&picks) {
            let plural_count = least;
            return Err(if least == 1 && most == 1 {
                "this kind of annotation takes 1 pick".to_owned()
            } else if least == most {
                format!("this kind of annotation takes {plural_count} picks")
            } else {
                format!("this kind of annotation takes {least} to {most} picks")
            });
        }
        for pick in &self.picks {
            pick.check()?;
        }
        // The near or the far side of a round (mitcad#7829) follows the
        // direction a linear dimension measures along.
        if kind != AnnotationType::Linear && self.picks.iter().any(|p| p.tangent.is_some()) {
            return Err(
                "a near or a far side of a circle, an arc or a round face is measured by a \
                 linear dimension between two picks"
                    .to_owned(),
            );
        }
        if !kind.takes_drawn() && self.picks.iter().any(|p| p.drawn.is_some()) {
            return Err(
                "this kind of annotation is of the model's edges and faces, not of a \
                 center line or a center pattern's circle"
                    .to_owned(),
            );
        }
        // A thread's lines (mitcad#4573) are measured across, as its
        // major diameter.
        if kind != AnnotationType::Diameter
            && self
                .picks
                .iter()
                .any(|p| matches!(p.drawn, Some(Drawn::Thread)))
        {
            return Err("a thread's lines are measured by a diameter dimension".to_owned());
        }
        // The line across a thread's end (mitcad#5472) is a straight line:
        // a linear dimension or an angle measures from it.
        if !matches!(kind, AnnotationType::Linear | AnnotationType::Angle)
            && self
                .picks
                .iter()
                .any(|p| matches!(p.drawn, Some(Drawn::ThreadEnd { .. })))
        {
            return Err(
                "the line across a thread's end is measured by a linear dimension or an angle"
                    .to_owned(),
            );
        }
        // The crossing of an edge extension's lines is a point
        // (mitcad#4117): what measures from or to points takes it.
        if matches!(
            kind,
            AnnotationType::Angle | AnnotationType::Radius | AnnotationType::Diameter
        ) && self
            .picks
            .iter()
            .any(|p| matches!(p.drawn, Some(Drawn::EdgeExtension { .. })))
        {
            return Err(
                "where an edge extension's lines cross is a point: an angle, a radius or a \
                 diameter does not measure to it"
                    .to_owned(),
            );
        }
        // Where two edges cross (mitcad#4626) is a point a linear or an
        // ordinate dimension measures from, a baseline's and a chain's
        // too.
        if !matches!(kind, AnnotationType::Linear | AnnotationType::Ordinate)
            && self.picks.iter().any(|p| p.crossing.is_some())
        {
            return Err(
                "where two edges cross is a point a linear or an ordinate dimension measures \
                 from"
                    .to_owned(),
            );
        }
        // The end of a center mark's line or of a centerline (mitcad#4289)
        // is a point a linear or an ordinate dimension measures from.
        if !matches!(kind, AnnotationType::Linear | AnnotationType::Ordinate)
            && self.picks.iter().any(is_center_end)
        {
            return Err(
                "the end of a center mark or a centerline is a point a linear or an ordinate \
                 dimension measures from"
                    .to_owned(),
            );
        }
        match (kind, self.along) {
            (AnnotationType::Linear, None) => {
                return Err("a linear dimension measures along a direction".to_owned());
            }
            (
                AnnotationType::Ordinate,
                None | Some(Along::Aligned | Along::ParallelToEdge | Along::PerpendicularToEdge),
            ) => {
                return Err("an ordinate dimension measures along the view's x or y".to_owned());
            }
            (AnnotationType::Linear | AnnotationType::Ordinate, Some(_)) | (_, None) => {}
            (_, Some(_)) => {
                return Err("this kind of annotation has no direction to measure along".to_owned());
            }
        }
        // A reference edge with Parallel to Edge or Perpendicular to Edge
        // (mitcad#5429).
        self.check_reference()?;
        if let Some(offset) = self.line_offset
            && !offset.is_finite()
        {
            return Err("the line's offset is a number".to_owned());
        }
        if self
            .text_offset
            .is_some_and(|o| o.iter().any(|v| !v.is_finite()))
            || self.at.is_some_and(|o| o.iter().any(|v| !v.is_finite()))
        {
            return Err("a place is two numbers".to_owned());
        }
        if let Some(t) = self.tip_along {
            match kind {
                // On the edge's line beyond its ends too (mitcad#1296); a
                // frame's arrow, a finish symbol's tip and a weld symbol's
                // arrow as well (mitcad#4170).
                AnnotationType::Datum
                | AnnotationType::Frame
                | AnnotationType::Finish
                | AnnotationType::Weld
                    if !t.is_finite() =>
                {
                    return Err("a place along an edge is a number".to_owned());
                }
                AnnotationType::Datum
                | AnnotationType::Frame
                | AnnotationType::Finish
                | AnnotationType::Weld => {}
                // A note's and a balloon's arrow slid along its pick
                // (mitcad#3186) stays on it (a frame's and a surface
                // finish's, kept since mitcad#4109, may run on: above).
                AnnotationType::Note | AnnotationType::Balloon if !(0.0..=1.0).contains(&t) => {
                    return Err("a place along an edge is a fraction from 0 to 1".to_owned());
                }
                AnnotationType::Note | AnnotationType::Balloon => {}
                _ => return Err("this kind of annotation has no place along its edge".to_owned()),
            }
        }
        if self.terminator.is_some() && kind != AnnotationType::Datum {
            return Err("only a datum label has a terminator".to_owned());
        }
        if self.text_from_center && kind != AnnotationType::HoleCallout {
            return Err(
                "this kind of annotation keeps its text from its arrow: a hole callout \
                 keeps it from its hole's center"
                    .to_owned(),
            );
        }
        if kind.is_dimension() {
            crate::document::check_format(&self.format)?;
            if let Some(tolerance) = &self.tolerance {
                crate::document::check_tolerance(tolerance, kind.measure_kind())?;
            }
        } else if kind == AnnotationType::HoleCallout {
            // Its own texts before, after and in place of the hole's lines
            // (mitcad#2054); the hole's sizes are written as the model's
            // callout writes them.
            if self.format.decimals.is_some()
                || self.format.prefix.is_some()
                || self.tolerance.is_some()
            {
                return Err(
                    "a hole callout takes texts before, after or in place of its lines: no \
                     decimals, prefix or tolerance"
                        .to_owned(),
                );
            }
        } else if !self.format.is_default() || self.tolerance.is_some() {
            return Err("this kind of annotation has no value's format or tolerance".to_owned());
        }
        if self.text.is_some() != (kind == AnnotationType::Note) {
            return Err(if kind == AnnotationType::Note {
                "a note needs a text".to_owned()
            } else {
                "this kind of annotation has no text of its own".to_owned()
            });
        }
        if let Some(text) = &self.text
            && text.trim().is_empty()
        {
            return Err("a note needs a text".to_owned());
        }
        match (&self.letter, kind) {
            (Some(letter), AnnotationType::Datum) => {
                if datum_letter(letter)? != *letter {
                    return Err("a datum's letter is written without spaces".to_owned());
                }
            }
            (None, AnnotationType::Datum) => return Err("a datum needs its letter".to_owned()),
            (Some(_), _) => return Err("only a datum has a letter".to_owned()),
            (None, _) => {}
        }
        match (&self.frame, kind) {
            (Some(frame), AnnotationType::Frame) => crate::document::check_frame(frame)?,
            (None, AnnotationType::Frame) => {
                return Err("a feature control frame needs its tolerance".to_owned());
            }
            (Some(_), _) => {
                return Err("only a feature control frame has a geometric tolerance".to_owned());
            }
            (None, _) => {}
        }
        if self.finish.is_some() && kind != AnnotationType::Finish {
            return Err("only a surface finish symbol has a finish".to_owned());
        }
        if let Some(finish) = &self.finish {
            finish.check()?;
        }
        match (&self.weld, kind) {
            (Some(weld), AnnotationType::Weld) => weld.check()?,
            (None, AnnotationType::Weld) => {
                return Err("a weld symbol needs its welds".to_owned());
            }
            (Some(_), _) => return Err("only a weld symbol has welds".to_owned()),
            (None, _) => {}
        }
        // An edge break symbol's type of edge and limits (mitcad#3793).
        match (&self.edge_break, kind) {
            (Some(edge), AnnotationType::EdgeBreak) => edge.check()?,
            (None, AnnotationType::EdgeBreak) => {
                return Err("an edge break symbol needs its type of edge".to_owned());
            }
            (Some(_), _) => {
                return Err("only an edge break symbol has a type of edge and limits".to_owned());
            }
            (None, _) => {}
        }
        match (&self.table, kind.is_table()) {
            (Some(table), true) if kind == AnnotationType::BendTable => table.check_bends()?,
            (Some(table), true) => table.check(kind == AnnotationType::HoleTable)?,
            (None, true) => {
                return Err(match kind {
                    AnnotationType::HoleTable => "a hole table needs its place on the sheet",
                    AnnotationType::BendTable => "a bend table needs its place on the sheet",
                    _ => "a parts list needs its place on the sheet",
                }
                .to_owned());
            }
            (Some(_), false) => return Err("this kind of annotation is no table".to_owned()),
            (None, false) => {}
        }
        if let Some(height) = self.height {
            check_height(height)?;
        }
        if let Some(turn) = self.turn {
            let measured = matches!(kind, AnnotationType::Linear | AnnotationType::Ordinate)
                && matches!(self.along, Some(Along::Horizontal | Along::Vertical));
            if !measured {
                return Err(
                    "only a horizontal or vertical dimension turns with its view".to_owned(),
                );
            }
            if !turn.is_finite() {
                return Err("a turn is a number of degrees".to_owned());
            }
        }
        if let Some(from) = &self.kept_from
            && (from.trim().is_empty() || from.trim() != from.as_str())
        {
            return Err("a model annotation is named without spaces around".to_owned());
        }
        Ok(())
    }
}

/// Why letters cannot be this high, if they cannot (mitcad#729).
#[doc(hidden)]
pub fn check_height(height: f64) -> Result<(), String> {
    if height.is_finite() && height > 0.0 && height <= MAX_TEXT_HEIGHT {
        Ok(())
    } else {
        Err(format!(
            "letters are more than 0 and at most {MAX_TEXT_HEIGHT} mm high"
        ))
    }
}

// --- Lines, arcs and texts drawn outside the model (mitcad#729) ------------

/// How wide a line or an arc drawn outside the model is (mitcad#1447):
/// ISO 128's narrow, wide and extra wide lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenWidth {
    /// Narrow, as dimension lines.
    #[default]
    Thin,
    /// Wide, as visible edges.
    Thick,
    /// Extra wide, twice the wide line (mitcad#1402).
    ExtraThick,
}

/// How a line or an arc drawn outside the model is broken (mitcad#1447).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenPattern {
    /// Unbroken.
    #[default]
    Continuous,
    /// Dashed, as hidden edges.
    Dashed,
    /// Long dash dotted, as centre lines.
    Chain,
    /// Long dash double dotted (ISO 128 type 05, the phantom line,
    /// mitcad#1546), as adjacent parts and other positions.
    Phantom,
    /// Dotted (ISO 128 type 07, mitcad#5811).
    Dotted,
    /// Dash dotted, short dashes (ISO 128 type 10, mitcad#5811).
    DashDotted,
}

/// The pen of a line or an arc drawn on a sheet or in a view: any width
/// with any pattern (mitcad#1447; one pen of five before).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SketchPen {
    pub width: PenWidth,
    pub pattern: PenPattern,
}

/// A pen by the one name commands and files gave it before mitcad#1447
/// (`pen`), still taken, and still written where it says exactly what the
/// pen is: `thin`, `thick` and `extra_thick` continuous, `hidden` thin and
/// dashed, `chain` thin and long dash dotted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SketchPenName {
    Thin,
    Thick,
    ExtraThick,
    Hidden,
    Chain,
}

impl From<SketchPenName> for SketchPen {
    fn from(name: SketchPenName) -> Self {
        let (width, pattern) = match name {
            SketchPenName::Thin => (PenWidth::Thin, PenPattern::Continuous),
            SketchPenName::Thick => (PenWidth::Thick, PenPattern::Continuous),
            SketchPenName::ExtraThick => (PenWidth::ExtraThick, PenPattern::Continuous),
            SketchPenName::Hidden => (PenWidth::Thin, PenPattern::Dashed),
            SketchPenName::Chain => (PenWidth::Thin, PenPattern::Chain),
        };
        Self { width, pattern }
    }
}

impl SketchPen {
    pub const fn new(width: PenWidth, pattern: PenPattern) -> Self {
        Self { width, pattern }
    }

    /// Its name from before mitcad#1447, when one says exactly what it is.
    pub fn name(self) -> Option<SketchPenName> {
        match (self.width, self.pattern) {
            (PenWidth::Thin, PenPattern::Continuous) => Some(SketchPenName::Thin),
            (PenWidth::Thick, PenPattern::Continuous) => Some(SketchPenName::Thick),
            (PenWidth::ExtraThick, PenPattern::Continuous) => Some(SketchPenName::ExtraThick),
            (PenWidth::Thin, PenPattern::Dashed) => Some(SketchPenName::Hidden),
            (PenWidth::Thin, PenPattern::Chain) => Some(SketchPenName::Chain),
            (PenWidth::Thick | PenWidth::ExtraThick, PenPattern::Dashed | PenPattern::Chain)
            | (_, PenPattern::Phantom | PenPattern::Dotted | PenPattern::DashDotted) => None,
        }
    }

    /// This pen changed as a command or a file gives it: a `pen` name sets
    /// both parts, then `width` and `pattern` set their own.
    pub fn chosen(
        self,
        name: Option<SketchPenName>,
        width: Option<PenWidth>,
        pattern: Option<PenPattern>,
    ) -> Self {
        let mut pen = name.map_or(self, Self::from);
        if let Some(width) = width {
            pen.width = width;
        }
        if let Some(pattern) = pattern {
            pen.pattern = pattern;
        }
        pen
    }

    /// Its fields in a file: none for the default thin continuous pen, its
    /// old `pen` name where one says exactly what it is (so that a file of
    /// those pens is written as before mitcad#1447), else `width` and
    /// `pattern`.
    fn file_fields(self) -> (Option<SketchPenName>, Option<PenWidth>, Option<PenPattern>) {
        match self.name() {
            Some(SketchPenName::Thin) => (None, None, None),
            Some(name) => (Some(name), None, None),
            None => (None, Some(self.width), Some(self.pattern)),
        }
    }
}

/// A line, an arc or a text drawn on a sheet (sheet mm) or in a view (the
/// view's coordinates, model mm, so that it moves, scales and turns with
/// the view), outside the model. A text on a sheet is a [`SheetNote`].
/// Its id is one of the drawing's annotation ids. Its file form:
/// `SketchItemFile` below.
///
/// In a view a line's or an arc's points may refer to points of the model
/// the view sees (mitcad#3323): `refs`, one per point (a line's `from` and
/// `to`, an arc's centre, start and end), each the [`ViewPick`] of an
/// edge's end, a straight edge's middle or a circle's centre its click
/// snapped to, or none; empty when none refers. Its points keep where it
/// was drawn; on every draw each reference is found again and the item
/// drawn there. A hatch (mitcad#3323) fills the closed area of the view
/// around its point.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchItem {
    Line {
        id: u32,
        from: P2,
        to: P2,
        pen: SketchPen,
        /// Empty, or the references of `from` and `to`.
        refs: Vec<Option<ViewPick>>,
        /// A side of a drawn rectangle (mitcad#5357): the rectangle's id,
        /// its first side's. Its four sides, in the order of their ids,
        /// each start where the one before ends; the rectangle is edited
        /// and selected as one while all four are there. None for a line
        /// drawn alone (and a rectangle drawn before mitcad#5357).
        rectangle: Option<u32>,
    },
    /// Counter-clockwise from `start` to `end` (radians; `end` - `start`
    /// up to a whole turn).
    Arc {
        id: u32,
        center: P2,
        radius: f64,
        start: f64,
        end: f64,
        pen: SketchPen,
        /// Empty, or the references of its centre, its start point and
        /// its end point.
        refs: Vec<Option<ViewPick>>,
    },
    /// Lines split at `\n`, the first one starting at `at`.
    Text {
        id: u32,
        text: String,
        at: P2,
        /// Its letters' height, paper mm; the drawing's when left out.
        height: Option<f64>,
        /// Bold, Italic or Underline (mitcad#5430).
        style: TextStyle,
    },
    /// Hatching of the closed area of its view around `at` (mitcad#3323):
    /// the area the view's visible edges and its own lines and arcs bound,
    /// its holes left out, found again on every draw.
    Hatch {
        id: u32,
        at: P2,
        angle: HatchAngle,
        /// Between its lines, paper mm.
        spacing: f64,
    },
}

/// The spacing of a hatch drawn in a view when none is given, paper mm:
/// section hatching's plain one (mitcad#3323).
pub const DRAWN_HATCH_SPACING: f64 = 2.5;

fn hatch_spacing() -> f64 {
    DRAWN_HATCH_SPACING
}

/// The references of a line's or an arc's points in its file form: each
/// written when there is one.
fn ref_at(refs: &[Option<ViewPick>], i: usize) -> Option<ViewPick> {
    refs.get(i).cloned().flatten()
}

/// The references read from a file: empty when none refers.
fn refs_of(refs: Vec<Option<ViewPick>>) -> Vec<Option<ViewPick>> {
    if refs.iter().all(Option::is_none) {
        Vec::new()
    } else {
        refs
    }
}

/// A [`SketchItem`] as files and the `drawing` query hold it: a line's or
/// an arc's pen left out when thin and continuous, by its old `pen` name
/// where one says exactly what it is (files of those pens are written as
/// before mitcad#1447), else as `width` and `pattern`. Read: `pen` sets
/// both, then `width` and `pattern` their own.
// Made from an item or read and gone with it: one value, so boxed
// references (mitcad#3323) would save nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum SketchItemFile {
    Line {
        id: u32,
        from: P2,
        to: P2,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pen: Option<SketchPenName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<PenWidth>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<PenPattern>,
        /// What its ends refer to (mitcad#3323), each left out when none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_ref: Option<ViewPick>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_ref: Option<ViewPick>,
        /// The rectangle it is a side of (mitcad#5357), left out when none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rectangle: Option<u32>,
    },
    Arc {
        id: u32,
        center: P2,
        radius: f64,
        start: f64,
        end: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pen: Option<SketchPenName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<PenWidth>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<PenPattern>,
        /// What its centre, start and end refer to (mitcad#3323), each
        /// left out when none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        center_ref: Option<ViewPick>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_ref: Option<ViewPick>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_ref: Option<ViewPick>,
    },
    Text {
        id: u32,
        text: String,
        at: P2,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f64>,
        #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
        style: TextStyle,
    },
    /// A hatch in a view (mitcad#3323): its point, angle (45 or 135) and
    /// spacing (paper mm); section hatching's 45 and 2.5 when left out.
    Hatch {
        id: u32,
        at: P2,
        #[serde(default)]
        angle: HatchAngle,
        #[serde(default = "hatch_spacing")]
        spacing: f64,
    },
}

impl From<&SketchItem> for SketchItemFile {
    fn from(item: &SketchItem) -> Self {
        match item {
            SketchItem::Line {
                id,
                from,
                to,
                pen,
                refs,
                rectangle,
            } => {
                let (name, width, pattern) = pen.file_fields();
                Self::Line {
                    id: *id,
                    from: *from,
                    to: *to,
                    pen: name,
                    width,
                    pattern,
                    from_ref: ref_at(refs, 0),
                    to_ref: ref_at(refs, 1),
                    rectangle: *rectangle,
                }
            }
            SketchItem::Arc {
                id,
                center,
                radius,
                start,
                end,
                pen,
                refs,
            } => {
                let (name, width, pattern) = pen.file_fields();
                Self::Arc {
                    id: *id,
                    center: *center,
                    radius: *radius,
                    start: *start,
                    end: *end,
                    pen: name,
                    width,
                    pattern,
                    center_ref: ref_at(refs, 0),
                    start_ref: ref_at(refs, 1),
                    end_ref: ref_at(refs, 2),
                }
            }
            SketchItem::Text {
                id,
                text,
                at,
                height,
                style,
            } => Self::Text {
                id: *id,
                text: text.clone(),
                at: *at,
                height: *height,
                style: *style,
            },
            SketchItem::Hatch {
                id,
                at,
                angle,
                spacing,
            } => Self::Hatch {
                id: *id,
                at: *at,
                angle: *angle,
                spacing: *spacing,
            },
        }
    }
}

impl From<SketchItemFile> for SketchItem {
    fn from(file: SketchItemFile) -> Self {
        match file {
            SketchItemFile::Line {
                id,
                from,
                to,
                pen,
                width,
                pattern,
                from_ref,
                to_ref,
                rectangle,
            } => Self::Line {
                id,
                from,
                to,
                pen: SketchPen::default().chosen(pen, width, pattern),
                refs: refs_of(vec![from_ref, to_ref]),
                rectangle,
            },
            SketchItemFile::Arc {
                id,
                center,
                radius,
                start,
                end,
                pen,
                width,
                pattern,
                center_ref,
                start_ref,
                end_ref,
            } => Self::Arc {
                id,
                center,
                radius,
                start,
                end,
                pen: SketchPen::default().chosen(pen, width, pattern),
                refs: refs_of(vec![center_ref, start_ref, end_ref]),
            },
            SketchItemFile::Text {
                id,
                text,
                at,
                height,
                style,
            } => Self::Text {
                id,
                text,
                at,
                height,
                style,
            },
            SketchItemFile::Hatch {
                id,
                at,
                angle,
                spacing,
            } => Self::Hatch {
                id,
                at,
                angle,
                spacing,
            },
        }
    }
}

impl Serialize for SketchItem {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SketchItemFile::from(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SketchItem {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        SketchItemFile::deserialize(deserializer).map(Self::from)
    }
}

impl SketchItem {
    pub fn id(&self) -> u32 {
        match self {
            Self::Line { id, .. }
            | Self::Arc { id, .. }
            | Self::Text { id, .. }
            | Self::Hatch { id, .. } => *id,
        }
    }

    /// Its name in commands, files and undo steps.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Line { .. } => "line",
            Self::Arc { .. } => "arc",
            Self::Text { .. } => "text",
            Self::Hatch { .. } => "hatch",
        }
    }

    /// What its points refer to (mitcad#3323): a line's `from` and `to`,
    /// an arc's centre, start and end; empty when none refers.
    pub fn refs(&self) -> &[Option<ViewPick>] {
        match self {
            Self::Line { refs, .. } | Self::Arc { refs, .. } => refs,
            Self::Text { .. } | Self::Hatch { .. } => &[],
        }
    }

    /// Whether any of its points refers to the model.
    pub fn refers(&self) -> bool {
        self.refs().iter().any(Option::is_some)
    }

    /// Its references, to be changed as an annotation's picks are when the
    /// design's paths and names change (mitcad#3323).
    pub fn refs_mut(&mut self) -> impl Iterator<Item = &mut ViewPick> {
        let refs: &mut [Option<ViewPick>] = match self {
            Self::Line { refs, .. } | Self::Arc { refs, .. } => refs,
            Self::Text { .. } | Self::Hatch { .. } => &mut [],
        };
        refs.iter_mut().flatten()
    }

    /// Its points' references set (a line's or an arc's; empty when none
    /// refers). A text or a hatch has none.
    pub fn set_refs(&mut self, given: Vec<Option<ViewPick>>) {
        if let Self::Line { refs, .. } | Self::Arc { refs, .. } = self {
            *refs = refs_of(given);
        }
    }

    /// The drawn rectangle a line is a side of (mitcad#5357): its id.
    pub fn rectangle(&self) -> Option<u32> {
        match self {
            Self::Line { rectangle, .. } => *rectangle,
            _ => None,
        }
    }

    /// A line made a side of the rectangle `of`, or loose (None).
    pub fn set_rectangle(&mut self, of: Option<u32>) {
        if let Self::Line { rectangle, .. } = self {
            *rectangle = of;
        }
    }

    /// The points its references stand for, in its coordinates: a line's
    /// two ends, an arc's centre, start point and end point; none for a
    /// text or a hatch.
    pub fn points(&self) -> Vec<P2> {
        match self {
            Self::Line { from, to, .. } => vec![*from, *to],
            Self::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                let on = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                vec![*center, on(*start), on(*end)]
            }
            Self::Text { .. } | Self::Hatch { .. } => Vec::new(),
        }
    }

    /// A line or an arc through these points (as [`SketchItem::points`]
    /// gives them), its id, pen and references kept: an arc about the
    /// first, through the second, counter-clockwise to the direction of
    /// the third (a whole circle when the third lies the way the second
    /// does, or when it was one). None for a text or a hatch, or too few
    /// points.
    pub fn through(&self, points: &[P2]) -> Option<SketchItem> {
        let mut out = self.clone();
        match &mut out {
            Self::Line { from, to, .. } => {
                let [a, b] = points else { return None };
                *from = *a;
                *to = *b;
            }
            Self::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                let [c, s, e] = points else { return None };
                let whole = *end - *start >= TAU - 1e-9;
                let (r, from, to) = arc_through(*c, *s, *e);
                *center = *c;
                *radius = r;
                *start = from;
                *end = if whole { from + TAU } else { to };
            }
            Self::Text { .. } | Self::Hatch { .. } => return None,
        }
        Some(out)
    }

    /// Its words in the `drawing` query: a text's lines on one line, else
    /// its kind.
    pub fn label(&self) -> String {
        match self {
            Self::Text { text, .. } => text.replace('\n', " / "),
            other => other.key().to_owned(),
        }
    }

    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let at = format!("{} {}", self.key(), self.id());
        let point = |p: &P2| p.iter().all(|v| v.is_finite());
        let why = match self {
            Self::Line { from, to, .. } => {
                if !(point(from) && point(to)) {
                    Some("its ends are points".to_owned())
                } else if len2(sub2(*to, *from)) < 1e-9 {
                    Some("a line has a length".to_owned())
                } else {
                    None
                }
            }
            Self::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                if !(point(center) && radius.is_finite() && *radius > 0.0) {
                    Some("an arc is about a point, of some size".to_owned())
                } else if !(start.is_finite()
                    && end.is_finite()
                    && end > start
                    && end - start <= TAU + 1e-9)
                {
                    Some("an arc turns from its start to its end, a whole turn at most".to_owned())
                } else {
                    None
                }
            }
            Self::Text {
                text, at, height, ..
            } => {
                if text.trim().is_empty() {
                    Some("a text needs a text".to_owned())
                } else if !point(at) {
                    Some("its place is not a point".to_owned())
                } else {
                    height.and_then(|h| check_height(h).err())
                }
            }
            Self::Hatch { at, spacing, .. } => {
                if !point(at) {
                    Some("its place is not a point".to_owned())
                } else if !(spacing.is_finite()
                    && (HATCH_SPACING_MIN..=HATCH_SPACING_MAX).contains(spacing))
                {
                    Some(format!(
                        "a hatch spacing is from {HATCH_SPACING_MIN} to {HATCH_SPACING_MAX} mm"
                    ))
                } else {
                    None
                }
            }
        };
        let refs = self.refs();
        let why = why.or_else(|| {
            (!refs.is_empty() && refs.len() != self.points().len())
                .then(|| "each of its points has one reference or none".to_owned())
        });
        // A circle or an arc drawn in the view follows the model by its own
        // references (mitcad#6705): one that referred to another, or to
        // itself, would have nothing to be found from.
        let why = why.or_else(|| {
            refs.iter().flatten().any(is_view_arc).then(|| {
                "its points refer to points of the model, not of a circle or an arc drawn in \
                 the view"
                    .to_owned()
            })
        });
        match why {
            Some(why) => Err(format!("{at}: {why}")),
            None if self.id() == 0 => Err("annotation ids start from 1".to_owned()),
            None => Ok(()),
        }
    }

    /// Moved by `f` (a point of its coordinates to its new place), its
    /// arc's angles turned by `turn` radians and its radius scaled by
    /// `scale`: carried to other coordinates.
    pub fn carried(&mut self, f: &dyn Fn(P2) -> P2, turn: f64, scale: f64) {
        match self {
            Self::Line { from, to, .. } => {
                *from = f(*from);
                *to = f(*to);
            }
            Self::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                *center = f(*center);
                *radius *= scale;
                let sweep = *end - *start;
                *start = (*start + turn).rem_euclid(TAU);
                *end = *start + sweep;
            }
            Self::Text { at, .. } | Self::Hatch { at, .. } => *at = f(*at),
        }
    }

    /// Mirrored by `mirror` (mitcad#4827: a reflection about the origin of
    /// its coordinates, a Flat Pattern view seen from the other side): its
    /// points where the mirror takes them; an arc, which runs
    /// counter-clockwise, from where its end goes to where its start goes
    /// (its centre, start and end references with them); a text's and a
    /// hatch's place mirrored as it is (the letters of a text still read
    /// from left to right: where they lie is the caller's).
    pub fn mirrored(&mut self, mirror: [[f64; 2]; 2]) {
        let apply = |p: P2| super::mirrored_point(mirror, p);
        match self {
            Self::Line { from, to, .. } => {
                *from = apply(*from);
                *to = apply(*to);
            }
            Self::Arc {
                center,
                start,
                end,
                refs,
                ..
            } => {
                *center = apply(*center);
                let sweep = *end - *start;
                let from = super::mirrored_angle(mirror, *end).rem_euclid(TAU);
                // A start a rounding below a whole turn is at none.
                *start = if TAU - from < 1e-12 { 0.0 } else { from };
                *end = *start + sweep;
                if refs.len() == 3 {
                    refs.swap(1, 2);
                }
            }
            Self::Text { at, .. } | Self::Hatch { at, .. } => *at = apply(*at),
        }
    }
}

/// An arc about `center` through `start`, counter-clockwise to the
/// direction of `end` (a whole circle when `end` lies the way `start`
/// does): its radius and its start and end angles (radians).
pub fn arc_through(center: P2, start: P2, end: P2) -> (f64, f64, f64) {
    let radius = (start[0] - center[0]).hypot(start[1] - center[1]);
    let from = (start[1] - center[1]).atan2(start[0] - center[0]);
    let mut to = (end[1] - center[1]).atan2(end[0] - center[0]);
    while to <= from + 1e-12 {
        to += TAU;
    }
    (radius, from, to)
}
