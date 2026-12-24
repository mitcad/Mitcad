// SPDX-License-Identifier: MIT
//! The finishing options on a contour: Multiple Finishing Passes
//! (Number of Finishing Passes, Stepover), Finish Feedrate, Repeat
//! Finishing Pass and Finishing Overlap. Left at their defaults the
//! toolpath is the one MitCad made before them.

use super::*;
use crate::toolpath::Move;

fn op(side: Side) -> ContourOp {
    ContourOp {
        contours: vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 3.0,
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
        tabs: None,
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

/// The cutting moves at `z` (lines and arcs that stay at it) with their
/// feed and the X extent of where they end.
fn cuts_at(p: &Toolpath, z: f64) -> Vec<(f64, [f64; 3])> {
    let mut at = [0.0, 0.0, 100.0];
    let mut out = Vec::new();
    for m in &p.moves {
        let to = m.to();
        let feed = match m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => Some(*feed),
            Move::Rapid { .. } => None,
        };
        if let Some(feed) = feed
            && (at[2] - z).abs() < 1e-9
            && (to[2] - z).abs() < 1e-9
        {
            out.push((feed, to));
        }
        at = to;
    }
    out
}

/// Whether `p` lies on the square of the tool centre `inset` mm inside
/// the rectangle `min`–`max` (a loop may start part way along a side,
/// where the tool came from, so a point is told by where it lies on the
/// outline, not by one coordinate).
fn on_inset(p: [f64; 3], min: [f64; 2], max: [f64; 2], inset: f64) -> bool {
    let (lo_x, hi_x, lo_y, hi_y) = (
        min[0] + inset,
        max[0] - inset,
        min[1] + inset,
        max[1] - inset,
    );
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let within = |a: f64, lo: f64, hi: f64| a > lo - 1e-6 && a < hi + 1e-6;
    ((near(p[0], lo_x) || near(p[0], hi_x)) && within(p[1], lo_y, hi_y))
        || ((near(p[1], lo_y) || near(p[1], hi_y)) && within(p[0], lo_x, hi_x))
}

/// How far `p` lies outside the rectangle `op` cuts (0..40 × 0..20): the
/// tool centre's offset from it, round its corners too.
fn off_rectangle(p: [f64; 3]) -> f64 {
    let dx = (-p[0]).max(p[0] - 40.0).max(0.0);
    let dy = (-p[1]).max(p[1] - 20.0).max(0.0);
    dx.hypot(dy)
}

fn cut_length_at(p: &Toolpath, z: f64) -> f64 {
    let mut at = [0.0, 0.0, 100.0];
    let mut total = 0.0;
    for m in &p.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. }) && (at[2] - z).abs() < 1e-9 && (to[2] - z).abs() < 1e-9
        {
            total += crate::toolpath::move_length(at, m);
        }
        at = to;
    }
    total
}

#[test]
fn the_defaults_and_one_finishing_pass_leave_the_toolpath_as_it_was() {
    let before = contour(&op(Side::Outside), &tool()).unwrap();
    let mut one = op(Side::Outside);
    one.finishing = Some(FinishingPasses {
        passes: 1,
        stepover: 2.0,
    });
    assert_eq!(contour(&one, &tool()).unwrap(), before);
    // Kept out of the saved operation while unused.
    let saved = serde_json::to_value(op(Side::Outside)).unwrap();
    for key in [
        "finishing",
        "finish_feed",
        "repeat_finishing",
        "finishing_overlap",
    ] {
        assert!(saved.get(key).is_none(), "{key}: {saved}");
    }
}

