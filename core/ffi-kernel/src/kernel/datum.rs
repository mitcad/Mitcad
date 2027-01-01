// SPDX-License-Identifier: MIT
//! Construction geometry: surfaces, curves and points of named sub-shapes,
//! paths, and display shapes of datums
//! (`geometry/include/mitcad/geometry/datum.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    struct DatumVec {
        xyz: [f64; 3],
    }

    /// A face's surface; the fields of its kind are set (see
    /// `mitcad::geometry::SurfaceDescription`).
    struct DatumSurface {
        kind: String,
        origin: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        minor_radius: f64,
        half_angle: f64,
    }

    struct DatumCurve {
        kind: String,
        start: [f64; 3],
        end: [f64; 3],
        center: [f64; 3],
        normal: [f64; 3],
        radius: f64,
    }

    /// A point with a direction: a path's tangent or a face's normal.
    struct DatumPointing {
        point: [f64; 3],
        direction: [f64; 3],
    }

    /// A face's names and surface ([`datum_face_geometries`]).
    struct DatumFaceEntry {
        names: Vec<String>,
        surface: DatumSurface,
    }

    /// An edge's name (empty: unnamed) and curve
    /// ([`datum_edge_geometries`]).
    struct DatumEdgeEntry {
        name: String,
        curve: DatumCurve,
    }

    /// A vertex's name (empty: unnamed) and point
    /// ([`datum_vertex_points`], mitcad#2677).
    struct DatumVertexEntry {
        name: String,
        point: [f64; 3],
    }

    /// What a name meant before a join's merge (W-768): the name now, empty
    /// for none, and which of the `parts` that are one now it meant, as the
    /// merge `merge` counted them.
    struct DatumBeforeMerge {
        name: String,
        part: usize,
        parts: usize,
        merge: usize,
    }

    struct EdgeVertex {
        index: usize,
        point: [f64; 3],
    }

    struct EdgeVertices {
        first: EdgeVertex,
        last: EdgeVertex,
    }

    unsafe extern "C++" {
        include!("bridge/datum.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        fn datum_face_geometry(shape: &Shape, face: &str) -> Result<DatumSurface>;
        fn datum_edge_geometry(shape: &Shape, edge: &str) -> Result<DatumCurve>;
        fn datum_vertex_point(shape: &Shape, vertex: &str) -> Result<DatumVec>;
        /// The name now of the vertex the name meant before a join's merge;
        /// empty where it meant none (`Shape::former_vertex`, mitcad#8151).
        fn datum_vertex_before_merge(
            shape: &Shape,
            vertex: &str,
            joined: &[String],
        ) -> Result<String>;
        /// The same for an edge and a face (`Shape::former_edge`,
        /// `Shape::former_face`, W-768).
        fn datum_edge_before_merge(shape: &Shape, edge: &str) -> Result<DatumBeforeMerge>;
        fn datum_face_before_merge(shape: &Shape, face: &str) -> Result<DatumBeforeMerge>;
        fn datum_edge_vertices(shape: &Shape, edge: &str) -> Result<EdgeVertices>;
        /// `mode` 0: `value` is a fraction of the length, 1: a length, 2:
        /// the point nearest to `near`.
        fn datum_path_point(
            shape: &Shape,
            edges: &[String],
            mode: u8,
            value: f64,
            near: &DatumVec,
        ) -> Result<DatumPointing>;
        fn datum_face_point(shape: &Shape, face: &str, near: &DatumVec) -> Result<DatumPointing>;
        fn datum_plane_shape(
            origin: &DatumVec,
            normal: &DatumVec,
            x_axis: &DatumVec,
            size: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn datum_axis_shape(
            origin: &DatumVec,
            direction: &DatumVec,
            size: f64,
        ) -> Result<SharedPtr<Shape>>;
        fn datum_point_shape(point: &DatumVec) -> Result<SharedPtr<Shape>>;
        /// Every face's and edge's geometry in one pass (mitcad#87).
        fn datum_face_geometries(shape: &Shape) -> Result<Vec<DatumFaceEntry>>;
        fn datum_edge_geometries(shape: &Shape) -> Result<Vec<DatumEdgeEntry>>;
        /// The faces and edges with these indices as one is read alone:
        /// those stored as other types recognised (mitcad#1863).
        fn datum_recognised_face_geometries(
            shape: &Shape,
            faces: &[u32],
        ) -> Result<Vec<DatumSurface>>;
        fn datum_recognised_edge_geometries(
            shape: &Shape,
            edges: &[u32],
        ) -> Result<Vec<DatumCurve>>;
        /// Every vertex's name and point in one pass (mitcad#2677).
        fn datum_vertex_points(shape: &Shape) -> Result<Vec<DatumVertexEntry>>;
    }
}

use mitcad_model::datum::{CurveGeometry, PathParameter, SurfaceGeometry};

/// What the kernel tells of a name before a merge; None where it meant none.
pub fn before_merge<T: std::str::FromStr>(
    found: ffi::DatumBeforeMerge,
) -> Option<mitcad_model::kernel::BeforeMerge<T>> {
    Some(mitcad_model::kernel::BeforeMerge {
        name: found.name.parse().ok()?,
        part: found.part,
        parts: found.parts,
        merge: found.merge,
    })
}

pub fn vec(xyz: [f64; 3]) -> ffi::DatumVec {
    ffi::DatumVec { xyz }
}

pub fn surface(s: ffi::DatumSurface) -> SurfaceGeometry {
    match s.kind.as_str() {
        "plane" => SurfaceGeometry::Plane {
            origin: s.origin,
            normal: s.axis,
        },
        "cylinder" => SurfaceGeometry::Cylinder {
            origin: s.origin,
            axis: s.axis,
            radius: s.radius,
        },
        "cone" => SurfaceGeometry::Cone {
            origin: s.origin,
            axis: s.axis,
            radius: s.radius,
            half_angle: s.half_angle,
        },
        "sphere" => SurfaceGeometry::Sphere {
            center: s.origin,
            radius: s.radius,
        },
        "torus" => SurfaceGeometry::Torus {
            center: s.origin,
            axis: s.axis,
            major_radius: s.radius,
            minor_radius: s.minor_radius,
        },
        _ => SurfaceGeometry::Other { kind: s.kind },
    }
}

pub fn curve(c: ffi::DatumCurve) -> CurveGeometry {
    match c.kind.as_str() {
        "line" => CurveGeometry::Line {
            start: c.start,
            end: c.end,
        },
        "circle" => CurveGeometry::Circle {
            center: c.center,
            normal: c.normal,
            radius: c.radius,
            start: c.start,
            end: c.end,
        },
        _ => CurveGeometry::Other {
            kind: c.kind,
            start: c.start,
            end: c.end,
        },
    }
}

/// The mode, value and point of [`ffi::datum_path_point`].
pub fn path_parameter(at: PathParameter) -> (u8, f64, [f64; 3]) {
    match at {
        PathParameter::Fraction(f) => (0, f, [0.0; 3]),
        PathParameter::Length(l) => (1, l, [0.0; 3]),
        PathParameter::Near(p) => (2, 0.0, p),
    }
}
