// SPDX-License-Identifier: MIT
//! The folded crease against its closed form (mitcad#6787): an arc of
//! radius 120 folded by 60, 90 and 120 degrees, and a line, an arc and a
//! line; lengths and areas kept within 0.000001 mm.

use super::*;
use crate::ids::{EntityUid, FeatureUid};
use mitcad_vec3::{distance, norm};

const KEPT: f64 = 1e-6;

fn piece(start: [f64; 2], heading: f64, curvature: f64, from: f64, to: f64) -> CreasePiece {
    CreasePiece {
        start,
        heading,
        curvature,
        from,
        to,
        curve: EntityUid(1),
    }
}

fn creased(pieces: Vec<CreasePiece>, degrees: f64, fixed_left: bool) -> CreasedEmbedding {
    let length = pieces.last().unwrap().to;
    CreasedEmbedding {
        fold: FeatureUid(5),
        sketch: FeatureUid(4),
        pieces,
        // A plane of its own, so that no axis hides a mistake.
        front_frame: SketchFrame {
            origin: [3.0, -7.0, 11.0],
            x_axis: [0.6, 0.8, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        front_to_back_sign: MaterialParity::Negative,
        angle: degrees.to_radians(),
        anchor: length / 2.0,
        fixed_left,
        thickness: 1.5,
    }
}

/// An arc of radius 120 over 80 degrees, bending left.
fn arc(degrees: f64) -> CreasedEmbedding {
    creased(
        vec![piece(
            [10.0, 20.0],
            0.3,
            1.0 / 120.0,
            0.0,
            120.0 * 80_f64.to_radians(),
        )],
        degrees,
        true,
    )
}

/// 40 straight, an arc of radius 90 to the right over 50 degrees, 30
/// straight.
fn line_arc_line(degrees: f64) -> CreasedEmbedding {
    let first = piece([0.0, 0.0], -0.2, 0.0, 0.0, 40.0);
    let to = 40.0 + 90.0 * 50_f64.to_radians();
    let second = piece(first.point(40.0), -0.2, -1.0 / 90.0, 40.0, to);
    let third = piece(second.point(to), second.heading_at(to), 0.0, to, to + 30.0);
    creased(vec![first, second, third], degrees, false)
}

/// Simpson's rule over `n` (even) steps.
fn integral(from: f64, to: f64, n: u32, f: impl Fn(f64) -> f64) -> f64 {
    let step = (to - from) / f64::from(n);
    let mut sum = f(from) + f(to);
    for i in 1..n {
        sum += f(from + step * f64::from(i)) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * step / 3.0
}

/// How the middle of the folded sheet moves with the chart's x and y.
fn moved(e: &CreasedEmbedding, p: [f64; 2]) -> [Vec3; 2] {
    let [_, x, y, _] = e.tangent(p).unwrap();
    [x, y]
}

#[test]
fn an_arc_folds_onto_a_circle_of_its_radius_times_the_cosine_of_half_the_angle() {
    for degrees in [60.0_f64, 90.0, 120.0, -90.0] {
        let e = arc(degrees);
        let folded = e.folded();
        let radius = 120.0 * (degrees.abs().to_radians() / 2.0).cos();
        // Every point of the crease on one circle in the crease's plane.
        let bend = &folded.pieces[0];
        assert!((1.0 / bend.curvature - radius).abs() < 1e-9, "{degrees}");
        let centre = bend.centre().unwrap();
        let centre = add_scaled(
            add_scaled(folded.origin, folded.x, centre[0]),
            folded.y,
            centre[1],
        );
        let length = e.length();
        for i in 0..=40 {
            let s = length * f64::from(i) / 40.0;
            let p = e.point(e.chart(s, 0.0), e.thickness / 2.0);
            assert!((distance(p, centre) - radius).abs() < KEPT, "{degrees} {s}");
            assert!(
                dot(sub(p, folded.origin), folded.up).abs() < KEPT,
                "{degrees} {s}"
            );
        }
        // It turns 1 / cos a times as far, so its length is the drawn one.
        let turn = bend.heading_at(length) - bend.heading_at(0.0);
        assert!((turn * radius - length).abs() < KEPT, "{degrees}");
        // The sides meet at the fold angle.
        let up = [1.0, -1.0].map(|side| folded.normal(0, side, 10.0));
        let between = dot(up[0], up[1]).clamp(-1.0, 1.0).acos();
        assert!(
            (between - degrees.abs().to_radians()).abs() < 1e-9,
            "{degrees}"
        );
    }
}

#[test]
fn folding_keeps_lengths_and_areas() {
    let shapes = [60.0, 90.0, 120.0]
        .into_iter()
        .flat_map(|degrees| [arc(degrees), line_arc_line(degrees)]);
    for e in shapes {
        let middle = e.thickness / 2.0;
        let folded = e.folded();
        let length = e.length();
        for d in [-35.0, -10.0, 0.0, 10.0, 35.0] {
            // A line beside the crease, piece by piece: its length in the
            // chart and folded.
            for p in &e.pieces {
                let flat = (p.to - p.from) * (1.0 - p.curvature * d);
                let steps = 400;
                let i = e.piece_at((p.from + p.to) / 2.0);
                let bent = integral(p.from, p.to, steps, |s| {
                    norm(folded.velocity(i, side_of(d), s, d, 0.0, 1.0, 0.0, 0.0))
                });
                assert!((flat - bent).abs() < KEPT, "{} {d}", e.angle);
            }
        }
        // A slanted line across the crease, by its points.
        let (a, b) = (e.chart(0.3 * length, -20.0), e.chart(0.35 * length, 25.0));
        let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        let speed = |t: f64| {
            let [x, y] = moved(&e, at(t));
            let v = add_scaled(scale(x, b[0] - a[0]), y, b[1] - a[1]);
            norm(v)
        };
        let flat = (b[0] - a[0]).hypot(b[1] - a[1]);
        assert!((integral(0.0, 1.0, 200, speed) - flat).abs() < KEPT);
        // And every area: the chart's directions stay at right angles and of
        // length 1, wherever on either side.
        for i in 0..=20 {
            for d in [-40.0, -5.0, 5.0, 40.0] {
                let s = length * (0.01 + 0.98 * f64::from(i) / 20.0);
                let p = e.chart(s, d);
                let [x, y] = moved(&e, p);
                let area = norm(cross(x, y));
                assert!((area - 1.0).abs() < 1e-12, "{s} {d}: {area}");
                assert!(dot(x, y).abs() < 1e-12, "{s} {d}");
                // The middle's points move so: compared with those beside.
                let h = 1e-4;
                let step = sub(
                    e.point([p[0] + h, p[1]], middle),
                    e.point([p[0] - h, p[1]], middle),
                );
                assert!(norm(sub(scale(step, 0.5 / h), x)) < 1e-6, "{s} {d}");
            }
        }
    }
}

#[test]
fn the_middle_of_the_line_and_the_fixed_side_stay() {
    for e in [arc(90.0), line_arc_line(-70.0), line_arc_line(110.0)] {
        let folded = e.folded();
        let back = scale(e.front_frame.normal(), e.front_to_back_sign.sign());
        let middle = e.chart(e.anchor, 0.0);
        let flat = add_scaled(e.front_frame.point(middle), back, e.thickness / 2.0);
        assert!(distance(folded.origin, flat) < 1e-9);
        let side = if e.fixed_left { 1.0 } else { -1.0 };
        // Out along the fixed side's ruling at the middle: where it was
        // drawn, front and back.
        for out in [2.0, 25.0] {
            let p = e.chart(e.anchor, side * out);
            for depth in [0.0, e.thickness] {
                let drawn = add_scaled(e.front_frame.point(p), back, depth);
                assert!(distance(e.point(p, depth), drawn) < 1e-9, "{out} {depth}");
            }
        }
        // The other side has gone towards the back for an angle above 0.
        let p = e.chart(e.anchor, -side * 25.0);
        let rise = dot(sub(e.point(p, 0.0), e.front_frame.point(p)), back);
        assert!((rise - 25.0 * e.angle.sin()).abs() < 2.0 && rise * e.angle > 0.0);
    }
}

#[test]
fn points_of_the_folded_sheet_find_their_place_in_the_blank() {
    for e in [arc(60.0), arc(-120.0), line_arc_line(90.0)] {
        let length = e.length();
        for i in 0..=12 {
            // Past both ends of the line too: the sheet goes on there.
            let s = -8.0 + (length + 16.0) * f64::from(i) / 12.0;
            for d in [-30.0, -6.0, 6.0, 30.0] {
                for depth in [0.0, 0.4, e.thickness] {
                    let p = e.chart(s, d);
                    let (q, found) = e.coordinates(e.point(p, depth)).unwrap();
                    assert!(
                        (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-7 && (depth - found).abs() < 1e-7,
                        "{s} {d} {depth}: {q:?} {found}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_sides_surfaces_meet_over_the_crease() {
    let e = arc(90.0);
    let folded = e.folded();
    // At 90 degrees the joint reaches half the thickness from the line.
    assert!((folded.joint() - e.thickness / 2.0).abs() < 1e-12);
    for h in [-e.thickness / 2.0, 0.2, e.thickness / 2.0] {
        let reach = h * folded.half.tan();
        let left = folded.point(0, 1.0, 30.0, reach, h);
        let right = folded.point(0, -1.0, 30.0, -reach, h);
        let over = folded.crease(0, 30.0, h / folded.half.cos());
        assert!(distance(left, right) < 1e-12 && distance(left, over) < 1e-12);
    }
}

#[test]
fn a_mirrored_sheet_is_the_mirror_image() {
    let e = line_arc_line(75.0);
    let t = Transform::mirror([1.0, 2.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
    let mut image = e.transformed(&t);
    // (The copy turns the material side of a mirrored flat sheet.)
    image.front_to_back_sign = MaterialParity::Positive;
    for (s, d) in [(5.0, 12.0), (60.0, -20.0), (120.0, 30.0)] {
        let p = e.chart(s, d);
        for depth in [0.0, e.thickness] {
            let mirrored = t.apply_point(e.point(p, depth));
            assert!(distance(image.point(p, depth), mirrored) < 1e-9);
        }
    }
    assert!((image.folded().handed() + e.folded().handed()).abs() < 1e-9);
}

#[test]
fn a_line_that_bends_left_runs_on_past_its_ends_as_its_arc() {
    let e = arc(90.0);
    let centre = e.pieces[0].centre().unwrap();
    for s in [-20.0, e.length() + 20.0] {
        let p = e.chart(s, 0.0);
        assert!(((p[0] - centre[0]).hypot(p[1] - centre[1]) - 120.0).abs() < 1e-9);
        let foot = e.foot(e.chart(s, 15.0)).unwrap();
        assert!((foot.s - s).abs() < 1e-9 && (foot.d - 15.0).abs() < 1e-9);
    }
    // A point past the arc's centre is on the ruling from the other side.
    let across = e.chart(e.length() / 2.0, 120.0 + 5.0);
    assert!(e.foot(across).is_none_or(|f| (f.d - 125.0).abs() > 1.0));
}
