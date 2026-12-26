// SPDX-License-Identifier: MIT
//! The face names of the BUILD tab's derived parts
//! (`geometry/include/mitcad/geometry/build.hpp`, mitcad#375).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/build.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The shape with `from[i]` renamed `to[i]` and every other face
        /// name n `<prefix>(n)` (n itself for an empty prefix).
        fn rename_faces(
            shape: &Shape,
            prefix: &str,
            from: &[String],
            to: &[String],
        ) -> Result<SharedPtr<Shape>>;

        /// The names the shape's faces, open edges and free curves carry,
        /// each once (mitcad#6081).
        fn carried_names(shape: &Shape) -> Result<Vec<String>>;
        /// The shape with each carried name `from[i]` as `to[i]`, its B-rep
        /// shared; an error for a name that is not in `from`.
        fn with_carried_names(
            shape: &Shape,
            from: &[String],
            to: &[String],
        ) -> Result<SharedPtr<Shape>>;
    }
}
