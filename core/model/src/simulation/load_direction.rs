// SPDX-License-Identifier: MIT
//! Where a force points, by the geometry it follows instead of by three
//! numbers (mitcad#6149): a Force straight into or out of its own flat
//! faces, or a Force, a Remote Load's or a Bearing Load's force along an
//! edge, an axis or a flat face's normal of the design.
//!
//! The load keeps its force vector: its length is the force's size, and
//! the direction only says where it points, so a load without one reads
//! and solves as it did before. The direction names its geometry by its
//! topological name or its feature, so the force turns with the design; it
//! is worked out when the study is keyed, solved and drawn
//! (`crate::document::Document::simulation_study_in_design`), so a design
//! that turned the geometry makes the results out of date.

use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::{LoadSpec, StudyLoad};
use crate::features::{GeomRef, OccurrencePath};

fn is_no(value: &bool) -> bool {
    !*value
}

/// A load's direction by geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum LoadDirection {
    /// Along the normal of the load's own faces: into the body, as a
    /// pressure pushes, or out of it when flipped.
    Normal {
        #[serde(default, skip_serializing_if = "is_no")]
        flip: bool,
    },
    /// Along a straight edge, an axis, a sketch line, the axis of a round
    /// face or the normal of a flat face or a plane.
    Along {
        reference: GeomRef,
        /// The occurrence the reference was picked in; empty: where the
        /// study has its body, else its component's first placement.
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
        #[serde(default, skip_serializing_if = "is_no")]
        flip: bool,
    },
}

impl LoadDirection {
    /// Whether the direction is turned round.
    pub fn flip(&self) -> bool {
        match self {
            Self::Normal { flip } | Self::Along { flip, .. } => *flip,
        }
    }
}

/// The force of a load that has one to point: a Force's, a Remote Load's or
/// a Bearing Load's.
pub fn pointed_force(spec: &LoadSpec) -> Option<Vec3> {
    match spec {
        LoadSpec::Force { force }
        | LoadSpec::Remote { force, .. }
        | LoadSpec::Bearing { force, .. } => Some(*force),
        _ => None,
    }
}

/// `spec` with its force of the same size pointing along `direction` (a
/// unit vector); the others as they are.
pub fn pointed(spec: &LoadSpec, direction: Vec3) -> LoadSpec {
    let along = |force: &Vec3| v3::scale(direction, v3::norm(*force));
    match spec {
        LoadSpec::Force { force } => LoadSpec::Force {
            force: along(force),
        },
        LoadSpec::Remote {
            point,
            force,
            moment,
        } => LoadSpec::Remote {
            point: *point,
            force: along(force),
            moment: *moment,
        },
        LoadSpec::Bearing { axis, force } => LoadSpec::Bearing {
            axis: *axis,
            force: along(force),
        },
        other => other.clone(),
    }
}

/// Why a load cannot have its direction, whatever the design has: in words
/// for a message that names the load.
pub(super) fn check_direction(load: &StudyLoad) -> Result<(), String> {
    let Some(direction) = &load.direction else {
        return Ok(());
    };
    if pointed_force(&load.kind).is_none() {
        return Err("only a force, a remote load or a bearing load has a direction".to_owned());
    }
    if matches!(direction, LoadDirection::Normal { .. }) {
        if !matches!(load.kind, LoadSpec::Force { .. }) {
            return Err("only a force can point along the normal of its faces".to_owned());
        }
        // On an area the faces are those it lies on (mitcad#6151).
        if load.at.faces.is_empty() && load.area.is_none() {
            return Err("a force along the normal needs faces".to_owned());
        }
    }
    // A remote load's point and moment are still given in it.
    if load.frame.is_some() && !matches!(load.kind, LoadSpec::Remote { .. }) {
        return Err(
            "its direction follows the geometry, so it takes no coordinate system".to_owned(),
        );
    }
    Ok(())
}

