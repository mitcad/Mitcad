// SPDX-License-Identifier: MIT
//! Discard History with Flatten: where the features that stay found the parts
//! inside, against where these are afterwards (mitcad#7792, mitcad#7795).
//!
//! A linked, library, BUILD or sheet metal component stays placed, directly in
//! the flattened one, where it is at the timeline marker. The moves of it that
//! the flattened component and the sub-assemblies in it had go, so that a
//! feature that stood before such a move finds the part at its later place.
//!
//! - Only those moves go. A part inside the one that stays is moved by the
//!   features of that one, which stay too: it is found where it was.
//! - A feature of a part that stays goes along with it, and what it uses lies
//!   the same for it when that was moved by as much.
//! - Where a feature found a part is told by the placements its evaluation
//!   read (`Output::placement_read`). It reads none that does not matter to it.
//! - A joint keeps no such reads: it has to hold at the marker where a part
//!   was placed after it.
//! - A cut with a scope finds its bodies by their components. One that cuts a
//!   part, or names it, has to lie on it as it did; a part that an automatic
//!   one did not cut and that was moved since is left out by name
//!   (`cut_scopes.rs`).

use super::outside::{Outside, without_scope};
use crate::assembly::inverse;
use crate::document::kept_placements::KeptPlacement;
use crate::document::save_component::subtree;
use crate::features::extrude_scope::{ComponentTarget, CutScope, TargetScope};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// What a path from the design's root ends in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// Outside the component or in itself, or there is no Flatten: nothing
    /// that places it goes.
    Untouched,
    /// A placement that Flatten takes in.
    Taken,
    /// A placement that stays, or one inside it: its place in
    /// [`Outside::staying`].
    Stays(usize),
}

