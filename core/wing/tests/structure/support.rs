// SPDX-License-Identifier: MIT
//! What the tests share: wings with sections that a formula gives, ribs,
//! spars, and measures of outlines.

use std::f64::consts::TAU;

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::{NamedSegment, sample};
use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, cross, dot, norm, sub};
use mitcad_wing::layout::{Half, Seat, layout, seat};
use mitcad_wing::{
    Along, ChordLaw, Cutout, CutoutKind, Distribution, Orientation, PanelSpec, RibGroup, RibMode,
    RibShape, SparEnd, SparPath, SparSection, SparSpec, Station, TipSpec, VerticalReference, Wing,
    WingSpec,
};

pub fn station(code: &str, chord: f64, trailing_edge: TrailingEdge<f64>) -> Station {
    Station {
        name: "Station".to_owned(),
        chord,
        incidence: 0.0,
        pivot_ratio: 0.25,
        profile: AirfoilProfile::from_designation(code).unwrap(),
        trailing_edge,
    }
}

/// A wing without a twist: the root's chord, then each panel's span, sweep
/// and dihedral in degrees and outer chord.
pub fn wing(code: &str, edge: TrailingEdge<f64>, root: f64, panels: &[[f64; 4]]) -> Wing {
    Wing::new(&wing_spec(code, edge, root, panels)).unwrap()
}

pub fn wing_spec(code: &str, edge: TrailingEdge<f64>, root: f64, panels: &[[f64; 4]]) -> WingSpec {
    let panels = panels
        .iter()
        .enumerate()
        .map(|(i, [span, sweep, dihedral, chord])| PanelSpec {
            number: i as u32 + 1,
            name: "Panel".to_owned(),
            span: *span,
            sweep: sweep.to_radians(),
            sweep_reference_ratio: 0.25,
            dihedral: dihedral.to_radians(),
            chord_law: ChordLaw::Linear,
            outer: station(code, *chord, edge.clone()),
        })
        .collect();
    WingSpec {
        root: station(code, root, edge),
        panels,
        tip: TipSpec::Flat,
    }
}

/// 0012 on a chord of 300 mm all along 500 mm: from x -75 to 225.
pub fn prism() -> Wing {
    wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, 0.0, 300.0]],
    )
}

/// 0012 from 300 to 150 mm on 500 mm, the quarter chord square to the root:
/// the chord at z is `300 - 0.3 z`.
pub fn tapered() -> Wing {
    wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, 0.0, 150.0]],
    )
}

/// 0012 from 300 to 150 mm on 500 mm along an arc of an ellipse, the line at
/// `ratio` of the chord square to the root. At z the chord is [`arc_chord`].
pub fn arched(ratio: f64) -> Wing {
    let mut spec = wing_spec(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, 0.0, 150.0]],
    );
    spec.panels[0].chord_law = ChordLaw::Elliptical { arc: None };
    spec.panels[0].sweep_reference_ratio = ratio;
    Wing::new(&spec).unwrap()
}

pub fn arc_chord(z: f64) -> f64 {
    let t = z / 500.0;
    ((1.0 - t * t) * 90_000.0 + t * t * 22_500.0).sqrt()
}

/// Panels of 600 and 400 mm.
pub fn two_panels() -> Wing {
    wing(
        "2412",
        TrailingEdge::Standard,
        300.0,
        &[[600.0, 0.0, 0.0, 240.0], [400.0, 0.0, 0.0, 150.0]],
    )
}

/// The outline of 0012 by its polynomial, on a chord whose quarter is at
/// the origin: from the trailing edge over the nose and back.
pub fn exact(chord: f64) -> Vec<Vec2> {
    const STEPS: i32 = 1500;
    (-STEPS..=STEPS)
        .map(|i| {
            let s = f64::from(i) / f64::from(STEPS);
            let x = s * s;
            let half = 0.6
                * (0.2969 * s.abs() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                    - 0.1015 * x.powi(4));
            [(x - 0.25) * chord, -half.copysign(s) * chord]
        })
        .collect()
}

