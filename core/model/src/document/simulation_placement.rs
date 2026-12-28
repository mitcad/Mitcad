// SPDX-License-Identifier: MIT
//! Where a simulation study's bodies are (mitcad#3883): each body as its
//! occurrence places it in the design, so the bodies of moved occurrences
//! are meshed, loaded, searched for contacts and bolts and shown with
//! their results where the assembly has them, not in their components'
//! own coordinates.
//!
//! A study body picked in an occurrence keeps the path to it
//! (`StudyBody::occurrence`) and is placed through it; a body without one
//! is placed by its component's first placement (none for the root's
//! bodies and for a component placed nowhere). Face, edge and vertex names
//! stay as they are: the placed shape keeps its faces' names.
//!
//! A component placed more than once (mitcad#3896) is studied in each
//! placement the study lists: the same body with two paths is two study
//! bodies, named in words with their placements
//! ([`Document::simulation_body_label`]). Its faces, edges and vertices
//! have the same names in every placement, so a support, a load, a bolt
//! connector or a thermal condition that names them applies in each
//! placement; the study's notes say so in words
//! ([`Document::simulation_placement_notes`]). Contacts tie only the faces
//! that come within their tolerance of each other, so each placement's
//! faces are tied where they touch.

use std::borrow::Cow;
use std::collections::BTreeSet;

use super::Document;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::simulation::{Entities, LoadSpec, SimulationStudy, StudyBody};
use crate::transform::Transform;

/// A study's body with how often the study has it and its faces' and edges'
/// names.
struct Named {
    name: String,
    count: usize,
    faces: BTreeSet<String>,
    edges: BTreeSet<String>,
}

impl Named {
    /// Which of `at` the body has, each by its name.
    fn has(&self, at: &Entities) -> [BTreeSet<String>; 3] {
        let faces = at.faces.iter().map(ToString::to_string);
        let edges = at.edges.iter().map(ToString::to_string);
        let vertices = at.vertices.iter().filter(|v| {
            v.faces()
                .iter()
                .all(|f| self.faces.contains(&f.to_string()))
        });
        [
            faces.filter(|f| self.faces.contains(f)).collect(),
            edges.filter(|e| self.edges.contains(e)).collect(),
            vertices.map(ToString::to_string).collect(),
        ]
    }
}

/// The words for faces, edges and vertices, as [`Named::has`] gives them.
const KINDS: [&str; 3] = ["faces", "edges", "vertices"];

/// The notes of [`Document::simulation_placement_notes`] on a study whose
/// bodies, each once, are `bodies`.
fn notes_of_shared_names(study: &SimulationStudy, bodies: &[Named]) -> Vec<String> {
    let mut notes = Vec::new();
    let mut note = |owner: String, at: &Entities, shared: bool| {
        let total = if shared {
            ", its total shared among them"
        } else {
            ""
        };
        let found: Vec<[BTreeSet<String>; 3]> = bodies.iter().map(|body| body.has(at)).collect();
        for (Named { name, count, .. }, own) in bodies.iter().zip(&found) {
            let Some(kind) = own.iter().position(|names| !names.is_empty()) else {
                continue;
            };
            if *count > 1 {
                let what = KINDS[kind];
                notes.push(format!(
                    "{owner} names {what} of body {name}, which the study has in {count} placements: it applies in each of them{total}"
                ));
            }
        }
        for (i, one) in bodies.iter().enumerate() {
            for (j, other) in bodies.iter().enumerate().skip(i + 1) {
                let both = (0..3).find(|&kind| !found[i][kind].is_disjoint(&found[j][kind]));
                if let Some(kind) = both {
                    let what = KINDS[kind];
                    let (one, other) = (&one.name, &other.name);
                    notes.push(format!(
                        "{owner} names {what} that the bodies {one} and {other} both have, as pieces of one body do: it applies on both of them{total}"
                    ));
                }
            }
        }
    };
    for support in &study.supports {
        note(format!("support {}", support.name), &support.at, false);
    }
    for load in &study.loads {
        // A pressure acts per area; the other loads give a total.
        // A load on an area acts where the area is only (mitcad#6151).
        if load.area.is_some() {
            continue;
        }
        let shared = !matches!(load.kind, LoadSpec::Pressure { .. });
        note(format!("load {}", load.name), &load.at, shared);
    }
    for condition in &study.thermal {
        note(condition.name.clone(), &condition.at, false);
    }
    notes
}

