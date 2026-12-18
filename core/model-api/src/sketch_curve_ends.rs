// SPDX-License-Identifier: MIT
//! The `sketch_curve_ends` query (mitcad#3116, see `reference/sketch-geometry.md`, "Blend
//! Curve between sketch curve ends"): where a sketch curve starts and ends
//! in space, as a Blend Curve takes its ends, so that the panel picks the
//! end nearest a click and marks it.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::EndCurve;
use mitcad_model::kernel::Kernel;

/// `{"query": "sketch_curve_ends", "curve": {"sketch": "F1", "curve": "c3"}}`,
/// or an edge of a body as `curve`, `{"body", "edge"}` (mitcad#3118), or a
/// free edge of a surface body, `{"body", "free_edges"}` (mitcad#4096), or
/// a curve feature's whole curve, `{"feature"}` (mitcad#4332).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SketchCurveEndsQuery {
    curve: EndCurve,
}

/// `{"start": [x, y, z], "end": [x, y, z]}` in the sketch's component's
/// coordinates at the timeline marker; refused for a closed curve, a
/// reference that is not one sketch curve or a curve the sketch no longer
/// has.
pub(super) fn sketch_curve_ends_json<K: Kernel>(
    doc: &Document<K>,
    query: &SketchCurveEndsQuery,
) -> Result<Value, ApiError> {
    let [start, end] = doc.sketch_curve_ends(&query.curve).map_err(ApiError)?;
    Ok(json!({"start": start, "end": end}))
}
