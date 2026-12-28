// SPDX-License-Identifier: MIT
//! The tools the open Extrude command's preview made last (mitcad#6402,
//! `recompute::Cache::previewed_tools`). The preview of one distance
//! evaluates the extrusion several times: as a new body, for the operation
//! its tool suggests (`Document::preview_add_auto`), as the command has it,
//! and once more with the operation taken. The definitions differ, so the
//! cache knows none of them from another, but their tool is the same: the
//! same profiles over the same distance. Each took the kernel as long as the
//! first (a dense drawing's whole sketch about 9 s each).
//!
//! A tool is kept by all the kernel makes it from ([`ExtrudeFeatureSpec`]),
//! compared whole, where that is profiles and numbers: distances with or
//! without a taper. One that reads a body (up to an object, to the next
//! face), a thin wall's and Taper Edges' are made each time. Nothing is
//! recorded as read less, and the time a tool took counts in every
//! evaluation that takes it.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::features::EvalContext;
use crate::ids::FeatureUid;
use crate::kernel::{ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, Kernel, KernelError, SideEnd};
use crate::profile::{ProfileRegion, SketchFrame};

/// How many are kept: the tool, and the one of a cut tried flipped.
const KEPT: usize = 2;

/// The tools made last for the open command's preview, newest last.
pub(crate) struct PreviewedTools<S>(Mutex<VecDeque<Made<S>>>);

struct Made<S> {
    of: Key,
    tool: S,
    took: Duration,
}

/// A side by its distance and taper.
type Side = (f64, f64);

/// What a tool of distances is made from besides its profiles.
#[derive(PartialEq)]
struct Shape {
    feature: FeatureUid,
    frame: SketchFrame,
    direction: [f64; 3],
    start: f64,
    side1: Side,
    side2: Option<Side>,
}

struct Key {
    shape: Shape,
    regions: Vec<ProfileRegion>,
}

fn side<S>(side: &ExtrudeSide<S>) -> Option<Side> {
    match side {
        ExtrudeSide {
            end: SideEnd::Distance(distance),
            taper,
            thin: None,
            walls: None,
        } => Some((*distance, *taper)),
        _ => None,
    }
}

impl Shape {
    /// None where the tool is not made from profiles and numbers alone.
    fn of<S>(spec: &ExtrudeFeatureSpec<'_, S>) -> Option<Self> {
        let ExtrudeStart::Offset(start) = spec.start else {
            return None;
        };
        Some(Self {
            feature: spec.feature,
            frame: spec.frame,
            direction: spec.direction,
            start,
            side1: side(&spec.side1)?,
            side2: match &spec.side2 {
                Some(second) => Some(side(second)?),
                None => None,
            },
        })
    }
}

impl<S> Default for PreviewedTools<S> {
    fn default() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }
}

impl<S> PreviewedTools<S> {
    fn made(&self) -> MutexGuard<'_, VecDeque<Made<S>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets go of all of them.
    pub(crate) fn clear(&self) {
        self.made().clear();
    }
}

/// The tool of `spec` ([`Kernel::extrude_feature`]): where the open command
/// previews the feature, the one its preview made before from the same.
pub(super) fn extrude<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    spec: &ExtrudeFeatureSpec<'_, K::Shape>,
) -> Result<K::Shape, KernelError> {
    let shape = if ctx.env.lists_targets {
        Shape::of(spec)
    } else {
        None
    };
    let Some(shape) = shape else {
        return ctx.kernel.extrude_feature(spec);
    };
    let tools = ctx.env.previewed_tools;
    let known = tools
        .made()
        .iter()
        .find(|made| made.of.shape == shape && made.of.regions == spec.regions)
        .map(|made| (made.tool.clone(), made.took));
    if let Some((tool, took)) = known {
        ctx.kept_time += took;
        return Ok(tool);
    }
    let start = Instant::now();
    let tool = ctx.kernel.extrude_feature(spec)?;
    let made = Made {
        of: Key {
            shape,
            regions: spec.regions.to_vec(),
        },
        tool: tool.clone(),
        took: start.elapsed(),
    };
    let mut kept = tools.made();
    kept.push_back(made);
    while kept.len() > KEPT {
        kept.pop_front();
    }
    drop(kept);
    Ok(tool)
}
