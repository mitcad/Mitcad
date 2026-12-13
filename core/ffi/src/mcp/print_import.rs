// SPDX-License-Identifier: MIT
//! MCP print imports into the document: every source is read first through
//! the server's workspace, then the ordinary design import runs with no
//! filesystem or installed-library reader. The headless server's workspace
//! is its `--workspace`; the live application's is its folders for
//! designs (mitcad#4404). The preparation and its folder rules are
//! `mitcad_mcp::print_import` and `mitcad_mcp::workspace`, where their unit
//! tests run (mitcad#4488: this crate has no test binary, mitcad#4433).

use mitcad_model_api::ApiError;
use serde_json::Value;

pub(crate) use mitcad_mcp::print_import::{
    PreparationBudget, PreparedPrintImport, is_folder_print_import, is_print_import,
};

impl crate::Document {
    /// A live agent's print import (mitcad#4404) as the headless server
    /// runs one: every source (the file or the preset folder, each
    /// selected and inherited preset) is read from the folders for
    /// designs before the import, under one budget, and the import into
    /// the design reads nothing else (no installed slicer folders, not the
    /// application's own file reader).
    pub(crate) fn folder_print_import(&mut self, mut command: Value) -> Result<String, ApiError> {
        use mitcad_model_api::PrintImportApi;
        let workspace =
            mitcad_mcp::print_import::take_folder_workspace(&mut command).map_err(ApiError)?;
        // Preparation only reads, under the memory guard of a command.
        let (command, reader) = self.guarded_model_action(|document| {
            let mut budget = PreparationBudget::new(document.monitor().cloned());
            let prepared = workspace
                .prepare_print_import(&command, &mut budget)
                .map_err(ApiError)?;
            budget.check().map_err(ApiError)?;
            Ok(prepared)
        })?;
        self.guarded_model_action(|document| {
            if let Some(reason) = document
                .monitor()
                .and_then(|monitor| monitor.cancel_reason())
            {
                return Err(ApiError(reason));
            }
            document.command_with_print_reader(&command.to_string(), &reader)
        })
    }
}
