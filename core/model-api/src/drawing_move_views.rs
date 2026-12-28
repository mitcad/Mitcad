// SPDX-License-Identifier: MIT
//! Views moved to another sheet of their drawing (mitcad#6961,
//! `mitcad_model_drawing::elsewhere`; reference/drawing-views.md, "Views
//! moved to another sheet"): the command `move_drawing_views`, one undo
//! step.
//!
//! What moves is the same view with everything on it, not a copy. It keeps
//! its place on the sheet when it fits there: inside the frame, off the
//! title block and clear of the other views. Otherwise the views moved
//! together go, as they stand to each other, where a new view would: inside
//! the sheet's area for views, clear of the others.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drafting_viewports::{moved_frames, put_frames};
use super::drawing_linked;
use super::drawings::{DrawingsOps, align, align_followers, clear_of, view_area};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::compose::{self, Bounds};
use mitcad_model_drawing::def::{Drawing, DrawingSheet};

/// `move_drawing_views`: views of a drawing and the sheet they go on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MoveViewsCommand {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// The views, by id, of any of its sheets.
    views: Vec<u32>,
    /// The sheet they go on, from 0.
    sheet: usize,
}

/// Whether two boxes share more than an edge.
fn overlap(a: &Bounds, b: &Bounds) -> bool {
    (0..2).all(|k| a.min[k] < b.max[k] - 1e-6 && b.min[k] < a.max[k] - 1e-6)
}

/// Whether a box lies in the one between two corners.
fn inside(b: &Bounds, (lo, hi): (P2, P2)) -> bool {
    (0..2).all(|k| b.min[k] >= lo[k] - 1e-6 && b.max[k] <= hi[k] + 1e-6)
}

/// What a view on the sheet stays inside, and the boxes of what its
/// template draws in there: its title block and a revision table in its
/// frame's corner.
fn paper(sheet: &DrawingSheet) -> ((P2, P2), Vec<Bounds>) {
    let (width, height) = sheet.dimensions();
    let corners = |(min, max): (P2, P2)| Bounds { min, max };
    let Some(t) = &sheet.template else {
        return (
            compose::frame(width, height),
            vec![corners(compose::title_box(width, height))],
        );
    };
    let mut taken = Vec::new();
    if t.show_title_block {
        let (min, max) = t.title_box(width, height);
        taken.push(Bounds {
            min,
            max: [max[0], max[1] + t.revision_room()],
        });
    }
    taken.extend(t.corner_table(width, height).map(corners));
    let edges = if t.show_frame {
        t.frame(width, height)
    } else {
        ([0.0, 0.0], [width, height])
    };
    (edges, taken)
}

/// The boxes on the sheet `si`: of the views `moved` together, and of each
/// of the others. A hidden view has none; one that cannot be drawn stands
/// at its place.
fn boxes<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    moved: &[u32],
) -> (Bounds, Vec<Bounds>) {
    let sheet = &drawing.sheets[si];
    let evaluated = doc.evaluate_views(drawing, si);
    let mut all = Bounds::empty();
    let mut others = Vec::new();
    let mut take = |id: u32, b: Bounds| {
        if b.is_empty() {
            return;
        }
        if moved.contains(&id) {
            all.add(b.min);
            all.add(b.max);
        } else {
            others.push(b);
        }
    };
    for view in sheet.views.iter().filter(|v| !v.hidden) {
        let b = match evaluated.index_of.get(&view.id) {
            Some(&i) => evaluated.views[i].sheet_box(),
            None => Bounds {
                min: view.place,
                max: view.place,
            },
        };
        take(view.id, b);
    }
    for view in sheet.linked.iter().filter(|v| !v.hidden) {
        let drawn = drawing_linked::linked_drawn(doc, view, None)
            .ok()
            .and_then(|d| drawing_linked::sheet_box(view, &d));
        let [min, max] = drawn.unwrap_or([view.place, view.place]);
        take(view.id, Bounds { min, max });
    }
    (all, others)
}

