// SPDX-License-Identifier: MIT
//! A study's mesh before its solve for the application (mitcad#6149):
//! Generate Mesh and Mesh Settings' element count, both prepared on the
//! document's thread and run on any.

use mitcad_model_api::ApiError;

use crate::Document;
use crate::kernel::OcctKernel;

/// A `mesh_simulation_study` command prepared for another thread.
pub struct SimulationMeshing(mitcad_model_api::PreparedMeshing);

/// A `simulation_mesh_estimate` query prepared for another thread. It holds
/// copies of the bodies, so the document stays free.
pub struct SimulationMeshEstimate(mitcad_model_api::PreparedMeshEstimate<OcctKernel>);

impl Document {
    pub(crate) fn prepare_simulation_mesh(
        &self,
        request: &str,
    ) -> Result<Box<SimulationMeshing>, ApiError> {
        Ok(Box::new(SimulationMeshing(
            mitcad_ffi_queries::prepare_simulation_mesh(&self.0, request)?,
        )))
    }

    pub(crate) fn prepare_simulation_mesh_estimate(
        &self,
        request: &str,
    ) -> Result<Box<SimulationMeshEstimate>, ApiError> {
        Ok(Box::new(SimulationMeshEstimate(
            mitcad_ffi_queries::prepare_simulation_mesh_estimate(&self.0, request)?,
        )))
    }
}

impl SimulationMeshing {
    pub(crate) fn run(&self) -> Result<String, ApiError> {
        Ok(self.0.run()?.to_string())
    }

    pub(crate) fn cancel(&self) {
        self.0.cancel();
    }

    pub(crate) fn progress(&self) -> String {
        self.0.progress().to_string()
    }
}

impl SimulationMeshEstimate {
    pub(crate) fn run(&self) -> String {
        mitcad_ffi_queries::run_mesh_estimate(&self.0).to_string()
    }

    pub(crate) fn cancel(&self) {
        self.0.cancel();
    }
}
