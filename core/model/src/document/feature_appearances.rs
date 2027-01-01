// SPDX-License-Identifier: MIT
//! Appearances that follow a feature's faces (mitcad#5754, GitHub
//! mitcad/Mitcad#1794; `reference/app-and-agents.md`, "Appearances that
//! follow a feature's faces"): an appearance given to a feature instead of
//! to faces picked one by one. The design keeps the link (the feature and
//! the appearance id, [`DocState::feature_appearances`]); the faces it
//! paints are found again at the timeline marker whenever they are read,
//! so a face the feature makes after an edit takes the appearance and one
//! it no longer makes shows its body's again, also when the number of its
//! faces stays the same.
//!
//! **The faces of a feature** ([`Document::feature_faces`]) are those the
//! Timeline's hover highlights, which reads them here too: the faces of
//! the bodies at the marker one of whose names is the feature's
//! (`F7:…`), on every body it made or changed; a Move Face's are the faces
//! it moved, which keep their names (mitcad#531), found by its definition
//! as a face appearance finds its face (`features/renamed.rs`). The wall of
//! a hole an ordinary feature cut into a sheet stays that feature's when a
//! later sheet feature builds the sheet again and names it by the sheet's
//! curve (mitcad#7450). The edges a
//! Fillet or a Chamfer was given and the faces next to them are not its
//! faces, nor is a body as a whole. A feature that is suppressed, failed or
//! after the marker has none, and gets its faces back when it is restored.
//!
//! **Which appearance a face shows:** a face's own appearance
//! (`set_face_appearance`) first, then that of the last linked feature in
//! the timeline whose faces it is among, then its body's. A feature's link
//! goes when the feature is deleted, when its appearance is deleted, or
//! with Default (`set_feature_appearance` with no appearance). Discard
//! History, which removes the features, first writes each link as face
//! appearances of the faces it paints (mitcad#5800,
//! [`Document::with_linked_face_appearances`]), so they look the same.
//! Convert to Features gives a part's link to the features that take its
//! place (mitcad#6311, [`DocState::replace_part_look`]).
//!
//! **Which bodies are read** (mitcad#5800): a body's shape at the marker
//! is what the last feature that set it made, so a feature's faces can be
//! on it only when that feature or a later one set it. Only such bodies'
//! face names are read for the links ([`FaceLooks::set_since`]): the
//! `bodies` query and the view leave the others alone.

use std::borrow::Cow;
use std::collections::BTreeSet;

use super::browser::has_visibility;
use super::cut_wall_faces::parsed_names;
use super::face_looks::FaceLooks;
use super::{BodyAttributes, DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::{ChangeHead, FeatureStatus};

/// The faces of a feature on one body at the marker
/// ([`Document::feature_faces`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureFaces {
    pub body: BodyUid,
    /// Their indices in [`Kernel::faces`]' order, ascending.
    pub faces: Vec<usize>,
    /// A name of each face, in the order of `faces`: one of the feature's
    /// own where the face has one, else its first.
    pub names: Vec<String>,
}

/// A feature's link on one body: the faces of the body at the marker that
/// show the linked appearance (those no face appearance of the body's own
/// takes, nor a later linked feature).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkedFaces {
    pub feature: FeatureUid,
    pub appearance: String,
    pub faces: Vec<usize>,
    pub names: Vec<String>,
}

