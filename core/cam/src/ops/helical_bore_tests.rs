// SPDX-License-Identifier: MIT
//! Helical Bore on synthetic holes (mitcad#6014): one a little wider than
//! the tool, one three times as wide (no core left), a through hole,
//! holes of two sizes, the refusals, and the helix in the programs.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use super::*;
use crate::gcode::{GcodeReader, Motion};
use crate::machine::Bounds;
use crate::post::{PostSettings, dialect, dialects, post};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::stock::{HeightMap, MAX_NODES, finest_step, remaining, simulate};
use crate::tool::ToolShape;
use crate::toolpath::{Move, move_points};

fn tool() -> Tool {
    Tool::flat_end_mill(1, 6.0)
}

fn hole(center: [f64; 2], diameter: f64, bottom: f64) -> BoreHole {
    BoreHole {
        center,
        diameter,
        bottom,
    }
}

/// `holes` bored from Z0, 1 mm a turn, with a finishing pass at 500.
fn op(holes: Vec<BoreHole>) -> HelicalBoreOp {
    HelicalBoreOp {
        holes,
        top: 0.0,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: Some(1.0),
        },
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        pitch: 1.0,
        angle: None,
        stepover: None,
        direction: Direction::Climb,
        stock_to_leave: 0.0,
        finish: Some(BoreFinish {
            stock: None,
            feed: Some(500.0),
        }),
    }
}

/// Every whole turn: its radius, where it starts and ends in Z, its feed
/// and whether it runs counter-clockwise.
#[derive(Debug)]
struct Turn {
    center: [f64; 2],
    radius: f64,
    from: f64,
    to: f64,
    feed: f64,
    ccw: bool,
}

fn turns(p: &Toolpath) -> Vec<Turn> {
    let mut out = Vec::new();
    let mut at = [0.0; 3];
    for m in &p.moves {
        if let Move::Arc {
            to,
            center,
            ccw,
            feed,
        } = *m
            && at[0] == to[0]
            && at[1] == to[1]
        {
            out.push(Turn {
                center,
                radius: (to[0] - center[0]).hypot(to[1] - center[1]),
                from: at[2],
                to: to[2],
                feed,
                ccw,
            });
        }
        at = m.to();
    }
    out
}

/// Nothing goes straight down below the top, nor up while it cuts, and no
/// cut comes nearer a hole's wall than the tool's radius.
fn assert_bored(o: &HelicalBoreOp, p: &Toolpath, tool: &Tool) {
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        let to = m.to();
        match m {
            Move::Line { .. } => assert!(to[2] >= o.top, "a plunge: {m:?}"),
            Move::Rapid { .. } => assert!(to[2] >= at[2] || to[2] >= o.top, "{m:?}"),
            Move::Arc { .. } => {
                assert!(to[2] <= at[2], "goes up: {m:?}");
                for q in move_points(at, m, 1e-6) {
                    assert!(
                        o.holes.iter().any(|h| {
                            (q[0] - h.center[0]).hypot(q[1] - h.center[1]) + tool.radius()
                                <= h.diameter / 2.0 + 1e-6
                                && q[2] >= h.bottom - 1e-9
                        }),
                        "past a wall or a floor: {q:?}"
                    );
                }
            }
        }
        at = to;
    }
    assert_eq!(p.moves.last().unwrap().to()[2], o.heights.clearance);
}

fn program(path: Toolpath, tool: Tool) -> Program {
    let mut program = Program::new("Bore", 15.0);
    program.operations.push(ProgramOp {
        copy: None,
        name: "Helical Bore 1".into(),
        tool,
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: path,
        notes: String::new(),
    });
    program
}

/// The stock (40 x 40, 15 deep) as `o` cuts it, against the part with the
/// holes in it: no core left, no gouge, no rapid into it.
fn assert_simulates(o: &HelicalBoreOp, tool: &Tool) {
    let program = program(helical_bore(o, tool).unwrap(), tool.clone());
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-20.0, -20.0, -15.0],
            max: [20.0, 20.0, 0.0],
        },
        finest_step(&program),
        MAX_NODES,
    );
    let mut part = stock.clone();
    let g = part.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            for h in &o.holes {
                // (The simulation goes round in chords up to 0.05 mm short
                // of the wall.)
                let r = (g.x(i) - h.center[0]).hypot(g.y(j) - h.center[1]);
                if r < h.diameter / 2.0 - 0.1 {
                    part.z[g.index(i, j)] = h.bottom;
                }
            }
        }
    }
    let sim = simulate(&program, stock, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let left = remaining(&sim.stock, &part, 0.01, 1.0);
    assert!(left.max <= 0.01, "left standing: {:?}", left.thickest);
    assert!(left.beside <= 0.01, "left in a through hole: {left:?}");
    assert!(left.gouges.is_empty(), "{:?}", left.gouges);
}

