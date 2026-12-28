// SPDX-License-Identifier: MIT
//! 2D drafting in a drawing's spaces (mitcad#4734; `reference/drafting.md` "2D
//! drafting: a drawing's model space and its sheets' paper spaces"): the
//! commands `drafting_add`, `drafting_modify` and `drafting_erase`, one
//! undo step each, and the queries `drafting_pick` and `drafting_query`.
//! A command names the model space of a drawing, or with `sheet` that
//! sheet's paper space; entities are written as the design file keeps them
//! (`type` and the entity's fields, the layer by name or handle).
//!
//! The space's spatial index answers the queries and a command touches only
//! the entities it names: nothing here walks every entity of a space.
//!
//! Lengths are in the drawing's unit (mitcad#4900, `drafting_units`), a
//! sheet's paper space's in paper millimetres: the one exception to the
//! API's millimetres, so that a drawing keeps its file's values.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::render::{ViewSpec, render_selected};
use mitcad_model::drafting::select;
use mitcad_model::drafting::units::unit_by_name;
use mitcad_model::drafting::{
    AngleFormat, Drafting, DrawingUnits, Entity, EntityKind, Handle, LengthFormat, LinetypeRef,
    Measurement, Pick, Rect, Tables,
};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingCommand {
        "drafting_add" => Add {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The entities, each without a handle: it is given.
            entities: Vec<Value>,
        },
        "drafting_modify" => Modify {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The entities, each whole with the handle it has.
            entities: Vec<Value>,
        },
        "drafting_erase" => Erase {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            handles: Vec<Handle>,
        },
        "drafting_units" => SetUnits {
            drawing: String,
            /// The unit its model space's lengths are in (`millimeters`,
            /// `inches`, `feet`, `meters`, … or `unitless`): the values
            /// stay as they are.
            #[serde(default)]
            unit: Option<String>,
            #[serde(default)]
            length_format: Option<LengthFormat>,
            #[serde(default)]
            length_precision: Option<u8>,
            #[serde(default)]
            angle_format: Option<AngleFormat>,
            #[serde(default)]
            angle_precision: Option<u8>,
            /// The direction of angle 0, radians.
            #[serde(default)]
            angle_base: Option<f64>,
            #[serde(default)]
            angle_clockwise: Option<bool>,
        },
    }
}

/// The `drafting_pick` query: the entity of a space nearest to a point.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPickQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// The point, in the space's unit (the drawing's; a sheet's paper
    /// millimetres).
    at: [f64; 2],
    /// How far from the point an entity may be.
    tolerance: f64,
    /// Only the entities of these DXF types (`LINE`, `LWPOLYLINE`, …;
    /// compared without case), mitcad#5351: what a command's entity step
    /// takes (its prompt's `types`).
    #[serde(default)]
    types: Option<Vec<String>>,
    /// Only what a click on a sheet with no command running selects as
    /// drafting (mitcad#7453): not what the sheet selects as an item of
    /// its own (its lines, arcs, circles and texts), nor a view's frame,
    /// nor what cannot be selected.
    #[serde(default)]
    beside_items: bool,
    /// With `pixel` the `highlight` of the entity found in this window, as
    /// `drafting_selection` gives the selection's (mitcad#7453: the hover
    /// on a sheet).
    #[serde(default)]
    window: Option<[[f64; 2]; 2]>,
    /// A pixel's size in the space's unit.
    #[serde(default)]
    pixel: Option<f64>,
}

/// The `drafting_query` query: the entities of a space in a window.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingWindowQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// Two opposite corners of the window.
    window: [[f64; 2]; 2],
    /// Those the window crosses too, not only those inside it.
    #[serde(default)]
    crossing: bool,
    /// Only the entities of these DXF types (`LINE`, `ARC`, …; compared
    /// without case), for agents (mitcad#4751).
    #[serde(default)]
    types: Option<Vec<String>>,
    /// Only the entities on this layer, by name or handle.
    #[serde(default)]
    layer: Option<String>,
    /// The page of the matching entities: the first to give (0 the first)
    /// and how many at most. With a filter or a page the answer has the
    /// `total` count and the `offset`.
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    limit: Option<usize>,
}

