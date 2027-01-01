// SPDX-License-Identifier: MIT
//! The design policy through linked designs (mitcad#6600): a linked
//! component has the policy of its design, its root's, or its one
//! component's when the link stands for that one (mitcad#2429), as an
//! insert brings it, and follows it: whatever reads the design again and
//! takes a changed file or library version (Update Link, Update All Links,
//! opening, Edit in Place, chosen parts, options, an envelope, another
//! library version) takes the policy with it. A policy set on the linked
//! component in this design stays until then. A link saved before it did
//! so ([`ExternalLink::policy`] false) takes its unchanged file's policy
//! once. Linked boards, whose files have no policy, are left alone.
//!
//! The overlaps a design accepts among its bodies (mitcad#7242,
//! `accepted_overlaps.rs`) come with its policy, whenever it is taken, and
//! so does its Component name (mitcad#7917, `linked_component_names.rs`),
//! for a component whose name follows it. So do the mass overrides in effect
//! in it (mitcad#8185, `linked_masses.rs`); a link saved before it kept them
//! takes those of its unchanged file once, without the rest.

use super::link_tree::{single_component, top_now};
use super::linked_component_names::design_name;
use super::linked_masses::{LinkedMass, wants_masses};
use super::{AcceptedOverlap, DocState, Document, ModelError};
use crate::assembly::ExternalLink;
use crate::build::SourceId;
use crate::features::FeatureDef;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::policy::Policy;

/// What a linked component takes from its design as a whole.
#[derive(Debug, Clone)]
pub(super) struct TakenPolicy {
    component: ComponentUid,
    /// All of it; else the mass overrides alone.
    whole: bool,
    policy: Policy,
    /// The overlaps the design accepts (mitcad#7242).
    overlaps: Vec<AcceptedOverlap>,
    /// The mass overrides in effect in the design (mitcad#8185).
    masses: Vec<LinkedMass>,
    /// The design's Component name (mitcad#7917); None when it has none.
    name: Option<String>,
}

impl TakenPolicy {
    /// The same for another component linking the design.
    pub(super) fn of(&self, component: ComponentUid) -> Self {
        Self {
            component,
            ..self.clone()
        }
    }
}

/// Whether `policies` give `component` mass overrides that its `link` has
/// none of yet: its bodies then record which of the design's they are.
pub(super) fn first_masses(
    policies: &[TakenPolicy],
    component: ComponentUid,
    link: Option<&ExternalLink>,
) -> bool {
    link.is_some_and(|link| link.masses.is_empty())
        && policies
            .iter()
            .any(|taken| taken.component == component && !taken.masses.is_empty())
}

/// The policies linked components take from their designs, by component.
pub(super) type LinkedPolicies = Vec<TakenPolicy>;

/// The policy a design brings when it is linked whole: its one
/// component's when it comes in as that (mitcad#2429), else its root's.
pub(super) fn whole_design_policy(source: &DocState) -> Policy {
    let top = single_component(source);
    source
        .assembly
        .policy(top.map_or(ComponentUid::ROOT, |t| t.component))
}

/// The policy the design `source` gives the component linking it by
/// `link`: that of what the link stands for in the design as it is now.
fn design_policy(source: &DocState, link: &ExternalLink) -> Policy {
    match &link.tree {
        // Its root's once the design no longer has the one component's
        // shape, and for a link that came in with its root.
        Some(tree) => source
            .assembly
            .policy(top_now(tree, source).map_or(ComponentUid::ROOT, |t| t.component)),
        // Chosen parts are named from the design's root.
        None if link.parts.is_some() => source.assembly.root_policy,
        // One with the design's sketches and construction geometry records
        // whether it stands for the one component (`reference_reread`).
        None if link.references.as_ref().is_some_and(|r| !r.top) => source.assembly.root_policy,
        None => whole_design_policy(source),
    }
}

impl DocState {
    /// The linked components take the policies of their designs, and their
    /// links record it; one no longer there or no longer linked takes none.
    /// Those named after their designs take the Component names read with
    /// them (mitcad#7917).
    pub(super) fn take_linked_policies(&mut self, policies: impl IntoIterator<Item = TakenPolicy>) {
        let mut names = Vec::new();
        for taken in policies {
            if taken.whole {
                names.push((taken.component, taken.name));
            }
            let Some(c) = self.assembly.component_mut(taken.component) else {
                continue;
            };
            if let Some(link) = c.link.as_mut() {
                link.masses = taken.masses;
                if taken.whole {
                    link.policy = true;
                    link.overlaps = taken.overlaps;
                    c.policy = taken.policy;
                }
            }
        }
        self.follow_source_names(&names);
    }

