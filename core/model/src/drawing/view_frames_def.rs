// SPDX-License-Identifier: MIT
//! The paper space frames of a sheet's model space views (mitcad#5584), and
//! a frame hidden (mitcad#5813, Show Frame off, the view's
//! [`super::def::Subject::ModelSpace`] `hide_frame`).
//!
//! A sheet's model space views (those not hidden) are paired in the sheet's
//! order with its paper space's plain `VIEWPORT`s in draw order, as the DXF
//! writer pairs them: each view's frame is the `VIEWPORT` of its place.
//! A hidden frame is left out of what the sheet draws and plots (the sheet
//! view, Print, PDF and SVG), and written on the `Defpoints` layer in a DXF
//! or DWG file; the view itself, its frame's layer and its selection stay
//! as they are.

use mitcad_drafting::dxf::{plain_viewport, show_middle, viewport_middle};
use mitcad_drafting::kinds::Viewport;
use mitcad_drafting::{EntityKind, Handle, Rect};

use super::P2;
use super::def::{Drawing, DrawingSheet};
use super::shared::Shared;

/// A `VIEWPORT` shaped as the frame of a view of `window` at `scale` with
/// its middle at `place`; `mm` the millimetres in a model unit.
pub fn shape_frame(vp: &mut Viewport, place: P2, window: &Rect, scale: f64, mm: f64) {
    let paper = scale * mm;
    vp.center = place;
    vp.width = window.width() * paper;
    vp.height = window.height() * paper;
    vp.view_height = window.height();
    // A file's own one keeps its view target (mitcad#6841).
    show_middle(vp, window.center());
}

/// Whether two lengths or coordinates are the same but for their rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Whether a `VIEWPORT` frames this window from this place, at whatever
/// scale.
fn frames(vp: &Viewport, place: P2, window: &Rect) -> bool {
    let middle = window.center();
    let seen = viewport_middle(vp);
    same(vp.view_height, window.height())
        && (0..2).all(|k| same(vp.center[k], place[k]) && same(seen[k], middle[k]))
}

/// The sheet's model space views a frame stands for (those not hidden),
/// in the sheet's order, by id.
pub fn framed_views(sheet: &DrawingSheet) -> Vec<u32> {
    sheet
        .views
        .iter()
        .filter(|v| !v.hidden)
        .filter(|v| {
            v.subject
                .as_ref()
                .is_some_and(|s| s.model_space().is_some())
        })
        .map(|v| v.id)
        .collect()
}

impl Drawing {
    /// The sheet's paper space's plain `VIEWPORT`s in draw order.
    pub fn plain_frames(&self, si: usize) -> Vec<Handle> {
        self.paper(si).map_or_else(Vec::new, |paper| {
            paper
                .iter()
                .filter_map(|e| match &e.kind {
                    EntityKind::Viewport(vp) if plain_viewport(vp) => Some(e.handle),
                    _ => None,
                })
                .collect()
        })
    }

    /// A model space view's frame `VIEWPORT`, when it has one.
    pub fn view_frame(&self, si: usize, view: u32) -> Option<Handle> {
        let k = framed_views(self.sheets.get(si)?)
            .iter()
            .position(|&id| id == view)?;
        self.plain_frames(si).get(k).copied()
    }

    /// The frames of the sheet's model space views whose frame is hidden
    /// (mitcad#5813), each with its view's id; none walks the paper space
    /// when no view of the sheet hides its frame.
    pub fn hidden_frames(&self, si: usize) -> Vec<(u32, Handle)> {
        let Some(sheet) = self.sheets.get(si) else {
            return Vec::new();
        };
        let views = framed_views(sheet);
        let hides = |id: u32| {
            sheet
                .view(id)
                .and_then(|v| v.subject.as_ref())
                .is_some_and(|s| s.frame_hidden())
        };
        if !views.iter().any(|&id| hides(id)) {
            return Vec::new();
        }
        views
            .iter()
            .zip(self.plain_frames(si))
            .filter(|(id, _)| hides(**id))
            .map(|(&id, handle)| (id, handle))
            .collect()
    }
}

