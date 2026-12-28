// SPDX-License-Identifier: MIT
//! The marks a sheet draws on its views for the views made from them (the
//! sections' lines, the details' circles, the auxiliary views' arrows), and
//! the zones those marks are in: Show Zone in Label (mitcad#6959;
//! reference/drawing-views.md, "A sheet's zones").
//!
//! A mark is on its parent view, which may be on another sheet than the
//! view it is of (mitcad#6961). Its zone is that sheet's, found in one way
//! for both (mitcad#7114): from the marks as that sheet draws them, by its
//! grid. Of another sheet only the parents asked about are worked out, once
//! for all the labels, from the projections kept; the sheet is not drawn.
//! Nothing of a zone is kept: each drawing of the sheet finds it anew.

use std::collections::{BTreeMap, BTreeSet};

use super::drawings::{DrawingsOps, Evaluated};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::CutPlane;
use mitcad_model_drawing::compose::{self, DetailMark, PlacedView, SectionMark, ViewArrowMark};
use mitcad_model_drawing::def::{Drawing, DrawingSheet, ViewKind};
use mitcad_model_drawing::zones::ZoneGrid;

/// A sheet's marks, each kind with the view of each of its marks.
#[derive(Debug, Default)]
pub(super) struct SheetMarks {
    pub(super) sections: Vec<SectionMark>,
    /// The section view of each mark (mitcad#3466: its letters).
    pub(super) section_views: Vec<u32>,
    pub(super) details: Vec<DetailMark>,
    /// The detail view of each circle (mitcad#4635: its letter).
    pub(super) detail_views: Vec<u32>,
    /// The auxiliary views' viewing arrows (mitcad#5184).
    pub(super) arrows: Vec<ViewArrowMark>,
    pub(super) arrow_views: Vec<u32>,
}

/// The index each view worked out has among those drawn: none for a hidden
/// one (mitcad#2620).
pub(super) fn drawn_at(sheet: &DrawingSheet, evaluated: &Evaluated) -> Vec<Option<usize>> {
    let hidden: BTreeSet<usize> = sheet
        .views
        .iter()
        .filter(|v| v.hidden)
        .filter_map(|v| evaluated.index_of.get(&v.id).copied())
        .collect();
    let mut next = 0;
    (0..evaluated.views.len())
        .map(|i| {
            (!hidden.contains(&i)).then(|| {
                next += 1;
                next - 1
            })
        })
        .collect()
}

/// The marks on a sheet's views worked out, each drawn on its parent while
/// both views are shown; `drawn_at` as [`drawn_at`] gives it.
pub(super) fn sheet_marks(
    drawing: &Drawing,
    sheet: &DrawingSheet,
    evaluated: &Evaluated,
    drawn_at: &[Option<usize>],
) -> SheetMarks {
    let mut marks = SheetMarks::default();
    // Those of views on other sheets too (mitcad#6961), each naming its
    // view's sheet.
    let own = sheet.views.iter().map(|v| (v, None));
    let elsewhere = sheet.children_elsewhere().map(|e| {
        let named = Some(e.reference.clone()).filter(|r| !r.is_empty());
        (&e.view, named)
    });
    for (view, reference) in own.chain(elsewhere).filter(|(v, _)| !v.hidden) {
        match &view.kind {
            // A revolved cross-section lies on its line: the line is
            // not marked (mitcad#3892).
            ViewKind::Section { .. } if view.kind.is_revolved() => {}
            ViewKind::Section {
                parent,
                origin,
                normal,
                span,
                letter,
                bounded,
                path,
                ..
            } => {
                let plane = CutPlane {
                    origin: *origin,
                    normal: *normal,
                    bound: None,
                    cross_section: false,
                    depth: None,
                };
                // Its depth and its legs, for its depth line
                // (mitcad#6983).
                let cut = sheet.spec(view.id).ok();
                // A line of more than one leg (mitcad#3954): through its
                // corners, an angled one's arrow at its end square to
                // its second leg.
                let end_normal = match (path, parent) {
                    (Some(path), Some(p)) => sheet
                        .axes(*p)
                        .ok()
                        .and_then(|(eye, _)| path.end_normal(*origin, *normal, eye)),
                    _ => None,
                };
                let on = match parent {
                    Some(p) => evaluated.index_of.get(p).and_then(|i| drawn_at[*i]),
                    // The first view drawn that sees it edge on.
                    None => evaluated.views.iter().enumerate().find_map(|(i, v)| {
                        compose::edge_on_view(std::slice::from_ref(v), &plane).and(drawn_at[i])
                    }),
                };
                if let Some(on) = on {
                    marks.sections.push(SectionMark {
                        on,
                        plane,
                        // The mark shows the extent of the cut
                        // (mitcad#2479): a section limited to its line
                        // along the line, one of the whole plane across
                        // the whole parent, however short its line.
                        span: if parent.is_some() && *bounded {
                            *span
                        } else {
                            None
                        },
                        letter: letter.clone(),
                        // Its letters where they were dragged, behind
                        // their arrows as the drawing sets
                        // (mitcad#3466).
                        letter_offsets: view.letter_offsets,
                        letter_gap: drawing.defaults.letter_gap(),
                        // As high as the section's label (mitcad#4360).
                        letter_height: drawing.defaults.label_height(),
                        line: parent.and(*span),
                        corners: path.as_ref().map(|p| p.corners.clone()).unwrap_or_default(),
                        end_normal,
                        // Its arrows where they were moved (mitcad#3954).
                        arrow_offsets: view.arrow_offsets,
                        reference,
                        depth: cut.as_ref().and_then(|s| s.section?.depth),
                        path: cut.and_then(|s| s.section_path),
                    });
                    marks.section_views.push(view.id);
                }
            }
            ViewKind::Detail {
                parent,
                center,
                radius,
                letter,
            } => {
                if let Some(on) = evaluated.index_of.get(parent).and_then(|i| drawn_at[*i]) {
                    marks.details.push(DetailMark {
                        on,
                        center: *center,
                        radius: *radius,
                        letter: letter.clone(),
                        // As high as the detail's label (mitcad#4360).
                        letter_height: drawing.defaults.label_height(),
                        // Where it was dragged (mitcad#4635).
                        letter_offset: view.letter_offsets[0],
                        reference,
                    });
                    marks.detail_views.push(view.id);
                }
            }
            ViewKind::Auxiliary {
                parent,
                origin,
                toward_eye,
                letter,
            } => {
                if let Some(on) = evaluated.index_of.get(parent).and_then(|i| drawn_at[*i]) {
                    marks.arrows.push(ViewArrowMark {
                        on,
                        origin: *origin,
                        toward_eye: *toward_eye,
                        letter: letter.clone(),
                        letter_gap: drawing.defaults.letter_gap(),
                        // As high as the view's label.
                        letter_height: drawing.defaults.label_height(),
                        letter_offset: view.letter_offsets[0],
                        arrow_offset: view.arrow_offsets[0],
                        reference,
                    });
                    marks.arrow_views.push(view.id);
                }
            }
            _ => {}
        }
    }
    marks
}

