// SPDX-License-Identifier: MIT
//! Flow data of components (mitcad#7193, `mitcad_model::FlowData`; see
//! `reference/linked-designs.md`, "Flow data of components"): the commands
//! `set_flow_data`, `edit_flow_data` and `remove_flow_data`, and the
//! `flow_data` query. The format of a block is in `docs/libraries.md`,
//! *Flow data*.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use crate::prelude::*;
use mitcad_model::flow_data::FlowProblem;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FlowData};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum FlowDataCommand {
        "set_flow_data" => Set {
            /// The root when left out.
            #[serde(default)]
            component: Option<String>,
            /// The whole block, in the place of what the component had.
            data: Value,
            /// Merged into the design's sources; a null takes one out.
            #[serde(default)]
            sources: Map<String, Value>,
        },
        "edit_flow_data" => Edit {
            #[serde(default)]
            component: Option<String>,
            /// Keys of the block with their new values; a null takes a key
            /// out.
            #[serde(default)]
            changes: Map<String, Value>,
            #[serde(default)]
            sources: Map<String, Value>,
        },
        "remove_flow_data" => Remove {
            #[serde(default)]
            component: Option<String>,
        },
    }
}

/// The `flow_data` query: of a component, of an occurrence's component, or
/// of all the design uses.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowDataQuery {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    occurrence: Option<String>,
}

fn failed(error: mitcad_model::ModelError) -> ApiError {
    ApiError(error.to_string())
}

/// The component a command names; the root when it names none.
fn component_of<K: Kernel>(
    doc: &Document<K>,
    component: Option<&str>,
) -> Result<ComponentUid, ApiError> {
    match component.map(str::trim).filter(|c| !c.is_empty()) {
        Some(text) => doc.component_ref(text),
        None => Ok(ComponentUid::ROOT),
    }
}

fn problems_json(problems: &[FlowProblem]) -> Value {
    problems
        .iter()
        .map(|p| json!({"part": p.part, "id": p.id, "text": p.text}))
        .collect()
}

/// A component's flow data as the commands answer them and the query gives
/// them.
fn data_json<K: Kernel>(doc: &Document<K>, data: &FlowData) -> Value {
    let component = doc.assembly().component(data.component);
    // A part with options has its row there, one linked in a row in what it
    // records of its library.
    let options = doc.component_options(data.component);
    let row = options.as_ref().map_or_else(
        || component.and_then(|c| c.library.as_ref()?.config.clone()),
        |o| o.config.clone(),
    );
    let around = doc.flow_replaced_by(data.component);
    json!({
        "component": data.component,
        "name": doc.assembly().name(data.component),
        "origin": data.origin.as_str(),
        "row": row,
        "options": options.map(|o| o.parameters).unwrap_or_default(),
        "written": data.written.as_ref().map(|block| block.value()),
        "sources": data.sources,
        "evaluated": data.evaluated.block,
        "problems": problems_json(&data.evaluated.problems),
        "not_calculated": problems_json(&data.evaluated.not_calculated()),
        "replaced_by": around.map(|c| json!({
            "component": c,
            "name": doc.assembly().name(c),
        })),
    })
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: FlowDataCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        FlowDataCommand::Set {
            component,
            data,
            sources,
        } => {
            let component = component_of(doc, component.as_deref())?;
            let kept = doc
                .set_flow_data(component, data, sources)
                .map_err(failed)?;
            data_json(doc, &kept)
        }
        FlowDataCommand::Edit {
            component,
            changes,
            sources,
        } => {
            let component = component_of(doc, component.as_deref())?;
            let kept = doc
                .edit_flow_data(component, changes, sources)
                .map_err(failed)?;
            data_json(doc, &kept)
        }
        FlowDataCommand::Remove { component } => {
            let component = component_of(doc, component.as_deref())?;
            doc.remove_flow_data(component).map_err(failed)?;
            json!({"component": component})
        }
    })
}

/// The `flow_data` query.
pub(crate) fn flow_data_json<K: Kernel>(
    doc: &Document<K>,
    query: &FlowDataQuery,
) -> Result<Value, ApiError> {
    let component = match (&query.component, &query.occurrence) {
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "give a component or an occurrence, not both".to_owned(),
            ));
        }
        (Some(component), None) => doc.component_ref(component.trim())?,
        (None, Some(occurrence)) => {
            let uid = doc.occurrence_ref(occurrence.trim())?;
            doc.assembly()
                .occurrence(uid)
                .map(|o| o.component)
                .ok_or_else(|| ApiError(format!("no occurrence {occurrence}")))?
        }
        (None, None) => {
            let components: Vec<Value> = doc
                .flow_components()
                .iter()
                .map(|data| data_json(doc, data))
                .collect();
            return Ok(json!({"components": components}));
        }
    };
    let data = doc.flow_data_of(component).ok_or_else(|| {
        ApiError(format!(
            "{} has no flow data",
            doc.assembly().name(component)
        ))
    })?;
    Ok(data_json(doc, &data))
}
