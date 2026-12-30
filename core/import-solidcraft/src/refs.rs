// SPDX-License-Identifier: MIT
//! Faces, edges and vertices by the points the file picks them at.
//!
//! SolidCraft keeps a pick as a point on the face or edge (and a name of
//! its own that it looks up first). The import finds the face or edge of
//! the rebuilt bodies nearest to the point, within [`REACH`] (picks on
//! curved faces lie on the faces' triangles, a little inside the
//! surface), and refers to it by Mitcad's topological name, which follows
//! the face through later edits as SolidCraft's name does.
//!
//! A pick that names no body is looked for on the feature's own
//! component's bodies first. When none of them has a face, edge or vertex
//! within reach of it, it is looked for on the bodies of the other
//! components where their occurrences place them, seen from the feature's
//! component (mitcad#4893): SolidCraft builds a component's construction
//! geometry and sketch planes on the model as that component sees it,
//! every other component's bodies moved into its frame
//! (`construction_state` and `state_in_frame` in its
//! `crates/doc/src/eval.rs`), so a plane or a sketch may stand on another
//! component's face. Such a pick is kept in [`Importer::cross_picks`]: the
//! feature that uses it links the body (an occurrence link, as MitCad's
//! features take geometry of other components, `core/model/src/links.rs`)
//! so it follows that body's edits and its occurrence's moves.
//!
//! A face pick that also has the file's face name, of a face no body of
//! the own component has, is looked for by that name on the other
//! components' bodies first (mitcad#5088, [`Importer::named_face_elsewhere`]):
//! a face of the own component at the same place does not take it.
//!
//! A construction plane, axis or point of another component (a sketch of a
//! component on a plane of the root) is linked the same way: the sketch's
//! `plane_link`, a construction feature's `datum_links`
//! ([`Importer::datum_elsewhere`], mitcad#5088).

use std::collections::BTreeMap;

use mitcad_model::assembly::inverse;
use mitcad_model::datum::PathParameter;
use mitcad_model::{
    BodyUid, ComponentUid, EdgeName, FaceName, FeatureUid, Kernel, OccurrenceUid, Transform,
    VertexName,
};
use serde_json::{Value, json};

use super::Importer;
use mitcad_import_base::geom::distance;

/// How far a pick may lie from the face or edge it picks (mm).
pub(crate) const REACH: f64 = 0.05;

/// A pick taken from a body of another component (mitcad#4893).
#[derive(Debug, Clone)]
pub(crate) struct CrossPick {
    /// The occurrence link a feature keeps for the body
    /// (`{"source": "O1/O4"}`: the path to the body's component; the
    /// feature's own component is seen at its first path).
    pub link: Value,
    /// From the body's component's coordinates into the picking feature's.
    pub to_own: Transform,
}

/// What a search for the face or edge at a pick found.
enum Found {
    /// The body and the face's or edge's name.
    At(BodyUid, String),
    /// None within reach: the nearest one's distance (mm).
    Nearest(f64),
    /// No body had one.
    Nothing,
}

/// A body of another component where one of its occurrences shows it.
struct Elsewhere {
    body: BodyUid,
    /// The occurrences from the root to the body's component.
    path: Vec<OccurrenceUid>,
    /// From the feature's component's coordinates into the body's.
    to_body: Transform,
    /// Back, from the body's component's coordinates into the feature's.
    to_own: Transform,
}

impl Elsewhere {
    fn pick(&self) -> CrossPick {
        let source: Vec<String> = self.path.iter().map(ToString::to_string).collect();
        CrossPick {
            link: json!({"source": source.join("/")}),
            to_own: self.to_own,
        }
    }
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The bodies a pick is looked for on: one by the file's name, else
    /// the component's.
    fn pick_bodies(
        &self,
        component: ComponentUid,
        body: Option<&str>,
    ) -> Result<Vec<BodyUid>, String> {
        match body.filter(|b| !b.is_empty()) {
            Some(name) => Ok(vec![self.body(name)?]),
            None => Ok(self.component_bodies(component)),
        }
    }

