// SPDX-License-Identifier: MIT
use super::*;
use crate::toolpath::Move;

/// A part of upright walls whose top runs up and down along X: its
/// corners `[x, z]` from left to right, `wide` along Y from `y`, standing
/// on `floor`.
fn ridge(mesh: &mut TriMesh, top: &[[f64; 2]], y: f64, wide: f64, floor: f64) {
    let mut quad = |p: [P3; 4]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
    };
    let (y0, y1) = (y, y + wide);
    for w in top.windows(2) {
        let ([a, za], [b, zb]) = (w[0], w[1]);
        quad([[a, y0, za], [b, y0, zb], [b, y1, zb], [a, y1, za]]);
        quad([
            [a, y1, floor],
            [b, y1, floor],
            [b, y0, floor],
            [a, y0, floor],
        ]);
        quad([[a, y0, floor], [b, y0, floor], [b, y0, zb], [a, y0, za]]);
        quad([[b, y1, floor], [a, y1, floor], [a, y1, za], [b, y1, zb]]);
    }
    let ([a, za], [b, zb]) = (top[0], top[top.len() - 1]);
    quad([[a, y1, floor], [a, y0, floor], [a, y0, za], [a, y1, za]]);
    quad([[b, y0, floor], [b, y1, floor], [b, y1, zb], [b, y0, zb]]);
}

fn part(top: &[[f64; 2]], wide: f64) -> TriMesh {
    let mut mesh = TriMesh::default();
    ridge(&mut mesh, top, 0.0, wide, -20.0);
    mesh
}

/// A plate with a round hole through it, 40 square, its top at 0.
pub(super) fn drilled(radius: f64, n: usize) -> TriMesh {
    drilled_in(radius, n, &[], |_| 0.0)
}

/// The same with a top as high as `top` says of a place, meshed in `rings`
/// round the hole and from the last on straight to the plate's edges.
fn drilled_in(radius: f64, n: usize, rings: &[f64], top: impl Fn([f64; 2]) -> f64) -> TriMesh {
    let mut mesh = TriMesh::default();
    let mut tri = |p: [P3; 3]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
    };
    let at = |k: usize, r: f64| {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        [r * a.cos(), r * a.sin()]
    };
    let square = |k: usize| {
        let [x, y] = at(k, 1.0);
        let s = 20.0 / x.abs().max(y.abs());
        [x * s, y * s]
    };
    for k in 0..n {
        let (a, b) = (at(k, radius), at(k + 1, radius));
        let (c, d) = (square(k), square(k + 1));
        let up = |p: [f64; 2], z: f64| [p[0], p[1], if z < 0.0 { z } else { top(p) }];
        for t in [[a, d, c], [a, b, d]] {
            tri(t.map(|p| up(p, -10.0)));
        }
        let (mut a1, mut b1) = (a, b);
        for (c1, d1) in rings
            .iter()
            .map(|&r| (at(k, r), at(k + 1, r)))
            .chain([(c, d)])
        {
            tri([a1, c1, d1].map(|p| up(p, 0.0)));
            tri([a1, d1, b1].map(|p| up(p, 0.0)));
            (a1, b1) = (c1, d1);
        }
        for t in [
            [up(a, 0.0), up(b, 0.0), up(b, -10.0)],
            [up(a, 0.0), up(b, -10.0), up(a, -10.0)],
            [up(c, -10.0), up(d, -10.0), up(d, 0.0)],
            [up(c, -10.0), up(d, 0.0), up(c, 0.0)],
        ] {
            tri(t);
        }
    }
    mesh
}

fn mill(angle: f64, diameter: f64, tip: f64) -> Tool {
    Tool {
        number: 1,
        name: "chamfer mill".into(),
        shape: ToolShape::VBit {
            angle,
            tip_diameter: tip,
        },
        diameter,
        flute_length: diameter / 2.0,
        length: 30.0,
        flutes: 2,
        cutting: None,
        shank: None,
    }
}

pub(super) fn op() -> DeburrOp {
    DeburrOp {
        width: 0.5,
        tip_offset: 0.5,
        min_angle: 40.0,
        passes: 1,
        direction: Direction::Climb,
        heights: Heights {
            clearance: 30.0,
            retract: 25.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 8000.0,
            feed: 600.0,
            plunge_feed: 200.0,
            ramp_feed: None,
        },
        picked: None,
        left_out: Vec::new(),
        no_holes: None,
        only: None,
        bottom: None,
        lead: 1.0,
        clearance: 0.0,
        holder: None,
    }
}

fn run(op: &DeburrOp, tool: &Tool, bodies: &TriMesh) -> Deburred {
    deburr(
        op,
        tool,
        DeburrPart {
            bodies,
            others: None,
            fixtures: None,
            stock: None,
        },
    )
    .unwrap()
}

