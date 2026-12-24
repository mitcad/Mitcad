// SPDX-License-Identifier: MIT
//! Layers, line types, line weights, colors and the Properties palette of
//! a drawing's 2D drafting (mitcad#4743; `reference/drafting.md` "Layers, line
//! types, line weights, colors and the Properties palette"): the layer
//! table's edits and tools, a model space viewport's own frozen layers,
//! line types loaded from the library, the line display, and a
//! selection's properties set or matched, one undo step each; the queries
//! `drafting_layers` and `drafting_properties`.
//!
//! Layers and line types are named by name (without case) or handle.
//! A command touches only the table and the entities it names: nothing
//! here walks a space.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_line;
use mitcad_model::Document;
use mitcad_model::drafting::entity::STANDARD_LINEWEIGHTS;
use mitcad_model::drafting::layers::{
    AllLayers, LayerEdit, LayerEntities, MAX_TRANSPARENCY, MatchProperty, PropertyChange,
    SavedState, StateProperty, alpha_of_percent, color_hex, color_name, common_properties,
    delete_layer_state, delete_layers, describe_layer_state, free_layer_name, import_layer_states,
    layer_states, layers_of, linetype_name, lineweight_name, merge_layers, percent_of_alpha,
    rename_layer_state, resolve, restore_layer_state, save_layer_state,
};
use mitcad_model::drafting::matching::{copies, match_entity};
use mitcad_model::drafting::plot::edit::new_style_name;
use mitcad_model::drafting::plot::names::ensure_style;
use mitcad_model::drafting::plot::{color_dependent, plot_style_names};
use mitcad_model::drafting::properties::geometry;
use mitcad_model::drafting::properties::palette::{
    self, DYNAMIC, DYNAMIC_LIMIT, parse_plot_style, parse_transparency, plot_style_choices,
    plot_style_shown, selection_rows, transparency_shown,
};
use mitcad_model::drafting::quick_select::type_name;
use mitcad_model::drafting::tables::linetype_library;
use mitcad_model::drafting::variables as drafting_variables;
use mitcad_model::drafting::xref;
use mitcad_model::drafting::{
    Color, Drafting, DrawingUnits, Entity, Handle, LinetypeElement, LinetypeMark, LinetypeRef,
    Lineweight, SpaceId, Tables, Transparency,
};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::{Drawing, Subject};
use mitcad_model_drawing::drafting_def::check_viewport;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingLayerCommand {
        "drafting_add_layer" => AddLayer {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// Its name; left out, the next free `LayerN`.
            #[serde(default)]
            name: Option<String>,
            /// Make it the current layer.
            #[serde(default)]
            current: bool,
        },
        "drafting_edit_layer" => EditLayer {
            drawing: String,
            /// The layer, by name or handle.
            layer: String,
            #[serde(default)]
            name: Option<String>,
            /// An index (1 to 255) or `"#rrggbb"`.
            #[serde(default)]
            color: Option<Color>,
            /// A loaded line type, by name or handle.
            #[serde(default)]
            linetype: Option<String>,
            /// A standard weight in hundredths of a millimetre, or -3 for
            /// the default.
            #[serde(default)]
            lineweight: Option<Lineweight>,
            #[serde(default)]
            on: Option<bool>,
            #[serde(default)]
            frozen: Option<bool>,
            #[serde(default)]
            locked: Option<bool>,
            #[serde(default)]
            plot: Option<bool>,
            #[serde(default)]
            description: Option<String>,
            /// Make it the current layer.
            #[serde(default)]
            current: bool,
            /// Its entities' transparency by layer, a percent from 0
            /// (opaque) to 90 (mitcad#5224, mitcad#5217).
            #[serde(default)]
            transparency: Option<f64>,
            /// Its named plot style, by name, in a drawing of named plot
            /// styles; empty for none (mitcad#5225).
            #[serde(default)]
            plot_style: Option<String>,
        },
        "drafting_current_layer" => CurrentLayer {
            drawing: String,
            /// The layer, by name or handle.
            #[serde(default)]
            layer: Option<String>,
            /// Or the layer of this entity (of `sheet`'s paper space, else
            /// the model space).
            #[serde(default)]
            entity: Option<Handle>,
            #[serde(default)]
            sheet: Option<usize>,
        },
        "drafting_isolate_layers" => IsolateLayers {
            drawing: String,
            /// The layers to keep on, by name or handle.
            #[serde(default)]
            layers: Vec<String>,
            /// And the layers of these entities.
            #[serde(default)]
            handles: Vec<Handle>,
            #[serde(default)]
            sheet: Option<usize>,
        },
        "drafting_unisolate_layers" => UnisolateLayers {
            drawing: String,
        },
        "drafting_layer_previous" => LayerPrevious {
            drawing: String,
        },
        "drafting_match_layer" => MatchLayer {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The entities moved.
            handles: Vec<Handle>,
            /// To this layer, by name or handle.
            #[serde(default)]
            layer: Option<String>,
            /// Or to this entity's layer.
            #[serde(default)]
            entity: Option<Handle>,
        },
        "drafting_load_linetype" => LoadLinetype {
            drawing: String,
            /// Line types of the drawing's library, by name.
            names: Vec<String>,
        },
        "drafting_line_display" => LineDisplay {
            drawing: String,
            /// `$LTSCALE`: every line type's dashes.
            #[serde(default)]
            ltscale: Option<f64>,
            /// `$CELTSCALE`: the line type scale new entities take.
            #[serde(default)]
            celtscale: Option<f64>,
            /// `$LWDISPLAY`: line weights shown on the screen.
            #[serde(default)]
            lineweights_shown: Option<bool>,
        },
        "drafting_viewport_layers" => ViewportLayers {
            drawing: String,
            /// The model space viewport, by its view id.
            view: u32,
            /// Layers frozen in this viewport only, by name or handle.
            #[serde(default)]
            freeze: Vec<String>,
            /// Layers thawed in it again.
            #[serde(default)]
            thaw: Vec<String>,
        },
        "drafting_set_properties" => SetProperties {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            #[serde(default)]
            handles: Vec<Handle>,
            /// The space's selection (the command line's) instead of
            /// `handles` (mitcad#5217).
            #[serde(default)]
            selected: bool,
            /// A layer, by name or handle.
            #[serde(default)]
            layer: Option<String>,
            /// 256 by layer, 0 by block, an index or `"#rrggbb"`.
            #[serde(default)]
            color: Option<Color>,
            /// `ByLayer`, `ByBlock` or a loaded line type by name or
            /// handle.
            #[serde(default)]
            linetype: Option<String>,
            /// -1 by layer, -2 by block, -3 the default or a standard
            /// weight.
            #[serde(default)]
            lineweight: Option<Lineweight>,
            #[serde(default)]
            linetype_scale: Option<f64>,
            /// `"by_layer"`, `"by_block"`, `{"alpha": 0…255}` or typed:
            /// `ByLayer`, `ByBlock` or a percent from 0 to 90.
            #[serde(default)]
            transparency: Option<TransparencyInput>,
            /// `ByLayer`, `ByBlock` or a named plot style, in a drawing of
            /// named plot styles (mitcad#5217).
            #[serde(default)]
            plot_style: Option<String>,
            /// The entities' own values by the keys of their rows, as
            /// typed (entities of one kind; mitcad#5217).
            #[serde(default)]
            geometry: BTreeMap<String, String>,
        },
        "drafting_match_properties" => MatchProperties {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The entity whose properties are copied.
            source: Handle,
            /// The entities they are copied onto.
            handles: Vec<Handle>,
            /// Which: the general ones and the special ones (`text`,
            /// `dimension`, `hatch`, …, mitcad#5324); left out, the
            /// general ones.
            #[serde(default)]
            properties: Option<Vec<MatchProperty>>,
        },
        // Layer delete and merge, layer states and the all-layers tools
        // (mitcad#5224).
        "drafting_delete_layers" => DeleteLayers {
            drawing: String,
            /// The layers, by name or handle.
            layers: Vec<String>,
            /// What becomes of their entities when they have any: moved
            /// (to `to`) or erased.
            #[serde(default)]
            entities: Option<DeletedEntities>,
            /// The layer the entities move to, by name or handle; left
            /// out, layer 0.
            #[serde(default)]
            to: Option<String>,
        },
        "drafting_merge_layers" => MergeLayers {
            drawing: String,
            /// The layers merged away, by name or handle.
            layers: Vec<String>,
            /// The layer their entities move to, by name or handle.
            into: String,
        },
        "drafting_layer_state" => LayerStates {
            drawing: String,
            operation: StateOperation,
            /// The state, by name (any case); for import the file's states
            /// are `names`.
            #[serde(default)]
            name: Option<String>,
            /// Rename's new name.
            #[serde(default)]
            new_name: Option<String>,
            /// Save's and describe's description.
            #[serde(default)]
            description: Option<String>,
            /// Restore's properties; left out, those the state was saved
            /// with.
            #[serde(default)]
            properties: Option<Vec<StateProperty>>,
            /// Restore turns off the layers the state does not have.
            #[serde(default)]
            turn_off_others: bool,
            /// A model space viewport, by its view id: save keeps its
            /// frozen layers as the state's VP Freeze, restore gives them
            /// to it.
            #[serde(default)]
            view: Option<u32>,
            /// Import's drawing file (`.dxf` or `.dwg`), relative to `base`.
            #[serde(default)]
            path: Option<String>,
            /// The design's folder a relative path is against.
            #[serde(default)]
            base: Option<String>,
            /// Import's states of the file, by name; left out, all.
            #[serde(default)]
            names: Vec<String>,
        },
        "drafting_all_layers" => EveryLayer {
            drawing: String,
            /// Thaw, turn on or unlock every layer.
            operation: AllLayers,
        },
        // The drawing's variables set by name (mitcad#5543): what new
        // entities take, as the drawing panel's defaults set it.
        "drafting_set_variables" => SetVariables {
            drawing: String,
            /// Each variable by its name (`CECOLOR`, without `$`, any
            /// case) with its value typed as the command line's Variable
            /// takes it.
            variables: BTreeMap<String, String>,
        },
    }
}

