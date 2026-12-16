// SPDX-License-Identifier: MIT
//! Simulate's speed (simulation S4d): heavy programs through the stages the
//! player waits on, timed, against targets. Run in release:
//!
//!   cargo run --release -p mitcad-cam --example sim_bench [-- --quick]
//!
//! Stages, as the model's `cam_playback` session runs them on Simulate's
//! Normal grid (down to 0.05 mm, at most a million nodes):
//! - **build**: the program cut once with its keyframes (`Playback::build`),
//!   what Simulate waits on before the first picture;
//! - **part**: the part's heights on the grid (`HeightMap::top_of_mesh`)
//!   and the material left at the end (`stock::remaining`);
//! - **first**: the first answer's heights as runs, written as JSON;
//! - **frame**: a frame of play at 10x (seek, the changes since the last
//!   frame as runs, JSON): the mean and the slowest.
//! - **compare** (S6): the stock compared with the part (`stock::compare`):
//!   the part made ready and the whole stock at the end measured; then per
//!   frame of play the nodes changed measured again, the classes and their
//!   changes as runs.
//!
//! Targets: build + part + first under 5 s (first picture under 1 s once
//! the player plays while it builds), a frame under 10 ms; the whole
//! compare under 1 s, a compared frame under 30 ms.

use std::time::Instant;

use mitcad_cam::collision::TriMesh;
use mitcad_cam::machine::Bounds;
use mitcad_cam::playback::{DEFAULT_BUDGET, Playback};
use mitcad_cam::program::{Coolant, Program, ProgramOp, SpindleDirection};
use mitcad_cam::stock::compare::{self, Comparison, PartDistance};
use mitcad_cam::stock::{HeightMap, remaining};
use mitcad_cam::tool::{Tool, ToolShape};
use mitcad_cam::toolpath::{Move, Toolpath};

const FINEST: f64 = 0.05;
const MAX_NODES: usize = 1_000_000;

fn op(name: &str, tool: Tool, moves: Vec<Move>) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.to_owned(),
        tool,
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

fn shaped(number: u32, diameter: f64, shape: ToolShape) -> Tool {
    Tool {
        shape,
        ..Tool::flat_end_mill(number, diameter)
    }
}

/// A smooth surface for 3D work and its part: gentle waves 0 to -8.
fn wave(x: f64, y: f64) -> f64 {
    -4.0 + 2.5 * (x / 17.0).sin() * (y / 13.0).cos() + 1.5 * ((x + y) / 23.0).sin()
}

/// A part mesh of `z(x, y)` over the box on a `n x m` lattice.
fn surface(
    min: [f64; 2],
    max: [f64; 2],
    n: usize,
    m: usize,
    z: impl Fn(f64, f64) -> f64,
) -> TriMesh {
    let mut vertices = Vec::with_capacity((n + 1) * (m + 1));
    for j in 0..=m {
        for i in 0..=n {
            let x = min[0] + (max[0] - min[0]) * i as f64 / n as f64;
            let y = min[1] + (max[1] - min[1]) * j as f64 / m as f64;
            vertices.push([x, y, z(x, y)]);
        }
    }
    let mut triangles = Vec::with_capacity(n * m * 2);
    for j in 0..m {
        for i in 0..n {
            let a = (j * (n + 1) + i) as u32;
            let b = a + 1;
            let c = a + (n + 1) as u32 + 1;
            let d = a + (n + 1) as u32;
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    TriMesh {
        vertices,
        triangles,
    }
}

struct Case {
    name: &'static str,
    bounds: Bounds,
    program: Program,
    part: TriMesh,
    tolerance_spacing: f64,
}

/// A 150 x 100 plate 30 deep roughed with a 12 mm end mill in offset loops
/// (as Adaptive leaves it, 1 mm segments), 1.5 mm steps down to -15.
fn plate_rough(scale: usize) -> Case {
    let mut moves = vec![Move::Rapid {
        to: [-10.0, -10.0, 5.0],
    }];
    let levels = 10 / scale.max(1);
    for level in 1..=levels {
        let z = -1.5 * level as f64;
        let mut inset = 0.0;
        while inset < 45.0 {
            let (x0, y0, x1, y1) = (-5.0 + inset, -5.0 + inset, 155.0 - inset, 105.0 - inset);
            let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
            moves.push(Move::Line {
                to: [x0, y0, z],
                feed: 1500.0,
            });
            for w in corners.windows(2) {
                let (a, b) = (w[0], w[1]);
                let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                let steps = length.ceil() as usize;
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    moves.push(Move::Line {
                        to: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, z],
                        feed: 3000.0,
                    });
                }
            }
            inset += 4.8;
        }
    }
    let mut program = Program::new("Plate", 10.0);
    program
        .operations
        .push(op("Adaptive 1", Tool::flat_end_mill(1, 12.0), moves));
    Case {
        name: "plate rough (12 mm, offset loops)",
        bounds: Bounds {
            min: [0.0, 0.0, -30.0],
            max: [150.0, 100.0, 0.0],
        },
        program,
        part: surface([0.0, 0.0], [150.0, 100.0], 1, 1, |_, _| -15.0),
        tolerance_spacing: 12.0,
    }
}

