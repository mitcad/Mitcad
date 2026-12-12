// SPDX-License-Identifier: MIT
//! Replace face carrying its tangent chain (mitcad#4429): the faces
//! replaced moved onto a planar target with the faces tangent to them moved
//! along (`geometry/include/mitcad/geometry/faceops.hpp`,
//! `replace_faces_carrying_tangent`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/replace_carried.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;
        type ToolSpec = crate::kernel::faceops::ffi::ToolSpec;

        /// The faces replaced by the target, the faces tangent to them
        /// moved with them by the same translation.
        fn replace_faces_carrying_tangent(
            feature: &str,
            body: &Shape,
            faces: &[String],
            target: &ToolSpec,
            target_shapes: &ShapeList,
        ) -> Result<SharedPtr<Shape>>;
    }
}
