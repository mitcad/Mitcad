// SPDX-License-Identifier: MIT
//! The playback: a seek anywhere, forwards or back, gives the stock of a
//! straight run to that place; the keyframes stay within their budget;
//! the move in flight; a build that is stopped.

use super::*;
use crate::collision::TriMesh;
use crate::machine::Bounds;
use crate::program::{Coolant, ProgramOp, SpindleDirection};
use crate::stock::compare::{Comparison, Following, PartDistance, class_runs_since};
use crate::stock::{Place, simulate};
use crate::tool::Tool;
use crate::toolpath::Toolpath;

/// Rows across a 40 x 30 box (top 0) at Z -1 with a 6 mm flat end mill,
/// a circle at -2, a rapid down into the stock at the end; then a 3 mm
/// tool's 30 rows at -3.
fn program() -> Program {
    let mut p = Program::new("Part", 10.0);
    let mut moves = vec![Move::Rapid {
        to: [-5.0, 0.0, 2.0],
    }];
    for row in 0..10 {
        let y = row as f64 * 3.0;
        let (x0, x1) = if row % 2 == 0 {
            (-5.0, 45.0)
        } else {
            (45.0, -5.0)
        };
        if row == 0 {
            moves.push(Move::Line {
                to: [x0, y, -1.0],
                feed: 300.0,
            });
        } else {
            moves.push(Move::Line {
                to: [x0, y, -1.0],
                feed: 800.0,
            });
        }
        moves.push(Move::Line {
            to: [x1, y, -1.0],
            feed: 800.0,
        });
    }
    moves.push(Move::Rapid {
        to: [30.0, 15.0, 2.0],
    });
    moves.push(Move::Line {
        to: [30.0, 15.0, -2.0],
        feed: 300.0,
    });
    moves.push(Move::Arc {
        to: [30.0, 15.0, -2.0],
        center: [20.0, 15.0],
        ccw: true,
        feed: 600.0,
    });
    moves.push(Move::Rapid {
        to: [30.0, 15.0, 2.0],
    });
    // A rapid sinking into the stock: across at 2, then down to -1.5.
    moves.push(Move::Rapid {
        to: [10.0, 10.0, -1.5],
    });
    moves.push(Move::Rapid {
        to: [10.0, 10.0, 2.0],
    });
    p.operations.push(op(1, 6.0, moves));
    let mut moves = vec![Move::Rapid {
        to: [0.0, 5.0, 2.0],
    }];
    for row in 0..30 {
        let y = 5.0 + row as f64 * 0.8;
        moves.push(Move::Line {
            to: [0.0, y, -3.0],
            feed: 200.0,
        });
        moves.push(Move::Line {
            to: [40.0, y, -3.0],
            feed: 500.0,
        });
        moves.push(Move::Rapid { to: [40.0, y, 2.0] });
        moves.push(Move::Rapid {
            to: [0.0, y + 0.8, 2.0],
        });
    }
    p.operations.push(op(2, 3.0, moves));
    p
}

fn op(tool: u32, d: f64, moves: Vec<Move>) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: format!("Op {tool}"),
        tool: Tool::flat_end_mill(tool, d),
        spindle_rpm: 10000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves,
            ..Default::default()
        },
        notes: String::new(),
    }
}

fn stock() -> HeightMap {
    HeightMap::of_box(
        &Bounds {
            min: [-2.0, -2.0, -10.0],
            max: [42.0, 32.0, 0.0],
        },
        0.25,
        100_000,
    )
}

/// The stock of a straight run with `done` moves cut.
fn straight(program: &Program, done: usize) -> HeightMap {
    if done == 0 {
        return stock();
    }
    // The place of the move `done - 1`.
    let mut k = 0;
    let mut until = None;
    'ops: for (oi, op) in program.operations.iter().enumerate() {
        for mi in 0..op.toolpath.moves.len() {
            k += 1;
            if k == done {
                until = Some(Place {
                    operation: oi,
                    move_index: mi,
                });
                break 'ops;
            }
        }
    }
    simulate(program, stock(), until, |_, _| {}).stock
}