impl DraftingWindowQuery {
    /// A filter or a page: the answer has the total count and the offset.
    fn paged(&self) -> bool {
        self.types.is_some()
            || self.layer.is_some()
            || self.offset.is_some()
            || self.limit.is_some()
    }
}

/// What the undo label calls a space.
fn space_name(drawing: &Drawing, sheet: Option<usize>) -> String {
    match sheet.and_then(|si| drawing.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    }
}

/// An entity from its JSON: `handle` given, its layer by name or handle
/// (the old entity's, else the current layer, when left out), its line
/// type one of the tables'.
fn entity_of(
    mut fields: Map<String, Value>,
    handle: Handle,
    tables: &Tables,
    old: Option<&Entity>,
) -> Result<Entity, ApiError> {
    fields.insert("handle".to_owned(), json!(handle.to_string()));
    let layer = match fields.get("layer") {
        None => old.map_or(tables.current_layer, |e| e.common.layer),
        Some(Value::String(text)) => match tables.layers.by_name(text) {
            Some(layer) => layer.handle,
            None => Handle::parse_hex(text)
                .filter(|h| tables.layers.contains(*h))
                .ok_or_else(|| ApiError(format!("the drawing has no layer {text}")))?,
        },
        Some(other) => return Err(ApiError(format!("layer {other} is not a layer's name"))),
    };
    fields.insert("layer".to_owned(), json!(layer.to_string()));
    let mut entity: Entity = serde_json::from_value(Value::Object(fields))
        .map_err(|e| ApiError(format!("not an entity: {e}")))?;
    // The constraints on it are the drawing's, not the JSON's
    // (mitcad#4753).
    entity.constrained_by = old.map(|o| o.constrained_by.clone()).unwrap_or_default();
    if let LinetypeRef::Handle(h) = entity.common.linetype
        && !tables.linetypes.contains(h)
    {
        return Err(ApiError(format!("the drawing has no line type {h}")));
    }
    Ok(entity)
}

/// An entity's JSON object, refused when it is something else.
fn object(value: Value) -> Result<Map<String, Value>, ApiError> {
    match value {
        Value::Object(fields) => Ok(fields),
        other => Err(ApiError(format!("an entity is a JSON object, not {other}"))),
    }
}

/// Runs a drafting command as one undo step: `drawing` and the `handles`
/// it added or changed, or how many it `erased`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingCommand::Add {
            drawing,
            sheet,
            entities,
        } => add(doc, &drawing, sheet, entities),
        DraftingCommand::Modify {
            drawing,
            sheet,
            entities,
        } => modify(doc, &drawing, sheet, entities),
        DraftingCommand::Erase {
            drawing,
            sheet,
            handles,
        } => erase(doc, &drawing, sheet, &handles),
        DraftingCommand::SetUnits {
            drawing,
            unit,
            length_format,
            length_precision,
            angle_format,
            angle_precision,
            angle_base,
            angle_clockwise,
        } => {
            let unit = match unit {
                None => None,
                Some(name) => Some(unit_by_name(&name).ok_or_else(|| {
                    ApiError(format!(
                        "{name} is not a drawing unit: millimeters, inches, feet, meters, \
                         centimeters, … or unitless"
                    ))
                })?),
            };
            let change = UnitsChange {
                unit,
                length_format,
                length_precision,
                angle_format,
                angle_precision,
                angle_base,
                angle_clockwise,
            };
            set_units(doc, &drawing, change)
        }
    }
}

/// What `drafting_units` changes: the fields given.
struct UnitsChange {
    unit: Option<mitcad_model::drafting::Units>,
    length_format: Option<LengthFormat>,
    length_precision: Option<u8>,
    angle_format: Option<AngleFormat>,
    angle_precision: Option<u8>,
    angle_base: Option<f64>,
    angle_clockwise: Option<bool>,
}

