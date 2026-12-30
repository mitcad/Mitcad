// SPDX-License-Identifier: MIT
//! New bodies made from a body (mitcad#3103): the copies of a Rectangular,
//! Circular or Path Pattern of bodies and of a Mirror of bodies, the
//! copies of Move/Copy with Copy, and the pieces a split, a cut or a
//! combine makes of a body besides the one that keeps its id. Each
//! feature's result records the body each of its new bodies was made from
//! ([`crate::features::FeatureOutput::made_from`]).
//!
//! A body's material and appearance are stored by its id
//! ([`super::BodyAttributes`]); a new body has none of its own. Until it
//! gets one, it takes the body it was made from, live: a later change of
//! that body's material or appearance changes the copies too, and a copy of
//! a copy follows the chain back. The two are taken one by one: a copy
//! given a material of its own keeps following its source's appearance
//! until it gets one (a material set with the material's appearance gives
//! it one), and the other way round. Nothing is copied into the copies'
//! attributes, so they stay what the user set: clearing a copy's own
//! material makes it take its source's again.

use std::collections::BTreeMap;

use super::{Document, PrintDown, PrintOrientation};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::material::Material;
use crate::recompute::Recomputed;

/// The body and the bodies it was made from by `from` (one step back),
/// nearest first, each at most once.
fn chain_of(uid: BodyUid, from: impl Fn(BodyUid) -> Option<BodyUid>) -> Vec<BodyUid> {
    let mut chain = vec![uid];
    let mut at = uid;
    while let Some(next) = from(at).filter(|next| *next != at) {
        if chain.contains(&next) {
            break;
        }
        chain.push(next);
        at = next;
    }
    chain
}

/// The body each new body of an evaluated design was made from
/// (mitcad#3103), from all its features' results: what a linked design's
/// copies take their look from when the design is read into another one
/// (mitcad#3623, `linked_looks.rs`).
pub(super) fn made_from_map<S>(result: &Recomputed<S>) -> BTreeMap<BodyUid, BodyUid> {
    result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| output.made_from.iter())
        .filter(|(uid, from)| uid != from)
        .map(|(uid, from)| (*uid, *from))
        .collect()
}

/// The body and the bodies it was made from in `made` (as
/// [`made_from_map`] gives them), nearest first.
pub(super) fn made_chain_in(made: &BTreeMap<BodyUid, BodyUid>, uid: BodyUid) -> Vec<BodyUid> {
    chain_of(uid, |at| made.get(&at).copied())
}

impl<K: Kernel> Document<K> {
    /// The body a body was made from by the feature that made it (a
    /// pattern's copy: the body it copies; a piece of a split: the body
    /// split), as the last recompute found it; None for a body made
    /// otherwise.
    pub fn made_from(&self, uid: BodyUid) -> Option<BodyUid> {
        self.feature_result(uid.feature)?
            .output
            .as_ref()?
            .made_from
            .get(&uid)
            .copied()
            .filter(|from| *from != uid)
    }

    /// The body and the bodies it was made from, nearest first (each at
    /// most once).
    pub(super) fn made_chain(&self, uid: BodyUid) -> Vec<BodyUid> {
        chain_of(uid, |at| self.made_from(at))
    }

    /// The body whose material a body is made of when no component's
    /// default decides it: itself when it names an existing material, else
    /// the nearest body it was made from that names one.
    pub fn material_holder(&self, uid: BodyUid) -> Option<BodyUid> {
        self.made_chain(uid)
            .into_iter()
            .find(|b| self.named_material(*b).is_some())
    }

    /// The material a body names itself, when it exists, else the one the
    /// Wing Structure that made it gives it (mitcad#7196).
    fn named_material(&self, uid: BodyUid) -> Option<&Material> {
        self.state
            .body_attributes
            .get(&uid)
            .and_then(|a| a.material.as_deref())
            .and_then(|id| self.material(id))
            .or_else(|| self.structure_material(uid))
    }

    /// The material a body takes from the bodies it was made from, its own
    /// left out: what it is made of once its own material is cleared, when
    /// one of them names one.
    pub(super) fn made_from_material(&self, uid: BodyUid) -> Option<&Material> {
        self.made_from_material_holder(uid)
            .and_then(|holder| self.named_material(holder))
    }

    /// The body whose material a body takes once its own is cleared: the
    /// nearest body it was made from that names one (the Material tool's
    /// Default names that material, mitcad#3158); None when none does.
    pub fn made_from_material_holder(&self, uid: BodyUid) -> Option<BodyUid> {
        self.made_chain(uid)
            .into_iter()
            .skip(1)
            .find(|b| self.named_material(*b).is_some())
    }

