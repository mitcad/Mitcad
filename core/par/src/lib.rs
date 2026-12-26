// SPDX-License-Identifier: MIT
//! Reader for `.par` and `.psm` files (a component's bodies; sheet metal)
//! and `.asm` files (assemblies), mitcad#6766: the bodies as they were
//! last saved, exact, with their names and colours, and an assembly's
//! linked files with their placements. No feature history.
//!
//! - [`document`]: the compound file, the kind of document by its class
//!   id, its release, its material.
//! - [`bodies`]: a component's kernel streams (XT data, read and converted
//!   by `mitcad_xt`), which of them are the present state, each body's
//!   name, colour and whether it is shown.
//! - [`styles`]: the document's style library: the colours the bodies and
//!   faces name.
//! - [`store`]: the object store the assembly's references are kept in.
//! - [`assembly`]: an assembly's references: linked files, placements,
//!   hidden and suppressed ones.
//! - [`write`]: small documents of our own, for tests.
//!
//! What was read from real files and what only from the open description
//! is in `core/par/README.md`.

pub mod assembly;
pub mod bodies;
pub mod document;
pub mod store;
pub mod styles;
pub mod write;

mod bytes;

pub use assembly::{Assembly, Linked, Reference, read_assembly};
pub use bodies::{Component, StoredBody, read_component};
pub use document::{DocKind, Document, TESTED_RELEASE};

#[cfg(test)]
mod tests;

/// Whether a path is a component's file (`.par`, or `.psm`: sheet metal),
/// by its extension.
pub fn is_component_path(path: &std::path::Path) -> bool {
    has_extension(path, "par") || has_extension(path, "psm")
}

/// Whether a path is an assembly's file (`.asm`), by its extension.
pub fn is_assembly_path(path: &std::path::Path) -> bool {
    has_extension(path, "asm")
}

fn has_extension(path: &std::path::Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}
