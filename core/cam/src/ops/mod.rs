// SPDX-License-Identifier: MIT
//! The 2.5-axis operations: each makes a toolpath from planar outlines,
//! heights and a tool (docs/cam.md, "Operations"). All values are in the
//! work coordinates (mm), Z up, the stock's top usually at Z 0.

pub mod chamfer;
pub mod contour;
pub mod drill;
pub mod face;
pub mod pocket;
pub mod pocket_outside;

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::geom::POS_EPS;
use crate::tool::{Cutting, Tool, ToolShape};

pub use chamfer::{
    ChamferEdge, ChamferOp, chamfer, chamfer_check_heights, unused_chamfer_entry_positions,
};
pub use contour::{ContourOp, Side, contour};
pub use drill::{DrillOp, HopCheck, drill, drill_with};
pub use face::{FaceOp, face};
pub use pocket::{PocketOp, pocket, pockets_by_depth};

// Entries, tabs, leads, adaptive clearing and rest clean-up (phase 2 of
// mitcad#1013).
pub mod adaptive;
pub mod entry;
pub(crate) mod path;
pub mod rest;

pub use adaptive::{
    Adaptive, EarlierCut, adaptive_face, adaptive_open_sides, adaptive_pocket, engagement,
    engagement_after, left_after, left_for_smaller_tool, open_sides_after, pocket_after,
    pocket_leaving, predrill_unused, straight_down, too_large_to_measure,
};
pub use contour::ContourRamp;
pub use contour::{Lead, LeadKind, TabLayout, TabShape, Tabs, unused_entry_positions};
// The leads and the extension checked against the part (mitcad#3079).
pub use contour::{PART_TOLERANCE, PartLevel, contour_with_part};
pub use entry::{Entry, EntryUsed};
pub use rest::{RestOp, RestStockOp, rest, rest_from_stock, rest_pieces};

// 3-axis machining of freeform bodies on their triangle meshes: roughing
// by levels, raster and waterline finishing (phase 3 of mitcad#1013).
pub mod raster;
pub mod roughing;
pub mod surface;
pub mod waterline;
pub(crate) mod zlevel;

pub use raster::{RasterOp, raster};
pub use roughing::{Roughing3dOp, Told, roughing, roughing_after, roughing_told};
pub use surface::{Contact, Surface, SurfaceCutter, held_by_shank};
pub use waterline::{WaterlineOp, waterline};

// Horizontal finishing: the level areas of the bodies, each at its own
// height (mitcad#6015).
pub mod horizontal;

pub use horizontal::{Floor, HorizontalOp, HorizontalPath, horizontal};

// Slope finishing: rows on the shallow ground and levels round the steep
// walls in one operation, spaced by one cusp height.
pub mod slope;

// What earlier operations left standing in a finishing's way.
pub mod leftover;

pub use leftover::{Leftover, MOST_STOCK, Standing, runs_into};

pub use slope::{
    Avoid, ShallowPasses, SlopeAreas, SlopeOp, SlopeOrder, SlopePath, SlopeSpacing, slope_finish,
    slope_finish_clear_of,
};

// Router Edge milling: a router bit along the centre lines of the model's
// Router Edge cut (mitcad#2604, step 7).
pub mod router;

pub use router::{RouterOp, router_edge};

// V-Carve: a V-bit along the medial axis of closed outlines, as deep as
// they are wide (mitcad#5828).
pub mod vcarve;

pub use vcarve::{VCarveArea, VCarveLetter, VCarveOp, VCarveStats, VCarved, vcarve};
// Its clearance tools (VC4, mitcad#5834).
pub use vcarve::{ClearedBy, VCarveClearOp, vcarve_clearance};
// Round finishing: a spiral or radii round a center over the bodies'
// surfaces (mitcad#6017).
pub mod round;

pub use round::{RoundOp, RoundPattern, round_finish};

