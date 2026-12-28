// SPDX-License-Identifier: MIT
//! The file's named values as Mitcad parameters: user parameters, the
//! model parameters of sketch dimensions (`d1`) and the parameters of
//! feature inputs (`param_names`). Each keeps its name where Mitcad allows
//! it (a name Mitcad reserves gets `_` appended, the dots of a name in a
//! namespace become `_`) and its expression, translated. Areas and volumes
//! are powers of Mitcad's lengths; a mass has no Mitcad unit, so a
//! parameter of one does not come in and says so.
//!
//! A dimension's or input's parameter is made by its slot (`d3 = height`):
//! it belongs to the Mitcad feature, as in the file. A value is made when
//! it is first needed: a slot's expression names it, or the file's
//! parameters are all made at the end. One needed before the feature that
//! owns it (a user parameter that names a later dimension) becomes a user
//! parameter, which that slot then uses by name.
//!
//! A number without a unit beside a length (`w - 1`) is in a unit that
//! depends on where the file has the expression ([`Reads`]), and MitCad
//! reads it in the unit of the parameter or of the design. Where the two
//! differ the number gets its unit (mitcad#7173); an expression whose parts
//! cannot be told apart stays as it is, and the report says so
//! ([`Params::unclear`]). `floor`, `ceil`, `round` and `trunc` of a length
//! round in that same unit (mitcad#7185); one of something that cannot be
//! told is an error where the two differ.

use std::collections::{HashMap, HashSet};

use mitcad_model::expr::Unit;
use mitcad_model::{Document, Kernel};
use mitcad_solidcraft::expr::{
    self, Measure, Reading, length_unit, measured, references, translate_reading,
};
use mitcad_solidcraft::inputs::{self, Kind};
use mitcad_solidcraft::sketch::{Constraint, WireConstraint, WireConstraintKind};
use mitcad_solidcraft::{Design, Feature};
use serde::Deserialize;
use serde_json::Value;

use super::report::{ParameterReport, SolidcraftReport};

/// A value of the file by name.
#[derive(Debug, Clone)]
struct Def {
    expr: String,
    unit: String,
    comment: String,
    kind: &'static str,
}

/// Where the file has an expression, which tells the unit it reads a
/// number without one in beside a length (SolidCraft's `val`, `rule_expr`,
/// `eval_def`, `Params::eval` and an equation curve's `defaults`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reads {
    /// A feature: a length in the design's unit, a lone number in
    /// millimetres; a count or an angle in millimetres.
    Feature(Kind),
    /// A sheet metal or plastic rule: as a feature's, in the unit the rule
    /// was typed in (its `units`; none: millimetres).
    Rule(String, Kind),
    /// A joint or an occurrence's move: millimetres.
    Assembly(Kind),
    /// A parameter of this unit: its own unit, and the design's beside
    /// what it does not measure itself.
    Parameter(String),
    /// An equation curve's formula: a length in the design's unit, a lone
    /// number too. `degrees`: its sines take plain numbers in degrees.
    Formula { degrees: bool },
    /// The start or the end of an equation curve's range, a length or not.
    Range { length: bool },
}

/// A name an expression has of its own (`Thickness` in a plastic rule, an
/// equation curve's variable), before any value the file has of that name.
#[derive(Debug, Clone)]
pub(crate) struct Local {
    pub name: &'static str,
    /// What it is in MitCad's language.
    pub text: String,
    pub measure: Measure,
}

const MILLIMETRES: (&str, f64) = ("mm", 1.0);

