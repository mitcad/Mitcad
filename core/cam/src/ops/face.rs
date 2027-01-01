// SPDX-License-Identifier: MIT
//! Facing: the stock's top is flattened down to a height by rows back and
//! forth along X across a rectangle, the turns outside it; or, when
//! asked, adaptively by loops from the outside in (`adaptive`).

use serde::{Deserialize, Serialize};

use super::adaptive::{Adaptive, adaptive_face};
use super::drill::segment_triangle_distance;
use super::{Depths, Direction, Heights, check_mill};
use crate::CamError;
use crate::geom::POS_EPS;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{Move, P3, PathBuilder, Toolpath};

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
        crate::stop::check()?;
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

/// The outline of a piece of stock on the table, in work coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StockOutline {
    /// The corners of the box round it, in order.
    pub corners: [[f64; 2]; 4],
    /// Whether the toolpath cuts this piece; else it is another copy's of a
    /// toolpath pattern.
    pub own: bool,
}

/// Refuses `path` unless `tool`, which does not cut at its center (a face
/// mill), keeps its whole width clear of all of `stock`, whose top is at
/// `top`, wherever it goes down or travels at the rapid rate below that top.
/// The stock counts as it began, whatever was cut before.
pub fn check_ways_down(
    path: &Toolpath,
    tool: &Tool,
    top: f64,
    stock: impl IntoIterator<Item = StockOutline>,
) -> Result<(), CamError> {
    // The cutter and what is above it: how far over the tip each starts,
    // and its radius.
    let mut widths = vec![[0.0, tool.radius()]];
    widths.extend(tool.above_flutes().iter().map(|c| [c[0], c[2]]));
    // The moves that must be clear: from, to, the room each needs, and
    // whether it goes down.
    let mut ways: Vec<(P3, P3, f64, bool)> = Vec::new();
    let mut last = None;
    for m in &path.moves {
        let to = m.to();
        let from = last.replace(to).unwrap_or(to);
        let down = to[2] < from[2] - 1e-9;
        let across = (0..2).any(|k| (to[k] - from[k]).abs() > 1e-9);
        // A level cut and a lift out of it go down nowhere.
        if !(down || across && matches!(m, Move::Rapid { .. })) {
            continue;
        }
        let z = from[2].min(to[2]);
        let Some(wide) = widths
            .iter()
            .filter(|[over, _]| z + over < top - POS_EPS)
            .map(|[_, r]| *r)
            .reduce(f64::max)
        else {
            continue;
        };
        // An arc down stays within its circle.
        let bulge = match m {
            Move::Arc { center, .. } => 2.0 * (to[0] - center[0]).hypot(to[1] - center[1]),
            _ => 0.0,
        };
        ways.push((from, to, wide + bulge + POS_EPS, down));
    }
    // What they reach: a piece of stock beyond it needs no closer look.
    let reach: [[f64; 2]; 2] = std::array::from_fn(|k| {
        ways.iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], w| {
                [
                    low.min(w.0[k].min(w.1[k]) - w.2),
                    high.max(w.0[k].max(w.1[k]) + w.2),
                ]
            })
    });
    for StockOutline { corners: c, own } in stock {
        if (0..2)
            .any(|k| c.iter().all(|p| p[k] > reach[k][1]) || c.iter().all(|p| p[k] < reach[k][0]))
        {
            continue;
        }
        crate::stop::check()?;
        let halves = [[c[0], c[1], c[2]], [c[0], c[2], c[3]]].map(|t| t.map(|p| [p[0], p[1], top]));
        for (from, to, room, down) in &ways {
            let (a, b) = ([from[0], from[1]], [to[0], to[1]]);
            if halves
                .iter()
                .all(|t| segment_triangle_distance(a, b, t) > *room)
            {
                continue;
            }
            let n = tool.number;
            let why = if !own {
                format!(
                    "Tool {n} is a face mill, which does not cut at its center: it would come down into the stock of another copy of the toolpath pattern. Space the copies farther apart, or choose a flat or bull nose end mill."
                )
            } else if *down {
                format!(
                    "Tool {n} is a face mill, which does not cut at its center: it would come down into the stock. Clear Area to face the whole stock, pick an Area that reaches the stock's edges, or choose a flat or bull nose end mill."
                )
            } else {
                format!(
                    "Tool {n} is a face mill, and between its rows it would go through the stock: set the Retract Height above the stock's top."
                )
            };
            return Err(CamError::new(why).placed_at(*to));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::CopyPlace;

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

    /// A face mill comes down clear of the stock whichever way it faces the
    /// whole of it, and is refused where its edge would meet the stock though
    /// its center is beside the area (mitcad#8001).
    #[test]
    fn a_face_mill_never_comes_down_into_the_stock() {
        let mut tool = Tool::flat_end_mill(4, 50.8);
        tool.shape = crate::tool::ToolShape::BullNose { corner_radius: 0.8 };
        let (min, max) = ([0.0, 0.0], [120.0, 90.0]);
        let stock = StockOutline {
            corners: CopyPlace::default().corners(min, max),
            own: true,
        };
        let check = |o: &FaceOp| check_ways_down(&face(o, &tool).unwrap(), &tool, 4.0, [stock]);
        for (along_y, one_way, adaptive) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (true, true, false),
            (false, false, true),
        ] {
            let mut o = op(along_y, one_way);
            (o.min, o.max) = (min, max);
            o.depths.top = 4.0;
            o.heights.retract = 6.0;
            o.adaptive = adaptive.then(Adaptive::default);
            let case = format!("along_y {along_y}, one_way {one_way}, adaptive {adaptive}");
            assert_eq!(o.depths.levels().unwrap().len(), 4);
            check(&o).unwrap_or_else(|e| panic!("{case}: {e:?}"));
            // The center comes down beside the inset area, the edge on stock.
            (o.min, o.max) = ([10.0, 10.0], [110.0, 80.0]);
            let e = check(&o).expect_err(&case);
            assert!(
                e.message.contains("come down into the stock."),
                "{case}: {e:?}"
            );
            assert!(e.at.is_some(), "{case}");
        }
        // The rows start 1 mm clear of the area: an area less than that
        // inside the stock's edge is still clear, one 1 mm inside touches.
        let mut o = op(false, false);
        (o.min, o.max) = ([0.9, 0.0], max);
        check(&o).unwrap();
        o.min = [1.0, 0.0];
        check(&o).unwrap_err();
        // One way, back over the area below the stock's top.
        let mut o = op(false, true);
        (o.min, o.max) = (min, max);
        let e = check(&o).unwrap_err();
        assert!(e.message.contains("Retract Height"), "{e:?}");

        // Beside it another copy's stock: in the way 40 mm off, not 60 mm;
        // there turned an eighth, its corner is.
        o.heights.retract = 6.0;
        let path = face(&o, &tool).unwrap();
        let beside = |x: f64, turn: f64| {
            let place = CopyPlace::turned_about([x - 45.0, 45.0], turn);
            let other = StockOutline {
                corners: place.corners([x - 90.0, 0.0], [x, 90.0]),
                own: false,
            };
            check_ways_down(&path, &tool, 4.0, [stock, other])
        };
        beside(-60.0, 0.0).unwrap();
        beside(-60.0, 45.0).unwrap_err();
        let e = beside(-40.0, 0.0).unwrap_err();
        assert!(e.message.contains("another copy"), "{e:?}");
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
                assert!(to[2] >= 3.0, "{to:?}");
            }
        }
    }
}
