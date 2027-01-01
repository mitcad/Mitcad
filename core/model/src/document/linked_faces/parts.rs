// SPDX-License-Identifier: MIT
//! The faces of a component inserted with options, followed when its
//! version, its row or its values change (mitcad#7934).
//!
//! Such a component is a derived part (`features/derived_part.rs`), whose
//! faces are named after those of its design, `F7:part(F2:side(c1))`, not by
//! numbers. So a name mostly tells its face by itself. It does not
//!
//! - in another version of the design, where the name may be another face's
//!   (`F1:import(4)`, the fifth face of a body read from a file there);
//! - in other options of a sheet metal design, whose walls may be named by a
//!   number that only counts (`counted.rs`): with a hole left out, the next
//!   one has its name.
//!
//! The part is compared as it was evaluated before and after the edit
//! ([`Document::follow_part_faces`], after the recompute), and only when
//! something names a face of it. Its faces go as those of a linked base
//! feature do (`linked_faces.rs`): by their names in the design, then by
//! their place, else they are gone. Each name has a number here, one for both
//! states, so that a face that keeps its number keeps its name.
//!
//! In other options of the same version a name that is there and does not
//! count is the face, wherever it is and whatever its surface is now. A name
//! that is not there, and whose face is not there under another, stays as it
//! is: what uses it fails with its error and holds again with options that
//! have the face. The edit says so in words ([`Loss::Options`]). In another
//! version it is marked as in a linked design.
//!
//! A part that does not build has no faces to compare. The edit that leaves it
//! so keeps what it was (`built.rs`), and the one that has it built again
//! compares with that (mitcad#7978). Where nothing tells what its faces were, a
//! name that may be another face's now is marked ([`Loss::Untold`]).
//!
//! A name that several bodies of the part have (a component its design places
//! twice) tells none of them apart, and stays while the part has it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use super::super::component_options::part_def;
use super::built::BuiltPart;
use super::moved::number_of;
use super::owner::Loss;
use super::{
    Changed, Fate, Followed, Following, LinkedBody, LinkedFace, Numbering, import_face,
    listed_faces, recognise_sheets, telling,
};
use crate::def_json::read_references;
use crate::document::follow_paths::Follow;
use crate::document::save_component::{change_picks, edit_def};
use crate::document::{DocState, Document, ModelError};
use crate::exchange::BodyKind;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::part_options::part_values;
use crate::recompute::{Change, Recomputed};
use crate::topo::{FaceName, RoleKey};

/// The role of a derived part's faces that are named after its design's.
pub(super) const PART_ROLE: &str = "part";

/// Where the faces of a part are in the face order of their bodies' shapes,
/// by the body and the face's number.
pub(super) type Places = HashMap<(BodyUid, u32), usize>;

/// The names of a part's faces before and after an edit, each with a number.
pub(super) struct PartFaces {
    /// The same version of its design, in other options.
    same_design: bool,
    /// Nothing tells what its faces were before the edit (mitcad#7978).
    unknown: bool,
    /// The names by their numbers.
    names: Vec<FaceName>,
    numbers: HashMap<String, u32>,
    /// Every name of the faces before the edit, with its face's number.
    before: HashMap<String, u32>,
    /// Every name of the faces after it.
    after: BTreeSet<String>,
    /// Those of the names after it that are only numbers in the design, which
    /// another face may have had in another version.
    doubtful: BTreeSet<String>,
    /// The names that several faces of one state have.
    shared: BTreeSet<u32>,
}

/// A face that a reference names: its number, and whether the reference is a
/// piece of it, which a later feature cut.
type Named = (u32, bool);

/// A component with options that an edit makes otherwise, or that builds again,
/// its part, and whether it is the same version of its design.
type EditedPart = (ComponentUid, FeatureUid, bool);

impl PartFaces {
    fn new(same_design: bool) -> Self {
        Self {
            same_design,
            unknown: false,
            names: Vec::new(),
            numbers: HashMap::new(),
            before: HashMap::new(),
            after: BTreeSet::new(),
            doubtful: BTreeSet::new(),
            shared: BTreeSet::new(),
        }
    }

