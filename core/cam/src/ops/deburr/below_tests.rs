// SPDX-License-Identifier: MIT
use super::tests::{drilled, op};
use super::*;
use crate::program::{Program, ProgramOp};
use crate::stock::{Cutter, Grid, HeightMap, simulate};
use crate::tool::Stem;
use crate::toolpath::Move;

/// The lollipop most tests cut with: head 8, neck 4, shank 8.
fn lollipop(neck_length: f64) -> Tool {
    Tool {
        number: 1,
        name: "lollipop".into(),
        shape: ToolShape::Lollipop {
            stem: Stem {
                neck_diameter: 4.0,
                neck_length,
                shank_diameter: 8.0,
            },
        },
        diameter: 8.0,
        flute_length: 8.0,
        length: 60.0,
        flutes: 4,
        cutting: None,
        shank: None,
    }
}

/// A 45 degree back chamfer cutter: head 6, 1.5 high, on a neck of 3.
fn back_chamfer() -> Tool {
    Tool {
        shape: ToolShape::Dovetail {
            angle: 45.0,
            stem: Stem {
                neck_diameter: 3.0,
                neck_length: 20.0,
                shank_diameter: 6.0,
            },
        },
        diameter: 6.0,
        flute_length: 1.5,
        ..lollipop(20.0)
    }
}

fn holes_only() -> DeburrOp {
    DeburrOp {
        only: Some(DeburrOnly::Holes),
        ..op()
    }
}

/// A box as a mesh facing out.
fn block(min: P3, max: P3) -> TriMesh {
    let v = |k: usize| -> P3 {
        [
            if k & 1 == 0 { min[0] } else { max[0] },
            if k & 2 == 0 { min[1] } else { max[1] },
            if k & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    TriMesh {
        vertices: (0..8).map(v).collect(),
        triangles: [
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ]
        .into(),
    }
}

/// Both meshes, the second moved by `d`.
fn both(a: &TriMesh, b: &TriMesh, d: P3) -> TriMesh {
    let mut out = a.clone();
    let base = out.vertices.len() as u32;
    out.vertices
        .extend(b.vertices.iter().map(|p| along(*p, d, 1.0)));
    out.triangles
        .extend(b.triangles.iter().map(|t| t.map(|i| i + base)));
    out
}

fn on<'a>(bodies: &'a TriMesh) -> DeburrPart<'a> {
    DeburrPart {
        bodies,
        others: None,
        fixtures: None,
        stock: None,
    }
}

/// Why edges were left, but for those that face up: they are not this
/// tool's to break.
fn whys(found: &Deburred) -> Vec<Why> {
    let whys = found.left.iter().map(|l| l.why);
    whys.filter(|w| *w != Why::Underside).collect()
}

/// Nothing but straight up and down at a feed, and across at the clearance
/// height only.
fn only_feeds_below_the_top(found: &Deburred, clearance: f64) {
    let mut at: Option<P3> = None;
    for m in &found.path.moves {
        let to = m.to();
        if let (Move::Rapid { .. }, Some(from)) = (m, at) {
            assert!(to[2] >= 0.0 && from[2] >= 0.0, "a rapid to {to:?}");
            let across = (to[0] - from[0]).hypot(to[1] - from[1]) > 1e-9;
            assert!(!across || from[2].min(to[2]) >= clearance - 1e-9);
        }
        at = Some(to);
    }
}