#[test]
fn a_seek_anywhere_gives_the_straight_runs_stock() {
    let p = program();
    let mut playback = Playback::build(&p, stock(), DEFAULT_BUDGET, |_, _| true).unwrap();
    let total = playback.moves();
    assert_eq!(
        total,
        p.operations
            .iter()
            .map(|o| o.toolpath.moves.len())
            .sum::<usize>()
    );
    // Forwards, far back, near back, to the end, to the start, one by one.
    let order = [
        0,
        5,
        6,
        40,
        3,
        2,
        total,
        17,
        0,
        33,
        34,
        35,
        1,
        total - 1,
        12,
    ];
    for &done in &order {
        let want = straight(&p, done);
        let got = playback.seek(done);
        assert!(got.z == want.z, "the stock after {done} moves differs");
    }
    // The end and what the whole run cut and found.
    let whole = simulate(&p, stock(), None, |_, _| {});
    assert!(playback.end.z == whole.stock.z);
    assert!((playback.removed - whole.removed).abs() < 1e-6);
    assert_eq!(playback.rapid_cuts.len(), whole.rapid_cuts.len());
    assert!(
        !playback.rapid_cuts.is_empty(),
        "the sinking rapid cuts the stock"
    );
    playback.name_rapid_cuts(&["Op 1".into(), "Op 2".into()]);
    assert_eq!(playback.rapid_cuts[0].message, whole.rapid_cuts[0].message);
    assert_eq!(
        playback.rapid_cuts[0].move_index,
        whole.rapid_cuts[0].move_index
    );
}

#[test]
fn the_keyframes_stay_within_their_budget_and_seeks_stay_exact() {
    let p = program();
    let full = Playback::build(&p, stock(), DEFAULT_BUDGET, |_, _| true).unwrap();
    let one = full.keyframe_bytes() / full.keyframes().0.max(1);
    // Room for about two keyframes: thinned out, twice as far apart.
    let budget = one * 2 + one / 2;
    let mut small = Playback::build(&p, stock(), budget, |_, _| true).unwrap();
    assert!(small.keyframe_bytes() <= budget);
    assert!(
        small.keyframes().1 > FIRST_INTERVAL,
        "{:?}",
        small.keyframes()
    );
    for done in [small.moves(), 50, 7, 31, 32, 33, 64, 2] {
        let done = done.min(small.moves());
        assert!(
            small.seek(done).z == straight(&p, done).z,
            "after {done} moves"
        );
    }
    // No room at all: none kept, still exact.
    let mut none = Playback::build(&p, stock(), 0, |_, _| true).unwrap();
    assert_eq!(none.keyframes().0, 0);
    assert!(none.seek(40).z == straight(&p, 40).z);
    assert!(none.seek(3).z == straight(&p, 3).z);
}

#[test]
fn the_move_in_flight_is_cut_to_its_share() {
    let p = program();
    let mut playback = Playback::build(&p, stock(), DEFAULT_BUDGET, |_, _| true).unwrap();
    // Move 2: the first row, (-5, 0, -1) to (45, 0, -1).
    let (none, tip0) = playback.seek_partial(2, 0.0);
    assert!(none.z == straight(&p, 2).z);
    assert_eq!(tip0, [-5.0, 0.0, -1.0]);
    let (all, tip1) = playback.seek_partial(2, 1.0);
    assert!(all.z == straight(&p, 3).z);
    assert_eq!(tip1, [45.0, 0.0, -1.0]);
    let (half, tip) = playback.seek_partial(2, 0.5);
    assert_eq!(tip, [20.0, 0.0, -1.0]);
    // Cut to X 20 (and the tool's radius), not beyond.
    let row = |map: &HeightMap, x: f64| map.height_at(x, 0.0).unwrap();
    assert!((row(&half, 10.0) - -1.0).abs() < 1e-9);
    assert!((row(&half, 30.0) - 0.0).abs() < 1e-9);
    // Half a circle of the full turn about (20, 15) from (30, 15): at (10, 15).
    // The first rapid, 20 row moves, the rapid over, the plunge: the arc.
    let circle = 1 + 20 + 2;
    let tip = playback.tip(circle, 0.5).unwrap();
    assert!(
        (tip[0] - 10.0).abs() < 1e-9 && (tip[1] - 15.0).abs() < 1e-9,
        "{tip:?}"
    );
    // A rapid rising along its legs: up first.
    let rise = circle + 1;
    let tip = playback.tip(rise, 0.5).unwrap();
    assert!(
        (tip[0] - 30.0).abs() < 1e-9 && (tip[2] - 0.0).abs() < 1e-9,
        "{tip:?}"
    );
}