#[test]
fn finishing_passes_step_in_to_the_wall_outermost_first() {
    let mut o = op(Side::Outside);
    o.finishing = Some(FinishingPasses {
        passes: 3,
        stepover: 2.0,
    });
    o.finish_feed = Some(400.0);
    let p = contour(&o, &tool()).unwrap();
    // The passes 7, 5 and 3 mm out from the rectangle (radius 3 + 2 + 2),
    // in that order: each pass's left-most X at the bottom.
    let bottom = cuts_at(&p, -6.0);
    let mut lefts: Vec<f64> = Vec::new();
    let mut feeds: Vec<f64> = Vec::new();
    let mut current = f64::INFINITY;
    let mut last_feed = 0.0;
    for (feed, to) in &bottom {
        if *feed != last_feed && last_feed != 0.0 {
            lefts.push(current);
            feeds.push(last_feed);
            current = f64::INFINITY;
        }
        current = current.min(to[0]);
        last_feed = *feed;
    }
    lefts.push(current);
    feeds.push(last_feed);
    // Two passes at the cutting feed, then the wall at the finish feed.
    assert_eq!(feeds, vec![1000.0, 400.0], "{bottom:?}");
    let (min, _) = p.bounds().unwrap();
    assert!((min[0] + 7.0).abs() < 1e-6, "{min:?}");
    assert!((lefts[1] + 3.0).abs() < 1e-6, "{lefts:?}");
    // Every pass goes down through all depths before the next one: the
    // tool goes up to the clearance between passes.
    let ups = p
        .moves
        .iter()
        .filter(|m| matches!(m, Move::Rapid { to } if to[2] == 10.0))
        .count();
    assert!(ups >= 3, "{ups}");
}

#[test]
fn inside_the_passes_start_in_the_middle_and_one_without_room_is_left_out() {
    let mut o = op(Side::Inside);
    o.finishing = Some(FinishingPasses {
        passes: 3,
        stepover: 2.0,
    });
    let p = contour(&o, &tool()).unwrap();
    let (min, max) = p.bounds().unwrap();
    // The wall pass 3 mm inside.
    assert!((min[0] - 3.0).abs() < 1e-6 && (max[0] - 37.0).abs() < 1e-6);
    // A 10 mm hole: the 6 mm tool's centre has 2 mm; passes 4 and 6 mm
    // further in do not fit and are left out, the wall pass is cut.
    let mut small = op(Side::Inside);
    small.contours = vec![Contour::rectangle([0.0, 0.0], [10.0, 10.0])];
    small.finishing = o.finishing;
    let alone = contour(&small, &tool()).unwrap();
    let mut wall = op(Side::Inside);
    wall.contours = small.contours.clone();
    assert_eq!(alone, contour(&wall, &tool()).unwrap());
    // A 5 mm hole has no room for the 6 mm tool's final pass: refused as
    // without finishing passes.
    let mut tight = small.clone();
    tight.contours = vec![Contour::rectangle([0.0, 0.0], [5.0, 5.0])];
    assert!(
        contour(&tight, &tool())
            .unwrap_err()
            .to_string()
            .contains("does not fit")
    );
    // The big outline and the small hole together: the big one gets its
    // three passes, the small one only its wall pass. Each cut at the
    // bottom is told by the outline and the pass it lies on (mitcad#3109).
    let mut both = o.clone();
    both.contours
        .push(Contour::rectangle([50.0, 0.0], [60.0, 10.0]));
    let p = contour(&both, &tool()).unwrap();
    let bottom = cuts_at(&p, -6.0);
    let big = |to: [f64; 3], inset: f64| on_inset(to, [0.0, 0.0], [40.0, 20.0], inset);
    let small = |to: [f64; 3], inset: f64| on_inset(to, [50.0, 0.0], [60.0, 10.0], inset);
    // The big outline's passes 3 (the wall), 5 and 7 mm in.
    let mut big_passes = [0usize; 3];
    let mut on_small = 0;
    for (_, to) in &bottom {
        let on_big: Vec<usize> = (0..3).filter(|&k| big(*to, 3.0 + 2.0 * k as f64)).collect();
        match on_big[..] {
            [k] => big_passes[k] += 1,
            [] => {
                // Only the small hole's wall pass: no pass further in.
                assert!(small(*to, 3.0), "{to:?} {bottom:?}");
                on_small += 1;
            }
            _ => panic!("on two passes: {to:?} {bottom:?}"),
        }
    }
    assert!(
        big_passes.iter().all(|&n| n > 0),
        "{big_passes:?} {bottom:?}"
    );
    assert!(on_small > 0, "{bottom:?}");
}

