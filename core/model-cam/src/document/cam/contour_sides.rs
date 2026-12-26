// SPDX-License-Identifier: MIT
//! A Contour's outlines each cut on its own side (mitcad#3018, GitHub
//! mitcad/Mitcad#1030). Beside the line a Contour numbers its outlines
//! from 1 in one order, the outer and open outlines of its picks as
//! [`Document::cam_outlines`] gives them; `flipped_outlines` lists those cut
//! on the other side of their line from the operation's Side. The same
//! numbering serves the `cam_contour_outlines` query (the panel's arrows),
//! the edits and Generate (`contour_sides`).
//!
//! **Edits.** A flip belongs to its outline, not to its number: when an
//! edit changes the picks without giving `flipped_outlines`, each flipped
//! outline is looked up among the new picks' outlines (the same outline
//! within the outlines' tolerance, wherever it starts and whichever way it
//! runs) and keeps its flip under its new number; one no longer picked
//! loses it. So a reordered, added or removed pick never flips another
//! outline. An edit that gives `flipped_outlines` numbers them for its own
//! picks. The panel carries its typed numbers the same way when its picks
//! change (the query's `flipped_for`).

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::Contour;
use mitcad_cam::ops::Side;
use mitcad_vec3::{add, scale};
use serde_json::{Value, json};

use super::{
    Document, ModelError, NO_KIND, contour_sides, invalid, middle_height, outline_flipped,
    outline_side,
};
use crate::cam::outline::TOLERANCE;
use crate::cam::{CamInput, CamOperation, CamOperationInput, CamSetup, SetupRef};
use crate::kernel::Kernel;

