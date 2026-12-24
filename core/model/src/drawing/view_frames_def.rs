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

use mitcad_drafting::dxf::plain_viewport;
use mitcad_drafting::{EntityKind, Handle};

use super::def::{Drawing, DrawingSheet};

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

/// What the Symbol Library asks of a drawing's views (mitcad#6225).
impl Drawing {
    /// The annotation factors (model per paper: 10 for 1:10) of the
    /// sheets' views of the model space, each once.
    pub fn model_view_factors(&self) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        for view in self.sheets.iter().flat_map(|s| s.views.iter()) {
            let Some((_, scale, _)) = view.subject.as_ref().and_then(|s| s.model_space()) else {
                continue;
            };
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
