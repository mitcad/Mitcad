// SPDX-License-Identifier: MIT
//! Accepted overlaps (mitcad#7242): two bodies that overlap because they are
//! meant to (a press fit, a seal squeezed in its groove), kept with the
//! design so that every interference check knows them. What is accepted is
//! the overlap of that moment: its volume, its greatest depth and its place
//! on both bodies ([`OverlapExtent`]). One that has grown past its limits, or
//! is at another place, is told by the check as any other.
//!
//! An overlap is accepted for one placement of each body, or for every
//! placement of both, also of those added later. The bodies are kept by
//! their ids and the occurrences that place them, so a new name, a moved
//! component and added features change nothing. A body that is gone leaves
//! its overlap broken until it is removed or an undo brings the body back.
//! What moves, renames or copies bodies takes the overlaps along as it does
//! interference checks ([`follow_overlaps`]). Accepting, changing and
//! removing are undo steps that recompute nothing.
//!
//! The place on a body is in the coordinates the body was made in. A body
//! that a Body Transfer moved to another component is converted there by the
//! feature at the marker; [`Document::overlap_base`] is that conversion, so
//! moving the marker past the feature changes no overlap.
//!
//! A linked design's own accepted overlaps hold in the design that links
//! it. The link keeps them in the names of the linked design
//! (`ExternalLink::overlaps`), taken whenever the design's policy is
//! (`linked_policy.rs`), so that they are known without its file. The bodies
//! it brings record how the coordinates they were made in there lie in their
//! own (`LinkedSource::made_at`, `LinkLook::made_at`), read with their
//! shapes, as a transfer or a placement there may have moved them;
//! [`DocState::resolved_overlaps`] gives them in the names of this one, those
//! of designs linked further in too.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::analysis_references::AnalysisChange;
use super::{DocState, Document, InterferenceBody, ModelError, invalid};
use crate::assembly::{ExternalLink, LinkTree};
use crate::features::{FeatureDef, OccurrencePath, is_false};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::overlap_extent::{OverlapExtent, OverlapLimits};
use crate::recompute::Recomputed;
use crate::transform::Transform;

/// How deep linked occurrences are followed (a guard against cycles in
/// loaded data).
const MAX_DEPTH: usize = 64;

/// An overlap of two bodies that is meant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedOverlap {
    /// Its number in the design, for commands; none in a link's list.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u32,
    /// Without an occurrence: every placement of the body.
    pub bodies: [InterferenceBody; 2],
    /// Accepted for every placement of both, not for one pair.
    #[serde(default, skip_serializing_if = "is_false")]
    pub every: bool,
    /// Only placements inside this occurrence (a linked design's, which says
    /// nothing about its bodies' placements elsewhere).
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub within: OccurrencePath,
    /// The bodies' names when it was accepted, for one that is gone.
    #[serde(default, skip_serializing_if = "no_names")]
    pub names: [String; 2],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The overlap as it was accepted, in the coordinates of its bodies.
    pub extent: OverlapExtent,
    #[serde(default, skip_serializing_if = "OverlapLimits::is_default")]
    pub limits: OverlapLimits,
}

fn is_zero(id: &u32) -> bool {
    *id == 0
}

fn no_names(names: &[String; 2]) -> bool {
    names.iter().all(String::is_empty)
}

impl AcceptedOverlap {
    /// Why it cannot be kept, if it cannot (not whether its bodies are
    /// there).
    pub fn check(&self) -> Result<(), String> {
        if self.every && self.bodies.iter().any(|b| b.occurrence.is_some()) && self.id != 0 {
            return Err(
                "an overlap accepted for every placement names no placement of its bodies"
                    .to_owned(),
            );
        }
        self.extent.check()?;
        self.limits.check()
    }

    /// Whether the bodies `a` and `b`, each with the occurrences that place
    /// it, are the two of this overlap: `Some(true)` the other way round.
    /// Two placements of one body may be both; they are given as they are.
    pub fn matches(
        &self,
        a: (BodyUid, &[OccurrenceUid]),
        b: (BodyUid, &[OccurrenceUid]),
    ) -> Option<bool> {
        if self.takes(0, a) && self.takes(1, b) {
            Some(false)
        } else if self.takes(0, b) && self.takes(1, a) {
            Some(true)
        } else {
            None
        }
    }