/// The places the tip cuts at, close together: the moves across at the
/// cutting feed.
fn tips(path: &Toolpath) -> Vec<P3> {
    let mut at = [f64::NAN; 3];
    let mut out = Vec::new();
    for m in &path.moves {
        let to = m.to();
        if let Move::Line { feed, .. } = m
            && *feed > 300.0
        {
            let l = dot(sub(to, at), sub(to, at)).sqrt();
            let n = (l / 0.02).ceil().max(1.0) as usize;
            for k in 0..=n {
                out.push(along(at, sub(to, at), k as f64 / n as f64));
            }
        }
        at = to;
    }
    out
}

/// How deep the cone cuts under the place `p` at the most, along the
/// upright: 0 where it passes over it.
fn taken(tips: &[P3], p: P3, half: f64, tip: f64, radius: f64) -> f64 {
    tips.iter()
        .filter_map(|t| {
            let d = (t[0] - p[0]).hypot(t[1] - p[1]);
            (d <= radius).then(|| p[2] - (t[2] + (d - tip).max(0.0) / half.tan()))
        })
        .fold(0.0, f64::max)
}

fn why(d: &Deburred, why: Why) -> Option<Left> {
    d.left.iter().copied().find(|l| l.why == why)
}

#[test]
fn a_block_is_broken_all_round_its_top() {
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 20.0);
    let made = run(&op(), &mill(90.0, 6.0, 0.0), &block);
    assert_eq!(made.chains, 1);
    // 2D Chamfer's place: the tip 1 mm down, 0.5 mm off the edge.
    let t = tips(&made.path);
    let across: Vec<P3> = t.iter().copied().filter(|p| p[2] < 0.0).collect();
    assert!(
        across.iter().all(|p| (p[2] + 1.0).abs() < 1e-6),
        "{across:?}"
    );
    assert!(
        across
            .iter()
            .any(|p| (p[1] + 0.5).abs() < 1e-6 && p[0] > 5.0)
    );
    // 0.5 mm wide on the top and down the wall, no more and no less.
    let deep = |p: P3| taken(&t, p, 45f64.to_radians(), 0.0, 3.0);
    for x in [0.6, 5.0, 20.0, 39.4] {
        assert!(deep([x, 0.51, 0.0]) < 1e-6);
        assert!((deep([x, 0.25, 0.0]) - 0.25).abs() < 1e-3, "{x}");
        assert!(deep([x, 0.0, -0.51]) < 1e-3);
    }
    // The four corners upright, the bottom's edges underneath.
    let upright = why(&made, Why::Upright).unwrap();
    assert!((upright.length - 80.0).abs() < 1e-6 && upright.places == 4);
    let under = why(&made, Why::Underside).unwrap();
    assert!((under.length - 120.0).abs() < 1e-6);
    // Climb: the part on the right of the travel, round it clockwise.
    let turn: f64 = across
        .windows(2)
        .map(|w| (w[0][0] - 20.0) * (w[1][1] - 10.0) - (w[1][0] - 20.0) * (w[0][1] - 10.0))
        .sum();
    assert!(turn < 0.0);
    let other = DeburrOp {
        direction: Direction::Conventional,
        ..op()
    };
    let back = tips(&run(&other, &mill(90.0, 6.0, 0.0), &block).path);
    let turn: f64 = back
        .windows(2)
        .map(|w| (w[0][0] - 20.0) * (w[1][1] - 10.0) - (w[1][0] - 20.0) * (w[0][1] - 10.0))
        .sum();
    assert!(turn > 0.0);
}

/// A wall's top: level pieces and ramps of 6 to 35 degrees that run into
/// each other.
#[test]
fn ramps_and_valleys_are_followed_in_one_cut() {
    let top = [
        [0.0, 21.6],
        [34.0, 18.0],
        [44.0, 11.0],
        [64.0, 7.0],
        [68.0, 7.0],
        [80.0, 15.0],
        [94.0, 9.0],
        [100.0, 9.0],
    ];
    let bar = part(&top, 10.0);
    let made = run(&op(), &mill(90.0, 6.35, 0.0), &bar);
    assert_eq!(made.chains, 1, "{:?}", made.left);
    // The ridge at 80 needs a blunter tool; nothing else is left on top.
    let ridge = made
        .left
        .iter()
        .find(|l| matches!(l.why, Why::Angle(_)))
        .unwrap();
    assert!((ridge.length - 10.0).abs() < 1e-6 && (ridge.at[0] - 80.0).abs() < 1e-6);
    let Why::Angle(Some(angle)) = ridge.why else {
        panic!("{ridge:?}")
    };
    assert!((113.0..135.0).contains(&angle), "{angle}");
    assert!(why(&made, Why::Part).is_none(), "{:?}", made.left);
    // Never wider than asked, and broken all along.
    let t = tips(&made.path);
    let height = |x: f64| {
        let w = top.windows(2).find(|w| x <= w[1][0]).unwrap();
        w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0])
    };
    let deep = |x: f64, y: f64| taken(&t, [x, y, height(x)], 45f64.to_radians(), 0.0, 3.175);
    let mut thin = 0;
    for k in 6..994 {
        let x = f64::from(k) * 0.1;
        assert!(deep(x, 0.52) < 0.005, "wide at {x}: {}", deep(x, 0.52));
        assert!(deep(x, 0.02) > 0.05, "unbroken at {x}");
        if deep(x, 0.45) < 1e-3 {
            thin += 1;
        }
    }
    // Narrower only in the valleys, where the cone bridges them.
    assert!(thin < 60, "{thin}");
    // On the ramps, well away from their ends, the full width.
    for x in [17.0, 39.0, 54.0, 66.0, 74.0, 87.0, 97.0] {
        assert!(deep(x, 0.48) > 1e-3, "narrow at {x}");
    }
}