/// How far the views moved go from where they stood to where they are put
/// on the sheet; None when they stay.
fn shift_to_fit(sheet: &DrawingSheet, views: &Bounds, others: &[Bounds]) -> Option<P2> {
    if views.is_empty() {
        return None;
    }
    let (edges, taken) = paper(sheet);
    if inside(views, edges) && !others.iter().chain(&taken).any(|b| overlap(views, b)) {
        return None;
    }
    let area = view_area(sheet);
    let size = [views.width(), views.height()];
    let center = views.center();
    let (lo, hi) = area;
    let target: P2 = std::array::from_fn(|k| {
        let (first, last) = (lo[k] + size[k] / 2.0, hi[k] - size[k] / 2.0);
        if first > last {
            (lo[k] + hi[k]) / 2.0
        } else {
            center[k].clamp(first, last)
        }
    });
    // Along the sheet first, as a new view goes, then up and down it.
    let clear = |at: P2| {
        let b = Bounds {
            min: [at[0] - size[0] / 2.0, at[1] - size[1] / 2.0],
            max: [at[0] + size[0] / 2.0, at[1] + size[1] / 2.0],
        };
        !others.iter().any(|o| overlap(&b, o))
    };
    let along = clear_of(others, area, target, size, [1.0, 0.0], true);
    let at = if clear(along) {
        along
    } else {
        clear_of(others, area, target, size, [0.0, 1.0], true)
    };
    let by = [at[0] - center[0], at[1] - center[1]];
    (by[0].hypot(by[1]) > 1e-9).then_some(by)
}

/// A Cancel while its views were worked out rejects the command.
fn stopped<K: Kernel>(doc: &Document<K>) -> Result<(), ApiError> {
    if doc.monitor().is_some_and(|m| m.is_cancelled()) {
        return Err(ModelError::Cancelled.into());
    }
    Ok(())
}

