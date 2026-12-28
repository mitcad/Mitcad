// SPDX-License-Identifier: MIT
//! The comparison of two designs' CAM (mitcad#7223): their setups with the
//! operations and toolpath patterns in them, the machines with their
//! tools, the nests, and the posts and holders the design keeps, each by
//! its id.
//!
//! An item is added, deleted, moved in the order (a setup, an operation)
//! or changed field by field: the fields are those of its file form, each
//! named as the application's panels name it, its value in the design's
//! units (`Feed 800 mm/min -> 1000 mm/min`). An expression is told with
//! the value it gives, and a value that only follows a parameter with its
//! expression; a renamed parameter alone is no change, as for features.
//!
//! What the user does not change is left out: the next id, the programs
//! last posted, the fingerprints of the kept toolpaths and the layout
//! worked out for a nest.

mod words;

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;
use serde_json::{Map, Value, json};

use mitcad_model::DocState;
use mitcad_model::cam::{
    CamMachine, CamNest, CamOperation, CamPattern, CamSetup, CamState, CamValue, StockMaterial,
    ValueKind, WorkMaterial, material_of_word,
};
use mitcad_model::expr::Expr;
use mitcad_model::ids::FeatureUid;
use mitcad_model::material::built_in_material;

use crate::text::{self, Counted};
use crate::{Kind, longest_increasing, merged_order, same};
use words::{Units, clean_path, label, one_line};

/// What a change is of, by its id in the design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CamItem {
    CamSetup(u32),
    CamOperation(u32),
    /// A toolpath pattern, by the id of its first operation (a pattern has
    /// none of its own).
    CamPattern(u32),
    CamMachine(String),
    /// A tool of the machine it is listed under, by its number.
    CamTool(u32),
    CamNest(u32),
    CamPost(String),
    CamHolder(String),
}

impl CamItem {
    /// How an agent's line names it after its name: `operation 5`.
    fn id_words(&self) -> String {
        match self {
            CamItem::CamSetup(id) => format!("setup {id}"),
            CamItem::CamOperation(id) => format!("operation {id}"),
            CamItem::CamPattern(id) => format!("toolpath pattern of operation {id}"),
            CamItem::CamMachine(id) => format!("machine {id}"),
            CamItem::CamTool(number) => format!("tool {number}"),
            CamItem::CamNest(id) => format!("nest {id}"),
            CamItem::CamPost(id) => format!("post {id}"),
            CamItem::CamHolder(id) => format!("tool holder {id}"),
        }
    }

    /// What it is, after its name in a person's line; none for a setup and
    /// an operation, which their places tell, and a tool, which its number
    /// does.
    fn what(&self) -> Option<&'static str> {
        match self {
            CamItem::CamSetup(_) | CamItem::CamOperation(_) | CamItem::CamTool(_) => None,
            CamItem::CamPattern(_) => Some("toolpath pattern"),
            CamItem::CamMachine(_) => Some("machine"),
            CamItem::CamNest(_) => Some("nest"),
            CamItem::CamPost(_) => Some("post"),
            CamItem::CamHolder(_) => Some("tool holder"),
        }
    }

    fn counted(&self) -> Counted {
        match self {
            CamItem::CamSetup(_) => Counted::CamSetups,
            CamItem::CamOperation(_) => Counted::CamOperations,
            CamItem::CamPattern(_) => Counted::CamPatterns,
            CamItem::CamMachine(_) => Counted::CamMachines,
            CamItem::CamTool(_) => Counted::CamTools,
            CamItem::CamNest(_) => Counted::CamNests,
            CamItem::CamPost(_) => Counted::CamPosts,
            CamItem::CamHolder(_) => Counted::CamHolders,
        }
    }
}

/// A field of a CAM item that differs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CamField {
    /// Its path in the item's file form (`cutting.feed`).
    pub field: String,
    /// What the application calls it (`Feed`).
    pub label: String,
    /// The value as each design has it; null where it is not there.
    pub from: Value,
    pub to: Value,
    /// The value it gives, in the unit of the second design (`800
    /// mm/min`); empty for a reference (a pick, a body).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from_text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to_text: String,
    /// `Feed 800 mm/min -> 1000 mm/min`.
    pub text: String,
}

/// A setup, an operation or another CAM item that differs, or in which
/// something does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CamChange {
    /// `{"cam_operation": 5}`.
    #[serde(flatten)]
    pub item: CamItem,
    pub kind: Kind,
    /// Its name in `to` (in `from` when deleted).
    pub name: String,
    /// A setup or operation that no longer keeps its order with the others.
    pub moved: bool,
    /// Where it was added or moved to: `added after Facing 1`, `moved to
    /// the start`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    pub fields: Vec<CamField>,
    /// What differs in it: a setup's operations and toolpath patterns, a
    /// machine's tools.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<CamChange>,
    /// `Pocket 2 (operation 5): Feed 800 mm/min -> 1000 mm/min`.
    pub text: String,
}

