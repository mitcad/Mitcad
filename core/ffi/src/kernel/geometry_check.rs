// SPDX-License-Identifier: MIT
//! Check Geometry (mitcad#3113): what is wrong with a body's B-rep, each
//! finding with the faces, edges and vertices it is about by name, and the
//! gaps between bodies' free edges (mitcad#3307)
//! (`geometry/include/mitcad/geometry/geometry_check.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// `mitcad_model::kernel::GeometryCheckSpec`: the gap and small
    /// geometry limits (mm) and whether crossing faces are looked for.
    struct GeometryCheckParams {
        gap: f64,
        small: f64,
        intersections: bool,
    }

    /// `mitcad_model::kernel::OpeningName`: an opening by the faces along
    /// it and its place among the openings along the same faces.
    struct OpeningNameInfo {
        faces: Vec<String>,
        index: u32,
    }

    /// `mitcad_model::kernel::FreeEdgeName`: a free edge by its opening
    /// (an index of the openings) and its middle.
    struct FreeEdgeInfo {
        opening: u32,
        at: [f64; 3],
    }

    /// One finding (`mitcad_model::kernel::GeometryFinding`): `kind`,
    /// `severity` and `part` in the geometry's words; the faces (each by
    /// its first name), edges and vertices it is about by name, those
    /// without one and not named by their opening counted in `unnamed`;
    /// `bounds` x, y, z low, then high; `opening` an opening's loop (-1
    /// for none); `free_edges` its free edges without a name.
    struct GeometryFindingInfo {
        kind: String,
        severity: String,
        part: String,
        faces: Vec<String>,
        edges: Vec<String>,
        vertices: Vec<String>,
        unnamed: u32,
        value: f64,
        largest: f64,
        closed: bool,
        at: [f64; 3],
        from: [f64; 3],
        to: [f64; 3],
        bounds: [f64; 6],
        detail: String,
        opening: i32,
        free_edges: Vec<FreeEdgeInfo>,
    }

    /// `mitcad_model::kernel::GeometryCheckReport`: `kinds` the words of
    /// the kinds in the check's order, `counts` every finding of each.
    struct GeometryCheckInfo {
        solid: bool,
        valid: bool,
        intersections_failed: bool,
        faces: u32,
        edges: u32,
        vertices: u32,
        kinds: Vec<String>,
        counts: Vec<u32>,
        findings: Vec<GeometryFindingInfo>,
        openings: Vec<OpeningNameInfo>,
    }

    /// A body's placement for the gaps between bodies (mitcad#3307):
    /// `p' = linear · p + translation`, `linear` row-major.
    struct GapPlacement {
        linear: [f64; 9],
        translation: [f64; 3],
    }

    /// One edge of a gap between bodies (`mitcad_model::kernel::GapSide`):
    /// its body (an index of the bodies), the edge by name, or by its
    /// opening and middle, or counted in `unnamed`.
    struct GapSideInfo {
        body: u32,
        edges: Vec<String>,
        free_edges: Vec<FreeEdgeInfo>,
        unnamed: u32,
    }

    /// A gap between two bodies' free edges (`mitcad_model::kernel::
    /// BodyGap`): `from`, `to` and `bounds` where the bodies are placed,
    /// `from_in_first` and `to_in_first` in the first body's coordinates.
    struct BodyGapInfo {
        first: GapSideInfo,
        second: GapSideInfo,
        value: f64,
        largest: f64,
        from: [f64; 3],
        to: [f64; 3],
        from_in_first: [f64; 3],
        to_in_first: [f64; 3],
        bounds: [f64; 6],
    }

    /// One body's openings as they are named.
    struct BodyOpeningsInfo {
        openings: Vec<OpeningNameInfo>,
    }

    /// `mitcad_model::kernel::BodyGapsReport`: every gap found, those
    /// listed, each body's openings.
    struct BodyGapsInfo {
        found: u32,
        gaps: Vec<BodyGapInfo>,
        openings: Vec<BodyOpeningsInfo>,
    }

    unsafe extern "C++" {
        include!("bridge/geometry_check.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// geometry::check_geometry of the shape within the limits.
        fn check_geometry(shape: &Shape, params: &GeometryCheckParams)
        -> Result<GeometryCheckInfo>;

        /// geometry::check_gaps_between of the shapes, each placed by its
        /// placement, within the gap limit (mitcad#3307).
        fn check_gaps_between(
            shapes: &ShapeList,
            places: &[GapPlacement],
            params: &GeometryCheckParams,
        ) -> Result<BodyGapsInfo>;
    }
}
