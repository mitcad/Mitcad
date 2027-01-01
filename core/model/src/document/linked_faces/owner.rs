// SPDX-License-Identifier: MIT
//! Picks on a body of a linked design whose id is gone, followed to the
//! body that took its place (mitcad#7366, GitHub #2034).
//!
//! A sheet metal part with mounting holes is linked and joined by a hole's
//! rim. In the part an Extrude Cut that cut it in two is replaced by a
//! Sheet Cut: the hole is the same, made by the same feature, but the
//! body it is on is another feature's piece now, so it comes in under a new
//! number (`linked_numbers.rs`: a gained body never takes the number of one
//! that went) and the reference named a body that is no more.
//!
//! So a pick on a body whose id no new body has is followed as a whole: the
//! body and every face, edge and vertex of it that the pick names, together
//! ([`Following::lead`]). It leads to a new body when
//!
//! - the new body is in the same linked base feature and lies in the same
//!   occurrence of the source design as the old one (`O3/F2.b0`: `O3`), so
//!   never in another placement of the same part;
//! - it holds the complete pick: each face by a name only that face has
//!   among the old body's and only one face among the new one's, on a
//!   surface of the same type, and each edge and vertex between such faces
//!   is really there, as many edges between the two faces as before, on
//!   curves of the same type;
//! - a face whose name was given anew is found by who made it and where it
//!   is: a sheet feature rebuilds the sheet, so a piece of its front
//!   (`F3:sheet_front(0)#1`) is a whole one and a hole's wall (`F5:side0`)
//!   one along a curve of the sheet (`F3:sheet_side0(F5:sheet_curve(0))`,
//!   [`same_make`]). It is the one face of that make on the same surface
//!   with points of either on the other, within 0.01 mm
//!   ([`Following::pieces`]). A curve's number only counts, so a wall named
//!   by it is found so too, and by the name where its maker made no other;
//! - it did not hold that pick before (the other half of a split body
//!   keeps its own faces), no other new body has all of its faces (each
//!   half of a hole cut in two does), and no other body that went had them.
//!
//! Neither the bodies' order nor any size decides. What a feature keeps by
//! the body's id (`"links": {"F5.b1": {"source": "O1"}}`, where the body
//! stands) goes with its picks. A pick that leads nowhere
//! is marked as a gone face is, with what became of it ([`Loss`]): the
//! geometry is no longer in the linked design, or it may be there on a body
//! that nothing tells for certain.
//!
//! The body and the names of a pick stand beside each other in its JSON
//! form (`{"body": "F5.b1", "edge": "E{…|…}"}`), so an object that names
//! such a body is read as one pick with all it names of it. Of a list of
//! edges, those that are gone are marked and the others followed, when the
//! body is known by the rest (below). A name alone (a face of a copy, named
//! after a face of the linked body) is a pick of its own.
//!
//! A body named alone (a Combine's tool, a body in a selection set, a
//! drawing view's) leads to the one new body that has any of the names that
//! only it had, when that body is new and has none that only another body
//! that went had ([`Following::successor`]); else the reference stays as it
//! is and fails as before.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::{Map, Value};

use super::moved::number_of;
use super::{
    Changed, Fate, Following, IMPORT_ROLE, LinkedBody, LinkedFace, comparable, import_face,
    named_face, rename_value, same_type,
};
use crate::def_json::{PARAM, Place};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sheet::SheetCurveId;
use crate::sheet::pick::{PickedFace, parse_face};
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};

/// What became of geometry that a reference no longer finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Loss {
    /// A face is no longer in the linked design.
    Face,
    /// Its faces are, but they no longer meet in the edge.
    Edge,
    /// Its faces are, but they no longer meet in the vertex.
    Vertex,
    /// A component's options leave the face out (mitcad#7934, `parts.rs`).
    /// Its name stays, so what uses it holds again with options that have
    /// it.
    Options,
    /// The body is no longer there, nor anything of it.
    Body,
    /// It may be there, on another body that nothing tells for certain.
    Owner,
    /// A sheet's wall or hole that may have moved, as another one of its
    /// feature did (mitcad#7443, `counted.rs`).
    Wall,
    /// A component with options did not have the face before, as far as
    /// anything tells, and its name may be another's now (mitcad#7978,
    /// `parts.rs`).
    Untold,
}

impl Loss {
    /// The line an update says of the feature `name`, which uses the
    /// geometry on the component `component`.
    pub(super) fn message(self, name: &str, component: &str) -> String {
        match self {
            Self::Face => format!(
                "{name}: a face it uses on {component} is no longer in the linked design; it \
                 stays, marked as broken, until it is given another face"
            ),
            Self::Edge => format!(
                "{name}: an edge it uses on {component} is no longer in the linked design; it \
                 stays, marked as broken, until it is given another edge"
            ),
            Self::Vertex => format!(
                "{name}: a vertex it uses on {component} is no longer in the linked design; it \
                 stays, marked as broken, until it is given another vertex"
            ),
            Self::Options => format!(
                "{name}: a face it uses on {component} is not there in these options; it stays, \
                 marked as broken, until the options have the face again or it is given another \
                 face"
            ),
            Self::Body => format!(
                "{name}: the body it uses on {component} is no longer in the linked design; it \
                 stays, marked as broken, until it is given other geometry"
            ),
            Self::Owner => format!(
                "{name}: the geometry it uses on {component} may be on another body of the linked \
                 design now, and which one could not be told for certain; it stays, marked as \
                 broken, until you edit it and pick the geometry again"
            ),
            Self::Wall => format!(
                "{name}: a hole or wall it uses on {component} has moved or is gone, and which \
                 one it is now could not be told for certain; it stays, marked as broken, until \
                 you edit it and pick the geometry again"
            ),
            Self::Untold => format!(
                "{name}: which face it uses on {component} could not be told for certain, as the \
                 component was not built with it before this change; it stays, marked as broken, \
                 until you edit it and pick the geometry again"
            ),
        }
    }
}

/// Where a pick on a body that went leads: a new body by its place in
/// `Changed::new`, or nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Led {
    To(usize),
    /// The pick is lost; its body is still told where `body` is given.
    Lost {
        body: Option<usize>,
        why: Loss,
    },
}

/// Where the pick being renamed leads, by the bodies that went.
pub(super) type Scope = BTreeMap<BodyUid, Led>;

/// A body's edges by their two faces (the name without its number).
pub(super) type Edges = HashMap<String, Vec<Listed>>;

/// An edge as the kernel lists it.
pub(super) struct Listed {
    /// The number in its name, among the edges between its two faces.
    index: Option<u32>,
    /// The type its curve is stored as.
    curve: String,
    /// Its place in the kernel's list.
    at: usize,
}

/// The faces of linked bodies, the edges and the vertices a name names,
/// also inside the names of faces made from them.
#[derive(Default)]
struct Parts<'n> {
    faces: Vec<(FeatureUid, u32)>,
    edges: Vec<&'n EdgeName>,
    vertices: Vec<&'n VertexName>,
}