    /// The placement of a component in the design (from its coordinates
    /// into the root's), as the file places it at the point of the
    /// timeline being mapped (mitcad#5520, [`super::captures`]).
    pub(crate) fn component_world(&self, component: ComponentUid) -> Transform {
        self.components
            .iter()
            .find(|(_, uid)| **uid == component)
            .map_or(Transform::IDENTITY, |(id, _)| {
                super::transform(&self.poses.world(self.design, *id))
            })
    }

    /// The bodies of the components other than `component`, each where
    /// every occurrence of its component shows it, seen from `component`.
    fn elsewhere(&self, component: ComponentUid) -> Vec<Elsewhere> {
        let own = inverse(&self.component_world(component));
        self.doc
            .instances()
            .into_iter()
            .filter(|i| i.component != component)
            .map(|i| {
                let to_own = own.after(&i.transform);
                Elsewhere {
                    body: i.body,
                    path: i.path,
                    to_body: inverse(&to_own),
                    to_own,
                }
            })
            .collect()
    }

    /// The face, edge or vertex `near` finds nearest to `p`: on the body
    /// the file names, else on the component's bodies, else on the other
    /// components' bodies (mitcad#4893). `near` gives the nearest one of a
    /// shape to a point and its distance.
    fn nearest_at(
        &self,
        component: ComponentUid,
        body: Option<&str>,
        p: [f64; 3],
        near: impl Fn(&K::Shape, [f64; 3]) -> Option<(f64, String)>,
    ) -> Result<Found, String> {
        let mut best: Option<(f64, BodyUid, String)> = None;
        for uid in self.pick_bodies(component, body)? {
            let Some(shape) = self.doc.body_shape(uid) else {
                continue;
            };
            if let Some((d, name)) = near(shape, p)
                && best.as_ref().is_none_or(|(b, ..)| d < *b)
            {
                best = Some((d, uid, name));
            }
        }
        if let Some((d, uid, name)) = &best
            && *d <= REACH
        {
            return Ok(Found::At(*uid, name.clone()));
        }
        let mut nearest = best.as_ref().map(|(d, ..)| *d);
        if body.is_none_or(str::is_empty) {
            let mut other: Option<(f64, usize, String)> = None;
            let elsewhere = self.elsewhere(component);
            for (k, e) in elsewhere.iter().enumerate() {
                let Some(shape) = self.doc.body_shape(e.body) else {
                    continue;
                };
                if let Some((d, name)) = near(shape, e.to_body.apply_point(p))
                    && other.as_ref().is_none_or(|(b, ..)| d < *b)
                {
                    other = Some((d, k, name));
                }
            }
            if let Some((d, k, name)) = other {
                if d <= REACH {
                    let e = &elsewhere[k];
                    self.cross_picks.borrow_mut().insert(e.body, e.pick());
                    return Ok(Found::At(e.body, name));
                }
                nearest = Some(nearest.map_or(d, |n| n.min(d)));
            }
        }
        Ok(nearest.map_or(Found::Nothing, Found::Nearest))
    }

    /// The face of a shape nearest to `q`, and its distance.
    fn nearest_face(&self, shape: &K::Shape, q: [f64; 3]) -> Option<(f64, String)> {
        let kernel = self.doc.kernel();
        let mut best: Option<(f64, String)> = None;
        for face in kernel.faces(shape).ok()? {
            let Some(name) = face.names.first() else {
                continue;
            };
            let Ok(parsed) = name.parse::<FaceName>() else {
                continue;
            };
            let Ok(near) = kernel.face_point_normal(shape, &parsed, q) else {
                continue;
            };
            let d = distance(near.point, q);
            if best.as_ref().is_none_or(|(b, _)| d < *b) {
                best = Some((d, name.clone()));
            }
        }
        best
    }

    /// The face of one body at `p`; None when it has none within reach.
    pub(crate) fn face_of_body_at(&self, body: BodyUid, p: [f64; 3]) -> Option<String> {
        self.nearest_face(self.doc.body_shape(body)?, p)
            .filter(|(d, _)| *d <= REACH)
            .map(|(_, name)| name)
    }

