// SPDX-License-Identifier: MIT
//! Shaft spline outlines (mitcad#2646) measured: the major and minor
//! diameters from the outline's extreme radii, the pitch diameter where a
//! tooth is as wide as the standard says, the tooth count from the tips;
//! every segment meets the next, and a mating pair's outlines keep clear
//! of each other.

use std::f64::consts::PI;

use super::*;
use mitcad_model_base::segments::{bspline_point, bspline_range, sample};

const MEASURED: f64 = 1.0e-6;

/// The least and greatest distance of a segment's points from the axis.
fn radii(segment: &SegmentGeometry) -> (f64, f64) {
    match segment {
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let distance = center[0].hypot(center[1]);
            if distance < 1.0e-12 {
                return (*radius, *radius);
            }
            let within = |angle: f64| {
                let mut a = angle;
                while a < *start_angle {
                    a += TAU;
                }
                while a > start_angle + TAU {
                    a -= TAU;
                }
                a <= *end_angle
            };
            let ends = [*start_angle, *end_angle]
                .map(|a| (center[0] + radius * a.cos()).hypot(center[1] + radius * a.sin()));
            let mut least = ends[0].min(ends[1]);
            let mut most = ends[0].max(ends[1]);
            // The arc's point nearest the axis and the one farthest.
            if within((-center[1]).atan2(-center[0])) {
                least = least.min(distance - radius);
            }
            if within(center[1].atan2(center[0])) {
                most = most.max(distance + radius);
            }
            (least, most)
        }
        other => sample(other, 4000)
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold((f64::INFINITY, 0.0_f64), |(a, b), r| (a.min(r), b.max(r))),
    }
}

/// The outline's minor and major diameters, as measured.
fn diameters(outline: &[NamedSegment]) -> (f64, f64) {
    let (least, most) = outline
        .iter()
        .map(|s| radii(&s.geometry))
        .fold((f64::INFINITY, 0.0_f64), |(a, b), (l, m)| {
            (a.min(l), b.max(m))
        });
    (2.0 * least, 2.0 * most)
}

fn tips(outline: &[NamedSegment]) -> usize {
    outline
        .iter()
        .filter(|s| s.name.starts_with("tip("))
        .count()
}

fn segment<'a>(outline: &'a [NamedSegment], name: &str) -> &'a SegmentGeometry {
    &outline
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .geometry
}

/// The radius at which flank_a(1) of an outline whose tooth (space) 1 is
/// centred on the x axis lies at the angle `-half`.
fn radius_at_half(outline: &[NamedSegment], half: f64) -> f64 {
    let flank = segment(outline, "flank_a(1)");
    let (t0, t1) = bspline_range(flank).expect("a B-spline flank");
    let angle = |t: f64| {
        let p = bspline_point(flank, t).unwrap();
        (-p[1]).atan2(p[0])
    };
    // The half-angle falls (a tooth) or rises (a space)... either way it
    // is monotonic along the flank.
    let rising = angle(t1) > angle(t0);
    let (mut a, mut b) = (t0, t1);
    for _ in 0..200 {
        let m = (a + b) / 2.0;
        if (angle(m) < half) == rising {
            a = m;
        } else {
            b = m;
        }
    }
    let p = bspline_point(flank, (a + b) / 2.0).unwrap();
    p[0].hypot(p[1])
}

/// The outline's points in order along it, each segment either way.
fn polygon(outline: &[NamedSegment]) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = Vec::new();
    for s in outline {
        let mut pts = sample(&s.geometry, 40);
        if let Some(last) = points.last() {
            let gap = |p: &[f64; 2]| (p[0] - last[0]).hypot(p[1] - last[1]);
            if gap(&pts[pts.len() - 1]) < gap(&pts[0]) {
                pts.reverse();
            }
        }
        points.extend(pts);
    }
    points
}

/// Every segment ends where the next one starts (either way round), the
/// last one where the first starts.
fn closed(outline: &[NamedSegment]) {
    let ends: Vec<[[f64; 2]; 2]> = outline
        .iter()
        .map(|s| {
            let p = sample(&s.geometry, 1);
            [p[0], p[p.len() - 1]]
        })
        .collect();
    let gap = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    for i in 0..ends.len() {
        let (a, b) = (ends[i], ends[(i + 1) % ends.len()]);
        let least = [
            gap(a[0], b[0]),
            gap(a[0], b[1]),
            gap(a[1], b[0]),
            gap(a[1], b[1]),
        ]
        .into_iter()
        .fold(f64::INFINITY, f64::min);
        assert!(
            least < 1.0e-9,
            "{} and {} do not meet: {least}",
            outline[i].name,
            outline[(i + 1) % ends.len()].name
        );
    }
}

