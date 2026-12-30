// SPDX-License-Identifier: MIT
//! Deleting several things at once (mitcad#7845; `reference/build.md`,
//! "Deleting Build operations"): the command `delete_set`, the query
//! `delete_set_plan`, which tells what the command would take before
//! anything changes, and the query `build_operations`, the design's Build
//! operations or those at a place. The rules themselves:
//! `core/model-build/src/deletion.rs` and `operations.rs`.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::components::ComponentsCrateOps;
use super::dispatch::named_enum;
use super::{ApiError, dependencies};
use mitcad_model::features::FeatureDef;
use mitcad_model::features::extrude_scope::TargetScope;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};
use mitcad_model_build::{
    Along, BuildOperation, DeleteItem, DeleteSetPlan, DeletionBuild, EndFrom, KeptItem, KeptWhy,
    OperationAt, OperationsBuild,
};

/// The things to delete, each list in any order.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeleteSet {
    /// Occurrences: a path, a uid or a name.
    #[serde(default)]
    components: Vec<String>,
    #[serde(default)]
    bodies: Vec<BodyUid>,
    #[serde(default)]
    features: Vec<FeatureUid>,
    /// Build operations, by the ids of `build_operations`.
    #[serde(default)]
    operations: Vec<String>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(crate) enum DeleteSetCommand {
        "delete_set" => DeleteSet(DeleteSet),
    }
}

/// The `build_operations` query: every operation, or with any of its fields
/// those at a place, the most particular first.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OperationsQuery {
    /// The occurrence pointed at: a path, a uid or a name.
    #[serde(default)]
    occurrence: Option<String>,
    /// The feature that made the face, or one of the timeline.
    #[serde(default)]
    feature: Option<FeatureUid>,
    /// Where, in the component's coordinates.
    #[serde(default)]
    point: Option<[f64; 3]>,
    /// The end of the part a picked face is.
    #[serde(default)]
    end: Option<EndFrom>,
}

fn items<K: Kernel>(doc: &Document<K>, set: &DeleteSet) -> Result<Vec<DeleteItem>, ApiError> {
    let mut items = Vec::new();
    for id in &set.operations {
        items.push(DeleteItem::Operation(id.clone()));
    }
    // One inside another of them goes with it, and only with it: where that
    // one's component is placed again, it stays.
    let paths = set
        .components
        .iter()
        .map(|text| occurrence_path(doc, text))
        .collect::<Result<Vec<_>, _>>()?;
    for (path, text) in paths.iter().zip(&set.components) {
        if path.is_empty() {
            return Err(ApiError::from(ModelError::Invalid(format!(
                "“{text}” is not a component that can be deleted"
            ))));
        }
        let inside =
            |outer: &Vec<OccurrenceUid>| outer.len() < path.len() && path.starts_with(outer);
        if let (Some(uid), false) = (path.last(), paths.iter().any(inside)) {
            items.push(DeleteItem::Occurrence(*uid));
        }
    }
    items.extend(set.bodies.iter().map(|b| DeleteItem::Body(*b)));
    items.extend(set.features.iter().map(|f| DeleteItem::Feature(*f)));
    Ok(items)
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DeleteSetCommand,
) -> Result<Value, ApiError> {
    let DeleteSetCommand::DeleteSet(set) = command;
    let items = items(doc, &set)?;
    let before = doc.state().clone();
    // The words of the parts it takes, while they are in the design.
    let plan = doc.plan_delete_set(&items)?;
    let mut answer = plan_json(doc, &plan);
    doc.delete_set(&items)?;
    let mut notices = plan.notices;
    notices.extend(doc.state().dropped_exclusions(&before));
    if !notices.is_empty() {
        answer["notices"] = mitcad_model::notice::to_json(&notices);
    }
    Ok(answer)
}

/// The `delete_set_plan` query.
pub(crate) fn plan<K: Kernel>(doc: &Document<K>, set: &DeleteSet) -> Result<Value, ApiError> {
    let plan = doc.plan_delete_set(&items(doc, set)?)?;
    let mut answer = plan_json(doc, &plan);
    if !plan.notices.is_empty() {
        answer["notices"] = mitcad_model::notice::to_json(&plan.notices);
    }
    Ok(answer)
}