/// The zones the marks of the views `asked` are in, by the grid of the sheet
/// whose drawn views `views` are: a detail's by its circle's center, a
/// section's by the middle of its line, as drawn.
fn mark_zones(
    grid: &ZoneGrid,
    views: &[PlacedView],
    marks: &SheetMarks,
    asked: impl Fn(u32) -> bool,
) -> BTreeMap<u32, String> {
    let circles = marks
        .details
        .iter()
        .zip(&marks.detail_views)
        .filter(|(_, id)| asked(**id))
        .filter_map(|(mark, id)| Some((*id, views.get(mark.on)?.map.at(mark.center))));
    let lines = marks
        .sections
        .iter()
        .zip(&marks.section_views)
        .filter(|(_, id)| asked(**id))
        .filter_map(|(mark, id)| Some((*id, compose::section_middle(views, mark)?)));
    circles
        .chain(lines)
        .map(|(id, at)| (id, grid.zone(at)))
        .collect()
}

/// The zone each of the sheet's labels names now; none where its parent is
/// hidden or not drawn, or its parent's sheet has no zones. `views` and
/// `marks` are the sheet's own, drawn.
pub(super) fn label_zones<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheet: &DrawingSheet,
    views: &[PlacedView],
    marks: &SheetMarks,
) -> BTreeMap<u32, String> {
    let mut zones = sheet.zone_grid().map_or_else(BTreeMap::new, |grid| {
        mark_zones(&grid, views, marks, |id| {
            sheet.view(id).is_some_and(|v| v.show_zone)
        })
    });
    // Those whose parent is on another sheet, by that sheet: the views and
    // their parents. A sheet the label does not name is another design's
    // (a linked drawing view).
    let mut apart: BTreeMap<usize, (BTreeSet<u32>, BTreeSet<u32>)> = BTreeMap::new();
    for view in sheet.views.iter().filter(|v| v.show_zone && !v.hidden) {
        let Some(parent) = sheet
            .parent_elsewhere(view.id)
            .filter(|p| !p.reference.is_empty())
        else {
            continue;
        };
        let (ids, parents) = apart.entry(parent.sheet).or_default();
        ids.insert(view.id);
        parents.insert(parent.view.id);
    }
    for (si, (ids, parents)) in apart {
        let Some(home) = drawing.sheets.get(si) else {
            continue;
        };
        let Some(grid) = home.zone_grid() else {
            continue;
        };
        // The parents with those they are drawn after on their sheet.
        let mut needed = BTreeSet::new();
        for parent in parents {
            let mut next = Some(parent);
            while let Some(view) = next.and_then(|id| home.view(id)) {
                if !needed.insert(view.id) {
                    break;
                }
                next = view.kind.parent();
            }
        }
        let evaluated = doc.evaluate_some_views(drawing, si, Some(&needed));
        let drawn_at = drawn_at(home, &evaluated);
        let marks = sheet_marks(drawing, home, &evaluated, &drawn_at);
        let views: Vec<PlacedView> = evaluated
            .views
            .into_iter()
            .zip(&drawn_at)
            .filter_map(|(view, at)| at.map(|_| view))
            .collect();
        zones.extend(mark_zones(&grid, &views, &marks, |id| ids.contains(&id)));
    }
    zones
}
