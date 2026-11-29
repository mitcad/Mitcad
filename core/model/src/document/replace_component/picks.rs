// SPDX-License-Identifier: MIT
//! The picks of features other than joints, constraints, bound lengths and
//! motion links on the replaced component's geometry (mitcad#2677): a
//! sketch's plane and projections, a derive's bodies, construction
//! geometry, a combine's or split's tools, a move's points, and the other
//! features that see another component through a link
//! ([`crate::links::OccurrenceLink`]) or an occurrence path.
//!
//! Such picks sit in many places of many definitions, so they are found in
//! a definition's JSON form, as `save_component` renames a saved
//! component's references: a body (`F3.b0`), a face, edge or vertex
//! (`F3:import(4)`, with the body of its object, `{"body": "F3.b0",
//! "face": …}`), or a feature (a sketch's curve, construction geometry, a
//! mount frame: `F4`, `F4/c2`, `F3:mount(slot)`) of the replaced component
//! or of a component inside it. Each is seen through the nearest of:
//!
//! - its object's `link` (a projection's, a combine tool's, a seat's) or
//!   `occurrence` (a pattern point's);
//! - the link or occurrence beside its field (`plane` and `plane_link`, a
//!   move's `from` and `from_occurrence`);
//! - the link its body or feature has in a map of links (`links`,
//!   `tool_links`, `object_links`, `body_links`, `datum_links`);
//! - else the feature's links and occurrence paths together, when those
//!   that lead into the component all go through a replaced occurrence.
//!
//! A pick seen through a replaced occurrence is re-pointed (the parent
//! module matches its face, edge or vertex by name, else by place, and
//! maps its body and feature by the feature map); one through an
//! occurrence that keeps the old component (This one) stays as it is.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Map, Value};

use super::{Element, ReplaceMatch};
use crate::assembly::Assembly;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::topo::TopoName;

/// How a pick reaches the replaced component's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Through {
    /// Through a replaced occurrence: the replacement's geometry now.
    Replaced,
    /// Through a replaced occurrence into a component inside the old one,
    /// which the replacement does not have.
    Inside,
}

/// What a pick names.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Picked {
    Body(BodyUid),
    /// A face, edge or vertex, with the body its object names, if any.
    Element {
        body: Option<BodyUid>,
        element: Element,
    },
    Feature(FeatureUid),
}

/// A pick of the replaced component's geometry in a definition.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pick {
    /// The definition's field it is in (`projections 1`, `plane`).
    pub slot: String,
    /// Its text as the definition has it.
    pub text: String,
    pub picked: Picked,
    pub through: Through,
}

/// The occurrences replaced and the features of the old component (and of
/// those inside it).
pub(super) struct Scope<'a> {
    pub assembly: &'a Assembly,
    pub replaced: &'a BTreeSet<OccurrenceUid>,
    /// The old component's own features.
    pub own: &'a BTreeSet<FeatureUid>,
    /// The features of the components inside it.
    pub inside: &'a BTreeSet<FeatureUid>,
    /// The old component and the components inside it.
    pub subtree: &'a BTreeSet<ComponentUid>,
}

impl Scope<'_> {
    fn ours(&self, feature: &FeatureUid) -> bool {
        self.own.contains(feature) || self.inside.contains(feature)
    }
}

/// Where an occurrence path leads, for the picks seen through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    /// It ends at a replaced occurrence.
    Replaced,
    /// It goes through one, deeper.
    Inside,
    /// It leads into the old component through an occurrence that keeps
    /// it.
    Kept,
    /// Elsewhere.
    Other,
}

/// What the scan found in a definition: its picks, the bodies keyed in its
/// maps of links, and whether a pick could not be told apart.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub picks: Vec<Pick>,
    /// The bodies of the old component its maps of links key, each with
    /// how it is seen.
    pub keyed: Vec<(BodyUid, Through)>,
    /// The features of the old component its maps of links key.
    pub keyed_features: Vec<(FeatureUid, Through)>,
    /// A pick of the old component without a link or occurrence of its
    /// own, while the feature sees the component both through a replaced
    /// occurrence and through one that keeps it.
    pub ambiguous: bool,
}

/// Where a face, edge or vertex pick lands: its body and text on the
/// replacement and how it matched (None: marked).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Landed {
    pub body: BodyUid,
    pub text: String,
    pub matched: Option<ReplaceMatch>,
}

