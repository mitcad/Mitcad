// SPDX-License-Identifier: MIT
//! Discard History where a feature names a face, an edge or a vertex without
//! its body, as a sketch may (mitcad#7791, mitcad#7869, mitcad#7873).
//!
//! A plain body joined with a sheet metal body (a Combine with Keep Tools) has
//! faces with the names of the sheet's. The joined body becomes a new one, the
//! sheet metal body stays, so such a name has to be told apart: it is of the
//! body that the feature found it on, where the feature stands on the
//! timeline.
//!
//! - On a body that Discard History leaves alone, the faces that a feature
//!   which made or changed that body gave it keep their names, wherever that
//!   feature is: in the component, or in the design before the body came in.
//!   Any other face there came from a body that has become a new one, and has
//!   that one's name afterwards.
//! - On a body that becomes a new one, every face is the new one's, also one
//!   that a feature outside made before the body came in.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::outside::{Outside, bodies_at, faces_of};
use super::{Pointing, StandIns};
use crate::document::ModelError;
use crate::document::made_names::MadeNames;
use crate::document::save_component::{Renames, edit_def};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::{FaceName, TopoName};

/// The names without a body that are on a body that stays.
#[derive(Default)]
pub(super) struct Found {
    /// That body, by the feature that has the name and the name as it is
    /// written there.
    on: BTreeMap<(FeatureUid, String), BodyUid>,
    /// The features that made or changed each of these bodies.
    set_by: BTreeMap<BodyUid, BTreeSet<FeatureUid>>,
}

impl Found {
    /// The new names, before any face is added.
    pub fn names(&self) -> Bodiless<'_> {
        let staying = self.set_by.keys().map(|body| (*body, Renames::default()));
        Bodiless {
            found: self,
            all: Renames::default(),
            staying: staying.collect(),
        }
    }
}

/// The new names of what features name without a body.
pub(super) struct Bodiless<'a> {
    found: &'a Found,
    /// Every face of the component's own new bodies.
    all: Renames,
    /// For what is on a body that stays: those but for the faces that the
    /// features of that body made.
    staying: BTreeMap<BodyUid, Renames>,
}

impl Bodiless<'_> {
    /// The faces of a body of the new base feature `uid`, as
    /// [`Renames::add_faces`] takes them.
    pub fn add_faces(
        &mut self,
        uid: FeatureUid,
        first: u32,
        faces: &[Vec<String>],
    ) -> Result<(), ModelError> {
        self.all.add_faces(uid, first, faces, &|_| true)?;
        for (body, names) in &mut self.staying {
            let set_by = &self.found.set_by[body];
            names.add_faces(uid, first, faces, &|f| !set_by.contains(&f))?;
        }
        Ok(())
    }

    /// The new text of what the feature `reader` names without a body; None
    /// when it stays.
    pub fn text(&self, reader: FeatureUid, text: &str) -> Option<String> {
        let on = self.found.on.get(&(reader, text.to_owned()));
        let names = on.map_or(&self.all, |body| &self.staying[body]);
        names.text(text)
    }
}

impl<K: Kernel> Outside<'_, K> {
    /// Looks up the names without a body in the features that stay, those that
    /// have a face of `new`: every face of the component's own new bodies.
    pub fn found_bodiless(&self, new: &Renames) -> Result<Found, ModelError> {
        let mut found = Found::default();
        if self.stays.is_empty() {
            return Ok(found);
        }
        let names: RefCell<BTreeSet<String>> = RefCell::default();
        let ask = |_: FeatureUid, text: &str| -> Option<String> {
            if new.text(text).is_some() {
                names.borrow_mut().insert(text.to_owned());
            }
            None
        };
        let (stand_ins, every, made) = (StandIns::new(), Renames::default(), MadeNames::default());
        // (Only to tell the component's own bodies from those placed in it.)
        let own = BTreeMap::from([(Vec::new(), Renames::default())]);
        let pointing = Pointing {
            a: self.doc.assembly(),
            component: self.component,
            flatten: self.flatten,
            stand_ins: &stand_ins,
            renames: &own,
            every: &every,
            bodiless: Some(&ask),
            made: &made,
        };
        for entry in &self.doc.state.features {
            if self.removed.contains(&entry.uid) || !pointing.sees_it(entry) {
                continue;
            }
            edit_def(&entry.def, &mut |value| {
                pointing.value(value, pointing.own(), Some(entry.uid));
                false
            })?;
            for text in names.take() {
                let name = text.parse::<TopoName>().ok();
                if let Some(body) = name.and_then(|name| self.on_staying(entry.uid, &name)) {
                    let set_by = self.setters.get(&body).into_iter().flatten().copied();
                    found.set_by.entry(body).or_insert_with(|| set_by.collect());
                    found.on.insert((entry.uid, text), body);
                }
            }
        }
        Ok(found)
    }

    /// The body of the component that stays and that a name without a body in
    /// the feature `f` is on.
    fn on_staying(&self, f: FeatureUid, name: &TopoName) -> Option<BodyUid> {
        let (there, _) = bodies_at(self.doc, self.doc.state.position(f)?);
        let here = |body: &&BodyUid| there.get(*body) == Some(&self.component);
        let had = |body: &&BodyUid| self.was_on(f, **body, name);
        let mut staying = self.stays.iter().filter(here);
        if let Some(body) = staying.clone().find(had) {
            return Some(*body);
        }
        // A face found by another name than its own (a piece of one that is
        // whole again): on the body whose features made it, unless a body that
        // becomes a new one has the very name.
        let mut others = self.own.iter().chain(self.used_up.keys());
        if others.any(|body| !self.stays.contains(body) && here(&body) && had(&body)) {
            return None;
        }
        let made = |body: &&BodyUid| {
            faces_of(name)
                .iter()
                .all(|face| self.made_for(**body, face))
        };
        staying.find(made).copied()
    }

    /// Whether what the feature `f` names without a body keeps its name: every
    /// face of it is one that a feature of a body that stays made.
    pub fn keeps_bodiless(&self, f: FeatureUid, name: &TopoName) -> bool {
        self.on_staying(f, name)
            .is_some_and(|body| faces_of(name).iter().all(|face| self.made_for(body, face)))
    }

    /// Whether a feature that made or changed the body made the face.
    fn made_for(&self, body: BodyUid, face: &FaceName) -> bool {
        let set_by = self.setters.get(&body);
        set_by.is_some_and(|set_by| set_by.contains(&face.feature))
    }
}
