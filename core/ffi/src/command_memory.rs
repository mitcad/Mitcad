// SPDX-License-Identifier: MIT
//! The memory guard of model commands (mitcad#1480,
//! `mitcad_model::monitor::memory_guard`): in a process that turns it on
//! ([`guard_command_memory`]: the headless MCP server, the application
//! with its live MCP server, `mitcad-cli info` and `run`), every model
//! command runs with the process's memory measured against its limits, as
//! the imports' memory guard measures it (`guard_reading.rs` and
//! `memory.rs` in `core/ffi-kernel`, mitcad#80), and is
//! stopped with an error that says so before the process runs out of
//! memory. `import_file` (STEP, IGES, BRep, STL, OBJ, glTF) is a model
//! command and runs under this guard too, which stops a STEP or IGES
//! transfer inside and says the file needs more memory than the system has
//! left (mitcad#2032). The bridge's own imports (`import_f3d`,
//! `import_ipt`, ... in `lib.rs`) are not stopped by this one: they have a
//! guard in every process, turned on or not, as the application's import
//! process and `mitcad-cli import-*` do not turn this one on. The `.f3d`,
//! `.ipt`, IFC and `.rvt` imports give items up
//! (`f3d_import::MemoryGuard`); the others, and Locate Missing File, stop
//! as a whole and are taken back (`guarded_import.rs` in
//! `core/ffi-imports`, mitcad#6464). Among the entries of a command array
//! with an import, the other commands run under this guard. Not stopped by
//! it either are undo and redo (`lib.rs`), which put back what a
//! refused command array changed, nor the file's bookkeeping and the
//! commands that take work back or free memory (`mark_saved`,
//! `clear_cache`, ...: `memory_guard::UNGUARDED_COMMANDS`, mitcad#4281).
//! A command refused before it started is not run at all and says that
//! the memory was in use before it; a sketch edit's error advises freeing
//! memory (mitcad#2437).

use std::sync::Arc;

pub(crate) use mitcad_ffi_kernel::guard_reading::guard_command_memory;
use mitcad_ffi_kernel::guard_reading::{commands_guarded, measurer};
use mitcad_model::RecomputeMonitor;
use mitcad_model::monitor::memory_guard::{self, GuardedWork};
use mitcad_model_api::ApiError;

use crate::Document;
use crate::Model;

impl Document {
    /// A model command (not one of the bridge's imports, nor one of
    /// `memory_guard::UNGUARDED_COMMANDS`),
    /// under the memory guard when the process turned it on: with the job's
    /// monitor attached (the application's), else with one of the
    /// command's own. A command the guard stopped fails with the guard's
    /// reason, in the words for `work` (an `import_file`'s are its own,
    /// mitcad#2032), and changes nothing.
    pub(crate) fn guarded_command(
        &mut self,
        json: &str,
        work: GuardedWork,
    ) -> Result<String, ApiError> {
        self.guarded_work(work, |doc| mitcad_ffi_commands::command(doc, json))
    }

    /// Runs a caller-controlled model action under the same command guard.
    pub(crate) fn guarded_model_action<T>(
        &mut self,
        action: impl FnOnce(&mut Model) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        self.guarded_work(GuardedWork::Command, action)
    }

    /// [`Document::guarded_model_action`] with the guard's reason in the
    /// words for `work`.
    fn guarded_work<T>(
        &mut self,
        work: GuardedWork,
        action: impl FnOnce(&mut Model) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        if !commands_guarded() {
            return action(&mut self.0);
        }
        let attached = self.0.monitor().cloned();
        let monitor = match &attached {
            Some(monitor) => Arc::clone(monitor),
            None => {
                let own = Arc::new(RecomputeMonitor::new());
                self.0.set_monitor(Some(Arc::clone(&own)));
                own
            }
        };
        // Refused before it started, the command is not run at all
        // (mitcad#2437): a sketch edit checks no monitor before it changes
        // the sketch.
        let result = memory_guard::guarded_command(&monitor, work, measurer(), ApiError, || {
            action(&mut self.0)
        });
        if attached.is_none() {
            self.0.set_monitor(None);
        }
        match (result, monitor.cancel_reason()) {
            (Err(_), Some(reason)) => Err(ApiError(reason)),
            (result, _) => result,
        }
    }
}
