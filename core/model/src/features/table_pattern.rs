// SPDX-License-Identifier: MIT
//! Table Pattern (mitcad#2691, `docs/table-patterns.md`): a copy of
//! features (or bodies) for each row of a design table, at the row's place
//! and, for features, built with the row's values.
//!
//! - Element k is row k (from 1); element 0 is the original, which stays.
//!   Copies' faces are `<pattern>:inst<k>(<face>)`, so a later feature that
//!   names a row's copy keeps it while other rows change.
//! - The place: the row's `x` and `y` cells along the axes of the frame (a
//!   plane, a sketch's frame, or the component's XY plane), where the
//!   `anchor` (default the frame's origin) of the originals goes; the
//!   `angle` cell turns the copy about the frame's normal there. A frame
//!   `row<k>` at each copy's place is a mount frame of the pattern
//!   (`F9:mount(row2)`), for joint origins and components.
//! - The values: each `variables` column sets its parameter for the copy
//!   (a clone of the design's parameters with the cell's value, the
//!   parameters that depend on it evaluated again); the sketches the
//!   features use are solved again with them, and the features' tools are
//!   built again in place ([`super::Evaluate::placed_tool`] with the
//!   context's `rebuild_tools`) in that context, through the patterns'
//!   Adjust (`pattern::repeat`, `row_tool`).
//! - A row that is empty, whose cells do not fit or whose copy cannot be
//!   built makes no copy and says so in a warning; an empty table makes
//!   none and says so.
//! - A row leaves out of its copy the features whose suppression
//!   conditions (`suppressed_when`) hold with its values ([`Rows`]); a
//!   feature the design suppresses outright is in no copy. A boolean
//!   parameter takes a column of 0 and 1, or of the texts true and false.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::mapping::map_params;
use super::pattern::{
    Combine, ComputeOption, Element, PatternObjects, changes_sheet, check_join, check_suppressed,
    makes_sheets, makes_surfaces, repeat, repeated, report_element_points,
};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef, FeatureEntry,
    FeatureInfo, FeatureOutput, References, SketchOutput, is_false,
};
use mitcad_vec3::{add, cross, scale, sub};

use crate::datum::DatumPlane;
use crate::expr::{Dims, Expr, ParamKind, ParamType, Unit, Value, text_literal};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters, describe};
use crate::recompute::{Read, Versioned};
use crate::tables::{Table, TableCell};
use crate::transform::Transform;

/// What the name of a row's mount frame begins with, before the row's
/// number (`row2`).
const ROW_FRAME: &str = "row";

/// Whether `name` can name the mount frame of a row: `row<k>`, k from 1,
/// as the pattern names them (`row2`, not `row02`).
pub(super) fn is_row_frame(name: &str) -> bool {
    name.strip_prefix(ROW_FRAME).is_some_and(|k| {
        !k.starts_with('0') && k.bytes().all(|b| b.is_ascii_digit()) && k.parse::<u32>().is_ok()
    })
}

/// Where a table pattern's rows put their copies: the columns of their
/// places and turns, and the frame they are measured in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TablePlacement {
    /// The column of the places along the frame's x axis (lengths;
    /// plain numbers in the design's length unit). Omitted: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<String>,
    /// The column of the places along the frame's y axis. Omitted: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<String>,
    /// The column of the copies' turns about the frame's normal (angles;
    /// plain numbers in degrees). Omitted: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<String>,
    /// The plane whose origin and axes the places are measured from.
    /// Omitted (and no `sketch`): the component's XY plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// A sketch whose frame the places are measured in, instead of a
    /// plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    /// The point of the originals that a row's place is the place of.
    /// Omitted: the frame's origin (the original stands at the row
    /// (0, 0)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<GeomRef>,
}

