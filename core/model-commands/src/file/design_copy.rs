// SPDX-License-Identifier: MIT
//! A copy of a design as a file of its own (mitcad#6254): Version
//! History's Save Copy As ([`Document::save_copy`]) and the Projects
//! panel's Duplicate Design ([`Document::duplicate_file`]). Nothing is
//! computed or stamped: the copy holds what the version or the file held.
//!
//! Linked components stay links. A relative link is written from the
//! copy's folder to the file it named before, as Save As does. A copy in
//! another project than those files brings copies of them along into that
//! project's `parts/` folder, with the designs they link in turn, and
//! links the copies ([`LinkedDesigns::Bring`], mitcad#6383;
//! `document/link_copies.rs`). With [`LinkedDesigns::Keep`] such a file is
//! named by its whole path; it is not followed when the copy opens
//! (mitcad#929), and its component keeps the bodies saved with the copy.
//! [`CopiedDesign::links_not_followed`] counts these, so that the
//! application can say so.

#[allow(unused_imports)]
use crate::ops::*;
use std::path::{Path, PathBuf};

use super::{
    DesignError, Document, FileError, FileFormat, needs_store, not_read_from_store, refuse_not_read,
};
use crate::document::{LinkedCopies, ModelError};
use crate::kernel::Kernel;

/// What a copy in another project does with the designs it links there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedDesigns {
    /// They stay where they are: their components keep the bodies saved.
    Keep,
    /// They are copied into the copy's project, and the copies linked.
    Bring,
}

/// A copy written as another file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedDesign {
    /// The text written.
    pub json: String,
    /// The linked components whose files the copy does not follow.
    pub links_not_followed: usize,
    /// The linked designs copied along: (from, to).
    pub brought: Vec<(PathBuf, PathBuf)>,
}

fn io(error: ModelError) -> DesignError {
    DesignError::Io(error.to_string())
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FileDesignCopyCommands<K: Kernel> {
    /// The linked designs that [`Document::save_copy`] would bring along
    /// into the project `path` is in ([`crate::designs_to_bring`] for a
    /// design file). Writes nothing.
    fn designs_to_bring(&self, previous: &Path, path: &Path) -> Result<Vec<PathBuf>, ModelError>;

    /// Writes a copy of the design read from `previous` to `path`, its
    /// relative links kept at their original targets, or with
    /// [`LinkedDesigns::Bring`] at the copies of those outside the copy's
    /// project. Nothing is written when one of these cannot be copied. A
    /// copy that fails leaves no copy behind and the document's links as
    /// they were.
    fn save_copy(
        &mut self,
        previous: &Path,
        path: &Path,
        format: FileFormat,
        linked: LinkedDesigns,
    ) -> Result<CopiedDesign, DesignError>;

    /// Copies the design file at `source`, as it is saved, to `path`: in a
    /// project with its B-rep data in that project's store, else as a
    /// single file, its linked designs as [`Document::save_copy`] says.
    /// `source` and its linked designs do not change. An error, and nothing
    /// written, when the copy would lack something the file holds: fields
    /// a newer MitCad wrote, a CAM section that cannot be read, or stored
    /// data that is missing.
    fn duplicate_file(
        source: &Path,
        path: &Path,
        kernel: K,
        linked: LinkedDesigns,
    ) -> Result<CopiedDesign, DesignError>;
}

impl<K: Kernel> FileDesignCopyCommands<K> for Document<K> {
    fn designs_to_bring(&self, previous: &Path, path: &Path) -> Result<Vec<PathBuf>, ModelError> {
        let copies = self.linked_copies(previous, path)?;
        Ok(copies.map(|c| c.sources()).unwrap_or_default())
    }

    fn save_copy(
        &mut self,
        previous: &Path,
        path: &Path,
        format: FileFormat,
        linked: LinkedDesigns,
    ) -> Result<CopiedDesign, DesignError> {
        let mut copies = match linked {
            LinkedDesigns::Keep => None,
            LinkedDesigns::Bring => self.linked_copies(previous, path).map_err(io)?,
        };
        // The linked designs first: the design that names them is written
        // when they are there.
        let written = match &mut copies {
            Some(copies) => {
                copies.prepare().map_err(io)?;
                Some(copies.write().map_err(io)?)
            }
            None => None,
        };
        let saved = self.save_rebased(previous, path, copies.as_ref(), |document, state| {
            document.save_state(path, format, state)
        });
        let json = match saved {
            Ok(json) => json,
            Err(error) => {
                if let Some(written) = written {
                    written.undo();
                }
                return Err(error);
            }
        };
        Ok(CopiedDesign {
            json,
            links_not_followed: self.links_not_followed(),
            brought: copies.map(|c| c.copied().to_vec()).unwrap_or_default(),
        })
    }

    fn duplicate_file(
        source: &Path,
        path: &Path,
        kernel: K,
        linked: LinkedDesigns,
    ) -> Result<CopiedDesign, DesignError> {
        let mut document = Self::load_design(source, kernel)?;
        let unknown = document.unknown_fields();
        refuse_not_read(&unknown.fields, unknown.unreadable_cam.as_deref())?;
        if needs_store(document.state()) {
            not_read_from_store(document.state(), document.load_warnings())
                .map_err(FileError::Invalid)?;
        }
        document.save_copy(source, path, FileFormat::Auto, linked)
    }
}

/// This crate's own part of the methods above.
pub(crate) trait FileDesignCopyOps<K: Kernel> {
    /// The copies of linked designs that a copy at `path` of this design,
    /// read from `previous`, brings along.
    fn linked_copies(
        &self,
        previous: &Path,
        path: &Path,
    ) -> Result<Option<LinkedCopies>, ModelError>;
}

impl<K: Kernel> FileDesignCopyOps<K> for Document<K> {
    fn linked_copies(
        &self,
        previous: &Path,
        path: &Path,
    ) -> Result<Option<LinkedCopies>, ModelError> {
        let links: Vec<String> = self
            .state()
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none())
            .filter_map(|c| c.link.as_ref())
            .map(|link| link.path.clone())
            .collect();
        LinkedCopies::for_copy(&links, previous, path)
    }
}
