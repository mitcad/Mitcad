// SPDX-License-Identifier: MIT
//! The names of a linked design's bodies (mitcad#3623).
//!
//! A component inserted linked from a file holds the design's shown bodies
//! in a base feature, each with the name it has in the design
//! (`BaseBody::name`). The Browser shows each of them by that name: it is
//! given to the body when the link is made, also to the bodies of the
//! components of a design linked with them (mitcad#2209), in its options
//! (mitcad#2695) or as chosen parts of it (mitcad#2130), and to the bodies
//! of a component replaced by a link (mitcad#7723). A generated name
//! of the design (`Body<n>`) is not given: the body gets one of this
//! design's own, as every unnamed body does.
//!
//! Names are unique within a component (`Document::rename_body`,
//! mitcad#1802): a name another body of the component already has gets
//! the next numbered name, `Louver (2)` (as an imported design's bodies
//! are named, `exchange::unique_name`). The bodies of two components, two
//! links of one design among them, may share their names.
//!
//! When the link is read again (Update Link, Update All Links, other
//! chosen parts), a body whose name is still the one its design gave it
//! (or a numbered name of it), a generated name or none takes the name the
//! design gives it now; a name given to it in this design by hand stays.
//! A link saved before its bodies took their names (the bodies show
//! generated names while the design names them) is read again once by the
//! next Update Link or Update All Links even when its file is unchanged,
//! so that they take them, and their looks with them (mitcad#3623).
//!
//! A component linked with options or in a row (mitcad#801) is made by a
//! derived part, which evaluates the design and says the names its bodies
//! have there (`Extras::source_names`). After every recompute its bodies
//! take them by the same rules, in the undo step of the edit
//! ([`DocState::follow_part_names`], mitcad#6286): on insert, when its
//! row or values change, when a parameter one of its values uses changes
//! and when its file is read again. The link records the names given
//! (`LinkLook::name`), by the bodies' numbers. A library part's only body
//! is named by the part's designation, as when it is linked without
//! options.

use std::collections::{BTreeMap, BTreeSet};

use super::DocState;
use crate::assembly::{ComponentDef, ExternalLink, LinkLook};
use crate::features::{BaseBody, FeatureDef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::recompute::Recomputed;

/// The name a linked body takes from its design: its name there, unless
/// none or a generated one.
fn given_name(body: &BaseBody) -> Option<&str> {
    body.name.as_deref().and_then(own_name)
}

/// A name a design gives a body, unless it is empty or a generated one.
pub(super) fn own_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (!name.is_empty() && !super::components::is_default_body_name(name)).then_some(name)
}

/// Whether a body's name `current` still follows its design: none, a
/// generated one, or the name the design gave it before (`was`, or a
/// numbered name of it).
fn follows_design(current: Option<&String>, was: Option<&str>) -> bool {
    current.is_none_or(|name| {
        super::components::is_default_body_name(name)
            || was.is_some_and(|was| super::linked_looks::numbered_from(name, was))
    })
}

impl DocState {
    /// The bodies `after` of the linked base feature `feature` (that
    /// replace `before`, empty for a new link) take the names their design
    /// gives them (see the module): each whose name follows the design, a
    /// name made unique within its component.
    pub(super) fn give_linked_names(
        &mut self,
        feature: FeatureUid,
        before: &[BaseBody],
        after: &[BaseBody],
    ) {
        let named = |bodies: &[BaseBody]| -> Vec<(u32, Option<String>)> {
            bodies
                .iter()
                .zip(0u32..)
                .map(|(b, i)| (b.number.unwrap_or(i), given_name(b).map(str::to_owned)))
                .collect()
        };
        self.take_given_names(feature, &named(before), &named(after));
    }

    /// The bodies of the feature `feature` numbered as in `after` take the
    /// names given there, those whose name follows the design (`before`:
    /// the names given to the numbers before), each made unique within its
    /// component.
    fn take_given_names(
        &mut self,
        feature: FeatureUid,
        before: &[(u32, Option<String>)],
        after: &[(u32, Option<String>)],
    ) {
        let Some(component) = self.entry(feature).map(|f| f.component) else {
            return;
        };
        let was: BTreeMap<u32, &str> = before
            .iter()
            .filter_map(|(number, name)| Some((*number, name.as_deref()?)))
            .collect();
        let mut taken = BTreeSet::new();
        let mut follow = Vec::new();
        for (number, given) in after {
            let uid = BodyUid::new(feature, *number);
            let current = self.body_names.get(&uid);
            let follows = follows_design(current, was.get(number).copied());
            match (follows, given) {
                (true, Some(name)) => follow.push((uid, name.clone())),
                _ => taken.extend(current.cloned()),
            }
        }
        // The names of the component's bodies of other features (one of
        // this feature no longer there has no name to keep).
        for (uid, name) in &self.body_names {
            if uid.feature != feature
                && self
                    .entry(uid.feature)
                    .is_some_and(|f| f.component == component)
            {
                taken.insert(name.clone());
            }
        }
        for (uid, name) in follow {
            let name = crate::exchange::unique_name(&name, &mut taken);
            self.body_names.insert(uid, name);
        }
    }