impl<'n> Parts<'n> {
    fn of(name: &'n TopoName) -> Self {
        let mut parts = Self::default();
        match name {
            TopoName::Face(face) => parts.face(face),
            TopoName::Edge(edge) => parts.edge(edge),
            TopoName::Vertex(vertex) => parts.vertex(vertex),
        }
        parts
    }

    fn face(&mut self, face: &'n FaceName) {
        match &face.key {
            Some(RoleKey::Index(number)) if face.role == IMPORT_ROLE => {
                self.faces.push((face.feature, *number));
            }
            // Names of elsewhere, as `Following::face` leaves them.
            Some(RoleKey::Face(_)) if face.role == "part" || face.role == REPLACED_ROLE => {}
            Some(RoleKey::Face(inner)) => self.face(inner),
            Some(RoleKey::Edge(edge)) => self.edge(edge),
            Some(RoleKey::Vertex(vertex)) => self.vertex(vertex),
            _ => {}
        }
    }

    fn edge(&mut self, edge: &'n EdgeName) {
        self.edges.push(edge);
        for face in edge.faces() {
            self.face(face);
        }
    }

    fn vertex(&mut self, vertex: &'n VertexName) {
        self.vertices.push(vertex);
        for face in vertex.faces() {
            self.face(face);
        }
    }
}

/// The occurrence of the source design a body lies in, by the path before
/// its id (empty in the design's root); None when it records no source.
fn place<S>(body: &LinkedBody<S>) -> Option<&str> {
    let source = body.source.as_deref()?;
    Some(source.rsplit_once('/').map_or("", |(path, _)| path))
}

/// The two bodies record their sources in the same occurrence.
fn beside<S>(a: &LinkedBody<S>, b: &LinkedBody<S>) -> bool {
    place(a).is_some() && place(a) == place(b)
}

/// Whether the body has every one of the faces, by any of their names.
fn has_all<S>(body: &LinkedBody<S>, faces: &[&LinkedFace]) -> bool {
    faces
        .iter()
        .all(|face| face.names.iter().any(|n| body.by_name.contains_key(n)))
}

/// The feature that made the wall a name is of, where a sheet names it by
/// the sheet's curves (`F3:sheet_side0(F5:sheet_curve(2))`: `F5`). The
/// number only counts the curves the feature made: it says nothing of which
/// one, so with one hole less the next has its number.
fn wall_maker(name: &str) -> Option<FeatureUid> {
    match parse_face(name)? {
        PickedFace::Wall(_, SheetCurveId::Generated { feature, .. }) => Some(feature),
        _ => None,
    }
}

/// The feature that made the face a name is of: that of a wall
/// ([`wall_maker`]) or, for a face no sheet named, the name's own.
pub(super) fn maker(name: &str) -> Option<FeatureUid> {
    let own = || Some(name.parse::<FaceName>().ok()?.feature);
    wall_maker(name).or_else(|| parse_face(name).is_none().then(own).flatten())
}

/// Whether two names may be one face's, one of them given anew as the sheet
/// was rebuilt: a piece of a face split between two bodies
/// (`F3:sheet_front(0)#1`) is a whole face of a rebuilt sheet, and a wall a
/// feature cut (`F5:side0`) one along a curve of the sheet it made
/// ([`wall_maker`]). Where the face is tells the rest.
fn same_make(a: &str, b: &str) -> bool {
    if wall_maker(a).is_some() || wall_maker(b).is_some() {
        return maker(a).is_some() && maker(a) == maker(b);
    }
    let whole = |name: &str| {
        let mut face = name.parse::<FaceName>().ok()?;
        face.split.clear();
        Some(face)
    };
    whole(a).is_some_and(|a| whole(b) == Some(a))
}

/// [`same_make`] of any of the names of two faces of one type.
fn alike(a: &LinkedFace, b: &LinkedFace) -> bool {
    same_type(&a.surface, &b.surface)
        && a.names
            .iter()
            .any(|x| b.names.iter().any(|y| same_make(x, y)))
}

/// Whether `face` is the only one of the body that its maker may have made.
fn only_one<S>(body: &LinkedBody<S>, face: &LinkedFace) -> bool {
    body.faces.iter().filter(|f| alike(face, f)).count() == 1
}

/// Whether no old body had the id of `new`.
fn gained<S>(changed: &Changed<S>, new: &LinkedBody<S>) -> bool {
    !changed.old.iter().any(|old| old.uid == new.uid)
}

/// The names only `body` has among the old bodies beside it.
fn own_names<'b, S>(changed: &Changed<S>, body: &'b LinkedBody<S>) -> Vec<&'b String> {
    body.by_name
        .keys()
        .filter(|name| {
            !changed.old.iter().any(|other| {
                other.uid != body.uid && beside(other, body) && other.by_name.contains_key(*name)
            })
        })
        .collect()
}

/// Whether the body has any of the names.
fn has_any<S>(body: &LinkedBody<S>, names: &[&String]) -> bool {
    names.iter().any(|name| body.by_name.contains_key(*name))
}

/// A list whose bodies are another design's (a derived part's): never read
/// as this one's.
fn foreign(fields: &Map<String, Value>, key: &str) -> bool {
    key == "bodies" && fields.get("type").and_then(Value::as_str) == Some("derived_part")
}

/// The curve of edge `index` among the edges between two faces: the only
/// one there is, whatever its number.
fn curve_at(edges: &[(Option<u32>, String)], index: Option<u32>) -> Option<&str> {
    match edges {
        [(_, curve)] => Some(curve.as_str()),
        several => several
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, curve)| curve.as_str()),
    }
}

/// The curves of the edges between two faces, sorted.
fn curves(edges: &[(Option<u32>, String)]) -> Vec<&str> {
    let mut curves: Vec<&str> = edges.iter().map(|(_, curve)| curve.as_str()).collect();
    curves.sort_unstable();
    curves
}