/// Sets a drawing's unit and formats (mitcad#4900) as one undo step; its
/// values stay as they are (a drawing read from a file without a unit is
/// given the one it was drawn in). The measurement follows a unit given,
/// so that line types loaded later are of its set. Result: drawing and
/// its `units`.
fn set_units<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    change: UnitsChange,
) -> Result<Value, ApiError> {
    for precision in [change.length_precision, change.angle_precision]
        .into_iter()
        .flatten()
    {
        if precision > 8 {
            return Err(ApiError(format!(
                "a precision is 0 to 8 decimal places, not {precision}"
            )));
        }
    }
    if change.angle_base.is_some_and(|a| !a.is_finite()) {
        return Err(ApiError("the direction of angle 0 is a number".to_owned()));
    }
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let label = format!("Change the drafting units of {}", old.name);
    let mut changed = old.clone();
    // A drawing without drafting yet is made in the unit given, so that
    // its line types are of that unit's set (the imperial one for inches
    // and feet).
    let drafting = match change.unit {
        Some(unit) => changed.drafting_mut_in(DrawingUnits::of(unit)),
        None => changed.drafting_mut(),
    }
    .map_err(ApiError)?;
    let header = drafting.header_mut();
    let units = &mut header.units;
    if let Some(unit) = change.unit {
        units.unit = unit;
    }
    if let Some(format) = change.length_format {
        units.length_format = format;
    }
    if let Some(precision) = change.length_precision {
        units.length_precision = precision;
    }
    if let Some(format) = change.angle_format {
        units.angle_format = format;
    }
    if let Some(precision) = change.angle_precision {
        units.angle_precision = precision;
    }
    if let Some(base) = change.angle_base {
        units.angle_base = base;
    }
    if let Some(clockwise) = change.angle_clockwise {
        units.angle_clockwise = clockwise;
    }
    let units = *units;
    if let Some(unit) = change.unit {
        header.measurement = Measurement::of(unit);
    }
    doc.set_drawing(uid, label, changed)?;
    Ok(json!({"drawing": uid, "units": units}))
}

fn add<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    sheet: Option<usize>,
    entities: Vec<Value>,
) -> Result<Value, ApiError> {
    if entities.is_empty() {
        return Err(ApiError("drafting_add needs entities".to_owned()));
    }
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let space = space_name(old, sheet);
    let label = match entities.len() {
        1 => format!("Add an entity to {space} of {}", old.name),
        n => format!("Add {n} entities to {space} of {}", old.name),
    };
    let mut changed = old.clone();
    // The space made when it has none yet; handles past every annotation
    // number, so that a sheet's item keeps its handle as its number.
    changed.space_mut(sheet).map_err(ApiError)?;
    let id = changed.space_id(sheet).map_err(ApiError)?;
    let first = changed.next_drafting_handle().map_err(ApiError)?;
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let mut handles = Vec::with_capacity(entities.len());
    for (i, value) in entities.into_iter().enumerate() {
        let handle = if i == 0 {
            first
        } else {
            drafting.next_handle()
        };
        let mut entity = entity_of(object(value)?, handle, &drafting.tables, None)?;
        drafting.place(&mut entity);
        // Annotative by its style at the current scale (mitcad#4901).
        drafting.annotate_new(&mut entity);
        let Some(store) = drafting.space_mut(&id) else {
            return Err(ApiError("the space was not made".to_owned()));
        };
        store.push(entity);
        handles.push(handle.to_string());
    }
    doc.set_drawing(uid, label, changed)?;
    Ok(json!({"drawing": uid, "handles": handles}))
}

/// The handle an entity's JSON names, refused without one.
fn handle_in(fields: &Map<String, Value>) -> Result<Handle, ApiError> {
    fields
        .get("handle")
        .and_then(Value::as_str)
        .and_then(Handle::parse_hex)
        .ok_or_else(|| ApiError("drafting_modify needs each entity's handle".to_owned()))
}

