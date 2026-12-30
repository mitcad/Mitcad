// SPDX-License-Identifier: MIT
//! The `delete_plan` query (mitcad#7409, cloud report #2523): what deleting
//! several features takes before anything changes, and which of them stay
//! because they, or a feature that would go with them, are in a component
//! this design cannot change. The rule itself:
//! `core/model/src/document/delete_plan.rs`.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, dependencies};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, KeptFeature, Protection};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeletePlanQuery {
    /// The features to delete, in any order.
    uids: Vec<FeatureUid>,
}

pub(crate) fn answer<K: Kernel>(
    doc: &Document<K>,
    query: &DeletePlanQuery,
) -> Result<Value, ApiError> {
    let plan = doc.delete_plan(&query.uids)?;
    let features = |uids: &[FeatureUid]| -> Vec<Value> {
        uids.iter()
            .map(|uid| json!({"uid": uid, "name": name(doc, *uid)}))
            .collect()
    };
    let mut answer = json!({
        "delete": features(&plan.delete),
        "dependents": features(&plan.dependents),
        "keep": plan.keep.iter().map(|kept| kept_json(doc, kept)).collect::<Vec<_>>(),
    });
    // The setups and operations that use what would go, as `dependents` has
    // them (mitcad#7223).
    let gone: BTreeSet<FeatureUid> = plan
        .delete
        .iter()
        .chain(&plan.dependents)
        .copied()
        .collect();
    let cam = dependencies::cam_users_of(doc, &gone);
    if !cam.is_empty() {
        answer["cam"] = Value::Array(cam);
    }
    Ok(answer)
}

fn name<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Option<String> {
    doc.feature(uid).map(|f| f.name.clone())
}

fn kept_json<K: Kernel>(doc: &Document<K>, kept: &KeptFeature) -> Value {
    let mut value = json!({
        "uid": kept.feature,
        "name": name(doc, kept.feature),
        "blocked_by": {"uid": kept.blocked_by, "name": name(doc, kept.blocked_by)},
    });
    protection_json(doc, &mut value, kept.component, &kept.protection);
    value
}

/// Why a component's things cannot be changed here, as `keep` gives it
/// (`delete_set_plan` too): `component`, `component_name`, `reason` and its
/// fields.
pub(crate) fn protection_json<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
    component: ComponentUid,
    protection: &Protection,
) {
    let assembly = doc.assembly();
    value["component"] = json!(component);
    value["component_name"] = json!(assembly.name(component));
    match protection {
        Protection::InPlace => value["reason"] = json!("in_place"),
        Protection::Linked { link } => {
            value["reason"] = json!("linked");
            value["link"] = json!(link);
        }
        Protection::PartOf { owner, link } => {
            value["reason"] = json!("part_of_linked");
            value["owner"] = json!(owner);
            value["owner_name"] = json!(assembly.name(*owner));
            value["link"] = json!(link);
        }
    }
}
