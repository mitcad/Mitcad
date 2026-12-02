// SPDX-License-Identifier: MIT
//! The `kerf_bend` query (mitcad/Mitcad#964; `commands.md`, "Kerf Bend";
//! the feature is `mitcad_model::features::kerf_bend`): the layout a Kerf
//! Bend's last evaluation found, or the previewed one's, for its panel's
//! result line.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::{FeatureDef, KerfBendOutput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureStatus};

/// The `kerf_bend` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KerfBendQuery {
    /// The Kerf Bend; left out with `preview`.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// The previewed definition's layout instead of the feature's.
    #[serde(default)]
    preview: bool,
}

/// The layout's fields.
pub(super) fn add_layout(value: &mut Value, output: &KerfBendOutput) {
    let layout = &output.layout;
    let side = layout.shape.included_angle.to_degrees() / 2.0;
    let fields = json!({
        "count": layout.count,
        "kerf_width": layout.shape.width,
        "included_angle_deg": 2.0 * side,
        "per_side_deg": side,
        "spacing": layout.spacing,
        "wood_between": layout.wood_between,
        "centres": layout.centres,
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
}

/// The `kerf_bend` query.
pub(super) fn kerf_bend_json<K: Kernel>(
    doc: &Document<K>,
    query: &KerfBendQuery,
) -> Result<Value, ApiError> {
    if query.preview {
        let output = doc
            .preview_kerf_bend()
            .ok_or_else(|| ApiError("no kerf bend is being previewed".to_owned()))?;
        let mut value = json!({"status": "preview"});
        add_layout(&mut value, &output);
        return Ok(value);
    }
    let uid = query
        .uid
        .ok_or_else(|| ApiError("the kerf_bend query needs the feature's uid".to_owned()))?;
    let feature = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("no feature {uid}")))?;
    if !matches!(feature.def, FeatureDef::KerfBend(_)) {
        return Err(ApiError(format!("{} is not a kerf bend", feature.name)));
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
    if let Some(output) = doc.kerf_bend_output(uid) {
        add_layout(&mut value, &output);
    }
    Ok(value)
}
