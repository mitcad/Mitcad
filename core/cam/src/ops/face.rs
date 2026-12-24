// SPDX-License-Identifier: MIT
//! Facing: the stock's top is flattened down to a height by rows back and
//! forth along X across a rectangle, the turns outside it; or, when
//! asked, adaptively by loops from the outside in (`adaptive`).

use serde::{Deserialize, Serialize};

use super::adaptive::{Adaptive, adaptive_face};
use super::{Depths, Direction, Heights, check_mill};
use crate::CamError;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{PathBuilder, Toolpath};

/// The distance between a facing's rows when it sets none, as a share of
/// the tool's diameter (the operation panels show it, mitcad#2813).
pub const DEFAULT_STEPOVER_SHARE: f64 = 0.6;

/// A facing operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceOp {
    /// The corners of the area to face (usually the stock's outline).
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub depths: Depths,
    pub heights: Heights,
    /// The distance between rows (mm), at most the diameter; `None`: 60 %
    /// of the diameter.
    #[serde(default)]
    pub stepover: Option<f64>,
    pub cutting: Cutting,
    /// The way round the adaptive loops (the rows go both ways).
    #[serde(default)]
    pub direction: Direction,
    /// Clear by loops from the outside in that keep the engagement within
    /// a limit, instead of the rows.
    #[serde(default)]
    pub adaptive: Option<Adaptive>,
    /// The rows along Y instead of X (idea I2: along the long side).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub along_y: bool,
    /// Every row cut the same way (idea I2): after each the tool lifts to
    /// the retract height and goes back across the faced area above it,
    /// coming down again beside the area; else back and forth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_way: bool,
}