#[test]
fn a_ramp_steeper_than_the_flank_is_left_with_the_angle_that_does() {
    let bar = part(&[[0.0, 20.0], [20.0, 20.0], [30.0, 5.0], [50.0, 5.0]], 10.0);
    // 56 degrees: a 90 degree tool's flank is less steep, a 60 one's not.
    let made = run(&op(), &mill(90.0, 6.0, 0.0), &bar);
    let steep: Vec<&Left> = made
        .left
        .iter()
        .filter(|l| matches!(l.why, Why::Angle(_)))
        .collect();
    assert_eq!(steep.len(), 1, "{:?}", made.left);
    assert_eq!(steep[0].places, 2);
    assert!(matches!(steep[0].why, Why::Angle(Some(a)) if (55.0..68.0).contains(&a)));
    // The level ones before and after it are broken still.
    let t = tips(&made.path);
    let deep = |p: P3| taken(&t, p, 45f64.to_radians(), 0.0, 3.0);
    assert!(deep([10.0, 0.1, 20.0]) > 0.3 && deep([45.0, 0.1, 5.0]) > 0.3);
    // Neither cuts into the ramp, beyond the break of its upper edge.
    for k in 6..100 {
        let x = 20.0 + f64::from(k) * 0.1;
        assert!(deep([x, 0.5, 20.0 - 1.5 * (x - 20.0)]) < 0.02, "{x}");
    }
    let made = run(&op(), &mill(60.0, 6.0, 0.0), &bar);
    assert_eq!(made.chains, 1);
    // (The edge across the ramp's top is another matter: 56 degrees is
    // less steep than this flank.)
    let over: Vec<&Left> = made
        .left
        .iter()
        .filter(|l| matches!(l.why, Why::Angle(_)))
        .collect();
    assert_eq!(over.len(), 1);
    assert!((over[0].length - 10.0).abs() < 1e-6, "{over:?}");
}

#[test]
fn a_step_against_a_wall_stops_short_of_it() {
    // A low step beside a high one: the low one's edges end at the wall.
    let mut mesh = part(&[[0.0, 0.0], [20.0, 0.0]], 10.0);
    ridge(&mut mesh, &[[20.0, 15.0], [40.0, 15.0]], -5.0, 20.0, -20.0);
    let made = run(&op(), &mill(90.0, 6.0, 0.0), &mesh);
    let t = tips(&made.path);
    let deep = |p: P3| taken(&t, p, 45f64.to_radians(), 0.0, 3.0);
    // Broken from the free end to the tool's radius from the wall.
    assert!(deep([5.0, 0.1, 0.0]) > 0.35 && deep([15.0, 0.1, 0.0]) > 0.35);
    // The wall is not touched below its own edge.
    for k in 0..40 {
        let z = f64::from(k) * 0.35;
        for y in [-4.0, -2.0, -0.5, 0.5, 5.0, 11.0, 13.0] {
            assert!(
                t.iter().all(|c| {
                    let d = (c[0] - 20.0).hypot(c[1] - y);
                    d >= (z - c[2]).clamp(0.0, 3.0) - 0.002 || z < c[2]
                }),
                "{y} {z}"
            );
        }
    }
    let part = why(&made, Why::Part).unwrap();
    // (With the low one's end, against the wall: an edge of this mesh of
    // two bodies.)
    assert!(part.length > 11.0 && part.length < 20.0, "{part:?}");
}