/// What becomes of a deleted layer's entities (mitcad#5224).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeletedEntities {
    Move,
    Erase,
}

/// What `drafting_layer_state` does (mitcad#5224).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StateOperation {
    Save,
    Restore,
    Rename,
    Delete,
    Describe,
    Import,
}

/// The `drafting_layers` query: a drawing's layers, line types and line
/// display, with a model space viewport's own frozen layers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingLayersQuery {
    drawing: String,
    /// A model space viewport, by its view id.
    #[serde(default)]
    view: Option<u32>,
}

/// The `drafting_properties` query: the common properties of entities and
/// one entity's geometry.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPropertiesQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    #[serde(default)]
    handles: Vec<Handle>,
    /// The space's selection (the command line's) instead of `handles`
    /// (mitcad#5217).
    #[serde(default)]
    selected: bool,
}

/// A transparency as JSON gives it or as typed in the palette.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum TransparencyInput {
    Value(Transparency),
    Typed(String),
}

impl TransparencyInput {
    fn read(self) -> Result<Transparency, ApiError> {
        match self {
            TransparencyInput::Value(t) => Ok(t),
            TransparencyInput::Typed(text) => parse_transparency(&text).map_err(ApiError),
        }
    }
}

/// How many handles a `selected` answer lists at most; `count` gives
/// them all.
const LISTED: usize = 1000;

/// The handles of a space's selection (the command line's).
fn selected_handles<K: Kernel>(
    doc: &Document<K>,
    drawing: &str,
    sheet: Option<usize>,
) -> Result<Vec<Handle>, ApiError> {
    let drawing = doc.find_drawing(drawing)?;
    drafting_line::with_selection(doc, drawing, sheet, |line, _, _| {
        line.line.selection().handles().to_vec()
    })
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// A layer by name or handle.
fn layer_of(tables: &Tables, text: &str) -> Result<Handle, ApiError> {
    tables
        .layer_named(text)
        .ok_or_else(|| err(format!("the drawing has no layer {text}")))
}

/// A loaded line type by name or handle.
fn linetype_of(tables: &Tables, text: &str) -> Result<Handle, ApiError> {
    tables.linetype_named(text).ok_or_else(|| {
        err(format!(
            "the drawing has no line type {text}: load it first (drafting_load_linetype)"
        ))
    })
}

/// An entity's line type as typed: by layer, by block, or a loaded one.
fn linetype_ref(tables: &Tables, text: &str) -> Result<LinetypeRef, ApiError> {
    match text.to_lowercase().as_str() {
        "bylayer" | "by_layer" => Ok(LinetypeRef::ByLayer),
        "byblock" | "by_block" => Ok(LinetypeRef::ByBlock),
        _ => linetype_of(tables, text).map(LinetypeRef::Handle),
    }
}

/// A layer's own name for an undo label (the text given when the
/// drawing has no such layer: the edit is refused then).
fn layer_name(drawing: &Drawing, text: &str) -> String {
    drawing
        .drafting
        .get()
        .and_then(|d| {
            d.tables
                .layer_named(text)
                .and_then(|h| d.tables.layers.get(h))
        })
        .map_or_else(|| text.to_owned(), |l| l.name.clone())
}

/// What the undo label calls a space.
fn space_name(drawing: &Drawing, sheet: Option<usize>) -> String {
    match sheet.and_then(|si| drawing.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    }
}

/// How many entities a label names.
fn entities(n: usize) -> String {
    match n {
        1 => "an entity".to_owned(),
        n => format!("{n} entities"),
    }
}

/// Changes a drawing's drafting as one undo step: `edit` on a copy, its
/// result with `drawing` added.
fn change<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    label: impl FnOnce(&Drawing) -> String,
    edit: impl FnOnce(&mut Drawing) -> Result<Value, ApiError>,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let label = label(old);
    let mut changed = old.clone();
    let mut result = edit(&mut changed)?;
    doc.set_drawing(uid, label, changed)?;
    if let Value::Object(fields) = &mut result {
        fields.insert("drawing".to_owned(), json!(uid));
    }
    Ok(result)
}

