// SPDX-License-Identifier: MIT
//! What the faces of a design's bodies show, read from the design and its
//! evaluation alone (mitcad#7687): the open document's, or that of a design
//! read to be linked, whose faces come in as they show there
//! (`linked_looks.rs`). One rule for both, so that a linked body looks as
//! its own file does. A face shows, in this order:
//!
//! 1. its own appearance (`bodies.rs`), with its filament material where it
//!    has one (mitcad#5758);
//! 2. else that of the last feature in the timeline that has one and whose
//!    face it is (mitcad#5754, `feature_appearances.rs`);
//! 3. else the look it keeps of the body it came from (mitcad#5759,
//!    `kept_looks.rs`);
//! 4. else its body's.
//!
//! The parts of the reading are in those files, as methods of
//! [`FaceLooks`]; [`Document`]'s methods of the same names give the open
//! document's.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use super::cut_wall_faces::parsed_names;
use super::feature_appearances::LinkedFaces;
use super::{DocState, Document};
use crate::features::cut_walls::{CutWalls, FaceFinder, OwnNames};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::recompute::Recomputed;
use crate::topo::FaceName;

/// A design (`state`) with its evaluation (`result`), whose faces' looks
/// are read.
pub(super) struct FaceLooks<'a, K: Kernel> {
    pub kernel: &'a K,
    pub state: &'a DocState,
    pub result: &'a Recomputed<K::Shape>,
    /// The appearance a body shows ([`Document::body_look`]).
    pub body_look: Box<dyn Fn(BodyUid) -> Option<String> + 'a>,
}

/// What a face shows other than its body's look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ShownFace {
    pub appearance: String,
    /// The name it is found by.
    pub name: String,
    /// The filament material of its own.
    pub material: Option<String>,
}

/// A face appearance of a body's own with the faces it finds at the
/// marker: (index, name) of each.
pub(super) struct OwnFaceLook {
    pub face: String,
    pub appearance: String,
    pub found: Vec<(usize, String)>,
}

/// The appearances of a body's faces ([`FaceLooks::body_face_looks`]).
pub(super) struct BodyFaceLooks {
    pub own: Vec<OwnFaceLook>,
    pub linked: Vec<LinkedFaces>,
}

impl BodyFaceLooks {
    /// (Appearance id, face indices) per appearance that finds faces, a
    /// later entry being what a face shows.
    fn indices(&self) -> Vec<(String, Vec<usize>)> {
        let linked = self
            .linked
            .iter()
            .map(|link| (link.appearance.clone(), link.faces.clone()));
        let own = self.own.iter().filter_map(|own| {
            let found: Vec<usize> = own.found.iter().map(|(i, _)| *i).collect();
            (!found.is_empty()).then(|| (own.appearance.clone(), found))
        });
        linked.chain(own).collect()
    }
}

