// SPDX-License-Identifier: MIT
//! Entry Positions and the lead kinds (LK5a): a point the cut of the
//! closed outline nearest it starts by, refused where the leads do not fit
//! (never moved); Arc, Perpendicular and Straight leads, and a lead out of
//! its own. Without them the toolpath is the one MitCad made before.

use super::*;
use crate::geom::Vertex;
use crate::toolpath::Move;

const BOTTOM: f64 = -6.0;

/// A 60 x 30 rectangle cut outside with a 6 mm end mill, two depths.
fn op(side: Side) -> ContourOp {
    ContourOp {
        contours: vec![Contour::rectangle([0.0, 0.0], [60.0, 30.0])],
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: BOTTOM,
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

fn lead(kind: LeadKind, radius: f64, length: f64) -> Lead {
    Lead {
        radius,
        length,
        kind,
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// Where each rapid down to the retract height ends: one per outline and
/// pass (and per depth with leads), where the tool goes down.
fn downs(p: &Toolpath, retract: f64) -> Vec<[f64; 2]> {
    p.moves
        .iter()
        .filter_map(|m| match m {
            Move::Rapid { to } if (to[2] - retract).abs() < 1e-9 => Some([to[0], to[1]]),
            _ => None,
        })
        .collect()
}

/// The first and last points of the feed moves at the bottom: where the
/// tool starts and stops cutting there (with leads: the leads' far ends).
fn bottom_ends(p: &Toolpath) -> ([f64; 2], [f64; 2]) {
    let mut at = [0.0, 0.0, 100.0];
    let mut first = None;
    let mut last = [0.0, 0.0];
    for m in &p.moves {
        let to = m.to();
        let level = (at[2] - BOTTOM).abs() < 1e-9 && (to[2] - BOTTOM).abs() < 1e-9;
        if level && !matches!(m, Move::Rapid { .. }) {
            first.get_or_insert([at[0], at[1]]);
            last = [to[0], to[1]];
        }
        at = to;
    }
    (first.expect("a cut at the bottom"), last)
}

#[test]
fn the_cut_starts_where_the_entry_position_is_nearest() {
    let mut o = op(Side::Outside);
    o.entry_points = vec![[30.0, -10.0]];
    let p = contour(&o, &tool()).unwrap();
    // Every depth goes down at the place of the loop (3 mm out) nearest
    // the point, the middle of the long side, not where the tool is.
    let starts = downs(&p, 2.0);
    assert!(!starts.is_empty());
    assert!(starts.iter().all(|&s| near(s, [30.0, -3.0])), "{starts:?}");
    // With an arc lead the lead in ends there, coming from the waste side.
    o.lead = Some(lead(LeadKind::Arc, 2.0, 1.0));
    let p = contour(&o, &tool()).unwrap();
    let (start, _) = bottom_ends(&p);
    assert!(start[1] < -3.0 - 1e-6, "{start:?}");
    let ends: Vec<[f64; 2]> = p
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Arc { to, .. } if (to[2] - BOTTOM).abs() < 1e-9 => Some([to[0], to[1]]),
            _ => None,
        })
        .collect();
    assert!(near(ends[0], [30.0, -3.0]), "{ends:?}");
    // Without the point the cut starts elsewhere (where the tool comes
    // from), so the point is what moved it.
    o.entry_points.clear();
    o.lead = None;
    let p = contour(&o, &tool()).unwrap();
    assert!(!near(downs(&p, 2.0)[0], [30.0, -3.0]));
}

#[test]
fn a_lead_that_does_not_fit_at_the_entry_position_is_refused_with_the_place() {
    // Outside at a corner the arc lead fits (it runs in the air).
    let mut o = op(Side::Outside);
    o.lead = Some(lead(LeadKind::Arc, 2.0, 0.0));
    o.entry_points = vec![[65.0, 35.0]];
    assert!(contour(&o, &tool()).is_ok());
    // Inside, at a corner of the pocket, it would run into the wall:
    // refused there, not moved to the middle of a side.
    let mut o = op(Side::Inside);
    o.lead = Some(lead(LeadKind::Arc, 2.0, 0.0));
    let free = contour(&o, &tool()).unwrap();
    assert!(!free.moves.is_empty());
    o.entry_points = vec![[1.0, 1.0]];
    let e = contour(&o, &tool()).unwrap_err();
    assert_eq!(e.message, ENTRY_LEAD_INTO_PART);
    let at = e.at.expect("the place");
    assert!(at[0] < 10.0 && at[1] < 10.0 && at[2] == BOTTOM, "{at:?}");
    // A hole 12 across for a 10 mm tool: no room for the lead.
    let mut o = op(Side::Inside);
    o.contours = vec![Contour::circle([20.0, 15.0], 6.0)];
    o.lead = Some(lead(LeadKind::Arc, 2.0, 0.0));
    o.entry_points = vec![[20.0, 15.0]];
    let e = contour(&o, &Tool::flat_end_mill(1, 10.0)).unwrap_err();
    assert_eq!(e.message, ENTRY_LEAD_INTO_PART);
    assert!(e.at.is_some());
}

#[test]
fn two_points_on_one_outline_are_refused_and_one_by_an_open_outline_is_not_used() {
    let mut o = op(Side::Outside);
    o.entry_points = vec![[30.0, -10.0], [70.0, 15.0]];
    let e = contour(&o, &tool()).unwrap_err();
    assert_eq!(e.message, TWO_ENTRIES);
    assert_eq!(e.at, Some([70.0, 15.0, 0.0]));
    // Two outlines, one point each: both used.
    o.contours
        .push(Contour::rectangle([100.0, 0.0], [130.0, 30.0]));
    o.entry_points = vec![[30.0, -10.0], [115.0, 40.0]];
    let starts = downs(&contour(&o, &tool()).unwrap(), 2.0);
    assert!(starts.iter().any(|&s| near(s, [30.0, -3.0])), "{starts:?}");
    assert!(starts.iter().any(|&s| near(s, [115.0, 33.0])), "{starts:?}");
    // By an open outline: not used, the toolpath as without it, and said.
    let mut o = op(Side::Outside);
    o.contours = vec![Contour::open(vec![
        Vertex::new(0.0, 0.0, 0.0),
        Vertex::new(40.0, 0.0, 0.0),
    ])];
    let without = contour(&o, &tool()).unwrap();
    o.entry_points = vec![[20.0, -5.0]];
    assert_eq!(contour(&o, &tool()).unwrap(), without);
    let unused = unused_entry_positions(&o);
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].0, [20.0, -5.0]);
    assert!(unused[0].1.contains("open outline"), "{}", unused[0].1);
    // With the tool on the line, none is used.
    let mut o = op(Side::On);
    o.entry_points = vec![[30.0, -10.0]];
    assert_eq!(unused_entry_positions(&o).len(), 1);
    o.entry_points.clear();
    let without = contour(&o, &tool()).unwrap();
    o.entry_points = vec![[30.0, -10.0]];
    assert_eq!(contour(&o, &tool()).unwrap(), without);
    // Used points are not listed.
    assert!(unused_entry_positions(&op(Side::Outside)).is_empty());
}

