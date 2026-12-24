// SPDX-License-Identifier: MIT
//! 2D Chamfer along a sloped edge chain (mitcad#4157), on a rebuilt ramp:
//! a block 20 x 20 whose top rises from Z 0 at Y 0 to Z 5 at Y 20, its wall
//! at X 20 under the sloped edge. The tip follows the edge at the depth the
//! slope asks for, the cone sweeps the asked width across it (in the
//! toolpath and in the stock simulation), the part beside it is checked,
//! the chamfer runs out past the chain's ends, and an edge too steep is
//! refused in words with its place.

use super::*;
use crate::geom::Vertex;
use crate::machine::Bounds;
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::stock::{HeightMap, MAX_NODES, finest_step, simulate};

/// A 12 mm 90-degree chamfer mill with a sharp tip.
fn mill() -> Tool {
    let mut tool = Tool::flat_end_mill(4, 12.0);
    tool.name = "Chamfer mill".into();
    tool.shape = ToolShape::VBit {
        angle: 90.0,
        tip_diameter: 0.0,
    };
    tool.flute_length = 6.0;
    tool.length = 25.0;
    tool
}

fn op(edges: Vec<ChamferEdge>, width: f64, tip_offset: f64) -> ChamferOp {
    ChamferOp {
        edges,
        direction: Direction::Climb,
        heights: Heights {
            clearance: 15.0,
            retract: 8.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 8000.0,
            feed: 800.0,
            plunge_feed: 200.0,
            ramp_feed: None,
        },
        width,
        tip_offset,
        clearance: 0.0,
        lead: None,
        extension: 0.0,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

/// The ramp's wall edge at X 20 from Y 0 to `to_y`, the block on its left,
/// rising from Z 0 to `rise` there.
fn ramp_edge(to_y: f64, rise: f64) -> ChamferEdge {
    ChamferEdge {
        contour: Contour::open(vec![Vertex::line(20.0, 0.0), Vertex::line(20.0, to_y)]),
        top: rise,
        side: Side::Outside,
        heights: vec![0.0, rise],
    }
}

/// The ramp's top at `y`: rising a quarter of a millimetre per millimetre
/// up to Y 20, level at 5 beyond it.
fn ramp_top(y: f64) -> f64 {
    (y / 4.0).min(5.0)
}

/// The block (X 0 to 20, Y 0 to `length`, its top `ramp_top`) cut level
/// at the check's heights, with `more` (an outline and its top) beside it.
fn sections(o: &ChamferOp, tool: &Tool, length: f64, more: &[(Contour, f64)]) -> Vec<PartLevel> {
    chamfer_check_heights(o, tool)
        .unwrap()
        .into_iter()
        .map(|z| {
            let mut outlines = Vec::new();
            if z <= 5.0 {
                let from = (4.0 * z).max(0.0);
                outlines.push(Contour::rectangle([0.0, from], [20.0, length]));
            }
            outlines.extend(
                more.iter()
                    .filter(|(_, top)| z <= *top)
                    .map(|(c, _)| c.clone()),
            );
            PartLevel { z, outlines }
        })
        .collect()
}

/// The tip's depth below a level edge's top (90 degrees, 1 wide, 0.5 tip
/// offset: 1.5) made `sqrt(1 - k^2)` as deep along a slope of 1 in 4.
fn depth_on_the_slope() -> f64 {
    1.5 * (1.0f64 - 0.25 * 0.25).sqrt()
}

/// The ends of the cutting moves beside the wall (X 20.5).
fn beside(path: &Toolpath) -> Vec<[f64; 3]> {
    path.moves
        .iter()
        .filter(|m| !matches!(m, Move::Rapid { .. }))
        .map(|m| m.to())
        .filter(|p| (p[0] - 20.5).abs() < 1e-6)
        .collect()
}

#[test]
fn the_tip_follows_the_sloped_edge_beside_it() {
    let tool = mill();
    let p = chamfer(&op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5), &tool, &[]).unwrap();
    let pts = beside(&p);
    assert!(pts.len() >= 2, "{:?}", p.moves);
    // The center 0.5 out from the wall, the tip below the edge by the
    // depth the slope asks for, from one end of the edge to the other.
    for q in &pts {
        let expected = ramp_top(q[1]) - depth_on_the_slope();
        assert!((q[2] - expected).abs() < 1e-6, "{q:?}: {expected}");
    }
    let ys: Vec<f64> = pts.iter().map(|q| q[1]).collect();
    assert!(ys.iter().any(|y| y.abs() < 1e-6) && ys.iter().any(|y| (y - 20.0).abs() < 1e-6));
    // A straight sloped edge is one straight cut after the plunge.
    let cuts = p
        .moves
        .iter()
        .filter(|m| matches!(m, Move::Line { feed, .. } if *feed == 800.0))
        .count();
    assert_eq!(cuts, 1, "{:?}", p.moves);
    // Nothing goes below the lowest tip or above the clearance height.
    let (lo, hi) = p.bounds().unwrap();
    assert!((lo[2] + depth_on_the_slope()).abs() < 1e-6, "{lo:?}");
    assert!(hi[2] <= 15.0 + 1e-9, "{hi:?}");
}

#[test]
fn the_cone_sweeps_the_asked_width_across_the_slope() {
    let tool = mill();
    let p = chamfer(&op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5), &tool, &[]).unwrap();
    // The tool's tip at points 0.01 apart along its cutting moves.
    let mut tips: Vec<[f64; 3]> = Vec::new();
    let mut from = [f64::NAN; 3];
    for m in &p.moves {
        let to = m.to();
        if matches!(m, Move::Line { .. }) && from.iter().all(|v| v.is_finite()) {
            let n = ((to[1] - from[1]).abs() / 0.01).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                tips.push(std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t));
            }
        }
        from = to;
    }
    // The lowest the cone (45 degrees from its axis) comes over a point.
    let cut = |x: f64, y: f64| {
        tips.iter()
            .map(|c| c[2] + (x - c[0]).hypot(y - c[1]))
            .fold(f64::INFINITY, f64::min)
    };
    for y in [4.0, 10.0, 16.0] {
        let top = ramp_top(y);
        // On the ramp's top: cut up to 1 mm in from the wall, not beyond.
        assert!(cut(20.0 - 0.98, y) < top, "at {y}");
        assert!(cut(20.0 - 1.02, y) > top, "at {y}");
        // Down the wall about as deep as on a level edge.
        let down = top - cut(20.0, y);
        assert!((0.95..=1.0).contains(&down), "at {y}: {down}");
    }
}

