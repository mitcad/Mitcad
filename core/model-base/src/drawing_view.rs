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
    /// any other shape's. Empty: every shape is cut.
    pub uncut: Vec<usize>,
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
    /// A bend line of a Flat Pattern view (mitcad#2280): `up` when the
    /// bend's inside is on the side the pattern is seen from. Never from
    /// the kernel: the drawing adds it on the developed blank, thin, up
    /// bends in one pattern and down bends in another.
    Bend { up: bool },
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
