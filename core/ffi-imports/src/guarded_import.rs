// SPDX-License-Identifier: MIT
//! The memory guard of the imports that give no items up, and of Locate
//! Missing File (mitcad#6464): they stop as a whole and are taken back
//! ([`Document::guarded_import`]). It is on in every process, whether the
//! model commands' guard is turned on (`core/ffi/src/command_memory.rs`) or
//! not, and reads the process's memory as that one does
//! (`mitcad_ffi_kernel::guard_reading`).

use std::sync::Arc;

use mitcad_ffi_kernel::guard_reading::measurer;
use mitcad_import::whole_import;
use mitcad_model::RecomputeMonitor;
use mitcad_model_api::ApiError;

use crate::Document;

/// For tests: the step of an import ([`Document::guarded_import`]) at
/// which the memory counts as low, 1 the first.
const TEST_IMPORT_LOW_AT: &str = "MITCAD_TEST_IMPORT_MEMORY_LOW_AT";

impl Document {
    /// Runs `import`, one of the imports that gives no items up
    /// (mitcad#6464), under a memory guard of its own in every process
    /// ([`whole_import::watched`]): with the process's limits, and the
    /// commands' own where one is set. When the memory runs low, the import
    /// ends at its next step, what it did is taken back as a whole, and it
    /// fails with the guard's reason. An import that leaves the design as it
    /// was (taken back here or by itself, or nothing came in) leaves Redo as
    /// it was too (mitcad#6674). Its monitor is the document's, else
    /// one of its own, which the document has meanwhile (so inside
    /// [`Document::without_job`], which takes the job's away).
    pub(crate) fn guarded_import<T>(
        &mut self,
        import: impl FnOnce(&mut Self) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let attached = self.0.monitor().cloned();
        let monitor = attached
            .clone()
            .unwrap_or_else(|| Arc::new(RecomputeMonitor::new()));
        self.0.set_monitor(Some(Arc::clone(&monitor)));
        let depth = self.0.undo_depth();
        let low_at = std::env::var(TEST_IMPORT_LOW_AT)
            .ok()
            .and_then(|step| step.parse().ok());
        let redo = self.0.set_redo_aside();
        let result = whole_import::watched(&monitor, measurer(), low_at, || {
            crate::kernel::cancel::interruptible(&monitor, || import(self))
        });
        self.0.set_monitor(attached);
        let result = match result {
            Ok(result) => result,
            Err(reason) => {
                whole_import::take_back(&mut self.0, depth);
                Err(ApiError(reason))
            }
        };
        self.0.put_redo_back(redo);
        result
    }
}
