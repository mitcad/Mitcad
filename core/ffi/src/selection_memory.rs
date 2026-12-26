// SPDX-License-Identifier: MIT
//! The free memory given back after a large selection is cleared or
//! replaced (mitcad#6488).
//!
//! The highlights of tens of thousands of edges, and the frames that show
//! them while they are built, take hundreds of megabytes for a moment. All
//! of it is freed with the selection, but glibc's allocator keeps freed
//! memory resident for the process: what one window took at its peak stayed
//! until the application ended, more of it on a loaded machine, whose
//! slower frames cut the highlights into more slices. The view asks here
//! once the cleared scene is drawn (`OcctViewer::returnSelectionMemory`).
//! Other platforms' allocators give freed memory back by themselves.

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use mitcad_import::FreeMemoryRelease;

use crate::ffi::SelectionMemory;
use crate::memory::{memory_use, release_free_memory};

/// The growth from which the free memory is given back: the most a cleared
/// selection leaves resident beside what is in use.
const SELECTION_STEP: u64 = 64 << 20;

/// The process's, whichever view asks.
static RELEASE: Mutex<Option<FreeMemoryRelease>> = Mutex::new(None);

/// Gives the allocator's free memory back when the process has grown by
/// [`SELECTION_STEP`] since the last time.
pub(crate) fn give_back_selection_memory() -> SelectionMemory {
    let mut kept = SelectionMemory {
        given: false,
        before_mib: 0,
        after_mib: 0,
    };
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        return kept;
    }
    let mut release = RELEASE.lock().unwrap_or_else(PoisonError::into_inner);
    let release = release.get_or_insert_with(|| FreeMemoryRelease::with_step(SELECTION_STEP));
    let before = memory_use().resident;
    let now = Instant::now();
    kept.before_mib = before >> 20;
    kept.after_mib = kept.before_mib;
    if !release.due(before, false, now) {
        return kept;
    }
    release_free_memory();
    let after = memory_use().resident;
    release.done(after, now);
    kept.given = true;
    kept.after_mib = after >> 20;
    kept
}
