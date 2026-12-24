// SPDX-License-Identifier: MIT
//! Holding tabs placed by points and triangular tabs (mitcad#6197, GitHub
//! mitcad/Mitcad#1870): one tab for each point, centered at the place of
//! every pass's loop nearest it, refused with the place where it cannot
//! stand; triangular tabs climbed along the outline, never straight up.

use super::*;
use crate::geom::Vertex;
use crate::stock::{Cutter, Grid, HeightMap};
use crate::toolpath::Move;

/// The tabs' height above the bottom and their top.
const HEIGHT: f64 = 2.5;
const TOP: f64 = -3.5;

/// A 60 x 30 rectangle cut outside with a 6 mm end mill at -2, -4 and -6,
/// with tabs 4 wide and 2.5 high (their top at -3.5) at `points`.
fn op(points: &[[f64; 2]], shape: TabShape) -> ContourOp {
    ContourOp {
        contours: vec![Contour::rectangle([0.0, 0.0], [60.0, 30.0])],
        side: Side::Outside,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 2.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        tabs: Some(Tabs {
            layout: TabLayout::Positions {
                points: points.to_vec(),
            },
            width: 4.0,
            height: HEIGHT,
            shape,
        }),
        ramp: None,
        lead: None,
        extension: 0.0,
        sides: Vec::new(),
        finishing: None,
        finish_feed: None,
        repeat_finishing: false,
        finishing_overlap: 0.0,
        finishing_stepdowns: None,
        finish_at_final_depth: false,
        order_by_depth: false,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

fn tool() -> Tool {
    Tool::flat_end_mill(1, 6.0)
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3
}

/// Every feed move as (from, to).
fn cuts(p: &Toolpath) -> Vec<([f64; 3], [f64; 3])> {
    let mut at = [0.0, 0.0, 100.0];
    let mut out = Vec::new();
    for m in &p.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. }) {
            out.push((at, to));
        }
        at = to;
    }
    out
}

fn is_vertical(from: [f64; 3], to: [f64; 3]) -> bool {
    (from[0] - to[0]).hypot(from[1] - to[1]) < 1e-9
}

/// Where the tool goes straight up from the pass at `z` to the tabs' top
/// and straight down to it again: each flat tab's two ends.
fn flat_tabs(p: &Toolpath, z: f64) -> Vec<([f64; 2], [f64; 2])> {
    let is = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let mut out = Vec::new();
    let mut up = None;
    for (from, to) in cuts(p) {
        if !is_vertical(from, to) {
            continue;
        }
        if is(from[2], z) && is(to[2], TOP) {
            up = Some([from[0], from[1]]);
        } else if is(from[2], TOP) && is(to[2], z) {
            out.push((up.take().expect("a rise before it"), [to[0], to[1]]));
        }
    }
    assert!(up.is_none(), "a tab the tool does not come down from");
    out
}

/// The middles of the flat tabs on straight sides at the pass `z`.
fn middles(p: &Toolpath, z: f64) -> Vec<[f64; 2]> {
    flat_tabs(p, z)
        .iter()
        .map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        .collect()
}

fn refusal(o: &ContourOp) -> (String, [f64; 3]) {
    let e = contour(o, &tool()).unwrap_err();
    let at = e.at.expect("the place");
    (e.message, at)
}

#[test]
fn two_points_give_two_tabs_there_on_every_pass_below_their_top() {
    // On the front side and on the right one, off their middles.
    let o = op(&[[22.0, 0.0], [60.0, 11.0]], TabShape::Flat);
    let p = contour(&o, &tool()).unwrap();
    assert!(flat_tabs(&p, -2.0).is_empty());
    for z in [-4.0, -6.0] {
        let tabs = flat_tabs(&p, z);
        assert_eq!(tabs.len(), 2, "{z}: {tabs:?}");
        for (a, b) in &tabs {
            // The tab's width plus the tool's diameter.
            let long = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!((long - 10.0).abs() < 1e-6, "{z}: {long}");
        }
        let mids = middles(&p, z);
        for wanted in [[22.0, -3.0], [63.0, 11.0]] {
            assert!(
                mids.iter().any(|&m| near(m, wanted)),
                "{z}: {wanted:?} {mids:?}"
            );
        }
    }
    // A pick beside the outline belongs to its nearest place.
    let off = op(&[[22.0, 1.5], [55.0, 11.0]], TabShape::Flat);
    assert_eq!(contour(&off, &tool()).unwrap(), p);
}