impl<K: Kernel> FaceLooks<'_, K> {
    /// The cuts' own names of the walls in the sheets there (mitcad#7450).
    pub(super) fn walls(&self) -> OwnNames {
        OwnNames::of(CutWalls::of(Some(&self.result.sheets)))
    }

    pub(super) fn shape(&self, body: BodyUid) -> Option<&K::Shape> {
        self.result.bodies.get(&body).map(|b| &b.value)
    }

    /// Whether a face of any body may show another look than its body: one
    /// has an appearance of its own, a feature has one, or a feature's
    /// result has faces that came from another body.
    pub(super) fn any(&self) -> bool {
        super::linked_looks::paints_faces(self.state)
            || self
                .result
                .results
                .iter()
                .filter_map(|r| r.output.as_ref())
                .any(|output| !output.kept_faces.is_empty())
    }

    /// The faces of a body at the marker that show another look than the
    /// body, by their index in [`Kernel::faces`]' order: what each shows
    /// (see the module documentation).
    pub(super) fn shown_faces(&self, uid: BodyUid) -> BTreeMap<usize, ShownFace> {
        let looks = self.body_face_looks(uid);
        let painted = looks.as_ref().map(BodyFaceLooks::indices);
        let mut shown = BTreeMap::new();
        for kept in self.kept_looks_besides(uid, painted.as_deref().unwrap_or_default()) {
            shown.insert(
                kept.index,
                ShownFace {
                    appearance: kept.appearance,
                    name: kept.face,
                    material: None,
                },
            );
        }
        let Some(looks) = looks else {
            return shown;
        };
        for link in looks.linked {
            for (index, name) in link.faces.into_iter().zip(link.names) {
                shown.insert(
                    index,
                    ShownFace {
                        appearance: link.appearance.clone(),
                        name,
                        material: None,
                    },
                );
            }
        }
        let materials = self
            .state
            .body_attributes
            .get(&uid)
            .map(|a| &a.face_materials);
        for own in looks.own {
            let material = materials.and_then(|m| m.get(&own.face));
            for (index, name) in own.found {
                shown.insert(
                    index,
                    ShownFace {
                        appearance: own.appearance.clone(),
                        name,
                        material: material.cloned(),
                    },
                );
            }
        }
        shown
    }

    /// [`Document::face_appearance_indices`].
    pub(super) fn face_appearance_indices(&self, uid: BodyUid) -> Vec<(String, Vec<usize>)> {
        let own = self.own_face_appearance_indices(uid);
        let kept = self.kept_looks_besides(uid, &own);
        if kept.is_empty() {
            return own;
        }
        let mut by_look: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for look in kept {
            by_look.entry(look.appearance).or_default().push(look.index);
        }
        by_look.into_iter().chain(own).collect()
    }

    /// The faces of a body's shape that have appearances of their own or
    /// of a feature they follow (mitcad#5754), by their index in
    /// [`Kernel::faces`]' order: (appearance id, face indices) per face
    /// appearance that finds faces, as [`Document::face_appearances`] finds
    /// them and in its order (a later entry is what a face shows).
    pub(super) fn own_face_appearance_indices(&self, uid: BodyUid) -> Vec<(String, Vec<usize>)> {
        self.body_face_looks(uid)
            .map(|looks| looks.indices())
            .unwrap_or_default()
    }

    /// The appearances of a body's faces at the marker: its own face
    /// appearances with the faces each finds, and the links of features
    /// with the faces each paints (`feature_appearances.rs`). None when
    /// the body has neither.
    pub(super) fn body_face_looks(&self, uid: BodyUid) -> Option<BodyFaceLooks> {
        let assigned = self
            .state
            .body_attributes
            .get(&uid)
            .map(|a| &a.face_appearances)
            .filter(|a| !a.is_empty());
        // A link paints only a body its feature or a later one set: the
        // others' face names are not read for it (mitcad#5800).
        let linked_here = self.links_may_paint(uid);
        if assigned.is_none() && !linked_here {
            return None;
        }
        // The names of the body's faces, each face's names together.
        let names = self.body_face_names(uid);
        let faces = parsed_names(&names);
        let walls = self.walls();
        let here = walls.on(uid);
        let finder = FaceFinder::new(&faces, &here);
        let own: Vec<OwnFaceLook> = assigned
            .into_iter()
            .flatten()
            .map(|(face, appearance)| OwnFaceLook {
                face: face.clone(),
                appearance: appearance.clone(),
                found: FaceName::from_str(face)
                    .map(|name| {
                        finder
                            .found(&name)
                            .into_iter()
                            .map(|(i, name)| (i, name.to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        let taken: BTreeSet<usize> = own
            .iter()
            .flat_map(|o| o.found.iter().map(|(i, _)| *i))
            .collect();
        let linked = if linked_here {
            self.linked_faces(uid, &names, &walls, &taken)
        } else {
            Vec::new()
        };
        (!own.is_empty() || !linked.is_empty()).then_some(BodyFaceLooks { own, linked })
    }
}

impl<K: Kernel> Document<K> {
    /// The looks of the faces of this design's bodies.
    pub(super) fn face_looks(&self) -> FaceLooks<'_, K> {
        self.face_looks_in(&self.result)
    }

    /// [`Self::face_looks`] of the bodies as `result` (the document's, or a
    /// preview's) has them, whose bodies' own looks are the document's.
    pub(super) fn face_looks_in<'a>(
        &'a self,
        result: &'a Recomputed<K::Shape>,
    ) -> FaceLooks<'a, K> {
        FaceLooks {
            kernel: self.kernel(),
            state: &self.state,
            result,
            body_look: Box::new(move |body| self.body_look(body, None).map(str::to_owned)),
        }
    }
}
