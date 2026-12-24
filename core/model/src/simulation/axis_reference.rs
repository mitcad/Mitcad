// SPDX-License-Identifier: MIT
//! The geometry an axis is taken from: a pin's, a moment's, a bearing
//! load's and a rotation's axis follows the design when the support or load
//! names the round face, axis, straight or circular edge it was picked by.
//!
//! The item keeps its axis as numbers too, those of the pick. They count
//! when it names no geometry, as they always did; with it the axis is
//! worked out on the design as it is when the study is keyed, solved and
//! drawn (`crate::document::Document::simulation_study_in_design`), so a
//! rotor that was moved still turns about itself.

use serde::{Deserialize, Serialize};

use super::{AxisSpec, LoadSpec, StudyLoad, StudySupport, SupportSpec};
use crate::features::{GeomRef, OccurrencePath};

/// What an axis is taken from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisReference {
    /// A round face (its axis), an axis, a straight or a circular edge.
    pub reference: GeomRef,
    /// The occurrence the reference was picked in; empty: where the study
    /// has its body, else its component's first placement.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
}

/// A support's axis: a pin's.
pub fn support_axis(kind: &SupportSpec) -> Option<&AxisSpec> {
    match kind {
        SupportSpec::Pin { axis, .. } => Some(axis),
        _ => None,
    }
}

/// A support's axis, to place it.
pub fn support_axis_mut(kind: &mut SupportSpec) -> Option<&mut AxisSpec> {
    match kind {
        SupportSpec::Pin { axis, .. } => Some(axis),
        _ => None,
    }
}

/// A load's axis: a moment's, a bearing load's or a rotation's.
pub fn load_axis(kind: &LoadSpec) -> Option<&AxisSpec> {
    match kind {
        LoadSpec::Moment { axis, .. }
        | LoadSpec::Bearing { axis, .. }
        | LoadSpec::Rotation { axis, .. } => Some(axis),
        _ => None,
    }
}

/// A load's axis, to place it.
pub fn load_axis_mut(kind: &mut LoadSpec) -> Option<&mut AxisSpec> {
    match kind {
        LoadSpec::Moment { axis, .. }
        | LoadSpec::Bearing { axis, .. }
        | LoadSpec::Rotation { axis, .. } => Some(axis),
        _ => None,
    }
}

/// Why a support cannot have the geometry of its axis, if it cannot.
pub(super) fn check_support(support: &StudySupport) -> Result<(), String> {
    if support.axis_reference.is_some() && support_axis(&support.kind).is_none() {
        return Err("only a pin has an axis".to_owned());
    }
    Ok(())
}

/// Why a load cannot have the geometry of its axis, if it cannot.
pub(super) fn check_load(load: &StudyLoad) -> Result<(), String> {
    if load.axis_reference.is_some() && load_axis(&load.kind).is_none() {
        return Err("only a moment, a bearing load or a rotation has an axis".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::simulation::SimulationStudy;

    #[test]
    fn the_file_form_reads_writes_and_checks() {
        let study = |support: serde_json::Value, load: serde_json::Value| -> SimulationStudy {
            serde_json::from_value(json!({"name": "S", "bodies": [{"body": "F1.b0"}],
                "supports": [support], "loads": [load]}))
            .expect("a study")
        };
        let axis = json!({"origin": [0.0, 0.0, 0.0], "direction": [0.0, 0.0, 1.0]});
        let by = json!({"reference": {"body": "F1.b0", "face": "F1:side0"}, "occurrence": "O1"});
        let pin = json!({"name": "Pin", "faces": ["F1:side0"], "type": "pin", "axis": axis,
            "axis_reference": by});
        let spin = json!({"name": "Spin", "type": "rotation", "axis": axis, "speed": 100.0,
            "axis_reference": by});
        let read = study(pin.clone(), spin.clone());
        read.check().expect("sound");
        let written = serde_json::to_value(&read).expect("written");
        assert_eq!(written["supports"][0]["axis_reference"], by);
        assert_eq!(written["loads"][0]["axis_reference"], by);
        // One without geometry is written as before.
        let mut plain = spin.clone();
        plain
            .as_object_mut()
            .expect("a load")
            .remove("axis_reference");
        let written = serde_json::to_value(study(pin.clone(), plain)).expect("written");
        assert!(written["loads"][0].get("axis_reference").is_none());
        // What has no axis takes none.
        let fixed = json!({"name": "Wall", "faces": ["F1:side0"], "type": "fixed",
            "axis_reference": by});
        assert_eq!(
            study(fixed, spin).check().unwrap_err(),
            "S: support Wall: only a pin has an axis"
        );
        let push = json!({"name": "Push", "faces": ["F1:side0"], "type": "pressure",
            "pressure": 1.0, "axis_reference": by});
        assert_eq!(
            study(pin, push).check().unwrap_err(),
            "S: load Push: only a moment, a bearing load or a rotation has an axis"
        );
    }
}