#[test]
fn a_tab_at_a_corner_is_centered_round_it() {
    let o = op(&[[60.0, 30.0]], TabShape::Flat);
    let p = contour(&o, &tool()).unwrap();
    let tabs = flat_tabs(&p, -6.0);
    assert_eq!(tabs.len(), 1);
    // The ends lie the same on both sides of the corner's diagonal.
    let (a, b) = tabs[0];
    assert!(
        near([a[0] - 60.0, a[1] - 30.0], [b[1] - 30.0, b[0] - 60.0]),
        "{a:?} {b:?}"
    );
}

#[test]
fn the_cut_starts_off_a_tab_unless_an_entry_position_says_where() {
    // Without tabs the cut goes down nearest the tool, round the corner at
    // the origin; a tab there is kept whole and the cut starts beside it.
    let o = op(&[[0.0, 0.0]], TabShape::Flat);
    let p = contour(&o, &tool()).unwrap();
    for z in [-4.0, -6.0] {
        assert_eq!(flat_tabs(&p, z).len(), 1, "{z}");
    }
    // Nothing at the bottom comes over the tab: its middle on the loop.
    let h = -3.0 * std::f64::consts::FRAC_1_SQRT_2;
    for (from, to) in cuts(&p) {
        if from[2] < TOP - 1e-9 && to[2] < TOP - 1e-9 {
            for q in [from, to] {
                assert!((q[0] - h).hypot(q[1] - h) > 4.0, "{q:?}");
            }
        }
    }
    // At an entry position the start stays: a tab over it is refused.
    let mut o = op(&[[30.0, 0.0]], TabShape::Flat);
    o.entry_points = vec![[32.0, -5.0]];
    let (message, at) = refusal(&o);
    assert_eq!(message, TAB_AT_ENTRY);
    assert!(near([at[0], at[1]], [30.0, -3.0]), "{at:?}");
    // Clear of it both stand.
    o.entry_points = vec![[10.0, -5.0]];
    let p = contour(&o, &tool()).unwrap();
    assert!(near(middles(&p, -6.0)[0], [30.0, -3.0]));
}

#[test]
fn tabs_that_overlap_or_do_not_fit_are_refused_with_the_place() {
    // Nine apart on the loop, each span ten.
    let (message, at) = refusal(&op(&[[20.0, 0.0], [29.0, 0.0]], TabShape::Flat));
    assert_eq!(message, TABS_OVERLAP);
    assert!(near([at[0], at[1]], [29.0, -3.0]), "{at:?}");
    // Side by side they stand.
    assert!(contour(&op(&[[20.0, 0.0], [30.0, 0.0]], TabShape::Flat), &tool()).is_ok());
    // Past an open outline's end.
    let mut o = op(&[[2.0, 0.0]], TabShape::Flat);
    o.side = Side::On;
    o.contours = vec![Contour::open(vec![
        Vertex::line(0.0, 0.0),
        Vertex::line(40.0, 0.0),
    ])];
    let (message, at) = refusal(&o);
    assert_eq!(message, TAB_DOES_NOT_FIT);
    assert!(near([at[0], at[1]], [2.0, 0.0]), "{at:?}");
    // Longer than a small outline.
    let mut o = op(&[[1.0, 0.0]], TabShape::Flat);
    o.side = Side::On;
    o.contours = vec![Contour::circle([0.0, 0.0], 1.0)];
    assert_eq!(refusal(&o).0, TAB_DOES_NOT_FIT);
    // None placed, and one that is no point.
    let e = contour(&op(&[], TabShape::Flat), &tool()).unwrap_err();
    assert_eq!(e.message, "Place at least one tab.");
    assert!(contour(&op(&[[f64::NAN, 0.0]], TabShape::Flat), &tool()).is_err());
}