#[test]
fn a_lollipop_breaks_the_lower_rim_of_a_hole() {
    let part = drilled(6.0, 72);
    let op = holes_only();
    let found = deburr(&op, &lollipop(20.0), on(&part)).unwrap();
    assert_eq!((found.chains, found.ways.len()), (1, 1), "{:?}", found.left);
    let way = found.ways[0];
    assert!((way.hole.unwrap() - 12.0).abs() < 0.01);
    assert_eq!((way.first, way.end), (0, found.path.moves.len()));
    only_feeds_below_the_top(&found, op.heights.clearance);
    // Down the middle, and up it again to the clearance height.
    let moves = &found.path.moves;
    assert_eq!(moves[0].to(), [0.0, 0.0, op.heights.clearance]);
    assert_eq!(moves.last().unwrap().to(), [0.0, 0.0, op.heights.clearance]);
    let down = moves.iter().map(|m| m.to()).find(|p| p[2] < 0.0).unwrap();
    assert!(down[0].hypot(down[1]) < 1e-9);
    // Out, round and back in arcs at one height, counter-clockwise: a climb
    // cut.
    let arcs: Vec<(P3, [f64; 2])> = moves
        .iter()
        .filter_map(|m| match *m {
            Move::Arc {
                to, center, ccw, ..
            } => {
                assert!(ccw);
                Some((to, center))
            }
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 5);
    let tip = way.lowest;
    assert!(arcs.iter().all(|(to, _)| (to[2] - tip).abs() < 1e-9));
    // 6.6 mm under the part; the ball breaks 0.5 mm of the underside and
    // 0.5 mm of the wall.
    assert!((tip + 16.57).abs() < 0.03, "{tip}");
    let axis = arcs[0].0[0].hypot(arcs[0].0[1]);
    let middle = tip + 4.0;
    let wide = axis + (16.0 - (middle + 10.0).powi(2)).sqrt() - 6.0;
    let high = middle + (16.0 - (6.0 - axis).powi(2)).sqrt() + 10.0;
    assert!((0.42..0.52).contains(&wide), "{wide}");
    assert!((0.42..0.52).contains(&high), "{high}");
}

#[test]
fn conventional_runs_the_other_way_round() {
    let op = DeburrOp {
        direction: Direction::Conventional,
        ..holes_only()
    };
    let found = deburr(&op, &lollipop(20.0), on(&drilled(6.0, 72))).unwrap();
    let mut arcs = 0;
    for m in &found.path.moves {
        if let Move::Arc { ccw, .. } = m {
            assert!(!ccw);
            arcs += 1;
        }
    }
    assert_eq!(arcs, 5);
    // The last arc comes back to the middle.
    let up = found.path.moves[found.path.moves.len() - 2].to();
    assert!(up[0].hypot(up[1]) < 1e-9);
}

#[test]
fn passes_go_down_the_hole_once() {
    let op = DeburrOp {
        passes: 3,
        ..holes_only()
    };
    let found = deburr(&op, &lollipop(20.0), on(&drilled(6.0, 72))).unwrap();
    let moves = &found.path.moves;
    let rapids = moves.iter().filter(|m| matches!(m, Move::Rapid { .. }));
    assert_eq!(rapids.count(), 3);
    let arcs = moves.iter().filter(|m| matches!(m, Move::Arc { .. }));
    assert_eq!(arcs.count(), 15);
}

#[test]
fn a_hole_the_head_does_not_go_through_is_left() {
    for (radius, goes) in [(4.0, false), (4.1, false), (4.25, true), (4.5, true)] {
        let found = deburr(&holes_only(), &lollipop(20.0), on(&drilled(radius, 180))).unwrap();
        assert_eq!(!found.path.moves.is_empty(), goes, "{radius}");
        let why = if goes { vec![] } else { vec![Why::Head] };
        assert_eq!(whys(&found), why, "{radius}");
    }
}

#[test]
fn a_short_neck_keeps_the_shank_out_of_the_hole() {
    let part = drilled(6.0, 72);
    let found = deburr(&holes_only(), &lollipop(5.0), on(&part)).unwrap();
    assert!(found.path.moves.is_empty());
    let [Why::ShortNeck(needs)] = whys(&found)[..] else {
        panic!("{:?}", found.left);
    };
    assert!((9.0..=10.0).contains(&needs), "{needs}");
    // The length told is the edge's, not the axis's.
    let left = found.left.iter().find(|l| l.why != Why::Underside).unwrap();
    assert!((left.length - 37.7).abs() < 0.3, "{}", left.length);
    // A neck that long does it, half a millimetre less does not.
    let long = deburr(&holes_only(), &lollipop(needs), on(&part)).unwrap();
    assert_eq!(whys(&long), []);
    let less = deburr(&holes_only(), &lollipop(needs - 0.5), on(&part)).unwrap();
    assert_eq!(whys(&less), [Why::ShortNeck(needs)]);
}

#[test]
fn a_thick_neck_does_not_reach_under_the_edge() {
    let mut tool = lollipop(20.0);
    tool.shape = ToolShape::Lollipop {
        stem: Stem {
            neck_diameter: 5.7,
            neck_length: 20.0,
            shank_diameter: 8.0,
        },
    };
    let found = deburr(&holes_only(), &tool, on(&drilled(6.0, 72))).unwrap();
    assert!(found.path.moves.is_empty());
    assert_eq!(whys(&found), [Why::Neck]);
}

#[test]
fn stock_under_the_edge_leaves_it() {
    let part = drilled(6.0, 72);
    for (bottom, open) in [(-10.0, true), (-10.05, true), (-12.0, false)] {
        let stock = block([-22.0, -22.0, bottom], [22.0, 22.0, 1.0]);
        let part = DeburrPart {
            stock: Some(&stock),
            ..on(&part)
        };
        let found = deburr(&holes_only(), &lollipop(20.0), part).unwrap();
        let why = if open { vec![] } else { vec![Why::Stock] };
        assert_eq!(whys(&found), why, "{bottom}");
    }
    // The finished part as the stock.
    let itself = DeburrPart {
        stock: Some(&part),
        ..on(&part)
    };
    let found = deburr(&holes_only(), &lollipop(20.0), itself).unwrap();
    assert_eq!(whys(&found), []);
}

#[test]
fn a_fixture_under_the_hole_leaves_it_one_lower_down_does_not() {
    let part = drilled(6.0, 72);
    for (top, clear) in [(-12.0, false), (-16.0, false), (-18.0, true), (-30.0, true)] {
        let table = block([-50.0, -50.0, -60.0], [50.0, 50.0, top]);
        let part = DeburrPart {
            fixtures: Some(&table),
            ..on(&part)
        };
        let op = DeburrOp {
            clearance: 1.0,
            ..holes_only()
        };
        let found = deburr(&op, &lollipop(20.0), part).unwrap();
        let why = if clear { vec![] } else { vec![Why::Fixture] };
        assert_eq!(whys(&found), why, "{top}");
    }
}

#[test]
fn another_body_under_the_hole_leaves_it_one_lower_down_does_not() {
    let part = drilled(6.0, 72);
    for (top, clear) in [(-12.0, false), (-16.0, false), (-18.0, true), (-30.0, true)] {
        let other = block([-50.0, -50.0, -60.0], [50.0, 50.0, top]);
        let part = DeburrPart {
            others: Some(&other),
            ..on(&part)
        };
        let found = deburr(&holes_only(), &lollipop(20.0), part).unwrap();
        let why = if clear { vec![] } else { vec![Why::Part] };
        assert_eq!(whys(&found), why, "{top}");
        assert_eq!(found.ways.is_empty(), !clear, "{top}");
    }
    // One over the hole, too: the tool does not go down through it.
    let lid = block([-15.0, -15.0, 0.5], [15.0, 15.0, 1.0]);
    let part = DeburrPart {
        others: Some(&lid),
        ..on(&part)
    };
    let found = deburr(&holes_only(), &lollipop(20.0), part).unwrap();
    assert!(found.path.moves.is_empty());
    assert_eq!(whys(&found), [Why::Neck]);
}

/// A pin of another body stands where only the half circle back to the
/// middle of the hole comes by: the one out runs on the other side.
#[test]
fn the_way_back_to_the_middle_is_looked_at_too() {
    let part = drilled(15.0, 144);
    for (x, clear) in [(6.2, false), (-6.2, true)] {
        let pin = block([x - 0.3, 3.2, -60.0], [x + 0.3, 3.8, -10.5]);
        let part = DeburrPart {
            others: Some(&pin),
            ..on(&part)
        };
        let found = deburr(&holes_only(), &lollipop(20.0), part).unwrap();
        let why = if clear { vec![] } else { vec![Why::Part] };
        assert_eq!(whys(&found), why, "{x}");
        assert_eq!(found.ways.is_empty(), !clear, "{x}");
    }
}

/// Whenever Cancel is pressed the planning is refused, never half done.
#[test]
fn a_cancel_stops_it_at_every_question() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let part = drilled(6.0, 72);
    let from = |pressed: usize| {
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = asked.clone();
        let _stop = crate::stop::stop_when(Some(Arc::new(move || {
            counted.fetch_add(1, Ordering::Relaxed) >= pressed
        })));
        let found = deburr(&holes_only(), &lollipop(20.0), on(&part));
        (found.is_ok(), asked.load(Ordering::Relaxed))
    };
    let (done, times) = from(usize::MAX);
    assert!(done && times >= 3, "asked {times} times");
    for pressed in 0..times {
        assert!(!from(pressed).0, "pressed at {pressed}");
    }
}

