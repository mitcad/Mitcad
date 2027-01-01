// SPDX-License-Identifier: MIT
//! Kernel calls given up by a Cancel or the time limit (mitcad#1917).
//!
//! A kernel call cannot be interrupted from outside, and some of OCCT's
//! algorithms never look at their progress range (the fillet's and the
//! chamfer's `Build`): a call that does not return held the recompute, and
//! with it the application's Cancel, for good (a rounding whose corners meet
//! in the middle of its edge, mitcad#1819). Such calls run on a thread of
//! their own ([`abandonable`]) while the evaluation's thread waits for them,
//! and are given up on a cancel or at the kernel's time limit. How is
//! `mitcad_model::abandon` (with its tests there, mitcad#4444); here are
//! what a call's thread needs of OCCT ([`Occt`]: the cancel scopes, OCCT's
//! crash handlers, the import's worker stack) and the settings for C++.
//!
//! The calls run there (mitcad#1917, mitcad#1922), each one whose OCCT
//! algorithm does not look at its progress range everywhere:
//!
//! - fillets and chamfers (`BRepFilletAPI_*::Build` ignore the range);
//! - shells and offsets: Shell, Offset Face, Thicken, Offset Surface
//!   (OCCT's offset looks at the range only between its steps);
//! - sweeps: Sweep (solid, along guide surfaces, of a body face, and as a
//!   surface), Pipe, Coil, Helix and Loft (solid and surface): OCCT's pipe
//!   shell, pipe and loft (`BRepOffsetAPI_MakePipeShell`, `_MakePipe`,
//!   `_ThruSections`) ignore the range, and our helical sweeps have none (a
//!   pipe along a tight helix ran for minutes, mitcad#1788);
//! - modelled threads (Thread, and a Hole's modelled thread): their grooves
//!   are OCCT's pipe shell along the helix, and a cancel during the sweep
//!   waited for the whole call, seconds on a loaded host (mitcad#2887);
//! - healing: Delete Face (OCCT's defeaturing heals the body over the
//!   faces; it ran 300 s without returning in a fillet's retry,
//!   mitcad#1337) and a body built from its boundary (the IFC import's
//!   breps, healed by OCCT's ShapeFix, which has no range; its repair of
//!   intersecting wires once never returned, mitcad#495);
//! - drawings' views: OCCT's hidden-line removal (`HLRBRep_Algo`,
//!   `HLRBRep_PolyAlgo`) has no range, and a large view's ran for over a
//!   minute (mitcad#1997). A call given up on a cancel ends soon after: the
//!   projection asks for it at its steps (port patch 8169);
//! - tapered extrusions (`extrude_feature` and `extrude_face` when a side
//!   leans): the profile offset in its plane where the leaned walls meet or
//!   vanish (`BRepOffsetAPI_MakeOffset::Perform`), the draft and the sewing
//!   of the leaned walls have no range, and a Cut's preview held its Cancel
//!   for 20 minutes (mitcad#4673). They are given up on a cancel only
//!   ([`abandonable_on_cancel`]), never at the time limit: a tapered outline
//!   of hundreds of segments whose walls meet takes minutes, longer than
//!   the limit, and still computes (mitcad#2881). Untapered ones run on the
//!   evaluation's thread as before;
//! - booleans ([`abandonable_boolean`], mitcad#6181): Join, Cut and
//!   Intersect (also within a tolerance), unions, the joins of near copies
//!   and of copied pieces, and the material a change removed. OCCT's
//!   boolean asks its range before each pair of faces, not while one pair
//!   is intersected nor in every step between, and the face merge, the
//!   naming and the checker after it have none: a cut of two bodies of 139
//!   faces up to 0.006 mm apart ran 110 s where it was to stop after 4 s.
//!   They are given up on a cancel only, never at the time limit: one of
//!   large bodies takes minutes and still computes;
//! - Move Face ([`abandonable_on_cancel`], mitcad#8153): the faces' rebuild
//!   (`BRepTools_Modifier`, SameParameter), the checker and the
//!   intersections of its other ways have no range, and a preview in Edit in
//!   Place held its Cancel for 14 minutes. Given up on a cancel only, never
//!   at the time limit: a large body's move still computes. Its geometry
//!   asks for the cancel between its ways, so that a call given up starts no
//!   further one;
//! - a Hole's tool ([`abandonable_on_cancel`], mitcad#8156): its revolution,
//!   how far it runs through the bodies and the booleans of its pockets and
//!   bridges do not all ask; on a cancel only, as the booleans;
//! - Check Geometry ([`abandonable_on_cancel`], mitcad#7139): a body's check
//!   and the gaps between bodies. Its Cancel answers at once so, and the
//!   call given up ends soon after: OCCT's checker (`BRepCheck_Analyzer`),
//!   its self-interference check (Crossing Faces,
//!   `BOPAlgo_ArgumentAnalyzer`) and the distances of the gaps ask for the
//!   cancel inside their long steps, on all their threads (port patch 7907,
//!   mitcad#7907). A large body's check takes many minutes and still
//!   finishes: given up on a cancel only, never at the time limit.
//!
//! Calls that go on past a cancel ([`continued_section`], mitcad#4163): the
//! section of a body for the sketch's section snaps, read in the background
//! and cancelled by the user's next edit. OCCT's face/face intersection
//! (`IntTools_FaceFace::Perform`) takes no progress range, so one slow face
//! held each edit for that face's whole time; the section now goes on on a
//! thread of its own, over a detached copy of the body, and the next read
//! of the same body and plane takes its result. The triangulation of a body
//! for the glyphs of a simulation study ([`continued_triangles`],
//! mitcad#8221) goes on so too: OCCT's mesher asks for the cancel between its
//! steps, not inside a face's, and a heavy body's takes seconds.

