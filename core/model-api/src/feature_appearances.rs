// SPDX-License-Identifier: MIT
//! Appearances that follow a feature's faces (mitcad#5754, see
//! `reference/app-and-agents.md`, "Appearances that follow a feature's
//! faces"): the command `set_feature_appearance`, run by the document's
//! method of the same name, and the `feature_faces` query, the faces the
//! Timeline's hover shows and the appearance paints.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum FeatureAppearanceCommand {
        "set_feature_appearance" => Set {
            features: Vec<FeatureUid>,
            /// An appearance id; null or left out takes the features'
            /// links away (Default).
            #[serde(default)]
            appearance: Option<String>,
        },
    }
}

/// Runs a command of appearances that follow features' faces: nothing to
/// answer.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: FeatureAppearanceCommand,
) -> Result<Value, ApiError> {
    match command {
        FeatureAppearanceCommand::Set {
            features,
            appearance,
        } => {
            doc.set_feature_appearance(&features, appearance.as_deref())?;
            Ok(json!({}))
        }
    }
}

/// The `feature_faces` query: the faces a feature identifies at the
/// marker, by body (`[{"body", "faces" (indices), "names"}]`), with the
/// appearance that follows them, when there is one.
pub(crate) fn faces_json<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Result<Value, ApiError> {
    let feature = doc
        .feature(uid)
        .ok_or_else(|| ApiError::from(ModelError::NoSuchFeature(uid)))?;
    let bodies: Vec<Value> = doc
        .feature_faces(uid)
        .into_iter()
        .map(|faces| json!({"body": faces.body, "faces": faces.faces, "names": faces.names}))
        .collect();
    let mut value = json!({"uid": uid, "name": feature.name, "bodies": bodies});
    if let Some((_, look)) = doc
        .feature_appearances()
        .into_iter()
        .find(|(feature, _)| *feature == uid)
    {
        value["appearance"] = json!(look);
    }
    Ok(value)
}
