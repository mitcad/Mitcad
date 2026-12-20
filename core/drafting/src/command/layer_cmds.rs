// SPDX-License-Identifier: MIT
//! The Layer command and the layer tools of the command line
//! (mitcad#5224), as established drafting has them:
//!
//! - **Layer** (`layer`, `LA`): an option, its values, then the next
//!   option until Enter: `?` lists the layers, **Make** makes a layer
//!   current (new when the drawing has none of the name), **Set** makes
//!   one current, **New** adds layers, **Rename**, **On**, **Off**,
//!   **Color**, **Line Type**, **Line Weight**, **Transparency**,
//!   **Plot**, **Freeze**, **Thaw**, **Lock**, **Unlock** (`*` for every
//!   layer), **State** (Save, Restore, Delete, Rename, Import, List) and
//!   **Description**. Layers are named with the wildcards `*` and `?`,
//!   several separated by commas.
//! - **Thaw All Layers** (`laythw`) and **Turn All Layers On** (`layon`)
//!   run at once.
//! - Of picked entities' layers: **Layer Off** (`layoff`), **Layer
//!   Freeze** (`layfrz`; in a model space viewport the viewport's own
//!   freeze), **Layer Lock** (`laylck`), **Layer Unlock** (`layulk`, an
//!   entity of a locked layer picked), **Layer Delete** (`laydel`, its
//!   entities erased after Yes), **Layer Merge** (`laymrg`, into the layer
//!   of an entity picked, after Yes) and **Change to Current Layer**
//!   (`laycur`).
//!
//! Every change of the layers' states is one change Layer Previous gives
//! back ([`crate::layers`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;

use super::pick::picked;
use super::select::Selecting;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Color, Lineweight, STANDARD_LINEWEIGHTS};
use crate::handle::Handle;
use crate::layers::manage::count_of;
use crate::layers::{
    AllLayers, LayerEdit, LayerEntities, MAX_TRANSPARENCY, PickedLayers, StateProperty,
    alpha_of_percent, change_to_current, check_removable, color_name, delete_layer_state,
    delete_layers, entities_on, import_layer_states, layer_state, layer_states, layers_of,
    lineweight_name, merge_layers, percent_of_alpha, rename_layer_state, restore_layer_state,
    save_layer_state,
};
use crate::purge::wildcard;
use crate::space::{Drafting, SpaceId};
use crate::tables::Tables;
use crate::xref::{self, XrefFiles};

/// Layers frozen and thawed in the model space viewport a layer command
/// ran in (mitcad#5224: Layer Freeze's viewport freeze, a layer state's
/// VP Freeze): the viewport is the caller's, which keeps its frozen
/// layers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ViewportLayers {
    pub freeze: Vec<Handle>,
    pub thaw: Vec<Handle>,
}

pub(super) fn make_layer() -> Box<dyn Command> {
    Box::new(Layer::default())
}

pub(super) fn make_laythw() -> Box<dyn Command> {
    Box::new(AllLayersCmd::new(AllLayers::Thaw))
}

pub(super) fn make_layon() -> Box<dyn Command> {
    Box::new(AllLayersCmd::new(AllLayers::On))
}

pub(super) fn make_layoff() -> Box<dyn Command> {
    Box::new(PickedTool::new(PickedLayers::Off))
}

pub(super) fn make_layfrz() -> Box<dyn Command> {
    Box::new(PickedTool::new(PickedLayers::Freeze))
}

pub(super) fn make_laylck() -> Box<dyn Command> {
    Box::new(PickedTool::new(PickedLayers::Lock))
}

pub(super) fn make_layulk() -> Box<dyn Command> {
    Box::new(UnlockPicked::default())
}

pub(super) fn make_laydel() -> Box<dyn Command> {
    Box::new(DeletePicked::default())
}

pub(super) fn make_laymrg() -> Box<dyn Command> {
    Box::new(MergePicked::default())
}

pub(super) fn make_laycur() -> Box<dyn Command> {
    Box::new(ChangeToCurrent::default())
}

fn yes_no(prompt: &str, yes: bool) -> Request {
    let default = if yes { "yes" } else { "no" };
    Request::new(Ask::Choice, prompt)
        .option("yes", "Yes")
        .option("no", "No")
        .default(Value::Option(default.to_string()))
}

