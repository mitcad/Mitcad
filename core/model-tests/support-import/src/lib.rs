// SPDX-License-Identifier: MIT
//! The design import's replay compiled for the mock kernel, here once
//! (mitcad#3741).
//!
//! The import (`mitcad-import` and the replay's crates below it) is generic
//! over the kernel, and its library makes no document of the mock kernel,
//! so each test crate that imports into a `Document<MockKernel>` (the
//! import's own tests, `core.model.imports`) compiled the whole replay for
//! the mock kernel again. These functions make that instance here; in the
//! test profile (opt-level 1) rustc shares a generic instance an upstream
//! crate already has (`share-generics`), so a test crate that depends on
//! this one and names it (`use mitcad_model_tests_support_import as _;`)
//! links this copy of the replay (`replay_design` and everything below it)
//! instead of compiling its own.
//!
//! The import's own unit tests compile `mitcad-import` itself once more
//! (as a test), so they still compile its few functions above the replay;
//! the replay's crates below it come from here. A kernel of the tests' own
//! would compile the replay once more for that kernel: what a test needs of
//! one is a setting of the mock kernel instead (mitcad#6630).

use std::collections::HashMap;

use mitcad_dump::Dump;
use mitcad_import::references::Referenced;
use mitcad_import::{DesignReport, Options, StoredGeometry};
use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, MockShape};
// What the replay reaches of the model and of the api for the mock kernel
// comes compiled from the support crate.
use mitcad_model_tests_support as _;

/// [`mitcad_import::import_design`] into a document of the mock kernel.
pub fn import_design(
    doc: &mut Document<MockKernel>,
    dump: &Dump,
    geometry: &mut dyn StoredGeometry<MockShape>,
    options: &Options,
) -> DesignReport {
    mitcad_import::import_design(doc, dump, geometry, options)
}

/// [`mitcad_import::import_design_with`] into a document of the mock
/// kernel, with the documents its components of other documents come from.
pub fn import_design_with(
    doc: &mut Document<MockKernel>,
    dump: &Dump,
    geometry: &mut dyn StoredGeometry<MockShape>,
    options: &Options,
    sources: Option<&HashMap<String, Referenced<'_, MockKernel>>>,
) -> DesignReport {
    mitcad_import::import_design_with(doc, dump, geometry, options, sources)
}
