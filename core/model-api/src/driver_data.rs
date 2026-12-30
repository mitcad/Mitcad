// SPDX-License-Identifier: MIT
//! Driver data of components (mitcad#7998, `mitcad_model::DriverData`; see
//! `reference/linked-designs.md`, "Driver data of components"): the commands
//! `set_driver_data`, `edit_driver_data`, `set_driver_cone` and
//! `remove_driver_data`, and the `driver_data` query. The format of a block
//! is in `docs/libraries.md`, *Driver data*.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::simulation::body_ref;
use crate::prelude::*;
use mitcad_model::driver_data::{DriverBlock, DriverGiven, VALUES};
use mitcad_model::driver_values::{Air, read_driver_file};
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{ConePick, Document, DriverData};

/// A face picked as part of a cone.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConeFaceInput {
    /// A body by uid or name.
    body: String,
    face: String,
    /// The occurrence it was picked in, from the root; empty: the body's
    /// first placement.
    #[serde(default)]
    occurrence: String,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DriverDataCommand {
        "set_driver_data" => Set {
            /// The root when left out.
            #[serde(default)]
            component: Option<String>,
            /// The whole block, in the place of what the component had.
            data: Value,
        },
        "edit_driver_data" => Edit {
            #[serde(default)]
            component: Option<String>,
            /// Keys of the block with their new values; a null takes a key
            /// out. Those of `values` change one by one.
            changes: Map<String, Value>,
        },
        "set_driver_cone" => SetCone {
            #[serde(default)]
            component: Option<String>,
            /// The faces that move; none takes the cone's faces out.
            faces: Vec<ConeFaceInput>,
        },
        "remove_driver_data" => Remove {
            #[serde(default)]
            component: Option<String>,
        },
    }
}

/// The `driver_data` query: of a component, of an occurrence's component, or
/// of all the design uses.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverDataQuery {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    occurrence: Option<String>,
    /// A block to look at instead of a component's: what follows from its
    /// values, before a command keeps them.
    #[serde(default)]
    data: Option<Value>,
}

/// The `driver_file` query: a driver's `.wdr`, `.frd` or `.zma` file, read
/// and shown before its values are taken.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverFileQuery {
    path: String,
}

/// The largest file read, bytes: a curve of tens of thousands of points has
/// a tenth of it.
const MOST_BYTES: u64 = 8 << 20;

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

/// The values a block gives, in the order they are shown.
fn given_json(given: &DriverGiven) -> Vec<Value> {
    VALUES
        .iter()
        .filter_map(|def| {
            let value = given.values.get(def.key)?;
            Some(json!({"key": def.key, "name": def.name, "unit": def.unit, "value": value}))
        })
        .collect()
}

/// A component's driver data as the commands answer them and the query gives
/// them.
pub(crate) fn data_json<K: Kernel>(doc: &Document<K>, data: &DriverData) -> Value {
    let mut answer = block_json(&data.block);
    answer["component"] = json!(data.component);
    answer["name"] = json!(doc.assembly().name(data.component));
    answer["origin"] = json!(data.origin.as_str());
    answer
}

/// What a block says and what follows from it, in air of 20 °C.
fn block_json(block: &DriverBlock) -> Value {
    let read = block.read();
    let given = read.as_ref().ok();
    let whole = given.map(|given| given.whole(&Air::default()));
    json!({
        "written": block.value(),
        "kind": given.map(|g| g.kind),
        "closed_back": given.map(|g| g.closed_back),
        "given": given.map(given_json),
        "derived": whole.as_ref().map(|w| &w.derived),
        "contradictions": whole.as_ref().map(|w| &w.contradictions),
        "missing": whole.as_ref().and_then(|w| w.missing.as_ref()),
        "problem": read.as_ref().err(),
        "unknown": block.unknown(),
    })
}

/// The `driver_file` query.
pub(crate) fn driver_file_json(query: &DriverFileQuery) -> Result<Value, ApiError> {
    let path = std::path::Path::new(query.path.trim());
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unread = |why: String| ApiError(format!("{name} cannot be read: {why}"));
    let size = std::fs::metadata(path)
        .map_err(|e| unread(e.to_string()))?
        .len();
    if size > MOST_BYTES {
        return Err(unread("it is too large for a driver's file".to_owned()));
    }
    let bytes = std::fs::read(path).map_err(|e| unread(e.to_string()))?;
    // Such files are often in an old code page: a letter lost in a comment
    // is no reason to refuse the numbers.
    let read = read_driver_file(&name, &String::from_utf8_lossy(&bytes)).map_err(unread)?;
    let others: Vec<Value> = read
        .others
        .iter()
        .map(|(key, value)| json!({"key": key, "value": value}))
        .collect();
    Ok(json!({
        "file": name,
        "what": read.what,
        "values": read.values,
        "others": others,
        "changes": read.changes,
    }))
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DriverDataCommand,
) -> Result<Value, ApiError> {
    let kept = match command {
        DriverDataCommand::Set { component, data } => {
            let component = component_of(doc, component.as_deref())?;
            doc.set_driver_data(component, data).map_err(failed)?
        }
        DriverDataCommand::Edit { component, changes } => {
            let component = component_of(doc, component.as_deref())?;
            doc.edit_driver_data(component, changes).map_err(failed)?
        }
        DriverDataCommand::SetCone { component, faces } => {
            let component = component_of(doc, component.as_deref())?;
            let picks = faces
                .iter()
                .map(|face| {
                    let path = doc.assembly().find_path(&face.occurrence).ok_or_else(|| {
                        ApiError(format!("there is no occurrence {}", face.occurrence.trim()))
                    })?;
                    Ok(ConePick {
                        body: body_ref(doc, &face.body)?,
                        face: face.face.clone(),
                        occurrence: OccurrencePath(path),
                    })
                })
                .collect::<Result<Vec<_>, ApiError>>()?;
            let cone = doc.driver_cone(component, &picks).map_err(failed)?;
            let mut changes = Map::new();
            changes.insert(
                "cone".to_owned(),
                if cone.is_empty() {
                    Value::Null
                } else {
                    json!(cone)
                },
            );
            doc.edit_driver_data(component, changes).map_err(failed)?
        }
        DriverDataCommand::Remove { component } => {
            let component = component_of(doc, component.as_deref())?;
            doc.remove_driver_data(component).map_err(failed)?;
            return Ok(json!({"component": component}));
        }
    };
    Ok(data_json(doc, &kept))
}

/// The `driver_data` query.
pub(crate) fn driver_data_json<K: Kernel>(
    doc: &Document<K>,
    query: &DriverDataQuery,
) -> Result<Value, ApiError> {
    if let Some(data) = &query.data {
        if query.component.is_some() || query.occurrence.is_some() {
            return Err(ApiError(
                "give the data to look at or a component, not both".to_owned(),
            ));
        }
        return Ok(block_json(&DriverBlock::new(data.clone())));
    }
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
                .driver_components()
                .iter()
                .map(|data| data_json(doc, data))
                .collect();
            return Ok(json!({"components": components}));
        }
    };
    let data = doc.driver_data_of(component).ok_or_else(|| {
        ApiError(format!(
            "{} has no driver data",
            doc.assembly().name(component)
        ))
    })?;
    Ok(data_json(doc, &data))
}
