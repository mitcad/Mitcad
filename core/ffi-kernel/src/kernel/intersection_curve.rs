// SPDX-License-Identifier: MIT
//! Intersection curves (mitcad#1405): two chains of curves, each swept
//! along its sketch's normal, and where the swept surfaces cross
//! (`geometry/include/mitcad/geometry/intersection_curve.hpp`); since
//! mitcad#1777 also the curve tools' growing helices and sections of faces
//! and bodies, since mitcad#2522 the isoparametric curves of faces, and
//! since mitcad#3532 curves through points on a face and curves offset
//! along a face; since mitcad#6977 curves taken to their nearest points on
//! faces.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// See `mitcad_model::Curve3`: `kind` 0 a point, 1 a line, 2 a conic,
    /// 3 a B-spline; only the fields of its kind are used (as
    /// `face_outline::ffi::OutlineCurve`'s).
    struct CrossingCurve {
        kind: u8,
        start: [f64; 3],
        end: [f64; 3],
        center: [f64; 3],
        normal: [f64; 3],
        x_axis: [f64; 3],
        major: f64,
        minor: f64,
        first: f64,
        last: f64,
        closed: bool,
        degree: u32,
        /// x0, y0, z0, x1, ...
        poles: Vec<f64>,
        weights: Vec<f64>,
        knots: Vec<f64>,
    }

    /// See `mitcad_model::kernel::HelixCurveSpec` (mitcad#1777).
    struct HelixCurveInput {
        origin: [f64; 3],
        direction: [f64; 3],
        x_axis: [f64; 3],
        radius: f64,
        pitch: f64,
        revolutions: f64,
        left_handed: bool,
        growth: f64,
    }

    unsafe extern "C++" {
        include!("bridge/intersection_curve.hpp");
        include!("bridge/trycatch.hpp");

        type SweepCurve = crate::kernel::sweeps::ffi::SweepCurve;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// A helix that grows (mitcad#1777, `geometry::helix_curve`): one
        /// curve on the cone its turns lie on.
        fn helix_curve(input: &HelixCurveInput) -> Result<Vec<CrossingCurve>>;
        /// Where the shapes of `first` meet those of `second` (mitcad#1777,
        /// `geometry::shape_section`): shape `i` of a side with the next
        /// `first_counts[i]` (`second_counts[i]`) of its face names, none
        /// for the whole shape.
        fn shape_section(
            first: &ShapeList,
            first_faces: &[String],
            first_counts: &[usize],
            second: &ShapeList,
            second_faces: &[String],
            second_counts: &[usize],
        ) -> Result<Vec<CrossingCurve>>;

        /// Where the chain `first` swept along `first_direction` crosses
        /// the chain `second` swept along `second_direction`
        /// (`geometry::intersection_curves`).
        fn intersection_curves(
            first: &[SweepCurve],
            first_direction: [f64; 3],
            second: &[SweepCurve],
            second_direction: [f64; 3],
        ) -> Result<Vec<CrossingCurve>>;

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The isoparametric curves of the face `face` of `shape`
        /// (mitcad#2522, `geometry::iso_curves`): holding u (`hold_u`) or
        /// v, one at each of `fractions`, or with `through` (three values)
        /// the one through the face's point nearest to it. The pieces of
        /// all curves in order, and in `curves` the index of each piece's
        /// curve.
        fn iso_curves(
            shape: &Shape,
            face: &str,
            hold_u: bool,
            fractions: &[f64],
            through: &[f64],
            curves: &mut Vec<usize>,
        ) -> Result<Vec<CrossingCurve>>;

        /// The curve on the face `face` of `shape` through the points
        /// `points` (x0, y0, z0, x1, ...) in order (mitcad#3532,
        /// `geometry::curve_on_face`).
        fn curve_on_face(shape: &Shape, face: &str, points: &[f64]) -> Result<CrossingCurve>;

        /// The curve `distance` mm from the chain `source` along the face
        /// `face` of `shape`, positive to the left of the source seen from
        /// outside the face, its pieces in order (mitcad#3532,
        /// `geometry::offset_curve_on_face`).
        fn offset_curve_on_face(
            shape: &Shape,
            face: &str,
            source: &[SweepCurve],
            distance: f64,
        ) -> Result<Vec<CrossingCurve>>;

        /// The curve on the face `face` of `shape` through `points` with
        /// its ends held (mitcad#4145, `geometry::curve_on_face` with its
        /// ends): `ends` the start's and the end's seven values each, as
        /// `held_end` writes them.
        fn curve_on_face_with_ends(
            shape: &Shape,
            face: &str,
            points: &[f64],
            ends: &[f64],
        ) -> Result<CrossingCurve>;

        /// The curve on the faces `faces` of `shape` (connected through
        /// edges they share) through `points` with its ends held as `ends`
        /// says (mitcad#4640, `geometry::curve_on_faces`).
        fn curve_on_faces(
            shape: &Shape,
            faces: &[String],
            points: &[f64],
            ends: &[f64],
        ) -> Result<CrossingCurve>;

        /// The chain `source` taken to its nearest points on the faces of
        /// `onto` (mitcad#6977, `geometry::nearest_curves`): shape `i` with
        /// the next `counts[i]` of `faces`, none for the whole shape.
        fn nearest_curves(
            source: &[SweepCurve],
            onto: &ShapeList,
            faces: &[String],
            counts: &[usize],
        ) -> Result<Vec<CrossingCurve>>;
    }
}

use mitcad_model::Curve3;

/// One held end of a curve on a face for the bridge (mitcad#4145): the
/// hold (0 free, 1 at its point, 2 tangent, 3 curvature), the direction's
/// three values and the curvature vector's three.
pub fn held_end(end: &mitcad_model::kernel::FaceCurveEnd) -> [f64; 7] {
    use mitcad_model::kernel::FaceCurveHold;
    let hold = match end.hold {
        FaceCurveHold::Free => 0.0,
        FaceCurveHold::Point => 1.0,
        FaceCurveHold::Tangent => 2.0,
        FaceCurveHold::Curvature => 3.0,
    };
    let [tx, ty, tz] = end.tangent;
    let [kx, ky, kz] = end.curvature;
    [hold, tx, ty, tz, kx, ky, kz]
}

pub fn curve(c: &ffi::CrossingCurve) -> Curve3 {
    match c.kind {
        0 => Curve3::Point(c.start),
        1 => Curve3::Line {
            start: c.start,
            end: c.end,
        },
        2 => Curve3::Conic {
            center: c.center,
            normal: c.normal,
            x_axis: c.x_axis,
            major: c.major,
            minor: c.minor,
            start: c.first,
            end: c.last,
            closed: c.closed,
        },
        _ => Curve3::BSpline {
            degree: c.degree,
            poles: c.poles.chunks(3).map(|p| [p[0], p[1], p[2]]).collect(),
            weights: c.weights.clone(),
            knots: c.knots.clone(),
        },
    }
}
