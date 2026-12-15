// SPDX-License-Identifier: MIT
//! Knurls (mitcad#4614; `geometry/include/mitcad/geometry/knurl.hpp`): a
//! knurled band of DIN 82 / ISO 13444 built at once on cylindrical faces.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/knurl.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        /// The knurled body and the knurled bands alone.
        type KnurlResult;

        /// `geometry::knurl`: `form` 0 straight, 1 diagonal left, 2
        /// diagonal right, 3 crossed raised, 4 crossed sunken; per face
        /// (`faces`) its teeth and depth; the band over the whole face with
        /// `full_length`, else `length` from `offset` measured from the
        /// high end with `high_end`.
        #[allow(clippy::too_many_arguments)]
        fn knurl(
            feature: &str,
            body: &Shape,
            form: u8,
            angle: f64,
            faces: &[String],
            teeth: &[u32],
            depths: &[f64],
            full_length: bool,
            length: f64,
            offset: f64,
            high_end: bool,
        ) -> Result<SharedPtr<KnurlResult>>;

        fn knurled_body(result: &KnurlResult) -> SharedPtr<Shape>;
        fn knurled_band(result: &KnurlResult) -> SharedPtr<Shape>;
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{KernelError, KnurlForm, KnurlSpec, Knurled};

use super::{Shape, failed, occt};

/// [`mitcad_model::kernel::Kernel::knurl`] with OCCT.
pub fn knurl(
    body: &SharedPtr<Shape>,
    spec: &KnurlSpec<'_>,
) -> Result<Knurled<SharedPtr<Shape>>, KernelError> {
    let form = match spec.form {
        KnurlForm::Straight => 0,
        KnurlForm::DiagonalLeft => 1,
        KnurlForm::DiagonalRight => 2,
        KnurlForm::CrossedRaised => 3,
        KnurlForm::CrossedSunken => 4,
    };
    let faces: Vec<String> = spec.faces.iter().map(|f| f.face.to_string()).collect();
    let teeth: Vec<u32> = spec.faces.iter().map(|f| f.teeth).collect();
    let depths: Vec<f64> = spec.faces.iter().map(|f| f.depth).collect();
    let (full_length, length, offset, high_end) = match spec.part {
        Some((length, offset, high_end)) => (false, length, offset, high_end),
        None => (true, 0.0, 0.0, true),
    };
    let result = ffi::knurl(
        &spec.feature.to_string(),
        occt(body)?,
        form,
        spec.angle,
        &faces,
        &teeth,
        &depths,
        full_length,
        length,
        offset,
        high_end,
    )
    .map_err(failed)?;
    let result = result
        .as_ref()
        .ok_or_else(|| KernelError::failed("the knurl gave no result"))?;
    Ok(Knurled {
        body: ffi::knurled_body(result),
        band: ffi::knurled_band(result),
    })
}
