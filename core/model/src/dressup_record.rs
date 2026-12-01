// SPDX-License-Identifier: MIT
//! Records of the fillets and chamfers that a pattern or mirror of features
//! repeats on its copies (mitcad#105) and the geometry kernel fails
//! (mitcad#2722).
//!
//! A pattern applies a fillet or chamfer among its objects again on the
//! copies of its edges inside its own evaluation
//! (`features/dressup_copies.rs`): the kernel's operation gets a body that
//! exists only there (the copies of the features before it made), so a
//! failure there leaves nothing to study but the pattern's error. While a
//! [`Recording`] runs on a thread, each such failure on that thread is
//! kept: the body the kernel was given (its stored-result bytes with its
//! face names, [`crate::Kernel::shape_bytes`]), the definition it was given
//! (the copies' sets merged, their edge names as on that body, the
//! parameters as their values) and the error. The import's failure dump
//! (`MITCAD_IMPORT_DRESSUPS`) writes them, so that the kernel case can be
//! run on its own as a geometry test case. Without a recording nothing is
//! measured or kept.

use std::cell::RefCell;
use std::marker::PhantomData;

use crate::ids::FeatureUid;

/// A fillet or chamfer that the kernel failed on a pattern's copies.
#[derive(Debug, Clone, PartialEq)]
pub struct DressupFailure {
    /// `"fillet"` or `"chamfer"`.
    pub kind: &'static str,
    /// The pattern or mirror whose evaluation ran it (its copies' new
    /// faces are named after it).
    pub pattern: FeatureUid,
    /// The fillet or chamfer repeated.
    pub feature: FeatureUid,
    /// The elements whose copies went into this one operation.
    pub elements: Vec<u32>,
    /// The definition as the kernel got it: the copies' sets merged, the
    /// edge and face names as on [`DressupFailure::input`], the
    /// parameters as their values (the JSON form `add_feature` takes).
    pub def: serde_json::Value,
    /// The body it was run on, as [`crate::Kernel::shape_bytes`]; empty
    /// where the kernel cannot store shapes.
    pub input: Vec<u8>,
    /// The error the operation gave.
    pub error: String,
}

/// The most failures one recording keeps (each holds a whole body).
pub const KEPT: usize = 8;

thread_local! {
    static RECORDS: RefCell<Option<Vec<DressupFailure>>> = const { RefCell::new(None) };
}

/// The failures on this thread are kept while it lives; [`Recording::take`]
/// gives them. A recording started inside another hides the outer one's
/// until it ends.
pub struct Recording {
    outer: Option<Vec<DressupFailure>>,
    ended: bool,
    // (A thread's records: the guard stays on its thread.)
    _thread: PhantomData<*const ()>,
}

impl Recording {
    /// Starts keeping the failures on this thread.
    pub fn start() -> Self {
        let outer = RECORDS.with(|r| r.replace(Some(Vec::new())));
        Recording {
            outer,
            ended: false,
            _thread: PhantomData,
        }
    }

    /// Ends the recording: the failures kept, oldest first.
    pub fn take(mut self) -> Vec<DressupFailure> {
        self.end()
    }

    fn end(&mut self) -> Vec<DressupFailure> {
        self.ended = true;
        let outer = self.outer.take();
        RECORDS.with(|r| r.replace(outer)).unwrap_or_default()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if !self.ended {
            self.end();
        }
    }
}

/// Whether a recording runs on this thread (and has room).
pub(crate) fn recording() -> bool {
    RECORDS.with(|r| r.borrow().as_ref().is_some_and(|v| v.len() < KEPT))
}

/// Keeps the failure `make` gives, when a recording runs on this thread
/// and has room ([`KEPT`]); `make` is not called otherwise.
pub(crate) fn record(make: impl FnOnce() -> DressupFailure) {
    if !recording() {
        return;
    }
    let failure = make();
    RECORDS.with(|r| {
        if let Some(records) = r.borrow_mut().as_mut()
            && records.len() < KEPT
        {
            records.push(failure);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(n: u32) -> DressupFailure {
        DressupFailure {
            kind: "chamfer",
            pattern: FeatureUid(9),
            feature: FeatureUid(5),
            elements: vec![n],
            def: serde_json::json!({"type": "chamfer"}),
            input: vec![1, 2, 3],
            error: "chamfer failed".to_owned(),
        }
    }

    #[test]
    fn failures_are_kept_only_while_a_recording_runs() {
        // None runs: nothing is made or kept.
        record(|| panic!("not recording"));
        let rec = Recording::start();
        record(|| failure(1));
        // A recording inside it hides the outer one's until it ends.
        let inner = Recording::start();
        record(|| failure(2));
        assert_eq!(inner.take(), vec![failure(2)]);
        record(|| failure(3));
        assert_eq!(rec.take(), vec![failure(1), failure(3)]);
        record(|| panic!("ended"));
        // At most KEPT, and one dropped ends too.
        let rec = Recording::start();
        for n in 0..20 {
            record(|| failure(n));
        }
        assert!(!recording());
        drop(rec);
        let rec = Recording::start();
        assert!(rec.take().is_empty());
        // Another thread's recording is its own.
        let rec = Recording::start();
        std::thread::spawn(|| {
            record(|| panic!("no recording on this thread"));
        })
        .join()
        .unwrap();
        assert!(rec.take().is_empty());
    }
}