#[test]
fn an_outline_without_a_point_has_no_tabs() {
    let mut o = op(&[[130.0, 0.0]], TabShape::Flat);
    o.contours
        .push(Contour::rectangle([100.0, 0.0], [160.0, 30.0]));
    let p = contour(&o, &tool()).unwrap();
    let mids = middles(&p, -6.0);
    assert_eq!(mids.len(), 1, "{mids:?}");
    assert!(near(mids[0], [130.0, -3.0]), "{mids:?}");
    // Two close together share one loop: the tabs of both stand on it.
    let mut o = op(&[[20.0, 0.0], [84.0, 0.0]], TabShape::Flat);
    o.contours
        .push(Contour::rectangle([64.0, 0.0], [124.0, 30.0]));
    assert_eq!(contour_loops(&o, &tool()).unwrap().len(), 1);
    let mids = middles(&contour(&o, &tool()).unwrap(), -6.0);
    assert_eq!(mids.len(), 2, "{mids:?}");
    for wanted in [[20.0, -3.0], [84.0, -3.0]] {
        assert!(mids.iter().any(|&m| near(m, wanted)), "{mids:?}");
    }
}

#[test]
fn a_tab_on_an_open_line_stays_there_both_ways() {
    let mut o = op(&[[10.0, 0.0]], TabShape::Flat);
    o.side = Side::On;
    o.contours = vec![Contour::open(vec![
        Vertex::line(0.0, 0.0),
        Vertex::line(40.0, 0.0),
    ])];
    let p = contour(&o, &tool()).unwrap();
    // Cut back at -4 and forth at -6 (or the other way round).
    for z in [-4.0, -6.0] {
        let mids = middles(&p, z);
        assert_eq!(mids.len(), 1, "{z}: {mids:?}");
        assert!(near(mids[0], [10.0, 0.0]), "{z}: {mids:?}");
    }
}

#[test]
fn leads_keep_clear_of_placed_tabs() {
    let lead = Lead {
        radius: 2.0,
        length: 1.0,
        kind: LeadKind::Arc,
    };
    // A tab at the middle of every side, where the leads go otherwise, and
    // one at the corner the tool comes to.
    let mut o = op(
        &[
            [30.0, 0.0],
            [60.0, 15.0],
            [30.0, 30.0],
            [0.0, 15.0],
            [0.0, 0.0],
        ],
        TabShape::Flat,
    );
    o.lead = Some(lead);
    let p = contour(&o, &tool()).unwrap();
    assert_eq!(flat_tabs(&p, -6.0).len(), 5);
    // Below the tabs' top the tool leaves the bridges whole, out to the
    // stock (6 wide across the cut, 4 along it): the front side's.
    for (from, to) in cuts(&p) {
        if from[2] > TOP - 1e-9 || to[2] > TOP - 1e-9 {
            continue;
        }
        for q in [from, to] {
            let dx = ((q[0] - 30.0).abs() - 2.0).max(0.0);
            let dy = ((q[1] + 3.0).abs() - 3.0).max(0.0);
            assert!(dx.hypot(dy) >= 3.0 - 1e-2, "{q:?}");
        }
    }
    // At an entry position right beside a tab the lead would cut it.
    let mut o = op(&[[30.0, 0.0]], TabShape::Flat);
    o.lead = Some(lead);
    o.entry_points = vec![[36.0, -5.0]];
    let beside = contour(&o, &tool());
    o.entry_points = vec![[24.0, -5.0]];
    let other = contour(&o, &tool());
    for refused in [beside, other] {
        assert_eq!(refused.unwrap_err().message, ENTRY_LEAD_INTO_TAB);
    }
    o.entry_points = vec![[10.0, -5.0]];
    assert!(contour(&o, &tool()).is_ok());
}

