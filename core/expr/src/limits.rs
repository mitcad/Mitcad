// SPDX-License-Identifier: MIT
//! Limits of a parameter (mitcad#665): an optional minimum, maximum and
//! step. `min` and `max` are expressions in the parameter's unit and may
//! reference other parameters (`Wall * 2`); `step` is a positive value
//! (`1` for whole numbers, `0.2 mm`). By default the value is the
//! expression's result clamped to [min, max] and snapped to the step, and
//! the parameter records which limit took effect ([`Limited`]); a *strict*
//! parameter refuses a result outside its limits instead.
//!
//! The step rule: steps are counted from the minimum (from zero when there
//! is none), and a result goes to the nearest step; one halfway between
//! two steps goes to the upper one. A step above the maximum is replaced by
//! the step below it (never below the minimum), so a snapped value always
//! stays within [min, max].

use std::fmt;

use super::ast::Expr;
use super::eval::EvalError;
use super::format::{DEFAULT_DECIMALS, format_value};
use super::parser::ParseError;
use super::units::Unit;

/// Which limit of a parameter took effect, or is meant in a message. The
/// names (`min`, `max`, `step`) are the `limited` field of the `parameters`
/// query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Limited {
    Min,
    Max,
    Step,
    /// The list of allowed values (mitcad#798): a number snapped to the
    /// nearest listed value.
    Values,
}

impl Limited {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
            Self::Step => "step",
            Self::Values => "values",
        }
    }

    /// The word for messages: minimum, maximum, step, allowed value.
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Min => "minimum",
            Self::Max => "maximum",
            Self::Step => "step",
            Self::Values => "allowed value",
        }
    }
}

impl fmt::Display for Limited {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The type of a user parameter (mitcad#2691, `docs/parameter-forms.md`):
/// what it holds and the control a form gives it. A parameter without a
/// type set has the one its unit and limits give
/// ([`Parameter::value_type`](super::Parameter::value_type)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamType {
    /// A number with a unit, or unitless.
    Number,
    /// A unitless whole number: an implicit step of 1.
    Integer,
    /// A truth value, `1` or `0`: the implicit allowed values 0 and 1.
    Boolean,
    /// One of its allowed values (`values`): numbers or texts.
    Choice,
    /// A text (the unit Text).
    Text,
}

impl ParamType {
    /// Every type, in the order the documents list them.
    pub const ALL: [Self; 5] = [
        Self::Number,
        Self::Integer,
        Self::Boolean,
        Self::Choice,
        Self::Text,
    ];

    /// Its name in commands, queries and the design file.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
            Self::Choice => "choice",
            Self::Text => "text",
        }
    }

    /// The type of a name ([`ParamType::as_str`]); None for another text.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == text.trim())
    }

    /// Its name with its article, for messages: `an integer`, `a boolean`.
    pub const fn with_article(self) -> &'static str {
        match self {
            Self::Number => "a number",
            Self::Integer => "an integer",
            Self::Boolean => "a boolean",
            Self::Choice => "a choice",
            Self::Text => "a text",
        }
    }

    /// The type a parameter has without one set: a text with allowed
    /// values is a choice, another text a text; a unitless number whose
    /// step is 1 an integer; any other number a number.
    pub fn derived(unit: Unit, has_values: bool, step: Option<f64>) -> Self {
        if unit.is_text() {
            if has_values { Self::Choice } else { Self::Text }
        } else if unit == Unit::NONE && step.is_some_and(|s| (s - 1.0).abs() < 1e-12) {
            Self::Integer
        } else {
            Self::Number
        }
    }
}

impl fmt::Display for ParamType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a parameter does not fit the type set on it (mitcad#2691).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeMismatch {
    /// A boolean or an integer with a unit: the type and the unit.
    HasUnit { value_type: ParamType, unit: String },
    /// A type of numbers on a text parameter.
    IsText(ParamType),
    /// A choice without allowed values.
    NoValues,
    /// A text type on a number: its unit (`""` when unitless).
    NotText { unit: String },
}