/// Yes (true) or No (false) taken; refused for anything else.
fn yes_taken(value: &Value) -> Result<bool, String> {
    match value {
        Value::Option(id) if id == "yes" => Ok(true),
        Value::Option(id) if id == "no" => Ok(false),
        _ => Err("Choose Yes or No.".to_string()),
    }
}

/// The layers a typed list names: names or wildcards (`*`, `?`),
/// separated by commas, each matching a layer at least.
pub fn layers_named(tables: &Tables, typed: &str) -> Result<Vec<Handle>, String> {
    let mut out: Vec<Handle> = Vec::new();
    for pattern in typed.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let found: Vec<Handle> = tables
            .layers
            .iter()
            .filter(|l| wildcard(pattern, &l.name))
            .map(|l| l.handle)
            .collect();
        if found.is_empty() {
            return Err(format!("The drawing has no layer “{pattern}”."));
        }
        for h in found {
            if !out.contains(&h) {
                out.push(h);
            }
        }
    }
    if out.is_empty() {
        return Err("Type a layer's name at least.".to_string());
    }
    Ok(out)
}

/// A color typed: an index (1 to 255), a standard color's name (`red`)
/// or `#rrggbb`.
pub fn color_typed(text: &str) -> Result<Color, String> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        return match u32::from_str_radix(hex, 16) {
            Ok(v) if hex.len() == 6 => Ok(Color::Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8])),
            _ => Err("A true color is #rrggbb.".to_string()),
        };
    }
    if let Ok(i) = t.parse::<u16>() {
        return match u8::try_from(i) {
            Ok(i) if i >= 1 => Ok(Color::Index(i)),
            _ => Err("A color index is 1 to 255.".to_string()),
        };
    }
    (1..=8u8)
        .map(Color::Index)
        .find(|c| color_name(*c).eq_ignore_ascii_case(t))
        .ok_or_else(|| {
            "Type a color: 1 to 255, a standard color's name such as red, or #rrggbb.".to_string()
        })
}

/// A line weight typed: millimeters of a standard weight, or `Default`.
pub fn lineweight_typed(text: &str) -> Result<Lineweight, String> {
    let t = text.trim();
    if t.eq_ignore_ascii_case("default") {
        return Ok(Lineweight::Default);
    }
    let mm: f64 = t
        .trim_end_matches("mm")
        .trim()
        .parse()
        .map_err(|_| "Type a line weight in millimeters, or Default.".to_string())?;
    let hundredths = (mm * 100.0).round();
    let standard = (0.0..=211.0)
        .contains(&hundredths)
        .then_some(hundredths as u16)
        .filter(|h| STANDARD_LINEWEIGHTS.contains(h));
    standard.map(Lineweight::Hundredths).ok_or_else(|| {
        "A line weight is a standard one: 0.00, 0.05, 0.09, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, \
             0.35, 0.40, 0.50, 0.53, 0.60, 0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40, 1.58, 2.00 \
             or 2.11 mm."
            .to_string()
    })
}

/// The layers' names in words.
fn names_of(tables: &Tables, layers: &[Handle]) -> String {
    let names: Vec<String> = layers
        .iter()
        .filter_map(|h| tables.layers.get(*h))
        .map(|l| format!("“{}”", l.name))
        .collect();
    match names.as_slice() {
        [one] => format!("layer {one}"),
        [a, b] => format!("layers {a} and {b}"),
        more => format!("{} layers", more.len()),
    }
}

/// A layer listed: its name and the states it is in.
fn listed(tables: &Tables, h: Handle) -> String {
    let Some(l) = tables.layers.get(h) else {
        return String::new();
    };
    let mut states: Vec<String> = Vec::new();
    if tables.current_layer == h {
        states.push("current".to_string());
    }
    if l.off {
        states.push("off".to_string());
    }
    if l.frozen {
        states.push("frozen".to_string());
    }
    if l.locked {
        states.push("locked".to_string());
    }
    if !l.plot {
        states.push("not plotted".to_string());
    }
    states.push(color_name(l.color));
    states.push(
        tables
            .linetypes
            .get(l.linetype)
            .map_or_else(|| "Continuous".to_string(), |lt| lt.name.clone()),
    );
    states.push(lineweight_name(l.lineweight));
    let percent = percent_of_alpha(l.alpha);
    if percent > 0 {
        states.push(format!("{percent}% transparent"));
    }
    format!("{} ({})", l.name, states.join(", "))
}

// --- Layer --------------------------------------------------------------------