/// The tables of a drawing to edit.
fn tables(drawing: &mut Drawing) -> Result<&mut Tables, ApiError> {
    Ok(drawing.drafting_mut().map_err(ApiError)?.tables_mut())
}

/// An entity of a space, refused when the space lacks it.
fn entity_in<'a>(
    drafting: &'a Drafting,
    id: &SpaceId,
    space: &str,
    handle: Handle,
) -> Result<&'a Entity, ApiError> {
    drafting
        .space(id)
        .and_then(|store| store.get(handle))
        .map(|e| &**e)
        .ok_or_else(|| err(format!("{space} has no entity {handle}")))
}

/// Refused when an entity is on a locked layer: its entities are not
/// edited.
fn unlocked(tables: &Tables, entity: &Entity) -> Result<(), ApiError> {
    match tables.layers.get(entity.common.layer) {
        Some(layer) if layer.locked => Err(err(format!(
            "entity {} is on the locked layer {}: unlock it first",
            entity.handle, layer.name
        ))),
        _ => Ok(()),
    }
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingLayerCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingLayerCommand::AddLayer {
            drawing,
            name,
            current,
        } => {
            let label_name = name.clone();
            change(
                doc,
                &drawing,
                |d| match &label_name {
                    Some(name) => format!("Add layer {name} to {}", d.name),
                    None => format!("Add a layer to {}", d.name),
                },
                |d| {
                    // Its handle past every annotation number, as a paper
                    // space item's.
                    let drafting = d.drafting_for_commands().map_err(ApiError)?;
                    let name = name.unwrap_or_else(|| free_layer_name(&drafting.tables));
                    let mut seed = drafting.seed;
                    let handle = drafting
                        .tables_mut()
                        .add_layer(&mut seed, &name)
                        .map_err(ApiError)?;
                    drafting.seed = seed;
                    if current {
                        drafting
                            .tables_mut()
                            .set_current_layer(handle)
                            .map_err(ApiError)?;
                    }
                    Ok(json!({"layer": handle.to_string(), "name": name}))
                },
            )
        }
        DraftingLayerCommand::EditLayer {
            drawing,
            layer,
            name,
            color,
            linetype,
            lineweight,
            on,
            frozen,
            locked,
            plot,
            description,
            current,
            transparency,
            plot_style,
        } => change(
            doc,
            &drawing,
            |d| format!("Edit layer {} of {}", layer_name(d, &layer), d.name),
            |d| {
                let t = tables(d)?;
                let handle = layer_of(t, &layer)?;
                let linetype = match &linetype {
                    Some(text) => Some(linetype_of(t, text)?),
                    None => None,
                };
                // A percent of transparency, 0 to 90; 0 is opaque, kept as none
                // (mitcad#5224, mitcad#5217).
                let alpha = match transparency {
                    None => None,
                    Some(p)
                        if p.is_finite() && (0.0..=f64::from(MAX_TRANSPARENCY)).contains(&p) =>
                    {
                        Some(alpha_of_percent(p.round() as u8))
                    }
                    Some(_) => {
                        return Err(err(format!(
                            "a layer's transparency is 0 to {MAX_TRANSPARENCY} percent"
                        )));
                    }
                };
                let edit = LayerEdit {
                    name,
                    color,
                    linetype,
                    lineweight,
                    alpha,
                    on,
                    frozen,
                    locked,
                    plot,
                    description,
                    current,
                };
                t.edit_layer(handle, &edit).map_err(ApiError)?;
                if let Some(style) = &plot_style {
                    set_layer_plot_style(d, handle, style)?;
                }
                Ok(json!({"layer": handle.to_string()}))
            },
        ),
        DraftingLayerCommand::CurrentLayer {
            drawing,
            layer,
            entity,
            sheet,
        } => change(
            doc,
            &drawing,
            |d| format!("Change the current layer of {}", d.name),
            |d| {
                let space = space_name(d, sheet);
                let id = d.space_id(sheet).map_err(ApiError)?;
                let drafting = d.drafting_mut().map_err(ApiError)?;
                let handle = match (&layer, entity) {
                    (Some(text), None) => layer_of(&drafting.tables, text)?,
                    (None, Some(h)) => entity_in(drafting, &id, &space, h)?.common.layer,
                    _ => {
                        return Err(err(
                            "drafting_current_layer takes a layer or an entity, one of them",
                        ));
                    }
                };
                drafting
                    .tables_mut()
                    .set_current_layer(handle)
                    .map_err(ApiError)?;
                Ok(json!({"layer": handle.to_string()}))
            },
        ),
        DraftingLayerCommand::IsolateLayers {
            drawing,
            layers,
            handles,
            sheet,
        } => change(
            doc,
            &drawing,
            |d| format!("Isolate layers of {}", d.name),
            |d| {
                let space = space_name(d, sheet);
                let id = d.space_id(sheet).map_err(ApiError)?;
                let drafting = d.drafting_mut().map_err(ApiError)?;
                let mut wanted: Vec<Handle> = layers
                    .iter()
                    .map(|text| layer_of(&drafting.tables, text))
                    .collect::<Result<_, _>>()?;
                let mut picked = Vec::with_capacity(handles.len());
                for h in &handles {
                    picked.push(entity_in(drafting, &id, &space, *h)?);
                }
                for h in layers_of(picked) {
                    if !wanted.contains(&h) {
                        wanted.push(h);
                    }
                }
                drafting
                    .tables_mut()
                    .isolate_layers(&wanted)
                    .map_err(ApiError)?;
                let isolated: Vec<String> = wanted.iter().map(Handle::to_string).collect();
                Ok(json!({"layers": isolated}))
            },
        ),
        DraftingLayerCommand::UnisolateLayers { drawing } => change(
            doc,
            &drawing,
            |d| format!("Unisolate layers of {}", d.name),
            |d| {
                tables(d)?.unisolate_layers().map_err(ApiError)?;
                Ok(json!({}))
            },
        ),
        DraftingLayerCommand::LayerPrevious { drawing } => change(
            doc,
            &drawing,
            |d| format!("Layer Previous in {}", d.name),
            |d| {
                let t = tables(d)?;
                t.layer_previous().map_err(ApiError)?;
                Ok(json!({"previous": t.layer_history_len()}))
            },
        ),
        DraftingLayerCommand::MatchLayer {
            drawing,
            sheet,
            handles,
            layer,
            entity,
        } => {
            let n = handles.len();
            change(
                doc,
                &drawing,
                |d| {
                    format!(
                        "Change the layer of {} of {} of {}",
                        entities(n),
                        space_name(d, sheet),
                        d.name
                    )
                },
                |d| {
                    if handles.is_empty() {
                        return Err(err("drafting_match_layer needs handles"));
                    }
                    let space = space_name(d, sheet);
                    let id = d.space_id(sheet).map_err(ApiError)?;
                    let drafting = d.drafting_mut().map_err(ApiError)?;
                    let target = match (&layer, entity) {
                        (Some(text), None) => layer_of(&drafting.tables, text)?,
                        (None, Some(h)) => entity_in(drafting, &id, &space, h)?.common.layer,
                        _ => {
                            return Err(err(
                                "drafting_match_layer takes a layer or an entity, one of them",
                            ));
                        }
                    };
                    for h in &handles {
                        unlocked(&drafting.tables, entity_in(drafting, &id, &space, *h)?)?;
                    }
                    let Some(store) = drafting.space_mut(&id) else {
                        return Err(err(format!("{space} has no entities")));
                    };
                    store.modify_many(&handles, |e| e.common.layer = target);
                    Ok(json!({"layer": target.to_string(), "handles": handles}))
                },
            )
        }
        DraftingLayerCommand::LoadLinetype { drawing, names } => change(
            doc,
            &drawing,
            |d| format!("Load line types into {}", d.name),
            |d| {
                if names.is_empty() {
                    return Err(err("drafting_load_linetype needs names"));
                }
                let drafting = d.drafting_for_commands().map_err(ApiError)?;
                let measurement = drafting.header.measurement;
                let mut seed = drafting.seed;
                let mut loaded = Vec::with_capacity(names.len());
                for name in &names {
                    let handle = drafting
                        .tables_mut()
                        .load_linetype(&mut seed, name, measurement)
                        .ok_or_else(|| {
                            err(format!("the drawing's line type library has no {name}"))
                        })?;
                    loaded.push(handle.to_string());
                }
                drafting.seed = seed;
                Ok(json!({"linetypes": loaded}))
            },
        ),
        DraftingLayerCommand::LineDisplay {
            drawing,
            ltscale,
            celtscale,
            lineweights_shown,
        } => change(
            doc,
            &drawing,
            |d| format!("Change the line display of {}", d.name),
            |d| {
                for scale in [ltscale, celtscale].into_iter().flatten() {
                    if !(scale.is_finite() && scale > 0.0) {
                        return Err(err("a line type scale is a number more than 0"));
                    }
                }
                let header = d.drafting_mut().map_err(ApiError)?.header_mut();
                if let Some(scale) = ltscale {
                    header.ltscale = scale;
                }
                if let Some(scale) = celtscale {
                    header.celtscale = scale;
                }
                if let Some(shown) = lineweights_shown {
                    header.lwdisplay = shown;
                }
                Ok(json!({
                    "ltscale": header.ltscale,
                    "celtscale": header.celtscale,
                    "lineweights_shown": header.lwdisplay,
                }))
            },
        ),
        DraftingLayerCommand::ViewportLayers {
            drawing,
            view,
            freeze,
            thaw,
        } => change(
            doc,
            &drawing,
            |d| match d.model_space_number(view) {
                Some(n) => format!("Change the layers of Model Space View {n} of {}", d.name),
                None => format!("Change the layers of view {view} of {}", d.name),
            },
            |d| viewport_layers(d, view, &freeze, &thaw),
        ),
        DraftingLayerCommand::SetProperties {
            drawing,
            sheet,
            handles,
            selected,
            layer,
            color,
            linetype,
            lineweight,
            linetype_scale,
            transparency,
            plot_style,
            geometry: values,
        } => {
            let handles = if selected {
                if !handles.is_empty() {
                    return Err(err(
                        "drafting_set_properties takes handles or the selection, one of them",
                    ));
                }
                selected_handles(doc, &drawing, sheet)?
            } else {
                handles
            };
            let transparency = transparency.map(TransparencyInput::read).transpose()?;
            // A block reference's dynamic properties are set after the
            // other values: they change the block it shows.
            let (dynamic, values): (BTreeMap<String, String>, BTreeMap<String, String>) = values
                .into_iter()
                .partition(|(k, _)| k.starts_with(DYNAMIC));
            let n = handles.len();
            change(
                doc,
                &drawing,
                |d| {
                    format!(
                        "Change the properties of {} of {} of {}",
                        entities(n),
                        space_name(d, sheet),
                        d.name
                    )
                },
                |d| {
                    if handles.is_empty() {
                        return Err(err(if selected {
                            "nothing is selected to change"
                        } else {
                            "drafting_set_properties needs handles"
                        }));
                    }
                    let units = if sheet.is_some() {
                        DrawingUnits::default()
                    } else {
                        d.drafting.units()
                    };
                    let space = space_name(d, sheet);
                    let id = d.space_id(sheet).map_err(ApiError)?;
                    let drafting = d.drafting_mut().map_err(ApiError)?;
                    let plot_style = match &plot_style {
                        None => None,
                        Some(_) if color_dependent(&drafting.header) => {
                            return Err(err(
                                "the drawing plots with color-dependent plot styles: its entities have no plot style of their own",
                            ));
                        }
                        Some(text) => Some(
                            parse_plot_style(&plot_style_names(drafting), text)
                                .map_err(ApiError)?,
                        ),
                    };
                    let mut changed = Vec::with_capacity(handles.len());
                    {
                        let read: &Drafting = drafting;
                        let t = &read.tables;
                        let property = PropertyChange {
                            layer: layer.as_deref().map(|l| layer_of(t, l)).transpose()?,
                            color,
                            linetype: linetype
                                .as_deref()
                                .map(|l| linetype_ref(t, l))
                                .transpose()?,
                            lineweight,
                            linetype_scale,
                            transparency,
                            plot_style,
                        };
                        property.check(t).map_err(ApiError)?;
                        if property.is_empty() && values.is_empty() && dynamic.is_empty() {
                            return Err(err("drafting_set_properties sets nothing"));
                        }
                        // The kinds first: a row another kind lacks is
                        // refused for the mix, not for one entity of it.
                        if !values.is_empty() || !dynamic.is_empty() {
                            let mut kind: Option<&str> = None;
                            for h in &handles {
                                let name = entity_in(read, &id, &space, *h)?.kind.dxf_name();
                                if kind.is_some_and(|k| k != name) {
                                    return Err(err(
                                        "the rows of a kind are set on entities of one kind at a time",
                                    ));
                                }
                                kind = Some(name);
                            }
                        }
                        for h in &handles {
                            let was = entity_in(read, &id, &space, *h)?;
                            unlocked(t, was)?;
                            let mut entity = was.clone();
                            property.apply(&mut entity.common);
                            for (key, text) in &values {
                                palette::set_row(read, &id, &mut entity, key, text, &units)
                                    .map_err(ApiError)?;
                            }
                            changed.push(entity);
                        }
                    }
                    for mut entity in changed {
                        drafting.place(&mut entity);
                        if let Some(store) = drafting.space_mut(&id) {
                            store.replace(entity);
                        }
                    }
                    for h in &handles {
                        for (key, text) in &dynamic {
                            let parameter = &key[DYNAMIC.len()..];
                            palette::set_dynamic_row(drafting, &id, *h, parameter, text, &units)
                                .map_err(ApiError)?;
                        }
                    }
                    Ok(
                        json!({"handles": handles.iter().take(LISTED).collect::<Vec<_>>(),
                              "count": handles.len()}),
                    )
                },
            )
        }
        DraftingLayerCommand::MatchProperties {
            drawing,
            sheet,
            source,
            handles,
            properties,
        } => {
            let n = handles.len();
            change(
                doc,
                &drawing,
                |d| {
                    format!(
                        "Match the properties of {} of {} of {}",
                        entities(n),
                        space_name(d, sheet),
                        d.name
                    )
                },
                |d| {
                    if handles.is_empty() {
                        return Err(err("drafting_match_properties needs handles"));
                    }
                    let which = properties.unwrap_or_else(|| MatchProperty::ALL.to_vec());
                    let space = space_name(d, sheet);
                    let id = d.space_id(sheet).map_err(ApiError)?;
                    let drafting = d.drafting_mut().map_err(ApiError)?;
                    // The special properties too, as the command line's
                    // Match Properties copies them (mitcad#5324): each
                    // between entities of the kinds that have it.
                    let read: &Drafting = drafting;
                    let from = entity_in(read, &id, &space, source)?;
                    let mut changed = Vec::with_capacity(handles.len());
                    let mut taken = vec![false; which.len()];
                    for h in &handles {
                        let was = entity_in(read, &id, &space, *h)?;
                        unlocked(&read.tables, was)?;
                        for (property, took) in which.iter().zip(taken.iter_mut()) {
                            *took |= copies(*property, &from.kind, &was.kind);
                        }
                        let mut entity = was.clone();
                        match_entity(from, &mut entity, &which, &read.tables);
                        changed.push(entity);
                    }
                    // Named special properties no entity took: said, not
                    // passed over in silence.
                    let not_copied: Vec<&str> = which
                        .iter()
                        .zip(&taken)
                        .filter(|(_, took)| !**took)
                        .map(|(property, _)| property.id())
                        .collect();
                    let Some(store) = drafting.space_mut(&id) else {
                        return Err(err(format!("{space} has no entities")));
                    };
                    for entity in changed {
                        store.replace(entity);
                    }
                    let mut answer = json!({"handles": handles});
                    if !not_copied.is_empty() {
                        answer["not_copied"] = json!(not_copied);
                    }
                    Ok(answer)
                },
            )
        }
        DraftingLayerCommand::DeleteLayers {
            drawing,
            layers,
            entities,
            to,
        } => {
            let label_layers = layers.clone();
            change(
                doc,
                &drawing,
                |d| match label_layers.as_slice() {
                    [one] => format!("Delete layer {} of {}", layer_name(d, one), d.name),
                    more => format!("Delete {} layers of {}", more.len(), d.name),
                },
                |d| delete(d, &layers, entities, to.as_deref()),
            )
        }
        DraftingLayerCommand::MergeLayers {
            drawing,
            layers,
            into,
        } => change(
            doc,
            &drawing,
            |d| format!("Merge layers into {} of {}", layer_name(d, &into), d.name),
            |d| merge(d, &layers, &into),
        ),
        DraftingLayerCommand::LayerStates {
            drawing,
            operation,
            name,
            new_name,
            description,
            properties,
            turn_off_others,
            view,
            path,
            base,
            names,
        } => {
            let state = StateRequest {
                operation,
                name,
                new_name,
                description,
                properties,
                turn_off_others,
                view,
                path,
                base,
                names,
            };
            change(
                doc,
                &drawing,
                |d| state.label(&d.name),
                |d| layer_state_run(d, &state),
            )
        }
        DraftingLayerCommand::EveryLayer { drawing, operation } => change(
            doc,
            &drawing,
            |d| {
                let what = match operation {
                    AllLayers::Thaw => "Thaw all layers",
                    AllLayers::On => "Turn all layers on",
                    AllLayers::Unlock => "Unlock all layers",
                };
                format!("{what} of {}", d.name)
            },
            |d| {
                let changed = tables(d)?.all_layers(operation);
                let names: Vec<String> = changed.changed.iter().map(Handle::to_string).collect();
                Ok(json!({"layers": names}))
            },
        ),
        DraftingLayerCommand::SetVariables { drawing, variables } => {
            let names: Vec<String> = variables
                .keys()
                .map(|n| drafting_variables::shown_name(n))
                .collect();
            change(
                doc,
                &drawing,
                |d| match names.as_slice() {
                    [one] => format!("Set {one} of {}", d.name),
                    _ => format!("Set the variables of {}", d.name),
                },
                |d| {
                    if variables.is_empty() {
                        return Err(err("drafting_set_variables takes a variable at least"));
                    }
                    // Each checked as the command line's Variable checks
                    // it; a refusal leaves every one as it was.
                    let drafting = d.drafting_for_commands().map_err(ApiError)?;
                    for (name, typed) in &variables {
                        drafting_variables::set(drafting, name, typed).map_err(ApiError)?;
                    }
                    let values: serde_json::Map<String, Value> = names
                        .iter()
                        .map(|n| (n.clone(), json!(drafting_variables::value(drafting, n))))
                        .collect();
                    Ok(json!({"variables": values}))
                },
            )
        }
    }
}

