// SPDX-License-Identifier: MIT
//! A Cancel while toolpaths are planned. The one who plans says for its
//! thread how to ask whether it was pressed ([`stop_when`]); the operations
//! ask at each pass, ring, level and try, and are refused then
//! ([`check`]), or leave off where they are ([`asked`]): what they give is
//! not to be used any more. Nobody asked: they run to their end.

use std::cell::RefCell;
use std::sync::Arc;

use crate::CamError;

/// Whether to stop, as the one who plans has it told.
pub type Asking = Arc<dyn Fn() -> bool + Send + Sync>;

/// The words of an operation stopped so.
pub const STOPPED: &str = "The computation was canceled.";

thread_local! {
    static ASKING: RefCell<Option<Asking>> = const { RefCell::new(None) };
}

/// How this thread asked before; again so when it goes.
pub struct Stoppable(Option<Asking>);

impl Drop for Stoppable {
    fn drop(&mut self) {
        let before = self.0.take();
        ASKING.with(|a| *a.borrow_mut() = before);
    }
}

/// What this thread plans from here asks `asking`, until the answer goes.
#[must_use]
pub fn stop_when(asking: Option<Asking>) -> Stoppable {
    Stoppable(ASKING.with(|a| a.replace(asking)))
}

/// How this thread asks, for one it starts.
pub(crate) fn asking() -> Option<Asking> {
    ASKING.with(|a| a.borrow().clone())
}

/// Whether to leave off.
pub fn asked() -> bool {
    asking().is_some_and(|a| a())
}

/// Refused once [`asked`].
pub fn check() -> Result<(), CamError> {
    if asked() {
        return Err(CamError::new(STOPPED));
    }
    Ok(())
}

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
