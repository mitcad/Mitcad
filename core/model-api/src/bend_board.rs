// SPDX-License-Identifier: MIT
//! The `bend_board` query (`reference/manufacturing.md`, "Bend Board"; the
//! feature is `mitcad_model::features::bend_board`): what a Bend Board
//! feature's last evaluation gave, or the previewed one's, for its panel's
//! result lines.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::{BendBoardOutput, FeatureDef};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureStatus};

/// The `bend_board` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BendBoardQuery {
    /// The Bend Board feature; left out with `preview`.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// The previewed definition's bends instead of the feature's.
    #[serde(default)]
    preview: bool,
}

/// What the bend gives: each bend's report, the hinges in order along the
/// row and the axis they turn about.
pub(super) fn add_report(value: &mut Value, output: &BendBoardOutput) {
    let bends: Vec<Value> = output
        .bends
        .iter()
        .map(|bend| {
            let mut value = json!({
                "kerf_cuts": bend.kerf_cuts,
                "amount": bend.amount,
                "turned_deg": bend.turned.to_degrees(),
                "target_deg": bend.target.to_degrees(),
                "hinges": bend.hinges,
                "per_hinge_deg": bend.per_hinge.to_degrees(),
                "opening": bend.opening,
                "radius": bend.radius,
            });
            if bend.other_way {
                value["other_way"] = json!(true);
            }
            value
        })
        .collect();
    let hinges: Vec<Value> = output
        .row
        .hinges
        .iter()
        .map(|hinge| json!({"at": hinge.at, "kerf_cuts": hinge.kerf_cuts}))
        .collect();
    value["bends"] = json!(bends);
    value["hinges"] = json!(hinges);
    value["axis"] = json!(output.row.axis);
}

/// The `bend_board` query.
pub(super) fn bend_board_json<K: Kernel>(
    doc: &Document<K>,
    query: &BendBoardQuery,
) -> Result<Value, ApiError> {
    if query.preview {
        let output = doc
            .preview_bend_board()
            .ok_or_else(|| ApiError("no Bend Board feature is being previewed".to_owned()))?;
        let mut value = json!({"status": "preview"});
        add_report(&mut value, &output);
        return Ok(value);
    }
    let uid = query
        .uid
        .ok_or_else(|| ApiError("the bend_board query needs the feature's uid".to_owned()))?;
    let feature = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("no feature {uid}")))?;
    let FeatureDef::BendBoard(def) = &feature.def else {
        return Err(ApiError(format!(
            "{} is not a Bend Board feature",
            feature.name
        )));
    };
    let status = doc.status(uid);
    let mut value = json!({
        "uid": uid,
        "name": feature.name,
        "status": status.map_or("rolled_back", FeatureStatus::as_str),
        "fixed": def.fixed,
    });
    if let Some(FeatureStatus::Failed(error)) = status {
        value["error"] = json!(error.text());
    }
    if let Some(output) = doc.bend_board_output(uid) {
        add_report(&mut value, &output);
    }
    Ok(value)
}
