// SPDX-License-Identifier: MIT
//! Views linked across a drawing's sheets (mitcad#6961): a view may be on
//! another sheet than the view it is made from. A design file stores the
//! parent's id only, as for two views of one sheet, so what a sheet needs of
//! the others' views ([`ViewElsewhere`]) is worked out from the drawing and
//! kept beside its own views ([`DrawingSheet::elsewhere`]), never written:
//!
//! - the views its own are made from, and theirs in turn, which give them
//!   their direction, scale, style, subject and explode view;
//! - the views made from its own, whose cutting line, circle or viewing
//!   arrow it draws;
//! - the views a local section's depth is picked on.
//!
//! [`Drawing::link_sheets`] works them out again wherever a drawing is read
//! or given to the document ([`Drawing::upgrade_drafting`]) and after each
//! edit of the design, so that a change of a view counts as a change of
//! every sheet that shows something of it. A sheet that needs nothing of
//! the others stays the pointer it was (mitcad#4828).
//!
//! Here too: views moved to another sheet ([`Drawing::move_views`]) and the
//! views made from one on whichever sheet ([`Drawing::views_from`]).

use std::collections::BTreeSet;

use super::def::{Drawing, DrawingSheet, DrawingView, Side, ViewKind};
use super::shared::Shared;
use super::view_link_def::LinkEnd;
use super::{P2, Projection, Standard};

/// A view of another sheet that a sheet shows something of, as that one
/// defines it.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewElsewhere {
    /// Its sheet's place in the drawing, from 0.
    pub sheet: usize,
    /// Its sheet's projection method, which its side is given in.
    pub projection: Projection,
    /// How its sheet is named beside a letter or in a label
    /// ([`sheet_reference`]).
    pub reference: String,
    /// The view without what only its own sheet draws: its label,
    /// annotations, drawn lines, sketches and line choices.
    pub view: DrawingView,
}

/// How a drawing names another of its sheets beside a letter and in a view's
/// label, by the number its title block gives it: `SEE SHEET 2` in ASME,
/// `(SHEET 2)` in ISO.
pub fn sheet_reference(standard: Standard, sheet: usize) -> String {
    reference_to(standard, &(sheet + 1).to_string())
}

/// [`sheet_reference`] naming a zone of that sheet too (mitcad#7114):
/// `SEE SHEET 2 A2` in ASME, `(SHEET 2 A2)` in ISO.
pub fn zone_reference(standard: Standard, sheet: usize, zone: &str) -> String {
    reference_to(standard, &format!("{} {zone}", sheet + 1))
}

fn reference_to(standard: Standard, place: &str) -> String {
    match standard {
        Standard::Iso => format!("(SHEET {place})"),
        Standard::Asme => format!("SEE SHEET {place}"),
    }
}

/// Why a revolved cross-section does not leave its parent's sheet.
const REVOLVED_STAYS: &str = "a revolved cross-section lies on the view it is cut in: move that \
                              view, or make the section a removed one first";

/// What [`Drawing::move_views`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovedViews {
    /// The views moved, in the order they had: those asked for that were on
    /// another sheet, and the revolved cross-sections that lie on them.
    pub views: Vec<u32>,
    /// The leaders and offsets that went with them.
    pub links: Vec<u32>,
    /// How many leaders and offsets to a view left behind were removed.
    pub links_removed: usize,
}

