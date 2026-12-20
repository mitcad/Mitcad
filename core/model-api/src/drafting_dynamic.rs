// SPDX-License-Identifier: MIT
//! A dynamic block reference's values of 2D drafting (mitcad#5191;
//! `reference/drafting.md` "2D drafting: dynamic block values"):
//! `drafting_set_dynamic_value` sets a reference's value of a parameter
//! of its dynamic block (a distance, an XY parameter's two, a flip's
//! state, the visibility state, a lookup row) as one undo step, keeping
//! its other values. The query `drafting_dynamic_blocks`
//! (`drafting_xref.rs`) gives the parameters and the values references
//! hold.
//!
//! The work is the drafting crate's (`mitcad_drafting::dynamic`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::dynamic::{DynamicValue, set_dynamic_value};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingDynamicCommand {
        "drafting_set_dynamic_value" => SetDynamicValue {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A dynamic block's reference.
            reference: Handle,
            /// The parameter, by its name or label (any case).
            parameter: String,
            /// A number (a distance), two numbers (an XY parameter's
            /// horizontal and vertical distances) or a text (a flip's
            /// state, a visibility state, a lookup row).
            value: DynamicValue,
            /// A sheet (from 0): the reference is in its paper space; else
            /// in the model space.
            #[serde(default)]
            sheet: Option<usize>,
        },
    }
}

/// A value as the undo step names it.
fn shown(value: &DynamicValue) -> String {
    match value {
        DynamicValue::Number(v) => v.to_string(),
        DynamicValue::Pair([x, y]) => format!("{x}, {y}"),
        DynamicValue::Text(t) => t.clone(),
    }
}

/// Runs a dynamic block value command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingDynamicCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingDynamicCommand::SetDynamicValue {
            drawing,
            reference,
            parameter,
            value,
            sheet,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let set = set_dynamic_value(drafting, &id, reference, &parameter, &value)
                .map_err(ApiError)?;
            let label = format!("Set {} to {}", set.parameter, shown(&set.value));
            doc.set_drawing(uid, label, changed)?;
            let mut result = json!(set);
            result["drawing"] = json!(uid);
            Ok(result)
        }
    }
}