#[test]
fn the_bottom_height_holds_the_tip() {
    for (bottom, clear) in [(-16.0, false), (-17.0, true)] {
        let op = DeburrOp {
            bottom: Some(bottom),
            ..holes_only()
        };
        let found = deburr(&op, &lollipop(20.0), on(&drilled(6.0, 72))).unwrap();
        let why = if clear { vec![] } else { vec![Why::Below] };
        assert_eq!(whys(&found), why, "{bottom}");
    }
}

#[test]
fn both_ears_of_a_fork_are_broken() {
    let ear = drilled(6.0, 72);
    let fork = both(&ear, &ear, [0.0, 0.0, -40.0]);
    let found = deburr(&holes_only(), &lollipop(49.5), on(&fork)).unwrap();
    let mut lowest: Vec<f64> = found.ways.iter().map(|w| w.lowest).collect();
    lowest.sort_by(f64::total_cmp);
    assert_eq!(lowest.len(), 2, "{:?}", found.left);
    assert!((lowest[1] + 16.57).abs() < 0.03 && (lowest[0] + 56.57).abs() < 0.03);
    // A neck for one ear only: the lower one is left.
    let one = deburr(&holes_only(), &lollipop(20.0), on(&fork)).unwrap();
    assert_eq!(one.ways.len(), 1);
    assert!(matches!(whys(&one)[..], [Why::ShortNeck(_)]));
}