#[test]
fn hole_rims_are_broken_or_left_by_their_size() {
    let plate = drilled(4.0, 48);
    let made = run(&op(), &mill(90.0, 6.0, 0.0), &plate);
    assert_eq!(made.chains, 2, "{:?}", made.left);
    let t = tips(&made.path);
    let rim: Vec<&P3> = t.iter().filter(|p| p[0].hypot(p[1]) < 5.0).collect();
    assert!(rim.iter().any(|p| (p[0].hypot(p[1]) - 3.5).abs() < 0.02));
    let small = DeburrOp {
        no_holes: Some([0.0, 10.0]),
        ..op()
    };
    assert_eq!(run(&small, &mill(90.0, 6.0, 0.0), &plate).chains, 1);
    let only = |only| DeburrOp {
        only: Some(only),
        ..op()
    };
    let made = run(&only(DeburrOnly::Outside), &mill(90.0, 6.0, 0.0), &plate);
    assert_eq!(made.chains, 1);
    assert!(tips(&made.path).iter().all(|p| p[0].hypot(p[1]) > 15.0));
    assert!(why(&made, Why::Upright).is_some());
    // Only the hole's: the plate's own corners are not told either.
    let made = run(&only(DeburrOnly::Holes), &mill(90.0, 6.0, 0.0), &plate);
    // (Its rim at the underside is left, which is not told.)
    let below = |d: &Deburred| d.left.iter().all(|l| l.why == Why::Underside);
    assert!(made.chains == 1 && below(&made), "{:?}", made.left);
    assert!(tips(&made.path).iter().all(|p| p[0].hypot(p[1]) < 5.0));
}

/// A hole's rim is one too where it comes out on a slope or across a round
/// bar; a boss is none.
#[test]
fn hole_rims_on_a_slope_and_on_a_round_bar_are_holes() {
    let slope = |p: [f64; 2]| p[0] * 20f64.to_radians().tan();
    // (Hollow, like a dish.)
    let dish = |p: [f64; 2]| ((p[0] * p[0] + p[1] * p[1]).min(36.0) - 16.0) / 16.0;
    let rings = [4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 5.0, 6.0, 8.0];
    let bar = |p: [f64; 2]| (40.0 * 40.0 - p[1] * p[1]).sqrt() - 40.0;
    let on = |only| DeburrOp { only, ..op() };
    let tool = mill(90.0, 6.0, 0.0);
    // The tip's lowest and highest on the rim: 1 mm under it where it is
    // level, more where the top falls away from the hole and less where it
    // rises.
    for (plate, tip) in [
        (drilled_in(4.0, 48, &[], slope), [-2.64, 0.64]),
        (drilled_in(4.0, 48, &[], |p| bar(p) + 8.0), [6.64, 7.0]),
        (drilled_in(4.0, 48, &rings, dish), [-0.75, -0.75]),
    ] {
        let made = run(&on(Some(DeburrOnly::Holes)), &tool, &plate);
        let below = made.left.iter().all(|l| l.why == Why::Underside);
        assert!(made.chains == 1 && below, "{} {:?}", made.chains, made.left);
        let t = tips(&made.path);
        assert!(t.iter().all(|p| p[0].hypot(p[1]) < 5.5));
        // (Without the way in and out.)
        let cut = t.iter().filter(|p| p[0].hypot(p[1]) > 3.3).map(|p| p[2]);
        let (low, high) = cut.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), z| {
            (l.min(z), h.max(z))
        });
        assert!(
            (low - tip[0]).abs() < 0.03 && (high - tip[1]).abs() < 0.03,
            "{low} {high}"
        );
        let made = run(&on(Some(DeburrOnly::Outside)), &tool, &plate);
        assert!(tips(&made.path).iter().all(|p| p[0].hypot(p[1]) > 15.0));
        let small = DeburrOp {
            no_holes: Some([7.9, 8.1]),
            ..op()
        };
        assert!(
            tips(&run(&small, &tool, &plate).path)
                .iter()
                .all(|p| p[0].hypot(p[1]) > 15.0)
        );
    }
    // A round post's edge is as round, with the part inside.
    let mut post = TriMesh::default();
    for k in 0..48 {
        let at = |k: usize, z: f64| {
            let a = std::f64::consts::TAU * k as f64 / 48.0;
            [4.0 * a.cos(), 4.0 * a.sin(), z]
        };
        let (a, b) = (at(k, 0.0), at(k + 1, 0.0));
        for t in [
            [[0.0; 3], a, b],
            [a, at(k, -10.0), at(k + 1, -10.0)],
            [a, at(k + 1, -10.0), b],
        ] {
            let base = post.vertices.len() as u32;
            post.vertices.extend_from_slice(&t);
            post.triangles.push([base, base + 1, base + 2]);
        }
    }
    let sharp = edges::sharp_edges(&post, 40.0);
    assert_eq!(sharp.len(), 48);
    assert!(edges::round_rims(&sharp, 40.0).iter().all(Option::is_none));
    assert_eq!(run(&on(None), &tool, &post).chains, 1);
    assert_eq!(run(&on(Some(DeburrOnly::Holes)), &tool, &post).chains, 0);
}

