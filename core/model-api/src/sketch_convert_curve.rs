// SPDX-License-Identifier: MIT
//! `sketch.convert_to_curve` (mitcad#3633, `core/sketch/src/to_curve.rs`,
//! see `commands.md`, "Convert to Curve"): a path of joined sketch pieces
//! replaced by one smooth spline, as one undo step `Convert to Curve in
//! <sketch>`. Before the sketch changes, the path is found and checked on
//! a copy, and the later features of the timeline are read for anything
//! the conversion would break: a profile the path bounds that a feature
//! takes, or one of the path's curves or removed points that a feature
//! names (a sweep's path, a projection in a later sketch). Such a use is
//! refused in words, the feature named; nothing changes.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::ApiError;
use super::sketch::report_json;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::to_curve::CurveChain;
use mitcad_model::topo::{CurveId, RegionKey};

const LABEL: &str = "Convert to Curve in {sketch}";

/// Runs Convert to Curve: the editing commands' result with `made` (the
/// spline), `replaced` (the pieces in path order), `removed_points`,
/// `dropped` (the constraints and dimensions among the pieces that went),
/// `closed`, `tolerance`, `deviation` and `control_points`.
pub(super) fn convert_to_curve<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: &[EntityUid],
    tolerance: Option<f64>,
) -> Result<Value, ApiError> {
    // The path, found and checked on a copy: nothing changes yet.
    let chain = doc.check_sketch_edit(sketch, LABEL, |edit| edit.curve_chain(curves))?;
    refuse_later_uses(doc, sketch, &chain)?;
    let (made, report) = doc.edit_sketch(sketch, LABEL, |edit| {
        edit.convert_to_curve(curves, tolerance)
    })?;
    let def = match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    };
    let mut value = report_json(&report, def);
    let curve_names = |ids: &[EntityUid]| -> Vec<String> {
        ids.iter().map(|c| Ref::Curve(*c).to_string()).collect()
    };
    value["made"] = json!([Ref::Curve(made.spline).to_string()]);
    value["replaced"] = json!(curve_names(&made.replaced));
    value["removed_points"] = json!(
        made.removed_points
            .iter()
            .map(|p| Ref::Point(*p).to_string())
            .collect::<Vec<_>>()
    );
    value["dropped"] = json!(
        made.dropped
            .iter()
            .map(|k| k.to_string())
            .collect::<Vec<_>>()
    );
    value["closed"] = json!(made.closed);
    value["tolerance"] = json!(made.tolerance);
    value["deviation"] = json!(made.deviation);
    value["control_points"] = json!(made.control_points);
    Ok(value)
}

/// Whether a region key runs along any of `curves`.
fn bounded_by(key: &RegionKey, curves: &BTreeSet<EntityUid>) -> bool {
    key.segments()
        .any(|s| matches!(&s.curve, CurveId::Curve(c) if curves.contains(c)))
}

/// Refuses the conversion when a later feature uses what it replaces.
fn refuse_later_uses<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
    chain: &CurveChain,
) -> Result<(), ApiError> {
    let curves: BTreeSet<EntityUid> = chain.pieces.iter().map(|(c, _)| *c).collect();
    let mut names: BTreeSet<String> = curves.iter().map(|c| Ref::Curve(*c).to_string()).collect();
    names.extend(
        chain
            .removed_points
            .iter()
            .map(|p| Ref::Point(*p).to_string()),
    );
    let sketch_name = sketch.to_string();
    let output = doc.sketch_output(sketch);
    // The keys of the sketch's regions the path bounds, as later features
    // may write them.
    let bounded: Vec<String> = output
        .map(|o| {
            o.regions
                .iter()
                .filter(|r| bounded_by(&r.key, &curves))
                .map(|r| r.key.to_string())
                .collect()
        })
        .unwrap_or_default();
    let params = doc.parameters();
    for entry in doc.features().skip_while(|e| e.uid != sketch).skip(1) {
        let refuse = |what: &str| -> ApiError {
            ApiError(notice::said(
                format!(
                    "{} uses {what}: converting the path would break it",
                    entry.name
                ),
                format!(
                    "{} ({}) uses {what} of {sketch}, which Convert to Curve replaces",
                    entry.name, entry.uid
                ),
            ))
        };
        // A profile it takes: stored by a key along the path, or found now
        // in a region the path bounds.
        for profile in entry.def.info().profiles() {
            if profile.sketch != sketch {
                continue;
            }
            let found = output
                .and_then(|o| o.found(&profile.region))
                .is_some_and(|f| {
                    f.regions
                        .iter()
                        .any(|r| bounded_by(&r.profile.key, &curves))
                });
            if bounded_by(&profile.region, &curves) || found {
                return Err(refuse("a profile the path bounds"));
            }
        }
        let Ok(def) = entry
            .def
            .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
        else {
            continue;
        };
        let Ok(value) = serde_json::to_value(&def) else {
            continue;
        };
        if let Some(what) = names_path(&value, &sketch_name, &names, &bounded) {
            return Err(refuse(what));
        }
    }
    Ok(())
}

/// What of the path a feature's definition names: one of its curves or
/// points (in an object whose `sketch` is the sketch), or a region key the
/// path bounds anywhere.
fn names_path(
    value: &Value,
    sketch: &str,
    names: &BTreeSet<String>,
    bounded: &[String],
) -> Option<&'static str> {
    match value {
        Value::Object(fields) => {
            if fields.get("sketch").and_then(Value::as_str) == Some(sketch) {
                for key in ["curve", "curves", "point", "points", "entities"] {
                    let named = match fields.get(key) {
                        Some(Value::String(s)) => names.contains(s),
                        Some(Value::Array(items)) => items
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|s| names.contains(s)),
                        _ => false,
                    };
                    if named {
                        return Some("a curve or a point of the path");
                    }
                }
            }
            fields
                .values()
                .find_map(|v| names_path(v, sketch, names, bounded))
        }
        Value::Array(items) => items
            .iter()
            .find_map(|v| names_path(v, sketch, names, bounded)),
        Value::String(s) if bounded.iter().any(|k| s.contains(k.as_str())) => {
            Some("a profile the path bounds")
        }
        _ => None,
    }
}
