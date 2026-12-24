// SPDX-License-Identifier: MIT
//! The caps of an Extrude or a Revolve keep their places when an edit
//! changes it between one side and two (mitcad#4560, cloud report #1790).
//!
//! An extrusion's cap names depend on its sides: with one side
//! `start(<key>)` is the cap on the sketch plane (or on the picked face)
//! and `end(<key>)` the far cap; with two sides (Two Sides, Symmetric,
//! Through All both ways) `start(<key>)` is the far cap of side one and
//! `end(<key>)` the far cap of side two (`geometry/src/extrude.cpp`,
//! `face_extrude.cpp`). A Revolve with a second angle names its caps so
//! too (`revolve.cpp`, `face_revolve.cpp`). A later feature that saved
//! `F2:end(…)` while F2 had one side would find side two's far cap after
//! the edit, silently, as the name still finds a face.
//!
//! So an edit that changes a feature between one side and two swaps
//! `start(` and `end(` of that feature's cap names in every reference to
//! them: the later features (nested keys and the names of edges and
//! vertices included, as a fillet's `E{F2:end(…)|F2:side(…)}` or a face
//! extrusion's `F5:end(F2:end(…))`), the annotations' picks, the stores
//! beside the timeline ([`Follow::Renamed`]) and the bodies' face
//! appearances and print bed faces, in the undo step of the edit. Each
//! face keeps its place: one side's far cap is two sides' far cap of side
//! one, and the cap on the sketch plane becomes side two's far cap, which
//! faces the same way; the swap back restores the names.
//!
//! Whether a feature has two sides is decided as the kernel's spec gets
//! it: a side of length zero leaves one side, and a Revolve whose second
//! angle ends past the profile turns one way only.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

use super::follow_paths::Follow;
use super::save_component::{edit_def, rename_picks, rename_value};
use super::{DocState, ModelError};
use crate::features::{Extent, FeatureDef, FeatureEntry, RevolveExtent, Side};
use crate::ids::FeatureUid;
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};

/// Whether `def` names its caps as two sides (true) or one (false); None
/// for a feature other than an Extrude or a Revolve. `value` gives a
/// parameter's value.
pub(super) fn two_sided_caps(
    def: &FeatureDef,
    value: &dyn Fn(ParamId) -> Option<f64>,
) -> Option<bool> {
    let zero = |id: &ParamId| value(*id) == Some(0.0);
    let zero_side = |side: &Side| matches!(side, Side::Distance { distance, .. } if zero(distance));
    match def {
        FeatureDef::Extrude(extrude) => Some(match &extrude.extent {
            Extent::Distance { .. } | Extent::ToObject { .. } | Extent::ToNext { .. } => false,
            Extent::ThroughAll { both_sides, .. } => *both_sides,
            Extent::Symmetric { .. } => true,
            // A side of length zero leaves the other one alone.
            Extent::TwoSides { side1, side2, .. } => !zero_side(side1) && !zero_side(side2),
        }),
        FeatureDef::Revolve(revolve) => Some(match &revolve.extent {
            RevolveExtent::Angle { .. } | RevolveExtent::Full | RevolveExtent::ToObject { .. } => {
                false
            }
            RevolveExtent::Symmetric { .. } => true,
            // A side of nothing leaves one side; a second angle ending
            // past the profile turns the profile there, then one way
            // (mitcad#955).
            RevolveExtent::TwoSides { angle1, angle2 } => {
                !zero(angle1) && !zero(angle2) && value(*angle2).is_none_or(|b| b >= 0.0)
            }
        }),
        _ => None,
    }
}

impl DocState {
    /// After the edit of `uid` (at `position`) changed it between one side
    /// and two: `start(` and `end(` of its cap names swapped in every
    /// reference to them (see the module documentation).
    pub(super) fn swap_cap_names(
        &mut self,
        uid: FeatureUid,
        position: usize,
    ) -> Result<(), ModelError> {
        let rename = |text: &str| swapped_text(uid, text);
        for later in position + 1..self.features.len() {
            let entry = Arc::clone(&self.features[later]);
            // Base features name no faces of the timeline's features.
            if matches!(entry.def, FeatureDef::Base(_)) {
                continue;
            }
            if let Some(def) = edit_def(&entry.def, &mut |value| Ok(rename_value(value, &rename)))?
            {
                self.features[later] = Arc::new(FeatureEntry {
                    def,
                    ..(*entry).clone()
                });
            }
        }
        for annotation in &mut self.annotations {
            rename_picks(annotation, &rename)?;
        }
        self.follow(&Follow::Renamed(&|value: &mut Value| {
            rename_value(value, &rename)
        }));
        for attributes in self.body_attributes.values_mut() {
            if attributes
                .face_appearances
                .keys()
                .any(|face| rename(face).is_some())
            {
                let looks = std::mem::take(&mut attributes.face_appearances);
                attributes.face_appearances = looks
                    .into_iter()
                    .map(|(face, look)| (rename(&face).unwrap_or(face), look))
                    .collect::<BTreeMap<_, _>>();
            }
            // The faces' filament materials (mitcad#5758) alike.
            if attributes
                .face_materials
                .keys()
                .any(|face| rename(face).is_some())
            {
                let materials = std::mem::take(&mut attributes.face_materials);
                attributes.face_materials = materials
                    .into_iter()
                    .map(|(face, material)| (rename(&face).unwrap_or(face), material))
                    .collect::<BTreeMap<_, _>>();
            }
            if let Some(face) = attributes.print_bed_face.as_deref().and_then(rename) {
                attributes.print_bed_face = Some(face);
            }
            // The faces of the print appearance (mitcad#6169).
            if let Some(print) = attributes.print_appearance.as_mut() {
                *print =
                    print.renamed(|face| Some(rename(face).unwrap_or_else(|| face.to_owned())));
            }
        }
        Ok(())
    }
}

