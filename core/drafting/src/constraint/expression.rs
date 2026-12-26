// SPDX-License-Identifier: MIT
//! The expressions of dimensional constraints (mitcad#4753): a number in
//! the drawing's unit (an angle in degrees), or an expression of MitCad's
//! parameter language (`mitcad-expr`, the sketch's) over the drawing's
//! other dimensional constraints' names and the design's parameters, as a
//! sketch dimension's.
//!
//! A name is the drawing's own constraint first, then the design's
//! parameter. Bare numbers are in the drawing's unit; a length of the
//! design (millimeters) is converted into it. An expression that uses its
//! own constraint, or names that use each other round, is refused.

use std::cell::RefCell;
use std::collections::HashMap;

use mitcad_expr::{
    AngleUnit, ColumnError, Dims, EvalContext, Expr, LengthUnit, Lookup, Quantity, TableColumn,
    Unit, replace_table_references,
};

use crate::handle::Handle;
use crate::space::Drafting;

/// How the drawing's lengths meet the expressions' millimeters.
#[derive(Clone, Copy, Debug)]
struct Scale {
    /// The expressions' length unit: the drawing's when the language has
    /// it, else millimeters standing for the drawing's unit.
    unit: LengthUnit,
    /// Millimeters per drawing unit.
    mm_per_unit: f64,
    /// Whether the language has the drawing's unit.
    exact: bool,
}

impl Scale {
    fn of(drafting: &Drafting) -> Scale {
        let mm = drafting.units().mm_per_unit().unwrap_or(1.0);
        match LengthUnit::ALL
            .into_iter()
            .find(|u| (u.millimetres() - mm).abs() <= 1e-12 * mm.abs().max(1.0))
        {
            Some(unit) => Scale {
                unit,
                mm_per_unit: mm,
                exact: true,
            },
            None => Scale {
                unit: LengthUnit::Millimetre,
                mm_per_unit: mm,
                exact: false,
            },
        }
    }

    fn context(self) -> EvalContext {
        EvalContext::new(self.unit, AngleUnit::Degree)
    }

    /// A length of the drawing as the expressions take it.
    fn length_in(self, value: f64) -> Quantity {
        if self.exact {
            Quantity::length(value * self.mm_per_unit)
        } else {
            Quantity::length(value)
        }
    }

    /// An expression's length (canonical millimeters) in the drawing's
    /// unit.
    fn length_out(self, canonical: f64) -> f64 {
        if self.exact {
            canonical / self.mm_per_unit
        } else {
            canonical
        }
    }

    /// A design parameter as the expressions take it.
    fn parameter(self, q: Quantity) -> Quantity {
        if self.exact || q.dims != Dims::LENGTH {
            q
        } else {
            Quantity::length(q.value / self.mm_per_unit)
        }
    }
}

/// A number as an expression writes it: six decimals at most, trailing
/// zeros dropped; an angle (radians) in degrees.
pub fn number_text(value: f64, angle: bool) -> String {
    let shown = if angle { value.to_degrees() } else { value };
    let mut text = format!("{shown:.6}");
    while text.contains('.') && (text.ends_with('0') || text.ends_with('.')) {
        text.pop();
    }
    if text == "-0" {
        text = "0".to_owned();
    }
    text
}

/// Whether an expression uses the name (as a name, not a unit).
pub fn uses(text: &str, name: &str) -> bool {
    let mut map = HashMap::new();
    map.insert(name.to_owned(), format!("{name}_"));
    mitcad_expr::rename_names(text, &map) != text
}

/// Whether an expression looks a value up in a table of the design that
/// `table` picks by its name (mitcad#6715).
pub fn reads_table(text: &str, table: &dyn Fn(&str) -> bool) -> bool {
    mitcad_expr::Expr::parse(text).is_ok_and(|expr| {
        expr.table_references()
            .into_iter()
            .any(|(name, _)| table(name))
    })
}

/// One dimensional constraint as the names see it.
struct Named {
    angle: bool,
    expression: String,
    value: f64,
}

/// The names an expression is evaluated with: the drawing's dimensional
/// constraints (their stored values, or worked out from their expressions
/// in turn), then the design's parameters.
struct Names<'a> {
    own: HashMap<String, Named>,
    parameters: &'a dyn Lookup,
    scale: Scale,
    /// Work out the drawing's names from their expressions.
    recursive: bool,
    memo: RefCell<HashMap<String, Option<f64>>>,
    visiting: RefCell<Vec<String>>,
}

impl<'a> Names<'a> {
    fn new(drafting: &Drafting, parameters: &'a dyn Lookup, recursive: bool) -> Names<'a> {
        let own = drafting
            .constraints
            .iter()
            .filter_map(|c| {
                c.dimensional.as_ref().map(|d| {
                    (
                        d.name.clone(),
                        Named {
                            angle: c.kind.is_angle(),
                            expression: d.expression.clone(),
                            value: d.value,
                        },
                    )
                })
            })
            .collect();
        Names {
            own,
            parameters,
            scale: Scale::of(drafting),
            recursive,
            memo: RefCell::new(HashMap::new()),
            visiting: RefCell::new(Vec::new()),
        }
    }

    /// A drawing name's value (the drawing's unit or radians), worked out
    /// from its expression once.
    fn value_of(&self, name: &str) -> Option<f64> {
        let named = self.own.get(name)?;
        if !self.recursive {
            return Some(named.value);
        }
        if let Some(known) = self.memo.borrow().get(name) {
            return *known;
        }
        // Names that use each other round give nothing.
        if self.visiting.borrow().iter().any(|n| n == name) {
            return None;
        }
        self.visiting.borrow_mut().push(name.to_owned());
        let value = self.evaluate(&named.expression, named.angle).ok();
        self.visiting.borrow_mut().pop();
        self.memo.borrow_mut().insert(name.to_owned(), value);
        value
    }

    /// An expression's value in the drawing's unit, or radians.
    fn evaluate(&self, text: &str, angle: bool) -> Result<f64, String> {
        let trimmed = text.trim();
        if let Ok(number) = trimmed.parse::<f64>() {
            return Ok(if angle { number.to_radians() } else { number });
        }
        let unit = if angle {
            Unit::of_angle(AngleUnit::Degree)
        } else {
            Unit::of_length(self.scale.unit)
        };
        let q = mitcad_expr::evaluate(trimmed, self, &self.scale.context(), unit)
            .map_err(|e| format!("“{trimmed}” gives no value: {}", e.message()))?;
        Ok(if angle {
            q.value
        } else {
            self.scale.length_out(q.value)
        })
    }
}

impl Lookup for Names<'_> {
    fn lookup(&self, name: &str) -> Option<Quantity> {
        if let Some(named) = self.own.get(name) {
            let value = self.value_of(name)?;
            return Some(if named.angle {
                Quantity::angle(value)
            } else {
                self.scale.length_in(value)
            });
        }
        self.parameters
            .lookup(name)
            .map(|q| self.scale.parameter(q))
    }