/// Commands and queries of this file, on a document.
pub trait CamContourSidesCommands<K: Kernel> {
    /// The `cam_contour_outlines` query: a new or edited Contour's
    /// numbered outlines, each with an arrow halfway along it to the side
    /// the tool runs on, in model coordinates: `{outlines: [{number,
    /// closed, flipped, side, at, toward}], flipped_outlines}` (`at` and
    /// `toward` for the closed ones and the open ones whose part side can
    /// be told, mitcad#3016), with `error` in
    /// words when the outlines cannot be read or a flipped one is past
    /// them; no outlines on the line, for another operation and on a
    /// lathe. `flipped_for`: the picks the typed flipped outlines are
    /// numbered for, carried onto `input`'s picks (the answer's
    /// `flipped_outlines`); without it an edit's picks carry the saved
    /// flips as `cam_operation_edit` does. The design is unchanged.
    fn cam_contour_outlines_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        input: CamOperationInput,
        flipped_for: Option<Vec<CamInput>>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamContourSidesCommands<K> for Document<K> {
    fn cam_contour_outlines_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        input: CamOperationInput,
        flipped_for: Option<Vec<CamInput>>,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[self.cam_setup_index(setup)?];
        let saved = match operation {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state().cam.setups[s].operations[o].clone()
            }
            None => {
                let kind = input.kind.clone().ok_or_else(|| invalid(NO_KIND))?;
                self.new_cam_operation(setup, 0, String::new(), kind, input.tool.unwrap_or(0))
            }
        };
        let given = input.flipped_outlines.is_some();
        let mut op = saved.clone();
        input.apply(&mut op);
        let mut answer = json!({});
        let carried = match flipped_for {
            // The flips as typed, numbered for the panel's earlier picks.
            Some(inputs) => {
                let mut before = op.clone();
                before.inputs = inputs;
                self.cam_edited_flips(setup, &before, &mut op, false)
            }
            None => self.cam_edited_flips(setup, &saved, &mut op, given),
        };
        if let Err(e) = carried {
            answer["error"] = json!(e.to_string());
        }
        answer["flipped_outlines"] = json!(op.flipped_outlines);
        answer["outlines"] = json!([]);
        let side = match op.kind.contour_side() {
            Some(side) if side != Side::On && !self.cam_on_lathe(setup) => side,
            _ => return Ok(answer),
        };
        let found = self.cam_setup_frame(setup).and_then(|sf| {
            let outlines = self.cam_outlines(&op, &sf)?;
            Ok((sf, outlines))
        });
        let (sf, all) = match found {
            Ok(found) => found,
            Err(e) => {
                answer["error"] = json!(e);
                return Ok(answer);
            }
        };
        let outlines = &all.contours;
        let mut out = Vec::new();
        for (k, (c, z)) in outlines.iter().enumerate() {
            // A 2D Chamfer's sloped edge chain (mitcad#4157) at its height
            // halfway along its longest segment.
            let z = &all
                .sloped_heights(k)
                .map_or(*z, |heights| middle_height(c, heights));
            let own = outline_side(&op, side, k);
            let mut entry = json!({
                "number": k + 1,
                "closed": c.closed,
                "flipped": outline_flipped(&op, k),
                "side": own,
            });
            // Counter-clockwise, outside lies on the right of its way; an
            // open outline run with the part on its left has it there too
            // (mitcad#3016), and no arrow when its part side cannot be told.
            let oriented = if c.closed {
                Some(c.oriented(true))
            } else {
                self.cam_part_on_left(setup, &sf, c, *z)
                    .ok()
                    .map(|left| if left { c.clone() } else { c.reversed() })
            };
            if let Some((middle, way)) = oriented.and_then(|o| o.halfway()) {
                let right = [way[1], -way[0]];
                let toward = if own == Side::Outside {
                    right
                } else {
                    [-right[0], -right[1]]
                };
                entry["at"] = json!(sf.frame.to_model([middle[0], middle[1], *z]));
                entry["toward"] = json!(add(
                    scale(sf.frame.x, toward[0]),
                    scale(sf.frame.y, toward[1])
                ));
            }
            out.push(entry);
        }
        answer["outlines"] = json!(out);
        if let Err(e) = contour_sides(&op, side, outlines.len()) {
            answer["error"] = json!(e);
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamContourSidesOps<K: Kernel> {
    /// A Contour's numbered outlines (those it cuts beside the line, in
    /// order) with their heights, in the setup's work coordinates.
    fn cam_numbered_outlines(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
    ) -> Result<Vec<(Contour, f64)>, String>;

    /// `before`'s flipped outlines carried onto `after`'s outlines: each
    /// flip to the same outline among `after`'s, by its number there;
    /// dropped when that outline is not among them (nor when its number
    /// was past `before`'s outlines). Err when either's outlines cannot be
    /// read.
    fn cam_carry_flips(
        &self,
        setup: &CamSetup,
        before: &CamOperation,
        after: &CamOperation,
    ) -> Result<Vec<u32>, String>;

    /// The flipped outlines of `edited`, `saved` with an edit applied
    /// (`given`: the edit gave `flipped_outlines`): those given; else, when
    /// the picks changed, the saved ones carried onto the new outlines;
    /// none on another operation than a Contour.
    fn cam_edited_flips(
        &self,
        setup: &CamSetup,
        saved: &CamOperation,
        edited: &mut CamOperation,
        given: bool,
    ) -> Result<(), ModelError>;

    /// Refuses flipped outlines on a lathe's live tool and, where the
    /// outlines can be read, one past them (Generate refuses it too, as the
    /// outlines change with the design).
    fn cam_check_flips(&self, setup: &CamSetup, op: &CamOperation) -> Result<(), ModelError>;
}

impl<K: Kernel> CamContourSidesOps<K> for Document<K> {
    fn cam_numbered_outlines(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
    ) -> Result<Vec<(Contour, f64)>, String> {
        let sf = self.cam_setup_frame(setup)?;
        Ok(self.cam_outlines(op, &sf)?.contours)
    }

    fn cam_carry_flips(
        &self,
        setup: &CamSetup,
        before: &CamOperation,
        after: &CamOperation,
    ) -> Result<Vec<u32>, String> {
        if before.flipped_outlines.is_empty() {
            return Ok(Vec::new());
        }
        let old = self.cam_numbered_outlines(setup, before)?;
        let new = self.cam_numbered_outlines(setup, after)?;
        let mut carried: Vec<u32> = before
            .flipped_outlines
            .iter()
            .filter_map(|&n| {
                let (c, z) = old.get(usize::try_from(n).ok()?.checked_sub(1)?)?;
                let k = new.iter().position(|(d, w)| {
                    (z - w).abs() <= TOLERANCE && c.same_outline(d, TOLERANCE)
                })?;
                u32::try_from(k + 1).ok()
            })
            .collect();
        carried.sort_unstable();
        carried.dedup();
        Ok(carried)
    }

    fn cam_edited_flips(
        &self,
        setup: &CamSetup,
        saved: &CamOperation,
        edited: &mut CamOperation,
        given: bool,
    ) -> Result<(), ModelError> {
        if given || saved.flipped_outlines.is_empty() {
            return Ok(());
        }
        if edited.kind.contour_side().is_none() {
            edited.flipped_outlines.clear();
            return Ok(());
        }
        if saved.inputs == edited.inputs {
            return Ok(());
        }
        edited.flipped_outlines = self
            .cam_carry_flips(setup, saved, edited)
            .map_err(|e| {
                invalid(format!(
                    "{e} The flipped outlines cannot be carried over to the new selection: give Flipped Outlines with the change."
                ))
            })?;
        Ok(())
    }

    fn cam_check_flips(&self, setup: &CamSetup, op: &CamOperation) -> Result<(), ModelError> {
        if op.flipped_outlines.is_empty() {
            return Ok(());
        }
        if self.cam_on_lathe(setup) {
            return Err(invalid(
                "Outlines are flipped to their other side only in a Contour or a 2D Chamfer on a mill.",
            ));
        }
        let Some(side) = op.kind.contour_side() else {
            return Ok(());
        };
        match self.cam_numbered_outlines(setup, op) {
            Ok(outlines) => contour_sides(op, side, outlines.len())
                .map(|_| ())
                .map_err(invalid),
            // Generate says what is wrong with the picks.
            Err(_) => Ok(()),
        }
    }
}
