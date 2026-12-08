// SPDX-License-Identifier: MIT
//! The names of a linked design's bodies (mitcad#3623).
//!
//! A component inserted linked from a file holds the design's shown bodies
//! in a base feature, each with the name it has in the design
//! (`BaseBody::name`). The Browser shows each of them by that name: it is
//! given to the body when the link is made, also to the bodies of the
//! components of a design linked with them (mitcad#2209), in its options
//! (mitcad#2695) or as chosen parts of it (mitcad#2130). A generated name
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

use std::collections::{BTreeMap, BTreeSet};

use super::DocState;
use crate::assembly::ExternalLink;
use crate::features::{BaseBody, FeatureDef};
use crate::ids::{BodyUid, FeatureUid};

/// The name a linked body takes from its design: its name there, unless
/// none or a generated one.
fn given_name(body: &BaseBody) -> Option<&str> {
    body.name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !super::components::is_default_body_name(name))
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
        let Some(component) = self.entry(feature).map(|f| f.component) else {
            return;
        };
        let was: BTreeMap<u32, &str> = before
            .iter()
            .zip(0u32..)
            .filter_map(|(b, i)| Some((b.number.unwrap_or(i), given_name(b)?)))
            .collect();
        let mut taken = BTreeSet::new();
        let mut follow = Vec::new();
        for (body, i) in after.iter().zip(0u32..) {
            let uid = BodyUid::new(feature, body.number.unwrap_or(i));
            let current = self.body_names.get(&uid);
            let follows = current.is_none_or(|name| {
                super::components::is_default_body_name(name)
                    || was
                        .get(&uid.index)
                        .is_some_and(|w| super::linked_looks::numbered_from(name, w))
            });
            match (follows, given_name(body)) {
                (true, Some(name)) => follow.push((uid, name.to_owned())),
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
