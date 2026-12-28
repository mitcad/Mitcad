// SPDX-License-Identifier: MIT
//! Tolerance stacks kept in the document (mitcad#7237): a chain of
//! dimensions in one direction, each with its tolerance, that open or close
//! a gap, listed in the browser's Analysis folder and saved in the design
//! file as the other analyses (`analyses.rs`). It is not drawn in the view
//! and never shown, as an interference check: it is calculated whenever it
//! is opened, by the `tolerance_stack` query (`mitcad_model_api`'s
//! `tolerance_stack.rs`, which measures the picks), with the numbers'
//! calculation in [`crate::tolerance_stack`].
//!
//! Here are the definition, its checks, how it follows renames and what
//! goes, and which way a sketch's dimension or an extrusion's distance
//! runs ([`Document::dimension_way`]).
//!
//! - A typed value, tolerance or limit is an expression of the design's
//!   parameters, kept as a binding's is (`bindings.rs`): a rename rewrites
//!   it, and a parameter or a table it uses is not deleted.
//! - A row picked from a dimension names its parameter, one picked from an
//!   annotation the annotation's name. Both follow a rename; they hold
//!   nothing: when the dimension or the annotation is deleted the row is
//!   marked `gone` ([`DocState::mark_gone_stack_rows`]) and stays broken,
//!   never taken for a later one given the same name.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{AnalysisDef, DocState, Document, MeasurePick};
use crate::datum::Vec3;
use crate::expr::{Dims, Expr, Value};
use crate::features::geom_ref::GeomRef;
use crate::features::{FeatureDef, OccurrencePath, is_false};
use crate::ids::ComponentUid;
use crate::iso2768::GeneralClass;
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sketch::{DimensionKind, EntityIndex, EntityKind, Ref};
use crate::tolerance_stack::{
    DEFAULT_CPK, DEFAULT_TRIES, Distribution, check_cpk, check_target, check_tries,
};

/// The most rows a stack takes.
const MOST_ROWS: usize = 200;

/// Whether a row's dimension makes the gap larger or smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackSign {
    /// It is added: a housing's depth.
    Opens,
    /// It is taken off: a part in the housing.
    Closes,
}

/// Where a row's nominal value comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StackSource {
    /// An annotation (a dimension kept in the design) by its name, with its
    /// tolerance unless the row has its own.
    Annotation {
        annotation: String,
        /// The annotation was deleted: the row stays broken.
        #[serde(default, skip_serializing_if = "is_false")]
        gone: bool,
    },
    /// A sketch's dimension or a feature's value by its parameter's name.
    Dimension {
        parameter: String,
        /// The parameter was deleted: the row stays broken.
        #[serde(default, skip_serializing_if = "is_false")]
        gone: bool,
    },
    /// The distance of two faces, edges, vertices or datums along the
    /// stack's direction.
    Measured {
        a: Box<MeasurePick>,
        b: Box<MeasurePick>,
    },
    /// A typed length: a bought part's height.
    Value { value: String },
    /// A coating by its thickness, on one side or on both (`times` 2): the
    /// same thickness counted once or twice.
    Coating {
        thickness: String,
        #[serde(default = "once", skip_serializing_if = "is_once")]
        times: u32,
    },
}

fn once() -> u32 {
    1
}

fn is_once(times: &u32) -> bool {
    *times == 1
}

/// A row's own tolerance; its lengths are expressions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StackTolerance {
    /// ± `value`.
    Symmetric { value: String },
    /// Signed deviations, `upper` over `lower`.
    Deviations { upper: String, lower: String },
    /// An ISO 286 code at the row's nominal value: `H7`, `g6`.
    Fit { code: String },
}

/// A dimension of the chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToleranceStackRow {
    /// What the row is called; what it is picked from when left out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub sign: StackSign,
    pub from: StackSource,
    /// None: the annotation's own, else the stack's general tolerance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<StackTolerance>,
    /// How the simulation spreads it over its tolerance.
    #[serde(default, skip_serializing_if = "is_normal")]
    pub distribution: Distribution,
}

fn is_normal(distribution: &Distribution) -> bool {
    *distribution == Distribution::Normal
}

/// The tolerance of the rows that have none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum GeneralTolerance {
    /// ISO 2768-1 of a class, by the row's size.
    Iso2768 { class: GeneralClass },
    /// ± `value`, an expression.
    Value { value: String },
}

