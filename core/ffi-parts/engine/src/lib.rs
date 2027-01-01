// SPDX-License-Identifier: MIT
//! The part of the application's model that everything else needs (W-156):
//! the recompute with every feature's evaluation, what follows an edit and
//! the list of threads, compiled for the OCCT kernel; and the designs read
//! from their files. The other parts call it through the model's table
//! (`core/ffi-parts`).

use std::path::Path;

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::{BlobStore, DesignError, Document, FileError, FileFormat, ModelTable};
use mitcad_model_commands::RolledBackRun;
use mitcad_model_commands::file::{CopiedDesign, LinkedDesigns, PreviewedSave};
use mitcad_model_commands::prelude::*;
use mitcad_vcs::{ProjectRepo, VcsError};

type Model = Document<OcctKernel>;

/// The model's functions of this part.
pub fn table() -> ModelTable<OcctKernel> {
    ModelTable::here()
}

/// [`Document::from_json`].
pub fn from_json(json: &str) -> Result<Model, FileError> {
    Document::from_json(json, OcctKernel)
}

/// [`Document::from_json_at`].
pub fn from_json_at(json: &str, path: &Path) -> Result<Model, FileError> {
    Document::from_json_at(json, path, OcctKernel)
}

/// [`Document::from_json_in`].
pub fn from_json_in(json: &str, store: &dyn BlobStore) -> Result<Model, FileError> {
    Document::from_json_in(json, store, OcctKernel)
}

/// [`Document::load_design`].
pub fn load_design(path: &Path) -> Result<Model, DesignError> {
    Document::load_design(path, OcctKernel)
}

/// [`Document::duplicate_file`].
pub fn duplicate_file(
    source: &Path,
    path: &Path,
    linked: LinkedDesigns,
) -> Result<CopiedDesign, DesignError> {
    Document::duplicate_file(source, path, OcctKernel, linked)
}

/// [`ProjectRepo::load_version`].
pub fn load_version(project: &ProjectRepo, rev: &str, file: &Path) -> Result<Model, VcsError> {
    project.load_version(rev, file, OcctKernel)
}

/// [`Document::save_file_drawing_preview`].
pub fn save_file_drawing_preview(
    doc: &mut Model,
    path: &Path,
    format: FileFormat,
) -> Result<PreviewedSave, DesignError> {
    doc.save_file_drawing_preview(path, format)
}

/// [`RolledBackRun::run`].
pub fn run_rolled_back(run: &mut RolledBackRun<OcctKernel>) -> bool {
    run.run()
}

/// [`Document::keep_flat_patterns`].
pub fn keep_flat_patterns(doc: &Model) -> usize {
    doc.keep_flat_patterns()
}
