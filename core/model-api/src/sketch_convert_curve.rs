// SPDX-License-Identifier: MIT
//! `sketch.convert_to_curve` (mitcad#3633, `core/sketch/src/to_curve.rs`,
//! see `reference/sketch-geometry.md`, "Convert to Curve"): a path of joined sketch pieces
//! replaced by one smooth spline, as one undo step `Convert to Curve in
//! <sketch>`. Before the sketch changes, the path is found and checked on
//! a copy, and the later features of the timeline are read for anything
//! the conversion would break: a profile the path bounds that a feature
//! takes, or one of the path's curves or removed points that a feature
//! names (a sweep's path, a projection in a later sketch). Such a use is
//! refused in words, the feature named; nothing changes.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::sketch::report_json;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model::sketch::curve_fits::FitSettings;
use mitcad_model::sketch::point_fit::MAX_CONTROL;
use mitcad_model::sketch::to_curve::{
    ConvertOptions, CurveChain, EndCondition, MIN_CONTROL_POINTS,
};
use mitcad_model::sketch::{ConstraintUid, Ref};
use mitcad_model::topo::{CurveId, RegionKey};

const LABEL: &str = "Convert to Curve in {sketch}";

/// One of `endpoint_conditions` (mitcad#4133): an end point of the path
/// and `position` or `tangent`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EndpointConditionInput {
    #[serde(with = "mitcad_model::sketch::internal::point_serde")]
    point: EntityUid,
    condition: String,
}

/// The command's options, checked before anything changes: Maximum
/// Control Points a whole number from 4 to 60, an end condition
/// `position` or `tangent`; the rest is checked with the path.
pub(super) fn options(
    tolerance: Option<f64>,
    keep_originals: bool,
    max_control_points: Option<f64>,
    keep_corners: bool,
    corner_angle: Option<f64>,
    endpoint_conditions: &[EndpointConditionInput],
    linked: bool,
) -> Result<ConvertOptions, ApiError> {
    let max_control_points = match max_control_points {
        None => None,
        Some(n)
            if n.fract() == 0.0
                && (MIN_CONTROL_POINTS as f64..=MAX_CONTROL as f64).contains(&n) =>
        {
            Some(n as usize)
        }
        Some(n) => {
            return Err(ApiError(notice::said(
                "Maximum Control Points must be a whole number from 4 to 60",
                format!("max_control_points {n}"),
            )));
        }
    };
    let mut conditions = Vec::with_capacity(endpoint_conditions.len());
    for c in endpoint_conditions {
        let condition = EndCondition::parse(&c.condition).ok_or_else(|| {
            ApiError(notice::said(
                "an end condition is either Position or Tangent",
                format!(
                    "endpoint_conditions: {} for {}: position or tangent",
                    c.condition,
                    Ref::Point(c.point)
                ),
            ))
        })?;
        conditions.push((c.point, condition));
    }
    let options = ConvertOptions {
        tolerance,
        keep_originals,
        max_control_points,
        keep_corners,
        corner_angle,
        endpoint_conditions: conditions,
        linked,
    };
    options.check().map_err(ApiError)?;
    Ok(options)
}

/// Runs Convert to Curve: the editing commands' result with `made` (the
/// splines), `replaced` (the pieces converted, in path order),
/// `removed_points`, `dropped` (the constraints and dimensions among the
/// pieces that went), `moved` (Tangent relations moved to a spline),
/// `closed`, `kept_originals`, `tolerance`, `deviation` and
/// `control_points` (the largest of the splines'), `end_conditions` and
/// `stretches` (mitcad#4133: each stretch's pieces, spline, deviation and
/// control points, or `unchanged` for a piece left as it was).
pub(super) fn convert_to_curve<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curves: &[EntityUid],
    options: ConvertOptions,
) -> Result<Value, ApiError> {
    // The path, found and checked on a copy: nothing changes yet.
    let chain = doc.check_sketch_edit(sketch, LABEL, |edit| {
        edit.curve_chain_with(curves, &options)
    })?;
    refuse_later_uses(doc, sketch, &chain)?;
    let (made, report) = doc.edit_sketch(sketch, LABEL, |edit| {
        edit.convert_to_curve_with(curves, &options)
    })?;
    let def = match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    };
    let mut value = report_json(&report, def);
    let curve_names = |ids: &[EntityUid]| -> Vec<String> {
        ids.iter().map(|c| Ref::Curve(*c).to_string()).collect()
    };
    value["made"] = json!(curve_names(&made.splines));
    value["replaced"] = json!(curve_names(&made.replaced));
    value["moved"] = json!(made.moved.iter().map(|k| k.to_string()).collect::<Vec<_>>());
    value["kept_originals"] = json!(made.kept_originals);
    value["end_conditions"] = if made.closed {
        json!([])
    } else {
        json!([
            chain.end_conditions[0].name(),
            chain.end_conditions[1].name()
        ])
    };
    value["stretches"] = json!(
        made.stretches
            .iter()
            .map(|s| match s.spline {
                Some(spline) => json!({
                    "pieces": curve_names(&s.pieces),
                    "spline": Ref::Curve(spline).to_string(),
                    "deviation": s.deviation,
                    "control_points": s.control_points,
                }),
                None => json!({"pieces": curve_names(&s.pieces), "unchanged": true}),
            })
            .collect::<Vec<_>>()
    );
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
    // The record of a linked conversion (mitcad#4153).
    value["fit"] = json!(made.fit.map(|k| k.to_string()));
    Ok(value)
}

