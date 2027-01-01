// SPDX-License-Identifier: MIT
//! The walls of a linked sheet metal body whose names only count, followed
//! by the feature that made them and their place (mitcad#7443, GitHub #2034).
//!
//! A rebuilt sheet names the wall of a hole by a number,
//! `F3:sheet_side0(F5:sheet_curve(4))`: curve 4 of those that F5 made in
//! the panel of F3. The number counts the curves of the whole outline
//! (`sheet/rederive.rs`), so with one hole less the next hole has it, and a
//! joint that followed the name went to that neighbour with no mark.
//!
//! Which names count, by the name alone ([`Numbering::of`]):
//!
//! - a curve of a feature that made no panel and no bend of the body: a cut,
//!   a hole, a perforation in another feature's panel;
//! - a curve numbered from 1000000 on ([`COUNTED`]): the outline of a body
//!   converted to sheet metal, and pieces made while a sheet is rebuilt;
//! - the curves of a joined copy (a mirror's, a pattern's) have a number
//!   made from the name of the curve they copy, which may be such a one
//!   ([`Numbered::Copied`]).
//!
//! The other numbers are places in a feature's own scheme (a flange's sides)
//! and tell the wall as a sketch curve's name does.
//!
//! A wall named by a number that counts is the face at its place on the new
//! body. One that is not there has moved, or is gone, and its number says
//! which only where no neighbour can have it ([`Following::number_tells`]):
//! its feature made no other wall of its kind, or each other one is where it
//! was. Else it is marked as gone.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use super::owner::maker;
use super::{Following, LinkedBody, LinkedFace, comparable, same_type};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::sheet::SheetCurveId;
use crate::sheet::pick::{PickedFace, parse_face};

/// The numbers that count also among a feature's own curves
/// (`sheet/folded/convert.rs`, `sheet/rederive.rs`). Those past them are a
/// joined copy's (`sheet/body_copy.rs`, a hash of the copied curve's name).
const COUNTED: Range<u32> = 1_000_000..5_000_000;

/// How far a wall's number tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Numbered {
    /// Made from another curve's name, which may be a number that counts.
    Copied,
    /// It only counts.
    Counted,
}

/// What the names of a linked body's faces say of their numbers.
#[derive(Debug, Default)]
pub(in crate::document) struct Numbering {
    /// The names that are such a number.
    names: HashMap<String, Numbered>,
    /// The features that made each face, by the face's number.
    makers: HashMap<u32, BTreeSet<FeatureUid>>,
}

impl Numbering {
    /// That of a body with these faces.
    pub(super) fn of(faces: &[LinkedFace]) -> Self {
        Self::of_names(
            faces
                .iter()
                .map(|face| (face.number, face.names.as_slice())),
        )
    }

    /// That of a body whose faces have these numbers and names.
    pub(in crate::document) fn of_names<'a>(
        faces: impl Iterator<Item = (u32, &'a [String])> + Clone,
    ) -> Self {
        let mut numbering = Self::default();
        // The features with a panel or a bend of their own.
        let builders: BTreeSet<FeatureUid> = faces
            .clone()
            .flat_map(|(_, names)| names)
            .filter_map(|name| parse_face(name))
            .map(|face| face.domain().feature())
            .collect();
        for (number, names) in faces {
            for name in names {
                if let Some(maker) = maker(name) {
                    let makers = numbering.makers.entry(number).or_default();
                    makers.insert(maker);
                }
                let Some(PickedFace::Wall(_, SheetCurveId::Generated { feature, slot })) =
                    parse_face(name)
                else {
                    continue;
                };
                let kind = if !builders.contains(&feature) || COUNTED.contains(&slot) {
                    Numbered::Counted
                } else if slot >= COUNTED.end {
                    Numbered::Copied
                } else {
                    continue;
                };
                numbering.names.insert(name.clone(), kind);
            }
        }
        numbering
    }

    /// Whether the name is a number that may be another wall's.
    pub(in crate::document) fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    /// How far the number of a face tells it; None for one that has another
    /// name, or none.
    pub(super) fn kind(&self, face: &LinkedFace) -> Option<Numbered> {
        let kinds: Option<Vec<Numbered>> = face
            .names
            .iter()
            .map(|name| self.names.get(name).copied())
            .collect();
        kinds?.into_iter().max()
    }

    /// Whether any of `makers` made face `number`.
    fn made(&self, number: u32, makers: &BTreeSet<FeatureUid>) -> bool {
        self.makers
            .get(&number)
            .is_some_and(|own| !own.is_disjoint(makers))
    }
}