#[test]
fn a_count_outside_1_to_100_is_refused_and_one_pass_on_the_line_is_as_before() {
    let mut o = op(Side::Outside);
    for passes in [0, 101] {
        o.finishing = Some(FinishingPasses {
            passes,
            stepover: 0.5,
        });
        assert!(
            contour(&o, &tool())
                .unwrap_err()
                .to_string()
                .contains("1 to 100"),
            "{passes}"
        );
    }
    let mut on = op(Side::On);
    let before = contour(&on, &tool()).unwrap();
    on.finishing = Some(FinishingPasses {
        passes: 1,
        stepover: 0.5,
    });
    assert_eq!(contour(&on, &tool()).unwrap(), before);
}

#[test]
fn the_repeat_goes_round_the_wall_twice_and_the_overlap_runs_on_past_the_start() {
    let plain = contour(&op(Side::Outside), &tool()).unwrap();
    let one_lap = cut_length_at(&plain, -6.0);
    let mut o = op(Side::Outside);
    o.repeat_finishing = true;
    let p = contour(&o, &tool()).unwrap();
    assert!(
        (cut_length_at(&p, -6.0) - 2.0 * one_lap).abs() < 1e-6,
        "{} {}",
        cut_length_at(&p, -6.0),
        one_lap
    );
    let mut o = op(Side::Outside);
    o.finishing_overlap = 5.0;
    let p = contour(&o, &tool()).unwrap();
    assert!((cut_length_at(&p, -6.0) - (one_lap + 5.0)).abs() < 1e-6);
    // It ends off its start: up to the retract height and back over the
    // start before the next depth, never across the corner at depth.
    let back = p
        .moves
        .iter()
        .filter(|m| matches!(m, Move::Rapid { to } if to[2] == 2.0))
        .count();
    assert!(back >= 1, "{:?}", p.moves);
    // After the cut at the first depth the tool goes straight up, over to
    // the start and down again: no cutting move leaves the overlap's end
    // at depth.
    let start = p
        .moves
        .iter()
        .find(|m| matches!(m, Move::Line { to, .. } if to[2] == -3.0))
        .map(Move::to)
        .unwrap();
    let mut at = [0.0, 0.0, 100.0];
    let mut seen_first_depth = false;
    for m in &p.moves {
        let to = m.to();
        if at[2] == -3.0 && to[2] == -3.0 {
            seen_first_depth = true;
        }
        if seen_first_depth && at[2] == -3.0 && to[2] != -3.0 {
            // The first move off the first depth: up in the air.
            assert!(matches!(m, Move::Rapid { .. }) && to[2] == 2.0, "{m:?}");
            break;
        }
        at = to;
    }
    // Over the start at the retract height: once at the first depth, once
    // more back from the overlap's end before the second.
    let over_start = p
        .moves
        .iter()
        .filter(|m| {
            matches!(m, Move::Rapid { to }
                if to[2] == 2.0 && (to[0] - start[0]).hypot(to[1] - start[1]) < 1e-9)
        })
        .count();
    assert_eq!(over_start, 2, "{:?}", p.moves);
    // The repeat and the overlap together: two laps and 5 mm.
    let mut both = op(Side::Outside);
    both.repeat_finishing = true;
    both.finishing_overlap = 5.0;
    let p = contour(&both, &tool()).unwrap();
    assert!((cut_length_at(&p, -6.0) - (2.0 * one_lap + 5.0)).abs() < 1e-6);
    // An open outline on the line ignores both: its cut back and forth is
    // as before.
    let line = || {
        let mut o = op(Side::On);
        o.contours = vec![Contour::open(vec![
            crate::geom::Vertex::line(0.0, 0.0),
            crate::geom::Vertex::line(40.0, 0.0),
        ])];
        o
    };
    let mut open = line();
    open.repeat_finishing = true;
    open.finishing_overlap = 5.0;
    assert_eq!(
        contour(&open, &tool()).unwrap(),
        contour(&line(), &tool()).unwrap()
    );
}