// The reading, of the open design or of one that is linked (mitcad#7687).
impl<K: Kernel> FaceLooks<'_, K> {
    /// The appearances linked to features, in the timeline's order: (the
    /// feature, the appearance id). A link of a feature the design no
    /// longer has is not listed.
    fn feature_appearances(&self) -> Vec<(FeatureUid, String)> {
        let mut links: Vec<(usize, FeatureUid, String)> = self
            .state
            .feature_appearances
            .iter()
            .filter_map(|(uid, look)| Some((self.state.position(*uid)?, *uid, look.clone())))
            .collect();
        links.sort_by_key(|(position, _, _)| *position);
        links
            .into_iter()
            .map(|(_, uid, look)| (uid, look))
            .collect()
    }

    /// The links that paint faces of a body at the marker, in the
    /// timeline's order, each with the faces it paints: faces none of
    /// `own` (the faces the body's own face appearances find) take, each
    /// face once, by the last linked feature whose faces it is among.
    /// `names` are the body's faces' names ([`Kernel::faces`]), `walls` the
    /// cuts' own names of the walls in the sheets there.
    pub(super) fn linked_faces(
        &self,
        body: BodyUid,
        names: &[Vec<String>],
        walls: &OwnNames,
        own: &BTreeSet<usize>,
    ) -> Vec<LinkedFaces> {
        let links = self.feature_appearances();
        if links.is_empty() || names.is_empty() {
            return Vec::new();
        }
        let own_names = own_texts(walls, names);
        let mut taken = own.clone();
        let mut found: Vec<LinkedFaces> = Vec::new();
        // The last in the timeline first: an earlier one paints only what
        // the later ones leave.
        for (feature, appearance) in links.into_iter().rev() {
            if !self.feature_shows_faces(feature) {
                continue;
            }
            let faces: Vec<usize> = match self.moved_faces(feature) {
                Some((moved_body, faces)) if moved_body == body => faces,
                Some(_) => Vec::new(),
                None => named_by(&own_names, feature),
            };
            let faces: Vec<usize> = faces.into_iter().filter(|i| taken.insert(*i)).collect();
            if faces.is_empty() {
                continue;
            }
            found.push(LinkedFaces {
                feature,
                appearance,
                names: faces
                    .iter()
                    .map(|&i| face_label(&names[i], &own_names[i], feature))
                    .collect(),
                faces,
            });
        }
        found.reverse();
        found
    }

    /// Whether an appearance linked to a feature may paint faces of a body
    /// at the marker: a linked feature set it, or a later feature did
    /// ([`FaceLooks::set_since`]). Only then are its face names read for the
    /// links (mitcad#5800).
    pub(super) fn links_may_paint(&self, body: BodyUid) -> bool {
        let links = &self.state.feature_appearances;
        !links.is_empty() && self.set_since(body, &|uid| links.contains_key(&uid))
    }

    /// Whether a feature `from` accepts, or one after it in the timeline,
    /// set the body: the body's shape at the marker is what its last setter
    /// made, so only then can faces named by such a feature be on it. A
    /// failed, suppressed or rolled back feature sets nothing.
    pub(super) fn set_since(&self, body: BodyUid, from: &dyn Fn(FeatureUid) -> bool) -> bool {
        let mut set = false;
        // From the end: the body's last setter first, then whether one of
        // `from` is at or before it.
        for result in self.result.results.iter().rev() {
            if !set && let Some(output) = &result.output {
                set = output
                    .changes
                    .heads()
                    .iter()
                    .any(|head| matches!(head, ChangeHead::Set(b, _) if *b == body));
            }
            if set && from(result.uid) {
                return true;
            }
        }
        false
    }

    /// A feature's status ([`Document::status`]).
    fn status(&self, feature: FeatureUid) -> Option<&FeatureStatus> {
        self.state
            .position(feature)
            .and_then(|i| self.result.results.get(i))
            .filter(|result| result.uid == feature)
            .or_else(|| self.result.result(feature))
            .map(|result| &result.status)
    }

    /// Whether a feature has its faces at the marker: it is in the design,
    /// before the marker, not suppressed and its last evaluation
    /// succeeded.
    fn feature_shows_faces(&self, feature: FeatureUid) -> bool {
        self.state.entry(feature).is_some()
            && matches!(self.status(feature), Some(FeatureStatus::Ok))
    }

    /// A Move Face's moved faces on its body at the marker, when it finds
    /// any (they keep their names, so no face has the feature's own); None
    /// for another feature or one whose faces are not found.
    fn moved_faces(&self, feature: FeatureUid) -> Option<(BodyUid, Vec<usize>)> {
        let FeatureDef::MoveFace(def) = &self.state.entry(feature)?.def else {
            return None;
        };
        let names = parsed_names(&self.body_face_names(def.body));
        let walls = self.walls().on(def.body);
        let finder = FaceFinder::new(&names, &walls);
        let faces: BTreeSet<usize> = def
            .faces
            .iter()
            .flat_map(|name| finder.found(name).into_iter().map(|(i, _)| i))
            .collect();
        (!faces.is_empty()).then(|| (def.body, faces.into_iter().collect()))
    }

    /// The names of each face of a body at the marker, in
    /// [`Kernel::faces`]' order; none for a body that is not there. Read
    /// alone where the kernel can ([`Kernel::face_name_lists`]: the
    /// Timeline's hover reads them for every body), else from `faces`.
    pub(super) fn body_face_names(&self, body: BodyUid) -> Vec<Vec<String>> {
        let Some(shape) = self.result.bodies.get(&body).map(|shape| &shape.value) else {
            return Vec::new();
        };
        match self.kernel.face_name_lists(shape) {
            Ok(names) => names,
            Err(_) => self
                .kernel
                .faces(shape)
                .map(|faces| faces.into_iter().map(|face| face.names).collect())
                .unwrap_or_default(),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The appearances linked to features, in the timeline's order: (the
    /// feature, the appearance id). A link of a feature the design no
    /// longer has is not listed.
    pub fn feature_appearances(&self) -> Vec<(FeatureUid, String)> {
        self.face_looks().feature_appearances()
    }

    /// [`FaceLooks::links_may_paint`] at the marker.
    pub(crate) fn links_may_paint(&self, body: BodyUid) -> bool {
        self.face_looks().links_may_paint(body)
    }

    /// [`FaceLooks::body_face_names`] at the marker.
    pub(crate) fn body_face_names(&self, body: BodyUid) -> Vec<Vec<String>> {
        self.face_looks().body_face_names(body)
    }

    /// Gives features an appearance that follows their faces, or with
    /// None takes their link away (their faces show what they would
    /// without it): one undo step that recomputes nothing, none when
    /// nothing changes. Every feature must be in the design; with an
    /// appearance, each must have faces at the marker
    /// ([`Document::feature_faces`]).
    pub fn set_feature_appearance(
        &mut self,
        features: &[FeatureUid],
        appearance: Option<&str>,
    ) -> Result<(), ModelError> {
        if features.is_empty() {
            return Err(invalid("no features are given"));
        }
        if appearance.is_some_and(|id| id.trim().is_empty()) {
            return Err(invalid("the appearance id is empty"));
        }
        let mut uids: Vec<FeatureUid> = Vec::with_capacity(features.len());
        for uid in features {
            let entry = self
                .state
                .entry(*uid)
                .ok_or(ModelError::NoSuchFeature(*uid))?;
            if appearance.is_some() && self.feature_faces(*uid).is_empty() {
                return Err(invalid(format!(
                    "{} has no faces at the timeline marker",
                    entry.name
                )));
            }
            if !uids.contains(uid) {
                uids.push(*uid);
            }
        }
        let mut links = self.state.feature_appearances.clone();
        for uid in &uids {
            match appearance {
                Some(id) => {
                    links.insert(*uid, id.to_owned());
                }
                None => {
                    links.remove(uid);
                }
            }
        }
        if links == self.state.feature_appearances {
            return Ok(());
        }
        let label = feature_appearance_label(
            appearance.is_some(),
            &uids
                .iter()
                .filter_map(|uid| self.state.entry(*uid).map(|e| e.name.clone()))
                .collect::<Vec<_>>(),
        );
        self.apply_with(|state| {
            state.feature_appearances = links;
            Ok((label, (), false))
        })
    }

    /// The faces a feature identifies at the marker, by body: those the
    /// Timeline's hover highlights and an appearance linked to it paints
    /// (see the module documentation). None for a feature that is not
    /// there, suppressed, failed or after the marker, or that has no faces
    /// (a sketch, a construction feature).
    pub fn feature_faces(&self, feature: FeatureUid) -> Vec<FeatureFaces> {
        let looks = self.face_looks();
        if !looks.feature_shows_faces(feature) {
            return Vec::new();
        }
        let walls = OwnNames::of(self.cut_walls());
        if let Some((body, faces)) = looks.moved_faces(feature) {
            let names = self.body_face_names(body);
            return vec![FeatureFaces {
                body,
                names: faces
                    .iter()
                    .map(|&i| face_label(&names[i], &names[i], feature))
                    .collect(),
                faces,
            }];
        }
        self.result
            .bodies
            .keys()
            .filter(|&&body| looks.set_since(body, &|uid| uid == feature))
            .filter_map(|&body| {
                let names = self.body_face_names(body);
                let own = own_texts(&walls, &names);
                let faces = named_by(&own, feature);
                (!faces.is_empty()).then(|| FeatureFaces {
                    body,
                    names: faces
                        .iter()
                        .map(|&i| face_label(&names[i], &own[i], feature))
                        .collect(),
                    faces,
                })
            })
            .collect()
    }

    /// `attributes` (a body's) with the faces the appearances linked to
    /// features paint on the body at the marker written as face
    /// appearances of its own, by a name of each face: how the faces look
    /// stays when the features go (Discard History, mitcad#5800). A face
    /// appearance the body has itself keeps its face; a body no link
    /// paints keeps them as they are.
    #[doc(hidden)]
    pub fn with_linked_face_appearances(
        &self,
        body: BodyUid,
        mut attributes: BodyAttributes,
    ) -> BodyAttributes {
        if !self.links_may_paint(body) {
            return attributes;
        }
        for look in self.face_appearances(body) {
            if look.feature.is_none() {
                continue;
            }
            for face in look.faces.into_iter().filter(|f| !f.is_empty()) {
                attributes
                    .face_appearances
                    .entry(face)
                    .or_insert_with(|| look.appearance.clone());
            }
        }
        attributes
    }

    /// The features linked to an appearance, in the timeline's order.
    pub(crate) fn features_with_appearance(&self, id: &str) -> Vec<FeatureUid> {
        self.feature_appearances()
            .into_iter()
            .filter(|(_, look)| look == id)
            .map(|(uid, _)| uid)
            .collect()
    }
}

/// Whether a feature can make or change faces of a body: not a sketch,
/// construction geometry or a curve (what has a light bulb of its own),
/// nor a rule, a measured parameter or a body taken out.
fn may_have_faces(def: &FeatureDef) -> bool {
    !(has_visibility(def)
        || matches!(
            def,
            FeatureDef::SheetRules(_)
                | FeatureDef::PlasticRule(_)
                | FeatureDef::MeasuredParameter(_)
                | FeatureDef::RemoveBody(_)
                | FeatureDef::RemoveComponent(_)
        ))
}

impl DocState {
    /// The appearance linked to `part` goes to the features `made` that take
    /// its place and make its faces (Convert to Features, mitcad#6311): the
    /// faces it painted show it still, and those the features make later
    /// take it. It comes before the appearances the features brought from
    /// the part's source, as it did on the part, and so it does before the
    /// source's face appearances on a body of `bodies` (body i of the part
    /// and the body it became) that had no attributes on the part: called
    /// before the attributes the part's bodies have replace the copied ones.
    #[doc(hidden)]
    pub fn replace_part_look(&mut self, part: FeatureUid, made: &[FeatureUid], bodies: &[BodyUid]) {
        let Some(look) = self.feature_appearances.remove(&part) else {
            return;
        };
        for uid in made {
            if self.entry(*uid).is_some_and(|e| may_have_faces(&e.def)) {
                self.feature_appearances.insert(*uid, look.clone());
            }
        }
        for (body, i) in bodies.iter().zip(0u32..) {
            if self.body_attributes.contains_key(&BodyUid::new(part, i)) {
                continue;
            }
            let Some(attributes) = self.body_attributes.get_mut(body) else {
                continue;
            };
            attributes.face_appearances.clear();
            attributes.face_appearance_exprs.clear();
            attributes.face_materials.clear();
            if attributes.is_default() {
                self.body_attributes.remove(body);
            }
        }
    }
}

/// The faces' names with each wall of a cut in a sheet by the cut's own
/// name, each name in its place: what a feature's faces are told by.
fn own_texts<'a>(walls: &OwnNames, names: &'a [Vec<String>]) -> Cow<'a, [Vec<String>]> {
    if walls.is_empty() {
        Cow::Borrowed(names)
    } else {
        Cow::Owned(walls.texts(names))
    }
}