impl TablePlacement {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TablePatternDef<P = ParamId> {
    /// Features (built again with each row's values) or bodies (copied).
    pub objects: PatternObjects,
    /// The name of a table of the design.
    pub table: String,
    #[serde(default, skip_serializing_if = "TablePlacement::is_default")]
    pub placement: TablePlacement,
    /// The parameters each row sets for its copy, by column: `{"W":
    /// "Pocket_W"}`.
    #[serde(default = "BTreeMap::new", skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, P>,
    /// Rows left out, by their numbers (from 1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppressed_elements: Vec<u32>,
    /// Joins each copy of a body to its original where they touch, as a
    /// rectangular pattern's `combine` (mitcad#5483); bodies only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// With `combine`: a copy joins every body of the pattern it touches,
    /// as a rectangular pattern's `combine_any` (mitcad#5483).
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
}

/// The variables' parameters, each under the slot `variables.<column>`.
fn map_variables<P, Q, E>(
    variables: &BTreeMap<String, P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<BTreeMap<String, Q>, E> {
    let mut out = BTreeMap::new();
    for (column, value) in variables {
        out.insert(column.clone(), f(&format!("variables.{column}"), value)?);
    }
    Ok(out)
}

impl<P> TablePatternDef<P> {
    pub const TYPE: &'static str = "table_pattern";
    pub const BASE_NAME: &'static str = "TablePattern";

    map_params! {
        TablePatternDef {
            objects: clone,
            table: clone,
            placement: clone,
            variables: with(map_variables),
            suppressed_elements: clone,
            combine: copy,
            combine_any: copy,
        }
    }

    /// Whether it reads the table `name`.
    pub fn uses_table(&self, name: &str) -> bool {
        self.table == name
    }

    /// The columns it reads: its places', turns' and variables'.
    pub fn columns(&self) -> Vec<&str> {
        let p = &self.placement;
        [&p.x, &p.y, &p.angle]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .chain(self.variables.keys().map(String::as_str))
            .collect()
    }

    /// Follows a rename of its table (`column` None) or of one of the
    /// table's columns; true when something changed.
    pub fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) -> bool {
        if self.table != table {
            return false;
        }
        let Some(old) = column else {
            new.clone_into(&mut self.table);
            return true;
        };
        let mut changed = false;
        let p = &mut self.placement;
        for name in [&mut p.x, &mut p.y, &mut p.angle].into_iter().flatten() {
            if *name == old {
                new.clone_into(name);
                changed = true;
            }
        }
        if let Some(value) = self.variables.remove(old) {
            self.variables.insert(new.to_owned(), value);
            changed = true;
        }
        changed
    }
}

/// The units of a table pattern's variables in a command (mitcad#2691):
/// each is its named parameter's own, so that a parameter of any kind
/// (a length, an angle, a count, a text) can be one.
pub(crate) fn variable_units(
    params: &Parameters,
    def: &FeatureDef<super::ValueInput>,
) -> BTreeMap<String, Unit> {
    let FeatureDef::TablePattern(pattern) = def else {
        return BTreeMap::new();
    };
    pattern
        .variables
        .iter()
        .filter_map(|(column, value)| {
            let super::ValueInput::Name(name) = value else {
                return None;
            };
            let p = params.get(params.find(name.trim())?)?;
            Some((format!("variables.{column}"), p.unit()))
        })
        .collect()
}

impl FeatureInfo for TablePatternDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.objects.add_references(&mut references);
        let p = &self.placement;
        for reference in p.plane.iter().chain(p.anchor.iter()) {
            reference.add_to(&mut references);
        }
        references.features.extend(p.sketch);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match &self.objects {
            PatternObjects::Features { .. } | PatternObjects::Bodies { .. } => {
                self.objects.check(ctx)?;
            }
            _ => return Err("select features or bodies".to_owned()),
        }
        if matches!(self.objects, PatternObjects::Bodies { .. }) && !self.variables.is_empty() {
            return Err(
                "only copies of features take a row's values: bodies are copied as they are"
                    .to_owned(),
            );
        }
        if self.table.trim().is_empty() {
            return Err("no table selected".to_owned());
        }
        if self.columns().iter().any(|c| c.trim().is_empty()) {
            return Err("a column's name is empty".to_owned());
        }
        let p = &self.placement;
        if p.plane.is_some() && p.sketch.is_some() {
            return Err("give the places' plane or their sketch, not both".to_owned());
        }
        if let Some(plane) = &p.plane {
            plane.check(ctx, Want::Plane)?;
        }
        if let Some(sketch) = p.sketch {
            ctx.sketch(sketch)?;
        }
        if let Some(anchor) = &p.anchor {
            anchor.check(ctx, Want::Point)?;
        }
        // Join (mitcad#5483), as a rectangular pattern's.
        check_join(ctx, &self.objects, self.combine, self.combine_any)?;
        check_suppressed(&self.suppressed_elements)
    }

    fn creates_bodies(&self) -> bool {
        self.objects.creates_bodies()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        true
    }
}

/// A column the pattern reads: its place in the rows, its name and the
/// unit its numbers are in.
struct Column {
    index: usize,
    name: String,
    unit: Unit,
}

/// A variable: its column and the parameter it sets.
struct Variable {
    column: Column,
    param: ParamId,
    /// The parameter is a boolean: its cells are 0 or 1, or the texts
    /// true and false.
    boolean: bool,
}

/// The columns of the places, the turns and the variables, checked against
/// the table and the parameters.
struct Columns {
    x: Option<Column>,
    y: Option<Column>,
    angle: Option<Column>,
    variables: Vec<Variable>,
}

/// What a column of `unit` holds, for messages: `lengths`, `texts`.
fn kinds(unit: Unit) -> &'static str {
    if unit.is_text() {
        "texts"
    } else if unit.dims() == Dims::LENGTH {
        "lengths"
    } else if unit.dims() == Dims::ANGLE {
        "angles"
    } else if unit.is_unitless() {
        "plain numbers"
    } else {
        "other quantities"
    }
}

/// The column `name` of `table`, whose numbers are of `dims` (lengths or
/// angles); a unitless column's numbers are in `plain`.
fn measure_column(
    table: &Table,
    name: Option<&String>,
    dims: Dims,
    plain: Unit,
) -> Result<Option<Column>, String> {
    let Some(name) = name else {
        return Ok(None);
    };
    let index = table
        .column_index(name)
        .ok_or_else(|| format!("table {} has no column {name}", table.name))?;
    let unit = table.columns[index].unit;
    let wanted = if dims == Dims::ANGLE {
        "angles"
    } else {
        "lengths"
    };
    if unit.is_text() {
        return Err(format!(
            "column {}.{name} holds texts, not {wanted}",
            table.name
        ));
    }
    let unit = if unit.is_unitless() {
        plain
    } else if unit.dims() == dims {
        unit
    } else {
        return Err(format!(
            "column {}.{name} holds {}, not {wanted}",
            table.name,
            kinds(unit)
        ));
    };
    Ok(Some(Column {
        index,
        name: name.clone(),
        unit,
    }))
}

