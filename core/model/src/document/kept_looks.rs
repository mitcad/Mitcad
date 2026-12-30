// SPDX-License-Identifier: MIT
//! The appearance of faces that came from another body (mitcad#5759,
//! Combine's Keep Appearances): what a feature's result records of them
//! ([`crate::features::FeatureOutput::kept_faces`]) read at the marker.
//!
//! A face of a body shows, in this order:
//!
//! 1. its own face appearance on the body (an edit of the result's face
//!    wins);
//! 2. else, where a feature recorded that it came from other bodies, the
//!    look of the face it came from: that face's own appearance on its
//!    body, else the one that body's face keeps in turn (a chain of
//!    combines), else that body's appearance (its own, the body it was made
//!    from, its component's or its material's). A face that came from
//!    several bodies takes their look only where they all have the same
//!    one, else it keeps the body's look: no tool wins by its place in the
//!    list. The latest feature that recorded the face decides;
//! 3. else the body's appearance.
//!
//! Nothing is written into the bodies' attributes: the record is part of
//! the feature's result, so an edit, an undo, a suppression or Keep
//! Appearances turned off recomputes it and leaves nothing behind. The
//! faces are those of [`Document::face_appearance_indices`], so the views,
//! the renders and the exported files show the same; a preview's are read
//! from the preview's result the same way, and those of a design that is
//! linked from its own ([`FaceLooks`], mitcad#7687).
//!
//! The wall of a hole cut into a sheet is the same face under the name a
//! later sheet feature gives it (`cut_wall_faces.rs`, mitcad#7450), as any
//! result up to the marker tells: a tool's sheet is gone once it is used.

use std::collections::BTreeSet;
use std::str::FromStr;

use super::Document;
use super::face_looks::FaceLooks;
use crate::features::cut_walls::{CutWalls, FaceFinder, OwnNames};
use crate::features::kept_faces::{names_meet, parsed};
use crate::features::{FeatureDef, KeptFace};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::Recomputed;
use crate::topo::FaceName;

/// How many bodies back a face's look is followed: a chain of combines
/// that each keep their tools' looks, and a loop of them stopped.
const DEPTH: usize = 16;

/// A face of a body that shows the appearance of a face it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptFaceLook {
    /// The face's index in [`Kernel::faces`]' order.
    pub index: usize,
    /// The face's name (its first).
    pub face: String,
    pub appearance: String,
    /// The body it came from (the first of several that agree).
    pub from: BodyUid,
}

/// A face appearance of a body a preview changes, as the preview's shape
/// has it: as the `bodies` query's `face_appearances` lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFaceLook {
    /// The name the face appearance was given (a kept face's own name).
    pub face: String,
    pub appearance: String,
    /// A name of each face of the preview's shape it finds.
    pub faces: Vec<String>,
    /// A face that keeps the look of the body it came from: that body.
    pub kept_from: Option<BodyUid>,
    /// An appearance that follows a feature's faces (mitcad#5754): that
    /// feature (`face` is empty).
    pub feature: Option<FeatureUid>,
}

/// What the features of `result` recorded of a body's faces that came
/// from other bodies, in timeline order (features after the marker and
/// suppressed ones have no output).
fn kept_records<S>(result: &Recomputed<S>, uid: BodyUid) -> Vec<&KeptFace> {
    result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .filter_map(|output| output.kept_faces.get(&uid))
        .flatten()
        .collect()
}

/// The latest record of a face, by its names (by the cuts' own ones, as
/// `walls` gives them on its body).
fn latest<'a>(
    walls: &OwnNames,
    records: &[&'a KeptFace],
    names: &[FaceName],
) -> Option<&'a KeptFace> {
    records
        .iter()
        .rev()
        .find(|record| names_meet(&walls.own_names(&parsed(&record.names)), names))
        .copied()
}