impl CamChange {
    fn new(
        item: CamItem,
        kind: Kind,
        name: &str,
        place: Option<String>,
        fields: Vec<CamField>,
        items: Vec<CamChange>,
    ) -> Self {
        let moved = place.as_deref().is_some_and(|p| p.starts_with("moved "));
        let kind = if kind == Kind::Modified && moved && fields.is_empty() {
            Kind::Moved
        } else {
            kind
        };
        let mut change = CamChange {
            item,
            kind,
            name: one_line(name),
            moved,
            place,
            fields,
            items,
            text: String::new(),
        };
        change.text = change.line(false);
        change
    }

    /// Whether it differs itself, not only something in it.
    fn differs(&self) -> bool {
        self.kind != Kind::Modified || self.moved || !self.fields.is_empty()
    }

    /// Its line: for agents with its id, for a person (`plain`) without.
    pub(crate) fn line(&self, plain: bool) -> String {
        let name = if plain {
            match self.item.what() {
                Some(what) => format!("{} ({what})", self.name),
                None => self.name.clone(),
            }
        } else {
            format!("{} ({})", self.name, self.item.id_words())
        };
        let mut parts: Vec<String> = Vec::new();
        for field in &self.fields {
            let part = if plain && text::names_ids(&field.text) {
                format!("{} changed", field.label)
            } else {
                field.text.clone()
            };
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        match (self.kind, &self.place) {
            (_, Some(place)) => parts.push(place.clone()),
            (Kind::Added, None) => parts.push("added".to_owned()),
            (Kind::Deleted, None) => parts.push("deleted".to_owned()),
            _ => {}
        }
        if parts.is_empty() {
            format!("{name}:")
        } else {
            format!("{name}: {}", parts.join("; "))
        }
    }

    /// Its line and, under it and indented, those of what differs in it.
    fn lines(&self, plain: bool, out: &mut Vec<String>) {
        out.push(self.line(plain));
        for item in &self.items {
            out.push(format!("  {}", item.line(plain)));
        }
    }
}

/// What differs in the CAM of two designs.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct CamDiff {
    /// The setups that differ or in which something does, in `to`'s order,
    /// deleted ones where they were.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<CamChange>,
    /// The machines the design keeps, with their tools.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<CamChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nests: Vec<CamChange>,
    /// The posts and the tool holders of the user's own the design keeps.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub posts: Vec<CamChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holders: Vec<CamChange>,
}

impl CamDiff {
    pub fn is_empty(&self) -> bool {
        self.all().next().is_none()
    }

    /// Its changes in the order they are listed.
    fn all(&self) -> impl Iterator<Item = &CamChange> {
        self.setups
            .iter()
            .chain(&self.machines)
            .chain(&self.nests)
            .chain(&self.posts)
            .chain(&self.holders)
    }

    /// The lines of the section CNC: a setup's, then those of what differs
    /// in it, indented; the machines with their tools so too.
    pub(crate) fn lines(&self, plain: bool) -> Vec<String> {
        let mut out = Vec::new();
        for change in self.all() {
            change.lines(plain, &mut out);
        }
        out
    }

    /// How each item that differs counts in the summary, by kind of item.
    /// One only moved counts as changed.
    pub(crate) fn kinds(&self, what: Counted) -> Vec<Kind> {
        self.all()
            .flat_map(|change| std::iter::once(change).chain(&change.items))
            .filter(|change| change.item.counted() == what && change.differs())
            .map(|change| match change.kind {
                Kind::Moved => Kind::Modified,
                kind => kind,
            })
            .collect()
    }
}

/// Compares the CAM of two designs; `renames` the parameters `to` has under
/// another name.
pub(crate) fn cam_changes(
    from: &DocState,
    to: &DocState,
    renames: &HashMap<String, String>,
) -> CamDiff {
    let none = HashMap::new();
    let units = Units::of(to);
    let a = Side::new(from, renames, units);
    let b = Side::new(to, &none, units);
    CamDiff {
        setups: setup_changes(&a, &b),
        machines: machine_changes(&a, &b),
        nests: nest_changes(&a, &b),
        posts: kept_changes(
            &a,
            &b,
            &kept(a.cam().posts.iter().map(|p| (&p.id, &p.post))),
            &kept(b.cam().posts.iter().map(|p| (&p.id, &p.post))),
            &CamItem::CamPost,
        ),
        holders: kept_changes(
            &a,
            &b,
            &kept(a.cam().holders.iter().map(|h| (&h.id, &h.holder))),
            &kept(b.cam().holders.iter().map(|h| (&h.id, &h.holder))),
            &CamItem::CamHolder,
        ),
    }
}

/// One of the two designs.
struct Side<'a> {
    state: &'a DocState,
    /// The other names of its parameters.
    renames: &'a HashMap<String, String>,
    /// The units values are shown in: the same for both designs, so that a
    /// change of the units alone is no change here.
    units: Units,
}

/// The part of a design a path is in, for the names of what its ids name.
#[derive(Clone, Copy)]
struct Place<'a> {
    side: &'a Side<'a>,
    setup: Option<&'a CamSetup>,
}