    /// Whether its body `side` (0 or 1) placed so is one it is about.
    pub fn takes(&self, side: usize, (body, path): (BodyUid, &[OccurrenceUid])) -> bool {
        let own = &self.bodies[side];
        own.body == body
            && path.starts_with(&self.within.0)
            && own.occurrence.as_ref().is_none_or(|at| at.0 == path)
    }

    /// Whether both are accepted for the same placements of the same bodies.
    fn same_pair(&self, other: &Self) -> bool {
        let [a, b] = &self.bodies;
        let [c, d] = &other.bodies;
        self.every == other.every && ((a, b) == (c, d) || (a, b) == (d, c))
    }

    /// Whether both are about the same two bodies, wherever placed.
    pub fn same_bodies(&self, other: &Self) -> bool {
        let [a, b] = [0, 1].map(|i| self.bodies[i].body);
        let [c, d] = [0, 1].map(|i| other.bodies[i].body);
        (a, b) == (c, d) || (a, b) == (d, c)
    }
}

/// An accepted overlap that holds in the design: its own, or a linked
/// design's in the names of this one.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedOverlap {
    pub overlap: AcceptedOverlap,
    /// The linked component whose design accepts it; None for the design's
    /// own.
    pub from: Option<ComponentUid>,
}

/// The overlaps with their bodies as `change` takes them. One whose bodies
/// stay where they were and are also somewhere else under other names
/// becomes one for each.
pub(super) fn follow_overlaps(overlaps: &mut Vec<AcceptedOverlap>, change: &impl AnalysisChange) {
    let mut next = overlaps.iter().map(|o| o.id).max().unwrap_or(0);
    let mut followed: Vec<AcceptedOverlap> = Vec::with_capacity(overlaps.len());
    for overlap in std::mem::take(overlaps) {
        let sides = overlap.bodies.clone().map(|body| {
            let mut bodies = vec![body];
            change.checked(&mut bodies);
            bodies
        });
        let [first, second] = &sides;
        // Both copied at once: the original with the original, the copy
        // with the copy.
        let pairs: Vec<(&InterferenceBody, &InterferenceBody)> = if first.len() == second.len() {
            first.iter().zip(second).collect()
        } else {
            first
                .iter()
                .flat_map(|a| second.iter().map(move |b| (a, b)))
                .collect()
        };
        for (i, (a, b)) in pairs.into_iter().enumerate() {
            let mut one = AcceptedOverlap {
                bodies: [a.clone(), b.clone()],
                ..overlap.clone()
            };
            if followed.iter().any(|known| known.same_pair(&one)) {
                continue;
            }
            if i > 0 {
                next += 1;
                one.id = next;
            }
            followed.push(one);
        }
    }
    *overlaps = followed;
}

/// From the coordinates `body` was made in to those of the component it is
/// in at the marker of `state`, evaluated as `result`: what the Body
/// Transfers that moved it did to it.
pub(super) fn base_of<S>(state: &DocState, result: &Recomputed<S>, body: BodyUid) -> Transform {
    let mut base = Transform::IDENTITY;
    for (entry, result) in state.features.iter().zip(&result.results) {
        if let FeatureDef::BodyTransfer(moved) = &entry.def
            && moved.bodies.contains(&body)
            && result.status.is_ok()
            && let Some(output) = &result.output
            && let Some(crate::sheet::SheetChange::Transform(conversion)) = output.sheets.get(&body)
        {
            base = conversion.after(&base);
        }
    }
    base
}

/// A body a link brings, the body of the linked design it is with the
/// occurrences it comes through, and from the coordinates that one was made
/// in there to this body's.
pub(super) type SourceBody = (BodyUid, (BodyUid, Vec<OccurrenceUid>), Transform);