/// What of a view of the sheet the other sheets need.
fn definition(sheet: &DrawingSheet, view: &DrawingView) -> DrawingView {
    // One at its own sheet's scale (mitcad#6965) follows no other sheet's:
    // the others know the scale it has now, which its own `scale` may not
    // say before the sheet is settled. No view is made from a model space
    // view, whose scale is its subject's.
    let (scale, scale_notation) = if sheet.follows_sheet_scale(view.id) && !view.is_model_space() {
        (Some(sheet.scale(view.id)), sheet.scale_notation(view.id))
    } else {
        (view.scale, view.scale_notation.clone())
    };
    DrawingView {
        id: view.id,
        kind: view.kind.clone(),
        place: view.place,
        scale,
        scale_notation,
        sheet_scale: false,
        style: view.style,
        label: None,
        label_offset: None,
        letter_offsets: view.letter_offsets,
        arrow_offsets: view.arrow_offsets,
        subject: view.subject.clone(),
        breaks: view.breaks.clone(),
        local_sections: view.local_sections.clone(),
        aligned: view.aligned,
        center_marks: false,
        retrieved_dimensions: false,
        model_annotations: false,
        annotations: Vec::new(),
        rotation: view.rotation,
        sketch: Vec::new(),
        lines: Vec::new(),
        explode: view.explode.clone(),
        explode_step_id: view.explode_step_id,
        hidden: view.hidden,
        // Taken by a view made from it that is converted to a base view
        // (mitcad#6966).
        scope: view.scope.clone(),
        frame: view.frame,
        isometric_hidden_lines: view.isometric_hidden_lines,
        inherit_breaks: view.inherit_breaks,
        thread_symbols: view.thread_symbols,
        body_edges: view.body_edges.clone(),
        sketches: Vec::new(),
        hidden_marks: Vec::new(),
        hidden_placements: Vec::new(),
        show_zone: false,
        model_space_number: None,
        // The views made from it follow its given direction (mitcad#6966).
        given_direction: view.given_direction,
    }
}

/// The views a view is worked out from: its parent and those its local
/// sections' depths are picked on.
fn sources(view: &DrawingView) -> impl Iterator<Item = u32> + '_ {
    view.kind.parent().into_iter().chain(
        view.local_sections
            .iter()
            .filter_map(|l| l.depth_from.as_ref().map(|r| r.view)),
    )
}

/// Views in the order a sheet keeps them, each after its parent where both
/// are there; otherwise as they were.
fn parents_first(views: Vec<DrawingView>) -> Vec<DrawingView> {
    let mut waiting: BTreeSet<u32> = views.iter().map(|v| v.id).collect();
    let mut out = Vec::with_capacity(views.len());
    let mut rest = views;
    while !rest.is_empty() {
        let before = rest.len();
        let mut later = Vec::new();
        for view in rest {
            if view.kind.parent().is_some_and(|p| waiting.contains(&p)) {
                later.push(view);
            } else {
                waiting.remove(&view.id);
                out.push(view);
            }
        }
        // Views that are their own parents: left for the drawing's check.
        if later.len() == before {
            out.extend(later);
            break;
        }
        rest = later;
    }
    out
}

impl Side {
    /// The side that shows in the other projection method what this one
    /// shows in its own: the opposite one; a corner's view is the same in
    /// both ([`Side::axes`]).
    pub fn in_other_projection(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
            Self::Above => Self::Below,
            Self::Below => Self::Above,
            corner => corner,
        }
    }
}

impl DrawingSheet {
    /// A view the sheet shows something of: its own, or another sheet's
    /// ([`DrawingSheet::elsewhere`]).
    pub fn known_view(&self, id: u32) -> Option<&DrawingView> {
        self.view(id)
            .or_else(|| self.view_elsewhere(id).map(|e| &e.view))
    }

    /// A view of another sheet that this one shows something of.
    pub fn view_elsewhere(&self, id: u32) -> Option<&ViewElsewhere> {
        self.elsewhere.iter().find(|e| e.view.id == id)
    }

    /// The parent of one of the sheet's own views when it is on another
    /// sheet.
    pub fn parent_elsewhere(&self, id: u32) -> Option<&ViewElsewhere> {
        self.view_elsewhere(self.view(id)?.kind.parent()?)
    }

    /// The views of other sheets made from this sheet's own.
    pub fn children_elsewhere(&self) -> impl Iterator<Item = &ViewElsewhere> {
        self.elsewhere.iter().filter(|e| {
            e.view
                .kind
                .parent()
                .is_some_and(|parent| self.view(parent).is_some())
        })
    }

