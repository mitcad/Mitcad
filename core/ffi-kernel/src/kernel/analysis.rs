// SPDX-License-Identifier: MIT
//! Analysis: physical properties, measurement, interference, sections and
//! comparison with a STEP file (`geometry/analysis`, `geometry/io`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    struct AnalysisProperties {
        volume: f64,
        area: f64,
        mass: f64,
        center: [f64; 3],
        /// Row by row.
        inertia: [f64; 9],
        principal_moments: [f64; 3],
        /// One axis after another.
        principal_axes: [f64; 9],
    }

    /// The fields whose `has_*` flag is set apply.
    struct AnalysisMeasure {
        kind: String,
        has_volume: bool,
        volume: f64,
        has_area: bool,
        area: f64,
        has_length: bool,
        length: f64,
        has_point: bool,
        point: [f64; 3],
        has_circle: bool,
        center: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        sweep: f64,
        /// The cylindrical face a rim that is no circle goes round
        /// (mitcad#6404).
        has_wall: bool,
        wall_radius: f64,
        /// A face's total boundary length (mitcad#3551).
        has_boundary_length: bool,
        boundary_length: f64,
        /// A face's outer boundary and its holes' boundaries apart
        /// (planar mitcad#4132, curved mitcad#4688).
        has_boundary_split: bool,
        outer_boundary_length: f64,
        inner_boundary_length: f64,
    }

    struct AnalysisSeparation {
        distance: f64,
        on_a: [f64; 3],
        on_b: [f64; 3],
        inside: bool,
        has_angle: bool,
        angle: f64,
    }

    /// Exact nearest-face distances at every vertex of two planar polygons.
    /// Convexity and the maximum are evaluated on the Rust side.
    struct AnalysisFaceGap {
        supported: bool,
        vertices_a: Vec<f64>,
        vertices_b: Vec<f64>,
        distances: Vec<f64>,
    }

    struct AnalysisPlane {
        origin: [f64; 3],
        normal: [f64; 3],
    }

    struct AnalysisDeviation {
        max: f64,
        rms: f64,
        at: [f64; 3],
        samples: usize,
        /// The points sampled; `samples` of them measured (mitcad#4992).
        points: usize,
        /// Every face with a point had one measured.
        every_face: bool,
        /// How long the points took, s.
        seconds: f64,
        /// The points not found within the resolution of a face, their
        /// seconds, and the seconds of the searches on free-form faces;
        /// the seconds of the questions whether points lie in a face.
        searched: usize,
        searched_seconds: f64,
        free_form_seconds: f64,
        classified_seconds: f64,
    }

    /// An edge's middle (T1d): half its length along it, with the unit
    /// tangent there.
    struct AnalysisEdgeMiddle {
        name: String,
        point: [f64; 3],
        tangent: [f64; 3],
        length: f64,
    }

    /// Points inside a named face (P5): x, y, z triples.
    struct AnalysisFacePoints {
        name: String,
        points: Vec<f64>,
    }

    /// A face an operation made or changed (mitcad#138): its area and
    /// points inside it, x, y, z triples.
    struct AnalysisNewFace {
        area: f64,
        points: Vec<f64>,
    }

    struct AnalysisComparison {
        step_bodies: Vec<String>,
        volume_a: f64,
        volume_b: f64,
        /// The boolean differences succeeded.
        has_differences: bool,
        a_minus_b: f64,
        b_minus_a: f64,
        relative_difference: f64,
        a_to_b: AnalysisDeviation,
        b_to_a: AnalysisDeviation,
        max_deviation: f64,
        /// Every point of both sides measured (mitcad#4992).
        complete: bool,
        bounds_difference: f64,
    }

    /// The room between two coaxial cylinders (mitcad#6575).
    struct AnalysisRing {
        origin: [f64; 3],
        axis: [f64; 3],
        length: f64,
        inner: f64,
        outer: f64,
    }

    /// An overlap without the rings of mating threads (mitcad#6575).
    struct AnalysisWithoutRings {
        excused: f64,
        remaining: f64,
        shape: SharedPtr<Shape>,
    }

    /// The point of a selection nearest a given one (mitcad#6677).
    struct AnalysisNearest {
        point: [f64; 3],
    }

    /// A cone past an end of a cylinder, by its places along the
    /// cylinder's axis (mitcad#6703).
    struct AnalysisEndCone {
        junction: f64,
        near_end: f64,
        far_end: f64,
        slope: f64,
    }

    /// How far faces reach along an axis; `found` false for no face
    /// (mitcad#6703).
    struct AnalysisSpan {
        found: bool,
        low: f64,
        high: f64,
    }

    unsafe extern "C++" {
        include!("bridge/analysis.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// Overlapping pairs of bodies.
        type AnalysisInterferences;
        /// A body cut by a plane.
        type AnalysisSection;

        /// Density in g/cm³.
        fn analysis_properties(shape: &Shape, density: f64) -> Result<AnalysisProperties>;

        /// Measures the shapes on all cores before they are asked for: their
        /// integrals and, with `boxes`, each one's box turned by its nine
        /// numbers of `turns` (row-major). Fails only when cancelled.
        fn analysis_measure_ahead(shapes: &ShapeList, turns: &[f64], boxes: bool) -> Result<()>;
        /// A body (empty name) or its faces, edges or vertices by name.
        fn analysis_measure(shape: &Shape, name: &str) -> Result<AnalysisMeasure>;
        fn analysis_between(
            a: &Shape,
            a_name: &str,
            b: &Shape,
            b_name: &str,
        ) -> Result<AnalysisSeparation>;
        fn analysis_nearest(
            shape: &Shape,
            name: &str,
            x: f64,
            y: f64,
            z: f64,
        ) -> Result<AnalysisNearest>;
        fn analysis_face_gap(
            a: &Shape,
            a_name: &str,
            b: &Shape,
            b_name: &str,
        ) -> Result<AnalysisFaceGap>;

        fn analysis_interferences(
            bodies: &ShapeList,
            min_volume: f64,
        ) -> Result<UniquePtr<AnalysisInterferences>>;
        fn count(self: &AnalysisInterferences) -> usize;
        fn first(self: &AnalysisInterferences, index: usize) -> usize;
        fn second(self: &AnalysisInterferences, index: usize) -> usize;
        fn volume(self: &AnalysisInterferences, index: usize) -> f64;
        fn shape(self: &AnalysisInterferences, index: usize) -> SharedPtr<Shape>;
        /// The pairs whose overlap could not be computed (mitcad#6392).
        fn uncomputed_count(self: &AnalysisInterferences) -> usize;
        fn uncomputed_first(self: &AnalysisInterferences, index: usize) -> usize;
        fn uncomputed_second(self: &AnalysisInterferences, index: usize) -> usize;
        /// What of an overlap lies outside the rings (mitcad#6575).
        fn analysis_without_rings(
            overlap: &Shape,
            rings: &[AnalysisRing],
        ) -> Result<AnalysisWithoutRings>;
        /// The cones that open away from a cylinder on its axis
        /// (mitcad#6703).
        fn analysis_end_cones(
            shape: &Shape,
            origin: &[f64; 3],
            direction: &[f64; 3],
            radius: f64,
            internal: bool,
        ) -> Result<Vec<AnalysisEndCone>>;
        /// How far the faces named reach along an axis (mitcad#6703).
        fn analysis_faces_along(
            shape: &Shape,
            faces: &[String],
            origin: &[f64; 3],
            direction: &[f64; 3],
        ) -> Result<AnalysisSpan>;

        fn analysis_section(
            shape: &Shape,
            plane: &AnalysisPlane,
        ) -> Result<UniquePtr<AnalysisSection>>;
        fn edge_count(self: &AnalysisSection) -> usize;
        fn face_count(self: &AnalysisSection) -> usize;
        fn length(self: &AnalysisSection) -> f64;
        fn area(self: &AnalysisSection) -> f64;
        fn hole_count(self: &AnalysisSection) -> usize;
        fn curves(self: &AnalysisSection) -> SharedPtr<Shape>;
        fn faces(self: &AnalysisSection) -> SharedPtr<Shape>;

        /// Null when the plane leaves the body whole.
        fn analysis_clip(shape: &Shape, plane: &AnalysisPlane) -> Result<SharedPtr<Shape>>;

        // Section Analysis of many bodies at once (mitcad#438): one plane
        // per shape, worked out on all cores, each with its own error.
        type AnalysisSections;
        type AnalysisClips;
        fn analysis_section_all(
            shapes: &ShapeList,
            planes: &[AnalysisPlane],
        ) -> Result<UniquePtr<AnalysisSections>>;
        fn count(self: &AnalysisSections) -> usize;
        /// Null when the section failed.
        fn section(self: &AnalysisSections, index: usize) -> UniquePtr<AnalysisSection>;
        /// Why it failed; empty when it did not.
        fn error(self: &AnalysisSections, index: usize) -> String;
        /// Items not started when the calling thread's geometry is told to
        /// stop fail as cancelled.
        fn analysis_clip_all(
            shapes: &ShapeList,
            planes: &[AnalysisPlane],
        ) -> Result<UniquePtr<AnalysisClips>>;
        fn count(self: &AnalysisClips) -> usize;
        /// Null when the plane leaves the body whole, or when its clip
        /// failed.
        fn shape(self: &AnalysisClips, index: usize) -> SharedPtr<Shape>;
        /// Why the clip failed; empty when it did not.
        fn error(self: &AnalysisClips, index: usize) -> String;
        /// What another thread may read of each shape (mitcad#438): a copy
        /// sharing no sub-shape with it (same names), or null when the plane
        /// passes it (its kept box then tells its clip and section), or null
        /// with an error.
        fn analysis_detach_all(
            shapes: &ShapeList,
            planes: &[AnalysisPlane],
        ) -> Result<UniquePtr<AnalysisClips>>;
        /// Copies that share no sub-shape with the shapes, for an export on
        /// another thread (mitcad#7241); what the shapes share among
        /// themselves the copies share alike.
        fn analysis_independent_copies(shapes: &ShapeList) -> Result<UniquePtr<ShapeList>>;

        /// The bodies together against a STEP file's bodies: all of them
        /// with an empty `step_body`, else the one with that name, or that
        /// 0-based index; for at most `seconds` (0: no limit), without the
        /// boolean differences when no sample lies farther than
        /// `booleans_above` (0: always with them).
        fn analysis_compare_step(
            bodies: &ShapeList,
            path: &str,
            step_body: &str,
            samples: usize,
            fuzzy: f64,
            seconds: f64,
            booleans_above: f64,
        ) -> Result<AnalysisComparison>;

        // .f3d import (T1).
        /// The bodies `a` together against the bodies `b` together, for
        /// at most `seconds` (0: no limit), without the boolean differences
        /// when no sample lies farther than `booleans_above` (0: always
        /// with them), with no sample points of `b`'s faces narrower than
        /// `b_sliver_width` (0: every face's; mitcad#5063), a point found
        /// within `resolution` of the other side measured there
        /// (mitcad#5394), and with both sides' volumes when `volumes` (0
        /// without; mitcad#6072).
        #[allow(clippy::too_many_arguments)]
        fn analysis_compare_shapes(
            a: &ShapeList,
            b: &ShapeList,
            samples: usize,
            fuzzy: f64,
            seconds: f64,
            booleans_above: f64,
            b_sliver_width: f64,
            resolution: f64,
            volumes: bool,
        ) -> Result<AnalysisComparison>;
        /// Distances of points (x, y, z triples) from the shape's faces.
        fn analysis_boundary_distances(shape: &Shape, points: &[f64]) -> Result<Vec<f64>>;
        /// Whether points (x, y, z triples) lie inside the shape's solids.
        fn analysis_points_inside(shape: &Shape, points: &[f64]) -> Result<Vec<bool>>;
        /// Where a segment (two x, y, z triples) crosses the shape's
        /// faces: pairs of the fraction along it and -1 entering the
        /// material, +1 leaving it, in order along it.
        fn analysis_segment_crossings(shape: &Shape, segment: &[f64]) -> Result<Vec<f64>>;
        /// `analysis_segment_crossings` of several segments (six values
        /// each), each face set up once: per segment the number of its
        /// crossings, then their pairs.
        fn analysis_segments_crossings(shape: &Shape, segments: &[f64]) -> Result<Vec<f64>>;
        fn analysis_face_count(shape: &Shape) -> Result<usize>;
        fn analysis_edge_count(shape: &Shape) -> Result<usize>;
        /// Every named edge's middle, in the shape's edge order.
        fn analysis_edge_middles(shape: &Shape) -> Result<Vec<AnalysisEdgeMiddle>>;
        /// Points inside every named face, in the shape's face order (P5).
        fn analysis_face_points(shape: &Shape) -> Result<Vec<AnalysisFacePoints>>;
        /// The faces of `after` that none of `before` has, with up to
        /// `count` points each, in its face order (mitcad#138).
        fn analysis_new_faces(
            before: &ShapeList,
            after: &Shape,
            count: usize,
        ) -> Result<Vec<AnalysisNewFace>>;
        /// The volume a change makes from the faces it changed and its
        /// slack from their edges (mitcad#235), then the largest tolerance
        /// of an edge of the faces it added (mitcad#4837).
        fn analysis_changed_volume(before: &ShapeList, after: &ShapeList) -> Result<Vec<f64>>;
        /// A box that holds each face (x, y, z minimum, then maximum), in
        /// the shape's face order (mitcad#119).
        fn analysis_face_boxes(shape: &Shape) -> Result<Vec<f64>>;
    }
}

