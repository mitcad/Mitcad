// SPDX-License-Identifier: MIT
//! Which entries of a body's face looks a command on faces acts on
//! (mitcad#7455). A face's look (its appearance, the expression it follows
//! and its filament material) is kept by the name the face was given it by.
//! After a sketch change renamed the face, that name still finds it, and the
//! command may give the face by either: by the name as assigned or by the one
//! it has now. Both act on the entry the face shows, which keeps its name.
//!
//! - A face with an entry of its own under another name gets no second one
//!   beside it; where a design has two, the one the face shows stays.
//! - An entry whose name finds other faces too (several alike after the
//!   change, the pieces of one that was cut) is not changed for a face that
//!   was not given: the others take it over, each by the name it has now.
//!   Where a new look lies over it anyway, the entry of a whole cut face
//!   stays as it is, for the pieces a later change makes.
//! - A name as assigned that finds several faces alike is refused: which one
//!   is meant is open.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::str::FromStr;

use super::cut_wall_faces::parsed_names;
use super::{BodyAttributes, Document, ModelError, invalid};
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, KernelError};
use crate::topo::FaceName;

/// What a command does with the looks of the faces it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FaceLookChange {
    /// Gives them an appearance or an expression; `plain`: and takes their
    /// filament material away.
    Lay { plain: bool },
    /// Takes their looks away.
    Take,
    /// Ends their expressions; the appearances stay.
    Unbind,
}

/// A body's attributes in which entries of their own hold the looks of the
/// faces given, and no entry for them holds another face's.
pub(super) struct ClaimedFaces {
    pub(super) attributes: BodyAttributes,
    /// The entries' names, for the command to act on.
    pub(super) names: Vec<String>,
    /// How many faces were given.
    pub(super) given: usize,
}

/// What an entry holds.
#[derive(Clone, Default)]
struct FaceLook {
    appearance: Option<String>,
    expression: Option<String>,
    material: Option<String>,
}

/// An entry with the faces its name finds, by their index.
struct Entry {
    name: String,
    places: BTreeSet<usize>,
    /// Whether the faces have the name (or are pieces of the face that had
    /// it); else they are only most like it.
    named: bool,
}

/// The faces of a body by their names.
struct Places<'a, 'o> {
    faces: &'a [Vec<FaceName>],
    finder: FaceFinder<'a, 'o>,
    /// The faces each name names, the whole face's of a piece too, so that a
    /// body with thousands of coloured faces is not searched for each.
    named: HashMap<FaceName, BTreeSet<usize>>,
}

impl<'a, 'o> Places<'a, 'o> {
    fn new(faces: &'a [Vec<FaceName>], own: &'o OwnNames) -> Self {
        let mut named: HashMap<FaceName, BTreeSet<usize>> = HashMap::new();
        for (at, names) in faces.iter().enumerate() {
            for name in names {
                for pieces in 0..=name.split.len() {
                    let mut whole = name.clone();
                    whole.split.truncate(pieces);
                    named.entry(whole).or_default().insert(at);
                }
            }
        }
        Self {
            faces,
            finder: FaceFinder::new(faces, own),
            named,
        }
    }

    /// The faces a name finds, and whether they have it.
    fn of(&self, name: &FaceName) -> (BTreeSet<usize>, bool) {
        if let Some(places) = self.named.get(name) {
            return (places.clone(), true);
        }
        let at = |found: Vec<(usize, &FaceName)>| -> BTreeSet<usize> {
            found.into_iter().map(|(i, _)| i).collect()
        };
        let named = at(self.finder.named(name));
        if !named.is_empty() {
            return (named, true);
        }
        (at(self.finder.found(name)), false)
    }

    fn entry(&self, name: &str) -> Entry {
        let (places, named) =
            FaceName::from_str(name).map_or_else(|_| Default::default(), |face| self.of(&face));
        Entry {
            name: name.to_owned(),
            places,
            named,
        }
    }

    /// The name to keep something on this one face by.
    fn own_name(&self, place: usize) -> Option<String> {
        self.faces[place].iter().find_map(|name| {
            let kept = self.finder.kept_name(name, true)?;
            let (places, _) = self.of(&kept);
            (places.len() == 1 && places.contains(&place)).then(|| kept.to_string())
        })
    }

