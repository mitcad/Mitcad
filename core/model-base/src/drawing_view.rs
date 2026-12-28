// SPDX-License-Identifier: MIT
//! What the geometry kernel works out for drawings (mitcad#471): the
//! projected edges of a view and the round holes of a body (mitcad#777:
//! below the model, next to the [`Kernel`] trait).

use mitcad_vec3::{cross, dot};

use crate::datum::Vec3;
#[cfg(doc)]
use crate::kernel::Kernel;
use crate::topo::FaceName;

/// A point in a view's or on the sheet's plane.
pub type P2 = [f64; 2];

/// A plane cutting a section view: what lies on its normal side goes (as
/// Section Analysis cuts), and the view looks at the cut along -normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutPlane {
    pub origin: Vec3,
    /// A unit vector.
    pub normal: Vec3,
    /// The part of the plane the section is limited to; the whole plane
    /// when None (mitcad#2479).
    pub bound: Option<CutBound>,
    /// A cross-section (mitcad#3892): only what lies in the plane is
    /// drawn, the cut faces and their outlines; nothing behind it. A shape
    /// the plane leaves whole (`ViewSpec::uncut`) shows only the outline
    /// of where the plane meets it, not hatched.
    pub cross_section: bool,
    /// How far behind the plane the view shows (mitcad#6983), along the
    /// normal, millimetres above 0: what lies farther behind it (within
    /// `bound` when there is one; behind each leg's own plane within the
    /// leg's stretch for a cutting line of more than one leg) goes too,
    /// also of a shape the plane leaves whole. The cut faces stay as they
    /// are. None: everything behind the plane; always None for a
    /// cross-section.
    pub depth: Option<f64>,
}

/// A section limited to the line drawn on its parent view (mitcad#2479):
/// only what lies on the plane's normal side within the strip of the plane
/// whose distance from its origin along `along` lies between `from` and
/// `to` goes, and only that strip is cut and hatched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutBound {
    /// A unit vector in the plane: the line's direction.
    pub along: Vec3,
    /// Millimetres from the plane's origin along `along`, `from < to`.
    pub from: f64,
    pub to: f64,
}

/// A section whose cutting line on its parent view has more than one leg
/// (mitcad#3954), with [`ViewSpec::section`] its first leg's plane (whose
/// `bound` is then None: the path has its own ends). The view looks along
/// the first leg's plane's normal at every leg's cut.
#[derive(Debug, Clone, PartialEq)]
pub enum CutPath {
    /// An offset section: cutting legs parallel to the first, joined by
    /// jogs across them. Each leg takes away what lies on the normal side
    /// of its plane within its stretch of the line, as [`CutBound`] does,
    /// and cuts its stretch of its plane; the stretches follow one another
    /// along `along`. The jogs are transitions: the faces they leave, seen
    /// edge on, draw no line across the cut.
    Offset {
        /// A unit vector in every leg's plane: the line's direction.
        along: Vec3,
        /// The cutting legs in turn along `along`.
        legs: Vec<OffsetLeg>,
    },
    /// An aligned section (Angled Section): legs meeting at bends at an
    /// angle (two and one bend, or more, mitcad#6983). Each leg shows what
    /// lies between the planes at its bends (through the bend's axis,
    /// halving the legs' angle), cut by its own plane, and turned about its
    /// bends into the first leg's plane, so that the view shows every leg's
    /// cut in its true shape.
    Aligned(AlignedCut),
}

/// A cutting leg of an offset section (mitcad#3954).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffsetLeg {
    /// How far its plane lies from the section's plane along its normal,
    /// mm.
    pub depth: f64,
    /// Its stretch along the line, mm from the section's origin, `from <
    /// to`; the first leg's start and the last leg's end are infinite
    /// unless the section is limited to its line.
    pub from: f64,
    pub to: f64,
}

