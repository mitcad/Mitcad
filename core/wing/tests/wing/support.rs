// SPDX-License-Identifier: MIT
//! What the tests share: wings, distances from curves, and what the faces
//! of a shell enclose, by their points only.

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::{bspline_point, bspline_range};
use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
use mitcad_sketch::geometry::{Nurbs, P2, dist};
use mitcad_vec3::{Vec3, add_scaled, cross, distance, dot, norm, sub};
use mitcad_wing::{Cap, ChordLaw, PanelSpec, Patch, Role, Shell, Station, TipSpec, Wing, WingSpec};

pub fn station(name: &str, code: &str, chord: f64, degrees: f64) -> Station {
    Station {
        name: name.to_owned(),
        chord,
        incidence: degrees.to_radians(),
        pivot_ratio: 0.25,
        profile: AirfoilProfile::from_designation(code).unwrap(),
        trailing_edge: TrailingEdge::Standard,
    }
}

pub fn panel(
    number: u32,
    name: &str,
    [span, sweep, dihedral]: [f64; 3],
    outer: Station,
) -> PanelSpec {
    PanelSpec {
        number,
        name: name.to_owned(),
        span,
        sweep: sweep.to_radians(),
        sweep_reference_ratio: 0.25,
        dihedral: dihedral.to_radians(),
        chord_law: ChordLaw::Linear,
        outer,
    }
}

/// The ticket's three panels between four profiles.
pub fn reference() -> WingSpec {
    WingSpec {
        root: station("Root", "2415", 300.0, 2.0),
        panels: vec![
            panel(
                1,
                "Inner",
                [400.0, 0.0, 2.0],
                station("Station 1", "2412", 260.0, 2.0),
            ),
            panel(
                2,
                "Middle",
                [350.0, 10.0, 5.0],
                station("Station 2", "2410", 200.0, 0.0),
            ),
            panel(
                3,
                "Outer",
                [250.0, 25.0, 12.0],
                station("Tip", "0010", 150.0, -2.0),
            ),
        ],
        tip: TipSpec::Flat,
    }
}

/// The same with chords along arcs of ellipses, as the script's "arched"
/// wing: a whole one, none, and a part with the sweep at 75 % of the chord.
pub fn arched() -> WingSpec {
    let mut spec = reference();
    spec.panels[0].chord_law = ChordLaw::Elliptical { arc: None };
    spec.panels[2].chord_law = ChordLaw::Elliptical {
        arc: Some([0.2, 0.9]),
    };
    spec.panels[2].sweep_reference_ratio = 0.75;
    spec
}

/// 0012 without sweep or incidence on 400 mm, its chord along a whole arc.
pub fn arch(inner: f64, outer: f64) -> WingSpec {
    let mut spec = prism();
    spec.root.chord = inner;
    spec.panels[0].span = 400.0;
    spec.panels[0].outer.chord = outer;
    spec.panels[0].chord_law = ChordLaw::Elliptical { arc: None };
    spec
}

/// A prism: 0012 on a chord of 100 mm, 100 mm long.
pub fn prism() -> WingSpec {
    WingSpec {
        root: station("Root", "0012", 100.0, 0.0),
        panels: vec![panel(
            1,
            "Panel",
            [100.0, 0.0, 0.0],
            station("Tip", "0012", 100.0, 0.0),
        )],
        tip: TipSpec::Flat,
    }
}

/// The area of a four-digit section on a chord of 1: the integral of twice
/// its half thickness, `10 t (0.2969/1.5 - 0.126/2 - ...)`.
pub fn four_digit_area(thickness: f64) -> f64 {
    10.0 * thickness * (0.2969 / 1.5 - 0.126 / 2.0 - 0.3516 / 3.0 + 0.2843 / 4.0 - 0.1015 / 5.0)
}

pub fn wing(spec: WingSpec, tip: TipSpec) -> Wing {
    Wing::new(&WingSpec { tip, ..spec }).unwrap()
}

pub fn sharp(mut spec: WingSpec) -> WingSpec {
    spec.root.trailing_edge = TrailingEdge::Sharp;
    for panel in &mut spec.panels {
        panel.outer.trailing_edge = TrailingEdge::Sharp;
    }
    spec
}

/// The distance of a point from a curve, by its polyline of 4000 pieces.
pub fn away(spline: &Nurbs, p: P2) -> f64 {
    let points: Vec<P2> = (0..=4000)
        .map(|i| spline.point(f64::from(i) / 4000.0))
        .collect();
    points
        .windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let along =
                ((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
            let t = along.clamp(0.0, 1.0);
            dist([w[0][0] + t * d[0], w[0][1] + t * d[1]], p)
        })
        .fold(f64::INFINITY, f64::min)
}

pub fn patch(shell: &Shell, role: Role) -> &Patch {
    shell
        .patches
        .iter()
        .find(|p| p.role == role)
        .unwrap_or_else(|| panic!("no patch {role:?}"))
}

pub fn cap(shell: &Shell, role: Role) -> &Cap {
    shell
        .caps
        .iter()
        .find(|c| c.role == role)
        .unwrap_or_else(|| panic!("no plane face {role:?}"))
}