/// The key of a face, edge or vertex pick: its object's body (None: the
/// object names none), its text and how it is seen.
pub(super) type ElementKey = (Option<BodyUid>, String, Through);

/// Where every pick goes, worked out by the parent module.
#[derive(Debug, Default)]
pub(super) struct Outcomes {
    pub elements: HashMap<ElementKey, Landed>,
    pub bodies: HashMap<(BodyUid, Through), BodyUid>,
    pub features: HashMap<(FeatureUid, Through), FeatureUid>,
}

/// Fields that are texts, not references (as `save_component`'s).
const TEXTS: [&str; 4] = ["name", "text", "font", "brep"];

fn path_of(text: &str) -> Option<Vec<OccurrenceUid>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    text.split('/')
        .map(|part| part.trim().parse::<OccurrenceUid>().ok())
        .collect()
}

/// A link (`{"source": "O1/O4", "target": "O2"}`).
fn is_link(map: &Map<String, Value>) -> bool {
    !map.is_empty()
        && map.iter().all(|(key, value)| {
            (key == "source" || key == "target") && value.as_str().and_then(path_of).is_some()
        })
}

fn link_source(value: &Value) -> Option<Vec<OccurrenceUid>> {
    let map = value.as_object().filter(|m| is_link(m))?;
    Some(
        map.get("source")
            .and_then(Value::as_str)
            .and_then(path_of)
            .unwrap_or_default(),
    )
}

/// A map of links by body or by feature (`{"F3.b0": {"source": "O1"}}`).
fn is_link_map(map: &Map<String, Value>) -> bool {
    !map.is_empty()
        && map.iter().all(|(key, value)| {
            (key.parse::<BodyUid>().is_ok() || key.parse::<FeatureUid>().is_ok())
                && value.as_object().is_some_and(is_link)
        })
}

/// The path of a field: the link or occurrence beside it.
fn beside(map: &Map<String, Value>, key: &str) -> Option<Vec<OccurrenceUid>> {
    if let Some(link) = map.get(&format!("{key}_link")) {
        return link_source(link);
    }
    map.get(&format!("{key}_occurrence"))
        .and_then(Value::as_str)
        .and_then(path_of)
}

/// The path of an object: its own link or occurrence.
fn own_path(map: &Map<String, Value>) -> Option<Vec<OccurrenceUid>> {
    if let Some(link) = map.get("link") {
        return link_source(link);
    }
    map.get("occurrence")
        .and_then(Value::as_str)
        .and_then(path_of)
}

fn skipped(key: &str) -> bool {
    TEXTS.contains(&key)
        || key == "link"
        || key == "occurrence"
        || key.ends_with("_link")
        || key.ends_with("_occurrence")
}

/// A top-level field's name for people: `plane`, `projections 2`.
fn slot_name(key: &str, item: Option<usize>) -> String {
    let key = key.replace('_', " ");
    match item {
        Some(i) => format!("{key} {}", i + 1),
        None => key,
    }
}

/// The slot of a field: the object's (`slot`) below the top level, else
/// the field's own.
fn slot_of(slot: Option<&str>, key: &str, item: Option<usize>) -> String {
    slot.map_or_else(|| slot_name(key, item), str::to_owned)
}

/// Bodies a body became in one definition.
type Moves = BTreeMap<BodyUid, BTreeSet<BodyUid>>;

/// One definition's picks, read and re-pointed.
pub(super) struct Picks<'a> {
    scope: &'a Scope<'a>,
    /// The paths of the maps of links by body.
    body_links: BTreeMap<BodyUid, Path>,
    /// The paths of the maps of links by feature.
    feature_links: BTreeMap<FeatureUid, Path>,
    /// How a pick without a path of its own is seen; Err: it cannot be
    /// told (see [`Found::ambiguous`]).
    fallback: Result<Option<Path>, ()>,
}

impl<'a> Picks<'a> {
    /// Reads the paths of `value`, a definition's JSON form.
    pub(super) fn new(scope: &'a Scope<'a>, value: &Value) -> Self {
        let mut picks = Self {
            scope,
            body_links: BTreeMap::new(),
            feature_links: BTreeMap::new(),
            fallback: Ok(None),
        };
        let mut paths = Vec::new();
        picks.paths(value, &mut paths);
        let replaced = paths
            .iter()
            .any(|p| matches!(p, Path::Replaced | Path::Inside));
        let kept = paths.contains(&Path::Kept);
        picks.fallback = match (replaced, kept) {
            (true, true) => Err(()),
            (true, false) => Ok(Some(Path::Replaced)),
            (false, true) => Ok(Some(Path::Kept)),
            (false, false) => Ok(None),
        };
        picks
    }

