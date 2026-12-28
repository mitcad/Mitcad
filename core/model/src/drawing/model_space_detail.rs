// SPDX-License-Identifier: MIT
//! What a view of the drawing's 2D model space shows, its details too
//! (mitcad#6960). A detail view of a model space view (or of a detail of
//! one) is an ordinary detail: its circle's centre and radius in its
//! parent's view coordinates (millimetres from the middle of the base
//! view's window, turned as the base view is), its scale twice its parent's
//! unless it has its own, its letter and its label. It keeps no window,
//! turn or frozen layers of its own: they are worked out here, the square
//! round its circle and the turn and the layers of its base view, so that
//! it follows both.
//!
//! As the view coordinates start at the window's middle, a base view
//! panned, zoomed or resized would take its details to another place of
//! the model; so would another drafting unit.
//! [`Drawing::hold_model_space_details`] keeps each on what it enlarges.
//! When the base view is turned, its details' circles turn with it as every
//! detail's do. A detail may be on another sheet than the view it is made
//! from (mitcad#6961, [`super::elsewhere`]).

use mitcad_drafting::{Handle, Rect};

use super::def::{Drawing, DrawingSheet, DrawingView, ViewKind};
use super::drafting_def::viewport_projection;
use super::model_space_look::ModelSpaceLook;
use super::shared::Shared;
use super::{P2, ViewCurve, ViewProjection};

/// How far a detail's circle may lie from where its base view's turn takes
/// it and still be the circle it was, model millimetres.
const SAME_CIRCLE: f64 = 1e-6;

/// What a view of the model space shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelSpaceShown {
    /// Its window, place, scale and turn: a detail's window is the square
    /// round its circle, its turn its base view's.
    pub look: ModelSpaceLook,
    /// The layers frozen in it: a detail's are its base view's.
    pub frozen_layers: Vec<Handle>,
    /// A detail's radius in the drawing's unit: what it shows is cut to
    /// the circle of it about the window's middle. None: to the window.
    pub radius: Option<f64>,
}

impl DrawingSheet {
    /// Whether a view is a detail of a model space view, or of a detail
    /// of one (mitcad#6960); the view, or those it is made from, may be on
    /// another sheet ([`DrawingSheet::known_view`]).
    pub fn is_model_space_detail(&self, id: u32) -> bool {
        self.known_view(id)
            .is_some_and(|v| matches!(v.kind, ViewKind::Detail { .. }))
            && self.subject(id).model_space().is_some()
    }
}

/// A point whose coordinates are numbers.
fn finite(p: P2) -> Option<P2> {
    p.iter().all(|v| v.is_finite()).then_some(p)
}

/// The view a view of `sheet` is made from in the end, on whichever sheet:
/// itself for a base view.
fn base_of<'a>(sheet: &'a DrawingSheet, view: &'a DrawingView) -> Option<&'a DrawingView> {
    let mut at = view;
    // No longer a chain than the sheet knows views.
    for _ in 0..=sheet.views.len() + sheet.elsewhere.len() {
        let Some(parent) = at.kind.parent() else {
            return Some(at);
        };
        at = sheet.known_view(parent)?;
    }
    None
}

/// A detail's circle: its centre and its radius.
fn circle_of(view: &DrawingView) -> Option<(P2, f64)> {
    match &view.kind {
        ViewKind::Detail { center, radius, .. } => Some((*center, *radius)),
        _ => None,
    }
}

impl Drawing {
    /// What a view of sheet `si` shows of the model space: a model space
    /// view its window, a detail of one its circle; None for a view of the
    /// 3D model.
    pub fn model_space_shown(&self, si: usize, id: u32) -> Option<ModelSpaceShown> {
        let sheet = self.sheets.get(si)?;
        let view = sheet.view(id)?;
        let base = base_of(sheet, view)?;
        let look = self.model_space_look(base)?;
        let (_, _, frozen) = base.subject.as_ref()?.model_space()?;
        let (look, radius) = match &view.kind {
            ViewKind::Base { .. } => (look, None),
            ViewKind::Detail { center, radius, .. } => {
                let middle = finite(look.from_view(*center))?;
                let r = radius / look.mm;
                let window = Rect::new(
                    [middle[0] - r, middle[1] - r],
                    [middle[0] + r, middle[1] + r],
                );
                let detail = ModelSpaceLook {
                    window,
                    place: view.place,
                    scale: sheet.scale(id),
                    ..look
                };
                (detail, Some(r))
            }
            _ => return None,
        };
        Some(ModelSpaceShown {
            look,
            frozen_layers: frozen.to_vec(),
            radius,
        })
    }

