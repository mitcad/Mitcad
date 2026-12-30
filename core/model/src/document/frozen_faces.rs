// SPDX-License-Identifier: MIT
//! What bodies keep by the names of their faces when Save Component as
//! Design, or a design edited in place, freezes bodies made outside the
//! component (mitcad#7676, `save_component.rs`): a frozen copy's faces are
//! named anew, and the component's features follow the copy's names.
//!
//! - The copy keeps the appearances and filament materials of its faces, by
//!   its names of them ([`copied_faces`]). A shown copy is the component's
//!   own body, which its features go on changing: what a face they make or
//!   divide has stays with that face. So does its print appearance keep its
//!   faces (mitcad#7681, [`Document::copied_print_appearance`]). A cut's wall
//!   in a sheet built again is found by either of its names (mitcad#7884).
//! - The attributes of the component's own bodies follow the names as its
//!   features do ([`Document::follow_frozen_faces`]): the appearances and
//!   filament materials of their faces, the print bed face and the faces of
//!   the print appearance. A cut's wall is found by either of its names there
//!   too ([`FrozenWalls`], mitcad#7885).
//! - Faces that show the appearance of a feature outside (mitcad#5754) keep
//!   it as their own, as Discard History keeps it
//!   ([`Document::with_looks_from_outside`]).
//!
//! A face that a feature outside made and no copy has is not in the new
//! design: what it had goes, as its name could be another face's there.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::str::FromStr;

use super::save_component::{Renames, new_face};
use super::{BodyAttributes, DocState, Document};
use crate::copied_faces::copied;
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::ChangeHead;
use crate::topo::{FaceName, RoleKey};

/// The new names of frozen faces that the component's features took.
#[derive(Default)]
pub(super) struct TakenRenames {
    /// In timeline order, each with the place of the feature that took it
    /// among the component's; None for the bodies the component was made
    /// with, which every feature has.
    renames: Vec<(Option<usize>, Renames)>,
    /// The shown copies, the component's own bodies now, by the body each
    /// is a copy of.
    shown: BTreeMap<BodyUid, BodyUid>,
}

impl TakenRenames {
    pub(super) fn take(&mut self, by: Option<usize>, renames: &Renames) {
        if !renames.is_empty() {
            self.renames.push((by, renames.clone()));
        }
    }

    /// The copies `renames` names are shown.
    pub(super) fn show(&mut self, renames: &Renames) {
        for (body, copy) in &renames.bodies {
            if let (Ok(body), Ok(copy)) = (body.parse(), copy.parse()) {
                self.shown.insert(body, copy);
            }
        }
    }
}

/// The names on a frozen copy of the faces that a body's attributes name
/// `face`. `finder` finds them among the names the copy's faces had, with
/// the sheets' records of cuts' walls, `renames` are those of this copy and
/// `number` its name of a face by its place. A face that a feature makes of
/// a shown copy later keeps its name, a piece of a copied face as a piece of
/// the copy's; a hidden copy has no such faces.
pub(super) fn copied_faces(
    finder: &FaceFinder<'_, '_>,
    renames: &Renames,
    hidden: bool,
    face: &str,
    number: &dyn Fn(u32) -> Option<String>,
) -> Vec<String> {
    let Ok(name) = FaceName::from_str(face) else {
        return Vec::new();
    };
    let there = finder.faces().iter().flatten().any(|n| n.matches(&name));
    if !there
        && let Some(piece) = renames
            .whole(&name)
            .or_else(|| piece_of_wall(finder, renames, &name))
    {
        return if hidden {
            Vec::new()
        } else {
            vec![piece.to_string()]
        };
    }
    let found = finder.found(&name);
    if found.is_empty() && !hidden {
        return vec![name.to_string()];
    }
    found
        .into_iter()
        .filter_map(|(i, _)| number(u32::try_from(i).ok()?))
        .collect()
}

