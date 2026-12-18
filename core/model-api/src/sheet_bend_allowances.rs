// SPDX-License-Identifier: MIT
//! The `sheet_bend_table` query (mitcad#3122; reference/sheet-metal.md, "Bend tables
//! and unfold equations"): the bend tables MitCad ships, and a bend
//! table's rows and CSV text (its export), of sheet rules, of an allowance
//! as a command would give it, or of a shipped table.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::sheet::Allowance;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sheet::allowance_table::{BEND_TABLE_PRESETS, write_csv};

/// The `sheet_bend_table` query: at most one of its fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BendTableQuery {
    /// Sheet rules whose allowance is a bend table.
    #[serde(default)]
    rules: Option<FeatureUid>,
    /// An allowance as `sheet_rules` takes it (`{"type":"bend_table",…}`,
    /// with rows, `preset` or `csv`).
    #[serde(default)]
    allowance: Option<Value>,
    /// A shipped table's id.
    #[serde(default)]
    preset: Option<String>,
}

/// The shipped tables, and the table the query names.
pub(super) fn bend_table_json<K: Kernel>(
    doc: &Document<K>,
    query: &BendTableQuery,
) -> Result<Value, ApiError> {
    let presets: Vec<Value> = BEND_TABLE_PRESETS
        .iter()
        .map(|p| json!({"id": p.id, "label": p.label, "rows": p.rows().len()}))
        .collect();
    let given = [
        query.rules.is_some(),
        query.allowance.is_some(),
        query.preset.is_some(),
    ];
    if given.iter().filter(|g| **g).count() > 1 {
        return Err(ApiError(
            "sheet_bend_table takes one of rules, allowance and preset".into(),
        ));
    }
    let table: Option<Allowance<Value>> = if let Some(uid) = query.rules {
        let entry = doc
            .feature(uid)
            .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
        let FeatureDef::SheetRules(rules) = &entry.def else {
            return Err(ApiError(format!("{} is not sheet rules", entry.name)));
        };
        Some(
            rules
                .allowance
                .map("allowance", &mut |_, _| Ok::<_, ()>(Value::Null))
                .expect("never fails"),
        )
    } else if let Some(allowance) = &query.allowance {
        Some(
            serde_json::from_value(allowance.clone())
                .map_err(|e| ApiError(format!("invalid allowance: {e}")))?,
        )
    } else {
        query.preset.as_ref().map(|id| Allowance::BendTable {
            values: Default::default(),
            preset: Some(id.clone()),
            rows: Vec::new(),
            csv: None,
        })
    };
    let mut value = json!({"presets": presets});
    if let Some(mut table) = table {
        table.settle().map_err(ApiError)?;
        let Allowance::BendTable {
            values,
            preset,
            rows,
            ..
        } = &table
        else {
            return Err(ApiError(format!(
                "the allowance is a {}, not a bend table",
                table.kind().replace('_', " ")
            )));
        };
        value["values"] = json!(values);
        value["preset"] = json!(preset);
        value["rows"] = json!(rows);
        value["csv"] = json!(write_csv(*values, rows));
    }
    Ok(value)
}
