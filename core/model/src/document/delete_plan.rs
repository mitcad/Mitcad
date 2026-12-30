// SPDX-License-Identifier: MIT
//! What deleting a selection of features takes, before anything changes
//! (mitcad#7409): which of them can go, the features that go with them, and
//! which stay because they, or a feature that would go with them, are in a
//! component this design cannot change: a linked design, a component inside
//! one, or the assembly around a design edited in place. The rule is
//! [`DocState::editable`]'s own ([`DocState::protection`]), which still
//! refuses each `delete_feature`.

use std::collections::{BTreeMap, BTreeSet};

use super::{DocState, Document, ModelError};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

/// Why the features of a component cannot be changed in this design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Protection {
    /// The assembly around the design edited in place (mitcad#2321).
    InPlace,
    /// Linked from the file at `link`.
    Linked { link: String },
    /// A component of the design `owner`, linked with its components from
    /// the file at `link` (mitcad#2209).
    PartOf { owner: ComponentUid, link: String },
}

/// A feature that stays when the selection is deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptFeature {
    pub feature: FeatureUid,
    /// The protected feature that keeps it: itself, or the first in
    /// timeline order of those that would go with it.
    pub blocked_by: FeatureUid,
    /// The component of `blocked_by`.
    pub component: ComponentUid,
    pub protection: Protection,
}

/// What [`Document::delete_plan`] finds; each list in timeline order, each
/// feature once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletePlan {
    /// Those of the selection that can go.
    pub delete: Vec<FeatureUid>,
    /// The features not selected that go with them.
    pub dependents: Vec<FeatureUid>,
    /// Those of the selection that stay.
    pub keep: Vec<KeptFeature>,
}

impl DocState {
    /// Why the component's features cannot be changed here; None when they
    /// can (also for a component that does not exist).
    pub fn protection(&self, component: ComponentUid) -> Option<Protection> {
        let a = &self.assembly;
        let own = a.component(component);
        if own.is_some_and(|c| c.in_place) {
            return Some(Protection::InPlace);
        }
        if let Some(link) = own.and_then(|c| c.link.as_ref()) {
            return Some(Protection::Linked {
                link: link.path.clone(),
            });
        }
        let owner = a.linked_in(component)?;
        let link = a
            .component(owner)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.path.clone())
            .unwrap_or_default();
        Some(Protection::PartOf { owner, link })
    }

    /// The features that go when those of `roots` are deleted with their
    /// dependents, themselves too, and the sheet rules a Panelize takes
    /// along.
    pub(super) fn going_with(&self, roots: &BTreeSet<FeatureUid>) -> BTreeSet<FeatureUid> {
        let mut going: BTreeSet<FeatureUid> = self
            .dependents(roots)
            .into_iter()
            .chain(roots.iter().copied())
            .collect();
        let rules = self.panel_rules_going(&going);
        going.extend(rules);
        going
    }
}

impl<K: Kernel> Document<K> {
    /// What deleting `selected` with the features that use them takes, and
    /// what of it stays because it, or a feature that would have to go with
    /// it, is in a component this design cannot change. Changes nothing.
    pub fn delete_plan(&self, selected: &[FeatureUid]) -> Result<DeletePlan, ModelError> {
        let state = &self.state;
        for uid in selected {
            state.require(*uid)?;
        }
        let roots: BTreeSet<FeatureUid> = selected.iter().copied().collect();
        // Each protected feature of what would go, by its component's rule;
        // the components asked once each.
        let going = state.going_with(&roots);
        let mut rules: BTreeMap<ComponentUid, Option<Protection>> = BTreeMap::new();
        let mut held: Vec<(FeatureUid, ComponentUid, Protection)> = Vec::new();
        for entry in state.features.iter().filter(|f| going.contains(&f.uid)) {
            let rule = rules
                .entry(entry.component)
                .or_insert_with(|| state.protection(entry.component));
            if let Some(protection) = rule {
                held.push((entry.uid, entry.component, protection.clone()));
            }
        }
        let mut plan = DeletePlan::default();
        for entry in state.features.iter().filter(|f| roots.contains(&f.uid)) {
            let own = held.iter().find(|(uid, ..)| *uid == entry.uid);
            // One that is not held itself may need a held one to go with it.
            let blocker = if own.is_some() || held.is_empty() {
                own
            } else {
                let with = state.going_with(&BTreeSet::from([entry.uid]));
                held.iter().find(|(uid, ..)| with.contains(uid))
            };
            match blocker {
                Some((blocked_by, component, protection)) => plan.keep.push(KeptFeature {
                    feature: entry.uid,
                    blocked_by: *blocked_by,
                    component: *component,
                    protection: protection.clone(),
                }),
                None => plan.delete.push(entry.uid),
            }
        }
        // Only what the ones that go take with them.
        plan.dependents = state.dependents(&plan.delete.iter().copied().collect());
        Ok(plan)
    }
}
