// SPDX-License-Identifier: MIT
//! A body's own grain direction (mitcad#4366): the way its wood grain
//! runs, a unit vector in the body's own coordinates (the component's
//! coordinates its shape is modelled in), kept with its other attributes
//! (`BodyAttributes::grain`, `bodies.rs`), saved with the design and undone
//! with it. It is a copy of a direction, not a link: the application turns
//! a picked edge or axis into it when the Appearance tool's OK is pressed,
//! and a later change of that edge or axis does not move it. It follows the
//! body where a Move/Copy or an Align turns it (mitcad#7673,
//! `body_directions.rs`).
//!
//! [`Document::body_grain`] (`build/part_info.rs`) gives it first, else a
//! Build panel's Grain; the `bodies` query, the views, the renders and the
//! exports lay textures along the grain by it (`appearance::grain_axes_along`).
//! Setting it recomputes nothing.

use super::{Document, ModelError, invalid};
use crate::ids::BodyUid;
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// A body's own grain direction as it is on the body at the marker, a
    /// unit vector in its coordinates; None without one (its faces' longest
    /// sides, or its Build panel's Grain).
    pub fn body_own_grain(&self, uid: BodyUid) -> Option<[f64; 3]> {
        let grain = self.state.body_attributes.get(&uid)?.grain?;
        Some(grain.shown(&self.body_turn(uid)))
    }

    /// Sets a body's grain direction (mitcad#4366): `along` (any length) in
    /// the body's own coordinates, as it lies at the marker, kept as a unit
    /// vector; None clears it.
    /// One undo step, `Set Grain Direction of Body1` or `Clear Grain
    /// Direction of Body1`, which recomputes nothing, unless nothing
    /// changes.
    pub fn set_body_grain(
        &mut self,
        uid: BodyUid,
        along: Option<[f64; 3]>,
    ) -> Result<(), ModelError> {
        let mut attributes = self.body_attributes(uid);
        match along {
            Some(direction) => {
                self.body_shape(uid).ok_or_else(|| {
                    invalid(format!("body {uid} does not exist at the timeline marker"))
                })?;
                let grain = self
                    .direction_to_keep(uid, direction, attributes.grain)
                    .ok_or_else(|| invalid("the grain direction must have a length"))?;
                attributes.grain = Some(grain);
            }
            None => attributes.grain = None,
        }
        let verb = if attributes.grain.is_some() {
            "Set Grain Direction of"
        } else {
            "Clear Grain Direction of"
        };
        self.set_attributes_with(uid, verb, attributes, false)
    }
}
