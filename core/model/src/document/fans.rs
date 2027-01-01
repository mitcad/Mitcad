// SPDX-License-Identifier: MIT
//! Fans in the document (mitcad#8138, `features/fan.rs`): what one is
//! ([`Document::fan_report`], the previewed one's [`Document::preview_fan`])
//! and the names of its bodies. Its blades are read as a Propeller's
//! (`propellers.rs`).

use super::propellers::frame;
use super::{DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::features::fan::report::{FanReport, report};
use crate::features::fan::{FanDef, FanPart};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::Parameters;

/// The definition's values; an error where a parameter has none.
pub(super) fn values(def: &FanDef, params: &Parameters) -> Result<FanDef<f64>, String> {
    def.map_params(&mut |_, id| {
        params
            .value(*id)
            .ok_or_else(|| format!("{} has no value", params.name(*id)))
    })
}

/// What a fan's body is called while nobody named it.
pub(super) fn part_name(state: &DocState, uid: BodyUid) -> Option<&'static str> {
    let FeatureDef::Fan(_) = &state.entry(uid.feature)?.def else {
        return None;
    };
    FanPart::ALL
        .into_iter()
        .find(|part| part.index() == uid.index)
        .map(|part| match part {
            FanPart::Rotor => "Rotor",
            FanPart::Housing => "Housing",
            FanPart::Lid => "Lid",
        })
}

impl<K: Kernel> Document<K> {
    /// What the fan `uid` is by its values now: where it is in its
    /// component, when it has a result.
    pub fn fan_report(&self, uid: FeatureUid) -> Result<FanReport, ModelError> {
        let feature = self
            .feature(uid)
            .ok_or_else(|| invalid(format!("no feature {uid}")))?;
        let FeatureDef::Fan(def) = &feature.def else {
            return Err(invalid(format!("{} is not a Fan", feature.name)));
        };
        let values = values(def, self.parameters()).map_err(invalid)?;
        report(&values, frame(&self.result, uid).as_ref()).map_err(invalid)
    }

    /// [`Self::fan_report`] of the previewed feature (a previewed
    /// `add_feature` or `edit_feature` of a Fan); None for another feature or
    /// a definition that makes no fan.
    pub fn preview_fan(&self) -> Option<FanReport> {
        let preview = self.preview.as_ref()?;
        let FeatureDef::Fan(def) = &preview.state.entry(preview.uid)?.def else {
            return None;
        };
        let values = values(def, &preview.state.parameters).ok()?;
        report(&values, frame(&preview.result, preview.uid).as_ref()).ok()
    }
}
