// SPDX-License-Identifier: MIT
//! The center of a round finishing's passes (mitcad#6017): the point
//! picked, in the work plane, placed by its occurrence and on a nest's
//! sheet once on each copy.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::Region;

use super::SetupFrame;
use crate::Document;
use crate::cam::{CamInput, CamOperation, OperationKind};
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;

/// The picked center is on no part of the setup's sheet.
const CENTER_ELSEWHERE: &str = "The Center of the passes is on none of the parts on the setup's sheet: pick a point of one of them.";

/// A center on each copy of a nested part, without areas to tell them by.
const CENTER_OF_WHICH: &str = "The Center of the passes is on several nested copies: pick a Boundary on the part too, so that each copy is finished round its own center.";

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamRoundOps<K: Kernel> {
    /// The picked centers of a round finishing in the work plane: one, on
    /// a nest's sheet one for each copy there; empty for the boundary's
    /// own center, and for the other kinds.
    fn cam_round_centers(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<Vec<[f64; 2]>, String>;

    /// Follows the picked center's place in the operation's fingerprint.
    fn cam_round_fingerprint(
        &self,
        op: &CamOperation,
        sf: Option<&SetupFrame>,
        f: &mut Fingerprint,
    );
}

impl<K: Kernel> CamRoundOps<K> for Document<K> {
    fn cam_round_centers(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<Vec<[f64; 2]>, String> {
        let OperationKind::RoundFinish {
            center: Some(input),
            ..
        } = &op.kind
        else {
            return Ok(Vec::new());
        };
        let CamInput::Point { at, occurrence, .. } = input else {
            return Err(crate::cam::ROUND_CENTER_POINT.to_owned());
        };
        let point = self.cam_point(at, occurrence)?;
        let centers: Vec<[f64; 2]> = self
            .cam_nest_moves(sf, input)?
            .iter()
            .map(|moved| {
                let w = sf.frame.to_work(moved.apply_point(point));
                [w[0], w[1]]
            })
            .collect();
        if centers.is_empty() {
            return Err(CENTER_ELSEWHERE.to_owned());
        }
        Ok(centers)
    }

    fn cam_round_fingerprint(
        &self,
        op: &CamOperation,
        sf: Option<&SetupFrame>,
        f: &mut Fingerprint,
    ) {
        let Some(sf) = sf else { return };
        match self.cam_round_centers(op, sf) {
            Ok(centers) => {
                for c in centers.iter().flatten() {
                    f.f64(*c);
                }
            }
            Err(e) => {
                f.str(&e);
            }
        }
    }
}

/// The one of the picked `centers` a boundary is finished round: of
/// several (a nest's copies) the nearest to the boundary's middle; none
/// picked, none.
pub(super) fn center_for(
    centers: &[[f64; 2]],
    boundary: Option<&Region>,
) -> Result<Option<[f64; 2]>, String> {
    if centers.len() <= 1 {
        return Ok(centers.first().copied());
    }
    let (lo, hi) = boundary
        .and_then(|r| r.outer.bounds())
        .ok_or_else(|| CENTER_OF_WHICH.to_owned())?;
    let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let far = |c: &[f64; 2]| (c[0] - middle[0]).hypot(c[1] - middle[1]);
    Ok(centers
        .iter()
        .copied()
        .min_by(|a, b| far(a).total_cmp(&far(b))))
}
