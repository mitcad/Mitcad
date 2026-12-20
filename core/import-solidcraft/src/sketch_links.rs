// SPDX-License-Identifier: MIT
//! A sketch's links to model geometry as linked projections (mitcad#5634).
//!
//! SolidCraft keeps a link as what it refers to and the curves and points
//! it made last (`Link` and `LinkSource` in its
//! `crates/sketch/src/link.rs`): a face, an edge or a vertex of a body by
//! the body's name, a point on it and its persistent name. It finds the
//! source again each time it evaluates the sketch, by the name first, else
//! by the point, and puts the link's curves where the source is now
//! (`refresh_links` in `crates/doc/src/project.rs`); the saved curves are
//! only the last result. A design saved after an edit that moved the
//! source may keep them where the source was.
//!
//! The import maps such a link to a MitCad linked projection
//! (`reference/sketch-projections.md`, *Projections stored in a sketch*):
//! the source found as a pick is (the name, else the point, [`super::names`],
//! [`super::refs`]), the link's points and curves the projection's
//! entities, each following the source's current curve of its kind most
//! like it (`by_geometry`). A Project link of a face, an edge or a vertex
//! is a projection of it; an Intersect link of a face its section by the
//! sketch's plane (`section`). A source of another component's body is
//! linked through its occurrence (`link`), its point taken into that
//! body's coordinates as the sketch's component sees it (or as it is, when
//! the file saved the placement the link reads, whose point is the body's
//! own).
//!
//! Every other link keeps its curves fixed where the file has them, with
//! the note it had: a text, a link of 3D curves, one of another kind
//! (Include, a whole body, an axis, a plane, another sketch's curve, …), a
//! frozen or lost one, one of curves other than lines, arcs and circles,
//! and one whose source the import does not find.

use std::collections::{BTreeSet, HashMap};

use mitcad_model::assembly::inverse;
use mitcad_model::{ComponentUid, FeatureDef, FeatureUid, Kernel};
use mitcad_solidcraft::sketch::{CurveKind, Sketch};
use serde_json::{Value, json};

use super::Importer;
use super::sketch::{Translated, is_text_link, wire_links};

/// The note of a link to geometry the import keeps fixed.
pub(super) const FIXED_LINK: &str = "a link to geometry (its curves are fixed where they are)";