#[test]
fn the_overlap_stops_short_of_the_first_tab() {
    let mut o = op(Side::Outside);
    o.tabs = Some(Tabs {
        layout: TabLayout::Count { count: 4 },
        width: 4.0,
        height: 2.0,
        shape: TabShape::Flat,
    });
    o.finishing_overlap = 1000.0;
    let p = contour(&o, &tool()).unwrap();
    // Below the tabs' top the tool never cuts across a tab: every cut at
    // the bottom stays clear of the tab spans of the plain loop.
    let plain = Path::of(&contour_loops(&o, &tool()).unwrap()[0]);
    let spans = tab_spans(&plain, o.tabs.as_ref().unwrap(), 6.0).unwrap();
    let total = plain.length();
    let first = spans[0].0;
    // The cut at the bottom is the loop's length less the tabs, plus at
    // most the run up to the first tab.
    let tabbed: f64 = spans.iter().map(|(a, e)| e - a).sum();
    let bottom = cut_length_at(&p, -6.0);
    assert!(
        bottom <= total - tabbed + first + 1e-6,
        "{bottom} {total} {tabbed} {first}"
    );
}

#[test]
fn bad_values_and_combinations_are_refused_in_words() {
    let refused = |o: &ContourOp| contour(o, &tool()).unwrap_err().to_string();
    let mut o = op(Side::Outside);
    o.finish_feed = Some(0.0);
    assert!(refused(&o).contains("finish feedrate"));
    let mut o = op(Side::Outside);
    o.finishing_overlap = -1.0;
    assert!(refused(&o).contains("finishing overlap"));
    let mut o = op(Side::Outside);
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 0.0,
    });
    assert!(refused(&o).contains("stepover"));
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 1.0,
    });
    o.tabs = Some(Tabs {
        layout: TabLayout::Count { count: 2 },
        width: 4.0,
        height: 2.0,
        shape: TabShape::Flat,
    });
    assert!(refused(&o).contains("Holding tabs and multiple finishing passes"));
    let mut on = op(Side::On);
    on.finishing = o.finishing;
    assert!(refused(&on).contains("choose Outside or Inside"));
}

#[test]
fn an_open_outline_on_the_line_is_still_cut_back_and_forth() {
    let mut o = op(Side::On);
    o.contours = vec![Contour::open(vec![
        crate::geom::Vertex::line(0.0, 0.0),
        crate::geom::Vertex::line(40.0, 0.0),
    ])];
    let p = contour(&o, &tool()).unwrap();
    // Down, along, down, back: no rapid between its two depths.
    let first_cut = p
        .moves
        .iter()
        .position(|m| !matches!(m, Move::Rapid { .. }))
        .unwrap();
    let last_cut = p
        .moves
        .iter()
        .rposition(|m| !matches!(m, Move::Rapid { .. }))
        .unwrap();
    assert!(
        p.moves[first_cut..=last_cut]
            .iter()
            .all(|m| !matches!(m, Move::Rapid { .. })),
        "{:?}",
        p.moves
    );
}

/// The length of the level cuts at `z` at `feed`.
fn length_at_feed(p: &Toolpath, z: f64, feed: f64) -> f64 {
    let mut at = [0.0, 0.0, 100.0];
    let mut total = 0.0;
    for m in &p.moves {
        let to = m.to();
        let f = match m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => Some(*feed),
            Move::Rapid { .. } => None,
        };
        if f == Some(feed) && (at[2] - z).abs() < 1e-9 && (to[2] - z).abs() < 1e-9 {
            total += crate::toolpath::move_length(at, m);
        }
        at = to;
    }
    total
}

