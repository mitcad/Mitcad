// SPDX-License-Identifier: MIT
//! The ramp down the contour (mitcad#3017): a closed outline gone round and
//! round going down steadily, an open one back and forth an even number
//! of laps, each then once along it at the bottom; the angle, the most a
//! lap and the ramp feed; the program it posts and what the stock
//! simulation makes of it; the refusals. Beside an open outline
//! (mitcad#3045) the laps go down along the outline itself, the leads and
//! the tangential extension level at the cutting feed, and those that
//! would cut into the part are refused.

use std::collections::BTreeMap;

use super::*;
use crate::gcode::{GcodeReader, Motion};
use crate::geom::Vertex;
use crate::machine::Bounds;
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::stock::{HeightMap, MAX_NODES, finest_step, remaining, simulate};
use crate::toolpath::{Move, move_length, move_points};

const P3_TOL: f64 = 1e-9;

fn ramp(angle: f64) -> ContourRamp {
    ContourRamp {
        angle,
        max_stepdown: None,
        feed: None,
    }
}

/// A Contour 10 mm deep (step down 5) along `contours`, ramped down.
fn op(contours: Vec<Contour>, side: Side, ramp: ContourRamp) -> ContourOp {
    ContourOp {
        contours,
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -10.0,
            step_down: 5.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        tabs: None,
        ramp: Some(ramp),
        lead: None,
        extension: 0.0,
        sides: Vec::new(),
        finishing: None,
        finish_feed: None,
        repeat_finishing: false,
        finishing_overlap: 0.0,
        finishing_stepdowns: None,
        finish_at_final_depth: false,
        order_by_depth: false,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

/// A round hole of radius 8 cut inside with a 6 mm tool: the tool center
/// runs round a circle of radius 5 about (0, 0).
fn hole(ramp: ContourRamp) -> ContourOp {
    op(vec![Contour::circle([0.0, 0.0], 8.0)], Side::Inside, ramp)
}

/// A 20 mm line cut on the line.
fn line_op(ramp: ContourRamp) -> ContourOp {
    op(
        vec![Contour::open(vec![
            Vertex::line(0.0, 0.0),
            Vertex::line(20.0, 0.0),
        ])],
        Side::On,
        ramp,
    )
}

fn tool() -> Tool {
    Tool::flat_end_mill(1, 6.0)
}

/// The cuts (every move but the rapids) with where each starts.
fn cuts(p: &Toolpath) -> Vec<([f64; 3], Move)> {
    let mut out = Vec::new();
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        if !matches!(m, Move::Rapid { .. }) {
            out.push((at, *m));
        }
        at = m.to();
    }
    out
}

fn feed_of(m: &Move) -> f64 {
    match m {
        Move::Line { feed, .. } | Move::Arc { feed, .. } => *feed,
        Move::Rapid { .. } => f64::NAN,
    }
}

/// How far a move runs in the plan (X and Y only).
fn plan_length(from: [f64; 3], m: &Move) -> f64 {
    let level = match *m {
        Move::Line { to, feed } => Move::Line {
            to: [to[0], to[1], from[2]],
            feed,
        },
        Move::Arc {
            to,
            center,
            ccw,
            feed,
        } => Move::Arc {
            to: [to[0], to[1], from[2]],
            center,
            ccw,
            feed,
        },
        Move::Rapid { to } => Move::Rapid {
            to: [to[0], to[1], from[2]],
        },
    };
    move_length(from, &level)
}

/// The Z where each lap round a closed outline ends (where the move down
/// to the top ended), in order.
fn lap_ends(p: &Toolpath) -> Vec<f64> {
    let cuts = cuts(p);
    let start = cuts[0].1.to();
    cuts[1..]
        .iter()
        .map(|(_, m)| m.to())
        .filter(|to| (to[0] - start[0]).abs() < 1e-9 && (to[1] - start[1]).abs() < 1e-9)
        .map(|to| to[2])
        .collect()
}

/// The checks every ramp down the contour passes: one straight move down
/// (to the top, at the plunge feed), Z never rising while it cuts, every
/// move going down no steeper than `angle`, the deepest point exactly the
/// bottom.
fn assert_ramped(o: &ContourOp, p: &Toolpath, angle: f64) {
    let cuts = cuts(p);
    let plunges: Vec<&([f64; 3], Move)> = cuts
        .iter()
        .filter(|(from, m)| {
            let to = m.to();
            to[2] < from[2] - P3_TOL && plan_length(*from, m) < P3_TOL
        })
        .collect();
    assert_eq!(plunges.len(), 1, "{plunges:?}");
    assert_eq!(plunges[0].1.to()[2], o.depths.top);
    assert_eq!(feed_of(&plunges[0].1), o.cutting.plunge_feed);
    for (from, m) in &cuts {
        assert!(m.to()[2] <= from[2] + P3_TOL, "goes up at {m:?}");
        let down = from[2] - m.to()[2];
        if down > P3_TOL && from[2] <= o.depths.top + P3_TOL {
            assert!(
                down <= plan_length(*from, m) * angle.to_radians().tan() + 1e-9,
                "steeper than {angle} degrees at {m:?}"
            );
        }
    }
    let lowest = cuts
        .iter()
        .map(|(_, m)| m.to()[2])
        .fold(f64::INFINITY, f64::min);
    assert_eq!(lowest, o.depths.bottom);
}

#[test]
fn a_hole_is_gone_round_going_down_by_helices_then_once_round_at_the_bottom() {
    let o = hole(ramp(2.0));
    let p = contour(&o, &tool()).unwrap();
    assert_ramped(&o, &p, 2.0);
    // The circle of radius 5 is 10π long: 2 degrees let it go down 1.097 a
    // turn, so 10 turns of 1 mm, all helices (no line).
    let ends = lap_ends(&p);
    assert_eq!(ends.len(), 11, "{ends:?}");
    for (k, z) in ends.iter().take(10).enumerate() {
        assert!((z + (k + 1) as f64).abs() < 1e-9, "{ends:?}");
    }
    assert_eq!(ends[10], -10.0);
    let all = cuts(&p);
    let going_down: Vec<&([f64; 3], Move)> = all
        .iter()
        .filter(|(from, m)| plan_length(*from, m) > P3_TOL && m.to()[2] < from[2] - P3_TOL)
        .collect();
    assert!(going_down.len() >= 20, "{going_down:?}");
    assert!(
        going_down
            .iter()
            .all(|(_, m)| matches!(m, Move::Arc { .. }))
    );
    // Once round at the bottom: the whole circle, level, at the feed.
    let level: f64 = cuts(&p)
        .iter()
        .filter(|(from, m)| from[2] == o.depths.bottom && m.to()[2] == o.depths.bottom)
        .map(|(from, m)| {
            assert_eq!(feed_of(m), o.cutting.feed);
            plan_length(*from, m)
        })
        .sum();
    assert!(
        (level - std::f64::consts::TAU * 5.0).abs() < 1e-6,
        "{level}"
    );
    // The tool stays a radius off the hole's wall, inside it.
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        for q in move_points(at, m, 1e-7) {
            if q[2] < o.depths.top {
                assert!(q[0].hypot(q[1]) <= 5.0 + 1e-6, "{q:?}");
            }
        }
        at = m.to();
    }
    // Up at the end, to the clearance.
    assert_eq!(p.moves.last().unwrap().to()[2], o.heights.clearance);
}