/// The faces one of whose names is the feature's own (`F7:…`).
fn named_by(names: &[Vec<String>], feature: FeatureUid) -> Vec<usize> {
    let prefix = format!("{feature}:");
    names
        .iter()
        .enumerate()
        .filter(|(_, face)| face.iter().any(|n| n.starts_with(&prefix)))
        .map(|(i, _)| i)
        .collect()
}

/// The name a face is listed by: the feature's own where it has one, else
/// its first; empty for a face without a name. `own`: the names as
/// [`own_texts`] gives them, by which one is the feature's.
fn face_label(names: &[String], own: &[String], feature: FeatureUid) -> String {
    let prefix = format!("{feature}:");
    names
        .iter()
        .zip(own)
        .find(|(_, own)| own.starts_with(&prefix))
        .map(|(name, _)| name)
        .or_else(|| names.first())
        .cloned()
        .unwrap_or_default()
}

/// The undo label: `Set Appearance of Emboss1`, `Set Appearance of 2
/// Features`, `Clear Appearance of Emboss1`.
fn feature_appearance_label(set: bool, names: &[String]) -> String {
    match (set, names) {
        (true, [one]) => format!("Set Appearance of {one}"),
        (false, [one]) => format!("Clear Appearance of {one}"),
        (true, many) => format!("Set Appearance of {} Features", many.len()),
        (false, many) => format!("Clear Appearance of {} Features", many.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block, corner};
    use crate::topo::FaceName;

    /// The view and the preview (`body_display_colors`) and the faces'
    /// colours a STEP or IGES file writes (`face_colors`) read one result:
    /// a Fillet's round in red, a face of the block of its own in blue.
    #[test]
    fn the_view_and_the_exported_face_colours_agree() {
        let mut b = block();
        let fillet = b.fillet(&[&corner(b.extrude, 1, 0)], 2.0);
        b.doc
            .set_feature_appearance(&[fillet], Some("paint_red"))
            .unwrap();
        let end = FaceName::end(b.extrude, b.region.clone()).to_string();
        b.doc
            .set_face_appearance(b.body, &[end], Some("paint_blue"))
            .unwrap();
        let shown = b.doc.body_display_colors(b.body).1;
        let exported: std::collections::BTreeMap<usize, [f64; 3]> = b
            .doc
            .face_colors(b.body)
            .into_iter()
            .map(|c| (c.face, c.color))
            .collect();
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert_eq!(exported, shown);
        let red = b.doc.appearance("paint_red").unwrap().display_color();
        let rounds = &b.doc.feature_faces(fillet)[0];
        assert_eq!(rounds.body, b.body);
        for face in &rounds.faces {
            assert_eq!(exported.get(face), Some(&red));
        }
    }

    /// Only a body the linked feature or a later one set can show its
    /// faces, so only such a body's face names are read (mitcad#5800).
    #[test]
    fn a_link_reads_only_the_bodies_set_since_its_feature() {
        let mut b = block();
        let later = b.circle_extrude("new_body", &[]);
        let second = BodyUid::new(later, 0);
        assert!(b.doc.body_shape(second).is_some());
        assert!(!b.doc.links_may_paint(b.body), "no link yet");
        b.doc
            .set_feature_appearance(&[later], Some("paint_red"))
            .unwrap();
        assert!(b.doc.links_may_paint(second));
        assert!(!b.doc.links_may_paint(b.body), "set before the link");
        assert!(b.doc.face_appearances(b.body).is_empty());
        assert!(b.doc.feature_faces(later).iter().all(|f| f.body == second));
        // A link on the block's feature: the block, and the body made
        // after it (it could carry the feature's faces).
        b.doc
            .set_feature_appearance(&[b.extrude], Some("paint_blue"))
            .unwrap();
        assert!(b.doc.links_may_paint(b.body));
        assert!(b.doc.links_may_paint(second));
        let blue = &b.doc.feature_faces(b.extrude);
        assert_eq!(blue.len(), 1, "{blue:?}");
        assert_eq!(blue[0].body, b.body);
    }

    #[test]
    fn faces_are_found_by_the_feature_s_own_names() {
        let names = vec![
            vec!["F2:side(c1)".to_owned()],
            vec!["F2:end(r)".to_owned(), "F7:fillet(E{a|b})".to_owned()],
            vec!["F17:side(c1)".to_owned()],
        ];
        let f7 = FeatureUid(7);
        assert_eq!(named_by(&names, f7), vec![1]);
        // F1 is no prefix of F17's names.
        assert_eq!(named_by(&names, FeatureUid(1)), Vec::<usize>::new());
        assert_eq!(face_label(&names[1], &names[1], f7), "F7:fillet(E{a|b})");
        assert_eq!(face_label(&names[0], &names[0], f7), "F2:side(c1)");
        assert_eq!(face_label(&[], &[], f7), "");
    }
}