    /// The face nearest to `p`.
    pub(crate) fn face_at(
        &self,
        component: ComponentUid,
        body: Option<&str>,
        p: [f64; 3],
    ) -> Result<(BodyUid, String), String> {
        let found = self.nearest_at(component, body, p, |shape, q| self.nearest_face(shape, q))?;
        if !matches!(found, Found::At(..))
            && let Some(lost) = self.lost_pick(component, body, false)
        {
            return Ok(lost);
        }
        match found {
            Found::At(uid, name) => Ok((uid, name)),
            Found::Nearest(d) => Err(format!("no face at {p:?} (the nearest is {d:.3} mm away)")),
            Found::Nothing => Err(format!("no face at {p:?}: no body")),
        }
    }

    /// The face a SolidCraft face name means on a body of another
    /// component, the one nearest `p` where the occurrences place the
    /// bodies, seen from `component` (mitcad#5088); None when no other
    /// component's body has a face of that name. A face found is kept as a
    /// pick on another component's body, which the feature links.
    ///
    /// A name holds the feature that made the face, and a feature makes
    /// faces only in its own component: a name of another component's
    /// feature says the face is on that component's body also where a body
    /// of the picking component has a face at the same place (two plates of
    /// two components one on the other, an extrude of one running up to the
    /// other's face).
    pub(crate) fn named_face_elsewhere(
        &self,
        component: ComponentUid,
        p: [f64; 3],
        name: &str,
    ) -> Option<(BodyUid, String)> {
        let elsewhere = self.elsewhere(component);
        let mut bodies: Vec<BodyUid> = elsewhere.iter().map(|e| e.body).collect();
        bodies.sort();
        bodies.dedup();
        let candidates = self.named_faces_on(&bodies, name)?;
        if candidates.is_empty() {
            return None;
        }
        let kernel = self.doc.kernel();
        let mut best: Option<(f64, usize, String)> = None;
        for (k, e) in elsewhere.iter().enumerate() {
            let Some(shape) = self.doc.body_shape(e.body) else {
                continue;
            };
            let q = e.to_body.apply_point(p);
            for (_, face) in candidates.iter().filter(|(b, _)| *b == e.body) {
                let Ok(parsed) = face.parse::<FaceName>() else {
                    continue;
                };
                let Ok(near) = kernel.face_point_normal(shape, &parsed, q) else {
                    continue;
                };
                let d = distance(near.point, q);
                if best.as_ref().is_none_or(|(b, ..)| d < *b) {
                    best = Some((d, k, face.clone()));
                }
            }
        }
        let (_, k, face) = best?;
        let e = &elsewhere[k];
        self.cross_picks.borrow_mut().insert(e.body, e.pick());
        Some((e.body, face))
    }

    /// The edge nearest to `p`.
    pub(crate) fn edge_at(
        &self,
        component: ComponentUid,
        body: Option<&str>,
        p: [f64; 3],
    ) -> Result<(BodyUid, String), String> {
        let kernel = self.doc.kernel();
        let found = self.nearest_at(component, body, p, |shape, q| {
            let mut best: Option<(f64, String)> = None;
            for edge in kernel.edges(shape).ok()? {
                let Some(name) = edge.name else { continue };
                let Ok(parsed) = name.parse::<EdgeName>() else {
                    continue;
                };
                let Ok(near) =
                    kernel.path_point(shape, std::slice::from_ref(&parsed), PathParameter::Near(q))
                else {
                    continue;
                };
                let d = distance(near.point, q);
                if best.as_ref().is_none_or(|(b, _)| d < *b) {
                    best = Some((d, name));
                }
            }
            best
        })?;
        if !matches!(found, Found::At(..))
            && let Some(lost) = self.lost_pick(component, body, true)
        {
            return Ok(lost);
        }
        match found {
            Found::At(uid, name) => Ok((uid, name)),
            Found::Nearest(d) => Err(format!("no edge at {p:?} (the nearest is {d:.3} mm away)")),
            Found::Nothing => Err(format!("no edge at {p:?}: no body")),
        }
    }