    fn path(&self, path: &[OccurrenceUid]) -> Path {
        match path.iter().position(|o| self.scope.replaced.contains(o)) {
            Some(at) if at + 1 == path.len() => Path::Replaced,
            Some(_) => Path::Inside,
            None => {
                let into = path
                    .last()
                    .and_then(|o| self.scope.assembly.occurrence(*o))
                    .is_some_and(|o| self.scope.subtree.contains(&o.component));
                if into { Path::Kept } else { Path::Other }
            }
        }
    }

    /// Every link and occurrence path of `value`, and the maps of links by
    /// body and by feature.
    fn paths(&mut self, value: &Value, out: &mut Vec<Path>) {
        match value {
            Value::Object(map) => {
                if is_link(map) {
                    if let Some(source) = link_source(value) {
                        out.push(self.path(&source));
                    }
                    return;
                }
                if is_link_map(map) {
                    for (key, link) in map {
                        let path = self.path(&link_source(link).unwrap_or_default());
                        out.push(path);
                        if let Ok(body) = key.parse::<BodyUid>() {
                            self.body_links.insert(body, path);
                        } else if let Ok(feature) = key.parse::<FeatureUid>() {
                            self.feature_links.insert(feature, path);
                        }
                    }
                    return;
                }
                for (key, item) in map {
                    if (key == "occurrence" || key.ends_with("_occurrence"))
                        && let Some(path) = item.as_str().and_then(path_of)
                    {
                        out.push(self.path(&path));
                        continue;
                    }
                    self.paths(item, out);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.paths(item, out);
                }
            }
            _ => {}
        }
    }

    /// What `text` names of the old component or of one inside it (a
    /// parameter's marker, `\u{1}0`, names nothing).
    fn classify(&self, text: &str) -> Option<Picked> {
        if !text.starts_with(['F', 'E', 'V']) {
            return None;
        }
        let ours = |f: &FeatureUid| self.scope.ours(f);
        if let Ok(body) = text.parse::<BodyUid>() {
            return ours(&body.feature).then_some(Picked::Body(body));
        }
        if let Ok(uid) = text.parse::<FeatureUid>() {
            return ours(&uid).then_some(Picked::Feature(uid));
        }
        // A sketch's entity or an Intersection Curve's curve (`F4/c2`).
        if let Some((head, _)) = text.split_once('/')
            && let Ok(uid) = head.parse::<FeatureUid>()
        {
            return ours(&uid).then_some(Picked::Feature(uid));
        }
        let name = text.parse::<TopoName>().ok()?;
        let element = match name {
            // A mount frame names its feature, not a face.
            TopoName::Face(face) if face.role == "mount" => {
                return ours(&face.feature).then_some(Picked::Feature(face.feature));
            }
            TopoName::Face(face) => Element::Face(face),
            TopoName::Edge(edge) => Element::Edge(edge),
            TopoName::Vertex(vertex) => Element::Vertex(vertex),
        };
        let features = element.features();
        (!features.is_empty() && features.iter().all(ours)).then_some(Picked::Element {
            body: None,
            element,
        })
    }

    fn is_inside(&self, picked: &Picked) -> bool {
        let inside = |f: &FeatureUid| self.scope.inside.contains(f);
        match picked {
            Picked::Body(body) => inside(&body.feature),
            Picked::Element { element, .. } => element.features().iter().any(inside),
            Picked::Feature(uid) => inside(uid),
        }
    }

    fn seen(&self, path: Path, picked: &Picked) -> Option<Through> {
        match path {
            Path::Replaced if self.is_inside(picked) => Some(Through::Inside),
            Path::Replaced => Some(Through::Replaced),
            Path::Inside => Some(Through::Inside),
            Path::Kept | Path::Other => None,
        }
    }