/// The triangular tabs' peaks at the tabs' top: each with where the climb
/// to it starts and the way down from it ends, on straight sides.
fn peaks(p: &Toolpath, z: f64) -> Vec<[[f64; 3]; 3]> {
    let cuts = cuts(p);
    cuts.windows(2)
        .filter(|w| {
            (w[0].1[2] - TOP).abs() < 1e-9
                && (w[0].0[2] - z).abs() < 1e-9
                && (w[1].1[2] - z).abs() < 1e-9
        })
        .map(|w| [w[0].0, w[0].1, w[1].1])
        .collect()
}

/// The feed moves straight up: none over triangular tabs.
fn straight_up(p: &Toolpath) -> usize {
    cuts(p)
        .iter()
        .filter(|(from, to)| is_vertical(*from, *to) && to[2] > from[2] + 1e-9)
        .count()
}

/// The feed moves straight down: a plunge entry's one for each depth.
fn straight_down(p: &Toolpath) -> usize {
    cuts(p)
        .iter()
        .filter(|(from, to)| is_vertical(*from, *to) && to[2] < from[2] - 1e-9)
        .count()
}

#[test]
fn a_triangular_tab_is_climbed_along_the_outline_and_down_again() {
    let o = op(&[[22.0, 0.0], [60.0, 11.0]], TabShape::Triangular);
    let p = contour(&o, &tool()).unwrap();
    assert_eq!((straight_up(&p), straight_down(&p)), (0, 3));
    // At the bottom over the whole span (4 + 6), at -4 over the fifth of it
    // above that depth; at -2 not at all.
    assert!(peaks(&p, -2.0).is_empty());
    for (z, reach) in [(-6.0, 5.0), (-4.0, 1.0)] {
        let found = peaks(&p, z);
        assert_eq!(found.len(), 2, "{z}: {found:?}");
        for wanted in [[22.0, -3.0], [63.0, 11.0]] {
            let [from, top, to] = *found
                .iter()
                .find(|t| near([t[1][0], t[1][1]], wanted))
                .unwrap_or_else(|| panic!("{z}: {wanted:?} {found:?}"));
            for end in [from, to] {
                let away = (end[0] - top[0]).hypot(end[1] - top[1]);
                assert!((away - reach).abs() < 1e-6, "{z}: {away}");
            }
        }
    }
    // At the cutting feed, down too.
    for m in &p.moves {
        if let Move::Line { to, feed } = m
            && (to[2] - TOP).abs() < 1e-9
        {
            assert!((feed - 1000.0).abs() < 1e-9);
        }
    }
}

/// What the simulation leaves of a block of 9 mm (the cut's depth and 3
/// more below it) after the toolpath.
fn left(p: &Toolpath) -> HeightMap {
    let grid = Grid::covering([-10.0, -10.0], [70.0, 40.0], 0.25);
    let mut stock = HeightMap::flat(grid, -9.0, 0.0);
    let cutter = Cutter::of(&tool());
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        // The first rapid comes over the work at the clearance height.
        stock.cut_move(&cutter, at, m);
        at = m.to();
    }
    stock
}

#[test]
fn the_simulation_leaves_two_bridges_of_the_shape_asked() {
    let points = [[22.0, 0.0], [60.0, 11.0]];
    let flat = left(&contour(&op(&points, TabShape::Flat), &tool()).unwrap());
    let sharp = left(&contour(&op(&points, TabShape::Triangular), &tool()).unwrap());
    // Along the cut's middle, `s` from the front side's tab and from the
    // right side's.
    let over = |map: &HeightMap, s: f64| {
        let front = map.height_at(22.0 + s, -3.0).unwrap();
        let right = map.height_at(63.0, 11.0 + s).unwrap();
        assert!((front - right).abs() < 1e-6, "{s}: {front} {right}");
        front
    };
    for s in [-8.0, -4.0, -1.0, 0.0, 1.0, 4.0, 8.0_f64] {
        // Flat: the whole height over the tab's width of 4.
        let wanted = if s.abs() < 2.0 { TOP } else { -6.0 };
        assert!((over(&flat, s) - wanted).abs() < 1e-6, "flat {s}");
        // Triangular: the climb is 2.5 in 5, and the mill's edge, 3 beside
        // its middle, cuts that much lower: 1 high in the middle, down to
        // nothing at the same width of 4.
        let wanted = (-5.0 - 0.5 * s.abs()).max(-6.0);
        assert!((over(&sharp, s) - wanted).abs() < 1e-6, "triangular {s}");
    }
    // No third bridge: the other two sides are cut through all along.
    for map in [&flat, &sharp] {
        let through = |x: f64, y: f64| (map.height_at(x, y).unwrap() + 6.0).abs() < 1e-6;
        for x in 0..=60 {
            assert!(through(f64::from(x), 33.0), "back, {x}");
        }
        for y in 0..=30 {
            assert!(through(-3.0, f64::from(y)), "left, {y}");
        }
    }
}