pub(crate) struct Params {
    /// The design's length unit and its size in mm.
    design: (&'static str, f64),
    /// An expression that came in adds a number without a unit to
    /// something that could not be told to be a length or not, where the
    /// file and MitCad read such a number in different units.
    pub unclear: bool,
    defs: HashMap<String, Def>,
    /// The file's order of its parameters (user ones first).
    order: Vec<String>,
    /// The file's names made, and the Mitcad parameter each is.
    made: HashMap<String, String>,
    /// Being made (a cycle is an error).
    making: HashSet<String>,
    /// The slots given out that define their value (`name = expression`).
    issued: HashSet<String>,
    /// Slots of the feature being added that name parameters: made when
    /// the feature is.
    pending: Vec<(String, String, String)>,
    pub reports: Vec<ParameterReport>,
    /// The next number of a name the import gives a slot the file does not
    /// name (`d<n>` past every `d<n>` of the file), so that no name Mitcad
    /// would give it collides with one of the file's.
    next: usize,
}

/// The named driven dimensions of a sketch, planar and 3D (format 75,
/// `driven-dimension-parameters`): the parameter's name, the value the file
/// measured and whether it is an angle.
fn driven_values(f: &Feature) -> Vec<(String, f64, bool)> {
    let list = |key: &str| {
        f.def
            .pointer(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    let planar = list("/sketch/constraints")
        .iter()
        .filter_map(|v| Constraint::deserialize(v).ok())
        .filter(|c| c.driven)
        .map(|c| (c.driven_param, c.kind.value(), c.kind.is_angle()));
    let spatial = list("/sketch/wire_constraints")
        .iter()
        .filter_map(|v| WireConstraint::deserialize(v).ok())
        .filter(|c| c.driven)
        .map(|c| {
            let angle = matches!(
                c.kind,
                WireConstraintKind::Angle { .. } | WireConstraintKind::PlaneAngle { .. }
            );
            (c.driven_param, c.kind.value(), angle)
        });
    planar
        .chain(spatial)
        .filter_map(|(name, value, angle)| Some((name.filter(|n| !n.is_empty())?, value?, angle)))
        .collect()
}

impl Params {
    pub fn new(design: &Design) -> Self {
        let mut defs = HashMap::new();
        let mut order = Vec::new();
        for p in &design.params {
            order.push(p.name.clone());
            defs.insert(
                p.name.clone(),
                Def {
                    expr: p.expr.clone(),
                    unit: p.unit.clone(),
                    comment: p.comment.clone(),
                    kind: if p.model { "dimension" } else { "user" },
                },
            );
        }
        for f in &design.features {
            let ins = inputs::inputs(&f.def);
            for (name, input) in f.param_names.iter().zip(ins) {
                if name.is_empty() || defs.contains_key(name) {
                    continue;
                }
                order.push(name.clone());
                defs.insert(
                    name.clone(),
                    Def {
                        expr: input.expr,
                        unit: match input.kind {
                            Kind::Length => "mm",
                            Kind::Angle => "deg",
                            Kind::Unitless => "",
                        }
                        .to_owned(),
                        comment: design.param_comments.get(name).cloned().unwrap_or_else(|| {
                            format!("{} {}", f.name, input.label.to_lowercase())
                        }),
                        kind: "input",
                    },
                );
            }
        }
        for (name, value, angle) in design.features.iter().flat_map(driven_values) {
            if defs.contains_key(&name) {
                continue;
            }
            order.push(name.clone());
            defs.insert(
                name,
                Def {
                    expr: if angle {
                        format!("{} deg", value.to_degrees())
                    } else {
                        format!("{value} mm")
                    },
                    unit: if angle { "deg" } else { "mm" }.to_owned(),
                    comment: String::new(),
                    kind: "dimension",
                },
            );
        }
        let next = defs
            .keys()
            .filter_map(|n| n.strip_prefix('d')?.parse::<usize>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        Self {
            design: length_unit(&design.units).unwrap_or(MILLIMETRES),
            unclear: false,
            defs,
            order,
            made: HashMap::new(),
            making: HashSet::new(),
            issued: HashSet::new(),
            pending: Vec::new(),
            reports: Vec::new(),
            next,
        }
    }

    /// The Mitcad name of a file's name.
    pub fn mitcad_name(&self, name: &str) -> String {
        if let Some(m) = self.made.get(name) {
            return m.clone();
        }
        self.own_name(name)
    }

    /// The Mitcad name a file's name gets: a name in a namespace (format
    /// 82, `Plate.Width`) as one word, unless the file has that word too.
    fn own_name(&self, name: &str) -> String {
        if name.contains('.') {
            let word = name.replace('.', "_");
            if !self.defs.contains_key(&word) && mitcad_model::expr::is_valid_name(&word) {
                return word;
            }
        }
        valid_name(name)
    }

    /// What a word of an expression that is no value of the file is in
    /// Mitcad: an area's or a volume's unit (format 70) as a power.
    fn word(&self, name: &str) -> String {
        if !self.defs.contains_key(name)
            && let Some((length, power)) = power_unit(name)
        {
            return format!("((1 {length})^{power})");
        }
        self.own_name(name)
    }

    /// A mass among the words of an expression, which Mitcad has no unit
    /// for: a unit word (format 70) that is no value of the file.
    fn no_mass(&self, words: &[String]) -> Result<(), String> {
        if words
            .iter()
            .any(|w| is_mass(w) && !self.defs.contains_key(w))
        {
            return Err(MASS.to_owned());
        }
        Ok(())
    }

    /// Whether a word of an expression is a unit of an area, a volume or a
    /// mass (format 70) and no value of the file: with the number before it
    /// it is one value (mitcad#7185).
    fn is_unit(&self, name: &str) -> bool {
        !self.defs.contains_key(name) && (power_unit(name).is_some() || is_mass(name))
    }

    /// What a value the file names measures.
    fn measure_of(&self, name: &str) -> Measure {
        match self.defs.get(name) {
            Some(def) => unit_measure(def.unit.trim()),
            None => power_unit(name).map_or(Measure::OTHER, |(_, p)| Measure::length_power(p)),
        }
    }

    /// Where the file has a value: a feature's input, else a parameter.
    fn reads_of(def: &Def) -> Reads {
        if def.kind != "input" {
            return Reads::Parameter(def.unit.clone());
        }
        Reads::Feature(match def.unit.as_str() {
            "mm" => Kind::Length,
            "deg" => Kind::Angle,
            _ => Kind::Unitless,
        })
    }

    /// The units to write in an expression where MitCad reads a number
    /// without one beside a length in `ours` mm.
    fn reading(&self, reads: &Reads, ours: f64) -> Reading {
        let design = self.design;
        let of_kind = |unit, kind: &Kind| match kind {
            Kind::Length => ([MILLIMETRES, unit, MILLIMETRES, MILLIMETRES], true),
            Kind::Angle | Kind::Unitless => ([MILLIMETRES; 4], false),
        };
        let ([lone, length, area, volume], wants_length) = match reads {
            Reads::Feature(kind) => of_kind(design, kind),
            Reads::Rule(units, kind) => of_kind(length_unit(units).unwrap_or(MILLIMETRES), kind),
            Reads::Assembly(kind) => of_kind(MILLIMETRES, kind),
            Reads::Formula { .. } => ([design; 4], true),
            Reads::Range { length } => ([design; 4], *length),
            Reads::Parameter(unit) => {
                let unit = unit.trim();
                let sized = |name| length_unit(name).unwrap_or(design);
                match (length_unit(unit), power_unit(unit)) {
                    (Some(own), _) => ([own, own, design, design], true),
                    (None, Some((own, 2))) => ([design, design, sized(own), design], false),
                    (None, Some((own, _))) => ([design, design, design, sized(own)], false),
                    (None, None) => ([design; 4], unit_measure(unit) == Measure::LENGTH),
                }
            }
        };
        let other =
            |(unit, size): (&'static str, f64)| ((size - ours).abs() > 1e-9 * ours).then_some(unit);
        Reading {
            lone: other(lone),
            length: other(length),
            area: other(area),
            volume: other(volume),
            wants_length,
            degrees: *reads == Reads::Formula { degrees: true },
        }
    }

    /// `expr` in Mitcad's language, every value it names made first, for a
    /// value MitCad reads in the design's own units (a feature's slot).
    pub fn expression<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        expr: &str,
        reads: &Reads,
    ) -> Result<String, String> {
        self.expression_with(doc, expr, reads, &[])
    }

    /// [`Params::expression`] with names of its own.
    pub fn expression_with<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        expr: &str,
        reads: &Reads,
        local: &[Local],
    ) -> Result<String, String> {
        let ours = default_length(doc).1;
        let reading = self.reading(reads, ours);
        self.read(doc, expr, &reading, local)
    }

    fn read<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        expr: &str,
        reading: &Reading,
        local: &[Local],
    ) -> Result<String, String> {
        let own = |n: &str| local.iter().find(|l| l.name == n);
        let words: Vec<String> = references(expr)
            .into_iter()
            .filter(|r| own(r).is_none())
            .collect();
        self.no_mass(&words)?;
        for r in &words {
            self.ensure(doc, r)?;
        }
        let read = translate_reading(
            expr,
            &|n| {
                own(n)
                    .map(|l| l.text.clone())
                    .or_else(|| self.made.get(n).cloned())
                    .unwrap_or_else(|| self.word(n))
            },
            &|n| own(n).map_or_else(|| self.measure_of(n), |l| l.measure),
            &|n| own(n).is_none() && self.is_unit(n),
            *reading,
        )?;
        self.unclear |= read.unclear;
        Ok(read.text)
    }

    /// Whether the file has a value of this name.
    pub fn has(&self, name: &str) -> bool {
        self.defs.contains_key(name)
    }

    /// What an expression of the file measures as the file reads it.
    pub fn measure(&self, expr: &str) -> Measure {
        measured(expr, &|n| self.measure_of(n), &|n| self.is_unit(n))
    }

    /// The design's length unit where MitCad's design is in another: one
    /// of it (`(1 in)`), and how many of MitCad's it is.
    pub fn other_unit<K: Kernel>(&self, doc: &Document<K>) -> Option<(String, String)> {
        let (symbol, ours) = default_length(doc);
        let (unit, size) = self.design;
        ((size - ours).abs() > 1e-9 * ours).then(|| {
            let one = expr::one(unit);
            let ratio = format!("({one} / (1 {symbol}))");
            (one, ratio)
        })
    }

    /// A length of a sheet metal or plastic rule typed in `units`, to be
    /// put into the rule's other expressions: the units of its numbers
    /// written where those are not millimetres. `Thickness` in it is a
    /// length.
    pub fn rule_length(&self, expr: &str, units: &str) -> String {
        match length_unit(units) {
            Some((unit, size)) if size != 1.0 => {
                let of = |n: &str| match n {
                    "Thickness" => Measure::LENGTH,
                    _ => self.measure_of(n),
                };
                expr::as_length(expr, unit, &of, &|n| self.is_unit(n))
            }
            _ => expr.to_owned(),
        }
    }

    /// The value of a slot: `name = expression` for a named value the
    /// feature makes, the name for one made before, else the expression.
    /// `kind`: what the feature wants there.
    pub fn slot<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        name: Option<&str>,
        expr: &str,
        kind: Kind,
    ) -> Result<String, String> {
        let reads = name
            .and_then(|n| self.defs.get(n))
            .map_or(Reads::Feature(kind), Self::reads_of);
        let e = self.expression(doc, expr, &reads)?;
        let Some(name) = name.filter(|n| !n.is_empty()) else {
            return Ok(self.unnamed(doc, &e));
        };
        if let Some(m) = self.made.get(name) {
            return Ok(m.clone());
        }
        let m = self.own_name(name);
        self.claim(doc, &m)?;
        self.pending
            .push((name.to_owned(), m.clone(), expr.to_owned()));
        let slot = format!("{m} = {e}");
        self.issued.insert(slot.clone());
        Ok(slot)
    }

    /// A slot of a Mitcad expression the file does not name: a name of
    /// the import's own (`d<n>` past the file's), so that no name Mitcad
    /// gives it collides with one of the file's in the same command.
    pub fn unnamed<K: Kernel>(&mut self, doc: &Document<K>, e: &str) -> String {
        let name = loop {
            let n = format!("d{}", self.next);
            self.next += 1;
            if doc.parameters().find(&n).is_none() && !self.pending.iter().any(|p| p.1 == n) {
                break n;
            }
        };
        self.pending
            .push((String::new(), name.clone(), e.to_owned()));
        let slot = format!("{name} = {e}");
        self.issued.insert(slot.clone());
        slot
    }

    /// A definition with every value defined once: the model refuses a
    /// second `name = expression`, so a slot used again (in a later set, or
    /// in the feature of the next body) names the value. `None` when it has
    /// no slot twice.
    pub fn defined_once<K: Kernel>(&self, doc: &Document<K>, def: &Value) -> Option<Value> {
        fn walk(v: &mut Value, name_of: &mut impl FnMut(&str) -> Option<String>) -> bool {
            match v {
                Value::String(s) => match name_of(s) {
                    Some(name) => {
                        *s = name;
                        true
                    }
                    None => false,
                },
                // Every item is walked, also after one that changed.
                Value::Array(items) => {
                    let mut changed = false;
                    for item in items {
                        changed |= walk(item, name_of);
                    }
                    changed
                }
                Value::Object(map) => {
                    let mut changed = false;
                    for item in map.values_mut() {
                        changed |= walk(item, name_of);
                    }
                    changed
                }
                _ => false,
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut once = def.clone();
        walk(&mut once, &mut |s: &str| {
            if !self.issued.contains(s) {
                return None;
            }
            let (name, _) = s.split_once(" = ")?;
            let again = !seen.insert(name.to_owned()) || doc.parameters().find(name).is_some();
            again.then(|| name.to_owned())
        })
        .then_some(once)
    }

    /// A Mitcad name for a value of the file: a parameter that has it and
    /// is not the file's (one Mitcad named itself) is renamed out of the
    /// way.
    fn claim<K: Kernel>(&self, doc: &mut Document<K>, m: &str) -> Result<(), String> {
        if doc.parameters().find(m).is_none() || self.made.values().any(|v| v == m) {
            return Ok(());
        }
        let mut k = 2;
        let free = loop {
            let n = format!("{m}_{k}");
            if doc.parameters().find(&n).is_none() {
                break n;
            }
            k += 1;
        };
        doc.rename_parameter(m, &free).map_err(|e| e.to_string())
    }

    /// A slot whose Mitcad value is `f` of the file's value: the file's
    /// named value is made as a user parameter (so its value stays the
    /// file's), and the slot is `f(name)`.
    pub fn slot_of<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        name: Option<&str>,
        expr: &str,
        kind: Kind,
        f: impl Fn(&str) -> String,
    ) -> Result<String, String> {
        match name.filter(|n| !n.is_empty()) {
            Some(n) => {
                self.ensure(doc, n)?;
                let m = self.mitcad_name(n);
                let g = f(&m);
                Ok(self.unnamed(doc, &g))
            }
            None => {
                let e = self.expression(doc, expr, &Reads::Feature(kind))?;
                let g = f(&format!("({e})"));
                Ok(self.unnamed(doc, &g))
            }
        }
    }

    /// The reference parameter of a driven dimension (its measured value)
    /// for the file's value `name`. The model takes only a user parameter
    /// that exists as a sketch's reference (any other name gets a `d<n>` of
    /// its own, which may be one a slot of the same sketch makes), so the
    /// file's value is made as a user parameter before the sketch is added
    /// (mitcad#3980); the sketch then owns it, and it is not made again
    /// after the import.
    pub fn reference<K: Kernel>(&mut self, doc: &mut Document<K>, name: &str) -> String {
        // A value that does not come in leaves the name to the model, which
        // gives the dimension a reference of its own.
        let _ = self.ensure(doc, name);
        self.mitcad_name(name)
    }

    /// The feature was added: the names its slots made are made.
    pub fn adopt<K: Kernel>(&mut self, doc: &Document<K>, _added: &mitcad_model::Added) {
        for (name, m, expr) in self.pending.drain(..) {
            if name.is_empty() {
                continue;
            }
            if doc.parameters().find(&m).is_some() {
                self.reports.push(ParameterReport {
                    name: name.clone(),
                    expression: expr,
                    mitcad: m.clone(),
                    renamed: (m != name).then(|| m.clone()),
                    kind: self.defs.get(&name).map_or("input", |d| d.kind),
                    error: None,
                });
                self.made.insert(name, m);
            }
        }
    }

    /// The slots of a feature that did not come in.
    pub fn forget_pending(&mut self) {
        self.pending.clear();
    }

    /// A feature that did not come in was taken back: the values made with
    /// it are not made any more.
    pub fn forget_undone<K: Kernel>(&mut self, doc: &Document<K>) {
        let reports = &mut self.reports;
        self.made.retain(|name, m| {
            let there = doc.parameters().find(m).is_some();
            if !there {
                reports.retain(|r| r.error.is_some() || r.name != *name);
            }
            there
        });
    }

    /// How many slots are pending now, for [`Self::forget_pending_since`].
    pub fn pending_mark(&self) -> usize {
        self.pending.len()
    }

    /// The slots made since `mark` (a definition tried again without some
    /// of its parts, mitcad#3985), the earlier ones kept.
    pub fn forget_pending_since(&mut self, mark: usize) {
        self.pending.truncate(mark);
    }

    /// A value made, as a user parameter when nothing made it yet.
    pub fn ensure<K: Kernel>(&mut self, doc: &mut Document<K>, name: &str) -> Result<(), String> {
        if self.made.contains_key(name) {
            return Ok(());
        }
        let Some(def) = self.defs.get(name).cloned() else {
            // Not a value of the file: a Mitcad parameter of that name (the
            // translation keeps it), else an error when it is evaluated.
            return Ok(());
        };
        if !self.making.insert(name.to_owned()) {
            return Err(format!("parameter {name} refers to itself"));
        }
        let result = self.make_user(doc, name, &def);
        self.making.remove(name);
        result
    }

    fn make_user<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        name: &str,
        def: &Def,
    ) -> Result<(), String> {
        let unit = unit(&def.unit);
        let reading = self.reading(&Self::reads_of(def), read_in(doc, unit));
        let e = match self.read(doc, &def.expr, &reading, &[]) {
            Ok(_) if is_mass(def.unit.trim()) => {
                self.report_error(name, def, MASS);
                return Err(MASS.to_owned());
            }
            Ok(e) => e,
            Err(error) => {
                self.report_error(name, def, &error);
                return Err(error);
            }
        };
        let m = self.own_name(name);
        if let Err(error) = self.claim(doc, &m) {
            self.report_error(name, def, &error);
            return Err(error);
        }
        let comment = if def.kind == "user" {
            def.comment.clone()
        } else if def.comment.is_empty() {
            "Imported dimension".to_owned()
        } else {
            def.comment.clone()
        };
        let made = doc
            .add_parameter_expression(&m, &e, Some(unit), &comment)
            .or_else(|_| doc.add_parameter_expression(&m, &e, None, &comment));
        match made {
            Ok(()) => {
                self.reports.push(ParameterReport {
                    name: name.to_owned(),
                    expression: def.expr.clone(),
                    mitcad: e,
                    renamed: (m != name).then(|| m.clone()),
                    kind: def.kind,
                    error: None,
                });
                self.made.insert(name.to_owned(), m);
                Ok(())
            }
            Err(error) => {
                let error = error.to_string();
                self.report_error(name, def, &error);
                Err(error)
            }
        }
    }

    fn report_error(&mut self, name: &str, def: &Def, error: &str) {
        if self.reports.iter().any(|r| r.name == name) {
            return;
        }
        self.reports.push(ParameterReport {
            name: name.to_owned(),
            expression: def.expr.clone(),
            mitcad: String::new(),
            renamed: None,
            kind: def.kind,
            error: Some(error.to_owned()),
        });
    }

    /// The file's parameters nothing made: user parameters.
    pub fn make_rest<K: Kernel>(&mut self, doc: &mut Document<K>, report: &mut SolidcraftReport) {
        for name in self.order.clone() {
            let _ = self.ensure(doc, &name);
        }
        let mut reports = std::mem::take(&mut self.reports);
        reports.sort_by_key(|r| {
            self.order
                .iter()
                .position(|n| *n == r.name)
                .unwrap_or(usize::MAX)
        });
        report.parameters = reports;
    }

    /// Changes a value of the file after the import.
    pub fn set<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        name: &str,
        expr: &str,
    ) -> Result<(), String> {
        let m = self
            .made
            .get(name)
            .cloned()
            .ok_or_else(|| format!("no parameter {name} came in"))?;
        let parameters = doc.parameters();
        let own = parameters
            .find(&m)
            .and_then(|id| parameters.get(id))
            .map_or(Unit::MM, |p| p.unit());
        let reads = self
            .defs
            .get(name)
            .map_or(Reads::Feature(Kind::Length), Self::reads_of);
        let reading = self.reading(&reads, read_in(doc, own));
        let e = self.read(doc, expr, &reading, &[])?;
        doc.set_parameter_expression(&m, &e, None)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// The value of a feature's expression in mm or radians (`kind`), its
    /// names made first.
    pub fn value<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        expr: &str,
        kind: Kind,
    ) -> Result<f64, String> {
        self.value_in(doc, expr, kind, &Reads::Feature(kind))
    }

