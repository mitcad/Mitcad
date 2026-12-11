// SPDX-License-Identifier: MIT
//! Where a flange's sizes are drawn (mitcad#3717), with no kernel: a panel
//! in z in [0, 3] whose edge y = 0 runs from x = 100 to x = 0 (its
//! canonical direction -x, outward -y, front +z), thickness 3, bend
//! radius 1, as the reported flange's sheet.

use super::super::bends::{BendMetrics, PortFrame, flange_steps};
use super::super::*;
use super::{FlangePlace, ReliefPlace, flange_sizes};
use crate::features::sheet::SheetRulesDef;
use crate::features::sheet_folded::{SheetFlangeDef, SheetPosition};
use std::f64::consts::FRAC_PI_2;

fn rules() -> SheetRulesDef<f64> {
    serde_json::from_value(serde_json::json!({
        "thickness": 3, "bend_radius": 1,
        "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}
    }))
    .expect("rules")
}

fn frame() -> PortFrame {
    PortFrame {
        origin: [100.0, 0.0, 0.0],
        m: [0.0, -1.0, 0.0],
        e: [-1.0, 0.0, 0.0],
        n: [0.0, 0.0, 1.0],
        to_operation: Isometry2::IDENTITY,
        width: 100.0,
    }
}

/// The reported flange: Inside, -90 degrees, Inner Length 15, offsets 0
/// and 40, its own Round relief 12 x 25.
fn reported() -> SheetFlangeDef<f64> {
    serde_json::from_value(serde_json::json!({
        "body": "F3.b0",
        "boundary": {"panel": {"feature": "F3", "slot": 0},
            "curve": {"type": "sketch", "sketch": "F2", "segment": "c1[c4,c2]"}},
        "angle": -FRAC_PI_2, "length": {"mode": "inner", "value": 15}, "position": "inside",
        "offsets": {"start": 0, "end": 40},
        "relief": {"type": "round", "width": 12, "depth": 25}
    }))
    .expect("flange")
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

fn along(arrow: &crate::features::sheet_folded::SizeArrow, value: f64) -> [f64; 3] {
    std::array::from_fn(|i| arrow.origin[i] + value * arrow.direction[i])
}

/// The reported flange's sizes, built as `flange_built` places it.
fn reported_sizes() -> crate::features::sheet_folded::FlangeSizes {
    let d = reported();
    let rules = rules();
    let f = frame();
    let steps = flange_steps(&d, &rules).expect("steps");
    let metrics = BendMetrics::past_half_turn(steps[0].angle, Some(steps[0].radius), &rules)
        .expect("metrics");
    let tangent = metrics.offset(SheetPosition::Inside).expect("tangent");
    let relief = d.relief.clone().expect("own relief");
    flange_sizes(
        &d,
        &FlangePlace {
            frame: &f,
            metrics: &metrics,
            tangent,
            span: (0.0, 40.0),
            wall: Some(steps[0].wall),
            relief: Some(ReliefPlace {
                relief: &relief,
                start: (0.0, false),
                end: (40.0, true),
            }),
        },
    )
}

#[test]
fn the_relief_depth_runs_from_the_bend_start_line_to_the_tip() {
    let sizes = reported_sizes();
    // (R + T) tan 45 degrees = 4 mm inside the edge the bend starts; the
    // relief beside the flange's end (y = 60) is 12 wide, its middle at
    // x = 34; its tip 25 further in, 29 mm from the edge.
    let depth = sizes.relief_depth.expect("relief depth");
    assert!(close(depth.origin, [34.0, 4.0, 0.0]), "{depth:?}");
    assert!(close(along(&depth, 25.0), [34.0, 29.0, 0.0]), "{depth:?}");
    // The width across it on the bend's start line, away from the flange.
    let width = sizes.relief_width.expect("relief width");
    assert!(close(width.origin, [40.0, 4.0, 0.0]), "{width:?}");
    assert!(close(along(&width, 12.0), [28.0, 4.0, 0.0]), "{width:?}");
}

#[test]
fn the_offsets_run_along_the_edge_from_its_ends() {
    let sizes = reported_sizes();
    let start = sizes.start.expect("start offset");
    assert!(close(start.origin, [100.0, 0.0, 0.0]), "{start:?}");
    assert!(close(start.direction, [-1.0, 0.0, 0.0]), "{start:?}");
    let end = sizes.end.expect("end offset");
    assert!(close(end.origin, [0.0, 0.0, 0.0]), "{end:?}");
    // The flange ends 40 from the edge's end.
    assert!(close(along(&end, 40.0), [40.0, 0.0, 0.0]), "{end:?}");
}

#[test]
fn the_length_runs_from_the_inner_virtual_sharp_to_the_wall_end() {
    let sizes = reported_sizes();
    // The wall goes down (-z) along the inner surface y = 3; Inner Length
    // from the inner virtual sharp on the panel's front face (z = 0).
    let length = sizes.length.expect("length");
    assert!(close(length.origin, [100.0, 3.0, 0.0]), "{length:?}");
    assert!(close(length.direction, [0.0, 0.0, -1.0]), "{length:?}");
    assert!(
        close(along(&length, 15.0), [100.0, 3.0, -15.0]),
        "{length:?}"
    );
}

#[test]
fn the_angle_turns_the_flat_panel_onto_the_wall() {
    let mut sizes = reported_sizes();
    let ring = sizes.angle.clone().expect("angle");
    // On the bend's axis at the middle of the flange (y = 30), 1 mm below
    // the front face, from the panel's flat continuation (-y): -90 degrees
    // about -x turns it down onto the wall.
    assert!(close(ring.origin, [70.0, 4.0, -1.0]), "{ring:?}");
    assert!(close(ring.axis, [-1.0, 0.0, 0.0]), "{ring:?}");
    assert!(close(ring.reference, [0.0, -1.0, 0.0]), "{ring:?}");
    assert!(close(
        super::turned(ring.reference, ring.axis, -FRAC_PI_2),
        [0.0, 0.0, -1.0]
    ));
    // An Angle From plane that the panel's 30 degrees resolve to -90: the
    // reference turned so that 30 degrees still reach the wall.
    sizes.shown_angle(-FRAC_PI_2, FRAC_PI_2 / 3.0);
    let shown = sizes.angle.expect("angle");
    assert!(close(
        super::turned(shown.reference, shown.axis, FRAC_PI_2 / 3.0),
        [0.0, 0.0, -1.0]
    ));
}

/// A Tear (mitcad#4052) cuts beside the flange's end but has no width or
/// depth to draw: the offsets stay, the relief's sizes are not there.
#[test]
fn a_tear_has_no_relief_sizes() {
    let d = reported();
    let rules = rules();
    let f = frame();
    let steps = flange_steps(&d, &rules).expect("steps");
    let metrics = BendMetrics::past_half_turn(steps[0].angle, Some(steps[0].radius), &rules)
        .expect("metrics");
    let tangent = metrics.offset(SheetPosition::Inside).expect("tangent");
    let tear: crate::features::sheet::Relief<f64> =
        serde_json::from_value(serde_json::json!({"type": "slit", "width": 0, "depth": 0}))
            .expect("tear");
    let sizes = flange_sizes(
        &d,
        &FlangePlace {
            frame: &f,
            metrics: &metrics,
            tangent,
            span: (0.0, 40.0),
            wall: Some(steps[0].wall),
            relief: Some(ReliefPlace {
                relief: &tear,
                start: (0.0, false),
                end: (40.0, true),
            }),
        },
    );
    assert!(sizes.relief_width.is_none() && sizes.relief_depth.is_none());
    assert!(sizes.start.is_some() && sizes.end.is_some());
}
