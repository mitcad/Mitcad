// SPDX-License-Identifier: MIT
//! Discard History with Flatten where a feature outside changes a body
//! inside (mitcad#7759): a Mortise and Tenon of the design between two
//! parts of the flattened component, for one.
//!
//! Such a feature stays in the timeline, after the new base feature, and
//! goes on to the new body its picks follow to. So that its result is in
//! the design once, that body is taken as it was before the feature
//! (`Document::body_before`), and the feature changes it again. Another
//! placement of the same part, which the feature does not follow to, is
//! taken as it is now, with the change.
//!
//! What made or changed a body of the design before a part inside took it in
//! (a body transfer, Create Components from Bodies) is none of these: the
//! body leaves the design where it came from, and those features go on with
//! the old one (mitcad#7796).
//!
//! Refused, as the changes of the component's own bodies are, where that
//! would not give the same bodies:
//! - a cut that finds its bodies by components (an assembly cut): it names
//!   the components that go;
//! - a feature that names the body in no placement that is flattened, or in
//!   several, and one that made the body in the part: it would make it again;
//! - a part placed outside the flattened component too: it would lose the
//!   change there;
//! - another feature that changed the body after the one outside: its work
//!   is in the body only with the other's;
//! - a feature that would not find all it names as it did: a sketch or
//!   construction geometry that goes, and a part moved or changed inside
//!   since.
//!
//! A body that a feature outside uses up (a Combine of the design without
//! Keep Tools) is not there at the timeline marker, but the feature needs it
//! (mitcad#7767): it is taken as it was before it by the same rules, the
//! component's own bodies too, and the feature uses the new one up. A part in
//! a hidden occurrence has such a new body as well.
//!
//! A part in a hidden occurrence goes with its bodies, but for those that a
//! feature that stays names (mitcad#7773, [`hidden_in_use`]): the tool of a
//! Combine with Keep Tools, a derived body, one with a sketch on its face or a
//! joint's other part. They become new bodies as the visible ones do, hidden.
//! Whether a feature reads the same in them, and in the other new bodies, is
//! asked in `readers.rs` (mitcad#7776).
//!
//! A body that a feature inside used up is not there at the marker, so no new
//! one is made of it. Refused where a feature that stays named it before that
//! ([`Outside::loses_a_body`]), with Flatten or without: of a hidden part, a
//! visible one or the component itself.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{Pointing, is_sketch};
use crate::def_json::read_references;
use crate::document::kept_placements::{KeptPlacement, StandIns};
use crate::document::made_names::MadeNames;
use crate::document::save_component::{Renames, edit_def, relink};
use crate::document::{Document, InstanceView, ModelError, invalid};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::ChangeHead;
use crate::topo::{FaceName, RoleKey, TopoName};
use crate::transform::Transform;

/// The feature of the bodies that stand for the new ones while it is asked
/// where a feature's picks go, and in the planned cut scopes; their index
/// tells which. No feature has it: it is in the reserve of ids, beside
/// [`FeatureUid::MISSING`], and it reads back from its text (the largest
/// number does not).
pub(super) const NEW: FeatureUid = FeatureUid(FeatureUid::MISSING.0 - 1);

/// A placement that is flattened: the occurrences below the component, and
/// a body it shows, or showed before a feature outside used it up. None
/// below: the component itself, with such a body.
pub(super) type Placed = (Vec<OccurrenceUid>, InstanceView);