impl fmt::Display for TypeMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HasUnit { value_type, unit } => {
                write!(f, "is in {unit}: {} has no unit", value_type.with_article())
            }
            Self::IsText(value_type) => {
                write!(f, "is a text: {} is a number", value_type.with_article())
            }
            Self::NoValues => f.write_str("has no allowed values: a choice needs values"),
            Self::NotText { unit } if unit.is_empty() => {
                f.write_str("is a number: a text has the unit Text")
            }
            Self::NotText { unit } => write!(f, "is in {unit}: a text has the unit Text"),
        }
    }
}

/// Whether a parameter of `unit` fits `value_type`; `has_values` tells
/// whether it has allowed values.
pub fn check_type(value_type: ParamType, unit: Unit, has_values: bool) -> Result<(), TypeMismatch> {
    match value_type {
        ParamType::Number if unit.is_text() => Err(TypeMismatch::IsText(value_type)),
        ParamType::Integer | ParamType::Boolean if unit.is_text() => {
            Err(TypeMismatch::IsText(value_type))
        }
        ParamType::Integer | ParamType::Boolean if unit != Unit::NONE => {
            Err(TypeMismatch::HasUnit {
                value_type,
                unit: unit.to_string(),
            })
        }
        ParamType::Choice if !has_values => Err(TypeMismatch::NoValues),
        ParamType::Text if !unit.is_text() => Err(TypeMismatch::NotText {
            unit: unit.to_string(),
        }),
        _ => Ok(()),
    }
}

/// The limits of a parameter as written. The field names are the names in
/// the design file, the `parameters` query and the `add_parameter` and
/// `set_parameter` commands: `min`, `max` and `step` (expression texts,
/// None when not set) and `strict` (false: clamp and snap; true: refuse).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParamLimits {
    pub min: Option<String>,
    pub max: Option<String>,
    pub step: Option<String>,
    pub strict: bool,
    /// The allowed values (mitcad#798): expressions in the parameter's
    /// unit (`["300 mm", "500 mm"]`, `["'Black'", "'White'"]`); None when
    /// not set (an empty list is none). The only limit a text parameter
    /// can have.
    pub values: Option<Vec<String>>,
    /// The type set explicitly (mitcad#2691, `type` in the file and the
    /// commands); None: the type its unit and limits give. An integer has
    /// an implicit step of 1, a boolean the implicit allowed values 0 and
    /// 1, when they have none of their own.
    pub value_type: Option<ParamType>,
}

impl ParamLimits {
    /// No limits, not strict and no type set: what a parameter has by
    /// default.
    pub fn is_none(&self) -> bool {
        !self.has_bounds() && !self.strict && self.values.is_none() && self.value_type.is_none()
    }

    /// Whether any of `min`, `max` and `step` is set.
    pub fn has_bounds(&self) -> bool {
        self.min.is_some() || self.max.is_some() || self.step.is_some()
    }

    /// The text of one of `min`, `max` and `step` (None for `values`, a
    /// list).
    pub fn text(&self, which: Limited) -> Option<&str> {
        match which {
            Limited::Min => self.min.as_deref(),
            Limited::Max => self.max.as_deref(),
            Limited::Step => self.step.as_deref(),
            Limited::Values => None,
        }
    }

    /// The text of one of [`ALL_LIMITS`].
    pub(crate) fn text_mut(&mut self, which: Limited) -> &mut Option<String> {
        match which {
            Limited::Min => &mut self.min,
            Limited::Max => &mut self.max,
            Limited::Step | Limited::Values => &mut self.step,
        }
    }
}

/// The evaluated limits in canonical units (millimetres, radians).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bounds {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
}

impl Bounds {
    /// One of `min`, `max` and `step` (None for `values`).
    pub fn get(&self, which: Limited) -> Option<f64> {
        match which {
            Limited::Min => self.min,
            Limited::Max => self.max,
            Limited::Step => self.step,
            Limited::Values => None,
        }
    }

    /// One of [`ALL_LIMITS`].
    fn get_mut(&mut self, which: Limited) -> &mut Option<f64> {
        match which {
            Limited::Min => &mut self.min,
            Limited::Max => &mut self.max,
            Limited::Step | Limited::Values => &mut self.step,
        }
    }

    pub(crate) fn set(&mut self, which: Limited, value: f64) {
        *self.get_mut(which) = Some(value);
    }
}