    /// How a pick is seen: through `path` (its object's or field's), else
    /// its body's or feature's link, else the feature's paths. Ok(None):
    /// through an occurrence that keeps the component, or none; Err: it
    /// cannot be told.
    fn through(
        &self,
        path: Option<Path>,
        picked: &Picked,
        body: Option<BodyUid>,
    ) -> Result<Option<Through>, ()> {
        let keyed = match picked {
            Picked::Body(b) => self.body_links.get(b),
            Picked::Element { .. } => body.and_then(|b| self.body_links.get(&b)),
            Picked::Feature(uid) => self.feature_links.get(uid),
        };
        let path = match path.or_else(|| keyed.copied()) {
            Some(path) => Some(path),
            None => self.fallback?,
        };
        Ok(path.and_then(|path| self.seen(path, picked)))
    }

    /// The picks of `value`, a definition's JSON form (see the module
    /// documentation).
    pub(super) fn scan(&self, value: &Value) -> Found {
        let mut found = Found::default();
        if let Value::Object(map) = value {
            self.scan_object(map, None, None, &mut found);
        }
        // The bodies and features its maps of links key.
        for (body, path) in &self.body_links {
            if self.scope.ours(&body.feature)
                && let Some(through) = self.seen(*path, &Picked::Body(*body))
            {
                found.keyed.push((*body, through));
            }
        }
        for (feature, path) in &self.feature_links {
            if self.scope.ours(feature)
                && let Some(through) = self.seen(*path, &Picked::Feature(*feature))
            {
                found.keyed_features.push((*feature, through));
            }
        }
        found
    }

    fn scan_value(
        &self,
        value: &Value,
        path: Option<Path>,
        slot: &str,
        body: Option<BodyUid>,
        found: &mut Found,
    ) {
        match value {
            Value::String(text) => {
                self.scan_text(text, path, slot, body, found);
            }
            Value::Array(items) => {
                for item in items {
                    self.scan_value(item, path, slot, body, found);
                }
            }
            Value::Object(map) => self.scan_object(map, path, Some(slot), found),
            _ => {}
        }
    }

    /// Records the pick `text` is, if any; whether it is a face, edge or
    /// vertex of the old component.
    fn scan_text(
        &self,
        text: &str,
        path: Option<Path>,
        slot: &str,
        body: Option<BodyUid>,
        found: &mut Found,
    ) -> bool {
        let Some(mut picked) = self.classify(text) else {
            return false;
        };
        if let Picked::Element { body: b, .. } = &mut picked {
            *b = body;
        }
        let is_element = matches!(picked, Picked::Element { .. });
        match self.through(path, &picked, body) {
            Ok(Some(through)) => found.picks.push(Pick {
                slot: slot.to_owned(),
                text: text.to_owned(),
                picked,
                through,
            }),
            Ok(None) => {}
            Err(()) => found.ambiguous = true,
        }
        is_element
    }

