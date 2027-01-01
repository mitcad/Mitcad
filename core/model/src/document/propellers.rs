// SPDX-License-Identifier: MIT
//! Propellers in the document (mitcad#7254, `features/propeller.rs`): what
//! one is ([`Document::propeller_report`], the previewed one's
//! [`Document::preview_propeller`]), a station with the values the blade has
//! somewhere, for one put in there, and the names of its bodies.

use super::{DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::features::propeller::report::{PropellerReport, SectionReport, report, section_at};
use crate::features::propeller::{MOUNT, PropellerDef, PropellerOutput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::Parameters;
use crate::recompute::Recomputed;
use crate::transform::Transform;

/// The definition's values; an error where a parameter has none.
fn values(def: &PropellerDef, params: &Parameters) -> Result<PropellerDef<f64>, String> {
    def.map_params(&mut |_, id| {
        params
            .value(*id)
            .ok_or_else(|| format!("{} has no value", params.name(*id)))
    })
}

/// The propeller of a feature with blades by its values: a Propeller, or the
/// blades of an axial or a ducted Fan (mitcad#8138), with the diameter of the
/// rotor they belong to; None for another feature.
fn blades(def: &FeatureDef, params: &Parameters) -> Option<Result<Bladed, String>> {
    match def {
        FeatureDef::Propeller(def) => Some(values(def, params).map(|def| (def.diameter, def))),
        FeatureDef::Fan(def) => Some(
            super::fans::values(def, params)
                .and_then(|def| def.blades().map(|blades| (def.diameter, blades))),
        ),
        _ => None,
    }
}

/// A rotor's diameter and its blades.
type Bladed = (f64, PropellerDef<f64>);

/// The frame a propeller's result was placed in; None without a result.
pub(super) fn frame<S>(result: &Recomputed<S>, uid: FeatureUid) -> Option<Transform> {
    result
        .result(uid)?
        .output
        .as_deref()?
        .extras
        .mounts
        .as_ref()?
        .get(MOUNT)
        .copied()
}

/// What a propeller's body is called while nobody named it: `Propeller` for
/// the one solid, `Hub` and `Blade <n>` for bodies of their own.
pub(super) fn part_name(state: &DocState, uid: BodyUid) -> Option<String> {
    let FeatureDef::Propeller(def) = &state.entry(uid.feature)?.def else {
        return None;
    };
    if !def.operation.makes_bodies() {
        return None;
    }
    Some(match (def.output, uid.index) {
        (PropellerOutput::Joined, 0) => "Propeller".to_owned(),
        (PropellerOutput::Joined, _) => return None,
        (_, 0) => "Hub".to_owned(),
        (_, blade) => format!("Blade {blade}"),
    })
}

impl<K: Kernel> Document<K> {
    fn propeller(&self, uid: FeatureUid) -> Result<Bladed, ModelError> {
        let feature = self
            .feature(uid)
            .ok_or_else(|| invalid(format!("no feature {uid}")))?;
        blades(&feature.def, self.parameters())
            .ok_or_else(|| invalid(format!("{} is not a Propeller", feature.name)))?
            .map_err(invalid)
    }

    /// What the propeller `uid` is by its values now, with its sections at
    /// `radii` (mm): where it is in its component, when it has a result.
    pub fn propeller_report(
        &self,
        uid: FeatureUid,
        radii: &[f64],
    ) -> Result<PropellerReport, ModelError> {
        let (diameter, values) = self.propeller(uid)?;
        report(&values, frame(&self.result, uid).as_ref(), radii)
            .map(|report| report.in_rotor(diameter))
            .map_err(invalid)
    }

    /// The section of the propeller `uid`'s blade at `radius` mm.
    pub fn propeller_section(
        &self,
        uid: FeatureUid,
        radius: f64,
    ) -> Result<SectionReport, ModelError> {
        let (diameter, values) = self.propeller(uid)?;
        section_at(&values, radius)
            .map(|section| section.in_rotor(diameter))
            .map_err(invalid)
    }

    /// [`Self::propeller_report`] of the previewed feature (a previewed
    /// `add_feature` or `edit_feature` of a Propeller or a Fan); None for
    /// another feature or a definition that makes no blade.
    pub fn preview_propeller(&self, radii: &[f64]) -> Option<PropellerReport> {
        let preview = self.preview.as_ref()?;
        let def = &preview.state.entry(preview.uid)?.def;
        let (diameter, values) = blades(def, &preview.state.parameters)?.ok()?;
        report(&values, frame(&preview.result, preview.uid).as_ref(), radii)
            .ok()
            .map(|report| report.in_rotor(diameter))
    }
}
