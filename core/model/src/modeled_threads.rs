// SPDX-License-Identifier: MIT
//! Modeled Threads of an inserted library component (mitcad#6716;
//! `reference/linked-designs.md`, "Modeled Threads of a library component"):
//! a library's designs have their threads as thread data (cosmetic thread
//! features and tapped holes), and the component's own choice, off by
//! default, builds them modeled.
//!
//! The choice is the component's: its derived part has it
//! (`DerivedPartDef::modeled_threads`), or its options when it is linked
//! with its components (`TreeOptions::modeled_threads`). The library's
//! design and its table never change. When the design is evaluated for the
//! component, [`modeled`] marks each of its cosmetic threads modeled, with
//! the size, class, length, offset and chamfers it has, and evaluates it. A
//! thread that cannot be modeled there (a size with no profile, a chamfer
//! where a cut has no room, a later feature its grooves break) stays
//! cosmetic, and [`kept_text`] says so in words.
//!
//! What a design has of threads is [`DesignThreads`]: a component whose
//! design has none, or only modeled ones, offers no choice.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::document::DocState;
use crate::features::gear::Bore;
use crate::features::thread::ThreadEnds;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;
use crate::recompute::Recomputed;

/// The threads of a design, as its features give them (nothing is
/// evaluated).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DesignThreads {
    /// It has a thread, cosmetic or modeled.
    pub any: bool,
    /// It has a cosmetic thread that Modeled Threads builds modeled: the
    /// component offers the choice.
    pub choice: bool,
}

impl DesignThreads {
    /// The threads of the features of `state` that are built: before its
    /// marker and not suppressed (a table's row may suppress a thread).
    pub fn of(state: &DocState) -> Self {
        let mut found = Self::default();
        for entry in built(state) {
            match &entry.def {
                FeatureDef::Thread(def) => found.add(!def.modeled),
                FeatureDef::Hole(def) => {
                    if let Some(thread) = &def.thread {
                        found.add(!thread.modeled);
                    }
                }
                FeatureDef::DerivedPart(def) => {
                    // A library part in the library's design: its own.
                    let inner = state
                        .library_sources
                        .get(def.source)
                        .and_then(|source| source.state().ok())
                        .map(|design| Self::of(&design))
                        .unwrap_or_default();
                    found.any |= inner.any;
                    found.choice |= inner.choice && !def.modeled_threads;
                }
                def => found.any |= data_only(def) > 0,
            }
        }
        found
    }

    /// Whether a condition suppresses a feature that has threads: another
    /// row or other options may have others than [`DesignThreads::of`] says.
    pub fn conditional(state: &DocState) -> bool {
        let bound = &state.bindings.suppressed_when;
        state.features.iter().any(|entry| {
            bound.contains_key(&entry.uid)
                && match &entry.def {
                    FeatureDef::Thread(_) | FeatureDef::DerivedPart(_) => true,
                    FeatureDef::Hole(def) => def.thread.is_some(),
                    def => data_only(def) > 0,
                }
        })
    }

    /// Whether a component of the design offers Modeled Threads in all its
    /// rows and options; None when they differ in it.
    pub fn offered(state: &DocState) -> Option<bool> {
        (!Self::conditional(state)).then(|| Self::of(state).choice)
    }

    fn add(&mut self, cosmetic: bool) {
        self.any = true;
        self.choice |= cosmetic;
    }

    /// The answers' `modeled_threads` of a component whose choice is `on`:
    /// null where there is nothing to choose.
    pub fn choice_json(self, on: bool) -> serde_json::Value {
        if self.choice {
            serde_json::Value::Bool(on)
        } else {
            serde_json::Value::Null
        }
    }
}

/// The features of a design that are built.
fn built(state: &DocState) -> impl Iterator<Item = &Arc<FeatureEntry>> {
    state.features[..state.marker.min(state.features.len())]
        .iter()
        .filter(|entry| !entry.suppressed)
}

/// How many threads a feature has that are thread data only and have no
/// modeled form: a gear's or a pulley's tapped bore, a hub's set screws,
/// and the threads the bodies of a linked design record.
fn data_only(def: &FeatureDef) -> usize {
    let bore = |bore: &Option<Bore>| usize::from(matches!(bore, Some(Bore::Thread { .. })));
    match def {
        FeatureDef::Gear(def) => bore(&def.bore),
        FeatureDef::Pulley(def) => bore(&def.bore) + usize::from(def.set_screws.is_some()),
        FeatureDef::Base(def) => def
            .bodies
            .iter()
            .filter_map(|body| body.source.as_ref()?.threads.as_ref())
            .map(|threads| threads.cosmetic.len())
            .sum(),
        _ => 0,
    }
}

/// A design evaluated with its threads modeled.
pub(crate) struct ModeledDesign<S> {
    /// The design with the threads that could be modeled so.
    pub state: DocState,
    pub result: Recomputed<S>,
    /// How many of its threads stayed cosmetic.
    pub cosmetic: usize,
}