/// The two faces (edges, vertices, datums) of the gap in the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackGap {
    pub a: MeasurePick,
    pub b: MeasurePick,
}

/// A tolerance stack (the module's documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToleranceStackAnalysis {
    /// The stack's direction: a line's direction or a plane's normal, as a
    /// draft analysis' pull; None: between the gap's faces, else between
    /// the first and the last pick of the rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<GeomRef>,
    /// The direction's occurrence, from the design root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// Where the gap is in the model, to compare the rows with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Box<StackGap>>,
    pub rows: Vec<ToleranceStackRow>,
    /// None: a row without a tolerance leaves the stack uncalculated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub general: Option<GeneralTolerance>,
    /// The least and the largest gap allowed, expressions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largest: Option<String>,
    /// The process capability of the statistical and the simulated gap.
    #[serde(default = "default_cpk", skip_serializing_if = "is_default_cpk")]
    pub cpk: f64,
    /// How many random assemblies the simulation makes.
    #[serde(default = "default_tries", skip_serializing_if = "is_default_tries")]
    pub tries: u32,
}

fn default_cpk() -> f64 {
    DEFAULT_CPK
}

fn is_default_cpk(cpk: &f64) -> bool {
    *cpk == DEFAULT_CPK
}

fn default_tries() -> u32 {
    DEFAULT_TRIES
}

fn is_default_tries(tries: &u32) -> bool {
    *tries == DEFAULT_TRIES
}

impl ToleranceStackRow {
    /// What the row is called: its name, else what it is picked from; None
    /// for a row that has only its place in the chain.
    pub fn title(&self) -> Option<&str> {
        let own = self.name.trim();
        if !own.is_empty() {
            return Some(own);
        }
        match &self.from {
            StackSource::Annotation { annotation, .. } => Some(annotation),
            StackSource::Dimension { parameter, .. } => Some(parameter),
            StackSource::Measured { .. }
            | StackSource::Value { .. }
            | StackSource::Coating { .. } => None,
        }
    }

    /// Whether what it was picked from by name was deleted.
    pub fn is_gone(&self) -> bool {
        matches!(
            self.from,
            StackSource::Annotation { gone: true, .. } | StackSource::Dimension { gone: true, .. }
        )
    }

    /// The row's typed expressions (not the name of a picked dimension).
    fn typed(&self) -> Vec<&str> {
        let mut texts: Vec<&str> = match &self.from {
            StackSource::Value { value } => vec![value.as_str()],
            StackSource::Coating { thickness, .. } => vec![thickness.as_str()],
            _ => Vec::new(),
        };
        match &self.tolerance {
            Some(StackTolerance::Symmetric { value }) => texts.push(value),
            Some(StackTolerance::Deviations { upper, lower }) => {
                texts.extend([upper.as_str(), lower.as_str()]);
            }
            Some(StackTolerance::Fit { .. }) | None => {}
        }
        texts
    }

    /// Why the row is none, whatever the design has.
    pub fn check(&self) -> Result<(), String> {
        let needed = |text: &str, why: &str| {
            if text.trim().is_empty() {
                Err(why.to_owned())
            } else {
                Ok(())
            }
        };
        match &self.from {
            StackSource::Annotation { annotation, .. } => {
                needed(annotation, "choose the annotation it is taken from")?;
            }
            StackSource::Dimension { parameter, .. } => {
                needed(parameter, "choose the dimension it is taken from")?;
            }
            StackSource::Measured { a, b } => {
                check_pick(a)?;
                check_pick(b)?;
                if a == b {
                    return Err("its two picks are the same".to_owned());
                }
            }
            StackSource::Value { value } => needed(value, "type its value")?,
            StackSource::Coating { thickness, times } => {
                needed(thickness, "type the coating's thickness")?;
                if !(1..=2).contains(times) {
                    return Err("a coating is counted once or twice".to_owned());
                }
            }
        }
        match &self.tolerance {
            Some(StackTolerance::Symmetric { value }) => needed(value, "type its tolerance"),
            Some(StackTolerance::Deviations { upper, lower }) => {
                needed(upper, "type its upper deviation")?;
                needed(lower, "type its lower deviation")
            }
            Some(StackTolerance::Fit { code }) => crate::iso286::FitCode::parse(code).map(|_| ()),
            None => Ok(()),
        }
    }
}