#[test]
fn each_outline_keeps_its_own_side_through_the_passes() {
    // A block cut outside with a 10 mm hole in it cut inside (mitcad#3018),
    // three passes 1 mm apart: the block's passes 5, 4 and 3 mm out, the
    // hole's 3 and 4 mm in (5 mm in has no room and is left out).
    let mut o = op(Side::Outside);
    o.contours
        .push(Contour::rectangle([15.0, 5.0], [25.0, 15.0]));
    o.sides = vec![Side::Outside, Side::Inside];
    o.finishing = Some(FinishingPasses {
        passes: 3,
        stepover: 1.0,
    });
    o.finish_feed = Some(400.0);
    let p = contour(&o, &tool()).unwrap();
    let (min, _) = p.bounds().unwrap();
    assert!((min[0] + 5.0).abs() < 1e-6, "{min:?}");
    let hole: Vec<([f64; 3], f64)> = cuts_at(&p, -6.0)
        .iter()
        .filter(|(_, to)| to[0] > 10.0 && to[0] < 30.0 && to[1] > 0.0 && to[1] < 20.0)
        .map(|(feed, to)| (*to, *feed))
        .collect();
    assert!(!hole.is_empty());
    let on_square = |p: [f64; 3], inset: f64| on_inset(p, [15.0, 5.0], [25.0, 15.0], inset);
    for (to, feed) in &hole {
        let wall = on_square(*to, 3.0);
        let next = on_square(*to, 4.0);
        assert!(wall != next, "{to:?} {hole:?}");
        // Only the wall pass at the finish feed.
        assert_eq!(*feed, if wall { 400.0 } else { 1000.0 }, "{to:?} {hole:?}");
    }
    // The pass 4 mm in is cut, the one 5 mm in (no room) is not.
    assert!(hole.iter().any(|(to, _)| on_square(*to, 4.0)), "{hole:?}");
}

#[test]
fn with_a_ramp_down_the_contour_each_pass_ramps_and_the_wall_ends_with_its_overlap() {
    let ramp = ContourRamp {
        angle: 10.0,
        max_stepdown: None,
        feed: None,
    };
    let mut plain = op(Side::Outside);
    plain.ramp = Some(ramp);
    let before = contour(&plain, &tool()).unwrap();
    let wall_lap = length_at_feed(&before, -6.0, 1000.0);
    let mut o = plain.clone();
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 1.0,
    });
    o.finish_feed = Some(400.0);
    o.finishing_overlap = 5.0;
    let p = contour(&o, &tool()).unwrap();
    // The outer pass's level lap at the cutting feed, the wall's at the
    // finish feed with the overlap.
    assert!(length_at_feed(&p, -6.0, 1000.0) > wall_lap + 1.0);
    assert!(
        (length_at_feed(&p, -6.0, 400.0) - (wall_lap + 5.0)).abs() < 1e-6,
        "{} {wall_lap}",
        length_at_feed(&p, -6.0, 400.0)
    );
    // Both passes ramp down: no move cuts straight down below the top.
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. }) && to[2] < -1e-9 {
            assert!(
                (to[0] - at[0]).hypot(to[1] - at[1]) > 1e-9 || (to[2] - at[2]).abs() < 1e-9,
                "a plunge: {m:?}"
            );
        }
        at = to;
    }
    // Without the options the ramped toolpath is as before.
    let mut cleared = o.clone();
    cleared.finishing = None;
    cleared.finish_feed = None;
    cleared.finishing_overlap = 0.0;
    assert_eq!(contour(&cleared, &tool()).unwrap(), before);
}

/// The laps going down along the outline (cutting moves that go down
/// while they move across): their feed and where they end.
fn laps_going_down(p: &Toolpath) -> Vec<(f64, [f64; 3])> {
    let mut at = [0.0, 0.0, 100.0];
    let mut out = Vec::new();
    for m in &p.moves {
        let to = m.to();
        if let Move::Line { feed, .. } | Move::Arc { feed, .. } = m
            && to[2] < at[2] - 1e-9
            && (to[0] - at[0]).hypot(to[1] - at[1]) > 1e-9
        {
            out.push((*feed, to));
        }
        at = to;
    }
    out
}

