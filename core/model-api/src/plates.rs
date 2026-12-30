// SPDX-License-Identifier: MIT
//! Convert Solids to Sheet Parts (`reference/sheet-metal.md`,
//! "convert_sheet_parts"): the query `detect_sheet_parts`, by
//! `Document::detect_sheet_parts`, and the command `convert_sheet_parts`,
//! by `Document::convert_sheet_parts`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::PlateLimits;
use mitcad_model::cam::{CamValue, ValueKind};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;

/// What counts as a plate, as a query and a command give it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Limits {
    #[serde(default)]
    min_thickness: Option<CamValue>,
    #[serde(default)]
    max_thickness: Option<CamValue>,
    #[serde(default)]
    min_width_ratio: Option<f64>,
}

impl Limits {
    fn worked_out<K: Kernel>(&self, doc: &Document<K>) -> Result<PlateLimits, ApiError> {
        let mut limits = PlateLimits::default();
        let length = |value: &CamValue| {
            value
                .evaluate(doc.parameters(), ValueKind::Length)
                .map_err(ApiError)
        };
        if let Some(value) = &self.min_thickness {
            limits.min_thickness = length(value)?;
        }
        if let Some(value) = &self.max_thickness {
            limits.max_thickness = length(value)?;
        }
        if let Some(value) = self.min_width_ratio {
            limits.min_width_ratio = value;
        }
        if limits.min_thickness <= 0.0 || limits.max_thickness < limits.min_thickness {
            return Err(ApiError(
                "the thinnest plate must be above zero and not thicker than the thickest"
                    .to_owned(),
            ));
        }
        if !(limits.min_width_ratio >= 1.0 && limits.min_width_ratio.is_finite()) {
            return Err(ApiError(
                "a plate's shorter side must be at least one thickness".to_owned(),
            ));
        }
        Ok(limits)
    }
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PlatesCommand {
        "convert_sheet_parts" => Convert {
            /// The solids to convert, at the timeline marker.
            bodies: Vec<BodyUid>,
            #[serde(default)]
            limits: Limits,
        },
    }
}

/// The `detect_sheet_parts` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DetectSheetPartsQuery {
    #[serde(default)]
    limits: Limits,
}

/// Runs the command; the answer names what was converted and what was not.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PlatesCommand,
) -> Result<Value, ApiError> {
    let PlatesCommand::Convert { bodies, limits } = command;
    let limits = limits.worked_out(doc)?;
    let done = doc.convert_sheet_parts(&bodies, &limits)?;
    let row = |body: &BodyUid| json!({"body": body, "name": doc.body_name(*body)});
    Ok(json!({
        "converted": done.converted.iter().map(|(body, feature, rules)| {
            let mut row = row(body);
            row["feature"] = json!(feature);
            row["rules"] = json!(rules);
            row
        }).collect::<Vec<_>>(),
        "failed": done.failed.iter().map(|(body, why)| {
            let mut row = row(body);
            row["reason"] = json!(why);
            row
        }).collect::<Vec<_>>(),
        "already": done.already.iter().map(row).collect::<Vec<_>>(),
        "rules": done.rules,
    }))
}

/// The query's answer: every solid of the design with what it is.
pub(crate) fn detect<K: Kernel>(
    doc: &Document<K>,
    query: &DetectSheetPartsQuery,
) -> Result<Value, ApiError> {
    let limits = query.limits.worked_out(doc)?;
    Ok(doc.detect_sheet_parts_json(&limits))
}