/// A body of a linked design as this design has it.
struct LinkedInstance {
    body: BodyUid,
    path: Vec<OccurrenceUid>,
    /// From the coordinates its body there was made in to this body's.
    made_at: Transform,
    /// Its body there and the occurrences that place it, from its root.
    there: (BodyUid, Vec<OccurrenceUid>),
}

/// `O3/O5/F2.b0`: the body and the occurrences it is placed through.
pub(super) fn source_body(key: &str) -> Option<(BodyUid, Vec<OccurrenceUid>)> {
    let (path, body) = key.rsplit_once('/').unwrap_or(("", key));
    let path = path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<OccurrenceUid>>>()?;
    Some((body.parse().ok()?, path))
}

/// `overlap`, in the names of a linked design whose bodies are `instances`
/// at the placement `at`, in the names of this design.
fn translated(
    overlap: &AcceptedOverlap,
    instances: &[LinkedInstance],
    at: &[OccurrenceUid],
) -> Vec<AcceptedOverlap> {
    let of = |side: usize| {
        instances
            .iter()
            .filter(move |i| overlap.takes(side, (i.there.0, i.there.1.as_slice())))
    };
    let made = |a: &LinkedInstance, b: &LinkedInstance, placed: bool| {
        let body = |i: &LinkedInstance| InterferenceBody {
            body: i.body,
            occurrence: placed.then(|| OccurrencePath(i.path.clone())),
        };
        let mut extent = overlap.extent.clone();
        for (side, i) in [a, b].into_iter().enumerate() {
            if !i.made_at.is_identity() {
                extent.move_place(side, |p| i.made_at.apply_point(p));
            }
        }
        AcceptedOverlap {
            id: 0,
            bodies: [body(a), body(b)],
            within: if placed {
                OccurrencePath::default()
            } else {
                OccurrencePath(at.to_vec())
            },
            extent,
            ..overlap.clone()
        }
    };
    let same = |a: &LinkedInstance, b: &LinkedInstance| a.body == b.body && a.path == b.path;
    if !overlap.every {
        let mut pairs = of(0).flat_map(|a| of(1).map(move |b| (a, b)));
        return pairs
            .find(|&(a, b)| !same(a, b))
            .map(|(a, b)| made(a, b, true))
            .into_iter()
            .collect();
    }
    // Every placement: by the bodies alone where the whole linked design is
    // meant, pair by pair inside a part of it.
    let placed = !overlap.within.is_empty();
    let mut found: Vec<AcceptedOverlap> = Vec::new();
    for a in of(0) {
        for b in of(1).filter(|&b| !same(a, b)) {
            let one = made(a, b, placed);
            if !found.iter().any(|known| known.same_pair(&one)) {
                found.push(one);
            }
        }
    }
    found
}