#[test]
fn a_stopped_build_keeps_nothing() {
    let p = program();
    let stopped = Playback::build(&p, stock(), DEFAULT_BUDGET, |done, _| done < 10);
    assert!(stopped.is_err());
}

#[test]
fn a_selection_from_the_stock_the_earlier_operations_leave_ends_as_the_whole_program() {
    // Simulate of Pocket 2 alone from `earlier`: Pocket 1 cut quietly
    // first, then the selection played; the end is the whole program's.
    let whole = program();
    let mut earlier = whole.clone();
    earlier.operations.truncate(1);
    let mut selection = whole.clone();
    selection.operations.remove(0);
    let mut map = stock();
    cut_program(&earlier, &mut map, |_, _| true).unwrap();
    assert_eq!(
        map.z,
        straight(&earlier, usize::MAX).z,
        "cut without keyframes = a straight run"
    );
    let played = Playback::build(&selection, map, DEFAULT_BUDGET, |_, _| true).unwrap();
    let all = Playback::build(&whole, stock(), DEFAULT_BUDGET, |_, _| true).unwrap();
    assert_eq!(played.moves(), selection.operations[0].toolpath.moves.len());
    assert!(
        played
            .end
            .z
            .iter()
            .zip(&all.end.z)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    // From the raw stock instead: Pocket 1's rows are not there.
    let raw = Playback::build(&selection, stock(), DEFAULT_BUDGET, |_, _| true).unwrap();
    assert!(raw.end.z.iter().zip(&all.end.z).any(|(a, b)| a != b));
    // Stopped: nothing is kept.
    let mut map = stock();
    assert!(cut_program(&whole, &mut map, |done, _| done < 3).is_err());
}

/// A ball's and a V-bit's ramps over a stock big enough to cut on threads
/// (simulation S4d): the threads' stock is a straight run's of the
/// player's cut, to the bit, at every place, with keyframes thinned out
/// and their shared tiles dropped; and Simulate's to well within a
/// micrometre, with the same volume and rapid cuts.
#[test]
fn threads_tiles_and_closed_cut_give_the_straight_stock() {
    use crate::tool::ToolShape;
    let shaped = |number: u32, d: f64, shape: ToolShape| ProgramOp {
        tool: Tool {
            shape,
            ..Tool::flat_end_mill(number, d)
        },
        ..op(number, d, Vec::new())
    };
    let mut p = Program::new("Part", 10.0);
    // Zigzag ramps down and up with a 6 mm ball, rows 0.7 mm apart.
    let mut ball = shaped(1, 6.0, ToolShape::BallEndMill);
    let mut moves = vec![Move::Rapid {
        to: [0.0, 0.0, 2.0],
    }];
    for row in 0..40 {
        let y = row as f64 * 0.7;
        for k in 0..=40 {
            let x = if row % 2 == 0 {
                k as f64
            } else {
                40.0 - k as f64
            };
            let z = -1.0 - 1.5 * ((x / 6.0).sin() * (y / 5.0).cos()).abs();
            moves.push(Move::Line {
                to: [x, y, z],
                feed: 800.0,
            });
        }
    }
    moves.push(Move::Rapid {
        to: [40.0, 27.3, 2.0],
    });
    // A rapid sinking into the stock.
    moves.push(Move::Rapid {
        to: [20.0, 10.0, -3.0],
    });
    moves.push(Move::Rapid {
        to: [20.0, 10.0, 2.0],
    });
    ball.toolpath.moves = moves;
    p.operations.push(ball);
    // V-bit letters: zigzag down to -0.8 and back up.
    let mut vbit = shaped(
        2,
        4.0,
        ToolShape::VBit {
            angle: 90.0,
            tip_diameter: 0.0,
        },
    );
    let mut moves = vec![Move::Rapid {
        to: [3.0, 3.0, 2.0],
    }];
    for k in 0..60 {
        let x = 3.0 + k as f64 * 0.55;
        let y = if k % 2 == 0 { 3.0 } else { 24.0 };
        let z = if k % 3 == 0 { -0.2 } else { -3.8 };
        moves.push(Move::Line {
            to: [x, y, z],
            feed: 400.0,
        });
    }
    vbit.toolpath.moves = moves;
    p.operations.push(vbit);

    let big = || {
        HeightMap::of_box(
            &Bounds {
                min: [-4.0, -4.0, -10.0],
                max: [44.0, 32.0, 0.0],
            },
            0.1,
            1_000_000,
        )
    };
    assert!(big().grid.nodes() >= PARALLEL_NODES);
    let full = Playback::build(&p, big(), DEFAULT_BUDGET, |_, _| true).unwrap();
    let total = full.moves();
    // A straight run of the player's cut, one thread.
    let cuts = MillCuts::of(&p);
    // Its stock is kept at each of the places sought below.
    let places = [total, 3, 900, 1700, 450, 451, 64, 1000, total - 1, 0].map(|d| d.min(total));
    let mut straight = std::collections::BTreeMap::new();
    let mut end = big();
    for done in 0..=total {
        if places.contains(&done) {
            straight.insert(done, end.z.clone());
        }
        if done < total {
            cuts.cut(&mut end, done);
        }
    }
    assert!(
        full.end.z == end.z,
        "the threads' end differs from one thread's"
    );

    // Room for a few keyframes: thinned out, tiles shared and dropped.
    let one = full.keyframe_bytes() / full.keyframes().0.max(1);
    let mut small = Playback::build(&p, big(), one * 6, |_, _| true).unwrap();
    assert!(
        small.keyframes().1 > FIRST_INTERVAL,
        "{:?}",
        small.keyframes()
    );
    assert!(small.keyframe_bytes() <= one * 6);
    for done in places {
        assert!(small.seek(done).z == straight[&done], "after {done} moves");
    }

    // The stock shown from place to place (a frame of Simulate): the same as
    // each place cut anew, the tiles not marked unchanged, and their
    // changes and classes as over the whole stock.
    let mut shown = Playback::build(&p, big(), one * 6, |_, _| true).unwrap();
    let grid = big().grid;
    let mut before = big();
    let part = PartDistance::new(&ridge(), grid);
    let mut following = Following::new(&part, 2.0);
    let mut classes: Vec<u8> = Vec::new();
    for (done, fraction) in [
        (0, 0.4),
        (1, 0.5),
        (1, 0.5),
        (2, 0.1),
        (40, 0.0),
        (700, 0.7),
        (701, 0.2),
        (300, 0.9),
        (301, 1.0),
        (total, 0.0),
        (total - 1, 0.6),
        (0, 0.0),
    ] {
        let mut changed = Tiles::none(&grid);
        let (map, tip) = shown.show(done, fraction, &mut changed);
        let (fresh, fresh_tip) = small.seek_partial(done, fraction);
        assert!(map.z == fresh.z, "at {done} + {fraction}");
        assert_eq!(tip, fresh_tip);
        assert_eq!(
            fresh.runs_since_within(&before, &changed, crate::stock::MICRONS),
            fresh.runs_since(&before),
            "at {done} + {fraction}"
        );
        let runs = following.follow(&part, map, 2.0, (0.1, 0.05), &changed);
        let mut cmp = Comparison::new(&part, 2.0);
        cmp.update(&part, &fresh, 2.0);
        let now = cmp.classes(&part, 0.1, 0.05);
        assert!(following.classes() == now, "at {done} + {fraction}");
        assert_eq!(runs.is_none(), classes.is_empty());
        if let Some(runs) = runs {
            assert_eq!(runs, class_runs_since(&now, &classes));
        }
        assert_eq!(following.report(&part), cmp.report(&part, 0.1, 0.05));
        classes = now;
        before = fresh;
    }
    // Against another tolerance the classes are all new.
    let runs = following.follow(&part, &before, 2.0, (0.1, 0.5), &Tiles::none(&grid));
    assert_eq!(runs, None);
    let mut cmp = Comparison::new(&part, 2.0);
    cmp.update(&part, &before, 2.0);
    assert!(following.classes() == cmp.classes(&part, 0.1, 0.5));

    // Simulate's search: the same to well within a micrometre.
    let whole = simulate(&p, big(), None, |_, _| {});
    let worst = full
        .end
        .z
        .iter()
        .zip(&whole.stock.z)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    assert!(
        worst < 1e-9,
        "the player's cut differs from Simulate's by {worst} mm"
    );
    assert!((full.removed - whole.removed).abs() < 1e-6 * whole.removed.max(1.0));
    assert_eq!(full.rapid_cuts.len(), whole.rapid_cuts.len());
    assert!(
        !full.rapid_cuts.is_empty(),
        "the sinking rapid cuts the stock"
    );
    assert_eq!(
        full.rapid_cuts[0].move_index,
        whole.rapid_cuts[0].move_index
    );
}

/// A 40 x 30 box (top 0) over a part that is a block 20 x 20 standing to
/// -2: a facing pass at -1 cuts nothing of it; a 6 mm tool's pass at -3
/// across it gouges it 1 mm; a 3 mm tool's pass at -2.5 beside the first
/// gouges new nodes 0.5 mm; one at -1.5 cuts nothing of it.
fn gouging_program() -> Program {
    let mut p = Program::new("Part", 10.0);
    let line = |x: f64, y: f64, z: f64| Move::Line {
        to: [x, y, z],
        feed: 800.0,
    };
    p.operations.push(op(
        1,
        6.0,
        vec![
            Move::Rapid {
                to: [-5.0, 2.0, 2.0],
            },
            line(-5.0, 2.0, -1.0),
            line(45.0, 2.0, -1.0),
            line(45.0, 15.0, -3.0),
            line(-5.0, 15.0, -3.0),
            Move::Rapid {
                to: [-5.0, 15.0, 2.0],
            },
        ],
    ));
    p.operations.push(op(
        2,
        3.0,
        vec![
            Move::Rapid {
                to: [-5.0, 9.0, 2.0],
            },
            line(-5.0, 9.0, -1.5),
            line(45.0, 9.0, -1.5),
            line(45.0, 9.0, -2.5),
            line(-5.0, 9.0, -2.5),
            Move::Rapid {
                to: [-5.0, 9.0, 2.0],
            },
        ],
    ));
    p
}

/// The part's height map on the stock's grid: the block from (10, 5) to
/// (30, 25) up to -2.
fn block_part(stock: &HeightMap) -> HeightMap {
    let mut part = stock.clone();
    let g = part.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            let (x, y) = (g.x(i), g.y(j));
            part.z[g.index(i, j)] = if (10.0..=30.0).contains(&x) && (5.0..=25.0).contains(&y) {
                -2.0
            } else {
                part.bottom
            };
        }
    }
    part
}

