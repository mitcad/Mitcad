// SPDX-License-Identifier: MIT
//! Flow data of components (mitcad#7193; the format: `docs/libraries.md`,
//! *Flow data*): what a component tells about the flow through it, as the
//! design file's top-level `flow` keeps it.
//!
//! - A block is held as the JSON it was read as ([`FlowBlock`]) and written
//!   back unchanged: what this version does not know in it stays.
//! - [`FlowBlock::evaluate`] gives its values with a design's parameters and
//!   tables: numbers only, points inline, parts whose `when` does not hold
//!   and ways to ends that are suppressed left out, its sources with it.
//!   `mitcad-pipe-flow` reads that, and says what is not calculated.
//! - The walk over a block ([`visit`]) knows where the format has a value,
//!   a condition, a text or a table's points; everything that follows a
//!   change of the design (a rename, a copy, what uses a parameter) goes
//!   through it. An unknown key is never touched.
//!
//! What the document does with blocks is in `document/flow_data.rs`, what
//! `library check` says of them in [`check`].

pub mod check;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::expr::{Dims, Expr, Value as ExprValue, with_decimal_points};
use crate::parameters::Parameters;
use crate::tables::{Table, TableCell, Tables};

/// The version of the format this version writes and reads.
pub const FLOW_VERSION: u64 = 1;

/// A component's block, as written. Shared by the copies of the design's
/// state.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowBlock(Arc<Value>);

/// A design's flow data beside its components' blocks, which the
/// components have ([`crate::assembly::ComponentDef::flow`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesignFlow {
    /// The root component's block.
    pub root: Option<FlowBlock>,
    /// Where values come from, by id.
    pub sources: Map<String, Value>,
    /// The version read, when it is a newer one.
    pub version: Option<u64>,
    /// The keys of `flow` this version does not know.
    pub rest: Map<String, Value>,
}

/// What a value of a block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// mm.
    Length,
    /// Degrees.
    Angle,
    /// A number without a unit in the design's sense.
    Plain,
    /// True when not 0.
    Condition,
    /// A literal text, or `{"param": expression}`.
    Text,
}

/// Which columns the points of a law have: their key in the block and the
/// table's own name for them.
const COLUMNS: [(&str, &str); 10] = [
    ("key", "Key"),
    ("flow", "Flow_m3h"),
    ("head", "Head_m"),
    ("pressure", "Pressure_kPa"),
    ("power", "Power_W"),
    ("npsh", "NPSH_m"),
    ("position", "Position"),
    ("kv", "Kv"),
    ("share", "Share"),
    ("zeta", "Zeta"),
];

/// The columns that may have empty cells or be left out.
const OPTIONAL: [&str; 2] = ["power", "npsh"];

/// Runs `f` on the value `key` of an object, when it has one.
fn at(value: &mut Value, key: &str, f: &mut dyn FnMut(&mut Value)) {
    if let Some(inner) = value.get_mut(key).filter(|v| !v.is_null()) {
        f(inner);
    }
}

/// Runs `f` on each item of the list `key` of an object.
fn each(value: &mut Value, key: &str, f: &mut dyn FnMut(&mut Value)) {
    for item in value
        .get_mut(key)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        f(item);
    }
}

/// What a walk does with the values it finds, and with points read from a
/// table (an object with `table`).
struct Visitor<'a> {
    value: &'a mut dyn FnMut(Slot, &mut Value),
    points: &'a mut dyn FnMut(&mut Value, &[&str]),
}

