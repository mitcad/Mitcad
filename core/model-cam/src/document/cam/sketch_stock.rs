// SPDX-License-Identifier: MIT
//! A mill's fixed-size stock in a setup without bodies (mitcad#8005): 2D
//! milling from a sketch alone. The box of the outlines the setup's
//! operations pick stands where the bodies' box does; with no picks yet the
//! work zero does, so that a setup is valid as soon as it is made.

#[allow(unused_imports)]
use crate::ops::*;

use super::{Document, SetupFrame};
use crate::cam::outline::WorkFrame;
use crate::cam::{CamInput, CamOperation, CamSetup, WcsOrigin};
use crate::kernel::Kernel;

/// Around the bodies without any.
const NO_BODIES: &str =
    "The setup has no bodies to machine: choose Fixed size stock to machine sketch curves alone.";

/// A lathe's, and of bodies that have no shape. A lathe shows words of its
/// own; these are in the fingerprints of what it turned from a bar without
/// bodies, so other words would put those toolpaths out of date.
pub(crate) const NO_SHAPES: &str = "The setup has no bodies to machine.";

/// Why Around the bodies finds no box.
pub(crate) fn no_bodies(on_lathe: bool) -> String {
    if on_lathe { NO_SHAPES } else { NO_BODIES }.to_owned()
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamSketchStockOps<K: Kernel> {
    /// The box in `axes` that stands for the bodies' in a setup without
    /// any: of the sketch regions, sketches, sketch curves and texts its
    /// operations pick, the suppressed ones' too, so that suppressing one
    /// does not move the stock. A pick that is gone or not level is its
    /// operation's error and left out here. Without picks a point: the work
    /// zero picked, else the design's origin.
    fn cam_picks_box(&self, setup: &CamSetup, axes: &WorkFrame) -> ([f64; 3], [f64; 3]);
}

impl<K: Kernel> CamSketchStockOps<K> for Document<K> {
    fn cam_picks_box(&self, setup: &CamSetup, axes: &WorkFrame) -> ([f64; 3], [f64; 3]) {
        // Outlines of sketches read the axes of it and nothing else.
        let sf = SetupFrame::of_axes(axes);
        let mut found: Option<([f64; 3], [f64; 3])> = None;
        for op in &setup.operations {
            for input in &op.inputs {
                if !matches!(
                    input,
                    CamInput::Region { .. }
                        | CamInput::Sketch { .. }
                        | CamInput::Curves { .. }
                        | CamInput::Text { .. }
                ) {
                    continue;
                }
                let alone = CamOperation {
                    inputs: vec![input.clone()],
                    ..op.clone()
                };
                let Ok(outlines) = self.cam_outlines(&alone, &sf) else {
                    continue;
                };
                let Some((lo, hi)) = outlines.extent else {
                    continue;
                };
                for (_, z) in &outlines.all {
                    let (low, high) = ([lo[0], lo[1], *z], [hi[0], hi[1], *z]);
                    let (min, max) = found.get_or_insert((low, high));
                    for k in 0..3 {
                        min[k] = min[k].min(low[k]);
                        max[k] = max[k].max(high[k]);
                    }
                }
            }
        }
        found.unwrap_or_else(|| {
            let zero = match &setup.wcs.origin {
                // (One that is lost is told with the work zero.)
                WcsOrigin::Point { at, occurrence } => self
                    .cam_point(at, occurrence)
                    .map_or([0.0; 3], |point| axes.to_work(point)),
                _ => [0.0; 3],
            };
            (zero, zero)
        })
    }
}
