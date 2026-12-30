// SPDX-License-Identifier: MIT
//! The threads of a calculation: a pool of its own, so that the caller's
//! limit holds and no other calculation waits for it.

use crate::error::AcousticsError;

pub(crate) fn pool(threads: usize) -> Result<rayon::ThreadPool, AcousticsError> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|index| format!("acoustics-{index}"))
        .build()
        .map_err(|_| {
            AcousticsError::Setup("the computer has no threads free for the calculation".to_owned())
        })
}
