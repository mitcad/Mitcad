// SPDX-License-Identifier: MIT
//! Solid offsets: a solid grown by a distance on every side, as a Combine
//! cut's clearance grows its tools (mitcad#2928;
//! `geometry/include/mitcad/geometry/faceops.hpp`, `offset_solid`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/solid_offset.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The solid `body` grown by `distance` mm on every side, with
        /// sharp edges; the faces keep their names.
        fn offset_solid(feature: &str, body: &Shape, distance: f64) -> Result<SharedPtr<Shape>>;

        fn insertion_prism(
            feature: &str,
            part: &Shape,
            axis_at: [f64; 3],
            direction: [f64; 3],
            travel: f64,
            from_back: bool,
            axis_covers_silhouette: &mut bool,
        ) -> Result<SharedPtr<Shape>>;
    }
}
