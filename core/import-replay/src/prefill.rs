// SPDX-License-Identifier: MIT
//! Components of other documents filled before the replay (mitcad#196).
//!
//! The caller that imports the documents a design refers to hands them to
//! [`crate::replay_design`]. Once the replay has placed each occurrence
//! of such a component as an occurrence of an empty component
//! ([`crate::components`]), they are copied into those components with their
//! histories ([`crate::references::Linker`]), so that the items that name
//! their joints' sides, faces, bodies and sketches inside them find them as
//! they find those of any other component. The replay matches the design's
//! own history, which holds none of their bodies: the document leaves the
//! filled components' bodies out of [`Document::bodies`] while the import
//! runs ([`Document::set_import_scopes`]; a reference into another
//! document looks among those of its scope, `refs.rs`), and the matching
//! looks at the bodies outside them. The occurrences inside them start
//! where the design's last captured positions put them, as the design's
//! own do; the captured positions come in as features at the end
//! ([`crate::references::Linker::finish`]).

use std::collections::HashMap;

use crate::references::{Linker, Named, Referenced, split_variants};
use crate::{ImportKernel, Importer};

/// A trace line with the time (`MITCAD_IMPORT_TRACE`), for the steps that
/// fill the components of other documents before the replay (mitcad#4857:
/// they took most of an import of a design with ten linked documents).
macro_rules! trace {
    ($($arg:tt)*) => {
        if crate::tracing() {
            eprintln!("import: [{:.2}] {}", crate::trace_clock(), format!($($arg)*));
        }
    };
}