    /// Whether the faces a name that no face has finds are one face, or the
    /// pieces of one; None where it finds nothing.
    fn one_face(&self, name: &FaceName) -> Option<bool> {
        let whole: BTreeSet<String> = self
            .finder
            .found(name)
            .into_iter()
            .map(|(_, found)| {
                let mut whole = found.clone();
                whole.split.truncate(name.split.len());
                whole.to_string()
            })
            .collect();
        (!whole.is_empty()).then_some(whole.len() == 1)
    }
}

impl<K: Kernel> Document<K> {
    /// The entries of the body's face looks for a command on `faces`, each a
    /// name a face of the body at the marker has, or one a look was assigned
    /// by that finds exactly one face there now.
    pub(super) fn claim_face_looks(
        &self,
        uid: BodyUid,
        faces: &[String],
        change: FaceLookChange,
    ) -> Result<ClaimedFaces, ModelError> {
        self.claim_face_looks_from(uid, self.body_attributes(uid), faces, change)
    }

    /// [`Document::claim_face_looks`] from attributes that changes not made
    /// yet already hold (`body_looks.rs`).
    pub(super) fn claim_face_looks_from(
        &self,
        uid: BodyUid,
        mut attributes: BodyAttributes,
        faces: &[String],
        change: FaceLookChange,
    ) -> Result<ClaimedFaces, ModelError> {
        if faces.is_empty() {
            return Err(invalid("no faces are given"));
        }
        let shape = self
            .body_shape(uid)
            .ok_or_else(|| invalid(format!("body {uid} does not exist at the timeline marker")))?;
        let own = OwnNames::of(self.cut_walls_on(uid));
        // The first looks of a body need none of its faces' names.
        let listed = if own.is_empty() && attributes.face_look_names().is_empty() {
            Vec::new()
        } else {
            parsed_names(&self.body_face_names(uid))
        };
        let places = Places::new(&listed, &own);
        let mut given: Vec<String> = Vec::with_capacity(faces.len());
        for face in faces {
            let name = FaceName::from_str(face.trim())
                .map_err(|e| invalid(format!("{face} is no face name: {e}")))?;
            let there = match self.kernel().count_faces(shape, &name) {
                Ok(count) => count > 0,
                Err(KernelError::Unsupported(_)) => true,
                Err(e) => return Err(invalid(e.to_string())),
            };
            if let Some(kept) = places.finder.kept_name(&name, there) {
                given.push(kept.to_string());
                continue;
            }
            // The name as assigned of a face renamed since.
            let assigned = name.to_string();
            let one = if attributes.has_face_look(&assigned) {
                places.one_face(&name)
            } else {
                None
            };
            match one {
                Some(true) => given.push(assigned),
                Some(false) => {
                    return Err(invalid(format!(
                        "a sketch change left {} with several faces this one could be: pick the \
                         one you mean",
                        self.body_name(uid)
                    )));
                }
                None => {
                    return Err(invalid(format!(
                        "{} has no face {name} at the timeline marker",
                        self.body_name(uid)
                    )));
                }
            }
        }
        attributes.keep_walls_by(&own, &given);
        let names = claimed(&mut attributes, &places, &given, change);
        Ok(ClaimedFaces {
            attributes,
            names,
            given: faces.len(),
        })
    }
}

