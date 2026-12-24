// SPDX-License-Identifier: MIT
//! The results a copy of another design takes from it (mitcad#6081): what
//! the copied design keeps for its copies, and the edit that makes one with
//! those results at hand (`recompute/copied.rs` has the rule by which a
//! result is taken). A copy of a component within the design takes the
//! design's own (mitcad#5920).

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock, PoisonError};

use super::shared_copies::cancelling_placements;
use super::{ComponentCopy, CopiedResults, DocState, Document, ModelError};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::{Copied, CopyMaps, CopySources, Recomputed, WithinDesign};

impl<K: Kernel> Document<K> {
    /// Keeps only what copies of this design read and drops the rest of its
    /// evaluated geometry (mitcad#5976): the cached results of definitions
    /// it no longer has, the preview and the results held for a rolled-back
    /// sketch edit go; the definition, the assembly, the light bulbs and the
    /// placements of its last recompute stay ([`Document::assembly`],
    /// [`Document::placement`], [`Document::feature_shown`]). For a design
    /// imported only to be copied into another
    /// ([`Document::fill_component_copy`]): the `.f3d` import of an assembly
    /// kept every document it refers to with everything its import tried.
    ///
    /// With `results`, the results of its features stay for the copies to
    /// take (mitcad#6081): the copies' shapes are the same B-reps, so they
    /// take little memory beside a copy that takes them. Without, they go
    /// too, and the copies evaluate every feature again
    /// ([`Document::release_results_for_copies`] drops them later). The
    /// design has no bodies until it is recomputed again. Returns the
    /// results dropped and their bytes, estimated (those the cache held).
    pub fn keep_for_copies(&mut self, results: bool) -> (u64, u64) {
        let kept = if results {
            self.results_for_copies()
        } else {
            CopySources::new()
        };
        let placements = std::mem::take(&mut self.result.placements);
        self.result = Recomputed {
            placements,
            ..Recomputed::default()
        };
        self.preview = None;
        self.held_results = None;
        self.held_placements = None;
        // (Drops what nothing else holds: not the results kept, whose
        // entries go with the rest of the cache next.)
        let dropped = self.cache.clear();
        self.cache = self.cache.emptied();
        *self
            .copy_sources
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner) = kept;
        dropped
    }

    /// How many results the design keeps for its copies
    /// ([`Document::keep_for_copies`]).
    pub fn kept_for_copies(&self) -> usize {
        self.copy_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Drops the results kept for the copies: later copies evaluate every
    /// feature again. For an importer short of memory.
    pub fn release_results_for_copies(&self) {
        self.copy_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The results of this design's features that a copy can take: those
    /// kept for the copies, else the last recompute's.
    pub(super) fn results_for_copies(&self) -> CopySources<K::Shape> {
        let kept = self
            .copy_sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !kept.is_empty() {
            return kept.clone();
        }
        self.last_results()
    }

    /// The results of the last recompute, for a copy within the design.
    pub(super) fn last_results(&self) -> CopySources<K::Shape> {
        self.result
            .results
            .iter()
            .filter_map(|r| Some((r.uid, Arc::clone(r.output.as_ref()?))))
            .collect()
    }

    /// [`Document::apply`] of an edit that copies a design whose results are
    /// `results`: its recompute takes them where they stand for the copy's.
    /// The edit gives what it copied to the second argument
    /// ([`DocState::note_copied`], [`DocState::note_copied_within`]);
    /// without results, none is taken.
    pub(super) fn apply_taking<T>(
        &mut self,
        results: CopySources<K::Shape>,
        edit: impl FnOnce(
            &mut DocState,
            &OnceLock<CopyMaps>,
        ) -> Result<(String, (T, ComponentCopy)), ModelError>,
    ) -> Result<(T, ComponentCopy), ModelError> {
        let maps = Arc::new(OnceLock::new());
        self.cache.copied = (!results.is_empty()).then(|| Copied::new(results, Arc::clone(&maps)));
        let applied = self.apply(|state| edit(state, &maps));
        let copied = self.cache.copied.take();
        let (value, mut copy) = applied?;
        if let Some(copied) = copied {
            copy.results = CopiedResults {
                taken: copied.taken.len(),
                apart: copied.apart.into_values().collect(),
            };
        }
        Ok((value, copy))
    }
}

impl DocState {
    /// Notes what `copy`, a copy of `source`'s root component into `into`,
    /// made of the source, for the results it takes; and what the copied
    /// features remember of the pieces they split bodies into
    /// (mitcad#408), without which a copy could give a split's pieces other
    /// ids than the source's later features name.
    pub(super) fn note_copied(
        &mut self,
        source: &DocState,
        into: ComponentUid,
        copy: &ComponentCopy,
        maps: &OnceLock<CopyMaps>,
    ) {
        self.note_made(source, ComponentUid::ROOT, into, copy, None, maps);
    }

    /// [`DocState::note_copied`] for a copy into `into` of the component
    /// `source_path` leads to in this same design as `source` has it, that
    /// shares the components of `shared` (mitcad#5920). Where a path leads
    /// nowhere nothing is noted, and the copy evaluates its features.
    pub(super) fn note_copied_within(
        &mut self,
        source: &DocState,
        source_path: &[OccurrenceUid],
        into: ComponentUid,
        shared: &BTreeSet<ComponentUid>,
        copy: &ComponentCopy,
        maps: &OnceLock<CopyMaps>,
    ) {
        let a = &source.assembly;
        let (Ok(from), Ok(above)) = (
            crate::joints::path_component(a, ComponentUid::ROOT, source_path),
            crate::links::first_path(&self.assembly, into, None),
        ) else {
            return;
        };
        // The shared components with everything placed in them, as
        // `copy_component_sharing` leaves them uncopied.
        let mut components = BTreeSet::new();
        let mut todo: Vec<ComponentUid> = shared.iter().copied().filter(|c| *c != from).collect();
        while let Some(c) = todo.pop() {
            if components.insert(c) {
                todo.extend(a.children(c).map(|o| o.component));
            }
        }
        let cancelling = copy
            .features
            .keys()
            .filter_map(|uid| {
                let f = source.entry(*uid)?;
                let mut above = cancelling_placements(a, &f.def, f.component);
                above.retain(|o| source_path.contains(o));
                (!above.is_empty()).then_some((*uid, above))
            })
            .collect();
        let within = WithinDesign {
            features: source
                .features
                .iter()
                .filter(|f| components.contains(&f.component))
                .map(|f| f.uid)
                .collect(),
            occurrences: a
                .occurrences
                .iter()
                .filter(|o| components.contains(&o.parent))
                .map(|o| o.uid)
                .collect(),
            components,
            cancelling,
            above,
        };
        self.note_made(source, from, into, copy, Some(within), maps);
    }

    /// Gives `maps` what a copy of `from` of `source` into `into` made.
    fn note_made(
        &mut self,
        source: &DocState,
        from: ComponentUid,
        into: ComponentUid,
        copy: &ComponentCopy,
        within: Option<WithinDesign>,
        maps: &OnceLock<CopyMaps>,
    ) {
        let mut made = CopyMaps {
            features: copy.features.iter().map(|(a, b)| (*a, *b)).collect(),
            parameters: copy.parameters.clone(),
            occurrences: copy.occurrences.clone(),
            within,
            ..CopyMaps::default()
        };
        made.components.insert(from, into);
        for (of, to) in &copy.occurrences {
            if let (Some(of), Some(to)) = (
                source.assembly.occurrence(*of),
                self.assembly.occurrence(*to),
            ) {
                made.components.insert(of.component, to.component);
            }
        }
        for (feature, groups) in &source.split_pieces {
            if let Some(copied) = made.features.get(feature)
                && let Some(groups) = made.pieces(groups)
            {
                self.split_pieces.insert(*copied, Arc::new(groups));
            }
        }
        // (Set once: the edit runs once.)
        let _ = maps.set(made);
    }
}
