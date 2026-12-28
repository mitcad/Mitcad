// SPDX-License-Identifier: MIT
//! The bodies of a linked design that its reading could not build
//! (mitcad#6946).
//!
//! A holder reads a linked design by evaluating it (`linked_results.rs`):
//! what a feature that fails there would have made is not among the
//! evaluation's bodies. Reading the design again (Finish Edit in Place,
//! Update Link, Update All Links, opening the holder) names each of them
//! with the reason, so that a body the design shows never goes from the
//! holder without a word. A body the design itself no longer has (its
//! feature deleted, suppressed or rolled back) is none of these: nothing
//! failed.
//!
//! A link of chosen parts names those in its parts (mitcad#7200). A body
//! of the design's root chosen itself whose feature failed is still in the
//! design ([`unbuilt_root_bodies`]): it keeps its saved shape as one gone
//! from there does, and is named with the reason instead. A design linked
//! with options (a derived part) names those of its row and values.

use std::collections::BTreeMap;

use super::{DocState, Document, FeatureEntry};
use crate::assembly::LinkPart;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::notice::FeatureError;
use crate::recompute::{FeatureStatus, Recomputed};
use crate::transform::Transform;

/// A body a linked design shows whose feature failed when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UnbuiltBody {
    uid: BodyUid,
    /// The occurrences each shown placement of it lies in, from the
    /// design's root (none for a body of the root).
    at: Vec<Vec<OccurrenceUid>>,
    /// Its name in the linked design, and its feature's.
    body: String,
    feature: String,
    reason: FeatureError,
}

impl UnbuiltBody {
    /// The line that says so of the linked component named `component`:
    /// the reason in words, the ids it leaves out in the agents' detail (its
    /// places are in the linked design, not here).
    pub(super) fn line(&self, component: &str) -> String {
        let Self {
            body,
            feature,
            reason,
            ..
        } = self;
        let message = &reason.message;
        let words = format!(
            "{component}: the body {body} of its design could not be read, as {feature} could \
             not be built: {message}"
        );
        if reason.detail.is_empty() {
            return FeatureError::new(words).text();
        }
        let detail = &reason.detail;
        FeatureError::new(words)
            .with_detail(format!(
                "{component}: the body {body} of its design could not be read, as {feature} \
                 could not be built: {detail}"
            ))
            .text()
    }

    /// Whether it has one of the names `names` in its design; any when there
    /// are none.
    pub(super) fn is_one_of(&self, names: &[String]) -> bool {
        names.is_empty() || names.contains(&self.body)
    }

    /// Whether a link of the chosen `parts` of the design (None: the whole
    /// design) takes it: it is a chosen body of the root, or the design
    /// shows it in a chosen occurrence.
    fn lies_in(&self, parts: Option<&[LinkPart]>) -> bool {
        parts.is_none_or(|parts| {
            parts.iter().any(|part| match part.body {
                Some(body) => body == self.uid && self.at.iter().any(Vec::is_empty),
                None => {
                    !part.occurrence.is_empty()
                        && self.at.iter().any(|at| at.starts_with(&part.occurrence))
                }
            })
        })
    }
}

/// A body that is not among an evaluation's because its feature failed.
struct FailedBody<'a> {
    uid: BodyUid,
    name: &'a str,
    /// The design shows it (its component may still be hidden).
    shown: bool,
    feature: &'a FeatureEntry,
    reason: &'a FeatureError,
}

/// The bodies `source` lacks in its evaluation `result` because their
/// features failed, in timeline order. A design knows the bodies a failed
/// feature would make by the names it saved for them.
fn failed_bodies<'a, S>(source: &'a DocState, result: &'a Recomputed<S>) -> Vec<FailedBody<'a>> {
    let mut failed = Vec::new();
    for made in &result.results {
        let FeatureStatus::Failed(reason) = &made.status else {
            continue;
        };
        let Some(feature) = source.features.iter().find(|f| f.uid == made.uid) else {
            continue;
        };
        for (body, name) in &source.body_names {
            if body.feature == made.uid && !result.bodies.contains_key(body) {
                failed.push(FailedBody {
                    uid: *body,
                    name,
                    shown: source.body_attributes.get(body).is_none_or(|b| b.visible),
                    feature,
                    reason,
                });
            }
        }
    }
    failed
}

