// SPDX-License-Identifier: MIT
//! Which study a session's results belong to (mitcad#7414). A study's name
//! is free again once the study is deleted, so results, meshes, ranges and
//! running solves go by the study's identity: a number given when the study
//! is made or read from a file, kept through edits, renames, undo and redo,
//! and never given again. It is the session's: no file has it, and it is no
//! part of what is solved.

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// The number by which a study's results are kept in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StudyId(u64);

impl StudyId {
    pub fn number(self) -> u64 {
        self.0
    }
}

/// A study's identity. Two studies with the same definition are equal,
/// whichever they are.
#[derive(Debug, Clone, Copy)]
pub struct StudyIdentity {
    id: StudyId,
    /// Added in this session, not read from a file.
    added: bool,
}

impl StudyIdentity {
    /// That of a study added to a design now. Results solved before it was
    /// there are not shown as its own: Solve takes them from the results
    /// folder.
    pub fn added() -> Self {
        Self {
            added: true,
            ..Self::default()
        }
    }

    pub fn id(self) -> StudyId {
        self.id
    }

    pub fn is_added(self) -> bool {
        self.added
    }
}

/// That of a study read from a file.
impl Default for StudyIdentity {
    fn default() -> Self {
        Self {
            id: StudyId(NEXT.fetch_add(1, Ordering::Relaxed)),
            added: false,
        }
    }
}

impl PartialEq for StudyIdentity {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
