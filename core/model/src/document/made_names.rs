// SPDX-License-Identifier: MIT
//! Discard History and Replace with a Link: the names that the faces of the
//! bodies made from a renamed body have afterwards (mitcad#7702).
//!
//! Both commands give the faces of a component's bodies new names. A body of
//! another component that a feature made from one of them has those names in
//! its own: a Derive's copy inside its faces' (`F7:inst1(F4:split)`), a
//! Combine's result as they are (`F4:split`), numbered where two of the
//! bodies brought a face of the same name (`F4:split#1`, as both halves of a
//! split have the cut face). A name alone does not tell which body it came
//! from, nor what number the face has once the names differ.
//!
//! So where something names such a face, the changed design is computed
//! before it is taken, and the faces of the body as it was are found on the
//! body as it is then: the features make it of the same geometry, so each
//! face is where it was, of the same surface and area. What a feature names
//! is looked up on the body as the feature finds it, what is kept beside the
//! timeline on the body at its end.
//!
//! What such a body keeps by its faces' names (their appearances, filament
//! materials, the print bed face, the relief of its appearances) follows the
//! same way (mitcad#7708). A pick names one face; a setting is on every face
//! its name finds, and those may have names of their own afterwards (the cut
//! faces of both halves of a split, `F4:split`, on a body joined with both):
//! each of them then has the setting.
//!
//! A feature that names such a face may make another body whose faces are
//! named (a fillet on a derived body's edge): its faces are known only once
//! the feature has the new name. The commands' edit is therefore made again
//! from the start with the names found, until no more are found. The document
//! keeps one undo step, and one recompute more in its cache.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::save_component::{Renames, renamed_topo};
use super::{DocState, Document, ModelError};
use crate::features::renamed::faces_found;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{FaceInfo, Kernel};
use crate::recompute::{Change, ChangeHead, Recomputed, Versioned};
use crate::topo::{FaceName, TopoName};

/// How far apart, in mm, the boxes of one face may be before and after: the
/// same operations made it of the same geometry.
const SAME_PLACE: f64 = 0.01;

/// The share of its area by which one face may differ before and after.
const SAME_AREA: f64 = 1e-6;

/// A body whose faces something names, and the feature that names them: it
/// finds the body as the features before it left it. None: what is kept
/// beside the timeline, which finds it as the last feature did.
type Read = (BodyUid, Option<FeatureUid>);

/// The faces of a body before and after.
#[derive(Debug, PartialEq)]
struct Faces {
    /// Those found again: by the names they had, with those they have now.
    now: HashMap<FaceName, FaceName>,
    /// The names of each face the body had, in the kernel's order.
    was: Vec<Vec<FaceName>>,
}

/// The new names of the faces of bodies made from renamed ones, and which of
/// them an edit asked for ([`Document::made_names`]).
#[derive(Debug, Default)]
#[doc(hidden)]
pub struct MadeNames {
    asked: RefCell<BTreeSet<Read>>,
    faces: BTreeMap<Read, Arc<Faces>>,
    /// The bodies whose print bed face can lie on the bed: all that its name
    /// finds is in one plane.
    beds: BTreeSet<BodyUid>,
}

impl MadeNames {
    /// The new text of a face's, an edge's or a vertex's name on `body`, a
    /// body that stays itself, for the feature `reader` (None: what is kept
    /// beside the timeline); Some(None) when it stays as it is. None: it is
    /// no face made from one that `renamed` holds (every face of the renamed
    /// bodies), or nothing is known of the body's.
    #[doc(hidden)]
    pub fn text(
        &self,
        text: &str,
        body: Option<&str>,
        reader: Option<FeatureUid>,
        renamed: &Renames,
    ) -> Option<Option<String>> {
        let body = body?.parse::<BodyUid>().ok()?;
        let name = text.parse::<TopoName>().ok()?;
        if !renamed.mentions(&name) {
            return None;
        }
        self.asked.borrow_mut().insert((body, reader));
        let faces = self.faces.get(&(body, reader))?;
        Some(renamed_topo(&name, &|face| new_name(faces, face)).map(|name| name.to_string()))
    }

    /// The new names of the faces that a setting of `body` is on, kept by
    /// the name `text`. None as [`Self::text`] gives it, and when none of
    /// them is on the body any more.
    fn setting(&self, text: &str, body: BodyUid, renamed: &Renames) -> Option<Vec<String>> {
        let name = text.parse::<TopoName>().ok()?;
        if !renamed.mentions(&name) {
            return None;
        }
        let TopoName::Face(face) = &name else {
            return None;
        };
        let read = (body, None);
        self.asked.borrow_mut().insert(read);
        let faces = self.faces.get(&read)?;
        if let Some(new) = new_name(faces, face) {
            return Some(vec![new.to_string()]);
        }
        let mut found = Vec::new();
        for (_, was) in faces_found(&faces.was, face) {
            if let Some(new) = faces.now.get(was).map(ToString::to_string)
                && !found.contains(&new)
            {
                found.push(new);
            }
        }
        (!found.is_empty()).then_some(found)
    }
}

