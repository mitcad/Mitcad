// SPDX-License-Identifier: MIT
//! A component replaced by itself in other options (mitcad#7934): the first
//! change of the options of a library part linked in its row (mitcad#5555),
//! and the options of one of a component's occurrences.
//!
//! Both components are of one design, so a face, edge or vertex goes by its
//! faces' names in that design before anything else, wherever the other size
//! puts it: a linked body records them (`BaseBody::source`), and the faces of
//! a part with options are named after them (`F7:part(F2:end)`). Its end cut
//! to length is `F7:end_b`, for the design's end at the length. The names of
//! a sheet's walls may be numbers that only count (`linked_faces/counted.rs`),
//! so a wall goes by its place alone.
//!
//! One whose name the new options do not have goes by its place, but never to
//! a face that another face of the old body is by its names, nor to one that
//! only shares its axis or its line. Without a match it is marked as in any
//! replacement, and the change says so in words
//! ([`ReplacedComponent::lost_lines`]).

use super::*;
use crate::document::HeldSides;
use crate::features::combine::face_names;
use crate::sheet::pick::{PickedFace, parse_face};

/// The role of a derived part's faces that are named after its design's.
const PART_ROLE: &str = "part";

/// How an element of the old component is told in the component's own other
/// options.
pub(super) struct Own {
    /// The names on the replacement of the old body's other faces.
    pub others: BTreeSet<String>,
    /// It may go to an element that only shares its axis or its line: the
    /// threads' faces are other ones when they are modeled (mitcad#6716).
    pub loose: bool,
}

impl Own {
    /// Whether the candidate may be the element by its place.
    pub fn may_take(&self, candidate: &Candidate) -> bool {
        !candidate.names.iter().any(|n| self.others.contains(n))
    }
}

/// An element of the old body in the component's own other options.
pub(super) struct SameInDesign {
    /// The replacement's body and element of the same name in the design.
    pub by_name: Option<(BodyUid, Element)>,
    pub others: BTreeSet<String>,
}

/// The names in the design that tell a face: not those of a sheet's wall.
fn telling(names: &[String]) -> Vec<&String> {
    names
        .iter()
        .filter(|name| !matches!(parse_face(name), Some(PickedFace::Wall(..))))
        .collect()
}

/// A face of a body here, and its names in the body's design.
type DesignFace = (FaceName, Vec<String>);

impl<K: Kernel> Document<K> {
    /// The body of its design that a body of a linked component is.
    fn design_body(&self, body: BodyUid) -> Option<String> {
        if let FeatureDef::Base(base) = &self.state.entry(body.feature)?.def {
            let source = base.body_numbered(body.index)?.source.as_ref()?;
            return Some(source.body.clone());
        }
        let output = self.feature_result(body.feature)?.output.as_ref()?;
        output
            .extras
            .source_bodies
            .get(body.index as usize)
            .filter(|key| !key.is_empty())
            .cloned()
    }

    /// The faces of a body of a linked component; None where they record
    /// nothing of the design.
    fn design_faces(&self, body: BodyUid) -> Option<Vec<DesignFace>> {
        if let FeatureDef::Base(base) = &self.state.entry(body.feature)?.def {
            let mut first = 0u32;
            for (i, listed) in (0u32..).zip(&base.bodies) {
                first = listed.first_face.unwrap_or(first);
                let faces = &listed.source.as_ref()?.faces;
                if listed.number.unwrap_or(i) == body.index {
                    let face = |j| FaceName::new(body.feature, "import", Some(RoleKey::Index(j)));
                    return Some(
                        (first..)
                            .zip(faces)
                            .map(|(j, names)| (face(j), names.clone()))
                            .collect(),
                    );
                }
                first = first.checked_add(u32::try_from(faces.len()).ok()?)?;
            }
            return None;
        }
        let shape = self.body_shape(body)?;
        let faces = face_names(self.kernel(), shape)
            .into_iter()
            .filter_map(|names| {
                let names: Vec<FaceName> = names.iter().filter_map(|n| n.parse().ok()).collect();
                let design = names
                    .iter()
                    .filter(|name| {
                        name.feature == body.feature
                            && name.role == PART_ROLE
                            && name.split.is_empty()
                    })
                    .filter_map(|name| match &name.key {
                        Some(RoleKey::Face(inner)) => Some(inner.to_string()),
                        _ => None,
                    })
                    .collect();
                Some((names.into_iter().next()?, design))
            })
            .collect();
        Some(faces)
    }