#[test]
fn every_finishing_pass_starts_by_the_entry_position() {
    let mut o = op(Side::Outside);
    o.finishing = Some(FinishingPasses {
        passes: 3,
        stepover: 1.0,
    });
    o.finishing_overlap = 2.0;
    o.entry_points = vec![[30.0, -10.0]];
    let p = contour(&o, &tool()).unwrap();
    let starts = downs(&p, 2.0);
    // Each pass's own loop (5, 4 and 3 mm out), where it is nearest.
    for y in [-5.0, -4.0, -3.0] {
        assert!(
            starts.iter().any(|&s| near(s, [30.0, y])),
            "{y}: {starts:?}"
        );
    }
    // (The final pass also lifts where its overlap ends, 2 mm on, to go
    // back to its start between depths.)
    assert!(
        starts.iter().all(|&s| (s[0] - 30.0).abs() < 2.0 + 1e-6),
        "{starts:?}"
    );
}

#[test]
fn tabs_are_laid_out_from_the_start_at_the_entry_position() {
    // Four tabs on a loop of 180 + 6π: the first centered an eighth of the
    // way round, its rise half a span (tab 4 + tool 6) before it, along
    // the long side from the start at (30, -3).
    let mut o = op(Side::Outside);
    o.tabs = Some(Tabs {
        layout: TabLayout::Count { count: 4 },
        width: 4.0,
        height: 2.0,
        shape: TabShape::Flat,
    });
    o.entry_points = vec![[30.0, -10.0]];
    let p = contour(&o, &tool()).unwrap();
    let total = 180.0 + 6.0 * std::f64::consts::PI;
    let first = total / 8.0 - 5.0;
    let mut at = [0.0, 0.0, 100.0];
    let rise = p
        .moves
        .iter()
        .find_map(|m| {
            let to = m.to();
            let up = (at[2] - BOTTOM).abs() < 1e-9
                && (to[2] - (BOTTOM + 2.0)).abs() < 1e-9
                && matches!(m, Move::Line { .. });
            at = to;
            up.then_some(to)
        })
        .expect("a tab");
    assert!((rise[1] + 3.0).abs() < 1e-6, "{rise:?}");
    assert!(((rise[0] - 30.0).abs() - first).abs() < 1e-6, "{rise:?}");
}