/// The `build_operations` query.
pub(crate) fn operations<K: Kernel>(
    doc: &Document<K>,
    query: &OperationsQuery,
) -> Result<Value, ApiError> {
    let place = query.occurrence.is_some()
        || query.feature.is_some()
        || query.point.is_some()
        || query.end.is_some();
    let found = if place {
        let path = match &query.occurrence {
            Some(text) => occurrence_path(doc, text)?,
            None => Vec::new(),
        };
        doc.build_operations_at(&OperationAt {
            path,
            feature: query.feature,
            point: query.point,
            end_b: query.end.map(|end| end == EndFrom::B),
        })
    } else {
        doc.build_operations()
    };
    let listed: Vec<Value> = found.iter().map(|op| operation_json(doc, op)).collect();
    Ok(json!({"count": listed.len(), "operations": listed}))
}

/// The occurrences from the design to the one named.
fn occurrence_path<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<Vec<OccurrenceUid>, ApiError> {
    let a = doc.assembly();
    if let Some(path) = a.find_path(text) {
        return Ok(path);
    }
    let uid = doc.occurrence_ref(text)?;
    let component = a
        .occurrence(uid)
        .map_or(ComponentUid::ROOT, |o| o.component);
    Ok(a.paths_to(component)
        .into_iter()
        .find(|path| path.last() == Some(&uid))
        .unwrap_or_else(|| vec![uid]))
}

fn component_json<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Value {
    let name = doc.assembly().name(component);
    json!({"component": component, "name": name, "occurrences": component_places(doc, component)})
}

/// Every occurrence of a component, by its path from the design.
fn component_places<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Vec<String> {
    doc.assembly()
        .paths_to(component)
        .iter()
        .map(|path| path_text(path))
        .collect()
}

/// The occurrences the faces of a feature stand in (mitcad#7941): every one
/// of the component it is in, and for holes made in an assembly in the
/// occurrences they name (a mount's Holes In: This Occurrence Only) those.
fn feature_places<K: Kernel>(doc: &Document<K>, feature: FeatureUid) -> Vec<String> {
    let Some(entry) = doc.feature(feature) else {
        return Vec::new();
    };
    if let FeatureDef::Hole(hole) = &entry.def
        && let Some(scope) = &hole.cut_scope
        && let TargetScope::Explicit { included, .. } = &scope.targets
    {
        return included
            .iter()
            .map(|target| path_text(&target.occurrence.0))
            .collect();
    }
    component_places(doc, entry.component)
}

fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

fn feature_json<K: Kernel>(doc: &Document<K>, feature: FeatureUid) -> Value {
    json!({"uid": feature, "name": doc.feature(feature).map(|f| f.name.clone())})
}

fn operation_json<K: Kernel>(doc: &Document<K>, op: &BuildOperation) -> Value {
    let a = doc.assembly();
    let end = |b: bool| if b { "b" } else { "a" };
    let places: Vec<String> = op
        .occurrences
        .iter()
        .filter_map(|o| {
            let component = a.occurrence(*o)?.component;
            a.paths_to(component)
                .iter()
                .find(|path| path.last() == Some(o))
                .map(|path| path_text(path))
        })
        .collect();
    let mut value = json!({
        "id": op.id,
        "kind": op.kind.as_str(),
        "name": op.name,
        "parts": op.parts.iter().map(|c| component_json(doc, *c)).collect::<Vec<_>>(),
        "features": op.features.iter().map(|f| {
            let mut value = feature_json(doc, *f);
            if let Some(entry) = doc.feature(*f) {
                value["component"] = json!(entry.component);
                value["occurrences"] = json!(feature_places(doc, *f));
            }
            value
        }).collect::<Vec<_>>(),
        "on": op.on.iter().map(|c| component_json(doc, *c)).collect::<Vec<_>>(),
    });
    if let Some(detail) = &op.detail {
        value["detail"] = json!(detail);
    }
    if !places.is_empty() {
        value["occurrences"] = json!(places);
    }
    if !op.ends.is_empty() {
        value["ends"] = op
            .ends
            .iter()
            .map(|(c, b)| {
                let part = part_of(doc, *c);
                json!({"component": c, "end": end(*b), "part": part})
            })
            .collect();
    }
    if !op.cuts.is_empty() {
        value["cuts"] = op
            .cuts
            .iter()
            .map(|(c, k)| json!({"component": c, "cut": k, "part": part_of(doc, *c)}))
            .collect();
    }
    if let Some(within) = &op.within {
        value["within"] = json!(within);
    }
    if !op.joints.is_empty() {
        value["joints"] = op
            .joints
            .iter()
            .filter_map(|(joint, mounted)| {
                let mut value = component_json(doc, doc.feature(*joint)?.component);
                value["uid"] = json!(joint);
                value["mounted"] = json!(mounted);
                Some(value)
            })
            .collect();
    }
    value
}

