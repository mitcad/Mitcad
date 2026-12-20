// SPDX-License-Identifier: MIT
//! Whether the command line may replace a project's design (mitcad#5703):
//! a write of `mitcad-cli` (`run --save`, `convert`, the imports' `--save`,
//! `version show --save`, `version restore`) respects the design's edit
//! lock on the project's remote (mitcad#89) as the application does. A
//! lock the command line's session holds (`mitcad-cli lock take`), a stale
//! lock and no lock let it write; a lock someone else holds, one that cannot
//! be read and locks that cannot be listed refuse it. A project without edit
//! locks or without a remote has no locks to respect.
//!
//! The command line's session is made from an author's email, as
//! `mitcad-cli lock take [--author]` makes it: the write's own author when
//! it names one (`version restore --author`, mitcad#5718), else git's
//! configured author.

use std::path::Path;

use serde_json::{Value, json};

use crate::ProjectRepo;

impl ProjectRepo {
    /// Why the command line must not replace `file` (a message for people
    /// that names the file and what to do), or None when it may. Reads the
    /// remote's lock refs; nothing is written there. `author` ("Name
    /// <email>"): the person the write is made for, whose command-line
    /// session may hold the lock; None: git's configured author.
    pub fn edit_lock_refusal(&self, file: &Path, author: Option<&str>) -> Option<String> {
        if !self.lock_settings().enabled || self.lock_remote().is_err() {
            return None;
        }
        let path = self.lock_path(file).ok()?;
        // The command's path is read as the command line gives it (relative
        // to the current folder): the file in the project's folder, not the
        // project-relative path.
        let full = self.root.join(&path);
        let mut command = json!({"path": full.to_string_lossy(), "network": true});
        if let Some(author) = author {
            command["author"] = json!(author);
        }
        let unknown = |why: String| {
            format!(
                "{path} was not written: the edit locks of its project could not be read \
                 ({why}), so whether someone else edits it cannot be told. Try again when \
                 the project's remote can be reached, or save to a file outside the project."
            )
        };
        let (answer, error) = match self.lock_command("lock_status", &command, None) {
            Ok(Some(answer)) => answer,
            Ok(None) => return None,
            Err(error) => return Some(unknown(error.to_string())),
        };
        if let Some(error) = error {
            return Some(unknown(error.to_string()));
        }
        refusal(&path, &answer["lock"])
    }
}

/// The refusal for `lock`, `lock_status`'s answer about one file.
fn refusal(path: &str, lock: &Value) -> Option<String> {
    if lock.is_null() || lock["mine"] == json!(true) || lock["stale"].is_string() {
        return None;
    }
    if lock["readable"] == json!(false) {
        return Some(format!(
            "{path} was not written: its edit lock cannot be read, so whether someone else \
             edits it cannot be told. See `mitcad-cli lock status`, or save to a file outside \
             the project."
        ));
    }
    Some(format!(
        "{path} was not written: someone else holds its edit lock. Ask them to release it \
         (`mitcad-cli lock status` shows who), take it with `mitcad-cli lock take` once it is \
         free, or save to a file outside the project."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_lock_own_and_stale_locks_let_the_command_line_write() {
        assert_eq!(refusal("a.mitcad", &Value::Null), None);
        assert_eq!(
            refusal("a.mitcad", &json!({"mine": true, "readable": true})),
            None
        );
        assert_eq!(
            refusal(
                "a.mitcad",
                &json!({"mine": false, "readable": true, "stale": "idle"})
            ),
            None
        );
    }

    #[test]
    fn another_holder_and_an_unreadable_lock_refuse() {
        let held = refusal(
            "a.mitcad",
            &json!({"mine": false, "readable": true, "stale": null}),
        )
        .expect("refused");
        assert!(held.starts_with("a.mitcad was not written: someone else holds its edit lock"));
        assert!(held.contains("outside the project"), "{held}");
        let unreadable = refusal(
            "a.mitcad",
            &json!({"mine": false, "readable": false, "stale": null}),
        )
        .expect("refused");
        assert!(unreadable.contains("cannot be read"), "{unreadable}");
    }
}