/// The variables of what new entities take (mitcad#5543), as
/// `drafting_layers` gives them: the drawing panel's defaults.
const NEW_ENTITY_VARIABLES: [&str; 10] = [
    "CLAYER",
    "CECOLOR",
    "CELTYPE",
    "CELTSCALE",
    "CELWEIGHT",
    "CETRANSPARENCY",
    "TEXTSTYLE",
    "TEXTSIZE",
    "DIMSTYLE",
    "CPLOTSTYLE",
];

/// The layers frozen in a model space viewport, by its view id; none
/// without one (mitcad#5224: what a layer state saved there keeps).
pub(crate) fn frozen_in_view(drawing: &Drawing, view: Option<u32>) -> Vec<Handle> {
    view.and_then(|v| drawing.find_view(v))
        .and_then(|(_, v)| v.subject.as_ref().and_then(Subject::model_space))
        .map(|(_, _, frozen)| frozen.to_vec())
        .unwrap_or_default()
}

/// Freezes and thaws layers in a model space viewport, as a layer command
/// of the command line asks (mitcad#5224: Layer Freeze there, a layer
/// state's VP Freeze); whether it changed.
pub(crate) fn freeze_in_viewport(
    drawing: &mut Drawing,
    view: u32,
    layers: &mitcad_model::drafting::command::ViewportLayers,
) -> bool {
    let Ok(frozen) = view_frozen(drawing, view) else {
        return false;
    };
    let was = frozen.clone();
    for h in &layers.freeze {
        if !frozen.contains(h) {
            frozen.push(*h);
        }
    }
    frozen.retain(|h| !layers.thaw.contains(h));
    *frozen != was
}