impl Columns {
    /// The columns pattern `uid` of the definition `def` reads.
    fn of(
        def: &TablePatternDef,
        uid: FeatureUid,
        table: &Table,
        params: &Parameters,
    ) -> Result<Self, String> {
        let length = Unit::of_length(params.context().default_length_unit);
        let p = &def.placement;
        let x = measure_column(table, p.x.as_ref(), Dims::LENGTH, length)?;
        let y = measure_column(table, p.y.as_ref(), Dims::LENGTH, length)?;
        let angle = measure_column(table, p.angle.as_ref(), Dims::ANGLE, Unit::DEG)?;
        let mut variables: Vec<Variable> = Vec::with_capacity(def.variables.len());
        for (name, id) in &def.variables {
            let index = table
                .column_index(name)
                .ok_or_else(|| format!("table {} has no column {name}", table.name))?;
            let column_unit = table.columns[index].unit;
            let param = params
                .get(*id)
                .ok_or_else(|| format!("the parameter of column {name} does not exist"))?;
            let pname = param.name();
            if params.owner(*id) == Some(uid) {
                return Err(format!(
                    "column {name} must set a parameter of the design, not a value"
                ));
            }
            if param.kind() == ParamKind::Reference {
                return Err(format!(
                    "{pname} is measured by its sketch and cannot be set by column {name}"
                ));
            }
            if let Some(other) = variables.iter().find(|v| v.param == *id) {
                return Err(format!(
                    "{pname} is set by two columns, {} and {name}",
                    other.column.name
                ));
            }
            let unit = param.unit();
            let boolean = param.value_type() == ParamType::Boolean;
            let unit = match (column_unit.is_text(), unit.is_text()) {
                (true, true) => unit,
                // A boolean takes the texts true and false (mitcad#2691).
                (true, false) if boolean => unit,
                (false, false) if column_unit.is_unitless() => unit,
                (false, false) if column_unit.dims() == unit.dims() => column_unit,
                _ => {
                    return Err(format!(
                        "column {}.{name} holds {}, but {pname} is {}",
                        table.name,
                        kinds(column_unit),
                        describe(unit)
                    ));
                }
            };
            variables.push(Variable {
                column: Column {
                    index,
                    name: name.clone(),
                    unit,
                },
                param: *id,
                boolean,
            });
        }
        Ok(Self {
            x,
            y,
            angle,
            variables,
        })
    }
}

/// A number cell of a placement column, in millimetres or radians; 0
/// without the column.
fn number(cells: &[TableCell], column: Option<&Column>) -> Result<f64, String> {
    let Some(column) = column else {
        return Ok(0.0);
    };
    match &cells[column.index] {
        TableCell::Number(n) => Ok(column.unit.to_canonical(*n)),
        TableCell::Empty => Err(format!("its {} cell is empty", column.name)),
        TableCell::Text(_) => Err(format!("its {} cell is a text", column.name)),
    }
}

/// A boolean parameter's value from a cell: 1 for 1 or the text true, 0
/// for 0 or false (in any letter case); None for other cells.
fn truth(cell: &TableCell) -> Option<f64> {
    match cell {
        TableCell::Number(n) if *n == 0.0 || *n == 1.0 => Some(*n),
        TableCell::Text(text) if text.trim().eq_ignore_ascii_case("true") => Some(1.0),
        TableCell::Text(text) if text.trim().eq_ignore_ascii_case("false") => Some(0.0),
        _ => None,
    }
}

/// The values one row gives its copy: the design's parameters with the
/// row's cells set, and the sketches solved again with them.
pub(crate) struct RowValues {
    /// The row as messages name it: `3 (M5)`; a pattern's copy's number.
    label: String,
    /// The values of a pattern's copy that steps parameters (mitcad#5440,
    /// `pattern_steps`), which messages call a copy, not a row.
    copy: bool,
    params: Parameters,
    /// The design's sketches with those solved again; None when none was.
    sketches: Option<BTreeMap<FeatureUid, Versioned<Arc<SketchOutput>>>>,
    /// The parameters whose values the row changed.
    changed: BTreeSet<ParamId>,
    /// The sketches solved again.
    redone: BTreeSet<FeatureUid>,
}

impl RowValues {
    /// Why the row makes no copy, in words.
    pub(crate) fn failed(&self, why: &str) -> String {
        if self.copy {
            format!("copy {} is left out: {why}", self.label)
        } else {
            no_copy(&self.label, why)
        }
    }

    /// Why the row's copy is without one of the features, in words.
    pub(crate) fn without(&self, why: &str) -> String {
        if self.copy {
            format!("copy {}: {why}, so it is without it", self.label)
        } else {
            format!("row {}: {why}, so its copy is without it", self.label)
        }
    }

    /// The design's parameters with the row's values set (mitcad#5454: a
    /// stepped pattern's copy's values are set on them).
    pub(crate) fn params(&self) -> &Parameters {
        &self.params
    }

    /// The parameters whose values the row changed.
    pub(crate) fn changed(&self) -> &BTreeSet<ParamId> {
        &self.changed
    }