    /// An object's picks; `slot` None for the definition itself, whose
    /// fields are the slots.
    fn scan_object(
        &self,
        map: &Map<String, Value>,
        path: Option<Path>,
        slot: Option<&str>,
        found: &mut Found,
    ) {
        if is_link(map) || is_link_map(map) {
            return;
        }
        let path = own_path(map).map(|p| self.path(&p)).or(path);
        let body = self.object_body(map);
        let mut elements = false;
        for (key, item) in map {
            if skipped(key) || key == "body" {
                continue;
            }
            let path = beside(map, key).map(|p| self.path(&p)).or(path);
            match item {
                Value::String(text) => {
                    elements |= self.scan_text(text, path, &slot_of(slot, key, None), body, found);
                }
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let slot = slot_of(slot, key, Some(i));
                        match item {
                            Value::String(text) => {
                                elements |= self.scan_text(text, path, &slot, body, found);
                            }
                            other => self.scan_value(other, path, &slot, None, found),
                        }
                    }
                }
                other => self.scan_value(other, path, &slot_of(slot, key, None), None, found),
            }
        }
        // A body alone (`{"body": "F3.b0"}`, a tool's).
        if !elements && let Some(text) = map.get("body").and_then(Value::as_str) {
            self.scan_text(text, path, &slot_of(slot, "body", None), None, found);
        }
    }

    /// The body an object names, when it is the old component's or one
    /// inside it.
    fn object_body(&self, map: &Map<String, Value>) -> Option<BodyUid> {
        map.get("body")
            .and_then(Value::as_str)
            .and_then(|t| match self.classify(t) {
                Some(Picked::Body(body)) => Some(body),
                _ => None,
            })
    }

    /// Re-points the picks of `value` as `outcomes` says, shortens the
    /// paths that went into a component inside the old one to the
    /// replaced occurrence, and renames the keys of the maps of links to
    /// the bodies and features they became. Returns whether anything
    /// changed.
    pub(super) fn apply(&self, value: &mut Value, outcomes: &Outcomes) -> bool {
        let mut moves = Moves::new();
        let mut changed = false;
        if let Value::Object(map) = value {
            changed |= self.apply_object(map, None, outcomes, &mut moves);
        }
        changed |= self.fix_links(value, outcomes, &moves);
        changed
    }

    fn apply_value(
        &self,
        value: &mut Value,
        path: Option<Path>,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        match value {
            Value::String(text) => {
                let mut at = Landing::default();
                self.apply_text(text, path, &mut at, outcomes, moves)
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.apply_value(item, path, outcomes, moves);
                }
                changed
            }
            Value::Object(map) => self.apply_object(map, path, outcomes, moves),
            _ => false,
        }
    }

    /// Re-points one text, as [`Picks::scan_text`] read it.
    fn apply_text(
        &self,
        text: &mut String,
        path: Option<Path>,
        at: &mut Landing,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        let Some(mut picked) = self.classify(text) else {
            return false;
        };
        if let Picked::Element { body: b, .. } = &mut picked {
            *b = at.body;
            at.elements = true;
        }
        let Ok(Some(through)) = self.through(path, &picked, at.body) else {
            return false;
        };
        let new = match &picked {
            Picked::Body(old) => {
                let Some(new) = outcomes.bodies.get(&(*old, through)) else {
                    return false;
                };
                moves.entry(*old).or_default().insert(*new);
                new.to_string()
            }
            Picked::Feature(old) => {
                let Some(new) = outcomes.features.get(&(*old, through)) else {
                    return false;
                };
                format!("{new}{}", &text[old.to_string().len()..])
            }
            Picked::Element { element, .. } => {
                let Some(landed) = outcomes.elements.get(&(at.body, text.clone(), through)) else {
                    return false;
                };
                match at.first {
                    // An object with a body has its faces, edges and
                    // vertices on that one body: one that landed on
                    // another is marked on it.
                    Some(first) if at.body.is_some() && first != landed.body => {
                        super::geometry_text(&super::marked(&element.geom_ref(first), first))
                            .unwrap_or_else(|| landed.text.clone())
                    }
                    _ => {
                        at.first.get_or_insert(landed.body);
                        landed.text.clone()
                    }
                }
            }
        };
        if new == *text {
            return false;
        }
        *text = new;
        true
    }

    fn apply_object(
        &self,
        map: &mut Map<String, Value>,
        path: Option<Path>,
        outcomes: &Outcomes,
        moves: &mut Moves,
    ) -> bool {
        if is_link(map) || is_link_map(map) {
            return false;
        }
        let path = own_path(map).map(|p| self.path(&p)).or(path);
        let mut at = Landing {
            body: self.object_body(map),
            ..Landing::default()
        };
        let mut changed = false;
        let keys: Vec<String> = map.keys().cloned().collect();
        for key in keys {
            if skipped(&key) || key == "body" {
                continue;
            }
            let path = beside(map, &key).map(|p| self.path(&p)).or(path);
            let Some(item) = map.get_mut(&key) else {
                continue;
            };
            match item {
                Value::String(text) => {
                    changed |= self.apply_text(text, path, &mut at, outcomes, moves);
                }
                Value::Array(items) => {
                    for item in items {
                        match item {
                            Value::String(text) => {
                                changed |= self.apply_text(text, path, &mut at, outcomes, moves);
                            }
                            other => changed |= self.apply_value(other, path, outcomes, moves),
                        }
                    }
                }
                other => changed |= self.apply_value(other, path, outcomes, moves),
            }
        }
        if let Some(old) = at.body
            && let Some(Value::String(text)) = map.get_mut("body")
        {
            if at.elements {
                // The body its faces, edges or vertices landed on.
                if let Some(new) = at.first
                    && new != old
                {
                    moves.entry(old).or_default().insert(new);
                    *text = new.to_string();
                    changed = true;
                }
            } else {
                let mut alone = Landing::default();
                changed |= self.apply_text(text, path, &mut alone, outcomes, moves);
            }
        }
        changed
    }

    /// Shortens the links and occurrence paths that went through a
    /// replaced occurrence into a component inside it, and renames the
    /// keys of the maps of links to the bodies and features they became.
    fn fix_links(&self, value: &mut Value, outcomes: &Outcomes, moves: &Moves) -> bool {
        match value {
            Value::Object(map) => {
                if is_link(map) {
                    return self.shorten_link(map);
                }
                if is_link_map(map) {
                    return self.rekey(map, outcomes, moves);
                }
                let mut changed = false;
                for (key, item) in map.iter_mut() {
                    if (key == "occurrence" || key.ends_with("_occurrence"))
                        && let Value::String(text) = item
                    {
                        changed |= self.shorten(text);
                        continue;
                    }
                    changed |= self.fix_links(item, outcomes, moves);
                }
                changed
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.fix_links(item, outcomes, moves);
                }
                changed
            }
            _ => false,
        }
    }

    /// An occurrence path into a component inside a replaced occurrence,
    /// cut at the replaced occurrence.
    fn shorten(&self, text: &mut String) -> bool {
        let Some(path) = path_of(text) else {
            return false;
        };
        let Some(at) = path.iter().position(|o| self.scope.replaced.contains(o)) else {
            return false;
        };
        if at + 1 == path.len() {
            return false;
        }
        *text = path[..=at]
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/");
        true
    }

    fn shorten_link(&self, map: &mut Map<String, Value>) -> bool {
        match map.get_mut("source") {
            Some(Value::String(text)) => self.shorten(text),
            _ => false,
        }
    }

    /// The keys of a map of links renamed to the bodies (all of them) or
    /// the feature each became.
    fn rekey(&self, map: &mut Map<String, Value>, outcomes: &Outcomes, moves: &Moves) -> bool {
        let mut changed = false;
        let mut out = Map::new();
        for (key, mut link) in std::mem::take(map) {
            if let Value::Object(fields) = &mut link {
                changed |= self.shorten_link(fields);
            }
            let new: Vec<String> = if let Ok(old) = key.parse::<BodyUid>() {
                let through = self
                    .body_links
                    .get(&old)
                    .and_then(|path| self.seen(*path, &Picked::Body(old)))
                    .filter(|_| self.scope.ours(&old.feature));
                match (through, moves.get(&old)) {
                    (Some(_), Some(bodies)) if !bodies.is_empty() => {
                        bodies.iter().map(ToString::to_string).collect()
                    }
                    (Some(through), _) => outcomes
                        .bodies
                        .get(&(old, through))
                        .map(ToString::to_string)
                        .into_iter()
                        .collect(),
                    (None, _) => Vec::new(),
                }
            } else if let Ok(old) = key.parse::<FeatureUid>() {
                self.feature_links
                    .get(&old)
                    .and_then(|path| self.seen(*path, &Picked::Feature(old)))
                    .filter(|_| self.scope.ours(&old))
                    .and_then(|through| outcomes.features.get(&(old, through)))
                    .map(ToString::to_string)
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            };
            if new.is_empty() {
                out.insert(key, link);
                continue;
            }
            for text in new {
                changed |= text != key;
                out.insert(text, link.clone());
            }
        }
        *map = out;
        changed
    }
}