pub fn ends(knots: &[f64]) -> [f64; 2] {
    [knots[0], knots[knots.len() - 1]]
}

/// A point of a plane face's segment, `t` from 0 to 1.
fn segment_point(cap: &Cap, segment: &SegmentGeometry, t: f64) -> Vec3 {
    let p = match segment {
        SegmentGeometry::Line { start, end } => [0, 1].map(|k| start[k] + t * (end[k] - start[k])),
        spline => {
            let (from, to) = bspline_range(spline).unwrap();
            bspline_point(spline, from + t * (to - from)).unwrap()
        }
    };
    add_scaled(add_scaled(cap.origin, cap.x_axis, p[0]), cap.y_axis, p[1])
}

/// Every edge of the shell's faces, as points at even parameters; edges
/// that are one point are left out.
fn edges(shell: &Shell) -> Vec<(Role, Vec<Vec3>)> {
    const PIECES: usize = 12;
    let share = |i: usize| i as f64 / PIECES as f64;
    let mut edges = Vec::new();
    for patch in &shell.patches {
        let ([a, b], [c, d]) = (ends(&patch.u_knots), ends(&patch.v_knots));
        for side in 0..4 {
            let points = (0..=PIECES)
                .map(|i| {
                    let (u, v) = (a + share(i) * (b - a), c + share(i) * (d - c));
                    let [u, v] = [[u, c], [u, d], [a, v], [b, v]][side];
                    patch.eval(u, v)[0]
                })
                .collect();
            edges.push((patch.role, points));
        }
    }
    for cap in &shell.caps {
        for segment in &cap.outline {
            let points = (0..=PIECES)
                .map(|i| segment_point(cap, &segment.geometry, share(i)))
                .collect();
            edges.push((cap.role, points));
        }
    }
    edges.retain(|(_, points): &(Role, Vec<Vec3>)| {
        points.iter().any(|p| distance(*p, points[0]) > 1e-9)
    });
    // A straight edge is one whatever its parameter is.
    for (_, points) in &mut edges {
        let (from, to) = (points[0], points[PIECES]);
        let even: Vec<Vec3> = (0..=PIECES)
            .map(|i| add_scaled(from, sub(to, from), share(i)))
            .collect();
        let length = distance(from, to);
        let beside = |p: &Vec3| norm(cross(sub(*p, from), sub(to, from)));
        if points.iter().all(|p| beside(p) < 1e-9 * length) {
            *points = even;
        }
    }
    edges
}

/// Every edge of the faces is an edge of exactly one other face.
pub fn closes(shell: &Shell) {
    let edges = edges(shell);
    for (i, (role, points)) in edges.iter().enumerate() {
        let same = |other: &[Vec3]| {
            let near = |p: &Vec3, q: &Vec3| distance(*p, *q) < 1e-7;
            points.iter().zip(other).all(|(p, q)| near(p, q))
                || points
                    .iter()
                    .zip(other.iter().rev())
                    .all(|(p, q)| near(p, q))
        };
        let partners: Vec<Role> = edges
            .iter()
            .enumerate()
            .filter(|(j, (_, other))| *j != i && same(other))
            .map(|(_, (role, _))| *role)
            .collect();
        assert_eq!(
            partners.len(),
            1,
            "an edge of {role:?} is one of {partners:?}"
        );
    }
}

/// The volume inside the faces seen from two places, by the midpoints of
/// small pieces. Where the faces do not close the two differ.
pub fn enclosed(shell: &Shell, about: [Vec3; 2]) -> [f64; 2] {
    const ACROSS: usize = 200;
    const OUT: usize = 60;
    let mut volumes = [0.0; 2];
    for patch in &shell.patches {
        let sign = match patch.role {
            Role::Upper(_) | Role::TipUpper | Role::TipSide => -1.0,
            _ => 1.0,
        };
        let ([a, b], [c, d]) = (ends(&patch.u_knots), ends(&patch.v_knots));
        let size = (b - a) * (d - c) / (ACROSS * OUT) as f64;
        for i in 0..ACROSS {
            for j in 0..OUT {
                let u = a + (b - a) * (i as f64 + 0.5) / ACROSS as f64;
                let v = c + (d - c) * (j as f64 + 0.5) / OUT as f64;
                let [at, du, dv] = patch.eval(u, v);
                let normal = cross(du, dv);
                for (volume, about) in volumes.iter_mut().zip(about) {
                    *volume += sign * size * dot(sub(at, about), normal) / 3.0;
                }
            }
        }
    }
    for cap in &shell.caps {
        let points: Vec<Vec3> = cap
            .outline
            .iter()
            .flat_map(|segment| {
                (0..ACROSS).map(|i| segment_point(cap, &segment.geometry, i as f64 / ACROSS as f64))
            })
            .collect();
        // The inner ends look inwards along z.
        let sign = match cap.role {
            Role::Root | Role::Start(_) | Role::TipBase => -1.0,
            _ => 1.0,
        };
        for w in points[1..].windows(2) {
            for (volume, about) in volumes.iter_mut().zip(about) {
                let [p, q, r] = [points[0], w[0], w[1]].map(|p| sub(p, about));
                *volume += sign * dot(p, cross(q, r)) / 6.0;
            }
        }
    }
    volumes
}
