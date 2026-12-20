// SPDX-License-Identifier: MIT
//! The check before mitcad-cli replaces a design file (mitcad#5703): the
//! process's guard of `mitcad_model::file::check_design_write`, set once
//! at start. A design in a project with edit locks on a remote is checked
//! against its lock ([`ProjectRepo::edit_lock_refusal`]); the command
//! line's guard (`tools/cli/write-guard.cpp`) is told that answer, and
//! reads the owner file beside the destination, which a running MitCad
//! writes for a design it has open (`app/files/DesignOwner.hpp`).

use std::path::Path;
use std::sync::Arc;

use mitcad_vcs::ProjectRepo;

use crate::ffi::DesignWriteGuard;

/// The command line's guard, asked from any thread: its `check` is const
/// and reads only files (`bridge/design_write_guard.hpp`).
struct Guard(cxx::UniquePtr<DesignWriteGuard>);

// SAFETY: DesignWriteGuard::check is documented to be callable from any
// thread, and the guard is never changed after it is passed in.
unsafe impl Send for Guard {}
// SAFETY: as above; `check` takes the guard by const reference only.
unsafe impl Sync for Guard {}

/// Why the edit lock of a project's design refuses the write, or "" (no
/// project with version history, no remote, no locks, or the lock lets it).
/// `author`: the person the write is made for, whose command-line session
/// may hold the lock (mitcad#5718); None: git's configured author.
fn project_refusal(path: &Path, author: Option<&str>) -> String {
    ProjectRepo::open(path)
        .ok()
        .and_then(|project| project.edit_lock_refusal(path, author))
        .unwrap_or_default()
}

impl Guard {
    fn check(&self, path: &Path, author: Option<&str>) -> Result<(), String> {
        let project = project_refusal(path, author);
        let answer = match self.0.as_ref() {
            Some(guard) => guard.check(&path.to_string_lossy(), &project),
            None => project,
        };
        if answer.is_empty() {
            Ok(())
        } else {
            Err(answer)
        }
    }
}

pub(crate) fn guard_design_writes(guard: cxx::UniquePtr<DesignWriteGuard>) {
    let guard = Guard(guard);
    mitcad_model::file::set_design_write_guard(Some(Arc::new(
        move |path: &Path, author: Option<&str>| guard.check(path, author),
    )));
}