use mitcad_model::analysis::{
    CircleMeasure, Comparison, Deviation, Measurement, PhysicalProperties, Separation,
};

fn rows(values: [f64; 9]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| values[3 * i + j]))
}

pub fn properties(p: ffi::AnalysisProperties) -> PhysicalProperties {
    PhysicalProperties {
        volume: p.volume,
        area: p.area,
        mass: p.mass,
        center_of_mass: p.center,
        inertia: rows(p.inertia),
        principal_moments: p.principal_moments,
        principal_axes: rows(p.principal_axes),
    }
}

pub fn measurement(m: ffi::AnalysisMeasure) -> Measurement {
    Measurement {
        kind: m.kind,
        volume: m.has_volume.then_some(m.volume),
        area: m.has_area.then_some(m.area),
        length: m.has_length.then_some(m.length),
        point: m.has_point.then_some(m.point),
        circle: m.has_circle.then_some(CircleMeasure {
            center: m.center,
            axis: m.axis,
            radius: m.radius,
            sweep: m.sweep,
        }),
        wall_radius: m.has_wall.then_some(m.wall_radius),
        boundary_length: m.has_boundary_length.then_some(m.boundary_length),
        outer_boundary_length: m.has_boundary_split.then_some(m.outer_boundary_length),
        inner_boundary_length: m.has_boundary_split.then_some(m.inner_boundary_length),
    }
}

