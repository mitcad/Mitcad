// SPDX-License-Identifier: MIT
//! Which files MitCad sends as files of a MitCad Cloud project
//! (mitcad#6480): only those the service takes (mitcad-cloud#64, its
//! `checkProjectFile`). Every project takes designs and [`APP_FILES`], a
//! library's project (one that holds the library's manifest) also the
//! library's pictures, JSON files and licence text. The service refuses any
//! other file, which would stop the upload of everything behind it, so
//! another file of the project's `.mitcad/` folder stays on this computer:
//! today the marks of its releases (mitcad#3548), which name versions of
//! the local project's git history and mean nothing without it.

use mitcad_model::file::PROJECT_MARKER;
use mitcad_vcs::library::manifest::LIBRARY_MANIFEST;

use crate::workcopy::{PREVIEW_FILE, is_design};

/// The files of MitCad's own that every project takes, by their exact
/// paths; the library's manifest is the one outside `.mitcad/`.
const APP_FILES: [&str; 4] = [
    PROJECT_MARKER,
    PREVIEW_FILE,
    ".mitcad/preview.webp",
    LIBRARY_MANIFEST,
];

/// Whether `path` is one of the files MitCad itself saves in every project.
pub(crate) fn is_app_file(path: &str) -> bool {
    APP_FILES.contains(&path)
}

/// Whether the project path `path` goes to MitCad Cloud as a file of the
/// project; `library`: the project holds a library's manifest. In
/// `.mitcad/` only the application's own files do, in a library too.
pub(crate) fn is_sent(path: &str, library: bool) -> bool {
    if path.starts_with(".mitcad/") {
        return is_app_file(path);
    }
    if is_design(path) || is_app_file(path) {
        return true;
    }
    let lower = path.to_lowercase();
    library
        && ([".png", ".json"].iter().any(|end| lower.ends_with(end))
            || ["license", "license.md", "license.txt"].contains(&lower.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_the_service_takes_are_sent() {
        for path in [
            "bracket.mitcad",
            "parts/Bracket.MITCAD",
            ".mitcad/project.json",
            ".mitcad/preview.png",
            ".mitcad/preview.webp",
            "mitcad-library.json",
        ] {
            assert!(is_sent(path, false), "{path}");
            assert!(is_sent(path, true), "{path}");
        }
        for path in ["previews/bracket.png", "index.json", "LICENSE"] {
            assert!(!is_sent(path, false), "{path}");
            assert!(is_sent(path, true), "{path}");
        }
        for path in [
            ".mitcad/releases/0123456789ab.json",
            ".mitcad/drafting/ab/x.json",
            ".mitcad/libraries.json",
            ".mitcad/other.png",
            "docs/LICENSE",
            "notes.txt",
        ] {
            assert!(!is_sent(path, false), "{path}");
            assert!(!is_sent(path, true), "{path}");
        }
    }
}