impl<'a> Side<'a> {
    fn new(state: &'a DocState, renames: &'a HashMap<String, String>, units: Units) -> Self {
        Side {
            state,
            renames,
            units,
        }
    }

    fn cam(&self) -> &'a CamState {
        &self.state.cam
    }

    fn at(&'a self, setup: Option<&'a CamSetup>) -> Place<'a> {
        Place { side: self, setup }
    }

    fn operation_name(&self, id: u32) -> Option<String> {
        let cam = self.cam();
        cam.find_operation(id)
            .map(|(s, o)| cam.setups[s].operations[o].name.clone())
    }

    /// The name of a post of the user's own, of its reference `my:<id>`.
    fn post_name(&self, reference: &str) -> Option<String> {
        let post = self.cam().post(reference.strip_prefix("my:")?)?;
        Some(kept_name(&post.id, &post.post))
    }
}

/// `T3 6 mm End Mill`.
fn tool_name(machine: &CamMachine, number: u32) -> Option<String> {
    let tool = machine.tools.get(number)?;
    let name = if tool.name.is_empty() {
        tool.default_name()
    } else {
        tool.name.clone()
    };
    Some(format!("T{number} {name}"))
}

/// A material's name in a design; the id of one it does not have.
fn material_name(state: &DocState, id: &str) -> String {
    state
        .material(id)
        .map_or_else(|| id.to_owned(), |material| material.name.clone())
}

impl Place<'_> {
    fn machine(&self) -> Option<&CamMachine> {
        self.side.cam().machine(self.setup?.machine.as_deref()?)
    }

    /// The name of what an id at `path` (without its indices) names, when
    /// it is one: a tool, a machine, an operation, bodies.
    fn name_of(&self, path: &str, value: &Value) -> Option<String> {
        let state = self.side.state;
        let id = || value.as_u64().and_then(|id| u32::try_from(id).ok());
        match path {
            "tool" | "kind.from_tool" => {
                let number = id()?;
                self.machine()
                    .and_then(|machine| tool_name(machine, number))
                    .or_else(|| Some(format!("T{number}")))
            }
            "machine" => Some(
                self.side
                    .cam()
                    .machine(value.as_str()?)?
                    .machine
                    .name
                    .clone(),
            ),
            "dialect" | "machine.controller" => self.side.post_name(value.as_str()?),
            "nest.nest" => Some(self.side.cam().nest(id()?)?.name.clone()),
            "kind.source.operation"
            | "kind.rest.operation"
            | "kind.v_carve"
            | "manual_code.after"
            | "lathe.manual_code.after" => self.side.operation_name(id()?),
            "operations" => value
                .as_array()?
                .iter()
                .map(|id| self.side.operation_name(u32::try_from(id.as_u64()?).ok()?))
                .collect::<Option<Vec<_>>>()
                .map(|names| names.join(", ")),
            "turning.profile" => {
                let profile = self.setup?.lathe.as_ref()?.profile(id()?)?;
                Some(profile.name.clone())
            }
            "kind.feature" => {
                let uid: FeatureUid = serde_json::from_value(value.clone()).ok()?;
                state.entry(uid).map(|f| f.name.clone())
            }
            "bodies" | "fixtures" => {
                let bodies = if path == "bodies" {
                    &self.setup?.bodies
                } else {
                    &self.setup?.fixtures
                };
                bodies
                    .iter()
                    .map(|body| state.body_names.get(&body.body).cloned())
                    .collect::<Option<Vec<_>>>()
                    .map(|names| names.join(", "))
            }
            "stock.body" => {
                let body = self.setup?.stock.body()?;
                state.body_names.get(&body.body).cloned()
            }
            // The design's material by its name (mitcad#7215).
            "stock_material" => Some(
                match serde_json::from_value::<StockMaterial>(value.clone()).ok()? {
                    StockMaterial::FromBody => "From Body".to_owned(),
                    StockMaterial::Material(id) => material_name(state, &id),
                    StockMaterial::Word(word) => {
                        built_in_material(material_of_word(word))?.name.clone()
                    }
                },
            ),
            "design_cutting_data.material" => Some(material_name(state, value.as_str()?)),
            "cutting_data.material" => {
                Some(WorkMaterial::from_word(value.as_str()?)?.label().to_owned())
            }
            _ => None,
        }
    }
}

// The items' file forms with what their values measure.

/// An item's file form and, by their paths in it, the values the user
/// typed with what each measures.
struct Form {
    json: Value,
    values: HashMap<String, (CamValue, ValueKind)>,
}

impl Form {
    /// A part without typed values.
    fn plain(json: Value) -> Self {
        Form {
            json,
            values: HashMap::new(),
        }
    }

