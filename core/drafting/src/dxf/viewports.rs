// SPDX-License-Identifier: MIT
//! A layout's `VIEWPORT`s as a sheet's model space viewports and back
//! (mitcad#4748). A sheet's model space viewport is a window of the model
//! space (the drawing's unit) drawn at a scale (sheet millimetres per
//! model millimetre) about its place on the sheet; a `VIEWPORT` is its
//! size and center on the paper with the model's view center and height.
//! The view center (DXF 12) is measured from the view target (17): the two
//! together are the model's point in its middle ([`viewport_middle`],
//! [`show_middle`], mitcad#6841).
//! Only a plain viewport is one: seen from above, not turned, of a size.
//! One turned by quarter turns is made a plain one when a file is read,
//! its turn kept by the sheet's view ([`untwisted`], mitcad#6837), and
//! written with its turn again ([`ViewportOut::turned`]); one turned
//! otherwise or a 3D one stays as the file has it.

use mitcad_geom2d::geometry::P2;

use super::ViewportOut;
use crate::command::Ucs;
use crate::handle::Handle;
use crate::kinds::Viewport;
use crate::rect::Rect;
use crate::tables::Tables;
use crate::turn::Turn;
use crate::ucs::UcsSet;

/// Whether a paper space's `VIEWPORT` is a model space viewport a sheet
/// can show: not the paper space's own (id 1), seen from above, not
/// turned, of a size.
pub fn plain_viewport(vp: &Viewport) -> bool {
    vp.twist == 0.0 && seen_from_above(vp)
}

/// Whether a `VIEWPORT` shows the model space seen from above, turned or
/// not: not the paper space's own, of a size.
fn seen_from_above(vp: &Viewport) -> bool {
    let [x, y, z] = vp.view_direction;
    let up = x == 0.0 && y == 0.0 && z > 0.0;
    vp.id != 1
        && up
        && [vp.width, vp.height, vp.view_height]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
}

/// The model space's point in the middle of a plain viewport: its view
/// center (DXF 12) from its view target (17).
pub fn viewport_middle(vp: &Viewport) -> P2 {
    let (c, t) = (vp.view_center, vp.view_target);
    [c[0] + t[0], c[1] + t[1]]
}

/// Puts a point of the model space in the middle of a plain viewport, its
/// view target kept.
pub fn show_middle(vp: &mut Viewport, middle: P2) {
    let t = vp.view_target;
    vp.view_center = [middle[0] - t[0], middle[1] - t[1]];
}

/// A viewport of a file turned by quarter turns (DXF 51) as a plain one
/// and its turn (mitcad#6837), which the sheet's view keeps; None for one
/// that is not turned or turned otherwise. The file's view center (12) is
/// in the turned view's coordinates from its target (17): the plain one's
/// is the model space's point.
pub fn untwisted(vp: &Viewport) -> Option<(Viewport, Turn)> {
    let turn = Turn::of(vp.twist.to_degrees());
    if vp.twist == 0.0 || !vp.twist.is_finite() || !turn.is_quarters() || !seen_from_above(vp) {
        return None;
    }
    let center = turn.undo(vp.view_center);
    let mut plain = vp.clone();
    plain.twist = 0.0;
    plain.view_center = [center[0] + vp.view_target[0], center[1] + vp.view_target[1]];
    plain.view_target = [0.0, 0.0, 0.0];
    Some((plain, turn))
}

/// A plain viewport's window of the model space (the drawing's unit) and
/// scale (sheet millimetres per model millimetre); its paper space's
/// lengths are paper millimetres, `mm_per_unit` the drawing's unit.
pub fn viewport_window(vp: &Viewport, mm_per_unit: f64) -> Option<(Rect, f64)> {
    if !plain_viewport(vp) || !(mm_per_unit.is_finite() && mm_per_unit > 0.0) {
        return None;
    }
    let h = vp.view_height;
    let w = h * vp.width / vp.height;
    let c = viewport_middle(vp);
    let window = Rect::new(
        [c[0] - w / 2.0, c[1] - h / 2.0],
        [c[0] + w / 2.0, c[1] + h / 2.0],
    );
    let scale = vp.height / (h * mm_per_unit);
    (window.is_finite() && scale.is_finite() && scale > 0.0).then_some((window, scale))
}