/// The copy's name of the piece `piece` of a cut's wall that is whole on the
/// copy, where a sheet feature gave the wall another name; None for any other
/// face.
fn piece_of_wall(
    finder: &FaceFinder<'_, '_>,
    renames: &Renames,
    piece: &FaceName,
) -> Option<FaceName> {
    if piece.split.is_empty() || !finder.named(piece).is_empty() {
        return None;
    }
    (0..piece.split.len()).rev().find_map(|had| {
        let mut whole = piece.clone();
        whole.split.truncate(had);
        let walls = finder.named(&whole);
        let [(_, wall)] = walls.as_slice() else {
            return None;
        };
        if !wall.split.is_empty() {
            return None;
        }
        let mut other = (*wall).clone();
        other.split.extend(&piece.split[had..]);
        renames.whole(&other)
    })
}

/// A frozen body's faces, with the cuts' own names of its walls.
struct FrozenSheet<'r> {
    body: BodyUid,
    /// The copy's names of the faces by the names they had.
    names: &'r HashMap<String, FaceName>,
    /// Reads the names on the body.
    own: OwnNames,
    /// The copy's names of the faces by the cuts' own names, in text order.
    faces: Vec<(FaceName, &'r FaceName)>,
    /// Whether a sheet feature gave any of them another name: other bodies
    /// may have faces of the same names then, as a sheet and its copy do.
    built_again: bool,
}

impl<'r> FrozenSheet<'r> {
    fn new(body: BodyUid, names: &'r HashMap<String, FaceName>, own: OwnNames) -> Self {
        let mut built_again = false;
        let mut faces: Vec<(FaceName, &FaceName)> = names
            .iter()
            .filter_map(|(had, new)| {
                let had = FaceName::from_str(had).ok()?;
                let by_cut = own.own(&had);
                built_again |= by_cut != had;
                Some((by_cut, new))
            })
            .collect();
        faces.sort_by_cached_key(|(own, new)| (own.to_string(), new.to_string()));
        faces.dedup();
        Self {
            body,
            names,
            own,
            faces,
            built_again,
        }
    }

    /// The copy's names of the face `name`, the walls of a cut by either of
    /// their names, or of the face that `name` is a copy of; empty where
    /// neither is on the body. None where the body has the face by the very
    /// name and no sheet feature renamed any. `reference`: `name` is of this
    /// body or one made from it ([`OwnNames::meant`]).
    fn find(&self, name: &FaceName, reference: bool) -> Option<Vec<FaceName>> {
        if let Some(new) = new_face(self.names, name) {
            return self.built_again.then(|| vec![new]);
        }
        let wall = if reference {
            self.own.meant(name)
        } else {
            self.own.own(name)
        };
        let walls = self.walls(&wall);
        if !walls.is_empty() {
            return Some(walls);
        }
        let Some(inner) = copied(name) else {
            return Some(Vec::new());
        };
        // (Of the bodies this one was made from, the face on this very one.)
        let inner = match self.find(inner, reference) {
            None if reference => new_face(self.names, inner).into_iter().collect(),
            found => found?,
        };
        let copies = inner.into_iter().map(|new| FaceName {
            key: Some(RoleKey::Face(Box::new(new))),
            ..name.clone()
        });
        Some(copies.collect())
    }

    /// The copy's names of the wall that the cut names `wall`: of all its
    /// pieces, or of a piece that a later feature made of the one there.
    fn walls(&self, wall: &FaceName) -> Vec<FaceName> {
        let mut found: Vec<FaceName> = Vec::new();
        for (own, new) in &self.faces {
            if own.matches(wall) && !found.contains(new) {
                found.push((*new).clone());
            }
        }
        if !found.is_empty() {
            return found;
        }
        let piece = (0..wall.split.len()).rev().find_map(|had| {
            let mut whole = wall.clone();
            whole.split.truncate(had);
            let mut there = self.faces.iter().filter(|(own, _)| *own == whole);
            // (Of a wall across a bend the name does not tell which.)
            let ((_, new), None) = (there.next()?, there.next()) else {
                return None;
            };
            let mut piece = (*new).clone();
            piece.split.extend(&wall.split[had..]);
            Some(piece)
        });
        piece.into_iter().collect()
    }
}