/// Why a pick has no place along a direction: a whole body, a sketch's
/// geometry, or none at all.
fn check_pick(pick: &MeasurePick) -> Result<(), String> {
    let named = [
        pick.face.is_some(),
        pick.edge.is_some(),
        pick.vertex.is_some(),
    ]
    .iter()
    .filter(|named| **named)
    .count();
    let fits = match (&pick.body, &pick.datum) {
        (Some(_), None) => named == 1,
        (None, Some(datum)) => named == 0 && !datum.trim().is_empty(),
        _ => false,
    };
    if fits && !pick.is_sketch() {
        Ok(())
    } else {
        Err("pick a face, an edge, a vertex, an axis or a plane".to_owned())
    }
}

/// An error of a row with the row it is of: by its name, else by its place
/// in the chain, from 1.
fn of_row(index: usize, row: &ToleranceStackRow, error: &str) -> String {
    let title = row
        .title()
        .map_or_else(|| (index + 1).to_string(), str::to_owned);
    format!("row {title}: {error}")
}

impl ToleranceStackAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.rows.is_empty() {
            return Err("the tolerance stack needs a row".to_owned());
        }
        if self.rows.len() > MOST_ROWS {
            return Err(format!(
                "a tolerance stack has at most {MOST_ROWS} rows, got {}",
                self.rows.len()
            ));
        }
        for (i, row) in self.rows.iter().enumerate() {
            row.check().map_err(|e| of_row(i, row, &e))?;
        }
        if let Some(gap) = &self.gap {
            for pick in [&gap.a, &gap.b] {
                check_pick(pick).map_err(|e| format!("the gap: {e}"))?;
            }
            if gap.a == gap.b {
                return Err("the gap's two picks are the same".to_owned());
            }
        }
        check_cpk(self.cpk)?;
        check_tries(self.tries)
    }

    /// Its typed expressions: what they use is not deleted.
    pub(super) fn typed(&self) -> Vec<&str> {
        let mut texts: Vec<&str> = self
            .rows
            .iter()
            .flat_map(ToleranceStackRow::typed)
            .collect();
        if let Some(GeneralTolerance::Value { value }) = &self.general {
            texts.push(value);
        }
        texts.extend(self.least.as_deref());
        texts.extend(self.largest.as_deref());
        texts
    }

    /// Runs `edit` on every expression and on the names of the picked
    /// dimensions (a name is an expression too): a rename reaches both.
    pub(super) fn edit_texts(&mut self, edit: &mut impl FnMut(&mut String)) {
        for row in &mut self.rows {
            match &mut row.from {
                StackSource::Dimension {
                    parameter,
                    gone: false,
                } => edit(parameter),
                StackSource::Value { value } => edit(value),
                StackSource::Coating { thickness, .. } => edit(thickness),
                _ => {}
            }
            match &mut row.tolerance {
                Some(StackTolerance::Symmetric { value }) => edit(value),
                Some(StackTolerance::Deviations { upper, lower }) => {
                    edit(upper);
                    edit(lower);
                }
                Some(StackTolerance::Fit { .. }) | None => {}
            }
        }
        if let Some(GeneralTolerance::Value { value }) = &mut self.general {
            edit(value);
        }
        self.least.iter_mut().for_each(&mut *edit);
        self.largest.iter_mut().for_each(&mut *edit);
    }

    /// Every pick of a body or a datum: the gap's, then the rows'.
    pub(super) fn picks_mut(&mut self) -> impl Iterator<Item = &mut MeasurePick> {
        let gap = self
            .gap
            .as_deref_mut()
            .into_iter()
            .flat_map(|gap| [&mut gap.a, &mut gap.b]);
        let rows = self
            .rows
            .iter_mut()
            .filter_map(|row| match &mut row.from {
                StackSource::Measured { a, b } => Some([&mut **a, &mut **b]),
                _ => None,
            })
            .flatten();
        gap.chain(rows)
    }
}

/// Which way a dimension's length runs, in the design's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DimensionWay {
    /// Along this direction (either way).
    Along(Vec3),
    /// Any way in the plane with this normal: a radius, a diameter.
    Across(Vec3),
}

