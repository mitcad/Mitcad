// SPDX-License-Identifier: MIT
//! The stock simulation: a ball's groove, a V-bit's cone, a rapid through
//! the stock, the runs, and a body's height map.

use super::*;
use crate::program::{Coolant, ProgramOp, SpindleDirection};
use crate::toolpath::Toolpath;

fn program(ops: Vec<(&str, Tool, Toolpath)>) -> Program {
    let mut p = Program::new("Test", 15.0);
    for (name, tool, toolpath) in ops {
        p.operations.push(ProgramOp {
            copy: None,
            name: name.into(),
            tool,
            spindle_rpm: 18000.0,
            spindle: SpindleDirection::Cw,
            coolant: Coolant::Off,
            toolpath,
            notes: String::new(),
        });
    }
    p
}

fn stock(min: P3, max: P3, program: &Program) -> HeightMap {
    HeightMap::of_box(&Bounds { min, max }, finest_step(program), MAX_NODES)
}

fn rapid(x: f64, y: f64, z: f64) -> Move {
    Move::Rapid { to: [x, y, z] }
}

fn line(x: f64, y: f64, z: f64) -> Move {
    Move::Line {
        to: [x, y, z],
        feed: 600.0,
    }
}

/// A closed box of twelve triangles.
fn box_mesh(min: P3, max: P3) -> TriMesh {
    let corner = |i: usize| -> P3 {
        std::array::from_fn(|k| if (i >> k) & 1 == 1 { max[k] } else { min[k] })
    };
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    TriMesh {
        vertices: (0..8).map(corner).collect(),
        triangles: quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect(),
    }
}

#[test]
fn the_grid_is_fine_for_the_smallest_tool_and_capped() {
    let grid = Grid::for_stock([0.0, 0.0], [40.0, 30.0], 0.75, MAX_NODES);
    assert!(grid.step[0] <= 0.75 + 1e-12 && grid.step[1] <= 0.75 + 1e-12);
    assert!((grid.x(grid.nx - 1) - 40.0).abs() < 1e-9);
    assert!((grid.y(grid.ny - 1) - 30.0).abs() < 1e-9);
    let capped = Grid::for_stock([0.0, 0.0], [1000.0, 1000.0], 0.01, 10_000);
    assert!(capped.nodes() <= 10_000, "{capped:?}");
    assert!(capped.step[0] > 9.0, "{capped:?}");
    let p = program(vec![
        ("A", Tool::flat_end_mill(1, 6.0), Toolpath::default()),
        ("B", Tool::flat_end_mill(2, 2.0), Toolpath::default()),
    ]);
    assert!((finest_step(&p) - 0.25).abs() < 1e-12);
}