/// Runs `move_drawing_views`; no undo step when every view is on the sheet
/// already.
pub(super) fn move_views<K: Kernel>(
    doc: &mut Document<K>,
    c: &MoveViewsCommand,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(&c.drawing)?.clone();
    if c.views.is_empty() {
        return Err(ApiError("give the views to move".to_owned()));
    }
    let si = c.sheet;
    let mut changed = old.clone();
    let frames = moved_frames(&mut changed, &c.views, si)?;
    let moved = changed.move_views(&c.views, si).map_err(ApiError)?;
    if moved.views.is_empty() {
        return Ok(json!({"drawing": old.uid, "sheet": si, "views": [], "links_removed": 0}));
    }
    align(&mut changed.sheets[si]);
    let (views, others) = boxes(doc, &changed, si, &moved.views);
    stopped(doc)?;
    if let Some(by) = shift_to_fit(&changed.sheets[si], &views, &others) {
        changed.shift_moved(si, &moved, by);
        align(&mut changed.sheets[si]);
    }
    // A sheet whose first base view left or came has another scale, and the
    // views at it with it (mitcad#6965).
    align_followers(&mut changed, &old);
    put_frames(&mut changed, si, frames)?;
    changed.check().map_err(ApiError)?;
    // The sheet as it is drawn next, in this command's job.
    doc.evaluate_views(&changed, si);
    stopped(doc)?;
    let what = match (moved.views.as_slice(), c.views.as_slice()) {
        // The view asked for, with a revolved cross-section on it or not.
        (_, &[id]) | (&[id], _) => match old.model_space_number(id) {
            Some(n) => format!("Model Space View {n}"),
            None => format!("view {id}"),
        },
        (views, _) => format!("{} views", views.len()),
    };
    let label = format!("Move {what} to {} of {}", old.sheets[si].name, old.name);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({
        "drawing": old.uid,
        "sheet": si,
        "views": moved.views,
        "links_removed": moved.links_removed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet as the app makes one, with nothing on it.
    fn sheet() -> DrawingSheet {
        serde_json::from_value(json!({"name": "Sheet2"})).unwrap()
    }

    fn at(min: P2, max: P2) -> Bounds {
        Bounds { min, max }
    }

    #[test]
    fn views_keep_their_place_when_it_is_free() {
        let sheet = sheet();
        let views = at([100.0, 150.0], [140.0, 180.0]);
        assert_eq!(shift_to_fit(&sheet, &views, &[]), None);
        let beside = at([141.0, 150.0], [180.0, 180.0]);
        assert_eq!(shift_to_fit(&sheet, &views, &[beside]), None);
        assert_eq!(shift_to_fit(&sheet, &Bounds::empty(), &[beside]), None);
    }

    #[test]
    fn views_on_another_view_go_clear_of_it_along_the_sheet() {
        let sheet = sheet();
        let views = at([100.0, 150.0], [140.0, 180.0]);
        let other = at([110.0, 140.0], [150.0, 190.0]);
        let by = shift_to_fit(&sheet, &views, &[other]).expect("moved");
        assert_eq!(by[1], 0.0, "{by:?}");
        let now = at(
            [views.min[0] + by[0], views.min[1]],
            [views.max[0] + by[0], views.max[1]],
        );
        assert!(!overlap(&now, &other), "{now:?}");
        assert!(inside(&now, view_area(&sheet)), "{now:?}");
    }

    /// A view (1), a view projected from it on Sheet2 (2) and a revolved
    /// cross-section on that one (3): 1 drawn at half its scale, 3 stays on
    /// its line.
    #[test]
    fn views_in_line_on_another_sheet_stay_so_at_a_new_scale() {
        let mut old: Drawing = serde_json::from_value(json!({
            "uid": "D1",
            "name": "Drawing1",
            "sheets": [
                {"name": "Sheet1", "views": [
                    {"id": 1, "kind": {"type": "base", "direction": "front"},
                     "place": [100.0, 120.0], "scale": 1.0}
                ]},
                {"name": "Sheet2", "views": [
                    {"id": 2, "kind": {"type": "projected", "parent": 1, "side": "right"},
                     "place": [200.0, 120.0]},
                    {"id": 3, "kind": {"type": "section", "parent": 2,
                                       "origin": [10.0, 20.0, 30.0], "normal": [0.0, 0.0, 1.0],
                                       "letter": "A", "section_type": "cross_section",
                                       "placement": "revolved"},
                     "place": [200.0, 120.0]}
                ]}
            ]
        }))
        .unwrap();
        old.link_sheets();
        align(&mut old.sheets[1]);
        let off = |d: &Drawing| -> P2 {
            let [a, b] = [2, 3].map(|id| d.sheets[1].view(id).unwrap().place);
            [b[0] - a[0], b[1] - a[1]]
        };
        let was = off(&old);
        assert!(was[0].hypot(was[1]) > 1.0, "{was:?}");
        let mut changed = old.clone();
        changed.sheets[0].views[0].scale = Some(0.5);
        align_followers(&mut changed, &old);
        let now = off(&changed);
        for k in 0..2 {
            assert!((now[k] - was[k] / 2.0).abs() < 1e-9, "{was:?} {now:?}");
        }
        assert_eq!(changed.sheets[1].view(2), old.sheets[1].view(2));
    }

    #[test]
    fn views_off_a_smaller_sheet_come_into_its_area() {
        let sheet = sheet();
        let (width, height) = sheet.dimensions();
        let views = at([width + 50.0, height + 50.0], [width + 90.0, height + 80.0]);
        let by = shift_to_fit(&sheet, &views, &[]).expect("moved");
        let now = at(
            [views.min[0] + by[0], views.min[1] + by[1]],
            [views.max[0] + by[0], views.max[1] + by[1]],
        );
        assert!(inside(&now, view_area(&sheet)), "{now:?}");
    }
}