#[test]
fn a_back_chamfer_cutter_breaks_flat() {
    let part = drilled(6.0, 72);
    let found = deburr(&holes_only(), &back_chamfer(), on(&part)).unwrap();
    assert_eq!(whys(&found), []);
    let way = found.ways[0];
    let axis = way.max[0];
    // Its side lies on the break: at the underside 0.5 mm outside the hole.
    let up = -10.0 - way.lowest;
    assert!((axis + 3.0 - up - 6.5).abs() < 0.02, "{axis} {up}");
    // The neck keeps off the wall.
    assert!(6.0 - axis - 1.5 >= 0.2, "{axis}");
}

/// How far out of a hole of `radius` through a plate from 0 down to -10 the
/// tool reaches anywhere on its way, and how far up from the plate's
/// underside: head, neck and shank.
fn digs(found: &Deburred, tool: &Tool, radius: f64) -> [f64; 2] {
    let head = tool.undercut().unwrap();
    let wide = |h: f64| {
        if h < 0.0 {
            0.0
        } else if h < head.neck_from {
            match head.side {
                None => (head.radius.powi(2) - (h - head.radius).powi(2))
                    .max(0.0)
                    .sqrt(),
                Some(side) => head.radius - h / side.tan(),
            }
        } else if h < head.shank_from {
            head.neck
        } else {
            head.shank
        }
    };
    let mut out = [0.0_f64; 2];
    let mut look = |p: P3| {
        let axis = p[0].hypot(p[1]);
        for k in 0..=400 {
            let up = f64::from(k) * 0.025;
            let over = axis + wide(up - 10.0 - p[2]) - radius;
            if over > 0.001 {
                out = [out[0].max(over), out[1].max(up)];
            }
        }
    };
    let mut at = found.path.moves[0].to();
    for m in &found.path.moves {
        let to = m.to();
        for k in 0..=200 {
            let s = f64::from(k) / 200.0;
            look(match *m {
                Move::Arc { center, ccw, .. } => {
                    let from = [at[0] - center[0], at[1] - center[1]];
                    let end = (to[1] - center[1]).atan2(to[0] - center[0]);
                    let full = std::f64::consts::TAU;
                    let mut sweep = (end - from[1].atan2(from[0])).rem_euclid(full);
                    if !ccw {
                        sweep -= full;
                    }
                    let (sin, cos) = (sweep * s).sin_cos();
                    [
                        center[0] + from[0] * cos - from[1] * sin,
                        center[1] + from[0] * sin + from[1] * cos,
                        at[2],
                    ]
                }
                _ => [0, 1, 2].map(|i| at[i] + (to[i] - at[i]) * s),
            });
        }
        at = to;
    }
    out
}