/// An aligned section's legs (mitcad#3954; any number of them from two,
/// mitcad#6983). Where the stretches between the bends' planes of legs that
/// are not neighbours overlap (a line folded back beside itself), what lies
/// there is shown by the leg whose plane is nearest
/// ([`AlignedCut::leg_of`]), so that nothing is shown twice.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignedCut {
    /// The bend axes' direction: the parent view's direction of sight, a
    /// unit vector.
    pub axis: Vec3,
    /// The legs in turn from the line's start to its end, two at least,
    /// each starting where the one before it ends.
    pub legs: Vec<AlignedLeg>,
}

/// A cutting leg of an aligned section (mitcad#3954).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignedLeg {
    /// Where it starts: the line's start for the first leg, the bend
    /// before it for the others.
    pub start: Vec3,
    /// Its direction from there, a unit vector at right angles to the
    /// axis.
    pub along: Vec3,
    /// Its plane's unit normal: what lies on its side goes.
    pub normal: Vec3,
    /// Its stretch, mm along it from `start`: 0 to its length; the first
    /// leg's `from` and the last leg's `to` infinite unless the section is
    /// limited to its line.
    pub from: f64,
    pub to: f64,
}

/// A local section of a view (mitcad#3519): an in-place cut within a
/// closed boundary drawn on the view. What lies inside the boundary (seen
/// along the view) and less than `depth` behind the front of the shapes
/// projected (their nearest point to the eye) goes; the cut faces on the
/// plane `depth` behind the front, within the boundary, are the view's
/// cut faces. Outside the boundary the view stays as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalCut {
    /// The boundary's corners in the view's coordinates (a closed
    /// polygon, the last corner not repeated; at least three, its sides
    /// not crossing). With `sides`, the points along them
    /// ([`boundary_outline`]), for what needs a polygon: whether a point
    /// lies inside, the boundary line drawn, a mock's face.
    pub boundary: Vec<P2>,
    /// Model millimetres from the front, more than zero.
    pub depth: f64,
    /// The boundary's own sides when they are not straight from corner to
    /// corner (mitcad#3589: a freehand line, a spline, lines and arcs
    /// drawn in the view), in the view's coordinates, each starting where
    /// the one before it ends; the kernel cuts along them exactly. Empty:
    /// the straight sides of `boundary`.
    pub sides: Vec<BoundarySide>,
    /// Where its plane lies when a model reference sets its depth
    /// (mitcad#3854: an edge, an axis or a hole's centre picked on a view
    /// looking across this one): millimetres along `toward_eye` from the
    /// plane through the origin square to it, in the coordinates the
    /// shapes are given in. The cut is then made there, whatever `depth`
    /// says; None: `depth` behind the front.
    pub level: Option<f64>,
}

impl LocalCut {
    /// Whether a point of the view lies inside the boundary (even-odd).
    pub fn contains(&self, p: P2) -> bool {
        polygon_contains(&self.boundary, p)
    }

    /// Where its plane lies along the view's `toward_eye` when the shapes'
    /// front lies at `front` (mitcad#3854): its reference's level, else
    /// `depth` behind the front.
    pub fn plane_at(&self, front: f64) -> f64 {
        self.level.unwrap_or(front - self.depth)
    }
}

/// One side of a local section's boundary (mitcad#3589), in the view's
/// coordinates. A boundary's sides follow each other, each starting where
/// the one before it ends and the last ending where the first starts.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BoundarySide {
    Line {
        from: P2,
        to: P2,
    },
    /// About `center` from the angle `start` (radians) through `sweep`
    /// radians: counter-clockwise when positive, clockwise when negative,
    /// at most a whole turn.
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    /// A cubic Bézier curve from its first point to its last, the middle
    /// two its control points.
    Bezier([P2; 4]),
}

/// How many points a Bézier side is drawn and tested by
/// ([`boundary_outline`]).
const BEZIER_POINTS: usize = 24;

/// The largest angle an arc side's outline turns between two of its
/// points, radians (5°).
const ARC_STEP: f64 = std::f64::consts::PI / 36.0;