impl Visitor<'_> {
    fn slots(&mut self, value: &mut Value, slot: Slot, keys: &[&str]) {
        for key in keys {
            at(value, key, &mut |v| (self.value)(slot, v));
        }
    }

    fn list(&mut self, value: &mut Value, slot: Slot, key: &str) {
        each(value, key, &mut |v| {
            if !v.is_null() {
                (self.value)(slot, v);
            }
        });
    }

    /// Points: a table's, or columns of numbers. A position's texts are
    /// names, not expressions.
    fn points(&mut self, value: &mut Value, wanted: &[&str]) {
        if value.get("table").is_some() {
            at(value, "key", &mut |v| (self.value)(Slot::Text, v));
            (self.points)(value, wanted);
            return;
        }
        for column in wanted.iter().filter(|c| **c != "position") {
            self.list(value, Slot::Plain, column);
        }
    }

    fn fluid(&mut self, value: &mut Value) {
        self.slots(value, Slot::Text, &["name"]);
        self.slots(value, Slot::Plain, &["temperature", "density", "viscosity"]);
    }

    fn kv(&mut self, law: &mut Value) {
        self.slots(law, Slot::Plain, &["kv"]);
        at(law, "points", &mut |p| self.points(p, &["position", "kv"]));
    }

    fn law(&mut self, law: &mut Value) {
        let kind = law
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match kind.as_str() {
            "pipe" => self.slots(law, Slot::Length, &["diameter", "length", "roughness"]),
            "local" => {
                self.slots(
                    law,
                    Slot::Length,
                    &["diameter", "diameter_to", "radius", "length"],
                );
                self.slots(law, Slot::Angle, &["angle"]);
                self.slots(law, Slot::Plain, &["zeta"]);
            }
            "kv" => self.kv(law),
            "curve" => {
                self.slots(law, Slot::Plain, &["times"]);
                at(law, "fluid", &mut |f| self.fluid(f));
                at(law, "points", &mut |p| {
                    self.points(p, &["flow", "pressure"]);
                });
            }
            "mover" => {
                let rise = match law.get("rise").and_then(Value::as_str) {
                    Some("pressure") => "pressure",
                    _ => "head",
                };
                at(law, "fluid", &mut |f| self.fluid(f));
                self.slots(law, Slot::Text, &["default"]);
                self.list(law, Slot::Plain, "speeds");
                each(law, "settings", &mut |s| {
                    self.slots(s, Slot::Text, &["name"]);
                    self.slots(s, Slot::Plain, &["speed", "at_no_flow"]);
                    self.list(s, Slot::Plain, "set");
                    at(s, "points", &mut |p| {
                        self.points(p, &["flow", rise, "power", "npsh"]);
                    });
                });
                at(law, "off", &mut |off| self.kv(off));
            }
            // A law of a newer version: its values are its own.
            _ => {}
        }
    }

    fn path(&mut self, path: &mut Value) {
        self.slots(path, Slot::Condition, &["when"]);
        at(path, "one_way", &mut |w| {
            self.slots(w, Slot::Plain, &["opening"]);
        });
        each(path, "laws", &mut |law| self.law(law));
    }

    fn junction(&mut self, junction: &mut Value) {
        self.slots(junction, Slot::Condition, &["when"]);
        self.slots(junction, Slot::Angle, &["angle"]);
        each(junction, "losses", &mut |loss| {
            for key in ["share", "zeta"] {
                self.list(loss, Slot::Plain, key);
            }
            at(loss, "points", &mut |p| self.points(p, &["share", "zeta"]));
        });
    }

    fn store(&mut self, store: &mut Value) {
        let open = store.get("kind").and_then(Value::as_str) == Some("open");
        self.slots(store, Slot::Condition, &["when"]);
        if open {
            self.list(store, Slot::Length, "level");
            self.slots(store, Slot::Length, &["default"]);
        } else {
            self.slots(store, Slot::Plain, &["volume", "default"]);
            self.list(store, Slot::Plain, "precharge");
        }
    }

    fn end(&mut self, end: &mut Value) {
        self.slots(end, Slot::Length, &["bore"]);
        self.slots(end, Slot::Text, &["mark"]);
    }

    fn position(&mut self, position: &mut Value) {
        let slot = match position.get("unit").and_then(Value::as_str) {
            Some("deg") => Slot::Angle,
            _ => Slot::Plain,
        };
        self.list(position, slot, "range");
        // Named values and their default are texts.
        if position.get("values").is_some() {
            self.list(position, Slot::Text, "values");
            self.slots(position, Slot::Text, &["default"]);
        } else {
            self.slots(position, slot, &["default"]);
        }
    }

    fn block(&mut self, block: &mut Value) {
        for end in block
            .get_mut("ends")
            .and_then(Value::as_object_mut)
            .into_iter()
            .flat_map(|ends| ends.values_mut())
        {
            self.end(end);
        }
        each(block, "positions", &mut |p| self.position(p));
        each(block, "paths", &mut |p| self.path(p));
        each(block, "junctions", &mut |j| self.junction(j));
        each(block, "stores", &mut |s| self.store(s));
    }
}