/// The bodies that are there before the feature at `at` on the timeline,
/// each with its component, and those that a feature before it took away,
/// each with that feature and the component it was in.
pub(super) fn bodies_at<K: Kernel>(
    doc: &Document<K>,
    at: usize,
) -> (
    BTreeMap<BodyUid, ComponentUid>,
    BTreeMap<BodyUid, (FeatureUid, ComponentUid)>,
) {
    let assembly = doc.assembly();
    let mut holders = BTreeMap::new();
    let mut used_up = BTreeMap::new();
    for result in doc.result.results.iter().take(at) {
        let Some(output) = result.output.as_ref().filter(|_| result.status.is_ok()) else {
            continue;
        };
        for head in output.changes.heads() {
            match head {
                ChangeHead::Set(body, _) => {
                    let holder = output.owners.get(body).copied();
                    let holder = holder
                        .or_else(|| assembly.created_for_body(result.uid, *body))
                        .or_else(|| assembly.created_by(result.uid))
                        .or_else(|| Some(doc.feature(result.uid)?.component));
                    if let Some(holder) = holder {
                        holders.insert(*body, holder);
                    }
                    used_up.remove(body);
                }
                ChangeHead::Remove(body) => {
                    if let Some(holder) = holders.remove(body) {
                        used_up.insert(*body, (result.uid, holder));
                    }
                }
            }
        }
    }
    (holders, used_up)
}

/// Whether the body is a tool of the feature, which uses it up without
/// changing it: every placement of it that it names.
fn is_tool(def: &FeatureDef, body: BodyUid) -> bool {
    matches!(def, FeatureDef::Combine(combine) if combine.tool_bodies().any(|b| b == body))
}

/// The features outside that change the bodies Flatten takes, or use up
/// bodies of the component.
pub(super) struct Outside<'a, K: Kernel> {
    pub doc: &'a Document<K>,
    pub component: ComponentUid,
    pub flatten: bool,
    /// The features that set each body, in timeline order.
    pub setters: &'a BTreeMap<BodyUid, Vec<FeatureUid>>,
    pub removed: &'a BTreeSet<FeatureUid>,
    pub gone_components: &'a BTreeSet<ComponentUid>,
    /// The component's own bodies.
    pub own: &'a [BodyUid],
    /// The bodies that stay with their features: sheet metal bodies, those of
    /// BUILD parts and of base features that nothing changed.
    pub stays: &'a BTreeSet<BodyUid>,
    pub flattened: &'a [Placed],
    /// The bodies that features outside used up, each with that feature.
    pub used_up: &'a BTreeMap<BodyUid, FeatureUid>,
    /// The features before the one that made the component: what they did to
    /// its own bodies is cut off with it.
    pub cut_off: &'a BTreeSet<FeatureUid>,
    /// From the design's coordinates into the component's.
    pub into: Transform,
    /// The components placed in the component, at any depth, and itself.
    pub inside: &'a BTreeSet<ComponentUid>,
    /// Flatten: the placements that stay, where they are from then on
    /// (`places.rs`).
    pub staying: &'a [KeptPlacement],
    /// Where in the timeline a body came in from outside; None: it did not.
    pub came_at: &'a dyn Fn(BodyUid) -> Option<usize>,
}

/// What a feature outside names of the component.
#[derive(Default)]
struct Named {
    /// The new bodies its picks follow to: by their places in
    /// [`Outside::flattened`], and after those in [`Outside::own`].
    new: BTreeSet<u32>,
    /// The faces of new bodies that it names, by their numbers.
    faces: BTreeSet<u32>,
    /// The bodies it names that go and have no new one there.
    left: BTreeSet<BodyUid>,
}

impl Named {
    /// `goes`: whether a body that has no new one there is gone.
    fn body(&mut self, body: BodyUid, goes: &dyn Fn(BodyUid) -> bool) {
        if body.feature == NEW {
            self.new.insert(body.index);
        } else if goes(body) {
            self.left.insert(body);
        }
    }

    /// The bodies and the new faces a definition's JSON form names.
    fn read(&mut self, value: &Value, goes: &dyn Fn(BodyUid) -> bool) {
        read_references(value, &mut |text| match text.parse::<BodyUid>() {
            Ok(body) => self.body(body, goes),
            Err(_) => self.faces.extend(new_faces(text)),
        });
    }
}