/// The derived part that makes a Build part's body.
fn part_of<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<FeatureUid> {
    doc.assembly().component(component)?.build.as_ref()?.part
}

/// A picked thing as the command names it.
fn item_json<K: Kernel>(doc: &Document<K>, item: &DeleteItem) -> Value {
    let a = doc.assembly();
    match item {
        DeleteItem::Occurrence(uid) => {
            let component = a.occurrence(*uid).map(|o| o.component);
            let path = component.and_then(|c| {
                a.paths_to(c)
                    .iter()
                    .find(|path| path.last() == Some(uid))
                    .map(|path| path_text(path))
            });
            json!({"occurrence": path.unwrap_or_else(|| uid.to_string()), "component": component})
        }
        DeleteItem::Body(body) => json!({"body": body}),
        DeleteItem::Feature(uid) => json!({"feature": uid}),
        DeleteItem::Operation(id) => json!({"operation": id}),
    }
}

fn plan_json<K: Kernel>(doc: &Document<K>, plan: &DeleteSetPlan) -> Value {
    let going: Vec<Value> = plan
        .going
        .iter()
        .map(|item| {
            let mut value = item_json(doc, &item.item);
            value["kind"] = json!(item.kind);
            value["name"] = json!(item.name);
            if let Some(profiles) = item.profiles {
                value["profiles"] = json!(profiles);
            }
            if let Some(with) = item.with {
                value["with"] = json!(with);
            }
            value
        })
        .collect();
    let along: Vec<Value> = plan
        .along
        .iter()
        .map(|item| {
            let mut value = match item.what {
                Along::Component(c) => component_json(doc, c),
                Along::Feature(f) => {
                    let mut value = json!({"feature": f, "name": item.name});
                    if let Some(entry) = doc.feature(f) {
                        value["component"] = json!(entry.component);
                        value["occurrences"] = json!(feature_places(doc, f));
                    }
                    value
                }
            };
            value["why"] = json!(item.why);
            value["with"] = json!(item.with);
            value
        })
        .collect();
    let stays: Vec<Value> = plan
        .stays
        .iter()
        .map(|item| {
            let mut value = component_json(doc, item.component);
            value["why"] = json!(item.why);
            if let Some(of) = &item.of {
                value["of"] = json!(of);
            }
            if let Some(feature) = item.feature {
                value["feature"] = json!(feature);
            }
            if let Some(end_b) = item.end_b {
                value["end"] = json!(if end_b { "b" } else { "a" });
            }
            value
        })
        .collect();
    let mut answer = json!({
        "delete": going,
        "along": along,
        "stays": stays,
        "keep": plan.keep.iter().map(|kept| kept_json(doc, kept)).collect::<Vec<_>>(),
        "components": plan.components,
        "features": plan.features,
    });
    // The setups and operations that use what would go, as `delete_plan`
    // has them.
    let gone: BTreeSet<FeatureUid> = plan.features.iter().copied().collect();
    let cam = dependencies::cam_users_of(doc, &gone);
    if !cam.is_empty() {
        answer["cam"] = Value::Array(cam);
    }
    answer
}

/// A picked thing that stays, with `reason` and its fields as `delete_plan`
/// gives them, and `pattern` for a pattern's copy.
fn kept_json<K: Kernel>(doc: &Document<K>, kept: &KeptItem) -> Value {
    let mut value = item_json(doc, &kept.item);
    value["name"] = json!(kept.name);
    match &kept.why {
        KeptWhy::Patterned { pattern } => {
            value["reason"] = json!("pattern");
            value["blocked_by"] = feature_json(doc, *pattern);
        }
        KeptWhy::Protected {
            by,
            component,
            protection,
        } => {
            if let Some(by) = by {
                value["blocked_by"] = feature_json(doc, *by);
            }
            super::delete_plan::protection_json(doc, &mut value, *component, protection);
        }
    }
    value
}
