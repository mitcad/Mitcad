// SPDX-License-Identifier: MIT
//! Surface types of faces (mitcad#5960): each face's stored surface type
//! and, for a spline face on a plane, cylinder, cone, sphere or torus
//! within 1e-7 mm, that surface's, for Surface Type Analysis
//! (`geometry/include/mitcad/geometry/surface_type.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// [`mitcad_model::kernel::FaceSurfaceType`]: `analytic` empty for
    /// none.
    struct FaceSurfaceTypeInfo {
        surface: String,
        analytic: String,
    }

    unsafe extern "C++" {
        include!("bridge/surface_types.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// Every face's types, in the shape's face order
        /// (`geometry::face_surface_types`).
        fn face_surface_types(shape: &Shape) -> Result<Vec<FaceSurfaceTypeInfo>>;
    }
}

use mitcad_model::kernel::FaceSurfaceType;

/// The bridge's answer in the model's terms.
pub(super) fn face_surface_types(found: Vec<ffi::FaceSurfaceTypeInfo>) -> Vec<FaceSurfaceType> {
    found
        .into_iter()
        .map(|f| FaceSurfaceType {
            surface: f.surface,
            analytic: (!f.analytic.is_empty()).then_some(f.analytic),
        })
        .collect()
}
