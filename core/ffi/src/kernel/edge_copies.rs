// SPDX-License-Identifier: MIT
//! Copies of a body's edges as free curves, which a Reference Geometry
//! collects with whole bodies and faces into one body (mitcad#3360;
//! `geometry/include/mitcad/geometry/edge_copies.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/edge_copies.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The named edges (each name one edge) copied as free curves of
        /// one new compound, in the order named; an error in words for a
        /// name that is not one edge of the shape.
        fn edge_copies(shape: &Shape, edges: &[String]) -> Result<SharedPtr<Shape>>;
        /// How many edges of the shape bound no face.
        fn free_curve_count(shape: &Shape) -> usize;
    }
}