#[test]
fn a_ramp_down_the_contour_starts_at_the_entry_position() {
    let mut o = op(Side::Outside);
    o.ramp = Some(ContourRamp {
        angle: 2.0,
        max_stepdown: None,
        feed: None,
    });
    o.entry_points = vec![[30.0, -10.0]];
    let starts = downs(&contour(&o, &tool()).unwrap(), 2.0);
    assert_eq!(starts.len(), 1);
    assert!(near(starts[0], [30.0, -3.0]), "{starts:?}");
}

#[test]
fn each_lead_kind_has_its_shape_and_the_lead_out_its_own() {
    // The start at (30, -3) on the long side; the waste below it.
    for conventional in [false, true] {
        let mut o = op(Side::Outside);
        o.entry_points = vec![[30.0, -10.0]];
        if conventional {
            o.direction = Direction::Conventional;
        }
        // Perpendicular: straight in from 5 below, straight out to it.
        o.lead = Some(lead(LeadKind::Perpendicular, 0.0, 5.0));
        let (start, end) = bottom_ends(&contour(&o, &tool()).unwrap());
        assert!(near(start, [30.0, -8.0]), "{conventional}: {start:?}");
        assert!(near(end, [30.0, -8.0]), "{conventional}: {end:?}");
        // Straight: in line with the side, from 5 back along it, and out
        // 5 on past the end (the start: a closed loop ends there).
        o.lead = Some(lead(LeadKind::Straight, 0.0, 5.0));
        let (start, end) = bottom_ends(&contour(&o, &tool()).unwrap());
        assert!((start[1] + 3.0).abs() < 1e-6 && (end[1] + 3.0).abs() < 1e-6);
        assert!(((start[0] - 30.0).abs() - 5.0).abs() < 1e-6, "{start:?}");
        assert!(((end[0] - 30.0).abs() - 5.0).abs() < 1e-6, "{end:?}");
        assert!(
            (start[0] - 30.0) * (end[0] - 30.0) < 0.0,
            "{start:?} {end:?}"
        );
        // An arc in, a perpendicular lead out of its own.
        o.lead = Some(lead(LeadKind::Arc, 2.0, 0.0));
        o.lead_out = Some(lead(LeadKind::Perpendicular, 0.0, 4.0));
        let (start, end) = bottom_ends(&contour(&o, &tool()).unwrap());
        assert!(near(end, [30.0, -7.0]), "{end:?}");
        assert!((start[1] + 5.0).abs() < 1e-6, "{start:?}");
        assert!(((start[0] - 30.0).abs() - 2.0).abs() < 1e-6, "{start:?}");
    }
    // Inside a pocket the waste is inside: the perpendicular lead comes
    // from the middle side.
    let mut o = op(Side::Inside);
    o.entry_points = vec![[30.0, 1.0]];
    o.lead = Some(lead(LeadKind::Perpendicular, 0.0, 5.0));
    let (start, _) = bottom_ends(&contour(&o, &tool()).unwrap());
    assert!(near(start, [30.0, 8.0]), "{start:?}");
}

#[test]
fn a_straight_lead_without_a_length_is_refused() {
    for kind in [LeadKind::Perpendicular, LeadKind::Straight] {
        let mut o = op(Side::Outside);
        o.lead = Some(lead(kind, 2.0, 0.0));
        let e = contour(&o, &tool()).unwrap_err();
        assert!(e.message.contains("linear distance"), "{}", e.message);
        let mut o = op(Side::Outside);
        o.lead = Some(lead(LeadKind::Arc, 2.0, 0.0));
        o.lead_out = Some(lead(kind, 2.0, 0.0));
        assert!(contour(&o, &tool()).is_err());
    }
}

#[test]
fn without_entry_positions_or_new_leads_the_toolpath_is_as_before() {
    // The lead out the same as the lead in, said or not: the same path.
    let mut o = op(Side::Outside);
    o.lead = Some(lead(LeadKind::Arc, 2.0, 1.0));
    let before = contour(&o, &tool()).unwrap();
    o.lead_out = o.lead;
    assert_eq!(contour(&o, &tool()).unwrap(), before);
    // Old operations read with the defaults, and write without the new
    // fields.
    let mut json = serde_json::to_value(op(Side::Outside)).unwrap();
    json["lead"] = serde_json::json!({"radius": 2.0, "length": 1.0});
    let read: ContourOp = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(read.lead, Some(lead(LeadKind::Arc, 2.0, 1.0)));
    assert!(read.entry_points.is_empty() && read.lead_out.is_none());
    assert_eq!(serde_json::to_value(&read).unwrap(), json);
}
