// SPDX-License-Identifier: MIT
//! Which parameters are a Wing's own, slot by slot, and which of them
//! something else uses (mitcad#7196): an edit of the wing's sections that
//! changes a value leaves nothing else changed (`features/wing/sections/`).

use std::collections::BTreeSet;

use super::DocState;
use crate::features::FeatureDef;
use crate::features::wing::sections::Stored;
use crate::ids::FeatureUid;
use crate::parameters::ParamId;

impl DocState {
    /// What the Wing `uid` has of its own; nothing for another feature. A
    /// parameter is used outside by another feature, by the expression of a
    /// parameter that is in no slot of the wing, and by all that
    /// [`DocState::parameter_users`] names beside those.
    pub fn wing_slots(&self, uid: FeatureUid) -> Stored {
        let mut stored = Stored::default();
        let Some(FeatureDef::Wing(def)) = self.entry(uid).map(|entry| &entry.def) else {
            return stored;
        };
        let _ = def.map_params(&mut |slot, id: &ParamId| {
            if self.parameters.owner(*id) == Some(uid) {
                stored.slots.insert(slot.to_owned(), *id);
            }
            Ok::<(), String>(())
        });
        let own: BTreeSet<ParamId> = stored.slots.values().copied().collect();
        let mut used: BTreeSet<ParamId> = self
            .features
            .iter()
            .filter(|feature| feature.uid != uid)
            .flat_map(|feature| feature.def.params())
            .collect();
        used.extend(self.binding_param_ids());
        used.extend(self.form_param_ids());
        used.extend(self.explode_param_ids());
        used.extend(self.stored_parameter_ids());
        let machined = self.cam.parameter_names();
        let elsewhere = |id: ParamId| {
            let name = self.parameters.name(id);
            machined.contains(&name)
                || self.drawing_reads_parameter(&name)
                || !self.configurations.rules_using(&name).is_empty()
                || self.configurations.is_option(&name)
                || self.configurations.parameters.contains(&name)
        };
        let in_formulas = |id: ParamId| {
            let users = self.parameters.table().dependents(id);
            users.iter().any(|user| !own.contains(user))
        };
        stored.used_outside = own
            .iter()
            .copied()
            .filter(|id| used.contains(id) || in_formulas(*id) || elsewhere(*id))
            .collect();
        stored
    }
}