/// Whether the feature `def` makes keeps the looks of the bodies it takes
/// (Keep Appearances on), so that its result may record faces that came from
/// them.
pub(super) fn keeps_looks(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::Combine(def) => def.keep_appearances,
        FeatureDef::SplitBody(def) => def.keep_appearances,
        FeatureDef::BoundaryFill(def) => def.keep_appearances,
        FeatureDef::Stitch(def) => def.keep_appearances,
        FeatureDef::ReplaceFace(def) => def.keep_appearances,
        FeatureDef::PocketInsert(def) => def.keep_appearances,
        FeatureDef::Extrude(def) => def.keep_appearances,
        def => def.info().keeps_merged_appearances(),
    }
}

impl<K: Kernel> Document<K> {
    /// The faces of a body at the marker that show the appearance of a
    /// face they came from (rule 2 of the module documentation), by their
    /// index in [`Kernel::faces`]' order; a face with an appearance of its
    /// own on the body is left out, and so is one whose look is the body's
    /// own anyway.
    pub fn kept_face_looks(&self, uid: BodyUid) -> Vec<KeptFaceLook> {
        let looks = self.face_looks();
        let own = looks.own_face_appearance_indices(uid);
        looks.kept_looks_besides(uid, &own)
    }
}

impl<K: Kernel> FaceLooks<'_, K> {
    /// [`Document::kept_face_looks`] without the faces `own` paints
    /// ([`FaceLooks::own_face_appearance_indices`]: the body's own face
    /// appearances and those that follow a feature's faces, mitcad#5754,
    /// which win over a look the face came with).
    pub(super) fn kept_looks_besides(
        &self,
        uid: BodyUid,
        own: &[(String, Vec<usize>)],
    ) -> Vec<KeptFaceLook> {
        let painted: BTreeSet<usize> = own
            .iter()
            .flat_map(|(_, faces)| faces.iter().copied())
            .collect();
        let mut looks = self.kept_looks(uid);
        looks.retain(|look| !painted.contains(&look.index));
        looks
    }

    /// The faces of a body without an appearance of their own on it that
    /// show the look of a face they came from.
    fn kept_looks(&self, uid: BodyUid) -> Vec<KeptFaceLook> {
        let records = kept_records(self.result, uid);
        if records.is_empty() {
            return Vec::new();
        }
        let Some(shape) = self.shape(uid) else {
            return Vec::new();
        };
        let faces = self.kernel.faces(shape).unwrap_or_default();
        let names: Vec<Vec<FaceName>> = faces.iter().map(|face| parsed(&face.names)).collect();
        let walls = OwnNames::of_history(self.result);
        let here = walls.on(uid);
        let finder = FaceFinder::new(&names, &here);
        // The faces with an appearance of their own on the body.
        let painted: BTreeSet<usize> = self
            .state
            .body_attributes
            .get(&uid)
            .map(|a| &a.face_appearances)
            .into_iter()
            .flatten()
            .filter_map(|(face, _)| FaceName::from_str(face).ok())
            .flat_map(|reference| {
                finder
                    .found(&reference)
                    .into_iter()
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            })
            .collect();
        let own = (self.body_look)(uid);
        let mut looks = Vec::new();
        for (index, (face, face_names)) in faces.iter().zip(&names).enumerate() {
            if painted.contains(&index) {
                continue;
            }
            let Some(record) = latest(&here, &records, &here.own_names(face_names)) else {
                continue;
            };
            let Some((appearance, from)) = self.record_look(record, &walls, 0) else {
                continue;
            };
            if own.as_deref() == Some(appearance.as_str()) {
                continue;
            }
            looks.push(KeptFaceLook {
                index,
                face: face.names.first().cloned().unwrap_or_default(),
                appearance,
                from,
            });
        }
        looks
    }

    /// The look of a recorded face: that of the faces it came from where
    /// they all have one and it is the same, with the first body; None
    /// otherwise. `walls`: the cuts' own names of the walls in the sheets.
    fn record_look(
        &self,
        record: &KeptFace,
        walls: &OwnNames,
        depth: usize,
    ) -> Option<(String, BodyUid)> {
        let mut found: Option<(String, BodyUid)> = None;
        for source in &record.from {
            let here = walls.on(source.body);
            let names = here.own_names(&parsed(&source.names));
            let look = self.source_face_look(source.body, &names, walls, depth)?;
            match &found {
                None => found = Some((look, source.body)),
                Some((other, _)) if *other == look => {}
                Some(_) => return None,
            }
        }
        found
    }

    /// The look of a body's face (by its names, the cuts' own ones) as a face that came from it
    /// shows it: the face's own appearance on the body, else the one it
    /// keeps from a body before it, else the body's.
    fn source_face_look(
        &self,
        body: BodyUid,
        names: &[FaceName],
        walls: &OwnNames,
        depth: usize,
    ) -> Option<String> {
        if depth >= DEPTH {
            return None;
        }
        let here = walls.on(body);
        if let Some(attributes) = self.state.body_attributes.get(&body) {
            for (face, look) in &attributes.face_appearances {
                if let Ok(reference) = FaceName::from_str(face)
                    && names.iter().any(|n| n.matches(&here.meant(&reference)))
                {
                    return Some(look.clone());
                }
            }
        }
        let records = kept_records(self.result, body);
        if let Some(record) = latest(&here, &records, names)
            && let Some((look, _)) = self.record_look(record, walls, depth + 1)
        {
            return Some(look);
        }
        (self.body_look)(body)
    }
}