    /// [`Params::value`] of an expression the file has elsewhere.
    pub fn value_in<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        expr: &str,
        kind: Kind,
        reads: &Reads,
    ) -> Result<f64, String> {
        let unit = match kind {
            Kind::Length => Unit::MM,
            Kind::Angle => unit("deg"),
            Kind::Unitless => Unit::NONE,
        };
        let reading = self.reading(reads, read_in(doc, unit));
        let e = self.read(doc, expr, &reading, &[])?;
        doc.parameters()
            .table()
            .evaluate(&e, unit)
            .map(|q| q.value)
            .map_err(|e| e.to_string())
    }
}

/// The length unit of MitCad's design: its symbol and its size in mm.
fn default_length<K: Kernel>(doc: &Document<K>) -> (&'static str, f64) {
    let unit = doc.parameters().table().context().default_length_unit;
    (unit.symbol(), unit.millimetres())
}

/// How many mm MitCad reads a number without a unit as beside a length in
/// the expression of a value in `unit`: its own length unit, else the
/// design's.
fn read_in<K: Kernel>(doc: &Document<K>, unit: Unit) -> f64 {
    unit.length()
        .map_or_else(|| default_length(doc).1, |(own, _)| own.millimetres())
}

/// What a parameter of the unit `unit` measures.
fn unit_measure(unit: &str) -> Measure {
    match unit {
        "" | "none" | "unitless" => Measure::PLAIN,
        "deg" | "rad" | "°" | "degree" | "degrees" => Measure::ANGLE,
        u if is_mass(u) => Measure::OTHER,
        // (SolidCraft reads a unit it does not know as a length's.)
        u => power_unit(u).map_or(Measure::LENGTH, |(_, p)| Measure::length_power(p)),
    }
}

