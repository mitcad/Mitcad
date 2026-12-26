// SPDX-License-Identifier: MIT
//! The `drawing_sheet_after` query (mitcad#6420; reference/drawing-views.md,
//! "A sheet after Undo or Redo"): where Undo or Redo would leave a sheet of
//! a drawing, asked before the step runs by an editor working on the sheet.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

/// The step asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Undo,
    Redo,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetAfterQuery {
    drawing: String,
    /// From 0.
    sheet: usize,
    step: Step,
}

pub(super) fn sheet_after_json<K: Kernel>(
    doc: &Document<K>,
    q: &SheetAfterQuery,
) -> Result<Value, ApiError> {
    let uid = doc.find_drawing(&q.drawing)?.uid;
    let after = doc.sheet_after_step(q.step == Step::Undo, uid, q.sheet)?;
    Ok(json!({"drawing": uid, "drawing_stays": after.drawing, "sheet": after.sheet}))
}
