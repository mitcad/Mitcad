// SPDX-License-Identifier: MIT
//! Which parameters a sketch's dimensions only use (mitcad#7410): a
//! dimension whose value is a parameter's name alone has that parameter's
//! id for its value ([`crate::values::resolve_value`]) and no expression of
//! its own, so that the parameter's expression (`20 mm`) reads as if the
//! number had been typed for the dimension.
//!
//! A parameter is one a dimension is linked to when
//! - it is not the sketch's own: a user parameter, or another feature's;
//! - it is a driven dimension's reference; or
//! - it is the sketch's own and more than one of the sketch's values has
//!   it. Which of them it was made for is not stored, so each counts.
//!
//! An offset's distance is one value, however many dimensions hold it
//! ([`crate::offset_labels`]). A name tells nothing: every parameter has
//! one, and a dimension's own can be renamed.

use std::collections::{BTreeMap, BTreeSet};

use super::ConstraintUid;
use super::def::SketchDef;
use super::offset_labels::{OffsetLabel, group_of};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};

/// What has a parameter for its value.
#[derive(Debug, Clone, PartialEq, Eq)]
enum User {
    /// An offset, by all of its distance dimensions.
    Offset(ConstraintUid),
    /// Any other value, by its slot.
    Slot(String),
}

/// The parameters among the values of `def`, the sketch `owner`, that a
/// dimension having one is linked to ([module docs](self)). `labels`: its
/// [`crate::offset_labels::offset_labels`].
pub fn linked_parameters(
    def: &SketchDef,
    params: &Parameters,
    owner: FeatureUid,
    labels: &BTreeMap<ConstraintUid, OffsetLabel>,
) -> BTreeSet<ParamId> {
    // The slots that are an offset's distance, with that offset.
    let mut distances: BTreeMap<String, ConstraintUid> = BTreeMap::new();
    for d in &def.dimensions {
        if let Some(label) = labels.get(&d.id) {
            distances.insert(d.slot(), label.offset);
        }
    }
    for o in &def.offsets {
        distances.insert(o.slot(), group_of(o, &def.offsets));
    }
    let mut linked = BTreeSet::new();
    // The first user of each of the sketch's own parameters.
    let mut first: BTreeMap<ParamId, User> = BTreeMap::new();
    def.visit_params(&mut |slot, id| {
        if params.owner(*id) != Some(owner) || params.is_reference(*id) {
            linked.insert(*id);
            return;
        }
        let user = match distances.get(slot) {
            Some(offset) => User::Offset(*offset),
            None => User::Slot(slot.to_owned()),
        };
        match first.get(id) {
            Some(other) if *other != user => {
                linked.insert(*id);
            }
            Some(_) => {}
            None => {
                first.insert(*id, user);
            }
        }
    });
    linked
}