#[test]
fn the_maximum_stepdown_and_the_angle_limit_each_lap() {
    // 45 degrees and at most 1 mm: 6 laps of 1 mm down 6 mm.
    let mut r = ramp(45.0);
    r.max_stepdown = Some(1.0);
    assert_eq!(r.laps(100.0, 6.0, 3.0, true).unwrap(), 6);
    // Left out: the step down.
    assert_eq!(ramp(45.0).laps(100.0, 6.0, 3.0, true).unwrap(), 2);
    // The angle: 100 mm at 2 degrees go down 3.49 mm a lap.
    assert_eq!(ramp(2.0).laps(100.0, 6.0, 5.0, true).unwrap(), 2);
    assert_eq!(ramp(2.0).laps(10.0, 6.0, 5.0, true).unwrap(), 18);
    // An open outline: an even number of laps.
    assert_eq!(ramp(45.0).laps(100.0, 6.0, 5.0, false).unwrap(), 2);
    assert_eq!(r.laps(100.0, 5.0, 3.0, false).unwrap(), 6);
    // Round a square outside, 45 degrees and at most 1 mm, 6 deep: each
    // lap ends 1 mm lower where it started, then the level lap.
    let mut o = op(
        vec![Contour::rectangle([0.0, 0.0], [20.0, 20.0])],
        Side::Outside,
        r,
    );
    o.depths.bottom = -6.0;
    o.depths.step_down = 3.0;
    let p = contour(&o, &tool()).unwrap();
    assert_ramped(&o, &p, 45.0);
    let ends = lap_ends(&p);
    assert_eq!(ends.len(), 7, "{ends:?}");
    for (k, z) in ends.iter().take(6).enumerate() {
        assert!((z + (k + 1) as f64).abs() < 1e-9, "{ends:?}");
    }
    assert_eq!(ends[6], -6.0);
}