/// The design `design` with its cosmetic threads modeled, evaluated by
/// `evaluate`. A thread whose feature fails modeled is cosmetic again; so is
/// the nearest modeled thread before a later feature that fails with the
/// threads modeled and not without them. Each round leaves fewer threads
/// modeled, so it ends.
pub(crate) fn modeled<S, E>(
    design: &DocState,
    evaluate: &mut dyn FnMut(&DocState) -> Result<Recomputed<S>, E>,
) -> Result<ModeledDesign<S>, E> {
    let mut state = design.clone();
    let (mut marked, refused) = mark(&mut state);
    let mut back: Vec<FeatureUid> = Vec::new();
    // What fails in the design as it is, asked once and only when needed.
    let mut own: Option<BTreeSet<FeatureUid>> = None;
    let result = loop {
        let result = evaluate(&state)?;
        let failed = failures(&result);
        // A thread of another size than its face has in this row (a design
        // whose rows change the shank but not the thread's size): its
        // grooves would cut the face away.
        let misfits: BTreeSet<FeatureUid> = result
            .results
            .iter()
            .filter(|r| r.output.as_ref().is_some_and(|o| !o.thread_fits.is_empty()))
            .map(|r| r.uid)
            .collect();
        let mut now: Vec<FeatureUid> = marked
            .iter()
            .copied()
            .filter(|uid| failed.contains(uid) || misfits.contains(uid))
            .collect();
        if now.is_empty() && !marked.is_empty() && !failed.is_empty() {
            if own.is_none() {
                own = Some(failures(&evaluate(design)?));
            }
            let own = own.as_ref();
            let broken = state.features.iter().position(|f| {
                failed.contains(&f.uid) && !own.is_some_and(|own| own.contains(&f.uid))
            });
            now.extend(broken.and_then(|at| {
                state.features[..at]
                    .iter()
                    .rev()
                    .map(|f| f.uid)
                    .find(|uid| marked.contains(uid))
            }));
        }
        if now.is_empty() {
            break result;
        }
        for uid in now {
            marked.retain(|other| *other != uid);
            if let Some(at) = state.position(uid) {
                state.features[at] = Arc::clone(&design.features[at]);
            }
            back.push(uid);
        }
    };
    // A thread that fails cosmetic too is not there to stay; its feature
    // says why, as it does without the choice.
    let failed = failures(&result);
    let mut cosmetic = back
        .iter()
        .chain(&refused)
        .copied()
        .filter(|uid| !failed.contains(uid))
        .count();
    cosmetic += built(design)
        .map(|entry| data_only(&entry.def))
        .sum::<usize>();
    // A library part in the design says so of its own threads.
    cosmetic += result
        .results
        .iter()
        .filter(|r| marked.contains(&r.uid))
        .flat_map(|r| r.warnings())
        .filter_map(|warning| kept_count(warning))
        .sum::<usize>();
    Ok(ModeledDesign {
        state,
        result,
        cosmetic,
    })
}

/// The features of a result that failed.
fn failures<S>(result: &Recomputed<S>) -> BTreeSet<FeatureUid> {
    result
        .results
        .iter()
        .filter(|r| r.status.failure().is_some())
        .map(|r| r.uid)
        .collect()
}

/// Marks the cosmetic threads of a design modeled: the features marked, and
/// those that have no modeled form (left as they are).
fn mark(state: &mut DocState) -> (Vec<FeatureUid>, Vec<FeatureUid>) {
    let (mut marked, mut refused) = (Vec::new(), Vec::new());
    for at in 0..state.marker.min(state.features.len()) {
        let entry = &state.features[at];
        if entry.suppressed {
            continue;
        }
        let mut changed = (**entry).clone();
        match &mut changed.def {
            FeatureDef::Thread(def) if !def.modeled => {
                def.modeled = true;
                // A taper pipe thread has no straight modeled form: the
                // library's straight face gets the thread's cone here.
                def.taper = def.thread.standard.is_tapered();
                def.settle_ends(ThreadEnds::RunOut);
            }
            FeatureDef::Hole(def) => {
                let Some(thread) = def.thread.as_mut().filter(|thread| !thread.modeled) else {
                    continue;
                };
                thread.modeled = true;
                def.settle_thread_ends(ThreadEnds::RunOut);
            }
            FeatureDef::DerivedPart(def) if !def.modeled_threads => {
                let threads = state
                    .library_sources
                    .get(def.source)
                    .and_then(|source| source.state().ok())
                    .map(|design| DesignThreads::of(&design))
                    .unwrap_or_default();
                if !threads.choice {
                    continue;
                }
                def.modeled_threads = true;
            }
            _ => continue,
        }
        if state.check_feature(at, &changed).is_err() {
            refused.push(changed.uid);
            continue;
        }
        marked.push(changed.uid);
        state.features[at] = Arc::new(changed);
    }
    (marked, refused)
}

const ONE_KEPT: &str =
    "A thread of this component cannot be modeled in this size, so it stays cosmetic";

/// What a person reads when `count` of a component's threads stayed
/// cosmetic; None when all of them are modeled.
pub fn kept_text(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some(ONE_KEPT.to_owned()),
        more => Some(format!(
            "{more} threads of this component cannot be modeled in this size, so they stay cosmetic"
        )),
    }
}

/// The count a [`kept_text`] says.
pub(crate) fn kept_count(text: &str) -> Option<usize> {
    let count = match text.split_once(' ')? {
        ("A", _) => 1,
        (more, _) => more.parse().ok()?,
    };
    (kept_text(count).as_deref() == Some(text)).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_threads_that_stay_cosmetic_are_told_in_words() {
        assert_eq!(kept_text(0), None);
        for count in [1, 2, 12] {
            let text = kept_text(count).unwrap();
            assert!(text.contains("cannot be modeled"), "{text}");
            assert_eq!(kept_count(&text), Some(count));
        }
        assert_eq!(kept_count("the cut's size must be greater than zero"), None);
    }

    #[test]
    fn a_design_without_threads_offers_no_choice() {
        let none = DesignThreads::default();
        assert!(none.choice_json(false).is_null() && none.choice_json(true).is_null());
        let cosmetic = DesignThreads {
            any: true,
            choice: true,
        };
        assert_eq!(cosmetic.choice_json(true), true);
        assert_eq!(cosmetic.choice_json(false), false);
    }
}