    /// The vertex at `p`: where the edges that end there meet; on the
    /// component's bodies, else on the other components' (mitcad#4893).
    pub(crate) fn vertex_at(
        &self,
        component: ComponentUid,
        p: [f64; 3],
    ) -> Result<(BodyUid, String), String> {
        for uid in self.component_bodies(component) {
            if let Some(v) = self.vertex_of(uid, p) {
                return Ok((uid, v));
            }
        }
        for e in self.elsewhere(component) {
            if let Some(v) = self.vertex_of(e.body, e.to_body.apply_point(p)) {
                self.cross_picks.borrow_mut().insert(e.body, e.pick());
                return Ok((e.body, v));
            }
        }
        Err(format!("no vertex at {p:?}"))
    }

    /// `def` with the links of the bodies of other components its picks
    /// were taken from (mitcad#4893): a construction plane's, axis's or
    /// point's `links`, an extrusion's or revolution's `object_links`, a
    /// sketch's `plane_link` when its plane is such a face. Any other
    /// feature, and a definition with no such body, is left as it is.
    pub(crate) fn with_cross_links(&self, def: &Value) -> Option<Value> {
        let picks = self.cross_picks.borrow();
        if picks.is_empty() {
            return None;
        }
        let by_id: BTreeMap<String, &CrossPick> =
            picks.iter().map(|(b, c)| (b.to_string(), c)).collect();
        let kind = def.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind == "sketch" {
            let pick = def
                .pointer("/plane/body")
                .and_then(Value::as_str)
                .and_then(|b| by_id.get(b))?;
            let mut out = def.clone();
            out["plane_link"] = pick.link.clone();
            return Some(out);
        }
        let field = match kind {
            "construction_plane" | "construction_axis" | "construction_point" => "links",
            "extrude" | "revolve" => "object_links",
            _ => return None,
        };
        let mut bodies = Vec::new();
        body_refs(def, &mut bodies);
        let mut links = serde_json::Map::new();
        for b in bodies {
            if let Some(pick) = by_id.get(b.as_str()) {
                links.insert(b, pick.link.clone());
            }
        }
        if links.is_empty() {
            return None;
        }
        let mut out = def.clone();
        let own = out
            .as_object_mut()?
            .entry(field)
            .or_insert_with(|| json!({}));
        let own = own.as_object_mut()?;
        for (b, link) in links {
            own.entry(b).or_insert(link);
        }
        Some(out)
    }

    /// A frame found on `geom` (a MitCad plane reference) moved into the
    /// picking feature's coordinates when `geom` is a face of a body of
    /// another component (mitcad#4893); None for any other.
    pub(crate) fn cross_transform(&self, geom: &Value) -> Option<Transform> {
        let body = geom.get("body").and_then(Value::as_str)?;
        let picks = self.cross_picks.borrow();
        picks
            .iter()
            .find(|(b, _)| b.to_string() == body)
            .map(|(_, c)| c.to_own)
    }

    /// Keeps `datum` (MitCad's construction plane, axis or point, made in
    /// `owner`) as a datum of another component when the feature being
    /// mapped is in `component` (mitcad#5088): the features it adds link it
    /// ([`Importer::with_datum_links`]). The link names the first path to
    /// `owner` (none for the root); MitCad sees the using feature's
    /// component at its first path, as SolidCraft's one placement of each
    /// component. Nothing for a datum of the own component.
    pub(crate) fn datum_elsewhere(
        &self,
        datum: FeatureUid,
        owner: ComponentUid,
        component: ComponentUid,
    ) {
        if owner == component {
            return;
        }
        let Some(path) = self.doc.assembly().paths_to(owner).into_iter().next() else {
            return;
        };
        let source: Vec<String> = path.iter().map(ToString::to_string).collect();
        self.cross_datums
            .borrow_mut()
            .insert(datum.to_string(), json!({"source": source.join("/")}));
    }