#[test]
fn picks_keep_to_their_edges_and_leave_the_others_whole() {
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 20.0);
    let front = vec![[0.0, 0.0, 0.0], [40.0, 0.0, 0.0]];
    let one = DeburrOp {
        picked: Some(vec![front.clone()]),
        ..op()
    };
    let made = run(&one, &mill(90.0, 6.0, 0.0), &block);
    assert_eq!(made.chains, 1);
    let t = tips(&made.path);
    let deep = |p: P3| taken(&t, p, 45f64.to_radians(), 0.0, 3.0);
    assert!(deep([20.0, 0.1, 0.0]) > 0.35 && deep([0.2, 10.0, 0.0]) < 1e-9);
    // The side edges are not nicked where it ends on them.
    for y in [0.55, 0.7, 1.0, 1.5] {
        assert!(deep([0.0, y, 0.0]) < 1e-6 && deep([40.0, y, 0.0]) < 1e-6);
    }
    let rest = DeburrOp {
        left_out: vec![front],
        ..op()
    };
    let t = tips(&run(&rest, &mill(90.0, 6.0, 0.0), &block).path);
    let deep = |p: P3| taken(&t, p, 45f64.to_radians(), 0.0, 3.0);
    assert!(deep([20.0, 0.1, 0.0]) < 1e-6 && deep([20.0, 19.9, 0.0]) > 0.35);
}

#[test]
fn a_vise_jaw_and_the_holder_are_kept_clear_of() {
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 20.0);
    // A jaw along the front, 3 mm under the top; and one over it at one end.
    let mut jaw = TriMesh::default();
    ridge(&mut jaw, &[[-10.0, -3.0], [50.0, -3.0]], -15.0, 15.0, -40.0);
    ridge(&mut jaw, &[[25.0, 5.0], [50.0, 5.0]], -15.0, 14.0, -40.0);
    let made = deburr(
        &op(),
        &mill(90.0, 6.0, 0.0),
        DeburrPart {
            bodies: &block,
            others: None,
            fixtures: Some(&jaw),
            stock: None,
        },
    )
    .unwrap();
    let left = why(&made, Why::Fixture).unwrap();
    assert!(left.length > 14.0 && left.length < 22.0, "{left:?}");
    // The jaw's end wall starts at 25; the shank stays off it.
    let t = tips(&made.path);
    assert!(t.iter().all(|p| p[1] > 2.0 || p[0] <= 22.01));
    // A holder too low for a high step.
    let mut mesh = part(&[[0.0, 0.0], [20.0, 0.0]], 10.0);
    ridge(&mut mesh, &[[20.0, 20.0], [40.0, 20.0]], 0.0, 10.0, -20.0);
    let held = DeburrOp {
        holder: Some(DeburrHolder {
            cylinders: vec![[10.0, 15.0]],
        }),
        ..op()
    };
    let made = run(&held, &mill(90.0, 6.0, 0.0), &mesh);
    let left = why(&made, Why::Holder).unwrap();
    assert!(left.length > 10.0, "{left:?}");
    assert!(tips(&made.path).iter().all(|p| p[2] > 0.0 || p[0] <= 10.01),);
}

#[test]
fn passes_grow_to_the_width_and_refusals_are_in_words() {
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 20.0);
    let two = DeburrOp {
        passes: 2,
        width: 1.0,
        ..op()
    };
    let mut heights: Vec<i64> = tips(&run(&two, &mill(90.0, 6.0, 0.0), &block).path)
        .iter()
        .map(|p| (p[2] * 1000.0).round() as i64)
        .filter(|z| *z < 0)
        .collect();
    heights.dedup();
    assert_eq!(heights, [-1000, -1500]);
    // A flat tip runs beside the edge by its radius.
    let made = run(&op(), &mill(90.0, 6.0, 1.0), &block);
    assert!(tips(&made.path).iter().any(|p| (p[1] + 1.0).abs() < 1e-6));
    let on = DeburrPart {
        bodies: &block,
        others: None,
        fixtures: None,
        stock: None,
    };
    let wide = DeburrOp { width: 4.0, ..op() };
    let e = deburr(&wide, &mill(90.0, 6.0, 0.0), on).unwrap_err();
    assert!(e.message.contains("wider than the chamfer mill"), "{e:?}");
    let mut flat = mill(90.0, 6.0, 0.0);
    flat.shape = ToolShape::FlatEndMill;
    let e = deburr(&op(), &flat, on).unwrap_err();
    assert!(e.message.contains("needs a chamfer mill"), "{e:?}");
}

fn ball(diameter: f64) -> Tool {
    Tool {
        name: "ball".into(),
        shape: ToolShape::BallEndMill,
        flute_length: 2.0 * diameter,
        ..mill(90.0, diameter, 0.0)
    }
}

/// How deep a ball cuts under the place `p` at the most, along the upright.
fn scooped(tips: &[P3], p: P3, radius: f64) -> f64 {
    tips.iter()
        .filter_map(|t| {
            let d = (t[0] - p[0]).hypot(t[1] - p[1]);
            (d <= radius).then(|| p[2] - (t[2] + radius - (radius * radius - d * d).sqrt()))
        })
        .fold(0.0, f64::max)
}