    /// The row or copy as a message starts with it: `row 3 (M5)`, `copy 4`.
    fn named(&self) -> String {
        let noun = if self.copy { "copy" } else { "row" };
        format!("{noun} {}", self.label)
    }
}

fn no_copy(label: &str, why: &str) -> String {
    format!("row {label} makes no copy: {why}")
}

/// A table pattern's rows' values by element number (the row's number),
/// and the features the rows leave out of their copies.
pub(crate) struct Rows {
    values: BTreeMap<u32, RowValues>,
    /// The features some rows leave out and others build, by the rows
    /// that leave them out.
    left_out: BTreeMap<FeatureUid, BTreeSet<u32>>,
    /// The features no row builds.
    nowhere: BTreeSet<FeatureUid>,
    /// The values of a stepped pattern's suppressed copies (mitcad#5891):
    /// not built into the result, only measured for the dots that restore
    /// them (`pattern::suppressed_copy_boxes`), as the copies' places follow
    /// their values.
    suppressed: BTreeMap<u32, RowValues>,
}

impl Rows {
    pub(crate) fn get(&self, element: u32) -> Option<&RowValues> {
        self.values.get(&element)
    }

    /// The values of the suppressed copies of a stepped pattern
    /// (mitcad#5891), by element number.
    pub(crate) fn suppressed(&self) -> &BTreeMap<u32, RowValues> {
        &self.suppressed
    }

    /// These rows with the values of a stepped pattern's suppressed copies
    /// (mitcad#5891).
    pub(crate) fn with_suppressed(mut self, suppressed: BTreeMap<u32, RowValues>) -> Self {
        self.suppressed = suppressed;
        self
    }

    /// Whether no row's copy has the feature `uid`.
    pub(crate) fn builds_nowhere(&self, uid: FeatureUid) -> bool {
        self.nowhere.contains(&uid)
    }

    /// Whether some row leaves a feature out that others build.
    pub(crate) fn leaves_out_some(&self) -> bool {
        !self.left_out.is_empty()
    }

    /// Whether the copy of row `element` is without the feature `uid`.
    pub(crate) fn leaves_out(&self, element: u32, uid: FeatureUid) -> bool {
        self.nowhere.contains(&uid)
            || self
                .left_out
                .get(&uid)
                .is_some_and(|rows| rows.contains(&element))
    }
}

/// The features of the objects, those of patterns among them and those
/// patterns, each once.
fn object_features<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    objects: &PatternObjects,
) -> Vec<Arc<FeatureEntry>> {
    let PatternObjects::Features { features } = objects else {
        return Vec::new();
    };
    let mut out: Vec<Arc<FeatureEntry>> = Vec::new();
    let mut todo: Vec<(FeatureUid, usize)> = features.iter().rev().map(|f| (*f, 0)).collect();
    while let Some((uid, depth)) = todo.pop() {
        if depth > 32 || out.iter().any(|e| e.uid == uid) {
            continue;
        }
        let Ok(entry) = ctx.feature_entry(uid) else {
            continue;
        };
        if let Some((PatternObjects::Features { features }, _)) = repeated(&entry.def) {
            todo.extend(features.iter().rev().map(|f| (*f, depth + 1)));
        }
        out.push(entry);
    }
    out
}

/// Whether a suppression condition holds with a row's values. The
/// parameters it names are read with the design's values, as the row's
/// other reads are; the tables it reads, once for all rows
/// ([`read_condition_tables`]).
fn holds_in_row<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    text: &str,
    row: &RowValues,
) -> Result<bool, String> {
    let params = ctx.env.params;
    if let Ok(expr) = Expr::parse(text) {
        for name in expr.references() {
            if let Some(id) = params.find(name) {
                ctx.reads.push(Read::Param(id, params.read_bits(id)));
                read_copy_formula(ctx, id);
            }
        }
    }
    let value = row
        .params
        .table()
        .evaluate_value(text)
        .map_err(|e| e.to_string())?;
    match value {
        Value::Number(q) => Ok(q.value != 0.0),
        Value::Text(_) => Err(format!(
            "“{text}” gives a text; a condition gives a number (true when not 0)"
        )),
    }
}

/// Reads the tables a suppression condition looks values up in itself
/// (mitcad#6715): with the rows' values their cells can say something else
/// than with the design's, so a change of one evaluates the pattern again.
fn read_condition_tables<K: Kernel>(ctx: &mut EvalContext<'_, K>, text: &str) {
    let Ok(expr) = Expr::parse(text) else {
        return;
    };
    let names: BTreeSet<&str> = expr
        .table_references()
        .into_iter()
        .map(|(table, _)| table)
        .collect();
    for name in names {
        // A table the design lacks: the row's warning says so.
        let _ = ctx.table(name);
    }
}