impl<K: Kernel> Document<K> {
    /// The face appearances of a body as a preview's `result` has it
    /// (mitcad#5759), a later entry being what a face shows: the faces that
    /// keep the look of the body they came from, then the appearances that
    /// follow features' faces (mitcad#5754), then the body's own face
    /// appearances, each with the faces it finds on the preview's shape.
    /// Empty for a body without kept faces (its preview shows its face
    /// appearances as before).
    pub(crate) fn preview_face_looks(
        &self,
        result: &Recomputed<K::Shape>,
        uid: BodyUid,
    ) -> Vec<PreviewFaceLook> {
        let kept = self.face_looks_in(result).kept_looks(uid);
        if kept.is_empty() {
            return Vec::new();
        }
        let mut looks: Vec<PreviewFaceLook> = kept
            .into_iter()
            .map(|k| PreviewFaceLook {
                faces: vec![k.face.clone()],
                face: k.face,
                appearance: k.appearance,
                kept_from: Some(k.from),
                feature: None,
            })
            .collect();
        let shape_names: Vec<Vec<String>> = result
            .bodies
            .get(&uid)
            .and_then(|shape| self.kernel().faces(&shape.value).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|face| face.names)
            .collect();
        let names: Vec<Vec<FaceName>> = shape_names.iter().map(|n| parsed(n)).collect();
        let walls = OwnNames::of(CutWalls::of(Some(&result.sheets)));
        let here = walls.on(uid);
        let finder = FaceFinder::new(&names, &here);
        let mut own = Vec::new();
        let mut taken = BTreeSet::new();
        if let Some(assigned) = self.state.body_attributes.get(&uid) {
            for (face, appearance) in &assigned.face_appearances {
                let Ok(reference) = FaceName::from_str(face) else {
                    continue;
                };
                let found = finder.found(&reference);
                if found.is_empty() {
                    continue;
                }
                taken.extend(found.iter().map(|(i, _)| *i));
                own.push(PreviewFaceLook {
                    face: face.clone(),
                    appearance: appearance.clone(),
                    faces: found.into_iter().map(|(_, n)| n.to_string()).collect(),
                    kept_from: None,
                    feature: None,
                });
            }
        }
        for link in self
            .face_looks()
            .linked_faces(uid, &shape_names, &walls, &taken)
        {
            looks.push(PreviewFaceLook {
                face: String::new(),
                appearance: link.appearance,
                faces: link.names,
                kept_from: None,
                feature: Some(link.feature),
            });
        }
        looks.extend(own);
        looks
    }
}
