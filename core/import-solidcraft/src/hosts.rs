// SPDX-License-Identifier: MIT
//! Features whose targets are bodies of another component (mitcad#5520).
//!
//! SolidCraft lets a feature of one component join, cut or intersect the
//! bodies of another: a cut of the handle sketched in its own component
//! that names the board's body, a Combine of the root whose target is a
//! part's body. Its tool, drawn in the feature's component, is moved into
//! the target's frame where the design shows both (`tool_frame`,
//! `boolean_targets` and `named_target` in its `crates/doc/src/eval.rs`).
//! MitCad's feature changes only its own component's bodies
//! (`reference/solid-features.md`, *Joins that touch only another
//! component's body*), so the import builds such a feature in the
//! component of its targets, at the same place of the timeline:
//!
//! - an extrusion, revolution, loft or sweep whose named targets are
//!   bodies of other components is built in their component, its profiles
//!   kept in its own component's sketch through a profile `link`
//!   (`reference/sketch-projections.md`, *Sketch profiles of another
//!   component*) and its picks on bodies linked where they are; targets in
//!   several components make one feature per component, the first named
//!   as the file names it, the others `<name> (2)`, `<name> (3)`;
//! - a Combine is built in its target's component, its tools of other
//!   components linked there (`tool_links`).
//!
//! Its picks are found as before, on the model as the file's component of
//! the feature sees it; the links are then written from the component it
//! is built in. The Import Report notes on the feature where it was built.

use mitcad_model::{BodyUid, ComponentUid, Kernel};
use mitcad_solidcraft::Feature;
use serde_json::{Value, json};

use super::Importer;

/// The kinds that are built in their targets' component: their profiles
/// can be linked from the sketch's component.
const PROFILE_KINDS: [&str; 4] = ["extrude", "revolve", "loft", "sweep"];

impl<K: Kernel> Importer<'_, '_, K> {
    /// Where a feature of `component` is built when its targets are bodies
    /// of other components: each such component with the feature as it is
    /// built there (its targets those of that component, its name the
    /// file's, then `<name> (2)`, …). Empty when the feature is built in
    /// its own component as before.
    pub(crate) fn hosts(
        &self,
        f: &Feature,
        component: ComponentUid,
    ) -> Vec<(ComponentUid, Feature)> {
        if f.kind == "combine" {
            let Some(owner) = f
                .def
                .get("target")
                .and_then(Value::as_str)
                .and_then(|t| self.body(t).ok())
                .and_then(|b| self.doc.body_component(b))
            else {
                return Vec::new();
            };
            return if owner == component {
                Vec::new()
            } else {
                vec![(owner, f.clone())]
            };
        }
        if !PROFILE_KINDS.contains(&f.kind.as_str())
            || !matches!(
                f.def.get("operation").and_then(Value::as_str),
                Some("join" | "cut" | "intersect")
            )
        {
            return Vec::new();
        }
        let targets: Vec<String> = f
            .def
            .get("targets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if targets.is_empty() || targets.iter().any(|t| t == "*") {
            return Vec::new();
        }
        // The targets by the component of their body, in the file's order;
        // a name the import does not know stays with the feature's own
        // component, where it fails as before.
        let mut groups: Vec<(ComponentUid, Vec<String>)> = Vec::new();
        for t in targets {
            let owner = self
                .body(&t)
                .ok()
                .and_then(|b| self.doc.body_component(b))
                .unwrap_or(component);
            match groups.iter_mut().find(|(c, _)| *c == owner) {
                Some((_, names)) => names.push(t),
                None => groups.push((owner, vec![t])),
            }
        }
        if groups.iter().all(|(c, _)| *c == component) {
            return Vec::new();
        }
        groups
            .into_iter()
            .enumerate()
            .map(|(k, (c, names))| {
                let mut g = f.clone();
                g.def["targets"] = json!(names);
                if k > 0 {
                    g.name = format!("{} ({})", f.name, k + 1);
                }
                (c, g)
            })
            .collect()
    }