/// Runs `edit` on every expression of a value: a text where the format has
/// a number or a condition, and the `param` of a text.
fn edit_expression(slot: Slot, value: &mut Value, edit: &mut dyn FnMut(&mut String)) {
    match (slot, value) {
        (Slot::Text, Value::Object(map)) => {
            if let Some(Value::String(text)) = map.get_mut("param") {
                edit(text);
            }
        }
        (Slot::Text, _) => {}
        (_, Value::String(text)) => edit(text),
        _ => {}
    }
}

/// Runs `edit` on every frame name of a block: its ends, and what names
/// them. A name of one of its nodes is none.
fn edit_frames(block: &mut Value, edit: &mut dyn FnMut(&mut String)) {
    let nodes: BTreeSet<String> = block
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if let Some(ends) = block.get_mut("ends").and_then(Value::as_object_mut) {
        *ends = std::mem::take(ends)
            .into_iter()
            .map(|(mut name, end)| {
                edit(&mut name);
                (name, end)
            })
            .collect();
    }
    let mut name = |value: &mut Value| {
        if let Value::String(text) = value
            && !nodes.contains(text.as_str())
        {
            edit(text);
        }
    };
    each(block, "closed", &mut name);
    each(block, "paths", &mut |path| {
        at(path, "from", &mut name);
        at(path, "to", &mut name);
    });
    each(block, "junctions", &mut |junction| {
        at(junction, "branch", &mut name);
        each(junction, "losses", &mut |loss| {
            for key in ["common", "to", "from"] {
                at(loss, key, &mut name);
            }
        });
    });
    each(block, "stores", &mut |store| {
        at(store, "at", &mut name);
        at(store, "datum", &mut name);
    });
}

/// Something of a block that gives no value, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowProblem {
    /// `end`, `position`, `path`, `junction`, `store` or `block`.
    pub part: &'static str,
    /// The part's name or id; empty for the block.
    pub id: String,
    pub text: String,
}

impl FlowProblem {
    /// The problem in words, with the part it is of.
    pub fn told(&self) -> String {
        let Self { part, id, text } = self;
        match *part {
            "end" => format!("the end {id}: {text}"),
            "position" => format!("the position {id}: {text}"),
            "path" => format!("the path {id}: {text}"),
            "junction" => format!("the junction {id}: {text}"),
            "store" => format!("the store {id}: {text}"),
            _ => text.clone(),
        }
    }
}

/// What a mount frame of a component is, for a block that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameState {
    There,
    /// Left out in this row, or after the timeline's marker.
    Suppressed,
    Missing,
}

/// A block evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedFlow {
    /// Numbers only, points inline; a part that gave no value has
    /// `not_calculated` with why.
    pub block: Value,
    pub problems: Vec<FlowProblem>,
}

impl EvaluatedFlow {
    /// What the block does not give a number for, with why: the block as a
    /// whole, or its paths, junctions and stores, also those of a kind this
    /// version does not know.
    pub fn not_calculated(&self) -> Vec<FlowProblem> {
        if let Some(why) = self.block.get("not_calculated").and_then(Value::as_str) {
            return vec![FlowProblem {
                part: "block",
                id: String::new(),
                text: why.to_owned(),
            }];
        }
        mitcad_pipe_flow::Block::read(&self.block)
            .unknown_parts()
            .into_iter()
            .map(|(part, id, text)| FlowProblem { part, id, text })
            .collect()
    }
}

/// What a block is evaluated with.
struct Design<'a> {
    parameters: &'a Parameters,
    tables: &'a Tables,
}