impl<K: ImportKernel> Importer<'_, K> {
    /// Fills the components of other documents from `sources` and puts the
    /// occurrences inside them where the design's captured positions leave
    /// them. Components of documents not in `sources` stay empty.
    pub(crate) fn fill_references(&mut self) {
        let Some(sources) = self.sources else {
            return;
        };
        if self.report.components.inserted.is_empty() {
            return;
        }
        // Copying and moving linked components can each recompute a large
        // assembly. Report the features reached so the watchdog can still
        // distinguish a slow recompute from a stuck kernel call.
        let previous = self.doc.monitor().cloned();
        if let Some(progress) = &self.options.progress {
            self.doc
                .set_monitor(Some(progress.recompute_monitor(previous.clone())));
        }
        // The copies' features evaluated on the import's free threads
        // (mitcad#5920): what a copy cannot take of its document's results
        // (mitcad#6081, `Document::fill_component_copy`) is evaluated
        // again, and the features of the copies' components, independent
        // of each other, run side by side on the recompute's workers
        // (mitcad#842), the results, names and the cache those of one
        // thread. The threads come from the import's budget, which the
        // work beside the import shares, and only while the process has
        // memory to spare (`Progress::helper`); given back after the fills.
        let workers = self.doc.recompute_workers();
        let (helpers, threads) = self.fill_threads();
        if threads > workers {
            self.doc.set_recompute_workers(threads);
        }
        trace!(
            "the copies' features evaluated on up to {} threads",
            self.doc.recompute_workers()
        );
        self.fill_references_from(sources);
        self.doc.set_recompute_workers(workers);
        drop(helpers);
        self.doc.set_monitor(previous);
    }

    /// The threads the fills' recomputes may evaluate on (mitcad#5920):
    /// with the import's progress, its own and the helpers its budget
    /// gives now (held until the fills end); without it, the import's
    /// `threads`.
    fn fill_threads(&self) -> (Vec<crate::Helper>, usize) {
        let threads = self.options.threads.max(1);
        match &self.options.progress {
            Some(progress) => {
                let helpers: Vec<crate::Helper> = std::iter::from_fn(|| progress.helper())
                    .take(threads - 1)
                    .collect();
                let count = helpers.len() + 1;
                (helpers, count)
            }
            None => (Vec::new(), threads),
        }
    }

    fn fill_references_from(&mut self, sources: &HashMap<String, Referenced<'_, K>>) {
        // Occurrences the captured positions arrange differently inside
        // get components of their own, each filled with its own copy.
        trace!("filling the components of other documents");
        let variants = split_variants(self.doc, &mut self.report, sources);
        for (of, made) in &variants {
            self.components.add_inserted_copy(*of, *made);
        }
        trace!("components of other documents split by their variants");
        let mut linker = Linker::default();
        // Each such component is filled from the first one's copy, and the
        // copies made inside copies copy only what must differ: what
        // nothing makes differ stays shared, its features evaluated once
        // (mitcad#4905).
        linker.share_below(Named::of_items(self.dump.timeline_items()), &variants);
        // Where the file has the design's own occurrences above the
        // positions inside after each item of the timeline, where it
        // records them, and where its joints are (mitcad#4025): the
        // positions inside are read relative to them at their captured
        // position's point, and come in there while the file leaves them
        // where they are and no joint comes. Read before the fills, whose
        // copies share the components the positions place alike on every
        // path, read so too (mitcad#5174).
        if !self.report.components.positions_inside.is_empty() {
            let outer = self.outer_steps();
            linker.set_outer(outer);
            trace!("the placements above the positions inside read");
        }
        let mut documents: Vec<String> = Vec::new();
        for i in &self.report.components.inserted {
            if !documents.contains(&i.document) {
                documents.push(i.document.clone());
            }
        }
        for document in documents {
            if self.abandoned() {
                return;
            }
            if let Some(source) = sources.get(&document) {
                linker.fill(self.doc, &mut self.report, &document, source);
                // Its results are the copies' now; where they took none of
                // them they would be held twice while memory is tight
                // (mitcad#6081). A later copy evaluates its features again.
                if self
                    .options
                    .progress
                    .as_ref()
                    .is_some_and(|p| p.memory_share() >= crate::memory_guard::MEMORY_TIGHT)
                {
                    source.document.release_results_for_copies();
                }
                trace!("components of {document} filled");
            }
        }
        if self.abandoned() {
            return;
        }
        if self.report.components.filled.is_empty() {
            // (The positions inside are left out at the end, with why.)
            self.linker = Some(linker);
            return;
        }
        // Components placed several times inside a copy, whose occurrences
        // the design arranges differently, get a copy each.
        let began = Began::now();
        let separated = linker.separate(self.doc, &mut self.report);
        trace!("{separated} components inside copies made unique");
        if separated > 0 && crate::tracing() {
            let e = evaluated(self.doc, &began);
            trace!(
                "the last component inside a copy made unique: {} features evaluated, {:.2} s of evaluation{}; the longest of 0.5 s or more: [{}]",
                e.count, e.seconds, e.wall, e.longest
            );
        }
        if self.abandoned() {
            return;
        }
        self.components.set_filled(&self.report.components.filled);
        // The occurrences inside start where the design's captured
        // positions leave them.
        let last = linker.plan(self.doc, &self.report);
        trace!(
            "the positions inside planned: {} occurrences to place",
            last.len()
        );
        // (Every placement the positions gave them, for the items between.)
        for (index, occurrence, local) in linker.trail() {
            let stored = self
                .doc
                .assembly()
                .occurrence(occurrence)
                .map_or(mitcad_model::Transform::IDENTITY, |o| o.transform);
            self.captures.add_inside(occurrence, stored, index, local);
        }
        if self.abandoned() {
            return;
        }
        // All in one step (mitcad#4857): one at a time, each move checked
        // and recomputed the whole design with every filled component, some
        // 300 times for a design with ten documents.
        let moves: Vec<_> = last.iter().map(|(_, o, local)| (*o, *local)).collect();
        let recomputes = self.doc.recompute_count();
        let began = Began::now();
        let refused = self.doc.set_occurrence_transforms(&moves);
        if crate::tracing() {
            let e = evaluated(self.doc, &began);
            trace!(
                "the occurrences inside placed: {} features evaluated, {:.2} s of evaluation{}; the longest of 0.5 s or more: [{}]",
                e.count, e.seconds, e.wall, e.longest
            );
            // (More than one: the step was refused as a whole and each was
            // placed in a step of its own, mitcad#5920.)
            trace!(
                "the occurrences inside placed in {} recomputes of the design",
                self.doc.recompute_count() - recomputes
            );
        }
        self.tick();
        for (occurrence, e) in refused {
            let name = self.doc.assembly().occurrence_name(occurrence);
            self.report
                .warnings
                .push(format!("{name}: its captured position: {e}"));
        }
        trace!("the occurrences inside placed");
        // (The grounded ones the paths through the copies place otherwise
        // stay where their documents have them through the timeline, so
        // that the copied documents' joints on them hold; they move after
        // it, mitcad#2731.)
        if self.abandoned() {
            return;
        }
        // The documents' own scopes (the GUIDs that name entities in them).
        let mut scopes: Vec<(String, Vec<mitcad_model::ComponentUid>)> = Vec::new();
        for i in &self.report.components.inserted {
            if !self.report.components.filled.contains(&i.component) {
                continue;
            }
            let name = i
                .document_guid
                .as_deref()
                .map_or_else(|| i.document.clone(), str::to_lowercase);
            match scopes.iter_mut().find(|(n, _)| *n == name) {
                Some((_, components)) => components.push(i.component),
                None => scopes.push((name, vec![i.component])),
            }
        }
        self.doc.set_import_scopes(scopes.clone());
        self.find_contexts(&scopes, &mut linker);
        trace!("the contexts of the filled components found");
        // How often the documents' features are evaluated now that every
        // copy is made, and why the copies that do not share them copy
        // them (mitcad#4979).
        linker.trace_evaluations(self.doc, &self.report);
        if self.abandoned() {
            return;
        }
        if crate::tracing() {
            let a = self.doc.assembly();
            for o in &a.occurrences {
                if self.abandoned() {
                    return;
                }
                self.tick();
                let mut chain = vec![o.uid];
                let mut at = o.parent;
                while !at.is_root() {
                    let Some(up) = a.occurrences_of(at).next() else {
                        break;
                    };
                    chain.push(up.uid);
                    at = up.parent;
                }
                chain.reverse();
                let t = self.doc.path_transform(&chain);
                eprintln!(
                    "import: occurrence {} is at {:?} {:?}",
                    a.occurrence_name(o.uid),
                    t.translation.map(|v| (v * 1000.0).round() / 1000.0),
                    t.linear.map(|r| r.map(|v| (v * 1000.0).round() / 1000.0)),
                );
            }
        }
        self.linker = Some(linker);
    }

    /// Where the file has the design's own occurrences on the paths of the
    /// positions inside after each item of the timeline, and where its
    /// joints are ([`Linker::set_outer`]).
    fn outer_steps(&self) -> crate::references::Outer {
        let items = self.dump.timeline_items();
        let indices: Vec<i64> = items.iter().filter_map(|i| i.index).collect();
        let mut outer = crate::references::Outer {
            joints: items
                .iter()
                .filter(|i| i.object_type() == Some("Joint"))
                .filter_map(|i| i.index)
                .collect(),
            ..Default::default()
        };
        let a = self.doc.assembly();
        for p in &self.report.components.positions_inside {
            if p.index == crate::references::INSIDE_PLACEMENTS_INDEX {
                continue;
            }
            for o in &p.outer {
                if outer.placements.contains_key(o) {
                    continue;
                }
                let steps = indices
                    .iter()
                    .filter_map(|&i| Some((i, self.captures.placement_after(a, *o, i)?)))
                    .collect();
                outer.placements.insert(*o, steps);
            }
        }
        outer
    }

    /// The positions inside the filled components of the design's captured
    /// position at timeline index `index` (named `name`), placed where the
    /// replay is ([`Linker::place_at`], mitcad#4025).
    pub fn place_inside_at(&mut self, index: i64, name: Option<&str>) {
        self.in_one_step(|importer| {
            if let Some(linker) = importer.linker.as_mut() {
                linker.place_at(importer.doc, index, name);
            }
        });
    }

    /// The captured positions inside the filled components come in as
    /// features (those [`Importer::place_inside_at`] did not place at their
    /// point of the timeline); the document's body view is the whole one
    /// again.
    pub(crate) fn finish_references(&mut self) {
        if let Some(linker) = self.linker.take() {
            self.report.components.link = linker.finish(self.doc, &mut self.report);
        }
        self.doc.set_import_scopes(Vec::new());
        self.doc.set_import_focus(HashMap::new());
        // Its occurrences by their object ids, with those of the documents
        // filled in, for a design that inserts this one (mitcad#2528).
        self.report.components.object_guids = std::sync::Arc::new(crate::references::object_guids(
            self.doc,
            &self.report.components,
            self.sources,
        ));
    }
}