    /// The material a body is made of by itself or by a body it was made
    /// from ([`Self::material_holder`]).
    pub(super) fn body_own_or_made_material(&self, uid: BodyUid) -> Option<&Material> {
        self.material_holder(uid)
            .and_then(|holder| self.named_material(holder))
    }

    /// A body's attributes with the material and the appearance it takes
    /// from the bodies it was made from written as its own, and its
    /// directions as they are on it at the marker, a direction down that a
    /// piece of a Split for the print bed takes from the body that was
    /// split among them (mitcad#7680): for a copy
    /// that leaves the feature that made it behind (pasted as bodies,
    /// frozen into a base feature), which no longer knows its source.
    #[doc(hidden)]
    pub fn body_attributes_made_own(&self, uid: BodyUid) -> super::BodyAttributes {
        let mut attributes = self.body_attributes(uid);
        if attributes.material.is_none() {
            attributes.material = self
                .body_own_or_made_material(uid)
                .map(|material| material.id.clone());
        }
        if attributes.appearance.is_none() {
            attributes.appearance = self.body_appearance(uid).map(str::to_owned);
        }
        // The faces that show the look of the body they came from
        // (mitcad#5759) keep it as their own.
        for kept in self.kept_face_looks(uid) {
            attributes
                .face_appearances
                .entry(kept.face)
                .or_insert(kept.appearance);
        }
        // The directions as they are on it now (mitcad#7673): the copy has
        // none of the moves that turned them.
        self.directions_made_own(uid, &mut attributes);
        // A piece's from the body that was split, already as it is on the
        // piece at the marker (mitcad#7680): the copy is no piece.
        if attributes.print_bed_face.is_none()
            && attributes.print_down.is_none()
            && let Some(PrintOrientation::Down(down)) = self.print_orientation(uid)
        {
            attributes.print_down = PrintDown::of(down);
        }
        // The relief of its print (mitcad#6169), its faces by the names
        // they have on this body, with what their features are.
        if let Some(print) = self.placed_print_appearance(uid) {
            attributes.print_appearance = Some(print.own());
        }
        attributes
    }

    /// The material and the appearance that a body has by itself or from the
    /// body it was made from, as a link of a design with this body reads
    /// them (`linked_looks.rs#source_look`, mitcad#7688), the material that a
    /// Wing Structure gives its rib or spar among them (mitcad#7693). None
    /// for one that the design does not know.
    pub(super) fn own_looks(&self, uid: BodyUid) -> (Option<String>, Option<String>) {
        let material = self
            .body_own_or_made_material(uid)
            .map(|material| material.id.clone());
        let appearance = self
            .body_appearance(uid)
            .filter(|id| self.state.look(id).is_some())
            .map(str::to_owned);
        (material, appearance)
    }

    /// The material and the appearance that a body without a material of its
    /// own takes from the components that the occurrences `below` place, as
    /// a link of a design that holds them reads them
    /// (`linked_looks.rs#source_look`, mitcad#7694): the default material of
    /// the nearest one that has one, and the appearance chosen with it where
    /// the body has none of its own. None for a body with a material.
    pub(super) fn default_looks(
        &self,
        uid: BodyUid,
        below: &[OccurrenceUid],
    ) -> (Option<String>, Option<String>) {
        if self.material_holder(uid).is_some() {
            return (None, None);
        }
        let found = self
            .path_components_up(below)
            .into_iter()
            .find_map(|component| {
                let id = self.component_material(component)?;
                self.material(id).map(|m| (component, m.id.clone()))
            });
        let Some((component, material)) = found else {
            return (None, None);
        };
        let appearance = self
            .component_appearance(component)
            .filter(|id| self.body_appearance(uid).is_none() && self.state.look(id).is_some())
            .map(str::to_owned);
        (Some(material), appearance)
    }

    /// The body whose appearance a body takes once its own is cleared:
    /// the nearest body it was made from that has one (the Appearance
    /// tool's Default, mitcad#3158); None when none has.
    pub fn made_from_appearance_holder(&self, uid: BodyUid) -> Option<BodyUid> {
        self.made_chain(uid).into_iter().skip(1).find(|b| {
            self.state
                .body_attributes
                .get(b)
                .is_some_and(|a| a.appearance.is_some())
        })
    }

    /// A body's appearance id: its own, else that of the nearest body it
    /// was made from that has one; None for the look of its material.
    pub fn body_appearance(&self, uid: BodyUid) -> Option<&str> {
        self.made_chain(uid).into_iter().find_map(|b| {
            self.state
                .body_attributes
                .get(&b)
                .and_then(|a| a.appearance.as_deref())
        })
    }
}