#[test]
fn a_ball_end_along_a_line_leaves_a_groove_of_its_profile() {
    let mut tool = Tool::flat_end_mill(1, 6.0);
    tool.shape = ToolShape::BallEndMill;
    let p = program(vec![(
        "Groove",
        tool,
        Toolpath {
            dwells: Vec::new(),
            moves: vec![
                rapid(-5.0, 10.0, 5.0),
                line(-5.0, 10.0, -2.0),
                line(45.0, 10.0, -2.0),
                rapid(45.0, 10.0, 15.0),
            ],
            cycles: vec![],
        },
    )]);
    let start = stock([0.0, 0.0, -10.0], [40.0, 20.0, 0.0], &p);
    let sim = simulate(&p, start, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let map = &sim.stock;
    let g = map.grid;
    let i = g.nx / 2;
    let mut cut = 0;
    for j in 0..g.ny {
        let d = (g.y(j) - 10.0).abs();
        // The ball's centre 3 mm above its tip at -2.
        let expected = if d < 3.0 {
            (-2.0 + 3.0 - (9.0 - d * d).sqrt()).min(0.0)
        } else {
            0.0
        };
        let z = map.at(i, j);
        assert!(
            (z - expected).abs() < 1e-9,
            "y {}: {z}, not {expected}",
            g.y(j)
        );
        if z < 0.0 {
            cut += 1;
        }
        // The same across the whole length.
        assert!((map.at(0, j) - z).abs() < 1e-9 && (map.at(g.nx - 1, j) - z).abs() < 1e-9);
    }
    // The groove is 2 sqrt(3^2 - 1^2) = 5.66 mm wide at the top.
    let width = 2.0 * 8.0_f64.sqrt();
    let nodes = (width / g.step[1]) as i64;
    assert!(
        (cut as i64 - nodes).abs() <= 2,
        "{cut} nodes cut, about {nodes}"
    );
}

#[test]
fn a_v_bit_plunge_leaves_a_cone() {
    let mut tool = Tool::flat_end_mill(1, 10.0);
    tool.shape = ToolShape::VBit {
        angle: 90.0,
        tip_diameter: 0.0,
    };
    let p = program(vec![(
        "Chamfer",
        tool,
        Toolpath {
            dwells: Vec::new(),
            moves: vec![
                rapid(20.0, 20.0, 5.0),
                line(20.0, 20.0, -3.0),
                rapid(20.0, 20.0, 15.0),
            ],
            cycles: vec![],
        },
    )]);
    let start = stock([0.0, 0.0, -10.0], [40.0, 40.0, 0.0], &p);
    let sim = simulate(&p, start, None, |_, _| {});
    let map = &sim.stock;
    let g = map.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            let d = (g.x(i) - 20.0).hypot(g.y(j) - 20.0);
            // 90 degrees: up one for one, flat beyond the bit's 5 mm radius.
            let expected = if d <= 5.0 { (-3.0 + d).min(0.0) } else { 0.0 };
            assert!(
                (map.at(i, j) - expected).abs() < 1e-9,
                "{d}: {}",
                map.at(i, j)
            );
        }
    }
    assert!((Cutter::of(&p.operations[0].tool).height(5.0) - 5.0).abs() < 1e-12);
}

#[test]
fn a_rapid_through_the_stock_is_reported() {
    let p = program(vec![(
        "Pocket 1",
        Tool::flat_end_mill(1, 6.0),
        Toolpath {
            dwells: Vec::new(),
            moves: vec![
                rapid(20.0, 30.0, 5.0),
                line(20.0, 30.0, -2.0),
                rapid(80.0, 30.0, -2.0),
                rapid(80.0, 30.0, 15.0),
            ],
            cycles: vec![],
        },
    )]);
    let start = stock([0.0, 0.0, -30.0], [100.0, 60.0, 0.0], &p);
    let mut places = Vec::new();
    let sim = simulate(&p, start, None, |place, _| places.push(place));
    assert_eq!(places.len(), 4);
    assert_eq!(sim.rapid_cuts.len(), 1, "{:?}", sim.rapid_cuts);
    let c = &sim.rapid_cuts[0];
    assert_eq!(
        c.message,
        "Pocket 1: a rapid move takes the cutter into the stock."
    );
    assert_eq!((c.operation, c.move_index, c.leg), (0, 2, 0));
    assert!((c.depth - 2.0).abs() < 1e-9, "{c:?}");
    // It first cuts just past the hole it plunged.
    assert!(c.at[0] > 20.0 && c.at[0] < 21.0 && c.at[2] == -2.0, "{c:?}");
}

/// Pocket 1 cuts a 30 x 20 pocket 5 deep; Pocket 2 (another tool) goes
/// down at X 30 inside it and then rapids at Z -1 to X 45, still inside
/// it, before it feeds down; with `own` it first cut its own way there.
fn two_pockets(own: bool) -> Program {
    let mut first = vec![rapid(25.0, 30.0, 5.0), line(25.0, 30.0, -5.0)];
    for y in [25.0, 30.0, 35.0] {
        first.push(line(25.0, y, -5.0));
        first.push(line(50.0, y, -5.0));
    }
    first.push(rapid(50.0, 35.0, 15.0));
    let mut second = vec![rapid(30.0, 30.0, 5.0), line(30.0, 30.0, -1.0)];
    if own {
        second.push(line(45.0, 30.0, -1.0));
    }
    second.extend([
        rapid(45.0, 30.0, -1.0),
        line(45.0, 30.0, -8.0),
        rapid(45.0, 30.0, 15.0),
    ]);
    program(vec![
        (
            "Pocket 1",
            Tool::flat_end_mill(1, 6.0),
            Toolpath {
                dwells: Vec::new(),
                moves: first,
                cycles: vec![],
            },
        ),
        (
            "Pocket 2",
            Tool::flat_end_mill(2, 4.0),
            Toolpath {
                dwells: Vec::new(),
                moves: second,
                cycles: vec![],
            },
        ),
    ])
}