/// The one direction of a force along its faces' normals (`normals` the
/// outward ones): into the body, out of it when flipped.
pub fn along_normals(normals: &[Vec3], flip: bool) -> Result<Vec3, String> {
    let Some((first, rest)) = normals.split_first() else {
        return Err("its faces are gone".to_owned());
    };
    // A tenth of a degree: planes of one direction built by different
    // features.
    const SAME: f64 = 0.999_998_5;
    if rest.iter().any(|normal| v3::dot(*first, *normal) < SAME) {
        return Err(
            "its faces point in different directions; use one force for each, or a pressure"
                .to_owned(),
        );
    }
    Ok(if flip {
        *first
    } else {
        v3::scale(*first, -1.0)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn load(value: serde_json::Value) -> StudyLoad {
        serde_json::from_value(value).expect("a load")
    }

    #[test]
    fn a_load_without_a_direction_is_written_as_before() {
        let text = json!({"name": "Tip", "faces": ["F1:top"], "type": "force",
            "force": [0.0, 0.0, -5.0]});
        let read = load(text.clone());
        assert_eq!(read.direction, None);
        assert_eq!(serde_json::to_value(&read).unwrap(), text);
    }

    #[test]
    fn directions_are_read_and_written_back() {
        for text in [
            json!({"name": "Tip", "faces": ["F1:top"], "type": "force", "force": [5.0, 0.0, 0.0],
                "direction": {"type": "normal", "flip": true}}),
            json!({"name": "Tip", "faces": ["F1:top"], "type": "force", "force": [5.0, 0.0, 0.0],
                "direction": {"type": "along",
                    "reference": {"body": "F1.b0", "face": "F1:side1"}, "occurrence": "O1"}}),
        ] {
            let read = load(text.clone());
            assert!(read.direction.is_some());
            assert_eq!(serde_json::to_value(&read).unwrap(), text);
        }
    }

    #[test]
    fn the_size_stays_when_the_force_is_pointed() {
        let force = LoadSpec::Force {
            force: [3.0, 4.0, 0.0],
        };
        assert_eq!(
            pointed(&force, [0.0, 0.0, -1.0]),
            LoadSpec::Force {
                force: [0.0, 0.0, -5.0]
            }
        );
        let remote = LoadSpec::Remote {
            point: [1.0, 2.0, 3.0],
            force: [0.0, 2.0, 0.0],
            moment: [0.0, 0.0, 7.0],
        };
        assert_eq!(
            pointed(&remote, [1.0, 0.0, 0.0]),
            LoadSpec::Remote {
                point: [1.0, 2.0, 3.0],
                force: [2.0, 0.0, 0.0],
                moment: [0.0, 0.0, 7.0],
            }
        );
    }

    #[test]
    fn a_normal_force_pushes_into_the_body() {
        assert_eq!(
            along_normals(&[[0.0, 0.0, 1.0]; 2], false).unwrap(),
            [0.0, 0.0, -1.0]
        );
        assert_eq!(
            along_normals(&[[0.0, 0.0, 1.0]], true).unwrap(),
            [0.0, 0.0, 1.0]
        );
        let e = along_normals(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]], false).unwrap_err();
        assert!(e.contains("different directions"), "{e}");
    }

    #[test]
    fn what_cannot_point_is_refused_in_words() {
        let refused = |value| check_direction(&load(value)).unwrap_err();
        let e = refused(json!({"name": "P", "faces": ["F1:top"], "type": "pressure",
            "pressure": 1.0, "direction": {"type": "normal"}}));
        assert!(e.contains("only a force"), "{e}");
        let e = refused(json!({"name": "R", "faces": ["F1:top"], "type": "remote",
            "point": [0, 0, 0], "force": [1, 0, 0], "direction": {"type": "normal"}}));
        assert!(e.contains("only a force can"), "{e}");
        let e = refused(
            json!({"name": "E", "edges": ["E{F1:top|F1:side0}"], "type": "force",
            "force": [1, 0, 0], "direction": {"type": "normal"}}),
        );
        assert!(e.contains("needs faces"), "{e}");
        let e = refused(json!({"name": "F", "faces": ["F1:top"], "type": "force",
            "force": [1, 0, 0], "frame": {"occurrence": "O1"},
            "direction": {"type": "along", "reference": "z"}}));
        assert!(e.contains("coordinate system"), "{e}");
    }
}
