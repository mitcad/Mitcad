// SPDX-License-Identifier: MIT
//! Tables docked to a sheet's frame and title block (mitcad#5473): a
//! table's drag (the `drawing_snap` query) snaps its box flush onto the
//! frame's inner sides and corners, or onto the title block's top (with
//! its revision table's full room), its left side and the corners they
//! make, when its box comes within [`REACH`] of them; a table dropped
//! there keeps the dock (`TableSettings::dock`), and whenever the sheet is
//! drawn its place is worked out from the dock and its box as it is then
//! ([`docked_place`]), so that it stays flush as its rows and columns
//! change and follows a change of the sheet's size or template.
//!
//! The table's box is the box of what the sheet draws of it on the sheet
//! (its title and its grid, [`table_box`]); a hole table's tags and origin
//! on its view are left out. A frame or a title block that the sheet's
//! template does not draw is no outline ([`Outlines::of`]). With a
//! revision table in the frame's upper right corner (mitcad#6259) a table
//! docked to the frame's top there sits flush under it.

use super::P2;
use super::compose::{self, Bounds};
use super::tables::{TableData, lay_out_table};
use super::template::SheetTemplate;

pub use mitcad_model::drawing::tables_def::{DockOutline, DockSpot, TableDock};

/// How near an outline a table's box snaps onto it, sheet mm.
pub const REACH: f64 = 3.0;

/// What a box flush on an outline may still overlap of the title block,
/// mm (rounding only).
const TOUCH: f64 = 1e-6;

/// The outlines of a sheet a table docks to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outlines {
    /// The frame's lower left and upper right corners, when the sheet
    /// draws a frame.
    pub frame: Option<(P2, P2)>,
    /// The title block's lower left corner and its upper right one at the
    /// top of the revision table's full room, when the sheet draws a title
    /// block.
    pub title: Option<(P2, P2)>,
    /// The box of a revision table in the frame's upper right corner with
    /// all its rows (mitcad#6259), when the sheet's template has one: a
    /// table at the frame's top sits flush under it.
    pub revisions: Option<(P2, P2)>,
}

impl Outlines {
    /// A sheet's outlines: its template's frame and title block (with its
    /// revision table's room), each only when the template draws it; the
    /// simple frame and title block of a sheet without a template.
    pub fn of(template: Option<&SheetTemplate>, width: f64, height: f64) -> Self {
        match template {
            Some(t) => Self {
                frame: t.show_frame.then(|| t.frame(width, height)),
                title: t.show_title_block.then(|| {
                    let (min, max) = t.title_box(width, height);
                    (min, [max[0], min[1] + t.title_room()])
                }),
                revisions: t.corner_table(width, height),
            },
            None => Self {
                frame: Some(compose::frame(width, height)),
                title: Some(compose::title_box(width, height)),
                revisions: None,
            },
        }
    }

    /// An outline's corners, when the sheet draws it.
    fn of_kind(&self, outline: DockOutline) -> Option<(P2, P2)> {
        match outline {
            DockOutline::Frame => self.frame,
            DockOutline::TitleBlock => self.title,
        }
    }
}

/// The box of a table drawn at `place` (its title and its grid), without
/// a hole table's tags and origin on its view.
pub fn table_box(data: &TableData, place: P2, scale: f64) -> Bounds {
    let own = TableData {
        tags: Vec::new(),
        origin: None,
        ..data.clone()
    };
    lay_out_table(0, "table", &own, place, scale).bounds
}