/// Why a mass does not come in.
const MASS: &str = "a mass, which MitCad's parameters have no unit for";

/// Whether a unit is a mass's (format 70).
fn is_mass(unit: &str) -> bool {
    matches!(unit, "g" | "kg" | "lb")
}

/// An area's or a volume's unit (format 70) as a length's power.
fn power_unit(unit: &str) -> Option<(&'static str, i8)> {
    Some(match unit {
        "ml" | "cm³" => ("cm", 3),
        "mm³" => ("mm", 3),
        "m³" => ("m", 3),
        "in³" => ("in", 3),
        "ft³" => ("ft", 3),
        "mm²" => ("mm", 2),
        "cm²" => ("cm", 2),
        "m²" => ("m", 2),
        "in²" => ("in", 2),
        "ft²" => ("ft", 2),
        _ => return None,
    })
}

/// A name Mitcad takes as a parameter's: the file's, or with `_` appended
/// where Mitcad reserves it (units, functions, constants).
pub(crate) fn valid_name(name: &str) -> String {
    if mitcad_model::expr::is_valid_name(name) {
        name.to_owned()
    } else {
        let n = format!("{name}_");
        if mitcad_model::expr::is_valid_name(&n) {
            n
        } else {
            name.chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
                + "_"
        }
    }
}

/// A file's parameter unit as Mitcad's (`mm`, `deg`, empty: unitless).
fn unit(u: &str) -> Unit {
    if let Some((length, power)) = power_unit(u.trim()) {
        return Unit::parse(&format!("{length}^{power}")).unwrap_or(Unit::MM);
    }
    match u.trim() {
        "" | "none" | "unitless" => Unit::NONE,
        "°" | "degree" | "degrees" => Unit::parse("deg").unwrap_or(Unit::NONE),
        // (`Text`, a text parameter's unit since mitcad#664, is no unit of
        // these files' numbers.)
        other => Unit::parse(other)
            .ok()
            .filter(|u| !u.is_text())
            .unwrap_or(Unit::MM),
    }
}