/// The gouging moves one move at a time over the whole map: after each
/// move, the nodes below the part beyond the tolerance not found before
/// (nor below it in the start stock), the deepest (first by row, then
/// column) of them.
fn gouges_one_by_one(
    p: &Program,
    stock: HeightMap,
    part: &HeightMap,
    tolerance: f64,
) -> Vec<GougeMove> {
    let heights = crate::stock::gouge_heights(part);
    let cuts = MillCuts::of(p);
    let mut map = stock;
    let mut seen: Vec<bool> = (0..map.z.len())
        .map(|k| heights[k] - map.z[k] > tolerance)
        .collect();
    let mut out = Vec::new();
    for index in 0..cuts.moves() {
        cuts.cut(&mut map, index);
        let mut best: Option<(f64, usize)> = None;
        for k in 0..map.z.len() {
            let depth = heights[k] - map.z[k];
            if depth > tolerance && !seen[k] {
                seen[k] = true;
                if best.is_none_or(|(d, _)| depth > d) {
                    best = Some((depth, k));
                }
            }
        }
        if let Some((depth, k)) = best {
            let g = map.grid;
            let (operation, move_index) =
                (cuts.steps[index].operation, cuts.steps[index].move_index);
            out.push(GougeMove {
                operation,
                move_index,
                index,
                depth,
                at: [g.x(k % g.nx), g.y(k / g.nx), map.z[k]],
            });
        }
    }
    out
}