/// The parsed limit expressions of a parameter.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LimitExprs {
    min: Option<Expr>,
    max: Option<Expr>,
    step: Option<Expr>,
    /// The allowed values (mitcad#798); empty when not set.
    values: Vec<Expr>,
    /// The table column the allowed values are (mitcad#806): `values` of
    /// one entry that is a column reference (`["Screws.Size"]`), as
    /// `(table, column)`; `values` is then empty.
    values_column: Option<(String, String)>,
    /// The type set explicitly (mitcad#2691); None when it is derived.
    value_type: Option<ParamType>,
}

/// The table and the column of a column reference standing alone
/// (`Screws.Size`), as a parameter's allowed values name a column
/// (mitcad#806); None for any other text. A column's name may be a
/// reserved word (`in`), since it is only ever written after its table.
pub(crate) fn column_reference(text: &str) -> Option<(&str, &str)> {
    let (table, column) = text.trim().split_once('.')?;
    let mut chars = column.chars();
    let column_name =
        chars.next().is_some_and(super::is_name_start) && chars.all(super::is_name_char);
    (super::is_valid_name(table) && column_name).then_some((table, column))
}

/// The single-expression limits in the order they are checked and
/// evaluated; `values`, a list, comes after them.
pub(crate) const ALL_LIMITS: [Limited; 3] = [Limited::Min, Limited::Max, Limited::Step];

impl LimitExprs {
    pub(crate) fn parse(limits: &ParamLimits) -> Result<Self, LimitError> {
        let mut exprs = Self::default();
        for which in ALL_LIMITS {
            if let Some(text) = limits.text(which) {
                let expr = Expr::parse(text).map_err(|error| LimitError::Parse {
                    limit: which,
                    error,
                })?;
                *exprs.get_mut(which) = Some(expr);
            }
        }
        // A table column (mitcad#806): the whole list.
        if let Some([only]) = limits.values.as_deref()
            && let Some((table, column)) = column_reference(only)
        {
            exprs.values_column = Some((table.to_owned(), column.to_owned()));
        } else {
            for text in limits.values.iter().flatten() {
                let expr = Expr::parse(text).map_err(|error| LimitError::Parse {
                    limit: Limited::Values,
                    error,
                })?;
                exprs.values.push(expr);
            }
        }
        // A type's implicit limits (mitcad#2691): an integer's step of 1, a
        // boolean's values 0 and 1, unless it has its own.
        exprs.value_type = limits.value_type;
        let number = |text: &str| Expr::parse(text).expect("a number parses");
        match limits.value_type {
            Some(ParamType::Integer) if exprs.step.is_none() => exprs.step = Some(number("1")),
            Some(ParamType::Boolean) if !exprs.has_values() => {
                exprs.values = vec![number("0"), number("1")];
            }
            _ => {}
        }
        Ok(exprs)
    }

    /// The type set explicitly (mitcad#2691).
    pub(crate) fn value_type(&self) -> Option<ParamType> {
        self.value_type
    }

    fn get_mut(&mut self, which: Limited) -> &mut Option<Expr> {
        match which {
            Limited::Min => &mut self.min,
            Limited::Max => &mut self.max,
            Limited::Step | Limited::Values => &mut self.step,
        }
    }

    /// One of `min`, `max` and `step` (None for `values`).
    pub(crate) fn get(&self, which: Limited) -> Option<&Expr> {
        match which {
            Limited::Min => self.min.as_ref(),
            Limited::Max => self.max.as_ref(),
            Limited::Step => self.step.as_ref(),
            Limited::Values => None,
        }
    }

    /// The set limits of `min`, `max` and `step` with their expressions.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Limited, &Expr)> {
        ALL_LIMITS
            .into_iter()
            .filter_map(move |which| self.get(which).map(|expr| (which, expr)))
    }

    /// The expressions of the allowed values, in their order.
    pub(crate) fn values(&self) -> &[Expr] {
        &self.values
    }

    /// The table column the allowed values are (mitcad#806).
    pub(crate) fn values_column(&self) -> Option<(&str, &str)> {
        self.values_column
            .as_ref()
            .map(|(table, column)| (table.as_str(), column.as_str()))
    }

    /// Whether allowed values are set: a list or a column.
    pub(crate) fn has_values(&self) -> bool {
        !self.values.is_empty() || self.values_column.is_some()
    }

    /// Every limit expression: `min`, `max`, `step`, then each allowed
    /// value (as `values`).
    pub(crate) fn all(&self) -> impl Iterator<Item = (Limited, &Expr)> {
        self.iter()
            .chain(self.values.iter().map(|expr| (Limited::Values, expr)))
    }

    /// Whether `min`, `max` and `step` are unset (`values` may be set).
    pub(crate) fn has_no_bounds(&self) -> bool {
        self.iter().next().is_none()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.has_no_bounds() && !self.has_values()
    }
}

