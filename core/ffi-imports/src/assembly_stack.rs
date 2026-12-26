// SPDX-License-Identifier: MIT
//! The assembly imports on a thread with a stack of their own (mitcad#4325).
//!
//! The `.iam` and `.sldasm` imports place sub-assemblies by recursion: an
//! occurrence makes its sub-assembly's component, which places that
//! sub-assembly's occurrences (`iam_import.rs`: `occurrence` → `make` →
//! `place`; `sldprt_import.rs`: `place_all` → `fill` → `follow`), down to
//! their `MAX_DEPTH` of 32 levels, and a part found at the bottom
//! is imported on top of that, its reading and its design included. Each
//! level's frames are tens of kilobytes. On the thread that calls the
//! import that is not always room enough: the import process runs its
//! command on its main thread, whose stack is 8 MiB on Linux and macOS but
//! 1 MiB on Windows (the executables' default reserve), and the
//! application's model thread has the system's default for secondary
//! threads (1 MiB on Windows, 512 KiB on macOS). A part ten sub-assemblies
//! deep in a converted assembly overflowed that 1 MiB on Windows, which
//! ended the import process (EXCEPTION_STACK_OVERFLOW outside any geometry
//! operation, mitcad#4325). The walk now runs on a thread of its own with
//! [`ASSEMBLY_STACK`], whatever thread calls it; the caller waits for it.
//! The depth limit stays as it was: a sub-assembly deeper than it is an
//! empty component with a warning, and the import goes on.

use std::cell::Cell;
use std::sync::{Mutex, PoisonError};

use crate::Document;

/// The stack of an assembly import's thread: 64 MiB, as an import worker's
/// (`mitcad_import::WORKER_STACK`), eight times the main thread's on Linux,
/// where the deepest assemblies of the corpus import. Each part's replay
/// runs on a thread of its own with the full import stack, as before; the
/// walk's thread holds the levels above it and the part's reading.
pub(crate) const ASSEMBLY_STACK: usize = 64 << 20;

/// Smaller stacks tried when [`ASSEMBLY_STACK`] cannot be reserved (an
/// address-space limit, mitcad#58), before the walk runs on the caller's
/// thread as it did before.
const SMALLER_STACKS: [usize; 2] = [16 << 20, 8 << 20];

thread_local! {
    /// Whether this thread is an assembly import's own: an import started
    /// inside one (an `.ipt` import that is an assembly, a missing file
    /// located) runs here instead of on another thread.
    static ON_ASSEMBLY_STACK: Cell<bool> = const { Cell::new(false) };
}

/// The document lent to the walk's thread while the caller waits for it.
///
/// SAFETY: the caller is blocked in [`std::thread::scope`] until the
/// thread ends, so the document is used by one thread at a time, handed
/// over and back through the scope's join, which orders what one thread
/// did before what the other does next (the reasoning of [`Document`]'s
/// thread note and of `f3d_import::Handover`).
struct Lent<'a>(&'a mut Document);

unsafe impl Send for Lent<'_> {}

/// `work` on `document`, on a thread with [`ASSEMBLY_STACK`] (or the
/// largest smaller stack that can be reserved; on this thread when none
/// can be started, or when this thread is one already). A panic in `work`
/// goes on in the caller.
pub(crate) fn on_assembly_stack<T, W>(document: &mut Document, work: W) -> T
where
    T: Send,
    W: FnOnce(&mut Document) -> T + Send,
{
    if ON_ASSEMBLY_STACK.with(Cell::get) {
        return work(document);
    }
    // Handed from attempt to attempt until a thread starts and takes it.
    let slot = Mutex::new(Some((Lent(document), work)));
    for stack in std::iter::once(ASSEMBLY_STACK).chain(SMALLER_STACKS) {
        let ran = std::thread::scope(|scope| {
            let started = std::thread::Builder::new()
                .name("mitcad-import-assembly".to_owned())
                .stack_size(stack)
                .spawn_scoped(scope, || {
                    let taken = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                    taken.map(|(lent, work)| {
                        ON_ASSEMBLY_STACK.with(|on| on.set(true));
                        // OCCT's crashes as errors on this thread too.
                        crate::kernel::exchange::ffi::catch_occt_crashes();
                        work(lent.0)
                    })
                });
            started.ok().map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
        });
        // (The first thread that starts takes the work and gives its
        // result; None: no thread started with this stack.)
        if let Some(Some(result)) = ran {
            return result;
        }
    }
    let (lent, work) = slot
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .expect("the assembly import is still here when no thread started");
    work(lent.0)
}
