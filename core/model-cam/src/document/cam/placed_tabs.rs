// SPDX-License-Identifier: MIT
//! A Contour's holding tabs At Positions (mitcad#6197, GitHub
//! mitcad/Mitcad#1870): each picked point (`tabs.positions`, `point`
//! inputs) in the setup's work plane, for the engine, which stands a tab on
//! the outline it is nearest.
//!
//! **On a nest's sheet** (mitcad#3362) the outlines are cut where the
//! copies of the part lie: a point goes with the pick of the operation
//! whose outline it is nearest, to each copy of that pick on the sheet, so
//! every copy has its tabs.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::ops::Side;

use super::{Document, Outlines, SetupFrame, contour_outlines};
use crate::cam::{CamInput, CamOperation, NOT_A_TAB_POSITION};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPlacedTabsOps<K: Kernel> {
    /// A tab position in the design, placed by the occurrence it was
    /// picked in.
    fn cam_tab_position(&self, input: &CamInput) -> Result<[f64; 3], String>;

    /// The tab positions of a Contour cut on `side`, in the work plane:
    /// one point each, on a nest's sheet one for each copy there.
    fn cam_tab_points(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
        side: Side,
        positions: &[CamInput],
    ) -> Result<Vec<[f64; 2]>, String>;
}

impl<K: Kernel> CamPlacedTabsOps<K> for Document<K> {
    fn cam_tab_position(&self, input: &CamInput) -> Result<[f64; 3], String> {
        match input {
            CamInput::Point { at, occurrence, .. } => self.cam_point(at, occurrence),
            _ => Err(NOT_A_TAB_POSITION.to_owned()),
        }
    }

    fn cam_tab_points(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
        side: Side,
        positions: &[CamInput],
    ) -> Result<Vec<[f64; 2]>, String> {
        let work = |p: [f64; 3]| {
            let w = sf.frame.to_work(p);
            [w[0], w[1]]
        };
        if sf.nest.is_none() {
            return positions
                .iter()
                .map(|input| self.cam_tab_position(input).map(work))
                .collect();
        }
        // Each pick's copies on the sheet, with its outlines there.
        let mut picks: Vec<(Vec<Transform>, Outlines)> = Vec::new();
        for input in &op.inputs {
            let moves = self.cam_nest_moves(sf, input)?;
            if moves.is_empty() {
                continue;
            }
            let mut alone = op.clone();
            alone.inputs = vec![input.clone()];
            picks.push((moves, self.cam_outlines(&alone, sf)?));
        }
        let mut points = Vec::new();
        for input in positions {
            let p = self.cam_tab_position(input)?;
            let nearest = picks
                .iter()
                .map(|(moves, outlines)| {
                    // Every copy lies the same to its own outlines.
                    let at = work(moves[0].apply_point(p));
                    let away = contour_outlines(outlines, side)
                        .iter()
                        .map(|(c, _)| c.distance_to(at))
                        .fold(f64::INFINITY, f64::min);
                    (away, moves)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, moves)) = nearest {
                points.extend(moves.iter().map(|m| work(m.apply_point(p))));
            }
        }
        Ok(points)
    }
}