fn modify<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    sheet: Option<usize>,
    entities: Vec<Value>,
) -> Result<Value, ApiError> {
    if entities.is_empty() {
        return Err(ApiError("drafting_modify needs entities".to_owned()));
    }
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let space = space_name(old, sheet);
    let label = match entities.len() {
        1 => format!("Edit an entity of {space} of {}", old.name),
        n => format!("Edit {n} entities of {space} of {}", old.name),
    };
    let id = old.space_id(sheet).map_err(ApiError)?;
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let mut handles = Vec::with_capacity(entities.len());
    for value in entities {
        let fields = object(value)?;
        let handle = handle_in(&fields)?;
        let was = drafting
            .space(&id)
            .and_then(|store| store.get(handle))
            .cloned()
            .ok_or_else(|| ApiError(format!("{space} has no entity {handle}")))?;
        let mut entity = entity_of(fields, handle, &drafting.tables, Some(&*was))?;
        drafting.place(&mut entity);
        let Some(store) = drafting.space_mut(&id) else {
            return Err(ApiError(format!("{space} has no entity {handle}")));
        };
        store.replace(entity);
        handles.push(handle.to_string());
    }
    doc.set_drawing(uid, label, changed)?;
    Ok(json!({"drawing": uid, "handles": handles}))
}

fn erase<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    sheet: Option<usize>,
    handles: &[Handle],
) -> Result<Value, ApiError> {
    if handles.is_empty() {
        return Err(ApiError("drafting_erase needs handles".to_owned()));
    }
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let space = space_name(old, sheet);
    if let Some(missing) = handles
        .iter()
        .find(|h| !old.space(sheet).is_some_and(|store| store.contains(**h)))
    {
        return Err(ApiError(format!("{space} has no entity {missing}")));
    }
    let label = match handles.len() {
        1 => format!("Erase an entity of {space} of {}", old.name),
        n => format!("Erase {n} entities of {space} of {}", old.name),
    };
    let id = old.space_id(sheet).map_err(ApiError)?;
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let erased = match drafting.space_mut(&id) {
        Some(store) => store.remove_many(handles).len(),
        None => 0,
    };
    doc.set_drawing(uid, label, changed)?;
    Ok(json!({"drawing": uid, "erased": erased}))
}

/// The entities' JSON, as the design file keeps them.
fn entities_json<'a>(entities: impl Iterator<Item = &'a Entity>) -> Result<Value, ApiError> {
    let entities: Vec<Value> = entities
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(|e| ApiError(e.to_string()))?;
    Ok(Value::Array(entities))
}

