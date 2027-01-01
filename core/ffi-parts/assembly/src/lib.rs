// SPDX-License-Identifier: MIT
//! Assemblies (W-156): components, joints, motion, libraries, properties and
//! what the BUILD tab places, their queries and commands compiled for the
//! OCCT kernel; designs edited in place.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::Document;
use mitcad_model::build::BuildMeta;
use mitcad_model_api::parts::{Answers, Families};
use mitcad_model_api::{ApiError, UrdfExportApi};
use serde_json::Value;

type Model = Document<OcctKernel>;

/// Whether an output file may be written: an error in words when not.
pub type OutputCheck<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// What answers the queries of this part.
pub fn answers() -> Answers<OcctKernel> {
    Answers::assembly()
}

/// The families of commands of this part.
pub fn families() -> Families<OcctKernel> {
    Families::assembly()
}

/// [`UrdfExportApi::export_urdf_checked`].
pub fn export_urdf_checked(
    doc: &mut Model,
    request: &str,
    check: OutputCheck<'_>,
) -> Result<Value, ApiError> {
    doc.export_urdf_checked(request, check)
}

/// [`mitcad_model_api::in_place_target`].
pub fn in_place_target(holder: &Model, request: &str) -> Result<String, ApiError> {
    mitcad_model_api::in_place_target(holder, request)
}

/// [`mitcad_model_api::begin_edit_in_place`].
pub fn begin_edit_in_place(
    linked: &mut Model,
    holder: &Model,
    request: &str,
) -> Result<String, ApiError> {
    mitcad_model_api::begin_edit_in_place(linked, holder, request)
}

/// [`mitcad_model_api::finish_edit_in_place`].
pub fn finish_edit_in_place(
    holder: &mut Model,
    linked: &mut Model,
    request: &str,
) -> Result<String, ApiError> {
    mitcad_model_api::finish_edit_in_place(holder, linked, request)
}

/// The hole frames of a library's connector that lie on no hole of its
/// design ([`mitcad_model::build::hole_frame_problems`]), the design
/// evaluated; none for a design that cannot be read or evaluated, which the
/// rest of the library's check names.
pub fn hole_frame_problems(design: &str, meta: &BuildMeta) -> Vec<String> {
    let Ok(doc) = Document::from_json(design, OcctKernel) else {
        return Vec::new();
    };
    let Ok(evaluated) = mitcad_model::internal::features::evaluate_source(&OcctKernel, doc.state())
    else {
        return Vec::new();
    };
    mitcad_model_commands::build::hole_frame_problems(
        &OcctKernel,
        meta,
        &evaluated.mounts,
        &evaluated.bodies,
    )
}