/// What is wrong with a parameter's limits or, for a strict parameter, its
/// value. Values in messages are in the parameter's unit.
#[derive(Debug, Clone, PartialEq)]
pub enum LimitError {
    Parse {
        limit: Limited,
        error: ParseError,
    },
    /// Evaluation failed, including references to unknown names and a
    /// limit of another kind than the parameter (an angle for a length).
    Eval {
        limit: Limited,
        error: EvalError,
    },
    NotFinite(Limited),
    /// The minimum is above the maximum.
    Order {
        min: String,
        max: String,
    },
    StepNotPositive(String),
    /// A strict parameter's result is outside [min, max].
    Outside {
        value: String,
        limit: Limited,
        bound: String,
    },
    /// A strict parameter's result is not on a step.
    OffStep {
        value: String,
        step: String,
    },
    /// Limits of a text parameter, which has none but `values`
    /// (mitcad#664, mitcad#798).
    Text,
    /// A text, or a strict number, that is not one of the allowed values
    /// (mitcad#798): the value and the list, as text.
    NotAllowed {
        value: String,
        values: String,
    },
    /// The parameter does not fit the type set on it (mitcad#2691).
    Type(TypeMismatch),
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { limit, error } => write!(f, "{}: {error}", limit.describe()),
            Self::Eval { limit, error } => write!(f, "{}: {error}", limit.describe()),
            Self::NotFinite(limit) => write!(f, "the {} is not a finite value", limit.describe()),
            Self::Order { min, max } => {
                write!(f, "the minimum {min} is above the maximum {max}")
            }
            Self::StepNotPositive(step) => write!(f, "the step must be positive, got {step}"),
            Self::Outside {
                value,
                limit: Limited::Min,
                bound,
            } => write!(f, "{value} is below the minimum {bound}"),
            Self::Outside { value, bound, .. } => {
                write!(f, "{value} is above the maximum {bound}")
            }
            Self::OffStep { value, step } => {
                write!(f, "{value} is not on a step of {step}")
            }
            Self::Text => f.write_str(
                "a text parameter has no minimum, maximum or step: remove them, or give it a \
                 unit of measure first",
            ),
            Self::NotAllowed { value, values } => {
                write!(f, "{value} is not one of its allowed values {values}")
            }
            Self::Type(mismatch) => write!(f, "it {mismatch}"),
        }
    }
}

impl std::error::Error for LimitError {}

/// Within rounding of `b`: a result that equals a limit up to the last
/// digits of a double is not limited.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Checks evaluated limits: finite, min not above max, a positive step.
pub(crate) fn check_bounds(bounds: &Bounds, unit: Unit) -> Result<(), LimitError> {
    for which in ALL_LIMITS {
        if bounds.get(which).is_some_and(|v| !v.is_finite()) {
            return Err(LimitError::NotFinite(which));
        }
    }
    if let (Some(min), Some(max)) = (bounds.min, bounds.max)
        && min > max
        && !near(min, max)
    {
        return Err(LimitError::Order {
            min: format_value(min, unit, DEFAULT_DECIMALS),
            max: format_value(max, unit, DEFAULT_DECIMALS),
        });
    }
    if let Some(step) = bounds.step
        && step <= 0.0
    {
        return Err(LimitError::StepNotPositive(format_value(
            step,
            unit,
            DEFAULT_DECIMALS,
        )));
    }
    Ok(())
}

