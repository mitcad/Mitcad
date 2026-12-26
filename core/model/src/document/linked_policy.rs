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

use super::link_tree::{single_component, top_now};
use super::{DocState, Document};
use crate::assembly::ExternalLink;
use crate::build::SourceId;
use crate::features::FeatureDef;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::policy::Policy;

/// The policies linked components take from their designs, by component.
pub(super) type LinkedPolicies = Vec<(ComponentUid, Policy)>;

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

/// The policy `component` takes now that `source`, the design `link`
/// names, was read. None: the policy it has stays, as the design is the one
/// it took its policy from (not `changed` since).
pub(super) fn policy_to_take(
    source: &DocState,
    component: ComponentUid,
    link: &ExternalLink,
    changed: bool,
) -> Option<(ComponentUid, Policy)> {
    if link.board.is_some() || (link.policy && !changed) {
        return None;
    }
    Some((component, design_policy(source, link)))
}

impl DocState {
    /// The linked components take the policies of their designs, and their
    /// links record it; one no longer there or no longer linked takes none.
    pub(super) fn take_linked_policies(
        &mut self,
        policies: impl IntoIterator<Item = (ComponentUid, Policy)>,
    ) {
        for (component, policy) in policies {
            let Some(c) = self.assembly.component_mut(component) else {
                continue;
            };
            if let Some(link) = c.link.as_mut() {
                link.policy = true;
                c.policy = policy;
            }
        }
    }

    /// The components whose policy the `policies` change.
    pub(super) fn policies_changing(
        &self,
        policies: &[(ComponentUid, Policy)],
    ) -> Vec<ComponentUid> {
        policies
            .iter()
            .filter(|(c, policy)| self.assembly.policy(*c) != *policy)
            .map(|(c, _)| *c)
            .collect()
    }

    /// The line of a component that takes the policy of its unchanged
    /// design `from`, when it has another.
    pub(super) fn taken_policy_line(
        &self,
        (component, policy): (ComponentUid, Policy),
        from: &str,
    ) -> Option<String> {
        (self.assembly.policy(component) != policy).then(|| {
            format!(
                "{} takes the design policy of {from}",
                self.assembly.name(component)
            )
        })
    }

    /// The source a library part linked with options is made from (a
    /// derived part's, or that of one linked with its components).
    fn library_options_source(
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
    /// Library parts with options linked before they took their design's
    /// policy (part of `update_links`): each takes that of the source the
    /// design keeps for it, once. The other library parts are read from
    /// their libraries (`library_link_updates`).
    pub(super) fn options_library_policies(&self, messages: &mut Vec<String>) -> LinkedPolicies {
        let mut policies = Vec::new();
        for c in &self.state.assembly.components {
            let (Some(link), Some(library), None) = (&c.link, &c.library, &c.build) else {
                continue;
            };
            if link.policy {
                continue;
            }
            let Some(design) = self
                .state
                .library_options_source(c.uid, link)
                .and_then(|id| self.state.library_sources.get(id))
                .and_then(|source| source.state().ok())
            else {
                continue;
            };
            if let Some(taken) = policy_to_take(&design, c.uid, link, false) {
                let from = format!("{} {}", library.library, library.version_text());
                messages.extend(self.state.taken_policy_line(taken, &from));
                policies.push(taken);
            }
        }
        policies
    }
}