impl Design<'_> {
    fn number(&self, slot: Slot, text: &str) -> Result<f64, String> {
        let value = self
            .parameters
            .table()
            .evaluate_value(text)
            .map_err(|e| format!("a value cannot be worked out: {e}"))?;
        let ExprValue::Number(q) = value else {
            return Err("a value gives a text; it must be a number".to_owned());
        };
        let number = match slot {
            // A bare number is in the format's unit.
            _ if q.dims == Dims::NONE => q.value,
            Slot::Length if q.dims == Dims::LENGTH => q.value,
            Slot::Angle if q.dims == Dims::ANGLE => q.value.to_degrees(),
            Slot::Length => return Err("a value must be a length".to_owned()),
            Slot::Angle => return Err("a value must be an angle".to_owned()),
            _ => {
                return Err(
                    "a value has a unit where a plain number belongs; the format gives the unit"
                        .to_owned(),
                );
            }
        };
        if number.is_finite() {
            Ok(number)
        } else {
            Err("a value is not a number".to_owned())
        }
    }

    fn text(&self, text: &str) -> Result<Value, String> {
        match self
            .parameters
            .table()
            .evaluate_value(text)
            .map_err(|e| format!("a text cannot be worked out: {e}"))?
        {
            ExprValue::Text(text) => Ok(json!(text)),
            ExprValue::Number(q) if q.dims == Dims::NONE => Ok(json!(q.value)),
            ExprValue::Number(_) => Err("a text gives a number with a unit".to_owned()),
        }
    }

    fn holds(&self, value: &Value) -> Result<bool, String> {
        match value {
            Value::Bool(holds) => Ok(*holds),
            Value::Number(n) => Ok(n.as_f64() != Some(0.0)),
            Value::String(text) => self
                .parameters
                .table()
                .evaluate_value(text)
                .map_err(|e| format!("its condition cannot be worked out: {e}"))
                .and_then(|value| match value {
                    ExprValue::Number(q) => Ok(q.value != 0.0),
                    ExprValue::Text(_) => {
                        Err("its condition gives a text; it must give a number".to_owned())
                    }
                }),
            _ => Err("its condition is no expression".to_owned()),
        }
    }

    /// One value made a number or a text.
    fn settle(&self, slot: Slot, value: &mut Value) -> Result<(), String> {
        let settled = match (slot, &*value) {
            // Conditions are read before the values.
            (Slot::Condition, _) => return Ok(()),
            (Slot::Text, Value::Object(map)) => match map.get("param") {
                Some(Value::String(text)) => self.text(text)?,
                _ => return Err("a text names no parameter".to_owned()),
            },
            (Slot::Text, _) => return Ok(()),
            (_, Value::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => return Ok(()),
            (_, Value::String(text)) => json!(self.number(slot, text)?),
            _ => return Err("a value is neither a number nor an expression".to_owned()),
        };
        *value = settled;
        Ok(())
    }

    /// Points read from a table as columns of numbers. Its key is settled.
    fn table_points(&self, value: &Value, wanted: &[&str]) -> Result<Value, String> {
        let name = value
            .get("table")
            .and_then(Value::as_str)
            .ok_or("the points name no table")?;
        let table = self
            .tables
            .get(name)
            .ok_or_else(|| format!("the design has no table {name}"))?;
        let column = |key: &str| table.column_index(&column_name(value, key));
        let rows: Vec<&Vec<TableCell>> = match value.get("key").filter(|k| !k.is_null()) {
            Some(key) => {
                let at = column("key").ok_or_else(|| no_column(table, value, "key"))?;
                table.rows.iter().filter(|r| is_key(&r[at], key)).collect()
            }
            None => table.rows.iter().collect(),
        };
        if rows.is_empty() {
            return Err(format!("the table {name} has no row of its key"));
        }
        let mut out = Map::new();
        for &key in wanted {
            let optional = OPTIONAL.contains(&key);
            let Some(at) = column(key) else {
                if optional {
                    continue;
                }
                return Err(no_column(table, value, key));
            };
            let unit = table.columns[at].unit;
            if !unit.is_unitless() && !unit.is_text() {
                return Err(format!(
                    "the column {} of the table {name} has a unit where a plain number belongs",
                    table.columns[at].name
                ));
            }
            let cells = rows
                .iter()
                .map(|row| match &row[at] {
                    TableCell::Number(n) => Ok(json!(n)),
                    TableCell::Text(text) if key == "position" => Ok(json!(text)),
                    TableCell::Empty if optional => Ok(Value::Null),
                    TableCell::Text(_) => Err(format!(
                        "the column {} of the table {name} has a text where a number belongs",
                        table.columns[at].name
                    )),
                    TableCell::Empty => Err(format!(
                        "the column {} of the table {name} has an empty cell",
                        table.columns[at].name
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?;
            // A maker who gives none leaves the column empty.
            if !(optional && cells.iter().all(Value::is_null)) {
                out.insert(key.to_owned(), Value::Array(cells));
            }
        }
        Ok(Value::Object(out))
    }
}

/// Whether a cell of the key column is `key`.
fn is_key(cell: &TableCell, key: &Value) -> bool {
    match (cell, key) {
        (TableCell::Text(cell), Value::String(key)) => cell.trim() == key.trim(),
        (TableCell::Text(cell), Value::Number(key)) => cell.trim() == key.to_string(),
        (TableCell::Number(cell), Value::Number(key)) => {
            key.as_f64().is_some_and(|key| (key - cell).abs() < 1e-9)
        }
        (TableCell::Number(cell), Value::String(key)) => {
            key.trim().parse::<f64>().is_ok_and(|key| key == *cell)
        }
        _ => false,
    }
}

/// The table's column for a column of points: the block's own `columns`,
/// else the format's name.
fn column_name(points: &Value, key: &str) -> String {
    points
        .get("columns")
        .and_then(|c| c.get(key))
        .and_then(Value::as_str)
        .or_else(|| {
            COLUMNS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, name)| *name)
        })
        .unwrap_or_default()
        .to_owned()
}

fn no_column(table: &Table, points: &Value, key: &str) -> String {
    format!(
        "the table {} has no column {}",
        table.name,
        column_name(points, key)
    )
}

/// Names the table's column of `key` in points: in their `columns`, unless
/// it is the format's own name again.
fn name_column(points: &mut Value, key: &str, name: &str) {
    let Some(map) = points.as_object_mut() else {
        return;
    };
    let mut columns = match map.remove("columns") {
        Some(Value::Object(columns)) => columns,
        _ => Map::new(),
    };
    if COLUMNS.contains(&(key, name)) {
        columns.remove(key);
    } else {
        columns.insert(key.to_owned(), json!(name));
    }
    if !columns.is_empty() {
        map.insert("columns".to_owned(), Value::Object(columns));
    }
}

/// The part's name for a problem: its `id`, a junction's `node`.
fn part_id(part: &str, value: &Value) -> String {
    let key = if part == "junction" { "node" } else { "id" };
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The names in a list of texts.
fn names(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

impl FlowBlock {
    pub fn new(value: Value) -> Self {
        Self(Arc::new(value))
    }

    /// The block as written.
    pub fn value(&self) -> &Value {
        &self.0
    }

    /// Every expression of the block.
    pub(crate) fn texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |slot, value| {
                edit_expression(slot, value, &mut |text| out.push(text.clone()));
            },
            points: &mut |_, _| {},
        }
        .block(&mut copy);
        out
    }

    /// Runs `edit` on every expression of the block.
    pub(crate) fn edit_texts(&mut self, edit: &mut dyn FnMut(&mut String)) {
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |slot, value| edit_expression(slot, value, edit),
            points: &mut |_, _| {},
        }
        .block(&mut copy);
        self.take(copy);
    }

    /// Keeps `value` when it differs, so that a block nothing changed stays
    /// shared.
    fn take(&mut self, value: Value) {
        if value != *self.0 {
            self.0 = Arc::new(value);
        }
    }

    /// Whether `uses` holds for an expression of the block.
    pub(crate) fn any_expression(&self, uses: &dyn Fn(&Expr) -> bool) -> bool {
        self.texts()
            .iter()
            .any(|text| Expr::parse(text).is_ok_and(|expr| uses(&expr)))
    }

    /// The tables the block reads points from, each once, with the columns
    /// it reads there.
    pub(crate) fn tables(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |_, _| {},
            points: &mut |points, wanted| {
                if let Some(table) = points.get("table").and_then(Value::as_str) {
                    let columns = out.entry(table.to_owned()).or_default();
                    if points.get("key").is_some_and(|k| !k.is_null()) {
                        columns.insert(column_name(points, "key"));
                    }
                    columns.extend(wanted.iter().map(|key| column_name(points, key)));
                }
            },
        }
        .block(&mut copy);
        out
    }

    /// The table `table` (`column` None) or its column renamed `new` where
    /// the block reads points.
    pub(crate) fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) {
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |_, _| {},
            points: &mut |points, wanted| {
                if points.get("table").and_then(Value::as_str) != Some(table) {
                    return;
                }
                let Some(old) = column else {
                    points["table"] = json!(new);
                    return;
                };
                let read: Vec<&str> = wanted
                    .iter()
                    .copied()
                    .chain(["key"])
                    .filter(|key| column_name(points, key) == old)
                    .collect();
                for key in read {
                    name_column(points, key, new);
                }
            },
        }
        .block(&mut copy);
        self.take(copy);
    }

    /// The tables of `renamed` (by their old names) renamed, all at once.
    pub(crate) fn rename_tables(&mut self, renamed: &HashMap<String, String>) {
        if renamed.is_empty() {
            return;
        }
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |_, _| {},
            points: &mut |points, _| {
                let new = points
                    .get("table")
                    .and_then(Value::as_str)
                    .and_then(|table| renamed.get(table));
                if let Some(new) = new {
                    points["table"] = json!(new);
                }
            },
        }
        .block(&mut copy);
        self.take(copy);
    }

    /// The tables whose rows the block picks by a key.
    pub(crate) fn keyed_tables(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut copy = (*self.0).clone();
        Visitor {
            value: &mut |_, _| {},
            points: &mut |points, _| {
                if points.get("key").is_some_and(|k| !k.is_null())
                    && let Some(table) = points.get("table").and_then(Value::as_str)
                {
                    out.insert(table.to_owned());
                }
            },
        }
        .block(&mut copy);
        out
    }

    /// The names of the block's ends.
    pub(crate) fn ends(&self) -> Vec<String> {
        self.0
            .get("ends")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|ends| ends.keys().cloned())
            .collect()
    }

    /// Renames the ends of `renamed` (by their old names), all at once.
    pub(crate) fn rename_frames(&mut self, renamed: &BTreeMap<String, String>) {
        let mut copy = (*self.0).clone();
        edit_frames(&mut copy, &mut |name| {
            if let Some(new) = renamed.get(name) {
                name.clone_from(new);
            }
        });
        self.take(copy);
    }

    /// The block with the expressions a command gives as the design keeps
    /// them: trimmed, with decimal points.
    pub(crate) fn kept(mut self) -> Self {
        self.edit_texts(&mut |text| {
            *text = with_decimal_points(text.trim()).into_owned();
        });
        self
    }

    /// The ids of the sources the block names.
    pub(crate) fn source_ids(&self) -> BTreeSet<String> {
        fn collect(value: &Value, out: &mut BTreeSet<String>) {
            match value {
                Value::Object(map) => {
                    for (key, inner) in map {
                        match inner {
                            Value::String(id) if key == "source" => {
                                out.insert(id.clone());
                            }
                            _ => collect(inner, out),
                        }
                    }
                }
                Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
                _ => {}
            }
        }
        let mut out = BTreeSet::new();
        for (key, value) in self.0.as_object().into_iter().flatten() {
            if key != "sources" {
                collect(value, &mut out);
            }
        }
        out
    }

    /// The sources the block uses: its own, else the design's.
    pub(crate) fn sources(&self, design: &Map<String, Value>) -> Map<String, Value> {
        let own = self.0.get("sources").and_then(Value::as_object);
        self.source_ids()
            .into_iter()
            .filter_map(|id| {
                let source = own
                    .and_then(|own| own.get(&id))
                    .or_else(|| design.get(&id))?;
                Some((id, source.clone()))
            })
            .collect()
    }

    /// The block with the design's sources it uses, for another design.
    pub(crate) fn with_sources(&self, design: &Map<String, Value>) -> Self {
        let mut value = (*self.0).clone();
        let sources = self.sources(design);
        if let Some(map) = value.as_object_mut()
            && !sources.is_empty()
        {
            map.insert("sources".to_owned(), Value::Object(sources));
        }
        Self::new(value)
    }

    /// The block's values with a design's parameters and tables. `sources`
    /// are the design's, `frame` tells what a mount frame of the component
    /// is.
    pub fn evaluate(
        &self,
        parameters: &Parameters,
        tables: &Tables,
        sources: &Map<String, Value>,
        frame: &dyn Fn(&str) -> FrameState,
    ) -> EvaluatedFlow {
        let design = Design { parameters, tables };
        let mut problems = Vec::new();
        let mut block = (*self.with_sources(sources).0).clone();
        let told = block.get("not_calculated").is_some();
        let ends = self.ends();
        let states: BTreeMap<&str, FrameState> =
            ends.iter().map(|e| (e.as_str(), frame(e))).collect();
        if !told && !ends.is_empty() && states.values().all(|s| *s == FrameState::Missing) {
            let text = "it has no mount frames, so its ends are not known".to_owned();
            block["not_calculated"] = json!(text);
            problems.push(FlowProblem {
                part: "block",
                id: String::new(),
                text,
            });
        }
        let is = |name: Option<&Value>, state: FrameState| {
            name.and_then(Value::as_str)
                .is_some_and(|name| states.get(name) == Some(&state))
        };

        // The ends of this row.
        if let Some(map) = block.get_mut("ends").and_then(Value::as_object_mut) {
            map.retain(|name, _| states.get(name.as_str()) != Some(&FrameState::Suppressed));
            for (name, end) in map.iter_mut() {
                let mut wrong = settle_part(&design, |v| v.end(end)).err();
                if states.get(name.as_str()) == Some(&FrameState::Missing) {
                    wrong.get_or_insert_with(|| "there is no mount frame of its name".to_owned());
                } else if wrong.is_some()
                    && let Some(end) = end.as_object_mut()
                {
                    end.remove("bore");
                }
                problems.extend(wrong.map(|text| FlowProblem {
                    part: "end",
                    id: name.clone(),
                    text,
                }));
            }
        }
        if let Some(closed) = block.get_mut("closed").and_then(Value::as_array_mut) {
            closed.retain(|name| !is(Some(name), FrameState::Suppressed));
        }

        let lists: [(&'static str, &str, &[&str]); 4] = [
            ("position", "positions", &[]),
            ("path", "paths", &["from", "to"]),
            ("junction", "junctions", &[]),
            ("store", "stores", &["at", "datum"]),
        ];
        for (part, list, frames) in lists {
            let Some(items) = block.get_mut(list).and_then(Value::as_array_mut) else {
                continue;
            };
            items.retain_mut(|item| {
                if item.get("not_calculated").is_some() {
                    return true;
                }
                if frames
                    .iter()
                    .any(|key| is(item.get(key), FrameState::Suppressed))
                {
                    return false;
                }
                let holds = match item.get("when").filter(|w| !w.is_null()) {
                    Some(when) => design.holds(when),
                    None => Ok(true),
                };
                if holds == Ok(false) {
                    return false;
                }
                let missing = frames
                    .iter()
                    .any(|key| is(item.get(key), FrameState::Missing));
                if let Some(map) = item.as_object_mut() {
                    map.remove("when");
                }
                if part == "junction"
                    && let Some(losses) = item.get_mut("losses").and_then(Value::as_array_mut)
                {
                    losses.retain(|loss| {
                        !["common", "to", "from"]
                            .iter()
                            .any(|key| is(loss.get(key), FrameState::Suppressed))
                    });
                }
                let settled = holds
                    .and_then(|_| {
                        settle_part(&design, |v| match part {
                            "position" => v.position(item),
                            "path" => v.path(item),
                            "junction" => v.junction(item),
                            _ => v.store(item),
                        })
                    })
                    .and_then(|()| {
                        if missing {
                            Err("one of its ends has no mount frame".to_owned())
                        } else {
                            Ok(())
                        }
                    });
                if part == "junction" {
                    inline_losses(item);
                }
                if let Err(text) = settled {
                    if let Some(map) = item.as_object_mut() {
                        // Nothing half worked out is left to read.
                        for key in ["laws", "losses"] {
                            map.remove(key);
                        }
                        map.insert("not_calculated".to_owned(), json!(text));
                    }
                    problems.push(FlowProblem {
                        part,
                        id: part_id(part, item),
                        text,
                    });
                }
                true
            });
        }
        EvaluatedFlow { block, problems }
    }

    /// The parts whose laws the block has, for a library's index: the kinds
    /// of its laws, each once, and of its stores.
    pub fn law_kinds(&self) -> Vec<String> {
        let mut out = BTreeSet::new();
        let kind = |value: &Value| value.get("kind").and_then(Value::as_str).map(str::to_owned);
        let list = |key: &str| {
            self.0
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        };
        for path in list("paths") {
            let laws = path.get("laws").and_then(Value::as_array);
            out.extend(laws.into_iter().flatten().filter_map(kind));
        }
        out.extend(
            list("stores")
                .filter(|s| s.is_object())
                .map(|_| "store".to_owned()),
        );
        out.into_iter().collect()
    }
}

