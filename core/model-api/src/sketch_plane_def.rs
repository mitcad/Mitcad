// SPDX-License-Identifier: MIT
//! The `sketch_plane_def` query (mitcad#5910, see
//! `reference/sketch-geometry.md`, "A sketch's plane, read alone"): what a
//! 2D sketch's definition stores of where it lies (its plane, a plane of
//! another component, its own frame, its origin and its placement) and
//! nothing of its geometry. The selection card, the timeline's and the
//! Browser's tooltips and the Sketch Palette say what a sketch lies on; they
//! read the whole `feature` query for it, which writes out every entity (a
//! dense drawing's 50 192 entities, 0.13 to 0.18 s on the window's thread at
//! each selection and each entry into sketch mode).

use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

/// `{"query": "sketch_plane_def", "uid": "F3"}`: `{"uid", "type": "sketch",
/// "plane", "plane_link"?, "frame"?, "origin"?, "placement"?}`, each field as
/// the `feature` query's `def` has it (a placement value's parameter by its
/// name). A 3D sketch and any other feature are refused.
pub(super) fn sketch_plane_def_json<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
) -> Result<Value, ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    let FeatureDef::Sketch(def) = &entry.def else {
        if matches!(entry.def, FeatureDef::SpatialSketch(_)) {
            return Err(ApiError(format!(
                "{} ({uid}) is a 3D sketch: it lies on no plane",
                entry.name
            )));
        }
        return Err(ApiError(format!("{} ({uid}) is not a sketch", entry.name)));
    };
    // The placement's values as the `feature` query names them.
    let params = doc.parameters();
    let placement = def
        .placement
        .as_deref()
        .map(|placement| placement.map_value(&mut |_, id| Ok::<_, ()>(params.name(*id))))
        .transpose()
        .expect("names never fail")
        .map(Box::new);
    // Only the fields of where it lies: the rest stays empty and is not
    // written.
    let plane = SketchDef::<String> {
        plane: def.plane.clone(),
        plane_link: def.plane_link.clone(),
        frame: def.frame.clone(),
        origin: def.origin.clone(),
        placement,
        ..SketchDef::default()
    };
    let mut value =
        serde_json::to_value(&plane).map_err(|error| ApiError(format!("{uid}: {error}")))?;
    value["uid"] = json!(uid);
    value["type"] = json!("sketch");
    Ok(value)
}