/// The features each made row (`elements`) leaves out of its copy: those
/// whose suppression conditions hold with the row's values, else (no
/// condition, a row without values or a condition that gives none) those
/// the design suppresses. A fillet, a chamfer, a pattern or a sheet metal
/// feature the design suppresses is in no copy: its copies are made from
/// its own result. Returns the features some rows leave out, by those
/// rows, and those all of them leave out.
fn leave_outs<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &[Arc<FeatureEntry>],
    elements: &[Element],
    rows: &BTreeMap<u32, RowValues>,
) -> (BTreeMap<FeatureUid, BTreeSet<u32>>, BTreeSet<FeatureUid>) {
    let mut left_out = BTreeMap::new();
    let mut nowhere = BTreeSet::new();
    for entry in objects {
        // Whether the design builds it: a change of its suppression
        // evaluates the pattern again.
        let version = ctx
            .env
            .result_of(entry.uid)
            .and_then(|r| r.output.as_ref())
            .map(|o| o.version);
        ctx.reads.push(Read::Output(entry.uid, version));
        let condition = ctx.suppression_condition(entry.uid);
        if let Some(text) = condition
            && !rows.is_empty()
        {
            read_condition_tables(ctx, text);
        }
        let from_original = super::dressup_copies::is_dressup(&entry.def)
            || repeated(&entry.def).is_some()
            || changes_sheet(&entry.def)
            || makes_sheets(&entry.def)
            || makes_surfaces(&entry.def);
        let mut out = BTreeSet::new();
        for element in elements {
            let row = rows.get(&element.index);
            let leaves = match (condition, row) {
                (Some(text), Some(row)) => match holds_in_row(ctx, text, row) {
                    Ok(holds) => holds,
                    Err(e) => {
                        let (label, name) = (&row.label, &entry.name);
                        ctx.warn(format!(
                            "row {label}: {name}: suppress when: {e}; its copy follows the design"
                        ));
                        entry.suppressed
                    }
                },
                _ => entry.suppressed,
            };
            if !leaves
                && entry.suppressed
                && from_original
                && let Some(row) = row
            {
                ctx.warn(row.without(&format!(
                    "{} is suppressed in the design, and its copies are made from it",
                    entry.name
                )));
            }
            if leaves || (entry.suppressed && from_original) {
                out.insert(element.index);
            }
        }
        if out.len() == elements.len() {
            nowhere.insert(entry.uid);
        } else if !out.is_empty() {
            left_out.insert(entry.uid, out);
        }
    }
    (left_out, nowhere)
}

/// Takes a child evaluation's reads as the pattern's own: a parameter's
/// and a sketch's with the design's values, which the cache compares
/// (the rows' values follow from them, the parameters' formulas and the
/// table).
fn adopt<K: Kernel>(ctx: &mut EvalContext<'_, K>, reads: Vec<Read>) {
    let env = ctx.env;
    for read in reads {
        let own = match read {
            Read::Param(id, _) => {
                read_copy_formula(ctx, id);
                Read::Param(id, env.params.read_bits(id))
            }
            Read::Formula(id, set, _) => {
                let formula = env.params.formula_from(id, &set);
                Read::Formula(id, set, formula)
            }
            Read::Sketch(uid, _) => Read::Sketch(uid, env.sketches.get(&uid).map(|s| s.version)),
            // Regions of the row's sketch (mitcad#6080): the design's whole.
            Read::Profiles(read) => {
                let version = env.sketches.get(&read.sketch).map(|s| s.version);
                Read::Sketch(read.sketch, version)
            }
            read => read,
        };
        ctx.reads.push(own);
    }
}

/// The tool of the feature at a copy's place (`transform`), built again
/// with the row's values (Adjust's [`super::Evaluate::placed_tool`] in the
/// row's context, which rebuilds every tool it can). None: the feature
/// cannot build its tool again, and its finished tool is moved (a warning
/// says so when the row changes its values).
pub(crate) fn row_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    row: &RowValues,
    entry: &FeatureEntry,
    feature: FeatureUid,
    transform: &Transform,
) -> Option<Result<K::Shape, String>> {
    let sketches = row.sketches.as_ref().unwrap_or(ctx.env.sketches);
    let env = super::Env {
        params: &row.params,
        sketches,
        ..ctx.env
    };
    let mut child = EvalContext::new(ctx.kernel, ctx.uid, env);
    child.rebuild_tools = true;
    child.pattern_bodies = ctx.pattern_bodies.clone();
    child.objects_before = ctx.objects_before;
    let tool = entry
        .def
        .evaluator::<K>()
        .placed_tool(&mut child, feature, transform);
    let reads = std::mem::take(&mut child.reads);
    let warnings = std::mem::take(&mut child.warnings);
    let unpack = child.unpack_time;
    drop(child);
    adopt(ctx, reads);
    ctx.unpack_time += unpack;
    for warning in warnings {
        ctx.warn(format!("{}: {warning}", row.named()));
    }
    if tool.is_none() {
        warn_kept_sizes(ctx, row, entry);
    }
    tool
}

/// Says that the feature's copy keeps the feature's own sizes where the
/// row changes values the feature takes: its copy is not built again with
/// them (a feature without [`super::Evaluate::placed_tool`], or a Patch's
/// or Boundary Surface's bodies copied as they are, mitcad#4557).
pub(crate) fn warn_kept_sizes<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    row: &RowValues,
    entry: &FeatureEntry,
) {
    let references = entry.def.references();
    for id in &references.params {
        read_copy_formula(ctx, *id);
    }
    let uses = references.params.iter().any(|p| row.changed.contains(p))
        || references.features.iter().any(|f| row.redone.contains(f));
    if uses {
        let values = if row.copy {
            "stepped values"
        } else {
            "a row's values"
        };
        ctx.warn(format!(
            "{} cannot be built again with {values}: its copies keep its own sizes",
            entry.name
        ));
    }
}