#[test]
fn ramping_down_the_wall_pass_goes_down_at_the_ramp_feed_and_finishes_at_the_bottom() {
    // Two passes 1 mm apart with a Finish Feedrate, ramped down the
    // contour without a ramp feed (mitcad#3109): the laps going down take
    // the depth at the cutting feed on both passes, the wall pass's too;
    // only its level lap at the bottom, which cuts the whole wall, runs at
    // the Finish Feedrate.
    let mut o = op(Side::Outside);
    o.ramp = Some(ContourRamp {
        angle: 10.0,
        max_stepdown: None,
        feed: None,
    });
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 1.0,
    });
    o.finish_feed = Some(400.0);
    let p = contour(&o, &tool()).unwrap();
    let laps = laps_going_down(&p);
    // Each lap ends on the outer pass (4 mm out) or the wall's (3 mm out).
    let mut on = [0usize; 2];
    for (feed, to) in &laps {
        let off = off_rectangle(*to);
        let pass = [3.0, 4.0]
            .iter()
            .position(|d| (off - d).abs() < 1e-6)
            .unwrap_or_else(|| panic!("off both passes: {to:?} {laps:?}"));
        on[pass] += 1;
        assert_eq!(*feed, 1000.0, "{to:?} {laps:?}");
    }
    assert!(on[0] > 0 && on[1] > 0, "{on:?} {laps:?}");
    // The wall's level lap at the bottom at the Finish Feedrate, all the
    // way round.
    let plain = {
        let mut plain = op(Side::Outside);
        plain.ramp = o.ramp;
        contour(&plain, &tool()).unwrap()
    };
    let wall_lap = length_at_feed(&plain, -6.0, 1000.0);
    assert!(
        (length_at_feed(&p, -6.0, 400.0) - wall_lap).abs() < 1e-6,
        "{} {wall_lap}",
        length_at_feed(&p, -6.0, 400.0)
    );
    // With a ramp feed every lap going down runs at it, the wall's level
    // lap still at the Finish Feedrate.
    o.ramp = Some(ContourRamp {
        feed: Some(250.0),
        ..o.ramp.unwrap()
    });
    let p = contour(&o, &tool()).unwrap();
    let laps = laps_going_down(&p);
    assert!(!laps.is_empty());
    assert!(laps.iter().all(|(feed, _)| *feed == 250.0), "{laps:?}");
    assert!((length_at_feed(&p, -6.0, 400.0) - wall_lap).abs() < 1e-6);
}

/// The depths the left side of the rectangle is cut at, in cutting order,
/// with how far out (X) each: (x, z) where the tool runs down its side.
fn left_side_order(p: &Toolpath) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        let to = m.to();
        if !matches!(m, Move::Rapid { .. })
            && (at[2] - to[2]).abs() < 1e-9
            && (at[0] - to[0]).abs() < 1e-9
            && to[0] < 0.0
            && out.last() != Some(&(to[0], to[2]))
        {
            out.push((to[0], to[2]));
        }
        at = to;
    }
    out
}

fn cut_depths(p: &Toolpath) -> Vec<f64> {
    let mut zs: Vec<f64> = left_side_order(p).iter().map(|c| c.1).collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
}

#[test]
fn finishing_stepdowns_cut_the_last_depths_finer_and_the_rest_evenly() {
    let mut o = op(Side::Outside);
    o.finishing_stepdowns = Some(FinishingStepdowns {
        count: 2,
        stepdown: 0.5,
    });
    let p = contour(&o, &tool()).unwrap();
    // 6 deep at a 3 mm step down: 5 mm in two even steps, then 0.5 twice.
    let zs = cut_depths(&p);
    let want = [-2.5, -5.0, -5.5, -6.0];
    assert_eq!(zs.len(), want.len(), "{zs:?}");
    for (z, w) in zs.iter().zip(want) {
        assert!((z - w).abs() < 1e-9, "{zs:?}");
    }
    // As deep as the cut: all of it at the finishing stepdown.
    o.finishing_stepdowns = Some(FinishingStepdowns {
        count: 4,
        stepdown: 1.5,
    });
    let zs = cut_depths(&contour(&o, &tool()).unwrap());
    assert_eq!(zs.len(), 4, "{zs:?}");
    // None, or none of them: as before.
    o.finishing_stepdowns = Some(FinishingStepdowns {
        count: 0,
        stepdown: 0.5,
    });
    assert_eq!(
        contour(&o, &tool()).unwrap(),
        contour(&op(Side::Outside), &tool()).unwrap()
    );
}