/// The views at the sheet's scale (mitcad#6965).
impl Drawing {
    /// The drawing's millimetres per model unit, as its viewports draw.
    pub fn viewport_mm(&self) -> f64 {
        let mm = self.drafting.units().to_mm(1.0);
        if mm.is_finite() && mm > 0.0 { mm } else { 1.0 }
    }

    /// Writes each sheet's scale into the views that follow it
    /// ([`DrawingSheet::settle_sheet_scale`]), and shapes the frames of its
    /// model space views that do as they are shown now. A frame that shows
    /// another window, or stands elsewhere, is not such a view's: it stays
    /// as it is. A sheet where nothing changes is not copied (mitcad#4828).
    pub(super) fn settle_sheet_scales(&mut self) -> Result<(), String> {
        for si in 0..self.sheets.len() {
            if self.sheets[si].sheet_scale_unsettled() {
                Shared::make_mut(&mut self.sheets[si]).settle_sheet_scale();
            }
            let followers: Vec<u32> = framed_views(&self.sheets[si])
                .into_iter()
                .filter(|&id| self.sheets[si].follows_sheet_scale(id))
                .collect();
            for id in followers {
                self.scale_frame(si, id)?;
            }
        }
        Ok(())
    }

    /// Shapes a model space view's frame at the view's scale, its window
    /// kept, when the frame is at another.
    fn scale_frame(&mut self, si: usize, id: u32) -> Result<(), String> {
        let mm = self.viewport_mm();
        let Some(handle) = self.view_frame(si, id) else {
            return Ok(());
        };
        let Some((place, window, scale)) = self.sheets[si].view(id).and_then(|v| {
            // The window with its sides as the view's turn has them on the
            // sheet, as its frame shows them (mitcad#6837).
            let look = self.model_space_look(v)?;
            let [w, h] = look.turn.size([look.window.width(), look.window.height()]);
            let [x, y] = look.window.center();
            let window = Rect::new([x - w / 2.0, y - h / 2.0], [x + w / 2.0, y + h / 2.0]);
            Some((look.place, window, look.scale))
        }) else {
            return Ok(());
        };
        let stale = self
            .paper(si)
            .and_then(|paper| paper.get(handle))
            .is_some_and(|e| match &e.kind {
                EntityKind::Viewport(vp) => {
                    frames(vp, place, &window) && !same(vp.height, window.height() * scale * mm)
                }
                _ => false,
            });
        if !stale {
            return Ok(());
        }
        let key = self.paper_key(si);
        if let Some(paper) = self.drafting_mut()?.papers.get_mut(&key) {
            paper.modify(handle, |e| {
                if let EntityKind::Viewport(vp) = &mut e.kind {
                    shape_frame(vp, place, &window, scale, mm);
                }
            });
        }
        Ok(())
    }
}

/// What the Symbol Library asks of a drawing's views (mitcad#6225).
impl Drawing {
    /// The annotation factors (model per paper: 10 for 1:10) of the
    /// sheets' views of the model space and of their details, each once.
    pub fn model_view_factors(&self) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        let scales = self.sheets.iter().flat_map(|s| {
            s.views.iter().filter_map(move |v| {
                match v.subject.as_ref().and_then(|s| s.model_space()) {
                    Some((_, scale, _)) => Some(scale),
                    // A detail of one, at its own scale (mitcad#6960).
                    None => s.is_model_space_detail(v.id).then(|| s.scale(v.id)),
                }
            })
        });
        for scale in scales {
            if !(scale.is_finite() && scale > 0.0) {
                continue;
            }
            let factor = 1.0 / scale;
            if !out
                .iter()
                .any(|f| mitcad_drafting::annotation::same_factor(*f, factor))
            {
                out.push(factor);
            }
        }
        out
    }
}