/// The names that faces of the component's own bodies have in the new design,
/// where a sheet feature gave a cut's wall on a frozen body another name than
/// the cut's, by which the attributes keep it (mitcad#7885). A sheet and its
/// copy have walls of the same names, so the frozen body that a body was made
/// from is asked first.
struct FrozenWalls<'r> {
    /// The renames a body follows, in the order it does, each with the bodies
    /// it froze; no bodies in a design without cuts in sheets.
    took: Vec<(&'r Renames, &'r [FrozenSheet<'r>])>,
}

impl FrozenWalls<'_> {
    /// The new names of the face `name` of a body, `chain` that body and those
    /// it was made from; empty where no frozen body has it.
    fn names(&self, chain: &[BodyUid], name: &FaceName) -> Vec<FaceName> {
        // Two copies of a body seen in two places have a face each.
        let mut found: Vec<FaceName> = Vec::new();
        let mut add = |new: FaceName| {
            if !found.contains(&new) {
                found.push(new);
            }
        };
        let mut any = false;
        for (renames, sheets) in &self.took {
            let from = chain
                .iter()
                .filter_map(|body| sheets.iter().find(|sheet| sheet.body == *body))
                .map(|sheet| sheet.find(name, true))
                .find(|found| found.as_ref().is_none_or(|walls| !walls.is_empty()));
            let new = match from.flatten() {
                Some(walls) => walls,
                None => renames.whole(name).into_iter().collect(),
            };
            any |= !new.is_empty();
            new.into_iter().for_each(&mut add);
        }
        // Else on a body that a feature joined to it.
        if !any {
            for sheet in self.took.iter().flat_map(|(_, sheets)| *sheets) {
                sheet
                    .find(name, false)
                    .into_iter()
                    .flatten()
                    .for_each(&mut add);
            }
        }
        found
    }
}