#[test]
fn finish_only_at_final_depth_cuts_the_wall_once_at_the_bottom() {
    let mut o = op(Side::Outside);
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 1.0,
    });
    o.finish_at_final_depth = true;
    let p = contour(&o, &tool()).unwrap();
    // The pass 1 mm out at both depths, then the wall (X -3) once, at the
    // bottom.
    let order = left_side_order(&p);
    assert_eq!(
        order,
        vec![(-4.0, -3.0), (-4.0, -6.0), (-3.0, -6.0)],
        "{order:?}"
    );
    // One pass only: nothing would cut the depths above.
    let mut o = op(Side::Outside);
    o.finish_at_final_depth = true;
    let e = contour(&o, &tool()).unwrap_err();
    assert!(e.to_string().contains("multiple finishing passes"), "{e}");
}

#[test]
fn order_by_depth_cuts_every_pass_at_a_depth_before_going_deeper() {
    let mut o = op(Side::Outside);
    o.finishing = Some(FinishingPasses {
        passes: 2,
        stepover: 1.0,
    });
    let by_step = left_side_order(&contour(&o, &tool()).unwrap());
    assert_eq!(
        by_step,
        vec![(-4.0, -3.0), (-4.0, -6.0), (-3.0, -3.0), (-3.0, -6.0)],
        "{by_step:?}"
    );
    o.order_by_depth = true;
    let by_depth = left_side_order(&contour(&o, &tool()).unwrap());
    assert_eq!(
        by_depth,
        vec![(-4.0, -3.0), (-3.0, -3.0), (-4.0, -6.0), (-3.0, -6.0)],
        "{by_depth:?}"
    );
    // With the final pass only at the bottom: it comes last, from the top.
    o.finish_at_final_depth = true;
    let p = contour(&o, &tool()).unwrap();
    assert_eq!(
        left_side_order(&p),
        vec![(-4.0, -3.0), (-4.0, -6.0), (-3.0, -6.0)]
    );
}

#[test]
fn bad_finishing_stepdowns_are_refused_in_words() {
    for (count, stepdown, words) in [
        (2, 0.0, "finishing stepdown must be more than zero"),
        (5, 1.5, "go deeper than the cut"),
        (101, 0.01, "0 to 100 finishing stepdowns"),
    ] {
        let mut o = op(Side::Outside);
        o.finishing_stepdowns = Some(FinishingStepdowns { count, stepdown });
        let e = contour(&o, &tool()).unwrap_err();
        assert!(e.to_string().contains(words), "{e}");
    }
}

#[test]
fn the_depth_settings_are_refused_with_the_ramp_down_the_contour() {
    for set in 0..3 {
        let mut o = op(Side::Outside);
        o.ramp = Some(ContourRamp {
            angle: 2.0,
            max_stepdown: None,
            feed: None,
        });
        o.finishing = Some(FinishingPasses {
            passes: 2,
            stepover: 1.0,
        });
        match set {
            0 => {
                o.finishing_stepdowns = Some(FinishingStepdowns {
                    count: 1,
                    stepdown: 0.5,
                })
            }
            1 => o.finish_at_final_depth = true,
            _ => o.order_by_depth = true,
        }
        let e = contour(&o, &tool()).unwrap_err();
        assert!(e.to_string().contains("passes at set depths"), "{e}");
    }
}
