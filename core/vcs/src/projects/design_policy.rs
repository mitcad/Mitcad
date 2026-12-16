// SPDX-License-Identifier: MIT
//! A project's design policy (mitcad#4973): `design_policy_report`, the
//! project's designs whose root does not match its enforced policy. Nothing
//! is rewritten: they stay as they are until their users bring them to an
//! allowed preset (`set_policy` on the root accepts only changes toward the
//! policy in them).

use std::path::Path;

use mitcad_model::file::settings::ProjectSettings;
use mitcad_model::project_policy::{preset_label, preset_of, root_policy_of_text};
use serde_json::{Value, json};

use crate::commit::design_files_in;
use crate::{ProjectRepo, VcsError};

/// The most designs a report lists by name; the count covers them all.
const MAX_LISTED: usize = 1000;

impl ProjectRepo {
    /// `design_policy_report`: `policy` (the project's design policy or
    /// null), `designs` (how many design files the project holds),
    /// `not_matching` (how many do not match an enforced policy) and
    /// `designs_not_matching`: each `path` (relative, `/`), its root's
    /// `preset` (a built-in preset's id, an own preset's name, or null for
    /// other settings) and `preset_label`, sorted by path; and `unreadable`:
    /// the design files that could not be read, each `path` and `problem`.
    /// Soft or no policy: none do not match.
    pub(crate) fn design_policy_report(&self) -> Result<Value, VcsError> {
        let (settings, _) = ProjectSettings::read(self.root());
        let policy = settings.shared.design_policy;
        let mut files = design_files_in(self.root());
        files.sort();
        let mut not_matching = Vec::new();
        let mut unreadable = Vec::new();
        let mut count = 0usize;
        let mut total_not_matching = 0usize;
        for file in &files {
            let path = relative_text(self.root(), file);
            let root = match std::fs::read_to_string(file)
                .map_err(|e| e.to_string())
                .and_then(|text| root_policy_of_text(&text))
            {
                Ok(root) => root,
                Err(problem) => {
                    unreadable.push(json!({"path": path, "problem": problem}));
                    continue;
                }
            };
            count += 1;
            let Some(policy) = &policy else {
                continue;
            };
            if policy.fits(&root) {
                continue;
            }
            total_not_matching += 1;
            let preset = preset_of(&root, Some(policy));
            if not_matching.len() < MAX_LISTED {
                not_matching.push(json!({
                    "path": path,
                    "preset": preset,
                    "preset_label": preset.as_deref().map(preset_label),
                }));
            }
        }
        Ok(json!({
            "policy": policy.as_ref().map(|p| {
                let mut value = p.to_json();
                value["summary"] = json!(p.summary());
                value
            }),
            "designs": count,
            "not_matching": total_not_matching,
            "designs_not_matching": not_matching,
            "unreadable": unreadable,
        }))
    }
}

/// `file` relative to `root`, with `/` between its parts.
fn relative_text(root: &Path, file: &Path) -> String {
    let relative = file.strip_prefix(root).unwrap_or(file);
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
