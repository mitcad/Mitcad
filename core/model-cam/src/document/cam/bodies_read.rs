// SPDX-License-Identifier: MIT
//! Which operations' toolpaths are made from the setup's bodies
//! (mitcad#6617): their fingerprint counts the bodies' versions and places,
//! so that an edit of any of them, not only of a picked one, marks the
//! toolpath out of date. The others read only what they pick, and stay up
//! to date.

use crate::cam::{CamInput, CamOperation, OperationKind};
use mitcad_cam::ops::Side;

/// Whether the toolpath of `op` is made from the setup's bodies. A new kind
/// of operation says so here: whatever takes its work from
/// `cam_setup_bodies` counts them.
pub(super) fn reads_setup_bodies(op: &CamOperation, on_lathe: bool) -> bool {
    // The bodies it picks stand in for the setup's (they count as picks).
    let picks_bodies = op.inputs.iter().any(|i| matches!(i, CamInput::Body { .. }));
    let by_kind = match &op.kind {
        // The surfaces of the picked bodies, else of the setup's; the part
        // turned is always the setup's.
        OperationKind::Roughing3d { .. }
        | OperationKind::RasterFinish { .. }
        | OperationKind::WaterlineFinish { .. }
        | OperationKind::HorizontalFinish
        | OperationKind::RoundFinish { .. }
        | OperationKind::SlopeFinish { .. }
        | OperationKind::TurnFace
        | OperationKind::TurnRough { .. }
        | OperationKind::TurnFinish { .. }
        | OperationKind::TurnGroove { .. }
        | OperationKind::TurnPartOff { .. }
        | OperationKind::TurnDrill { .. }
        | OperationKind::TurnThread { .. } => !picks_bodies,
        // Beside an open outline: which side the part is on, and what the
        // leads and the tangential extension would run into (mitcad#3079).
        // A closed one says its inside and outside itself.
        OperationKind::Contour { side, .. } => {
            *side != Side::On && op.inputs.iter().any(can_be_open)
        }
        // Stock Contours reads where the part rises beside the areas.
        OperationKind::Pocket => op.stock_contours,
        // Adaptive Clearing does so with and without Stock Contours: the
        // open sides of its areas, its open chains, the bosses and holes in
        // them.
        OperationKind::Adaptive { .. }
        // The cone is checked against them.
        | OperationKind::Chamfer2d { .. }
        // They look down their holes in them (mitcad#6014) and find the
        // threads and their ends there.
        | OperationKind::HelicalBore { .. }
        | OperationKind::ThreadMill { .. }
        // Its edges are theirs, also when only some are picked.
        | OperationKind::Deburr { .. }
        // It keeps clear of what stands over its Top, or follows them.
        | OperationKind::Texture { .. } => true,
        // Made from their picks, the stock and earlier operations.
        OperationKind::Facing { .. }
        | OperationKind::Drill { .. }
        | OperationKind::Rest { .. }
        | OperationKind::RouterEdge { .. }
        | OperationKind::VCarve { .. }
        | OperationKind::VCarveClearance { .. }
        | OperationKind::Inlay { .. }
        | OperationKind::Trace { .. } => false,
    };
    // A live tool on a lathe cuts the turned part, which is the bodies'.
    by_kind || (on_lathe && !picks_bodies)
}

/// Whether what is picked can be an open outline: a chain of edges or
/// sketch curves. Faces, sketch profiles, whole sketches, texts and the
/// stock are closed.
fn can_be_open(input: &CamInput) -> bool {
    match input {
        CamInput::Edges { .. } | CamInput::Curves { .. } => true,
        CamInput::Stock
        | CamInput::Face { .. }
        | CamInput::Avoid { .. }
        | CamInput::Region { .. }
        | CamInput::Sketch { .. }
        | CamInput::Text { .. }
        | CamInput::Point { .. }
        | CamInput::Body { .. } => false,
    }
}