    /// The bodies of a new link's base feature `feature` take the names
    /// their design gives them ([`DocState::give_linked_names`]).
    pub(super) fn give_new_link_names(&mut self, feature: FeatureUid) {
        let bodies = match self.entry(feature).map(|f| &f.def) {
            Some(FeatureDef::Base(base)) => base.bodies.clone(),
            _ => return,
        };
        self.give_linked_names(feature, &[], &bodies);
    }

    /// The bodies of every component linked with options or in a row take
    /// the names its design gives them in `result`, the evaluation of this
    /// state (mitcad#6286, see the module): each whose name follows the
    /// design. One the design gives no name of its own any more gets a
    /// generated one. A part that failed or was not evaluated leaves its
    /// bodies' names. BUILD's parts are not linked designs.
    pub(super) fn follow_part_names<S>(&mut self, result: &mut Recomputed<S>) {
        // The parts by feature, found in one pass through the results.
        let linked: BTreeMap<FeatureUid, (&ComponentDef, &ExternalLink)> = self
            .assembly
            .components
            .iter()
            .filter(|c| c.build.is_none())
            .filter_map(|c| {
                let link = c.link.as_ref()?;
                matches!(self.entry(link.feature)?.def, FeatureDef::DerivedPart(_))
                    .then_some((link.feature, (c, link)))
            })
            .collect();
        if linked.is_empty() {
            return;
        }
        let mut changed: Vec<(ComponentUid, FeatureUid, Vec<Option<String>>)> = Vec::new();
        for r in &result.results {
            let (Some(&(c, link)), Some(output)) = (linked.get(&r.uid), &r.output) else {
                continue;
            };
            let recorded = |i: usize| link.given.get(i).and_then(|look| look.name.as_ref());
            // A number that has no body now (mitcad#6305) keeps the name the
            // design gave the body it waits for.
            let away = |i: usize| {
                output
                    .extras
                    .source_bodies
                    .get(i)
                    .is_some_and(String::is_empty)
            };
            let mut names: Vec<Option<String>> = output
                .extras
                .source_names
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    if away(i) {
                        recorded(i).cloned()
                    } else {
                        own_name(name).map(str::to_owned)
                    }
                })
                .collect();
            // A library part of one body goes by its designation, as one
            // linked without options (`Document::insert_library`); a part
            // of a design of several parts keeps its bodies' names.
            if let Some(library) = &c.library
                && library.part.is_none()
                && let Some(designation) = own_name(&library.designation)
            {
                let mut shown = (0..names.len()).filter(|i| !away(*i));
                if let (Some(only), None) = (shown.next(), shown.next()) {
                    names[only] = Some(designation.to_owned());
                }
            }
            if names
                .iter()
                .enumerate()
                .any(|(i, name)| recorded(i) != name.as_ref())
            {
                changed.push((c.uid, r.uid, names));
            }
        }
        if changed.is_empty() {
            return;
        }
        let assembly = self.assembly.clone();
        for (component, part, names) in changed {
            let numbered = |names: Vec<Option<String>>| -> Vec<(u32, Option<String>)> {
                (0u32..).zip(names).collect()
            };
            let before = numbered(
                self.assembly
                    .component(component)
                    .and_then(|c| c.link.as_ref())
                    .map(|l| l.given.iter().map(|look| look.name.clone()).collect())
                    .unwrap_or_default(),
            );
            let after = numbered(names);
            // One without a name in the design now loses the name of the
            // body its number stood for.
            for ((number, was), (_, now)) in before.iter().zip(&after) {
                let uid = BodyUid::new(part, *number);
                if now.is_none()
                    && was.is_some()
                    && follows_design(self.body_names.get(&uid), was.as_deref())
                {
                    self.body_names.remove(&uid);
                }
            }
            self.take_given_names(part, &before, &after);
            let Some(link) = self
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            else {
                continue;
            };
            if link.given.len() < after.len() {
                link.given.resize_with(after.len(), LinkLook::default);
            }
            for (look, (_, name)) in link.given.iter_mut().zip(after) {
                look.name = name;
            }
        }
        // Names are nothing evaluation reads: the results are those of the
        // assembly with them.
        result.take_alike_assembly(&assembly, &self.assembly);
    }

    /// Whether a linked base feature's body shows a generated name, or
    /// none, where its design gives it one: a link saved before its bodies
    /// took their names (mitcad#3623), read again once.
    fn names_wanted(&self, feature: FeatureUid) -> bool {
        let Some(FeatureDef::Base(base)) = self.entry(feature).map(|f| &f.def) else {
            return false;
        };
        base.bodies.iter().zip(0u32..).any(|(body, i)| {
            given_name(body).is_some()
                && self
                    .body_names
                    .get(&BodyUid::new(feature, body.number.unwrap_or(i)))
                    .is_none_or(|name| super::components::is_default_body_name(name))
        })
    }

    /// Whether the bodies of `link` (its own, and those of the components
    /// of a design linked with them) are to take the names their design
    /// gives them ([`DocState::names_wanted`]). A link shown by its
    /// envelope has none to take.
    pub(super) fn link_names_wanted(&self, link: &ExternalLink) -> bool {
        if link.envelope.is_some() {
            return false;
        }
        self.names_wanted(link.feature)
            || link.tree.as_ref().is_some_and(|tree| {
                tree.components
                    .iter()
                    .any(|c| !c.gone && self.names_wanted(c.feature))
            })
    }
}