#[test]
fn a_hole_hardly_wider_than_the_tool_is_one_helix_a_level_turn_and_a_finishing_pass() {
    // 1.05 times the 6 mm tool, blind, 10 deep.
    let o = op(vec![hole([5.0, 4.0], 6.3, -10.0)]);
    let p = helical_bore(&o, &tool()).unwrap();
    assert_bored(&o, &p, &tool());
    // 0.15 mm of room: a quarter of it left for the finishing pass.
    let rings = o.rings(&tool(), 6.3).unwrap();
    assert_eq!(rings.rough.len(), 1);
    assert!((rings.rough[0] - 0.1125).abs() < 1e-9, "{rings:?}");
    assert!((rings.finish.unwrap() - 0.15).abs() < 1e-9, "{rings:?}");
    let turns = turns(&p);
    assert_eq!(turns.len(), 2 * 11, "{turns:?}");
    for (pass, radius) in turns.chunks(11).zip([0.1125, 0.15]) {
        for (k, t) in pass.iter().enumerate() {
            assert!((t.radius - radius).abs() < 1e-9, "{t:?}");
            assert!((t.from + k.min(10) as f64).abs() < 1e-9, "{t:?}");
            assert!((t.to + (k + 1).min(10) as f64).abs() < 1e-9, "{t:?}");
            assert!(t.ccw, "climb milling inside a hole: {t:?}");
        }
        // The level turn cleans the last one's slope off the floor.
        assert_eq!([pass[10].from, pass[10].to], [-10.0, -10.0]);
    }
    // The level turns at the cutting feed and the finishing pass's; so
    // steep a helix goes down at the plunge feed at most.
    assert_eq!([turns[10].feed, turns[21].feed], [1000.0, 500.0]);
    for t in turns.iter().filter(|t| t.to < t.from) {
        let length = (2.0 * PI * t.radius).hypot(1.0);
        assert!(t.feed / length <= 300.0 + 1e-6, "{t:?}");
        assert!(t.feed <= 500.0, "{t:?}");
    }
    assert_simulates(&o, &tool());
}

#[test]
fn a_hole_three_times_the_tool_keeps_no_core() {
    let o = op(vec![hole([0.0, 0.0], 18.0, -10.0)]);
    let p = helical_bore(&o, &tool()).unwrap();
    assert_bored(&o, &p, &tool());
    // The first helix within the tool's radius, each next one at most a
    // stepover (2.4 mm) wider, then the wall 0.1 mm on.
    let rings = o.rings(&tool(), 18.0).unwrap();
    assert!((rings.rough[0] - 2.7).abs() < 1e-9, "{rings:?}");
    assert!(
        rings.rough.windows(2).all(|w| w[1] - w[0] <= 2.4 + 1e-9),
        "{rings:?}"
    );
    assert_eq!(*rings.rough.last().unwrap(), 5.9);
    assert_eq!(rings.finish, Some(6.0));
    assert_simulates(&o, &tool());
    // A bull nose's corners leave no ridge or point on the floor within
    // the reach of its flat (4 mm wide).
    let mut bull = tool();
    bull.shape = ToolShape::BullNose { corner_radius: 1.0 };
    let program = program(helical_bore(&o, &bull).unwrap(), bull);
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-10.0, -10.0, -15.0],
            max: [10.0, 10.0, 0.0],
        },
        0.25,
        MAX_NODES,
    );
    let cut = simulate(&program, stock, None, |_, _| {}).stock;
    let g = cut.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            if g.x(i).hypot(g.y(j)) < 7.8 {
                assert!((cut.at(i, j) + 10.0).abs() < 0.01, "{} {}", g.x(i), g.y(j));
            }
        }
    }
}

#[test]
fn a_through_hole_goes_to_the_stocks_bottom() {
    let o = op(vec![hole([2.0, 0.0], 10.0, -15.0)]);
    assert_bored(&o, &helical_bore(&o, &tool()).unwrap(), &tool());
    assert_simulates(&o, &tool());
}

#[test]
fn holes_of_two_sizes_are_cut_nearest_first_each_to_its_depth() {
    let holes = vec![
        hole([14.0, 0.0], 8.0, -6.0),
        hole([-5.0, -5.0], 14.0, -12.0),
        hole([12.0, 12.0], 8.0, -9.0),
    ];
    let o = op(holes);
    let p = helical_bore(&o, &tool()).unwrap();
    assert_bored(&o, &p, &tool());
    let mut order: Vec<([f64; 2], f64)> = Vec::new();
    for t in turns(&p) {
        match order.last_mut() {
            Some((center, low)) if *center == t.center => *low = low.min(t.to),
            _ => order.push((t.center, t.to)),
        }
    }
    assert_eq!(
        order,
        [
            ([-5.0, -5.0], -12.0),
            ([14.0, 0.0], -6.0),
            ([12.0, 12.0], -9.0)
        ]
    );
    assert_simulates(&o, &tool());
}

