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
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{KernelError, WrapBodySpec};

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
