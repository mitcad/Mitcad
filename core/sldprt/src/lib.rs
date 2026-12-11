// SPDX-License-Identifier: MIT
//! Reader for `.sldprt` parts and `.sldasm` assemblies (mitcad#2929): the
//! files' containers, a part's configurations and the bodies each keeps
//! as XT data (read and converted by `mitcad_xt`), an assembly's
//! components and their placements, and a part's feature history as the
//! import's design dump ([`history`], mitcad#2930).
//!
//! - [`container`]: the older compound files and the newer record
//!   container, their compressed streams and the compressed blocks that
//!   hold XT data.
//! - [`part`]: configurations, and each one's bodies (its partition, or
//!   its imported features' bodies).
//! - [`assembly`]: the instance tree: files, models, references with
//!   their placements, suppressed and hidden.
//! - [`write`]: both containers, parts and assemblies, for tests.
//! - [`mates`]: an assembly's mates, their kinds, and each side's
//!   component placement and geometry (mitcad#2930).
//!
//! What the corpus holds and how the reader was checked against it is in
//! `core/sldprt/README.md`.

pub mod assembly;
pub mod container;
pub mod part;
pub mod write;
// The feature history as the import's dump (mitcad#2930).
pub mod history;
// An assembly's mates (mitcad#2930).
pub mod mates;
// The imploded body streams of the oldest saves (mitcad#2929).
pub mod implode;

pub use assembly::{AssemblyFile, DocKind, InstanceTree, Reference};
pub use container::{Container, ContainerError, ContainerKind};
pub use mates::{Mate, MateEntity, MateKind, Shape};
pub use part::{BodySource, Configuration, PartBodies, PartFile};

/// An XML stream as text: UTF-8 from its first `<` (some streams start
/// with a byte before the declaration).
pub(crate) fn xml_text(bytes: &[u8]) -> Option<String> {
    let start = bytes.iter().position(|&b| b == b'<')?;
    Some(String::from_utf8_lossy(&bytes[start..]).into_owned())
}

/// Whether a path is a part or an assembly of these formats, by its
/// extension.
pub fn is_part_path(path: &std::path::Path) -> bool {
    has_extension(path, "sldprt")
}

pub fn is_assembly_path(path: &std::path::Path) -> bool {
    has_extension(path, "sldasm")
}

fn has_extension(path: &std::path::Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}