/// What a step of the Layer command does with the layers it is given.
#[derive(Clone, Debug)]
enum LayerOp {
    Tool(PickedLayers),
    Edit(LayerEdit),
}

/// The Layer command's steps.
#[derive(Clone, Debug, Default)]
enum Stage {
    #[default]
    Main,
    List,
    Make,
    Set,
    New,
    RenameFrom,
    RenameTo(Handle),
    Color,
    Linetype,
    Lineweight,
    Transparency,
    Plot,
    Description,
    Layers(LayerOp),
    State,
    StateSave,
    StateSaveDescription(String),
    StateRestore,
    StateDelete,
    StateRenameFrom,
    StateRenameTo(String),
    StateImport,
}

/// Layer: options until Enter.
#[derive(Default)]
struct Layer {
    stage: Stage,
    note: Option<String>,
    viewport_layers: Option<ViewportLayers>,
    files: Option<Arc<XrefFiles>>,
}

/// The Layer command's options, in the order offered.
const LAYER_OPTIONS: [(&str, &str); 18] = [
    ("?", "?"),
    ("make", "Make"),
    ("set", "Set"),
    ("new", "New"),
    ("rename", "Rename"),
    ("on", "On"),
    ("off", "Off"),
    ("color", "Color"),
    ("ltype", "Line Type"),
    ("lweight", "Line Weight"),
    ("transparency", "Transparency"),
    ("plot", "Plot"),
    ("freeze", "Freeze"),
    ("thaw", "Thaw"),
    ("lock", "Lock"),
    ("unlock", "Unlock"),
    ("state", "State"),
    ("description", "Description"),
];

/// The prompt of a step that takes layers.
fn layers_prompt(op: &LayerOp) -> &'static str {
    match op {
        LayerOp::Tool(PickedLayers::On) => "Layers to turn on (* for all)",
        LayerOp::Tool(PickedLayers::Off) => "Layers to turn off (* for all)",
        LayerOp::Tool(PickedLayers::Freeze) => "Layers to freeze (* for all)",
        LayerOp::Tool(PickedLayers::Thaw) => "Layers to thaw (* for all)",
        LayerOp::Tool(PickedLayers::Lock) => "Layers to lock (* for all)",
        LayerOp::Tool(PickedLayers::Unlock) => "Layers to unlock (* for all)",
        LayerOp::Edit(_) => "Layers to change",
    }
}

impl Layer {
    /// An option chosen at the main step: its next step, or its work.
    fn chosen(&mut self, id: &str) -> Result<Step, String> {
        self.stage = match id {
            "?" => Stage::List,
            "make" => Stage::Make,
            "set" => Stage::Set,
            "new" => Stage::New,
            "rename" => Stage::RenameFrom,
            "on" => Stage::Layers(LayerOp::Tool(PickedLayers::On)),
            "off" => Stage::Layers(LayerOp::Tool(PickedLayers::Off)),
            "color" => Stage::Color,
            "ltype" => Stage::Linetype,
            "lweight" => Stage::Lineweight,
            "transparency" => Stage::Transparency,
            "plot" => Stage::Plot,
            "freeze" => Stage::Layers(LayerOp::Tool(PickedLayers::Freeze)),
            "thaw" => Stage::Layers(LayerOp::Tool(PickedLayers::Thaw)),
            "lock" => Stage::Layers(LayerOp::Tool(PickedLayers::Lock)),
            "unlock" => Stage::Layers(LayerOp::Tool(PickedLayers::Unlock)),
            "state" => Stage::State,
            "description" => Stage::Description,
            _ => return Err("Choose an option, or press Enter to end.".to_string()),
        };
        Ok(Step::Next)
    }

    /// The work of a step done: back to the options.
    fn done(&mut self, note: String) -> Result<Step, String> {
        self.note = Some(note);
        self.stage = Stage::Main;
        Ok(Step::Next)
    }

