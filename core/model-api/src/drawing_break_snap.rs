// SPDX-License-Identifier: MIT
//! Where a Break's clicks snap (mitcad#4712, GitHub #1609; reference/drawing-views.md,
//! "Breaks in line with the parent"): the `drawing_pick` query asked with
//! `break` (the Break's direction) and `want: "snap"`.
//!
//! A view in line with its parent shares, along the sheet axis both keep,
//! the coordinate of its plane with it (both from the component's origin).
//! A click near a side of a band its parent takes out across that axis
//! snaps to that side: near where the view itself shows that coordinate,
//! or near the parent's break line (drawn where the band closes, not where
//! the band lies). Either way the band's own side is what the click gets,
//! so that a break made on it takes out the same band of the model. Then
//! the view's points snap as for any line, and last, while the drawing's
//! Snap to Grid is on, the click's coordinate along the Break's direction
//! snaps to the sheet's grid, as the `drawing_snap` query's `along` does
//! for a break's side (mitcad#4635). The application asks for the band
//! sides before its grid snap, so they come first there too. Shift or Alt
//! in the application asks nothing: the click stays where it is.

use serde_json::{Value, json};

use super::drawings::view_map;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::def::{BreakDirection, DrawingSheet};
use mitcad_model_drawing::grid;

/// The `drawing_pick` answer of a Break's click at `at` (sheet mm) on view
/// `id` that snaps to a side of a band its parent takes out across
/// `direction` (mitcad#4712), within `reach` paper mm of where the view
/// shows that side or of the parent's break line for it; the nearest one.
/// None when the view is not in line with its parent along that axis or
/// no side is near.
pub(super) fn parent_side(
    sheet: &DrawingSheet,
    id: u32,
    direction: BreakDirection,
    at: P2,
    reach: f64,
) -> Option<Value> {
    let k = direction.axis();
    if sheet.aligned_axis(id) != Some(k) {
        return None;
    }
    let view = sheet.view(id)?;
    let parent = sheet.view(view.kind.parent()?)?;
    let own = view_map(sheet, view);
    let theirs = view_map(sheet, parent);
    // The sheet coordinate along `k` a map gives a view coordinate.
    let along = |map: &mitcad_model_drawing::clip::ViewMap, v: f64| {
        let mut p = [0.0; 2];
        p[k] = v;
        map.at(p)[k]
    };
    let mut best: Option<(f64, f64, f64, &'static str)> = None;
    for band in sheet
        .breaks(parent.id)
        .into_iter()
        .filter(|b| b.direction == direction)
    {
        for (value, side) in [(band.from, "start"), (band.to, "end")] {
            let target = along(&own, value);
            let mark = along(&theirs, value);
            let distance = (at[k] - target).abs().min((at[k] - mark).abs());
            if distance <= reach && best.is_none_or(|(d, ..)| distance < d) {
                best = Some((distance, value, target, side));
            }
        }
    }
    let (_, value, target, side) = best?;
    let mut snapped = at;
    snapped[k] = target;
    Some(json!({
        "view": id,
        "pick": {"break_side": {"view": parent.id, "at": value, "side": side}},
        "seen": "break_side",
        "at": snapped,
        "items": [{"point": snapped}],
    }))
}

/// The `drawing_pick` answer of a Break's click at `at` (sheet mm) on view
/// `id` that snaps along `direction` to the sheet's grid of `step` paper
/// mm (mitcad#4712), as `drawing_snap`'s `along` puts a break's side
/// (mitcad#4635): the drawing's Snap to Grid, last, when nothing of the
/// view is near.
pub(super) fn grid_side(
    sheet: &DrawingSheet,
    id: u32,
    direction: BreakDirection,
    at: P2,
    step: f64,
) -> Option<Value> {
    sheet.view(id)?;
    let k = direction.axis();
    let mut snapped = at;
    snapped[k] = grid::nearest(at[k], 0.0, step);
    Some(json!({
        "view": id,
        "pick": {"grid": true},
        "seen": "grid",
        "at": snapped,
        "items": [{"point": snapped}],
    }))
}
