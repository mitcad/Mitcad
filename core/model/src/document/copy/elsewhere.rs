// SPDX-License-Identifier: MIT
//! What the component left behind by Make Unique sees through its other
//! placements (mitcad#6502). A feature inside an assembly that refers to
//! another part of it (a sketch of one part on another's face) keeps where
//! both were seen when it was picked: two paths from the root that lead
//! through one placement of the assembly. When that placement gets a copy
//! of its own, the paths would lead into the copy, so they lead through
//! another placement of the assembly from then on, where the same parts
//! stand to each other in the same way. That holds for
//!
//! - the links to geometry of other components ([`FeatureDef::links`]),
//!   those a feature only remembers too;
//! - a move's picked points and axes, a cut scope's places and a Pocket
//!   Insert's, which are paths from the root as well;
//! - the patterns and mirrors of components
//!   ([`DocState::keep_patterns_placed`], mitcad#6459).
//!
//! The components the copy shares with the original
//! ([`crate::Document::make_unique_sharing`]) are placed by both. Their
//! features see through another placement of the original as well, or
//! through the copy when the original is placed nowhere else. The features
//! of an original placed nowhere else stay as they are: nothing shows them.
//!
//! A link picked in one placement for a feature seen in another shows the
//! geometry where the occurrence made unique has it, so it follows the
//! copy as the links of features outside do ([`Reach::crosses`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::DocState;
use super::patterns::is_placed_pattern;
use super::unique::Reach;
use crate::assembly::Assembly;
use crate::document::ComponentCopy;
use crate::features::{FeatureDef, OccurrencePath};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::links::first_path;

/// The other placements of what the occurrences of a [`Reach`] placed.
pub(super) struct Elsewhere<'a> {
    /// The design before Make Unique.
    pub(super) source: &'a Assembly,
    reach: &'a Reach,
    copy: &'a ComponentCopy,
    /// The copied components those occurrences placed, each with the first
    /// path to it now; None: it is placed nowhere.
    places: BTreeMap<ComponentUid, Option<Vec<OccurrenceUid>>>,
    /// The components inside that the copy shares.
    shared: &'a BTreeSet<ComponentUid>,
}

impl<'a> Elsewhere<'a> {
    /// `now` is the design with every occurrence that places a copy doing
    /// so, `components` the copied components with their copies.
    pub(super) fn new(
        source: &'a Assembly,
        now: &Assembly,
        reach: &'a Reach,
        copy: &'a ComponentCopy,
        components: &BTreeMap<ComponentUid, ComponentUid>,
        shared: &'a BTreeSet<ComponentUid>,
    ) -> Self {
        let mut places = BTreeMap::new();
        for occurrence in &reach.through {
            if let Some(placed) = source.occurrence(*occurrence)
                && components.contains_key(&placed.component)
            {
                places
                    .entry(placed.component)
                    .or_insert_with(|| first_path(now, placed.component, None).ok());
            }
        }
        Self {
            source,
            reach,
            copy,
            places,
            shared,
        }
    }

    /// Whether features of the component can see through the occurrence
    /// from inside.
    pub(super) fn concerns(&self, component: ComponentUid) -> bool {
        self.reach.inside.contains(&component)
    }

    /// The path through another placement, for a feature of `component`;
    /// None when it does not lead through the occurrence made unique, or
    /// there is no other placement.
    pub(super) fn moved(
        &self,
        path: &OccurrencePath,
        component: ComponentUid,
    ) -> Option<OccurrencePath> {
        let at = path.0.iter().position(|o| self.reach.through.contains(o))?;
        let (above, below) = path.0.split_at(at + 1);
        let placed = self.source.occurrence(path.0[at])?.component;
        match self.places.get(&placed)? {
            Some(place) => Some(OccurrencePath(place.iter().chain(below).copied().collect())),
            None if self.shared.contains(&component) => {
                let copied =
                    |o: &OccurrenceUid| self.copy.occurrences.get(o).copied().unwrap_or(*o);
                Some(OccurrencePath(
                    above
                        .iter()
                        .copied()
                        .chain(below.iter().map(copied))
                        .collect(),
                ))
            }
            None => None,
        }
    }

    /// The definition of a feature of `component` with what it sees
    /// through the occurrence made unique seen elsewhere.
    fn seen(&self, def: &FeatureDef, component: ComponentUid) -> FeatureDef {
        let moved = |path: &mut OccurrencePath| {
            if let Some(elsewhere) = self.moved(path, component) {
                *path = elsewhere;
            }
        };
        let mut def = def.clone();
        for link in def.links_mut() {
            // (One that crosses from another placement follows the copy.)
            if !self.reach.link_crosses(self.source, link.link, component) {
                moved(&mut link.link.source);
            }
            moved(&mut link.link.target);
        }
        if let FeatureDef::MoveOccurrence(m) = &mut def
            && let Some(path) = &mut m.parent_occurrence
        {
            moved(path);
        }
        if let Some(spec) = def.move_spec_mut()
            && !self.reach.move_crosses(self.source, spec, component)
        {
            for (_, path) in spec.placed_references_mut() {
                if let Some(path) = path {
                    moved(path);
                }
            }
        }
        if let Some(Some(scope)) = def.cut_scope_mut() {
            for place in scope.places_mut() {
                moved(place.occurrence);
            }
            for frame in &mut scope.frames {
                moved(&mut frame.occurrence);
            }
        }
        if let FeatureDef::PocketInsert(pocket) = &mut def {
            for path in pocket.paths_mut() {
                moved(path);
            }
        }
        def
    }
}

impl DocState {
    /// After Make Unique gave an occurrence a component of its own: the
    /// features of the component it placed before, and of those placed in
    /// it, see what they saw through it through another placement (the
    /// module documentation).
    pub(super) fn keep_links_placed(&mut self, elsewhere: &Elsewhere<'_>) {
        for feature in &mut self.features {
            if !elsewhere.concerns(feature.component)
                || is_placed_pattern(&feature.def)
                || !elsewhere.reach.is_seen_by(&feature.def)
            {
                continue;
            }
            let def = elsewhere.seen(&feature.def, feature.component);
            if def != feature.def {
                Arc::make_mut(feature).def = def;
            }
        }
    }
}
