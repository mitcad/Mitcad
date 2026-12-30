// SPDX-License-Identifier: MIT
//! The deburring case of mitcad#5828 (a feedback report): a block 100 x 60
//! x 20 mm with a 20 mm hole, its outside and the hole's rim broken by one
//! 2D Chamfer with Chamfer Width 1.00 mm and Chamfer Tip Offset 0.50 mm,
//! climb (clockwise round the outside), with sharp and flat 60 and 90
//! degree chamfer mills: the tip as deep and the centre as far from each
//! edge as the width and the offset ask, the cone exactly that wide at the
//! top, checked against the block's sections (no wall cut beside the
//! chamfer).

use super::*;

const W: f64 = 1.0;
const H: f64 = 0.5;

fn block() -> Contour {
    Contour::rectangle([0.0, 0.0], [100.0, 60.0])
}

fn hole() -> Contour {
    Contour::circle([50.0, 30.0], 10.0)
}

fn mill(angle: f64, tip_diameter: f64) -> Tool {
    let mut tool = Tool::flat_end_mill(4, 12.0);
    tool.name = "Chamfer mill".into();
    tool.shape = ToolShape::VBit {
        angle,
        tip_diameter,
    };
    tool.flute_length = 6.0;
    tool.length = 25.0;
    tool
}

fn op() -> ChamferOp {
    ChamferOp {
        edges: vec![
            ChamferEdge {
                contour: block(),
                top: 0.0,
                side: Side::Outside,
                heights: Vec::new(),
            },
            ChamferEdge {
                contour: hole(),
                top: 0.0,
                side: Side::Inside,
                heights: Vec::new(),
            },
        ],
        direction: Direction::Climb,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 12000.0,
            feed: 800.0,
            plunge_feed: 200.0,
            ramp_feed: None,
        },
        width: W,
        tip_offset: H,
        clearance: 0.0,
        lead: None,
        extension: 0.0,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

/// The block's sections where the chamfer asks for them: the outline and
/// the hole from its bottom (Z -20) to its top (Z 0), nothing above.
fn sections(o: &ChamferOp, tool: &Tool) -> Vec<PartLevel> {
    chamfer_check_heights(o, tool)
        .unwrap()
        .into_iter()
        .map(|z| PartLevel {
            z,
            outlines: if (-20.0..=0.0).contains(&z) {
                vec![block(), hole()]
            } else {
                Vec::new()
            },
        })
        .collect()
}

/// The cutting moves' ends at `z`.
fn at(path: &Toolpath, z: f64) -> Vec<[f64; 2]> {
    path.moves
        .iter()
        .filter(|m| !matches!(m, Move::Rapid { .. }))
        .map(|m| m.to())
        .filter(|p| (p[2] - z).abs() < 1e-9)
        .map(|p| [p[0], p[1]])
        .collect()
}

/// The signed area of a loop of points (positive counter-clockwise).
fn signed_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

#[test]
fn the_block_and_its_hole_take_the_width_and_the_tip_offset_with_every_mill() {
    for (angle, tip) in [(90.0, 0.0), (90.0, 0.2), (60.0, 0.0), (60.0, 0.4)] {
        let tool = mill(angle, tip);
        let o = op();
        let part = sections(&o, &tool);
        let path = chamfer(&o, &tool, &part).unwrap_or_else(|e| panic!("{angle}°, tip {tip}: {e}"));
        let tan = (angle / 2.0_f64).to_radians().tan();
        let depth = W / tan + H;
        let offset = tip / 2.0 + H * tan;
        // The cone at the top reaches the width past the edge.
        assert!((tip / 2.0 + depth * tan - (offset + W)).abs() < 1e-9);
        let pts = at(&path, -depth);
        let outside: Vec<[f64; 2]> = pts
            .iter()
            .copied()
            .filter(|q| !block().contains(*q))
            .collect();
        let rim: Vec<[f64; 2]> = pts
            .iter()
            .copied()
            .filter(|q| hole().contains(*q))
            .collect();
        // None of them inside the block: the two filters take every point.
        assert_eq!(outside.len() + rim.len(), pts.len(), "{angle}°, tip {tip}");
        assert!(
            outside.len() >= 4 && rim.len() >= 2,
            "{angle}°, tip {tip}: {pts:?}"
        );
        for q in &outside {
            let d = path::distance_to(&[block()], *q);
            assert!(
                (d - offset).abs() < 1e-6,
                "{angle}°, tip {tip}: {q:?} is {d} from the outside"
            );
        }
        for q in &rim {
            let d = (q[0] - 50.0).hypot(q[1] - 30.0);
            assert!(
                (d - (10.0 - offset)).abs() < 1e-6,
                "{angle}°, tip {tip}: {q:?} is {d} from the hole's middle"
            );
        }
        // Nothing deeper than the tip.
        assert!(path.moves.iter().all(|m| m.to()[2] >= -depth - 1e-9));
        // Climb: clockwise round the outside, counter-clockwise round the
        // rim (the part on the right of the travel both times).
        assert!(signed_area(&outside) < 0.0, "{angle}°, tip {tip}");
        let ring: Vec<[f64; 2]> = sampled(&path, -depth)
            .into_iter()
            .filter(|q| hole().contains(*q))
            .collect();
        assert!(signed_area(&ring) > 0.0, "{angle}°, tip {tip}");
    }
}

/// The points of the cutting moves at `z` with the arcs between them,
/// in order.
fn sampled(path: &Toolpath, z: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut from: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let Some(f) = from
            && !matches!(m, Move::Rapid { .. })
            && (f[2] - z).abs() < 1e-9
            && (m.to()[2] - z).abs() < 1e-9
        {
            out.extend(move_points(f, m, 0.01).into_iter().map(|p| [p[0], p[1]]));
        }
        from = Some(m.to());
    }
    out
}
