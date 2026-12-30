// SPDX-License-Identifier: MIT
//! What failed in a linked design, on its link (mitcad#6946, mitcad#7200,
//! mitcad#7658).
//!
//! A holder reads a linked design by evaluating it (`linked_results.rs`):
//! what a feature that fails there would have made or changed is not in the
//! evaluation's bodies. Whatever reads the design (an insert, Finish Edit in
//! Place, Update Link, Update All Links, opening the holder, Choose Linked
//! Parts, Show as Envelope, other options) keeps those features with their
//! reasons in the link ([`ExternalLink::failures`]), of which the link's
//! feature warns from then on, and names each in a line of its answer, so
//! that nothing the design shows goes from the holder without a word. A body
//! the design itself no longer has (its feature deleted, suppressed or
//! rolled back) is none of these: nothing failed. Which failures count is
//! `crate::source_failures`.
//!
//! A body of the design's root chosen itself in a link of chosen parts whose
//! feature failed is still in the design ([`unbuilt_root_bodies`]): it keeps
//! its saved shape as one gone from there does, and is named with the reason
//! instead. A design linked with options (a derived part) finds what failed
//! in its row and values itself.

use std::collections::BTreeMap;

use super::{DocState, Document};
use crate::assembly::{ExternalLink, LinkPart};
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::recompute::{FeatureStatus, Recomputed};
use crate::source_failures::{SourceFailure, SourceFailures, source_name};

/// A body of a linked design's root whose feature failed: the design has
/// it still.
pub(super) struct UnbuiltRoot {
    /// Its name in the design.
    pub name: String,
    /// The design shows it, so its feature is among what failed there. One
    /// it hides is as any hidden body: it brings nothing, and nothing is
    /// said.
    pub shown: bool,
}

/// The bodies of the root of `source` (a linked design) that its
/// evaluation `result` lacks because their features failed (mitcad#7200). A
/// design knows the bodies a failed feature would make by the names it saved
/// for them.
pub(super) fn unbuilt_root_bodies<S>(
    source: &DocState,
    result: &Recomputed<S>,
) -> BTreeMap<BodyUid, UnbuiltRoot> {
    let mut failed = BTreeMap::new();
    for made in &result.results {
        if !matches!(made.status, FeatureStatus::Failed(_))
            || source
                .entry(made.uid)
                .is_none_or(|feature| !feature.component.is_root())
        {
            continue;
        }
        for (body, name) in &source.body_names {
            if body.feature == made.uid && !result.bodies.contains_key(body) {
                let root = UnbuiltRoot {
                    name: name.clone(),
                    shown: source.body_attributes.get(body).is_none_or(|b| b.visible),
                };
                failed.insert(*body, root);
            }
        }
    }
    failed
}

impl DocState {
    /// A line for each of `failures`, of the design the component
    /// `component` links.
    pub(super) fn failure_lines(
        &self,
        component: ComponentUid,
        failures: &[SourceFailure],
    ) -> Vec<String> {
        let Some(def) = self.assembly.component(component) else {
            return Vec::new();
        };
        let source = source_name(def);
        failures
            .iter()
            .map(|failure| failure.line(&def.name, &source))
            .collect()
    }

    /// The link of `component` keeps what failed in its design, just read;
    /// None (the design was not read) leaves what it has.
    pub(super) fn keep_link_failures(
        &mut self,
        component: ComponentUid,
        failures: Option<&[SourceFailure]>,
    ) {
        if let Some(failures) = failures
            && let Some(link) = self
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
        {
            link.failures = failures.to_vec();
        }
    }
}

impl ExternalLink {
    /// The link with `failures` as what failed in its design.
    pub(super) fn with_failures(self, failures: Vec<SourceFailure>) -> Self {
        Self { failures, ..self }
    }
}

impl<K: Kernel> Document<K> {
    /// What failed in the last linked design read: of its chosen `parts`,
    /// what concerns them (mitcad#7200). None is kept after it; None when no
    /// design was read since it was last taken.
    pub(super) fn take_link_failures(
        &self,
        parts: Option<&[LinkPart]>,
    ) -> Option<Vec<SourceFailure>> {
        let failed = self.take_failed_features()?;
        Some(
            failed
                .into_iter()
                .filter(|feature| feature.concerns_parts(parts))
                .map(|feature| feature.failure)
                .collect(),
        )
    }

    /// The features that failed in the source of a placed component while
    /// others of its bodies are here (mitcad#7658), and the source's name:
    /// of a linked design as it was last read, of a part with options in its
    /// row and values now. None when none did.
    pub fn source_failures(&self, component: ComponentUid) -> Option<SourceFailures> {
        if let Some(part) = self.state.options_part(component) {
            let result = self.feature_result(part)?;
            let extras = &result.output.as_ref()?.extras;
            let failures = extras.source_failures.as_ref()?;
            return result.status.is_ok().then(|| (**failures).clone());
        }
        let def = self.state.assembly.component(component)?;
        let link = def.link.as_ref()?;
        (!link.failures.is_empty()).then(|| SourceFailures {
            source: source_name(def),
            failures: link.failures.clone(),
        })
    }

    /// The feature that warns of [`Document::source_failures`]: the one that
    /// holds the bodies of the placed component's source.
    pub fn source_feature(&self, component: ComponentUid) -> Option<crate::ids::FeatureUid> {
        self.state.options_part(component).or_else(|| {
            let def = self.state.assembly.component(component)?;
            Some(def.link.as_ref()?.feature)
        })
    }

    /// What failed in the source of the placed `component` is said with the
    /// command's answer, as that of a design read again is (mitcad#7200).
    pub(super) fn say_failures(&mut self, component: ComponentUid) {
        let Some(found) = self.source_failures(component) else {
            return;
        };
        let name = self.state.assembly.name(component);
        for failure in &found.failures {
            let line = failure.line(&name, &found.source);
            // (Said already by the insert a change of options made.)
            if !self.link_messages.contains(&line) {
                self.link_messages.push(line);
            }
        }
    }

    /// Takes back what [`Document::say_failures`] said of `component`, which
    /// is about to take another's name.
    pub(super) fn unsay_failures(&mut self, component: ComponentUid) {
        let Some(found) = self.source_failures(component) else {
            return;
        };
        let name = self.state.assembly.name(component);
        let said: Vec<String> = found
            .failures
            .iter()
            .map(|failure| failure.line(&name, &found.source))
            .collect();
        self.link_messages.retain(|line| !said.contains(line));
    }
}