    /// `part` with its values: which path each has is read from the file
    /// form of `marked`, the same part with a mark in place of each value,
    /// so that the one list of values (`CamOperation::values`) is all there
    /// is of them.
    fn with_values(json: Value, marked: &Value, values: Vec<(CamValue, ValueKind)>) -> Self {
        let mut paths = HashMap::new();
        find_marks("", marked, &mut paths);
        let values = values
            .into_iter()
            .enumerate()
            .filter_map(|(i, value)| paths.get(&i).map(|path| (path.clone(), value)))
            .collect();
        Form { json, values }
    }

    fn without(mut self, keys: &[&str]) -> Self {
        if let Value::Object(fields) = &mut self.json {
            for key in keys {
                fields.remove(*key);
            }
        }
        self
    }
}

/// The mark in place of a part's value number `i`: no value a user types.
fn mark(i: usize) -> CamValue {
    CamValue::Expression(format!("\u{1}{i}"))
}

fn find_marks(path: &str, value: &Value, out: &mut HashMap<usize, String>) {
    match value {
        Value::String(text) => {
            if let Some(i) = text.strip_prefix('\u{1}').and_then(|i| i.parse().ok()) {
                out.insert(i, path.to_owned());
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                find_marks(&child(path, key), value, out);
            }
        }
        Value::Array(items) => {
            for (i, value) in items.iter().enumerate() {
                find_marks(&format!("{path}[{i}]"), value, out);
            }
        }
        _ => {}
    }
}

fn child(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn serialized<T: Serialize>(part: &T) -> Value {
    serde_json::to_value(part).expect("CAM serializes")
}

fn operation_form(op: &CamOperation) -> Form {
    let mut marked = op.clone();
    let mut values = Vec::new();
    for (i, (value, kind)) in marked.values_mut().into_iter().enumerate() {
        values.push((std::mem::replace(value, mark(i)), kind));
    }
    // The fingerprint of its kept toolpath is no change of the user's.
    Form::with_values(serialized(op), &serialized(&marked), values).without(&["id", "generated"])
}

/// A setup of a design without its operations and patterns.
fn setup_form(state: &DocState, setup: &CamSetup) -> Form {
    let mut own = setup.clone();
    own.operations.clear();
    own.patterns.clear();
    // A cutting group's word of before is the material it means, and the
    // word kept beside the choice is never shown (mitcad#7215): the design's
    // next edit writes both, which is no change of the user's.
    if let Some(StockMaterial::Word(word)) = own.stock_material {
        own.stock_material = Some(state.stock_of_word(word));
    }
    own.cut_as = None;
    let json = serialized(&own);
    let mut values = Vec::new();
    for (i, (value, kind)) in own.values_mut().into_iter().enumerate() {
        values.push((std::mem::replace(value, mark(i)), kind));
    }
    Form::with_values(json, &serialized(&own), values).without(&["id"])
}

/// Its values are the setup's ([`CamSetup::values`]): read through one with
/// nothing but the pattern, the setup's own values left out by their paths.
fn pattern_form(setup: &CamSetup, pattern: &CamPattern) -> Form {
    let mut alone = setup.clone();
    alone.operations.clear();
    let mut own = pattern.clone();
    own.kind.quantities_as_values();
    alone.patterns = vec![own];
    let mut values = Vec::new();
    for (i, (value, kind)) in alone.values_mut().into_iter().enumerate() {
        values.push((std::mem::replace(value, mark(i)), kind));
    }
    Form::with_values(serialized(pattern), &serialized(&alone.patterns[0]), values)
}

// The comparison of two forms.

/// What is compared: the two forms with their places, and which of their
/// fields is the item's name.
struct Compared<'a> {
    a: Place<'a>,
    b: Place<'a>,
    x: &'a Form,
    y: &'a Form,
    name: &'static str,
    out: Vec<CamField>,
}

fn compare(a: Place, b: Place, x: &Form, y: &Form, name: &'static str) -> Vec<CamField> {
    let mut compared = Compared {
        a,
        b,
        x,
        y,
        name,
        out: Vec::new(),
    };
    compared.walk("", Some(&x.json), Some(&y.json));
    compared.out
}

/// A typed value as shown: its expression, when it is more than the value
/// itself, and the value.
struct Shown {
    expression: Option<String>,
    text: String,
}

impl Shown {
    fn written(&self) -> &str {
        self.expression.as_deref().unwrap_or(&self.text)
    }
}

/// An expression with its references to renamed parameters under their new
/// names.
fn renamed(expression: &str, renames: &HashMap<String, String>) -> String {
    let Ok(parsed) = Expr::parse(expression) else {
        return expression.to_owned();
    };
    let mut out = String::with_capacity(expression.len());
    let mut copied = 0;
    for (name, span) in parsed.reference_spans() {
        if let Some(new) = renames.get(name) {
            out.push_str(&expression[copied..span.start]);
            out.push_str(new);
            copied = span.end;
        }
    }
    out.push_str(&expression[copied..]);
    out
}

