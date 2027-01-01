// SPDX-License-Identifier: MIT
//! Insert as a Copy of chosen parts (mitcad#4094; `reference/solid-features.md`, "A copy
//! of chosen parts of a design").
//!
//! `insert_component` with `link: false` and `parts` copies the design with
//! its history as a copy of the whole design does, and then keeps only the
//! chosen parts, in the insert's own undo step: every occurrence that is
//! neither chosen, nor inside a chosen one, nor holds one is deleted from
//! the copy (as Delete on its row does: its joints go with it and what they
//! placed stays where it is), and the root bodies not chosen are taken out
//! by a Remove Bodies feature at the end of the copy's timeline. The
//! chosen parts keep the features that make them, so they stay editable.
//! What the copy brought for the others (images, decals, annotations,
//! masses, sketch blocks, mitcad#6935, Notebooks, mitcad#8137) goes with them.
//!
//! A copy shares the components in it: a component placed more than once
//! in the design whose placements are ticked differently (one of what is in
//! it ticked in one placement and not in another) cannot be copied so, and
//! is refused in words before anything changes.

use std::collections::{BTreeMap, BTreeSet};

use super::copy::LeftOut;
use super::link_parts::{LinkPartsInput, resolve_parts};
use super::mounts::Inserted;
use super::{CommandStart, ComponentCopy, DocState, Document, ModelError, invalid};
use crate::features::{FeatureDef, RemoveBodyDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;

/// What of the whole copy stays ([`plan`]), in the source's ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PartsCopyPlan {
    /// The occurrences to delete from the copy: neither chosen, nor inside
    /// a chosen one, nor holding one; the topmost only.
    pub drop: Vec<OccurrenceUid>,
    /// The root bodies chosen.
    pub bodies: Vec<BodyUid>,
}

/// How deep occurrences may nest (a guard against cycles in loaded data).
const MAX_DEPTH: usize = 64;

/// What a copy of the parts `input` names of the design `source` keeps.
/// Refused: no parts, a part the design does not have, and a component
/// placed more than once whose placements are ticked differently.
pub(super) fn plan(source: &DocState, input: &LinkPartsInput) -> Result<PartsCopyPlan, ModelError> {
    let parts = resolve_parts(source, input)?;
    let chosen: Vec<&[OccurrenceUid]> = parts
        .iter()
        .filter(|p| p.body.is_none())
        .map(|p| p.occurrence.as_slice())
        .collect();
    let bodies: Vec<BodyUid> = parts.iter().filter_map(|p| p.body).collect();
    // Each occurrence's fate, the same wherever its parent is placed.
    let mut kept: BTreeMap<OccurrenceUid, bool> = BTreeMap::new();
    let mut mixed = false;
    let mut path = Vec::new();
    walk(
        source,
        ComponentUid::ROOT,
        &mut path,
        &chosen,
        &mut kept,
        &mut mixed,
    );
    if mixed {
        return Err(invalid(
            "a component placed more than once in the design is ticked differently in its \
             places; a copy has what is in it once for all of them: tick it alike in each \
             place",
        ));
    }
    Ok(PartsCopyPlan {
        drop: kept
            .into_iter()
            .filter(|(_, keep)| !keep)
            .map(|(o, _)| o)
            .collect(),
        bodies,
    })
}

/// Decides for the occurrences of `component`, reached through `path`:
/// kept when chosen, inside a chosen one or holding one, else dropped (and
/// what is in it not looked at). `mixed` when one is decided both ways.
fn walk(
    source: &DocState,
    component: ComponentUid,
    path: &mut Vec<OccurrenceUid>,
    chosen: &[&[OccurrenceUid]],
    kept: &mut BTreeMap<OccurrenceUid, bool>,
    mixed: &mut bool,
) {
    if path.len() >= MAX_DEPTH {
        return;
    }
    let children: Vec<(OccurrenceUid, ComponentUid)> = source
        .assembly
        .children(component)
        .map(|o| (o.uid, o.component))
        .collect();
    for (uid, inner) in children {
        path.push(uid);
        let inside = chosen.iter().any(|c| path.starts_with(c));
        let holds = chosen
            .iter()
            .any(|c| c.len() > path.len() && c.starts_with(path));
        let keep = inside || holds;
        match kept.get(&uid) {
            Some(before) if *before != keep => *mixed = true,
            _ => {
                kept.insert(uid, keep);
            }
        }
        if keep {
            walk(source, inner, path, chosen, kept, mixed);
        }
        path.pop();
    }
}

impl<K: Kernel> Document<K> {
    /// Keeps only the planned parts of the copy just inserted (`inserted`,
    /// made from the source as `copy` maps it), merging the steps into the
    /// insert's (`depth`, the undo depth before it, `label`). On a refusal
    /// or a cancel the insert is taken back too, to `start`. Returns what
    /// was left out because it also referred to a part not chosen.
    pub(super) fn keep_copied_parts(
        &mut self,
        plan: &PartsCopyPlan,
        inserted: &Inserted,
        copy: &ComponentCopy,
        depth: usize,
        label: &str,
        start: CommandStart,
    ) -> Result<LeftOut, ModelError> {
        let dropped = self
            .drop_unchosen(plan, inserted, copy)
            .and_then(|removed| {
                self.apply_with(|state| {
                    let left_out = state.drop_items_of_parts_gone(&copy.kept, &removed);
                    Ok((label.to_owned(), left_out, false))
                })
            });
        let left_out = match dropped {
            Ok(left_out) => left_out,
            Err(error) => {
                self.back_to_start(start)?;
                return Err(error);
            }
        };
        self.merge_undo(depth, label);
        Ok(left_out)
    }

    /// Returns the bodies taken out.
    fn drop_unchosen(
        &mut self,
        plan: &PartsCopyPlan,
        inserted: &Inserted,
        copy: &ComponentCopy,
    ) -> Result<BTreeSet<BodyUid>, ModelError> {
        for source in &plan.drop {
            let Some(copied) = copy.occurrences.get(source).copied() else {
                continue;
            };
            // Gone with an occurrence deleted before it.
            if self.state.assembly.occurrence(copied).is_none() {
                continue;
            }
            self.delete_occurrence(copied)?;
        }
        // The chosen root bodies as the copy's features make them.
        let chosen: BTreeSet<BodyUid> = plan
            .bodies
            .iter()
            .map(|b| {
                copy.features
                    .get(&b.feature)
                    .map(|f| BodyUid::new(*f, b.index))
                    .ok_or_else(|| {
                        invalid("a chosen body is not made by the design's features: untick it")
                    })
            })
            .collect::<Result<_, _>>()?;
        let bodies = self.component_bodies(inserted.component);
        if chosen.iter().any(|b| !bodies.contains(b)) {
            return Err(invalid(
                "a chosen body is not in the design at the end of its timeline: untick it",
            ));
        }
        let removed: Vec<BodyUid> = bodies.into_iter().filter(|b| !chosen.contains(b)).collect();
        let gone = removed.iter().copied().collect();
        if !removed.is_empty() {
            self.add_feature_to(
                &FeatureDef::<ValueInput>::RemoveBody(RemoveBodyDef::new(removed)),
                None,
                Some(inserted.component),
            )?;
        }
        Ok(gone)
    }
}