#[test]
fn the_moves_that_gouge_are_found_as_they_are_cut_on_any_threads() {
    let p = gouging_program();
    let tolerance = crate::stock::RAPID_TOLERANCE.max(0.01);
    for step in [0.25, 0.1] {
        let stock = HeightMap::of_box(
            &Bounds {
                min: [-2.0, -2.0, -10.0],
                max: [42.0, 32.0, 0.0],
            },
            step,
            1_000_000,
        );
        let part = block_part(&stock);
        let check = GougeCheck {
            heights: crate::stock::gouge_heights(&part),
            tolerance,
            meant: Vec::new(),
        };
        let built =
            Playback::build_checked(&p, stock.clone(), DEFAULT_BUDGET, Some(check), |_, _| true)
                .unwrap();
        let want = gouges_one_by_one(&p, stock.clone(), &part, tolerance);
        assert_eq!(
            built.gouges, want,
            "grid {step}: threads and one by one differ"
        );
        // The pass across at -3 (Op 1, move 4: it goes down off the block)
        // and the one at -2.5 (Op 2, move 4).
        let places: Vec<(usize, usize)> = built
            .gouges
            .iter()
            .map(|g| (g.operation, g.move_index))
            .collect();
        assert_eq!(places, vec![(0, 4), (1, 4)], "grid {step}");
        assert!(
            (built.gouges[0].depth - 1.0).abs() < 1e-9,
            "{:?}",
            built.gouges[0]
        );
        assert!(
            (built.gouges[1].depth - 0.5).abs() < 1e-9,
            "{:?}",
            built.gouges[1]
        );
        assert_eq!(built.gouges[0].index, built.index_of(0, 4).unwrap());
        // The deepest is the end's gouge, as the remaining material says.
        let left = crate::stock::remaining(&built.end, &part, tolerance, 1.0);
        assert!((left.gouge - 1.0).abs() < 1e-9, "{}", left.gouge);
        // Without the check, nothing is looked for and the stock is the same.
        let plain = Playback::build(&p, stock, DEFAULT_BUDGET, |_, _| true).unwrap();
        assert!(plain.gouges.is_empty());
        assert!(plain.end.z == built.end.z);
    }
}

