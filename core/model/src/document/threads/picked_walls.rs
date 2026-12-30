// SPDX-License-Identifier: MIT
//! What a picked face of a body is to the threads and holes on it, whichever
//! of its two names it was picked by (mitcad#7790). The wall of a hole cut
//! into a sheet has the cut's own name and, once a later sheet feature builds
//! the sheet again, the sheet's (`features/cut_walls.rs`); a join gives it
//! another. The callouts of the model and of the drawing sheets read it here.

use std::cell::OnceCell;

use crate::body_history::WallsBefore;
use crate::copied_faces::copied;
use crate::document::Document;
use crate::features::FeatureDef;
use crate::features::cut_walls::{OwnNames, sheet_wall};
use crate::features::renamed::find_name;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::{FaceName, TopoName};

impl<K: Kernel> Document<K> {
    /// The Thread features with a thread on one of the faces `picked` of the
    /// body `on`, in their order, each with the place of the first of its
    /// faces that is one of them: that face, or on a body that its own was
    /// joined into since (mitcad#7252) what it is there.
    pub fn threads_on(&self, on: BodyUid, picked: &[FaceName]) -> Vec<(FeatureUid, usize)> {
        let mut threads = self
            .features()
            .filter_map(|entry| match &entry.def {
                FeatureDef::Thread(def) => Some((entry.uid, def)),
                _ => None,
            })
            .peekable();
        if threads.peek().is_none() {
            return Vec::new();
        }
        let steps = self.body_steps();
        let history = self.body_history(&steps);
        let read = WallsBefore::default();
        let own = history.own_on(on);
        let same = |a: &FaceName, b: &FaceName| {
            a == b || (!own.is_empty() && own.meant(a) == own.meant(b))
        };
        let is_picked = |face: &FaceName| picked.iter().any(|picked| same(picked, face));
        let brought = OnceCell::new();
        let is_on = |by: FeatureUid, from: BodyUid, face: &FaceName| {
            if from == on {
                return is_picked(face);
            }
            let Some(shape) = self.body_shape(on) else {
                return false;
            };
            // (Most were never joined to it.)
            if !history.bodies_joined_to(by, from).contains(&on) {
                return false;
            }
            let brought = brought.get_or_init(|| history.brought_to(on, shape));
            let found = history.found_by(by, from, face);
            // A copy that the body was joined to has a wall of the same cut:
            // the joined sheet tells them apart, else their places do.
            let named = match history.names_brought(brought, from, &found) {
                [] => {
                    (is_picked(face) || is_picked(&found))
                        && self.lies_where_taken(&history, (by, from, &found), (on, shape), &read)
                }
                names => names.iter().any(is_picked),
            };
            named && history.wall_joined_to(by, from, face, &read).contains(&on)
        };
        threads
            .filter_map(|(by, def)| {
                let mut faces = def.faces.iter();
                let at = faces.position(|face| is_on(by, face.body, &face.face))?;
                Some((by, at))
            })
            .collect()
    }

    /// The cut's own name of the wall `face` of `body`, where a sheet built
    /// again names it by its curve, on a copy of the sheet the copy's
    /// (mitcad#7797); `face` itself else.
    pub fn wall_as_cut(&self, body: BodyUid, face: &FaceName) -> FaceName {
        // (The copy of such a wall has its name in the copier's.)
        let mut wall = face;
        while let Some(inner) = copied(wall) {
            wall = inner;
        }
        if sheet_wall(wall).is_none() {
            return face.clone();
        }
        let steps = self.body_steps();
        self.body_history(&steps).as_cut(body, face)
    }

    /// The name that `name`, a cut's wall in a sheet or one with it in its key
    /// (the rim of a hole), has on `body` at the marker, where that is its
    /// other one; None where `name` names it there or it is not there.
    pub fn named_now(&self, body: BodyUid, name: &TopoName) -> Option<TopoName> {
        let walls = self.cut_walls_on(body);
        if OwnNames::of(walls).is_empty() {
            return None;
        }
        let shape = self.body_shape(body)?;
        let (found, _) = find_name(self.kernel(), shape, walls, name).ok()??;
        // (With a cause a sketch change renamed it, which a pick does not
        // follow.)
        found.cause.is_none().then_some(found.name)
    }
}
