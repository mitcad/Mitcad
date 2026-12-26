// SPDX-License-Identifier: MIT
//! The imports that build a file's bodies with OCCT (mitcad#6633): the
//! replay of .f3d designs and the other formats' entry points, compiled
//! apart from the bridges that hand them to C++ (`mitcad-ffi-bridges`,
//! `core/ffi`). The readers and the replay itself are crates of their own
//! below, generic over the kernel or without one.
//!
//! An importer's entry points are methods of [`Document`], the design it
//! fills; the bridges' document holds one and hands the calls on. The
//! commands an import runs are `mitcad-ffi-commands`' instance.
//!
//! A new format's importer is a module here; a function the bridges call
//! is `pub` and in the list below.

use std::ops::{Deref, DerefMut};

use mitcad_ffi_commands::Model;
pub(crate) use mitcad_ffi_kernel::{brep_import, kernel, memory};

// Base features from shapes, and .f3d files' bodies without the timeline.
mod exchange;
// .f3d import with the timeline (T1).
mod f3d_import;
// The documents an .f3d design refers to, from local files (mitcad#196).
mod f3d_references;
// FreeCAD .FCStd import.
mod fcstd_import;
// The .ipt import (mitcad#60).
mod ipt_history;
mod ipt_import;
// The .iam import (mitcad#60, stage 4).
mod iam_import;
// The IFC import (mitcad#273).
mod ifc_import;
// The .rvt and .rfa import, phase 1 (mitcad#274).
mod rvt_import;
// The .solidcraft import (mitcad#450).
mod solidcraft_import;
// The .dwg import (mitcad#453).
mod dwg_import;
// The .3dm import (mitcad#1715).
mod import_3dm;
// The .serp import's test file (mitcad#1870).
mod serp_test;
// The .sldprt and .sldasm import (mitcad#2929): bodies and assembly
// structure.
mod sldprt_import;
// A .sldprt part's feature history replayed (mitcad#2930). A .sldasm
// assembly's mates as joints are `mitcad_import_sldprt::mates`, where their
// tests run (mitcad#4444).
mod sldprt_history;
// The assembly imports' walk on a thread with a stack of its own
// (mitcad#4325).
mod assembly_stack;
// The XT import (.x_t, .x_b; mitcad#5979): bodies and assembly structure.
mod xt_import;
// The .par, .psm and .asm import (mitcad#6766): exact bodies and assembly
// structure.
mod par_import;
// The memory guard of the imports that stop as a whole (mitcad#6464).
mod guarded_import;

pub use dwg_import::{dwg_report_passes, dwg_report_text, dwg_write_test_file};
pub use f3d_import::abandoned_imports;
pub use ifc_import::ifc_test_building;
pub use import_3dm::{
    import_3dm_report_passes, import_3dm_report_text, import_3dm_write_test_file,
};
pub use par_import::{par_report_passes, par_report_text, par_write_test_files};
pub use rvt_import::{rvt_write_building_test, rvt_write_test_file};
pub use serp_test::serp_write_test_file;
pub use sldprt_import::{sldprt_report_passes, sldprt_report_text, sldprt_write_test_files};
pub use solidcraft_import::solidcraft_file_check;
pub use xt_import::{xt_report_passes, xt_report_text, xt_write_test_files};

/// The design an import fills: the model's document on the OCCT kernel,
/// with the imports as its methods (`import_ipt`, `import_ipt_command`, …).
/// The bridges' document wraps it, and through it is the model's
/// ([`Deref`]).
///
/// The threads it crosses are the bridges' document's (`core/ffi`,
/// `Document`): one at a time, handed over.
pub struct Document(pub Model);

impl Deref for Document {
    type Target = Model;

    fn deref(&self) -> &Model {
        &self.0
    }
}

impl DerefMut for Document {
    fn deref_mut(&mut self) -> &mut Model {
        &mut self.0
    }
}

impl Document {
    /// Runs `f` without the job's monitor, attached again afterwards (to
    /// the document `f` leaves, which may be a new one). The imports of
    /// .f3d designs build their documents in several steps and are not
    /// undone as a whole when cancelled, so a job does not cancel them;
    /// the timeline import takes the job's cancel as a request to stop
    /// early instead (T1e, `f3d_import.rs`).
    pub(crate) fn without_job<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let monitor = self.0.monitor().cloned();
        self.0.set_monitor(None);
        let result = f(self);
        self.0.set_monitor(monitor);
        result
    }
}