impl<K: Kernel> Outside<'_, K> {
    /// What a path from the root of the design ends in.
    pub fn end_of(&self, path: &[OccurrenceUid]) -> End {
        if !self.flatten {
            return End::Untouched;
        }
        let below = &path[self.above(path).len()..];
        if below.is_empty() {
            return End::Untouched;
        }
        self.staying_at(below).map_or(End::Taken, End::Stays)
    }

    /// The part of a path from the design's root down to the component; all of
    /// one that does not go through it.
    pub fn above<'p>(&self, path: &'p [OccurrenceUid]) -> &'p [OccurrenceUid] {
        if self.component.is_root() {
            return &[];
        }
        let assembly = self.doc.assembly();
        let places = |o: &OccurrenceUid| {
            assembly
                .occurrence(*o)
                .is_some_and(|o| o.component == self.component)
        };
        path.iter().position(places).map_or(path, |at| &path[..=at])
    }

    /// The placement that stays at the path `below` the component, or above it
    /// on that path: its place in [`Outside::staying`].
    pub fn staying_at(&self, below: &[OccurrenceUid]) -> Option<usize> {
        self.staying
            .iter()
            .position(|one| below.starts_with(&one.below))
    }

    /// Where the feature `f` found a placement, in the component's coordinates.
    /// None: it read no part of it, so its place is no matter.
    fn found(&self, f: FeatureUid, below: &[OccurrenceUid]) -> Option<Transform> {
        let output = self.doc.feature_result(f)?.output.as_ref()?;
        let mut read_any = false;
        let found = below.iter().fold(Transform::IDENTITY, |above, o| {
            let read = output.placement_read(*o);
            read_any |= read.is_some();
            let placed = read.or_else(|| self.doc.placement(*o));
            above.after(&placed.unwrap_or(Transform::IDENTITY))
        });
        read_any.then_some(found)
    }

    /// The placement that stays with the component of a feature in it, as the
    /// feature was seen there, and how far that was moved since. None: the
    /// feature is in none, or its place was no matter to it.
    pub fn seat(&self, entry: &FeatureEntry) -> Option<(&KeptPlacement, Transform)> {
        if entry.component == self.component
            || !self.inside.contains(&entry.component)
            || crate::joints::applies(&entry.def)
        {
            return None;
        }
        let assembly = self.doc.assembly();
        self.staying.iter().find_map(|one| {
            let found = self.found(entry.uid, &one.below)?;
            let part = assembly.occurrence(*one.below.last()?)?.component;
            subtree(assembly, part)
                .contains(&entry.component)
                .then(|| (one, one.transform.after(&inverse(&found))))
        })
    }

    /// Whether the feature names something that is in no part inside: of the
    /// flattened component itself, or outside it. (A sheet metal rule has no
    /// place, and what made a part inside is about that part.)
    pub fn names_beyond(&self, entry: &FeatureEntry) -> bool {
        let assembly = self.doc.assembly();
        let part = |c: ComponentUid| c != self.component && self.inside.contains(&c);
        let features = without_scope(&entry.def).info().references().features;
        features.into_iter().any(|f| {
            self.doc.feature(f).is_some_and(|named| {
                !part(named.component)
                    && !matches!(named.def, FeatureDef::SheetRules(_))
                    && !assembly.all_created_by(f).any(part)
            })
        })
    }

    /// Whether the feature `f` finds a placement afterwards, where it is `now`,
    /// as it did: `carried` is how far the feature's own part was moved since
    /// ([`Self::seat`]).
    pub fn same_place(
        &self,
        f: FeatureUid,
        carried: &Transform,
        below: &[OccurrenceUid],
        now: &Transform,
    ) -> bool {
        let found = self.found(f, below).unwrap_or(*now);
        inverse(now).after(&carried.after(&found)).is_identity()
    }

    /// [`Self::same_place`], and for a joint whether it holds or nothing after
    /// it may have placed the part.
    pub fn finds(
        &self,
        entry: &FeatureEntry,
        carried: &Transform,
        below: &[OccurrenceUid],
        now: &Transform,
    ) -> bool {
        if !crate::joints::applies(&entry.def) {
            return self.same_place(entry.uid, carried, below, now);
        }
        let result = &self.doc.result;
        let mut relations = result.joints.active.iter().filter(|j| j.uid == entry.uid);
        let holds = relations.all(|joint| {
            crate::joints::relation_holds(joint, &result.placements, &result.joints.flexed)
        });
        holds || !self.placed_after(entry.uid, below)
    }

    /// Whether a feature after `f` may have placed one of the occurrences.
    fn placed_after(&self, f: FeatureUid, occurrences: &[OccurrenceUid]) -> bool {
        let state = &self.doc.state;
        let assembly = self.doc.assembly();
        let after = state.position(f).map_or(0, |at| at + 1);
        // Each with the component it is placed in, and whether a rigid group
        // there may carry it along with another one.
        let placed: Vec<(OccurrenceUid, ComponentUid, bool)> = occurrences
            .iter()
            .filter_map(|o| {
                let parent = assembly.occurrence(*o)?.parent;
                let grouped = state.features.iter().any(|entry| {
                    entry.component == parent && matches!(entry.def, FeatureDef::RigidGroup(_))
                });
                Some((*o, parent, grouped))
            })
            .collect();
        self.doc.result.results.iter().skip(after).any(|result| {
            let (Some(entry), Some(output)) = (state.entry(result.uid), &result.output) else {
                return false;
            };
            // (Where joints put the occurrences of their component is not in
            // their output, nor what a group carries in that of a move.)
            let joins = crate::joints::applies(&entry.def);
            placed.iter().any(|(o, parent, grouped)| {
                output.moves(*o)
                    || (*parent == entry.component
                        && (joins || (*grouped && !output.placements.is_empty())))
            })
        })
    }

    /// How far what a cut names by the path was moved since the cut. None: not
    /// known, as the cut kept no place and a later feature may have moved it.
    pub fn moved_since(&self, cut: FeatureUid, path: &[OccurrenceUid]) -> Option<Transform> {
        let End::Stays(at) = self.end_of(path) else {
            return Some(Transform::IDENTITY);
        };
        let one = &self.staying[at];
        match self.found(cut, &one.below) {
            Some(found) => Some(one.transform.after(&inverse(&found))),
            None => (!self.placed_after(cut, &one.below)).then_some(Transform::IDENTITY),
        }
    }

    /// Whether a cut lies afterwards on the component at `target` as it did.
    pub fn cut_lies_the_same(
        &self,
        cut: FeatureUid,
        scope: &CutScope,
        target: &ComponentTarget,
    ) -> bool {
        let moved = [&scope.context.occurrence, &target.occurrence]
            .map(|path| self.moved_since(cut, &path.0));
        let same = matches!(&moved, [Some(cut), Some(part)]
            if inverse(cut).after(part).is_identity());
        // (A machined occurrence keeps where the cut lies on it.)
        same || (scope.frame_of(target).is_some() && scope.machines(self.doc.assembly(), target))
    }

    /// The part that stays and was moved, itself or against the cut, after the
    /// cut `entry` that cuts it or names it.
    pub fn cut_elsewhere(&self, entry: &FeatureEntry) -> Option<&[OccurrenceUid]> {
        if self.staying.is_empty() {
            return None;
        }
        let scope = entry.def.active_cut_scope()?;
        let result = self.doc.feature_result(entry.uid)?;
        let report = result.output.as_ref()?.cut_targets.as_ref()?;
        if !result.status.is_ok() {
            return None;
        }
        let included: &[ComponentTarget] = match &scope.targets {
            TargetScope::Explicit { included, .. } => included,
            TargetScope::Automatic { .. } => &[],
        };
        report.rows.iter().find_map(|row| {
            let target = ComponentTarget {
                component: row.component,
                occurrence: row.occurrence.clone(),
            };
            let cuts = row.bodies.iter().any(|body| body.checked) || included.contains(&target);
            let end = self.end_of(&target.occurrence.0);
            // (Its own component it cuts in that one's coordinates, and what
            // Flatten takes in is planned in `cut_scopes.rs`.)
            if !cuts
                || target.component == scope.context.component
                || end == End::Taken
                || self.cut_lies_the_same(entry.uid, scope, &target)
            {
                return None;
            }
            let ends = [end, self.end_of(&scope.context.occurrence.0)];
            ends.into_iter().find_map(|end| match end {
                End::Stays(at) => Some(self.staying[at].below.as_slice()),
                _ => None,
            })
        })
    }
}