    /// The projection method a view's side is given in: its own sheet's.
    pub(super) fn projection_of(&self, id: u32) -> Projection {
        match self.view_elsewhere(id) {
            Some(elsewhere) => elsewhere.projection,
            None => self.projection,
        }
    }
}

impl Drawing {
    /// Whether a view of the drawing is on another sheet than the view it
    /// is made from (or one its local section's depth is picked on).
    pub fn has_views_apart(&self) -> bool {
        self.sheets.iter().any(|sheet| {
            sheet
                .views
                .iter()
                .flat_map(sources)
                .any(|id| sheet.view(id).is_none())
        })
    }

    /// Works out again what each sheet shows of the other sheets' views;
    /// whether that changed anywhere. A sheet it did not change on stays
    /// shared.
    pub fn link_sheets(&mut self) -> bool {
        let apart = self.has_views_apart();
        if !apart && self.sheets.iter().all(|s| s.elsewhere.is_empty()) {
            return false;
        }
        // A sheet's scale (mitcad#6965) can be that of a view made from one
        // on another sheet, whose scale can be its sheet's in turn: read
        // again until it has come through every sheet.
        let passes = if self
            .sheets
            .iter()
            .any(|s| s.views.iter().any(|v| v.sheet_scale))
        {
            self.sheets.len()
        } else {
            1
        };
        let mut changed = false;
        for _ in 0..passes {
            if !self.link_once(apart) {
                break;
            }
            changed = true;
        }
        changed
    }

