// SPDX-License-Identifier: MIT
//! The lines, arcs and circles of the 2D drafting a model space view shows,
//! in the view's own coordinates (mitcad#6831): what a drawing sketch on
//! the view projects, and where each one is now.
//!
//! The view's coordinates are true size, as a design view's: millimetres
//! from the middle of its window, whatever the drafting's unit, so that a
//! 2 inch line is 50.8 mm in a sketch at every scale of the view. What
//! finds a curve again, and what counts as shown, is
//! [`mitcad_drafting::drafted_curves`]'s.

use mitcad_drafting::{CurveView, DraftedItem, Rect};

use super::P2;
use super::def::{Drawing, Subject};
use super::view_link_def::model_space_of;
use crate::sketch::geometry::Curve2;

/// A curve of the model space in its view's coordinates: from the window's
/// `middle`, `mm` millimetres to a unit.
fn in_view(curve: Curve2, middle: P2, mm: f64) -> Curve2 {
    let at = |p: P2| [(p[0] - middle[0]) * mm, (p[1] - middle[1]) * mm];
    match curve {
        Curve2::Line { a, b } => Curve2::Line { a: at(a), b: at(b) },
        Curve2::Circle {
            center,
            radius,
            start,
        } => Curve2::Circle {
            center: at(center),
            radius: radius * mm,
            start,
        },
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => Curve2::Arc {
            center: at(center),
            radius: radius * mm,
            start,
            end,
        },
        // The drafting gives lines, circles and arcs only.
        other => other,
    }
}

impl Drawing {
    /// Whether view `view` of sheet `si` shows the 2D drafting.
    pub fn shows_drafting(&self, si: usize, view: u32) -> bool {
        self.sheets
            .get(si)
            .and_then(|s| s.view(view))
            .is_some_and(|v| {
                v.subject
                    .as_ref()
                    .is_some_and(|s| s.model_space().is_some())
            })
    }

    /// A model space view's look at the model space, and the millimetres in
    /// a unit of it; refused in words when it shows none.
    fn curve_view(&self, si: usize, view: u32) -> Result<(CurveView<'_>, f64), String> {
        let found = self
            .sheets
            .get(si)
            .and_then(|s| s.view(view))
            .ok_or_else(|| "the view is gone from the sheet".to_owned())?;
        let (window, _, mm) = model_space_of(self, found)
            .ok_or_else(|| "the view shows no 2D drafting".to_owned())?;
        let frozen = found
            .subject
            .as_ref()
            .and_then(Subject::model_space)
            .map_or(&[][..], |(_, _, frozen)| frozen);
        let drafting = self.drafting_read()?;
        Ok((
            CurveView {
                tables: drafting.tables.as_ref(),
                model: &drafting.model,
                frozen,
                window,
            },
            mm,
        ))
    }

    /// The drafted lines, arcs, circles and polyline segments a model space
    /// view shows, block reference contents too, in draw order and in the
    /// view's coordinates; at most `most` of them.
    pub fn drafted_curves(
        &self,
        si: usize,
        view: u32,
        most: usize,
    ) -> Result<Vec<(DraftedItem, Curve2)>, String> {
        let (look, mm) = self.curve_view(si, view)?;
        let middle = look.window.center();
        Ok(look
            .curves(&look.window, most)
            .into_iter()
            .map(|(item, curve)| (item, in_view(curve, middle, mm)))
            .collect())
    }

    /// The one of them nearest a point of the view (its coordinates) within
    /// `reach` of it; none when nothing is there.
    pub fn drafted_curve_near(
        &self,
        si: usize,
        view: u32,
        at: P2,
        reach: f64,
    ) -> Result<Option<(DraftedItem, Curve2)>, String> {
        let (look, mm) = self.curve_view(si, view)?;
        let middle = look.window.center();
        let model = [middle[0] + at[0] / mm, middle[1] + at[1] / mm];
        Ok(look
            .nearest(model, reach / mm)
            .map(|(item, curve)| (item, in_view(curve, middle, mm))))
    }

    /// Where a model space view shows a drafted item now, in the view's
    /// coordinates; refused in words when it is gone or not shown.
    pub fn drafted_curve(
        &self,
        si: usize,
        view: u32,
        item: &DraftedItem,
    ) -> Result<Curve2, String> {
        let (look, mm) = self.curve_view(si, view)?;
        Ok(in_view(look.curve(item)?, look.window.center(), mm))
    }

    /// Keeps the sketches of view `view` of sheet `si` on the drafting they
    /// are linked to when the view's window changed from `before`: the
    /// view's coordinates start at the window's middle, so what was drawn
    /// beside a drafted line moves with the drafting, not with the window.
    /// A sketch without a link to the drafting stays as it was.
    pub fn keep_sketches_on_drafting(&mut self, si: usize, view: u32, before: &Rect) {
        let Some(found) = self.sheets.get(si).and_then(|s| s.view(view)) else {
            return;
        };
        let Some((window, _, mm)) = model_space_of(self, found) else {
            return;
        };
        let (was, now) = (before.center(), window.center());
        let by = [(was[0] - now[0]) * mm, (was[1] - now[1]) * mm];
        if by == [0.0, 0.0] || !found.sketches.iter().any(|s| s.follows_drafting()) {
            return;
        }
        let sheet = &mut self.sheets[si];
        if let Some(index) = sheet.view_index(view) {
            for sketch in &mut sheet.views[index].sketches {
                if sketch.follows_drafting() {
                    sketch.moved_in_view(by);
                }
            }
        }
    }
}
