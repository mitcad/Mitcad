// SPDX-License-Identifier: MIT
//! Feed Height (LK4a): the rapid down before a plunge or an entry ends at
//! the feed height and the feed starts there; the lifts stay at the
//! retract height; none set, the toolpath is as before; a feed height
//! below the top or above the retract height is refused.

use super::entry::Entry;
use super::face::{FaceOp, face};
use super::pocket::{PocketOp, pocket};
use super::*;
use crate::geom::{Contour, Region};
use crate::toolpath::{Move, Toolpath};

fn heights(feed: Option<f64>) -> Heights {
    Heights {
        clearance: 15.0,
        retract: 10.0,
        feed,
    }
}

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 12000.0,
        feed: 1000.0,
        plunge_feed: 300.0,
        ramp_feed: None,
    }
}

fn pocket_op(feed: Option<f64>) -> PocketOp {
    PocketOp {
        region: Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![]),
        stepover: None,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 2.0,
        },
        heights: heights(feed),
        stock_to_leave: 0.0,
        cutting: cutting(),
        entry: Entry::Plunge,
        adaptive: None,
        finish: Default::default(),
    }
}

fn face_op(feed: Option<f64>) -> FaceOp {
    FaceOp {
        min: [0.0, 0.0],
        max: [60.0, 20.0],
        depths: Depths {
            top: 1.0,
            bottom: 0.0,
            step_down: 1.0,
        },
        heights: heights(feed),
        stepover: None,
        cutting: cutting(),
        direction: Direction::Climb,
        adaptive: None,
        along_y: false,
        one_way: false,
    }
}

/// The Z of each rapid followed by a feed move down (where the feed
/// starts), and the lowest rapid's Z.
fn feed_starts(p: &Toolpath) -> (Vec<f64>, f64) {
    let mut starts = Vec::new();
    let mut lowest = f64::INFINITY;
    for w in p.moves.windows(2) {
        if let Move::Rapid { to } = w[0] {
            lowest = lowest.min(to[2]);
            if let Move::Line { to: next, .. } = w[1]
                && next[2] < to[2] - 1e-9
            {
                starts.push(to[2]);
            }
        }
    }
    (starts, lowest)
}

/// The same toolpath with every rapid to `from` (Z) and the feed down
/// from there moved to `to`: what a Feed Height should change.
fn same_but_approach(a: &Toolpath, b: &Toolpath) -> bool {
    let strip = |p: &Toolpath| -> Vec<Move> {
        p.moves
            .iter()
            .filter(|m| !matches!(m, Move::Rapid { to } if (to[2] - 3.0).abs() < 1e-9 || (to[2] - 10.0).abs() < 1e-9))
            .cloned()
            .collect()
    };
    strip(a) == strip(b)
}

#[test]
fn a_pocket_rapids_down_to_the_feed_height_and_feeds_from_there() {
    let tool = Tool::flat_end_mill(1, 6.0);
    let before = pocket(&pocket_op(None), &tool).unwrap();
    let low = pocket(&pocket_op(Some(3.0)), &tool).unwrap();
    let (starts, _) = feed_starts(&before);
    assert!(
        !starts.is_empty() && starts.iter().all(|z| (z - 10.0).abs() < 1e-9),
        "{starts:?}"
    );
    let (starts, lowest) = feed_starts(&low);
    assert!(
        !starts.is_empty() && starts.iter().all(|z| (z - 3.0).abs() < 1e-9),
        "{starts:?}"
    );
    // Never a rapid below the feed height (above the top).
    assert!(lowest >= 3.0 - 1e-9, "{lowest}");
    // The cuts are the same.
    assert!(same_but_approach(&before, &low));
}

#[test]
fn facing_feeds_from_the_feed_height() {
    let tool = Tool::flat_end_mill(1, 10.0);
    let (starts, _) = feed_starts(&face(&face_op(Some(3.0)), &tool).unwrap());
    assert_eq!(starts, vec![3.0]);
}

#[test]
fn no_feed_height_keeps_the_toolpath() {
    // Feed Height at the retract height: the same moves as none.
    let tool = Tool::flat_end_mill(1, 6.0);
    assert_eq!(
        pocket(&pocket_op(None), &tool).unwrap(),
        pocket(&pocket_op(Some(10.0)), &tool).unwrap()
    );
    assert_eq!(
        face(&face_op(None), &tool).unwrap(),
        face(&face_op(Some(10.0)), &tool).unwrap()
    );
}

#[test]
fn a_feed_height_below_the_top_or_above_the_retract_height_is_refused() {
    assert!(heights(Some(3.0)).validate(0.0).is_ok());
    assert!(heights(Some(0.0)).validate(0.0).is_ok());
    let below = heights(Some(-1.0)).validate(0.0).unwrap_err();
    assert_eq!(below.message, "The feed height must not be below the top.");
    let above = heights(Some(11.0)).validate(0.0).unwrap_err();
    assert_eq!(
        above.message,
        "The feed height must not be above the retract height."
    );
    assert!(heights(Some(f64::NAN)).validate(0.0).is_err());
    assert_eq!(heights(Some(4.0)).approach(), 4.0);
    assert_eq!(heights(None).approach(), 10.0);
}
