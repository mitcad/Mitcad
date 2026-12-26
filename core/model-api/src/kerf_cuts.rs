// SPDX-License-Identifier: MIT
//! The `kerf_cuts` query (mitcad/Mitcad#964; `reference/manufacturing.md`, "Kerf Cuts";
//! the feature is `mitcad_model::features::kerf_cuts`): the layout a Kerf
//! Cuts feature's last evaluation found, or the previewed one's, for its panel's
//! result line.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::{FeatureDef, KerfCutsOutput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureStatus};

/// The `kerf_cuts` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KerfCutsQuery {
    /// The Kerf Cuts feature; left out with `preview`.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// The previewed definition's layout instead of the feature's.
    #[serde(default)]
    preview: bool,
}

/// The layout's fields.
pub(super) fn add_layout(value: &mut Value, output: &KerfCutsOutput) {
    let layout = &output.layout;
    let side = layout.shape.included_angle.to_degrees() / 2.0;
    let fields = json!({
        "count": layout.count,
        "kerf_width": layout.shape.width,
        "included_angle_deg": 2.0 * side,
        "per_side_deg": side,
        "spacing": layout.spacing,
        "wood_between": layout.wood_between,
        "centers": layout.centers,
        "gap_at_target": layout.gap_at_target,
        "outside_radius": layout.bend.outside_radius,
        "inside_radius": layout.bend.outside_radius - output.thickness,
        "angle_deg": layout.bend.angle.to_degrees(),
        "arc_length": layout.bend.arc_length,
        "thickness": output.thickness,
        "depth": layout.depth,
        "board_length": output.board_length,
        "warnings": layout.warnings,
    });
    for (key, field) in fields.as_object().expect("an object") {
        value[key] = field.clone();
    }
    // Slanted kerfs: at a kerf angle of 0 the answer is exactly the square one.
    if layout.bend.kerf_angle > 0.0 {
        value["kerf_angle_deg"] = json!(layout.bend.kerf_angle.to_degrees());
        value["hand"] = json!(output.hand);
        value["positions"] = json!(layout.positions);
        value["edge_offset"] = json!(layout.edge_offset);
        if let Some(helix) = &layout.helix {
            value["rise"] = json!(helix.rise);
            value["turn_gap"] = json!(helix.turn_gap);
            value["helix_height"] = json!(helix.height);
            value["turns"] = json!(helix.turns);
            value["board_length_used"] = json!(helix.board_length_used);
        }
    }
}

/// The `kerf_cuts` query.
pub(super) fn kerf_cuts_json<K: Kernel>(
    doc: &Document<K>,
    query: &KerfCutsQuery,
) -> Result<Value, ApiError> {
    if query.preview {
        let output = doc
            .preview_kerf_cuts()
            .ok_or_else(|| ApiError("no Kerf Cuts feature is being previewed".to_owned()))?;
        let mut value = json!({"status": "preview"});
        add_layout(&mut value, &output);
        return Ok(value);
    }
    let uid = query
        .uid
        .ok_or_else(|| ApiError("the kerf_cuts query needs the feature's uid".to_owned()))?;
    let feature = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("no feature {uid}")))?;
    if !matches!(feature.def, FeatureDef::KerfCuts(_)) {
        return Err(ApiError(format!(
            "{} is not a Kerf Cuts feature",
            feature.name
        )));
    }
    let status = doc.status(uid);
    let mut value = json!({
        "uid": uid,
        "name": feature.name,
        "status": status.map_or("rolled_back", FeatureStatus::as_str),
    });
    if let Some(FeatureStatus::Failed(error)) = status {
        value["error"] = json!(error.text());
    }
    if let Some(output) = doc.kerf_cuts_output(uid) {
        add_layout(&mut value, &output);
    }
    Ok(value)
}
