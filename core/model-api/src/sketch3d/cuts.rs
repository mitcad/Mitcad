// SPDX-License-Identifier: MIT
//! `sketch3d.trim`, `sketch3d.extend`, `sketch3d.break` and
//! `sketch3d.offset` (mitcad#6979): each one undo step, or with `preview`
//! only what it would do, as points along the piece or the new curves in the
//! sketch's coordinates.

use mitcad_model::Document;
use mitcad_model::features::ValueInput;
use mitcad_model::features::spatial_sketch::SpatialAxis;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::spatial::SpatialPlaneRef;
use mitcad_model::sketch::spatial_edit::{
    CutMade, SpatialBreakAt, SpatialExtendTo, SpatialOffsetRequest, TrimPick,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ApiError, curve_id, curve_name, names_of_points, point_id, point_name, refusal, report_json,
    source_input,
};

/// One piece `sketch3d.trim` removes: the curve and a place on or near the
/// piece.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrimPiece {
    curve: String,
    at: [f64; 3],
}

/// Which cuts `sketch3d.break` splits at.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BreakMode {
    /// The crossings and points on either side of `at`.
    #[default]
    Crossings,
    /// The curve's point at `at`.
    Point,
}

/// The outer corners of `sketch3d.offset`.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OffsetCorners {
    #[default]
    Sharp,
    Round,
}

/// What `sketch3d.extend` runs to besides the next curve.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ExtendTarget {
    /// A plane of the sketch's frame: the one square to this axis.
    Frame(SpatialAxis),
    /// A construction plane.
    Construction(FeatureUid),
    /// Another sketch's plane.
    Sketch(FeatureUid),
    /// A face, as `sketch3d.attach` takes a source.
    Face(Value),
}

fn cut_json(made: &CutMade) -> Value {
    json!({
        "pieces": made.pieces.iter().map(|c| curve_name(*c)).collect::<Vec<_>>(),
        "ends": names_of_points(&made.ends),
    })
}

pub(super) fn trim<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curve: Option<String>,
    at: Option<[f64; 3]>,
    pieces: Vec<TrimPiece>,
    preview: bool,
) -> Result<Value, ApiError> {
    let mut wanted = pieces;
    match (curve, at) {
        (Some(curve), Some(at)) => wanted.insert(0, TrimPiece { curve, at }),
        (None, None) => {}
        _ => {
            return Err(ApiError(
                "a trim of one piece names \"curve\" and \"at\", a place on the piece".to_owned(),
            ));
        }
    }
    if wanted.is_empty() {
        return Err(ApiError(
            "a trim needs \"curve\" and \"at\", or \"pieces\"".to_owned(),
        ));
    }
    let picks = wanted
        .iter()
        .map(|p| {
            Ok(TrimPick {
                curve: curve_id(&p.curve)?,
                at: p.at,
            })
        })
        .collect::<Result<Vec<_>, String>>()
        .map_err(ApiError)?;
    if preview {
        let paths = doc.preview_spatial_trim(sketch, &picks).map_err(refusal)?;
        return Ok(json!({"paths": paths}));
    }
    let (made, report) = doc.trim_spatial_curves(sketch, &picks).map_err(refusal)?;
    let mut value = report_json(&report);
    value["trimmed"] = json!(made.iter().map(cut_json).collect::<Vec<_>>());
    Ok(value)
}

pub(super) fn extend<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curve: &str,
    at: [f64; 3],
    to: Option<ExtendTarget>,
    preview: bool,
) -> Result<Value, ApiError> {
    let curve = curve_id(curve).map_err(ApiError)?;
    let to = match to {
        None => None,
        Some(ExtendTarget::Frame(axis)) => {
            Some(SpatialExtendTo::Plane(SpatialPlaneRef::Frame(axis)))
        }
        Some(ExtendTarget::Construction(uid)) => {
            Some(SpatialExtendTo::Plane(SpatialPlaneRef::Construction(uid)))
        }
        Some(ExtendTarget::Sketch(uid)) => {
            Some(SpatialExtendTo::Plane(SpatialPlaneRef::Sketch(uid)))
        }
        Some(ExtendTarget::Face(source)) => {
            let source = source_input(doc, sketch, &source)?;
            if !source.is_face() {
                return Err(ApiError(
                    "\"face\" names a face of a body: {\"body\": \"F2.b0\", \"face\": \"F2:top\"}"
                        .to_owned(),
                ));
            }
            Some(SpatialExtendTo::Face(source))
        }
    };
    if preview {
        let path = doc
            .preview_spatial_extend(sketch, curve, at, to.as_ref())
            .map_err(refusal)?;
        return Ok(json!({"paths": [path]}));
    }
    let (made, report) = doc
        .extend_spatial_curve(sketch, curve, at, to.as_ref())
        .map_err(refusal)?;
    let mut value = report_json(&report);
    value["extended"] = json!(curve_name(curve));
    // No end where an arc closed into its circle.
    value["end"] = json!(made.end.map(point_name));
    if let Some(reached) = made.reached {
        value["reached"] = json!(curve_name(reached));
    }
    Ok(value)
}

pub(super) fn split<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    curve: &str,
    at: &Value,
    mode: BreakMode,
    preview: bool,
) -> Result<Value, ApiError> {
    let curve = curve_id(curve).map_err(ApiError)?;
    let at = match at {
        Value::String(point) => SpatialBreakAt::Point(point_id(point).map_err(ApiError)?),
        place => {
            let place: [f64; 3] = serde_json::from_value(place.clone()).map_err(|_| {
                ApiError("\"at\" is a place [x, y, z] in mm or a point \"p3\"".to_owned())
            })?;
            match mode {
                BreakMode::Crossings => SpatialBreakAt::Crossings(place),
                BreakMode::Point => SpatialBreakAt::At(place),
            }
        }
    };
    if preview {
        let places = doc
            .preview_spatial_break(sketch, curve, at)
            .map_err(refusal)?;
        return Ok(json!({"places": places}));
    }
    let (made, report) = doc
        .break_spatial_curve(sketch, curve, at)
        .map_err(refusal)?;
    let mut value = report_json(&report);
    let cut = cut_json(&made);
    value["pieces"] = cut["pieces"].clone();
    value["ends"] = cut["ends"].clone();
    Ok(value)
}

pub(super) fn offset_request(
    curves: &[String],
    distance: ValueInput,
    toward: Option<[f64; 3]>,
    corners: OffsetCorners,
) -> Result<SpatialOffsetRequest, ApiError> {
    Ok(SpatialOffsetRequest {
        curves: curves
            .iter()
            .map(|c| curve_id(c))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ApiError)?,
        distance,
        round: matches!(corners, OffsetCorners::Round),
        toward,
    })
}

pub(super) fn offset<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    request: &SpatialOffsetRequest,
    preview: bool,
) -> Result<Value, ApiError> {
    if preview {
        let (paths, normal) = doc
            .preview_spatial_offset(sketch, request)
            .map_err(refusal)?;
        return Ok(json!({"paths": paths, "normal": normal}));
    }
    let (made, report) = doc
        .offset_spatial_curves(sketch, request)
        .map_err(refusal)?;
    let mut value = report_json(&report);
    value["made"] = json!(
        made.curves
            .iter()
            .map(|c| curve_name(*c))
            .collect::<Vec<_>>()
    );
    value["normal"] = json!(made.normal);
    Ok(value)
}