/// The evaluations of the last recompute named in its trace line, the
/// longest first: at most this many.
const LONGEST_SHOWN: usize = 5;

/// Evaluations shorter than this (seconds) are left out of the longest.
const LONGEST_FROM: f64 = 0.5;

/// When a step that evaluates features began, on the import's clock
/// ([`crate::now`]) and on the wall clock: a recompute keeps each
/// feature's time on the wall clock, which runs on while the threads wait
/// for processors that other work holds, so the trace said that load as
/// the copies' work (W-782: a copy of 47 features passed the 10 s that a
/// check gives it on a machine whose processors were booked twice).
pub(crate) struct Began {
    clock: std::time::Instant,
    wall: std::time::Instant,
}

impl Began {
    pub(crate) fn now() -> Self {
        Began {
            clock: crate::now(),
            wall: std::time::Instant::now(),
        }
    }

    /// The part of the wall clock's time since then that the import's
    /// clock moved: 1 on an idle machine.
    fn share(&self) -> f64 {
        let wall = self.wall.elapsed().as_secs_f64();
        if wall <= 0.0 {
            return 1.0;
        }
        (crate::since(self.clock).as_secs_f64() / wall).clamp(0.0, 1.0)
    }
}

/// What the last recompute of a document evaluated, for a trace line
/// (`MITCAD_IMPORT_TRACE`, mitcad#5920: a fill of the reported design took
/// 89 s of its import and the trace said nothing between its start and its
/// end). (The callers write the line's words, inside their trace macros.)
pub(crate) struct Evaluated {
    /// The features evaluated.
    pub(crate) count: usize,
    /// Their evaluations' time in all (on several threads, their sum), on
    /// the import's clock.
    pub(crate) seconds: f64,
    /// The wall clock's time of them in brackets, to stand behind that,
    /// where the load made it notably longer; else empty.
    pub(crate) wall: String,
    /// The longest of them (at most [`LONGEST_SHOWN`] of [`LONGEST_FROM`]
    /// or more), each with its type, component and seconds; empty: none.
    pub(crate) longest: String,
}