/// Runs `drafting_pick`: the nearest `entity` within the tolerance (null
/// when there is none) and its `distance`; with `types` only of those. A
/// dimension is found on its lines, arrowheads and text, not in the box
/// round its points (mitcad#5351, `select::near`). With `beside_items` only
/// what a click on a sheet selects as drafting, with `window` and `pixel`
/// also its `highlight` (mitcad#7453).
pub(crate) fn pick<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPickQuery,
) -> Result<Value, ApiError> {
    if !query.tolerance.is_finite() || query.tolerance < 0.0 {
        return Err(ApiError(
            "the tolerance is a length of 0 or more".to_owned(),
        ));
    }
    if query
        .window
        .iter()
        .flatten()
        .flatten()
        .any(|v| !v.is_finite())
    {
        return Err(ApiError("the window's corners are points".to_owned()));
    }
    if query.pixel.is_some_and(|p| !p.is_finite() || p <= 0.0) {
        return Err(ApiError("the pixel is a length above 0".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    let space = drawing.space_id(query.sheet).map_err(ApiError)?;
    let (Some(store), Some(drafting)) = (drawing.space(query.sheet), drawing.drafting.get()) else {
        return Ok(json!({"drawing": drawing.uid, "entity": null}));
    };
    let types: Vec<&str> = query.types.iter().flatten().map(String::as_str).collect();
    let near = select::near(drafting, &space, query.at, query.tolerance, &types);
    let taken = near.iter().find(|pick| {
        !query.beside_items
            || store
                .get(pick.handle)
                .is_some_and(|e| beside_items(drafting, drawing, query.sheet, e))
    });
    let Some(&Pick {
        handle, distance, ..
    }) = taken
    else {
        return Ok(json!({"drawing": drawing.uid, "entity": null}));
    };
    let Some(entity) = store.get(handle) else {
        return Ok(json!({"drawing": drawing.uid, "entity": null}));
    };
    let entity = serde_json::to_value(&**entity).map_err(|e| ApiError(e.to_string()))?;
    let mut out = json!({"drawing": drawing.uid, "entity": entity, "distance": distance});
    if let (Some([a, b]), Some(pixel)) = (query.window, query.pixel) {
        let spec = ViewSpec {
            window: Rect::new(a, b),
            pixel,
            viewport_scale: None,
            frozen_layers: Vec::new(),
            view_height: None,
        };
        let mut one = select::Selection::default();
        one.set([handle]);
        if let Some(h) = render_selected(drafting, &space, &spec, &one) {
            out["highlight"] = json!(h.group);
        }
    }
    Ok(out)
}

/// Whether a click with no command running selects the entity as drafting
/// on its space (mitcad#7453): it can be selected, and on a sheet it is
/// neither an item the sheet selects itself nor a view's frame.
fn beside_items(
    drafting: &Drafting,
    drawing: &Drawing,
    sheet: Option<usize>,
    entity: &Entity,
) -> bool {
    if !select::selectable(entity, &drafting.tables) {
        return false;
    }
    let Some(si) = sheet else {
        return true;
    };
    let item =
        u32::try_from(entity.handle.0).is_ok_and(|id| drawing.sheet_sketch_item(si, id).is_some());
    !item && !matches!(entity.kind, EntityKind::Viewport(_))
}

/// The handle of the layer a query names by name or handle; refused in
/// words for a layer the drawing lacks.
fn layer_named(tables: &Tables, text: &str) -> Result<Handle, ApiError> {
    match tables.layers.by_name(text) {
        Some(layer) => Ok(layer.handle),
        None => Handle::parse_hex(text)
            .filter(|h| tables.layers.contains(*h))
            .ok_or_else(|| ApiError(format!("the drawing has no layer {text}"))),
    }
}

/// Runs `drafting_query`: the `entities` inside the window (or crossing
/// it), in draw order; with `types` or `layer` only those, with `offset`
/// and `limit` a page of them (mitcad#4751), and then the `total` count of
/// those that match and the `offset`. Only the window's entities are
/// looked at, through the space's index.
pub(crate) fn window<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingWindowQuery,
) -> Result<Value, ApiError> {
    let [a, b] = query.window;
    if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
        return Err(ApiError("the window's corners are points".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    drawing.space_id(query.sheet).map_err(ApiError)?;
    let layer = match (&query.layer, drawing.drafting.get()) {
        (Some(text), Some(drafting)) => Some(layer_named(&drafting.tables, text)?),
        // A drawing without drafting has no entities to filter.
        _ => None,
    };
    let mut matched: Vec<&Entity> = Vec::new();
    if let Some(store) = drawing.space(query.sheet) {
        let r = Rect::new(a, b);
        let handles = if query.crossing {
            store.crossing(&r)
        } else {
            store.window(&r)
        };
        matched = handles
            .iter()
            .filter_map(|h| store.get(*h))
            .map(|e| &**e)
            .filter(|e| {
                query.types.as_ref().is_none_or(|types| {
                    types
                        .iter()
                        .any(|t| t.eq_ignore_ascii_case(e.kind.dxf_name()))
                }) && layer.is_none_or(|l| e.common.layer == l)
            })
            .collect();
    }
    let total = matched.len();
    let start = query.offset.unwrap_or(0).min(total);
    let end = query
        .limit
        .map_or(total, |n| start.saturating_add(n).min(total));
    let page = matched[start..end].iter().copied();
    let mut answer = json!({"drawing": drawing.uid, "entities": entities_json(page)?});
    if query.paged() {
        answer["total"] = json!(total);
        answer["offset"] = json!(start);
    }
    Ok(answer)
}