impl Compared<'_> {
    /// What the panels call the field: some by the kind of operation.
    fn label(&self, clean: &str) -> String {
        let named = |form: &Form| words::kind_label(form.json["kind"]["type"].as_str()?, clean);
        match named(self.y).or_else(|| named(self.x)) {
            Some(label) => label.to_owned(),
            None => label(clean),
        }
    }

    fn walk(&mut self, path: &str, x: Option<&Value>, y: Option<&Value>) {
        let clean = clean_path(path);
        if self.x.values.contains_key(path) || self.y.values.contains_key(path) {
            self.value(path, &clean);
            return;
        }
        if clean == "inputs" {
            self.inputs(path, x, y);
            return;
        }
        if words::is_reference(&clean) {
            self.reference(path, &clean, x, y);
            return;
        }
        // From Body or a material: one choice, whichever form it has.
        if clean == "stock_material" {
            self.leaf(path, &clean, x, y);
            return;
        }
        let object = |v: Option<&Value>| v.is_some_and(Value::is_object);
        // A pattern's direction or axis, picked in one design at least: in
        // numbers it is told by them, below.
        if words::is_pattern_pick(&clean) && (object(x) || object(y)) {
            self.reference(path, &clean, x, y);
            return;
        }
        let missing = |v: Option<&Value>| v.is_none_or(Value::is_null);
        if (object(x) || object(y)) && (object(x) || missing(x)) && (object(y) || missing(y)) {
            let empty = Map::new();
            let fields = |v: Option<&'_ Value>| v.and_then(Value::as_object).cloned();
            let (x, y) = (fields(x), fields(y));
            let (x, y) = (x.as_ref().unwrap_or(&empty), y.as_ref().unwrap_or(&empty));
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for key in keys {
                self.walk(&child(path, key), x.get(key), y.get(key));
            }
            return;
        }
        if let (Some(Value::Array(x)), Some(Value::Array(y))) = (x, y)
            && x.len() == y.len()
            && x.iter().chain(y).any(Value::is_object)
        {
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                self.walk(&format!("{path}[{i}]"), Some(x), Some(y));
            }
            return;
        }
        self.leaf(path, &clean, x, y);
    }

    fn push(&mut self, path: &str, clean: &str, sides: [(Value, String); 2], text: String) {
        let [(from, from_text), (to, to_text)] = sides;
        self.out.push(CamField {
            field: path.to_owned(),
            label: self.label(clean),
            from,
            to,
            from_text,
            to_text,
            text,
        });
    }

    fn shown(&self, place: Place, form: &Form, path: &str, clean: &str) -> Option<Shown> {
        let (value, kind) = form.values.get(path)?;
        let expression = match value {
            CamValue::Number(_) => None,
            CamValue::Expression(text) => Some(one_line(&renamed(text, place.side.renames))),
        };
        let text = match value.evaluate(&place.side.state.parameters, *kind) {
            Ok(value) => place.side.units.typed(value, *kind, clean),
            // Not a value in this design: as it was typed.
            Err(_) => expression.clone().unwrap_or_default(),
        };
        Some(Shown {
            expression: expression.filter(|e| *e != text),
            text,
        })
    }

    /// A value the user typed: its expression and the value it gives.
    fn value(&mut self, path: &str, clean: &str) {
        let x = self.shown(self.a, self.x, path, clean);
        let y = self.shown(self.b, self.y, path, clean);
        let none = "(none)";
        let what = match (&x, &y) {
            (Some(x), Some(y)) if x.expression == y.expression => {
                if x.text == y.text {
                    return;
                }
                match &y.expression {
                    Some(e) => format!("{} -> {} ({e})", x.text, y.text),
                    None => format!("{} -> {}", x.text, y.text),
                }
            }
            (Some(x), Some(y)) => {
                let change = format!("{} -> {}", x.written(), y.written());
                if x.text == y.text {
                    change
                } else {
                    format!("{change} ({} -> {})", x.text, y.text)
                }
            }
            (x, y) => {
                let side = |s: &Option<Shown>| match s {
                    None => none.to_owned(),
                    Some(s) => match &s.expression {
                        Some(e) => format!("{e} ({})", s.text),
                        None => s.text.clone(),
                    },
                };
                format!("{} -> {}", side(x), side(y))
            }
        };
        let raw = |form: &Form| {
            form.values
                .get(path)
                .map_or(Value::Null, |(value, _)| serialized(value))
        };
        let given = |s: Option<Shown>| s.map_or_else(String::new, |s| s.text);
        let sides = [(raw(self.x), given(x)), (raw(self.y), given(y))];
        let text = format!("{} {what}", self.label(clean));
        self.push(path, clean, sides, text);
    }

    /// What an operation cuts: the picks as one, the typed texts by their
    /// words and look.
    fn inputs(&mut self, path: &str, x: Option<&Value>, y: Option<&Value>) {
        fn list(v: Option<&Value>) -> Vec<Value> {
            v.and_then(Value::as_array).cloned().unwrap_or_default()
        }
        let (x, y) = (list(x), list(y));
        let picks = |items: &[Value]| {
            let mut items = items.to_vec();
            for item in &mut items {
                if let Value::Object(fields) = item {
                    fields.remove("text");
                }
            }
            Value::Array(items)
        };
        let (px, py) = (picks(&x), picks(&y));
        if !same(&px, &py) {
            self.reference(path, "inputs", Some(&px), Some(&py));
        }
        for (i, (x, y)) in x.iter().zip(&y).enumerate() {
            if let (Some(x), Some(y)) = (x.get("text"), y.get("text")) {
                self.walk(&format!("{path}[{i}].text"), Some(x), Some(y));
            }
        }
    }

    /// A pick or a list of bodies: by the names it has in both designs,
    /// else that it changed.
    fn reference(&mut self, path: &str, clean: &str, x: Option<&Value>, y: Option<&Value>) {
        let null = Value::Null;
        let (x, y) = (x.unwrap_or(&null), y.unwrap_or(&null));
        if same(x, y) {
            return;
        }
        let name = |place: &Place, v: &Value| {
            if v.is_null() {
                Some("(none)".to_owned())
            } else {
                place.name_of(clean, v)
            }
        };
        let label = self.label(clean);
        let text = match (name(&self.a, x), name(&self.b, y)) {
            (Some(x), Some(y)) if x != y => format!("{label} {} -> {}", one_line(&x), one_line(&y)),
            _ => format!("{label} changed"),
        };
        let sides = [(x.clone(), String::new()), (y.clone(), String::new())];
        self.push(path, clean, sides, text);
    }

    /// A choice, a switch, a count or a list of them.
    fn leaf(&mut self, path: &str, clean: &str, x: Option<&Value>, y: Option<&Value>) {
        let null = Value::Null;
        let (mut x, mut y) = (x.unwrap_or(&null), y.unwrap_or(&null));
        // A switch left out of the file is off, but for a few.
        let left_out = json!(words::on_when_left_out(clean));
        if x.is_null() && y.is_boolean() {
            x = &left_out;
        }
        if y.is_null() && x.is_boolean() {
            y = &left_out;
        }
        if same(x, y) {
            return;
        }
        let shown = |place: &Place, v: &Value| {
            place
                .name_of(clean, v)
                .map(|name| one_line(&name))
                .unwrap_or_else(|| place.side.units.plain(v, clean))
        };
        let (from_text, to_text) = (shown(&self.a, x), shown(&self.b, y));
        let text = if clean == self.name {
            format!("renamed from {from_text}")
        } else if matches!(clean, "visible" | "suppressed") {
            text::field(clean, x, y)
        } else if from_text == to_text {
            // Too long to show, or another thing of the same name.
            format!("{} changed", self.label(clean))
        } else {
            format!("{} {from_text} -> {to_text}", self.label(clean))
        };
        self.push(
            path,
            clean,
            [(x.clone(), from_text), (y.clone(), to_text)],
            text,
        );
    }
}