/// Settles the values `walk` visits; the first that gives none is the
/// error.
fn settle_part(design: &Design<'_>, walk: impl FnOnce(&mut Visitor<'_>)) -> Result<(), String> {
    // Both closures report to it.
    let wrong = std::cell::RefCell::new(None);
    let tell = |result: Result<(), String>| {
        if let Err(why) = result {
            wrong.borrow_mut().get_or_insert(why);
        }
    };
    walk(&mut Visitor {
        value: &mut |slot, value| tell(design.settle(slot, value)),
        points: &mut |points, wanted| match design.table_points(points, wanted) {
            Ok(inline) => *points = inline,
            Err(why) => tell(Err(why)),
        },
    });
    wrong.into_inner().map_or(Ok(()), Err)
}

/// A junction's losses with the columns read from a table in their place.
fn inline_losses(junction: &mut Value) {
    each(junction, "losses", &mut |loss| {
        let Some(map) = loss.as_object_mut() else {
            return;
        };
        if let Some(Value::Object(points)) = map.remove("points") {
            map.extend(points);
        }
    });
}

impl DesignFlow {
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
            && self.sources.is_empty()
            && self.version.is_none()
            && self.rest.is_empty()
    }
}

/// What reading the file's `flow` gives: the design's part, the blocks of
/// its components, and what was left out, in words.
#[derive(Debug, Default)]
pub(crate) struct ReadFlow {
    pub design: DesignFlow,
    /// By the component's id as the file writes it.
    pub components: BTreeMap<String, FlowBlock>,
}

