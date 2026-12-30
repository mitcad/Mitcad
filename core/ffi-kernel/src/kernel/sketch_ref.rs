// SPDX-License-Identifier: MIT
//! Model geometry for sketches: the curves of named edges, faces and
//! vertices (`geometry/include/mitcad/geometry/sketch_ref.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ModelCurveKind {
        Point,
        Line,
        Conic,
        BSpline,
    }

    /// See `mitcad_model::Curve3`; only the fields of its kind are used.
    struct ModelCurve {
        kind: ModelCurveKind,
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

    /// FreeCAD import: a face, edge or vertex by its index.
    struct IndexedElement {
        found: bool,
        /// Empty when its faces have no names.
        name: String,
        curves: Vec<ModelCurve>,
    }

    /// Section curves of sketches (mitcad#389): a curve where a plane cuts
    /// faces, with the names of the faces it lies on. Also a free edge's
    /// curve with the face it bounds (`opening_curves`, mitcad#2395).
    struct SectionPiece {
        curve: ModelCurve,
        faces: Vec<String>,
    }

    /// A planar face's boundary edge and persistent reference: a named
    /// two-face edge E{...}, or source-profile boundary O{face|segment}.
    struct NamedBoundaryCurve {
        name: String,
        curve: ModelCurve,
    }

    unsafe extern "C++" {
        include!("bridge/sketch_ref.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The curves of a named edge, face (its boundary) or vertex.
        fn model_curves(shape: &Shape, name: &str) -> Result<Vec<ModelCurve>>;

        /// Named edges of every piece of a planar face, each edge once.
        fn face_boundary(shape: &Shape, face: &str) -> Result<Vec<NamedBoundaryCurve>>;

        /// The face (`b'F'`), edge (`b'E'`) or vertex (`b'V'`) `index` in
        /// OCCT's order.
        fn indexed_element(shape: &Shape, kind: u8, index: usize) -> Result<IndexedElement>;

        /// Every named edge with its curve, by index (mitcad#1656): what
        /// `model_curves` gives for each edge's own name.
        fn named_edge_curves(shape: &Shape) -> Result<Vec<NamedBoundaryCurve>>;

        /// Where the plane through `origin` with `normal` cuts the faces of
        /// the name (every face for an empty name), B-spline pieces that meet
        /// end to end joined (`geometry::section_curves`).
        fn section_curves(
            shape: &Shape,
            name: &str,
            origin: [f64; 3],
            normal: [f64; 3],
        ) -> Result<Vec<SectionPiece>>;

        /// Where the plane crosses the edges of the name (mitcad#736), x0,
        /// y0, z0, x1, ... (`geometry::section_points`).
        fn section_points(
            shape: &Shape,
            name: &str,
            origin: [f64; 3],
            normal: [f64; 3],
        ) -> Result<Vec<f64>>;

        /// The curves of the free edges an opening picks (mitcad#2395:
        /// the open boundary `index`, of those the edges bounding `faces`
        /// when any are named, of those the one nearest each point of `at`,
        /// x0, y0, z0, x1, ..., when any are given), each with the one face
        /// it bounds in `faces` (none when it has no name)
        /// (`geometry::opening_curves`).
        fn opening_curves(
            shape: &Shape,
            index: i32,
            faces: &[String],
            at: &[f64],
        ) -> Result<Vec<SectionPiece>>;

        /// The lines and circles that curves run on within 1e-6 mm
        /// (mitcad#7442), each curve in order, the others as they are
        /// (`geometry::recognised_curves`).
        fn recognised_curves(curves: &[ModelCurve]) -> Result<Vec<ModelCurve>>;
    }
}

use mitcad_model::Curve3;

pub fn curve(c: &ffi::ModelCurve) -> Curve3 {
    match c.kind {
        ffi::ModelCurveKind::Point => Curve3::Point(c.start),
        ffi::ModelCurveKind::Line => Curve3::Line {
            start: c.start,
            end: c.end,
        },
        ffi::ModelCurveKind::Conic => Curve3::Conic {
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

/// How far (mm) an ellipse's radii may be apart and the kernel still be
/// asked whether it is a circle: the distance within which it reads a curve
/// as one.
const NEARLY_ROUND: f64 = 1e-6;

/// Whether a curve of this kind may run on a line or a circle that it is not
/// given as (mitcad#7442).
pub fn may_be_recognised(c: &Curve3) -> bool {
    match c {
        Curve3::BSpline { .. } => true,
        Curve3::Conic { major, minor, .. } => {
            major != minor && (major - minor).abs() <= NEARLY_ROUND
        }
        _ => false,
    }
}

/// The inverse of [`curve`]; None for a helix, which is no edge's curve.
pub fn stored(c: &Curve3) -> Option<ffi::ModelCurve> {
    let mut out = ffi::ModelCurve {
        kind: ffi::ModelCurveKind::Point,
        start: [0.0; 3],
        end: [0.0; 3],
        center: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 0.0,
        minor: 0.0,
        first: 0.0,
        last: 0.0,
        closed: false,
        degree: 0,
        poles: Vec::new(),
        weights: Vec::new(),
        knots: Vec::new(),
    };
    match c {
        Curve3::Point(p) => out.start = *p,
        Curve3::Line { start, end } => {
            out.kind = ffi::ModelCurveKind::Line;
            out.start = *start;
            out.end = *end;
        }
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
            out.kind = ffi::ModelCurveKind::Conic;
            out.center = *center;
            out.normal = *normal;
            out.x_axis = *x_axis;
            out.major = *major;
            out.minor = *minor;
            out.first = *start;
            out.last = *end;
            out.closed = *closed;
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            out.kind = ffi::ModelCurveKind::BSpline;
            out.degree = *degree;
            out.poles = poles.iter().flatten().copied().collect();
            out.weights.clone_from(weights);
            out.knots.clone_from(knots);
        }
        Curve3::Helix { .. } => return None,
    }
    Some(out)
}