#[test]
fn an_open_line_goes_back_and_forth_an_even_number_of_laps_then_level_its_own_way() {
    let o = line_op(ramp(2.0));
    let p = contour(&o, &tool()).unwrap();
    assert_ramped(&o, &p, 2.0);
    // 20 mm at 2 degrees go down 0.698 a lap: 15 laps, made 16 (an even
    // number) of 0.625, alternating ends, then level at the bottom from
    // the start to the far end.
    let cuts = cuts(&p);
    let laps: Vec<[f64; 3]> = cuts[1..].iter().map(|(_, m)| m.to()).collect();
    assert_eq!(laps.len(), 17, "{laps:?}");
    for (k, to) in laps.iter().take(16).enumerate() {
        let x = if k % 2 == 0 { 20.0 } else { 0.0 };
        assert!((to[0] - x).abs() < 1e-9 && to[1] == 0.0, "{laps:?}");
        assert!((to[2] + 0.625 * (k + 1) as f64).abs() < 1e-9, "{laps:?}");
    }
    let (from, last) = cuts.last().unwrap();
    assert_eq!(*from, [0.0, 0.0, -10.0]);
    assert_eq!(last.to(), [20.0, 0.0, -10.0]);
    assert_eq!(feed_of(last), o.cutting.feed);
    // Its own way: the first lap's.
    assert_eq!(cuts[0].1.to(), [0.0, 0.0, 0.0]);
}

