// SPDX-License-Identifier: MIT
//! Router Edge milling (mitcad#2604, step 7; docs/cam.md, "Router Edge
//! milling"): a router bit's centre run along the centre lines the model's
//! Router Edge cut with the same bit, down to the cut's depth. Each line
//! is run from its first vertex; the bit goes down at its start (above the
//! line, to the retract height, then at the plunge feed), cuts along it at
//! the feed and comes up at its end. Passes go from the top down at most
//! the step down apart; a closed line goes straight down to its next pass
//! where it closes, an open one goes back to its start above the work.
//! A bit that narrows going up (a dovetail) cuts in one pass at its full
//! depth (`one_pass`): a pass above it would cut wider than the cut.

use serde::{Deserialize, Serialize};

use super::{Depths, Heights};
use crate::CamError;
use crate::geom::Contour;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{PathBuilder, Toolpath};

/// A Router Edge milling operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouterOp {
    /// The bit's centre lines in the work plane, each run from its first
    /// vertex (round to it again when closed).
    pub paths: Vec<Contour>,
    /// From the face the router sits on (`top`) down to the cutter's lowest
    /// point (`bottom`).
    pub depths: Depths,
    pub heights: Heights,
    pub cutting: Cutting,
    /// The whole depth in one pass, whatever the step down.
    #[serde(default)]
    pub one_pass: bool,
}

/// The toolpath of a Router Edge milling operation.
pub fn router_edge(op: &RouterOp, tool: &Tool) -> Result<Toolpath, CamError> {
    tool.validate().map_err(CamError::new)?;
    op.cutting.validate().map_err(CamError::new)?;
    op.heights.validate(op.depths.top)?;
    if op.paths.is_empty() {
        return Err(CamError::new(
            "The Router Edge operation has nothing to cut.",
        ));
    }
    for path in &op.paths {
        path.validate().map_err(CamError::new)?;
    }
    let depth = op.depths.top - op.depths.bottom;
    if depth > tool.flute_length + 1e-9 {
        return Err(CamError::new(
            "The cut is deeper than the router bit's cutting length.",
        ));
    }
    if depth > tool.length + 1e-9 {
        return Err(CamError::new(
            "The cut is deeper than the tool sticks out of its holder.",
        ));
    }
    let levels = if op.one_pass {
        if depth <= 0.0 {
            return Err(CamError::new("The bottom must be below the top."));
        }
        vec![op.depths.bottom]
    } else {
        if op.depths.step_down > tool.flute_length + 1e-9 {
            return Err(CamError::new(
                "The step down is deeper than the tool's flutes are long.",
            ));
        }
        op.depths.levels()?
    };
    let Heights {
        clearance, retract, ..
    } = op.heights;
    let (feed, plunge) = (op.cutting.feed, op.cutting.plunge_feed);
    let mut b = PathBuilder::new();
    for path in &op.paths {
        let start = path.vertices[0].pos();
        b.retract_to(start, clearance);
        b.rapid([start[0], start[1], retract]);
        for (k, &z) in levels.iter().enumerate() {
            if k > 0 && !path.closed {
                // Back to the start above the work.
                b.retract_to(start, retract);
            }
            b.line([start[0], start[1], z], plunge);
            b.follow(path, z, feed);
        }
        let end = b.at().expect("the bit is placed");
        b.rapid([end[0], end[1], retract]);
    }
    let end = b.at().expect("the bit is placed");
    b.rapid([end[0], end[1], clearance]);
    Ok(b.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Vertex;
    use crate::toolpath::Move;

    fn op(paths: Vec<Contour>, step_down: f64, one_pass: bool) -> RouterOp {
        RouterOp {
            paths,
            depths: Depths {
                top: 0.0,
                bottom: -8.0,
                step_down,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: 1500.0,
                plunge_feed: 500.0,
                ramp_feed: None,
            },
            one_pass,
        }
    }

    fn bit() -> Tool {
        let mut t = Tool::flat_end_mill(3, 14.0);
        t.flute_length = 12.0;
        t.length = 40.0;
        t
    }

    fn line() -> Contour {
        Contour::open(vec![Vertex::line(0.0, -20.0), Vertex::line(0.0, 40.0)])
    }

    /// The cutting moves' heights and ends.
    fn cuts(path: &Toolpath) -> Vec<[f64; 3]> {
        path.moves
            .iter()
            .filter_map(|m| match m {
                Move::Line { to, .. } | Move::Arc { to, .. } => Some(*to),
                Move::Rapid { .. } => None,
            })
            .collect()
    }

    #[test]
    fn an_open_line_is_cut_at_each_pass_from_its_start() {
        let path = router_edge(&op(vec![line()], 4.0, false), &bit()).unwrap();
        // Down at the start, along, back above the work, down, along.
        assert_eq!(
            cuts(&path),
            vec![
                [0.0, -20.0, -4.0],
                [0.0, 40.0, -4.0],
                [0.0, -20.0, -8.0],
                [0.0, 40.0, -8.0]
            ]
        );
        let last = path.moves.last().unwrap().to();
        assert_eq!(last, [0.0, 40.0, 10.0]);
        // One pass whatever the step down when the bit narrows going up.
        let once = router_edge(&op(vec![line()], 4.0, true), &bit()).unwrap();
        assert_eq!(cuts(&once), vec![[0.0, -20.0, -8.0], [0.0, 40.0, -8.0]]);
    }

    #[test]
    fn a_closed_line_goes_straight_down_to_its_next_pass() {
        let square = Contour::polygon(&[[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0]]);
        let path = router_edge(&op(vec![square], 4.0, false), &bit()).unwrap();
        let cuts = cuts(&path);
        // The plunge, four sides, the plunge to the second pass, four sides.
        assert_eq!(cuts.len(), 10);
        assert_eq!(cuts[5], [0.0, 0.0, -8.0]);
        assert!(
            path.moves
                .iter()
                .filter(|m| matches!(m, Move::Rapid { .. }))
                .all(|m| m.to()[2] >= 2.0)
        );
    }

    #[test]
    fn what_the_bit_cannot_cut_is_refused() {
        let mut short = bit();
        short.flute_length = 6.0;
        short.length = 30.0;
        let e = router_edge(&op(vec![line()], 8.0, true), &short).unwrap_err();
        assert!(e.message.contains("cutting length"), "{}", e.message);
        let e = router_edge(&op(Vec::new(), 8.0, true), &bit()).unwrap_err();
        assert!(e.message.contains("nothing to cut"), "{}", e.message);
    }
}
