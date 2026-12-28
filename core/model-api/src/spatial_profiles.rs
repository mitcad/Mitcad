// SPDX-License-Identifier: MIT
//! The `spatial_profiles` query (mitcad#7383, see `reference/sketch-3d.md`,
//! "Profiles out of the sketch plane"): the closed flat loops a 3D sketch's
//! curves make in planes of their own, each with the profile of curves that
//! Extrude, Revolve, Sweep and Loft take it by.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, profile_hash};
use mitcad_model::features::{FeatureDef, ProfileCurves};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, SpatialLoop};

/// `{"query": "spatial_profiles"}`, of one sketch with `sketch`, or those a
/// feature's `profile_curves` take.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SpatialProfilesQuery {
    #[serde(default)]
    sketch: Option<FeatureUid>,
    #[serde(default)]
    profile_curves: Option<Vec<ProfileCurves>>,
}

/// The profiles, a sketch's together, in the timeline's order.
pub(super) fn spatial_profiles_json<K: Kernel>(
    doc: &Document<K>,
    query: &SpatialProfilesQuery,
) -> Result<Value, ApiError> {
    if let Some(entries) = &query.profile_curves {
        let rows: Vec<Value> = doc
            .spatial_loops_taken(entries)
            .iter()
            .map(|found| row(doc, found))
            .collect();
        return Ok(json!(rows));
    }
    let sketches: Vec<FeatureUid> = match query.sketch {
        Some(uid) => {
            let entry = doc
                .feature(uid)
                .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
            if !matches!(entry.def, FeatureDef::SpatialSketch(_)) {
                return Err(ApiError(mitcad_model::notice::said(
                    format!("{} is not a 3D sketch", entry.name),
                    format!("{} ({uid}) is not a 3D sketch", entry.name),
                )));
            }
            vec![uid]
        }
        None => doc
            .features()
            .filter(|f| matches!(f.def, FeatureDef::SpatialSketch(_)))
            .map(|f| f.uid)
            .collect(),
    };
    let mut rows = Vec::new();
    for sketch in sketches {
        rows.extend(
            doc.spatial_loops(sketch)
                .iter()
                .map(|found| row(doc, found)),
        );
    }
    Ok(json!(rows))
}

fn row<K: Kernel>(doc: &Document<K>, found: &SpatialLoop) -> Value {
    let sketch = found.curves.sketch;
    let entry = doc.feature(sketch);
    let frame = &found.frame;
    let area = found.region.area_and_centre().0;
    json!({
        "sketch": sketch,
        "sketch_name": entry.map(|f| f.name.clone()),
        "component": entry.map(|f| f.component).unwrap_or_default(),
        "region": found.key,
        "profile_curves": [found.curves],
        "frame": {"origin": frame.origin, "x_axis": frame.x_axis, "y_axis": frame.y_axis,
                  "normal": frame.normal()},
        "area": (area * 1e6).round() / 1e6,
        "hash": profile_hash(frame, &found.region),
    })
}
