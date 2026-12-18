// SPDX-License-Identifier: MIT
//! The `material_targets` query (mitcad#3365, GitHub mitcad/Mitcad#1131):
//! what a Material pick on a component, or on some bodies, would change.
//!
//! A component stands for the bodies it owns directly (hidden ones too,
//! each once however many times the component is placed; the bodies of
//! its child components are theirs). Each body says what it is made of,
//! where that comes from, whether a material binding drives it, and, for a
//! body a linked design makes, what that design gives it and whether a
//! material set here overrides it. The answer says whether the bodies
//! agree, and whether the design's root follows the Assembly policy, under
//! which a linked design's materials are edited in that design.

use std::collections::BTreeMap;

use mitcad_model::Document;
use mitcad_model::MaterialSource;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ApiError;

/// The `material_targets` query: a component or bodies.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaterialTargetsQuery {
    /// A component: the bodies it owns directly.
    #[serde(default)]
    component: Option<ComponentUid>,
    /// Bodies, each once.
    #[serde(default)]
    bodies: Vec<BodyUid>,
}

/// `{"component", "default", "source_edits", "bodies": [...], "shared",
/// "mixed", "bindings", "overrides", "source_link"}`, reference/app-and-agents.md
/// "Material targets".
pub(crate) fn material_targets_json<K: Kernel>(
    doc: &Document<K>,
    query: &MaterialTargetsQuery,
) -> Result<Value, ApiError> {
    let a = doc.assembly();
    let mut bodies: Vec<BodyUid> = Vec::new();
    if let Some(component) = query.component {
        if !component.is_root() && a.component(component).is_none() {
            return Err(ApiError(format!("no component {component}")));
        }
        // A linked design shown by its envelope stands in for its bodies:
        // the envelope body is no target (as the `components` query).
        let tree = a
            .component(component)
            .and_then(|c| c.link.as_ref())
            .and_then(|l| l.tree.as_ref());
        bodies = doc
            .component_bodies(component)
            .into_iter()
            .filter(|body| tree.is_none_or(|tree| !tree.is_envelope_body(*body)))
            .collect();
        bodies.sort();
    }
    for body in &query.bodies {
        if !bodies.contains(body) {
            bodies.push(*body);
        }
    }
    // The bodies' names, read once.
    let owners: Vec<ComponentUid> = {
        let mut owners: Vec<ComponentUid> = bodies
            .iter()
            .filter_map(|body| doc.body_component(*body))
            .collect();
        owners.sort();
        owners.dedup();
        owners
    };
    let names: BTreeMap<BodyUid, String> = doc
        .bodies_of_components(&owners)
        .into_iter()
        .map(|view| (view.uid, view.name))
        .collect();
    // Under the Assembly policy at the root (mitcad#220), a linked
    // design's materials are its source's to edit.
    let source_edits = a.policy(ComponentUid::ROOT).preset_name() == Some("assembly");
    let mut rows = Vec::new();
    let mut effective: Vec<Option<String>> = Vec::new();
    let mut bindings = 0usize;
    let mut overrides = 0usize;
    let mut source_link: Option<ComponentUid> = None;
    for body in &bodies {
        let attributes = doc.body_attributes(*body);
        let (material, source) = doc.body_material(*body, None);
        let named = (source != MaterialSource::Default).then(|| material.id.clone());
        let mut row = json!({
            "uid": body,
            "name": names.get(body).cloned().unwrap_or_else(|| doc.body_name(*body)),
            "component": doc.body_component(*body),
            "visible": attributes.visible,
            "material": named,
            "material_name": named.as_ref().map(|_| material.name.clone()),
            "source": match source {
                MaterialSource::Body => "body",
                MaterialSource::Component(_) => "component",
                MaterialSource::Default => "default",
            },
            "own": attributes.material,
            "expression": attributes.material_expr,
        });
        if attributes.material_expr.is_some() {
            bindings += 1;
        }
        if let Some(given) = doc.source_material(*body) {
            // A material set here by hand, or a binding, overrides what
            // the source gives; the next Update Link keeps it.
            let overridden =
                attributes.material_expr.is_some() || attributes.material != given.given;
            if overridden {
                overrides += 1;
            }
            let given_name = given
                .given
                .as_deref()
                .and_then(|id| doc.material(id))
                .map(|m| m.name.clone());
            row["linked"] = json!(given.link);
            row["given"] = json!(given.given);
            row["given_name"] = json!(given_name);
            row["override"] = json!(overridden);
            source_link.get_or_insert(given.link);
        }
        effective.push(named);
        rows.push(row);
    }
    let mixed = effective.windows(2).any(|pair| pair[0] != pair[1]);
    let shared = if mixed {
        None
    } else {
        effective.first().cloned().flatten()
    };
    Ok(json!({
        "component": query.component,
        "default": query.component.and_then(|c| doc.component_material(c)),
        "source_edits": source_edits,
        "bodies": rows,
        "shared": shared,
        "mixed": mixed,
        "bindings": bindings,
        "overrides": overrides,
        "source_link": source_link,
    }))
}