/// A stack of the state's analyses with its name.
fn stacks(state: &DocState) -> impl Iterator<Item = (&str, &ToleranceStackAnalysis)> {
    state.analyses.iter().filter_map(|a| match &a.def {
        AnalysisDef::ToleranceStack(stack) => Some((a.name.as_str(), stack)),
        _ => None,
    })
}

fn stacks_mut(state: &mut DocState) -> impl Iterator<Item = &mut ToleranceStackAnalysis> {
    state.analyses.iter_mut().filter_map(|a| match &mut a.def {
        AnalysisDef::ToleranceStack(stack) => Some(stack),
        _ => None,
    })
}

impl DocState {
    /// The tolerance stacks' typed expressions (`bindings.rs`).
    pub(super) fn tolerance_stack_texts(&self) -> Vec<&str> {
        stacks(self).flat_map(|(_, stack)| stack.typed()).collect()
    }

    /// Runs `edit` on the tolerance stacks' expressions and picked
    /// dimensions' names (`bindings.rs`).
    pub(super) fn edit_tolerance_stack_texts(&mut self, edit: &mut impl FnMut(&mut String)) {
        for stack in stacks_mut(self) {
            stack.edit_texts(edit);
        }
    }

    /// The tolerance stacks with a typed expression for which `uses`
    /// holds, in words, for refusing the delete of what they use: `the
    /// tolerance stack End play`.
    pub(super) fn tolerance_stack_users(&self, uses: &dyn Fn(&Expr) -> bool) -> Vec<String> {
        stacks(self)
            .filter(|(_, stack)| {
                stack
                    .typed()
                    .into_iter()
                    .any(|text| Expr::parse(text).is_ok_and(|expr| uses(&expr)))
            })
            .map(|(name, _)| format!("the tolerance stack {name}"))
            .collect()
    }

    /// The tolerance stacks with a row picked from the dimension of this
    /// parameter, in words, for Where Used. They do not keep the parameter
    /// from being deleted: the row is then broken.
    #[doc(hidden)]
    pub fn tolerance_stack_picks_of(&self, parameter: &str) -> Vec<String> {
        stacks(self)
            .filter(|(_, stack)| {
                stack.rows.iter().any(|row| {
                    matches!(&row.from, StackSource::Dimension { parameter: p, gone: false }
                        if p == parameter)
                })
            })
            .map(|(name, _)| format!("the tolerance stack {name}"))
            .collect()
    }

    /// The rows picked from annotations that were renamed follow their new
    /// names (old name, new name).
    pub(super) fn rename_annotations_in_stacks(&mut self, renamed: &[(String, String)]) {
        let new_names: BTreeMap<&str, &str> = renamed
            .iter()
            .map(|(old, new)| (old.as_str(), new.as_str()))
            .collect();
        if new_names.is_empty() {
            return;
        }
        for row in stacks_mut(self).flat_map(|stack| &mut stack.rows) {
            if let StackSource::Annotation {
                annotation,
                gone: false,
            } = &mut row.from
                && let Some(new) = new_names.get(annotation.as_str())
            {
                *annotation = (*new).to_owned();
            }
        }
    }