/// A 150 x 100 wave surface finished with a 6 mm ball end mill: rows along
/// X 0.15 mm apart, 0.2 mm segments (about 500,000 moves).
fn ball_finish(scale: usize) -> Case {
    let stepover = 0.15 * scale as f64;
    let segment = 0.2;
    let mut moves = vec![Move::Rapid {
        to: [-4.0, 0.0, 5.0],
    }];
    let rows = (100.0 / stepover) as usize;
    let columns = (158.0 / segment) as usize;
    for row in 0..=rows {
        let y = row as f64 * stepover;
        for c in 0..=columns {
            let k = if row % 2 == 0 { c } else { columns - c };
            let x = -4.0 + k as f64 * segment;
            moves.push(Move::Line {
                to: [x, y, wave(x.clamp(0.0, 150.0), y)],
                feed: 2500.0,
            });
        }
    }
    let mut program = Program::new("Waves", 10.0);
    program.operations.push(op(
        "Parallel 1",
        shaped(2, 6.0, ToolShape::BallEndMill),
        moves,
    ));
    Case {
        name: "3D ball finish (6 mm ball, 0.15 mm rows)",
        bounds: Bounds {
            min: [0.0, 0.0, -20.0],
            max: [150.0, 100.0, 0.0],
        },
        program,
        part: surface([0.0, 0.0], [150.0, 100.0], 300, 200, wave),
        tolerance_spacing: 6.0,
    }
}

/// A 100 x 100 face engraved with a 90 degree V-bit: short strokes 0.3 mm
/// deep in a lattice of small letters (about 60,000 moves).
fn engrave(scale: usize) -> Case {
    let mut moves = vec![Move::Rapid {
        to: [0.0, 0.0, 2.0],
    }];
    let pitch = 2.5 * scale as f64;
    let mut y = 2.0;
    while y < 98.0 {
        let mut x = 2.0;
        while x < 98.0 {
            moves.push(Move::Rapid { to: [x, y, 1.0] });
            moves.push(Move::Line {
                to: [x, y, -0.3],
                feed: 300.0,
            });
            // A small "N": up, across down, up; in 0.25 mm segments.
            let strokes = [[0.0, 1.6], [1.0, 0.0], [1.0, 1.6]];
            let mut at = [x, y];
            for s in strokes {
                let to = [x + s[0], y + s[1]];
                let length = ((to[0] - at[0]).powi(2) + (to[1] - at[1]).powi(2)).sqrt();
                let steps = (length / 0.25).ceil() as usize;
                for k in 1..=steps {
                    let t = k as f64 / steps as f64;
                    moves.push(Move::Line {
                        to: [
                            at[0] + (to[0] - at[0]) * t,
                            at[1] + (to[1] - at[1]) * t,
                            -0.3,
                        ],
                        feed: 800.0,
                    });
                }
                at = to;
            }
            moves.push(Move::Rapid {
                to: [at[0], at[1], 1.0],
            });
            x += pitch;
        }
        y += pitch;
    }
    let mut program = Program::new("Plate", 10.0);
    program.operations.push(op(
        "Engrave 1",
        shaped(
            3,
            3.0,
            ToolShape::VBit {
                angle: 90.0,
                tip_diameter: 0.0,
            },
        ),
        moves,
    ));
    Case {
        name: "engraving (90 deg V-bit, 0.25 mm segments)",
        bounds: Bounds {
            min: [0.0, 0.0, -10.0],
            max: [100.0, 100.0, 0.0],
        },
        program,
        part: surface([0.0, 0.0], [100.0, 100.0], 1, 1, |_, _| -0.3),
        tolerance_spacing: 3.0,
    }
}

