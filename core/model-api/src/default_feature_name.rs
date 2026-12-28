// SPDX-License-Identifier: MIT
//! The `default_feature_name` query (mitcad#6699, GitHub
//! mitcad/Mitcad#1925): the name a feature takes when none is given, which
//! a command panel's name field shows before OK. The names themselves:
//! `core/model/src/document/default_names.rs`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, sheet_rules_library};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, NameWords};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DefaultNameQuery {
    /// The feature's definition, or as much of it as is known: its `type`,
    /// a joint's `kind`, a motion link's `coupling` with its `type`, sheet
    /// rules' `library_rules` as `add_feature` takes them (mitcad#7174).
    def: Value,
    /// An existing feature, whose name is taken away or edited.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// As `add_feature`'s: a Joint or a Motion Link by its type.
    #[serde(default)]
    name_by_kind: bool,
    /// As `edit_feature`'s, for `after_edit`; also names by type.
    #[serde(default)]
    follow_kind: bool,
}

pub(crate) fn answer<K: Kernel>(
    doc: &Document<K>,
    query: &DefaultNameQuery,
) -> Result<Value, ApiError> {
    let mut asked = json!({"def": query.def});
    sheet_rules_library::choose_in_definition(doc, &mut asked)?;
    let words = NameWords::of(&asked["def"])
        .ok_or_else(|| ApiError("def: the type of a feature is needed".to_owned()))?;
    let by_kind = query.name_by_kind || query.follow_kind;
    let mut reply = json!({"name": doc.default_feature_name(&words, query.uid, by_kind)});
    if let Some(uid) = query.uid {
        reply["after_edit"] = json!(
            doc.name_after_edit(uid, &words, query.follow_kind)
                .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?
        );
    }
    Ok(reply)
}