/// The numbers of the new faces that the name of a face, an edge or a vertex
/// has.
pub(super) fn new_faces(text: &str) -> Vec<u32> {
    let Ok(name) = text.parse::<TopoName>() else {
        return Vec::new();
    };
    let new = |face: &FaceName| match &face.key {
        Some(RoleKey::Index(number)) if face.feature == NEW => Some(*number),
        _ => None,
    };
    faces_of(&name).iter().filter_map(new).collect()
}

/// The faces that the name of a face, an edge or a vertex has.
pub(super) fn faces_of(name: &TopoName) -> &[FaceName] {
    match name {
        TopoName::Face(face) => std::slice::from_ref(face),
        TopoName::Edge(edge) => edge.faces().as_slice(),
        TopoName::Vertex(vertex) => vertex.faces(),
    }
}

/// A body and, for a piece of an assembly cut, the part's body that it stands
/// for.
pub(super) fn known_as<K: Kernel>(
    doc: &Document<K>,
    body: BodyUid,
) -> impl Iterator<Item = BodyUid> {
    let whole = doc.machined_occurrences().replaced_by(body);
    [Some(body), whole].into_iter().flatten()
}

/// New names for bodies and for each of their faces, which a feature may name
/// without the body, that tell which body it is.
pub(super) struct Numbered {
    pub renames: BTreeMap<Vec<OccurrenceUid>, Renames>,
    /// The number of the first face of each body.
    firsts: Vec<u32>,
}

impl Numbered {
    /// Of `bodies`, each with the occurrences below the component and its
    /// shape, where it has one. A face that a feature of the component itself
    /// made that `stays` is no new one where only its name is given: it is on
    /// a body that stays too, and keeps its name.
    pub fn of<'s, K: Kernel>(
        doc: &Document<K>,
        bodies: impl IntoIterator<Item = (&'s [OccurrenceUid], BodyUid, Option<&'s K::Shape>)>,
        stays: &dyn Fn(FeatureUid) -> bool,
    ) -> Result<Self, ModelError>
    where
        K::Shape: 's,
    {
        let mut renames: BTreeMap<Vec<OccurrenceUid>, Renames> = BTreeMap::new();
        let mut firsts = Vec::new();
        let mut next = 0u32;
        for (index, (below, body, shape)) in (0u32..).zip(bodies) {
            let names = renames.entry(below.to_vec()).or_default();
            let new = BodyUid::new(NEW, index).to_string();
            for known in known_as(doc, body) {
                let known = names.bodies.entry(known.to_string());
                known.or_insert_with(|| new.clone());
            }
            firsts.push(next);
            let Some(shape) = shape else {
                continue;
            };
            let faces = doc.kernel().faces(shape);
            let faces: Vec<Vec<String>> = faces
                .map_err(|e| invalid(format!("a body's faces could not be read: {e}")))?
                .into_iter()
                .map(|face| face.names)
                .collect();
            let keep = |f: FeatureUid| !below.is_empty() || !stays(f);
            names.add_faces(NEW, next, &faces, &keep)?;
            next = names.add_own_faces(body, NEW, next, &faces, &|_| true)?;
        }
        Ok(Self { renames, firsts })
    }

    /// The place in the list of the body that has the new face `face`.
    pub fn body_of(&self, face: u32) -> usize {
        // (The last body whose first face is not after it.)
        self.firsts.partition_point(|first| *first <= face) - 1
    }
}

/// What [`followed`] shows of a definition.
pub(super) enum Seen<'a> {
    /// Its JSON form as it is, and with its picks followed.
    Def(&'a Value, &'a Value),
    /// A body that a link is kept by, followed.
    Link(BodyUid),
}