/// The model space viewports' frozen layers of a drawing forget the layers
/// its drafting no longer has (mitcad#5224: deleted or merged away).
pub(crate) fn forget_in_views(drawing: &mut Drawing) {
    let Some(d) = drawing.drafting.get() else {
        return;
    };
    let known: BTreeSet<Handle> = d.tables.layers.handles().collect();
    // Sheet by sheet: a sheet whose viewports freeze no forgotten layer
    // stays the pointer it was (mitcad#4828, mitcad#5370).
    drawing.change_sheets(|sheet| {
        let mut changed = false;
        for view in &mut sheet.views {
            if let Some(Subject::ModelSpace { frozen_layers, .. }) = &mut view.subject {
                let was = frozen_layers.len();
                frozen_layers.retain(|h| known.contains(h));
                changed |= frozen_layers.len() != was;
            }
        }
        changed
    });
}

/// The layers named, each by name or handle.
fn layers_of_text(tables: &Tables, layers: &[String]) -> Result<Vec<Handle>, ApiError> {
    layers.iter().map(|text| layer_of(tables, text)).collect()
}

/// Runs `drafting_delete_layers` on a copy of the drawing.
fn delete(
    drawing: &mut Drawing,
    layers: &[String],
    entities: Option<DeletedEntities>,
    to: Option<&str>,
) -> Result<Value, ApiError> {
    if layers.is_empty() {
        return Err(err("drafting_delete_layers needs layers"));
    }
    let drafting = drawing.drafting_mut().map_err(ApiError)?;
    let handles = layers_of_text(&drafting.tables, layers)?;
    let what = match entities {
        None => None,
        Some(DeletedEntities::Erase) => Some(LayerEntities::Erase),
        Some(DeletedEntities::Move) => Some(LayerEntities::MoveTo(layer_of(
            &drafting.tables,
            to.unwrap_or("0"),
        )?)),
    };
    if to.is_some() && entities != Some(DeletedEntities::Move) {
        return Err(err("a target layer (to) is given with entities: move"));
    }
    let removed = delete_layers(drafting, &handles, what).map_err(ApiError)?;
    let note = removed.deleted_note(what, &drafting.tables);
    forget_in_views(drawing);
    Ok(json!({
        "layers": removed.layers,
        "entities": removed.entities,
        "message": note,
    }))
}