/// A viewport's own UCS (mitcad#4902; DXF 110, 120, 111, 121 and the named
/// UCS of 345), when it has one other than the world's.
pub fn viewport_ucs(vp: &Viewport, tables: &Tables) -> Option<UcsSet> {
    let value = |code: i32| {
        vp.extra
            .iter()
            .find(|g| g.0 == code)
            .and_then(|g| g.1.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let origin = [value(110).unwrap_or(0.0), value(120).unwrap_or(0.0)];
    let x = [value(111).unwrap_or(1.0), value(121).unwrap_or(0.0)];
    if x[0] == 0.0 && x[1] == 0.0 {
        return None;
    }
    let name = vp
        .extra
        .iter()
        .find(|g| g.0 == 345)
        .and_then(|g| Handle::parse_hex(&g.1))
        .and_then(|h| tables.ucss.get(h))
        .map(|u| u.name.clone())
        .unwrap_or_default();
    let set = UcsSet {
        ucs: Ucs::new(origin, x[1].atan2(x[0])),
        name,
    };
    (set != UcsSet::default()).then_some(set)
}

impl ViewportOut {
    /// A sheet's model space viewport as a `VIEWPORT`: its place on the
    /// sheet (paper millimetres), its window of the model space (the
    /// drawing's unit) and scale (sheet millimetres per model millimetre),
    /// `mm_per_unit` the drawing's unit.
    pub fn of_window(
        place: P2,
        window: &Rect,
        scale: f64,
        mm_per_unit: f64,
        frozen_layers: Vec<Handle>,
        ucs: Option<UcsSet>,
    ) -> ViewportOut {
        let paper = scale * mm_per_unit;
        ViewportOut {
            center: place,
            width: window.width() * paper,
            height: window.height() * paper,
            view_center: window.center(),
            view_height: window.height(),
            frozen_layers,
            ucs,
            layer: None,
            twist: Turn::NONE,
            round: false,
        }
    }

    /// It with the model turned in it (mitcad#6837), as its view is on the
    /// sheet: the frame turns along about its middle.
    pub fn turned(mut self, turn: Turn) -> ViewportOut {
        if turn.swaps_sides() {
            // Its height shows what its width did.
            self.view_height *= self.width / self.height;
        }
        [self.width, self.height] = turn.size([self.width, self.height]);
        self.view_center = turn.apply(self.view_center);
        self.twist = turn;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Viewport {
        Viewport {
            center: [150.0, 100.0],
            width: 200.0,
            height: 100.0,
            id: 2,
            status: 2,
            view_center: [5.0, 2.5],
            view_height: 2.0,
            twist: 0.0,
            view_direction: [0.0, 0.0, 1.0],
            view_target: [0.0, 0.0, 0.0],
            flags: 0,
            frozen_layers: Vec::new(),
            clip: None,
            extra: Vec::new(),
        }
    }

    #[test]
    fn a_viewport_is_a_window_at_a_scale_and_back() {
        let vp = viewport();
        // A metre drawing: 2 m high on 100 mm of paper, 1:20.
        let (window, scale) = viewport_window(&vp, 1000.0).unwrap();
        assert_eq!(window, Rect::new([3.0, 1.5], [7.0, 3.5]));
        assert!((scale - 0.05).abs() < 1e-12);
        let out = ViewportOut::of_window(vp.center, &window, scale, 1000.0, Vec::new(), None);
        assert!((out.width - 200.0).abs() < 1e-9 && (out.height - 100.0).abs() < 1e-9);
        assert_eq!(out.view_center, vp.view_center);
        assert_eq!(out.view_height, vp.view_height);
        // Turned, seen from aside or the paper space's own: none.
        let changes: [fn(&mut Viewport); 3] = [
            |v| v.twist = 0.5,
            |v| v.view_direction = [1.0, 0.0, 0.0],
            |v| v.id = 1,
        ];
        for change in changes {
            let mut v = viewport();
            change(&mut v);
            assert!(viewport_window(&v, 1.0).is_none());
        }
    }

    #[test]
    fn a_viewport_s_window_is_about_its_view_center_from_its_target() {
        let mut vp = viewport();
        vp.view_target = [100.0, -50.0, 7.0];
        let (window, scale) = viewport_window(&vp, 1000.0).unwrap();
        assert_eq!(window, Rect::new([103.0, -48.5], [107.0, -46.5]));
        assert!((scale - 0.05).abs() < 1e-12);
        // Another point in its middle: the target stays.
        show_middle(&mut vp, [110.0, -40.0]);
        assert_eq!(vp.view_center, [10.0, 10.0]);
        assert_eq!(vp.view_target, [100.0, -50.0, 7.0]);
        let (window, _) = viewport_window(&vp, 1000.0).unwrap();
        assert_eq!(window, Rect::new([108.0, -41.0], [112.0, -39.0]));
    }

    #[test]
    fn a_viewport_turned_a_quarter_is_a_plain_one_and_its_turn() {
        // The plain one's window, 4 by 2 about 5, 2.5, turned to the left:
        // 100 wide and 200 high on the sheet.
        let window = Rect::new([3.0, 1.5], [7.0, 3.5]);
        let turn = Turn::of(90.0);
        let out = ViewportOut::of_window([150.0, 100.0], &window, 0.05, 1000.0, Vec::new(), None)
            .turned(turn);
        assert!((out.width - 100.0).abs() < 1e-9 && (out.height - 200.0).abs() < 1e-9);
        assert_eq!(out.view_center, [-2.5, 5.0]);
        assert!((out.view_height - 4.0).abs() < 1e-12);
        // As a file has it, its target moved: read as it was.
        let mut vp = viewport();
        (vp.width, vp.height, vp.view_height) = (out.width, out.height, out.view_height);
        vp.twist = turn.radians();
        vp.view_target = [1.0, 1.0, 0.0];
        vp.view_center = turn.apply([4.0, 1.5]);
        assert!(!plain_viewport(&vp));
        let (plain, read) = untwisted(&vp).unwrap();
        assert_eq!(read, turn);
        assert!(plain_viewport(&plain));
        assert_eq!(plain.view_center, [5.0, 2.5]);
        assert_eq!(plain.view_target, [0.0; 3]);
        // Not turned, or by another angle: none.
        assert!(untwisted(&viewport()).is_none());
        vp.twist = 0.5;
        assert!(untwisted(&vp).is_none());
    }

    #[test]
    fn a_viewport_s_own_ucs_is_read() {
        let mut vp = viewport();
        let d = crate::space::Drafting::new();
        let tables = &d.tables;
        assert_eq!(viewport_ucs(&vp, tables), None);
        vp.extra = vec![
            crate::raw::RawGroup(110, "3".to_string()),
            crate::raw::RawGroup(120, "4".to_string()),
            crate::raw::RawGroup(111, "0".to_string()),
            crate::raw::RawGroup(121, "1".to_string()),
        ];
        let set = viewport_ucs(&vp, tables).unwrap();
        assert_eq!(set.ucs.origin, [3.0, 4.0]);
        assert!((set.ucs.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }
}