/// Shows `see` a feature's definition with its picks followed by `renames` as
/// they are when the history goes ([`Pointing`]).
pub(super) fn followed<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    flatten: bool,
    renames: &BTreeMap<Vec<OccurrenceUid>, Renames>,
    def: &FeatureDef,
    see: &mut dyn FnMut(Seen<'_>),
) -> Result<(), ModelError> {
    let pointing = Pointing {
        a: doc.assembly(),
        component,
        flatten,
        stand_ins: &StandIns::new(),
        renames,
        every: &Renames::default(),
        bodiless: None,
        made: &MadeNames::default(),
    };
    edit_def(def, &mut |value| {
        let was = value.clone();
        pointing.value(value, pointing.own(), None);
        see(Seen::Def(&was, value));
        false
    })?;
    // The links kept by body, which the walk does not rename.
    let see = RefCell::new(see);
    relink(
        &mut def.clone(),
        &|key, link| {
            let there = pointing.place(&link.source.0).and_then(|(_, names)| names);
            let new = there.and_then(|names| names.bodies.get(&key.to_string()));
            let new = new.and_then(|new| new.parse::<BodyUid>().ok());
            (*see.borrow_mut())(Seen::Link(new.unwrap_or(key)));
            None
        },
        &|_| None,
    );
    Ok(())
}

/// What a feature names of the component ([`followed`]); `goes` as
/// [`Named::body`] has it.
fn named_by<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    flatten: bool,
    renames: &BTreeMap<Vec<OccurrenceUid>, Renames>,
    def: &FeatureDef,
    goes: &dyn Fn(BodyUid) -> bool,
) -> Result<Named, ModelError> {
    let mut named = Named::default();
    let mut see = |seen: Seen<'_>| match seen {
        Seen::Def(_, now) => named.read(now, goes),
        Seen::Link(body) => named.body(body, goes),
    };
    followed(doc, component, flatten, renames, def, &mut see)?;
    Ok(named)
}

/// A definition without the scope of its cut, which goes on without the bodies
/// it names that go (`cut_scopes.rs`).
pub(super) fn without_scope(def: &FeatureDef) -> FeatureDef {
    let mut def = def.clone();
    if let Some(scope) = def.cut_scope_mut() {
        *scope = None;
    }
    def
}

/// Of the bodies in hidden occurrences that Flatten takes away, those that
/// features that stay name (mitcad#7773). What only the scope of a cut names is
/// no such body ([`without_scope`]).
pub(super) fn hidden_in_use<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    mut hidden: Vec<Placed>,
    setters: &BTreeMap<BodyUid, Vec<FeatureUid>>,
    removed: &BTreeSet<FeatureUid>,
) -> Result<Vec<Placed>, ModelError> {
    if hidden.is_empty() {
        return Ok(Vec::new());
    }
    let state = &doc.state;
    let holder = |f: &FeatureUid| state.entry(*f).map(|entry| entry.component);
    let makers = |(_, instance): &Placed| -> BTreeSet<FeatureUid> {
        let body = instance.body;
        let set = setters.get(&body).into_iter().flatten().copied();
        set.chain(known_as(doc, body).map(|known| known.feature))
            .collect()
    };
    // Few features name anything of the hidden parts: only the parts these
    // name are looked at closer.
    let made: BTreeSet<FeatureUid> = hidden.iter().flat_map(makers).collect();
    let holders: BTreeSet<ComponentUid> = hidden.iter().map(|(_, i)| i.component).collect();
    let about =
        |f: &FeatureUid| made.contains(f) || holder(f).is_some_and(|c| holders.contains(&c));
    let mut staying = Vec::new();
    let mut named: BTreeSet<FeatureUid> = BTreeSet::new();
    for entry in &state.features {
        if removed.contains(&entry.uid) {
            continue;
        }
        let features = entry.def.info().references().features;
        let before = staying.len();
        for f in features.into_iter().filter(&about) {
            named.insert(f);
            if staying.len() == before {
                staying.push(entry);
            }
        }
    }
    let parts: BTreeSet<ComponentUid> = named.iter().filter_map(holder).collect();
    hidden.retain(|placed| {
        parts.contains(&placed.1.component) || makers(placed).iter().any(|f| named.contains(f))
    });
    if hidden.is_empty() {
        return Ok(Vec::new());
    }

    let bodies = hidden
        .iter()
        .map(|(below, i)| (below.as_slice(), i.body, doc.body_shape(i.body)));
    let numbered = Numbered::of(doc, bodies, &|_| false)?;
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let goes = |body: BodyUid| removed.contains(&body.feature);
    for entry in staying {
        let def = without_scope(&entry.def);
        let named = named_by(doc, component, true, &numbered.renames, &def, &goes)?;
        used.extend(named.new.iter().map(|new| *new as usize));
        used.extend(named.faces.iter().map(|face| numbered.body_of(*face)));
    }
    Ok((0..)
        .zip(hidden)
        .filter(|(at, _)| used.contains(at))
        .map(|(_, placed)| placed)
        .collect())
}

