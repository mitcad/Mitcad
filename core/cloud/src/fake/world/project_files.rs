// SPDX-License-Identifier: MIT
//! What a project's files may be, as the service has it (mitcad-cloud#64,
//! its `checkProjectFile`): designs and the files MitCad itself saves in
//! every project; in a library's project (one that holds the library's
//! manifest) also pictures, JSON files and the licence's text. Any other
//! file is refused when it is made, renamed or given a new version (400
//! `not_a_design`), as a store's file is that goes with its design
//! (mitcad#6461).
//!
//! What it leaves out: the files of a course's project, which the
//! application never uploads.

use mitcad_vcs::library::manifest::LIBRARY_MANIFEST;
use serde_json::json;

use super::World;
use crate::fake::http::Response;

/// The files every project takes besides designs, by their exact paths.
const APP_FILES: [&str; 4] = [
    ".mitcad/project.json",
    ".mitcad/preview.png",
    ".mitcad/preview.webp",
    LIBRARY_MANIFEST,
];

impl World {
    /// The refusal of the file `name` in the project `project`; None when
    /// the project may hold it.
    pub(super) fn project_file_refused(&self, project: &str, name: &str) -> Option<Response> {
        let lower = name.to_lowercase();
        if lower.ends_with(".mitcad") || APP_FILES.contains(&name) {
            return None;
        }
        let library = self.resources.values().any(|r| {
            r.kind == "file" && r.parent.as_deref() == Some(project) && r.name == LIBRARY_MANIFEST
        });
        let message = if library {
            if [".png", ".json"].iter().any(|end| lower.ends_with(end))
                || ["license", "license.md", "license.txt"].contains(&lower.as_str())
            {
                return None;
            }
            "Only MitCad designs (.mitcad), their pictures (.png), the library's files (.json) \
             and its licence (LICENSE) can be saved in a library's project."
        } else {
            "Only MitCad designs (.mitcad) can be saved in a MitCad Cloud project."
        };
        Some(Response::error(
            400,
            "not_a_design",
            message,
            Some(json!({"path": name})),
        ))
    }
}