#[test]
fn triangular_tabs_take_the_even_layouts_and_round_outlines() {
    for (layout, count) in [
        (TabLayout::Count { count: 4 }, 4),
        // The loop is 180 + 6 pi long.
        (TabLayout::Spacing { spacing: 66.0 }, 3),
    ] {
        let mut o = op(&[], TabShape::Flat);
        o.tabs.as_mut().unwrap().layout = layout;
        let flat = contour(&o, &tool()).unwrap();
        assert_eq!(flat_tabs(&flat, -6.0).len(), count);
        o.tabs.as_mut().unwrap().shape = TabShape::Triangular;
        let p = contour(&o, &tool()).unwrap();
        assert_eq!((straight_up(&p), straight_down(&p)), (0, 3));
        let tops = cuts(&p)
            .iter()
            .filter(|(from, to)| (to[2] - TOP).abs() < 1e-9 && from[2] < TOP - 1e-9)
            .count();
        // On each of the two passes below their top.
        assert_eq!(tops, 2 * count);
    }
    // Round a circle the climbs are arcs with Z.
    let mut o = op(&[[20.0, 0.0]], TabShape::Triangular);
    o.contours = vec![Contour::circle([0.0, 0.0], 20.0)];
    let p = contour(&o, &tool()).unwrap();
    assert_eq!(straight_up(&p), 0);
    let mut at = [0.0, 0.0, 100.0];
    let mut climbs = 0;
    for m in &p.moves {
        let to = m.to();
        if matches!(m, Move::Arc { .. }) && to[2] > at[2] + 1e-9 {
            climbs += 1;
            assert!(near([to[0], to[1]], [23.0, 0.0]) || to[2] < TOP, "{to:?}");
        }
        at = to;
    }
    assert!(climbs >= 2, "{climbs}");
}

#[test]
fn a_ramp_and_the_overlap_stop_short_of_a_placed_tab() {
    for shape in [TabShape::Flat, TabShape::Triangular] {
        let mut o = op(&[[30.0, 0.0]], shape);
        o.entry = Entry::Ramp { angle: 5.0 };
        o.finishing_overlap = 1000.0;
        o.entry_points = vec![[10.0, -5.0]];
        let p = contour(&o, &tool()).unwrap();
        // Below the tab's sides nothing is cut within its span: at the
        // bottom the tool keeps 5 from the tab's middle.
        for (from, to) in cuts(&p) {
            if (from[2] + 6.0).abs() < 1e-9 && (to[2] + 6.0).abs() < 1e-9 {
                for q in [from, to] {
                    let away = (q[0] - 30.0).hypot(q[1] + 3.0);
                    assert!(away >= 5.0 - 1e-6, "{shape:?}: {q:?}");
                }
            }
        }
    }
}

#[test]
fn tabs_of_before_read_and_write_as_they_were() {
    let old =
        serde_json::json!({"layout": {"by": "count", "count": 4}, "width": 4.0, "height": 2.0});
    let read: Tabs = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(read.shape, TabShape::Flat);
    assert_eq!(serde_json::to_value(&read).unwrap(), old);
    let new = serde_json::json!({"layout": {"by": "positions", "points": [[1.0, 2.0]]},
        "width": 4.0, "height": 2.0, "shape": "triangular"});
    let read: Tabs = serde_json::from_value(new.clone()).unwrap();
    assert_eq!(read.shape, TabShape::Triangular);
    assert_eq!(serde_json::to_value(&read).unwrap(), new);
}
