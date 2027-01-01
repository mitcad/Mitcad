// SPDX-License-Identifier: MIT
//! The model's functions that many commands and queries reach and that hold
//! most of its generic code: the recompute with every feature's evaluation,
//! and what follows an edit. Called through a table
//! ([`mitcad_model_base::instances`]), so that of the crates that share out
//! the code for the application's kernel only one compiles them (W-156).
//!
//! A function belongs here when it is generic over the kernel alone, and
//! several of those crates would else compile much for it.

use std::sync::Arc;

use mitcad_model_base::instances::{Instances, Table};
use serde_json::Value;

use crate::document::{DocState, Document, EditCheck, ModelError, ThreadListing, ThreadMissed};
use crate::features::{Evaluate, FeatureDef};
use crate::kernel::Kernel;
use crate::monitor::{Cancelled, RecomputeMonitor};
use crate::recompute::{Cache, Recomputed};

type Recompute<K, S> = fn(
    &K,
    &DocState,
    &mut Cache<S>,
    Option<&Arc<RecomputeMonitor>>,
    Option<&Recomputed<S>>,
) -> Result<Recomputed<S>, Cancelled>;

type TakeEdited<K> = fn(
    &mut Document<K>,
    DocState,
    String,
    bool,
    EditCheck<'_, <K as Kernel>::Shape>,
) -> Result<(), ModelError>;

/// The model's table for one kernel.
pub struct ModelTable<K: Kernel> {
    pub(crate) recompute: Recompute<K, K::Shape>,
    pub(crate) evaluator: fn(&FeatureDef) -> &dyn Evaluate<K>,
    pub(crate) take_edited: TakeEdited<K>,
    pub(crate) threads_listed:
        fn(&Document<K>, ThreadListing, &mut Vec<ThreadMissed>) -> Vec<Value>,
}

impl<K: Kernel> Clone for ModelTable<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kernel> Copy for ModelTable<K> {}

impl<K: Kernel> ModelTable<K> {
    /// The table that calls for this kernel go through.
    pub(crate) fn of() -> Self {
        K::Instances::table(Self::here)
    }

    /// The table with its functions compiled in the calling crate.
    pub fn here() -> Self {
        Self {
            recompute: crate::recompute::recompute_here,
            evaluator: FeatureDef::evaluator_here,
            take_edited: Document::take_edited_here,
            threads_listed: Document::threads_listed_here,
        }
    }
}

impl<K: Kernel> Table for ModelTable<K> {
    fn keep_all() {
        K::keep_instances();
    }
}
