// SPDX-License-Identifier: MIT
//! A straight sheet cut's sweep (mitcad#4697, GitHub #1628), with no
//! kernel: a channel whose walls stand at x in [-35, -33] and [8, 10] and
//! whose box is x in [-35, 10], cut from a sketch on the plane x = 0 (off
//! the channel's middle) along +x, or along -x when flipped.

use super::straight_range;
use crate::features::sheet_cut::SheetCutExtent;
use crate::kernel::BoundingBox;

const CHANNEL: BoundingBox = BoundingBox {
    min: [-35.0, 0.0, -2.0],
    max: [10.0, 20.0, 18.0],
};
const PLUS_X: [f64; 3] = [1.0, 0.0, 0.0];
const MINUS_X: [f64; 3] = [-1.0, 0.0, 0.0];

fn range(extent: SheetCutExtent<f64>, origin: [f64; 3], direction: [f64; 3]) -> (f64, f64) {
    straight_range(Some(&extent), Some(&CHANNEL), origin, direction)
        .expect("a range")
        .expect("material ahead")
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

#[test]
fn all_reaches_one_side_and_flip_chooses_which() {
    // Along +x: the wall at x = 8..10 only (10 x 1.25 + 1).
    let ahead = range(SheetCutExtent::ThroughAll, [0.0; 3], PLUS_X);
    assert!(close(ahead, (0.0, 13.5)), "{ahead:?}");
    // Flipped: the wall at x = -35..-33 only.
    let behind = range(SheetCutExtent::ThroughAll, [0.0; 3], MINUS_X);
    assert!(close(behind, (0.0, 44.75)), "{behind:?}");
    // A sheet wholly behind the sketch: nothing ahead to cut.
    let beyond = straight_range(
        Some(&SheetCutExtent::ThroughAll),
        Some(&CHANNEL),
        [20.0, 0.0, 0.0],
        PLUS_X,
    );
    assert_eq!(beyond, Ok(None));
}

#[test]
fn symmetric_reaches_both_walls_from_off_the_middle() {
    // Both walls, by the rule All takes on each side.
    let both = range(SheetCutExtent::Symmetric, [0.0; 3], PLUS_X);
    assert!(close(both, (-44.75, 13.5)), "{both:?}");
    // The other way round it is the same sweep, measured the other way.
    let turned = range(SheetCutExtent::Symmetric, [0.0; 3], MINUS_X);
    assert!(close(turned, (-13.5, 44.75)), "{turned:?}");
    // From the channel's middle: as far each way.
    let middle = range(SheetCutExtent::Symmetric, [-12.5, 0.0, 0.0], PLUS_X);
    assert!(close(middle, (-29.125, 29.125)), "{middle:?}");
    // From outside the channel the sweep still covers the whole sheet
    // (x from -35 to 10 lies 55 to 10 behind the plane x = 20), its end
    // 1 mm ahead of the plane.
    let outside = range(SheetCutExtent::Symmetric, [20.0, 0.0, 0.0], PLUS_X);
    assert!(close(outside, (-69.75, 1.0)), "{outside:?}");
}

#[test]
fn a_distance_starts_at_the_sketch() {
    let one = range(SheetCutExtent::Distance { distance: 6.0 }, [0.0; 3], PLUS_X);
    assert!(close(one, (0.0, 6.0)), "{one:?}");
    // No box needed for a distance.
    assert_eq!(
        straight_range(
            Some(&SheetCutExtent::Distance { distance: 6.0 }),
            None,
            [0.0; 3],
            PLUS_X
        ),
        Ok(Some((0.0, 6.0)))
    );
    assert!(
        straight_range(
            Some(&SheetCutExtent::Distance { distance: 0.0 }),
            None,
            [0.0; 3],
            PLUS_X
        )
        .is_err()
    );
    assert!(straight_range(None, Some(&CHANNEL), [0.0; 3], PLUS_X).is_err());
}

#[test]
fn symmetric_is_saved_by_its_kind() {
    let saved = serde_json::to_value(SheetCutExtent::<f64>::Symmetric).expect("saved");
    assert_eq!(saved, serde_json::json!({"type": "symmetric"}));
    let read: SheetCutExtent<f64> = serde_json::from_value(saved).expect("read");
    assert_eq!(read, SheetCutExtent::Symmetric);
}