/// The sketches whose profiles the features take (those of the features
/// of patterns among them too), in timeline order: a row's values solve
/// them again.
pub(crate) fn sketches_of<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    objects: &PatternObjects,
) -> Vec<Arc<FeatureEntry>> {
    let PatternObjects::Features { features } = objects else {
        return Vec::new();
    };
    let mut out: Vec<Arc<FeatureEntry>> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut todo: Vec<(FeatureUid, usize)> = features.iter().map(|f| (*f, 0)).collect();
    while let Some((uid, depth)) = todo.pop() {
        if depth > 32 || !seen.insert(uid) {
            continue;
        }
        let Ok(entry) = ctx.feature_entry(uid) else {
            continue;
        };
        if let Some((PatternObjects::Features { features }, _)) = repeated(&entry.def) {
            todo.extend(features.iter().map(|f| (*f, depth + 1)));
            continue;
        }
        for reference in entry.def.info().references().features {
            if let Ok(sketch) = ctx.feature_entry(reference)
                && matches!(sketch.def, FeatureDef::Sketch(_))
                && !out.iter().any(|s| s.uid == sketch.uid)
            {
                out.push(sketch);
            }
        }
    }
    let env = ctx.env;
    out.sort_by_key(|s| env.index.position(env.features, s.uid));
    out
}

/// What the values of a pattern's copies are worked out from besides those
/// the copies set, a row's cells (mitcad#6721) or stepped parameters
/// (mitcad#6729).
#[derive(Debug, Default)]
pub(crate) struct RowInputs {
    /// The tables that a parameter a copy works out again looks values up
    /// in.
    pub(crate) tables: BTreeSet<String>,
    /// The parameters a copy works out again: those set and every one that
    /// depends on one, directly or through others.
    follow: BTreeSet<ParamId>,
    /// The other parameters these name, whose values the copies leave as
    /// the design has them.
    params: BTreeSet<ParamId>,
}

impl RowInputs {
    /// The inputs of the copies' values with the parameters `set` set.
    /// With other values these can give something else than with the
    /// design's, so what they are worked out from counts, not their values
    /// in the design. (A set parameter counts whole, its limits being
    /// worked out for the copy too.)
    fn of(set: &BTreeSet<ParamId>, params: &Parameters) -> Self {
        let mut inputs = Self::default();
        if set.is_empty() {
            return inputs;
        }
        inputs.follow.clone_from(set);
        // Each parameter comes after those it names.
        for id in params.table().evaluation_order() {
            let Some(param) = params.get(id) else {
                continue;
            };
            let named = param.dependencies();
            if !inputs.follow.contains(&id) && !named.iter().any(|d| inputs.follow.contains(d)) {
                continue;
            }
            inputs.follow.insert(id);
            let tables = param.table_references().into_iter();
            inputs.tables.extend(tables.map(|(t, _)| t.to_owned()));
            inputs.params.extend(named.iter().copied());
        }
        let follow = &inputs.follow;
        inputs.params.retain(|id| !follow.contains(id));
        inputs
    }
}

/// Reads what the values of copies that set the parameters `set` are worked
/// out from as the pattern's own (mitcad#6721, mitcad#6729), also for a
/// copy whose values fail: the tables they are looked up in, the formulas
/// of the parameters worked out again and the values of the others those
/// name. A change of one evaluates the pattern again where the design's
/// values stay. Before the values are set; the parameters set earlier in
/// the evaluation are read once.
pub(super) fn read_copy_inputs<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: impl IntoIterator<Item = ParamId>,
) {
    let before = ctx.copy_params.len();
    ctx.copy_params.extend(set);
    if ctx.copy_params.len() == before {
        return;
    }
    // What was read not to follow the ones before can follow the new ones.
    ctx.copy_formulas.clear();
    let params = ctx.env.params;
    let inputs = RowInputs::of(&ctx.copy_params, params);
    for name in &inputs.tables {
        // A table the design lacks: the copy's warning says so.
        let _ = ctx.table(name);
    }
    for id in inputs.follow {
        read_copy_formula(ctx, id);
    }
    for id in inputs.params {
        ctx.reads.push(Read::Param(id, params.read_bits(id)));
        read_copy_formula(ctx, id);
    }
}

/// Reads how a parameter that a copy takes follows the ones the copies set
/// (mitcad#6729): an edit that makes it follow them, stop following them or
/// follow them otherwise evaluates the pattern again, also where its value
/// in the design stays.
fn read_copy_formula<K: Kernel>(ctx: &mut EvalContext<'_, K>, id: ParamId) {
    if ctx.copy_params.is_empty() || !ctx.copy_formulas.insert(id) {
        return;
    }
    let set: Vec<ParamId> = ctx.copy_params.iter().copied().collect();
    let formula = ctx.env.params.formula_from(id, &set);
    ctx.reads.push(Read::Formula(id, set, formula));
}

impl TablePatternDef {
    /// The inputs of the rows' values (mitcad#6721): those of the columns'
    /// parameters and of every parameter that depends on one.
    pub(crate) fn row_inputs(&self, params: &Parameters) -> RowInputs {
        RowInputs::of(&self.variables.values().copied().collect(), params)
    }
}