    /// Those of a part whose faces before the edit nothing tells.
    fn unknown() -> Self {
        Self {
            unknown: true,
            ..Self::new(false)
        }
    }

    /// The number of a name, a new one for a new name.
    fn number(&mut self, name: &FaceName) -> u32 {
        let text = name.to_string();
        if let Some(number) = self.numbers.get(&text) {
            return *number;
        }
        let number = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        self.names.push(name.clone());
        self.numbers.insert(text, number);
        number
    }

    /// The face before the edit that a reference names; None for one that is
    /// named after none of the design's faces (a cut end), or that the part
    /// did not have.
    pub(super) fn named(&self, face: &FaceName) -> Option<Named> {
        if face.role != PART_ROLE {
            return None;
        }
        if let Some(number) = self.before.get(&face.to_string()) {
            return Some((*number, false));
        }
        if face.split.is_empty() {
            return None;
        }
        let number = self.before.get(&whole(face).to_string())?;
        Some((*number, true))
    }

    /// Whether a reference that names no face the part is known to have had
    /// before the edit ([`PartFaces::named`]) may name another face now than
    /// the one it was given: in another version of the design, by a name that
    /// is only a number there. Where nothing is known of the faces before, a
    /// name that is not there is not found either.
    pub(super) fn untold(&self, face: &FaceName) -> bool {
        if self.same_design || face.role != PART_ROLE {
            return false;
        }
        let name = whole(face).to_string();
        if self.after.contains(&name) {
            self.doubtful.contains(&name)
        } else {
            self.unknown && !self.after.contains(&face.to_string())
        }
    }
}

/// A face's name without the pieces a later feature cut it in.
fn whole(face: &FaceName) -> FaceName {
    let mut whole = face.clone();
    whole.split.clear();
    whole
}

/// A part's bodies, and the body of its design that each is, by number.
pub(super) type Made<S> = (Vec<(BodyUid, S)>, Vec<String>);

/// A part as its own feature made it in `result`; None when it failed.
fn made<S: Clone>(result: &Recomputed<S>, part: FeatureUid) -> Option<Made<S>> {
    let result = result.result(part).filter(|r| r.status.is_ok())?;
    let output = result.output.as_ref()?;
    let bodies = output
        .changes
        .iter()
        .filter_map(|change| match change {
            Change::Set(uid, shape) => Some((*uid, shape.value.clone())),
            Change::Remove(_) => None,
        })
        .collect();
    Some((bodies, output.extras.source_bodies.clone()))
}

/// The bodies of one state of a part with their faces numbered in `faces`,
/// and where each face is in its shape; None for a part with a mesh body.
fn read<K: Kernel>(
    kernel: &K,
    (bodies, sources): Made<K::Shape>,
    faces: &mut PartFaces,
    after: bool,
) -> Option<(Vec<LinkedBody<K::Shape>>, Places)> {
    let mut read = Vec::with_capacity(bodies.len());
    let mut places = Places::new();
    let mut seen = BTreeSet::new();
    for (uid, shape) in bodies {
        if kernel.body_kind(&shape).ok() == Some(BodyKind::Mesh) {
            return None;
        }
        let mut listed: Vec<LinkedFace> = Vec::new();
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        // Its names here by those in the design.
        let mut here: Vec<(String, String)> = Vec::new();
        for (place, (texts, surface, points)) in
            listed_faces(kernel, &shape).into_iter().enumerate()
        {
            let names: Vec<FaceName> = texts.iter().filter_map(|n| n.parse().ok()).collect();
            let Some(first) = names.first() else {
                continue;
            };
            let number = faces.number(first);
            if !seen.insert(number) {
                faces.shared.insert(number);
            }
            for name in &names {
                if after {
                    faces.after.insert(name.to_string());
                } else {
                    faces.before.entry(name.to_string()).or_insert(number);
                }
            }
            places.insert((uid, number), place);
            // Its names in the design, as a linked body records them.
            let designs: Vec<(String, String)> = names
                .iter()
                .filter(|name| name.role == PART_ROLE && name.split.is_empty())
                .filter_map(|name| match &name.key {
                    Some(RoleKey::Face(inner)) => Some((inner.to_string(), name.to_string())),
                    _ => None,
                })
                .collect();
            let named: Vec<String> = designs
                .iter()
                .map(|(inner, _)| inner.clone())
                .filter(|name| telling(name))
                .collect();
            here.extend(designs);
            for name in &named {
                by_name.entry(name.clone()).or_default().push(number);
            }
            listed.push(LinkedFace {
                number,
                surface,
                points,
                names: named,
            });
        }
        let numbering = Numbering::of(&listed);
        if after {
            let numbers = here
                .into_iter()
                .filter(|(inner, _)| !telling(inner) || numbering.has(inner))
                .map(|(_, name)| name);
            faces.doubtful.extend(numbers);
        }
        read.push(LinkedBody {
            uid,
            shape,
            numbering,
            faces: listed,
            first: 0,
            source: sources
                .get(uid.index as usize)
                .filter(|body| !body.is_empty())
                .cloned(),
            by_name,
        });
    }
    Some((read, places))
}

