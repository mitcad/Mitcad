// SPDX-License-Identifier: MIT
//! Circuit boards linked from their `.kicad_pcb` files (mitcad#2648,
//! `commands.md` "Circuit boards from .kicad_pcb files"): `insert_board`
//! places a board as a linked component, `set_board_options` reads a
//! linked board again with other options, and the `board_options` query
//! gives a component's.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::components::TransformInput;
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::assembly::{BoardHoles, BoardLink};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{BoardInsert, Document};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(crate) enum BoardCommand {
        "insert_board" => Insert(Box<InsertBoard>),
        "set_board_options" => SetOptions(Box<SetOptions>),
    }
}

/// The `insert_board` command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InsertBoard {
    /// The `.kicad_pcb` file.
    path: String,
    /// Which holes are drilled: all (default), mounting, none.
    #[serde(default)]
    holes: BoardHoles,
    /// The outer copper as thin bodies.
    #[serde(default)]
    copper: bool,
    /// The silkscreen as thin bodies.
    #[serde(default)]
    silkscreen: bool,
    /// Stand-ins for the footprints without a 3D model that can be read
    /// (mitcad#3193); on when left out.
    #[serde(default)]
    stand_ins: Option<bool>,
    /// The footprints left out of the bill of materials, with their 3D
    /// models, not counted (mitcad#3193).
    #[serde(default)]
    bom_excluded: bool,
    #[serde(default)]
    transform: Option<TransformInput>,
    #[serde(default)]
    name: Option<String>,
    /// The folder a relative path is relative to (the design file's).
    #[serde(default)]
    base: Option<String>,
    /// Only 3D models inside these folders are read (an agent's
    /// connection); left out: wherever they are.
    #[serde(default)]
    model_folders: Option<Vec<String>>,
}

/// The `set_board_options` command: what is not given stays.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetOptions {
    component: String,
    #[serde(default)]
    holes: Option<BoardHoles>,
    #[serde(default)]
    copper: Option<bool>,
    #[serde(default)]
    silkscreen: Option<bool>,
    #[serde(default)]
    stand_ins: Option<bool>,
    #[serde(default)]
    bom_excluded: Option<bool>,
    #[serde(default)]
    base: Option<String>,
}

/// The `board_options` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OptionsQuery {
    component: String,
}

pub(crate) fn options_json(options: &BoardLink) -> Value {
    json!({"holes": options.holes.as_str(), "copper": options.copper,
           "silkscreen": options.silkscreen, "stand_ins": options.stand_ins,
           "bom_excluded": options.bom_excluded})
}

pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: BoardCommand,
) -> Result<Value, ApiError> {
    match command {
        BoardCommand::Insert(c) => insert(doc, *c),
        BoardCommand::SetOptions(c) => set_options(doc, *c),
    }
}

fn insert<K: Kernel>(doc: &mut Document<K>, c: InsertBoard) -> Result<Value, ApiError> {
    let transform = match &c.transform {
        Some(t) => t.transform()?,
        None => Transform::IDENTITY,
    };
    let options = BoardLink {
        holes: c.holes,
        copper: c.copper,
        silkscreen: c.silkscreen,
        stand_ins: c.stand_ins.unwrap_or(true),
        bom_excluded: c.bom_excluded,
    };
    let insert = BoardInsert {
        options,
        transform,
        name: c.name,
        base: c.base.map(PathBuf::from),
        model_folders: c
            .model_folders
            .map(|folders| folders.into_iter().map(PathBuf::from).collect()),
    };
    let inserted = doc.insert_board(&c.path, &insert)?;
    let bodies: Vec<String> = doc
        .component_bodies(inserted.component)
        .iter()
        .map(ToString::to_string)
        .collect();
    let a = doc.assembly();
    let components: Vec<Value> = a
        .children(inserted.component)
        .map(|o| {
            json!({"component": o.component, "occurrence": o.uid,
                        "name": a.name(o.component)})
        })
        .collect();
    Ok(json!({
        "component": inserted.component,
        "occurrence": inserted.occurrence,
        "name": inserted.name,
        "bodies": bodies,
        "components": components,
        "boxes": inserted.boxes,
        "holes": inserted.holes,
        "options": options_json(&options),
        "messages": inserted.messages,
        "layers_left_out": inserted.layers_left_out,
    }))
}

fn set_options<K: Kernel>(doc: &mut Document<K>, c: SetOptions) -> Result<Value, ApiError> {
    let component = doc.component_ref(&c.component)?;
    let Some(now) = doc.board_options(component) else {
        return Err(ApiError(format!(
            "{} is not a linked circuit board; only a board inserted from its file has board \
             options",
            doc.assembly().name(component)
        )));
    };
    let options = BoardLink {
        holes: c.holes.unwrap_or(now.holes),
        copper: c.copper.unwrap_or(now.copper),
        silkscreen: c.silkscreen.unwrap_or(now.silkscreen),
        stand_ins: c.stand_ins.unwrap_or(now.stand_ins),
        bom_excluded: c.bom_excluded.unwrap_or(now.bom_excluded),
    };
    let base = c.base.map(PathBuf::from);
    let updated = doc.set_board_options(component, options, base.as_deref())?;
    // As insert_board answers them (mitcad#3161): the one board's layers.
    let layers_left_out: Vec<&String> = updated
        .layers_left_out
        .iter()
        .flat_map(|l| &l.layers)
        .collect();
    Ok(json!({
        "component": component,
        "changed": !updated.updated.is_empty(),
        "options": options_json(&options),
        "messages": updated.messages,
        "layers_left_out": layers_left_out,
    }))
}

/// The `board_options` query: a linked board's options and file.
pub(super) fn options_query<K: Kernel>(
    doc: &Document<K>,
    query: &OptionsQuery,
) -> Result<Value, ApiError> {
    let component = doc.component_ref(&query.component)?;
    let a = doc.assembly();
    let link = a.component(component).and_then(|c| c.link.as_ref());
    let Some((link, options)) = link.and_then(|l| Some((l, l.board?))) else {
        return Err(ApiError(format!(
            "{} is not a linked circuit board",
            a.name(component)
        )));
    };
    let mut answer = options_json(&options);
    answer["component"] = json!(component);
    answer["path"] = json!(link.path);
    answer["file"] = json!(
        Path::new(&link.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    );
    Ok(answer)
}