    /// `def` with the links of the other components' datums it uses
    /// ([`Importer::datum_elsewhere`]): a sketch's `plane_link` when its
    /// plane is such a construction plane, a construction plane's, axis's
    /// or point's `datum_links`. Any other feature, and a definition that
    /// uses no such datum, is left as it is (the model then says which
    /// feature it cannot use).
    pub(crate) fn with_datum_links(&self, def: &Value) -> Option<Value> {
        let datums = self.cross_datums.borrow();
        if datums.is_empty() {
            return None;
        }
        let kind = def.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind == "sketch" {
            if def.get("plane_link").is_some_and(|l| !l.is_null()) {
                return None;
            }
            let link = def
                .get("plane")
                .and_then(Value::as_str)
                .and_then(|p| datums.get(p))?;
            let mut out = def.clone();
            out["plane_link"] = link.clone();
            return Some(out);
        }
        if !matches!(
            kind,
            "construction_plane" | "construction_axis" | "construction_point"
        ) {
            return None;
        }
        let mut texts = Vec::new();
        string_values(def.get("definition")?, &mut texts);
        let links: Vec<(String, Value)> = texts
            .into_iter()
            .filter_map(|t| datums.get(&t).map(|l| (t, l.clone())))
            .collect();
        if links.is_empty() {
            return None;
        }
        let mut out = def.clone();
        let own = out
            .as_object_mut()?
            .entry("datum_links")
            .or_insert_with(|| json!({}))
            .as_object_mut()?;
        for (uid, link) in links {
            own.entry(uid).or_insert(link);
        }
        Some(out)
    }

    /// The vertex of a body at `p`: where the edges that end there meet.
    pub(crate) fn vertex_of(&self, uid: BodyUid, p: [f64; 3]) -> Option<String> {
        let kernel = self.doc.kernel();
        let shape = self.doc.body_shape(uid)?;
        let edges = kernel.edges(shape).ok()?;
        let mut faces = Vec::new();
        for edge in edges {
            let Some(name) = edge.name else { continue };
            let Ok(parsed) = name.parse::<EdgeName>() else {
                continue;
            };
            let Ok(g) = kernel.edge_geometry(shape, &parsed) else {
                continue;
            };
            let (start, end) = curve_ends(g);
            if distance(start, p) <= REACH || distance(end, p) <= REACH {
                faces.extend(parsed.faces().iter().cloned());
            }
        }
        let v = VertexName::new(faces)?;
        kernel
            .vertex_point(shape, &v)
            .is_ok_and(|q| distance(q, p) <= REACH)
            .then(|| v.to_string())
    }

    /// The vertex at the end of an edge of a body nearest `p` (where a
    /// spline fillet radius starts, mitcad#464).
    pub(crate) fn edge_end_vertex(
        &self,
        body: BodyUid,
        edge: &str,
        p: [f64; 3],
    ) -> Result<String, String> {
        let shape = self
            .doc
            .body_shape(body)
            .ok_or_else(|| format!("body {body} has no shape"))?;
        let parsed: EdgeName = edge.parse().map_err(|e| format!("edge {edge}: {e}"))?;
        let g = self
            .doc
            .kernel()
            .edge_geometry(shape, &parsed)
            .map_err(|e| format!("edge {edge}: {e}"))?;
        let (start, end) = curve_ends(g);
        let near = if distance(start, p) <= distance(end, p) {
            start
        } else {
            end
        };
        self.vertex_of(body, near)
            .ok_or_else(|| format!("no vertex at the end of edge {edge} at {near:?}"))
    }
}

/// The ends of an edge's curve.
pub(crate) fn curve_ends(g: mitcad_model::datum::CurveGeometry) -> ([f64; 3], [f64; 3]) {
    match g {
        mitcad_model::datum::CurveGeometry::Line { start, end }
        | mitcad_model::datum::CurveGeometry::Circle { start, end, .. }
        | mitcad_model::datum::CurveGeometry::Other { start, end, .. } => (start, end),
    }
}

/// Every text in a definition, once (the feature uids it names among them).
fn string_values(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
        Value::Object(map) => map.values().for_each(|value| string_values(value, out)),
        Value::Array(items) => items.iter().for_each(|i| string_values(i, out)),
        _ => {}
    }
}

/// The body ids a definition's references name (every `"body"` text in it).
fn body_refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(s) if key == "body" => {
                        if !out.contains(s) {
                            out.push(s.clone());
                        }
                    }
                    _ => body_refs(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| body_refs(i, out)),
        _ => {}
    }
}
