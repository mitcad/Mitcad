// SPDX-License-Identifier: MIT
//! The `sketch_curve_ends` query (mitcad#3116, see `reference/sketch-geometry.md`, "Blend
//! Curve between sketch curve ends"): where a sketch curve starts and ends
//! in space, as a Blend Curve takes its ends, so that the panel picks the
//! end nearest a click and marks it.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::{CurveRunRef, EndCurve, RunAt};
use mitcad_model::kernel::Kernel;

/// `{"query": "sketch_curve_ends", "curve": {"sketch": "F1", "curve": "c3"}}`,
/// or an edge of a body as `curve`, `{"body", "edge"}` (mitcad#3118), or a
/// free edge of a surface body, `{"body", "free_edges"}` (mitcad#4096), or
/// a curve feature's whole curve, `{"feature"}` (mitcad#4332).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SketchCurveEndsQuery {
    curve: EndCurve,
    /// A place on a curve feature's curve (mitcad#8128): of a curve in
    /// several runs apart the ends of the run nearest it.
    at: Option<[f64; 3]>,
    /// A run kept for an end of a curve feature's curve: where it is now.
    run: Option<CurveRunRef>,
}

/// `{"start": [x, y, z], "end": [x, y, z]}` in the sketch's component's
/// coordinates at the timeline marker; refused for a closed curve, a
/// reference that is not one sketch curve or a curve the sketch no longer
/// has. With `at` on a curve feature's curve in several runs apart
/// (mitcad#8128) the ends of the run there, with its `run` as a definition
/// keeps it, or `{"no_ends": true}` for a run that is closed or branches;
/// with `run` the ends of that run, `null` for one that is lost.
pub(super) fn sketch_curve_ends_json<K: Kernel>(
    doc: &Document<K>,
    query: &SketchCurveEndsQuery,
) -> Result<Value, ApiError> {
    if let EndCurve::Feature(feature) = &query.curve {
        if let Some(run) = &query.run {
            let [start, end] = doc.curve_run_ends(*feature, run).map_err(ApiError)?;
            return Ok(json!({"start": start, "end": end, "run": run}));
        }
        if let Some(at) = query.at {
            match doc.curve_run_at(*feature, at).map_err(ApiError)? {
                RunAt::Whole => {}
                RunAt::NoEnds => return Ok(json!({"no_ends": true})),
                RunAt::Run(run) => {
                    let [start, end] = run.ends[run.picked];
                    return Ok(json!({"start": start, "end": end, "run": run}));
                }
            }
        }
    }
    let [start, end] = doc.sketch_curve_ends(&query.curve).map_err(ApiError)?;
    Ok(json!({"start": start, "end": end}))
}