#[test]
fn the_angle_the_direction_and_no_finishing_pass() {
    let mut o = op(vec![hole([0.0, 0.0], 10.0, -3.0)]);
    o.finish = None;
    o.angle = Some(2.0);
    o.direction = Direction::Conventional;
    o.stock_to_leave = 0.2;
    let p = helical_bore(&o, &tool()).unwrap();
    let turns = turns(&p);
    assert!(turns.iter().all(|t| !t.ccw), "{turns:?}");
    // One helix, 0.2 mm off the wall: 1.8 mm round goes down 0.395 mm a
    // turn at 2 degrees, so 8 turns, then the level one.
    assert_eq!(turns.len(), 9, "{turns:?}");
    assert!((turns[0].radius - 1.8).abs() < 1e-9, "{turns:?}");
    for t in &turns {
        let slope = (t.from - t.to) / (2.0 * PI * t.radius);
        assert!(slope <= 2f64.to_radians().tan() + 1e-9, "{t:?}");
    }
}

#[test]
fn what_does_not_fit_is_refused_in_words() {
    let refused = |o: &HelicalBoreOp, words: &str| {
        let e = helical_bore(o, &tool()).unwrap_err();
        assert!(e.message.contains(words), "{}", e.message);
        e
    };
    for diameter in [5.0, 6.0] {
        let e = refused(
            &op(vec![
                hole([0.0, 0.0], 10.0, -5.0),
                hole([9.0, 8.0], diameter, -5.0),
            ]),
            "The tool is as wide as the hole or wider",
        );
        assert_eq!(e.at, Some([9.0, 8.0, 0.0]));
    }
    let bore = || op(vec![hole([0.0, 0.0], 10.0, -5.0)]);
    let mut o = bore();
    o.pitch = 18.5;
    refused(&o, "deeper than the tool's flutes are long");
    let mut o = bore();
    o.holes[0].bottom = -30.0;
    refused(&o, "deeper than the tool sticks out");
    let mut o = bore();
    o.holes[0].bottom = 0.0;
    refused(&o, "The bottom must be below the top.");
    let mut o = bore();
    o.finish = Some(BoreFinish {
        stock: Some(2.0),
        feed: None,
    });
    refused(&o, "The finishing pass's stock takes all the room");
    let mut o = bore();
    o.stock_to_leave = 2.0;
    refused(&o, "The stock to leave takes all the room");
    let mut o = bore();
    o.angle = Some(0.001);
    refused(&o, "too many turns");
    let mut o = bore();
    o.stepover = Some(7.0);
    refused(&o, "the width the tool's end cuts flat");
    refused(&op(Vec::new()), "has no holes");
    let mut ball = tool();
    ball.shape = ToolShape::BallEndMill;
    assert!(helical_bore(&bore(), &ball).is_err());
}

#[test]
fn the_programs_write_the_helix_as_arcs_or_short_lines() {
    let o = op(vec![hole([20.0, 15.0], 10.0, -10.0)]);
    let program = program(helical_bore(&o, &tool()).unwrap(), tool());
    // The program's cuts read back, and how many of its arcs go down.
    let read = |text: &str| {
        let mut reader = GcodeReader::new(
            [Some([0.0; 3]), None, None, None, None, None],
            BTreeMap::new(),
        );
        let (mut helices, mut arcs, mut lowest) = (0, 0, f64::INFINITY);
        for m in reader.read(text).unwrap() {
            let Some((from, to)) = m.ends() else {
                continue;
            };
            if m.motion == Motion::Rapid {
                continue;
            }
            assert!(to[2] <= from[2] + 0.0005, "goes up at line {}", m.line);
            if matches!(m.motion, Motion::Arc { .. }) {
                arcs += 1;
                helices += usize::from(to[2] < from[2] - 0.0005);
            }
            for q in m.points(0.001) {
                let r = (q[0] - 20.0).hypot(q[1] - 15.0);
                assert!(r <= 2.0 + 0.002, "past the wall at line {}", m.line);
            }
            lowest = lowest.min(to[2]);
        }
        assert!((lowest + 10.0).abs() < 0.0005, "{lowest}");
        (helices, arcs)
    };
    let arcs = PostSettings::default();
    let linuxcnc = dialect("linuxcnc").unwrap();
    let text = post(&program, linuxcnc.as_ref(), &arcs, None).unwrap();
    // 10 turns down in the roughing and the finishing pass.
    assert_eq!(read(&text).0, 20, "{text}");
    assert!(text.contains("G3 X22 Y15 Z-1 I-2 J0"), "{text}");
    // Without arcs: short lines round the same helix.
    let lines = PostSettings {
        arcs: false,
        ..PostSettings::default()
    };
    let grbl = dialect("grbl").unwrap();
    let text = post(&program, grbl.as_ref(), &lines, None).unwrap();
    assert_eq!(read(&text).1, 0, "{text}");
    // Every milling dialect takes it.
    for d in dialects() {
        let text = post(&program, d.as_ref(), &arcs, None)
            .unwrap_or_else(|e| panic!("{}: {}", d.id(), e.message));
        assert!(
            !d.supports_arcs() || text.contains("Z-10"),
            "{}: {text}",
            d.id()
        );
    }
}
