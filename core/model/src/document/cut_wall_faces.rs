// SPDX-License-Identifier: MIT
//! What a design keeps by a face's name (its colour, its filament material,
//! its print settings) on the wall of a hole an ordinary feature cut into a
//! sheet (mitcad#7450): the wall has the cut's own name until a later sheet
//! feature builds the sheet again and names it by the sheet's curve, and the
//! sheets' records tell one from the other (`features/cut_walls.rs`).
//!
//! What is set on such a wall is kept by the cut's own name, whichever name
//! it was given by, and one entry is all a wall has: setting it by one name
//! replaces, and clearing it takes away, what was kept by the other. Each
//! reader finds the faces with [`crate::features::cut_walls::FaceFinder`].

use std::collections::BTreeSet;
use std::str::FromStr;

use super::{BodyAttributes, Document};
use crate::features::cut_walls::{CutWalls, OwnNames};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::topo::FaceName;

impl<K: Kernel> Document<K> {
    /// The walls of cuts the sheets at the marker tell.
    pub(crate) fn cut_walls(&self) -> CutWalls<'_> {
        CutWalls::of(Some(&self.result.sheets))
    }

    /// [`Self::cut_walls`] for the names on `body` (mitcad#7797).
    pub(crate) fn cut_walls_on(&self, body: BodyUid) -> CutWalls<'_> {
        self.cut_walls().on(body)
    }

    /// The names of a body's faces at the marker, for a [`crate::features::cut_walls::FaceFinder`].
    pub(super) fn parsed_face_names(&self, body: BodyUid) -> Vec<Vec<FaceName>> {
        parsed_names(&self.body_face_names(body))
    }

    /// The names on a body at the marker of the cut's wall `face` where a
    /// sheet feature gave it another; none for any other face.
    pub(super) fn other_wall_names(&self, body: BodyUid, face: &FaceName) -> Vec<FaceName> {
        self.wall_names_by(&OwnNames::of(self.cut_walls_on(body)), body, face)
    }

    /// [`Self::other_wall_names`] as `own` tells the walls on `body`.
    pub(super) fn wall_names_by(
        &self,
        own: &OwnNames,
        body: BodyUid,
        face: &FaceName,
    ) -> Vec<FaceName> {
        if own.is_empty() {
            return Vec::new();
        }
        let mut found = own.found(&self.parsed_face_names(body), face);
        found.retain(|name| name != face);
        found
    }

    /// `attributes` (a body's) with what is kept on cuts' walls by the names
    /// the walls have at the marker, for a feature that takes the body's
    /// faces over by those (Discard History). A name that several faces
    /// carry stays.
    #[doc(hidden)]
    pub fn with_walls_as_named(
        &self,
        body: BodyUid,
        mut attributes: BodyAttributes,
    ) -> BodyAttributes {
        let own = OwnNames::of(self.cut_walls_on(body));
        if own.is_empty() {
            return attributes;
        }
        let names = self.parsed_face_names(body);
        attributes.rename_faces(&|face: &str| {
            let name = FaceName::from_str(face).ok()?;
            if names.iter().flatten().any(|n| n.matches(&name)) {
                return None;
            }
            match own.found(&names, &name).as_slice() {
                [one] => Some(one.to_string()),
                _ => None,
            }
        });
        attributes
    }
}

impl BodyAttributes {
    /// Keeps the appearances, their expressions and the filament materials
    /// of the walls `kept` ([`crate::features::cut_walls::FaceFinder::kept_name`]) by those names, where
    /// they are kept by the sheet's.
    pub(super) fn keep_walls_by(&mut self, own: &OwnNames, kept: &[String]) {
        if own.is_empty() {
            return;
        }
        let kept: BTreeSet<&str> = kept.iter().map(String::as_str).collect();
        self.rename_face_looks(&|face: &str| {
            let name = FaceName::from_str(face).ok()?;
            let wall = own.meant(&name);
            if wall == name {
                return None;
            }
            let wall = wall.to_string();
            kept.contains(wall.as_str()).then_some(wall)
        });
    }
}

/// Each face's names that are face names.
pub(super) fn parsed_names(faces: &[Vec<String>]) -> Vec<Vec<FaceName>> {
    faces
        .iter()
        .map(|names| {
            names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect()
        })
        .collect()
}