    fn lookup_text(&self, name: &str) -> Option<String> {
        if self.own.contains_key(name) {
            return None;
        }
        self.parameters.lookup_text(name)
    }

    fn column(&self, table: &str, column: &str) -> Result<TableColumn<'_>, ColumnError> {
        self.parameters.column(table, column)
    }
}

/// An expression's value for a dimensional constraint (an angle in
/// radians, else in the drawing's unit), with the drawing's constraints'
/// values as they are and the design's parameters. `own`: the name of the
/// constraint it is for, which it must not use.
pub fn evaluate(
    drafting: &Drafting,
    text: &str,
    angle: bool,
    parameters: &dyn Lookup,
    own: Option<&str>,
) -> Result<f64, String> {
    if text.trim().is_empty() {
        return Err("Give a value.".to_owned());
    }
    if let Some(name) = own
        && uses(text, name)
    {
        return Err("A constraint's expression cannot use its own name.".to_owned());
    }
    let names = Names::new(drafting, parameters, false);
    let value = names.evaluate(text, angle)?;
    if !value.is_finite() {
        return Err("The value is not a finite number.".to_owned());
    }
    Ok(value)
}

/// Works out every dimensional constraint's expression again (the design's
/// parameters or another constraint changed), in the order they use each
/// other, and stores the values that changed. An expression that no longer
/// gives a value (a parameter deleted, names that use each other round)
/// keeps its value. The constraints whose values changed.
pub fn refresh(drafting: &mut Drafting, parameters: &dyn Lookup) -> Vec<Handle> {
    let mut changed: Vec<(Handle, f64)> = Vec::new();
    {
        let names = Names::new(drafting, parameters, true);
        for c in drafting.constraints.iter() {
            let Some(d) = &c.dimensional else {
                continue;
            };
            if d.expression.trim().parse::<f64>().is_ok() {
                continue;
            }
            let Some(value) = names.value_of(&d.name) else {
                continue;
            };
            let close = (value - d.value).abs() <= 1e-12 * d.value.abs().max(1.0);
            if value.is_finite() && !close {
                changed.push((c.handle, value));
            }
        }
    }
    let handles: Vec<Handle> = changed.iter().map(|(h, _)| *h).collect();
    let values: HashMap<Handle, f64> = changed.into_iter().collect();
    drafting.constraints.modify_many(&handles, |c| {
        if let (Some(d), Some(v)) = (c.dimensional.as_mut(), values.get(&c.handle)) {
            d.value = *v;
        }
    });
    handles
}

/// The dimensional constraints' expressions with the name `old` written
/// `new`.
pub fn rename_in(drafting: &mut Drafting, old: &str, new: &str) {
    let mut map = HashMap::new();
    map.insert(old.to_owned(), new.to_owned());
    let using: Vec<Handle> = drafting
        .constraints
        .iter()
        .filter(|c| {
            c.dimensional
                .as_ref()
                .is_some_and(|d| uses(&d.expression, old))
        })
        .map(|c| c.handle)
        .collect();
    drafting.constraints.modify_many(&using, |c| {
        if let Some(d) = c.dimensional.as_mut() {
            d.expression = mitcad_expr::rename_names(&d.expression, &map);
        }
    });
}

/// Whether an expression looks a value up in the design's table `table`,
/// in its column `column` when given (mitcad#6720).
pub fn looks_up(text: &str, table: &str, column: Option<&str>) -> bool {
    Expr::parse(text).is_ok_and(|expr| {
        expr.table_references()
            .into_iter()
            .any(|(t, c)| t == table && column.is_none_or(|column| column == c))
    })
}

/// The dimensional constraints' expressions with the design's table `table`
/// (`column` None) or its column written `new` (mitcad#6720). Whether any
/// changed.
pub fn rename_table_in(
    drafting: &mut Drafting,
    table: &str,
    column: Option<&str>,
    new: &str,
) -> bool {
    let reading: Vec<Handle> = drafting
        .constraints
        .iter()
        .filter(|c| {
            c.dimensional
                .as_ref()
                .is_some_and(|d| looks_up(&d.expression, table, column))
        })
        .map(|c| c.handle)
        .collect();
    if reading.is_empty() {
        return false;
    }
    drafting.constraints.modify_many(&reading, |c| {
        if let Some(d) = c.dimensional.as_mut()
            && let Ok(expr) = Expr::parse(&d.expression)
        {
            d.expression = replace_table_references(&d.expression, &expr, table, column, new);
        }
    });
    true
}
