// SPDX-License-Identifier: MIT
//! A parameter's range of a flow study for the application (mitcad#6123):
//! prepared on the document's thread, solved on any.

use mitcad_model_api::ApiError;

use crate::Document;
use crate::kernel::OcctKernel;

/// A `solve_simulation_range` command prepared for another thread. It holds
/// a copy of the design, so the document stays free and is never changed.
pub struct SimulationRange(mitcad_model_api::PreparedRange<OcctKernel>);

impl Document {
    pub(crate) fn prepare_simulation_range(
        &self,
        request: &str,
    ) -> Result<Box<SimulationRange>, ApiError> {
        Ok(Box::new(SimulationRange(
            mitcad_ffi_commands::prepare_simulation_range(&self.0, request)?,
        )))
    }
}

impl SimulationRange {
    pub(crate) fn run(&self) -> Result<String, ApiError> {
        Ok(mitcad_ffi_commands::run_simulation_range(&self.0)?.to_string())
    }

    pub(crate) fn cancel(&self) {
        self.0.cancel();
    }

    pub(crate) fn progress(&self) -> String {
        self.0.progress().to_string()
    }
}
