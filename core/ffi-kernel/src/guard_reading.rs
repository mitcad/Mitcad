// SPDX-License-Identifier: MIT
//! What the memory guards of a process's work read (mitcad#1480,
//! mitcad#6464): whether the model commands' guard is turned on
//! ([`guard_command_memory`]), the commands' own limit, and the process's
//! memory measured against it and the process's limits ([`measurer`], over
//! `memory.rs`). Here, below the bridges and the imports, as both guard
//! with it and one setting holds for the whole process: the commands'
//! guard is `core/ffi/src/command_memory.rs`, that of the imports that stop
//! as a whole `core/ffi-imports/src/guarded_import.rs`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use mitcad_model::monitor::memory_guard::MemoryReading;

use crate::memory::{MemoryUse, memory_use, release_free_memory};

/// Whether model commands run under the memory guard in this process.
static GUARDED: AtomicBool = AtomicBool::new(false);

/// The commands' own memory limit in bytes; 0 for the process's limits
/// only.
static LIMIT: AtomicU64 = AtomicU64::new(0);

/// The share of the tightest limit from which the allocator's free memory
/// is given back to the system before the guard decides (mitcad#885:
/// resident memory the process no longer uses counts against the limits).
const MEMORY_TIGHT: f64 = 0.70;

/// Turns the memory guard of model commands on in this process, with a
/// limit of the commands' own in MiB beside the process's limits (none
/// or 0: the process's limits only; a lower one for tests).
pub fn guard_command_memory(limit_mib: f64) {
    let limit = if limit_mib.is_finite() && limit_mib > 0.0 {
        (limit_mib * f64::from(1u32 << 20)) as u64
    } else {
        0
    };
    LIMIT.store(limit, Ordering::Relaxed);
    GUARDED.store(true, Ordering::Relaxed);
}

/// Whether [`guard_command_memory`] turned the commands' guard on.
pub fn commands_guarded() -> bool {
    GUARDED.load(Ordering::Relaxed)
}

/// The memory in use against the commands' own limit when that is the
/// tighter one: the resident memory against it (as `MemoryUse::within`
/// for an import's limit).
fn within(mut memory: MemoryUse, limit: u64) -> MemoryUse {
    if limit > 0 && (memory.limit == 0 || memory.resident as f64 / limit as f64 > memory.share()) {
        memory.used = memory.resident;
        memory.limit = limit;
        memory.limit_kind = "the command memory limit".to_owned();
    }
    memory
}

/// What a guard measures: the process against its limits and the commands'
/// own as it is set now, the allocator's free memory given back first when
/// the memory is tight.
pub fn measurer() -> impl FnMut() -> MemoryReading + Send + 'static {
    let mut measure = memory_measurer();
    move || measure().reading()
}

/// [`measurer`] with each measurement kept in `last`, so that a refusal's
/// figures (`MemoryUse::figures`, mitcad#7468) are those it was judged by:
/// the guard measures no more after it.
pub fn measurer_keeping(
    last: Arc<Mutex<Option<MemoryUse>>>,
) -> impl FnMut() -> MemoryReading + Send + 'static {
    let mut measure = memory_measurer();
    move || {
        let memory = measure();
        let reading = memory.reading();
        *last.lock().unwrap_or_else(PoisonError::into_inner) = Some(memory);
        reading
    }
}

/// The process's memory as the guards measure it.
fn memory_measurer() -> impl FnMut() -> MemoryUse + Send + 'static {
    let limit = LIMIT.load(Ordering::Relaxed);
    let mut release: Option<mitcad_import::FreeMemoryRelease> = None;
    move || {
        let mut memory = within(memory_use(), limit);
        let release =
            release.get_or_insert_with(|| mitcad_import::FreeMemoryRelease::new(memory.resident));
        let now = Instant::now();
        if memory.share() >= MEMORY_TIGHT && release.due(memory.resident, true, now) {
            release_free_memory();
            memory = within(memory_use(), limit);
            release.done(memory.resident, now);
        }
        memory
    }
}