#[test]
fn a_rapid_only_safe_after_an_earlier_operation_is_found_run_alone() {
    let p = two_pockets(false);
    let start = stock([0.0, 0.0, -30.0], [100.0, 60.0, 0.0], &p);
    // The whole program in order: Pocket 1 has cleared the way.
    let whole = simulate(&p, start.clone(), None, |_, _| {});
    assert!(whole.rapid_cuts.is_empty(), "{:?}", whole.rapid_cuts);
    // Alone: Pocket 2's rapid at Z -1 runs through uncut stock.
    let cuts = rapid_cuts_alone(&p, &start);
    assert_eq!(cuts.len(), 1, "{cuts:?}");
    let c = &cuts[0];
    assert_eq!((c.operation, c.move_index, c.leg), (1, 2, 0));
    assert_eq!(
        c.message,
        "Pocket 2: run on its own from uncut stock, a rapid move takes the cutter into the stock."
    );
    assert!((c.depth - 1.0).abs() < 1e-9, "{c:?}");
    assert!(c.at[0] > 30.0 && c.at[0] < 31.0 && c.at[2] == -1.0, "{c:?}");
    // Its rapid through what it cut itself is fine; the stock given is
    // not changed.
    let own = two_pockets(true);
    assert!(rapid_cuts_alone(&own, &start).is_empty());
    assert_eq!(start, stock([0.0, 0.0, -30.0], [100.0, 60.0, 0.0], &p));
}

#[test]
fn the_run_alone_check_is_the_same_on_threads_as_one_by_one() {
    // Many operations, each the second pocket alone or with its own way:
    // in program order with their indices, as the operations one by one.
    let pockets = two_pockets(false);
    let mut p = two_pockets(true);
    p.operations.clear();
    for k in 0..9 {
        let mut op = pockets.operations[1].clone();
        if k % 3 == 0 {
            op = two_pockets(true).operations[1].clone();
        }
        op.name = format!("Pocket {}", k + 1);
        p.operations.push(op);
    }
    let start = stock([0.0, 0.0, -30.0], [100.0, 60.0, 0.0], &p);
    let cuts = rapid_cuts_alone(&p, &start);
    let one_by_one: Vec<RapidCut> = (0..p.operations.len())
        .flat_map(|oi| {
            let mut one = p.clone();
            one.operations = vec![p.operations[oi].clone()];
            rapid_cuts_alone(&one, &start)
                .into_iter()
                .map(move |c| RapidCut { operation: oi, ..c })
        })
        .collect();
    assert_eq!(cuts, one_by_one);
    let ops: Vec<usize> = cuts.iter().map(|c| c.operation).collect();
    assert_eq!(ops, vec![1, 2, 4, 5, 7, 8]);
}

#[test]
fn runs_carry_the_heights_and_their_changes() {
    let grid = Grid::covering([0.0, 0.0], [4.0, 1.0], 1.0);
    let mut before = HeightMap::flat(grid, -5.0, 0.0);
    assert_eq!(before.runs(), vec![0, 10]);
    let mut after = before.clone();
    after.z[3] = -1.25;
    after.z[4] = -1.25;
    after.z[9] = -0.0004;
    assert_eq!(after.runs(), vec![0, 3, -1250, 2, 0, 5]);
    // -0.0004 rounds to the same micrometre as 0: unchanged.
    assert_eq!(after.runs_since(&before), vec![0, -3, -1250, 2, 0, -5]);
    before.apply_runs(&after.runs_since(&before)).unwrap();
    assert_eq!(before.z[3], -1.25);
    assert_eq!(before.z[9], 0.0);
    assert!(before.apply_runs(&[0, 3]).is_err());
}

