// SPDX-License-Identifier: MIT
//! Contour on the line with a V-bit (mitcad#2589, GitHub
//! mitcad/Mitcad#747): the stock simulation of an engraving cutter along a
//! line cuts its V groove, and outside and inside stay refused.

use super::*;
use crate::geom::Vertex;
use crate::machine::Bounds;
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::stock::{HeightMap, MAX_NODES, finest_step, simulate};

/// A V-bit of `diameter` with its included `angle` and tip, as the model
/// makes of the library's engraving cutters and chamfer mills.
fn v_bit(angle: f64, tip_diameter: f64, diameter: f64) -> Tool {
    let mut tool = Tool::flat_end_mill(3, diameter);
    tool.name = "V-bit".into();
    tool.shape = ToolShape::VBit {
        angle,
        tip_diameter,
    };
    tool.flute_length = 3.0;
    tool.length = 20.0;
    tool
}

fn op(contours: Vec<Contour>, side: Side, bottom: f64, step_down: f64) -> ContourOp {
    ContourOp {
        contours,
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom,
            step_down,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 600.0,
            plunge_feed: 200.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        tabs: None,
        ramp: None,
        lead: None,
        extension: 0.0,
        finishing: None,
        finish_feed: None,
        slot_feed: None,
        repeat_finishing: false,
        finishing_overlap: 0.0,
        sides: Vec::new(),
        finishing_stepdowns: None,
        finish_at_final_depth: false,
        order_by_depth: false,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

fn line(from: [f64; 2], to: [f64; 2]) -> Contour {
    let ends = vec![Vertex::line(from[0], from[1]), Vertex::line(to[0], to[1])];
    Contour::open(ends)
}

#[test]
fn the_stock_simulation_cuts_the_v_bits_groove() {
    let tool = v_bit(90.0, 0.0, 6.0);
    let p = contour(
        &op(vec![line([10.0, 20.0], [30.0, 20.0])], Side::On, -1.0, 1.0),
        &tool,
    )
    .unwrap();
    let mut program = Program::new("Engraving", 15.0);
    program.operations.push(ProgramOp {
        copy: None,
        name: "Contour 1".into(),
        tool,
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: p,
        notes: String::new(),
    });
    let start = HeightMap::of_box(
        &Bounds {
            min: [0.0, 0.0, -10.0],
            max: [40.0, 40.0, 0.0],
        },
        finest_step(&program),
        MAX_NODES,
    );
    let sim = simulate(&program, start, None, |_, _| {});
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    let map = &sim.stock;
    let g = map.grid;
    let mut deepest = 0.0_f64;
    for j in 0..g.ny {
        for i in 0..g.nx {
            let (x, y) = (g.x(i), g.y(j));
            deepest = deepest.min(map.at(i, j));
            // Along the middle of the line: a 90 degree V, 1 mm deep and
            // 2 mm wide at the top (a flat end mill would cut 6 mm).
            if (12.0..=28.0).contains(&x) {
                let d = (y - 20.0).abs();
                let expected = (-1.0 + d).min(0.0);
                assert!(
                    (map.at(i, j) - expected).abs() < 1e-3,
                    "at {x}, {y}: {} for {expected}",
                    map.at(i, j)
                );
            }
        }
    }
    assert!((deepest + 1.0).abs() < 1e-6, "{deepest}");
}

#[test]
fn outside_and_inside_refuse_a_v_bit() {
    let tool = v_bit(90.0, 0.0, 6.0);
    let square = Contour::rectangle([0.0, 0.0], [20.0, 10.0]);
    for side in [Side::Outside, Side::Inside] {
        let e = contour(&op(vec![square.clone()], side, -1.0, 1.0), &tool).unwrap_err();
        assert!(e.to_string().contains("on the line"), "{e}");
    }
}