/// The value a result takes under `bounds` (canonical units), and which
/// limit changed it; a strict parameter's result outside them is an
/// error. See the module's step rule.
pub(crate) fn apply(
    value: f64,
    bounds: &Bounds,
    strict: bool,
    unit: Unit,
) -> Result<(f64, Option<Limited>), LimitError> {
    check_bounds(bounds, unit)?;
    let text = |v: f64| format_value(v, unit, DEFAULT_DECIMALS);
    let mut out = value;
    let mut limited = None;
    if let Some(min) = bounds.min
        && out < min
        && !near(out, min)
    {
        if strict {
            return Err(LimitError::Outside {
                value: text(value),
                limit: Limited::Min,
                bound: text(min),
            });
        }
        out = min;
        limited = Some(Limited::Min);
    }
    if let Some(max) = bounds.max
        && out > max
        && !near(out, max)
    {
        if strict {
            return Err(LimitError::Outside {
                value: text(value),
                limit: Limited::Max,
                bound: text(max),
            });
        }
        out = max;
        limited = Some(Limited::Max);
    }
    if let Some(step) = bounds.step {
        let base = bounds.min.unwrap_or(0.0);
        // Halfway goes up; the tiny margin keeps 0.15 / 0.05 (2.9999...)
        // from going down.
        let steps = ((out - base) / step + 0.5 + 1e-9).floor();
        let mut snapped = base + steps * step;
        if let Some(max) = bounds.max
            && snapped > max
            && !near(snapped, max)
        {
            snapped -= step;
        }
        if let Some(min) = bounds.min
            && snapped < min
        {
            snapped = min;
        }
        if !near(snapped, out) {
            if strict {
                return Err(LimitError::OffStep {
                    value: text(value),
                    step: text(step),
                });
            }
            out = snapped;
            limited = limited.or(Some(Limited::Step));
        }
    }
    Ok((out, limited))
}