#[test]
fn the_stock_simulation_cuts_the_sloped_chamfer_and_nothing_beside_it() {
    let tool = mill();
    let p = chamfer(&op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5), &tool, &[]).unwrap();
    let mut program = Program::new("Chamfer", 15.0);
    program.operations.push(ProgramOp {
        name: "2D Chamfer 1".into(),
        tool,
        spindle_rpm: 8000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: p,
        copy: None,
        notes: String::new(),
    });
    let mut start = HeightMap::of_box(
        &Bounds {
            min: [-5.0, -5.0, -10.0],
            max: [30.0, 25.0, 5.0],
        },
        finest_step(&program),
        MAX_NODES,
    );
    // The ramp: material under its top, none on the waste side.
    let g = start.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            let (x, y) = (g.x(i), g.y(j));
            let k = g.index(i, j);
            start.z[k] = if x <= 20.0 && (0.0..=20.0).contains(&y) {
                ramp_top(y)
            } else {
                start.bottom
            };
        }
    }
    let sim = simulate(&program, start, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let map = &sim.stock;
    let g = map.grid;
    for j in 0..g.ny {
        for i in 0..g.nx {
            let (x, y) = (g.x(i), g.y(j));
            if !(3.0..=17.0).contains(&y) || x > 20.0 {
                continue;
            }
            let top = ramp_top(y);
            let in_from_wall = 20.0 - x;
            if (0.05..=0.85).contains(&in_from_wall) {
                assert!(map.at(i, j) < top - 0.05, "at {x}, {y}: {}", map.at(i, j));
            } else if in_from_wall >= 1.05 {
                assert!(
                    (map.at(i, j) - top).abs() < 1e-6,
                    "at {x}, {y}: {}",
                    map.at(i, j)
                );
            }
        }
    }
}

#[test]
fn the_ramp_itself_is_its_own_chamfer() {
    let tool = mill();
    let o = op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5);
    let plain = chamfer(&o, &tool, &[]).unwrap();
    // The block alone: its wall, its sloped top within the chamfer and its
    // corners at the edge's ends are the chamfer's own.
    let alone = sections(&o, &tool, 20.0, &[]);
    assert_eq!(chamfer(&o, &tool, &alone).unwrap(), plain);
    // The levels run from below the lowest tip up past the highest point.
    let heights = chamfer_check_heights(&o, &tool).unwrap();
    assert!(heights.first().unwrap() < &-depth_on_the_slope());
    assert!(heights.last().unwrap() > &5.0);
    // The top level past the edge's upper end, the wall going on there:
    // the chamfer runs out into it.
    let o = op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5);
    let longer = sections(&o, &tool, 30.0, &[]);
    let r = chamfer(&o, &tool, &longer);
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn the_run_out_follows_the_wall_past_a_last_piece_a_little_off_its_way() {
    // The chain's last piece a chord of a curve read as points, 3.7
    // degrees off the wall's way at its end (toward the part), the wall
    // going on straight past it level at the top (the reported design's
    // ellipse along a rounding, mitcad#4157): the wall past the end is
    // the chamfer's run-out, not the waste side.
    let tool = mill();
    let chord = ChamferEdge {
        contour: Contour::open(vec![
            Vertex::line(20.0, 0.0),
            Vertex::line(20.016, 19.75),
            Vertex::line(20.0, 20.0),
        ]),
        top: 5.0,
        side: Side::Outside,
        heights: vec![0.0, ramp_top(19.75), 5.0],
    };
    let o = op(vec![chord], 1.0, 0.5);
    let longer = sections(&o, &tool, 30.0, &[]);
    let r = chamfer(&o, &tool, &longer);
    assert!(r.is_ok(), "{r:?}");
    // A block standing on the waste side past the end is still refused.
    let past = Contour::rectangle([20.3, 20.8], [25.0, 25.0]);
    let part = sections(&o, &tool, 20.0, &[(past, 5.0)]);
    assert!(chamfer(&o, &tool, &part).is_err());
}

