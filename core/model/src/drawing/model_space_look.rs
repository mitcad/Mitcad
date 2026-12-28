// SPDX-License-Identifier: MIT
//! Where a model space view shows the model space on its sheet
//! (mitcad#6837): the one map between the two that everything reading or
//! drawing such a view goes through, with the view's turn.
//!
//! A model point `p` lies on the sheet at `place + turn((p - middle) ×
//! scale × mm)`: `middle` the window's middle, `scale` the sheet's
//! millimetres per model millimetre, `mm` the millimetres in a unit of the
//! drawing. In the view's own coordinates, those its annotations and
//! drawing sketches are in, it lies at `turn((p - middle) × mm)`.
//!
//! The view's frame on the sheet is its window turned with it about its
//! middle. It stays upright, so the view turns by quarter turns only
//! ([`QUARTER_TURNS_ONLY`]); one a file has turned otherwise (before
//! mitcad#6837) shows its drafting so, in the frame of the nearest quarter
//! turn.

use mitcad_drafting::dxf::show_middle;
use mitcad_drafting::kinds::Viewport;
use mitcad_drafting::{EntityKind, Rect, Turn};

use super::P2;
use super::def::{Drawing, DrawingView, Subject};

/// Why a model space view is not turned by another angle.
pub const QUARTER_TURNS_ONLY: &str = "a model space view turns by quarter turns only, as its frame stays upright on the sheet: give \
     0, 90, 180 or 270 degrees";

/// A model space view's look at the model space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelSpaceLook {
    /// The window of the model space it shows, in the drawing's unit.
    pub window: Rect,
    /// The frame's middle on the sheet, sheet millimetres.
    pub place: P2,
    /// Sheet millimetres per model millimetre.
    pub scale: f64,
    /// Millimetres in a unit of the drawing.
    pub mm: f64,
    /// How far the view is turned.
    pub turn: Turn,
}

impl ModelSpaceLook {
    /// Sheet millimetres per unit of the model space.
    pub fn per_unit(&self) -> f64 {
        self.scale * self.mm
    }

    /// Where a model point lies on the sheet.
    pub fn to_sheet(&self, model: P2) -> P2 {
        let middle = self.window.center();
        let k = self.per_unit();
        let d = self
            .turn
            .apply([(model[0] - middle[0]) * k, (model[1] - middle[1]) * k]);
        [self.place[0] + d[0], self.place[1] + d[1]]
    }

    /// The model point under a sheet point.
    pub fn to_model(&self, sheet: P2) -> P2 {
        let middle = self.window.center();
        let k = self.per_unit();
        let d = self
            .turn
            .undo([sheet[0] - self.place[0], sheet[1] - self.place[1]]);
        [middle[0] + d[0] / k, middle[1] + d[1] / k]
    }

    /// A model point in the view's own coordinates.
    pub fn in_view(&self, model: P2) -> P2 {
        let middle = self.window.center();
        self.turn.apply([
            (model[0] - middle[0]) * self.mm,
            (model[1] - middle[1]) * self.mm,
        ])
    }

    /// The model point at a point of the view's own coordinates.
    pub fn from_view(&self, at: P2) -> P2 {
        let middle = self.window.center();
        let d = self.turn.undo(at);
        [middle[0] + d[0] / self.mm, middle[1] + d[1] / self.mm]
    }

    /// Its frame's width and height on the sheet.
    pub fn frame_size(&self) -> P2 {
        let k = self.per_unit();
        self.turn
            .size([self.window.width() * k, self.window.height() * k])
    }

    /// Its frame on the sheet.
    pub fn frame(&self) -> Rect {
        let [w, h] = self.frame_size();
        Rect::new(
            [self.place[0] - w / 2.0, self.place[1] - h / 2.0],
            [self.place[0] + w / 2.0, self.place[1] + h / 2.0],
        )
    }

    /// The window a frame drawn on the sheet covers, the model staying
    /// where it is.
    pub fn window_under(&self, frame: &Rect) -> Rect {
        if self.turn.is_quarters() {
            return Rect::new(self.to_model(frame.min), self.to_model(frame.max));
        }
        let middle = self.to_model(frame.center());
        let k = self.per_unit();
        let [w, h] = self.turn.size([frame.width() / k, frame.height() / k]);
        Rect::new(
            [middle[0] - w / 2.0, middle[1] - h / 2.0],
            [middle[0] + w / 2.0, middle[1] + h / 2.0],
        )
    }

    /// Its place when the model point `model` is to lie at the sheet point
    /// `at`.
    pub fn place_putting(&self, model: P2, at: P2) -> P2 {
        let now = self.to_sheet(model);
        [
            at[0] - (now[0] - self.place[0]),
            at[1] - (now[1] - self.place[1]),
        ]
    }