/// What Edit Convert to Curve changes (mitcad#4153): each setting left out
/// stays as stored. `tolerance` and `max_control_points` a number or
/// `"auto"`, `corner_angle` a number or null (the default), `start` and
/// `end` `position` or `tangent`.
#[derive(Debug, Clone, Default)]
pub(super) struct SettingsChange {
    pub tolerance: Option<Value>,
    pub max_control_points: Option<Value>,
    pub keep_corners: Option<bool>,
    pub corner_angle: Option<Value>,
    pub start: Option<String>,
    pub end: Option<String>,
}

/// A number, or `"auto"` (None).
fn number_or_auto(value: &Value, what: &str) -> Result<Option<f64>, ApiError> {
    match value {
        Value::String(s) if s == "auto" => Ok(None),
        Value::Number(n) => Ok(n.as_f64()),
        other => Err(ApiError(notice::said(
            format!("{what} is a number or Auto"),
            format!("{what}: {other}, a number or \"auto\""),
        ))),
    }
}

impl SettingsChange {
    /// The stored settings with these changes, checked as Convert to
    /// Curve checks its options.
    fn applied(&self, stored: &FitSettings) -> Result<FitSettings, ApiError> {
        let mut settings = stored.clone();
        if let Some(t) = &self.tolerance {
            settings.tolerance = number_or_auto(t, "the tolerance")?;
        }
        if let Some(n) = &self.max_control_points {
            settings.max_control_points = match number_or_auto(n, "Maximum Control Points")? {
                None => None,
                Some(n)
                    if n.fract() == 0.0
                        && (MIN_CONTROL_POINTS as f64..=MAX_CONTROL as f64).contains(&n) =>
                {
                    Some(n as usize)
                }
                Some(n) => {
                    return Err(ApiError(notice::said(
                        "Maximum Control Points must be a whole number from 4 to 60",
                        format!("max_control_points {n}"),
                    )));
                }
            };
        }
        if let Some(on) = self.keep_corners {
            settings.keep_corners = on;
        }
        if let Some(a) = &self.corner_angle {
            settings.corner_angle = match a {
                Value::Null => None,
                other => number_or_auto(other, "the corner angle")?,
            };
        }
        for (given, slot) in [
            (&self.start, &mut settings.start),
            (&self.end, &mut settings.end),
        ] {
            if let Some(name) = given {
                *slot = EndCondition::parse(name).ok_or_else(|| {
                    ApiError(notice::said(
                        "an end condition is either Position or Tangent",
                        format!("{name}: position or tangent"),
                    ))
                })?;
            }
        }
        Ok(settings)
    }
}

/// Runs Edit Convert to Curve (mitcad#4153): the editing commands' result
/// with `fit`, `made` (the splines, the same ids), `tolerance` (Auto's
/// value too), `deviation` and `control_points` (the largest of the
/// splines') and `splines` (each one's `spline`, `deviation` and
/// `control_points`), and `settings` as now stored.
pub(super) fn edit_convert_to_curve<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    fit: ConstraintUid,
    change: &SettingsChange,
) -> Result<Value, ApiError> {
    let stored = match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => def
            .curve_fits
            .iter()
            .find(|f| f.id == fit)
            .map(|f| f.settings.clone()),
        _ => None,
    }
    .ok_or_else(|| {
        ApiError(notice::said(
            "the spline no longer follows its original pieces",
            format!("curve fit {fit} of {sketch} does not exist"),
        ))
    })?;
    let settings = change.applied(&stored)?;
    let (edited, report) =
        doc.edit_sketch(sketch, "Edit Convert to Curve in {sketch}", |edit| {
            edit.edit_convert_to_curve(fit, settings.clone())
        })?;
    let def = match doc.feature(sketch).map(|f| &f.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    };
    let mut value = report_json(&report, def);
    value["fit"] = json!(fit.to_string());
    value["made"] = json!(
        edited
            .splines
            .iter()
            .map(|(s, _, _)| Ref::Curve(*s).to_string())
            .collect::<Vec<_>>()
    );
    value["splines"] = json!(
        edited
            .splines
            .iter()
            .map(|(s, deviation, control_points)| json!({
                "spline": Ref::Curve(*s).to_string(),
                "deviation": deviation,
                "control_points": control_points,
            }))
            .collect::<Vec<_>>()
    );
    value["tolerance"] = json!(edited.tolerance);
    value["deviation"] = json!(edited.deviation());
    value["control_points"] = json!(edited.control_points());
    value["settings"] = json!(settings);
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
    // The pieces that become splines: those left as they are between
    // sharp corners stay what they are (mitcad#4133); with Keep Originals
    // the converted ones turn construction, which changes the profile too.
    let curves: BTreeSet<EntityUid> = chain.converted_pieces().into_iter().collect();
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