/// The distance of a point from a polyline.
pub fn away(line: &[Vec2], p: Vec2) -> f64 {
    line.windows(2)
        .map(|w| {
            let run = vec2::sub(w[1], w[0]);
            let share = vec2::dot(vec2::sub(p, w[0]), run) / vec2::dot(run, run);
            vec2::distance(vec2::lerp(w[0], w[1], share.clamp(0.0, 1.0)), p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Points along a segment, its ends included.
pub fn dots(segment: &SegmentGeometry, count: usize) -> Vec<Vec2> {
    let (center, [a, b], rotation, from, to) = match segment {
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => (*center, [*major_radius, *minor_radius], *rotation, 0.0, TAU),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => (
            *center,
            [*major_radius, *minor_radius],
            *rotation,
            *start_angle,
            *end_angle,
        ),
        other => return sample(other, count),
    };
    let (sin, cos) = rotation.sin_cos();
    (0..=count)
        .map(|i| {
            let t = from + (to - from) * i as f64 / count as f64;
            let (x, y) = (a * t.cos(), b * t.sin());
            [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos]
        })
        .collect()
}

/// The points of an outline, which must close.
pub fn outline(segments: &[NamedSegment]) -> Vec<Vec2> {
    let parts: Vec<Vec<Vec2>> = segments.iter().map(|s| dots(&s.geometry, 400)).collect();
    for (i, part) in parts.iter().enumerate() {
        let next = &parts[(i + 1) % parts.len()];
        let gap = vec2::distance(part[part.len() - 1], next[0]);
        assert!(gap < 1e-6, "a gap of {gap} after {}", segments[i].name);
    }
    parts.concat()
}

/// The area inside, positive when it runs counter-clockwise.
pub fn area(points: &[Vec2]) -> f64 {
    let last = points[points.len() - 1];
    let closing = vec2::cross(last, points[0]);
    let sum: f64 = points.windows(2).map(|w| vec2::cross(w[0], w[1])).sum();
    0.5 * (sum + closing)
}

/// The least and the greatest coordinate, `axis` 0 or 1.
pub fn reach(points: &[Vec2], axis: usize) -> [f64; 2] {
    points
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
            [r[0].min(p[axis]), r[1].max(p[axis])]
        })
}

pub fn names(segments: &[NamedSegment]) -> Vec<&str> {
    segments.iter().map(|s| s.name.as_str()).collect()
}

pub fn near(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance,
        "{value} is not {expected} within {tolerance}"
    );
}

/// A whole flat rib of 3 mm without a skin.
pub fn shape() -> RibShape {
    RibShape {
        thickness: 3.0,
        mode: RibMode::Flat,
        orientation: Orientation::Root,
        chord_start_ratio: 0.0,
        chord_end_ratio: 1.0,
        leading_edge_setback: 0.0,
        trailing_edge_setback: 0.0,
        upper_allowance: 0.0,
        lower_allowance: 0.0,
        clearance: 0.0,
    }
}

pub fn group(distribution: Distribution) -> RibGroup {
    RibGroup {
        number: 1,
        panels: Vec::new(),
        distribution,
        root_rib: true,
        tip_rib: true,
        boundary_ribs: true,
        doubled: Vec::new(),
        double_gap: 0.0,
        start_offset: 0.0,
        end_offset: 0.0,
        exclude: Vec::new(),
        extra: Vec::new(),
        shape: shape(),
    }
}

/// Where a single rib `z` from the root lies.
pub fn seat_at(wing: &Wing, z: f64, shape: &RibShape) -> Seat {
    let group = group(Distribution::Positions(vec![(1, Along::Distance(z))]));
    let places = layout(wing, &[], Half::default(), &[group]).unwrap();
    seat(wing, &[], &places.ribs[0], shape, 0.0, &[]).unwrap()
}

/// A straight spar on the chord line, from the root to the end of the
/// panel, `ends` its shares of the chord.
pub fn spar(number: u32, section: SparSection, ends: [f64; 2], panel: u32) -> SparSpec {
    let end = |panel: u32, at: f64, chord: f64| SparEnd {
        panel,
        at: Along::Ratio(at),
        chord: Along::Ratio(chord),
    };
    SparSpec {
        number,
        section,
        start: end(1, 0.0, ends[0]),
        end: end(panel, 1.0, ends[1]),
        reference: VerticalReference::Chord,
        offset: 0.0,
        rotation: 0.0,
        path: SparPath::Straight,
        cutout: Cutout {
            kind: CutoutKind::Hole,
            clearance: 0.0,
        },
    }
}

/// How far `p` is from the plane through three others.
pub fn off_plane(p: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    let normal = cross(sub(b, a), sub(c, a));
    dot(sub(p, a), normal).abs() / norm(normal)
}