#[test]
fn nothing_but_the_break_is_cut() {
    for radius in [4.25, 4.5, 6.0, 10.0] {
        for tool in [lollipop(20.0), back_chamfer()] {
            for (passes, direction) in [(1, Direction::Climb), (3, Direction::Conventional)] {
                let op = DeburrOp {
                    passes,
                    direction,
                    ..holes_only()
                };
                let found = deburr(&op, &tool, on(&drilled(radius, 180))).unwrap();
                assert_eq!(found.ways.len(), 1, "{radius} {:?}", found.left);
                let [out, up] = digs(&found, &tool, radius);
                let break_only = 0.4..0.53;
                assert!(
                    break_only.contains(&out) && break_only.contains(&up),
                    "{radius} {}: {out} {up}",
                    tool.diameter
                );
            }
        }
    }
}

/// A square plate, 40 mm, top 0 and bottom -10, with the hole `rim` in it
/// (counter-clockwise, seen whole from the middle).
fn holed(rim: &[[f64; 2]]) -> TriMesh {
    let mut mesh = TriMesh::default();
    let mut quad = |p: [P3; 4]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
    };
    let side = |[x, y]: [f64; 2]| {
        let s = 20.0 / x.abs().max(y.abs());
        [x * s, y * s]
    };
    let z = |p: [f64; 2], z: f64| [p[0], p[1], z];
    for k in 0..rim.len() {
        let (a, b) = (rim[k], rim[(k + 1) % rim.len()]);
        let (c, d) = (side(b), side(a));
        quad([a, d, c, b].map(|p| z(p, 0.0)));
        quad([a, b, c, d].map(|p| z(p, -10.0)));
        quad([z(a, -10.0), z(a, 0.0), z(b, 0.0), z(b, -10.0)]);
        quad([z(d, -10.0), z(c, -10.0), z(c, 0.0), z(d, 0.0)]);
    }
    mesh
}