/// Those of `parts` that anything of the state names a face of.
fn named_parts(state: &DocState, parts: &[FeatureUid]) -> Result<BTreeSet<FeatureUid>, ModelError> {
    let starts: Vec<(FeatureUid, String)> = parts
        .iter()
        .map(|part| (*part, format!("{part}:{PART_ROLE}(")))
        .collect();
    let named = RefCell::new(BTreeSet::new());
    let read = |value: &mut Value| {
        read_references(value, &mut |text| {
            for (part, start) in &starts {
                if text.contains(start.as_str()) {
                    named.borrow_mut().insert(*part);
                }
            }
        });
        false
    };
    for entry in &state.features {
        if !matches!(entry.def, FeatureDef::Base(_)) {
            edit_def(&entry.def, &mut |value| read(value))?;
        }
    }
    // The stores beside the timeline, on a copy, which the walk asks for;
    // none changes.
    let mut stores = state.clone();
    for annotation in &mut stores.annotations {
        change_picks(annotation, &read)?;
    }
    stores.follow(&Follow::Renamed(&read));
    Ok(named.into_inner())
}

impl<K: Kernel> Document<K> {
    /// The references of `after` (an edit's state, evaluated as `result`) to
    /// the faces of the components inserted with options whose version, row
    /// or values the edit changed, renamed to the faces they are now (see the
    /// module documentation), with a line for each feature that uses a face
    /// that is gone, whose joints leave what they placed where it is. When it
    /// says `renamed`, `after` is to be evaluated again. A component that does
    /// not build now is kept in `after` as it was, and one that builds again
    /// is followed from there (`built.rs`).
    pub(in crate::document) fn follow_part_faces(
        &self,
        after: &mut DocState,
        result: &Recomputed<K::Shape>,
    ) -> Result<Followed, ModelError> {
        let followed = self.follow_edited_parts(after, result)?;
        self.settle_built_parts(after);
        Ok(followed)
    }