#[test]
fn a_ball_breaks_a_square_corner_as_wide_as_a_cone() {
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 30.0);
    let made = run(&op(), &ball(6.0), &block);
    assert_eq!(made.chains, 1, "{:?}", made.left);
    assert_eq!(why(&made, Why::Upright).unwrap().places, 4);
    let t = tips(&made.path);
    for (p, inward) in [
        ([20.0, 0.0], [0.0, 1.0]),
        ([20.0, 30.0], [0.0, -1.0]),
        ([0.0, 15.0], [1.0, 0.0]),
        ([40.0, 15.0], [-1.0, 0.0]),
    ] {
        let deep = |by: f64| {
            let at = [p[0] + inward[0] * by, p[1] + inward[1] * by, 0.0];
            scooped(&t, at, 3.0)
        };
        assert!((0.44..0.505).contains(&deep(0.0)), "{p:?}: {}", deep(0.0));
        // (The ball lies on both sides of the break, hollow between them:
        // 0.5² / 8 over the radius, 0.021 mm, square to it.)
        assert!((0.26..0.281).contains(&deep(0.25)), "{}", deep(0.25));
        assert!(deep(0.52) < 0.005, "{}", deep(0.52));
    }
}

/// Ramps with a ridge between two of them that no usual chamfer mill breaks,
/// and one steeper than a 90 degree one's side.
#[test]
fn a_ball_breaks_ridges_and_steep_ramps_too() {
    let top = [
        [0.0, 21.6],
        [34.0, 18.0],
        [44.0, 11.0],
        [64.0, 7.0],
        [68.0, 7.0],
        [80.0, 15.0],
        [94.0, 9.0],
        [104.0, -6.0],
        [115.0, -6.0],
    ];
    let bar = part(&top, 10.0);
    let made = run(&op(), &ball(6.0), &bar);
    assert!(
        !made.left.iter().any(|l| matches!(l.why, Why::Angle(_))),
        "{:?}",
        made.left
    );
    let t = tips(&made.path);
    let height = |x: f64| {
        let w = top.windows(2).find(|w| x <= w[1][0]).unwrap();
        w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0])
    };
    let deep = |x: f64, y: f64| scooped(&t, [x, y, height(x)], 3.0);
    // Along the walls: broken all along, and no wider than asked but where
    // the edge across a ridge is broken as well.
    let across = |x: f64| [80.0, 94.0].iter().any(|r| (x - r).abs() < 1.2);
    for k in 6..1144 {
        let x = f64::from(k) * 0.1;
        assert!(deep(x, 0.02) > 0.02, "unbroken at {x}: {}", deep(x, 0.02));
        if !across(x) {
            assert!(deep(x, 0.52) < 0.01, "wide at {x}: {}", deep(x, 0.52));
        }
    }
    // The ridge at 80, 57 degrees of turn: broken in the middle too, and
    // half a millimetre from it on either side nothing.
    assert!(deep(80.0, 5.0) > 0.1, "{}", deep(80.0, 5.0));
    assert!(deep(79.4, 5.0) < 0.01 && deep(80.6, 5.0) < 0.01);
}

/// The same slope on both sides: the ball runs right over the edge, and
/// each pass goes deeper.
#[test]
fn a_ball_runs_over_a_roof_s_ridge_pass_by_pass() {
    let roof = part(&[[0.0, 0.0], [20.0, 12.0], [40.0, 0.0]], 30.0);
    let mut two = op();
    two.passes = 2;
    let made = run(&two, &ball(6.0), &roof);
    let over: Vec<P3> = tips(&made.path)
        .into_iter()
        .filter(|t| (t[0] - 20.0).abs() < 1e-6 && (5.0..25.0).contains(&t[1]))
        .collect();
    let mut deep: Vec<i64> = over
        .iter()
        .map(|t| ((12.0 - t[2]) * 1e3).round() as i64)
        .collect();
    deep.dedup();
    // A break 0.25 wide on slopes of 31 degrees lies 0.075 under the edge,
    // one of 0.5 mm 0.15; the ball lies on its two sides, 0.003 and 0.01
    // deeper between them.
    assert_eq!(deep, [78, 160], "{:?}", made.left);
    // On a square corner the first pass is the narrower break, too.
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 30.0);
    let mut first = op();
    first.width = 0.25;
    let narrow = tips(&run(&first, &ball(6.0), &block).path);
    let both = tips(&run(&two, &ball(6.0), &block).path);
    let depth = |t: &[P3]| scooped(t, [20.0, 0.0, 0.0], 3.0);
    let half: Vec<P3> = both[..both.len() / 2].to_vec();
    assert!((depth(&narrow) - depth(&half)).abs() < 1e-3);
    assert!((0.44..0.505).contains(&depth(&both)));
}