/// The values of row `r` (from 0): the design's parameters with the row's
/// cells set, and the sketches that use a changed parameter solved again.
fn row_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    table: &Table,
    r: usize,
    columns: &Columns,
    sketches: &[Arc<FeatureEntry>],
) -> Result<RowValues, String> {
    let (params, changed) = row_set(ctx.env.params, &table.rows[r], columns)?;
    solved_values(ctx, table.row_label(r), false, params, changed, sketches)
}

/// The design's parameters `design` with a row's `cells` set, and the
/// parameters whose values that changed.
fn row_set(
    design: &Parameters,
    cells: &[TableCell],
    columns: &Columns,
) -> Result<(Parameters, BTreeSet<ParamId>), String> {
    let mut params = design.clone();
    let mut changed = BTreeSet::new();
    for variable in &columns.variables {
        let name = params.name(variable.param);
        let column = &variable.column;
        let cell = &cells[column.index];
        let set = match cell {
            TableCell::Empty => return Err(format!("its {} cell is empty", column.name)),
            _ if variable.boolean => {
                let Some(value) = truth(cell) else {
                    let shown = cell.display(column.unit);
                    return Err(format!(
                        "its {} cell is {shown}: {name} is a boolean, 0 or 1 (true or false)",
                        column.name
                    ));
                };
                params.set_value(variable.param, value)
            }
            TableCell::Number(n) => params.set_value(variable.param, column.unit.to_canonical(*n)),
            TableCell::Text(text) => params.set_expression(variable.param, &text_literal(text)),
        };
        changed.extend(set.map_err(|e| format!("{name}: {e}"))?);
    }
    Ok((params, changed))
}

/// The parameters a table pattern `uid` (`def`) built the copy of its
/// element `element` with, and those the row changed, read after it was
/// computed: from its table and the design's parameters `design`
/// (mitcad#6730, `document/copied_holes.rs`). None for a pattern whose rows
/// set no parameters, and where the row gives none.
pub(crate) fn row_parameters(
    def: &TablePatternDef,
    uid: FeatureUid,
    table: &Table,
    design: &Parameters,
    element: usize,
) -> Option<(Parameters, BTreeSet<ParamId>)> {
    if def.variables.is_empty() {
        return None;
    }
    let cells = table.rows.get(element.checked_sub(1)?)?;
    let columns = Columns::of(def, uid, table, design).ok()?;
    row_set(design, cells, &columns).ok()
}

/// Whether a table pattern `uid` (`def`) left a feature with the
/// suppression condition `condition` out of the copy of its element
/// `element`, read after it was computed as [`row_parameters`]
/// (mitcad#6736). A condition that gives no value there follows the
/// design, as [`leave_outs`] takes it: not left out, for a feature the
/// design builds.
pub(crate) fn row_leaves_out(
    def: &TablePatternDef,
    uid: FeatureUid,
    table: &Table,
    design: &Parameters,
    element: usize,
    condition: &str,
) -> bool {
    row_parameters(def, uid, table, design, element).is_some_and(|(params, _)| {
        matches!(
            params.table().evaluate_value(condition),
            Ok(Value::Number(q)) if q.value != 0.0
        )
    })
}

/// The values of a pattern's copy that steps parameters (mitcad#5440):
/// `params` the design's with the stepped values set (`changed` the
/// parameters that changed with them), the sketches that use a changed
/// parameter solved again. Messages name it `copy <label>`.
pub(crate) fn copy_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    label: &str,
    params: Parameters,
    changed: BTreeSet<ParamId>,
    sketches: &[Arc<FeatureEntry>],
) -> Result<RowValues, String> {
    solved_values(ctx, label.to_owned(), true, params, changed, sketches)
}

/// A table pattern's values of a pattern's copies by element number
/// (mitcad#5440): no feature left out of any copy.
pub(crate) fn stepped_rows(values: BTreeMap<u32, RowValues>) -> Rows {
    Rows {
        values,
        left_out: BTreeMap::new(),
        nowhere: BTreeSet::new(),
        suppressed: BTreeMap::new(),
    }
}

/// A row's or a copy's values: the sketches that use a changed parameter
/// solved again with `params`.
fn solved_values<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    label: String,
    copy: bool,
    params: Parameters,
    changed: BTreeSet<ParamId>,
    sketches: &[Arc<FeatureEntry>],
) -> Result<RowValues, String> {
    let named = if copy { "copy" } else { "row" };
    let mut map: Option<BTreeMap<FeatureUid, Versioned<Arc<SketchOutput>>>> = None;
    let mut redone = BTreeSet::new();
    for entry in sketches {
        let used = entry.def.params();
        // Also of a sketch the values leave as it is: its own can come to
        // follow them (mitcad#6729).
        for id in &used {
            read_copy_formula(ctx, *id);
        }
        if !used.iter().any(|p| changed.contains(p)) {
            continue;
        }
        let solved = map.get_or_insert_with(|| ctx.env.sketches.clone());
        let (result, reads, warnings, unpack) = {
            let env = super::Env {
                params: &params,
                sketches: &*solved,
                ..ctx.env
            };
            let mut child = EvalContext::new(ctx.kernel, entry.uid, env);
            let result = entry.def.evaluator::<K>().evaluate(&mut child);
            (
                result,
                std::mem::take(&mut child.reads),
                std::mem::take(&mut child.warnings),
                child.unpack_time,
            )
        };
        adopt(ctx, reads);
        ctx.unpack_time += unpack;
        for warning in warnings {
            ctx.warn(format!("{named} {label}: {}: {warning}", entry.name));
        }
        let output = result
            .map_err(|e| format!("{}: {e}", entry.name))?
            .sketch
            .ok_or_else(|| format!("{} gives no sketch", entry.name))?;
        let version = ctx.env.sketches.get(&entry.uid).map_or(0, |s| s.version);
        solved.insert(
            entry.uid,
            Versioned {
                version,
                value: Arc::new(output),
            },
        );
        redone.insert(entry.uid);
    }
    Ok(RowValues {
        label,
        copy,
        params,
        sketches: map,
        changed,
        redone,
    })
}

