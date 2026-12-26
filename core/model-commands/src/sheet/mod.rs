// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::sheet` that lives in this crate.

// A cylindrical or conical face laid flat at its own size for Export Face
// as DXF (mitcad#4131).
pub mod developed_face;

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::sheet_charts::{
    BoundedCurve2, MaterialRegion, ParamSpan, SheetFaceDevelopment,
};
pub(crate) mod rederive {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::sheet::rederive::regions;
}
