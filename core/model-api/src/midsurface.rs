// SPDX-License-Identifier: MIT
//! The `midsurface_patches` query (mitcad#2643, see `reference/sweeps-surfaces.md`,
//! "Midsurface"): a Midsurface's patches as its last build kept them, each
//! with its faces, its wall's faces on either side and the wall's
//! thickness, for analysis. It reads the stored result only: no geometry
//! is computed.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Kernel, MidsurfacePatch};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PatchesQuery {
    uid: FeatureUid,
}

fn patch_json(patch: &MidsurfacePatch) -> Value {
    json!({
        "face": patch.face,
        "first": patch.first,
        "second": patch.second,
        "thickness": patch.thickness,
        "min_thickness": patch.min_thickness,
        "max_thickness": patch.max_thickness,
        "area": patch.area,
    })
}

/// `{"uid", "name", "patches"}`; `patches` empty when the feature's last
/// build failed. A feature that is no Midsurface is refused.
pub(crate) fn patches_json<K: Kernel>(
    doc: &Document<K>,
    query: &PatchesQuery,
) -> Result<Value, ApiError> {
    let entry = doc
        .feature(query.uid)
        .ok_or_else(|| ApiError(format!("feature {} does not exist", query.uid)))?;
    if !matches!(entry.def, FeatureDef::Midsurface(_)) {
        return Err(ApiError(format!(
            "feature {} is no Midsurface; only a Midsurface has patches",
            entry.name
        )));
    }
    let patches: Vec<Value> = doc
        .midsurface_patches(query.uid)
        .iter()
        .map(patch_json)
        .collect();
    Ok(json!({
        "uid": query.uid,
        "name": entry.name,
        "patches": patches,
    }))
}
