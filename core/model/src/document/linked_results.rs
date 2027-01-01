// SPDX-License-Identifier: MIT
//! Linked designs evaluated with the document's result store (mitcad#6131).
//!
//! Reading a linked design (`update_links` when a design opens,
//! `update_link`, an insert, Edit in Place taken back, Choose Parts…)
//! evaluates the design's timeline in a cache of its own. That cache
//! ([`Document::linked_read`]) is made as opening the linked design alone
//! makes its own: with the document's result store, so that the features
//! whose results the store holds are not evaluated, and with what the
//! design's file keeps of its edges (`DocState::found_edges`,
//! `DocState::edge_places`), so that a result means the same whoever stored
//! it. What a read evaluated is written to the store at once, by the rules
//! of [`Document::persist_results`], under the linked file's name: the
//! read's results are dropped after it, so no later save could write them.
//! Without a store a read evaluates everything, as before.
//!
//! What the reads did is counted ([`LinkedWork`]) beside the document (a
//! side cache): `update_links` answers it, since the recompute that follows
//! it says nothing of it.
//!
//! The features that failed in the last evaluation are kept beside the counts
//! (mitcad#6946, mitcad#7658, `crate::source_failures`): what read the
//! design keeps them with its link and names them
//! ([`Document::take_link_failures`]).
//!
//! A derived part's evaluation of its source
//! (`features::derived_part::evaluate_source`) is not one of these reads:
//! it is part of a feature's evaluation, which has the kernel and no store.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::components::file_label;
use super::{DocState, Document, results_to_write};
use crate::kernel::Kernel;
use crate::monitor::Cancelled;
use crate::recompute::{Cache, Recomputed, recompute};
use crate::source_failures::{FailedFeature, failed_features};

/// The least evaluation time of the results a read stores, unless
/// [`Document::set_linked_min_time`] says otherwise: that of the
/// application and `mitcad-cli` for a design's own results.
const MIN_TIME: Duration = Duration::from_millis(100);

/// What reading linked designs did (mitcad#6131).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedWork {
    /// Evaluations of a linked design's timeline; one design may take more
    /// than one (its bodies and its sketches, a mechanism tried at rest).
    pub reads: usize,
    /// Features whose results came from the result store, and features
    /// evaluated.
    pub restored: usize,
    pub evaluated: usize,
    /// Results written to the store, their bytes, and why others could not
    /// be written.
    pub stored: usize,
    pub bytes: u64,
    pub errors: Vec<String>,
    /// How long restoring, evaluating and storing took.
    pub time: Duration,
}

impl LinkedWork {
    fn add(&mut self, other: Self) {
        self.reads += other.reads;
        self.restored += other.restored;
        self.evaluated += other.evaluated;
        self.stored += other.stored;
        self.bytes += other.bytes;
        self.errors.extend(other.errors);
        self.time += other.time;
    }
}

/// The document's side cache of its linked reads.
struct LinkedResults(Mutex<Kept>);

struct Kept {
    min_time: Duration,
    work: LinkedWork,
    /// What failed in the last evaluation (mitcad#6946, mitcad#7658); None
    /// when there was none since it was last taken.
    failed: Option<Vec<FailedFeature>>,
}

impl Default for LinkedResults {
    fn default() -> Self {
        Self(Mutex::new(Kept {
            min_time: MIN_TIME,
            work: LinkedWork::default(),
            failed: None,
        }))
    }
}

impl LinkedResults {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        match self.0.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// One linked design being read: the evaluations of its states share a
/// cache.
pub(super) struct LinkedRead<'a, K: Kernel> {
    document: &'a Document<K>,
    cache: Cache<K::Shape>,
}

impl<K: Kernel> LinkedRead<'_, K> {
    /// The design `state` (the one read, or posed otherwise) evaluated up
    /// to its marker, with what the store has, and what was evaluated
    /// written there. A cancel (P7) stops it, between two writes too.
    pub(super) fn recompute(
        &mut self,
        state: &DocState,
    ) -> Result<Recomputed<K::Shape>, Cancelled> {
        let document = self.document;
        let monitor = document.monitor.as_ref();
        let start = Instant::now();
        let result = recompute(&document.kernel, state, &mut self.cache, monitor)?;
        let mut work = LinkedWork {
            reads: 1,
            restored: result.restored.len(),
            evaluated: result.evaluated.len(),
            ..LinkedWork::default()
        };
        let results = document.side_cache::<LinkedResults>();
        if let Some(store) = &self.cache.store {
            let min_time = results.kept().min_time;
            let stop = || monitor.is_some_and(|m| m.is_cancelled());
            let written = results_to_write(
                &document.kernel,
                state,
                &result,
                store.clone(),
                Some(min_time),
                &stop,
            )
            .write_until(&stop);
            if stop() {
                return Err(Cancelled);
            }
            work.stored = written.results;
            work.bytes = written.bytes;
            work.errors = written.errors;
        }
        work.time = start.elapsed();
        let failed = failed_features(state, &result);
        let mut kept = results.kept();
        kept.work.add(work);
        kept.failed = Some(failed);
        drop(kept);
        Ok(result)
    }
}

impl<K: Kernel> Document<K> {
    /// The linked design `source`, read from `file` (its path or name; the
    /// results stored are marked with its file name), to be evaluated.
    pub(super) fn linked_read(&self, source: &DocState, file: &str) -> LinkedRead<'_, K> {
        let store = self
            .cache
            .store
            .clone()
            .map(|store| store.with_label(&file_label(file)));
        LinkedRead {
            document: self,
            cache: Cache::for_design(source, store),
        }
    }

    /// The linked design `source` read from `file`, evaluated once
    /// ([`Document::linked_read`]).
    pub(super) fn recompute_linked(
        &self,
        source: &DocState,
        file: &str,
    ) -> Result<Recomputed<K::Shape>, Cancelled> {
        self.linked_read(source, file).recompute(source)
    }

    /// The results of linked designs written to the result store from now
    /// on are those whose evaluation took at least `min_time`, or less with
    /// shapes small for its time, as [`Document::persist_results`] takes it
    /// for the design's own (100 ms unless set).
    pub fn set_linked_min_time(&mut self, min_time: Duration) {
        self.side_cache::<LinkedResults>().kept().min_time = min_time;
    }

    /// What the linked designs read since this was last asked took.
    pub(super) fn take_linked_work(&self) -> LinkedWork {
        std::mem::take(&mut self.side_cache::<LinkedResults>().kept().work)
    }

    /// Counts what a linked design, updated beside this one, read of the
    /// designs that it links (mitcad#8206).
    pub(super) fn add_linked_work(&self, work: LinkedWork) {
        self.side_cache::<LinkedResults>().kept().work.add(work);
    }

    /// Whether a linked design was evaluated since what failed there was last
    /// taken (mitcad#7200).
    pub(super) fn linked_design_evaluated(&self) -> bool {
        self.side_cache::<LinkedResults>().kept().failed.is_some()
    }

    /// Whether the last linked design read could not build a body it shows
    /// (mitcad#6946).
    pub(super) fn has_unbuilt_bodies(&self) -> bool {
        self.side_cache::<LinkedResults>()
            .kept()
            .failed
            .as_ref()
            .is_some_and(|failed| failed.iter().any(FailedFeature::loses_bodies))
    }

    /// The features that failed in the last linked design read
    /// (mitcad#7658); none are kept after it. None when no linked design
    /// was evaluated since they were last taken.
    pub(super) fn take_failed_features(&self) -> Option<Vec<FailedFeature>> {
        self.side_cache::<LinkedResults>().kept().failed.take()
    }
}