/// A ring with a roof on it, its ridge a circle of 15 mm radius: one cut
/// all the way round, though the mesh's edges run either way.
#[test]
fn a_ball_goes_round_a_curved_ridge_in_one_cut() {
    let mut mesh = TriMesh::default();
    let n = 48;
    let at = |k: usize, r: f64, z: f64| {
        let a = std::f64::consts::TAU * (k % n) as f64 / n as f64;
        [r * a.cos(), r * a.sin(), z]
    };
    let mut quad = |p: [P3; 4]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
    };
    for k in 0..n {
        let around = |r: f64, z: f64, s: f64, w: f64| {
            [at(k, r, z), at(k, s, w), at(k + 1, s, w), at(k + 1, r, z)]
        };
        let mut sides = vec![
            around(15.0, 5.0, 20.0, 0.0),
            around(10.0, 0.0, 15.0, 5.0),
            around(20.0, 0.0, 20.0, -10.0),
            around(20.0, -10.0, 10.0, -10.0),
            around(10.0, -10.0, 10.0, 0.0),
        ];
        // The ridge's edge is first seen from one side, then the other.
        if k % 3 == 1 {
            sides.swap(0, 1);
        }
        sides.into_iter().for_each(&mut quad);
    }
    let made = run(&op(), &ball(6.0), &mesh);
    // The ridge, and the edges of the walls inside and outside.
    assert_eq!(made.chains, 3, "{:?}", made.left);
    let top: Vec<P3> = tips(&made.path)
        .into_iter()
        .filter(|t| t[2] > 4.0)
        .collect();
    for k in 0..n {
        let p = at(k, 15.0, 5.0);
        assert!(
            top.iter().any(|t| (t[0] - p[0]).hypot(t[1] - p[1]) < 0.02),
            "{k}"
        );
    }
}

/// The faces turn by 60 degrees, the break lies nearer the slope: as wide
/// as asked on both.
#[test]
fn a_ball_breaks_an_uneven_edge_to_the_same_width_on_both_faces() {
    // The slope falls by 60 degrees from the flat top at x = 20.
    let down = 60f64.to_radians().tan();
    let bar = part(&[[0.0, 0.0], [20.0, 0.0], [28.0, -8.0 * down]], 30.0);
    let mut fine = op();
    fine.min_angle = 30.0;
    let t = tips(&run(&fine, &ball(6.0), &bar).path);
    let cut = |x: f64| scooped(&t, [x, 15.0, -(x - 20.0).max(0.0) * down], 3.0);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..2000 {
        let x = 19.0 + f64::from(k) * 1e-3;
        if cut(x) > 1e-4 {
            lo = lo.min(x);
            hi = hi.max(x);
        }
    }
    assert!((hi - lo - 0.5).abs() < 0.01, "{lo} to {hi}");
    assert!(cut(20.0) > 0.05 && lo < 19.95 && hi > 20.05, "{lo} to {hi}");
}

#[test]
fn a_ball_goes_round_a_hole_and_leaves_one_it_does_not_fit() {
    let made = run(&op(), &ball(4.0), &drilled(5.0, 72));
    let t = tips(&made.path);
    for k in 0..36 {
        let a = std::f64::consts::TAU * (f64::from(k) + 0.5) / 36.0;
        let at = |r: f64| [r * a.cos(), r * a.sin(), 0.0];
        assert!(scooped(&t, at(5.01), 2.0) > 0.4, "{k}");
        assert!(scooped(&t, at(5.53), 2.0) < 0.01, "{k}");
    }
    // A hole it does not go into is left whole.
    let made = run(&op(), &ball(6.0), &drilled(1.5, 48));
    let t = tips(&made.path);
    for k in 0..12 {
        let a = std::f64::consts::TAU * f64::from(k) / 12.0;
        assert!(
            scooped(&t, [2.1 * a.cos(), 2.1 * a.sin(), 0.0], 3.0) < 0.01,
            "{k}"
        );
    }
    let small = deburr(
        &op(),
        &ball(0.5),
        DeburrPart {
            bodies: &drilled(5.0, 72),
            others: None,
            fixtures: None,
            stock: None,
        },
    )
    .unwrap_err();
    assert!(small.message.contains("too wide for a ball"), "{small:?}");
}

/// A part from an STL file (`DEBURR_STL`), its cut written to
/// `DEBURR_OUT`: for looking at real parts by hand.
#[test]
#[ignore = "needs DEBURR_STL"]
fn a_part_from_a_file() {
    let data = std::fs::read(std::env::var("DEBURR_STL").unwrap()).unwrap();
    let f = |at: usize| f64::from(f32::from_le_bytes(data[at..at + 4].try_into().unwrap()));
    let n = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
    let mut mesh = TriMesh::default();
    for i in 0..n {
        let at = 84 + i * 50 + 12;
        for k in 0..3 {
            mesh.vertices
                .push(std::array::from_fn(|c| f(at + k * 12 + c * 4)));
        }
        let b = (i * 3) as u32;
        mesh.triangles.push([b, b + 1, b + 2]);
    }
    let top = mesh.vertices.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
    let number =
        |name: &str, or: f64| std::env::var(name).map_or(or, |v| v.parse::<f64>().unwrap());
    let made = run(
        &DeburrOp {
            heights: Heights {
                clearance: top + 15.0,
                retract: top + 5.0,
                feed: None,
            },
            width: number("DEBURR_WIDTH", 0.5),
            ..op()
        },
        &mill(
            number("DEBURR_ANGLE", 90.0),
            number("DEBURR_DIA", 6.35),
            0.0,
        ),
        &mesh,
    );
    println!("chains {} length {:.1}", made.chains, made.length);
    for l in &made.left {
        println!("left {l:?}");
    }
    let out = serde_json::to_string(&made).unwrap();
    std::fs::write(std::env::var("DEBURR_OUT").unwrap(), out).unwrap();
}