/// Runs `drafting_merge_layers` on a copy of the drawing.
fn merge(drawing: &mut Drawing, layers: &[String], into: &str) -> Result<Value, ApiError> {
    if layers.is_empty() {
        return Err(err("drafting_merge_layers needs layers"));
    }
    let drafting = drawing.drafting_mut().map_err(ApiError)?;
    let handles = layers_of_text(&drafting.tables, layers)?;
    let target = layer_of(&drafting.tables, into)?;
    let removed = merge_layers(drafting, &handles, target).map_err(ApiError)?;
    let note = removed.merged_note(target, &drafting.tables);
    forget_in_views(drawing);
    Ok(json!({
        "layers": removed.layers,
        "into": target.to_string(),
        "entities": removed.entities,
        "current": removed.current_moved,
        "message": note,
    }))
}

/// The fields of `drafting_layer_state`.
struct StateRequest {
    operation: StateOperation,
    name: Option<String>,
    new_name: Option<String>,
    description: Option<String>,
    properties: Option<Vec<StateProperty>>,
    turn_off_others: bool,
    view: Option<u32>,
    path: Option<String>,
    base: Option<String>,
    names: Vec<String>,
}

impl StateRequest {
    /// Its undo label.
    fn label(&self, drawing: &str) -> String {
        let name = self.name.as_deref().unwrap_or_default();
        match self.operation {
            StateOperation::Save => format!("Save layer state {name} of {drawing}"),
            StateOperation::Restore => format!("Restore layer state {name} of {drawing}"),
            StateOperation::Rename => format!("Rename layer state {name} of {drawing}"),
            StateOperation::Delete => format!("Delete layer state {name} of {drawing}"),
            StateOperation::Describe => format!("Describe layer state {name} of {drawing}"),
            StateOperation::Import => format!("Import layer states into {drawing}"),
        }
    }

    /// The state's name, refused when left out.
    fn named(&self) -> Result<&str, ApiError> {
        self.name
            .as_deref()
            .ok_or_else(|| err("drafting_layer_state needs the state's name"))
    }
}

/// A model space viewport's frozen layers, by its view id.
fn view_frozen(drawing: &mut Drawing, view: u32) -> Result<&mut Vec<Handle>, ApiError> {
    let (si, _) = drawing
        .find_view(view)
        .ok_or_else(|| err(format!("the drawing has no view {view}")))?;
    let sheet = &mut drawing.sheets[si];
    let Some(index) = sheet.view_index(view) else {
        return Err(err(format!("the drawing has no view {view}")));
    };
    match &mut sheet.views[index].subject {
        Some(Subject::ModelSpace { frozen_layers, .. }) => Ok(frozen_layers),
        _ => Err(err(format!("view {view} is no model space viewport"))),
    }
}

/// Runs `drafting_layer_state` on a copy of the drawing.
fn layer_state_run(drawing: &mut Drawing, request: &StateRequest) -> Result<Value, ApiError> {
    let vp_frozen = match request.view {
        Some(view) => view_frozen(drawing, view)?.clone(),
        None => Vec::new(),
    };
    match request.operation {
        StateOperation::Save => {
            let name = request.named()?;
            let drafting = drawing.drafting_for_commands().map_err(ApiError)?;
            let description = request.description.as_deref().unwrap_or_default();
            let handle =
                save_layer_state(drafting, name, description, &vp_frozen).map_err(ApiError)?;
            Ok(json!({"state": name, "handle": handle.to_string()}))
        }
        StateOperation::Restore => {
            let name = request.named()?;
            let mask = request.properties.as_deref().map(StateProperty::mask);
            let drafting = drawing.drafting_mut().map_err(ApiError)?;
            let restored = restore_layer_state(drafting, name, mask, request.turn_off_others)
                .map_err(ApiError)?;
            let note = restored.note(name);
            if let Some(view) = request.view {
                let frozen = view_frozen(drawing, view)?;
                for h in &restored.vp_frozen {
                    if !frozen.contains(h) {
                        frozen.push(*h);
                    }
                }
                frozen.retain(|h| !restored.vp_thawed.contains(h));
            }
            Ok(json!({
                "state": name,
                "layers": restored.layers,
                "turned_off": restored.turned_off,
                "message": note,
            }))
        }
        StateOperation::Rename => {
            let name = request.named()?;
            let Some(new_name) = request.new_name.as_deref() else {
                return Err(err("renaming a layer state needs new_name"));
            };
            let drafting = drawing.drafting_mut().map_err(ApiError)?;
            rename_layer_state(drafting, name, new_name).map_err(ApiError)?;
            Ok(json!({"state": new_name}))
        }
        StateOperation::Delete => {
            let name = request.named()?;
            let drafting = drawing.drafting_mut().map_err(ApiError)?;
            delete_layer_state(drafting, name).map_err(ApiError)?;
            Ok(json!({"state": name}))
        }
        StateOperation::Describe => {
            let name = request.named()?;
            let Some(description) = request.description.as_deref() else {
                return Err(err("describing a layer state needs description"));
            };
            let drafting = drawing.drafting_mut().map_err(ApiError)?;
            describe_layer_state(drafting, name, description).map_err(ApiError)?;
            Ok(json!({"state": name}))
        }
        StateOperation::Import => {
            let Some(path) = request.path.as_deref() else {
                return Err(err("importing layer states needs the drawing file's path"));
            };
            let base = request
                .base
                .as_deref()
                .map(|b| std::path::absolute(b).unwrap_or_else(|_| b.into()));
            let file = xref::resolved(path, base.as_deref());
            if !xref::is_drawing_file(&file) {
                return Err(err(format!("no .dxf or .dwg drawing file is at {path}")));
            }
            let (source, _) = xref::read_drawing(&file).map_err(ApiError)?;
            let drafting = drawing.drafting_for_commands().map_err(ApiError)?;
            let imported =
                import_layer_states(drafting, &source, &request.names).map_err(ApiError)?;
            Ok(json!({
                "states": imported.states,
                "replaced": imported.replaced,
                "layers_left_out": imported.layers_left_out,
                "message": imported.note(),
            }))
        }
    }
}