impl<K: Kernel> Document<K> {
    /// The occurrence path a study body is placed through: its own, else
    /// its component's first placement; empty for the root's bodies and a
    /// component placed nowhere.
    pub fn simulation_body_path(&self, body: &StudyBody) -> Vec<OccurrenceUid> {
        if !body.occurrence.is_empty() {
            return body.occurrence.0.clone();
        }
        match self.body_component(body.body) {
            Some(component) if !component.is_root() => self
                .assembly()
                .paths_to(component)
                .into_iter()
                .next()
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The transform from a study body's component coordinates into the
    /// design's: through the occurrence path it was picked in, else its
    /// component's first placement; the identity for the root's bodies.
    pub fn simulation_body_placement(&self, body: &StudyBody) -> Transform {
        let path = self.simulation_body_path(body);
        if path.is_empty() {
            return Transform::IDENTITY;
        }
        self.path_transform(&path)
    }

    /// A study's bodies the design no longer has, in words: what keeps a
    /// study without a mesh from being solved, whatever its kind.
    pub(super) fn gone_simulation_bodies(&self, study: &SimulationStudy) -> Vec<String> {
        study
            .bodies
            .iter()
            .filter(|body| self.body_shape(body.body).is_none())
            .map(|body| format!("body {} is gone", self.simulation_body_label(study, body)))
            .collect()
    }

    /// A study body in words (mitcad#3896): the body's name, with the
    /// placement it is in (`Body1 in Screw:2`) when the study has the body
    /// in more than one.
    pub fn simulation_body_label(&self, study: &SimulationStudy, body: &StudyBody) -> String {
        let name = self.body_name(body.body);
        if study.placements_of(body.body) < 2 {
            return name;
        }
        let path = self.simulation_body_path(body);
        if path.is_empty() {
            return name;
        }
        format!("{name} in {}", self.assembly().path_name(&path))
    }

    /// Why a study's placements cannot be kept (mitcad#3896): a body's
    /// occurrence path that does not end in the body's component, or one
    /// body twice in the same placement (one listed with its first
    /// placement's path, one without a path).
    pub(super) fn check_simulation_placements(
        &self,
        study: &SimulationStudy,
    ) -> Result<(), String> {
        let name = &study.name;
        let mut placed: Vec<(crate::ids::BodyUid, Vec<OccurrenceUid>)> = Vec::new();
        for body in &study.bodies {
            if !body.occurrence.is_empty()
                && let Some(component) = self.body_component(body.body)
            {
                let placed_component =
                    path_component(&self.state.assembly, ComponentUid::ROOT, &body.occurrence.0)
                        .map_err(|e| format!("{name}: {e}"))?;
                if placed_component != component {
                    return Err(format!(
                        "{name}: body {} is not in the component that its occurrence places",
                        self.body_name(body.body)
                    ));
                }
            }
            let path = self.simulation_body_path(body);
            if placed.iter().any(|(b, p)| *b == body.body && *p == path) {
                return Err(format!(
                    "{name}: body {} is listed more than once in the same placement",
                    self.simulation_body_label(study, body)
                ));
            }
            placed.push((body.body, path));
        }
        Ok(())
    }

    /// What a study does with a body it has in more than one placement, in
    /// words (mitcad#3896): a support, a load or a thermal condition that
    /// names faces, edges or vertices of such a body applies to them in each
    /// placement, as they have the same names there. Not a problem: the
    /// study still solves (a bolt connector there is refused). The same of a
    /// name that two of the study's bodies have, as the pieces of a split
    /// body both have their cut face's. Empty when no body is placed twice
    /// and no name is on two, or nothing names one.
    pub fn simulation_placement_notes(&self, study: &SimulationStudy) -> Vec<String> {
        if study.bodies.len() < 2 {
            return Vec::new();
        }
        let mut bodies: Vec<Named> = Vec::new();
        let mut seen = BTreeSet::new();
        for body in &study.bodies {
            if !seen.insert(body.body) {
                continue;
            }
            let Some(shape) = self.body_shape(body.body) else {
                continue;
            };
            let faces = self
                .kernel()
                .faces(shape)
                .map(|list| list.into_iter().flat_map(|f| f.names).collect())
                .unwrap_or_default();
            let edges = self
                .kernel()
                .edges(shape)
                .map(|list| list.into_iter().filter_map(|e| e.name).collect())
                .unwrap_or_default();
            bodies.push(Named {
                name: self.body_name(body.body),
                count: study.placements_of(body.body),
                faces,
                edges,
            });
        }
        notes_of_shared_names(study, &bodies)
    }

    /// A study body's shape placed in the design, as the study meshes and
    /// searches it: None when the body is gone; the kernel's reason when
    /// it cannot be moved there. The body's own shape when its placement
    /// is the identity.
    pub fn simulation_body_shape(
        &self,
        body: &StudyBody,
    ) -> Option<Result<Cow<'_, K::Shape>, String>> {
        let shape = self.body_shape(body.body)?;
        let placement = self.simulation_body_placement(body);
        if placement.is_identity() {
            return Some(Ok(Cow::Borrowed(shape)));
        }
        Some(
            self.kernel()
                .transform_shape(shape, &placement, None)
                .map(Cow::Owned)
                .map_err(|e| e.to_string()),
        )
    }

    /// Each study body's placement in the study's order (the results key
    /// follows them).
    pub(super) fn simulation_body_placements(&self, bodies: &[StudyBody]) -> Vec<Transform> {
        bodies
            .iter()
            .map(|body| self.simulation_body_placement(body))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(name: &str, count: usize, faces: &[&str]) -> Named {
        Named {
            name: name.to_owned(),
            count,
            faces: faces.iter().map(|f| (*f).to_owned()).collect(),
            edges: BTreeSet::new(),
        }
    }

    /// A body split in two: both pieces have the cut face under one name, and
    /// a load of 1000 N on it puts 500 N on each.
    #[test]
    fn a_name_that_both_pieces_of_a_split_body_have_is_noted() {
        let study: SimulationStudy = serde_json::from_value(serde_json::json!({
            "name": "S", "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
            "supports": [
                {"name": "Fixed1", "faces": ["F2:split"], "type": "fixed"},
                {"name": "Fixed2", "faces": ["F1:left"], "type": "fixed"}],
            "loads": [
                {"name": "Force1", "faces": ["F2:split"], "type": "force", "force": [0, 0, -1000]},
                {"name": "Pressure1", "faces": ["F2:split"], "type": "pressure", "pressure": 1}]
        }))
        .unwrap();
        let pieces = [
            body("Body1", 1, &["F1:left", "F2:split"]),
            body("Body2", 1, &["F1:right", "F2:split"]),
        ];
        let words = "names faces that the bodies Body1 and Body2 both have, as pieces of one body do: it applies on both of them";
        assert_eq!(
            notes_of_shared_names(&study, &pieces),
            [
                format!("support Fixed1 {words}"),
                format!("load Force1 {words}, its total shared among them"),
                format!("load Pressure1 {words}"),
            ]
        );
        // One piece alone, and one in two placements.
        assert!(notes_of_shared_names(&study, &pieces[..1]).is_empty());
        let twice = [body("Body1", 2, &["F1:left"])];
        assert_eq!(
            notes_of_shared_names(&study, &twice),
            [
                "support Fixed2 names faces of body Body1, which the study has in 2 placements: it applies in each of them"
            ]
        );
    }
}