// Setups.

/// Where the item `j` of a list stands: `after Facing 1`, or none at the
/// start.
fn after<T>(items: &[T], j: usize, name: impl Fn(&T) -> &str) -> Option<String> {
    j.checked_sub(1)
        .map(|previous| one_line(name(&items[previous])))
}

fn added_at(previous: Option<String>) -> String {
    match previous {
        Some(name) => format!("added after {name}"),
        None => "added at the start".to_owned(),
    }
}

fn moved_to(previous: Option<String>) -> String {
    match previous {
        Some(name) => format!("moved after {name}"),
        None => "moved to the start".to_owned(),
    }
}

/// The items of `to` that do not keep their order with the others of both
/// lists: those outside a longest run that does (`matched[i]`: the place in
/// `to` of `from`'s item `i`).
fn out_of_order(matched: &[Option<usize>]) -> BTreeSet<usize> {
    let kept: Vec<usize> = matched.iter().flatten().copied().collect();
    let run: BTreeSet<usize> = longest_increasing(&kept)
        .into_iter()
        .map(|i| kept[i])
        .collect();
    kept.into_iter().filter(|j| !run.contains(j)).collect()
}

fn setup_changes(a: &Side, b: &Side) -> Vec<CamChange> {
    let (from, to) = (&a.cam().setups, &b.cam().setups);
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|x| to.iter().position(|y| y.id == x.id))
        .collect();
    let moved = out_of_order(&matched);
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let x = pair.0.map(|i| &from[i]);
        let y = pair.1.map(|j| &to[j]);
        let Some(shown) = y.or(x) else { continue };
        let previous = |j| after(to, j, |s: &CamSetup| s.name.as_str());
        let (kind, place, fields) = match (x, y, pair.1) {
            (None, _, Some(j)) => (Kind::Added, Some(added_at(previous(j))), Vec::new()),
            (Some(x), Some(y), Some(j)) => (
                Kind::Modified,
                moved.contains(&j).then(|| moved_to(previous(j))),
                compare(
                    a.at(Some(x)),
                    b.at(Some(y)),
                    &setup_form(a.state, x),
                    &setup_form(b.state, y),
                    "name",
                ),
            ),
            _ => (Kind::Deleted, None, Vec::new()),
        };
        let mut items = operation_changes(a, b, x, y);
        items.extend(pattern_changes(a, b, x, y));
        if kind == Kind::Modified && place.is_none() && fields.is_empty() && items.is_empty() {
            continue;
        }
        let item = CamItem::CamSetup(shown.id);
        out.push(CamChange::new(
            item,
            kind,
            &shown.name,
            place,
            fields,
            items,
        ));
    }
    out
}