/// An operation that is to cut into the part gouges it only where it goes
/// deeper; the others are looked at as before, and one that passes over
/// such a cut is not blamed for it.
#[test]
fn a_cut_as_deep_as_it_is_meant_is_no_gouge() {
    let p = gouging_program();
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-2.0, -2.0, -10.0],
            max: [42.0, 32.0, 0.0],
        },
        0.25,
        1_000_000,
    );
    let part = block_part(&stock);
    let to = |depth: f64| Meant {
        depth,
        top: f64::INFINITY,
    };
    let found_by = |meant: Vec<Vec<Meant>>, p: &Program| -> Vec<(usize, usize, f64)> {
        let check = GougeCheck {
            heights: crate::stock::gouge_heights(&part),
            tolerance: 0.01,
            meant,
        };
        let built =
            Playback::build_checked(p, stock.clone(), DEFAULT_BUDGET, Some(check), |_, _| true)
                .unwrap();
        let round = |v: f64| (v * 1e6).round() / 1e6;
        let of = |g: &GougeMove| (g.operation, g.move_index, round(g.depth));
        built.gouges.iter().map(of).collect()
    };
    let found =
        |meant: &[Meant], p: &Program| found_by(meant.iter().map(|m| vec![*m]).collect(), p);
    // The first goes 1 mm into the part, the second 0.5 mm.
    assert_eq!(found(&[], &p), [(0, 4, 1.0), (1, 4, 0.5)]);
    assert_eq!(found(&[to(1.0)], &p), [(1, 4, 0.5)]);
    assert!(found(&[to(1.0), to(0.5)], &p).is_empty());
    // Deeper than meant is a gouge, as deep as it is.
    assert_eq!(found(&[to(0.9), to(0.5)], &p), [(0, 4, 1.0)]);
    // The part (at -2) higher than what the first works on is not its to
    // cut, however little it takes off.
    for (top, own) in [(-2.0, vec![]), (-2.5, vec![(0, 4, 1.0)])] {
        let first = Meant { depth: 1.0, top };
        assert_eq!(found(&[first, to(0.5)], &p), own, "{top}");
    }
    // Of several one must cover the whole cut: not one its height and
    // another its depth.
    let high = Meant {
        depth: 0.5,
        top: -2.0,
    };
    let deep = Meant {
        depth: 6.0,
        top: -8.0,
    };
    assert_eq!(
        found_by(vec![vec![high, deep], vec![high]], &p),
        [(0, 4, 1.0)]
    );
    assert!(found_by(vec![vec![deep, to(1.0)], vec![deep, high]], &p).is_empty());
    // A third passes over the first one's cut, 0.2 mm above its floor:
    // nothing; 0.2 mm below it: its own gouge.
    for (z, own) in [(-2.8, vec![]), (-3.2, vec![(2, 1, 1.2)])] {
        let mut p = p.clone();
        p.operations.push(op(
            3,
            6.0,
            vec![
                Move::Rapid {
                    to: [15.0, 15.0, 2.0],
                },
                Move::Line {
                    to: [15.0, 15.0, z],
                    feed: 800.0,
                },
                Move::Line {
                    to: [25.0, 15.0, z],
                    feed: 800.0,
                },
            ],
        ));
        let mut all = found(&[to(1.0), to(0.5)], &p);
        all.retain(|g| g.1 == 1);
        assert_eq!(all, own, "{z}");
    }
}

