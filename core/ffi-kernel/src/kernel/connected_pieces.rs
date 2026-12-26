// SPDX-License-Identifier: MIT
//! Separate pieces of a body: its solids and its sheets apart, which Split
//! Body's Separate Pieces keeps some of (mitcad#3208;
//! `geometry/include/mitcad/geometry/connected_pieces.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/connected_pieces.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;

        /// Each solid and each group of faces outside solids joined through
        /// shared edges, with their face names, where they are in the
        /// shape, in geometric order.
        fn connected_pieces(shape: &Shape) -> Result<UniquePtr<ShapeList>>;
    }
}