    /// The curves a view of the model space shows, in its view coordinates
    /// ([`viewport_projection`]); a detail's in its parent's, as every
    /// detail's are, cut to the square round its circle, without a frame.
    /// None for a view of the 3D model.
    pub fn model_space_projection(&self, si: usize, id: u32) -> Option<ViewProjection> {
        let seen = self.model_space_shown(si, id)?;
        let mut projection = viewport_projection(self, &seen.look, &seen.frozen_layers);
        if let ViewKind::Detail { center, .. } = &self.sheets.get(si)?.view(id)?.kind {
            // The window's sides are its hidden edges.
            projection.edges.retain(|e| e.visible);
            for edge in &mut projection.edges {
                moved(&mut edge.curve, *center);
            }
        }
        Some(projection)
    }

    /// Keeps the details of its model space views on what they enlarge
    /// (mitcad#6960) when a view's window or the drafting's unit is not
    /// what it was in `before`: their circles' centres and radii are taken
    /// into the view's coordinates as they are now, turned too when the same
    /// change turned the view. A detail added, or whose circle the same
    /// change moved, stays as given.
    pub(crate) fn hold_model_space_details(&mut self, before: &Drawing) {
        let mut held: Vec<(usize, u32, P2, f64)> = Vec::new();
        for (si, sheet) in self.sheets.iter().enumerate() {
            for detail in &sheet.views {
                let Some((center, radius)) = circle_of(detail) else {
                    continue;
                };
                // The base view may be on another sheet (mitcad#6961).
                let Some(base) = base_of(sheet, detail) else {
                    continue;
                };
                let Some(now) = self.model_space_look(base) else {
                    continue;
                };
                let (Some((_, old_base)), Some((_, old_detail))) =
                    (before.find_view(base.id), before.find_view(detail.id))
                else {
                    continue;
                };
                let (Some(was), Some((old, old_radius))) =
                    (before.model_space_look(old_base), circle_of(old_detail))
                else {
                    continue;
                };
                if was.window.center() == now.window.center() && was.mm == now.mm {
                    continue;
                }
                // Where the view's turn alone takes it.
                let turned = now.turn.apply(was.turn.undo(old));
                let same = |k: usize| (center[k] - turned[k]).abs() <= SAME_CIRCLE;
                if radius != old_radius || !(same(0) && same(1)) {
                    continue;
                }
                let to = now.in_view(was.from_view(old));
                held.push((si, detail.id, to, radius / was.mm * now.mm));
            }
        }
        if held.is_empty() {
            return;
        }
        // Only a sheet with a detail to change is copied (mitcad#4828).
        for (si, id, to, size) in held {
            if let Some(ViewKind::Detail { center, radius, .. }) =
                Shared::make_mut(&mut self.sheets[si])
                    .views
                    .iter_mut()
                    .find(|v| v.id == id)
                    .map(|v| &mut v.kind)
            {
                *center = to;
                *radius = size;
            }
        }
        // The sheets that draw the circle of a detail on another one.
        self.link_sheets();
    }
}

/// A curve moved by `by`.
fn moved(curve: &mut ViewCurve, by: P2) {
    let shift = |p: &mut P2| *p = [p[0] + by[0], p[1] + by[1]];
    match curve {
        ViewCurve::Line(a, b) => {
            shift(a);
            shift(b);
        }
        ViewCurve::Arc { center, .. } => shift(center),
        ViewCurve::Polyline(points) => points.iter_mut().for_each(shift),
        ViewCurve::Spline(spline) => {
            spline.poles.iter_mut().for_each(shift);
            spline.points.iter_mut().for_each(shift);
        }
    }
}