    /// [`Drawing::link_sheets`] from what the sheets know of each other now.
    fn link_once(&mut self, apart: bool) -> bool {
        let found: Vec<Vec<ViewElsewhere>> = (0..self.sheets.len())
            .map(|si| {
                if apart {
                    self.elsewhere_of(si)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let mut changed = false;
        for (sheet, found) in self.sheets.iter_mut().zip(found) {
            if sheet.elsewhere != found {
                Shared::make_mut(sheet).elsewhere = found;
                changed = true;
            }
        }
        changed
    }

    /// What the sheet `si` shows of the other sheets' views, in the
    /// drawing's order.
    fn elsewhere_of(&self, si: usize) -> Vec<ViewElsewhere> {
        let own = &self.sheets[si];
        let mut pending: Vec<u32> = own.views.iter().flat_map(sources).collect();
        for (k, sheet) in self.sheets.iter().enumerate() {
            if k == si {
                continue;
            }
            pending.extend(
                sheet
                    .views
                    .iter()
                    .filter(|v| v.kind.parent().is_some_and(|p| own.view(p).is_some()))
                    .map(|v| v.id),
            );
        }
        let mut wanted: BTreeSet<u32> = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !wanted.insert(id) {
                continue;
            }
            if let Some((_, view)) = self.find_view(id) {
                pending.extend(sources(view));
            }
        }
        self.sheets
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != si)
            .flat_map(|(k, sheet)| sheet.views.iter().map(move |v| (k, sheet, v)))
            .filter(|(_, _, view)| wanted.contains(&view.id))
            .map(|(k, sheet, view)| ViewElsewhere {
                sheet: k,
                projection: sheet.projection,
                reference: sheet_reference(self.defaults.standard, k),
                view: definition(sheet, view),
            })
            .collect()
    }

    /// The views made from a view, theirs too, on every sheet of the
    /// drawing, in the drawing's order: what goes with it when it is
    /// deleted.
    pub fn views_from(&self, id: u32) -> Vec<u32> {
        let mut found: BTreeSet<u32> = BTreeSet::new();
        loop {
            let more: Vec<u32> = self
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .filter(|v| v.id != id && !found.contains(&v.id))
                .filter(|v| {
                    v.kind
                        .parent()
                        .is_some_and(|p| p == id || found.contains(&p))
                })
                .map(|v| v.id)
                .collect();
            if more.is_empty() {
                break;
            }
            found.extend(more);
        }
        self.sheets
            .iter()
            .flat_map(|s| &s.views)
            .map(|v| v.id)
            .filter(|v| found.contains(v))
            .collect()
    }

    /// Every view of the drawing by id, each after the view it is made
    /// from, whichever sheets they are on.
    pub fn parents_first(&self) -> Vec<u32> {
        let mut rest: Vec<(u32, Option<u32>)> = self
            .sheets
            .iter()
            .flat_map(|s| &s.views)
            .map(|v| (v.id, v.kind.parent()))
            .collect();
        let mut waiting: BTreeSet<u32> = rest.iter().map(|(id, _)| *id).collect();
        let mut out = Vec::with_capacity(rest.len());
        while !rest.is_empty() {
            let before = rest.len();
            rest.retain(|(id, parent)| {
                let waits = parent.is_some_and(|p| waiting.contains(&p));
                if !waits {
                    waiting.remove(id);
                    out.push(*id);
                }
                waits
            });
            if rest.len() == before {
                out.extend(rest.iter().map(|(id, _)| *id));
                break;
            }
        }
        out
    }

    /// Takes these views off whichever sheets they are on; the other sheets
    /// stay shared.
    pub fn remove_views(&mut self, ids: &[u32]) {
        for sheet in &mut self.sheets {
            if sheet.views.iter().any(|v| ids.contains(&v.id)) {
                Shared::make_mut(sheet)
                    .views
                    .retain(|v| !ids.contains(&v.id));
            }
        }
        self.link_sheets();
    }

    /// Moves views to the sheet `to`, each the same view with everything
    /// on it (its id, letter, annotations, drawn lines, sketches, breaks,
    /// local sections, label and choices) at its place there. The views
    /// made from one stay where they are and keep it as their parent; only
    /// a revolved cross-section, which lies on its parent, goes with it.
    /// Views on `to` already stay as they are.
    ///
    /// A projected view keeps the direction it looks in: its side is given
    /// anew where the two sheets' projection methods differ. A leader or an
    /// offset goes along when every view it is on moves; one between a moved
    /// view and a view left behind is removed. Refused in words, the drawing
    /// unchanged, for a view the drawing does not have and a revolved
    /// cross-section asked to leave its parent.
    pub fn move_views(&mut self, ids: &[u32], to: usize) -> Result<MovedViews, String> {
        if self.cut_sheet.is_some() {
            return Err(format!(
                "{} is a cut sheet: its components stay on its one sheet",
                self.name
            ));
        }
        if to >= self.sheets.len() {
            return Err(format!("{} has no sheet {to}", self.name));
        }
        if let Some(gone) = ids
            .iter()
            .find(|id| self.find_view(**id).is_none() && self.find_linked(**id).is_none())
        {
            return Err(format!("{} has no view {gone}", self.name));
        }
        let target = &self.sheets[to];
        let mut moving: BTreeSet<u32> = ids
            .iter()
            .copied()
            .filter(|id| target.view(*id).is_none() && target.linked_view(*id).is_none())
            .collect();
        // Every revolved cross-section with the view it lies on.
        loop {
            let more: Vec<u32> = self
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .filter(|v| v.kind.is_revolved() && !moving.contains(&v.id))
                .filter(|v| v.kind.parent().is_some_and(|p| moving.contains(&p)))
                .map(|v| v.id)
                .collect();
            if more.is_empty() {
                break;
            }
            moving.extend(more);
        }
        for view in self.sheets.iter().flat_map(|s| &s.views) {
            if moving.contains(&view.id)
                && view.kind.is_revolved()
                && view
                    .kind
                    .parent()
                    .is_some_and(|p| !moving.contains(&p) && target.view(p).is_none())
            {
                return Err(REVOLVED_STAYS.to_owned());
            }
        }
        let mut out = MovedViews::default();
        if moving.is_empty() {
            return Ok(out);
        }
        let projection = target.projection;
        let mut views: Vec<DrawingView> = Vec::new();
        let mut linked = Vec::new();
        let mut links = Vec::new();
        // The inspection balloons of their annotations, and the fiducials on
        // them (mitcad#6963).
        let mut balloons = Vec::new();
        let mut fiducials = Vec::new();
        for (k, sheet) in self.sheets.iter_mut().enumerate() {
            let leaves = sheet.views.iter().any(|v| moving.contains(&v.id))
                || sheet.linked.iter().any(|l| moving.contains(&l.id));
            if k == to || !leaves {
                continue;
            }
            let sheet = Shared::make_mut(sheet);
            let turned = sheet.projection != projection;
            let (go, stay): (Vec<DrawingView>, Vec<DrawingView>) = std::mem::take(&mut sheet.views)
                .into_iter()
                .partition(|v| moving.contains(&v.id));
            sheet.views = stay;
            let numbered: BTreeSet<u32> = go
                .iter()
                .flat_map(|v| v.annotations.iter().map(|a| a.id))
                .collect();
            let (along, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut sheet.inspection.balloons)
                .into_iter()
                .partition(|b| numbered.contains(&b.of));
            sheet.inspection.balloons = stay;
            balloons.extend(along);
            let (along, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut sheet.inspection.fiducials)
                .into_iter()
                .partition(|f| f.view.is_some_and(|v| moving.contains(&v)));
            sheet.inspection.fiducials = stay;
            fiducials.extend(along);
            for mut view in go {
                if turned && let ViewKind::Projected { side, .. } = &mut view.kind {
                    *side = side.in_other_projection();
                }
                out.views.push(view.id);
                views.push(view);
            }
            let (go, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut sheet.linked)
                .into_iter()
                .partition(|l| moving.contains(&l.id));
            sheet.linked = stay;
            out.views.extend(go.iter().map(|l| l.id));
            linked.extend(go);
            for link in std::mem::take(&mut sheet.links) {
                let on: Vec<u32> = [&link.first, &link.second]
                    .into_iter()
                    .filter_map(LinkEnd::view)
                    .collect();
                if !on.iter().any(|v| moving.contains(v)) {
                    sheet.links.push(link);
                } else if on.iter().all(|v| moving.contains(v)) {
                    out.links.push(link.id);
                    links.push(link);
                } else {
                    out.links_removed += 1;
                }
            }
        }
        let target = Shared::make_mut(&mut self.sheets[to]);
        let mut all = std::mem::take(&mut target.views);
        all.extend(views);
        target.views = parents_first(all);
        target.linked.extend(linked);
        target.links.extend(links);
        target.inspection.balloons.extend(balloons);
        target.inspection.fiducials.extend(fiducials);
        self.link_sheets();
        Ok(out)
    }

    /// Moves what [`Drawing::move_views`] brought onto the sheet `si` by
    /// `by` (sheet mm): the views' places, their tables, which stand on the
    /// sheet whatever their view's place (mitcad#752; one docked to the
    /// frame or the title block stays docked), and their leaders' and
    /// offsets' points on the sheet.
    pub fn shift_moved(&mut self, si: usize, moved: &MovedViews, by: P2) {
        let Some(sheet) = self.sheets.get_mut(si) else {
            return;
        };
        let sheet = Shared::make_mut(sheet);
        let shift = |p: &mut P2| *p = [p[0] + by[0], p[1] + by[1]];
        for view in &mut sheet.views {
            if !moved.views.contains(&view.id) {
                continue;
            }
            shift(&mut view.place);
            for table in view.annotations.iter_mut().filter_map(|a| a.table.as_mut()) {
                shift(&mut table.place);
            }
        }
        for view in &mut sheet.linked {
            if moved.views.contains(&view.id) {
                shift(&mut view.place);
            }
        }
        for link in &mut sheet.links {
            if !moved.links.contains(&link.id) {
                continue;
            }
            for end in link.ends_mut() {
                if let LinkEnd::Sheet { at } = end {
                    shift(at);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "elsewhere_6961_tests.rs"]
mod tests;