/// The operations of a setup as each design has it; one that is now in
/// another setup is told there.
fn operation_changes(
    a: &Side,
    b: &Side,
    x: Option<&CamSetup>,
    y: Option<&CamSetup>,
) -> Vec<CamChange> {
    let from = x.map_or(&[][..], |s| &s.operations[..]);
    let to = y.map_or(&[][..], |s| &s.operations[..]);
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|x| to.iter().position(|y| y.id == x.id))
        .collect();
    let moved = out_of_order(&matched);
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let previous = |j| after(to, j, |o: &CamOperation| o.name.as_str());
        let change = match pair {
            (Some(i), None) => {
                let op = &from[i];
                if b.cam().find_operation(op.id).is_some() {
                    continue;
                }
                let item = CamItem::CamOperation(op.id);
                CamChange::new(item, Kind::Deleted, &op.name, None, Vec::new(), Vec::new())
            }
            (own, Some(j)) => {
                let op = &to[j];
                let item = CamItem::CamOperation(op.id);
                // As it was: in this setup, or in the one it came from.
                let before = match own {
                    Some(i) => x.map(|setup| (setup, &from[i])),
                    None => a.cam().find_operation(op.id).map(|(s, o)| {
                        let setup = &a.cam().setups[s];
                        (setup, &setup.operations[o])
                    }),
                };
                let Some((setup, old)) = before else {
                    let place = Some(added_at(previous(j)));
                    out.push(CamChange::new(
                        item,
                        Kind::Added,
                        &op.name,
                        place,
                        Vec::new(),
                        Vec::new(),
                    ));
                    continue;
                };
                let mut fields = compare(
                    a.at(Some(setup)),
                    b.at(y),
                    &operation_form(old),
                    &operation_form(op),
                    "name",
                );
                if own.is_none() {
                    let (was, now) = (one_line(&setup.name), y.map_or("", |s| s.name.as_str()));
                    fields.push(CamField {
                        field: "setup".to_owned(),
                        label: label("setup"),
                        from: json!(setup.id),
                        to: json!(y.map(|s| s.id)),
                        text: format!("moved from {was}"),
                        from_text: was,
                        to_text: one_line(now),
                    });
                }
                let place = (own.is_none() || moved.contains(&j)).then(|| moved_to(previous(j)));
                if fields.is_empty() && place.is_none() {
                    continue;
                }
                CamChange::new(item, Kind::Modified, &op.name, place, fields, Vec::new())
            }
            (None, None) => continue,
        };
        out.push(change);
    }
    out
}

/// The toolpath patterns of a setup. A pattern has no id: one is the same
/// as the one before that shares an operation with it (an operation is in
/// one pattern at most).
fn pattern_changes(
    a: &Side,
    b: &Side,
    x: Option<&CamSetup>,
    y: Option<&CamSetup>,
) -> Vec<CamChange> {
    let from = x.map_or(&[][..], |s| &s.patterns[..]);
    let to = y.map_or(&[][..], |s| &s.patterns[..]);
    let mut taken = BTreeSet::new();
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|x| {
            let j = to.iter().enumerate().position(|(j, y)| {
                !taken.contains(&j) && y.operations.iter().any(|id| x.operations.contains(id))
            })?;
            taken.insert(j);
            Some(j)
        })
        .collect();
    let item =
        |p: &CamPattern| CamItem::CamPattern(p.operations.first().copied().unwrap_or_default());
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let (kind, pattern, fields) = match (pair.0.map(|i| &from[i]), pair.1.map(|j| &to[j])) {
            (None, Some(new)) => (Kind::Added, new, Vec::new()),
            (Some(old), None) => (Kind::Deleted, old, Vec::new()),
            (Some(old), Some(new)) => {
                let (Some(x), Some(y)) = (x, y) else { continue };
                let fields = compare(
                    a.at(Some(x)),
                    b.at(Some(y)),
                    &pattern_form(x, old),
                    &pattern_form(y, new),
                    "name",
                );
                if fields.is_empty() {
                    continue;
                }
                (Kind::Modified, new, fields)
            }
            (None, None) => continue,
        };
        let name = pattern.name.as_str();
        out.push(CamChange::new(
            item(pattern),
            kind,
            name,
            None,
            fields,
            Vec::new(),
        ));
    }
    out
}

// Machines, nests, posts and holders.