impl<K: Kernel> Outside<'_, K> {
    /// The feature outside before which the body is taken, the first of
    /// those that change it again afterwards; None: as it is now. Err:
    /// neither gives the bodies the design has.
    pub fn first_change(&self, (below, instance): &Placed) -> Result<Option<FeatureUid>, ()> {
        let body = instance.body;
        let set = |body: BodyUid| {
            let set = self.setters.get(&body);
            set.map(Vec::as_slice).unwrap_or_default()
        };
        // (A piece of an assembly cut stands for the part's body.)
        let machined = self.doc.machined_occurrences().replaced_by(body);
        let user = self.used_up.get(&body).copied();
        let own = below.is_empty();
        let mut outside: BTreeSet<FeatureUid> = BTreeSet::new();
        for one in machined.into_iter().chain([body]) {
            // (What changed it before it came in stays with the old one.)
            let came_at = (self.came_at)(one);
            for f in set(one) {
                if self.doc.state.position(*f) > came_at {
                    outside.insert(*f);
                }
            }
        }
        outside.extend(user);
        outside.retain(|f| {
            !self.removed.contains(f)
                && !(own && self.cut_off.contains(f))
                && self.doc.feature(*f).is_some_and(|entry| {
                    entry.component != instance.component && entry.component != self.component
                })
        });
        let goes = own || self.gone_components.contains(&instance.component);
        let mut here = BTreeSet::new();
        for f in outside {
            let Some(entry) = self.doc.feature(f) else {
                return Err(());
            };
            let tool = user == Some(f) && is_tool(&entry.def, body);
            if entry.def.active_cut_scope().is_some() && !tool {
                return Err(());
            }
            let named = self.named(f, &entry.def)?;
            let follows: Vec<&Vec<OccurrenceUid>> = named
                .new
                .iter()
                .filter_map(|i| self.flattened.get(*i as usize))
                .filter(|(_, other)| other.body == body)
                .map(|(at, _)| at)
                .collect();
            // (A tool is used up in every placement the feature names.)
            let once = follows.len() == 1 || (tool && !follows.is_empty());
            if once != goes || (!goes && !follows.is_empty()) {
                return Err(());
            }
            if follows.contains(&below) {
                if !self.finds_all(f, &entry.def, &named) {
                    return Err(());
                }
                here.insert(f);
            }
        }
        let changes: Vec<FeatureUid> = set(body).iter().copied().chain(user).collect();
        let Some(first) = changes.iter().position(|f| here.contains(f)) else {
            return Ok(None);
        };
        if !changes[first..].iter().all(|f| here.contains(f)) {
            return Err(());
        }
        Ok(Some(changes[first]))
    }

    /// Whether a feature that stays names a body that it found and that goes
    /// without a new one: a feature that goes used it up later, or a cut's
    /// piece stands in its place.
    pub fn loses_a_body(&self) -> Result<bool, ModelError> {
        // (Before a body came in, a feature names the old one, which stays.)
        let renames = self.renames(&|_| false);
        let goes = |body: BodyUid| self.removed.contains(&body.feature);
        for (at, entry) in self.doc.state.features.iter().enumerate() {
            let built = self.doc.status(entry.uid).is_some_and(|s| s.is_ok());
            if !built || self.removed.contains(&entry.uid) {
                continue;
            }
            let features = entry.def.info().references().features;
            if features.is_disjoint(self.removed) {
                continue;
            }
            let def = without_scope(&entry.def);
            let mut left = named_by(
                self.doc,
                self.component,
                self.flatten,
                &renames,
                &def,
                &goes,
            )?
            .left;
            left.retain(|body| features.contains(&body.feature));
            if left.is_empty() {
                continue;
            }
            let (there, _) = bodies_at(self.doc, at);
            if left.iter().any(|body| there.contains_key(body)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The new bodies' names, by their places in [`Named::new`], but for
    /// those that `came_later` says came in after the feature asked about:
    /// there they are the design's old ones (mitcad#7796).
    fn renames(
        &self,
        came_later: &dyn Fn(BodyUid) -> bool,
    ) -> BTreeMap<Vec<OccurrenceUid>, Renames> {
        let mut renames: BTreeMap<Vec<OccurrenceUid>, Renames> = BTreeMap::new();
        let own = self.own.iter().map(|body| (Vec::new(), *body));
        let bodies = self.flattened.iter().map(|(at, i)| (at.clone(), i.body));
        for (index, (below, body)) in (0u32..).zip(bodies.chain(own)) {
            if came_later(body) {
                continue;
            }
            let names = renames.entry(below).or_default();
            let new = BodyUid::new(NEW, index);
            names.bodies.insert(body.to_string(), new.to_string());
        }
        renames
    }

    /// What the feature `f` names of the new bodies ([`named_by`]).
    fn named(&self, f: FeatureUid, def: &FeatureDef) -> Result<Named, ()> {
        // A body that came in later is the design's old one there.
        let at = self.doc.state.position(f);
        let came_later = |body: BodyUid| (self.came_at)(body).is_some_and(|came| at < Some(came));
        let goes = |body: BodyUid| {
            let came_at = (self.came_at)(body);
            self.removed.contains(&body.feature) || (came_at.is_some() && !came_later(body))
        };
        named_by(
            self.doc,
            self.component,
            self.flatten,
            &self.renames(&came_later),
            def,
            &goes,
        )
        .map_err(|_| ())
    }

    /// Whether the feature `f` finds all it names of the component as it did:
    /// nothing goes without a new body, and no part was moved or changed
    /// inside after it.
    fn finds_all(&self, f: FeatureUid, def: &FeatureDef, named: &Named) -> bool {
        let references = def.info().references();
        let goes = |uid: &FeatureUid| {
            self.removed.contains(uid)
                && (references.frames.contains(uid)
                    || self.doc.feature(*uid).is_some_and(|entry| {
                        is_sketch(&entry.def) || crate::policy::is_datum(&entry.def)
                    }))
        };
        if !named.left.is_empty() || references.features.iter().any(goes) {
            return false;
        }
        // (Its own part, one that stays placed, may have been moved.)
        let seat = self.doc.feature(f).and_then(|entry| self.seat(entry));
        let carried = seat.map_or(Transform::IDENTITY, |(_, carried)| carried);
        named.new.iter().all(|i| {
            let i = *i as usize;
            match self.flattened.get(i) {
                Some((below, instance)) => {
                    let now = self.into.after(&instance.transform);
                    self.same_place(f, &carried, below, &now) && self.same_since(f, instance.body)
                }
                None => {
                    let own = self.own.get(i - self.flattened.len());
                    carried.is_identity() && own.is_some_and(|body| self.same_since(f, *body))
                }
            }
        })
    }

    /// Whether no feature that goes changed `body` after `f`.
    fn same_since(&self, f: FeatureUid, body: BodyUid) -> bool {
        let position = |uid: FeatureUid| self.doc.state.position(uid);
        let at = position(f);
        let mut set = self.setters.get(&body).into_iter().flatten();
        set.all(|g| !self.removed.contains(g) || position(*g) < at)
    }
}
