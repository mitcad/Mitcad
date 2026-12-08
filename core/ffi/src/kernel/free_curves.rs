// SPDX-License-Identifier: MIT
//! Free curves of given geometry: a sketch's curves as one shape of free
//! edges, which the IGES writer writes as wire geometry (mitcad#3540;
//! `geometry/include/mitcad/geometry/free_curves.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/free_curves.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type SweepCurve = crate::kernel::sweeps::ffi::SweepCurve;

        /// The curves (kinds as `SweepCurve` says) as the free edges of
        /// one new compound, in the order given; an error in words for no
        /// curves, a curve without length or inconsistent data.
        fn free_curves(curves: &[SweepCurve]) -> Result<SharedPtr<Shape>>;
    }
}

use cxx::SharedPtr;
use mitcad_model::{Curve3, KernelError, PathCurve};

use super::{Shape, failed, sweeps};

/// [`mitcad_model::kernel::Kernel::free_curves`] with OCCT.
pub fn free_curves(curves: &[Curve3]) -> Result<SharedPtr<Shape>, KernelError> {
    if curves.is_empty() {
        return Err(KernelError::failed("free curves: no curves are given"));
    }
    if curves.iter().any(|c| matches!(c, Curve3::Point(_))) {
        return Err(KernelError::failed("free curves: a point is not a curve"));
    }
    let input: Vec<sweeps::ffi::SweepCurve> = curves
        .iter()
        .map(|curve| {
            sweeps::curve(&PathCurve {
                name: String::new(),
                curve: curve.clone(),
            })
        })
        .collect();
    ffi::free_curves(&input).map_err(failed)
}