/// How far a box moves along x and y to sit flush at a dock, each `None`
/// along a side (the box keeps its place along it); `None` when the sheet
/// draws no such outline or the title block has no such corner or side.
pub fn shift(dock: TableDock, b: &Bounds, outlines: &Outlines) -> Option<[Option<f64>; 2]> {
    use DockSpot::{Bottom, Left, LowerLeft, LowerRight, Right, Top, UpperLeft, UpperRight};
    let (lo, hi) = outlines.of_kind(dock.outline)?;
    Some(match dock.outline {
        // Inside the frame.
        DockOutline::Frame => {
            let x = match dock.at {
                UpperLeft | LowerLeft | Left => Some(lo[0] - b.min[0]),
                UpperRight | LowerRight | Right => Some(hi[0] - b.max[0]),
                Top | Bottom => None,
            };
            // The frame's top, or the bottom of a revision table there that
            // the box would be under (mitcad#6259).
            let dx = x.unwrap_or(0.0);
            let top = match outlines.revisions {
                Some((low, high))
                    if b.min[0] + dx < high[0] - TOUCH && b.max[0] + dx > low[0] + TOUCH =>
                {
                    low[1]
                }
                _ => hi[1],
            };
            let y = match dock.at {
                UpperLeft | UpperRight | Top => Some(top - b.max[1]),
                LowerLeft | LowerRight | Bottom => Some(lo[1] - b.min[1]),
                Left | Right => None,
            };
            [x, y]
        }
        // Outside the title block: above it or to its left.
        DockOutline::TitleBlock => match dock.at {
            Top => [None, Some(hi[1] - b.min[1])],
            Left => [Some(lo[0] - b.max[0]), None],
            UpperLeft => [Some(lo[0] - b.min[0]), Some(hi[1] - b.min[1])],
            UpperRight => [Some(hi[0] - b.max[0]), Some(hi[1] - b.min[1])],
            LowerLeft => [Some(lo[0] - b.max[0]), Some(lo[1] - b.min[1])],
            Bottom | Right | LowerRight => return None,
        },
    })
}

/// Where a docked table goes: `place` moved so that its box `b` (drawn at
/// `place`) sits flush at the dock, along a side where `place` has it;
/// `place` as it is when the sheet draws no such outline.
pub fn docked_place(dock: TableDock, place: P2, b: &Bounds, outlines: &Outlines) -> P2 {
    match shift(dock, b, outlines) {
        Some([x, y]) => [place[0] + x.unwrap_or(0.0), place[1] + y.unwrap_or(0.0)],
        None => place,
    }
}

/// A dragged table's snap onto an outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockSnap {
    pub dock: TableDock,
    /// How much further the box moves to sit flush there.
    pub shift: P2,
}

/// The dock a table's box `b` (where its drag takes it) snaps to: of the
/// corners within `reach` (both its sides within it) the nearest, else of
/// the sides within `reach` the nearest; none when none is. A box that
/// would overlap the title block there, or that would lie beside a side
/// rather than along it, does not snap to it.
pub fn snap(b: &Bounds, outlines: &Outlines, reach: f64) -> Option<DockSnap> {
    let mut best: Option<(bool, f64, DockSnap)> = None;
    let spots = TableDock::FRAME
        .iter()
        .map(|at| (DockOutline::Frame, *at))
        .chain(
            TableDock::TITLE_BLOCK
                .iter()
                .map(|at| (DockOutline::TitleBlock, *at)),
        );
    for (outline, at) in spots {
        let dock = TableDock { outline, at };
        let Some([x, y]) = shift(dock, b, outlines) else {
            continue;
        };
        let far = x.unwrap_or(0.0).abs().max(y.unwrap_or(0.0).abs());
        if far > reach {
            continue;
        }
        let moved = [x.unwrap_or(0.0), y.unwrap_or(0.0)];
        let flush = Bounds {
            min: [b.min[0] + moved[0], b.min[1] + moved[1]],
            max: [b.max[0] + moved[0], b.max[1] + moved[1]],
        };
        if !fits(dock, &flush, outlines) {
            continue;
        }
        let corner = at.is_corner();
        let better = match &best {
            None => true,
            Some((was_corner, was_far, _)) => {
                (corner && !*was_corner) || (corner == *was_corner && far < *was_far)
            }
        };
        if better {
            best = Some((corner, far, DockSnap { dock, shift: moved }));
        }
    }
    best.map(|(_, _, snap)| snap)
}

