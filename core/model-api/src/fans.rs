// SPDX-License-Identifier: MIT
//! Fans (mitcad#8138; `reference/solid-features.md`, "Fan"; the feature is
//! `mitcad_model::features::fan`): the `fan` query, what a fan is, and the
//! `fan_start` query, the values a kind and a size begin with.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ApiError, DocumentApi};
use mitcad_model::expr::{Unit, value_to_expression};
use mitcad_model::features::ValueInput;
use mitcad_model::features::fan::report::FanReport;
use mitcad_model::features::fan::start::{Asked, FanOption, HubKind, WheelBlades, start};
use mitcad_model::features::fan::{FanDef, FanKind};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::slot_unit;
use mitcad_model::{Document, FeatureStatus};

/// The `fan` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FanQuery {
    /// The Fan; left out with `preview`.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// The previewed definition's fan instead of the feature's.
    #[serde(default)]
    preview: bool,
}

/// The `fan_start` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FanStartQuery {
    kind: FanKind,
    /// A number, mm, or an expression.
    #[serde(default)]
    size: Option<ValueInput>,
    #[serde(default)]
    hub: Option<HubKind>,
    #[serde(default)]
    blades: WheelBlades,
    #[serde(default)]
    with: BTreeSet<FanOption>,
    #[serde(default)]
    without: BTreeSet<FanOption>,
    /// The values that stay, by the slots of their parameters.
    #[serde(default)]
    keep: BTreeMap<String, ValueInput>,
}

pub(super) fn report_json(report: &FanReport) -> Value {
    json!(report)
}

/// The `fan` query.
pub(super) fn fan_json<K: Kernel>(doc: &Document<K>, query: &FanQuery) -> Result<Value, ApiError> {
    if query.preview {
        let report = doc
            .preview_fan()
            .ok_or_else(|| ApiError("no fan that can be made is being previewed".into()))?;
        let mut value = report_json(&report);
        value["status"] = json!("preview");
        return Ok(value);
    }
    let uid = query
        .uid
        .ok_or_else(|| ApiError("the fan query needs the feature's uid".into()))?;
    let mut value = report_json(&doc.fan_report(uid)?);
    let status = doc.status(uid);
    value["uid"] = json!(uid);
    value["name"] = json!(doc.feature(uid).map(|feature| &feature.name));
    value["status"] = json!(status.map_or("rolled_back", FeatureStatus::as_str));
    if let Some(FeatureStatus::Failed(error)) = status {
        value["error"] = json!(error.text());
    }
    Ok(value)
}

/// What a value of this unit comes to, mm, radians or a fraction.
fn evaluated<K: Kernel>(
    doc: &Document<K>,
    value: &ValueInput,
    unit: Unit,
) -> Result<f64, ApiError> {
    let text = match value {
        ValueInput::Number(number) => return Ok(*number),
        ValueInput::Name(text) => text,
    };
    let kind = if unit == Unit::DEG {
        "angle"
    } else if unit.is_unitless() {
        "ratio"
    } else {
        "length"
    };
    let expression = mitcad_model::internal::values::split_named(text).map_or(&**text, |(_, e)| e);
    let answer = doc
        .query(&json!({"query": "evaluate", "expression": expression, "kind": kind}).to_string())?;
    serde_json::from_str::<Value>(&answer)
        .ok()
        .and_then(|answer| answer["value"].as_f64())
        .ok_or_else(|| ApiError(format!("{text} has no value")))
}

/// The unit a slot's value is written in here.
fn written(slot: &str, value: f64) -> String {
    value_to_expression(value, slot_unit(slot))
}

/// The definition with every value as an expression, and these by their
/// slots.
fn expressions(def: &FanDef<f64>) -> Result<(Value, Map<String, Value>), ApiError> {
    let mut slots = Map::new();
    let def = def.map_params(&mut |slot, value| {
        let text = written(slot, *value);
        slots.insert(slot.to_owned(), json!(text));
        Ok::<_, ApiError>(ValueInput::Name(text))
    })?;
    let mut value = serde_json::to_value(def).map_err(|e| ApiError(e.to_string()))?;
    value["type"] = json!(FanDef::<f64>::TYPE);
    // Where it goes is the caller's.
    if let Some(fields) = value.as_object_mut() {
        fields.remove("center");
    }
    Ok((value, slots))
}

/// The `fan_start` query.
pub(super) fn start_json<K: Kernel>(
    doc: &Document<K>,
    query: FanStartQuery,
) -> Result<Value, ApiError> {
    let size = query
        .size
        .as_ref()
        .map(|size| evaluated(doc, size, Unit::MM))
        .transpose()?;
    let mut keep = BTreeMap::new();
    for (slot, value) in &query.keep {
        let value = evaluated(doc, value, slot_unit(slot))
            .map_err(|e| ApiError(super::words_with_detail(e.0, format!("keep: {slot}"))))?;
        keep.insert(slot.clone(), value);
    }
    let started = start(&Asked {
        kind: query.kind,
        size,
        hub: query.hub,
        blades: query.blades,
        with: query.with,
        without: query.without,
        keep,
    })
    .map_err(ApiError)?;
    let (definition, _) = expressions(&started.definition)?;
    let (full, values) = expressions(&started.full)?;
    Ok(json!({
        "size": started.size,
        "hub": started.hub,
        "options": started.options,
        "definition": definition,
        "full": full,
        "values": values,
        "dropped": started.dropped,
    }))
}
