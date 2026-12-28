// SPDX-License-Identifier: MIT
//! The settings that go with a body taken off its study (mitcad#7014): the
//! `simulation_bodies_off` query, which tells them before the edit, and
//! `edit_simulation_study`'s `settings_off`, which tells what went.

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::SimulationStudy;
use mitcad_model::simulation::bodies_off::SettingOff;

use super::ApiError;
use super::simulation::{StudyBodyInput, study_body};

/// The `simulation_bodies_off` query: the study's bodies as an edit would
/// give them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BodiesOffQuery {
    study: String,
    bodies: Vec<StudyBodyInput>,
}

/// Gives `study` the bodies `inputs` and takes the settings of those it has
/// no more off it; says which ones went.
pub(super) fn set_bodies<K: Kernel>(
    doc: &Document<K>,
    study: &mut SimulationStudy,
    inputs: &[StudyBodyInput],
) -> Result<Vec<SettingOff>, ApiError> {
    let bodies = inputs
        .iter()
        .map(|input| study_body(doc, input))
        .collect::<Result<Vec<_>, ApiError>>()?;
    let before = std::mem::replace(&mut study.bodies, bodies);
    Ok(doc.take_simulation_settings_off(study, &before))
}

/// The settings as the query and the command answer them.
pub(super) fn settings_json<K: Kernel>(doc: &Document<K>, off: &[SettingOff]) -> Value {
    let rows: Vec<Value> = off
        .iter()
        .map(|row| {
            let mut value = json!({
                "body": row.body.body,
                "body_name": doc.placed_body_name(&row.body),
                "setting": row.setting,
            });
            if !row.body.occurrence.is_empty() {
                value["occurrence"] = json!(row.body.occurrence);
            }
            if let Some(name) = &row.name {
                value["name"] = json!(name);
            }
            value
        })
        .collect();
    json!(rows)
}

/// The `simulation_bodies_off` query. The study stays as it is.
pub(super) fn bodies_off_json<K: Kernel>(
    doc: &Document<K>,
    query: &BodiesOffQuery,
) -> Result<Value, ApiError> {
    let mut study = doc.simulation_study(&query.study)?.clone();
    let off = set_bodies(doc, &mut study, &query.bodies)?;
    Ok(json!({"settings": settings_json(doc, &off)}))
}
