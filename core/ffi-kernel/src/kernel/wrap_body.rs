// SPDX-License-Identifier: MIT
//! Wrap Body (mitcad#5024; `geometry/include/mitcad/geometry/wrap_body.hpp`):
//! bodies bent round an axis parallel to a neutral plane.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/wrap_body.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// `geometry::wrap_body`: `origin`, `along` and `away` three numbers
        /// each (the foot of the axis on the neutral plane, the axis'
        /// direction, the plane's normal away from the axis); `full_turn`
        /// a body that goes once round (mitcad#5420).
        fn wrap_body(
            body: &Shape,
            origin: &[f64],
            along: &[f64],
            away: &[f64],
            radius: f64,
            full_turn: bool,
        ) -> Result<SharedPtr<Shape>>;
        /// `geometry::wrap_extent` of the same axis and plane: the least s,
        /// t and h, then the greatest ones (mitcad#7461).
        fn wrap_extent(
            body: &Shape,
            origin: &[f64],
            along: &[f64],
            away: &[f64],
            radius: f64,
        ) -> Result<Vec<f64>>;
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{BoundingBox, KernelError, WrapBodySpec};

use super::{Shape, failed, occt};

/// [`mitcad_model::kernel::Kernel::wrap_body`] with OCCT.
pub fn wrap_body(
    body: &SharedPtr<Shape>,
    spec: &WrapBodySpec,
) -> Result<SharedPtr<Shape>, KernelError> {
    let wrapped = ffi::wrap_body(
        occt(body)?,
        &spec.origin,
        &spec.along,
        &spec.away,
        spec.radius,
        spec.full_turn,
    )
    .map_err(failed)?;
    if wrapped.is_null() {
        return Err(KernelError::failed("the wrap gave no body"));
    }
    Ok(wrapped)
}

/// [`mitcad_model::kernel::Kernel::wrap_extent`] with OCCT.
pub fn wrap_extent(
    body: &SharedPtr<Shape>,
    spec: &WrapBodySpec,
) -> Result<Option<BoundingBox>, KernelError> {
    let extent = ffi::wrap_extent(
        occt(body)?,
        &spec.origin,
        &spec.along,
        &spec.away,
        spec.radius,
    )
    .map_err(failed)?;
    let [s0, t0, h0, s1, t1, h1] = extent[..] else {
        return Ok(None);
    };
    Ok(Some(BoundingBox {
        min: [s0, t0, h0],
        max: [s1, t1, h1],
    }))
}