use std::sync::Arc;

use mitcad_model::abandon::{ContinuedCall, ContinuedCalls, ContinuedKey, KernelCalls};
use mitcad_model::exchange::FacedTriangleMesh;
use mitcad_model::{KernelError, RecomputeMonitor, SectionCurve};

use super::cancel;

pub use mitcad_model::abandon::abandoned_kernel_calls;

/// What a call's own thread needs of OCCT.
#[derive(Clone, Copy)]
struct Occt;

impl KernelCalls for Occt {
    type Progress = Arc<mitcad_import::Progress>;

    fn current(&self) -> Option<cancel::Stopping> {
        cancel::current()
    }

    fn start_thread(&self) {
        crate::kernel::exchange::ffi::catch_occt_crashes();
    }

    fn interruptible(
        &self,
        monitor: &Arc<RecomputeMonitor>,
        progress: Option<Self::Progress>,
        call: &mut dyn FnMut(),
    ) {
        cancel::interruptible_with(monitor, progress, call);
    }

    fn stack_size(&self) -> usize {
        mitcad_import::WORKER_STACK
    }
}

/// Runs `call`, an OCCT call that may not return (the module lists them),
/// so that the evaluation's thread can give it up
/// (`mitcad_model::abandon::abandonable`): with the monitor of the
/// [`cancel::interruptible`] it runs in, it fails as cancelled soon after
/// a cancel; after the kernel's time limit it fails in words. Without a
/// monitor and a limit it runs on this thread. `call` runs on a thread
/// with the import's worker stack and OCCT's crash handlers, its geometry
/// stopped by the monitor and by its being given up; a panic in it is its
/// failure.
pub fn abandonable<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    mitcad_model::abandon::abandonable(Occt, call)
}

/// As [`abandonable`], but given up on a cancel only, never at the
/// kernel's time limit (`mitcad_model::abandon::abandonable_on_cancel`):
/// for the calls whose valid runs can take longer than the limit (the
/// tapered extrusions, mitcad#2881, mitcad#4673; Move Face, mitcad#8153).
pub fn abandonable_on_cancel<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    mitcad_model::abandon::abandonable_on_cancel(Occt, call)
}

/// As [`abandonable_on_cancel`], for a boolean (mitcad#6181,
/// `mitcad_model::abandon::abandonable_boolean`): under a monitor cancelled
/// already it is not started.
pub fn abandonable_boolean<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    mitcad_model::abandon::abandonable_boolean(Occt, call)
}

/// The sections of bodies left running by sketch section reads that a
/// cancel stopped, or returned and not taken yet, of every document (the
/// keys' readers keep them apart).
static SECTIONS: ContinuedCalls<Vec<SectionCurve>> = ContinuedCalls::new();

/// Runs the section `prepare` makes (on this thread, over a detached copy
/// of the body) so that it goes on past this thread's cancel
/// (`mitcad_model::abandon::continued`), with the monitor of the
/// [`cancel::interruptible`] it runs in: a cancel fails it as cancelled at
/// once, and the next call with `key` takes the section's result. Without
/// a monitor it runs on this thread.
pub fn continued_section(
    key: ContinuedKey,
    prepare: impl FnOnce() -> Result<ContinuedCall<Vec<SectionCurve>>, KernelError>,
) -> Result<Vec<SectionCurve>, KernelError> {
    let monitor = cancel::current().map(|(monitor, _)| monitor);
    mitcad_model::abandon::continued(Occt, &SECTIONS, key, monitor, prepare)
}

/// The triangulations left running by reads of a simulation study's glyphs
/// that a cancel stopped, or returned and not taken yet, of every document
/// (as [`SECTIONS`]).
static TRIANGLES: ContinuedCalls<FacedTriangleMesh> = ContinuedCalls::new();

/// As [`continued_section`], for the triangulation of a body for the glyphs
/// of a simulation study (mitcad#8221).
pub fn continued_triangles(
    key: ContinuedKey,
    prepare: impl FnOnce() -> Result<ContinuedCall<FacedTriangleMesh>, KernelError>,
) -> Result<FacedTriangleMesh, KernelError> {
    let monitor = cancel::current().map(|(monitor, _)| monitor);
    mitcad_model::abandon::continued(Occt, &TRIANGLES, key, monitor, prepare)
}

/// The settings for C++ (`mitcad_bridge/lib.h`), in seconds, 0 for none.
pub mod bridge {
    use std::time::Duration;

    use mitcad_model::abandon;

    /// Seconds of a setting from C++: none for 0, a negative or no number.
    fn duration(seconds: f64) -> Option<Duration> {
        (seconds.is_finite() && seconds > 0.0).then(|| Duration::from_secs_f64(seconds.min(1.0e9)))
    }

    pub fn kernel_time_limit() -> f64 {
        abandon::kernel_time_limit().map_or(0.0, |l| l.as_secs_f64())
    }

    pub fn set_kernel_time_limit(seconds: f64) {
        abandon::set_kernel_time_limit(duration(seconds));
    }

    pub fn set_test_kernel_hang(seconds: f64) {
        abandon::set_test_hang(duration(seconds));
    }

    pub fn set_test_boolean_hang(seconds: f64) {
        abandon::set_test_boolean_hang(duration(seconds));
    }
}