impl<K: Kernel> Following<'_, K> {
    /// The references in a JSON value renamed in place; whether any
    /// changed.
    pub(super) fn rename(&self, value: &mut Value) -> bool {
        if self.replaced.is_empty() {
            return rename_value(value, &|text| self.rename_text(text));
        }
        self.went.borrow_mut().clear();
        let renamed = self.rename_in(value, Place::default(), &Scope::new());
        // What is kept by the body (the links to where it stands) after the
        // picks, which say where it went.
        self.rename_keys(value, Place::default()) || renamed
    }

    /// The fields of a value named by a body that went (`"links": {"F5.b1":
    /// {"source": "O1"}}`) named by the bodies its picks lead to, each with
    /// what the field held; the field stays while a pick is on the old body.
    /// Whether any changed.
    fn rename_keys(&self, value: &mut Value, at: Place) -> bool {
        match value {
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.rename_keys(item, at);
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let others = foreign(fields, "bodies");
                let mut changed = false;
                for (key, item) in fields.iter_mut() {
                    if others && key == "bodies" {
                        continue;
                    }
                    if let Some(at) = at.field(key, item) {
                        changed |= self.rename_keys(item, at);
                    }
                }
                let gone: Vec<(String, BodyUid)> = fields
                    .keys()
                    .filter_map(|key| Some((key.clone(), self.replaced_body(key)?)))
                    .collect();
                for (key, body) in gone {
                    let now = self.bodies_now(body);
                    let Some(held) = fields.get(&key).cloned() else {
                        continue;
                    };
                    if !now.contains(&body) {
                        fields.remove(&key);
                        changed = true;
                    }
                    for new in now.iter().filter(|new| **new != body) {
                        fields
                            .entry(new.to_string())
                            .or_insert_with(|| held.clone());
                        changed = true;
                    }
                }
                changed
            }
            _ => false,
        }
    }

    /// The bodies that the picks just renamed on `body`, which went, name
    /// now (itself where one stays); without any, the one that took its
    /// place.
    fn bodies_now(&self, body: BodyUid) -> BTreeSet<BodyUid> {
        if let Some(now) = self.went.borrow().get(&body) {
            return now.clone();
        }
        BTreeSet::from([self.led_body(body, self.lead(body, &[])).unwrap_or(body)])
    }

    /// The new body that a pick on `body`, which went, is on; None when it
    /// stays on the old one.
    fn led_body(&self, body: BodyUid, led: Led) -> Option<BodyUid> {
        let (Led::To(k) | Led::Lost { body: Some(k), .. }) = led else {
            return None;
        };
        let (feature, _) = self.replaced.get(&body)?;
        Some(self.changed.get(feature)?.new.get(k)?.uid)
    }

    /// Whether a value names a face marked as one that may be on another
    /// body now ([`Loss::Owner`]).
    pub(super) fn unclear_in<T: serde::Serialize>(&self, value: &T) -> bool {
        let unclear = self.unclear.borrow();
        !unclear.is_empty()
            && serde_json::to_string(value)
                .is_ok_and(|text| unclear.iter().any(|marker| text.contains(marker)))
    }

    /// What became of face `number` of `feature` in the pick being renamed.
    pub(super) fn fate_in_pick(&self, feature: FeatureUid, number: u32) -> (Fate, Loss) {
        let Some(body) = self.replaced_owner(feature, number) else {
            let fate = self.fate(feature, number);
            let why = if fate == Fate::Gone && self.on_another_body(feature, number) {
                Loss::Owner
            } else if fate == Fate::Gone && self.may_have_moved(feature, number) {
                Loss::Wall
            } else {
                Loss::Face
            };
            return (fate, why);
        };
        let led = self.scope.borrow().get(&body).copied();
        match led {
            Some(Led::To(k)) => match self.face_in(body, number, k) {
                Some(j) if j == number => (Fate::Same, Loss::Face),
                Some(j) => (Fate::Moved(j), Loss::Face),
                None => (Fate::Gone, Loss::Face),
            },
            Some(Led::Lost { why, .. }) => (Fate::Gone, why),
            None => (Fate::Gone, Loss::Body),
        }
    }

    /// The number in new body `k` of face `number` of the body `body` that
    /// went.
    fn face_in(&self, body: BodyUid, number: u32, k: usize) -> Option<u32> {
        let (feature, index) = self.replaced.get(&body)?;
        let changed = self.changed.get(feature)?;
        let old = changed.old.get(*index)?;
        let face = old.faces.iter().find(|f| f.number == number)?;
        self.taken(old, face, changed.new.get(k)?)
    }

    /// The faces of `new` that `face` of `old` may be now: those of its
    /// names; where they were given anew as the sheet was rebuilt
    /// ([`same_make`]), or only count ([`wall_maker`]), those of its make on
    /// its surface at its place. A wall that moved is told by such a name
    /// only where its maker made no other on either body.
    fn pieces(
        &self,
        old: &LinkedBody<K::Shape>,
        face: &LinkedFace,
        new: &LinkedBody<K::Shape>,
    ) -> Vec<u32> {
        let named = || -> Vec<u32> {
            new.faces
                .iter()
                .filter(|now| {
                    same_type(&face.surface, &now.surface)
                        && now.names.iter().any(|n| face.names.contains(n))
                })
                .map(|now| now.number)
                .collect()
        };
        let counted = face.names.iter().any(|n| wall_maker(n).is_some());
        if !counted && has_all(new, &[face]) {
            return named();
        }
        if place(old).is_none() || !beside(old, new) {
            return Vec::new();
        }
        let was = self.face_name(old.uid.feature, face.number);
        let there: Vec<u32> = new
            .faces
            .iter()
            .filter(|now| comparable(&face.surface, &now.surface) && alike(face, now))
            .filter(|now| {
                let is = self.face_name(new.uid.feature, now.number);
                self.overlap(
                    (&old.shape, &was, &face.points),
                    (&new.shape, &is, &now.points),
                )
                .is_some_and(|on| on > 0)
            })
            .map(|now| now.number)
            .collect();
        if there.is_empty() && counted && only_one(old, face) && only_one(new, face) {
            return named();
        }
        there
    }

    /// The one face of `new` that `face` of `old` is now ([`named_face`],
    /// else the only one of its [`Following::pieces`]).
    fn taken(
        &self,
        old: &LinkedBody<K::Shape>,
        face: &LinkedFace,
        new: &LinkedBody<K::Shape>,
    ) -> Option<u32> {
        let counted = face.names.iter().any(|n| wall_maker(n).is_some());
        if !counted && has_all(new, &[face]) {
            return named_face(old, face, new);
        }
        match self.pieces(old, face, new).as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// The body that went that face `number` of `feature` was of.
    fn replaced_owner(&self, feature: FeatureUid, number: u32) -> Option<BodyUid> {
        if self.replaced.is_empty() {
            return None;
        }
        self.changed
            .get(&feature)?
            .old
            .iter()
            .filter(|body| self.replaced.contains_key(&body.uid))
            .find(|body| body.faces.iter().any(|f| f.number == number))
            .map(|body| body.uid)
    }

    /// Whether a face that its own body, still there, no longer has is by
    /// its name on another body beside it that did not have it before.
    fn on_another_body(&self, feature: FeatureUid, number: u32) -> bool {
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
        changed.new.iter().any(|new| {
            new.uid != old.uid
                && beside(new, old)
                && !self.pieces(old, face, new).is_empty()
                && !changed
                    .old
                    .iter()
                    .any(|was| was.uid == new.uid && has_all(was, &[face]))
        })
    }

    /// The id of a body that went in `text`, when it is one.
    fn replaced_body(&self, text: &str) -> Option<BodyUid> {
        if !text.contains(".b") {
            return None;
        }
        let body = text.parse::<BodyUid>().ok()?;
        self.replaced.contains_key(&body).then_some(body)
    }

    /// [`Following::rename`] of a value at `at`, inside the picks `scope`.
    fn rename_in(&self, value: &mut Value, at: Place, scope: &Scope) -> bool {
        let inner = self.scope_of(value, at, scope);
        let scope = inner.as_ref().unwrap_or(scope);
        match value {
            Value::String(text) if !text.starts_with(PARAM) => {
                match self.renamed_text(text, scope) {
                    Some(new) if new != *text => {
                        *text = new;
                        true
                    }
                    _ => false,
                }
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.rename_in(item, at, scope);
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let others = foreign(fields, "bodies");
                let mut changed = false;
                for (key, item) in fields.iter_mut() {
                    if others && key == "bodies" {
                        continue;
                    }
                    if let Some(at) = at.field(key, item) {
                        changed |= self.rename_in(item, at, scope);
                    }
                }
                changed
            }
            _ => false,
        }
    }

    /// The picks inside a list or an object that names bodies that went,
    /// with those around it; None when it names none.
    fn scope_of(&self, value: &Value, at: Place, outer: &Scope) -> Option<Scope> {
        let mut inner: Option<Scope> = None;
        for body in self.named_here(value, at) {
            // A list of an object is of the object's pick.
            if value.is_array() && outer.contains_key(&body) {
                continue;
            }
            let mut names = Vec::new();
            self.names_of(value, at, body, true, &mut names);
            let led = self.lead(body, &names);
            inner.get_or_insert_with(|| outer.clone()).insert(body, led);
        }
        inner
    }

    /// The bodies that went that a list names itself, or an object in its
    /// fields or their lists.
    fn named_here(&self, value: &Value, at: Place) -> BTreeSet<BodyUid> {
        let mut named = BTreeSet::new();
        let mut note = |item: &Value| {
            named.extend(item.as_str().and_then(|text| self.replaced_body(text)));
        };
        match value {
            Value::Array(items) => items.iter().for_each(&mut note),
            Value::Object(fields) => {
                let at = at.within(fields);
                for (key, item) in fields {
                    if foreign(fields, key) || at.field(key, item).is_none() {
                        continue;
                    }
                    match item {
                        Value::Array(items) => items.iter().for_each(&mut note),
                        one => note(one),
                    }
                }
            }
            _ => {}
        }
        named
    }

    /// The names in a value of faces, edges and vertices of `body`, without
    /// those of the picks inside it that name the body themselves.
    fn names_of(
        &self,
        value: &Value,
        at: Place,
        body: BodyUid,
        top: bool,
        names: &mut Vec<TopoName>,
    ) {
        match value {
            Value::String(text) if text.contains(":import(") => {
                if let Ok(name) = text.parse::<TopoName>()
                    && self.owners(&name).contains(&body)
                {
                    names.push(name);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.names_of(item, at, body, false, names);
                }
            }
            Value::Object(fields) => {
                if !top && self.named_here(value, at).contains(&body) {
                    return;
                }
                let at = at.within(fields);
                for (key, item) in fields {
                    if let Some(at) = at.field(key, item) {
                        self.names_of(item, at, body, false, names);
                    }
                }
            }
            _ => {}
        }
    }

    /// The bodies that went whose faces a name names.
    fn owners(&self, name: &TopoName) -> BTreeSet<BodyUid> {
        Parts::of(name)
            .faces
            .into_iter()
            .filter_map(|(feature, number)| self.replaced_owner(feature, number))
            .collect()
    }

    /// A reference's text in the picks `scope` renamed; None when it stays.
    fn renamed_text(&self, text: &str, scope: &Scope) -> Option<String> {
        if let Some(body) = self.replaced_body(text) {
            let led = scope
                .get(&body)
                .copied()
                .unwrap_or_else(|| self.lead(body, &[]));
            let now = self.led_body(body, led);
            self.went
                .borrow_mut()
                .entry(body)
                .or_default()
                .insert(now.unwrap_or(body));
            return now.map(|new| new.to_string());
        }
        if !text.contains(":import(") {
            return None;
        }
        let name = text.parse::<TopoName>().ok()?;
        let mut picks = Scope::new();
        for body in self.owners(&name) {
            let around = scope.get(&body).copied();
            let led = match around {
                Some(Led::To(k)) => Led::To(k),
                // Another name of the pick is gone: this one by itself, on
                // the body the pick is on.
                Some(Led::Lost { body: Some(k), .. }) => {
                    match self.lead(body, std::slice::from_ref(&name)) {
                        Led::To(j) if j != k => Led::Lost {
                            body: Some(k),
                            why: Loss::Owner,
                        },
                        led => led,
                    }
                }
                Some(lost) => lost,
                None => self.lead(body, std::slice::from_ref(&name)),
            };
            picks.insert(body, led);
        }
        self.scope.replace(picks);
        let renamed = self.rename_text(text);
        self.scope.borrow_mut().clear();
        renamed
    }

    /// Where a pick on `body`, which went, leads: the one new body that
    /// holds all of `names` (see the module documentation); without names,
    /// the body that took its place.
    pub(super) fn lead(&self, body: BodyUid, names: &[TopoName]) -> Led {
        let lost = |why| Led::Lost { body: None, why };
        let Some((feature, index)) = self.replaced.get(&body) else {
            return lost(Loss::Body);
        };
        let Some(changed) = self.changed.get(feature) else {
            return lost(Loss::Body);
        };
        let Some(old) = changed.old.get(*index) else {
            return lost(Loss::Body);
        };
        let picked: BTreeSet<u32> = names
            .iter()
            .flat_map(|name| Parts::of(name).faces)
            .filter(|(of, number)| self.replaced_owner(*of, *number) == Some(body))
            .map(|(_, number)| number)
            .collect();
        let successor = self.successor(changed, old);
        if picked.is_empty() {
            return successor.map_or(lost(Loss::Body), Led::To);
        }
        let faces: Vec<&LinkedFace> = old
            .faces
            .iter()
            .filter(|f| picked.contains(&f.number))
            .collect();
        // The bodies that may have the pick now and did not have it before.
        let open: Vec<usize> = changed
            .new
            .iter()
            .enumerate()
            .filter(|(_, new)| {
                (place(old).is_none() || beside(old, new))
                    && !changed
                        .old
                        .iter()
                        .any(|was| was.uid == new.uid && has_all(was, &faces))
            })
            .map(|(k, _)| k)
            .collect();
        let holding: Vec<usize> = open
            .iter()
            .copied()
            .filter(|k| self.holds((*feature, old), &changed.new[*k], &faces, names))
            .collect();
        let rival = changed.old.iter().any(|other| {
            other.uid != body
                && self.replaced.contains_key(&other.uid)
                && beside(other, old)
                && has_all(other, &faces)
        });
        // Another body with all of its faces, cut otherwise (a hole cut in
        // two, an arc of its rim in each half), may be the one too.
        let sharing = open
            .iter()
            .filter(|k| {
                faces
                    .iter()
                    .all(|face| !self.pieces(old, face, &changed.new[**k]).is_empty())
            })
            .count();
        match holding.as_slice() {
            [one] if !rival && sharing == 1 => Led::To(*one),
            [] => {
                let why = self.loss(changed, old, &open, &faces, names);
                let body = successor.filter(|_| !matches!(why, Loss::Body | Loss::Owner));
                Led::Lost { body, why }
            }
            _ => lost(Loss::Owner),
        }
    }

    /// Whether `new` holds the complete pick: every one of `faces` by its
    /// names, and every edge and vertex of `names` between them.
    fn holds(
        &self,
        (feature, old): (FeatureUid, &LinkedBody<K::Shape>),
        new: &LinkedBody<K::Shape>,
        faces: &[&LinkedFace],
        names: &[TopoName],
    ) -> bool {
        if place(old).is_none() {
            return false;
        }
        let mut now = HashMap::new();
        for face in faces {
            let Some(number) = self.taken(old, face, new) else {
                return false;
            };
            now.insert(face.number, number);
        }
        // A face of `old` where it is now; None for another's, or a piece.
        let moved = |face: &FaceName| {
            let number = number_of(face, feature)?;
            Some(import_face(feature, *now.get(&number)?))
        };
        names.iter().all(|name| {
            let parts = Parts::of(name);
            let edges = parts.edges.iter().all(|edge| {
                let [a, b] = edge.faces();
                match (moved(a), moved(b)) {
                    (Some(to_a), Some(to_b)) => {
                        self.same_edge(old, edge, new, &EdgeName::new(to_a, to_b))
                    }
                    // An edge with a feature of this design: that feature
                    // makes it, or fails.
                    _ => true,
                }
            });
            edges
                && parts.vertices.iter().all(|vertex| {
                    let to: Option<Vec<FaceName>> = vertex.faces().iter().map(moved).collect();
                    let Some(to) = to.and_then(VertexName::new) else {
                        return true;
                    };
                    let to = match vertex.index {
                        Some(k) => to.with_index(k),
                        None => to,
                    };
                    self.kernel.vertex_point(&new.shape, &to).is_ok()
                })
        })
    }

    /// Whether the edge `was` of `old` is there as `now` (the name without
    /// its number) in `new`: as many edges between the two faces, and the
    /// same curve.
    fn same_edge(
        &self,
        old: &LinkedBody<K::Shape>,
        was: &EdgeName,
        new: &LinkedBody<K::Shape>,
        now: &EdgeName,
    ) -> bool {
        let (before, after) = (self.edges_of(false, old), self.edges_of(true, new));
        let (Some(before), Some(after)) = (before.get(&between(was)), after.get(&between(now)))
        else {
            return false;
        };
        if before.len() != after.len() {
            return false;
        }
        let (before, after) = (
            self.curve_types(&old.shape, before),
            self.curve_types(&new.shape, after),
        );
        match was.index {
            Some(_) => {
                let curve = curve_at(&before, was.index);
                curve.is_some() && curve == curve_at(&after, was.index)
            }
            None => curves(&before) == curves(&after),
        }
    }

    /// The edges of a shape by their numbers, each with the type of its
    /// curve: a hole's rim is a circle also where a rebuilt sheet stores it
    /// as a spline.
    fn curve_types(&self, shape: &K::Shape, edges: &[Listed]) -> Vec<(Option<u32>, String)> {
        let mut types: Vec<(Option<u32>, String)> =
            edges.iter().map(|e| (e.index, e.curve.clone())).collect();
        let stored: Vec<usize> = (0..edges.len())
            .filter(|i| !matches!(edges[*i].curve.as_str(), "line" | "circle"))
            .collect();
        if stored.is_empty() {
            return types;
        }
        let places: Vec<usize> = stored.iter().map(|i| edges[*i].at).collect();
        if let Ok(found) = self.kernel.recognised_edge_geometries(shape, &places)
            && found.len() == stored.len()
        {
            for (i, curve) in stored.into_iter().zip(found) {
                curve.kind().clone_into(&mut types[i].1);
            }
        }
        types
    }

    /// The edges of a body as the kernel lists them (none where it cannot:
    /// an edge that is not seen is not followed).
    fn edges_of(&self, after: bool, body: &LinkedBody<K::Shape>) -> Rc<Edges> {
        if let Some(known) = self.edges.borrow().get(&(after, body.uid)) {
            return Rc::clone(known);
        }
        let mut edges = Edges::new();
        let listed = self.kernel.edges(&body.shape).unwrap_or_default();
        for (at, info) in listed.into_iter().enumerate() {
            if let Some(edge) = info.name.and_then(|n| n.parse::<EdgeName>().ok()) {
                edges.entry(between(&edge)).or_default().push(Listed {
                    index: edge.index,
                    curve: info.curve,
                    at,
                });
            }
        }
        let edges = Rc::new(edges);
        self.edges
            .borrow_mut()
            .insert((after, body.uid), Rc::clone(&edges));
        edges
    }

    /// The new body that took the place of `old`, which went, as a whole:
    /// the only one with any of the names only `old` had, when it is new
    /// and has none that only another body that went had.
    fn successor(&self, changed: &Changed<K::Shape>, old: &LinkedBody<K::Shape>) -> Option<usize> {
        if let Some(known) = self.successors.borrow().get(&old.uid) {
            return *known;
        }
        let own = own_names(changed, old);
        let mut with = changed
            .new
            .iter()
            .enumerate()
            .filter(|(_, new)| beside(old, new) && has_any(new, &own));
        let found = match (with.next(), with.next()) {
            (Some((k, new)), None) if gained(changed, new) => {
                let others = changed.old.iter().any(|other| {
                    other.uid != old.uid
                        && self.replaced.contains_key(&other.uid)
                        && beside(other, old)
                        && has_any(new, &own_names(changed, other))
                });
                (!others).then_some(k)
            }
            _ => None,
        };
        self.successors.borrow_mut().insert(old.uid, found);
        found
    }

    /// Why none of the bodies `open` (by their places in `Changed::new`)
    /// holds the pick of `faces` of `old` and the edges and vertices `names`
    /// between them.
    fn loss(
        &self,
        changed: &Changed<K::Shape>,
        old: &LinkedBody<K::Shape>,
        open: &[usize],
        faces: &[&LinkedFace],
        names: &[TopoName],
    ) -> Loss {
        // Faces whose names tell nothing: nothing says that they are gone.
        let told = |face: &&LinkedFace| {
            let mut names = face.names.iter();
            names.any(|n| old.by_name.get(n).is_some_and(|found| found.len() == 1))
        };
        if !faces.iter().all(told) {
            let new = open.iter().any(|k| gained(changed, &changed.new[*k]));
            return if new { Loss::Owner } else { Loss::Body };
        }
        let every: Vec<&String> = old.by_name.keys().collect();
        let near: Vec<&LinkedBody<K::Shape>> = open
            .iter()
            .map(|k| &changed.new[*k])
            .filter(|new| {
                has_any(new, &every)
                    || faces
                        .iter()
                        .any(|face| !self.pieces(old, face, new).is_empty())
            })
            .collect();
        if near.is_empty() {
            return Loss::Body;
        }
        let missing: Vec<&LinkedFace> = faces
            .iter()
            .copied()
            .filter(|face| {
                near.iter()
                    .all(|new| self.pieces(old, face, new).is_empty())
            })
            .collect();
        if !missing.is_empty() {
            // One of its make elsewhere may be it, moved as its name was
            // given anew: not said to be gone.
            let unclear = missing.iter().all(|face| {
                near.iter()
                    .any(|new| new.faces.iter().any(|now| alike(face, now)))
            });
            return if unclear { Loss::Owner } else { Loss::Face };
        }
        let whole = near.iter().any(|new| {
            faces
                .iter()
                .all(|face| self.taken(old, face, new).is_some())
        });
        if !whole {
            return Loss::Owner;
        }
        if names.iter().all(|name| matches!(name, TopoName::Vertex(_))) {
            Loss::Vertex
        } else {
            Loss::Edge
        }
    }
}