/// The file's `flow`, read; an error when it is not an object as the format
/// has it.
pub(crate) fn read(value: Value) -> Result<ReadFlow, String> {
    let Value::Object(mut map) = value else {
        return Err("flow is not an object".to_owned());
    };
    let mut out = ReadFlow::default();
    match map.remove("version") {
        None => {}
        Some(version) => match version.as_u64() {
            Some(FLOW_VERSION) => {}
            Some(newer) => out.design.version = Some(newer),
            None => return Err("flow.version is not a number".to_owned()),
        },
    }
    if let Some(sources) = map.remove("sources") {
        let Value::Object(sources) = sources else {
            return Err("flow.sources is not an object".to_owned());
        };
        out.design.sources = sources;
    }
    if let Some(components) = map.remove("components") {
        let Value::Object(components) = components else {
            return Err("flow.components is not an object".to_owned());
        };
        out.components = components
            .into_iter()
            .map(|(uid, block)| (uid, FlowBlock::new(block)))
            .collect();
    }
    out.design.rest = map;
    Ok(out)
}

/// The file's `flow` for a design and its components' blocks (by id); None
/// when there is nothing to write.
pub(crate) fn written<'a>(
    design: &'a DesignFlow,
    components: impl Iterator<Item = (String, &'a FlowBlock)>,
) -> Option<Value> {
    let blocks: Map<String, Value> = components
        .map(|(uid, block)| (uid, block.value().clone()))
        .collect();
    if design.is_empty() && blocks.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert(
        "version".to_owned(),
        json!(design.version.unwrap_or(FLOW_VERSION)),
    );
    if !design.sources.is_empty() {
        out.insert("sources".to_owned(), Value::Object(design.sources.clone()));
    }
    if !blocks.is_empty() {
        out.insert("components".to_owned(), Value::Object(blocks));
    }
    out.extend(design.rest.clone());
    Some(Value::Object(out))
}