#[test]
fn a_bodys_height_map_is_its_top() {
    let grid = Grid::covering([0.0, 0.0], [40.0, 30.0], 1.0);
    let part = HeightMap::top_of_mesh(
        grid,
        -10.0,
        &box_mesh([5.0, 5.0, -10.0], [20.0, 25.0, -3.0]),
    );
    assert_eq!(part.height_at(10.0, 10.0), Some(-3.0));
    // Its edges are its top's.
    assert_eq!(part.height_at(5.0, 5.0), Some(-3.0));
    assert_eq!(part.height_at(20.0, 25.0), Some(-3.0));
    assert_eq!(part.height_at(30.0, 10.0), Some(-10.0));
    assert_eq!(part.height_at(80.0, 10.0), None);
}

#[test]
fn a_tool_along_a_wall_on_the_stocks_edge_is_no_gouge() {
    // A part as wide as its stock (no side margin): an outside contour with
    // the tool touching its walls cuts nothing of it; 1 mm closer (more than
    // a node's step) it does.
    let tool = Tool::flat_end_mill(1, 6.0);
    let around = |off: f64| {
        let r = 3.0 - off;
        program(vec![(
            "Contour",
            tool.clone(),
            Toolpath {
                dwells: Vec::new(),
                moves: vec![
                    rapid(-r, 0.0, 5.0),
                    line(-r, 0.0, -5.5),
                    line(-r, 30.0 + r, -5.5),
                    line(40.0 + r, 30.0 + r, -5.5),
                    line(40.0 + r, -r, -5.5),
                    line(-r, -r, -5.5),
                    line(-r, 0.0, -5.5),
                    rapid(-r, 0.0, 15.0),
                ],
                cycles: vec![],
            },
        )])
    };
    for step in [0.05, 0.75] {
        let p = around(0.0);
        let mut start = stock([0.0, 0.0, -11.0], [40.0, 30.0, 0.0], &p);
        start = HeightMap::flat(
            Grid::covering([0.0, 0.0], [40.0, 30.0], step),
            start.bottom,
            0.0,
        );
        let part = HeightMap::top_of_mesh(
            start.grid,
            start.bottom,
            &box_mesh([0.0, 0.0, -11.0], [40.0, 30.0, -1.0]),
        );
        let sim = simulate(&p, start.clone(), None, |_, _| {});
        let left = remaining(&sim.stock, &part, 0.01, 6.0);
        assert!(left.gouges.is_empty(), "step {step}: {left:?}");
        let check = crate::stock::gouge_heights(&part);
        assert!(
            sim.stock
                .z
                .iter()
                .zip(&check)
                .all(|(z, low)| *z >= low - 0.01),
            "step {step}"
        );
        let closer = simulate(&around(1.0), start, None, |_, _| {});
        let left = remaining(&closer.stock, &part, 0.01, 6.0);
        assert!((left.gouge - 4.5).abs() < 1e-9, "step {step}: {left:?}");
    }
}