    /// The components whose policy, whose design's accepted overlaps or mass
    /// overrides, or whose name after their design, the `policies` change.
    pub(super) fn policies_changing(&self, policies: &[TakenPolicy]) -> Vec<ComponentUid> {
        policies
            .iter()
            .filter(|taken| {
                let link = self
                    .assembly
                    .component(taken.component)
                    .and_then(|c| c.link.as_ref());
                link.is_some_and(|link| link.masses != taken.masses)
                    || (taken.whole
                        && (self.assembly.policy(taken.component) != taken.policy
                            || link.is_some_and(|link| link.overlaps != taken.overlaps)
                            || self.source_name_changes(taken.component, taken.name.as_ref())))
            })
            .map(|taken| taken.component)
            .collect()
    }

    /// The lines of a component that takes the policy of its unchanged
    /// design `from`, when it has another, and the design's mass overrides
    /// (mitcad#8185), when its link has none.
    pub(super) fn taken_policy_line(&self, taken: &TakenPolicy, from: &str) -> Vec<String> {
        let name = self.assembly.name(taken.component);
        let mut lines = Vec::new();
        if taken.whole && self.assembly.policy(taken.component) != taken.policy {
            lines.push(format!("{name} takes the design policy of {from}"));
        }
        let link = self
            .assembly
            .component(taken.component)
            .and_then(|c| c.link.as_ref());
        if !taken.masses.is_empty() && link.is_some_and(|link| link.masses.is_empty()) {
            lines.push(format!("{name} takes the manual mass properties of {from}"));
        }
        lines
    }

    /// The source a library part linked with options is made from (a
    /// derived part's, or that of one linked with its components).
    pub(super) fn library_options_source(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
    ) -> Option<SourceId> {
        match self.options_part(component) {
            Some(part) => match self.entry(part).map(|e| &e.def) {
                Some(FeatureDef::DerivedPart(def)) => Some(def.source),
                _ => None,
            },
            None => Some(link.tree.as_ref()?.options.as_ref()?.source),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The policy `component` takes now that `source`, the design `link`
    /// names, was read. None: the policy it has stays, as the design is the one
    /// it took its policy from (not `changed` since). A link that keeps none of
    /// the mass overrides that unchanged design has (mitcad#8185) takes those
    /// alone.
    pub(super) fn policy_to_take(
        &self,
        source: &DocState,
        component: ComponentUid,
        link: &ExternalLink,
        changed: bool,
    ) -> Result<Option<TakenPolicy>, ModelError> {
        let whole = !link.policy || changed;
        if link.board.is_some() || (!whole && !link.masses.is_empty()) {
            return Ok(None);
        }
        let masses = self.masses_taken(source, component, link)?;
        if !whole && masses.is_empty() {
            return Ok(None);
        }
        Ok(Some(TakenPolicy {
            component,
            whole,
            policy: design_policy(source, link),
            overlaps: source.overlaps_for_links(),
            masses,
            name: design_name(source),
        }))
    }

    /// Library parts with options linked before they took their design's
    /// policy (part of `update_links`): each takes that of the source the
    /// design keeps for it, once. The other library parts are read from
    /// their libraries (`library_link_updates`).
    pub(super) fn options_library_policies(
        &self,
        messages: &mut Vec<String>,
    ) -> Result<LinkedPolicies, ModelError> {
        let mut policies = Vec::new();
        for c in &self.state.assembly.components {
            let (Some(link), Some(library), None) = (&c.link, &c.library, &c.build) else {
                continue;
            };
            let kept = self
                .state
                .library_options_source(c.uid, link)
                .and_then(|id| self.state.library_sources.get(id));
            let Some(source) = kept else {
                continue;
            };
            if link.policy && !wants_masses(link, source.design.text().unwrap_or_default()) {
                continue;
            }
            let Ok(design) = source.state() else {
                continue;
            };
            if let Some(taken) = self.policy_to_take(&design, c.uid, link, false)? {
                let from = format!("{} {}", library.library, library.version_text());
                messages.extend(self.state.taken_policy_line(&taken, &from));
                policies.push(taken);
            }
        }
        Ok(policies)
    }
}