/// A 600 x 400 plate faced with a 50 mm face mill (40 mm rows) and pocketed
/// with a 10 mm end mill: a big grid, few moves.
fn big_plate(_scale: usize) -> Case {
    let mut face = vec![Move::Rapid {
        to: [-30.0, 0.0, 5.0],
    }];
    let mut y = 0.0;
    let mut row = 0;
    while y <= 400.0 {
        let (x0, x1) = if row % 2 == 0 {
            (-30.0, 630.0)
        } else {
            (630.0, -30.0)
        };
        face.push(Move::Line {
            to: [x0, y, -1.0],
            feed: 2000.0,
        });
        face.push(Move::Line {
            to: [x1, y, -1.0],
            feed: 4000.0,
        });
        y += 40.0;
        row += 1;
    }
    let mut pocket = vec![Move::Rapid {
        to: [50.0, 50.0, 5.0],
    }];
    for level in 1..=8 {
        let z = -1.0 - 2.0 * level as f64;
        let mut inset = 0.0;
        while inset < 95.0 {
            let (x0, y0, x1, y1) = (50.0 + inset, 50.0 + inset, 550.0 - inset, 350.0 - inset);
            for p in [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]] {
                pocket.push(Move::Line {
                    to: [p[0], p[1], z],
                    feed: 2500.0,
                });
            }
            inset += 6.0;
        }
    }
    let mut program = Program::new("Big plate", 10.0);
    program
        .operations
        .push(op("Face 1", Tool::flat_end_mill(4, 50.0), face));
    program
        .operations
        .push(op("Pocket 1", Tool::flat_end_mill(5, 10.0), pocket));
    Case {
        name: "big plate 600 x 400 (face + pocket)",
        bounds: Bounds {
            min: [0.0, 0.0, -25.0],
            max: [600.0, 400.0, 0.0],
        },
        program,
        part: surface([0.0, 0.0], [600.0, 400.0], 1, 1, |_, _| -17.0),
        tolerance_spacing: 10.0,
    }
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn run(case: Case, frames: usize) -> bool {
    let moves: usize = case
        .program
        .operations
        .iter()
        .map(|o| o.toolpath.moves.len())
        .sum();
    let stock = HeightMap::of_box(&case.bounds, FINEST, MAX_NODES);
    let g = stock.grid;
    println!(
        "\n{}: {} moves, grid {} x {} = {} nodes, step {:.3} mm",
        case.name,
        moves,
        g.nx,
        g.ny,
        g.nodes(),
        g.step[0].max(g.step[1])
    );

    let t = Instant::now();
    let mut playback = Playback::build(&case.program, stock.clone(), DEFAULT_BUDGET, |_, _| true)
        .unwrap_or_else(|_| panic!("stopped"));
    let build = ms(t);
    let (frames_kept, interval) = playback.keyframes();

    let t = Instant::now();
    let part = HeightMap::top_of_mesh(g, case.bounds.min[2], &case.part);
    let left = remaining(&playback.end, &part, 0.01, case.tolerance_spacing);
    let part_ms = ms(t);

    let t = Instant::now();
    let first = serde_json::to_string(&stock.runs()).unwrap_or_default();
    let part_json = serde_json::to_string(&part.runs()).unwrap_or_default();
    let first_ms = ms(t);

    // Frames of play at 10x through the first part of the program: each
    // frame a few moves on, the move in flight cut to its share.
    let step = (moves / 2000).max(1);
    let mut shown: Option<HeightMap> = None;
    let mut times = Vec::with_capacity(frames);
    let mut bytes = 0usize;
    for f in 0..frames {
        let t = Instant::now();
        let done = (f * step).min(moves);
        let (map, _tip) = playback.seek_partial(done, 0.5);
        let runs = match &shown {
            Some(before) => map.runs_since(before),
            None => map.runs(),
        };
        let text = serde_json::to_string(&runs).unwrap_or_default();
        bytes += text.len();
        shown = Some(map);
        times.push(ms(t));
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
    let worst = times.last().copied().unwrap_or(0.0);
    let median = times.get(times.len() / 2).copied().unwrap_or(0.0);

    // S6: the part made ready, the whole stock at the end compared; then
    // frames of play with the changed nodes compared again.
    let t = Instant::now();
    let measure = PartDistance::new(&case.part, g);
    let ready_ms = ms(t);
    let t = Instant::now();
    let mut cmp = Comparison::new(&measure, compare::REACH);
    cmp.update(&measure, &playback.end, compare::REACH);
    let classes = cmp.classes(&measure, 0.0, compare::TOLERANCE);
    let report = cmp.report(&measure, 0.0, compare::TOLERANCE);
    let whole_ms = ms(t);
    let mut cmp = Comparison::new(&measure, compare::REACH);
    let mut sent: Option<Vec<u8>> = None;
    let mut ctimes = Vec::with_capacity(frames);
    let mut measured = 0usize;
    for f in 0..frames {
        let done = (f * step).min(moves);
        let (map, _tip) = playback.seek_partial(done, 0.5);
        let t = Instant::now();
        measured += cmp.update(&measure, &map, compare::REACH);
        let now = cmp.classes(&measure, 0.0, compare::TOLERANCE);
        let runs = match &sent {
            Some(before) => compare::class_runs_since(&now, before),
            None => compare::class_runs(&now),
        };
        let _ = serde_json::to_string(&runs).unwrap_or_default();
        sent = Some(now);
        if f > 0 {
            ctimes.push(ms(t));
        }
    }
    ctimes.sort_by(|a, b| a.total_cmp(b));
    let cmedian = ctimes.get(ctimes.len() / 2).copied().unwrap_or(0.0);
    let cworst = ctimes.last().copied().unwrap_or(0.0);
    let ok_compare = ready_ms + whole_ms < 1000.0 && cmedian < 30.0;

    // The stock at the end, bit for bit: a speed-up must not change it.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for z in &playback.end.z {
        for b in z.to_bits().to_le_bytes() {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    println!(
        "  end   {hash:016x}  removed {:.6} mm3, {} rapid cut(s)",
        playback.removed,
        playback.rapid_cuts.len()
    );
    let total = build + part_ms + first_ms;
    let ok_total = total < 5000.0;
    let ok_frame = median < 10.0;
    println!(
        "  build {build:8.0} ms  ({frames_kept} keyframes {interval} moves apart, {:.1} MB)",
        playback.keyframe_bytes() as f64 / 1e6
    );
    println!(
        "  part  {part_ms:8.0} ms  (max left {:.2} mm, {} triangles)",
        left.max,
        case.part.triangles.len()
    );
    println!(
        "  first {first_ms:8.0} ms  ({:.1} + {:.1} MB JSON)",
        first.len() as f64 / 1e6,
        part_json.len() as f64 / 1e6
    );
    println!(
        "  total {total:8.0} ms  {}",
        if ok_total {
            "ok (< 5 s)"
        } else {
            "SLOW (target 5 s)"
        }
    );
    println!(
        "  frame median {median:.1} ms, mean {mean:.1}, worst {worst:.1} ({} frames, {:.0} KB/frame)  {}",
        times.len(),
        bytes as f64 / times.len().max(1) as f64 / 1e3,
        if ok_frame {
            "ok (< 10 ms)"
        } else {
            "SLOW (target 10 ms)"
        }
    );
    println!(
        "  compare ready {ready_ms:.0} ms + whole {whole_ms:.0} ms (worst left {:.2}, gouge {:.2}, {} of {} nodes cut); frame median {cmedian:.1} ms, worst {cworst:.1} ({:.0} nodes/frame)  {}",
        report.worst_left.as_ref().map_or(0.0, |w| w.thickness),
        report.worst_gouge.as_ref().map_or(0.0, |w| w.thickness),
        classes.iter().filter(|&&c| c == 0).count(),
        classes.len(),
        measured as f64 / frames.max(1) as f64,
        if ok_compare {
            "ok (< 1 s, < 30 ms)"
        } else {
            "SLOW (target 1 s, 30 ms)"
        }
    );
    ok_total && ok_frame && ok_compare
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    // Only the cases whose names hold this text (`--only ball`).
    let args: Vec<String> = std::env::args().collect();
    let only = args
        .iter()
        .position(|a| a == "--only")
        .and_then(|k| args.get(k + 1))
        .cloned();
    let scale = if quick { 4 } else { 1 };
    let frames = if quick { 60 } else { 300 };
    println!(
        "Simulate benchmark (S4d), Normal grid: down to {FINEST} mm, at most {MAX_NODES} nodes{}",
        if quick {
            ", quick (lighter programs)"
        } else {
            ""
        }
    );
    let mut all = true;
    for case in [
        plate_rough(scale),
        ball_finish(scale),
        engrave(scale),
        big_plate(scale),
    ] {
        if only
            .as_ref()
            .is_some_and(|o| !case.name.contains(o.as_str()))
        {
            continue;
        }
        all &= run(case, frames);
    }
    println!(
        "\n{}",
        if all {
            "All within targets."
        } else {
            "Some cases miss their targets."
        }
    );
}