pub fn separation(s: ffi::AnalysisSeparation) -> Separation {
    Separation {
        distance: s.distance,
        on_a: s.on_a,
        on_b: s.on_b,
        inside: s.inside,
        angle: s.has_angle.then_some(s.angle),
    }
}

/// Distance to a convex set is convex. Its maximum on a polygon is
/// therefore attained at a vertex; checking both directions gives the
/// symmetric Hausdorff distance without sampling or extending the faces.
pub fn maximum_face_gap(gap: ffi::AnalysisFaceGap) -> Option<f64> {
    if !gap.supported {
        return None;
    }
    mitcad_model::analysis::maximum_polygon_face_gap(
        &gap.vertices_a,
        &gap.vertices_b,
        &gap.distances,
    )
}

fn deviation(d: &ffi::AnalysisDeviation) -> Deviation {
    Deviation {
        max: d.max,
        rms: d.rms,
        at: d.at,
        samples: d.samples,
        points: d.points,
        every_face: d.every_face,
        seconds: d.seconds,
        searched: d.searched,
        searched_seconds: d.searched_seconds,
        free_form_seconds: d.free_form_seconds,
        classified_seconds: d.classified_seconds,
    }
}

pub fn comparison(c: ffi::AnalysisComparison) -> Comparison {
    let differences = c.has_differences;
    Comparison {
        a_to_b: deviation(&c.a_to_b),
        b_to_a: deviation(&c.b_to_a),
        step_bodies: c.step_bodies,
        volume_a: c.volume_a,
        volume_b: c.volume_b,
        a_minus_b: differences.then_some(c.a_minus_b),
        b_minus_a: differences.then_some(c.b_minus_a),
        relative_difference: differences.then_some(c.relative_difference),
        max_deviation: c.max_deviation,
        complete: c.complete,
        bounds_difference: c.bounds_difference,
    }
}
