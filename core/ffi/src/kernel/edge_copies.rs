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
        /// one new compound, in the order named, copy k named after
        /// `curves[k]` (none, or one per edge; mitcad#3441); an error in
        /// words for a name that is not one edge of the shape.
        fn edge_copies(
            shape: &Shape,
            edges: &[String],
            curves: &[String],
        ) -> Result<SharedPtr<Shape>>;
        /// How many edges of the shape bound no face.
        fn free_curve_count(shape: &Shape) -> usize;
        /// The own names of the shape's free curves in its edge order, an
        /// empty text for one without (mitcad#3475).
        fn free_curve_names(shape: &Shape) -> Vec<String>;
        /// A new shape whose free curve k carries `curves[k]` as its own
        /// name, none for an empty text (mitcad#3475); an error in words
        /// for not one name per free curve or two names the same.
        fn with_free_curve_names(shape: &Shape, curves: &[String]) -> Result<SharedPtr<Shape>>;
        /// The one free edge the opening picks (its index among the open
        /// boundaries, the faces that narrow its edges down, x, y, z of
        /// each point), copied as the only edge of a new shape, named after
        /// `curve` (mitcad#6374); an error in words when it picks none or
        /// several.
        fn free_edge_copy(
            body: &Shape,
            index: i32,
            faces: &[String],
            at: &[f64],
            curve: &str,
        ) -> Result<SharedPtr<Shape>>;
    }
}
