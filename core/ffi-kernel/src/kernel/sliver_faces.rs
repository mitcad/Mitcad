// SPDX-License-Identifier: MIT
//! Faces narrower than a tolerance taken out of stored bodies (mitcad#4822;
//! `geometry/include/mitcad/geometry/sliver_faces.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/sliver_faces.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        /// What `geometry::clean_sliver_faces` did.
        type SliverCleaningResult;

        /// `geometry::clean_sliver_faces`.
        fn clean_sliver_faces(
            body: &Shape,
            tolerance: f64,
        ) -> Result<SharedPtr<SliverCleaningResult>>;

        /// Null when no face was taken out.
        fn sliver_cleaned_body(result: &SliverCleaningResult) -> SharedPtr<Shape>;
        fn sliver_cleaned_faces(result: &SliverCleaningResult) -> u32;
        fn sliver_cleaning_details(result: &SliverCleaningResult) -> String;
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{KernelError, SliverCleaned};

use super::{Shape, failed, occt};

/// [`mitcad_model::kernel::Kernel::clean_sliver_faces`] with OCCT.
pub fn clean_sliver_faces(
    body: &SharedPtr<Shape>,
    tolerance: f64,
) -> Result<Option<SliverCleaned<SharedPtr<Shape>>>, KernelError> {
    let result = ffi::clean_sliver_faces(occt(body)?, tolerance).map_err(failed)?;
    let result = result
        .as_ref()
        .ok_or_else(|| KernelError::failed("the cleaning gave no result"))?;
    let cleaned = ffi::sliver_cleaned_body(result);
    if cleaned.is_null() {
        return Ok(None);
    }
    Ok(Some(SliverCleaned {
        body: cleaned,
        faces: ffi::sliver_cleaned_faces(result) as usize,
        details: ffi::sliver_cleaning_details(result),
    }))
}
