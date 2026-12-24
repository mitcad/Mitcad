// SPDX-License-Identifier: MIT
//! The offset of a curve an offset made (mitcad#6368): an ellipse offset
//! inward past the radius at its ends is a lens, one closed spline with two
//! corners. Offset on inward its parts are trimmed where their offsets
//! cross; outward the corners are refused in words. Without corners the
//! offset is one closed spline as the first is.

use crate::geometry::{Curve2, dist};
use crate::offset::{Computed, Made, compute, made_curve};

fn name(i: usize) -> String {
    format!("c{}", i + 1)
}

/// An ellipse of 30 by 10 mm radii; its ends curve at 3.33 mm.
fn ellipse() -> Curve2 {
    Curve2::Ellipse {
        center: [0.0, 0.0],
        major: 30.0,
        minor: 10.0,
        rotation: 0.0,
    }
}

fn offset(curve: &Curve2, d: f64) -> Result<Computed, String> {
    compute(&[(curve.clone(), true)], d, false, None, &name)
}

/// The one curve of an offset of a closed curve, every point `distance`
/// from the ellipse.
fn only(computed: &Computed, distance: f64) -> Curve2 {
    let [made] = computed.made.as_slice() else {
        panic!("one curve: {computed:?}");
    };
    let curve = made_curve(made);
    let (lo, hi) = curve.domain();
    for k in 0..=200 {
        let p = curve.point(lo + (hi - lo) * f64::from(k) / 200.0);
        let gap = ellipse().closest(p).1;
        assert!(
            (gap - distance).abs() < 1e-3,
            "{p:?}: {gap}, not {distance}"
        );
    }
    assert!(dist(curve.point(lo), curve.point(hi)) < 1e-9);
    curve
}

/// How many corners inside a spline result has (a knot listed twice).
fn corners(computed: &Computed) -> usize {
    match &computed.made[0] {
        Made::Spline { knots, .. } => knots.windows(2).filter(|w| w[0] == w[1]).count(),
        other => panic!("a spline: {other:?}"),
    }
}

#[test]
fn a_lens_is_offset_on_inward_and_its_corners_are_refused_outward() {
    let first = offset(&ellipse(), -5.0).unwrap();
    assert_eq!(corners(&first), 1, "one inside, one where it closes");
    let lens = only(&first, 5.0);
    let second = offset(&lens, -1.0).unwrap();
    assert_eq!(corners(&second), 1);
    let smaller = only(&second, 6.0);
    only(&offset(&smaller, -1.0).unwrap(), 7.0);
    let error = offset(&lens, 1.0).unwrap_err();
    assert!(error.contains("would have to go round"), "{error}");
}

#[test]
fn a_smooth_offset_is_offset_on_either_side() {
    let first = offset(&ellipse(), 4.0).unwrap();
    let curve = only(&first, 4.0);
    let further = offset(&curve, 3.0).unwrap();
    assert_eq!(corners(&further), 0);
    only(&further, 7.0);
    only(&offset(&curve, -3.0).unwrap(), 1.0);
    // Past the radius of its ends the second offset is the lens itself.
    let folded = offset(&curve, -9.0).unwrap();
    assert_eq!(corners(&folded), 1);
    only(&folded, 5.0);
}
