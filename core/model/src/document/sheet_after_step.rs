// SPDX-License-Identifier: MIT
//! Where Undo or Redo would leave a drawing's sheet (mitcad#6420): what an
//! editor working on the sheet asks before the step runs, as the step may
//! take the sheet or its whole drawing away, or give the sheet another
//! place. Nothing is changed or computed.
//!
//! A sheet has no name of its own that every state keeps: its place and its
//! name change. The states share the sheets that differ in nothing
//! ([`crate::drawing::shared`]), so the sheet is followed by its
//! pointer; one the step itself changes is told by its place, or by its
//! name when the step also changed how many sheets there are.

use super::{Document, ModelError, invalid};
use crate::drawing::def::{Drawing, DrawingUid};
use crate::drawing::shared::SharedSheet;
use crate::kernel::Kernel;

/// A drawing's sheet once Undo or Redo has run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheetAfterStep {
    /// Whether the design still has the drawing.
    pub drawing: bool,
    /// The sheet's place among the drawing's sheets, from 0; None when the
    /// sheet is gone.
    pub sheet: Option<usize>,
}

/// The place in `to` of the sheet `from` has at `index`; None when `to`
/// does not have it.
fn followed(from: &Drawing, to: &Drawing, index: usize) -> Option<usize> {
    let sheet = from.sheets.get(index)?;
    if let Some(same) = to.sheets.iter().position(|s| SharedSheet::ptr_eq(s, sheet)) {
        return Some(same);
    }
    // A sheet that shows something of the others' views changes with their
    // places too (mitcad#6961): the one of its name that has its views.
    if !sheet.elsewhere.is_empty() {
        let ids = |s: &SharedSheet| s.views.iter().map(|v| v.id).collect::<Vec<_>>();
        let own = ids(sheet);
        let same = |s: &SharedSheet| s.name == sheet.name && ids(s) == own;
        if let Some(place) = to.sheets.iter().position(same) {
            return Some(place);
        }
    }
    // Changed by the step, or gone: only a sheet of `to` that `from` does
    // not have too can be it.
    let changed = |s: &SharedSheet| !from.sheets.iter().any(|f| SharedSheet::ptr_eq(f, s));
    if from.sheets.len() == to.sheets.len() && changed(&to.sheets[index]) {
        return Some(index);
    }
    to.sheets
        .iter()
        .position(|s| s.name == sheet.name && changed(s))
}

impl<K: Kernel> Document<K> {
    /// Where Undo (`back`) or Redo would leave the sheet at `index` of a
    /// drawing. Without a step to take, or with one that would be refused
    /// (editing in place, the project's design policy), the sheet stays
    /// where it is. Refused for a drawing or a sheet the design does not
    /// have.
    pub fn sheet_after_step(
        &self,
        back: bool,
        uid: DrawingUid,
        index: usize,
    ) -> Result<SheetAfterStep, ModelError> {
        let drawing = self
            .state
            .drawings
            .iter()
            .find(|d| d.uid == uid)
            .ok_or_else(|| invalid(format!("there is no drawing {uid}")))?;
        if index >= drawing.sheets.len() {
            return Err(invalid(format!("{} has no sheet {index}", drawing.name)));
        }
        let steps = if back { &self.undo } else { &self.redo };
        let step = steps.last().filter(|step| {
            self.in_place_step_allowed(&step.state)
                && self.project_history_refusal(&step.state, back).is_none()
        });
        let Some(step) = step else {
            return Ok(SheetAfterStep {
                drawing: true,
                sheet: Some(index),
            });
        };
        let after = step.state.drawings.iter().find(|d| d.uid == uid);
        Ok(SheetAfterStep {
            drawing: after.is_some(),
            sheet: after.and_then(|after| followed(drawing, after, index)),
        })
    }
}