impl DocState {
    /// The bodies the feature `feature` of the link `link` makes, each with
    /// the body of the linked design it is, the occurrences there it came
    /// through and where its coordinates lay when it was made.
    pub(super) fn linked_source_bodies(
        &self,
        link: &ExternalLink,
        feature: FeatureUid,
    ) -> Vec<SourceBody> {
        let known = |body: BodyUid, key: Option<&String>, made_at: Option<Transform>| {
            let there = source_body(key?)?;
            Some((body, there, made_at.unwrap_or(Transform::IDENTITY)))
        };
        match self.entry(feature).map(|entry| &entry.def) {
            Some(FeatureDef::Base(def)) => def
                .bodies
                .iter()
                .zip(0u32..)
                .filter_map(|(body, i)| {
                    let source = body.source.as_ref()?;
                    known(def.body_uid(feature, i), Some(&source.body), source.made_at)
                })
                .collect(),
            Some(FeatureDef::DerivedPart(_)) => link
                .given
                .iter()
                .zip(0u32..)
                .filter_map(|(look, i)| {
                    known(BodyUid::new(feature, i), look.body.as_ref(), look.made_at)
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Every body of the linked design of `component` placed at `at`.
    fn linked_instances(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
        at: &[OccurrenceUid],
    ) -> Vec<LinkedInstance> {
        let mut found = Vec::new();
        let mut add = |feature: FeatureUid, path: &[OccurrenceUid], there: &[OccurrenceUid]| {
            for (body, (source, inside), made_at) in self.linked_source_bodies(link, feature) {
                let mut from_root = there.to_vec();
                from_root.extend(inside);
                found.push(LinkedInstance {
                    body,
                    path: path.to_vec(),
                    made_at,
                    there: (source, from_root),
                });
            }
        };
        let Some(tree) = &link.tree else {
            add(link.feature, at, &[]);
            return found;
        };
        // A design that came in as its one component is named from its root.
        let top: Vec<OccurrenceUid> = tree.top.iter().map(|top| top.occurrence).collect();
        add(link.feature, at, &top);
        let source_of = |tree: &LinkTree, occurrence: OccurrenceUid| {
            tree.occurrences
                .iter()
                .find(|o| o.occurrence == occurrence)
                .map(|o| o.source)
        };
        let mut todo = vec![(component, at.to_vec(), top)];
        while let Some((parent, path, there)) = todo.pop() {
            if path.len() > at.len() + MAX_DEPTH {
                continue;
            }
            for child in self.assembly.children(parent) {
                let (Some(source), Some(made)) = (
                    source_of(tree, child.uid),
                    tree.components
                        .iter()
                        .find(|c| c.component == child.component),
                ) else {
                    continue;
                };
                let (mut path, mut there) = (path.clone(), there.clone());
                path.push(child.uid);
                there.push(source);
                add(made.feature, &path, &there);
                todo.push((child.component, path, there));
            }
        }
        found
    }

    /// The accepted overlaps that hold in the design, its own first, then
    /// those of the designs it links, at each of their placements.
    pub fn resolved_overlaps(&self) -> Vec<ResolvedOverlap> {
        let mut found: Vec<ResolvedOverlap> = self
            .accepted_overlaps
            .iter()
            .map(|overlap| ResolvedOverlap {
                overlap: overlap.clone(),
                from: None,
            })
            .collect();
        for c in &self.assembly.components {
            let Some(link) = c.link.as_ref().filter(|link| !link.overlaps.is_empty()) else {
                continue;
            };
            for at in self.assembly.paths_to(c.uid) {
                let instances = self.linked_instances(c.uid, link, &at);
                for overlap in &link.overlaps {
                    found.extend(
                        translated(overlap, &instances, &at)
                            .into_iter()
                            .map(|overlap| ResolvedOverlap {
                                overlap,
                                from: Some(c.uid),
                            }),
                    );
                }
            }
        }
        found
    }

    /// The overlaps a design that links this one keeps on its link: all
    /// that hold here, in this design's names, each place in the
    /// coordinates its body was made in here. The linked bodies record how
    /// those lie in their own ([`DocState::overlap_made_at`]).
    pub(super) fn overlaps_for_links(&self) -> Vec<AcceptedOverlap> {
        self.resolved_overlaps()
            .into_iter()
            .map(|resolved| AcceptedOverlap {
                id: 0,
                ..resolved.overlap
            })
            .collect()
    }

    /// The bodies the accepted overlaps that hold in the design are on.
    pub(super) fn overlap_bodies(&self) -> BTreeSet<BodyUid> {
        self.resolved_overlaps()
            .into_iter()
            .flat_map(|resolved| resolved.overlap.bodies)
            .map(|side| side.body)
            .collect()
    }

    /// What a body of a design that links this one records of `body`, which
    /// comes in moved by `placed`: from the coordinates `body` was made in
    /// here to those of the linked body, by `result`, the evaluation its
    /// shape is taken from, so that joints, Move features and flexible
    /// occurrences count as they do in the shape. None for a body without
    /// an accepted overlap (`accepted`: [`DocState::overlap_bodies`]).
    pub(super) fn overlap_made_at<S>(
        &self,
        result: &Recomputed<S>,
        accepted: &BTreeSet<BodyUid>,
        body: BodyUid,
        placed: &Transform,
    ) -> Option<Transform> {
        accepted
            .contains(&body)
            .then(|| placed.after(&base_of(self, result, body)))
    }

    /// The overlaps of bodies placed through `old` are of the same bodies
    /// placed through `new` (Reparent Occurrence).
    pub(super) fn follow_overlap_paths(&mut self, old: &[OccurrenceUid], new: &[OccurrenceUid]) {
        for body in self
            .accepted_overlaps
            .iter_mut()
            .flat_map(|o| &mut o.bodies)
        {
            if let Some(path) = &mut body.occurrence
                && !old.is_empty()
                && path.0.starts_with(old)
            {
                let rest = path.0.split_off(old.len());
                path.0 = new.to_vec();
                path.0.extend(rest);
            }
        }
    }

    /// The overlaps of the body `old` are of `new`, which took its place in
    /// its component (Convert to Features).
    #[doc(hidden)]
    pub fn replace_overlap_body(&mut self, old: BodyUid, new: BodyUid) {
        for body in self
            .accepted_overlaps
            .iter_mut()
            .flat_map(|o| &mut o.bodies)
        {
            if body.body == old {
                body.body = new;
            }
        }
    }

    /// The overlaps on `bodies` stay where they are when the bodies are
    /// built in the coordinates of another component, `rebase` taking the
    /// source's to those.
    #[doc(hidden)]
    pub fn rebase_overlaps(&mut self, bodies: &[BodyUid], rebase: &Transform) {
        self.move_overlap_places(|body| bodies.contains(&body.body).then_some(*rebase));
    }

    /// The bodies `sources` go on as others, in the coordinates they have
    /// now and no longer in those they were made in, `bases` from the one to
    /// the other ([`Document::overlap_bases`]): Discard History, Save
    /// Component as Design with Replace.
    #[doc(hidden)]
    pub fn settle_overlap_places(
        &mut self,
        bases: &BTreeMap<BodyUid, Transform>,
        sources: &BTreeSet<BodyUid>,
    ) {
        self.move_overlap_places(|side| {
            bases
                .get(&side.body)
                .filter(|_| sources.contains(&side.body))
                .copied()
        });
    }

    /// Takes the place of each overlap on each body by the transform `by`
    /// gives for it, from the body's coordinates before to those after.
    pub(super) fn move_overlap_places(
        &mut self,
        by: impl Fn(&InterferenceBody) -> Option<Transform>,
    ) {
        for overlap in &mut self.accepted_overlaps {
            for (side, body) in overlap.bodies.iter().enumerate() {
                if let Some(moved) = by(body).filter(|t| !t.is_identity()) {
                    overlap.extent.move_place(side, |p| moved.apply_point(p));
                }
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The design's own accepted overlaps, in the order they were accepted.
    pub fn accepted_overlaps(&self) -> &[AcceptedOverlap] {
        &self.state.accepted_overlaps
    }

    /// The accepted overlaps that hold in the design, its own first, then
    /// those of the designs it links.
    pub fn resolved_overlaps(&self) -> Vec<ResolvedOverlap> {
        self.state.resolved_overlaps()
    }

    /// From the coordinates `body` was made in to those of the component it
    /// is in at the marker: the conversions of the Body Transfers that moved
    /// it. Where overlaps are on bodies is kept in the first.
    pub fn overlap_base(&self, body: BodyUid) -> Transform {
        base_of(&self.state, &self.result, body)
    }

    /// [`Self::overlap_base`] of each body of an accepted overlap that has
    /// been transferred.
    #[doc(hidden)]
    pub fn overlap_bases(&self) -> BTreeMap<BodyUid, Transform> {
        self.state
            .accepted_overlaps
            .iter()
            .flat_map(|overlap| &overlap.bodies)
            .map(|side| (side.body, self.overlap_base(side.body)))
            .filter(|(_, base)| !base.is_identity())
            .collect()
    }

    /// Whether a body of an accepted overlap is not in the design at the
    /// timeline marker, or not placed where the overlap says.
    pub fn overlap_broken(&self, overlap: &AcceptedOverlap) -> bool {
        overlap.bodies.iter().any(|side| {
            let owner = self.body_component(side.body);
            self.body_shape(side.body).is_none()
                || side.occurrence.as_ref().is_some_and(|path| {
                    path_component(self.assembly(), ComponentUid::ROOT, &path.0).ok() != owner
                })
        })
    }

    /// Accepts overlaps, measured by the caller, in one undo step (`Accept
    /// Overlap`, `Accept 3 Overlaps`) that recomputes nothing; their numbers
    /// in the given order. One accepted for the same placements of the same
    /// bodies already is replaced and keeps its number; one for every
    /// placement replaces those of single placements of the two bodies.
    pub fn accept_overlaps(
        &mut self,
        overlaps: Vec<AcceptedOverlap>,
    ) -> Result<Vec<u32>, ModelError> {
        if overlaps.is_empty() {
            return Err(invalid("choose an overlap to accept"));
        }
        let mut kept = self.state.accepted_overlaps.clone();
        let mut next = kept.iter().map(|o| o.id).max().unwrap_or(0);
        let mut ids = Vec::with_capacity(overlaps.len());
        for mut overlap in overlaps {
            overlap.extent = overlap.extent.kept();
            overlap.note = overlap.note.trim().to_owned();
            overlap.check().map_err(invalid)?;
            if self.overlap_broken(&overlap) {
                return Err(invalid(
                    "a body of the overlap is not in the design at the timeline marker",
                ));
            }
            if let Some(known) = kept.iter_mut().find(|known| known.same_pair(&overlap)) {
                overlap.id = known.id;
                *known = overlap.clone();
            } else {
                next += 1;
                overlap.id = next;
                kept.push(overlap.clone());
            }
            if overlap.every {
                kept.retain(|known| known.every || !known.same_bodies(&overlap));
            }
            ids.push(overlap.id);
        }
        let label = match ids.iter().collect::<BTreeSet<_>>().len() {
            1 => "Accept Overlap".to_owned(),
            count => format!("Accept {count} Overlaps"),
        };
        self.apply_with(|state| {
            state.accepted_overlaps = kept;
            Ok((label, (), false))
        })?;
        Ok(ids)
    }

    fn overlap_index(&self, id: u32) -> Result<usize, ModelError> {
        self.state
            .accepted_overlaps
            .iter()
            .position(|o| o.id == id)
            .ok_or_else(|| invalid(format!("the design has no accepted overlap {id}")))
    }

    /// Changes the note or the limits of an accepted overlap: one undo step
    /// (`Edit Accepted Overlap`) that recomputes nothing, none when nothing
    /// changes. What was accepted stays.
    pub fn edit_accepted_overlap(
        &mut self,
        id: u32,
        note: Option<&str>,
        limits: OverlapLimits,
    ) -> Result<(), ModelError> {
        let i = self.overlap_index(id)?;
        limits.check().map_err(invalid)?;
        let old = &self.state.accepted_overlaps[i];
        let mut new = old.clone();
        if let Some(note) = note {
            new.note = note.trim().to_owned();
        }
        new.limits = limits;
        if new == *old {
            return Ok(());
        }
        self.apply_with(|state| {
            state.accepted_overlaps[i] = new;
            Ok(("Edit Accepted Overlap".to_owned(), (), false))
        })
    }

    /// Accepts overlaps no more: one undo step (`Stop Accepting Overlap`,
    /// `Stop Accepting 3 Overlaps`) that recomputes nothing.
    pub fn remove_accepted_overlaps(&mut self, ids: &[u32]) -> Result<(), ModelError> {
        if ids.is_empty() {
            return Err(invalid("choose an accepted overlap to remove"));
        }
        for id in ids {
            self.overlap_index(*id)?;
        }
        let gone: BTreeSet<u32> = ids.iter().copied().collect();
        let label = match gone.len() {
            1 => "Stop Accepting Overlap".to_owned(),
            count => format!("Stop Accepting {count} Overlaps"),
        };
        self.apply_with(|state| {
            state.accepted_overlaps.retain(|o| !gone.contains(&o.id));
            Ok((label, (), false))
        })
    }
}
