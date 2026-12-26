// SPDX-License-Identifier: MIT
//! Links between what a sheet's views show (mitcad#5816): a leader whose two
//! ends hold on to points of two views, and an offset that keeps a point of
//! one view a given distance from another point along the sheet's x or y.
//!
//! Each end ([`LinkEnd`]) is a point of a design view picked on its model
//! (found again through the view's projection whenever it is used), a point
//! of the 2D drafting a model space view shows (a drafted item by its handle
//! and the point in the item's own frame: a block reference's block, a
//! text's insertion point, another item's lower left corner, so that the
//! point follows the item when it is moved in the model space, and the view
//! when it is moved on the sheet), or a point of the sheet itself.
//!
//! A leader is drawn from its second end to an arrowhead on its first, with
//! its text, if it has one, at the second. An offset drives: whenever the
//! drawing changes, its second end's view is moved along the offset's axis
//! so that the second point lies `distance` from the first (the model API's
//! `view_links.rs`); the distance is a length of the first end's space (the
//! drafting's unit at its view's scale, the model's millimetres at a design
//! view's scale, paper millimetres on the sheet). Two offsets of a view
//! along both axes hold it in place.

use serde::{Deserialize, Serialize};

use mitcad_drafting::outline::Outline;
use mitcad_drafting::transform::Placement;
use mitcad_drafting::{Drafting, EntityKind, Extent, Handle};

use super::P2;
use super::annotate_def::ViewPick;
use super::def::{Drawing, DrawingSheet, DrawingView, Subject};

/// How far an offset's point may lie from where it is held and still be
/// held, paper mm.
pub const HELD: f64 = 1e-6;

/// One end of a link (mitcad#5816).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case", deny_unknown_fields)]
pub enum LinkEnd {
    /// A point of a design view's model: its pick, as an annotation's.
    View { view: u32, pick: Box<ViewPick> },
    /// A point of the drafting a model space view shows: a drafted item of
    /// the model space by its handle, and the point in the item's own
    /// frame ([`item_frame`]).
    Drafting {
        view: u32,
        entity: Handle,
        local: P2,
    },
    /// A point of the sheet, paper mm.
    Sheet { at: P2 },
}

impl LinkEnd {
    /// The view it lies on; none for a point of the sheet.
    pub fn view(&self) -> Option<u32> {
        match self {
            Self::View { view, .. } | Self::Drafting { view, .. } => Some(*view),
            Self::Sheet { .. } => None,
        }
    }

    /// The view pick it holds, when it is one of a design view.
    pub fn pick(&self) -> Option<&ViewPick> {
        match self {
            Self::View { pick, .. } => Some(pick.as_ref()),
            _ => None,
        }
    }

    pub fn pick_mut(&mut self) -> Option<&mut ViewPick> {
        match self {
            Self::View { pick, .. } => Some(pick.as_mut()),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), String> {
        let finite = |p: &P2| p.iter().all(|v| v.is_finite());
        match self {
            Self::Drafting { local, .. } if !finite(local) => {
                Err("a point of the drafting is a pair of numbers".to_owned())
            }
            Self::Sheet { at } if !finite(at) => {
                Err("a point of the sheet is a pair of numbers".to_owned())
            }
            _ => Ok(()),
        }
    }
}

/// What a link does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// A leader from its second end to an arrowhead on its first.
    Leader,
    /// A driving offset: its second end's view moved so that its point lies
    /// `distance` from the first along `axis`.
    Offset,
}

/// A sheet axis an offset holds its view along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetAxis {
    X,
    Y,
}

impl SheetAxis {
    /// 0 for x, 1 for y.
    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
        }
    }
}

/// A link between what a sheet's views show (mitcad#5816). Its id is the
/// drawing's own, apart from its annotations' and its views'.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewLink {
    pub id: u32,
    #[serde(rename = "type")]
    pub kind: LinkKind,
    /// A leader's arrowhead; an offset's fixed point.
    pub first: LinkEnd,
    /// A leader's other end; the point whose view an offset moves.
    pub second: LinkEnd,
    /// A leader's text at its second end, none without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// An offset's axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<SheetAxis>,
    /// An offset's distance from the first point to the second along its
    /// axis, signed, in the first end's space ([`Drawing::link_scale`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f64>,
}