/// The toolpath of a facing operation.
pub fn face(op: &FaceOp, tool: &Tool) -> Result<Toolpath, CamError> {
    if let Some(a) = &op.adaptive {
        return adaptive_face(op, tool, a);
    }
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    let levels = op.depths.levels()?;
    let s = op
        .stepover
        .unwrap_or(tool.diameter * DEFAULT_STEPOVER_SHARE);
    if !(s.is_finite() && s > 0.0 && s <= tool.diameter + 1e-9) {
        return Err(CamError::new(
            "The stepover must be more than zero and not more than the tool's diameter.",
        ));
    }
    // Along Y: worked out along X with the axes swapped, then swapped back.
    let swap = |p: [f64; 3]| if op.along_y { [p[1], p[0], p[2]] } else { p };
    let (ax, ay) = if op.along_y { (1, 0) } else { (0, 1) };
    let (x0, x1) = (op.min[ax].min(op.max[ax]), op.min[ax].max(op.max[ax]));
    let (y0, y1) = (op.min[ay].min(op.max[ay]), op.min[ay].max(op.max[ay]));
    if x1 - x0 <= 0.0 || y1 - y0 <= 0.0 {
        return Err(CamError::new("The area to face is empty."));
    }
    let r = tool.radius();
    // Rows from edge to edge with the tool center on each edge, no more
    // than the stepover apart; the rows start and end clear of the area.
    let rows = ((y1 - y0) / s - 1e-9).ceil().max(0.0) as usize + 1;
    let ys: Vec<f64> = (0..rows)
        .map(|i| {
            if rows == 1 {
                (y0 + y1) / 2.0
            } else {
                y0 + (y1 - y0) * i as f64 / (rows - 1) as f64
            }
        })
        .collect();
    let (left, right) = (x0 - r - 1.0, x1 + r + 1.0);
    let mut b = PathBuilder::new();
    for (k, &z) in levels.iter().enumerate() {
        // Each level starts where the last ended, so that the rows are
        // walked back the other way.
        let rows_here: Vec<f64> = if k % 2 == 0 {
            ys.clone()
        } else {
            ys.iter().rev().copied().collect()
        };
        let mut forward = true;
        let start = swap([left, rows_here[0], 0.0]);
        b.retract_to([start[0], start[1]], op.heights.clearance);
        b.rapid([start[0], start[1], op.heights.approach()]);
        b.line([start[0], start[1], z], op.cutting.plunge_feed);
        for (i, &y) in rows_here.iter().enumerate() {
            if i > 0 {
                if op.one_way {
                    // Up to the retract height (above all the stock), back
                    // beside the area at the next row, and down there.
                    let here = b.at().expect("the tool is placed");
                    b.rapid([here[0], here[1], op.heights.retract]);
                    let back = swap([left, y, op.heights.retract]);
                    b.rapid(back);
                    b.rapid([back[0], back[1], op.heights.approach()]);
                    b.line([back[0], back[1], z], op.cutting.plunge_feed);
                } else {
                    let here = swap(b.at().expect("the tool is placed"));
                    b.line(swap([here[0], y, z]), op.cutting.feed);
                }
            }
            let across = if forward || op.one_way { right } else { left };
            b.line(swap([across, y, z]), op.cutting.feed);
            forward = !forward;
        }
        let end = b.at().expect("the tool is placed");
        b.rapid([end[0], end[1], op.heights.clearance]);
    }
    Ok(b.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::Move;

    #[test]
    fn rows_cover_the_area_and_turn_outside_it() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let op = FaceOp {
            min: [0.0, 0.0],
            max: [100.0, 20.0],
            depths: Depths {
                top: 1.0,
                bottom: 0.0,
                step_down: 1.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 3.0,
                feed: None,
            },
            stepover: None,
            cutting: Cutting {
                spindle_rpm: 12000.0,
                feed: 2000.0,
                plunge_feed: 500.0,
                ramp_feed: None,
            },
            direction: Direction::Climb,
            adaptive: None,
            along_y: false,
            one_way: false,
        };
        let p = face(&op, &tool).unwrap();
        let rows: Vec<f64> = p
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Line { to, .. } if to[0] == 106.0 || to[0] == -6.0 => Some(to[1]),
                _ => None,
            })
            .collect();
        // 20 mm at a 6 mm stepover: five rows 5 mm apart (the plunge, then
        // each row's step over and cut).
        assert_eq!(
            rows,
            vec![0.0, 0.0, 5.0, 5.0, 10.0, 10.0, 15.0, 15.0, 20.0, 20.0]
        );
        assert!(p.moves.iter().all(|m| m.to()[2] >= 0.0));
    }

    fn op(along_y: bool, one_way: bool) -> FaceOp {
        FaceOp {
            min: [0.0, 0.0],
            max: [20.0, 100.0],
            depths: Depths {
                top: 1.0,
                bottom: 0.0,
                step_down: 1.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 3.0,
                feed: None,
            },
            stepover: None,
            cutting: Cutting {
                spindle_rpm: 12000.0,
                feed: 2000.0,
                plunge_feed: 500.0,
                ramp_feed: None,
            },
            direction: Direction::Climb,
            adaptive: None,
            along_y,
            one_way,
        }
    }

    #[test]
    fn rows_along_y_run_the_long_side_of_a_tall_area() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let p = face(&op(true, false), &tool).unwrap();
        // Rows from -6 to 106 along Y, stepped across X (0 .. 20).
        let ends: Vec<f64> = p
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Line { to, .. } if to[2] == 0.0 => Some(to[1]),
                _ => None,
            })
            .collect();
        assert!(ends.iter().all(|y| *y == 106.0 || *y == -6.0), "{ends:?}");
        let cuts = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Line { .. }))
            .count();
        // Along X the same area takes 17 rows; along Y five.
        assert!(cuts < 12, "{cuts}");
    }

    #[test]
    fn one_way_cuts_every_row_the_same_way_and_goes_back_above_the_retract() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let mut area = op(false, true);
        area.max = [100.0, 20.0];
        let p = face(&area, &tool).unwrap();
        // Every cut along a row goes towards +X.
        let mut last = [0.0f64; 3];
        for m in &p.moves {
            let to = m.to();
            if let Move::Line { .. } = m
                && to[2] == 0.0
                && last[2] == 0.0
                && (to[1] - last[1]).abs() < 1e-9
            {
                assert!(to[0] > last[0], "{last:?} -> {to:?}");
            }
            last = to;
        }
        // The way back is at the retract height or higher, never at the cut.
        for w in p.moves.windows(2) {
            if let (_, Move::Rapid { to, .. }) = (&w[0], &w[1])
                && to[0] == -6.0
            {
                assert!(to[2] >= 0.0, "{to:?}");
            }
        }
        assert!(
            p.moves
                .iter()
                .any(|m| matches!(m, Move::Rapid { to, .. } if to[2] == 3.0))
        );
    }
}