#[test]
fn the_part_beside_the_sloped_edge_is_checked() {
    let tool = mill();
    let o = op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5);
    // A wall 1.2 mm beside the edge on the waste side, as high as the
    // ramp's top: the cone reaches it.
    let near = Contour::rectangle([21.2, 0.0], [30.0, 20.0]);
    let part = sections(&o, &tool, 20.0, &[(near, 5.0)]);
    let e = chamfer(&o, &tool, &part).unwrap_err();
    assert!(e.to_string().contains("cut into the part beside"), "{e}");
    assert!(e.at.is_some());
    // A rib on the ramp 1.5 mm in from the wall standing 10 mm high: the
    // cone's flank above the edge reaches it.
    let rib = Contour::rectangle([17.0, 0.0], [18.5, 20.0]);
    let part = sections(&o, &tool, 20.0, &[(rib, 10.0)]);
    assert!(chamfer(&o, &tool, &part).is_err());
    // A block on the waste side standing just past the edge's upper end:
    // no run-out of the chamfer.
    let past = Contour::rectangle([20.3, 20.8], [25.0, 25.0]);
    let part = sections(&o, &tool, 20.0, &[(past, 5.0)]);
    assert!(chamfer(&o, &tool, &part).is_err());
    // A floor on the waste side under the tip: refused for the tip.
    let floor = Contour::rectangle([20.0, -10.0], [30.0, 30.0]);
    let part = sections(&o, &tool, 20.0, &[(floor, -1.0)]);
    let e = chamfer(&o, &tool, &part).unwrap_err();
    assert!(e.to_string().contains("tip of the chamfer mill"), "{e}");
}

#[test]
fn an_edge_too_steep_for_the_cone_is_refused_in_words() {
    let tool = mill();
    // Rising 25 over 20: steeper than the 45-degree flank.
    let mut o = op(vec![ramp_edge(20.0, 25.0)], 1.0, 0.5);
    o.heights.retract = 30.0;
    o.heights.clearance = 40.0;
    let e = chamfer(&o, &tool, &[]).unwrap_err();
    assert!(
        e.to_string()
            .contains("as steeply as the chamfer mill's cone"),
        "{e}"
    );
    assert!(e.at.is_some());
    // Rising 18 over 20 with a chamfer 0.1 wide: the cone at the edge no
    // wider than the center's offset.
    let mut o = op(vec![ramp_edge(20.0, 18.0)], 0.1, 0.5);
    o.heights.retract = 20.0;
    o.heights.clearance = 25.0;
    let e = chamfer(&o, &tool, &[]).unwrap_err();
    assert!(e.to_string().contains("too steeply for so narrow"), "{e}");
    // Heights that do not match the outline.
    let mut bad = ramp_edge(20.0, 5.0);
    bad.heights.push(1.0);
    assert!(chamfer(&op(vec![bad], 1.0, 0.5), &tool, &[]).is_err());
}

#[test]
fn level_and_sloped_edges_in_one_chamfer() {
    let tool = mill();
    let level = ChamferEdge {
        contour: Contour::rectangle([40.0, 0.0], [50.0, 10.0]),
        top: 0.0,
        side: Side::Outside,
        heights: Vec::new(),
    };
    let p = chamfer(&op(vec![level, ramp_edge(20.0, 5.0)], 1.0, 0.5), &tool, &[]).unwrap();
    // The level outline at its own height, the sloped edge along its slope.
    assert!(
        p.moves
            .iter()
            .any(|m| (m.to()[2] + 1.5).abs() < 1e-9 && m.to()[0] > 39.0)
    );
    assert!(beside(&p).iter().any(|q| q[2] > 0.0));
    // The retract height must clear the sloped edge's top.
    let mut low = op(vec![ramp_edge(20.0, 5.0)], 1.0, 0.5);
    low.heights.retract = 2.0;
    assert!(chamfer(&low, &tool, &[]).is_err());
}

#[test]
fn json_of_a_sloped_edge() {
    let e = ramp_edge(20.0, 5.0);
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["heights"], serde_json::json!([0.0, 5.0]));
    let back: ChamferEdge = serde_json::from_value(v).unwrap();
    assert_eq!(back, e);
    // A level edge writes no heights.
    let level = ChamferEdge {
        heights: Vec::new(),
        ..e
    };
    assert!(
        serde_json::to_value(&level)
            .unwrap()
            .get("heights")
            .is_none()
    );
}