    /// The layers given to an operation: changed.
    fn apply(&mut self, op: &LayerOp, typed: &str, cx: &mut Context<'_>) -> Result<Step, String> {
        let layers = layers_named(&cx.drafting.tables, typed)?;
        match op {
            LayerOp::Tool(tool) => {
                let changed = cx.drafting.tables_mut().picked_layers(&layers, *tool)?;
                let done = match tool {
                    PickedLayers::On => "turned on",
                    PickedLayers::Off => "turned off",
                    PickedLayers::Freeze => "frozen",
                    PickedLayers::Thaw => "thawed",
                    PickedLayers::Lock => "locked",
                    PickedLayers::Unlock => "unlocked",
                };
                let note = changed.note(done, &cx.drafting.tables);
                self.done(note)
            }
            LayerOp::Edit(edit) => {
                cx.drafting.tables_mut().edit_layers(&layers, edit)?;
                let note = format!("Changed {}.", names_of(&cx.drafting.tables, &layers));
                self.done(note)
            }
        }
    }

    /// A step of a layer state's option.
    fn state_step(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let stage = self.stage.clone();
        match (stage, value) {
            (Stage::State, Value::Option(id)) => {
                match id.as_str() {
                    "save" => self.stage = Stage::StateSave,
                    "restore" => self.stage = Stage::StateRestore,
                    "delete" => self.stage = Stage::StateDelete,
                    "rename" => self.stage = Stage::StateRenameFrom,
                    "import" => self.stage = Stage::StateImport,
                    "list" => {
                        let states = layer_states(cx.drafting);
                        let note = if states.is_empty() {
                            "The drawing has no layer states.".to_string()
                        } else {
                            let names: Vec<&str> = states.iter().map(|s| s.name.as_str()).collect();
                            format!(
                                "{}: {}.",
                                count_of(states.len(), "layer state", "layer states"),
                                names.join(", ")
                            )
                        };
                        return self.done(note);
                    }
                    _ => return Err("Choose a layer state option.".to_string()),
                }
                Ok(Step::Next)
            }
            (Stage::State, Value::Enter) => {
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::StateSave, Value::Text(name)) => {
                let name = name.trim().to_string();
                if layer_state(cx.drafting, &name).is_some() {
                    return Err(format!("The drawing has a layer state “{name}” already."));
                }
                if name.is_empty() {
                    return Err("Type the layer state's name.".to_string());
                }
                self.stage = Stage::StateSaveDescription(name);
                Ok(Step::Next)
            }
            (Stage::StateSaveDescription(name), value) => {
                let description = match value {
                    Value::Text(text) => text.trim().to_string(),
                    Value::Enter => String::new(),
                    _ => return Err("Type a description, or press Enter for none.".to_string()),
                };
                let frozen: &[Handle] = if cx.viewport.is_some() {
                    cx.viewport_frozen
                } else {
                    &[]
                };
                save_layer_state(cx.drafting, &name, &description, frozen)?;
                self.done(format!("Saved layer state “{name}”."))
            }
            (Stage::StateRestore, Value::Text(name)) => {
                let restored = restore_layer_state(cx.drafting, &name, None, false)?;
                let vp = layer_state(cx.drafting, &name)
                    .is_some_and(|s| s.mask & StateProperty::VpFreeze.bit() != 0);
                if cx.viewport.is_some() && vp {
                    self.viewport_layers = Some(ViewportLayers {
                        freeze: restored.vp_frozen.clone(),
                        thaw: restored.vp_thawed.clone(),
                    });
                }
                self.done(restored.note(name.trim()))
            }
            (Stage::StateDelete, Value::Text(name)) => {
                delete_layer_state(cx.drafting, &name)?;
                self.done(format!("Deleted layer state “{}”.", name.trim()))
            }
            (Stage::StateRenameFrom, Value::Text(name)) => {
                let Some(state) = layer_state(cx.drafting, &name) else {
                    return Err(format!("The drawing has no layer state “{}”.", name.trim()));
                };
                self.stage = Stage::StateRenameTo(state.name);
                Ok(Step::Next)
            }
            (Stage::StateRenameTo(old), Value::Text(new)) => {
                rename_layer_state(cx.drafting, &old, new.trim())?;
                self.done(format!("Renamed layer state “{old}” to “{}”.", new.trim()))
            }
            (Stage::StateImport, Value::Text(path)) => {
                let Some(files) = self.files.clone() else {
                    return Err("This command line reads no drawing files.".to_string());
                };
                let file = files.file(&path);
                if !xref::is_drawing_file(&file) {
                    return Err("No .dxf or .dwg drawing file is there.".to_string());
                }
                let (source, _) = xref::read_drawing(&file)?;
                let imported = import_layer_states(cx.drafting, &source, &[])?;
                self.done(imported.note())
            }
            (_, Value::Enter) => {
                self.stage = Stage::State;
                Ok(Step::Next)
            }
            _ => Err("Type a name.".to_string()),
        }
    }
}