/// What is wrong with the shape of a block a command gives, in words: what
/// the format has as a list or an object must be one, so that everything in
/// it is found.
pub(crate) fn shape_problem(block: &Value) -> Option<String> {
    let Some(map) = block.as_object() else {
        return Some("the flow data must be an object".to_owned());
    };
    for key in ["ends", "sources"] {
        if map.get(key).is_some_and(|v| !v.is_object()) {
            return Some(format!("the flow data's {key} must be an object"));
        }
    }
    if map
        .get("ends")
        .and_then(Value::as_object)
        .is_some_and(|ends| ends.values().any(|end| !end.is_object()))
    {
        return Some("each end of the flow data must be an object".to_owned());
    }
    for key in ["nodes", "closed"] {
        if let Some(value) = map.get(key)
            && value.as_array().map(Vec::len) != Some(names(Some(value)).len())
        {
            return Some(format!("the flow data's {key} must be a list of names"));
        }
    }
    for (key, id) in [
        ("positions", "id"),
        ("paths", "id"),
        ("junctions", "node"),
        ("stores", "id"),
    ] {
        let Some(value) = map.get(key) else {
            continue;
        };
        let Some(items) = value.as_array() else {
            return Some(format!("the flow data's {key} must be a list"));
        };
        let mut seen = BTreeSet::new();
        for item in items {
            let Some(id) = item.get(id).and_then(Value::as_str) else {
                return Some(format!("each of the flow data's {key} needs its {id}"));
            };
            if !seen.insert(id) {
                return Some(format!("the flow data's {key} have {id} twice"));
            }
        }
    }
    None
}