    /// [`Document::follow_part_faces`] but for the designs that only the
    /// parts kept as they were built use.
    fn follow_edited_parts(
        &self,
        after: &mut DocState,
        result: &Recomputed<K::Shape>,
    ) -> Result<Followed, ModelError> {
        let edited = self.parts_to_follow(after)?;
        if edited.is_empty() {
            return Ok(Followed::default());
        }
        let kernel = self.kernel();
        let mut changed = BTreeMap::new();
        let mut parts = BTreeMap::new();
        for (component, part, same_design) in edited {
            let was = made(&self.result, part);
            let Some(new) = made(result, part) else {
                // Nothing to compare: its picks keep their names, and what
                // these are names of is kept (mitcad#7978).
                let numbers = was.map(|(_, sources)| sources).unwrap_or_default();
                self.keep_built(after, part, numbers);
                continue;
            };
            let kept = after.built_parts.remove(&part);
            let now = BuiltPart::of(after, part, Vec::new());
            // Built again as it was: each name is the face it was.
            if let (Some(kept), Some(now)) = (&kept, &now)
                && kept.is_as(now)
            {
                continue;
            }
            let same_design = match (&kept, &now) {
                (Some(kept), Some(now)) => kept.source == now.source,
                _ => same_design,
            };
            // What the names are of: the part as it last built, else as it
            // was before the edit, evaluated for this where it was rolled
            // back then.
            let again = |built: &BuiltPart| built.made(kernel, &self.state, (component, part));
            let old = match &kept {
                Some(kept) => again(kept),
                None => was.or_else(|| again(&BuiltPart::of(&self.state, part, Vec::new())?)),
            };
            let mut faces = match old {
                Some(_) => PartFaces::new(same_design),
                None => PartFaces::unknown(),
            };
            let (Some((mut old, old_places)), Some((mut new, new_places))) = (
                read(kernel, old.unwrap_or_default(), &mut faces, false),
                read(kernel, new, &mut faces, true),
            ) else {
                continue;
            };
            recognise_sheets(kernel, &mut old, &mut new, Some([&old_places, &new_places]));
            changed.insert(
                part,
                Changed {
                    component,
                    old,
                    new,
                },
            );
            parts.insert(part, faces);
        }
        if changed.is_empty() {
            return Ok(Followed::default());
        }
        let mut following = Following::new(kernel, changed);
        following.take_parts(parts);
        let mut followed = Self::follow_changed(&following, after)?;
        followed.renamed |= self.hold_left(after, &followed.left);
        Ok(followed)
    }

    /// [`Document::follow_part_faces`] for a design that opens: nothing is
    /// evaluated before its links are read, so what its components were is
    /// evaluated first when their faces are to be followed (mitcad#7945).
    pub(in crate::document) fn follow_opened_part_faces(
        &mut self,
        after: &mut DocState,
        result: &Recomputed<K::Shape>,
    ) -> Result<Followed, ModelError> {
        if !self.parts_to_follow(after)?.is_empty() {
            self.evaluate_as_read()?;
        }
        self.follow_part_faces(after, result)
    }

    /// The components with options that `after` makes otherwise and a face of
    /// which anything names, and those kept as they last built.
    fn parts_to_follow(&self, after: &DocState) -> Result<Vec<EditedPart>, ModelError> {
        let mut edited: Vec<EditedPart> = Vec::new();
        for (component, part) in after.linked_option_parts() {
            let (Ok(old), Ok(new)) = (part_def(&self.state, part), part_def(after, part)) else {
                continue;
            };
            let same_design = old.source == new.source;
            let same = same_design
                && old.config == new.config
                && old.bodies == new.bodies
                && old.modeled_threads == new.modeled_threads
                && part_values(&old, &self.state.parameters, part).0
                    == part_values(&new, &after.parameters, part).0;
            // One that did not build before may now, whatever was edited.
            if !same || after.built_parts.contains_key(&part) {
                edited.push((component, part, same_design));
            }
        }
        if edited.is_empty() {
            return Ok(edited);
        }
        let uids: Vec<FeatureUid> = edited.iter().map(|(_, part, _)| *part).collect();
        let named = named_parts(after, &uids)?;
        edited.retain(|(_, part, _)| named.contains(part) || after.built_parts.contains_key(part));
        Ok(edited)
    }
}