    /// The occurrence path text of the first path to `component` (empty
    /// for the root).
    pub(crate) fn first_path(&self, component: ComponentUid) -> Option<String> {
        let path = self.doc.assembly().paths_to(component).into_iter().next()?;
        Some(
            path.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// The occurrence link that shows geometry of `source` in `target`'s
    /// coordinates, each at its first path; an empty path (the root) is
    /// left out. None when either is placed nowhere.
    pub(crate) fn occurrence_link(
        &self,
        source: ComponentUid,
        target: ComponentUid,
    ) -> Option<Value> {
        let (from, to) = (self.first_path(source)?, self.first_path(target)?);
        let mut link = serde_json::Map::new();
        if !from.is_empty() {
            link.insert("source".to_owned(), json!(from));
        }
        if !to.is_empty() {
            link.insert("target".to_owned(), json!(to));
        }
        Some(Value::Object(link))
    }

    /// `def` as it is built in `host`: each profile of a sketch of another
    /// component linked from there, and an extrusion's or revolution's
    /// objects linked from the component of their body (none for a body of
    /// `host` itself). None when nothing changes.
    pub(crate) fn with_host_links(&self, def: &Value, host: ComponentUid) -> Option<Value> {
        let mut out = def.clone();
        let mut changed = self.link_profiles(&mut out, host);
        let kind = def.get("type").and_then(Value::as_str).unwrap_or_default();
        if matches!(kind, "extrude" | "revolve") {
            let mut bodies = Vec::new();
            object_bodies(def, &mut bodies);
            let mut links = out
                .get("object_links")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for b in bodies {
                let Some(owner) = b
                    .parse::<BodyUid>()
                    .ok()
                    .and_then(|uid| self.doc.body_component(uid))
                else {
                    continue;
                };
                if owner == host {
                    changed |= links.remove(&b).is_some();
                } else if !links.contains_key(&b)
                    && let Some(path) = self.first_path(owner)
                {
                    // As a pick on another component's body is linked
                    // (`refs.rs`, `CrossPick`).
                    links.insert(b, json!({"source": path}));
                    changed = true;
                }
            }
            if links.is_empty() {
                if let Some(o) = out.as_object_mut() {
                    o.remove("object_links");
                }
            } else {
                out["object_links"] = Value::Object(links);
            }
        }
        changed.then_some(out)
    }

    /// Links every profile reference (`{"sketch", "region"}`) in `v` whose
    /// sketch is of another component than `host`; whether one was.
    fn link_profiles(&self, v: &mut Value, host: ComponentUid) -> bool {
        match v {
            Value::Object(map) => {
                let sketch = map
                    .get("sketch")
                    .and_then(Value::as_str)
                    .filter(|_| map.contains_key("region") && !map.contains_key("link"))
                    .and_then(|s| s.parse().ok())
                    .and_then(|uid| self.doc.feature(uid))
                    .map(|e| e.component);
                if let Some(owner) = sketch.filter(|c| *c != host)
                    && let Some(link) = self.occurrence_link(owner, host)
                {
                    map.insert("link".to_owned(), link);
                    return true;
                }
                let mut changed = false;
                for value in map.values_mut() {
                    changed |= self.link_profiles(value, host);
                }
                changed
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.link_profiles(item, host);
                }
                changed
            }
            _ => false,
        }
    }

    /// The Import Report's note on a feature built in `host`, not in the
    /// file's component `home`.
    pub(crate) fn host_note(&self, kind: &str, home: ComponentUid, host: ComponentUid) -> String {
        let name = |c: ComponentUid| {
            if c.is_root() {
                "the root component".to_owned()
            } else {
                format!("component {}", self.doc.assembly().name(c))
            }
        };
        let (host, home) = (name(host), name(home));
        if kind == "combine" {
            format!(
                "built in {host}, not in {home} as the file has it: the body it changes is there, and a MitCad feature changes only its own component's bodies"
            )
        } else {
            format!(
                "built in {host}, not in {home} as the file has it: the bodies it changes are there, and a MitCad feature changes only its own component's bodies; its sketch stays in {home}, its profiles linked from there"
            )
        }
    }
}

/// The bodies an extrusion's or revolution's references name outside its
/// profiles (its objects and axis).
fn object_bodies(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(s) if key == "body" => {
                        if !out.contains(s) {
                            out.push(s.clone());
                        }
                    }
                    _ if key == "profiles" || key == "object_links" => {}
                    _ => object_bodies(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| object_bodies(i, out)),
        _ => {}
    }
}