#[test]
fn the_ramp_feedrate_runs_the_laps_going_down_and_the_cutting_feed_the_rest() {
    let mut r = ramp(2.0);
    r.feed = Some(250.0);
    // A slot cut inside with leads: the lead in at the top, the lead out
    // at the bottom.
    let mut o = op(
        vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
        Side::Inside,
        r,
    );
    o.lead = Some(Lead {
        radius: 2.0,
        length: 0.0,
        kind: LeadKind::Arc,
    });
    let p = contour(&o, &tool()).unwrap();
    assert_ramped(&o, &p, 2.0);
    let (mut down, mut level) = (0, 0);
    for (from, m) in cuts(&p) {
        let to = m.to();
        if plan_length(from, &m) < P3_TOL {
            // The one move straight down, to the top.
            assert_eq!(feed_of(&m), 300.0);
        } else if to[2] < from[2] - P3_TOL {
            assert_eq!(feed_of(&m), 250.0, "{m:?}");
            down += 1;
        } else {
            assert_eq!(feed_of(&m), 1000.0, "{m:?}");
            assert!(to[2] == o.depths.top || to[2] == o.depths.bottom, "{m:?}");
            level += 1;
        }
    }
    assert!(down > 0 && level > 0, "{down} {level}");
    // The tool keeps its radius off the walls, inside the slot.
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        for q in move_points(at, m, 1e-7) {
            if q[2] < o.depths.top - P3_TOL {
                let d = path::distance_to(&o.contours, [q[0], q[1]]);
                assert!(d >= 3.0 - 1e-6, "{d} at {q:?}");
                assert!(o.contours[0].contains([q[0], q[1]]), "{q:?}");
            }
        }
        at = m.to();
    }
    // Left out, the ramp feed is the cutting feed.
    o.ramp = Some(ramp(2.0));
    let p = contour(&o, &tool()).unwrap();
    assert!(
        cuts(&p)
            .iter()
            .all(|(from, m)| plan_length(*from, m) < P3_TOL || feed_of(m) == 1000.0)
    );
}

#[test]
fn the_entry_is_not_used_and_keeps_its_own_values() {
    let plain = contour(&hole(ramp(3.0)), &tool()).unwrap();
    for entry in [
        Entry::Ramp { angle: 10.0 },
        Entry::Helix {
            radius: 1.5,
            angle: 5.0,
        },
    ] {
        let mut o = hole(ramp(3.0));
        o.entry = entry;
        assert_eq!(contour(&o, &tool()).unwrap(), plain);
    }
    // Without the ramp the entry is the entry's again: passes at set depths.
    let mut o = hole(ramp(3.0));
    o.ramp = None;
    let passes = contour(&o, &tool()).unwrap();
    assert_ne!(passes, plain);
}

#[test]
fn tabs_bad_values_and_outlines_too_short_are_refused() {
    let mut tabs = op(
        vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
        Side::Outside,
        ramp(2.0),
    );
    tabs.tabs = Some(Tabs {
        layout: TabLayout::Count { count: 2 },
        width: 3.0,
        height: 2.0,
        shape: TabShape::Flat,
    });
    assert_eq!(
        contour(&tabs, &tool()).unwrap_err().message,
        "Holding tabs need passes at set depths: cut without the ramp down the contour."
    );
    for (r, wanted) in [
        (ramp(0.0), "ramping angle"),
        (ramp(90.0), "ramping angle"),
        (ramp(-5.0), "ramping angle"),
        (ramp(f64::NAN), "ramping angle"),
        (
            ContourRamp {
                max_stepdown: Some(0.0),
                ..ramp(2.0)
            },
            "maximum ramp stepdown",
        ),
        (
            ContourRamp {
                feed: Some(0.0),
                ..ramp(2.0)
            },
            "ramp feedrate",
        ),
        (
            ContourRamp {
                feed: Some(-100.0),
                ..ramp(2.0)
            },
            "ramp feedrate",
        ),
    ] {
        let e = contour(&hole(r), &tool()).unwrap_err();
        assert!(e.message.contains(wanted), "{r:?}: {}", e.message);
    }
    // Half a millimetre at a hundredth of a degree would take tens of
    // thousands of laps.
    let mut short = line_op(ramp(0.01));
    short.contours = vec![Contour::open(vec![
        Vertex::line(0.0, 0.0),
        Vertex::line(0.5, 0.0),
    ])];
    let e = contour(&short, &tool()).unwrap_err();
    assert!(
        e.message
            .starts_with("An outline is too short to ramp down"),
        "{}",
        e.message
    );
}