impl<K: Kernel> Following<'_, K> {
    /// The faces of the derived parts among the changed features. Their
    /// bodies keep their numbers by what they are in the design
    /// (mitcad#6305): one that went is not followed to another.
    pub(super) fn take_parts(&mut self, parts: BTreeMap<FeatureUid, PartFaces>) {
        self.replaced
            .retain(|_, (feature, _)| !parts.contains_key(feature));
        self.parts = parts;
    }

    /// The name of face `number` of `feature` on its shape.
    pub(super) fn face_name(&self, feature: FeatureUid, number: u32) -> FaceName {
        self.parts
            .get(&feature)
            .and_then(|part| part.names.get(number as usize))
            .cloned()
            .unwrap_or_else(|| import_face(feature, number))
    }

    /// The number of a face of `feature`; None for another feature's.
    pub(super) fn number_in(&self, face: &FaceName, feature: FeatureUid) -> Option<u32> {
        match self.parts.get(&feature) {
            Some(part) => part.numbers.get(&face.to_string()).copied(),
            None => number_of(face, feature),
        }
    }

    /// Whether `face` of `old` is the face of its own name in `new`: in other
    /// options of one design, but for a sheet's wall whose name only counts;
    /// and for a name that several faces have.
    pub(super) fn keeps_name(
        &self,
        feature: FeatureUid,
        old: &LinkedBody<K::Shape>,
        face: &LinkedFace,
        new: &LinkedBody<K::Shape>,
    ) -> bool {
        let Some(part) = self.parts.get(&feature) else {
            return false;
        };
        let counted = || face.names.iter().any(|name| old.numbering.has(name));
        new.faces.iter().any(|now| now.number == face.number)
            && (part.shared.contains(&face.number) || (part.same_design && !counted()))
    }

    /// The new name of `face`, which names a face of `part`; None when it
    /// stays.
    pub(super) fn part_face(
        &self,
        part: &PartFaces,
        face: &FaceName,
        (number, piece): Named,
    ) -> Option<FaceName> {
        let (fate, why) = self.fate_in_pick(face.feature, number);
        match fate {
            Fate::Same => None,
            Fate::Moved(k) => {
                let mut now = part.names.get(k as usize)?.clone();
                if piece {
                    now.split.extend(face.split.iter().cloned());
                }
                Some(now)
            }
            // Its options may have it again.
            Fate::Gone
                if part.same_design
                    && !part.after.contains(&face.to_string())
                    && !part.after.contains(&whole(face).to_string()) =>
            {
                self.gone.borrow_mut().insert((face.feature, Loss::Options));
                self.left.borrow_mut().insert(face.to_string());
                None
            }
            Fate::Gone => Some(self.mark(face, why)),
        }
    }

    /// How many of the names that stay though the options leave their faces
    /// out a value has.
    pub(super) fn left_in<T: serde::Serialize>(&self, value: &T) -> usize {
        let left = self.left.borrow();
        if left.is_empty() {
            return 0;
        }
        serde_json::to_string(value).map_or(0, |text| {
            left.iter()
                .filter(|name| text.contains(name.as_str()))
                .count()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datum::SurfaceGeometry;
    use crate::testing::{MockKernel, MockShape};

    const PART: FeatureUid = FeatureUid(7);

    /// A body of the part: the faces of its design named, each on a plane at
    /// its own distance.
    fn body(faces: &mut PartFaces, after: bool, listed: &[(&str, f64)]) -> LinkedBody<MockShape> {
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        let mut made = Vec::new();
        for (inner, x) in listed {
            let name: FaceName = format!("F7:part({inner})").parse().unwrap();
            let number = faces.number(&name);
            if after {
                faces.after.insert(name.to_string());
                if !telling(inner) {
                    faces.doubtful.insert(name.to_string());
                }
            } else {
                faces.before.insert(name.to_string(), number);
            }
            let names: Vec<String> = Some((*inner).to_owned())
                .filter(|n| telling(n))
                .into_iter()
                .collect();
            for name in &names {
                by_name.entry(name.clone()).or_default().push(number);
            }
            made.push(LinkedFace {
                number,
                surface: SurfaceGeometry::Plane {
                    origin: [*x, 0.0, 0.0],
                    normal: [1.0, 0.0, 0.0],
                },
                // Nothing is measured: the names and the surfaces tell.
                points: Vec::new(),
                names,
            });
        }
        LinkedBody {
            uid: BodyUid::new(PART, 0),
            shape: MockShape::imported("part", 0),
            numbering: Numbering::of(&made),
            faces: made,
            first: 0,
            source: Some("F2.b0".to_owned()),
            by_name,
        }
    }

    /// What a reference becomes, and what is said of it.
    fn followed(
        same_design: bool,
        old: &[(&str, f64)],
        new: &[(&str, f64)],
        text: &str,
    ) -> (Option<String>, Vec<Loss>) {
        let kernel = MockKernel::default();
        let mut faces = PartFaces::new(same_design);
        let changed = Changed {
            component: ComponentUid(1),
            old: vec![body(&mut faces, false, old)],
            new: vec![body(&mut faces, true, new)],
        };
        let mut following = Following::new(&kernel, BTreeMap::from([(PART, changed)]));
        following.take_parts(BTreeMap::from([(PART, faces)]));
        let now = following.rename_text(text);
        let gone = following
            .gone
            .borrow()
            .iter()
            .map(|(_, why)| *why)
            .collect();
        (now, gone)
    }

    #[test]
    fn another_version_is_followed_by_the_designs_names_then_by_place() {
        // The names that tell go with their faces wherever they are; those
        // by a file's face order go by their place, never by their number.
        let old = [("F2:end(c1)", 20.0), ("F1:import(4)", 5.0)];
        let new = [
            ("F2:end(c1)", 30.0),
            ("F1:import(4)", 60.0),
            ("F1:import(6)", 5.0),
        ];
        let end = "F7:part(F2:end(c1))";
        assert_eq!(followed(false, &old, &new, end), (None, vec![]));
        assert_eq!(
            followed(false, &old, &new, "F7:part(F1:import(4))#1"),
            (Some("F7:part(F1:import(6))#1".to_owned()), vec![])
        );
        // Gone: marked, though another face has its name now.
        assert_eq!(
            followed(false, &old, &new[..2], "F7:part(F1:import(4))"),
            (
                Some("F7:replaced(F7:part(F1:import(4)))".to_owned()),
                vec![Loss::Face]
            )
        );
    }

    #[test]
    fn other_options_keep_the_name_of_a_face_also_while_it_is_not_there() {
        let old = [("F2:end(c1)", 20.0), ("F1:import(4)", 5.0)];
        let moved = [("F2:end(c1)", 30.0), ("F1:import(4)", 60.0)];
        for face in ["F7:part(F2:end(c1))", "F7:part(F1:import(4))"] {
            assert_eq!(followed(true, &old, &moved, face), (None, vec![]));
            assert_eq!(
                followed(true, &old, &[("F2:side(c2)", 70.0)], face),
                (None, vec![Loss::Options])
            );
        }
    }

    #[test]
    fn a_part_that_was_not_there_before_keeps_only_the_names_that_tell() {
        // Nothing is known of its faces before (a design saved with it failed,
        // mitcad#7978): a number may be another face's now, and a name that
        // is not there is not found.
        let new = [("F2:end(c1)", 30.0), ("F1:import(4)", 60.0)];
        let kernel = MockKernel::default();
        let follow = |text: &str| {
            let mut faces = PartFaces::unknown();
            let changed = Changed {
                component: ComponentUid(1),
                old: Vec::new(),
                new: vec![body(&mut faces, true, &new)],
            };
            let mut following = Following::new(&kernel, BTreeMap::from([(PART, changed)]));
            following.take_parts(BTreeMap::from([(PART, faces)]));
            let now = following.rename_text(text);
            let gone: Vec<Loss> = following
                .gone
                .borrow()
                .iter()
                .map(|(_, why)| *why)
                .collect();
            (now, gone)
        };
        assert_eq!(follow("F7:part(F2:end(c1))"), (None, vec![]));
        for inner in ["F1:import(4)", "F2:end(c9)"] {
            assert_eq!(
                follow(&format!("F7:part({inner})")),
                (
                    Some(format!("F7:replaced(F7:part({inner}))")),
                    vec![Loss::Untold]
                )
            );
        }
        // One that the options before left out, in another version.
        let old = [("F2:end(c1)", 20.0)];
        assert_eq!(
            followed(false, &old, &new, "F7:part(F1:import(4))").1,
            vec![Loss::Untold]
        );
    }
}