impl DocState {
    /// The settings that the bodies that stay keep by their faces' names
    /// follow to the names that the faces have afterwards (mitcad#7708).
    /// `renamed`: every face of the renamed bodies; `new`: the feature that
    /// makes the new ones, whose settings name their faces already; `plain`:
    /// the new name of a face of a body where nothing is known of its faces.
    #[doc(hidden)]
    pub fn follow_made_settings(
        &mut self,
        made: &MadeNames,
        renamed: &Renames,
        new: Option<FeatureUid>,
        plain: &dyn Fn(&str, BodyUid) -> Option<String>,
    ) {
        let stay: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        for (body, attributes) in &mut self.body_attributes {
            if Some(body.feature) == new || !stay.contains(&body.feature) {
                continue;
            }
            attributes.follow_faces(
                &|face| {
                    let found = made.setting(face, *body, renamed);
                    found.or_else(|| plain(face, *body).map(|name| vec![name]))
                },
                made.beds.contains(body),
            );
        }
    }
}

/// The new name of `face`, when it has another. One without the number of a
/// piece names every piece of the face: they have a new name together only
/// where they are the pieces of one face still.
fn new_name(faces: &Faces, face: &FaceName) -> Option<FaceName> {
    if let Some(new) = faces.now.get(face) {
        return (new != face).then(|| new.clone());
    }
    let mut together: Option<FaceName> = None;
    for (_, new) in faces.now.iter().filter(|(old, _)| old.matches(face)) {
        together = Some(match together {
            None => new.clone(),
            Some(mut one) => {
                if (one.feature, &one.role, &one.key) != (new.feature, &new.role, &new.key) {
                    return None;
                }
                let alike = one.split.iter().zip(&new.split);
                let alike = alike.take_while(|(a, b)| a == b).count();
                one.split.truncate(alike);
                one
            }
        });
    }
    together.filter(|new| new != face)
}

/// `body` as the feature `reader` finds it, or at the end of the timeline.
fn body_for<S>(result: &Recomputed<S>, (body, reader): Read) -> Option<&Versioned<S>> {
    let results = &result.results;
    let end = match reader {
        Some(reader) => results.iter().position(|r| r.uid == reader)?,
        None => results.len(),
    };
    for output in results[..end]
        .iter()
        .rev()
        .filter_map(|r| r.output.as_ref())
    {
        // (Its head first: a kept result's shapes are packed.)
        let last = output.changes.heads().iter().rev().find(|head| match head {
            ChangeHead::Set(uid, _) | ChangeHead::Remove(uid) => *uid == body,
        });
        match last {
            None => {}
            Some(ChangeHead::Remove(_)) => return None,
            Some(ChangeHead::Set(..)) => {
                return output.changes.iter().rev().find_map(|change| match change {
                    Change::Set(uid, shape) if *uid == body => Some(shape),
                    _ => None,
                });
            }
        }
    }
    None
}

/// The faces of a shape with their boxes, where the kernel gives those.
struct Measured {
    faces: Vec<FaceInfo>,
    boxes: Option<Vec<[[f64; 3]; 2]>>,
}

impl Measured {
    fn of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Option<Self> {
        let faces = kernel.faces(shape).ok()?;
        let boxes = kernel.face_boxes(shape).ok();
        let boxes = boxes.filter(|boxes| boxes.len() == faces.len());
        Some(Self { faces, boxes })
    }

    fn names(&self, face: usize) -> Vec<FaceName> {
        let names = self.faces[face].names.iter();
        names.filter_map(|name| name.parse().ok()).collect()
    }

    /// Whether the face `i` here is the face `j` of `other`: of the same
    /// surface and area, at the same place.
    fn same(&self, i: usize, other: &Self, j: usize) -> bool {
        let (a, b) = (&self.faces[i], &other.faces[j]);
        let near = |a: f64, b: f64, within: f64| a == b || (a - b).abs() <= within;
        let size = a.area.abs().max(b.area.abs()).max(1.0);
        if a.surface != b.surface || !near(a.area, b.area, SAME_AREA * size) {
            return false;
        }
        let (Some(here), Some(there)) = (&self.boxes, &other.boxes) else {
            return true;
        };
        let mut corners = here[i].iter().flatten().zip(there[j].iter().flatten());
        corners.all(|(a, b)| near(*a, *b, SAME_PLACE))
    }

