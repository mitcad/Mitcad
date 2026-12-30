// SPDX-License-Identifier: MIT
//! What many bodies and features show, changed in one command
//! (mitcad#6827).
//!
//! An import gives each body the file's visibility, appearance, material
//! and face appearances. A command for each of them copies the whole
//! definition and goes through everything that follows an edit, and hiding a
//! body or giving it an appearance recomputes the design besides: on an
//! assembly of 3000 bodies that took minutes after the last item, without a
//! sign of progress. [`BodyLooks`] collects the changes as the single
//! commands make them ([`Document::set_body_visible`],
//! [`Document::set_body_appearance`], [`Document::set_body_material`],
//! [`Document::set_face_appearance`]), and [`Document::set_body_looks`] makes
//! them in one step that recomputes nothing. [`Document::set_features_visible`]
//! does the same for light bulbs.

use std::collections::BTreeMap;

use super::browser::has_visibility;
use super::face_look_entries::{ClaimedFaces, FaceLookChange};
use super::{BodyAttributes, DocState, Document, ModelError, invalid};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;

/// Changes of bodies' attributes, not made yet.
#[derive(Debug, Clone, Default)]
pub struct BodyLooks {
    /// The attributes of each body changed so far.
    changed: BTreeMap<BodyUid, BodyAttributes>,
}

impl BodyLooks {
    /// The attributes of `uid` with the changes so far.
    pub fn attributes<K: Kernel>(&self, doc: &Document<K>, uid: BodyUid) -> BodyAttributes {
        self.changed
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| doc.body_attributes(uid))
    }

    /// The attributes of `uid` to change; refused for a body that is not at
    /// the timeline marker.
    fn of<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        uid: BodyUid,
    ) -> Result<&mut BodyAttributes, ModelError> {
        if doc.body_shape(uid).is_none() {
            return Err(invalid(format!(
                "body {uid} does not exist at the timeline marker"
            )));
        }
        Ok(self
            .changed
            .entry(uid)
            .or_insert_with(|| doc.body_attributes(uid)))
    }

    /// As [`Document::set_body_visible`].
    pub fn set_visible<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        uid: BodyUid,
        visible: bool,
    ) -> Result<(), ModelError> {
        let attributes = self.of(doc, uid)?;
        attributes.visible = visible;
        attributes.visible_when = None;
        Ok(())
    }

    /// As [`Document::set_body_appearance`] with an appearance.
    pub fn set_appearance<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        uid: BodyUid,
        appearance: &str,
    ) -> Result<(), ModelError> {
        if appearance.trim().is_empty() {
            return Err(invalid("the appearance id is empty"));
        }
        let attributes = self.of(doc, uid)?;
        attributes.appearance = Some(appearance.to_owned());
        attributes.appearance_expr = None;
        Ok(())
    }

    /// As [`Document::set_body_material`] with a material: the body's
    /// appearance stays as it is.
    pub fn set_material<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        uid: BodyUid,
        material: &str,
    ) -> Result<(), ModelError> {
        if doc.material(material).is_none() {
            return Err(invalid(format!("there is no material {material}")));
        }
        let attributes = self.of(doc, uid)?;
        attributes.material = Some(material.to_owned());
        attributes.material_expr = None;
        Ok(())
    }

    /// As [`Document::set_face_appearance`] with an appearance.
    pub fn set_face_appearance<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        uid: BodyUid,
        faces: &[String],
        appearance: &str,
    ) -> Result<(), ModelError> {
        if appearance.trim().is_empty() {
            return Err(invalid("the appearance id is empty"));
        }
        let attributes = self.of(doc, uid)?;
        // The entries the single command acts on (mitcad#7455).
        let ClaimedFaces {
            attributes: claimed,
            names,
            ..
        } = doc.claim_face_looks_from(
            uid,
            attributes.clone(),
            faces,
            FaceLookChange::Lay { plain: false },
        )?;
        *attributes = claimed;
        for name in names {
            attributes.face_appearance_exprs.remove(&name);
            attributes
                .face_appearances
                .insert(name, appearance.to_owned());
        }
        attributes.retain_face_materials();
        Ok(())
    }
}

impl<K: Kernel> Document<K> {
    /// Makes the changes `looks` collected in one undo step named `label`
    /// that recomputes nothing; none when nothing changes.
    pub fn set_body_looks(&mut self, label: &str, looks: BodyLooks) -> Result<(), ModelError> {
        let changed: Vec<(BodyUid, BodyAttributes)> = looks
            .changed
            .into_iter()
            .filter(|(uid, attributes)| *attributes != self.body_attributes(*uid))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        self.apply_with(|state| {
            for (uid, attributes) in changed {
                if attributes.is_default() {
                    state.body_attributes.remove(&uid);
                } else {
                    state.body_attributes.insert(uid, attributes);
                }
            }
            Ok((label.to_owned(), (), false))
        })
    }

    /// Whether each sketch and construction feature is shown, as
    /// [`Document::feature_shown`] tells it of one: that looks at what every
    /// feature uses each time.
    pub fn features_shown(&self) -> BTreeMap<FeatureUid, bool> {
        let used = self.state.used_sketches();
        self.state
            .features
            .iter()
            .filter_map(|entry| Some((entry.uid, self.state.feature_shown(entry, &used)?)))
            .collect()
    }

    /// Shows or hides sketches and construction features as
    /// [`Document::set_feature_visible`] does, in one undo step named
    /// `label` that recomputes nothing; none when nothing changes. Refused
    /// as a whole where one has no light bulb.
    pub fn set_features_visible(
        &mut self,
        label: &str,
        features: &[(FeatureUid, bool)],
    ) -> Result<(), ModelError> {
        let used = self.state.used_sketches();
        let mut changed = Vec::new();
        for &(uid, visible) in features {
            let entry = &self.state.features[self.state.require(uid)?];
            if !has_visibility(&entry.def) {
                return Err(invalid(format!(
                    "{} has no visibility of its own; show or hide its bodies",
                    entry.name
                )));
            }
            if self.state.feature_shown(entry, &used) != Some(visible) {
                let default = DocState::shown_by_default(entry, &used);
                changed.push((uid, (visible != default).then_some(visible)));
            }
        }
        if changed.is_empty() {
            return Ok(());
        }
        self.apply_with(|state| {
            for (uid, bulb) in changed {
                match bulb {
                    Some(visible) => state.feature_visibility.insert(uid, visible),
                    None => state.feature_visibility.remove(&uid),
                };
            }
            Ok((label.to_owned(), (), false))
        })
    }

    /// [`Document::fork`] with the undo steps: the design as it is now, for
    /// an importer that keeps what it has finished while it goes on.
    pub fn fork_with_undo(&self) -> Option<Document<K>> {
        let mut copy = self.fork()?;
        copy.undo.clone_from(&self.undo);
        Some(copy)
    }
}