#[test]
fn of_what_is_meant_the_widest_are_kept() {
    let of = |top: f64, depth: f64| Meant { depth, top };
    // Those lower and no deeper than another go, as do those that cut
    // nothing.
    assert_eq!(
        Meant::widest(vec![
            of(-8.0, 2.0),
            of(0.0, 1.0),
            of(0.0, 0.3),
            of(-3.0, 0.8),
            of(0.0, 1.0),
            of(5.0, 0.0),
            of(5.0, -1.0),
        ]),
        [of(0.0, 1.0), of(-8.0, 2.0)]
    );
    assert!(Meant::widest(Vec::new()).is_empty());
}

#[test]
fn a_gouge_already_in_the_start_stock_is_no_moves() {
    // Simulating an operation after earlier ones: the earlier ones' gouge
    // is in the stock it starts from; a move over it (even on threads,
    // whose moves look at the nodes round them) is not blamed for it.
    let p = gouging_program();
    let tolerance = crate::stock::RAPID_TOLERANCE.max(0.01);
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-2.0, -2.0, -10.0],
            max: [42.0, 32.0, 0.0],
        },
        0.25,
        1_000_000,
    );
    let part = block_part(&stock);
    let check = GougeCheck {
        heights: crate::stock::gouge_heights(&part),
        tolerance,
        meant: Vec::new(),
    };
    let first = Playback::build_checked(
        &p,
        stock.clone(),
        DEFAULT_BUDGET,
        Some(check.clone()),
        |_, _| true,
    )
    .unwrap();
    assert_eq!(first.gouges.len(), 2);
    // Then a pass at -1 slanting across the -3 strip (y 12 to 18): the
    // nodes it lowers span the strip's gouged nodes, and it takes none of
    // them deeper.
    let mut next = Program::new("Part", 10.0);
    next.operations.push(op(
        3,
        6.0,
        vec![
            Move::Rapid {
                to: [-5.0, 28.0, 2.0],
            },
            Move::Line {
                to: [-5.0, 28.0, -1.0],
                feed: 800.0,
            },
            Move::Line {
                to: [45.0, 2.0, -1.0],
                feed: 800.0,
            },
            Move::Rapid {
                to: [45.0, 2.0, 2.0],
            },
        ],
    ));
    let again = Playback::build_checked(
        &next,
        first.end.clone(),
        DEFAULT_BUDGET,
        Some(check),
        |_, _| true,
    )
    .unwrap();
    assert!(again.end.z != first.end.z, "the pass cuts");
    assert!(again.gouges.is_empty(), "{:?}", again.gouges);
    assert!(gouges_one_by_one(&next, first.end.clone(), &part, tolerance).is_empty());
}

/// A ridge along X, the part of the comparisons above.
fn ridge() -> TriMesh {
    let mut mesh = TriMesh::default();
    for x in [2.0, 38.0] {
        for (y, z) in [(2.0, -8.0), (13.0, -1.5), (26.0, -8.0)] {
            mesh.vertices.push([x, y, z]);
        }
    }
    mesh.triangles = vec![
        [0, 3, 1],
        [3, 4, 1],
        [1, 4, 2],
        [4, 5, 2],
        [0, 2, 3],
        [2, 5, 3],
        [0, 1, 2],
        [3, 5, 4],
    ];
    mesh
}

/// A block 20 x 20 under an arc of radius 20 along Y, a boss (its top at
/// -2) or a hollow (its floor at -6), meshed within `deviation`, with a
/// facet in the middle.
fn arched(boss: bool, deviation: f64) -> TriMesh {
    let span = 2.0 * 0.5_f64.asin();
    let widest = 2.0 * (1.0 - deviation / 20.0).acos();
    let facets = (span / widest).ceil() as u32 | 1;
    let mut mesh = TriMesh::default();
    for i in 0..=facets {
        let a = span * (f64::from(i) / f64::from(facets) - 0.5);
        let (x, up) = (20.0 * a.sin(), 20.0 * a.cos());
        let z = if boss { -22.0 + up } else { 14.0 - up };
        for (y, z) in [(0.0, z), (20.0, z), (0.0, -15.0), (20.0, -15.0)] {
            mesh.vertices.push([x, y, z]);
        }
    }
    for i in 0..facets {
        let at = 4 * i;
        for t in [
            [0, 4, 5],
            [0, 5, 1],
            [2, 7, 6],
            [2, 3, 7],
            [2, 6, 4],
            [2, 4, 0],
            [3, 5, 7],
            [3, 1, 5],
        ] {
            mesh.triangles.push(t.map(|v: u32| at + v));
        }
    }
    let end = 4 * facets;
    mesh.triangles.extend([
        [2, 0, 1],
        [2, 1, 3],
        [end + 2, end + 1, end],
        [end + 2, end + 3, end + 1],
    ]);
    mesh
}