    /// For each face here the one of `other` that it is. The same operations
    /// list the faces in the same order, so the face at its own place in the
    /// list comes first; another only where it is the one face left that it
    /// can be.
    fn pairs(&self, other: &Self) -> Vec<(usize, usize)> {
        let told_apart = self.boxes.is_some() && other.boxes.is_some();
        let count = other.faces.len();
        let in_order = told_apart || self.faces.len() == count;
        let (at_place, left): (Vec<usize>, Vec<usize>) =
            (0..self.faces.len()).partition(|i| *i < count && in_order && self.same(*i, other, *i));
        let mut free = vec![true; count];
        for i in &at_place {
            free[*i] = false;
        }
        let mut pairs: Vec<(usize, usize)> = at_place.into_iter().map(|i| (i, i)).collect();
        for i in left {
            let mut found = (0..count).filter(|j| free[*j] && self.same(i, other, *j));
            if let (Some(one), None) = (found.next(), found.next()) {
                pairs.push((i, one));
            }
        }
        pairs
    }
}

/// The faces of a body as it was (`was`) by their names, with the names they
/// have on the body as it is (`now`). A face that is not found there is left
/// out.
fn faces_now(was: &Measured, now: &Measured) -> Faces {
    let mut found_now = HashMap::new();
    for (i, j) in was.pairs(now) {
        let (old, new) = (was.names(i), now.names(j));
        let fresh: Vec<&FaceName> = new.iter().filter(|name| !old.contains(name)).collect();
        for name in &old {
            // Its own name, where it still has it; else the one that the same
            // feature gives it in the same role, or another it did not have.
            let alike = |new: &&FaceName| new.feature == name.feature && new.role == name.role;
            let found = new
                .iter()
                .find(|new| *new == name)
                .or_else(|| fresh.iter().copied().find(alike))
                .or_else(|| fresh.first().copied())
                .or_else(|| new.first());
            if let Some(found) = found {
                found_now.insert(name.clone(), found.clone());
            }
        }
    }
    Faces {
        now: found_now,
        was: (0..was.faces.len()).map(|i| was.names(i)).collect(),
    }
}

impl<K: Kernel> Document<K> {
    /// The new names of the faces that `edit` asks for ([`MadeNames::text`]):
    /// it is made on copies of the state, with the names found so far, and
    /// only those are computed (within the document's cache). It has to do
    /// the same each time it is made. Nothing is computed when it asks for
    /// none.
    #[doc(hidden)]
    pub fn made_names(
        &mut self,
        edit: &mut dyn FnMut(&mut DocState, &MadeNames) -> Result<(), ModelError>,
    ) -> Result<MadeNames, ModelError> {
        let mut names = MadeNames::default();
        let mut next = self.state_to_edit();
        edit(&mut next, &names)?;
        // (A body whose feature goes is none that stays itself.)
        let asked = names.asked.get_mut();
        asked.retain(|(body, _)| next.position(body.feature).is_some());
        if asked.is_empty() {
            return Ok(names);
        }
        let beside = asked.iter().filter(|(_, reader)| reader.is_none());
        names.beds = beside
            .map(|(body, _)| *body)
            .filter(|body| {
                let bed = self.print_bed_face(*body);
                bed.is_some_and(|bed| bed.plane.is_ok())
            })
            .collect();
        // With the timeline marker at the end, for what is after it.
        let mut whole = self.state.clone();
        whole.marker = whole.features.len();
        let before = self.compute(&whole)?;
        // (Each time at least the bodies of one more feature are right.)
        for _ in 0..=next.features.len() {
            next.marker = next.features.len();
            let after = self.compute(&next)?;
            let faces = self.faces_after(names.asked.get_mut(), &before, &after);
            if faces == names.faces {
                break;
            }
            names.faces = faces;
            next = self.state_to_edit();
            edit(&mut next, &names)?;
        }
        Ok(names)
    }

    /// The faces of the bodies `asked` in the result `before`, with their
    /// names in the result `after`.
    fn faces_after(
        &self,
        asked: &BTreeSet<Read>,
        before: &Recomputed<K::Shape>,
        after: &Recomputed<K::Shape>,
    ) -> BTreeMap<Read, Arc<Faces>> {
        // Many read a body as one feature left it: its faces are read once.
        let mut known = HashMap::new();
        let mut found = BTreeMap::new();
        for read in asked {
            let (Some(was), Some(now)) = (body_for(before, *read), body_for(after, *read)) else {
                continue;
            };
            let faces = known.entry((was.version, now.version)).or_insert_with(|| {
                let was = Measured::of(&self.kernel, &was.value)?;
                let now = Measured::of(&self.kernel, &now.value)?;
                Some(Arc::new(faces_now(&was, &now)))
            });
            if let Some(faces) = faces {
                found.insert(*read, faces.clone());
            }
        }
        found
    }
}