/// Where an object's faces, edges and vertices landed while it is
/// re-pointed.
#[derive(Debug, Default)]
struct Landing {
    /// The body the object names (of the old component).
    body: Option<BodyUid>,
    /// The body its first face, edge or vertex landed on.
    first: Option<BodyUid>,
    /// It has a face, edge or vertex of the old component.
    elements: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_and_paths_are_read_from_their_json() {
        assert!(is_link(
            json!({"source": "O1/O4", "target": "O2"})
                .as_object()
                .unwrap()
        ));
        assert!(is_link(json!({"source": "O1"}).as_object().unwrap()));
        assert!(!is_link(
            json!({"source": "F3:import(4)", "body": "F3.b0"})
                .as_object()
                .unwrap()
        ));
        assert!(is_link_map(
            json!({"F3.b0": {"source": "O1"}}).as_object().unwrap()
        ));
        assert!(is_link_map(
            json!({"F4": {"source": "O1"}}).as_object().unwrap()
        ));
        assert!(!is_link_map(json!({"F3.b0": "O1"}).as_object().unwrap()));
        assert_eq!(
            path_of("O1/O4"),
            Some(vec![OccurrenceUid(1), OccurrenceUid(4)])
        );
        assert_eq!(path_of(""), Some(Vec::new()));
        assert_eq!(path_of("F3"), None);
        assert_eq!(slot_name("projections", Some(0)), "projections 1");
        assert_eq!(slot_name("tool_links", None), "tool links");
    }
}