/// The value of a number among its allowed values (canonical units,
/// mitcad#798): itself when it is one (within a billionth), else the
/// nearest (the lower of two as near) and true; a strict parameter's value
/// that is none of them is an error.
pub(crate) fn snap_to_values(
    value: f64,
    values: &[f64],
    strict: bool,
    unit: Unit,
) -> Result<(f64, bool), LimitError> {
    if values.is_empty() || values.iter().any(|v| near(value, *v)) {
        return Ok((value, false));
    }
    if strict {
        return Err(LimitError::NotAllowed {
            value: format_value(value, unit, DEFAULT_DECIMALS),
            values: values
                .iter()
                .map(|v| format_value(*v, unit, DEFAULT_DECIMALS))
                .collect::<Vec<_>>()
                .join(", "),
        });
    }
    let mut best = values[0];
    for &candidate in &values[1..] {
        let (d, e) = ((candidate - value).abs(), (best - value).abs());
        if d < e || (d == e && candidate < best) {
            best = candidate;
        }
    }
    Ok((best, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_have_names_and_are_derived_when_not_set() {
        for t in ParamType::ALL {
            assert_eq!(ParamType::parse(t.as_str()), Some(t));
        }
        assert_eq!(ParamType::parse(" boolean "), Some(ParamType::Boolean));
        assert_eq!(ParamType::parse("bool"), None);
        assert_eq!(
            ParamType::derived(Unit::TEXT, true, None),
            ParamType::Choice
        );
        assert_eq!(ParamType::derived(Unit::TEXT, false, None), ParamType::Text);
        assert_eq!(
            ParamType::derived(Unit::NONE, false, Some(1.0)),
            ParamType::Integer
        );
        assert_eq!(
            ParamType::derived(Unit::NONE, false, Some(2.0)),
            ParamType::Number
        );
        // A step of 1 mm is no integer: it has a unit.
        assert_eq!(
            ParamType::derived(Unit::MM, false, Some(1.0)),
            ParamType::Number
        );
        // Numbers with allowed values stay numbers unless set to choice.
        assert_eq!(ParamType::derived(Unit::MM, true, None), ParamType::Number);
    }

    #[test]
    fn a_type_that_does_not_fit_says_why() {
        let reason = |t, unit, values| check_type(t, unit, values).unwrap_err().to_string();
        assert_eq!(
            reason(ParamType::Boolean, Unit::MM, false),
            "is in mm: a boolean has no unit"
        );
        assert_eq!(
            reason(ParamType::Integer, Unit::TEXT, false),
            "is a text: an integer is a number"
        );
        assert_eq!(
            reason(ParamType::Choice, Unit::MM, false),
            "has no allowed values: a choice needs values"
        );
        assert_eq!(
            reason(ParamType::Text, Unit::NONE, false),
            "is a number: a text has the unit Text"
        );
        assert_eq!(
            reason(ParamType::Text, Unit::MM, false),
            "is in mm: a text has the unit Text"
        );
        assert!(check_type(ParamType::Number, Unit::MM, false).is_ok());
        assert!(check_type(ParamType::Choice, Unit::TEXT, true).is_ok());
        assert!(check_type(ParamType::Boolean, Unit::NONE, false).is_ok());
    }

    #[test]
    fn numbers_snap_to_their_allowed_values() {
        let list = [300.0, 500.0, 800.0];
        assert_eq!(
            snap_to_values(520.0, &list, false, Unit::MM),
            Ok((500.0, true))
        );
        assert_eq!(
            snap_to_values(500.0, &list, false, Unit::MM),
            Ok((500.0, false))
        );
        // Halfway: the lower one.
        assert_eq!(
            snap_to_values(400.0, &list, false, Unit::MM),
            Ok((300.0, true))
        );
        assert_eq!(
            snap_to_values(520.0, &list, true, Unit::MM)
                .unwrap_err()
                .to_string(),
            "520 mm is not one of its allowed values 300 mm, 500 mm, 800 mm"
        );
    }

    fn bounds(min: Option<f64>, max: Option<f64>, step: Option<f64>) -> Bounds {
        Bounds { min, max, step }
    }

    #[test]
    fn results_are_clamped_and_snapped() {
        let b = bounds(Some(10.0), Some(300.0), None);
        assert_eq!(
            apply(372.0, &b, false, Unit::MM),
            Ok((300.0, Some(Limited::Max)))
        );
        assert_eq!(
            apply(2.0, &b, false, Unit::MM),
            Ok((10.0, Some(Limited::Min)))
        );
        assert_eq!(apply(20.0, &b, false, Unit::MM), Ok((20.0, None)));
        // Steps from the minimum: 10, 10.2, 10.4, ...; halfway goes up.
        let b = bounds(Some(10.0), Some(11.0), Some(0.2));
        let (v, limited) = apply(10.33, &b, false, Unit::MM).unwrap();
        assert!((v - 10.4).abs() < 1e-12 && limited == Some(Limited::Step));
        let (v, _) = apply(10.1, &b, false, Unit::MM).unwrap();
        assert!((v - 10.2).abs() < 1e-12);
        // From zero without a minimum.
        let b = bounds(None, None, Some(1.0));
        assert_eq!(
            apply(2.4, &b, false, Unit::NONE),
            Ok((2.0, Some(Limited::Step)))
        );
        assert_eq!(
            apply(-2.5, &b, false, Unit::NONE),
            Ok((-2.0, Some(Limited::Step)))
        );
        assert_eq!(apply(3.0, &b, false, Unit::NONE), Ok((3.0, None)));
        // A maximum off the steps: the step below it.
        let b = bounds(Some(0.0), Some(9.5), Some(2.0));
        assert_eq!(
            apply(9.4, &b, false, Unit::NONE),
            Ok((8.0, Some(Limited::Step)))
        );
        assert_eq!(
            apply(50.0, &b, false, Unit::NONE),
            Ok((8.0, Some(Limited::Max)))
        );
    }

    #[test]
    fn strict_limits_refuse_and_bad_limits_are_errors() {
        let b = bounds(Some(10.0), Some(300.0), Some(1.0));
        assert_eq!(
            apply(372.0, &b, true, Unit::MM).unwrap_err().to_string(),
            "372 mm is above the maximum 300 mm"
        );
        assert_eq!(
            apply(2.0, &b, true, Unit::MM).unwrap_err().to_string(),
            "2 mm is below the minimum 10 mm"
        );
        assert_eq!(
            apply(20.5, &b, true, Unit::MM).unwrap_err().to_string(),
            "20.5 mm is not on a step of 1 mm"
        );
        assert_eq!(apply(20.0, &b, true, Unit::MM), Ok((20.0, None)));
        assert_eq!(
            apply(1.0, &bounds(Some(5.0), Some(4.0), None), false, Unit::MM)
                .unwrap_err()
                .to_string(),
            "the minimum 5 mm is above the maximum 4 mm"
        );
        assert_eq!(
            apply(1.0, &bounds(None, None, Some(0.0)), false, Unit::MM)
                .unwrap_err()
                .to_string(),
            "the step must be positive, got 0 mm"
        );
    }
}
