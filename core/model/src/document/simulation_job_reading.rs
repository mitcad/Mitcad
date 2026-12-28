// SPDX-License-Identifier: MIT
//! What a simulation study's job reads from the kernel itself (mitcad#6426):
//! the bodies' triangles and names, which may take long on a large design.
//! It reads copies of the shapes, which share nothing with the document's,
//! with a kernel of its own, so the design can be worked on meanwhile and a
//! cancel stops the kernel too.

use std::sync::{Arc, Mutex, PoisonError};

use super::Document;
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;

/// Reads something of the design on the caller's thread; once the monitor
/// is cancelled it stops soon after with [`cancelled`].
pub(super) type JobReading<T> =
    Box<dyn Fn(&Arc<RecomputeMonitor>) -> Result<T, String> + Send + Sync>;

/// What a stopped job says.
pub(super) fn cancelled() -> String {
    mitcad_fea::FeaError::Cancelled.to_string()
}

impl<K: Kernel> Document<K> {
    /// `read` of `shapes` for a job; its last argument tells whether to
    /// stop, looked at between two bodies. The shapes are copies
    /// ([`Document::copied_for_estimate`]). A kernel that works on the
    /// document's thread only ([`Kernel::fork`]) reads here, and the job
    /// has what it read.
    pub(super) fn job_reading<T: Clone + Send + Sync + 'static>(
        &self,
        shapes: Vec<K::Shape>,
        read: impl Fn(&K, &[K::Shape], &dyn Fn() -> bool) -> Result<T, String> + Send + Sync + 'static,
    ) -> JobReading<T> {
        let Some(kernel) = self.kernel().fork() else {
            let result = read(self.kernel(), &shapes, &|| false);
            return Box::new(move |_| result.clone());
        };
        // A kernel is one thread's at a time.
        let kernel = Mutex::new(kernel);
        Box::new(move |monitor| {
            if monitor.is_cancelled() {
                return Err(cancelled());
            }
            let guard = kernel.lock().unwrap_or_else(PoisonError::into_inner);
            let kernel: &K = &guard;
            let result = kernel.interruptible(monitor, || {
                read(kernel, &shapes, &|| monitor.is_cancelled())
            });
            if monitor.is_cancelled() {
                Err(cancelled())
            } else {
                result
            }
        })
    }
}
