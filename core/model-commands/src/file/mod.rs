// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::file` that lives in this crate.

// What a design lets one choose, apart from the design (mitcad#6102).
pub mod choices;
// A copy of a design as another file: Save Copy As and Duplicate Design
// (mitcad#6254).
pub mod design_copy;
// Copies of a design in another folder or project (mitcad#6254).
#[cfg(test)]
mod design_copy_tests;
// The preview a program without a 3D view draws when it saves a design
// that has none (mitcad#5009, the command line tool's saves).
pub mod drawn_preview;
pub use crate::file::choices::design_choices;
pub use crate::file::design_copy::{CopiedDesign, LinkedDesigns};
pub use crate::file::drawn_preview::PreviewedSave;

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_drafting::save::chunk_path;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::document::Document;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::features::base::Brep;
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::file::project::{
    BlobStore, PROJECT_MARKER, Project, brep_path, write_atomically,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::file::{
    DesignError, FileError, FileFormat, brep_references, drafting_references, linked_paths,
    load_state, needs_store, not_read_from_store, refuse_not_read, viewed_paths,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::design_preview::DesignPreview;
#[allow(unused_imports)]
pub(crate) use std::path::{Path, PathBuf};
pub(crate) mod project {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::file::project::Project;
}
pub(crate) mod v2 {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::file::v2::save;
}