impl TablePatternDef {
    /// The frame the places are measured in.
    fn frame<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<DatumPlane, String> {
        let p = &self.placement;
        if let Some(sketch) = p.sketch {
            let frame = ctx.sketch(sketch)?.frame;
            return Ok(DatumPlane {
                origin: frame.origin,
                x_axis: frame.x_axis,
                y_axis: frame.y_axis,
            });
        }
        match &p.plane {
            Some(plane) => ctx.plane(plane),
            None => Ok(DatumPlane {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            }),
        }
    }
}

/// A row's copy's transform and its mount frame, from the row's place and
/// turn in the frame.
fn row_place(
    cells: &[TableCell],
    columns: &Columns,
    frame: &DatumPlane,
    anchor: [f64; 3],
) -> Result<(Transform, Transform), String> {
    let x = number(cells, columns.x.as_ref())?;
    let y = number(cells, columns.y.as_ref())?;
    let angle = number(cells, columns.angle.as_ref())?;
    let place = add(
        frame.origin,
        add(scale(frame.x_axis, x), scale(frame.y_axis, y)),
    );
    let normal = cross(frame.x_axis, frame.y_axis);
    let moved = Transform::translation(sub(place, anchor));
    let turn = Transform::rotation(place, normal, angle).ok_or("the frame has no normal")?;
    let transform = turn.after(&moved);
    if !transform.is_finite() {
        return Err("its place is not finite".to_owned());
    }
    let mount = crate::joints::frame(place, turn.apply_vector(frame.x_axis), normal);
    Ok((transform, mount))
}

impl<K: Kernel> Evaluate<K> for TablePatternDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let table = ctx.table(&self.table)?;
        let columns = Columns::of(self, ctx.uid, table, ctx.env.params)?;
        read_copy_inputs(ctx, self.variables.values().copied());
        let frame = self.frame(ctx)?;
        let anchor = match &self.placement.anchor {
            Some(anchor) => ctx.point(anchor)?,
            None => frame.origin,
        };
        let sketches = if columns.variables.is_empty() {
            Vec::new()
        } else {
            sketches_of(ctx, &self.objects)
        };
        let mut all = vec![Transform::IDENTITY];
        let mut elements = Vec::new();
        let mut rows = BTreeMap::new();
        let mut mounts = BTreeMap::new();
        for (r, cells) in table.rows.iter().enumerate() {
            let index =
                u32::try_from(r + 1).map_err(|_| "the table has too many rows".to_owned())?;
            let label = table.row_label(r);
            let placed = row_place(cells, &columns, &frame, anchor);
            all.push(placed.as_ref().map_or(Transform::IDENTITY, |(t, _)| *t));
            if self.suppressed_elements.contains(&index) {
                continue;
            }
            if cells.iter().all(TableCell::is_empty) {
                ctx.warn(format!("row {label} is empty: it makes no copy"));
                continue;
            }
            let (transform, mount) = match placed {
                Ok(placed) => placed,
                Err(why) => {
                    ctx.warn(no_copy(&label, &why));
                    continue;
                }
            };
            if !columns.variables.is_empty() {
                match row_values(ctx, table, r, &columns, &sketches) {
                    Ok(values) => {
                        rows.insert(index, values);
                    }
                    Err(why) => {
                        ctx.warn(no_copy(&label, &why));
                        continue;
                    }
                }
            }
            elements.push(Element {
                index,
                transform,
                cell: None,
            });
            mounts.insert(format!("{ROW_FRAME}{index}"), mount);
        }
        ctx.elements = all;
        if elements.is_empty() {
            if table.rows.is_empty() {
                ctx.warn(format!(
                    "table {} has no rows: the pattern makes no copies",
                    table.name
                ));
            }
            report_element_points(ctx, &self.objects);
            return Ok(FeatureOutput {
                extras: Extras::of_mounts(mounts),
                ..FeatureOutput::default()
            });
        }
        let objects = object_features(ctx, &self.objects);
        let (left_out, nowhere) = leave_outs(ctx, &objects, &elements, &rows);
        let outer = if rows.is_empty() && left_out.is_empty() && nowhere.is_empty() {
            ctx.table_rows.take()
        } else {
            ctx.table_rows.replace(Arc::new(Rows {
                values: rows,
                left_out,
                nowhere,
                suppressed: BTreeMap::new(),
            }))
        };
        let output = repeat(
            ctx,
            &self.objects,
            ComputeOption::Adjust,
            false,
            &elements,
            Combine::of(self.combine, self.combine_any),
            None,
            &[],
        );
        ctx.table_rows = outer;
        let mut output = output?;
        report_element_points(ctx, &self.objects);
        output.extras.mounts = Extras::of_mounts(mounts).mounts;
        Ok(output)
    }
}
