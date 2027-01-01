// SPDX-License-Identifier: MIT
//! The radius of a rounding on a finished body, read and set (mitcad#8202,
//! `geometry/include/mitcad/geometry/rounding_radius.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// `mitcad_model::kernel::Rounding`; `found` false for a face that is no
    /// rounding of one radius.
    struct RoundingInfo {
        found: bool,
        radius: f64,
        measured: bool,
    }

    unsafe extern "C++" {
        include!("bridge/rounding_radius.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// geometry::rounding_of of one face.
        fn rounding_of(body: &Shape, face: &str) -> Result<RoundingInfo>;

        /// The roundings the faces belong to at the radius, between the same
        /// faces beside them.
        fn set_rounding_radius(
            feature: &str,
            body: &Shape,
            faces: &[String],
            radius: f64,
        ) -> Result<SharedPtr<Shape>>;
    }
}
