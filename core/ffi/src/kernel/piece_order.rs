// SPDX-License-Identifier: MIT
//! The order of a split face's pieces: a pattern built once numbers its
//! copies' pieces as the copy-by-copy build does (mitcad#3751;
//! `geometry/include/mitcad/geometry/piece_order.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/piece_order.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The faces at these indices of the shape's face order in the
        /// order the kernel numbers the pieces that share a name: their
        /// positions in `faces`.
        fn face_piece_order(shape: &Shape, faces: &[u32]) -> Result<Vec<u32>>;
    }
}