#[test]
fn the_program_has_helices_and_the_simulation_no_gouge_and_no_rapid_cut() {
    let o = hole(ramp(2.0));
    let path = contour(&o, &tool()).unwrap();
    let helical = cuts(&path)
        .iter()
        .filter(|(from, m)| matches!(m, Move::Arc { .. }) && m.to()[2] < from[2] - P3_TOL)
        .count();
    assert!(helical >= 20, "{helical}");
    let mut program = Program::new("Hole", 15.0);
    program.operations.push(ProgramOp {
        copy: None,
        name: "Hole".into(),
        tool: tool(),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: path,
        notes: String::new(),
    });
    // The program read back: G2/G3 with Z going down, Z never rising while
    // it cuts, down to Z-10.
    let dialect = crate::post::dialect("linuxcnc").unwrap();
    let text = crate::post::post(&program, dialect.as_ref(), &Default::default(), None).unwrap();
    let mut reader = GcodeReader::new(
        [Some([0.0; 3]), None, None, None, None, None],
        BTreeMap::new(),
    );
    let read = reader.read(&text).unwrap();
    let mut helices = 0;
    let mut lowest = f64::INFINITY;
    for m in read.iter().filter(|m| m.motion != Motion::Rapid) {
        let Some((from, to)) = m.ends() else {
            continue;
        };
        assert!(to[2] <= from[2] + 0.0005, "goes up at line {}", m.line);
        if matches!(m.motion, Motion::Arc { .. }) && to[2] < from[2] - 0.0005 {
            helices += 1;
        }
        lowest = lowest.min(to[2]);
    }
    assert!(helices >= helical, "{helices} of {helical}: {text}");
    assert!((lowest + 10.0).abs() < 0.0005, "{lowest}");
    // The stock cut by it: no rapid into it, nothing cut beyond the hole.
    let stock = HeightMap::of_box(
        &Bounds {
            min: [-15.0, -15.0, -15.0],
            max: [15.0, 15.0, 0.0],
        },
        finest_step(&program),
        MAX_NODES,
    );
    let mut part = stock.clone();
    for j in 0..part.grid.ny {
        for i in 0..part.grid.nx {
            let k = part.grid.index(i, j);
            if part.grid.x(i).hypot(part.grid.y(j)) < 8.0 {
                part.z[k] = part.bottom;
            }
        }
    }
    let sim = simulate(&program, stock, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let left = remaining(&sim.stock, &part, 0.01, 1.0);
    assert!(left.gouges.is_empty(), "{:?}", left.gouges);
    // The floor of the ring the tool sweeps is at the bottom.
    let (i, j) = sim.stock.grid.nearest(5.0, 0.0).unwrap();
    assert!((sim.stock.at(i, j) + 10.0).abs() < 1e-6);
}

/// The part's edge (0, 0) to (40, 0), the part on its left (y > 0), cut
/// outside (beside it, away from the part) with a 5 mm tangential
/// extension and 3 mm leads, ramped down at 2 degrees at 250 mm/min
/// (mitcad#3045).
fn open_beside() -> ContourOp {
    let mut r = ramp(2.0);
    r.feed = Some(250.0);
    let mut o = op(
        vec![Contour::open(vec![
            Vertex::line(0.0, 0.0),
            Vertex::line(40.0, 0.0),
        ])],
        Side::Outside,
        r,
    );
    o.extension = 5.0;
    o.lead = Some(Lead {
        radius: 3.0,
        length: 0.0,
        kind: LeadKind::Arc,
    });
    o
}

/// Moves with where each starts.
type Cuts = Vec<([f64; 3], Move)>;

/// The moves going down along the way (not straight down).
fn going_down(p: &Toolpath) -> Cuts {
    cuts(p)
        .into_iter()
        .filter(|(from, m)| plan_length(*from, m) > P3_TOL && m.to()[2] < from[2] - P3_TOL)
        .collect()
}

/// The straight moves level at `z` (longer than a micrometre).
fn level_lines_at(p: &Toolpath, z: f64) -> Cuts {
    cuts(p)
        .into_iter()
        .filter(|(from, m)| {
            matches!(m, Move::Line { .. })
                && (from[2] - z).abs() < P3_TOL
                && (m.to()[2] - z).abs() < P3_TOL
                && plan_length(*from, m) > 1e-6
        })
        .collect()
}

/// Whether two points are the same within a nanometre.
fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

#[test]
fn beside_an_open_outline_the_laps_go_down_along_it_and_the_leads_and_the_extension_run_level() {
    let o = open_beside();
    let p = contour(&o, &tool()).unwrap();
    // One move straight down (to the top), Z never rising, no steeper than
    // the angle, down to the bottom.
    assert_ramped(&o, &p, 2.0);
    let all = cuts(&p);
    // Down to the top above the lead in's start, 3 mm out from the cut's
    // start (45, -3) on the waste side.
    assert!(same(all[0].1.to(), [48.0, -6.0, 0.0]), "{all:?}");
    // The laps along the outline itself, 40 mm, 3 mm below its line: 2
    // degrees let a lap go down 1.397, so 8 laps (an even number) of 1.25,
    // alternating ends, at the ramp feed, back at the outline's start.
    let laps = going_down(&p);
    assert_eq!(laps.len(), 8, "{laps:?}");
    assert!(same(laps[0].0, [40.0, -3.0, 0.0]), "{laps:?}");
    for (k, (from, m)) in laps.iter().enumerate() {
        let to = m.to();
        assert_eq!(feed_of(m), 250.0, "{m:?}");
        let x = if k % 2 == 0 { 0.0 } else { 40.0 };
        assert!(
            (to[0] - x).abs() < 1e-9 && (to[1] + 3.0).abs() < 1e-9,
            "{laps:?}"
        );
        assert!((to[2] + 1.25 * (k + 1) as f64).abs() < 1e-9, "{laps:?}");
        assert!(from[0] >= -1e-9 && from[0] <= 40.0 + 1e-9, "{laps:?}");
    }
    // Every other move but the one straight down at the cutting feed: the
    // lead in, the extension before the outline level at the top, the level
    // lap at the bottom with the extension after it, the lead out.
    for (from, m) in &all[1..] {
        if m.to()[2] >= from[2] - P3_TOL {
            assert_eq!(feed_of(m), 1000.0, "{m:?}");
            assert!(
                (m.to()[2] - o.depths.top).abs() < P3_TOL
                    || (m.to()[2] - o.depths.bottom).abs() < P3_TOL,
                "{m:?}"
            );
        }
    }
    let top = level_lines_at(&p, 0.0);
    assert_eq!(top.len(), 1, "{top:?}");
    assert!(same(top[0].0, [45.0, -3.0, 0.0]), "{top:?}");
    assert!(same(top[0].1.to(), [40.0, -3.0, 0.0]), "{top:?}");
    // The level lap: from the outline's start at the bottom on past its far
    // end by the extension, in the cut's direction (climb, right to left).
    let floor = level_lines_at(&p, -10.0);
    assert!(same(floor[0].0, [40.0, -3.0, -10.0]), "{floor:?}");
    let last = floor.last().unwrap().1.to();
    assert!((last[0] + 5.0).abs() < 1e-9 && (last[1] + 3.0).abs() < 1e-9);
    let length: f64 = floor.iter().map(|(from, m)| plan_length(*from, m)).sum();
    assert!((length - 45.0).abs() < 1e-9, "{length}");
    for (from, m) in &floor {
        assert!(m.to()[0] < from[0], "{m:?}");
    }
    // Then the lead out, 3 mm round to the waste side.
    let (_, out) = all.last().unwrap();
    assert!(matches!(out, Move::Arc { .. }), "{out:?}");
    assert!(same(out.to(), [-8.0, -6.0, -10.0]), "{out:?}");
    // Never on the part's side of the cut.
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        for q in move_points(at, m, 1e-7) {
            if q[2] < o.depths.top + P3_TOL {
                assert!(q[1] <= -3.0 + 1e-6, "{q:?}");
            }
        }
        at = m.to();
    }

    // Conventional: the other way, the same laps from the other end.
    let mut c = open_beside();
    c.direction = Direction::Conventional;
    let p = contour(&c, &tool()).unwrap();
    assert_ramped(&c, &p, 2.0);
    let laps = going_down(&p);
    assert_eq!(laps.len(), 8, "{laps:?}");
    assert!(same(laps[0].0, [0.0, -3.0, 0.0]), "{laps:?}");
    assert!(same(laps[7].1.to(), [0.0, -3.0, -10.0]), "{laps:?}");
    let floor = level_lines_at(&p, -10.0);
    let last = floor.last().unwrap().1.to();
    assert!((last[0] - 45.0).abs() < 1e-9 && (last[1] + 3.0).abs() < 1e-9);
}