    /// Marks the rows picked from a dimension or an annotation this edit
    /// deletes as gone: `before` is the state the edit started from. The
    /// next one made may get the deleted one's name (`d5`, `Distance1`); the
    /// row stays broken rather than take its value. Undo restores the row
    /// with what it was picked from.
    pub(crate) fn mark_gone_stack_rows(&mut self, before: &DocState) {
        if stacks(self).next().is_none() {
            return;
        }
        let parameters = &self.parameters;
        let annotations = &self.annotations;
        for analysis in &mut self.analyses {
            let AnalysisDef::ToleranceStack(stack) = &mut analysis.def else {
                continue;
            };
            for row in &mut stack.rows {
                match &mut row.from {
                    // (Still under its old name: renames follow later.)
                    StackSource::Dimension { parameter, gone } if !*gone => {
                        *gone = before
                            .parameters
                            .find(parameter)
                            .is_some_and(|id| parameters.get(id).is_none());
                    }
                    StackSource::Annotation { annotation, gone } if !*gone => {
                        let named =
                            |list: &[super::Annotation]| list.iter().any(|a| a.name == *annotation);
                        *gone = named(&before.annotations) && !named(annotations);
                    }
                    _ => {}
                }
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The millimetres a tolerance stack's expression gives with the
    /// design's parameters; a bare number is in the design's length unit.
    pub fn stack_length(&self, text: &str) -> Result<f64, String> {
        let parameters = self.parameters();
        let table = parameters.table();
        let expr = Expr::parse(text).map_err(|e| e.message())?;
        let value = expr
            .eval_value(table, &parameters.context())
            .map_err(|e| table.eval_message(&e, ""))?;
        let millimetres = match value {
            Value::Number(q) if q.dims == Dims::LENGTH => q.value,
            Value::Number(q) if q.dims == Dims::NONE => {
                q.value * parameters.context().default_length_unit.millimetres()
            }
            Value::Number(_) | Value::Text(_) => {
                return Err("a tolerance stack adds up lengths; this is not a length".to_owned());
            }
        };
        if millimetres.is_finite() {
            Ok(millimetres)
        } else {
            Err("a dimension of the tolerance stack is not a number".to_owned())
        }
    }

    /// Why what a pick of a tolerance stack is on is not there at the
    /// marker: its body, or the occurrence that places it. Whether the face
    /// or edge is found is measured by the query.
    fn stack_pick_check(&self, pick: &MeasurePick) -> Result<(), String> {
        const GONE: &str = "what it was picked from is not in the design at the timeline marker: \
                            pick it again";
        let Some(body) = pick.body else {
            return Ok(());
        };
        if self.body_shape(body).is_none() {
            return Err(GONE.to_owned());
        }
        if let Some(path) = &pick.occurrence {
            let component = path_component(self.assembly(), ComponentUid::ROOT, &path.0)
                .map_err(|_| GONE.to_owned())?;
            if self
                .body_component(body)
                .is_some_and(|owner| owner != component)
            {
                return Err(GONE.to_owned());
            }
        }
        Ok(())
    }

    /// Why what a row is picked from is not there at the marker, in words;
    /// None when it is, or for a typed row.
    pub fn stack_row_gone(&self, row: &ToleranceStackRow) -> Option<String> {
        match &row.from {
            StackSource::Annotation { annotation, gone } => (*gone
                || self.annotation(annotation).is_err())
            .then(|| "the annotation it was picked from is gone: pick it again".to_owned()),
            StackSource::Dimension { parameter, gone } => (*gone
                || self.parameters().find(parameter).is_none())
            .then(|| "the dimension it was picked from is gone: pick it again".to_owned()),
            StackSource::Measured { a, b } => self
                .stack_pick_check(a)
                .and_then(|()| self.stack_pick_check(b))
                .err(),
            StackSource::Value { .. } | StackSource::Coating { .. } => None,
        }
    }

    /// Why a tolerance stack cannot be kept or calculated at the marker, as
    /// far as it is known without measuring: a pick, its direction or its
    /// gap that is gone, an expression that gives no length, a target that
    /// is none.
    pub fn tolerance_stack_check(&self, def: &ToleranceStackAnalysis) -> Result<(), String> {
        for (i, row) in def.rows.iter().enumerate() {
            if let Some(gone) = self.stack_row_gone(row) {
                return Err(of_row(i, row, &gone));
            }
            for text in row.typed() {
                self.stack_length(text).map_err(|e| of_row(i, row, &e))?;
            }
        }
        if let Some(gap) = &def.gap {
            for pick in [&gap.a, &gap.b] {
                self.stack_pick_check(pick)
                    .map_err(|e| format!("the gap: {e}"))?;
            }
        }
        if let Some(direction) = &def.direction {
            self.pull_direction(direction, def.occurrence.as_ref())
                .map_err(|e| format!("the direction: {e}"))?;
        }
        if let Some(GeneralTolerance::Value { value }) = &def.general {
            self.stack_length(value)
                .map_err(|e| format!("the general tolerance: {e}"))?;
        }
        let limit = |text: &Option<String>, what: &str| {
            text.as_deref()
                .map(|text| self.stack_length(text))
                .transpose()
                .map_err(|e| format!("{what}: {e}"))
        };
        check_target(
            limit(&def.least, "the least gap")?,
            limit(&def.largest, "the largest gap")?,
        )
    }

    /// Which way the length of a sketch's dimension or an extrusion's
    /// distance runs, by its parameter's name. None when it is not known: a
    /// value of another feature, a user parameter, a component placed
    /// several times or a feature that is not computed.
    pub fn dimension_way(&self, parameter: &str) -> Option<DimensionWay> {
        let id = self.parameters().find(parameter)?;
        let owner = self.parameters().owner(id)?;
        let entry = self.state.entry(owner)?;
        let way = match &entry.def {
            FeatureDef::Sketch(def) => {
                let dimension = def
                    .dimensions
                    .iter()
                    .find(|d| d.value == Some(id) || d.reference == Some(id))?;
                let frame = self.sketch_output(owner)?.frame;
                let drawn = self.drawn_sketch(owner, def);
                match flat_way(&dimension.kind, &EntityIndex::new(&drawn.entities))? {
                    FlatWay::Along([x, y]) => DimensionWay::Along(std::array::from_fn(|i| {
                        x * frame.x_axis[i] + y * frame.y_axis[i]
                    })),
                    FlatWay::Across => DimensionWay::Across(frame.normal()),
                }
            }
            FeatureDef::Extrude(def) if def.wrap.is_none() && def.direction.is_none() => {
                let mut along = false;
                let _ = entry.def.map_params(&mut |slot, p: &ParamId| {
                    along |=
                        *p == id && (slot.starts_with("extent.") || slot.starts_with("start."));
                    Ok::<_, ()>(())
                });
                let profile = def.profiles.first().filter(|p| along && p.link.is_none())?;
                DimensionWay::Along(self.sketch_output(profile.sketch)?.frame.normal())
            }
            _ => return None,
        };
        let placement = if entry.component.is_root() {
            crate::transform::Transform::IDENTITY
        } else {
            match self.assembly().paths_to(entry.component).as_slice() {
                [path] => self.path_transform(path),
                _ => return None,
            }
        };
        let placed = |v: Vec3| mitcad_vec3::unit(placement.apply_vector(v));
        Some(match way {
            DimensionWay::Along(v) => DimensionWay::Along(placed(v)?),
            DimensionWay::Across(v) => DimensionWay::Across(placed(v)?),
        })
    }
}

/// [`DimensionWay`] in the sketch's plane.
enum FlatWay {
    Along([f64; 2]),
    Across,
}

/// Which way a sketch's dimension runs; None for an angle, an arc's length
/// and the kinds whose direction is not told.
fn flat_way(kind: &DimensionKind, entities: &EntityIndex<'_>) -> Option<FlatWay> {
    let line = |id| match entities.get(id)?.kind {
        EntityKind::Line { start, end, .. } => Some((entities.point(start)?, entities.point(end)?)),
        _ => None,
    };
    let along = |id| line(id).map(|(a, b)| [b[0] - a[0], b[1] - a[1]]);
    // Square to a line.
    let off = |id| along(id).map(|[x, y]| FlatWay::Along([-y, x]));
    let position = |r: &Ref| match *r {
        Ref::Point(id) => entities.point(id),
        Ref::Mid(id) => line(id).map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]),
        _ => None,
    };
    match kind {
        DimensionKind::Distance { a, b } => {
            let (a, b) = (position(a)?, position(b)?);
            Some(FlatWay::Along([b[0] - a[0], b[1] - a[1]]))
        }
        DimensionKind::HorizontalDistance { .. } => Some(FlatWay::Along([1.0, 0.0])),
        DimensionKind::VerticalDistance { .. } => Some(FlatWay::Along([0.0, 1.0])),
        DimensionKind::Length { line } => along(*line).map(FlatWay::Along),
        DimensionKind::PointLineDistance { line, .. }
        | DimensionKind::TangentDistance { line, .. }
        | DimensionKind::LineDistance { a: line, .. }
        | DimensionKind::LinearDiameter { axis: line, .. } => off(*line),
        DimensionKind::Radius { .. }
        | DimensionKind::Diameter { .. }
        | DimensionKind::ConcentricDistance { .. } => Some(FlatWay::Across),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stack(rows: serde_json::Value) -> ToleranceStackAnalysis {
        serde_json::from_value(json!({"rows": rows})).unwrap()
    }

    #[test]
    fn a_stack_is_written_without_what_it_leaves_as_it_is() {
        let kept = json!({"rows": [
            {"name": "Housing", "sign": "opens", "from": {"type": "value", "value": "52.3 mm"},
             "tolerance": {"type": "symmetric", "value": "0.15"}},
            {"sign": "closes", "from": {"type": "coating", "thickness": "0.02", "times": 2},
             "tolerance": {"type": "deviations", "upper": "0.01", "lower": "0"},
             "distribution": "even"},
            {"sign": "closes", "from": {"type": "dimension", "parameter": "d4"},
             "tolerance": {"type": "fit", "code": "h7"}},
            {"sign": "closes", "from": {"type": "annotation", "annotation": "Distance1"}},
            {"sign": "closes", "from": {"type": "measured",
                "a": {"body": "F2.b0", "face": "F2:end"}, "b": {"datum": "xy"}}},
        ], "general": {"type": "iso2768", "class": "m"}, "least": "0.05", "largest": "0.6"});
        let read: ToleranceStackAnalysis = serde_json::from_value(kept.clone()).unwrap();
        read.check().unwrap();
        assert_eq!((read.cpk, read.tries), (DEFAULT_CPK, DEFAULT_TRIES));
        assert_eq!(serde_json::to_value(&read).unwrap(), kept);
        assert_eq!(
            read.typed(),
            ["52.3 mm", "0.15", "0.02", "0.01", "0", "0.05", "0.6"]
        );
    }

    #[test]
    fn a_row_is_called_by_its_name_else_by_its_pick() {
        let stack = stack(json!([
            {"name": " Ring ", "sign": "closes", "from": {"type": "dimension", "parameter": "d4"}},
            {"sign": "closes", "from": {"type": "dimension", "parameter": "d4"}},
            {"sign": "closes", "from": {"type": "annotation", "annotation": "Distance1"}},
            {"sign": "closes", "from": {"type": "value", "value": "2"}},
        ]));
        let titles: Vec<_> = stack.rows.iter().map(ToleranceStackRow::title).collect();
        assert_eq!(titles, [Some("Ring"), Some("d4"), Some("Distance1"), None]);
    }

    #[test]
    fn settings_that_are_none_are_refused_with_their_row() {
        let refused = |rows: serde_json::Value| stack(rows).check().unwrap_err();
        assert!(refused(json!([])).contains("needs a row"));
        let value = |text: &str| json!({"sign": "opens", "from": {"type": "value", "value": text}});
        assert_eq!(
            refused(json!([value("1"), value(" ")])),
            "row 2: type its value"
        );
        let named = json!({"name": "Paint", "sign": "closes",
            "from": {"type": "coating", "thickness": "0.02", "times": 3}});
        assert_eq!(
            refused(json!([named])),
            "row Paint: a coating is counted once or twice"
        );
        let whole = json!({"sign": "opens", "from": {"type": "measured",
            "a": {"body": "F2.b0"}, "b": {"datum": "xy"}}});
        assert!(refused(json!([whole])).contains("pick a face"));
        let same = json!({"sign": "opens", "from": {"type": "measured",
            "a": {"datum": "xy"}, "b": {"datum": "xy"}}});
        assert!(refused(json!([same])).contains("the same"));
        let code = json!({"sign": "opens", "from": {"type": "value", "value": "25"},
            "tolerance": {"type": "fit", "code": "Q7"}});
        assert!(refused(json!([code])).contains("no fit code"));
        let mut capable = stack(json!([value("1")]));
        capable.cpk = 0.0;
        assert!(capable.check().unwrap_err().contains("process capability"));
    }

    #[test]
    fn a_rename_reaches_expressions_and_picked_dimensions() {
        let mut stack = stack(json!([
            {"sign": "opens", "from": {"type": "dimension", "parameter": "depth"}},
            {"sign": "closes", "from": {"type": "dimension", "parameter": "depth", "gone": true}},
            {"sign": "closes", "from": {"type": "value", "value": "depth / 2"},
             "tolerance": {"type": "symmetric", "value": "depth / 100"}},
        ]));
        stack.least = Some("depth / 50".to_owned());
        stack.edit_texts(&mut |text| *text = text.replace("depth", "height"));
        let read = serde_json::to_value(&stack).unwrap();
        assert_eq!(read["rows"][0]["from"]["parameter"], "height");
        // One that is gone names what it was.
        assert_eq!(read["rows"][1]["from"]["parameter"], "depth");
        assert_eq!(read["rows"][2]["from"]["value"], "height / 2");
        assert_eq!(read["rows"][2]["tolerance"]["value"], "height / 100");
        assert_eq!(read["least"], "height / 50");
    }
}