impl<K: Kernel> Document<K> {
    /// `attributes` (a body's) with the faces at the marker that show the
    /// appearance of a feature that is not one of `inside` painted so
    /// themselves: the feature stays behind.
    pub(super) fn with_looks_from_outside(
        &self,
        body: BodyUid,
        mut attributes: BodyAttributes,
        inside: &BTreeSet<FeatureUid>,
    ) -> BodyAttributes {
        if !self.links_may_paint(body) {
            return attributes;
        }
        for look in self.face_appearances(body) {
            if look.feature.is_none_or(|f| inside.contains(&f)) {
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

    /// The attributes of the component's own bodies in `state` follow the
    /// names of the frozen faces, as its features do. `uids` are its
    /// features up to the marker, whose places `taken` names, `inside` all
    /// of them.
    pub(super) fn follow_frozen_faces(
        &self,
        state: &mut DocState,
        taken: &TakenRenames,
        uids: &[FeatureUid],
        inside: &BTreeSet<FeatureUid>,
    ) {
        if taken.renames.is_empty() {
            return;
        }
        let places: BTreeMap<FeatureUid, usize> =
            uids.iter().enumerate().map(|(i, uid)| (*uid, i)).collect();
        // The places of the features that set each body.
        let mut set_by: BTreeMap<BodyUid, BTreeSet<usize>> = BTreeMap::new();
        for result in &self.result.results {
            let (Some(place), Some(output)) = (places.get(&result.uid), &result.output) else {
                continue;
            };
            for head in output.changes.heads() {
                if let ChangeHead::Set(body, _) = head {
                    set_by.entry(*body).or_default().insert(*place);
                }
            }
        }
        let bodies: BTreeSet<BodyUid> = set_by
            .keys()
            .chain(state.body_attributes.keys())
            .filter(|body| inside.contains(&body.feature))
            .chain(taken.shown.keys())
            .copied()
            .collect();
        // The walls of cuts, as the frozen bodies were read (`freeze_bodies`):
        // as the sheets at the marker tell them, for a body whose sheet was
        // used up as all sheets there were do.
        let told_now = OwnNames::of(self.cut_walls());
        let told_ever = OwnNames::of_history(&self.result);
        let told_on = |body: BodyUid| {
            if self.result.sheets.contains_key(&body) {
                told_now.on(body)
            } else {
                told_ever.on(body)
            }
        };
        let sheets: Vec<Vec<FrozenSheet<'_>>> = taken
            .renames
            .iter()
            .map(|(_, renames)| {
                let bodies = renames.bodies_faces().iter();
                let mut sheets: Vec<FrozenSheet<'_>> = bodies
                    .filter(|_| !told_ever.is_empty())
                    .filter_map(|(body, names)| {
                        let body: BodyUid = body.parse().ok()?;
                        Some(FrozenSheet::new(body, names, told_on(body)))
                    })
                    .collect();
                sheets.sort_by_key(|sheet| sheet.body);
                sheets
            })
            .collect();
        for body in bodies {
            // A shown copy has its attributes from `freeze_bodies`.
            let copy = taken.shown.get(&body).copied();
            let now = copy.unwrap_or(body);
            let mut attributes = state.body_attributes.get(&now).cloned().unwrap_or_default();
            if copy.is_none() {
                attributes = self.with_looks_from_outside(body, attributes, inside);
            }
            if !attributes.names_faces() {
                continue;
            }
            // The names the features up to the last one that set the body
            // took, first those of the features that set it or a body it
            // was made from.
            let last = set_by
                .get(&body)
                .and_then(|places| places.last().copied())
                .max(places.get(&body.feature).copied());
            let chain = self.made_chain(body);
            let near: BTreeSet<usize> = chain
                .iter()
                .filter_map(|b| set_by.get(b))
                .flatten()
                .copied()
                .collect();
            let mut renames: Vec<_> = taken
                .renames
                .iter()
                .zip(&sheets)
                .filter(|((by, _), _)| *by <= last)
                .collect();
            renames.sort_by_key(|((by, _), _)| by.is_some_and(|place| !near.contains(&place)));
            let mut all = Renames::default();
            for ((_, one), _) in &renames {
                all.merge(one);
            }
            let frozen = FrozenWalls {
                took: renames
                    .into_iter()
                    .map(|((_, one), sheets)| (one, sheets.as_slice()))
                    .collect(),
            };
            // The names on the body now, for a wall that the cut's name does
            // not tell from others.
            let walls = told_on(body);
            let there = OnceCell::new();
            let from = chain
                .iter()
                .map(ToString::to_string)
                .find(|made_from| all.bodies.contains_key(made_from));
            attributes.name_faces(&|face| {
                let Ok(name) = FaceName::from_str(face) else {
                    return vec![face.to_owned()];
                };
                let mut found = frozen.names(&chain, &name);
                if found.is_empty() && !walls.is_empty() {
                    let there = there.get_or_init(|| self.parsed_face_names(body));
                    let others = walls.found(there, &name).into_iter();
                    found = others
                        .filter(|other| *other != name)
                        .filter_map(|other| all.face_beside(&other, from.as_deref()))
                        .collect();
                }
                if found.is_empty() {
                    found.push(all.face(&name).unwrap_or(name));
                }
                found
                    .iter()
                    .filter(|f| {
                        inside.contains(&f.feature) || self.state.entry(f.feature).is_none()
                    })
                    .map(ToString::to_string)
                    .collect()
            });
            if attributes.is_default() {
                state.body_attributes.remove(&now);
            } else {
                state.body_attributes.insert(now, attributes);
            }
        }
    }
}
