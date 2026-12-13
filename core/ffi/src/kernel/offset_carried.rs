// SPDX-License-Identifier: MIT
//! Offset Face carrying its tangent chain (mitcad#4531): the faces offset
//! with the smooth faces running along them, the roundings across them made
//! again at their radius (`geometry/include/mitcad/geometry/faceops.hpp`,
//! `offset_faces_carrying_tangent`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/offset_carried.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The faces offset by the distance, the faces joined smoothly to
        /// them that run along them moved with them, the roundings across
        /// made again at their radius.
        fn offset_faces_carrying_tangent(
            feature: &str,
            body: &Shape,
            faces: &[String],
            distance: f64,
        ) -> Result<SharedPtr<Shape>>;
    }
}