impl<K: Kernel> Importer<'_, '_, K> {
    /// The linked projections of the links of `s` (a sketch of
    /// `component`) the import maps, their entities in `t` marked as
    /// projected geometry and their notes taken out of `t`'s.
    pub(super) fn link_projections(
        &self,
        s: &Sketch,
        t: &mut Translated,
        component: ComponentUid,
    ) -> Vec<Value> {
        let wires = wire_links(s);
        let mut out = Vec::new();
        for l in &s.links {
            let Some(id) = l.get("id").and_then(Value::as_str) else {
                continue;
            };
            if is_text_link(l) || wires.iter().any(|w| w == id) {
                continue;
            }
            let Some(entities) = link_entities(s, t, id) else {
                continue;
            };
            let Some(mut record) = self.link_source(l, component) else {
                continue;
            };
            for e in &mut t.entities {
                if e.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|x| entities.iter().any(|y| y == x))
                {
                    e["reference"] = json!(true);
                }
            }
            record["entities"] = json!(entities);
            if let Some(k) = t.dropped.iter().position(|d| d == FIXED_LINK) {
                t.dropped.remove(k);
            }
            out.push(record);
        }
        out
    }

    /// The linked projections of sketch `uid`, just added, whose saved
    /// curves no longer match their sources' (a face that lost or gained
    /// edges since the file last saved them, such as a fillet's blends
    /// taken away): projected again from the sources' curves as they are
    /// now, with what the sketch ties to their old curves and points
    /// carried over to the new ones (`SketchEdit::project_again`), as
    /// SolidCraft lays a link's curves anew where its source is each time
    /// it evaluates the sketch. `t`'s ids of the file's points and curves
    /// follow the new entities; those that went are taken out. The notes
    /// of what could not be carried over.
    pub(super) fn project_links_again(
        &mut self,
        uid: FeatureUid,
        t: &mut Translated,
    ) -> Vec<String> {
        let Some(output) = self.doc.sketch_output(uid) else {
            return Vec::new();
        };
        let follow = output.follow.to_vec();
        let which: Vec<usize> = follow
            .iter()
            .filter(|r| {
                !r.lost
                    && !r.current.is_empty()
                    && r.candidates.is_empty()
                    && (r.kept || !r.unfollowed.is_empty())
            })
            .map(|r| r.projection)
            .collect();
        if which.is_empty() {
            return Vec::new();
        }
        // The ids of the projections' entities before.
        let old: BTreeSet<String> = match self.doc.feature(uid).map(|f| &f.def) {
            Some(FeatureDef::Sketch(def)) => which
                .iter()
                .filter_map(|k| def.projections.get(*k))
                .flat_map(|p| p.entities.iter().map(ToString::to_string))
                .collect(),
            _ => return Vec::new(),
        };
        let again = match self
            .doc
            .edit_sketch(uid, "Project Again in {sketch}", |edit| {
                edit.project_again(&follow, &which)
            }) {
            Ok((again, _)) => again,
            Err(e) => {
                return vec![format!(
                    "its links to geometry whose curves no longer match their sources keep the curves the file has: projecting them again failed ({e})"
                )];
            }
        };
        let mut carried: HashMap<String, String> = HashMap::new();
        let mut kept: BTreeSet<String> = BTreeSet::new();
        let mut notes = Vec::new();
        for one in &again {
            carried.extend(
                one.carried
                    .iter()
                    .map(|(from, to)| (from.to_string(), to.to_string())),
            );
            kept.extend(one.kept.iter().map(|(r, _)| r.to_string()));
            if !one.left.is_empty() {
                let left: Vec<String> = one.left.iter().map(ToString::to_string).collect();
                notes.push(format!(
                    "its relations {} stay on the curves the file saved of a link to geometry: they could not be carried over to the curves of its source as it is now",
                    left.join(", ")
                ));
            }
        }
        for ids in [&mut t.points, &mut t.curves] {
            ids.retain(|_, id| !old.contains(id) || carried.contains_key(id) || kept.contains(id));
            for id in ids.values_mut() {
                if let Some(to) = carried.get(id) {
                    id.clone_from(to);
                }
            }
        }
        notes
    }

    /// A link's source as a projection record (without its entities):
    /// `source`, `body`, `by_geometry`, and `section` and `link` where they
    /// apply. None for a link the import does not map or whose source it
    /// does not find.
    fn link_source(&self, l: &Value, component: ComponentUid) -> Option<Value> {
        let flag = |key: &str| l.get(key).and_then(Value::as_bool).unwrap_or(false);
        // A frozen link does not read its source; a lost one has none.
        if flag("frozen") || flag("lost") {
            return None;
        }
        let source = l.get("source")?;
        let kind = l.get("kind").and_then(Value::as_str).unwrap_or("project");
        let ty = source.get("type").and_then(Value::as_str)?;
        let section = match (kind, ty) {
            ("project", "face" | "edge" | "vertex") => false,
            ("intersect", "face") => true,
            _ => return None,
        };
        let body_name = source.get("body").and_then(Value::as_str)?;
        let at: [f64; 3] = serde_json::from_value(source.get("at")?.clone()).ok()?;
        let body = self.body(body_name).ok()?;
        let owner = self.doc.body_component(body)?;
        // SolidCraft reads another component's geometry where the sketch's
        // component sees it, the point in the sketch's coordinates; a link
        // that saved the placement it reads keeps the point in the body's.
        let placed = l.get("placement").is_some_and(|p| !p.is_null());
        let pick = if owner == component || placed {
            at
        } else {
            inverse(&self.component_world(owner))
                .after(&self.component_world(component))
                .apply_point(at)
        };
        let name = |key: &str| l.get(key).and_then(Value::as_str);
        let found = match ty {
            "face" => {
                self.face_named(owner, Some(body_name), pick, name("face_name"))
                    .ok()?
                    .1
            }
            "edge" => {
                self.edge_named(owner, Some(body_name), pick, name("edge_name"))
                    .ok()?
                    .1
            }
            _ => self.vertex_of(body, pick)?,
        };
        let mut record = json!({"source": found, "body": body.to_string(), "by_geometry": true});
        if section {
            record["section"] = json!(true);
        }
        if owner != component {
            record["link"] = self.occurrence_link(owner, component)?;
        }
        Some(record)
    }
}

/// The MitCad ids of the points and curves of link `id` in `t`, as a
/// projection lists them (each curve after its points: a line's start and
/// end, an arc's centre, start and end, a circle's centre; then the link's
/// points no curve uses). None when the link has a curve other than a line,
/// an arc or a circle, or a curve on a point of the sketch's own (the
/// projection would move it), or nothing.
fn link_entities(s: &Sketch, t: &Translated, id: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |x: &String| {
        if !out.contains(x) {
            out.push(x.clone());
        }
    };
    let owned = |c: &Option<String>| c.as_deref() == Some(id);
    for c in s.curves.iter().filter(|c| owned(&c.link)) {
        let points = match c.kind {
            CurveKind::Line { a, b } => vec![a, b],
            CurveKind::Arc { c, a, b } => vec![c, a, b],
            CurveKind::Circle { c, .. } => vec![c],
            _ => return None,
        };
        for p in points {
            let point = s.points.get(p).filter(|p| owned(&p.link))?;
            push(t.points.get(&point.id)?);
        }
        push(t.curves.get(&c.id)?);
    }
    for p in s.points.iter().filter(|p| owned(&p.link)) {
        push(t.points.get(&p.id)?);
    }
    (!out.is_empty()).then_some(out)
}