/// An edge's two faces: its name without its number.
fn between(edge: &EdgeName) -> String {
    let [a, b] = edge.faces();
    EdgeName::new(a.clone(), b.clone()).to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::Numbering;
    use super::*;
    use crate::datum::SurfaceGeometry;
    use crate::ids::ComponentUid;
    use crate::testing::{MockKernel, MockShape};

    const FEATURE: FeatureUid = FeatureUid(3);
    const TOP: &str = "F2:end(r{c1})";
    const SIDE: &str = "F2:side(c1[c4,c2])";
    const HOLE: &str = "F5:side(c1)";
    const OTHER_HOLE: &str = "F5:side(c2)";

    /// Face `number` of the linked base feature.
    fn face(number: u32) -> FaceName {
        import_face(FEATURE, number)
    }

    fn edge(a: u32, b: u32) -> String {
        EdgeName::new(face(a), face(b)).to_string()
    }

    fn marked(number: u32) -> FaceName {
        FaceName::replaced(FEATURE, face(number))
    }

    /// Body `index` of the linked feature, from the design's body `source`:
    /// its faces, numbered from `first`, by their names there (a hole's is
    /// round), and the pairs of them that meet, by their places.
    fn body(
        index: u32,
        source: &str,
        first: u32,
        names: &[&str],
        meet: &[(u32, u32)],
    ) -> LinkedBody<MockShape> {
        let faces: Vec<LinkedFace> = (first..)
            .zip(names)
            .map(|(number, name)| LinkedFace {
                number,
                surface: if [HOLE, OTHER_HOLE].contains(name) {
                    SurfaceGeometry::Cylinder {
                        origin: [0.0; 3],
                        axis: [0.0, 0.0, 1.0],
                        radius: 3.0,
                    }
                } else {
                    SurfaceGeometry::Plane {
                        origin: [0.0; 3],
                        normal: [0.0, 0.0, 1.0],
                    }
                },
                points: Vec::new(),
                names: vec![(*name).to_owned()],
            })
            .collect();
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        for face in &faces {
            for name in &face.names {
                by_name.entry(name.clone()).or_default().push(face.number);
            }
        }
        LinkedBody {
            uid: BodyUid::new(FEATURE, index),
            shape: MockShape {
                history: String::new(),
                faces: faces.iter().map(|f| face(f.number)).collect(),
                edges: meet
                    .iter()
                    .map(|(a, b)| (face(first + a), face(first + b)))
                    .collect(),
                bounds: None,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            numbering: Numbering::of(&faces),
            faces,
            first,
            source: Some(source.to_owned()),
            by_name,
        }
    }

    /// The plate with its hole, from `source`: the top, a side, the hole.
    fn plate(index: u32, source: &str, first: u32) -> LinkedBody<MockShape> {
        body(index, source, first, &[TOP, SIDE, HOLE], &[(0, 1), (0, 2)])
    }

    /// `value` after its bodies `old` became `new`, and what became of what
    /// it no longer finds.
    fn followed(
        old: Vec<LinkedBody<MockShape>>,
        new: Vec<LinkedBody<MockShape>>,
        value: Value,
    ) -> (Value, Vec<Loss>) {
        followed_with(&MockKernel::default(), old, new, value)
    }

    fn followed_with(
        kernel: &MockKernel,
        old: Vec<LinkedBody<MockShape>>,
        new: Vec<LinkedBody<MockShape>>,
        value: Value,
    ) -> (Value, Vec<Loss>) {
        let changed = Changed {
            component: ComponentUid(1),
            old,
            new,
        };
        let following = Following::new(kernel, BTreeMap::from([(FEATURE, changed)]));
        let mut value = value;
        following.rename(&mut value);
        let gone = following
            .gone
            .borrow()
            .iter()
            .map(|(_, why)| *why)
            .collect();
        (value, gone)
    }

    /// A pick on the hole's rim of a body whose first face is `first`.
    fn rim(body: &str, first: u32) -> Value {
        json!({"body": body, "edge": edge(first, first + 2)})
    }

    /// The top with round holes through it, each wall by its name in the
    /// source and where its axis is along x, measured by `kernel`.
    fn holed(
        kernel: &MockKernel,
        index: u32,
        source: &str,
        first: u32,
        holes: &[(&str, f64)],
    ) -> LinkedBody<MockShape> {
        let names: Vec<&str> = std::iter::once(TOP)
            .chain(holes.iter().map(|(name, _)| *name))
            .collect();
        let meet: Vec<(u32, u32)> = (1..names.len() as u32).map(|i| (0, i)).collect();
        let mut made = body(index, source, first, &names, &meet);
        kernel.cylinder_points.set(true);
        for (wall, (_, x)) in made.faces.iter_mut().skip(1).zip(holes) {
            wall.surface = SurfaceGeometry::Cylinder {
                origin: [*x, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 3.0,
            };
            wall.points = vec![[x + 3.0, 0.0, 1.0], [x - 3.0, 0.0, 1.0]];
            kernel
                .surfaces
                .borrow_mut()
                .insert(face(wall.number).to_string(), wall.surface.clone());
        }
        made
    }

    const WALL_0: &str = "F2:sheet_side0(F5:sheet_curve(0))";
    const WALL_1: &str = "F2:sheet_side0(F5:sheet_curve(1))";

    #[test]
    fn a_rebuilt_sheet_gives_the_same_faces_other_names() {
        assert!(same_make("F3:sheet_front(0)#1", "F3:sheet_front(0)"));
        assert!(same_make("F5:side0", WALL_0));
        assert!(same_make(WALL_1, "F5:side0"));
        assert!(same_make(WALL_0, WALL_1));
        // Another feature's hole, another side of the sheet, another curve
        // of one sketch, the sheet's own side.
        assert!(!same_make("F6:side0", WALL_0));
        assert!(!same_make("F3:sheet_front(0)", "F3:sheet_back(0)"));
        assert!(!same_make(HOLE, OTHER_HOLE));
        assert!(!same_make(
            "F2:sheet_side0(F1:sheet_curve(c1[c4,c2]))",
            "F2:sheet_side0(F2:sheet_curve(1))"
        ));
    }

    #[test]
    fn a_hole_whose_name_was_given_anew_is_found_where_it_is() {
        // Two holes of one feature and size: the curves' numbers run the
        // other way round, and there and back each stays the hole it is.
        let cut = [("F5:side0", 0.0), ("F5:side1", 10.0)];
        let sheet = [(WALL_1, 0.0), (WALL_0, 10.0)];
        for (was, is) in [(&cut, &sheet), (&sheet, &cut)] {
            let kernel = MockKernel::default();
            let (value, gone) = followed_with(
                &kernel,
                vec![holed(&kernel, 0, "F6.b0", 0, was)],
                vec![holed(&kernel, 1, "F7.b0", 3, is)],
                json!({"body": "F3.b0", "edges": [edge(0, 1), edge(0, 2)]}),
            );
            assert_eq!(
                value,
                json!({"body": "F3.b1", "edges": [edge(3, 4), edge(3, 5)]})
            );
            assert_eq!(gone, []);
        }
        // One hole gone: the other has its number now, and is not it.
        let lost = EdgeName::new(marked(0), marked(1)).to_string();
        for (pick, expected, why) in [
            (
                edge(0, 1),
                json!({"body": "F3.b0", "edge": lost}),
                vec![Loss::Owner],
            ),
            (
                edge(0, 2),
                json!({"body": "F3.b1", "edge": edge(3, 4)}),
                vec![],
            ),
        ] {
            let kernel = MockKernel::default();
            let (value, gone) = followed_with(
                &kernel,
                vec![holed(
                    &kernel,
                    0,
                    "F6.b0",
                    0,
                    &[(WALL_0, 0.0), (WALL_1, 10.0)],
                )],
                vec![holed(&kernel, 1, "F7.b0", 3, &[(WALL_0, 10.0)])],
                json!({"body": "F3.b0", "edge": pick}),
            );
            assert_eq!((value, gone), (expected, why));
        }
        // The only hole its feature made is known by the name where it moved.
        let kernel = MockKernel::default();
        let (value, gone) = followed_with(
            &kernel,
            vec![holed(&kernel, 0, "F6.b0", 0, &[(WALL_0, 0.0)])],
            vec![holed(&kernel, 1, "F7.b0", 3, &[(WALL_0, 10.0)])],
            json!({"body": "F3.b0", "edge": edge(0, 1)}),
        );
        assert_eq!(value, json!({"body": "F3.b1", "edge": edge(3, 4)}));
        assert_eq!(gone, []);
    }

    #[test]
    fn what_is_kept_by_the_body_goes_with_its_picks() {
        let axis = |body: &str, face: &FaceName| {
            json!({"definition": {"face": {"body": body, "face": face.to_string()}},
                   "links": {body: {"source": "O1"}}})
        };
        let (value, gone) = followed(
            vec![plate(0, "F6.b0", 0)],
            vec![plate(1, "F7.b0", 0)],
            axis("F3.b0", &face(2)),
        );
        assert_eq!((value, gone), (axis("F3.b1", &face(2)), vec![]));
        // It stays with a pick that is on none for certain.
        let (value, gone) = followed(
            vec![plate(0, "F6.b0", 0)],
            vec![plate(1, "F7.b0", 0), plate(2, "F8.b0", 3)],
            axis("F3.b0", &face(2)),
        );
        assert_eq!(
            (value, gone),
            (axis("F3.b0", &marked(2)), vec![Loss::Owner])
        );
    }

    #[test]
    fn a_pick_goes_with_its_body_when_the_body_s_id_changed() {
        // The offcut keeps its id, the plate is the Sheet Cut's piece now.
        let offcut = |index| body(index, "F2.b0", 0, &[TOP], &[]);
        let (value, gone) = followed(
            vec![offcut(0), plate(1, "F6.b0", 1)],
            vec![offcut(0), plate(2, "F7.b0", 1)],
            json!({"a": {"geometry": rim("F3.b1", 1)}, "tools": ["F3.b1"],
                   "b": {"geometry": {"body": "F3.b0", "face": "F3:import(0)"}}}),
        );
        // The faces have the same numbers: only the body's id changed.
        assert_eq!(
            value,
            json!({"a": {"geometry": rim("F3.b2", 1)}, "tools": ["F3.b2"],
                   "b": {"geometry": {"body": "F3.b0", "face": "F3:import(0)"}}})
        );
        assert_eq!(gone, []);

        // Other numbers too, in a list of edges and in a name made from a
        // face of the body, which names no body.
        let (value, gone) = followed(
            vec![plate(0, "F6.b0", 0)],
            vec![offcut(1), plate(2, "F7.b0", 4)],
            json!({"body": "F3.b0", "edges": [edge(0, 2), edge(0, 1)],
                   "face": "F20:inst1(F3:import(2))"}),
        );
        assert_eq!(
            value,
            json!({"body": "F3.b2", "edges": [edge(4, 6), edge(4, 5)],
                   "face": "F20:inst1(F3:import(6))"})
        );
        assert_eq!(gone, []);
    }

    #[test]
    fn a_pick_stays_in_the_occurrence_of_the_source_it_was_in() {
        // Two placements of one part, the same names in both, listed the
        // other way round now.
        let (value, gone) = followed(
            vec![plate(0, "O2/F6.b0", 0), plate(1, "O3/F6.b0", 3)],
            vec![plate(2, "O3/F7.b0", 0), plate(3, "O2/F7.b0", 3)],
            json!([rim("F3.b0", 0), rim("F3.b1", 3)]),
        );
        assert_eq!(value, json!([rim("F3.b3", 3), rim("F3.b2", 0)]));
        assert_eq!(gone, []);
        // The one placement gone: never the other's hole.
        let (value, gone) = followed(
            vec![plate(0, "O2/F6.b0", 0), plate(1, "O3/F6.b0", 3)],
            vec![plate(2, "O3/F7.b0", 0)],
            rim("F3.b0", 0),
        );
        assert_eq!(value["body"], "F3.b0");
        assert!(value["edge"].as_str().unwrap().contains(":replaced("));
        assert_eq!(gone, [Loss::Body]);
    }

    #[test]
    fn a_hole_that_is_gone_is_never_taken_for_its_neighbour() {
        // The other hole of the same size is still there. The body is told
        // by the rest of it, so the pick is on it, without the face.
        let names = [TOP, SIDE, HOLE, OTHER_HOLE];
        let meet = [(0, 1), (0, 2), (0, 3)];
        let old = || vec![body(0, "F6.b0", 0, &names, &meet)];
        let new = || {
            vec![body(
                1,
                "F7.b0",
                0,
                &[TOP, SIDE, OTHER_HOLE],
                &[(0, 1), (0, 2)],
            )]
        };
        let (value, gone) = followed(old(), new(), rim("F3.b0", 0));
        let lost = EdgeName::new(marked(0), marked(2)).to_string();
        assert_eq!(value, json!({"body": "F3.b1", "edge": lost}));
        assert_eq!(gone, [Loss::Face]);
        // Of several edges only that one is lost.
        let (value, gone) = followed(
            old(),
            new(),
            json!({"body": "F3.b0", "edges": [edge(0, 3), edge(0, 2)]}),
        );
        assert_eq!(value, json!({"body": "F3.b1", "edges": [edge(0, 2), lost]}));
        assert_eq!(gone, [Loss::Face]);
    }

    #[test]
    fn an_edge_its_two_faces_no_longer_make_is_lost() {
        // Both faces are there, and do not meet, or meet twice.
        for meet in [&[(0, 1)][..], &[(0, 1), (0, 2), (0, 2)][..]] {
            let (value, gone) = followed(
                vec![plate(0, "F6.b0", 0)],
                vec![body(1, "F7.b0", 0, &[TOP, SIDE, HOLE], meet)],
                rim("F3.b0", 0),
            );
            let lost = EdgeName::new(marked(0), marked(2)).to_string();
            assert_eq!(value, json!({"body": "F3.b1", "edge": lost}));
            assert_eq!(gone, [Loss::Edge]);
        }
    }

    #[test]
    fn a_pick_that_several_bodies_hold_is_on_none_for_certain() {
        // Two bodies have the hole now, one of them its rim in two arcs, or
        // two had it before.
        let names = [TOP, SIDE, HOLE];
        let arcs = [(0, 1), (0, 2), (0, 2)];
        for (old, new) in [
            (
                vec![plate(0, "F6.b0", 0)],
                vec![plate(1, "F7.b0", 0), plate(2, "F8.b0", 3)],
            ),
            (
                vec![plate(0, "F6.b0", 0)],
                vec![plate(1, "F7.b0", 0), body(2, "F8.b0", 3, &names, &arcs)],
            ),
            (
                vec![plate(0, "F6.b0", 0), plate(1, "F6.b1", 3)],
                vec![plate(2, "F7.b0", 0)],
            ),
        ] {
            let (value, gone) = followed(old, new, rim("F3.b0", 0));
            let lost = EdgeName::new(marked(0), marked(2)).to_string();
            assert_eq!(value, json!({"body": "F3.b0", "edge": lost}));
            assert_eq!(gone, [Loss::Owner]);
        }
        // Its body stays and the hole is on a new one: not said to be gone.
        let (value, gone) = followed(
            vec![plate(0, "F2.b0", 0)],
            vec![
                body(0, "F2.b0", 0, &[TOP, SIDE], &[(0, 1)]),
                body(1, "F7.b0", 2, &[TOP, HOLE], &[(0, 1)]),
            ],
            rim("F3.b0", 0),
        );
        let lost = EdgeName::new(face(0), marked(2)).to_string();
        assert_eq!(value, json!({"body": "F3.b0", "edge": lost}));
        assert_eq!(gone, [Loss::Owner]);
        // The half that stays keeps its own top: not that of the half that
        // went, which is no longer there.
        let half = |index, source: &str, first| body(index, source, first, &[TOP], &[]);
        let (value, gone) = followed(
            vec![half(0, "F2.b0", 0), half(1, "F6.b0", 1)],
            vec![half(0, "F2.b0", 0)],
            json!({"body": "F3.b1", "face": "F3:import(1)"}),
        );
        assert_eq!(
            value,
            json!({"body": "F3.b1", "face": marked(1).to_string()})
        );
        assert_eq!(gone, [Loss::Body]);
    }

    /// Walls by their names in the source, each with its axis along x.
    type Walls<'a> = &'a [(&'a str, f64)];

    #[test]
    fn a_wall_named_by_a_number_is_told_by_its_place_on_a_body_that_stayed() {
        // A flange's sides, a converted body's outline and a joined copy's
        // curves, each in a panel of its own feature.
        const SIDE_1: &str = "F4:sheet_side0(F4:sheet_curve(51))";
        const SIDE_3: &str = "F4:sheet_side0(F4:sheet_curve(53))";
        const OUTLINE_4: &str = "F2:sheet_side0(F2:sheet_curve(1000004))";
        const OUTLINE_5: &str = "F2:sheet_side0(F2:sheet_curve(1000005))";
        const COPY_A: &str = "F6:sheet_side100007(F6:sheet_curve(700000001))";
        const COPY_B: &str = "F6:sheet_side100007(F6:sheet_curve(900000002))";
        // The walls before and after (from face 11 on), and where each of
        // those before is now, None for one marked as gone.
        let two: Walls = &[(WALL_0, 0.0), (WALL_1, 10.0)];
        let cases: [(Walls, Walls, &[Option<u32>]); 12] = [
            // The first hole deleted, which gives its number to the second;
            // the second deleted.
            (two, &[(WALL_0, 10.0)], &[None, Some(11)]),
            (two, &[(WALL_0, 0.0)], &[Some(11), None]),
            // One deleted and the other moved: nothing tells which.
            (two, &[(WALL_0, 20.0)], &[None, None]),
            // One moved, the other where it was; both moved.
            (two, &[(WALL_0, 0.0), (WALL_1, 20.0)], &[Some(11), Some(12)]),
            (two, &[(WALL_0, 20.0), (WALL_1, 30.0)], &[None, None]),
            // The only one its feature made, moved with the side of a
            // widened board, under its number or another.
            (&[(WALL_1, 0.0)], &[(WALL_1, 20.0)], &[Some(11)]),
            (&[(WALL_1, 0.0)], &[(WALL_0, 20.0)], &[Some(11)]),
            // Cut before a sheet feature rebuilt the sheet.
            (&[("F5:side0", 0.0)], &[(WALL_0, 20.0)], &[Some(11)]),
            // A flange's sides have numbers of their own, moved or not.
            (
                &[(SIDE_1, 0.0), (SIDE_3, 10.0)],
                &[(SIDE_1, 20.0), (SIDE_3, 30.0)],
                &[Some(11), Some(12)],
            ),
            // A converted body's only count; a copy's are of both kinds.
            (
                &[(OUTLINE_4, 0.0), (OUTLINE_5, 10.0)],
                &[(OUTLINE_4, 20.0), (OUTLINE_5, 30.0)],
                &[None, None],
            ),
            (
                &[(COPY_A, 0.0), (COPY_B, 10.0)],
                &[(COPY_A, 20.0), (COPY_B, 30.0)],
                &[Some(11), Some(12)],
            ),
            (
                &[(COPY_A, 0.0), (COPY_B, 10.0)],
                &[(COPY_A, 10.0)],
                &[None, Some(11)],
            ),
        ];
        for (was, is, expected) in cases {
            let kernel = MockKernel::default();
            let numbers = 1..=was.len() as u32;
            let picks: Vec<String> = numbers.clone().map(|n| face(n).to_string()).collect();
            let (value, gone) = followed_with(
                &kernel,
                vec![holed(&kernel, 0, "F2.b0", 0, was)],
                vec![holed(&kernel, 0, "F2.b0", 10, is)],
                json!({"body": "F3.b0", "faces": picks}),
            );
            let now: Vec<String> = numbers
                .zip(expected)
                .map(|(n, k)| k.map_or_else(|| marked(n), face).to_string())
                .collect();
            assert_eq!(
                value,
                json!({"body": "F3.b0", "faces": now}),
                "{was:?} to {is:?}"
            );
            // A hole is said to be gone only where none can be it.
            if gone.contains(&Loss::Face) {
                assert!(is.len() == 1 && is[0].1 <= 10.0, "{was:?} to {is:?}");
            }
            assert_eq!(gone.is_empty(), !expected.contains(&None));
        }
    }
}