impl<K: Kernel> Following<'_, K> {
    /// Whether two faces are on one surface with points of either on the
    /// other.
    fn same_place(
        &self,
        (old, was): (&LinkedBody<K::Shape>, &LinkedFace),
        (new, now): (&LinkedBody<K::Shape>, &LinkedFace),
    ) -> bool {
        comparable(&was.surface, &now.surface)
            && self
                .overlap(
                    (
                        &old.shape,
                        &self.face_name(old.uid.feature, was.number),
                        &was.points,
                    ),
                    (
                        &new.shape,
                        &self.face_name(new.uid.feature, now.number),
                        &now.points,
                    ),
                )
                .is_some_and(|on| on > 0)
    }

    /// Whether `now`, elsewhere than `face` of `old` was, may be it as far
    /// as numbers go (true where neither is named by one that may be
    /// another's). Both must be of one maker and one type of surface, and of
    /// the walls of that maker and type
    ///
    /// - by a number that counts, each other one of the old body is still at
    ///   its place, and the new body has no other new one: no neighbour of
    ///   `face` can be `now`;
    /// - by a copy's number, there are as many as before, and `now` is not
    ///   where another one was.
    pub(super) fn number_tells(
        &self,
        old: &LinkedBody<K::Shape>,
        face: &LinkedFace,
        new: &LinkedBody<K::Shape>,
        now: &LinkedFace,
    ) -> bool {
        let Some(kind) = old.numbering.kind(face).max(new.numbering.kind(now)) else {
            return true;
        };
        let Some(makers) = old.numbering.makers.get(&face.number) else {
            return false;
        };
        let walls = |body: &LinkedBody<K::Shape>, but: u32| -> Vec<usize> {
            (0..body.faces.len())
                .filter(|i| {
                    let other = &body.faces[*i];
                    other.number != but
                        && same_type(&face.surface, &other.surface)
                        && body.numbering.made(other.number, makers)
                })
                .collect()
        };
        if !same_type(&face.surface, &now.surface) || !new.numbering.made(now.number, makers) {
            return false;
        }
        let (before, after) = (walls(old, face.number), walls(new, now.number));
        let stayed =
            |i: usize, k: usize| self.same_place((old, &old.faces[i]), (new, &new.faces[k]));
        match kind {
            Numbered::Counted => {
                before.iter().all(|i| after.iter().any(|k| stayed(*i, *k)))
                    && after.iter().all(|k| before.iter().any(|i| stayed(*i, *k)))
            }
            Numbered::Copied => {
                before.len() == after.len()
                    && !before
                        .iter()
                        .any(|i| self.same_place((old, &old.faces[*i]), (new, now)))
            }
        }
    }

    /// Whether face `number` of `feature`, a sheet's wall named by a number
    /// that its own body no longer has, may be there elsewhere: a wall of its
    /// maker is where none of the old body was.
    pub(super) fn may_have_moved(&self, feature: FeatureUid, number: u32) -> bool {
        let Some(changed) = self.changed.get(&feature) else {
            return false;
        };
        let found = changed.old.iter().find_map(|body| {
            let face = body.faces.iter().find(|f| f.number == number)?;
            Some((body, face))
        });
        let Some((old, face)) = found else {
            return false;
        };
        let (Some(_), Some(makers), Some(new)) = (
            old.numbering.kind(face),
            old.numbering.makers.get(&number),
            changed.new.iter().find(|new| new.uid == old.uid),
        ) else {
            return false;
        };
        new.faces.iter().any(|now| {
            same_type(&face.surface, &now.surface)
                && new.numbering.made(now.number, makers)
                && !old
                    .faces
                    .iter()
                    .any(|other| self.same_place((old, other), (new, now)))
        })
    }

    /// Whether face `k` of `new`, named by a number, is where another face
    /// of `old` than `number` was: that one, never a proposal for `number`.
    pub(super) fn is_neighbour(
        &self,
        old: &LinkedBody<K::Shape>,
        number: u32,
        new: &LinkedBody<K::Shape>,
        k: u32,
    ) -> bool {
        let numbered = |f: &&LinkedFace| f.number == k && new.numbering.kind(f).is_some();
        new.faces.iter().find(numbered).is_some_and(|now| {
            old.faces
                .iter()
                .any(|other| other.number != number && self.same_place((old, other), (new, now)))
        })
    }
}
