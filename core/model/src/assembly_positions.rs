// SPDX-License-Identifier: MIT
//! Positions of an assembly (mitcad#3395): named, saved states of the
//! design's joints and of chosen parameters, that a reference can see the
//! assembly in.
//!
//! A **Position** keeps the values of the joints' free motions (mm,
//! radians) and of parameters (a number in mm or radians, or a text) as
//! they were when it was captured. It is definition state (not a timeline
//! feature), saved in the design file. A linked projection in a sketch can
//! name a Position (`OccurrenceLink::position`): its source is then seen as
//! the design has it with the Position's values, while the design itself
//! stays as it is. One assembly definition serves every Position: no copy
//! of a component is made.
//!
//! A Position is evaluated as the design's own definition with the joints
//! driven to its values and its parameters set, through the whole
//! timeline, with the features that use Positions left out (they cannot
//! see themselves): `document/assembly_positions.rs` makes that state, and
//! the recompute evaluates it with the document's cache
//! (`recompute/positions.rs`). The geometry a Position gives is the
//! source's at the end of the timeline, placed where the Position puts
//! both occurrences.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::features::FeatureDef;
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::joints::Motion;
use crate::parameters::Parameters;

/// A saved assembly Position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyPosition {
    /// Its id, which references keep: never reused in a design, so a
    /// rename keeps every reference and a deleted Position stays missing.
    pub id: u32,
    pub name: String,
    /// The joints' motions it drives, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<PositionJoint>,
    /// The parameters it sets, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<PositionParameter>,
}

/// A joint's free motion at a value in a Position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionJoint {
    pub joint: FeatureUid,
    pub motion: Motion,
    /// Millimetres or radians.
    pub value: f64,
    /// The flexible occurrence whose own value of the motion this is
    /// (mitcad#3705, `crate::assembly::Flex::position`): a joint of its
    /// component (or of a flexible occurrence nested in it) as it moves
    /// for that occurrence alone. None: the joint's own value in its
    /// component's design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrenceUid>,
}

/// A parameter's value in a Position, by the parameter's name, which
/// follows its renames (`AssemblyPosition::follow_renames`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionParameter {
    pub name: String,
    /// A number in millimetres or radians (a plain number unitless).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// A text parameter's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl AssemblyPosition {
    /// Why the Position cannot be kept, if it cannot (not its joints and
    /// parameters, which the document checks).
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("the position needs a name".to_owned());
        }
        if self.id == 0 {
            return Err(format!("{}: its id must be 1 or more", self.name));
        }
        for (i, joint) in self.joints.iter().enumerate() {
            if self.joints[..i].iter().any(|j| {
                j.joint == joint.joint
                    && j.motion == joint.motion
                    && j.occurrence == joint.occurrence
            }) {
                return Err(format!(
                    "{}: {} {} is set more than once",
                    self.name, joint.joint, joint.motion
                ));
            }
            if !joint.value.is_finite() {
                return Err(format!(
                    "{}: the value of {} {} is not finite",
                    self.name, joint.joint, joint.motion
                ));
            }
        }
        for (i, parameter) in self.parameters.iter().enumerate() {
            if self.parameters[..i]
                .iter()
                .any(|p| p.name == parameter.name)
            {
                return Err(format!(
                    "{}: parameter {} is set more than once",
                    self.name, parameter.name
                ));
            }
            match (parameter.value, &parameter.text) {
                (Some(v), None) if v.is_finite() => {}
                (None, Some(_)) => {}
                _ => {
                    return Err(format!(
                        "{}: parameter {} needs a finite value or a text",
                        self.name, parameter.name
                    ));
                }
            }
        }
        Ok(())
    }

    /// Has the parameters it sets follow their renames between `before` and
    /// `after` (mitcad#6737): each is found by its name in `before` and
    /// takes the name its id has in `after`, so that names exchanged in one
    /// edit follow too. A value whose parameter was gone already goes when a
    /// renamed one takes its name, as a parameter is set once.
    pub(crate) fn follow_renames(&mut self, before: &Parameters, after: &Parameters) {
        let names: Vec<Option<String>> = self
            .parameters
            .iter()
            .map(|p| {
                let now = after.get(before.find(&p.name)?)?;
                Some(now.name().to_owned())
            })
            .collect();
        let taken: BTreeSet<String> = names.iter().flatten().cloned().collect();
        let mut names = names.into_iter();
        self.parameters
            .retain_mut(|p| match names.next().flatten() {
                Some(name) => {
                    p.name = name;
                    true
                }
                None => !taken.contains(&p.name),
            });
    }
}

/// The Positions a feature's definition sees geometry in, in order, each
/// once: a sketch's projections and plane.
pub fn positions_used(def: &FeatureDef) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    if let FeatureDef::Sketch(sketch) = def {
        let links = sketch
            .projections
            .iter()
            .filter_map(|p| p.link.as_ref())
            .chain(sketch.plane_link.as_ref());
        for link in links {
            if let Some(id) = link.position
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
    }
    out
}

/// The message of a reference to a Position the design no longer has.
pub const MISSING_POSITION: &str = "the saved position it uses is no longer in the design: pick \
                                    another position or capture it again";

#[cfg(test)]
mod tests {
    use super::{AssemblyPosition, PositionParameter};
    use crate::expr::{ParamSpec, Unit};
    use crate::parameters::Parameters;

    fn position(values: &[(&str, f64)]) -> AssemblyPosition {
        AssemblyPosition {
            id: 1,
            name: "Low".to_owned(),
            joints: Vec::new(),
            parameters: values
                .iter()
                .map(|(name, value)| PositionParameter {
                    name: (*name).to_owned(),
                    value: Some(*value),
                    text: None,
                })
                .collect(),
        }
    }

    /// Names exchanged in one edit keep each value with its parameter, and
    /// a value whose parameter is gone gives way to a parameter that takes
    /// its name, so that the design file still opens (mitcad#6737).
    #[test]
    fn values_stay_with_their_parameters_through_renames() {
        let mut before = Parameters::default();
        let mut add = |name: &str| {
            before
                .add(ParamSpec::user(name, "1 mm", Unit::MM), None)
                .unwrap()
        };
        let (width, depth) = (add("width"), add("depth"));

        let mut exchanged = before.clone();
        exchanged.rename(width, "spare").unwrap();
        exchanged.rename(depth, "width").unwrap();
        exchanged.rename(width, "depth").unwrap();
        let mut kept = position(&[("width", 10.0), ("depth", 20.0), ("gone", 30.0)]);
        kept.follow_renames(&before, &exchanged);
        assert_eq!(
            kept,
            position(&[("depth", 10.0), ("width", 20.0), ("gone", 30.0)])
        );

        let mut taken = before.clone();
        taken.rename(width, "gone").unwrap();
        let mut kept = position(&[("gone", 30.0), ("width", 10.0), ("depth", 20.0)]);
        kept.follow_renames(&before, &taken);
        assert_eq!(kept, position(&[("gone", 10.0), ("depth", 20.0)]));
        assert_eq!(kept.check(), Ok(()));
    }
}