/// Whether a box flush at a dock may stay there: clear of the title block
/// and of a revision table in the frame's corner, and along the side it is
/// on (overlapping the side's span).
fn fits(dock: TableDock, b: &Bounds, outlines: &Outlines) -> bool {
    let covered = [outlines.title, outlines.revisions]
        .into_iter()
        .flatten()
        .any(|(lo, hi)| {
            b.min[0] < hi[0] - TOUCH
                && b.max[0] > lo[0] + TOUCH
                && b.min[1] < hi[1] - TOUCH
                && b.max[1] > lo[1] + TOUCH
        });
    if covered {
        return false;
    }
    let Some((lo, hi)) = outlines.of_kind(dock.outline) else {
        return false;
    };
    let across_x = b.max[0] > lo[0] && b.min[0] < hi[0];
    let across_y = b.max[1] > lo[1] && b.min[1] < hi[1];
    match dock.at {
        DockSpot::Top | DockSpot::Bottom => across_x,
        DockSpot::Left | DockSpot::Right => across_y,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An A3 sheet's ISO frame (20 mm on the left, 10 elsewhere) and a
    /// 180 x 36 mm title block with 25 mm of revision room above it.
    fn iso() -> Outlines {
        Outlines {
            frame: Some(([20.0, 10.0], [410.0, 287.0])),
            title: Some(([230.0, 10.0], [410.0, 71.0])),
            revisions: None,
        }
    }

    fn boxed(min: P2, size: P2) -> Bounds {
        Bounds {
            min,
            max: [min[0] + size[0], min[1] + size[1]],
        }
    }

    fn dock(outline: DockOutline, at: DockSpot) -> TableDock {
        TableDock { outline, at }
    }

    #[test]
    fn a_box_near_the_frame_s_upper_right_corner_snaps_onto_it() {
        let b = boxed([308.0, 236.0], [100.0, 49.5]);
        let s = snap(&b, &iso(), REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::Frame, DockSpot::UpperRight));
        assert!((b.max[0] + s.shift[0] - 410.0).abs() < 1e-9);
        assert!((b.max[1] + s.shift[1] - 287.0).abs() < 1e-9);
    }

    #[test]
    fn a_box_near_one_side_snaps_onto_it_alone() {
        let b = boxed([150.0, 236.0], [100.0, 49.0]);
        let s = snap(&b, &iso(), REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::Frame, DockSpot::Top));
        assert_eq!(s.shift, [0.0, 2.0]);
    }

    #[test]
    fn a_box_above_the_title_block_lands_on_its_revision_room() {
        // Its bottom 2 mm above the room's top, right side off the frame.
        let b = boxed([260.0, 73.0], [100.0, 30.0]);
        let s = snap(&b, &iso(), REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::TitleBlock, DockSpot::Top));
        assert_eq!(s.shift, [0.0, -2.0]);
        // Near the frame's right side too: the corner they make.
        let b = boxed([308.5, 72.0], [100.0, 30.0]);
        let s = snap(&b, &iso(), REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::TitleBlock, DockSpot::UpperRight));
        assert!((b.max[0] + s.shift[0] - 410.0).abs() < 1e-9);
        assert!((b.min[1] + s.shift[1] - 71.0).abs() < 1e-9);
    }

    #[test]
    fn a_box_left_of_the_title_block_on_the_frame_s_bottom_takes_their_corner() {
        let b = boxed([128.0, 11.0], [100.0, 30.0]);
        let s = snap(&b, &iso(), REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::TitleBlock, DockSpot::LowerLeft));
        assert!((b.max[0] + s.shift[0] - 230.0).abs() < 1e-9);
        assert!((b.min[1] + s.shift[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn nothing_snaps_out_of_reach_or_over_the_title_block() {
        assert_eq!(
            snap(&boxed([150.0, 150.0], [100.0, 30.0]), &iso(), REACH),
            None
        );
        // The frame's lower right corner is the title block's: not there,
        // nor to the frame's right side or bottom over the block.
        let b = boxed([309.0, 11.0], [100.0, 30.0]);
        assert_eq!(snap(&b, &iso(), REACH), None);
    }

    #[test]
    fn an_outline_the_sheet_does_not_draw_is_no_target() {
        let blank = Outlines {
            frame: None,
            title: None,
            revisions: None,
        };
        assert_eq!(
            snap(&boxed([308.0, 236.0], [100.0, 49.5]), &blank, REACH),
            None
        );
        // A docked place stays as it is.
        let place = [300.0, 280.0];
        let b = boxed([300.0, 230.0], [100.0, 50.0]);
        let at = dock(DockOutline::Frame, DockSpot::UpperRight);
        assert_eq!(docked_place(at, place, &b, &blank), place);
        // Without a title block its lower right corner is the frame's.
        let framed = Outlines {
            title: None,
            ..iso()
        };
        let s = snap(&boxed([309.0, 11.0], [100.0, 30.0]), &framed, REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::Frame, DockSpot::LowerRight));
    }

    #[test]
    fn a_box_at_the_frame_s_top_sits_under_a_revision_table_there() {
        // mitcad#6259: a revision table 180 x 25 mm in the frame's upper
        // right corner, the title block 36 mm high.
        let corner = Outlines {
            title: Some(([230.0, 10.0], [410.0, 46.0])),
            revisions: Some(([230.0, 262.0], [410.0, 287.0])),
            ..iso()
        };
        // Docked before the table was there: moved down under it.
        let at = dock(DockOutline::Frame, DockSpot::UpperRight);
        let place = [310.0, 287.0];
        let b = boxed([310.0, 237.0], [100.0, 50.0]);
        assert_eq!(docked_place(at, place, &b, &corner), [310.0, 262.0]);
        // Dragged near the corner under it, it snaps there.
        let s = snap(&boxed([308.0, 210.0], [100.0, 50.0]), &corner, REACH).unwrap();
        assert_eq!(s.dock, at);
        assert_eq!(s.shift, [2.0, 2.0]);
        // Beside it the frame's top as before.
        let s = snap(&boxed([100.0, 236.0], [100.0, 49.0]), &corner, REACH).unwrap();
        assert_eq!(s.dock, dock(DockOutline::Frame, DockSpot::Top));
        assert_eq!(s.shift, [0.0, 2.0]);
        // Over it, along the frame's right side: no snap.
        assert_eq!(
            snap(&boxed([308.0, 240.0], [100.0, 40.0]), &corner, REACH),
            None
        );
    }

    #[test]
    fn a_docked_place_keeps_the_box_flush_as_it_grows() {
        let at = dock(DockOutline::Frame, DockSpot::UpperRight);
        // Placed by its upper left corner: wider, its left moves left.
        let place = [310.0, 287.0];
        let wider = boxed([310.0, 230.0], [120.0, 57.0]);
        assert_eq!(docked_place(at, place, &wider, &iso()), [290.0, 287.0]);
        // On the title block's top: taller, it stands on the room's top.
        let on = dock(DockOutline::TitleBlock, DockSpot::Top);
        let place = [250.0, 101.0];
        let taller = boxed([250.0, 51.0], [100.0, 50.0]);
        assert_eq!(docked_place(on, place, &taller, &iso()), [250.0, 121.0]);
    }

    #[test]
    fn the_title_block_takes_only_its_top_left_and_their_corners() {
        for (spot, taken) in [
            (DockSpot::UpperLeft, true),
            (DockSpot::UpperRight, true),
            (DockSpot::LowerLeft, true),
            (DockSpot::LowerRight, false),
            (DockSpot::Top, true),
            (DockSpot::Bottom, false),
            (DockSpot::Left, true),
            (DockSpot::Right, false),
        ] {
            let on_block = dock(DockOutline::TitleBlock, spot).check();
            assert_eq!(on_block.is_ok(), taken, "{spot:?}: {on_block:?}");
            // The frame takes every spot.
            assert!(dock(DockOutline::Frame, spot).check().is_ok(), "{spot:?}");
        }
    }
}