impl ViewLink {
    /// Why it cannot be kept, if it cannot (not where its ends are: one
    /// whose view or item is gone is kept, and said to be lost).
    pub fn check(&self) -> Result<(), String> {
        let at = format!("link {}", self.id);
        if self.id == 0 {
            return Err("link ids start from 1".to_owned());
        }
        self.first.check().map_err(|e| format!("{at}: {e}"))?;
        self.second.check().map_err(|e| format!("{at}: {e}"))?;
        match self.kind {
            LinkKind::Leader => {
                if self.axis.is_some() || self.distance.is_some() {
                    return Err(format!(
                        "{at}: a leader has no axis and no distance, an offset has them"
                    ));
                }
                if self.text.as_ref().is_some_and(|t| t.trim().is_empty()) {
                    return Err(format!(
                        "{at}: a leader without words has no text rather than an empty one"
                    ));
                }
                if self.first.view().is_none() && self.second.view().is_none() {
                    return Err(format!(
                        "{at}: a linked leader holds on to a view at one end at least"
                    ));
                }
            }
            LinkKind::Offset => {
                if self.text.is_some() {
                    return Err(format!("{at}: an offset has no text"));
                }
                if self.axis.is_none() {
                    return Err(format!(
                        "{at}: an offset holds its view along the sheet's x or y"
                    ));
                }
                if !self.distance.is_some_and(f64::is_finite) {
                    return Err(format!("{at}: an offset's distance is a number"));
                }
                let Some(moved) = self.second.view() else {
                    return Err(format!(
                        "{at}: an offset's second point is on the view it moves"
                    ));
                };
                if self.first.view() == Some(moved) {
                    return Err(format!(
                        "{at}: an offset's two points are on two views, or the first on the sheet"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Its offset's axis (0 x, 1 y), when it is an offset.
    pub fn offset_axis(&self) -> Option<usize> {
        match self.kind {
            LinkKind::Offset => self.axis.map(SheetAxis::index),
            LinkKind::Leader => None,
        }
    }

    pub fn ends_mut(&mut self) -> [&mut LinkEnd; 2] {
        [&mut self.first, &mut self.second]
    }
}

/// The map of a drafted item's own frame into the model space: a block
/// reference's block placed as the reference places it, a text's frame at
/// its insertion point, another item's at the lower left corner of what it
/// takes (an infinite line's at its base point). Refused in words when the
/// item is gone or takes no place.
pub fn item_frame(drafting: &Drafting, entity: Handle) -> Result<Placement, String> {
    let item = drafting
        .model
        .get(entity)
        .ok_or_else(|| "the drafted item it was picked on is gone".to_owned())?;
    let moved = |p: P2| Placement {
        e: p[0],
        f: p[1],
        ..Placement::IDENTITY
    };
    match &item.kind {
        EntityKind::Insert(insert) => {
            let base = drafting
                .tables
                .blocks
                .get(insert.block)
                .map_or([0.0, 0.0], |b| b.base);
            Ok(Placement::of_insert(insert, base, 0, 0))
        }
        EntityKind::Text(t) => Ok(moved(t.at)),
        EntityKind::MText(m) => Ok(moved(m.at)),
        kind => match kind.outline() {
            Outline::Infinite { base, .. } => Ok(moved(base)),
            outline => match outline.extent() {
                Extent::Rect(r) => Ok(moved(r.min)),
                Extent::Unbounded | Extent::Empty => {
                    Err("the drafted item it was picked on takes no place".to_owned())
                }
            },
        },
    }
}

/// A model space viewport's window middle, scale and the drawing's
/// millimetres per unit: a model point `p` lies on the sheet at
/// `place + (p - middle) × scale × mm`.
pub(super) fn model_space_of(
    drawing: &Drawing,
    view: &DrawingView,
) -> Option<(mitcad_drafting::Rect, f64, f64)> {
    let (window, scale, _) = view.subject.as_ref().and_then(Subject::model_space)?;
    let mm = drawing.drafting.units().to_mm(1.0);
    let mm = if mm.is_finite() && mm > 0.0 { mm } else { 1.0 };
    Some((*window, scale, mm))
}

impl Drawing {
    /// The next free link id (mitcad#5816).
    pub fn next_link_id(&self) -> u32 {
        self.sheets
            .iter()
            .flat_map(|s| s.links.iter().map(|l| l.id))
            .max()
            .unwrap_or(0)
            + 1
    }

    /// The sheet and the index there of link `id`.
    pub fn find_link(&self, id: u32) -> Option<(usize, usize)> {
        self.sheets
            .iter()
            .enumerate()
            .find_map(|(si, s)| s.links.iter().position(|l| l.id == id).map(|k| (si, k)))
    }

    /// A model space viewport `view` of sheet `si` and its window, scale
    /// and millimetres per unit; refused in words when it is gone, hidden or
    /// shows no drafting.
    fn drafting_view(
        &self,
        si: usize,
        view: u32,
    ) -> Result<(&DrawingView, mitcad_drafting::Rect, f64, f64), String> {
        let found = self
            .sheets
            .get(si)
            .and_then(|s| s.view(view))
            .ok_or_else(|| "the view it was picked on is gone from the sheet".to_owned())?;
        if found.hidden {
            return Err("the view it was picked on is hidden".to_owned());
        }
        let (window, scale, mm) = model_space_of(self, found)
            .ok_or_else(|| "the view it was picked on shows no 2D drafting".to_owned())?;
        Ok((found, window, scale, mm))
    }

    pub(super) fn drafting_read(&self) -> Result<&Drafting, String> {
        if self.drafting.is_unread() {
            return Err("the drawing's 2D drafting is not read: its files are missing".to_owned());
        }
        self.drafting
            .get()
            .ok_or_else(|| "the drawing has no 2D drafting".to_owned())
    }

    /// Where a model point of the drafting a model space view `view` of
    /// sheet `si` shows lies on the sheet; refused in words when it lies
    /// outside the view's window.
    pub fn drafting_on_sheet(&self, si: usize, view: u32, model: P2) -> Result<P2, String> {
        let (found, window, scale, mm) = self.drafting_view(si, view)?;
        let tolerance = 1e-9 * window.width().max(window.height()).max(1.0);
        if !window.inflate(tolerance).contains(model) {
            return Err("the point lies outside what the view shows of the drafting".to_owned());
        }
        let middle = window.center();
        let k = scale * mm;
        Ok([
            found.place[0] + (model[0] - middle[0]) * k,
            found.place[1] + (model[1] - middle[1]) * k,
        ])
    }

    /// The model point of the drafting a model space view `view` of sheet
    /// `si` shows at a sheet point.
    pub fn drafting_at(&self, si: usize, view: u32, sheet: P2) -> Result<P2, String> {
        let (found, window, scale, mm) = self.drafting_view(si, view)?;
        let middle = window.center();
        let k = scale * mm;
        Ok([
            middle[0] + (sheet[0] - found.place[0]) / k,
            middle[1] + (sheet[1] - found.place[1]) / k,
        ])
    }

    /// A drafting end of `view` on sheet `si` for a model point on a
    /// drafted item: the point in the item's own frame. Refused in words
    /// when the item is gone or takes no place, or the point lies outside
    /// what the view shows.
    pub fn drafting_end(
        &self,
        si: usize,
        view: u32,
        entity: Handle,
        model: P2,
    ) -> Result<LinkEnd, String> {
        self.drafting_on_sheet(si, view, model)?;
        let drafting = self.drafting_read()?;
        let local = item_frame(drafting, entity)?
            .inverse()
            .ok_or_else(|| "the drafted item it was picked on is flattened".to_owned())?
            .apply(model);
        Ok(LinkEnd::Drafting {
            view,
            entity,
            local,
        })
    }

    /// The model point a drafting end stands for now.
    pub fn drafting_point(&self, entity: Handle, local: P2) -> Result<P2, String> {
        let drafting = self.drafting_read()?;
        Ok(item_frame(drafting, entity)?.apply(local))
    }

    /// Where an end that needs no projection is on sheet `si` now: a point
    /// of the sheet, or of the drafting a model space view shows. None for
    /// a design view's pick, which its view's projection finds.
    pub fn plain_end_on_sheet(&self, si: usize, end: &LinkEnd) -> Option<Result<P2, String>> {
        match end {
            LinkEnd::Sheet { at } => Some(Ok(*at)),
            LinkEnd::Drafting {
                view,
                entity,
                local,
            } => Some(
                self.drafting_point(*entity, *local)
                    .and_then(|model| self.drafting_on_sheet(si, *view, model)),
            ),
            LinkEnd::View { .. } => None,
        }
    }

    /// Paper millimetres per unit of an offset's distance (mitcad#5816):
    /// the space of its first end's: the drafting's unit at its model space
    /// view's scale, the model's millimetres at a design view's scale,
    /// paper millimetres on the sheet.
    pub fn link_scale(&self, si: usize, first: &LinkEnd) -> Result<f64, String> {
        let sheet = self
            .sheets
            .get(si)
            .ok_or_else(|| "the sheet is gone".to_owned())?;
        match first {
            LinkEnd::Sheet { .. } => Ok(1.0),
            LinkEnd::Drafting { view, .. } => {
                let (_, _, scale, mm) = self.drafting_view(si, *view)?;
                Ok(scale * mm)
            }
            LinkEnd::View { view, .. } => {
                if sheet.view(*view).is_none() {
                    return Err("the view it was picked on is gone from the sheet".to_owned());
                }
                Ok(sheet.scale(*view))
            }
        }
    }
}

impl DrawingSheet {
    /// Why view `id` cannot be moved along `axis` (0 x, 1 y) by an offset,
    /// if it cannot: it is gone, or kept in line with its parent along that
    /// axis (a projected view beside or above it, an auxiliary view on its
    /// projection line, a revolved section on its parent).
    pub fn offset_movable(&self, id: u32, axis: usize) -> Result<(), String> {
        if self.view(id).is_none() {
            return Err("the view an offset moves is gone from the sheet".to_owned());
        }
        if self.revolved_anchor_on_parent(id).is_some() {
            return Err(
                "a revolved section stays on the view it is turned on: it is not moved by an \
                 offset"
                    .to_owned(),
            );
        }
        if self.aligned_axis(id) == Some(axis) {
            return Err(
                "the view keeps in line with the view it is projected from along that direction: \
                 hold it along the other one, or turn its alignment off"
                    .to_owned(),
            );
        }
        if let Some(d) = self.aligned_direction(id)
            && d[axis].abs() < 1.0 - 1e-9
        {
            return Err(
                "the view keeps on its projection line: it moves only along that line".to_owned(),
            );
        }
        Ok(())
    }

    /// The views that move when view `id` moves along `axis`: itself, the
    /// views from it, and those the sheet's offsets along that axis hold to
    /// any of them, and theirs, in turn.
    pub fn moved_with(&self, id: u32, axis: usize) -> Vec<u32> {
        let mut out = vec![id];
        let mut k = 0;
        while k < out.len() {
            let v = out[k];
            k += 1;
            let mut next = self.dependents(v);
            next.extend(
                self.links
                    .iter()
                    .filter(|l| l.offset_axis() == Some(axis) && l.first.view() == Some(v))
                    .filter_map(|l| l.second.view()),
            );
            for n in next {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }

    /// Why a new offset (or `replacing` link edited) cannot hold its second
    /// end's view, if it cannot (mitcad#5816): the view cannot move along
    /// the axis, another offset holds it along it already, or its first
    /// point would move with it.
    pub fn check_offset(&self, link: &ViewLink, replacing: Option<u32>) -> Result<(), String> {
        let (Some(axis), Some(moved)) = (link.offset_axis(), link.second.view()) else {
            return Ok(());
        };
        self.offset_movable(moved, axis)?;
        let others: Vec<&ViewLink> = self
            .links
            .iter()
            .filter(|l| Some(l.id) != replacing && l.id != link.id)
            .collect();
        if others
            .iter()
            .any(|l| l.offset_axis() == Some(axis) && l.second.view() == Some(moved))
        {
            return Err(
                "another offset holds that view along that direction already: edit or remove \
                 that one"
                    .to_owned(),
            );
        }
        if let Some(fixed) = link.first.view() {
            let mut sheet = self.clone();
            sheet
                .links
                .retain(|l| Some(l.id) != replacing && l.id != link.id);
            if sheet.moved_with(moved, axis).contains(&fixed) {
                return Err(
                    "the offset's first point would move with the view it moves: pick the first \
                     point on a view that stays"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }
}

/// An offset of a sheet with its ends found (paper mm, where its views are
/// now) and its paper millimetres per unit, or why not.
pub struct FoundOffset {
    pub link: u32,
    pub first: Result<P2, String>,
    pub second: Result<P2, String>,
    pub scale: Result<f64, String>,
}

/// Each offset's id and whether it holds, or why not.
pub type OffsetStatus = Vec<(u32, Result<(), String>)>;

/// The sheet's offsets held (mitcad#5816): each in the sheet's order, its
/// second end's view and the views from it moved along its axis so that
/// its second point lies its distance from its first; the points `found`
/// where the views were before, followed as they move. What holds each, or
/// why it does not (an end lost, a view that cannot move along the axis,
/// offsets that contradict one another), and whether a view moved.
pub fn hold_offsets(sheet: &mut DrawingSheet, found: &[FoundOffset]) -> (OffsetStatus, bool) {
    let before: Vec<(u32, P2)> = sheet.views.iter().map(|v| (v.id, v.place)).collect();
    // How far a view has moved since the points were found.
    let shift = |sheet: &DrawingSheet, view: Option<u32>| -> P2 {
        let Some(id) = view else {
            return [0.0, 0.0];
        };
        let was = before.iter().find(|(v, _)| *v == id).map(|(_, p)| *p);
        match (was, sheet.view(id)) {
            (Some(was), Some(now)) => [now.place[0] - was[0], now.place[1] - was[1]],
            _ => [0.0, 0.0],
        }
    };
    // The view an offset moves, its axis and how far it is off.
    let off =
        |sheet: &DrawingSheet, f: &FoundOffset| -> Result<Option<(u32, usize, f64)>, String> {
            let Some(link) = sheet.links.iter().find(|l| l.id == f.link) else {
                return Ok(None);
            };
            let (Some(axis), Some(distance), Some(view)) =
                (link.offset_axis(), link.distance, link.second.view())
            else {
                return Ok(None);
            };
            let first = f.first.clone()?;
            let second = f.second.clone()?;
            let scale = f.scale.clone()?;
            sheet.offset_movable(view, axis)?;
            let a = first[axis] + shift(sheet, link.first.view())[axis];
            let b = second[axis] + shift(sheet, Some(view))[axis];
            Ok(Some((view, axis, a + distance * scale - b)))
        };
    let mut moved = false;
    // Offsets held one after another: as many passes as there are, so that
    // one held before the view it depends on moved holds again.
    for _ in 0..found.len().max(1) {
        let mut changed = false;
        for f in found {
            if let Ok(Some((view, axis, delta))) = off(sheet, f)
                && delta.abs() > HELD
            {
                let ids: Vec<u32> = std::iter::once(view)
                    .chain(sheet.dependents(view))
                    .collect();
                for id in ids {
                    if let Some(i) = sheet.view_index(id) {
                        sheet.views[i].place[axis] += delta;
                    }
                }
                changed = true;
                moved = true;
            }
        }
        if !changed {
            break;
        }
    }
    let status = found
        .iter()
        .map(|f| {
            let result = match off(sheet, f) {
                Ok(Some((_, _, delta))) if delta.abs() > HELD => Err(
                    "the offset cannot hold together with the sheet's other offsets: edit or \
                     remove one of them"
                        .to_owned(),
                ),
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            };
            (f.link, result)
        })
        .collect();
    (status, moved)
}

#[cfg(test)]
#[path = "view_link_5816_tests.rs"]
mod tests;
