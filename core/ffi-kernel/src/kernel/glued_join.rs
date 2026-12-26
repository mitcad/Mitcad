// SPDX-License-Identifier: MIT
//! Copies glued onto a body: a pattern built once joins its copies of
//! added material without working out a tangent contact again
//! (mitcad#3815; `geometry/include/mitcad/geometry/boolean.hpp`'s
//! `glued_join`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/glued_join.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The glued join of `tool` with `body`: null unless it is their
        /// union.
        fn glued_join(body: &Shape, tool: &Shape) -> Result<SharedPtr<Shape>>;
    }
}
