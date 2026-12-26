// SPDX-License-Identifier: MIT
//! Vertex chamfers (mitcad#3943): corners of a solid cut off by the
//! triangle through points on their three edges
//! (`geometry/include/mitcad/geometry/vertex_chamfer.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// One of a corner's edges with its distance from the vertex.
    struct VertexChamferEdge {
        edge: String,
        distance: f64,
    }

    /// [`mitcad_model::kernel::VertexChamfer`]: `edges` empty for one
    /// `distance` along each of the vertex's three edges.
    struct VertexChamferCorner {
        vertex: String,
        distance: f64,
        edges: Vec<VertexChamferEdge>,
    }

    unsafe extern "C++" {
        include!("bridge/vertex_chamfer.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// geometry::vertex_chamfer on the body; a corner it refuses is an
        /// error in words with its places.
        fn vertex_chamfer(
            feature: &str,
            body: &Shape,
            corners: &[VertexChamferCorner],
        ) -> Result<SharedPtr<Shape>>;
    }
}