/// Makes the entries that find the faces `given` theirs alone, as the module
/// says, and returns the names of those to act on.
fn claimed(
    attributes: &mut BodyAttributes,
    places: &Places<'_, '_>,
    given: &[String],
    change: FaceLookChange,
) -> Vec<String> {
    let names = attributes.face_look_names();
    let mut wanted: Vec<Entry> = Vec::with_capacity(given.len());
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for name in given {
        if seen.insert(name) {
            wanted.push(places.entry(name));
        }
    }
    if names.is_empty() {
        return wanted.into_iter().map(|w| w.name).collect();
    }
    let before = attributes.clone();
    let targets: BTreeSet<usize> = wanted
        .iter()
        .flat_map(|want| want.places.iter().copied())
        .collect();
    let entries: Vec<Entry> = names.iter().map(|name| places.entry(name)).collect();
    // What each face shows: the last entry that finds it.
    let mut shown: BTreeMap<usize, &str> = BTreeMap::new();
    for entry in &entries {
        for place in &entry.places {
            shown.insert(*place, &entry.name);
        }
    }

    // The entries of given faces alone: one for the same faces, the shown one,
    // with the material the faces print in.
    let mut held: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut same: BTreeMap<&BTreeSet<usize>, &str> = BTreeMap::new();
    for entry in &entries {
        if entry.places.is_empty() {
            // (A kernel that lists no faces: the name alone tells.)
            if seen.contains(entry.name.as_str()) {
                held.insert(entry.name.clone(), BTreeSet::new());
            }
            continue;
        }
        if !entry.places.is_subset(&targets) {
            continue;
        }
        if let Some(hidden) = same.insert(&entry.places, &entry.name) {
            let mut look = attributes.face_look(&entry.name);
            if look.material.is_none() {
                look.material = attributes.face_look(hidden).material;
            }
            attributes.put_face_look(&entry.name, look);
            attributes.put_face_look(hidden, FaceLook::default());
            held.remove(hidden);
        }
        held.insert(entry.name.clone(), entry.places.clone());
    }

    if let FaceLookChange::Lay { .. } = change {
        // A given face without one gets its own.
        let covered: BTreeSet<usize> = held.values().flatten().copied().collect();
        for want in wanted {
            if want.places.is_empty() || !want.places.is_subset(&covered) {
                held.entry(want.name).or_insert(want.places);
            }
        }
        // The material of an entry shared with other faces goes with it.
        for entry in &entries {
            let Some(material) = before.face_materials.get(&entry.name) else {
                continue;
            };
            if entry.places.is_subset(&targets) {
                continue;
            }
            for (name, at) in &held {
                if !at.is_empty()
                    && at.is_subset(&entry.places)
                    && (entry.name > *name || !attributes.face_materials.contains_key(name))
                {
                    attributes
                        .face_materials
                        .insert(name.clone(), material.clone());
                }
            }
        }
    }

    // The shared entries.
    for entry in &entries {
        if entry.places.is_subset(&targets) || entry.places.is_disjoint(&targets) {
            continue;
        }
        let look = before.face_look(&entry.name);
        let stays = match change {
            FaceLookChange::Lay { plain } => {
                entry.named
                    && !(plain && look.material.is_some())
                    && entry.places.intersection(&targets).all(|place| {
                        held.iter()
                            .any(|(name, at)| *name > entry.name && at.contains(place))
                    })
            }
            FaceLookChange::Take => false,
            FaceLookChange::Unbind => look.expression.is_none(),
        };
        if stays {
            continue;
        }
        // The other faces that show it take it over; a given face whose
        // expression ends keeps the appearance that gave.
        let own: Option<Vec<(String, bool)>> = entry
            .places
            .iter()
            .copied()
            .filter(|place| shown.get(place).is_some_and(|name| *name == entry.name))
            .map(|place| (place, targets.contains(&place)))
            .filter(|(_, target)| !*target || change == FaceLookChange::Unbind)
            .map(|(place, target)| Some((places.own_name(place)?, target)))
            .collect();
        // (Faces no name tells apart keep the entry they share.)
        let Some(own) = own else {
            continue;
        };
        attributes.put_face_look(&entry.name, FaceLook::default());
        for (name, target) in own {
            let mut look = look.clone();
            if target {
                look.expression = None;
            }
            attributes.put_face_look(&name, look);
        }
    }
    held.into_keys().collect()
}

impl BodyAttributes {
    /// The names face looks are kept by, in their order.
    fn face_look_names(&self) -> BTreeSet<String> {
        self.face_appearances
            .keys()
            .chain(self.face_appearance_exprs.keys())
            .cloned()
            .collect()
    }

    fn has_face_look(&self, name: &str) -> bool {
        self.face_appearances.contains_key(name) || self.face_appearance_exprs.contains_key(name)
    }

    fn face_look(&self, name: &str) -> FaceLook {
        FaceLook {
            appearance: self.face_appearances.get(name).cloned(),
            expression: self.face_appearance_exprs.get(name).cloned(),
            material: self.face_materials.get(name).cloned(),
        }
    }

    /// Makes the entry of a name hold `look`, and none of what it lacks.
    fn put_face_look(&mut self, name: &str, look: FaceLook) {
        for (entries, value) in [
            (&mut self.face_appearances, look.appearance),
            (&mut self.face_appearance_exprs, look.expression),
            (&mut self.face_materials, look.material),
        ] {
            match value {
                Some(value) => {
                    entries.insert(name.to_owned(), value);
                }
                None => {
                    entries.remove(name);
                }
            }
        }
    }
}