    /// Shapes the paper space `VIEWPORT` that is its frame: its place and
    /// size on the sheet, and the middle and the height of what it shows.
    /// Not its turn, which the view keeps: a turned `VIEWPORT` is a file's
    /// own, no view's frame (`mitcad_drafting::dxf::plain_viewport`); a DXF
    /// or DWG file written has it.
    pub fn shape(&self, vp: &mut Viewport) {
        [vp.width, vp.height] = self.frame_size();
        vp.center = self.place;
        // A file's own one keeps its view target (mitcad#6841).
        show_middle(vp, self.window.center());
        vp.view_height = self.turn.size([self.window.width(), self.window.height()])[1];
    }
}

impl Drawing {
    /// The millimetres in a unit of its model space, 1 for a unit without
    /// a length.
    pub fn model_space_mm(&self) -> f64 {
        let mm = self.drafting.units().to_mm(1.0);
        if mm.is_finite() && mm > 0.0 { mm } else { 1.0 }
    }

    /// How a view shows the model space; None for a view of the design.
    pub fn model_space_look(&self, view: &DrawingView) -> Option<ModelSpaceLook> {
        let (window, scale, _) = view.subject.as_ref().and_then(Subject::model_space)?;
        Some(ModelSpaceLook {
            window: *window,
            place: view.place,
            scale,
            mm: self.model_space_mm(),
            turn: Turn::of(view.rotation),
        })
    }

    /// Turns the frames of the model space views saved turned while their
    /// frames were not (before mitcad#6837) with their views. A frame of
    /// another size than its view's stays as it is.
    pub(super) fn turn_frames_left_behind(&mut self) {
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
        let mut left = Vec::new();
        for (si, sheet) in self.sheets.iter().enumerate() {
            for view in sheet.views.iter().filter(|v| v.rotation != 0.0) {
                let Some(look) = self.model_space_look(view) else {
                    continue;
                };
                let [w, h] = look.frame_size();
                if !look.turn.swaps_sides() || same(w, h) {
                    continue;
                }
                let (Some(key), Some(handle)) = (&sheet.paper, self.view_frame(si, view.id)) else {
                    continue;
                };
                let unturned = self
                    .paper(si)
                    .and_then(|paper| paper.get(handle))
                    .is_some_and(|e| {
                        matches!(&e.kind, EntityKind::Viewport(vp)
                            if same(vp.width, h) && same(vp.height, w))
                    });
                if unturned {
                    left.push((key.clone(), handle, look));
                }
            }
        }
        if left.is_empty() {
            return;
        }
        // Drafting not read has no frames to turn: none is left then.
        let Ok(drafting) = self.drafting_mut() else {
            return;
        };
        for (key, handle, look) in left {
            if let Some(paper) = drafting.papers.get_mut(&key) {
                paper.modify(handle, |e| {
                    if let EntityKind::Viewport(vp) = &mut e.kind {
                        look.shape(vp);
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(degrees: f64) -> ModelSpaceLook {
        ModelSpaceLook {
            window: Rect::new([0.0, 0.0], [8.0, 4.0]),
            place: [100.0, 50.0],
            scale: 0.5,
            mm: 10.0,
            turn: Turn::of(degrees),
        }
    }

    #[test]
    fn a_turned_view_maps_the_model_space_and_back() {
        let left = look(90.0);
        // The window's right side is up.
        assert_eq!(left.to_sheet([8.0, 2.0]), [100.0, 70.0]);
        assert_eq!(left.to_model([100.0, 70.0]), [8.0, 2.0]);
        assert_eq!(left.in_view([8.0, 2.0]), [0.0, 40.0]);
        assert_eq!(left.from_view([0.0, 40.0]), [8.0, 2.0]);
        assert_eq!(left.frame(), Rect::new([90.0, 30.0], [110.0, 70.0]));
        assert_eq!(left.window_under(&left.frame()), left.window);
        // A frame grown upwards shows more of the model to the right.
        assert_eq!(
            left.window_under(&Rect::new([90.0, 30.0], [110.0, 80.0])),
            Rect::new([0.0, 0.0], [10.0, 4.0])
        );
        assert_eq!(left.place_putting([8.0, 2.0], [0.0, 0.0]), [0.0, -20.0]);
        assert_eq!(look(0.0).to_sheet([8.0, 2.0]), [120.0, 50.0]);
        assert_eq!(look(180.0).to_sheet([8.0, 2.0]), [80.0, 50.0]);
        assert_eq!(look(-90.0).to_sheet([8.0, 2.0]), [100.0, 30.0]);
    }

    #[test]
    fn another_angle_of_an_old_file_keeps_an_upright_frame() {
        let turned = look(80.0);
        assert_eq!(turned.frame(), look(90.0).frame());
        let same = turned.window_under(&turned.frame());
        assert!((same.width() - 8.0).abs() < 1e-9 && (same.height() - 4.0).abs() < 1e-9);
    }
}