/// A saved layer state's JSON for `drafting_layers`.
fn state_json(state: &SavedState) -> Value {
    let properties: Vec<&str> = state.properties().iter().map(|p| p.id()).collect();
    json!({
        "name": state.name,
        "description": state.description,
        "current": state.current,
        "properties": properties,
        "layers": state.layers.len(),
    })
}

/// Freezes and thaws layers in a model space viewport only.
fn viewport_layers(
    drawing: &mut Drawing,
    view: u32,
    freeze: &[String],
    thaw: &[String],
) -> Result<Value, ApiError> {
    if freeze.is_empty() && thaw.is_empty() {
        return Err(err(
            "drafting_viewport_layers needs layers to freeze or thaw",
        ));
    }
    let (si, _) = drawing
        .find_view(view)
        .ok_or_else(|| err(format!("the drawing has no view {view}")))?;
    let tables = &drawing.drafting_mut().map_err(ApiError)?.tables;
    let freeze: Vec<Handle> = freeze
        .iter()
        .map(|text| layer_of(tables, text))
        .collect::<Result<_, _>>()?;
    let thaw: Vec<Handle> = thaw
        .iter()
        .map(|text| layer_of(tables, text))
        .collect::<Result<_, _>>()?;
    let sheet = &mut drawing.sheets[si];
    let Some(index) = sheet.view_index(view) else {
        return Err(err(format!("the drawing has no view {view}")));
    };
    let Some(Subject::ModelSpace {
        window,
        scale,
        frozen_layers,
        ..
    }) = &mut sheet.views[index].subject
    else {
        return Err(err(format!("view {view} is no model space viewport")));
    };
    for h in freeze {
        if !frozen_layers.contains(&h) {
            frozen_layers.push(h);
        }
    }
    frozen_layers.retain(|h| !thaw.contains(h));
    check_viewport(window, *scale, frozen_layers).map_err(ApiError)?;
    let frozen: Vec<String> = frozen_layers.iter().map(Handle::to_string).collect();
    Ok(json!({"view": view, "frozen_layers": frozen}))
}

/// Sets a layer's named plot style (mitcad#5225): a name of the drawing's
/// (added to its names when it lacks it), or none for an empty one;
/// refused, in words, in a color-dependent drawing.
fn set_layer_plot_style(d: &mut Drawing, layer: Handle, style: &str) -> Result<(), ApiError> {
    let drafting = d.drafting_mut().map_err(ApiError)?;
    let style = style.trim();
    let handle = if style.is_empty() {
        Handle::NONE
    } else {
        if color_dependent(&drafting.header) {
            return Err(err(
                "The drawing uses color-dependent plot styles: a layer plots by its color. \
                 Convert the drawing to named plot styles first.",
            ));
        }
        let name = new_style_name(style).map_err(ApiError)?;
        ensure_style(drafting, &name)
    };
    if let Some(l) = drafting.tables_mut().layers.get_mut(layer) {
        l.plot_style = handle;
    }
    Ok(())
}

/// A layer's JSON for the list; `names` the drawing's named plot styles by
/// their handles (mitcad#5225).
fn layer_json(
    tables: &Tables,
    layer: &mitcad_model::drafting::Layer,
    viewport: Option<&[Handle]>,
    names: &HashMap<Handle, String>,
) -> Value {
    let mut out = json!({
        "handle": layer.handle.to_string(),
        "name": layer.name,
        "color": layer.color,
        "color_name": color_name(layer.color),
        "rgb": color_hex(layer.color),
        "linetype": linetype_name(tables, LinetypeRef::Handle(layer.linetype)),
        "lineweight": layer.lineweight,
        "lineweight_name": lineweight_name(layer.lineweight),
        "on": !layer.off,
        "frozen": layer.frozen,
        "locked": layer.locked,
        "plot": layer.plot,
        "description": layer.description,
        "current": tables.current_layer == layer.handle,
        "transparency": percent_of_alpha(layer.alpha),
        "plot_style": names.get(&layer.plot_style).cloned().unwrap_or_default(),
    });
    if let Some(frozen) = viewport {
        out["viewport_frozen"] = json!(frozen.contains(&layer.handle));
    }
    out
}

/// Runs `drafting_layers`: the drawing's layers (sorted by name), line
/// types, the library's other line types, the standard line weights, the
/// current layer, isolation and layer previous, the line display; with
/// `view`, each layer's freeze in that viewport.
pub(crate) fn layers<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingLayersQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let viewport = match query.view {
        None => None,
        Some(view) => {
            let (_, v) = drawing
                .find_view(view)
                .ok_or_else(|| err(format!("the drawing has no view {view}")))?;
            match v.subject.as_ref().and_then(Subject::model_space) {
                Some((_, _, frozen)) => Some(frozen.to_vec()),
                None => return Err(err(format!("view {view} is no model space viewport"))),
            }
        }
    };
    // A drawing without drafting yet shows a new one's tables (made when
    // first edited, with layer 0 and the same line types).
    let fresh;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            fresh = Drafting::new();
            &fresh
        }
    };
    let tables = &drafting.tables;
    let names = plot_style_names(drafting);
    let mut layers: Vec<_> = tables.layers.iter().collect();
    layers.sort_by_key(|l| (l.name != "0", l.name.to_lowercase()));
    // How many entities each layer has, in every space and block
    // (mitcad#5224: what Delete Layer asks about).
    let mut used: BTreeMap<Handle, usize> = BTreeMap::new();
    let spaces = std::iter::once(&drafting.model)
        .chain(drafting.papers.values())
        .chain(tables.blocks.iter().map(|b| &b.entities));
    for store in spaces {
        for e in store.iter() {
            *used.entry(e.common.layer).or_default() += 1;
        }
    }
    let layers: Vec<Value> = layers
        .into_iter()
        .map(|l| {
            let mut out = layer_json(tables, l, viewport.as_deref(), &names);
            out["entities"] = json!(used.get(&l.handle).copied().unwrap_or(0));
            out
        })
        .collect();
    let mut linetypes: Vec<_> = tables.linetypes.iter().collect();
    linetypes.sort_by_key(|l| l.name.to_lowercase());
    let linetypes: Vec<Value> = linetypes
        .into_iter()
        .map(|l| {
            json!({
                "handle": l.handle.to_string(),
                "name": l.name,
                "description": l.description,
                "pattern": l.pattern,
                "elements": linetype_elements_json(tables, &l.elements),
            })
        })
        .collect();
    let library: Vec<&str> = linetype_library(drafting.header.measurement)
        .iter()
        .map(|(name, ..)| *name)
        .filter(|name| tables.linetypes.by_name(name).is_none())
        .collect();
    let mut weights = vec![json!(Lineweight::Default)];
    weights.extend(
        STANDARD_LINEWEIGHTS
            .iter()
            .map(|w| json!(Lineweight::Hundredths(*w))),
    );
    let current = tables
        .layers
        .get(tables.current_layer)
        .map(|l| l.name.clone());
    Ok(json!({
        "drawing": drawing.uid,
        "layers": layers,
        "current": current,
        "isolated": tables.is_isolated(),
        "previous": tables.layer_history_len(),
        "linetypes": linetypes,
        "library": library,
        "lineweights": weights,
        "ltscale": drafting.header.ltscale,
        "celtscale": drafting.header.celtscale,
        "lineweights_shown": drafting.header.lwdisplay,
        "states": layer_states(drafting).iter().map(state_json).collect::<Vec<_>>(),
        "color_dependent": color_dependent(&drafting.header),
        "variables": new_entity_variables(drafting),
        "new_rgb": color_hex(resolve_new_color(drafting)),
        // The current color as an entity's `color` is (256 by layer, 0 by
        // block, an index or "#rrggbb"), for the panel's Color choice.
        "new_color": drafting_variables::current_color(drafting),
    }))
}