/// The player's closed-form lowest (simulation S4d) matches the search to
/// well within a micrometre, for ball and cone ends over steep and
/// shallow, rising and sinking stretches, and is never above it by more
/// than rounding (the search finds a height the end does reach).
#[test]
fn closed_lowest_matches_the_search() {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let cutters = [
        Cutter {
            radius: 3.0,
            profile: Profile::Ball,
            undercut: None,
        },
        Cutter {
            radius: 0.5,
            profile: Profile::Ball,
            undercut: None,
        },
        Cutter {
            radius: 3.0,
            profile: Profile::Cone {
                tip: 0.0,
                slope: 1.0,
            },
            undercut: None,
        },
        Cutter {
            radius: 2.0,
            profile: Profile::Cone {
                tip: 0.3,
                slope: 0.577,
            },
            undercut: None,
        },
        Cutter {
            radius: 4.0,
            profile: Profile::Cone {
                tip: 0.1,
                slope: 3.7,
            },
            undercut: None,
        },
    ];
    let mut worst: f64 = 0.0;
    let mut checked = 0;
    for cutter in &cutters {
        let r = cutter.radius;
        for _ in 0..20000 {
            let a = [0.0, 0.0, 10.0 * next() - 5.0];
            let len = 4.0 * r * next() + 1e-3;
            let ang = std::f64::consts::TAU * next();
            // From nearly level to nearly straight down or up.
            let slope =
                (next() - 0.5) * 2.0 * [0.01, 0.3, 1.0, 5.0, 50.0][(next() * 5.0) as usize % 5];
            let u = [len * ang.cos(), len * ang.sin(), len * slope];
            let stretch = Stretch {
                a,
                u,
                uu: u[0] * u[0] + u[1] * u[1],
            };
            let q = [
                (next() * 2.0 - 0.5) * u[0] + (next() - 0.5) * 2.0 * r,
                (next() * 2.0 - 0.5) * u[1] + (next() - 0.5) * 2.0 * r,
            ];
            let (qx, qy) = (q[0], q[1]);
            let qq = qx * qx + qy * qy;
            let qu = qx * u[0] + qy * u[1];
            let disc = qu * qu - stretch.uu * (qq - r * r * (1.0 + 1e-12));
            if disc < 0.0 {
                continue;
            }
            let t0 = ((qu - disc.sqrt()) / stretch.uu).max(0.0);
            let t1 = ((qu + disc.sqrt()) / stretch.uu).min(1.0);
            if t0 > t1 {
                continue;
            }
            let (exact, _) = stretch.lowest_by(Search::Exact, cutter, q, t0, t1);
            let (closed, t) = stretch.lowest_by(Search::Closed, cutter, q, t0, t1);
            assert!((t0..=t1).contains(&t));
            assert!(closed <= exact + 1e-12, "{cutter:?} {exact} {closed}");
            worst = worst.max(exact - closed);
            checked += 1;
        }
    }
    assert!(checked > 30000, "{checked}");
    assert!(worst < 1e-9, "the closed form differs by {worst} mm");
}

/// The changes since a stock given before are the same runs as the
/// rounding of every node gives (simulation S4d counts equal bits in one
/// go): stretches the same to the bit, nodes the same to the micrometre,
/// nodes changed, a value run that goes on, a shorter stock before.
#[test]
fn runs_since_are_the_same_as_rounding_every_node() {
    fn reference(values: &[f64], before: &[f64]) -> Vec<i64> {
        let mut out: Vec<i64> = Vec::new();
        for (k, &z) in values.iter().enumerate() {
            let v = (z * 1000.0).round() as i64;
            let same = before
                .get(k)
                .is_some_and(|&b| (b * 1000.0).round() as i64 == v);
            let n = out.len();
            if same {
                if n >= 2 && out[n - 1] < 0 {
                    out[n - 1] -= 1;
                } else {
                    out.push(0);
                    out.push(-1);
                }
            } else if n >= 2 && out[n - 2] == v && out[n - 1] > 0 {
                out[n - 1] += 1;
            } else {
                out.push(v);
                out.push(1);
            }
        }
        out
    }
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for case in 0..200 {
        let len = (next() % 3000) as usize;
        let before: Vec<f64> = (0..len).map(|k| -((k / 7) as f64) * 0.013).collect();
        let mut values = before.clone();
        for z in values.iter_mut() {
            match next() % 10 {
                // Lowered: some runs of one new value.
                0 | 1 => *z = -5.0 - (next() % 3) as f64 * 0.001,
                // Off by less than the rounding: the same to the micrometre.
                2 => *z += 1e-7,
                _ => {}
            }
        }
        let before = if case % 17 == 0 {
            &before[..len / 2]
        } else {
            &before[..]
        };
        assert_eq!(
            value_runs_since(&values, before),
            reference(&values, before),
            "case {case}"
        );
    }
}