#[test]
fn a_slot_is_broken_all_round() {
    // 14 wide and 34 long.
    let n = 48;
    let rim: Vec<[f64; 2]> = (0..2 * n)
        .map(|k| {
            let (end, k) = if k < n { (10.0, k) } else { (-10.0, k - n) };
            let a = std::f64::consts::PI * (f64::from(k) / f64::from(n - 1) - 0.5);
            let s = f64::signum(end);
            [end + s * 7.0 * a.cos(), s * 7.0 * a.sin()]
        })
        .collect();
    let part = holed(&rim);
    let found = deburr(&op(), &lollipop(20.0), on(&part)).unwrap();
    only_feeds_below_the_top(&found, op().heights.clearance);
    let slots: Vec<&Way> = found
        .ways
        .iter()
        .filter(|w| w.max[0] < 20.0 && w.min[0] > -20.0)
        .collect();
    assert_eq!(slots.len(), 1, "{:?}", found.left);
    let way = slots[0];
    let round = 40.0 + 14.0 * std::f64::consts::PI;
    assert_eq!(way.hole, None);
    assert!((way.length - round).abs() < 0.2, "{} {round}", way.length);
    // The axis stays beside the wall as far as the break asks, and gets
    // that near to it at both ends and both sides.
    let cut: Vec<P3> = found.path.moves[way.first..way.end]
        .iter()
        .map(|m| m.to())
        .filter(|p| p[2] < 0.0)
        .collect();
    let beside = |p: &P3| 7.0 - (p[0].abs() - 10.0).max(0.0).hypot(p[1]);
    let near = cut.iter().map(beside).fold(f64::INFINITY, f64::min);
    assert!((near - 2.58).abs() < 0.03, "{near}");
    for place in [[14.42, 0.0], [-14.42, 0.0], [10.0, 4.42], [-10.0, -4.42]] {
        let far = |w: &[P3]| {
            let (a, b) = ([w[0][0], w[0][1]], [w[1][0], w[1][1]]);
            crate::ops::path::dist2(a, place) + crate::ops::path::dist2(b, place)
                - crate::ops::path::dist2(a, b)
        };
        let nearest = cut.windows(2).map(far).fold(f64::INFINITY, f64::min);
        assert!(nearest < 0.05, "{place:?} {nearest}");
    }
}

/// A bar 40 x 30 x 10 with a step 3 deep under its end from x = 8 on.
fn stepped() -> TriMesh {
    let mut mesh = TriMesh::default();
    let mut fan = |p: &[P3]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(p);
        for k in 1..p.len() as u32 - 1 {
            mesh.triangles.push([base, base + k, base + k + 1]);
        }
    };
    let side = [
        [-20.0, -10.0],
        [8.0, -10.0],
        [8.0, -7.0],
        [20.0, -7.0],
        [20.0, 0.0],
        [8.0, 0.0],
        [-20.0, 0.0],
    ];
    let at = |[x, z]: [f64; 2], y: f64| [x, y, z];
    for k in 0..side.len() {
        let (a, b) = (side[k], side[(k + 1) % side.len()]);
        fan(&[at(a, -15.0), at(a, 15.0), at(b, 15.0), at(b, -15.0)]);
    }
    // (The ends in two pieces, either side of x = 8.)
    for piece in [[0, 1, 2, 5, 6].as_slice(), &[2, 3, 4, 5]] {
        let front: Vec<P3> = piece.iter().map(|&k| at(side[k], -15.0)).collect();
        let back: Vec<P3> = piece.iter().rev().map(|&k| at(side[k], 15.0)).collect();
        fan(&front);
        fan(&back);
    }
    mesh
}

#[test]
fn an_edge_that_ends_under_the_part_is_reached_from_beside_it() {
    let part = stepped();
    let found = deburr(&op(), &lollipop(20.0), on(&part)).unwrap();
    only_feeds_below_the_top(&found, op().heights.clearance);
    // Three sides of the lower block, and three of the end; the edge at the
    // step has the part over it.
    assert_eq!(found.ways.len(), 2, "{:?}", found.left);
    let broken: f64 = found.ways.iter().map(|w| w.length).sum();
    assert!((125.0..165.0).contains(&broken), "{broken}");
    assert!(whys(&found).contains(&Why::Neck), "{:?}", found.left);
    assert!(!whys(&found).contains(&Why::NoRoom), "{:?}", found.left);
    // Under the top the axis is beside the part, the neck clear of it.
    let mut at = found.path.moves[0].to();
    for m in &found.path.moves {
        let to = m.to();
        for k in 0..=100 {
            let p = [0, 1, 2].map(|i| at[i] + (to[i] - at[i]) * f64::from(k) / 100.0);
            let out = (p[0].abs() - 20.0)
                .max(0.0)
                .hypot((p[1].abs() - 15.0).max(0.0));
            assert!(p[2] >= 0.0 || out >= 2.2 - 1e-6, "{p:?}");
        }
        at = to;
    }
}

