// SPDX-License-Identifier: MIT
//! The regions of a cut's outline (mitcad#5373), on hand-made outlines with
//! no kernel: a fillet's arc whose ends lie a few nanometres off the
//! chart's boundary, bridged to it by joints shorter than the chaining
//! tolerance, as a lofted flange's cut tool closes it.

use super::*;

/// The corner of the quadrant x, y >= 0 cut off by an arc of radius 5
/// tangent to both axes, its centre `off` beyond (5, 5) on both: the arc
/// from its start near the y axis to its end near the x axis, a joint to
/// the x axis, the axes back to the y axis, a joint to the arc's start.
fn corner(off: f64) -> Vec<SegmentGeometry> {
    let c = [5.0 + off, 5.0 + off];
    let a = [off, 5.0 + off];
    let b = [5.0 + off, off];
    let (a_on, b_on) = ([0.0, a[1]], [b[0], 0.0]);
    let line = |start: [f64; 2], end: [f64; 2]| SegmentGeometry::Line { start, end };
    let arc = SegmentGeometry::Arc {
        center: c,
        radius: 5.0,
        start_angle: std::f64::consts::PI,
        end_angle: 1.5 * std::f64::consts::PI,
    };
    let axes = [line(b_on, [0.0, 0.0]), line([0.0, 0.0], a_on)];
    if off == 0.0 {
        // On the axes: no joints, as the cut's tools leave them out.
        return std::iter::once(arc).chain(axes).collect();
    }
    vec![
        arc,
        line(b, b_on),
        axes[0].clone(),
        axes[1].clone(),
        line(a_on, a),
    ]
}

#[test]
fn joints_shorter_than_the_chaining_tolerance_stay_in_the_loop() {
    let exact = 25.0 - 25.0 * std::f64::consts::FRAC_PI_4;
    for off in [0.0, 4e-8, 5e-7] {
        let mut slot = 0;
        let found = regions(crate::ids::FeatureUid(1), &mut slot, corner(off))
            .unwrap_or_else(|e| panic!("joints {off} mm long: {e}"));
        assert_eq!(found.len(), 1, "joints {off} mm long");
        assert_eq!(found[0].loops.len(), 1, "joints {off} mm long");
        let area = super::super::folded::develop::region_area(&found[0]).expect("area");
        assert!(
            (area - exact).abs() < 1e-5,
            "joints {off} mm long: area {area}, expected {exact}"
        );
    }
}