// Helical Bore: round holes milled to size down a helix (mitcad#6014).
pub mod helical_bore;

pub use helical_bore::{BoreFinish, BoreHole, HelicalBoreOp, helical_bore};

// Trace: the tool along lines, on them or beside them.
pub mod trace;

pub use trace::{
    Hop, Sideways, TraceLine, TraceOp, line_depth, single_strokes, specks_on_strokes, trace,
    trace_with,
};

// Thread Milling: a thread mill round holes and bosses on the thread's
// helix.
pub mod thread_mill;

pub use thread_mill::{ThreadMillOp, ThreadPlace, ThreadSchedule, thread_mill};

// Deburr: a chamfer mill along every sharp edge it reaches from above.
pub mod deburr;

pub use deburr::{
    DeburrHolder, DeburrOnly, DeburrOp, DeburrPart, Deburred, Left, Way, Why, deburr,
    deburr_uncovered,
};

/// The depths an operation cuts between: from `top` down to `bottom` in
/// passes of at most `step_down`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Depths {
    /// Z of the material's top where the cut starts.
    pub top: f64,
    /// Z of the final floor.
    pub bottom: f64,
    /// The deepest pass (mm), more than zero.
    pub step_down: f64,
}

impl Depths {
    /// The Z of each pass, top to bottom, the passes equal in depth.
    pub fn levels(&self) -> Result<Vec<f64>, CamError> {
        let total = self.top - self.bottom;
        if !(self.top.is_finite() && self.bottom.is_finite()) {
            return Err(CamError::new("The depths must be numbers."));
        }
        if total <= 0.0 {
            return Err(CamError::new("The bottom must be below the top."));
        }
        if !(self.step_down.is_finite() && self.step_down > 0.0) {
            return Err(CamError::new("The step down must be more than zero."));
        }
        // A depth a hair over a whole number of steps (a stock top a
        // bounding box's tolerance above the part, 0.0000001 mm) is that
        // many passes, not one more (mitcad#3011): the slack is a length,
        // the position tolerance, but never more than a thousandth of a
        // very short step, so no pass runs noticeably deeper than the step.
        let slack = POS_EPS.min(self.step_down * 1e-3);
        let n = ((total - slack) / self.step_down).ceil().max(1.0) as usize;
        Ok((1..=n)
            .map(|i| {
                if i == n {
                    self.bottom
                } else {
                    self.top - total * i as f64 / n as f64
                }
            })
            .collect())
    }
}

/// The heights the tool moves at between cuts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heights {
    /// Rapids between features and at the start and end, clear of the
    /// stock and the clamps.
    pub clearance: f64,
    /// Rapids end here above the material before a plunge at the plunge
    /// feed; between `top` and `clearance`. The tool lifts here between
    /// passes.
    pub retract: f64,
    /// Feed Height (LK4a): where the rapid down before a plunge or an
    /// entry ends, the feed starting there; between `top` and `retract`.
    /// None: at `retract`, as before (files without it unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<f64>,
}

impl Heights {
    pub fn validate(&self, top: f64) -> Result<(), CamError> {
        if !(self.clearance.is_finite() && self.retract.is_finite()) {
            return Err(CamError::new("The heights must be numbers."));
        }
        if self.retract < top {
            return Err(CamError::new(
                "The retract height must not be below the top.",
            ));
        }
        if self.clearance < self.retract {
            return Err(CamError::new(
                "The clearance height must not be below the retract height.",
            ));
        }
        if let Some(feed) = self.feed {
            if !feed.is_finite() {
                return Err(CamError::new("The heights must be numbers."));
            }
            if feed < top - 1e-9 {
                return Err(CamError::new("The feed height must not be below the top."));
            }
            if feed > self.retract + 1e-9 {
                return Err(CamError::new(
                    "The feed height must not be above the retract height.",
                ));
            }
        }
        Ok(())
    }