fn machine_changes(a: &Side, b: &Side) -> Vec<CamChange> {
    let (from, to) = (&a.cam().machines, &b.cam().machines);
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|x| to.iter().position(|y| y.id == x.id))
        .collect();
    let form = |m: &CamMachine| Form::plain(serialized(m)).without(&["id", "tools"]);
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let (kind, machine, fields, items) =
            match (pair.0.map(|i| &from[i]), pair.1.map(|j| &to[j])) {
                (None, Some(new)) => (Kind::Added, new, Vec::new(), Vec::new()),
                (Some(old), None) => (Kind::Deleted, old, Vec::new(), Vec::new()),
                (Some(old), Some(new)) => {
                    let fields = compare(
                        a.at(None),
                        b.at(None),
                        &form(old),
                        &form(new),
                        "machine.name",
                    );
                    let tools = tool_changes(a, b, old, new);
                    if fields.is_empty() && tools.is_empty() {
                        continue;
                    }
                    (Kind::Modified, new, fields, tools)
                }
                (None, None) => continue,
            };
        let item = CamItem::CamMachine(machine.id.clone());
        let name = machine.machine.name.as_str();
        out.push(CamChange::new(item, kind, name, None, fields, items));
    }
    out
}

/// The tools of a machine by their numbers, each named by its number and
/// name.
fn tool_changes(a: &Side, b: &Side, old: &CamMachine, new: &CamMachine) -> Vec<CamChange> {
    let numbers: BTreeSet<u32> = old
        .tools
        .tools
        .iter()
        .chain(&new.tools.tools)
        .map(|tool| tool.number)
        .collect();
    let mut out = Vec::new();
    for number in numbers {
        let name = |machine| tool_name(machine, number).unwrap_or_default();
        let (kind, name, fields) = match (old.tools.get(number), new.tools.get(number)) {
            (None, Some(_)) => (Kind::Added, name(new), Vec::new()),
            (Some(_), None) => (Kind::Deleted, name(old), Vec::new()),
            (Some(x), Some(y)) => {
                let fields = compare(
                    a.at(None),
                    b.at(None),
                    &Form::plain(serialized(x)),
                    &Form::plain(serialized(y)),
                    "name",
                );
                if fields.is_empty() {
                    continue;
                }
                (Kind::Modified, name(new), fields)
            }
            (None, None) => continue,
        };
        let item = CamItem::CamTool(number);
        out.push(CamChange::new(item, kind, &name, None, fields, Vec::new()));
    }
    out
}

fn nest_changes(a: &Side, b: &Side) -> Vec<CamChange> {
    let (from, to) = (&a.cam().nests, &b.cam().nests);
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|x| to.iter().position(|y| y.id == x.id))
        .collect();
    // The layout is worked out from the rest, as a toolpath is.
    let form = |n: &CamNest| Form::plain(serialized(n)).without(&["id", "layout", "lengths"]);
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let (kind, nest, fields) = match (pair.0.map(|i| &from[i]), pair.1.map(|j| &to[j])) {
            (None, Some(new)) => (Kind::Added, new, Vec::new()),
            (Some(old), None) => (Kind::Deleted, old, Vec::new()),
            (Some(old), Some(new)) => {
                let fields = compare(a.at(None), b.at(None), &form(old), &form(new), "name");
                if fields.is_empty() {
                    continue;
                }
                (Kind::Modified, new, fields)
            }
            (None, None) => continue,
        };
        let item = CamItem::CamNest(nest.id);
        out.push(CamChange::new(
            item,
            kind,
            &nest.name,
            None,
            fields,
            Vec::new(),
        ));
    }
    out
}

/// A post or a holder kept as its file has it: its id and the file's form.
type Kept<'a> = Vec<(&'a String, &'a Value)>;

fn kept<'a>(items: impl Iterator<Item = (&'a String, &'a Value)>) -> Kept<'a> {
    items.collect()
}

/// The name in a post's or a holder's file, else its id.
fn kept_name(id: &str, file: &Value) -> String {
    file.get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or(id)
        .to_owned()
}

fn kept_changes(
    a: &Side,
    b: &Side,
    from: &Kept,
    to: &Kept,
    item: &dyn Fn(String) -> CamItem,
) -> Vec<CamChange> {
    let matched: Vec<Option<usize>> = from
        .iter()
        .map(|(x, _)| to.iter().position(|(y, _)| y == x))
        .collect();
    let mut out = Vec::new();
    for pair in merged_order(&matched, to.len()) {
        let (kind, (id, file), fields) = match (pair.0.map(|i| from[i]), pair.1.map(|j| to[j])) {
            (None, Some(new)) => (Kind::Added, new, Vec::new()),
            (Some(old), None) => (Kind::Deleted, old, Vec::new()),
            (Some(old), Some(new)) => {
                let form = |file: &Value| Form::plain(file.clone()).without(&["id"]);
                let fields = compare(a.at(None), b.at(None), &form(old.1), &form(new.1), "name");
                if fields.is_empty() {
                    continue;
                }
                (Kind::Modified, new, fields)
            }
            (None, None) => continue,
        };
        let name = kept_name(id, file);
        out.push(CamChange::new(
            item(id.clone()),
            kind,
            &name,
            None,
            fields,
            Vec::new(),
        ));
    }
    out
}