impl BoundarySide {
    /// The point at `t` (0 its start, 1 its end).
    pub fn at(&self, t: f64) -> P2 {
        match *self {
            Self::Line { from, to } => [
                from[0] + t * (to[0] - from[0]),
                from[1] + t * (to[1] - from[1]),
            ],
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let a = start + t * sweep;
                [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
            }
            Self::Bezier(p) => {
                let s = 1.0 - t;
                let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                std::array::from_fn(|k| (0..4).map(|i| w[i] * p[i][k]).sum())
            }
        }
    }

    pub fn start(&self) -> P2 {
        match *self {
            Self::Line { from, .. } => from,
            Self::Bezier(p) => p[0],
            Self::Arc { .. } => self.at(0.0),
        }
    }

    pub fn end(&self) -> P2 {
        match *self {
            Self::Line { to, .. } => to,
            Self::Bezier(p) => p[3],
            Self::Arc { .. } => self.at(1.0),
        }
    }

    /// Its numbers all finite, an arc's radius more than zero and its
    /// sweep not zero and at most a whole turn.
    pub fn is_valid(&self) -> bool {
        match *self {
            Self::Line { from, to } => from.iter().chain(&to).all(|v| v.is_finite()),
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                center.iter().all(|v| v.is_finite())
                    && radius.is_finite()
                    && radius > 0.0
                    && start.is_finite()
                    && sweep.is_finite()
                    && sweep != 0.0
                    && sweep.abs() <= std::f64::consts::TAU + 1e-9
            }
            Self::Bezier(p) => p.iter().flatten().all(|v| v.is_finite()),
        }
    }

    /// How many pieces its outline has.
    fn pieces(&self) -> usize {
        match *self {
            Self::Line { .. } => 1,
            Self::Arc { sweep, .. } => ((sweep.abs() / ARC_STEP).ceil() as usize).clamp(4, 144),
            Self::Bezier(_) => BEZIER_POINTS,
        }
    }

    /// Carried with its view (mitcad#3589): its points by `f` (a turn by
    /// `turn` radians and a move), an arc's angles turned with them.
    pub fn carried(&mut self, f: &dyn Fn(P2) -> P2, turn: f64) {
        match self {
            Self::Line { from, to } => {
                *from = f(*from);
                *to = f(*to);
            }
            Self::Arc { center, start, .. } => {
                *center = f(*center);
                *start += turn;
            }
            Self::Bezier(p) => {
                for q in p {
                    *q = f(*q);
                }
            }
        }
    }

    /// Mirrored with its view (mitcad#4827: a Flat Pattern view seen from
    /// the other side): its points by `mirror` (a reflection about the
    /// origin of its coordinates, a point `p` going to `mirror · p`), an
    /// arc's start angle where the mirror takes its start point and its
    /// sweep the other way round, so that it still runs from its start to
    /// its end and the sides stay joined end to end.
    pub fn mirrored(&mut self, mirror: [[f64; 2]; 2]) {
        let apply = |p: P2| mirrored_point(mirror, p);
        match self {
            Self::Line { from, to } => {
                *from = apply(*from);
                *to = apply(*to);
            }
            Self::Arc {
                center,
                start,
                sweep,
                ..
            } => {
                *center = apply(*center);
                *start = mirrored_angle(mirror, *start);
                *sweep = -*sweep;
            }
            Self::Bezier(p) => {
                for q in p {
                    *q = apply(*q);
                }
            }
        }
    }
}

/// A point mirrored by `mirror` (a reflection about the origin, mitcad#4827).
pub fn mirrored_point(mirror: [[f64; 2]; 2], p: P2) -> P2 {
    [
        mirror[0][0] * p[0] + mirror[0][1] * p[1],
        mirror[1][0] * p[0] + mirror[1][1] * p[1],
    ]
}

/// The direction of angle `a` (radians) mirrored by `mirror`, as an angle
/// (mitcad#4827).
pub fn mirrored_angle(mirror: [[f64; 2]; 2], a: f64) -> f64 {
    let d = mirrored_point(mirror, [a.cos(), a.sin()]);
    d[1].atan2(d[0])
}