/// What new entities take (mitcad#5543): each of
/// [`NEW_ENTITY_VARIABLES`] by its name with its value as the command
/// line's Variable shows it.
fn new_entity_variables(drafting: &Drafting) -> Value {
    let out: serde_json::Map<String, Value> = NEW_ENTITY_VARIABLES
        .iter()
        .map(|n| (n.to_string(), json!(drafting_variables::value(drafting, n))))
        .collect();
    Value::Object(out)
}

/// The color a new entity is drawn in: the current color, or by layer the
/// current layer's.
fn resolve_new_color(drafting: &Drafting) -> Color {
    match drafting_variables::current_color(drafting) {
        Color::ByLayer | Color::ByBlock => drafting
            .tables
            .layers
            .get(drafting.tables.current_layer)
            .map_or(Color::Index(7), |l| l.color),
        color => color,
    }
}

/// Runs `drafting_properties`: the entities' common properties (null where
/// they differ) with their names, the layer by name, their type when they
/// share one, and one entity's geometry rows and its properties as drawn.
pub(crate) fn properties<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPropertiesQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    drawing.space_id(query.sheet).map_err(ApiError)?;
    let selection;
    let asked: &[Handle] = if query.selected {
        selection = selected_handles(doc, &query.drawing, query.sheet)?;
        &selection
    } else {
        &query.handles
    };
    let (Some(store), Some(drafting)) = (drawing.space(query.sheet), drawing.drafting.get()) else {
        return Ok(json!({"drawing": drawing.uid, "count": 0}));
    };
    let found: Vec<&Entity> = asked
        .iter()
        .filter_map(|h| store.get(*h))
        .map(|e| &**e)
        .collect();
    let Some(common) = common_properties(found.iter().copied()) else {
        return Ok(json!({"drawing": drawing.uid, "count": 0}));
    };
    let tables = &drafting.tables;
    // How many of each type, summed: a selection of one type has that
    // type's rows.
    let mut types: BTreeMap<&str, usize> = BTreeMap::new();
    for e in &found {
        *types.entry(e.kind.dxf_name()).or_default() += 1;
    }
    let kind = match types.keys().collect::<Vec<_>>().as_slice() {
        [one] => Some(**one),
        _ => None,
    };
    let listed = if query.selected { LISTED } else { found.len() };
    let mut out = json!({
        "drawing": drawing.uid,
        "count": found.len(),
        "handles": found.iter().take(listed).map(|e| e.handle.to_string()).collect::<Vec<_>>(),
        "type": kind,
        // Each type's name as Quick Select shows it (mitcad#5543: the
        // Properties section's type filter).
        "types": types
            .iter()
            .map(|(t, n)| json!({"type": t, "name": type_name(t), "count": n}))
            .collect::<Vec<_>>(),
        "layer": common.layer.and_then(|h| tables.layers.get(h)).map(|l| l.name.clone()),
        "color": common.color,
        "color_name": common.color.map(color_name),
        "linetype": common.linetype.map(|l| linetype_name(tables, l)),
        "lineweight": common.lineweight,
        "lineweight_name": common.lineweight.map(lineweight_name),
        "linetype_scale": common.linetype_scale,
        "transparency": common.transparency,
        "transparency_name": common.transparency.map(transparency_shown),
        "named_plot_styles": !color_dependent(&drafting.header),
        "locked": found.iter().any(|e| tables.layers.get(e.common.layer).is_some_and(|l| l.locked)),
    });
    if !color_dependent(&drafting.header) {
        let names = plot_style_names(drafting);
        out["plot_style"] = json!(common.plot_style.map(|p| plot_style_shown(&names, p)));
        out["plot_styles"] = json!(plot_style_choices(&names));
    }
    let units = if query.sheet.is_some() {
        DrawingUnits::default()
    } else {
        drawing.drafting.units()
    };
    if kind.is_some() {
        let dynamic = found.len() <= DYNAMIC_LIMIT;
        out["rows"] = json!(selection_rows(
            drafting,
            found.iter().copied(),
            &units,
            dynamic
        ));
    }
    if let [one] = found.as_slice() {
        let drawn = resolve(&one.common, tables, None);
        out["handle"] = json!(one.handle.to_string());
        out["geometry"] = json!(geometry(one, &units));
        out["drawn"] = json!({
            "rgb": color_hex(drawn.color),
            "linetype": linetype_name(tables, LinetypeRef::Handle(drawn.linetype)),
            "lineweight_name": lineweight_name(drawn.lineweight),
        });
    }
    Ok(out)
}

/// A complex line type's shapes and texts (mitcad#4903, mitcad#5015) for
/// `drafting_layers`: each its pattern entry (`dash`), `kind` (`shape`
/// with its `shape` number, or `text` with its `text`), `style` (a text
/// style's name; a shape's or a missing style's file), `font`, `scale`,
/// `rotation` (radians), `absolute` and `offset` (along and across the
/// line).
fn linetype_elements_json(tables: &Tables, elements: &[LinetypeElement]) -> Vec<Value> {
    elements
        .iter()
        .map(|e| {
            let style = tables
                .text_styles
                .get(e.style)
                .map_or_else(|| e.font.clone(), |s| s.name.clone());
            let mut out = json!({
                "dash": e.dash,
                "style": style,
                "font": e.font,
                "scale": e.scale,
                "rotation": e.rotation,
                "absolute": e.absolute,
                "offset": e.offset,
            });
            match &e.mark {
                LinetypeMark::Shape { code } => {
                    out["kind"] = json!("shape");
                    out["shape"] = json!(code);
                }
                LinetypeMark::Text { text } => {
                    out["kind"] = json!("text");
                    out["text"] = json!(text);
                }
            }
            out
        })
        .collect()
}