#[test]
fn the_outside_edge_is_broken_from_beside_the_part() {
    let part = drilled(6.0, 72);
    let op = DeburrOp {
        only: Some(DeburrOnly::Outside),
        ..op()
    };
    let found = deburr(&op, &lollipop(20.0), on(&part)).unwrap();
    only_feeds_below_the_top(&found, op.heights.clearance);
    assert_eq!(found.ways.len(), 1, "{:?}", found.left);
    let way = found.ways[0];
    assert_eq!(way.hole, None);
    assert!((way.length - 160.0).abs() < 20.0, "{}", way.length);
    // Down where the head is clear of the part.
    let down = found
        .path
        .moves
        .iter()
        .map(|m| m.to())
        .find(|p| p[2] < 0.0)
        .unwrap();
    assert!(down[0].abs().max(down[1].abs()) >= 24.2 - 1e-6, "{down:?}");
    assert_eq!(whys(&found), [Why::Upright]);
}

/// The path as a program on a stock with the hole drilled `drilled` wide.
fn cut_out_of(found: &Deburred, tool: &Tool, drilled: f64) -> (HeightMap, usize, usize) {
    let grid = Grid::covering([-15.0, -15.0], [15.0, 15.0], 0.2);
    let mut map = HeightMap::flat(grid, -10.0, 0.0);
    if drilled > 0.0 {
        let drill = Tool::flat_end_mill(2, drilled);
        map.cut_line(&Cutter::of(&drill), [0.0, 0.0, 1.0], [0.0, 0.0, -11.0]);
    }
    let before = map.clone();
    let mut program = Program::new("deburr", 10.0);
    program.operations.push(ProgramOp {
        name: "Deburr".into(),
        tool: tool.clone(),
        spindle_rpm: 5000.0,
        spindle: Default::default(),
        coolant: Default::default(),
        toolpath: found.path.clone(),
        copy: None,
        notes: String::new(),
    });
    let sim = simulate(&program, map, None, |_, _| {});
    let lowered = before
        .z
        .iter()
        .zip(&sim.stock.z)
        .filter(|(a, b)| *a - *b > 1e-6)
        .count();
    (sim.stock, lowered, sim.rapid_cuts.len())
}

#[test]
fn the_stock_seen_from_above_stays_as_it_is() {
    let tool = lollipop(20.0);
    let found = deburr(&holes_only(), &tool, on(&drilled(6.0, 72))).unwrap();
    let (_, lowered, rapids) = cut_out_of(&found, &tool, 12.0);
    assert_eq!((lowered, rapids), (0, 0));
    // Not drilled, the head cuts its way down, and that is seen.
    let (stock, lowered, _) = cut_out_of(&found, &tool, 0.0);
    assert!(lowered > 1000, "{lowered}");
    assert_eq!(stock.height_at(0.0, 0.0), Some(-10.0));
    // The neck cuts where the head went under solid material.
    let (stock, _, _) = cut_out_of(&found, &tool, 9.0);
    assert_eq!(stock.height_at(5.2, 0.0), Some(-10.0));
}

#[test]
fn at_a_rapid_the_whole_head_counts() {
    let tool = lollipop(20.0);
    let grid = Grid::covering([-15.0, -15.0], [15.0, 15.0], 0.2);
    let across = |m: fn(P3) -> Move| {
        let mut map = HeightMap::flat(grid, -10.0, 0.0);
        let removals = map.cut_move(
            &Cutter::of(&tool),
            [-30.0, 0.0, -9.0],
            &m([30.0, 0.0, -9.0]),
        );
        (map, removals.iter().any(|r| r.cut(0.001)))
    };
    let (at_rapid, cut) = across(|to| Move::Rapid { to });
    assert!(cut);
    // Beside the neck the ball's lowest there.
    assert!(at_rapid.height_at(0.0, 3.0).unwrap() < -7.0);
    let (at_feed, cut) = across(|to| Move::Line { to, feed: 100.0 });
    assert!(cut);
    // Under solid material only the neck's slot shows.
    assert_eq!(at_feed.height_at(0.0, 3.0), Some(0.0));
    assert!(at_feed.height_at(0.0, 1.0).unwrap() < -8.0);
}