/// A 10 mm ball following the arc of [`arched`] across it, `deeper` than
/// its surface.
fn along_the_arc(boss: bool, deeper: f64) -> Program {
    let tip = |k: i32| {
        let a = 0.005 * f64::from(k);
        let z = if boss {
            -22.0 + 25.0 * a.cos()
        } else {
            14.0 - 15.0 * a.cos()
        };
        let out = if boss { 25.0 } else { 15.0 };
        [out * a.sin(), 10.0, z - 5.0 - deeper]
    };
    let above = |k: i32| Move::Rapid {
        to: [tip(k)[0], 10.0, 2.0],
    };
    let mut moves = vec![above(-80)];
    moves.extend((-80..=80).map(|k| Move::Line {
        to: tip(k),
        feed: 800.0,
    }));
    moves.push(above(80));
    let mut cut = op(1, 10.0, moves);
    cut.tool.shape = crate::tool::ToolShape::BallEndMill;
    let mut p = Program::new("Part", 10.0);
    p.operations.push(cut);
    p
}

/// What the timeline (the moves that gouge, and how deep the end's stock
/// lies in the part) and Compare to Part say of the ball `deeper` than an
/// arc meshed within `deviation`.
fn told_of_the_arc(boss: bool, deviation: f64, deeper: f64) -> (usize, f64, Option<f64>) {
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-12.0, -2.0, -15.0],
            max: [12.0, 22.0, 0.0],
        },
        0.25,
        100_000,
    );
    let mesh = arched(boss, deviation);
    let part = HeightMap::top_of_mesh(stock.grid, stock.bottom, &mesh);
    let tolerance = 0.01;
    let check = GougeCheck {
        heights: crate::stock::gouge_heights(&part),
        tolerance,
        meant: Vec::new(),
    };
    let p = along_the_arc(boss, deeper);
    let built =
        Playback::build_checked(&p, stock, DEFAULT_BUDGET, Some(check), |_, _| true).unwrap();
    let deepest = crate::stock::remaining(&built.end, &part, tolerance, 1.0).gouge;
    let measured = PartDistance::new(&mesh, built.end.grid);
    let reach = crate::stock::compare::REACH;
    let mut following = Following::new(&measured, reach);
    following.follow(
        &measured,
        &built.end,
        reach,
        (0.0, crate::stock::compare::TOLERANCE),
        &crate::stock::tiles::Tiles::all(&built.end.grid),
    );
    let compared = following.report(&measured).worst_gouge;
    (built.gouges.len(), deepest, compared.map(|w| w.thickness))
}

/// The part is meshed within 0.005 mm for what a cut is held against: a
/// ball exactly on a curved face is no gouge, and one 0.1 or 0.3 too deep
/// is told as deep as it is. Meshed within 0.05, as the grid alone would
/// have it, a hollow is said to be cut into where it is cut right.
#[test]
fn an_exact_cut_of_a_curved_face_is_no_gouge_and_a_true_one_is_told() {
    for boss in [false, true] {
        let (moves, _, compared) = told_of_the_arc(boss, 0.005, 0.0);
        assert_eq!((moves, compared), (0, None), "boss {boss}");
        for deeper in [0.1, 0.3] {
            let (moves, deepest, compared) = told_of_the_arc(boss, 0.005, deeper);
            assert!(moves > 0, "boss {boss}, {deeper} too deep");
            assert!(
                (deepest - deeper).abs() < 0.01,
                "boss {boss}, {deeper} too deep: {deepest}"
            );
            let compared = compared.expect("a gouge in Compare to Part");
            assert!(
                (compared - deeper).abs() < 0.01,
                "boss {boss}, {deeper} too deep: {compared}"
            );
        }
    }
    let (moves, ..) = told_of_the_arc(false, 0.05, 0.0);
    assert!(moves > 0, "a coarse mesh stands in the hollow");
}
