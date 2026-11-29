// SPDX-License-Identifier: MIT
//! Midsurface: the mid-surface of a thin-walled solid
//! (`geometry/include/mitcad/geometry/midsurface.hpp`, mitcad#2643).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// One patch of the mid-surface: its faces' name, the wall's faces on
    /// either side, its thickness (mean, least, greatest) and its area.
    struct MidsurfacePatchData {
        face: String,
        first: Vec<String>,
        second: Vec<String>,
        thickness: f64,
        min_thickness: f64,
        max_thickness: f64,
        area: f64,
    }

    /// What a midsurface made besides its shape: the patches, the faces
    /// of the solid left out and the picked pairs that are no wall.
    struct MidsurfaceInfo {
        patches: Vec<MidsurfacePatchData>,
        unmatched: Vec<String>,
        unmatched_pairs: u32,
    }

    unsafe extern "C++" {
        include!("bridge/midsurface.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The surface body and what was found making it.
        type MidsurfaceMade;

        /// The mid-surface of the body's walls; `firsts[i]` and
        /// `seconds[i]` a picked pair (none: the walls searched for).
        fn midsurface(
            feature: &str,
            body: &Shape,
            firsts: &[String],
            seconds: &[String],
        ) -> Result<UniquePtr<MidsurfaceMade>>;
        fn shape(self: &MidsurfaceMade) -> SharedPtr<Shape>;
        fn info(self: &MidsurfaceMade) -> MidsurfaceInfo;
    }
}
