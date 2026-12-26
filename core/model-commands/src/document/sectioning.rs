// SPDX-License-Identifier: MIT
//! Bodies a library says are not sectioned in drawings (mitcad#3135, ISO
//! 128-44: balls, rollers, pins, keys, fasteners). A library may say so in
//! its manifest (`not_sectioned`, `docs/libraries.md`); the design keeps it
//! on each inserted part's library record
//! ([`crate::library::LibraryRef::not_sectioned`]) and on BUILD's library
//! sources, so that it holds without the library.
//!
//! As the print services' flag (`print_service.rs`), it belongs to the
//! component and its occurrences: a body is not sectioned where it lies in
//! such a component (its own, or any component its occurrence path passes
//! through). A drawing sheet's own choice (`hatch_def`) wins over it.

use super::Document;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
#[allow(unused_imports)]
use crate::ops::*;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait SectioningCommands<K: Kernel> {
    /// Whether a library component says that body `body`, placed by the
    /// occurrences `path` (from any component down to the body's), is not
    /// sectioned in drawings: its own component's record, or that of a
    /// component the path passes through.
    fn not_sectioned_by_library(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool;
}

impl<K: Kernel> SectioningCommands<K> for Document<K> {
    fn not_sectioned_by_library(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool {
        let assembly = &self.state.assembly;
        let own = self.body_component(body).unwrap_or(ComponentUid::ROOT);
        std::iter::once(own)
            .chain(
                path.iter()
                    .filter_map(|o| assembly.occurrence(*o).map(|o| o.component)),
            )
            .any(|component| self.library_not_sectioned(component))
    }
}

/// This crate's own part of the methods above.
pub(crate) trait SectioningOps<K: Kernel> {
    /// Whether a component's library record says it is not sectioned: its
    /// own record (a library part, linked or copied), else the record its
    /// BUILD or options entry gives it.
    fn library_not_sectioned(&self, component: ComponentUid) -> bool;
}

impl<K: Kernel> SectioningOps<K> for Document<K> {
    fn library_not_sectioned(&self, component: ComponentUid) -> bool {
        let Some(c) = self.state.assembly.component(component) else {
            return false;
        };
        if c.library.as_ref().is_some_and(|l| l.not_sectioned) {
            return true;
        }
        if c.build
            .as_ref()
            .and_then(|b| b.source)
            .and_then(|id| self.state.library_sources.get(id))
            .is_some_and(|s| s.library.not_sectioned)
        {
            return true;
        }
        self.options_list_entry(component)
            .is_some_and(|entry| entry.library.not_sectioned)
    }
}