/// A reference's text with `start(` and `end(` of `uid`'s caps swapped,
/// anywhere in it; None when it names none.
fn swapped_text(uid: FeatureUid, text: &str) -> Option<String> {
    let (start, end) = (format!("{uid}:start("), format!("{uid}:end("));
    if !text.contains(&start) && !text.contains(&end) {
        return None;
    }
    let swapped = match text.parse::<TopoName>().ok()? {
        TopoName::Face(face) => TopoName::Face(swapped_face(uid, &face)?),
        TopoName::Edge(edge) => TopoName::Edge(swapped_edge(uid, &edge)?),
        TopoName::Vertex(vertex) => TopoName::Vertex(swapped_vertex(uid, &vertex)?),
    };
    Some(swapped.to_string())
}

/// A face's name with `uid`'s caps swapped in it or inside its key; None
/// when it names none. A derived part's face and a face a replaced
/// component had name ids of elsewhere and stay.
fn swapped_face(uid: FeatureUid, face: &FaceName) -> Option<FaceName> {
    let role = match face.role.as_str() {
        "start" if face.feature == uid => Some("end"),
        "end" if face.feature == uid => Some("start"),
        _ => None,
    };
    let key = match &face.key {
        Some(RoleKey::Face(_)) if face.role == "part" || face.role == REPLACED_ROLE => None,
        Some(RoleKey::Face(inner)) => {
            swapped_face(uid, inner).map(|inner| RoleKey::Face(Box::new(inner)))
        }
        Some(RoleKey::Edge(edge)) => {
            swapped_edge(uid, edge).map(|edge| RoleKey::Edge(Box::new(edge)))
        }
        Some(RoleKey::Vertex(vertex)) => {
            swapped_vertex(uid, vertex).map(|vertex| RoleKey::Vertex(Box::new(vertex)))
        }
        _ => None,
    };
    if role.is_none() && key.is_none() {
        return None;
    }
    Some(FaceName {
        feature: face.feature,
        role: role.map_or_else(|| face.role.clone(), str::to_owned),
        key: key.or_else(|| face.key.clone()),
        split: face.split.clone(),
    })
}

fn swapped_edge(uid: FeatureUid, edge: &EdgeName) -> Option<EdgeName> {
    let [a, b] = edge.faces();
    let (new_a, new_b) = (swapped_face(uid, a), swapped_face(uid, b));
    if new_a.is_none() && new_b.is_none() {
        return None;
    }
    let swapped = EdgeName::new(
        new_a.unwrap_or_else(|| a.clone()),
        new_b.unwrap_or_else(|| b.clone()),
    );
    Some(match edge.index {
        Some(k) => swapped.with_index(k),
        None => swapped,
    })
}

fn swapped_vertex(uid: FeatureUid, vertex: &VertexName) -> Option<VertexName> {
    let faces: Vec<Option<FaceName>> = vertex
        .faces()
        .iter()
        .map(|face| swapped_face(uid, face))
        .collect();
    if faces.iter().all(Option::is_none) {
        return None;
    }
    let swapped = VertexName::new(
        faces
            .into_iter()
            .zip(vertex.faces())
            .map(|(new, old)| new.unwrap_or_else(|| old.clone())),
    )?;
    Some(match vertex.index {
        Some(k) => swapped.with_index(k),
        None => swapped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap(text: &str) -> Option<String> {
        swapped_text(FeatureUid(2), text)
    }

    #[test]
    fn the_caps_of_the_feature_swap_anywhere_in_a_name() {
        let r = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
        assert_eq!(
            swap(&format!("F2:end({r})")).as_deref(),
            Some(format!("F2:start({r})").as_str())
        );
        assert_eq!(
            swap(&format!("F2:start({r})")).as_deref(),
            Some(format!("F2:end({r})").as_str())
        );
        // A piece of a cap after a split keeps its piece number.
        assert_eq!(
            swap(&format!("F2:end({r})#1")).as_deref(),
            Some(format!("F2:start({r})#1").as_str())
        );
        // Inside a face extrusion's key and an edge's faces.
        assert_eq!(
            swap(&format!("F5:end(F2:end({r}))")).as_deref(),
            Some(format!("F5:end(F2:start({r}))").as_str())
        );
        let edge = format!("E{{F2:end({r})|F2:side(c1[c4,c2])}}");
        let swapped = swap(&edge).unwrap();
        assert!(swapped.contains(&format!("F2:start({r})")), "{swapped}");
        assert!(swapped.contains("F2:side(c1[c4,c2])"), "{swapped}");
        // Back again.
        assert_eq!(swap(&swapped).as_deref(), Some(edge.as_str()));
    }

    #[test]
    fn other_names_stay() {
        // Another feature's caps, a side face, a text that names nothing.
        assert_eq!(swap("F3:end(r{c1})"), None);
        assert_eq!(swap("F22:end(r{c1})"), None);
        assert_eq!(swap("F2:side(c1[c4,c2])"), None);
        assert_eq!(swap("F2.b0"), None);
        assert_eq!(swap("Sketch1"), None);
    }
}