/// A ledge 20 mm down beside a wall: a 2 mm ball goes along its edge, its
/// 6 mm shank only where it stays over the wall.
#[test]
fn a_shank_wider_than_the_cutter_keeps_off_a_wall() {
    // The wall on the left, the ledge 2 mm wide before it.
    let mut mesh = part(&[[0.0, 0.0], [20.0, 0.0]], 40.0);
    ridge(&mut mesh, &[[20.0, -20.0], [22.0, -20.0]], 0.0, 40.0, -40.0);
    let mut tool = ball(2.0);
    tool.flute_length = 4.0;
    // Only the ledge's long edge, whose break lies 20 mm under the wall.
    let along = DeburrOp {
        picked: Some(vec![vec![[22.0, 0.0, -20.0], [22.0, 40.0, -20.0]]]),
        ..op()
    };
    let made = run(&along, &tool, &mesh);
    assert!(made.length > 30.0, "{:?}", made.left);
    tool.shank = Some(crate::tool::Shank {
        diameter: 6.0,
        neck: None,
    });
    let made = run(&along, &tool, &mesh);
    let left = why(&made, Why::Shank).unwrap();
    assert!(left.length > 30.0, "{:?}", made.left);
    assert!(tips(&made.path).iter().all(|p| p[0] > 23.0), "{made:?}");
    // A neck longer than the wall is high.
    tool.shank = Some(crate::tool::Shank {
        diameter: 6.0,
        neck: Some([1.8, 20.0]),
    });
    let made = run(&along, &tool, &mesh);
    assert!(why(&made, Why::Shank).is_none() && made.length > 30.0);
}

/// A floor 0.7 mm under the top holds the tip 0.3 mm up: a break of 0.2 mm
/// instead of 0.5, which is cut and told. The floor may be another body,
/// whose own edges are left.
#[test]
fn a_break_much_narrower_than_asked_is_told() {
    let step = part(&[[0.0, 0.0], [20.0, 0.0]], 10.0);
    let tool = mill(90.0, 6.0, 0.0);
    assert!(why(&run(&op(), &tool, &step), Why::Narrow).is_none());
    let mut floor = TriMesh::default();
    ridge(
        &mut floor,
        &[[-20.0, -0.7], [40.0, -0.7]],
        -20.0,
        50.0,
        -20.0,
    );
    let made = deburr(
        &op(),
        &tool,
        DeburrPart {
            bodies: &step,
            others: Some(&floor),
            fixtures: None,
            stock: None,
        },
    )
    .unwrap();
    assert_eq!(made.chains, 1);
    let narrow = why(&made, Why::Narrow).unwrap();
    assert!((55.0..70.0).contains(&narrow.length), "{narrow:?}");
    assert!(why(&made, Why::Part).is_none(), "{:?}", made.left);
    let cut = tips(&made.path);
    assert!(cut.iter().all(|p| p[2] > -0.7 - 1e-6));
    assert!(cut.iter().any(|p| (p[2] + 0.7).abs() < 1e-6));
}

/// Stock beside the edges that nothing has cut, or more than a break of it
/// on top, is told by its length along the path; a finishing's 0.2 mm is not.
#[test]
fn stock_left_over_the_edges_is_measured() {
    use crate::stock::{Grid, HeightMap};
    let block = part(&[[0.0, 0.0], [40.0, 0.0]], 20.0);
    let tool = mill(90.0, 6.0, 0.0);
    let path = run(&op(), &tool, &block).path;
    let on = DeburrPart {
        bodies: &block,
        others: None,
        fixtures: None,
        stock: None,
    };
    let along = |beside: f64, top: f64| {
        let grid = Grid::covering([-beside, -beside], [40.0 + beside, 20.0 + beside], 0.2);
        let stock = HeightMap::flat(grid, -20.0, top);
        deburr_uncovered(&op(), &tool, on, &stock, &path).unwrap()
    };
    assert_eq!(along(0.0, 0.0), 0.0);
    assert_eq!(along(0.2, 0.2), 0.0);
    assert!(along(5.0, 0.0) > 115.0);
    assert!(along(0.0, 1.0) > 115.0);
}