/// The bodies `source` (a linked design) shows that its evaluation `result`
/// lacks because their features failed, in timeline order.
pub(super) fn unbuilt_bodies<S>(source: &DocState, result: &Recomputed<S>) -> Vec<UnbuiltBody> {
    let mut failed = failed_bodies(source, result);
    failed.retain(|body| body.shown);
    if failed.is_empty() {
        return Vec::new();
    }
    // Those in a component the design hides or places nowhere are not
    // shown.
    let owned = |component: ComponentUid| -> Vec<BodyUid> {
        failed
            .iter()
            .filter(|body| body.feature.component == component)
            .map(|body| body.uid)
            .collect()
    };
    let mut shown: BTreeMap<BodyUid, Vec<Vec<OccurrenceUid>>> = BTreeMap::new();
    for instance in source
        .assembly
        .instances(&|_| Transform::IDENTITY, &owned)
        .into_iter()
        .filter(|instance| instance.visible)
    {
        shown.entry(instance.body).or_default().push(instance.path);
    }
    failed
        .into_iter()
        .filter_map(|body| {
            Some(UnbuiltBody {
                uid: body.uid,
                at: shown.remove(&body.uid)?,
                body: body.name.to_owned(),
                feature: body.feature.name.clone(),
                reason: body.reason.clone(),
            })
        })
        .collect()
}

/// A body of a linked design's root whose feature failed: the design has
/// it still.
pub(super) struct UnbuiltRoot {
    /// Its name in the design.
    pub name: String,
    /// The design shows it, so [`unbuilt_bodies`] names it. One it hides is
    /// as any hidden body: it brings nothing, and nothing is said.
    pub shown: bool,
}

/// The bodies of the root of `source` (a linked design) that its
/// evaluation `result` lacks because their features failed (mitcad#7200).
pub(super) fn unbuilt_root_bodies<S>(
    source: &DocState,
    result: &Recomputed<S>,
) -> BTreeMap<BodyUid, UnbuiltRoot> {
    failed_bodies(source, result)
        .into_iter()
        .filter(|body| body.feature.component.is_root())
        .map(|body| {
            let root = UnbuiltRoot {
                name: body.name.to_owned(),
                shown: body.shown,
            };
            (body.uid, root)
        })
        .collect()
}

/// The lines of those of `unbuilt` that lie in the chosen `parts` (None:
/// all of them), of the linked component named `component`.
fn lines_of(unbuilt: &[UnbuiltBody], component: &str, parts: Option<&[LinkPart]>) -> Vec<String> {
    unbuilt
        .iter()
        .filter(|body| body.lies_in(parts))
        .map(|body| body.line(component))
        .collect()
}

impl<K: Kernel> Document<K> {
    /// A line for each body the last linked design read shows and could not
    /// build, of the linked component named `component`: of its chosen
    /// `parts`, those in them (mitcad#7200). None are kept after it.
    pub(super) fn unbuilt_lines(&self, component: &str, parts: Option<&[LinkPart]>) -> Vec<String> {
        let unbuilt = self.take_unbuilt_bodies().unwrap_or_default();
        lines_of(&unbuilt, component, parts)
    }

    /// The bodies `unbuilt` of the design just linked as `component` that
    /// could not be built are said with the command's answer, as those of a
    /// design read again (mitcad#7200).
    pub(super) fn say_unbuilt(&mut self, component: ComponentUid, unbuilt: &[UnbuiltBody]) {
        if unbuilt.is_empty() {
            return;
        }
        let assembly = &self.state.assembly;
        let link = assembly.component(component).and_then(|c| c.link.as_ref());
        let parts = link.and_then(|link| link.parts.as_deref());
        let lines = lines_of(unbuilt, &assembly.name(component), parts);
        self.link_messages.extend(lines);
    }
}
