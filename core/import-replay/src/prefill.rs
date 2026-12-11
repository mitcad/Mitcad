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

use crate::references::{Linker, Referenced, split_variants};
use crate::{ImportKernel, Importer};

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
        self.fill_references_from(sources);
        self.doc.set_monitor(previous);
    }

    fn fill_references_from(&mut self, sources: &HashMap<String, Referenced<'_, K>>) {
        // Occurrences the captured positions arrange differently inside
        // get components of their own, each filled with its own copy.
        for (of, made) in split_variants(self.doc, &mut self.report, sources) {
            self.components.add_inserted_copy(of, made);
        }
        let mut linker = Linker::default();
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
        // Where the file has the design's own occurrences above the
        // positions inside after each item of the timeline, where it
        // records them, and where its joints are (mitcad#4025): the
        // positions inside are read relative to them at their captured
        // position's point, and come in there while the file leaves them
        // where they are and no joint comes.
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
        linker.set_outer(outer);
        // Components placed several times inside a copy, whose occurrences
        // the design arranges differently, get a copy each.
        linker.separate(self.doc, &mut self.report);
        if self.abandoned() {
            return;
        }
        self.components.set_filled(&self.report.components.filled);
        // The occurrences inside start where the design's captured
        // positions leave them.
        let last = linker.plan(self.doc, &self.report);
        // (Every placement the positions gave them, for the items between.)
        for (index, occurrence, local) in linker.trail() {
            let stored = self
                .doc
                .assembly()
                .occurrence(occurrence)
                .map_or(mitcad_model::Transform::IDENTITY, |o| o.transform);
            self.captures.add_inside(occurrence, stored, index, local);
        }
        for (_, occurrence, local) in last {
            if self.abandoned() {
                return;
            }
            let moved = self.doc.set_occurrence_transform(occurrence, local, false);
            self.tick();
            if let Err(e) = moved {
                let name = self.doc.assembly().occurrence_name(occurrence);
                self.report
                    .warnings
                    .push(format!("{name}: its captured position: {e}"));
            }
        }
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

    /// The positions inside the filled components of the design's captured
    /// position at timeline index `index` (named `name`), placed where the
    /// replay is ([`Linker::place_at`], mitcad#4025).
    pub fn place_inside_at(&mut self, index: i64, name: Option<&str>) {
        if let Some(linker) = self.linker.as_mut() {
            linker.place_at(self.doc, index, name);
        }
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
