// SPDX-License-Identifier: MIT
//! `draft_silhouette` (mitcad#8108): the Silhouette Curve that a Draft
//! Analysis' bodies and pull start, for the option in its panel
//! (`Document::draft_silhouette`; `reference/construction-measure.md`
//! "Silhouette Curve from a draft analysis"). It reads no mesh.

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_model::exchange::Refinement;
use mitcad_model::features::OccurrencePath;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, DraftAnalysis};

/// The fields of a draft analysis' definition that the curve depends on;
/// its angle and its refinement change no curve.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DraftSilhouetteQuery {
    bodies: Vec<BodyUid>,
    #[serde(default)]
    pull: Option<GeomRef>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    flip: bool,
}

pub(super) fn query<K: Kernel>(doc: &Document<K>, query: DraftSilhouetteQuery) -> Value {
    let found = doc.draft_silhouette(&DraftAnalysis {
        bodies: query.bodies,
        pull: query.pull,
        occurrence: query.occurrence,
        flip: query.flip,
        angle: mitcad_model::internal::document::DEFAULT_DRAFT_ANGLE,
        refinement: Refinement::default(),
    });
    let found = match found {
        Ok(found) => found,
        Err(error) => return json!({"error": error}),
    };
    let mut answer = json!({"left_out": found.left_out});
    match found.start {
        Ok(start) => {
            let mut definition = json!({
                "type": "silhouette_curve",
                "bodies": start.bodies,
                "direction": start.direction,
            });
            if start.flip {
                definition["flip"] = json!(true);
            }
            answer["component"] = json!(start.component);
            answer["definition"] = definition;
        }
        Err(why) => answer["reason"] = json!(why.word()),
    }
    answer
}
