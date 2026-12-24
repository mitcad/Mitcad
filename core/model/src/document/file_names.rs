// SPDX-License-Identifier: MIT
//! The computed `File name` (mitcad#6006; `reference/parameters.md`, "A
//! design's file name as a computed value"): the name of the design file
//! without its folder and extension, a value of the `Computed` set that
//! properties, bills of materials, title blocks and Find in Design read as
//! they read `Mass`. Every character of the name is kept, spaces at its
//! ends too (mitcad#6155); only the last extension is left out.
//!
//! - **The root and its bodies**: the design's own file name, runtime
//!   context like the movement level: the application gives it
//!   ([`Document::set_file_name`], the `set_file_name` command) on open,
//!   save, Save As, a rename and a move, while the design was never saved
//!   the name its root drawing's `{name}` shows; a design read from a file
//!   (`Document::from_json_at`) and a design saved under a name (a stamped
//!   save, Save As) take that file's own. Never stored in the
//!   design file, never an undo step.
//! - **A linked component, its bodies and its occurrences**: its linked
//!   file's name (`ExternalLink::path`), so that a linked design's
//!   `Part number` = `{File name}` (kept as written by the linked
//!   component, `linked_properties.rs`) shows that file's name in the
//!   assembly.
//! - **A component kept in the design**: none; it has no file of its own.

use std::path::Path;

use super::Document;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;

/// The computed key of a design's file name (mitcad#6006).
pub(crate) const FILE_NAME_KEY: &str = "File name";

/// A file's name as its `File name` shows it, every character kept
/// (mitcad#6155: spaces at its ends too); none when it is empty or spaces
/// only, as a drawing's `{name}` counts such a title.
fn shown_name(name: &str) -> Option<String> {
    (!name.trim().is_empty()).then(|| name.to_owned())
}

/// A linked file's name from its path as written on any platform (`/` or
/// `\` between folders), without its folder and its last extension; none
/// for a path without a name.
pub(crate) fn file_stem(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?;
    shown_name(match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    })
}

/// The name of the design's own file, by this platform's path rules
/// (mitcad#6155: `\` is a character of a name on Linux and macOS),
/// without its folder and its last extension.
fn own_file_stem(path: &Path) -> Option<String> {
    shown_name(&path.file_stem()?.to_string_lossy())
}

impl<K: Kernel> Document<K> {
    /// Gives the design its file name (mitcad#6006): the name of its file
    /// without the folder and `.mitcad`, or while it was never saved the
    /// name the window shows for it; none (or a name that is empty or
    /// spaces only) takes it away. The name is kept as given: the extension
    /// is the caller's to leave out, as `A.mitcad` is the name of the file
    /// `A.mitcad.mitcad` (mitcad#6155).
    /// Runtime context: not saved, no undo step, the design unchanged.
    pub fn set_file_name(&self, name: Option<&str>) {
        *self.file_name.write().unwrap_or_else(|e| e.into_inner()) = name.and_then(shown_name);
    }

    /// The design's file name ([`Document::set_file_name`]); none while it
    /// has none.
    pub fn file_name(&self) -> Option<String> {
        self.file_name
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The design's file name taken from the path of its file.
    pub(crate) fn set_file_name_from_path(&self, path: &Path) {
        *self.file_name.write().unwrap_or_else(|e| e.into_inner()) = own_file_stem(path);
    }

    /// A component's computed `File name` (mitcad#6006): the root's the
    /// design's own, a linked component's its linked file's; none for a
    /// component kept in the design.
    pub(crate) fn component_file_name(&self, component: ComponentUid) -> Option<String> {
        if component.is_root() {
            return self.file_name();
        }
        let link = self.assembly().component(component)?.link.as_ref()?;
        file_stem(&link.path)
    }

    /// A body's computed `File name`: its component's.
    pub(crate) fn body_file_name(&self, body: BodyUid) -> Option<String> {
        self.component_file_name(self.body_component(body)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linked_files_name_leaves_out_its_folder_and_last_extension() {
        for (path, name) in [
            ("parts/bracket.mitcad", "bracket"),
            (r"C:\designs\Side plate.mitcad", "Side plate"),
            ("board.v2.kicad_pcb", "board.v2"),
            ("plain", "plain"),
            (".hidden", ".hidden"),
            // Every character kept (mitcad#6155).
            ("parts/ Side plate .mitcad", " Side plate "),
            (r"..\parts\ Side plate .mitcad", " Side plate "),
            ("parts/A.mitcad.mitcad", "A.mitcad"),
            ("parts/BR-1.2.3 rev.B.mitcad", "BR-1.2.3 rev.B"),
            ("parts/#7 (50%) & Ø8+_=@!.mitcad", "#7 (50%) & Ø8+_=@!"),
        ] {
            assert_eq!(file_stem(path).as_deref(), Some(name), "{path}");
        }
        assert_eq!(file_stem("folder/"), None);
        assert_eq!(file_stem("folder/  .mitcad"), None);
    }

    #[test]
    fn the_designs_own_name_follows_the_platforms_path_rules() {
        let folder = Path::new("designs");
        for (file, name) in [
            ("Side plate.mitcad", "Side plate"),
            (" Side plate .mitcad", " Side plate "),
            ("A.mitcad.mitcad", "A.mitcad"),
            ("BR-1.2.3 rev.B.mitcad", "BR-1.2.3 rev.B"),
            ("#7 (50%) & Ø8+_=@!.mitcad", "#7 (50%) & Ø8+_=@!"),
            (".mitcad", ".mitcad"),
        ] {
            assert_eq!(
                own_file_stem(&folder.join(file)).as_deref(),
                Some(name),
                "{file}"
            );
        }
        assert_eq!(own_file_stem(&folder.join("  .mitcad")), None);
        // A backslash is a character of the name but on Windows, where it
        // is between folders.
        let name = if cfg!(windows) { "B" } else { r"A\B" };
        assert_eq!(
            own_file_stem(&folder.join(r"A\B.mitcad")).as_deref(),
            Some(name)
        );
    }

    #[test]
    fn a_name_of_spaces_only_is_none() {
        assert_eq!(shown_name(" Bracket ").as_deref(), Some(" Bracket "));
        assert_eq!(shown_name("A.mitcad").as_deref(), Some("A.mitcad"));
        assert_eq!(shown_name("  "), None);
        assert_eq!(shown_name(""), None);
    }
}