fn inside(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// The external spline lies inside the internal one's outline, the
/// internal outline outside the external one, and the two are `gap` apart
/// at least.
fn clear_of(external: &[NamedSegment], internal: &[NamedSegment], gap: f64) {
    let (outer, inner) = (polygon(internal), polygon(external));
    assert!(
        inner.iter().all(|p| inside(&outer, *p)),
        "a tooth pokes out"
    );
    assert!(
        outer.iter().all(|p| !inside(&inner, *p)),
        "a hub tooth pokes in"
    );
    let least = inner
        .iter()
        .flat_map(|p| outer.iter().map(move |q| (p[0] - q[0]).hypot(p[1] - q[1])))
        .fold(f64::INFINITY, f64::min);
    assert!(least >= gap, "the splines come within {least} mm");
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < MEASURED
}

#[test]
fn an_iso_4156_spline_measures_as_its_designation() {
    // EXT and INT 24z x 2.5m x 30P (flat root): pitch 60, major and minor
    // 62.5 and 56.25 outside, 63.75 and 57.5 inside.
    let spline = InvoluteSpline::iso_4156(2.5, 24.0, 30f64.to_radians(), SplineRoot::Flat).unwrap();
    let external = external_outline(&spline.external(0.0), 0.0).unwrap();
    closed(&external);
    let (minor, major) = diameters(&external);
    assert!(near(major, 62.5) && near(minor, 56.25), "{major} {minor}");
    assert_eq!(tips(&external), 24);
    // The tooth is half the circular pitch wide at the pitch circle.
    let pitch = 2.0 * radius_at_half(&external, PI / 48.0);
    assert!(near(pitch, 60.0), "{pitch}");
    let internal = internal_outline(&spline.internal(), 0.0).unwrap();
    closed(&internal);
    let (minor, major) = diameters(&internal);
    assert!(near(major, 63.75) && near(minor, 57.5), "{major} {minor}");
    assert_eq!(tips(&internal), 24);
    let pitch = 2.0 * radius_at_half(&internal, PI / 48.0);
    assert!(near(pitch, 60.0), "{pitch}");
    // The fillet root's full round reaches m (z - 1.8) exactly.
    let fillet =
        InvoluteSpline::iso_4156(2.5, 24.0, 30f64.to_radians(), SplineRoot::Fillet).unwrap();
    let external = external_outline(&fillet.external(0.0), 0.0).unwrap();
    closed(&external);
    let (minor, major) = diameters(&external);
    assert!(near(major, 62.5) && near(minor, 55.5), "{major} {minor}");
    let internal = internal_outline(&fillet.internal(), 0.0).unwrap();
    closed(&internal);
    let (minor, major) = diameters(&internal);
    assert!(near(major, 64.5) && near(minor, 57.5), "{major} {minor}");
    // 37.5 and 45 degrees.
    for (degrees, ext, int) in [
        (37.5, (62.25, 56.5), (63.5, 57.75)),
        (45.0, (62.0, 57.0), (63.0, 58.0)),
    ] {
        let s = InvoluteSpline::iso_4156(2.5, 24.0, f64::to_radians(degrees), SplineRoot::Fillet)
            .unwrap();
        let (minor, major) = diameters(&external_outline(&s.external(0.0), 0.0).unwrap());
        assert!(
            near(major, ext.0) && near(minor, ext.1),
            "{degrees}: {major} {minor}"
        );
        let (minor, major) = diameters(&internal_outline(&s.internal(), 0.0).unwrap());
        assert!(
            near(major, int.0) && near(minor, int.1),
            "{degrees}: {major} {minor}"
        );
    }
}

#[test]
fn a_din_5480_spline_measures_as_its_designation() {
    // W and N 25x1.25x18: x = 0.45, pitch 22.5; shaft 24.75 and 22.25, hub
    // 25 and 22.5.
    let spline = InvoluteSpline::din_5480(25.0, 1.25, 18.0).unwrap();
    let thickness = PI * 1.25 / 2.0 + 2.0 * 0.45 * 1.25 * 30f64.to_radians().tan();
    assert!((spline.thickness - thickness).abs() < 1.0e-12);
    let external = external_outline(&spline.external(0.0), 0.0).unwrap();
    closed(&external);
    let (minor, major) = diameters(&external);
    assert!(near(major, 24.75) && near(minor, 22.25), "{major} {minor}");
    assert_eq!(tips(&external), 18);
    let pitch = 2.0 * radius_at_half(&external, thickness / 22.5);
    assert!(near(pitch, 22.5), "{pitch}");
    let internal = internal_outline(&spline.internal(), 0.0).unwrap();
    closed(&internal);
    let (minor, major) = diameters(&internal);
    assert!(near(major, 25.0) && near(minor, 22.5), "{major} {minor}");
    assert_eq!(tips(&internal), 18);
    // A count the reference diameter does not take names those it does.
    let refused = InvoluteSpline::din_5480(25.0, 1.25, 20.0).unwrap_err();
    assert!(refused.contains("18 or 19 teeth"), "{refused}");
}

#[test]
fn mating_splines_keep_clear_of_each_other() {
    // f: the teeth 30 µm thinner at the pitch circle of 60 mm, so each
    // flank 15 µm along the pitch circle, 13 µm square to it.
    let spline = InvoluteSpline::iso_4156(2.5, 24.0, 30f64.to_radians(), SplineRoot::Flat).unwrap();
    let es = deviation(SplineFit::F, spline.pitch_diameter()).unwrap();
    assert!((es + 0.030).abs() < 1.0e-12);
    let external = external_outline(&spline.external(es), 0.0).unwrap();
    let internal = internal_outline(&spline.internal(), 0.0).unwrap();
    clear_of(&external, &internal, 0.012);
    let din = InvoluteSpline::din_5480(25.0, 1.25, 18.0).unwrap();
    let es = deviation(SplineFit::E, din.pitch_diameter()).unwrap();
    clear_of(
        &external_outline(&din.external(es), 0.0).unwrap(),
        &internal_outline(&din.internal(), 0.0).unwrap(),
        0.01,
    );
    // The straight-sided keys, thinner by f's deviations of 6, 23 and 26
    // mm (10, 20 and 20 µm).
    let size = iso14_size("6x23x26").unwrap();
    let basic = StraightSpline::of(&size);
    let keys = basic.external(SplineFit::F).unwrap();
    assert!((keys.width - 5.99).abs() < 1.0e-12 && (keys.minor - 22.98).abs() < 1.0e-12);
    let outside = straight_outline(&keys, false, 0.0).unwrap();
    let inside = straight_outline(&basic, true, 0.0).unwrap();
    closed(&outside);
    closed(&inside);
    clear_of(&outside, &inside, 0.004);
}

#[test]
fn an_iso_14_spline_has_its_keys() {
    let size = iso14_size("6 x 23 x 26").unwrap();
    assert_eq!((size.count, size.width), (6, 6.0));
    assert_eq!(iso14_size("6X23X28").unwrap().width, 6.0);
    assert!(iso14_size("6x23x27").is_err());
    let outline = straight_outline(&StraightSpline::of(&size), false, 0.0).unwrap();
    let (minor, major) = diameters(&outline);
    assert!(near(major, 26.0) && near(minor, 23.0), "{major} {minor}");
    assert_eq!(tips(&outline), 6);
    // The key's sides 6 apart, parallel to its middle.
    let SegmentGeometry::Line { start, end } = segment(&outline, "flank_a(1)") else {
        panic!("a straight side");
    };
    assert!(near(start[1], -3.0) && near(end[1], -3.0));
}

#[test]
fn values_out_of_the_standards_are_refused_in_words() {
    let angle =
        InvoluteSpline::iso_4156(2.0, 20.0, 20f64.to_radians(), SplineRoot::Flat).unwrap_err();
    assert!(angle.contains("30, 37.5 or 45 degrees"), "{angle}");
    let flat =
        InvoluteSpline::iso_4156(2.0, 20.0, 45f64.to_radians(), SplineRoot::Flat).unwrap_err();
    assert!(flat.contains("fillet root"), "{flat}");
    let teeth =
        InvoluteSpline::iso_4156(2.0, 4.0, 30f64.to_radians(), SplineRoot::Flat).unwrap_err();
    assert!(teeth.contains("from 6 to 100"), "{teeth}");
    let half =
        InvoluteSpline::iso_4156(2.0, 20.5, 30f64.to_radians(), SplineRoot::Flat).unwrap_err();
    assert!(half.contains("whole number"), "{half}");
    assert!(deviation(SplineFit::D, 600.0).is_err());
    assert_eq!(deviation(SplineFit::H, 600.0), Ok(0.0));
}

/// ISO 14:1982's straight-sided splines (mitcad#2708), transcribed again
/// from the standard's table, not from [`ISO_14`]: N x d x D and the key
/// width B (mm). The light series, then the medium series.
const ISO_14_STANDARD: &[(usize, f64, f64, f64)] = &[
    // Light series.
    (6, 23.0, 26.0, 6.0),
    (6, 26.0, 30.0, 6.0),
    (6, 28.0, 32.0, 7.0),
    (8, 32.0, 36.0, 6.0),
    (8, 36.0, 40.0, 7.0),
    (8, 42.0, 46.0, 8.0),
    (8, 46.0, 50.0, 9.0),
    (8, 52.0, 58.0, 10.0),
    (8, 56.0, 62.0, 10.0),
    (8, 62.0, 68.0, 12.0),
    (10, 72.0, 78.0, 12.0),
    (10, 82.0, 88.0, 12.0),
    (10, 92.0, 98.0, 14.0),
    (10, 102.0, 108.0, 16.0),
    (10, 112.0, 120.0, 18.0),
    // Medium series.
    (6, 11.0, 14.0, 3.0),
    (6, 13.0, 16.0, 3.5),
    (6, 16.0, 20.0, 4.0),
    (6, 18.0, 22.0, 5.0),
    (6, 21.0, 25.0, 5.0),
    (6, 23.0, 28.0, 6.0),
    (6, 26.0, 32.0, 6.0),
    (6, 28.0, 34.0, 7.0),
    (8, 32.0, 38.0, 6.0),
    (8, 36.0, 42.0, 7.0),
    (8, 42.0, 48.0, 8.0),
    (8, 46.0, 54.0, 9.0),
    (8, 52.0, 60.0, 10.0),
    (8, 56.0, 65.0, 10.0),
    (8, 62.0, 72.0, 12.0),
    (10, 72.0, 82.0, 12.0),
    (10, 82.0, 92.0, 12.0),
    (10, 92.0, 102.0, 14.0),
    (10, 102.0, 112.0, 16.0),
    (10, 112.0, 125.0, 18.0),
];

/// ISO 286-1:1988's fundamental deviations es of shafts d, e and f (µm;
/// its table 2) for nominal sizes over the first value up to and including
/// the second (mm), transcribed again from the standard (mitcad#2708).
const ISO_286_STANDARD: &[(f64, f64, [f64; 3])] = &[
    (0.0, 3.0, [-20.0, -14.0, -6.0]),
    (3.0, 6.0, [-30.0, -20.0, -10.0]),
    (6.0, 10.0, [-40.0, -25.0, -13.0]),
    (10.0, 14.0, [-50.0, -32.0, -16.0]),
    (14.0, 18.0, [-50.0, -32.0, -16.0]),
    (18.0, 24.0, [-65.0, -40.0, -20.0]),
    (24.0, 30.0, [-65.0, -40.0, -20.0]),
    (30.0, 40.0, [-80.0, -50.0, -25.0]),
    (40.0, 50.0, [-80.0, -50.0, -25.0]),
    (50.0, 65.0, [-100.0, -60.0, -30.0]),
    (65.0, 80.0, [-100.0, -60.0, -30.0]),
    (80.0, 100.0, [-120.0, -72.0, -36.0]),
    (100.0, 120.0, [-120.0, -72.0, -36.0]),
    (120.0, 140.0, [-145.0, -85.0, -43.0]),
    (140.0, 160.0, [-145.0, -85.0, -43.0]),
    (160.0, 180.0, [-145.0, -85.0, -43.0]),
    (180.0, 200.0, [-170.0, -100.0, -50.0]),
    (200.0, 225.0, [-170.0, -100.0, -50.0]),
    (225.0, 250.0, [-170.0, -100.0, -50.0]),
    (250.0, 280.0, [-190.0, -110.0, -56.0]),
    (280.0, 315.0, [-190.0, -110.0, -56.0]),
    (315.0, 355.0, [-210.0, -125.0, -62.0]),
    (355.0, 400.0, [-210.0, -125.0, -62.0]),
    (400.0, 450.0, [-230.0, -135.0, -68.0]),
    (450.0, 500.0, [-230.0, -135.0, -68.0]),
];

#[test]
fn the_iso_14_sizes_are_the_standards_rows() {
    assert_eq!(ISO_14.len(), ISO_14_STANDARD.len());
    for (row, &(count, minor, major, width)) in ISO_14.iter().zip(ISO_14_STANDARD) {
        assert_eq!(
            (row.count, row.minor, row.major, row.width),
            (count, minor, major, width),
            "ISO 14 {}",
            row.designation()
        );
        // Each is found by its designation, with its key width.
        let found = iso14_size(&row.designation()).unwrap();
        assert_eq!(found.width, width, "{}", row.designation());
    }
}

#[test]
fn the_fit_deviations_are_iso_286s() {
    for &(over, most, [d, e, f]) in ISO_286_STANDARD {
        // Just over the range's start, in its middle and at its end
        // (which belongs to it).
        for size in [over + 1.0e-3, (over + most) / 2.0, most] {
            for (fit, es) in [(SplineFit::D, d), (SplineFit::E, e), (SplineFit::F, f)] {
                let got = deviation(fit, size).unwrap();
                assert!(
                    (got - es / 1000.0).abs() < 1.0e-12,
                    "{} at {size} mm: {got} mm, the standard {es} µm",
                    fit.letter()
                );
            }
            assert_eq!(deviation(SplineFit::H, size), Ok(0.0));
        }
    }
    // Past 500 mm the classes are refused, in words.
    let past = deviation(SplineFit::F, 500.5).unwrap_err();
    assert!(past.contains("up to 500 mm"), "{past}");
}
