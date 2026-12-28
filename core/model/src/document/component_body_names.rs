// SPDX-License-Identifier: MIT
//! A named component's first body takes the component's name when a
//! modelling command makes it, and keeps following the component's renames
//! (mitcad#5791, a follow-up of mitcad#291).
//!
//! New Component named Bracket, then Sketch and Extrude in it: the body is
//! Bracket, not `Body1`. Only a body that would get a generated `Body<n>`
//! and is its component's only body takes the name, and only after a
//! command that adds or edits a modelling feature
//! ([`Document::naming_bodies_after_components`]): opening a design,
//! Recompute All, Update Link, an import, a link and a derived part name
//! their bodies as before, and a copied component's keep the names given
//! to them (`copy/kept.rs`, mitcad#6935). The name is stored within
//! the command, so its undo takes it away with the body.

use std::collections::BTreeMap;

use super::Document;
use super::components::is_default_body_name;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// Runs an api command; with `on` (one that adds or edits a modelling
    /// feature, the api's `add_feature` and `edit_feature`) a body it makes
    /// as the only body of a named component takes the component's name
    /// (mitcad#5791). A command run within another follows the outer one
    /// (Casework's boxes, a generator's features): only the user's own
    /// `add_feature` names its body so. Afterwards new bodies take
    /// `Body<n>` again.
    pub fn naming_bodies_after_components<T>(
        &mut self,
        on: bool,
        command: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = self.name_bodies_after_components;
        self.name_bodies_after_components = Some(before.unwrap_or(on));
        let out = command(self);
        self.name_bodies_after_components = before;
        out
    }

    /// Gives the new bodies in `names` (the display names, those not stored
    /// yet) that got a generated `Body<n>` and are the only body of a named
    /// component that name instead, while no other body has it. Only
    /// within [`Document::naming_bodies_after_components`].
    pub(super) fn give_component_names(&self, names: &mut BTreeMap<BodyUid, String>) {
        if self.name_bodies_after_components != Some(true) {
            return;
        }
        let stored = &self.state.body_names;
        let new: Vec<BodyUid> = names
            .iter()
            .filter(|(uid, name)| !stored.contains_key(*uid) && is_default_body_name(name))
            .map(|(uid, _)| *uid)
            .collect();
        for body in new {
            let Some(&component) = self.result.owners.get(&body) else {
                continue;
            };
            if self.result.bodies_of(component) != [body] {
                continue;
            }
            let Some(name) = self.component_name_for_body(component, body) else {
                continue;
            };
            if names.iter().any(|(other, n)| *other != body && *n == name) {
                continue;
            }
            names.insert(body, name);
        }
    }

    /// The name of `component` its new body `body` takes: None for the
    /// root, a default `Component<n>` (mitcad#291 names the body when the
    /// component gets a name), a name given by a formula (mitcad#3861), a
    /// linked component or one of a linked design, a library part, the
    /// assembly around a design edited in place, and a body a Base feature
    /// (an import, a linked design's body) or a derived part made.
    fn component_name_for_body(&self, component: ComponentUid, body: BodyUid) -> Option<String> {
        if component.is_root() || self.state.name_formulas.components.contains_key(&component) {
            return None;
        }
        let assembly = &self.state.assembly;
        let def = assembly.component(component)?;
        if def.link.is_some()
            || def.library.is_some()
            || def.in_place
            || assembly.linked_in(component).is_some()
            || def.name.trim().is_empty()
            || is_default_component_name(&def.name)
        {
            return None;
        }
        let made_by = self.state.entry(body.feature)?;
        if matches!(
            made_by.def,
            FeatureDef::Base(_) | FeatureDef::DerivedPart(_)
        ) {
            return None;
        }
        Some(def.name.clone())
    }

    /// Whether a component's rename takes `body`, its only body, along
    /// because the body is named as the component is now (mitcad#5791):
    /// not when a formula names the body or the component is linked.
    pub(super) fn body_follows_component_name(
        &self,
        component: ComponentUid,
        body: BodyUid,
        body_name: &str,
    ) -> bool {
        let assembly = &self.state.assembly;
        body_name == assembly.name(component)
            && !self.state.name_formulas.bodies.contains_key(&body)
            && !assembly
                .component(component)
                .is_some_and(|c| c.link.is_some())
            && assembly.linked_in(component).is_none()
    }
}

/// Whether a component name is a generated one, `Component<n>`
/// (`Assembly::create`).
fn is_default_component_name(name: &str) -> bool {
    name.strip_prefix("Component")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::is_default_component_name;

    #[test]
    fn default_component_names_are_component_and_a_number() {
        assert!(is_default_component_name("Component1"));
        assert!(is_default_component_name("Component12"));
        assert!(!is_default_component_name("Component"));
        assert!(!is_default_component_name("Component 1"));
        assert!(!is_default_component_name("Bracket"));
        assert!(!is_default_component_name("Component1a"));
    }
}