    /// Where the rapid down before a plunge or an entry ends (LK4a): the
    /// Feed Height, else the retract height.
    pub fn approach(&self) -> f64 {
        self.feed.unwrap_or(self.retract)
    }
}

/// Which way the tool runs along a wall, for a clockwise spindle (M3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// The cutter's edge meets the material at full chip thickness: the
    /// material on the right of the travel. The usual choice on rigid
    /// machines and for finishing.
    #[default]
    Climb,
    /// The material on the left of the travel.
    Conventional,
}

/// What every milling operation needs of its tool and speeds.
pub(crate) fn check_mill(tool: &Tool, cutting: &Cutting, depths: &Depths) -> Result<(), CamError> {
    check_cutter(tool, cutting, depths, false)
}

/// [`check_mill`], with a V-bit (an engraving cutter or a chamfer mill)
/// also taken when `v_bit`: its tip traces a line, as Contour on the line
/// does (mitcad#2589).
pub(crate) fn check_cutter(
    tool: &Tool,
    cutting: &Cutting,
    depths: &Depths,
    v_bit: bool,
) -> Result<(), CamError> {
    tool.validate().map_err(CamError::new)?;
    cutting.validate().map_err(CamError::new)?;
    let traces = v_bit && matches!(tool.shape, ToolShape::VBit { .. });
    if !tool.shape.flat_bottom() && !traces {
        return Err(CamError::new(
            "The operation needs a flat or bull nose end mill; this tool's end is not flat.",
        ));
    }
    if depths.step_down > tool.flute_length + 1e-9 {
        return Err(CamError::new(
            "The step down is deeper than the tool's flutes are long.",
        ));
    }
    if depths.top - depths.bottom > tool.length + 1e-9 {
        return Err(CamError::new(
            "The cut is deeper than the tool sticks out of its holder.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod even_passes_7317_tests;
#[cfg(test)]
mod feed_height_tests;
#[cfg(test)]
mod tests {
    use super::*;

    /// The pass depths of `d`'s levels, top to bottom.
    fn pass_depths(d: &Depths, levels: &[f64]) -> Vec<f64> {
        let mut above = d.top;
        levels
            .iter()
            .map(|&z| {
                let depth = above - z;
                above = z;
                depth
            })
            .collect()
    }

    #[test]
    fn a_depth_a_hair_over_the_step_is_one_pass() {
        // mitcad#3011: a stock top from a bounding box, 0.0000001 mm above
        // the part, made a 20 mm cut at a 20 mm step two passes.
        for top in [0.0, 1e-7] {
            let d = Depths {
                top,
                bottom: -20.0,
                step_down: 20.0,
            };
            assert_eq!(d.levels().unwrap(), vec![-20.0], "top {top}");
        }
        // A real extra 0.01 mm still takes another pass, two equal ones.
        let d = Depths {
            top: 0.01,
            bottom: -20.0,
            step_down: 20.0,
        };
        let levels = d.levels().unwrap();
        assert_eq!(levels.len(), 2);
        assert!((levels[0] + 9.995).abs() < 1e-12, "{levels:?}");
        assert_eq!(levels[1], -20.0);
    }

    #[test]
    fn a_depth_a_hair_over_several_steps_is_that_many_passes() {
        let d = Depths {
            top: 1e-7,
            bottom: -60.0,
            step_down: 20.0,
        };
        let levels = d.levels().unwrap();
        assert_eq!(levels.len(), 3, "{levels:?}");
        assert_eq!(*levels.last().unwrap(), -60.0);
        let depths = pass_depths(&d, &levels);
        for p in &depths {
            assert!((p - depths[0]).abs() < 1e-9, "{depths:?}");
        }
        // 1.5 mm over three steps: a fourth pass, the four equal.
        let d = Depths {
            top: 1.5,
            bottom: -60.0,
            step_down: 20.0,
        };
        let levels = d.levels().unwrap();
        assert_eq!(levels.len(), 4, "{levels:?}");
        assert_eq!(*levels.last().unwrap(), -60.0);
        for p in pass_depths(&d, &levels) {
            assert!((p - 15.375).abs() < 1e-9, "{levels:?}");
        }
        let d = Depths {
            top: 0.01,
            bottom: -60.0,
            step_down: 20.0,
        };
        assert_eq!(d.levels().unwrap().len(), 4);
    }

    #[test]
    fn a_very_short_step_keeps_its_passes() {
        // A step far below the position tolerance: the slack shrinks with
        // it, so no pass is deeper than the step by more than a hair of it.
        let d = Depths {
            top: 0.0,
            bottom: -3e-6,
            step_down: 1e-6,
        };
        let levels = d.levels().unwrap();
        assert_eq!(levels.len(), 3, "{levels:?}");
        assert_eq!(*levels.last().unwrap(), -3e-6);
        let d = Depths {
            top: 0.0,
            bottom: -1.5e-6,
            step_down: 1e-6,
        };
        assert_eq!(d.levels().unwrap().len(), 2);
        // A short step at a whole number of steps, and a hair over it.
        for top in [0.0, 1e-7] {
            let d = Depths {
                top,
                bottom: -0.3,
                step_down: 0.01,
            };
            let levels = d.levels().unwrap();
            assert_eq!(levels.len(), 30, "top {top}");
            assert_eq!(*levels.last().unwrap(), -0.3);
            for p in pass_depths(&d, &levels) {
                assert!(p <= d.step_down * (1.0 + 1e-3), "{p}");
            }
        }
    }

    #[test]
    fn depths_off_a_step_boundary_keep_their_pass_count() {
        // The count before mitcad#3011, for depths not within the position
        // tolerance of a whole number of steps: unchanged.
        let old = |total: f64, step: f64| ((total / step) - 1e-9).ceil().max(1.0) as usize;
        for step in [0.05, 0.3, 1.0, 2.5, 3.0, 7.0, 20.0] {
            for k in 1..400 {
                let total = k as f64 * 0.037;
                let off = (total / step - (total / step).round()).abs() * step;
                if off < 1e-5 {
                    continue;
                }
                let d = Depths {
                    top: 0.0,
                    bottom: -total,
                    step_down: step,
                };
                let levels = d.levels().unwrap();
                assert_eq!(levels.len(), old(total, step), "{total} at {step}");
                assert_eq!(*levels.last().unwrap(), -total);
                for p in pass_depths(&d, &levels) {
                    assert!(p <= step + 1e-9, "{total} at {step}: {p}");
                }
            }
        }
    }

    #[test]
    fn levels_split_the_depth_evenly() {
        let d = Depths {
            top: 0.0,
            bottom: -10.0,
            step_down: 3.0,
        };
        assert_eq!(d.levels().unwrap(), vec![-2.5, -5.0, -7.5, -10.0]);
        let d = Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 3.0,
        };
        assert_eq!(d.levels().unwrap(), vec![-3.0, -6.0]);
        let d = Depths {
            top: 1.0,
            bottom: 0.5,
            step_down: 3.0,
        };
        assert_eq!(d.levels().unwrap(), vec![0.5]);
        assert!(
            Depths {
                top: 0.0,
                bottom: 1.0,
                step_down: 1.0
            }
            .levels()
            .is_err()
        );
        assert!(
            Depths {
                top: 0.0,
                bottom: -1.0,
                step_down: 0.0
            }
            .levels()
            .is_err()
        );
    }

    #[test]
    fn heights_are_ordered() {
        assert!(
            Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            }
            .validate(0.0)
            .is_ok()
        );
        assert!(
            Heights {
                clearance: 1.0,
                retract: 2.0,
                feed: None,
            }
            .validate(0.0)
            .is_err()
        );
        assert!(
            Heights {
                clearance: 10.0,
                retract: -1.0,
                feed: None,
            }
            .validate(0.0)
            .is_err()
        );
    }
}
