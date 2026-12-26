// SPDX-License-Identifier: MIT
//! Where a component's sketch was made (mitcad#4478, reference/sketch-geometry.md "Where a
//! sketch of a component placed several times was made"): a component
//! placed several times has one set of sketches, which the application
//! draws at one of its occurrences. A sketch whose plane or projections
//! link another component's geometry finds that occurrence through its
//! links; one without links (on an origin plane, on its own component's
//! face) has it kept here, by sketch, as display state saved with the
//! design, so that it is drawn there again after the design is opened.
//!
//! Each change is an undo step that recomputes nothing, as the other
//! display state's are (`display.rs`); the application folds it into the
//! sketch edit's own step. A design saved without it has none: the
//! application draws the sketch as before.
//!
//! The places follow the commands that change the paths to them
//! (mitcad#6523, [`DocState::follow_sketch_places`]): Make Unique, Reparent
//! Occurrence and Move Features into a Component.

use super::display::path_uids;
use super::{DocState, Document, ModelError, invalid};
use crate::features::{FeatureDef, OccurrencePath};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

impl DocState {
    /// The sketches whose place is kept and their places, as `change`
    /// changes them. A place that is the root now goes: a root's sketch has
    /// none.
    pub(super) fn follow_sketch_places(
        &mut self,
        change: &dyn Fn(&mut FeatureUid, &mut OccurrencePath),
    ) {
        let places = &mut self.display.sketch_places;
        if places.is_empty() {
            return;
        }
        *places = std::mem::take(places)
            .into_iter()
            .filter_map(|(mut sketch, place)| {
                let Ok(uids) = path_uids(&place) else {
                    return Some((sketch, place));
                };
                let mut path = OccurrencePath(uids);
                change(&mut sketch, &mut path);
                (!path.is_empty()).then(|| (sketch, path.to_string()))
            })
            .collect();
    }
}

impl<K: Kernel> Document<K> {
    /// Keeps `occurrence` (a path from the root, `O1/O4`) as where a
    /// sketch of a component was made (`Place Sketch1`), or forgets it (an
    /// empty path), unless nothing changes. Either kind of sketch; the
    /// path must lead to the sketch's component. A root's sketch has no
    /// occurrence: only an empty path is taken for it.
    pub fn set_sketch_place(
        &mut self,
        sketch: FeatureUid,
        occurrence: &str,
    ) -> Result<(), ModelError> {
        let Some(entry) = self.state.entry(sketch) else {
            return Err(invalid("the sketch is not in the design"));
        };
        if !matches!(
            entry.def,
            FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
        ) {
            return Err(invalid(format!("{} is not a sketch", entry.name)));
        }
        let name = entry.name.clone();
        let component = entry.component;
        if !occurrence.is_empty() && !self.path_leads_to(occurrence, component)? {
            return Err(invalid(format!(
                "the place of {name} is not an occurrence of the sketch's component"
            )));
        }
        let current = self
            .state
            .display
            .sketch_places
            .get(&sketch)
            .map(String::as_str);
        if current.unwrap_or("") == occurrence {
            return Ok(());
        }
        let occurrence = occurrence.to_owned();
        self.apply_with(|state| {
            if occurrence.is_empty() {
                state.display.sketch_places.remove(&sketch);
            } else {
                state.display.sketch_places.insert(sketch, occurrence);
            }
            Ok((format!("Place {name}"), (), false))
        })
    }

    /// Where a sketch was made, as [`Document::set_sketch_place`] kept it,
    /// while that occurrence path is still in the design and leads to the
    /// sketch's component; None for a sketch without a place, one that is
    /// gone, and a place whose occurrence was removed or moved elsewhere.
    pub fn sketch_place(&self, sketch: FeatureUid) -> Option<&str> {
        let place = self.state.display.sketch_places.get(&sketch)?;
        let entry = self.state.entry(sketch)?;
        self.path_leads_to(place, entry.component)
            .unwrap_or(false)
            .then_some(place.as_str())
    }

    /// Whether an occurrence path names occurrences that are there, each
    /// placed in the one before it (the first in the root), and the last
    /// one places `component`. An ill-formed path is refused.
    fn path_leads_to(&self, path: &str, component: ComponentUid) -> Result<bool, ModelError> {
        let uids = path_uids(path).map_err(invalid)?;
        let assembly = self.assembly();
        let mut parent = ComponentUid::ROOT;
        for uid in uids {
            let Some(occurrence) = assembly.occurrence(uid) else {
                return Ok(false);
            };
            if occurrence.parent != parent {
                return Ok(false);
            }
            parent = occurrence.component;
        }
        Ok(parent == component && component != ComponentUid::ROOT)
    }
}