/// What the last recompute of `doc`, in a step that `began` then,
/// evaluated ([`Evaluated`]).
pub(crate) fn evaluated<K: mitcad_model::Kernel>(
    doc: &mitcad_model::Document<K>,
    began: &Began,
) -> Evaluated {
    let stats = doc.stats();
    let share = began.share();
    let on_wall: f64 = stats
        .times
        .iter()
        .map(std::time::Duration::as_secs_f64)
        .sum();
    let total = on_wall * share;
    let mut longest: Vec<(f64, mitcad_model::FeatureUid)> = stats
        .evaluated
        .iter()
        .zip(&stats.times)
        .map(|(uid, time)| (time.as_secs_f64() * share, *uid))
        .filter(|(seconds, _)| *seconds >= LONGEST_FROM)
        .collect();
    longest.sort_by(|a, b| b.0.total_cmp(&a.0));
    longest.truncate(LONGEST_SHOWN);
    let a = doc.assembly();
    let named: Vec<String> = longest
        .iter()
        .map(|(seconds, uid)| match doc.feature(*uid) {
            Some(f) => format!(
                "{} ({}) in {} {seconds:.2} s",
                f.name,
                f.def.type_name(),
                a.name(f.component)
            ),
            None => format!("{uid} {seconds:.2} s"),
        })
        .collect();
    Evaluated {
        count: stats.evaluated.len(),
        seconds: total,
        wall: if on_wall > total * 1.1 + 0.05 {
            format!(" ({on_wall:.2} s of the wall clock)")
        } else {
            String::new()
        },
        longest: named.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::Began;

    #[test]
    fn a_fill_s_evaluation_is_told_on_the_import_s_clock() {
        // (W-782) A process that gets half of the processors it wants: half
        // of the wall clock's seconds are its work.
        mitcad_model::monitor::pace_for_tests(Some(0.5));
        let began = Began::now();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let share = began.share();
        mitcad_model::monitor::pace_for_tests(None);
        assert!((share - 0.5).abs() < 0.05, "{share}");
    }
}