impl Command for Layer {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let current = drafting
            .tables
            .layers
            .get(drafting.tables.current_layer)
            .map_or_else(String::new, |l| l.name.clone());
        match &self.stage {
            Stage::Main => {
                let mut r = Request::new(Ask::Choice, "Layer option (Enter to end)");
                for (id, name) in LAYER_OPTIONS {
                    r = r.option(id, name);
                }
                r
            }
            Stage::List => Request::new(Ask::Text, "Layers to list (* for all)")
                .default(Value::Text("*".to_string())),
            Stage::Make => Request::new(
                Ask::Text,
                "Layer to make current (made when the drawing has none of the name)",
            ),
            Stage::Set => Request::new(Ask::Text, "Layer to make current"),
            Stage::New => Request::new(Ask::Text, "Names of the new layers (separated by commas)"),
            Stage::RenameFrom => Request::new(Ask::Text, "Layer to rename"),
            Stage::RenameTo(_) => Request::new(Ask::Text, "New name"),
            Stage::Color => Request::new(
                Ask::Text,
                "Color (1 to 255, a standard color's name such as red, or #rrggbb)",
            ),
            Stage::Linetype => Request::new(Ask::Text, "Line type (a loaded one)"),
            Stage::Lineweight => Request::new(Ask::Text, "Line weight in millimeters, or Default"),
            Stage::Transparency => Request::new(
                Ask::Number,
                &format!("Transparency in percent (0 to {MAX_TRANSPARENCY})"),
            ),
            Stage::Plot => Request::new(Ask::Choice, "Plot the layers or not")
                .option("plot", "Plot")
                .option("no_plot", "No Plot")
                .default(Value::Option("plot".to_string())),
            Stage::Description => Request::new(Ask::Text, "Description"),
            Stage::Layers(op) => {
                let r = Request::new(Ask::Text, layers_prompt(op));
                match op {
                    LayerOp::Edit(_) if !current.is_empty() => r.default(Value::Text(current)),
                    _ => r,
                }
            }
            Stage::State => Request::new(Ask::Choice, "Layer state option")
                .option("save", "Save")
                .option("restore", "Restore")
                .option("delete", "Delete")
                .option("rename", "Rename")
                .option("import", "Import")
                .option("list", "List"),
            Stage::StateSave => Request::new(Ask::Text, "Name of the new layer state"),
            Stage::StateSaveDescription(_) => {
                Request::new(Ask::Text, "Description of the layer state (Enter for none)")
            }
            Stage::StateRestore => Request::new(Ask::Text, "Layer state to restore"),
            Stage::StateDelete => Request::new(Ask::Text, "Layer state to delete"),
            Stage::StateRenameFrom => Request::new(Ask::Text, "Layer state to rename"),
            Stage::StateRenameTo(_) => Request::new(Ask::Text, "New name of the layer state"),
            Stage::StateImport => Request::new(
                Ask::Text,
                "Drawing file to import layer states from (.dxf or .dwg)",
            ),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.note = None;
        let stage = self.stage.clone();
        match (stage, value) {
            (Stage::Main, Value::Enter) => Ok(Step::Done),
            (Stage::Main, Value::Option(id)) => self.chosen(&id),
            (Stage::Main, _) => Err("Choose an option, or press Enter to end.".to_string()),
            (
                Stage::State
                | Stage::StateSave
                | Stage::StateSaveDescription(_)
                | Stage::StateRestore
                | Stage::StateDelete
                | Stage::StateRenameFrom
                | Stage::StateRenameTo(_)
                | Stage::StateImport,
                value,
            ) => self.state_step(value, cx),
            // Enter at a step goes back to the options, changing nothing.
            (_, Value::Enter) => {
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::List, Value::Text(typed)) => {
                let t = &cx.drafting.tables;
                let mut layers = layers_named(t, &typed)?;
                layers.sort_by_key(|h| {
                    t.layers
                        .get(*h)
                        .map(|l| (l.name != "0", l.name.to_lowercase()))
                });
                let rows: Vec<String> = layers.iter().map(|h| listed(t, *h)).collect();
                let note = format!(
                    "{}: {}.",
                    count_of(rows.len(), "layer", "layers"),
                    rows.join("; ")
                );
                self.done(note)
            }
            (Stage::Make, Value::Text(name)) => {
                let name = name.trim().to_string();
                let found = cx.drafting.tables.layers.by_name(&name).map(|l| l.handle);
                let h = match found {
                    Some(h) => h,
                    None => {
                        let mut seed = cx.drafting.seed;
                        let h = cx.drafting.tables_mut().add_layer(&mut seed, &name)?;
                        cx.drafting.seed = seed;
                        h
                    }
                };
                cx.drafting.tables_mut().set_current_layer(h)?;
                self.done(format!("Layer “{name}” is the current layer."))
            }
            (Stage::Set, Value::Text(name)) => {
                let Some(h) = cx
                    .drafting
                    .tables
                    .layers
                    .by_name(name.trim())
                    .map(|l| l.handle)
                else {
                    return Err(format!("The drawing has no layer “{}”.", name.trim()));
                };
                cx.drafting.tables_mut().set_current_layer(h)?;
                self.done(format!("Layer “{}” is the current layer.", name.trim()))
            }
            (Stage::New, Value::Text(names)) => {
                let names: Vec<String> = names
                    .split(',')
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                if names.is_empty() {
                    return Err("Type the new layers' names.".to_string());
                }
                let mut seed = cx.drafting.seed;
                for name in &names {
                    cx.drafting.tables_mut().add_layer(&mut seed, name)?;
                }
                cx.drafting.seed = seed;
                self.done(format!(
                    "Added {}.",
                    count_of(names.len(), "layer", "layers")
                ))
            }
            (Stage::RenameFrom, Value::Text(name)) => {
                let Some(h) = cx
                    .drafting
                    .tables
                    .layers
                    .by_name(name.trim())
                    .map(|l| l.handle)
                else {
                    return Err(format!("The drawing has no layer “{}”.", name.trim()));
                };
                self.stage = Stage::RenameTo(h);
                Ok(Step::Next)
            }
            (Stage::RenameTo(h), Value::Text(name)) => {
                let edit = LayerEdit {
                    name: Some(name.trim().to_string()),
                    ..LayerEdit::default()
                };
                cx.drafting.tables_mut().edit_layer(h, &edit)?;
                self.done(format!("Renamed the layer to “{}”.", name.trim()))
            }
            (Stage::Color, Value::Text(text)) => {
                let edit = LayerEdit {
                    color: Some(color_typed(&text)?),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Linetype, Value::Text(text)) => {
                let Some(h) = cx
                    .drafting
                    .tables
                    .linetypes
                    .by_name(text.trim())
                    .map(|l| l.handle)
                else {
                    return Err(format!(
                        "The drawing has no line type “{}”: load it first.",
                        text.trim()
                    ));
                };
                let edit = LayerEdit {
                    linetype: Some(h),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Lineweight, Value::Text(text)) => {
                let edit = LayerEdit {
                    lineweight: Some(lineweight_typed(&text)?),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Transparency, Value::Number(n)) => {
                let percent = n.round();
                if !(0.0..=f64::from(MAX_TRANSPARENCY)).contains(&percent) {
                    return Err(format!(
                        "A layer's transparency is 0 to {MAX_TRANSPARENCY} percent."
                    ));
                }
                let edit = LayerEdit {
                    alpha: Some(alpha_of_percent(percent as u8)),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Plot, Value::Option(id)) => {
                let edit = LayerEdit {
                    plot: Some(id == "plot"),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Description, Value::Text(text)) => {
                let edit = LayerEdit {
                    description: Some(text.trim().to_string()),
                    ..LayerEdit::default()
                };
                self.stage = Stage::Layers(LayerOp::Edit(edit));
                Ok(Step::Next)
            }
            (Stage::Layers(op), Value::Text(typed)) => self.apply(&op, &typed, cx),
            (Stage::Transparency, _) => Err(format!(
                "Type a transparency of 0 to {MAX_TRANSPARENCY} percent."
            )),
            (Stage::Plot, _) => Err("Choose Plot or No Plot.".to_string()),
            _ => Err("Type a name.".to_string()),
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn viewport_layers(&self) -> Option<ViewportLayers> {
        self.viewport_layers.clone()
    }
}

// --- Thaw All Layers, Turn All Layers On --------------------------------------

/// Thaw All Layers or Turn All Layers On: at once.
struct AllLayersCmd {
    tool: AllLayers,
    note: Option<String>,
}

impl AllLayersCmd {
    fn new(tool: AllLayers) -> AllLayersCmd {
        AllLayersCmd { tool, note: None }
    }
}

impl Command for AllLayersCmd {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let prompt = match self.tool {
            AllLayers::Thaw => "Thaw every layer",
            AllLayers::On => "Turn every layer on",
            AllLayers::Unlock => "Unlock every layer",
        };
        Request::new(Ask::Choice, prompt)
    }

    fn take(&mut self, _value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let changed = cx.drafting.tables_mut().all_layers(self.tool);
        let (done, already) = match self.tool {
            AllLayers::Thaw => ("Thawed", "Every layer is thawed already."),
            AllLayers::On => ("Turned on", "Every layer is on already."),
            AllLayers::Unlock => ("Unlocked", "Every layer is unlocked already."),
        };
        self.note = Some(if changed.changed.is_empty() {
            already.to_string()
        } else {
            format!(
                "{done} {}.",
                count_of(changed.changed.len(), "layer", "layers")
            )
        });
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn at_once(&self) -> bool {
        true
    }
}

// --- Layer Off, Layer Freeze, Layer Lock ----------------------------------------

/// Layer Off, Layer Freeze or Layer Lock of the selected entities'
/// layers; Layer Freeze in a model space viewport freezes them there
/// only.
struct PickedTool {
    tool: PickedLayers,
    sel: Selecting,
    note: Option<String>,
    viewport_layers: Option<ViewportLayers>,
}

impl PickedTool {
    fn new(tool: PickedLayers) -> PickedTool {
        PickedTool {
            tool,
            sel: Selecting::default(),
            note: None,
            viewport_layers: None,
        }
    }
}

/// The layers of entities of a space, each once.
fn layers_of_handles(d: &Drafting, space: &SpaceId, handles: &[Handle]) -> Vec<Handle> {
    let Some(store) = d.space(space) else {
        return Vec::new();
    };
    layers_of(handles.iter().filter_map(|h| store.get(*h)).map(|e| &**e))
}

impl Command for PickedTool {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        self.sel.request(match self.tool {
            PickedLayers::Off | PickedLayers::On => "Select entities on the layers to turn off",
            PickedLayers::Freeze | PickedLayers::Thaw => "Select entities on the layers to freeze",
            PickedLayers::Lock | PickedLayers::Unlock => "Select entities on the layers to lock",
        })
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.sel.take(value, cx.drafting, cx.space, |_| None)?;
        let layers = layers_of_handles(cx.drafting, cx.space, &self.sel.handles);
        if self.tool == PickedLayers::Freeze && cx.viewport.is_some() {
            self.note = Some(format!(
                "Froze {} in this viewport.",
                names_of(&cx.drafting.tables, &layers)
            ));
            self.viewport_layers = Some(ViewportLayers {
                freeze: layers,
                thaw: Vec::new(),
            });
            return Ok(Step::Done);
        }
        let changed = cx.drafting.tables_mut().picked_layers(&layers, self.tool)?;
        let done = match self.tool {
            PickedLayers::Off => "turned off",
            PickedLayers::On => "turned on",
            PickedLayers::Freeze => "frozen",
            PickedLayers::Thaw => "thawed",
            PickedLayers::Lock => "locked",
            PickedLayers::Unlock => "unlocked",
        };
        self.note = Some(changed.note(done, &cx.drafting.tables));
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn viewport_layers(&self) -> Option<ViewportLayers> {
        self.viewport_layers.clone()
    }
}

// --- Layer Unlock ---------------------------------------------------------------

/// Layer Unlock: an entity of a locked layer picked (shown, not
/// selectable).
#[derive(Default)]
struct UnlockPicked {
    note: Option<String>,
}

impl Command for UnlockPicked {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Entity, "Pick an entity on the layer to unlock")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handle = match value {
            Value::Pick { handle, .. } => handle,
            other => match picked(&other, cx.drafting, cx.space)? {
                Some(p) => p.handle,
                None => return Err("Pick an entity on a locked layer.".to_string()),
            },
        };
        let Some(e) = cx.drafting.space(cx.space).and_then(|s| s.get(handle)) else {
            return Err("The picked object is not in this space.".to_string());
        };
        let layer = e.common.layer;
        let changed = cx
            .drafting
            .tables_mut()
            .picked_layers(&[layer], PickedLayers::Unlock)?;
        self.note = Some(if changed.changed.is_empty() {
            format!(
                "{} is not locked.",
                capitalized(&names_of(&cx.drafting.tables, &[layer]))
            )
        } else {
            changed.note("unlocked", &cx.drafting.tables)
        });
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// --- Layer Delete ---------------------------------------------------------------

/// Layer Delete: the selected entities' layers, then Yes to delete them
/// with every entity on them.
#[derive(Default)]
struct DeletePicked {
    sel: Selecting,
    layers: Vec<Handle>,
    note: Option<String>,
}

impl Command for DeletePicked {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.layers.is_empty() {
            return self.sel.request("Select entities on the layers to delete");
        }
        let layers: BTreeSet<Handle> = self.layers.iter().copied().collect();
        let n = entities_on(drafting, &layers);
        let on = if self.layers.len() == 1 { "it" } else { "them" };
        yes_no(
            &format!(
                "Delete {} and erase the {} on {on}?",
                names_of(&drafting.tables, &self.layers),
                count_of(n, "entity", "entities")
            ),
            false,
        )
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.layers.is_empty() {
            self.sel.take(value, cx.drafting, cx.space, |_| None)?;
            let layers = layers_of_handles(cx.drafting, cx.space, &self.sel.handles);
            for h in &layers {
                check_removable(&cx.drafting.tables, *h, false)?;
            }
            self.layers = layers;
            return Ok(Step::Next);
        }
        if !yes_taken(&value)? {
            self.note = Some("No layer deleted.".to_string());
            return Ok(Step::Done);
        }
        let removed = delete_layers(cx.drafting, &self.layers, Some(LayerEntities::Erase))?;
        self.note = Some(removed.deleted_note(Some(LayerEntities::Erase), &cx.drafting.tables));
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Layer Merge ----------------------------------------------------------------

/// Layer Merge: the selected entities' layers, an entity on the target
/// layer, then Yes.
#[derive(Default)]
struct MergePicked {
    sel: Selecting,
    layers: Vec<Handle>,
    target: Option<Handle>,
    note: Option<String>,
}

impl Command for MergePicked {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.target {
            _ if self.layers.is_empty() => {
                self.sel.request("Select entities on the layers to merge")
            }
            None => Request::new(Ask::Entity, "Pick an entity on the target layer"),
            Some(target) => yes_no(
                &format!(
                    "Merge {} into {}?",
                    names_of(&drafting.tables, &self.layers),
                    names_of(&drafting.tables, &[target])
                ),
                false,
            ),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.layers.is_empty() {
            self.sel.take(value, cx.drafting, cx.space, |_| None)?;
            let layers = layers_of_handles(cx.drafting, cx.space, &self.sel.handles);
            for h in &layers {
                check_removable(&cx.drafting.tables, *h, true)?;
            }
            self.layers = layers;
            return Ok(Step::Next);
        }
        let Some(target) = self.target else {
            let Some(p) = picked(&value, cx.drafting, cx.space)? else {
                return Err("Pick an entity on the target layer.".to_string());
            };
            let Some(e) = cx.drafting.space(cx.space).and_then(|s| s.get(p.handle)) else {
                return Err("The picked object is not in this space.".to_string());
            };
            if self.layers.contains(&e.common.layer) {
                return Err("The target is one of the layers to merge: pick another.".to_string());
            }
            self.target = Some(e.common.layer);
            return Ok(Step::Next);
        };
        if !yes_taken(&value)? {
            self.note = Some("No layer merged.".to_string());
            return Ok(Step::Done);
        }
        let removed = merge_layers(cx.drafting, &self.layers, target)?;
        self.note = Some(removed.merged_note(target, &cx.drafting.tables));
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Change to Current Layer ----------------------------------------------------

/// Change to Current Layer: the selected entities moved to the current
/// layer.
#[derive(Default)]
struct ChangeToCurrent {
    sel: Selecting,
    note: Option<String>,
}

impl Command for ChangeToCurrent {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        self.sel
            .request("Select entities to change to the current layer")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.sel.take(value, cx.drafting, cx.space, |_| None)?;
        let n = change_to_current(cx.drafting, cx.space, &self.sel.handles);
        let current = cx.drafting.tables.current_layer;
        self.note = Some(format!(
            "Changed {} to {}.",
            count_of(n, "entity", "entities"),
            names_of(&cx.drafting.tables, &[current])
        ));
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}