#[test]
fn without_an_extension_the_laps_beside_an_open_outline_run_its_whole_length() {
    let mut o = open_beside();
    o.extension = 0.0;
    o.lead = None;
    let p = contour(&o, &tool()).unwrap();
    assert_ramped(&o, &p, 2.0);
    let laps = going_down(&p);
    assert_eq!(laps.len(), 8, "{laps:?}");
    assert!(same(laps[0].0, [40.0, -3.0, 0.0]), "{laps:?}");
    assert!(level_lines_at(&p, 0.0).is_empty());
    let floor = level_lines_at(&p, -10.0);
    assert!(same(floor[0].0, [40.0, -3.0, -10.0]), "{floor:?}");
    assert!(
        same(floor.last().unwrap().1.to(), [0.0, -3.0, -10.0]),
        "{floor:?}"
    );
}

/// The part and a step of it standing beyond the edge's far end (x = 0)
/// from x = `step_to` back, as its sections just above the depths -5 and
/// -10 (and none above the top).
fn step_beyond_the_far_end(step_to: f64) -> Vec<PartLevel> {
    let outlines = vec![
        Contour::rectangle([0.0, 0.0], [40.0, 30.0]),
        Contour::rectangle([step_to - 16.0, -20.0], [step_to, 30.0]),
    ];
    vec![
        PartLevel {
            z: 0.01,
            outlines: Vec::new(),
        },
        PartLevel {
            z: -4.99,
            outlines: outlines.clone(),
        },
        PartLevel { z: -9.99, outlines },
    ]
}

