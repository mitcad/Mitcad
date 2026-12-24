// SPDX-License-Identifier: MIT
//! The leads and the tangential extension of an open outline cut beside
//! it, checked against the part's bodies (mitcad#3079): the part's
//! sections at the cut's depths. An edge beside a step of the part where
//! the extension, or separately the lead arc, would run into the step is
//! refused with the place; the same edge with room cuts as before.

use super::*;
use crate::geom::Vertex;

/// The part's edge (0, 0) to (40, 0), the part on its left (y > 0).
fn edge() -> Contour {
    Contour::open(vec![Vertex::line(0.0, 0.0), Vertex::line(40.0, 0.0)])
}

fn op(extension: f64, lead: Option<Lead>) -> ContourOp {
    ContourOp {
        contours: vec![edge()],
        side: Side::Outside,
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
        lead,
        extension,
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

/// The part (0, 0) to (40, 30) and a step of it standing beyond the
/// edge's end from x = `step_at` on, as its sections just above the
/// depths -3 and -6 (and none above the top).
fn part(step_at: f64) -> Vec<PartLevel> {
    let outlines = vec![
        Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
        Contour::rectangle([step_at, -20.0], [step_at + 16.0, 30.0]),
    ];
    vec![
        PartLevel {
            z: 0.01,
            outlines: Vec::new(),
        },
        PartLevel {
            z: -2.99,
            outlines: outlines.clone(),
        },
        PartLevel { z: -5.99, outlines },
    ]
}

fn lead(radius: f64) -> Option<Lead> {
    Some(Lead {
        radius,
        length: 0.0,
        kind: LeadKind::Arc,
    })
}

#[test]
fn an_extension_into_a_step_of_the_part_is_refused_with_its_place() {
    let tool = Tool::flat_end_mill(1, 6.0);
    // The cut 3 mm below the edge reaches x = 43 at its end, 1 mm short of
    // the step at x = 44; the 5 mm extension runs on to x = 45.
    let o = op(5.0, None);
    let e = contour_with_part(&o, &tool, &part(44.0)).unwrap_err();
    assert_eq!(e.message, EXTENSION_INTO_PART);
    let at = e.at.expect("the place");
    assert!(at[0] > 41.0 && at[0] < 44.0, "{at:?}");
    assert!((at[1] + 3.0).abs() < 1e-6, "{at:?}");
    assert!(at[2] == -2.99 || at[2] == -5.99, "{at:?}");
    // Against the operation's outlines only it was not refused.
    assert!(contour(&o, &tool).is_ok());
}

#[test]
fn a_lead_into_a_step_of_the_part_is_refused_with_its_place() {
    let tool = Tool::flat_end_mill(1, 6.0);
    // No extension: the lead in of 5 mm comes from (45, -8) round to the
    // start of the cut at (40, -3), the tool reaching x = 48.
    let o = op(0.0, lead(5.0));
    let e = contour_with_part(&o, &tool, &part(44.0)).unwrap_err();
    assert_eq!(e.message, LEAD_INTO_PART);
    let at = e.at.expect("the place");
    assert!(at[0] > 41.0 && at[0] <= 45.0 + 1e-9, "{at:?}");
    assert!(at[1] < -3.0 + 1e-6 && at[1] >= -8.0 - 1e-9, "{at:?}");
    // Against the operation's outlines only it was not refused.
    assert!(contour(&o, &tool).is_ok());
}

#[test]
fn with_room_beside_the_step_the_cut_is_as_before() {
    let tool = Tool::flat_end_mill(1, 6.0);
    // The step from x = 49 on: the extension and the lead keep 1 mm from
    // it.
    for o in [op(5.0, None), op(0.0, lead(5.0)), op(5.0, lead(1.0))] {
        let with_part = contour_with_part(&o, &tool, &part(49.0)).unwrap();
        assert_eq!(with_part, contour(&o, &tool).unwrap());
    }
}

#[test]
fn an_outline_cut_inside_is_checked_against_its_outlines_only() {
    let tool = Tool::flat_end_mill(1, 6.0);
    // Inside runs on the part's side, through the bodies' material.
    let mut o = op(5.0, lead(1.0));
    o.side = Side::Inside;
    let with_part = contour_with_part(&o, &tool, &part(44.0)).unwrap();
    assert_eq!(with_part, contour(&o, &tool).unwrap());
}

#[test]
fn a_ramp_takes_its_lead_in_at_the_top_above_a_lower_step() {
    let tool = Tool::flat_end_mill(1, 6.0);
    // The step stands only below -4 (its sections at -5.99): the lead in
    // of a ramp down the contour runs at the top, the lead out at the
    // bottom at the cut's other end, clear of it.
    let mut o = op(0.0, lead(5.0));
    o.ramp = Some(ContourRamp {
        angle: 10.0,
        max_stepdown: None,
        feed: None,
    });
    let mut levels = part(44.0);
    levels[1].outlines.truncate(1);
    assert!(contour_with_part(&o, &tool, &levels).is_ok());
    // Without the ramp the lead in runs at -6 too: into the step.
    o.ramp = None;
    let e = contour_with_part(&o, &tool, &levels).unwrap_err();
    assert_eq!(e.message, LEAD_INTO_PART);
    assert_eq!(e.at.map(|at| at[2]), Some(-5.99));
}