    /// `element` of the old component's body `body` in the component's own
    /// other options, whose bodies are `new_bodies`; None where its faces have
    /// no name that tells them in the design.
    pub(super) fn same_in_design(
        &self,
        body: BodyUid,
        element: &Element,
        new_bodies: &[BodyUid],
    ) -> Option<SameInDesign> {
        let key = self.design_body(body)?;
        let to = *new_bodies
            .iter()
            .find(|new| self.design_body(**new).as_ref() == Some(&key))?;
        let (olds, news) = (self.design_faces(body)?, self.design_faces(to)?);
        let names_of = |face: &FaceName| {
            olds.iter()
                .find(|(old, _)| old == face)
                .map(|(_, names)| telling(names))
                .filter(|names| !names.is_empty())
        };
        let faces: Vec<&FaceName> = match element {
            Element::Face(face) => vec![face],
            Element::Edge(edge) => edge.faces().iter().collect(),
            Element::Vertex(vertex) => vertex.faces().iter().collect(),
        };
        if faces.iter().any(|face| names_of(face).is_none()) {
            return None;
        }
        // The one face there with any of the names.
        let there = |names: &[&String]| -> Option<FaceName> {
            let mut found = news
                .iter()
                .filter(|(_, has)| has.iter().any(|name| names.contains(&name)));
            match (found.next(), found.next()) {
                (Some((face, _)), None) => Some(face.clone()),
                _ => None,
            }
        };
        let now = |face: &FaceName| -> Option<FaceName> {
            there(&names_of(face)?).or_else(|| {
                let end = FaceName::new(to.feature, "end_b", None);
                let cut = news.iter().any(|(face, _)| *face == end);
                (cut && self.is_far_end(body, face)).then_some(end)
            })
        };
        let element_now = match element {
            Element::Face(face) => now(face).map(Element::Face),
            Element::Edge(edge) => {
                let [a, b] = edge.faces();
                now(a).zip(now(b)).map(|(a, b)| {
                    let new = EdgeName::new(a, b);
                    Element::Edge(match edge.index {
                        Some(k) => new.with_index(k),
                        None => new,
                    })
                })
            }
            Element::Vertex(vertex) => vertex
                .faces()
                .iter()
                .map(now)
                .collect::<Option<Vec<FaceName>>>()
                .and_then(VertexName::new)
                .map(|new| {
                    Element::Vertex(match vertex.index {
                        Some(k) => new.with_index(k),
                        None => new,
                    })
                }),
        };
        let others = match element {
            Element::Face(face) => olds
                .iter()
                .filter(|(old, _)| old != face)
                .filter_map(|(_, names)| there(&telling(names)))
                .map(|face| face.to_string())
                .collect(),
            _ => BTreeSet::new(),
        };
        Some(SameInDesign {
            by_name: element_now.map(|element| (to, element)),
            others,
        })
    }

    /// Whether a face is the end at the length of a part cut to length: the
    /// plane across its axis, z, at its far end.
    fn is_far_end(&self, body: BodyUid, face: &FaceName) -> bool {
        let Some(shape) = self.body_shape(body) else {
            return false;
        };
        let Ok(SurfaceGeometry::Plane { origin, normal }) =
            self.kernel().face_geometry(shape, face)
        else {
            return false;
        };
        let Ok(Some(bounds)) = self.kernel().bounding_box(shape) else {
            return false;
        };
        normal[2] > 1.0 - PARALLEL && (origin[2] - bounds.max[2]).abs() <= TOLERANCE
    }
}

impl<K: Kernel> Document<K> {
    /// What the joints that a change of a component's own options leaves
    /// without geometry placed stays where it was, `held`, with what is
    /// joined to it (mitcad#7950): they place nothing now.
    pub(super) fn hold_lost(
        &mut self,
        replaced: &ReplacedComponent,
        held: &HeldSides,
    ) -> Result<(), ModelError> {
        let lost: BTreeSet<FeatureUid> = replaced
            .references
            .iter()
            .filter(|r| r.matched.is_none())
            .filter_map(|r| r.feature)
            .filter(|feature| held.places(*feature))
            .collect();
        if lost.is_empty() {
            return Ok(());
        }
        let label = self.undo_label().unwrap_or_default().to_owned();
        self.apply(|state| {
            state.hold_sides(lost, &BTreeSet::new(), held);
            Ok((label, ()))
        })
    }
}

impl ReplacedComponent {
    /// What a change of the component's own options left without geometry, in
    /// words: a line for each feature and drawing.
    pub(in crate::document) fn lost_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for lost in self.references.iter().filter(|r| r.matched.is_none()) {
            let line = format!(
                "{}: geometry it uses on {} is not there in these options; it stays, marked as \
                 broken, until it is given other geometry",
                lost.feature_name, self.name
            );
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines
    }
}
