// SPDX-License-Identifier: MIT
//! Trim/Extend (mitcad#8196; `reference/build.md`, "Ends trimmed to a
//! face"): the answer of `build_trim`, the query `build_trims` (the design's
//! trimmed ends, and a preview), and what `build_parts` tells of a part with
//! one. Points are in the design's coordinates, lengths millimetres, angles
//! radians.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::ValueInput;
use mitcad_model::internal::build::PartInfo;
use mitcad_model::kernel::Kernel;
use mitcad_model_build::prelude::*;
use mitcad_model_build::{BindInput, TrimAt, TrimInput, TrimNow, TrimPlan};

/// The `build_trims` query: the design's trimmed ends and, with `to` and
/// `members` (`build_trim`'s fields), what that would do.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrimsQuery {
    #[serde(default)]
    to: Option<BindInput>,
    #[serde(default)]
    members: Vec<TrimAt>,
    #[serde(default)]
    gap: Option<ValueInput>,
}

fn end_name(end_b: bool) -> &'static str {
    if end_b { "b" } else { "a" }
}

/// One end's trim: what is done to it, now and then.
fn plan_json(plan: &TrimPlan) -> Value {
    json!({
        "component": plan.component,
        "name": plan.name,
        "end": end_name(plan.end_b),
        "from_length": plan.before,
        "length": plan.after,
        "angle": plan.angle,
        "from": plan.from,
        "point": plan.to,
        "outline": plan.outline,
        "coped": plan.coped,
    })
}

/// A trimmed end's face and gap.
fn trim_json<K: Kernel>(doc: &Document<K>, trim: &TrimNow) -> Value {
    json!({
        "to": {
            "occurrence": trim.to.occurrence.to_string(),
            "geometry": trim.to.geometry,
        },
        "gap": trim.gap.and_then(|id| doc.parameters().value(id)).unwrap_or(0.0),
    })
}

/// What `build_trim` did.
pub(crate) fn trimmed<K: Kernel>(
    doc: &mut Document<K>,
    input: &TrimInput,
) -> Result<Value, ApiError> {
    let (plans, warnings) = doc.build_trim(input)?;
    let ends: Vec<Value> = plans.iter().map(plan_json).collect();
    let mut answer = json!({"ends": ends, "count": ends.len()});
    if !warnings.is_empty() {
        answer["warnings"] = json!(warnings);
    }
    Ok(answer)
}

/// The `build_trims` query's answer.
pub(crate) fn trims_json<K: Kernel>(
    doc: &Document<K>,
    query: &TrimsQuery,
) -> Result<Value, ApiError> {
    let mut trims = Vec::new();
    for info in doc.build_parts_info() {
        for end_b in [false, true] {
            if let Some(trim) = doc.trim_on(info.component, end_b) {
                let mut value = trim_json(doc, &trim);
                value["component"] = json!(info.component);
                value["end"] = json!(end_name(end_b));
                trims.push(value);
            }
        }
    }
    let mut answer = json!({"trims": trims});
    let Some(to) = &query.to else {
        return Ok(answer);
    };
    let input = TrimInput {
        to: to.clone(),
        members: query.members.clone(),
        gap: query.gap.clone(),
    };
    let mut ends = Vec::new();
    let mut problems = Vec::new();
    match doc.plan_trims(&input) {
        Ok(plans) => {
            for plan in plans {
                match plan {
                    Ok(plan) => ends.push(plan_json(&plan)),
                    Err((component, text)) => {
                        problems.push(json!({"component": component, "problem": text}));
                    }
                }
            }
        }
        Err(e) => problems.push(json!({"component": null, "problem": e.to_string()})),
    }
    answer["ends"] = json!(ends);
    answer["problems"] = json!(problems);
    Ok(answer)
}

/// `build_parts`: the faces a part's ends are trimmed to, as `trims`.
pub(crate) fn add_to_part<K: Kernel>(doc: &Document<K>, info: &PartInfo, part: &mut Value) {
    if info.end_turns == [None; 2] && info.record.bound.is_empty() {
        return;
    }
    let trims = [false, true].map(|b| {
        doc.trim_on(info.component, b)
            .map(|trim| trim_json(doc, &trim))
    });
    if trims.iter().any(Option::is_some) {
        let [a, b] = trims;
        part["trims"] = json!({"a": a, "b": b});
    }
}