#[test]
fn a_lead_or_an_extension_of_the_ramp_into_the_part_is_refused() {
    // The step 4 mm beyond the far end: the lead out at the bottom (its
    // center out to (-3, -6)) comes within 1 mm of it, first at the
    // highest section the tool reaches up through; the lead in at the top
    // (beyond the other end) is clear.
    let mut o = open_beside();
    o.extension = 0.0;
    let e = contour_with_part(&o, &tool(), &step_beyond_the_far_end(-4.0)).unwrap_err();
    assert_eq!(e.message, LEAD_INTO_PART);
    let at = e.at.expect("the place");
    assert!(at[0] < 0.0 && at[0] >= -3.0 - 1e-9, "{at:?}");
    assert_eq!(at[2], -4.99);
    // The extension (on to x = -5) runs into it.
    let mut o = open_beside();
    o.lead = None;
    let e = contour_with_part(&o, &tool(), &step_beyond_the_far_end(-4.0)).unwrap_err();
    assert_eq!(e.message, EXTENSION_INTO_PART);
    // With room (the step from x = -12 back, the lead out's center out to
    // (-8, -6)): the toolpath it makes without the part.
    let o = open_beside();
    let with_part = contour_with_part(&o, &tool(), &step_beyond_the_far_end(-12.0)).unwrap();
    assert_eq!(with_part, contour(&o, &tool()).unwrap());
}
