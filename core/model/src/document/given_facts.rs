// SPDX-License-Identifier: MIT
//! What a design gives the component it is inserted as, beside its
//! geometry: its purchased items as rows (mitcad#2941,
//! `purchased_items.rs`) and its flow data, evaluated (mitcad#7193,
//! `flow_data.rs`). They go together wherever a design is read for a
//! component: an insert, a link read again, a library part's other version
//! or size, Replace with a Link.

use super::{DocState, PurchasedRow};
use crate::assembly::{ComponentDef, ExternalLink};
use crate::flow_data::FlowBlock;
use crate::ids::ComponentUid;

/// The facts of a design for one component.
#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GivenFacts {
    /// Purchased items, per placement of the component.
    pub rows: Vec<PurchasedRow>,
    /// The flow data, evaluated.
    pub flow: Option<FlowBlock>,
}

/// What a link's component takes: the component and its facts.
pub(super) type StaleFacts = (ComponentUid, GivenFacts);

impl GivenFacts {
    /// Whether `component` has these facts.
    fn are_those_of(&self, component: &ComponentDef) -> bool {
        component.purchased == self.rows && component.flow == self.flow
    }
}

impl ComponentDef {
    /// Takes what its design gives it, in place of what it had.
    #[doc(hidden)]
    pub fn take_given(&mut self, given: GivenFacts) {
        self.purchased = given.rows;
        self.flow = given.flow;
    }

    /// [`ComponentDef::take_given`] for a copy with its history, which may
    /// have brought the flow data as written, following the parameters
    /// copied with it: those stay.
    #[doc(hidden)]
    pub fn take_given_copy(&mut self, given: GivenFacts) {
        self.purchased = given.rows;
        if self.flow.is_none() {
            self.flow = given.flow;
        }
    }
}

impl DocState {
    /// What an insert of this design without options gives the component
    /// standing for `from` ([`DocState::inserted_purchased_rows`],
    /// its flow data).
    #[doc(hidden)]
    pub fn inserted_facts(&self, from: ComponentUid) -> GivenFacts {
        GivenFacts {
            rows: self.inserted_purchased_rows(from),
            flow: self.inserted_flow(from),
        }
    }

    /// What this design gives a component that holds all of it as one base
    /// feature.
    pub(crate) fn whole_facts(&self) -> GivenFacts {
        GivenFacts {
            rows: self.all_purchased_rows(),
            flow: self.whole_flow(),
        }
    }

    /// What the component made for `component` of this design takes, linked
    /// with its components, or copied as its bodies.
    pub(crate) fn facts_of(&self, component: ComponentUid) -> GivenFacts {
        GivenFacts {
            rows: self.purchased_rows_of(component),
            flow: self.given_flow_of(component),
        }
    }

    /// The facts the link of `component` gives its components as `source`
    /// (the linked design as read for it: its file's, in its row and
    /// options) has them (mitcad#2950), as reading the link again gives
    /// them: linked as one base feature, the whole design's; linked with
    /// its components, the root's (with its one component's when it stands
    /// for that) of the linked component and each component's of the
    /// component made for it; chosen parts, the root none.
    pub(super) fn link_facts(
        component: ComponentUid,
        link: &ExternalLink,
        source: &DocState,
    ) -> Vec<StaleFacts> {
        let Some(tree) = &link.tree else {
            let facts = match link.parts {
                Some(_) => GivenFacts::default(),
                None => source.whole_facts(),
            };
            return vec![(component, facts)];
        };
        let root = match link.parts {
            Some(_) => GivenFacts::default(),
            None => source.inserted_facts(tree.top.map_or(ComponentUid::ROOT, |t| t.component)),
        };
        std::iter::once((component, root))
            .chain(
                tree.components
                    .iter()
                    .filter(|record| !record.gone)
                    .map(|record| (record.component, source.facts_of(record.source))),
            )
            .collect()
    }

    /// [`DocState::link_facts`] where they differ from what the components
    /// keep (mitcad#2950): a link saved before its components kept them
    /// takes them when its unchanged file is read on opening. Empty when
    /// every one has them.
    pub(super) fn stale_facts(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
        source: &DocState,
    ) -> Vec<StaleFacts> {
        Self::link_facts(component, link, source)
            .into_iter()
            .filter(|(c, facts)| {
                self.assembly
                    .component(*c)
                    .is_some_and(|def| !facts.are_those_of(def))
            })
            .collect()
    }

    /// Whether a link's components keep any such facts now.
    pub(super) fn link_keeps_facts(&self, component: ComponentUid, link: &ExternalLink) -> bool {
        let tree = link
            .tree
            .iter()
            .flat_map(|t| t.components.iter().map(|r| r.component));
        std::iter::once(component).chain(tree).any(|c| {
            self.assembly
                .component(c)
                .is_some_and(|def| !GivenFacts::default().are_those_of(def))
        })
    }

    /// Gives components the facts [`DocState::stale_facts`] found.
    pub(super) fn take_facts(&mut self, facts: Vec<StaleFacts>) {
        for (component, facts) in facts {
            if let Some(def) = self.assembly.component_mut(component) {
                def.take_given(facts);
            }
        }
    }

    /// The line that says what `component` takes with `facts` from the
    /// design `from`; None when it takes nothing.
    pub(super) fn facts_taken(
        &self,
        component: ComponentUid,
        facts: &[StaleFacts],
        from: &str,
    ) -> Option<String> {
        let changed = |of: &dyn Fn(&ComponentDef, &GivenFacts) -> bool| {
            facts.iter().any(|(c, facts)| {
                self.assembly
                    .component(*c)
                    .is_some_and(|def| of(def, facts))
            })
        };
        let rows = changed(&|def, facts| def.purchased != facts.rows);
        let flow = changed(&|def, facts| def.flow != facts.flow);
        let name = self.assembly.name(component);
        match (rows, flow) {
            (true, true) => Some(format!(
                "{name} takes the purchased items and the flow data of {from}"
            )),
            (true, false) => Some(format!("{name} takes the purchased items of {from}")),
            (false, true) => Some(format!("{name} takes the flow data of {from}")),
            (false, false) => None,
        }
    }
}
