// SPDX-License-Identifier: MIT
//! Simulation studies (W-156) and what they are made for (wings, airfoils,
//! propellers, fans, flow data): their queries and commands compiled for
//! the OCCT kernel; the solves, meshes, ranges and flights prepared here and
//! run on any thread.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_flight::FlightSession;
use mitcad_model::Document;
use mitcad_model_api::parts::{Answers, Families};
use mitcad_model_api::{
    ApiError, PreparedFlight, PreparedMeshEstimate, PreparedMeshing, PreparedRange, PreparedSolve,
};
use serde_json::Value;

type Model = Document<OcctKernel>;

/// What answers the queries of this part.
pub fn answers() -> Answers<OcctKernel> {
    Answers::simulation()
}

/// The families of commands of this part.
pub fn families() -> Families<OcctKernel> {
    Families::simulation()
}

/// [`mitcad_model_api::prepare_simulation_solve`].
pub fn prepare_simulation_solve(doc: &Model, request: &str) -> Result<PreparedSolve, ApiError> {
    mitcad_model_api::prepare_simulation_solve(doc, request)
}

/// [`mitcad_model_api::prepare_simulation_mesh`].
pub fn prepare_simulation_mesh(doc: &Model, request: &str) -> Result<PreparedMeshing, ApiError> {
    mitcad_model_api::prepare_simulation_mesh(doc, request)
}

/// [`mitcad_model_api::prepare_simulation_mesh_estimate`].
pub fn prepare_simulation_mesh_estimate(
    doc: &Model,
    request: &str,
) -> Result<PreparedMeshEstimate<OcctKernel>, ApiError> {
    mitcad_model_api::prepare_simulation_mesh_estimate(doc, request)
}

/// [`PreparedMeshEstimate::run`].
pub fn run_mesh_estimate(estimate: &PreparedMeshEstimate<OcctKernel>) -> Value {
    estimate.run(&OcctKernel)
}

/// [`mitcad_model_api::prepare_simulation_range`].
pub fn prepare_simulation_range(
    doc: &Model,
    request: &str,
) -> Result<PreparedRange<OcctKernel>, ApiError> {
    mitcad_model_api::prepare_simulation_range(doc, request)
}

/// [`PreparedRange::run`].
pub fn run_simulation_range(range: &PreparedRange<OcctKernel>) -> Result<Value, ApiError> {
    range.run()
}

/// [`mitcad_model_api::prepare_flight`].
pub fn prepare_flight(doc: &Model, study: &str) -> Result<FlightSession, ApiError> {
    mitcad_model_api::prepare_flight(doc, study)
}

/// [`mitcad_model_api::prepare_simulation_flight`].
pub fn prepare_simulation_flight(doc: &Model, request: &str) -> Result<PreparedFlight, ApiError> {
    mitcad_model_api::prepare_simulation_flight(doc, request)
}
