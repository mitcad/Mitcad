// SPDX-License-Identifier: MIT
//! 2D Chamfer: the tip's depth and the center's offset from the width, the
//! tip offset and the cone; outside, inside and at several heights; the
//! cone and the tip checked against the part; refusals in words.

use super::*;
use crate::geom::Vertex;
use crate::machine::Bounds;
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::stock::{HeightMap, MAX_NODES, finest_step, simulate};

/// A chamfer mill of `diameter` with its included `angle` and tip.
fn mill(angle: f64, tip_diameter: f64, diameter: f64) -> Tool {
    let mut tool = Tool::flat_end_mill(4, diameter);
    tool.name = "Chamfer mill".into();
    tool.shape = ToolShape::VBit {
        angle,
        tip_diameter,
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
            clearance: 10.0,
            retract: 2.0,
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

/// An open outline from `a` to `b` (the part on its left).
fn line(a: [f64; 2], b: [f64; 2]) -> Contour {
    Contour::open(vec![Vertex::line(a[0], a[1]), Vertex::line(b[0], b[1])])
}

fn edge(contour: Contour, top: f64, side: Side) -> ChamferEdge {
    ChamferEdge {
        contour,
        top,
        side,
        heights: Vec::new(),
    }
}

/// The cutting moves' ends at height `z`.
fn at(path: &Toolpath, z: f64) -> Vec<[f64; 2]> {
    path.moves
        .iter()
        .filter(|m| !matches!(m, Move::Rapid { .. }))
        .map(|m| m.to())
        .filter(|p| (p[2] - z).abs() < 1e-9)
        .map(|p| [p[0], p[1]])
        .collect()
}

#[test]
fn a_45_degree_chamfer_rides_the_tip_offset_out_from_the_edge() {
    let block = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let tool = mill(90.0, 0.0, 12.0);
    let p = chamfer(
        &op(vec![edge(block.clone(), 0.0, Side::Outside)], 1.0, 0.5),
        &tool,
        &[],
    )
    .unwrap();
    // The tip 1 + 0.5 below the top, the center 0.5 out from the edge.
    let pts = at(&p, -1.5);
    assert!(pts.len() >= 4);
    for q in &pts {
        let d = path::distance_to(std::slice::from_ref(&block), *q);
        assert!((d - 0.5).abs() < 1e-6, "{q:?} is {d} from the edge");
        assert!(!block.contains(*q));
    }
    // Nothing cut deeper than the tip.
    assert!(p.moves.iter().all(|m| m.to()[2] >= -1.5 - 1e-9));
}

#[test]
fn inside_a_hole_and_with_a_60_degree_mill_and_a_flat_tip() {
    let hole = Contour::circle([0.0, 0.0], 5.0);
    // 60 degrees: the half angle 30, so 0.8 wide is 0.8 / tan 30 deep; the
    // tip's radius 0.2 plus the offset's 0.3 tan 30 from the edge.
    let tool = mill(60.0, 0.4, 10.0);
    let p = chamfer(
        &op(vec![edge(hole.clone(), -2.0, Side::Inside)], 0.8, 0.3),
        &tool,
        &[],
    )
    .unwrap();
    let tan = 30f64.to_radians().tan();
    let z = -2.0 - 0.8 / tan - 0.3;
    let pts = at(&p, z);
    assert!(!pts.is_empty(), "nothing at {z}");
    let offset = 0.2 + 0.3 * tan;
    for q in &pts {
        let r = q[0].hypot(q[1]);
        assert!((r - (5.0 - offset)).abs() < 1e-6, "{q:?} at radius {r}");
    }
}

#[test]
fn edges_at_two_heights_are_each_chamfered_at_their_own() {
    let tool = mill(90.0, 0.0, 12.0);
    let high = Contour::rectangle([0.0, 0.0], [10.0, 10.0]);
    let low = Contour::circle([30.0, 5.0], 4.0);
    let p = chamfer(
        &op(
            vec![
                edge(low, -5.0, Side::Inside),
                edge(high, 0.0, Side::Outside),
            ],
            0.5,
            0.2,
        ),
        &tool,
        &[],
    )
    .unwrap();
    assert!(!at(&p, -0.7).is_empty());
    assert!(!at(&p, -5.7).is_empty());
    // The higher one first.
    let first = p
        .moves
        .iter()
        .position(|m| (m.to()[2] + 0.7).abs() < 1e-9)
        .unwrap();
    let second = p
        .moves
        .iter()
        .position(|m| (m.to()[2] + 5.7).abs() < 1e-9)
        .unwrap();
    assert!(first < second);
}

#[test]
fn refusals_in_words() {
    let block = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let e = || vec![edge(block.clone(), 0.0, Side::Outside)];
    let err = |o: &ChamferOp, t: &Tool| chamfer(o, t, &[]).unwrap_err().to_string();
    // Wider than the cone: a 6 mm 90-degree mill with 0.5 offset has 2.5.
    assert!(err(&op(e(), 3.0, 0.5), &mill(90.0, 0.0, 6.0)).contains("at most 2.500 mm"));
    assert!(err(&op(e(), 1.0, 0.5), &Tool::flat_end_mill(1, 6.0)).contains("chamfer mill"));
    assert!(err(&op(e(), 0.0, 0.5), &mill(90.0, 0.0, 12.0)).contains("Chamfer Width"));
    assert!(err(&op(e(), 1.0, -0.1), &mill(90.0, 0.0, 12.0)).contains("Chamfer Tip Offset"));
    let mut on = op(e(), 1.0, 0.5);
    on.edges[0].side = Side::On;
    assert!(err(&on, &mill(90.0, 0.0, 12.0)).contains("outside or its inside"));
    // Deeper than the flutes.
    let mut short = mill(90.0, 0.0, 12.0);
    short.flute_length = 1.0;
    assert!(err(&op(e(), 1.0, 0.5), &short).contains("flutes"));
}

/// The part's sections at the check's heights: `outlines` at every height
/// up to `top_of` (each outline's own top).
fn sections(o: &ChamferOp, tool: &Tool, outlines: &[(Contour, f64)]) -> Vec<PartLevel> {
    chamfer_check_heights(o, tool)
        .unwrap()
        .into_iter()
        .map(|z| PartLevel {
            z,
            outlines: outlines
                .iter()
                .filter(|(_, top)| z <= *top)
                .map(|(c, _)| c.clone())
                .collect(),
        })
        .collect()
}

#[test]
fn the_cone_is_checked_against_the_part_beside_the_chamfer() {
    let tool = mill(90.0, 0.0, 12.0);
    let block = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let o = op(vec![edge(block.clone(), 0.0, Side::Outside)], 1.0, 0.5);
    // The block alone: its own wall is the chamfer's.
    let alone = sections(&o, &tool, &[(block.clone(), 0.0)]);
    let plain = chamfer(&o, &tool, &[]).unwrap();
    assert_eq!(chamfer(&o, &tool, &alone).unwrap(), plain);
    // A wall 1.5 mm beside it, as high: the cone (2 mm across at the top
    // from the center's 0.5) reaches it.
    let near = Contour::rectangle([21.5, 0.0], [30.0, 20.0]);
    let beside = sections(&o, &tool, &[(block.clone(), 0.0), (near, 0.0)]);
    let e = chamfer(&o, &tool, &beside).unwrap_err();
    assert!(e.to_string().contains("cut into the part beside"), "{e}");
    assert!(e.at.is_some());
    // 4 mm away it is clear at the chamfer's height, but a wall 10 mm
    // high there meets the shank's 6 mm radius.
    let far = Contour::rectangle([24.0, 0.0], [30.0, 20.0]);
    let low = sections(&o, &tool, &[(block.clone(), 0.0), (far.clone(), 0.0)]);
    assert!(chamfer(&o, &tool, &low).is_ok());
    let tall = sections(&o, &tool, &[(block.clone(), 0.0), (far, 10.0)]);
    assert!(chamfer(&o, &tool, &tall).is_err());
    // With 3 mm of Chamfer Clearance the low one is refused too.
    let mut cleared = o.clone();
    cleared.clearance = 3.0;
    let low = sections(
        &cleared,
        &tool,
        &[
            (block.clone(), 0.0),
            (Contour::rectangle([24.0, 0.0], [30.0, 20.0]), 0.0),
        ],
    );
    assert!(chamfer(&cleared, &tool, &low).is_err());
}

#[test]
fn an_open_edge_breaks_its_own_corners_but_not_a_neighbour_in_its_corner() {
    let tool = mill(90.0, 0.0, 12.0);
    // The block's edge at x = 20 from y = 0 to 20, the block on its left.
    let wall = line([20.0, 0.0], [20.0, 20.0]);
    let block = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let o = op(vec![edge(wall, 0.0, Side::Outside)], 1.0, 0.5);
    // The cone's ends take a little off the block's faces beside the edge:
    // its own chamfer.
    let alone = sections(&o, &tool, &[(block.clone(), 0.0)]);
    let p = chamfer(&o, &tool, &alone).unwrap();
    assert!(at(&p, -1.5).iter().all(|q| (q[0] - 20.5).abs() < 1e-6));
    // With 3 mm lead arcs swinging out into the waste: still its own.
    let mut led = o.clone();
    led.lead = Some(Lead {
        radius: 3.0,
        length: 0.0,
        kind: crate::ops::contour::LeadKind::Arc,
    });
    let alone = sections(&led, &tool, &[(block.clone(), 0.0)]);
    let r = chamfer(&led, &tool, &alone);
    assert!(r.is_ok(), "{r:?}");
    // A block on the waste side standing 1 mm past the edge's end (the
    // inside corner of an L): the cone at the end reaches it.
    let neighbour = Contour::rectangle([20.0, 21.0], [30.0, 30.0]);
    let part = sections(&o, &tool, &[(block.clone(), 0.0), (neighbour, 0.0)]);
    assert!(chamfer(&o, &tool, &part).is_err());
}

#[test]
fn a_wall_thinner_than_the_chamfer_is_chamfered_through() {
    // The chamfer 1 mm wide on a wall 0.6 thick takes its top off: what was
    // asked, not a neighbour.
    let tool = mill(90.0, 0.0, 12.0);
    let rib = Contour::rectangle([0.0, 0.0], [0.6, 20.0]);
    let wall = line([0.6, 0.0], [0.6, 20.0]);
    let o = op(vec![edge(wall, 0.0, Side::Outside)], 1.0, 0.5);
    let part = sections(&o, &tool, &[(rib, 0.0)]);
    assert!(chamfer(&o, &tool, &part).is_ok());
}

#[test]
fn the_tip_may_not_go_into_a_floor_under_the_chamfer() {
    let tool = mill(90.0, 0.0, 12.0);
    let boss = Contour::rectangle([5.0, 5.0], [15.0, 15.0]);
    // The boss stands 1 mm on a wider plate: the tip 1.5 below the top
    // would go 0.5 into the plate.
    let plate = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let o = op(vec![edge(boss.clone(), 0.0, Side::Outside)], 1.0, 0.5);
    let part = sections(&o, &tool, &[(boss.clone(), 0.0), (plate.clone(), -1.0)]);
    let e = chamfer(&o, &tool, &part).unwrap_err();
    assert!(e.to_string().contains("tip of the chamfer mill"), "{e}");
    // A 0.3 mm chamfer with no tip offset (a sharp tip on the edge's line)
    // stays 0.7 above the plate.
    let shallow = op(vec![edge(boss.clone(), 0.0, Side::Outside)], 0.3, 0.0);
    let part = sections(&shallow, &tool, &[(boss, 0.0), (plate, -1.0)]);
    let r = chamfer(&shallow, &tool, &part);
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn the_stock_simulation_cuts_the_chamfer() {
    let tool = mill(90.0, 0.0, 12.0);
    let block = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let o = op(vec![edge(block.clone(), 0.0, Side::Outside)], 1.0, 0.5);
    let p = chamfer(&o, &tool, &[]).unwrap();
    let mut program = Program::new("Chamfer", 15.0);
    program.operations.push(ProgramOp {
        copy: None,
        name: "2D Chamfer 1".into(),
        tool,
        spindle_rpm: 8000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: p,
        notes: String::new(),
    });
    let start = HeightMap::of_box(
        &Bounds {
            min: [-10.0, -10.0, -10.0],
            max: [30.0, 30.0, 0.0],
        },
        finest_step(&program),
        MAX_NODES,
    );
    let sim = simulate(&program, start, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let map = &sim.stock;
    let g = map.grid;
    // Halfway along a side: the V's center 0.5 out from the edge, 1.5
    // deep; on the edge 0.5 deep (the 45-degree face 1 wide), 1.2 in from
    // it untouched.
    for j in 0..g.ny {
        for i in 0..g.nx {
            let (x, y) = (g.x(i), g.y(j));
            if (8.0..=12.0).contains(&y) && (17.0..=24.0).contains(&x) {
                let expected = (-1.5 + (x - 20.5).abs()).min(0.0);
                assert!(
                    (map.at(i, j) - expected).abs() < 1e-3,
                    "at {x}, {y}: {} for {expected}",
                    map.at(i, j)
                );
            }
        }
    }
}

#[test]
fn json_defaults() {
    let o: ChamferOp = serde_json::from_value(serde_json::json!({
        "edges": [{"contour": Contour::rectangle([0.0, 0.0], [5.0, 5.0]), "top": 0.0, "side": "outside"}],
        "heights": {"clearance": 10.0, "retract": 2.0},
        "cutting": {"spindle_rpm": 8000.0, "feed": 800.0, "plunge_feed": 200.0},
        "width": 0.5
    }))
    .unwrap();
    assert_eq!(o.tip_offset, 0.0);
    assert_eq!(o.clearance, 0.0);
    assert!(o.lead.is_none());
}

#[test]
fn entry_positions_start_each_edge_loop_at_its_own_height() {
    // LK5a: a point for each closed edge, each at its own height; a point
    // by an open edge is not used.
    let tool = mill(90.0, 0.0, 12.0);
    let high = Contour::rectangle([0.0, 0.0], [10.0, 10.0]);
    let low = Contour::circle([30.0, 5.0], 4.0);
    let mut o = op(
        vec![
            edge(low, -5.0, Side::Inside),
            edge(high, 0.0, Side::Outside),
        ],
        0.5,
        0.2,
    );
    o.entry_points = vec![[5.0, -5.0], [30.0, 3.0]];
    let p = chamfer(&o, &tool, &[]).unwrap();
    // The tool centre 0.2 out from the edge: below the square's bottom
    // side's middle, and inside the hole below its centre.
    let high_start = at(&p, -0.7)[0];
    assert!((high_start[0] - 5.0).abs() < 1e-6 && (high_start[1] + 0.2).abs() < 1e-6);
    let low_start = at(&p, -5.7)[0];
    assert!(
        (low_start[0] - 30.0).abs() < 1e-6 && low_start[1] < 5.0,
        "{low_start:?}"
    );
    assert!(unused_chamfer_entry_positions(&o).is_empty());
    let mut open = op(
        vec![edge(line([0.0, 0.0], [20.0, 0.0]), 0.0, Side::Outside)],
        0.5,
        0.2,
    );
    open.entry_points = vec![[10.0, -3.0]];
    let unused = unused_chamfer_entry_positions(&open);
    assert_eq!(unused.len(), 1);
    assert!(unused[0].1.contains("open edge"));
}
