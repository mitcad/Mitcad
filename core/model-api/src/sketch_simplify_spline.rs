// SPDX-License-Identifier: MIT
//! `sketch.simplify_spline` (mitcad#5550, GitHub mitcad/Mitcad#1373,
//! `core/sketch/src/simplify_spline.rs`, see `reference/sketch-geometry.md`,
//! "Simplify Spline"): one spline loses the points its shape does not need
//! within a tolerance, as one undo step `Simplify Spline in <sketch>`.
//! The removal is worked out on a copy first: when no point goes, the
//! design stays as it is, with no undo step, and the answer says why.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::ApiError;
use super::sketch::{curve_json, curve_type, report_json};
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::simplify_spline::{Simplified, SimplifyOptions};
use mitcad_model::sketch::{ConstraintUid, Ref};

const LABEL: &str = "Simplify Spline in {sketch}";

/// The command's options, the tolerance checked before anything changes.
pub(super) fn options(
    tolerance: Option<f64>,
    keep_constrained: bool,
    keep_end_directions: bool,
) -> Result<SimplifyOptions, ApiError> {
    let options = SimplifyOptions {
        tolerance: tolerance.unwrap_or(SimplifyOptions::default().tolerance),
        keep_constrained,
        keep_end_directions,
    };
    options.check().map_err(ApiError)?;
    Ok(options)
}

/// Runs Simplify Spline: the editing commands' result (when points went)
/// with `simplify`: `curve`, `status` (`simplified` or `unchanged`), `reason` and
/// `unchanged` (why nothing changed: `fewest_points`, `all_kept` or
/// `none_within_tolerance`; null when points went), `points_before`,
/// `points_after`, `removed_points`, `removed_conditions` (the constraints
/// and dimensions that went with them) with `removed_condition_kinds`
/// (each one's `id`, `dimension` and `type`), `deviation` and `tolerance`
/// (mm), and `original` (the spline as it was, `type` and `geometry` as the
/// `sketch` query gives a curve's).
pub(super) fn simplify_spline<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curve: EntityUid,
    options: SimplifyOptions,
) -> Result<Value, ApiError> {
    // Worked out on a copy: nothing changes yet.
    let planned =
        doc.check_sketch_edit(sketch, LABEL, |edit| edit.simplify_spline(curve, &options))?;
    if !planned.changed() {
        return Ok(json!({
            "made": [],
            "simplify": simplify_json(curve, &planned, &options),
        }));
    }
    // The kinds of the constraints and dimensions there are before.
    let kinds = condition_kinds(sketch_of(doc, sketch));
    let (made, report) =
        doc.edit_sketch(sketch, LABEL, |edit| edit.simplify_spline(curve, &options))?;
    let mut value = report_json(&report, sketch_of(doc, sketch));
    value["simplify"] = simplify_json(curve, &made, &options);
    value["simplify"]["removed_condition_kinds"] = json!(
        made.removed_conditions
            .iter()
            .filter_map(|k| kinds.get(k))
            .collect::<Vec<_>>()
    );
    Ok(value)
}

/// The sketch's definition.
fn sketch_of<K: Kernel>(doc: &Document<K>, sketch: FeatureUid) -> Option<&SketchDef> {
    match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    }
}

/// Each constraint's and dimension's id, whether it is a dimension and its
/// type, as the `sketch` query names them: what the panel lists before OK.
fn condition_kinds(def: Option<&SketchDef>) -> BTreeMap<ConstraintUid, Value> {
    let Some(def) = def else {
        return BTreeMap::new();
    };
    let type_of = |v: serde_json::Result<Value>| {
        v.ok()
            .and_then(|v| v["type"].as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    def.constraints
        .iter()
        .map(|c| {
            let kind = type_of(serde_json::to_value(&c.kind));
            (
                c.id,
                json!({"id": c.id.to_string(), "dimension": false, "type": kind}),
            )
        })
        .chain(def.dimensions.iter().map(|d| {
            let kind = type_of(serde_json::to_value(&d.kind));
            (
                d.id,
                json!({"id": d.id.to_string(), "dimension": true, "type": kind}),
            )
        }))
        .collect()
}

/// The `simplify` object of the answer.
fn simplify_json(curve: EntityUid, made: &Simplified, options: &SimplifyOptions) -> Value {
    json!({
        "curve": Ref::Curve(curve).to_string(),
        "status": if made.changed() { "simplified" } else { "unchanged" },
        "unchanged": made.unchanged.map(|u| u.name()),
        "reason": made.unchanged.map(|u| u.reason()),
        "points_before": made.before,
        "points_after": made.after,
        "removed_points": made
            .removed
            .iter()
            .map(|p| Ref::Point(*p).to_string())
            .collect::<Vec<_>>(),
        "removed_conditions": made
            .removed_conditions
            .iter()
            .map(|k| k.to_string())
            .collect::<Vec<_>>(),
        "removed_condition_kinds": [],
        "deviation": made.deviation,
        "tolerance": options.tolerance,
        "original": {
            "type": curve_type(&made.original),
            "geometry": curve_json(&made.original),
        },
    })
}