/// The points along a boundary's sides (mitcad#3589): each side's start
/// and the points between, its end left out (it is the next one's start),
/// a closed polygon.
pub fn boundary_outline(sides: &[BoundarySide]) -> Vec<P2> {
    let mut out = Vec::new();
    for side in sides {
        let n = side.pieces();
        out.extend((0..n).map(|i| side.at(i as f64 / n as f64)));
    }
    out
}

/// Whether a point lies inside a closed polygon (even-odd rule).
pub fn polygon_contains(polygon: &[P2], p: P2) -> bool {
    let mut inside = false;
    let n = polygon.len();
    for i in 0..n {
        let a = polygon[i];
        let b = polygon[(i + 1) % n];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Input of [`crate::Kernel::project_view`]: an orthographic view from far
/// away along `-toward_eye` (unit vectors at right angles). The view's 2D
/// coordinates are those of the plane through the model origin at right
/// angles to `toward_eye`: x along `x_axis`, y along `toward_eye × x_axis`.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSpec {
    pub toward_eye: Vec3,
    pub x_axis: Vec3,
    /// Also the hidden edges.
    pub hidden: bool,
    /// Also the edges between faces that meet tangentially.
    pub smooth: bool,
    /// Exact edges first; false: a triangulation's only.
    pub exact: bool,
    /// With `exact`: the quick path where the exact edges are slow, on
    /// bodies with free-form faces (mitcad#962), with many B-spline
    /// edges against many faces (mitcad#1033) or with many pairs of
    /// B-spline edges lying on each other in the view (mitcad#2871): a
    /// fine triangulation's edges, drawn as lines and arcs where they
    /// follow them (the projection is then `polygonal`). Drawings' views
    /// take it; cut sheets
    /// do not, as they write the curves as they are.
    pub quick: bool,
    /// A section view: `toward_eye` is the plane's normal.
    pub section: Option<CutPlane>,
    /// The largest distance of a polyline from the curve it stands for, mm.
    pub deflection: f64,
    /// The view's scale on its sheet (sheet millimetres per model
    /// millimetre), when it is on one: the quick path's lines then lie
    /// within [`SHEET_DEVIATION`] of the edges on the sheet
    /// ([`Self::quick_deviation`], mitcad#1671). Without it they follow the
    /// size of the bodies.
    pub scale: Option<f64>,
    /// With `section`: the shapes, by their index among those projected,
    /// that the plane leaves whole (mitcad#3135, ISO 128-44: a ball, a pin
    /// or a screw cut along its axis is drawn in its outline). They are
    /// not cut and give no cut faces; their edges hide and are hidden as
    /// any other shape's. Empty: every shape is cut. A view's local
    /// sections leave them whole too (mitcad#3519).
    pub uncut: Vec<usize>,
    /// The view's local sections (mitcad#3519), in the order they cut; a
    /// view without `section` only. Their boundaries do not overlap.
    pub local: Vec<LocalCut>,
    /// With `section`: its cutting line's legs when it has more than one
    /// (mitcad#3954, an offset or an angled section); None for a straight
    /// one.
    pub section_path: Option<CutPath>,
}

/// How far a line the quick path draws may lie from the edge it stands for
/// on the sheet, mm: under a tenth of a thin line (0.18 to 0.25 mm), so
/// that a view's straight edges stay straight and its rounded corners
/// round however large the assembly (mitcad#1671).
pub const SHEET_DEVIATION: f64 = 0.02;

/// The angle between two chords of a round edge in the polygonal
/// algorithm's triangulation of a view at full size (radians, about a
/// thirtieth of a turn; mitcad#962). See [`ViewSpec::quick_chord_angle`].
pub const FULL_SIZE_CHORD_ANGLE: f64 = 0.2;

/// The largest such angle, on a view reduced to a third or less: a twelfth
/// of a turn, so that a round edge stays an arc to the fitting of the lines
/// (a whole circle five points at least, a quarter of one three chords;
/// mitcad#2014).
pub const REDUCED_CHORD_ANGLE: f64 = std::f64::consts::PI / 6.0;

impl ViewSpec {
    /// How far the quick path's lines may lie from the edges, model mm:
    /// [`SHEET_DEVIATION`] at the view's scale, 0.1 mm at 1:5; at least the
    /// deflection. None without a scale: the kernel then lets them deviate
    /// by a 2000th of the bodies' size. The kernel never draws them coarser
    /// than that either.
    pub fn quick_deviation(&self) -> Option<f64> {
        self.scale
            .filter(|s| s.is_finite() && *s > 0.0)
            .map(|s| (SHEET_DEVIATION / s).max(self.deflection))
    }

    /// The angle the polygonal algorithm's triangulation may turn through
    /// between two chords of a round edge (radians, mitcad#2014):
    /// [`FULL_SIZE_CHORD_ANGLE`] on a view at full size or larger and
    /// without a scale, that divided by the scale on a reduced view, up to
    /// [`REDUCED_CHORD_ANGLE`]. The deviation ([`Self::quick_deviation`])
    /// keeps the lines within [`SHEET_DEVIATION`] on the sheet whatever the
    /// angle; on a reduced view the finer angle only made triangles on the
    /// round faces that are small on the sheet (a view of 884 bodies at
    /// 1:17: 6 million, and 67 s of hidden-line removal).
    pub fn quick_chord_angle(&self) -> f64 {
        match self.scale.filter(|s| s.is_finite() && *s > 0.0) {
            Some(s) => {
                (FULL_SIZE_CHORD_ANGLE / s).clamp(FULL_SIZE_CHORD_ANGLE, REDUCED_CHORD_ANGLE)
            }
            None => FULL_SIZE_CHORD_ANGLE,
        }
    }

    /// The view's y axis.
    pub fn y_axis(&self) -> Vec3 {
        cross(self.toward_eye, self.x_axis)
    }

    /// The view coordinates of a model point.
    pub fn project(&self, p: Vec3) -> P2 {
        [dot(p, self.x_axis), dot(p, self.y_axis())]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewEdgeKind {
    /// An edge where faces meet at an angle, or a boundary.
    Sharp,
    /// An edge between faces that meet tangentially.
    Smooth,
    /// A silhouette of a curved face.
    Outline,
    /// A thread's root line drawn by convention (ISO 6410, mitcad#1112):
    /// continuous narrow. Never from the kernel: the drawing adds it in
    /// place of a thread's crests and helices
    /// (`mitcad_model_drawing::convention`).
    ThreadRoot,
    /// An explode's trail line (mitcad#2113): thin phantom. Never from the
    /// kernel: a view of an explode view adds it from where a part was to
    /// where a step took it.
    Trail,
    /// The arrowhead at the end of a trail line in a view of one step of an
    /// explode view (mitcad#7285), where what the step adds goes to:
    /// continuous narrow. Never from the kernel.
    TrailArrow,
    /// A bend line of a Flat Pattern view (mitcad#2280): `up` when the
    /// bend's inside is on the side the pattern is seen from. Never from
    /// the kernel: the drawing adds it on the developed blank, thin, up
    /// bends in one pattern and down bends in another.
    Bend { up: bool },
    /// A local section's boundary (mitcad#3589): continuous narrow, along
    /// the boundary as the cut follows it (a freehand line, a spline, the
    /// lines and arcs drawn). Never from the kernel: the drawing adds it
    /// over the view.
    LocalBoundary,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ViewCurve {
    Line(P2, P2),
    /// Counter-clockwise from `start` to `end` (radians; a whole circle from
    /// 0 to 2 pi).
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        end: f64,
    },
    Polyline(Vec<P2>),
    /// A B-spline (mitcad#853): a projected B-spline or Bézier curve as
    /// itself, another curve (an ellipse, ...) within 1e-6 mm. Where the
    /// exact curve is not needed it is drawn, cut and picked as its
    /// polyline `points`.
    Spline(ViewSpline),
}

/// A B-spline in a view's plane, from its start to its end: `degree`, its
/// full knot vector (`poles.len() + degree + 1` knots), its poles and
/// their weights (empty when it is not rational), and a polyline of it
/// within the view's deflection (`points`, its ends the curve's).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSpline {
    pub degree: u32,
    pub knots: Vec<f64>,
    pub poles: Vec<P2>,
    pub weights: Vec<f64>,
    pub points: Vec<P2>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewEdge {
    pub visible: bool,
    pub kind: ViewEdgeKind,
    pub curve: ViewCurve,
    /// The shape whose edge it is: its index among those
    /// [`crate::Kernel::project_view`] was given (mitcad#1112: a thread's
    /// convention replaces only its own body's lines). None for a line the
    /// drawing adds, or when not known. The kernel records the shape, not
    /// the face: its hidden-line removal makes new edges.
    pub source: Option<usize>,
}

/// A face a section's plane cuts: its closed loops (the last point not
/// repeated) in view coordinates.
pub type CutFace = Vec<Vec<P2>>;

/// What [`crate::Kernel::project_view`] gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewProjection {
    pub edges: Vec<ViewEdge>,
    pub cuts: Vec<CutFace>,
    /// The shape each of `cuts` is of: its index among those
    /// [`crate::Kernel::project_view`] was given (mitcad#3135: each body
    /// hatched in its own pattern); None, or past the end, when not known.
    pub cut_sources: Vec<Option<usize>>,
    /// Made from a triangulation (asked for, or the exact edges failed).
    pub polygonal: bool,
}

impl ViewProjection {
    /// The shape cut face `i` is of, when known (mitcad#3135).
    pub fn cut_source(&self, i: usize) -> Option<usize> {
        self.cut_sources.get(i).copied().flatten()
    }
}

/// A round hole of a body ([`crate::Kernel::round_holes`]): coaxial
/// cylinders with the material all round outside them, the narrowest the
/// drilled wall, a wider one or a cone that meets it on the side it opens
/// to its counterbore or countersink.
#[derive(Debug, Clone, PartialEq)]
pub struct RoundHole {
    /// The drilled wall's face.
    pub face: Option<FaceName>,
    /// On the axis where the hole opens; a hole open at both ends opens
    /// towards +Z, else +Y, else +X, or to its counterbore.
    pub opening: Vec3,
    /// The axis into the material (a unit vector).
    pub direction: Vec3,
    pub diameter: f64,
    pub through: bool,
    /// From the opening to the end of the drilled wall.
    pub depth: f64,
    /// Diameter and depth.
    pub counterbore: Option<(f64, f64)>,
    /// Diameter and the full included angle (radians).
    pub countersink: Option<(f64, f64)>,
}

#[cfg(test)]
mod tests {
    use super::{FULL_SIZE_CHORD_ANGLE, REDUCED_CHORD_ANGLE, ViewSpec};

    fn at(scale: Option<f64>) -> f64 {
        ViewSpec {
            toward_eye: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            hidden: false,
            smooth: false,
            exact: true,
            quick: true,
            section: None,
            deflection: 0.01,
            scale,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: None,
        }
        .quick_chord_angle()
    }

    /// The triangulation's chord angle follows a reduced view's scale up to
    /// a twelfth of a turn, and stays the full size one at full size,
    /// enlarged and without a scale (mitcad#2014).
    #[test]
    fn the_chord_angle_follows_a_reduced_scale() {
        assert_eq!(at(None), FULL_SIZE_CHORD_ANGLE);
        assert_eq!(at(Some(1.0)), FULL_SIZE_CHORD_ANGLE);
        assert_eq!(at(Some(2.0)), FULL_SIZE_CHORD_ANGLE);
        assert!((at(Some(0.5)) - 2.0 * FULL_SIZE_CHORD_ANGLE).abs() < 1e-12);
        assert_eq!(at(Some(1.0 / 17.0)), REDUCED_CHORD_ANGLE);
        assert_eq!(at(Some(0.0)), FULL_SIZE_CHORD_ANGLE);
        assert_eq!(at(Some(f64::NAN)), FULL_SIZE_CHORD_ANGLE);
    }
}
