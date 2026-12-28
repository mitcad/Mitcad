// SPDX-License-Identifier: MIT
//! 3D Equation Curve (mitcad#3222, GitHub mitcad/Mitcad#1087): a feature
//! curve given by three formulas `x(t)`, `y(t)` and `z(t)` of the design's
//! parameters over a range of `t`, with no sketch, placed in a frame: the
//! component's origin by default, or an origin plane, a construction plane,
//! a Coordinate System or a planar face (its plane with its X and Y axes,
//! Z along its normal). It is a path for the features after it as a Helix
//! Curve's curve is ([`Extras::curve`], `{"feature": "F5"}`; its one
//! piece named `F5:curve1`): Sweep and Pipe, Loft rails, Intersection Curve,
//! construction planes and axes on a curve.
//!
//! - **Formulas.** Read as the Sketch tab's Equation Curve reads its
//!   parametric formulas (mitcad#2237, `mitcad_sketch::equation`): inside
//!   them `t` is a plain number, an angle or a length (`variable_unit`),
//!   and hides a parameter of the same name; a plain number given to `sin`,
//!   `cos` or `tan` is in radians; each formula gives a length, or a plain
//!   number in the design's length unit. A formula that gives anything
//!   else (an angle, an area) is refused in words, at the `t` where it
//!   does.
//! - **The range.** `start` and `end` are expressions of the parameters,
//!   read as `t` is (a plain number, or a length or an angle in the
//!   design's units); an end not beyond the start is refused.
//! - **Units of its own** (mitcad#6908): a curve copied from another design
//!   keeps that design's default units (`expression_units`); "the design's
//!   units" above are then these.
//! - **The curve.** A cubic spline through points the formulas place, as
//!   the Sketch tab's curve is in the plane: the points follow the curve's
//!   shape, more of them where it bends ([`Formulas::place`]): the range is
//!   cut into [`FIRST_SPANS`] spans, and each span whose spline is further
//!   from the formulas than four fifths of the tolerance (checked at a
//!   quarter, half and three quarters of it) is cut again, until every
//!   span is within it or the curve has [`MAX_POINTS`] points (a warning
//!   then says how far it is). A curve that ends where it starts (within
//!   the tolerance) is closed, smooth there. An open curve's ends run along
//!   the formulas' own tangents ([`open_spline_through`]), so they bend as
//!   the formulas do: a natural spline's straight ends (no curvature) left
//!   a Pipe's frame along the curve undefined there, and the sweep failed.
//! - **Following the parameters.** The parameters its formulas and range
//!   name are read, and the tables they look values up in (mitcad#6696),
//!   so a change of one makes the curve again (and the features after
//!   it); a renamed parameter is renamed in its formulas
//!   (`document/equation_curves.rs`), and one its formulas name cannot be
//!   deleted.
//! - **Refusals.** Formulas or a range that do not read, are empty or
//!   name what is not a parameter; a formula with no finite value or no
//!   length at some `t`; a range that is empty or reversed; the same point
//!   at two `t` in a row (the curve stands still). A curve that crosses or
//!   touches itself is made with a warning, its place painted on hover: a
//!   construction curve or an Intersection Curve may cross itself, while a
//!   Sweep or Pipe along it or a Loft through it (a rail or the center
//!   line) refuses it in words before the geometry kernel runs
//!   (mitcad#3513, `path::refuse_crossing` with [`spline_crossing`]),
//!   also through a Move's moved copy or a sketch curve projected from it
//!   (mitcad#3579, `path::equation_sources`). A Pipe also refuses a curve
//!   that comes closer to itself than its section is wide
//!   ([`spline_near_pass`]), over the part of the path it covers, and so
//!   does a perpendicular Sweep than its profile is wide around the path
//!   (mitcad#3590, [`spline_near_pass_in`]).

use std::collections::BTreeSet;
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::{DatumPlane, Vec3};
use crate::expr::{
    Dims, EvalContext as ExprContext, Expr, ParameterTable, Quantity, Unit, format_number,
    replace_references, replace_table_references,
};
use crate::kernel::{Curve3, Kernel};
use crate::parameters::ParamId;
use crate::sketch::equation::{
    ExpressionUnits, VariableUnit, WithVariable, curve_context, formula_context, formula_length,
};
use crate::sweeps::PathCurve;
use mitcad_model_base::curves::bspline_point;
use mitcad_solver::{SPATIAL_MIN_SEGMENT, SpatialSystem, SplineEnd};
use mitcad_vec3::{add, cross, distance, dot, norm, scale, sub, unit};

/// The tolerance of a curve that names none, mm.
pub const DEFAULT_TOLERANCE: f64 = 0.01;
/// The most points a curve gets.
pub const MAX_POINTS: usize = 1000;
/// The spans the range is cut into first.
pub const FIRST_SPANS: usize = 16;
/// The smallest and largest tolerance, mm.
const TOLERANCE_RANGE: (f64, f64) = (1e-6, 10.0);
/// The most rounds of cutting spans.
const MAX_ROUNDS: usize = 24;
/// The variable of the formulas.
pub const VARIABLE: &str = "t";
/// The formula fields, in order.
pub const FIELDS: [&str; 3] = ["x", "y", "z"];

fn default_tolerance() -> f64 {
    DEFAULT_TOLERANCE
}

/// An end of the range of `t`, for its messages: each a whole message for
/// either end (mitcad#3077: no word put in as a value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RangeEnd {
    Start,
    End,
}

impl RangeEnd {
    fn missing(self) -> String {
        match self {
            Self::Start => "the curve needs the start of its range".to_owned(),
            Self::End => "the curve needs the end of its range".to_owned(),
        }
    }

    fn unread(self, why: &str) -> String {
        match self {
            Self::Start => format!("the start of the range does not read: {why}"),
            Self::End => format!("the end of the range does not read: {why}"),
        }
    }

    fn failed(self, why: &str) -> String {
        match self {
            Self::Start => format!("the start of the range cannot be evaluated: {why}"),
            Self::End => format!("the end of the range cannot be evaluated: {why}"),
        }
    }

    fn with_units(self, units: &str) -> String {
        match self {
            Self::Start => format!(
                "the start of the range gives a value with units ({units}): t is a plain number"
            ),
            Self::End => format!(
                "the end of the range gives a value with units ({units}): t is a plain number"
            ),
        }
    }

    fn not_finite(self) -> String {
        match self {
            Self::Start => "the start of the range is not a finite value".to_owned(),
            Self::End => "the end of the range is not a finite value".to_owned(),
        }
    }
}

fn is_default_tolerance(value: &f64) -> bool {
    *value == DEFAULT_TOLERANCE
}

/// A formula or a range value as it is kept: a text as written (trimmed),
/// a number as its text.
fn text_or_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(text) => Ok(text.trim().to_owned()),
        serde_json::Value::Number(n) => match n.as_f64() {
            Some(v) if v.is_finite() => Ok(crate::expr::format_number_exact(v)),
            _ => Err(serde::de::Error::custom("a number that is not finite")),
        },
        other => Err(serde::de::Error::custom(format!(
            "a formula is a text or a number, not {other}"
        ))),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquationCurveDef<P = ParamId> {
    /// `x(t)`, `y(t)` and `z(t)` in the frame.
    #[serde(deserialize_with = "text_or_number")]
    pub x: String,
    #[serde(deserialize_with = "text_or_number")]
    pub y: String,
    #[serde(deserialize_with = "text_or_number")]
    pub z: String,
    /// The range of `t`, as expressions of the parameters.
    #[serde(deserialize_with = "text_or_number")]
    pub start: String,
    #[serde(deserialize_with = "text_or_number")]
    pub end: String,
    /// What `t` is: a plain number (`none`, left out), an angle or a
    /// length.
    #[serde(default, skip_serializing_if = "VariableUnit::is_plain")]
    pub variable_unit: VariableUnit,
    /// The frame the formulas place the curve in: a plane with its axes
    /// (an origin or construction plane, a Coordinate System, a planar
    /// face); none: the component's origin and axes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<GeomRef>,
    /// How far the spline may be from the formulas, mm.
    #[serde(
        default = "default_tolerance",
        skip_serializing_if = "is_default_tolerance"
    )]
    pub tolerance: f64,
    /// The default units its formulas and range are read in, of a curve
    /// copied from another design (mitcad#6908); none: the design's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression_units: Option<ExpressionUnits>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> EquationCurveDef<P> {
    pub const TYPE: &'static str = "equation_curve";
    pub const BASE_NAME: &'static str = "EquationCurve";

    // Written by hand: it has no values of its own (its formulas name the
    // parameters by text).
    pub fn map_params<Q, E>(
        &self,
        _f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<EquationCurveDef<Q>, E> {
        Ok(EquationCurveDef {
            x: self.x.clone(),
            y: self.y.clone(),
            z: self.z.clone(),
            start: self.start.clone(),
            end: self.end.clone(),
            variable_unit: self.variable_unit,
            frame: self.frame.clone(),
            tolerance: self.tolerance,
            expression_units: self.expression_units,
            values: PhantomData,
        })
    }

    /// The formula of a field (`x`, `y` or `z`).
    pub fn formula(&self, field: &str) -> &str {
        match field {
            "x" => &self.x,
            "y" => &self.y,
            _ => &self.z,
        }
    }

    /// The checks that need no parameters: the formulas and the range are
    /// there and read, the tolerance is in range.
    pub fn check_fields(&self) -> Result<(), String> {
        for field in FIELDS {
            let text = self.formula(field).trim();
            if text.is_empty() {
                return Err(format!("the curve needs the formula {field}"));
            }
            Expr::parse(text)
                .map_err(|e| format!("the formula {field} does not read: {}", e.message()))?;
        }
        for (end, text) in [(RangeEnd::Start, &self.start), (RangeEnd::End, &self.end)] {
            if text.trim().is_empty() {
                return Err(end.missing());
            }
            Expr::parse(text.trim()).map_err(|e| end.unread(&e.message()))?;
        }
        let (low, high) = TOLERANCE_RANGE;
        if !(self.tolerance.is_finite() && self.tolerance >= low && self.tolerance <= high) {
            return Err(format!(
                "the tolerance must be from {low} mm to {high} mm, got {}",
                self.tolerance
            ));
        }
        Ok(())
    }

    /// Its formulas and the ends of its range, each with the variable that
    /// hides a parameter of the same name there (none in the range).
    pub fn expressions(&self) -> Vec<(&str, Option<&'static str>)> {
        FIELDS
            .into_iter()
            .map(|field| (self.formula(field), Some(VARIABLE)))
            .chain([(self.start.as_str(), None), (self.end.as_str(), None)])
            .collect()
    }

    /// Puts what `rewrite` gives for each of [`Self::expressions`] in its
    /// place.
    pub fn rewrite_expressions(&mut self, rewrite: &dyn Fn(&str, Option<&str>) -> String) {
        for text in [&mut self.x, &mut self.y, &mut self.z] {
            *text = rewrite(text, Some(VARIABLE));
        }
        for text in [&mut self.start, &mut self.end] {
            *text = rewrite(text, None);
        }
    }

    /// The parameters its formulas and range name (`t` is none inside
    /// the formulas).
    pub fn parameter_names(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for field in FIELDS {
            if let Ok(expr) = Expr::parse(self.formula(field)) {
                names.extend(
                    expr.references()
                        .into_iter()
                        .filter(|n| *n != VARIABLE)
                        .map(str::to_owned),
                );
            }
        }
        for text in [&self.start, &self.end] {
            if let Ok(expr) = Expr::parse(text) {
                names.extend(expr.references().into_iter().map(str::to_owned));
            }
        }
        names
    }

    /// The tables its formulas and range look values up in (mitcad#6696).
    pub fn table_names(&self) -> BTreeSet<String> {
        [&self.x, &self.y, &self.z, &self.start, &self.end]
            .into_iter()
            .filter_map(|text| Expr::parse(text).ok())
            .flat_map(|expr| {
                expr.table_references()
                    .into_iter()
                    .map(|(table, _)| table.to_owned())
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Rewrites the references to a renamed parameter; whether any
    /// changed. Inside the formulas `t` is the variable.
    pub fn rename_parameter(&mut self, old: &str, new: &str) -> bool {
        let mut changed = false;
        let mut rename = |text: &mut String, formula: bool| {
            if formula && old == VARIABLE {
                return;
            }
            if let Ok(expr) = Expr::parse(text)
                && expr.references().contains(&old)
            {
                *text = replace_references(text, &expr, old, new);
                changed = true;
            }
        };
        rename(&mut self.x, true);
        rename(&mut self.y, true);
        rename(&mut self.z, true);
        rename(&mut self.start, false);
        rename(&mut self.end, false);
        changed
    }

    /// Whether `uses` holds for one of its formulas or an end of its range.
    pub fn any_expression(&self, uses: &dyn Fn(&Expr) -> bool) -> bool {
        [&self.x, &self.y, &self.z, &self.start, &self.end]
            .into_iter()
            .any(|text| Expr::parse(text).is_ok_and(|expr| uses(&expr)))
    }

    /// Rewrites the formulas' and the range's references to the renamed
    /// table `table` (`column` None) or to its renamed column
    /// (mitcad#6687).
    pub fn rename_table(&mut self, table: &str, column: Option<&str>, new: &str) {
        for text in [
            &mut self.x,
            &mut self.y,
            &mut self.z,
            &mut self.start,
            &mut self.end,
        ] {
            if let Ok(expr) = Expr::parse(text) {
                *text = replace_table_references(text, &expr, table, column, new);
            }
        }
    }
}

impl FeatureInfo for EquationCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        if let Some(frame) = &self.frame {
            frame.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.check_fields()?;
        match &self.frame {
            Some(frame) => frame.check(ctx, Want::Plane),
            None => Ok(()),
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

/// The formulas read, with the range in `t`'s own terms: a plain number
/// as it is, a length in millimetres, an angle in radians.
struct Formulas<'a> {
    table: &'a ParameterTable,
    unit: VariableUnit,
    exprs: Vec<(&'static str, Expr)>,
    start: f64,
    end: f64,
    /// The design's length and angle units, or the curve's own
    /// ([`curve_context`]).
    design: ExprContext,
    /// The formulas' context: that length unit, radians.
    context: ExprContext,
}

/// Where the formulas put a curve's points and the spline through them.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// The points, in the frame; a closed curve's first is not repeated.
    pub points: Vec<Vec3>,
    /// It ends where it starts: a closed spline through the points.
    pub closed: bool,
    /// The spline through the points, in the frame.
    pub spline: Curve3,
    /// The largest distance of the spline from the formulas found between
    /// the points, mm.
    pub deviation: f64,
    /// Its points reached [`MAX_POINTS`] with the deviation still above
    /// the tolerance.
    pub capped: bool,
    /// Where the curve crosses or touches itself, in the frame; None when
    /// it does not.
    pub crossing: Option<Vec3>,
}

/// One placement of points at `t`s: the points (all of them, a closed
/// curve's last at its first), the spline, each span's largest deviation
/// and the formulas' points midway in each span.
struct Placed {
    points: Vec<Vec3>,
    spline: Curve3,
    deviations: Vec<f64>,
    middles: Vec<Vec3>,
}

impl<'a> Formulas<'a> {
    fn new<P>(def: &EquationCurveDef<P>, table: &'a ParameterTable) -> Result<Self, String> {
        def.check_fields()?;
        let design = curve_context(def.expression_units, table.context());
        let context = formula_context(design);
        let mut exprs = Vec::with_capacity(3);
        for field in FIELDS {
            let expr = Expr::parse(def.formula(field).trim())
                .map_err(|e| format!("the formula {field} does not read: {}", e.message()))?;
            exprs.push((field, expr));
        }
        let bound = |end: RangeEnd, text: &str| -> Result<f64, String> {
            let expr = Expr::parse(text.trim()).map_err(|e| end.unread(&e.message()))?;
            let failed = |e: &crate::expr::EvalError| end.failed(&table.eval_message(e, ""));
            let value = match def.variable_unit {
                VariableUnit::Length => {
                    expr.eval_as(table, &design, Unit::of_length(design.default_length_unit))
                        .map_err(|e| failed(&e))?
                        .value
                }
                VariableUnit::Angle => {
                    expr.eval_as(table, &design, Unit::of_angle(design.default_angle_unit))
                        .map_err(|e| failed(&e))?
                        .value
                }
                VariableUnit::Plain => {
                    let q = expr.eval(table, &context).map_err(|e| failed(&e))?;
                    if q.dims != Dims::NONE && q.dims != Dims::ANGLE {
                        return Err(end.with_units(&q.dims.to_string()));
                    }
                    q.value
                }
            };
            if value.is_finite() {
                Ok(value)
            } else {
                Err(end.not_finite())
            }
        };
        let start = bound(RangeEnd::Start, &def.start)?;
        let end = bound(RangeEnd::End, &def.end)?;
        if end <= start {
            return Err(format!(
                "the range of t is empty or reversed: its end ({}) must be greater than its \
                 start ({})",
                def.end.trim(),
                def.start.trim()
            ));
        }
        Ok(Self {
            table,
            unit: def.variable_unit,
            exprs,
            start,
            end,
            design,
            context,
        })
    }

    /// `t` at `v` as the formulas see it.
    fn shown(&self, v: f64) -> Quantity {
        match self.unit {
            VariableUnit::Plain => Quantity::unitless(v),
            VariableUnit::Length => Quantity::new(v, Dims::LENGTH),
            VariableUnit::Angle => Quantity::new(v, Dims::ANGLE),
        }
    }

    /// `t` at `v` in words: `2.5`, a length `5 mm` and an angle `90 deg`
    /// in the design's units.
    fn shown_text(&self, v: f64) -> String {
        let number = |value: f64| format_number(value, 6);
        match self.unit {
            VariableUnit::Plain => number(v),
            VariableUnit::Length => format!(
                "{} {}",
                number(v / Unit::of_length(self.design.default_length_unit).to_canonical(1.0)),
                self.design.default_length_unit.symbol()
            ),
            VariableUnit::Angle => format!(
                "{} {}",
                number(v / self.design.default_angle_unit.radians()),
                self.design.default_angle_unit.symbol()
            ),
        }
    }

    /// The point of the formulas at `v`, in the frame, mm.
    fn point(&self, v: f64) -> Result<Vec3, String> {
        let lookup = WithVariable {
            table: self.table,
            name: VARIABLE,
            value: self.shown(v),
        };
        let mut point = [0.0; 3];
        for (k, (field, expr)) in self.exprs.iter().enumerate() {
            let at = || self.shown_text(v);
            let q = expr.eval(&lookup, &self.context).map_err(|e| {
                format!(
                    "the formula {field} cannot be evaluated at t = {}: {}",
                    at(),
                    self.table.eval_message(&e, "")
                )
            })?;
            let Some(mm) = formula_length(q, &self.context) else {
                return Err(format!(
                    "the formula {field} gives no length at t = {} (its value has the units {}): \
                     it is to give a length, or a plain number in the design's length unit",
                    at(),
                    q.dims
                ));
            };
            if !mm.is_finite() {
                return Err(format!(
                    "the formula {field} gives no finite value at t = {}",
                    at()
                ));
            }
            point[k] = mm;
        }
        Ok(point)
    }

    /// The unit direction in which the curve leaves its end at `t` into
    /// its first span, toward `toward` (whose point is `neighbour`): the
    /// formulas' derivative by a second-order difference over a thousandth
    /// of the span; where the curve stands still at its end, the way it
    /// then moves; the chord to the neighbour when neither gives one.
    fn end_tangent(&self, t: f64, toward: f64, neighbour: Vec3) -> Result<Vec3, String> {
        let h = (toward - t) * 1e-3;
        let p0 = self.point(t)?;
        let p1 = self.point(t + h)?;
        let p2 = self.point(t + 2.0 * h)?;
        let size = 1.0 + norm(p0);
        let derivative = scale(
            add(add(scale(p0, -3.0), scale(p1, 4.0)), scale(p2, -1.0)),
            1.0 / (2.0 * h.abs()),
        );
        if norm(derivative) * h.abs() > 1e-12 * size
            && let Some(direction) = unit(derivative)
        {
            return Ok(direction);
        }
        let moved = sub(p1, p0);
        if norm(moved) > 1e-12 * size
            && let Some(direction) = unit(moved)
        {
            return Ok(direction);
        }
        unit(sub(neighbour, p0))
            .ok_or_else(|| "no spline runs through the curve's points".to_owned())
    }

    /// The points at `ts` (the range's start first, its end last), the
    /// spline through them and how far it is from the formulas in each
    /// span.
    fn place_at(&self, ts: &[f64], closed: bool) -> Result<Placed, String> {
        let points = ts
            .iter()
            .map(|t| self.point(*t))
            .collect::<Result<Vec<_>, _>>()?;
        let size = points
            .iter()
            .fold(0.0_f64, |m, p| {
                m.max(p[0].abs()).max(p[1].abs()).max(p[2].abs())
            })
            .max(1.0);
        let least = SPATIAL_MIN_SEGMENT.max(1e-9 * size);
        let spans = ts.len() - 1;
        for i in 0..spans {
            if distance(points[i], points[i + 1]) <= least {
                return Err(format!(
                    "the formulas give the same point at t = {} and t = {}: a curve that stands \
                     still cannot be drawn; change the range or the formulas",
                    self.shown_text(ts[i]),
                    self.shown_text(ts[i + 1])
                ));
            }
        }
        let spline = if closed {
            closed_spline_through(&points[..points.len() - 1])?
        } else {
            let last = ts.len() - 1;
            let start = self.end_tangent(ts[0], ts[1], points[1])?;
            let end = scale(
                self.end_tangent(ts[last], ts[last - 1], points[last - 1])?,
                -1.0,
            );
            open_spline_through(&points, start, end)?
        };
        let Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } = &spline
        else {
            return Err("no spline runs through the curve's points".to_owned());
        };
        let degree = *degree as usize;
        // The spline's parameter at each point: its distinct knots, one at
        // each point (a closed spline's last at its first point again).
        let mut at: Vec<f64> = Vec::with_capacity(ts.len());
        for k in &knots[degree..knots.len() - degree] {
            if at.last().is_none_or(|last| k > last) {
                at.push(*k);
            }
        }
        if at.len() != ts.len() {
            let (u0, u1) = (knots[degree], knots[knots.len() - degree - 1]);
            at = (0..ts.len())
                .map(|i| u0 + (u1 - u0) * i as f64 / spans as f64)
                .collect();
        }
        let on = |u: f64| bspline_point(degree, poles, weights, knots, u);
        let mut deviations = Vec::with_capacity(spans);
        let mut middles = Vec::with_capacity(spans);
        for i in 0..spans {
            let mut worst = 0.0_f64;
            for f in [0.25, 0.5, 0.75] {
                let p = self.point(ts[i] + f * (ts[i + 1] - ts[i]))?;
                worst = worst.max(closest_in(&on, p, at[i], at[i + 1]));
                if f == 0.5 {
                    middles.push(p);
                }
            }
            deviations.push(worst);
        }
        Ok(Placed {
            points,
            spline,
            deviations,
            middles,
        })
    }

    /// Points that keep the spline within `tolerance` of the formulas,
    /// more where the curve bends, at most [`MAX_POINTS`].
    fn place(&self, tolerance: f64) -> Result<Placement, String> {
        let closed = distance(self.point(self.start)?, self.point(self.end)?) <= tolerance;
        let target = 0.8 * tolerance;
        let mut ts: Vec<f64> = (0..=FIRST_SPANS)
            .map(|i| self.start + (self.end - self.start) * i as f64 / FIRST_SPANS as f64)
            .collect();
        let mut round = 0;
        loop {
            let placed = self.place_at(&ts, closed)?;
            let deviation = placed.deviations.iter().copied().fold(0.0, f64::max);
            let count = if closed { ts.len() - 1 } else { ts.len() };
            // The spans to cut, the furthest first, as many as the most
            // points allow.
            let mut cut: Vec<(usize, usize)> = placed
                .deviations
                .iter()
                .enumerate()
                .filter(|(_, d)| **d > target)
                .map(|(i, d)| {
                    // A cubic spline's error falls with the fourth power
                    // of the spacing.
                    let parts = ((d / target).powf(0.25) * 1.2).ceil().clamp(2.0, 4.0) as usize;
                    (i, parts)
                })
                .collect();
            cut.sort_by(|a, b| placed.deviations[b.0].total_cmp(&placed.deviations[a.0]));
            let mut room = MAX_POINTS.saturating_sub(count);
            let mut parts = vec![1_usize; ts.len() - 1];
            for (i, n) in cut {
                if room == 0 {
                    break;
                }
                let n = n.min(room + 1);
                parts[i] = n;
                room -= n - 1;
            }
            round += 1;
            if parts.iter().all(|n| *n == 1) || round >= MAX_ROUNDS {
                let fit = if closed {
                    placed.points[..placed.points.len() - 1].to_vec()
                } else {
                    placed.points.clone()
                };
                let crossing = crosses(&placed.points, &placed.middles, closed, tolerance);
                return Ok(Placement {
                    points: fit,
                    closed,
                    spline: placed.spline,
                    deviation,
                    capped: deviation > tolerance,
                    crossing,
                });
            }
            let mut next = Vec::with_capacity(ts.len() + parts.iter().sum::<usize>());
            for (i, n) in parts.iter().enumerate() {
                for j in 0..*n {
                    next.push(ts[i] + (ts[i + 1] - ts[i]) * j as f64 / *n as f64);
                }
            }
            next.push(ts[ts.len() - 1]);
            ts = next;
        }
    }
}

/// The distance from `p` to the spline `on` between its parameters `a`
/// and `b` (a golden-section search for the nearest point there).
fn closest_in(on: &dyn Fn(f64) -> Vec3, p: Vec3, a: f64, b: f64) -> f64 {
    const RATIO: f64 = 0.618_033_988_749_894_9;
    let away = |u: f64| distance(on(u), p);
    let (mut lo, mut hi) = (a.min(b), a.max(b));
    let mut c = hi - RATIO * (hi - lo);
    let mut d = lo + RATIO * (hi - lo);
    let (mut fc, mut fd) = (away(c), away(d));
    for _ in 0..48 {
        if fc < fd {
            hi = d;
            d = c;
            fd = fc;
            c = hi - RATIO * (hi - lo);
            fc = away(c);
        } else {
            lo = c;
            c = d;
            fc = fd;
            d = lo + RATIO * (hi - lo);
            fd = away(d);
        }
    }
    fc.min(fd).min(away(a)).min(away(b))
}

/// The closed cubic spline through `points` (at least three), as a 3D
/// sketch's closed fit point spline is made: chord length parameters,
/// smooth (C2) through the first point.
fn closed_spline_through(points: &[Vec3]) -> Result<Curve3, String> {
    let failed = || "no spline runs through the curve's points".to_owned();
    let mut system = SpatialSystem::new();
    let ids = points
        .iter()
        .map(|p| system.add_point(*p))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| failed())?;
    let id = system
        .add_fitted_spline(&ids, [SplineEnd::Periodic, SplineEnd::Periodic])
        .map_err(|_| failed())?;
    let g = system.spline(id).ok_or_else(failed)?;
    Ok(Curve3::BSpline {
        degree: u32::try_from(g.degree).map_err(|_| failed())?,
        poles: g.control_points,
        weights: Vec::new(),
        knots: g.knots,
    })
}

/// The cubic B-spline basis functions of `knots` that are not zero at `u`
/// in the span starting at knot `span` (The NURBS Book, A2.2): those of the
/// control points `span - 3` to `span`.
fn cubic_basis(knots: &[f64], span: usize, u: f64) -> [f64; 4] {
    let mut n = [1.0, 0.0, 0.0, 0.0];
    let mut left = [0.0; 4];
    let mut right = [0.0; 4];
    for j in 1..=3 {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let temp = if den == 0.0 { 0.0 } else { n[r] / den };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    n
}

/// The open cubic spline through `points` (at least two) whose ends run
/// along `start` and `end` (unit tangents, the way the curve runs): chord
/// length parameters from 0 to 1, a knot at each inner point (the knots of
/// the 3D sketch's fit point spline), and at each end the derivative the
/// tangent times the total chord length (as a fit point's own tangent is
/// taken, `mitcad_solver` `interpolate_with`). The ends then bend as the
/// formulas do: a natural spline's ends are straight (no curvature), where
/// a sweep's frame along the curve is not defined (mitcad#3222: a Pipe
/// along such a curve failed).
fn open_spline_through(points: &[Vec3], start: Vec3, end: Vec3) -> Result<Curve3, String> {
    let failed = || "no spline runs through the curve's points".to_owned();
    let n = points
        .len()
        .checked_sub(1)
        .filter(|n| *n >= 1)
        .ok_or_else(failed)?;
    let mut params = Vec::with_capacity(n + 1);
    let mut total = 0.0;
    params.push(0.0);
    for w in points.windows(2) {
        total += distance(w[0], w[1]);
        params.push(total);
    }
    if total <= 0.0 {
        return Err(failed());
    }
    for u in &mut params {
        *u /= total;
    }
    params[n] = 1.0;
    let mut knots = vec![0.0; 4];
    knots.extend_from_slice(&params[1..n]);
    knots.extend([1.0; 4]);
    // n + 3 control points: the ends, one beside each along its tangent,
    // and those between solved so that the curve runs through the inner
    // points (a tridiagonal system).
    let mut poles = vec![[0.0; 3]; n + 3];
    poles[0] = points[0];
    poles[1] = add(points[0], scale(start, total * params[1] / 3.0));
    poles[n + 1] = sub(points[n], scale(end, total * (1.0 - params[n - 1]) / 3.0));
    poles[n + 2] = points[n];
    // Row i (1 to n - 1): N_i P_i + N_i+1 P_i+1 + N_i+2 P_i+2 = Q_i at
    // u_i, its unknowns P_2 to P_n.
    let m = n - 1;
    let mut lower = vec![0.0; m];
    let mut diagonal = vec![0.0; m];
    let mut upper = vec![0.0; m];
    let mut rhs = vec![[0.0; 3]; m];
    for i in 1..n {
        let span = 3 + i;
        let b = cubic_basis(&knots, span, params[i]);
        // b[k] belongs to control point span - 3 + k = i + k; b[3] is 0.
        let row = i - 1;
        let mut q = points[i];
        if i == 1 {
            q = sub(q, scale(poles[1], b[0]));
        } else {
            lower[row] = b[0];
        }
        diagonal[row] = b[1];
        if i + 2 <= n {
            upper[row] = b[2];
        } else {
            q = sub(q, scale(poles[n + 1], b[2]));
        }
        rhs[row] = q;
    }
    // Thomas's algorithm: the cubic spline's collocation matrix is
    // totally positive, so it needs no pivoting.
    for row in 1..m {
        let w = lower[row] / diagonal[row - 1];
        diagonal[row] -= w * upper[row - 1];
        rhs[row] = sub(rhs[row], scale(rhs[row - 1], w));
        if !diagonal[row].is_finite() || diagonal[row].abs() < 1e-14 {
            return Err(failed());
        }
    }
    if m > 0 {
        if diagonal[0].abs() < 1e-14 {
            return Err(failed());
        }
        poles[m + 1] = scale(rhs[m - 1], 1.0 / diagonal[m - 1]);
        for row in (0..m - 1).rev() {
            poles[row + 2] = scale(
                sub(rhs[row], scale(poles[row + 3], upper[row])),
                1.0 / diagonal[row],
            );
        }
    }
    if poles.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
        return Err(failed());
    }
    Ok(Curve3::BSpline {
        degree: 3,
        poles,
        weights: Vec::new(),
        knots,
    })
}

/// The distance between the segments `a`-`b` and `c`-`d`.
#[cfg(test)]
fn segment_distance(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f64 {
    let (p, q) = segment_nearest(a, b, c, d);
    distance(p, q)
}

/// The nearest points of the segments `a`-`b` and `c`-`d`, one on each.
pub(crate) fn segment_nearest(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let u = sub(b, a);
    let v = sub(d, c);
    let w = sub(a, c);
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let (uw, vw) = (dot(u, w), dot(v, w));
    let den = uu * vv - uv * uv;
    // The nearest points' parameters on each segment, clamped to it.
    let mut s = if den > 1e-12 * uu * vv {
        ((uv * vw - vv * uw) / den).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = if vv > 0.0 { (uv * s + vw) / vv } else { 0.0 };
    if t < 0.0 {
        t = 0.0;
        s = if uu > 0.0 {
            (-uw / uu).clamp(0.0, 1.0)
        } else {
            0.0
        };
    } else if t > 1.0 {
        t = 1.0;
        s = if uu > 0.0 {
            ((uv - uw) / uu).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    (add(a, scale(u, s)), add(c, scale(v, t)))
}

/// Where the polyline through the points and the formulas' points midway
/// between them (`points` a closed curve's with its first again last)
/// comes within `tolerance` of itself away from where it runs: midway
/// between the nearest points of the first two pieces that do; None when
/// none do.
fn crosses(points: &[Vec3], middles: &[Vec3], closed: bool, tolerance: f64) -> Option<Vec3> {
    let mut line = Vec::with_capacity(points.len() + middles.len());
    for (i, p) in points.iter().enumerate() {
        line.push(*p);
        if let Some(m) = middles.get(i) {
            line.push(*m);
        }
    }
    let n = line.len().saturating_sub(1);
    // The length along the polyline to each of its points.
    let mut along = Vec::with_capacity(line.len());
    let mut total = 0.0;
    along.push(0.0);
    for w in line.windows(2) {
        total += distance(w[0], w[1]);
        along.push(total);
    }
    let reach = 2.0 * tolerance;
    let boxes: Vec<(Vec3, Vec3)> = (0..n)
        .map(|i| {
            let (a, b) = (line[i], line[i + 1]);
            (
                std::array::from_fn(|k| a[k].min(b[k]) - tolerance),
                std::array::from_fn(|k| a[k].max(b[k]) + tolerance),
            )
        })
        .collect();
    for i in 0..n {
        for j in i + 2..n {
            // Pieces near each other along the curve are near in space:
            // only those apart along it count, the closing piece of a
            // closed curve and its first are neighbours.
            let between = along[j] - along[i + 1];
            let around = if closed {
                total - along[j + 1] + along[i]
            } else {
                f64::INFINITY
            };
            if between <= reach || around <= reach {
                continue;
            }
            let (lo, hi) = (boxes[i], boxes[j]);
            if (0..3).any(|k| lo.1[k] < hi.0[k] || hi.1[k] < lo.0[k]) {
                continue;
            }
            let (p, q) = segment_nearest(line[i], line[i + 1], line[j], line[j + 1]);
            if distance(p, q) <= tolerance {
                return Some(scale(add(p, q), 0.5));
            }
        }
    }
    None
}

/// Where a 3D Equation Curve's spline crosses or touches itself within
/// `tolerance` (mitcad#3513), as the curve reaches a feature that uses it
/// (in that feature's coordinates, moved as the feature reads it): the
/// polyline through the spline's points at its distinct knots (the points
/// the formulas placed, `Formulas::place_at`) and midway between them,
/// checked as `crosses` checks the curve's own; None when it does not
/// cross itself, or for a curve that is no spline.
pub fn spline_crossing(curve: &Curve3, tolerance: f64) -> Option<Vec3> {
    let line = spline_line(curve, 2)?;
    let points: Vec<Vec3> = line.iter().step_by(2).copied().collect();
    let middles: Vec<Vec3> = line.iter().skip(1).step_by(2).copied().collect();
    let closed = distance(points[0], points[points.len() - 1]) <= tolerance;
    crosses(&points, &middles, closed, tolerance)
}

/// The polyline through a spline's points at its distinct knots and
/// `per_span - 1` more evenly between each two (by the parameter), in
/// order; None for a curve that is no spline, or one without a span.
pub(crate) fn spline_line(curve: &Curve3, per_span: usize) -> Option<Vec<Vec3>> {
    let Curve3::BSpline {
        degree,
        poles,
        weights,
        knots,
    } = curve
    else {
        return None;
    };
    if per_span == 0 {
        return None;
    }
    let at = spline_spans(curve)?;
    let degree = *degree as usize;
    let on = |u: f64| bspline_point(degree, poles, weights, knots, u);
    let mut line = Vec::with_capacity((at.len() - 1) * per_span + 1);
    for w in at.windows(2) {
        for k in 0..per_span {
            line.push(on(w[0] + (w[1] - w[0]) * k as f64 / per_span as f64));
        }
    }
    line.push(on(at[at.len() - 1]));
    Some(line)
}

/// The distinct knots of a spline from its start to its end, two or more;
/// None for a curve that is no spline, or one without a span.
pub(crate) fn spline_spans(curve: &Curve3) -> Option<Vec<f64>> {
    let Curve3::BSpline {
        degree,
        poles,
        knots,
        ..
    } = curve
    else {
        return None;
    };
    let degree = *degree as usize;
    if degree == 0 || poles.len() <= degree || knots.len() < poles.len() + degree + 1 {
        return None;
    }
    let mut at: Vec<f64> = Vec::new();
    for k in &knots[degree..knots.len() - degree] {
        if at.last().is_none_or(|last| k > last) {
            at.push(*k);
        }
    }
    (at.len() >= 2).then_some(at)
}

/// Where a 3D Equation Curve's spline comes closer to itself than
/// `width` away from where it runs (mitcad#3579), without crossing: how
/// close (`gap`) and the two nearest points (`near`), one on each part.
#[derive(Debug, Clone, PartialEq)]
pub struct NearPass {
    pub gap: f64,
    pub near: [Vec3; 2],
}

/// The points [`spline_near_pass`] takes in each knot span.
const NEAR_PASS_SAMPLES: usize = 4;

/// Where a 3D Equation Curve's spline, as a feature reads it, comes closer
/// to itself than `width` away from where it runs (mitcad#3579: a Pipe
/// whose section is that wide would pass through itself there): the
/// least such gap and its two points; None when it comes no closer, or
/// for a curve that is no spline.
///
/// The polyline through the spline's points at its distinct knots and
/// three more in each span; two pieces of it count when the curve between
/// them (both ways round a closed curve) leaves the ball of `width` about
/// the middle of their nearest points: the curve went away and came back.
/// A bend, however tight, never leaves that ball, so it is no near pass
/// (a bend tighter than the section is the Pipe's own check). Only
/// certain passes count: closer than `width` less twice the curve's
/// `tolerance` (the polyline's points lie on the spline, its pieces near
/// it). A crossing is [`spline_crossing`]'s.
pub fn spline_near_pass(curve: &Curve3, width: f64, tolerance: f64) -> Option<NearPass> {
    if !(width - 2.0 * tolerance > 0.0 && width.is_finite()) {
        return None;
    }
    let line = spline_line(curve, NEAR_PASS_SAMPLES)?;
    let closed = distance(line[0], line[line.len() - 1]) <= tolerance;
    line_near_pass(&line, closed, width, tolerance)
}

/// The finer polyline [`spline_near_pass_in`] measures lengths along:
/// this many of its pieces in each piece of the near pass's polyline.
const NEAR_PASS_FINE: usize = 8;

/// [`spline_near_pass`] over the part of the spline a sweep or a pipe
/// covers (mitcad#3590): from `from` to `to`, fractions of the curve's
/// length from its start; on a closed curve `from` below 0 or `to` above
/// 1 runs on across its start. Only passes inside the part count, the
/// curve between them the part's own (the part is open unless it is the
/// whole curve), and only certain ones: the part shortened by the curve's
/// `tolerance` at each end, as its ends are measured along the spline's
/// polyline, not where the geometry kernel cuts the path.
pub fn spline_near_pass_in(
    curve: &Curve3,
    width: f64,
    tolerance: f64,
    from: f64,
    to: f64,
) -> Option<NearPass> {
    if !(width - 2.0 * tolerance > 0.0 && width.is_finite() && from.is_finite() && to.is_finite()) {
        return None;
    }
    if from <= 0.0 && to >= 1.0 {
        return spline_near_pass(curve, width, tolerance);
    }
    let fine = spline_line(curve, NEAR_PASS_SAMPLES * NEAR_PASS_FINE)?;
    // The near pass's polyline (every NEAR_PASS_FINE-th point of the fine
    // one: the same parameters) and the length along the fine one to each
    // of its points.
    let line: Vec<Vec3> = fine.iter().step_by(NEAR_PASS_FINE).copied().collect();
    let mut along = Vec::with_capacity(line.len());
    let mut total = 0.0;
    along.push(0.0);
    for (k, w) in fine.windows(2).enumerate() {
        total += distance(w[0], w[1]);
        if (k + 1) % NEAR_PASS_FINE == 0 {
            along.push(total);
        }
    }
    if along.len() != line.len() || total <= 0.0 {
        return None;
    }
    let closed = distance(line[0], line[line.len() - 1]) <= tolerance;
    let (a, b) = (from * total + tolerance, to * total - tolerance);
    if b <= a {
        return None;
    }
    let spans = if closed && a < 0.0 {
        vec![(a + total, total), (0.0, b)]
    } else if closed && b > total {
        vec![(a, total), (0.0, b - total)]
    } else {
        vec![(a.max(0.0), b.min(total))]
    };
    let mut part: Vec<Vec3> = Vec::new();
    for (start, end) in spans {
        let cut = line_part(&line, &along, start, end);
        // Across a closed curve's start: its end and its start are one
        // point.
        let skip = usize::from(!part.is_empty());
        part.extend(cut.into_iter().skip(skip));
    }
    line_near_pass(&part, false, width, tolerance)
}

/// The part of a polyline from `start` to `end` along it (`along`: the
/// length to each of its points): the points between and the two ends on
/// its pieces.
fn line_part(line: &[Vec3], along: &[f64], start: f64, end: f64) -> Vec<Vec3> {
    let at = |s: f64| -> Vec3 {
        let i = along
            .windows(2)
            .position(|w| s <= w[1])
            .unwrap_or(along.len().saturating_sub(2));
        let (s0, s1) = (along[i], along[i + 1]);
        let f = if s1 > s0 {
            ((s - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        add(line[i], scale(sub(line[i + 1], line[i]), f))
    };
    if end <= start || line.len() < 2 {
        return Vec::new();
    }
    let mut part = vec![at(start)];
    part.extend(
        line.iter()
            .zip(along)
            .filter(|(_, s)| **s > start && **s < end)
            .map(|(p, _)| *p),
    );
    part.push(at(end));
    part
}

/// [`spline_near_pass`] on the polyline `line` (closed when its ends meet).
fn line_near_pass(line: &[Vec3], closed: bool, width: f64, tolerance: f64) -> Option<NearPass> {
    let limit = width - 2.0 * tolerance;
    if !(limit > 0.0 && width.is_finite()) || line.len() < 2 {
        return None;
    }
    let n = line.len() - 1;
    // The length along the polyline to each of its points.
    let mut along = Vec::with_capacity(line.len());
    let mut total = 0.0;
    along.push(0.0);
    for w in line.windows(2) {
        total += distance(w[0], w[1]);
        along.push(total);
    }
    let half = 0.5 * limit;
    let boxes: Vec<(Vec3, Vec3)> = (0..n)
        .map(|i| {
            let (a, b) = (line[i], line[i + 1]);
            (
                std::array::from_fn(|k| a[k].min(b[k]) - half),
                std::array::from_fn(|k| a[k].max(b[k]) + half),
            )
        })
        .collect();
    // Whether one of the points `ks` lies further than `width` from `m`.
    let leaves = |ks: &mut dyn Iterator<Item = usize>, m: Vec3| {
        for k in ks {
            if distance(line[k], m) > width {
                return true;
            }
        }
        false
    };
    let mut best: Option<NearPass> = None;
    for i in 0..n {
        for j in i + 2..n {
            // Every point of a part no longer than `width` between the two
            // lies within `width` of their middle: it cannot leave.
            let between = along[j] - along[i + 1];
            let around = if closed {
                total - along[j + 1] + along[i]
            } else {
                f64::INFINITY
            };
            if between <= width || around <= width {
                continue;
            }
            let (lo, hi) = (boxes[i], boxes[j]);
            if (0..3).any(|k| lo.1[k] < hi.0[k] || hi.1[k] < lo.0[k]) {
                continue;
            }
            let (p, q) = segment_nearest(line[i], line[i + 1], line[j], line[j + 1]);
            let gap = distance(p, q);
            if gap >= limit || best.as_ref().is_some_and(|b| gap >= b.gap) {
                continue;
            }
            let m = scale(add(p, q), 0.5);
            if !leaves(&mut (i + 1..=j), m) {
                continue;
            }
            if closed && !leaves(&mut (j + 1..=n).chain(0..=i), m) {
                continue;
            }
            best = Some(NearPass { gap, near: [p, q] });
        }
    }
    best
}

/// The tolerance of the 3D Equation Curve `feature` (mitcad#3513), when
/// it is one: what [`spline_crossing`] checks its curve with.
pub fn tolerance_of(feature: Option<&super::FeatureDef>) -> Option<f64> {
    match feature {
        Some(super::FeatureDef::EquationCurve(def)) => Some(def.tolerance),
        _ => None,
    }
}

/// The curve's points and spline in its frame placed by the parameters of
/// `table` (the frame is applied by the evaluation).
pub fn place<P>(def: &EquationCurveDef<P>, table: &ParameterTable) -> Result<Placement, String> {
    Formulas::new(def, table)?.place(def.tolerance)
}

/// `p` of the frame in the component's coordinates.
fn in_frame(frame: &DatumPlane, p: Vec3) -> Vec3 {
    let normal = cross(frame.x_axis, frame.y_axis);
    add(
        frame.origin,
        add(
            add(scale(frame.x_axis, p[0]), scale(frame.y_axis, p[1])),
            scale(normal, p[2]),
        ),
    )
}

impl<K: Kernel> Evaluate<K> for EquationCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // The parameters it names and the tables it looks values up in are
        // read, so that a change of one makes the curve again.
        for name in self.parameter_names() {
            if let Some(id) = ctx.env.params.find(&name) {
                // A text parameter gives no number; the formula says so.
                let _ = ctx.param(id);
            }
        }
        for name in self.table_names() {
            // A table the design lacks: the formula says so.
            let _ = ctx.table(&name);
        }
        let placed = place(self, ctx.env.params.table())?;
        let frame = match &self.frame {
            Some(reference) => ctx.plane(reference)?,
            None => DatumPlane {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            },
        };
        let Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } = placed.spline
        else {
            return Err("no spline runs through the curve's points".to_owned());
        };
        let curve = Curve3::BSpline {
            degree,
            poles: poles.iter().map(|p| in_frame(&frame, *p)).collect(),
            weights,
            knots,
        };
        if placed.capped {
            ctx.warn(format!(
                "with {MAX_POINTS} points, the most an equation curve takes, the curve is still \
                 up to {} mm from its formulas (its tolerance is {} mm): a larger tolerance or a \
                 shorter range follows them",
                format_number(placed.deviation, 4),
                self.tolerance
            ));
        }
        // A warning only: a construction curve or an Intersection Curve may
        // cross itself; a Sweep or Pipe along it and a Loft through it
        // refuse it (mitcad#3513, `path::refuse_crossing`). The place is
        // painted on hover.
        if let Some(at) = placed.crossing {
            ctx.warn_at(
                "the curve crosses or touches itself: a sweep or pipe along it, or a loft \
                 through it, would cross itself there and is refused",
                vec![crate::notice::NoticePlace::point(in_frame(&frame, at))],
            );
        }
        ctx.inform(format!(
            "the curve runs through {} points of its formulas, within {} mm of them",
            placed.points.len(),
            format_number(placed.deviation, 4)
        ));
        let uid = ctx.uid;
        Ok(FeatureOutput {
            extras: Extras::of_curve(vec![PathCurve {
                name: format!("{uid}:curve1"),
                curve,
            }]),
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(x: &str, y: &str, z: &str, start: &str, end: &str) -> EquationCurveDef {
        EquationCurveDef {
            x: x.to_owned(),
            y: y.to_owned(),
            z: z.to_owned(),
            start: start.to_owned(),
            end: end.to_owned(),
            variable_unit: VariableUnit::Plain,
            frame: None,
            tolerance: DEFAULT_TOLERANCE,
            expression_units: None,
            values: PhantomData,
        }
    }

    fn table() -> ParameterTable {
        ParameterTable::default()
    }

    /// The spline's point at `u`.
    fn at(curve: &Curve3, u: f64) -> Vec3 {
        let Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } = curve
        else {
            panic!("not a spline: {curve:?}");
        };
        bspline_point(*degree as usize, poles, weights, knots, u)
    }

    #[test]
    fn a_helix_of_formulas_stays_within_its_tolerance() {
        let table = table();
        let placed = place(
            &def("10*cos(t)", "10*sin(t)", "5*t/(2*PI)", "0", "6*PI"),
            &table,
        )
        .unwrap();
        assert!(!placed.closed);
        assert!(!placed.capped);
        assert!(placed.crossing.is_none());
        assert!(placed.deviation <= 0.8 * DEFAULT_TOLERANCE, "{placed:?}");
        // From (10, 0, 0) to (10, 0, 15), every sampled spline point on the
        // cylinder of radius 10 within the tolerance.
        assert!(distance(at(&placed.spline, 0.0), [10.0, 0.0, 0.0]) < 1e-9);
        assert!(distance(at(&placed.spline, 1.0), [10.0, 0.0, 15.0]) < 1e-9);
        for i in 0..=2000 {
            let p = at(&placed.spline, f64::from(i) / 2000.0);
            assert!(
                (p[0].hypot(p[1]) - 10.0).abs() <= DEFAULT_TOLERANCE,
                "{p:?} is off the cylinder"
            );
        }
    }

    #[test]
    fn an_open_curve_s_ends_run_along_its_formulas_and_bend() {
        // The helix runs along (0, 10, 5 / 2 pi) at both ends.
        let table = table();
        let placed = place(
            &def("10*cos(t)", "10*sin(t)", "5*t/(2*PI)", "0", "6*PI"),
            &table,
        )
        .unwrap();
        let Curve3::BSpline { poles, .. } = &placed.spline else {
            panic!("not a spline: {:?}", placed.spline);
        };
        let n = poles.len() - 1;
        let tangent = unit([0.0, 10.0, 5.0 / std::f64::consts::TAU]).unwrap();
        let start = unit(sub(poles[1], poles[0])).unwrap();
        let end = unit(sub(poles[n], poles[n - 1])).unwrap();
        assert!(distance(start, tangent) < 1e-6, "{start:?}");
        assert!(distance(end, tangent) < 1e-6, "{end:?}");
        // The third pole lies off the tangent: the end bends (a natural
        // spline's three first poles lie on a line, no curvature there).
        let off = |p: Vec3, from: Vec3, along: Vec3| {
            let d = sub(p, from);
            distance(d, scale(along, dot(d, along)))
        };
        assert!(off(poles[2], poles[0], tangent) > 0.01, "{poles:?}");
        assert!(off(poles[n - 2], poles[n], tangent) > 0.01, "{poles:?}");
    }

    #[test]
    fn a_clamped_spline_runs_through_its_points() {
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 2.0, 1.0],
            [20.0, -1.0, 3.0],
            [30.0, 4.0, 2.0],
            [35.0, 9.0, 0.0],
        ];
        let spline = open_spline_through(&points, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
        let Curve3::BSpline { knots, .. } = &spline else {
            panic!("not a spline");
        };
        // Each point at its knot (chord length parameters).
        let inner = &knots[4..knots.len() - 4];
        assert_eq!(inner.len(), points.len() - 2);
        assert!(distance(at(&spline, 0.0), points[0]) < 1e-12);
        for (u, p) in inner.iter().zip(&points[1..points.len() - 1]) {
            assert!(
                distance(at(&spline, *u), *p) < 1e-9,
                "{u}: {:?}",
                at(&spline, *u)
            );
        }
        assert!(distance(at(&spline, 1.0), points[4]) < 1e-12);
        // Two points: one span, its ends along the tangents.
        let two = open_spline_through(&points[..2], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        assert!(distance(at(&two, 1.0), points[1]) < 1e-12);
    }

    #[test]
    fn points_go_where_the_curve_bends() {
        // A straight run with a narrow bump at x = 50: the points are far
        // denser at the bump (10 mm of the 60) than along the rest.
        let table = table();
        let placed = place(&def("t", "5*exp(-(t - 50)^2)", "0", "0", "60"), &table).unwrap();
        assert!(!placed.capped, "{placed:?}");
        assert!(placed.deviation <= 0.8 * DEFAULT_TOLERANCE, "{placed:?}");
        let bent = placed
            .points
            .iter()
            .filter(|p| (p[0] - 50.0).abs() < 5.0)
            .count();
        let straight = placed.points.len() - bent;
        let (near, away) = (bent as f64 / 10.0, straight as f64 / 50.0);
        assert!(
            near > 3.0 * away,
            "{bent} points at the bump, {straight} along the rest"
        );
    }

    #[test]
    fn a_closed_curve_is_closed_and_a_figure_eight_crosses_itself() {
        let table = table();
        let circle = place(&def("10*cos(t)", "10*sin(t)", "0", "0", "2*PI"), &table).unwrap();
        assert!(circle.closed);
        assert!(circle.crossing.is_none());
        let eight = place(
            &def("10*sin(t)", "10*sin(t)*cos(t)", "0", "0", "2*PI"),
            &table,
        )
        .unwrap();
        assert!(eight.crossing.is_some());
    }

    #[test]
    fn the_spline_of_a_figure_eight_crosses_itself_where_its_formulas_do() {
        // mitcad#3513: what a Pipe, Sweep or Loft checks on the curve it
        // reads, at the place the curve warns about.
        let table = table();
        let eight = place(&def("10*sin(2*t)", "10*sin(t)", "0", "0", "2*PI"), &table).unwrap();
        let warned = eight.crossing.expect("it crosses itself");
        assert!(warned.iter().all(|c| c.abs() <= 0.05), "{warned:?}");
        let at = spline_crossing(&eight.spline, DEFAULT_TOLERANCE).expect("its spline too");
        assert!(at.iter().all(|c| c.abs() <= 0.05), "{at:?}");
        let circle = place(&def("10*cos(t)", "10*sin(t)", "0", "0", "2*PI"), &table).unwrap();
        assert_eq!(spline_crossing(&circle.spline, DEFAULT_TOLERANCE), None);
        let helix = place(&def("10*cos(t)", "10*sin(t)", "t", "0", "6*PI"), &table).unwrap();
        assert_eq!(spline_crossing(&helix.spline, DEFAULT_TOLERANCE), None);
        // Not a spline: nothing to check.
        let line = Curve3::Line {
            start: [0.0; 3],
            end: [1.0, 0.0, 0.0],
        };
        assert_eq!(spline_crossing(&line, DEFAULT_TOLERANCE), None);
    }

    #[test]
    fn a_spline_that_passes_near_itself_is_found_and_a_tight_bend_is_not() {
        // mitcad#3579: what a Pipe checks against its section's width.
        let table = table();
        // The figure-eight's passes over the origin 1 mm apart.
        let eight = place(
            &def("10*sin(2*t)", "10*sin(t)", "0.5*cos(t)", "0", "2*PI"),
            &table,
        )
        .unwrap();
        assert!(eight.crossing.is_none(), "{eight:?}");
        let near = spline_near_pass(&eight.spline, 2.0, DEFAULT_TOLERANCE).expect("1 mm apart");
        assert!((near.gap - 1.0).abs() <= 0.02, "{near:?}");
        let mut zs: Vec<f64> = near.near.iter().map(|p| p[2]).collect();
        zs.sort_by(f64::total_cmp);
        assert!(
            (zs[0] + 0.5).abs() <= 0.02 && (zs[1] - 0.5).abs() <= 0.02,
            "{near:?}"
        );
        for p in near.near {
            assert!(p[0].abs() <= 0.05 && p[1].abs() <= 0.05, "{near:?}");
        }
        assert_eq!(
            spline_near_pass(&eight.spline, 0.9, DEFAULT_TOLERANCE),
            None
        );
        // A helix's turns 3 mm apart: nearer than 4 mm, not than 2 mm.
        let helix = place(
            &def("10*cos(t)", "10*sin(t)", "3*t/(2*PI)", "0", "6*PI"),
            &table,
        )
        .unwrap();
        let turns = spline_near_pass(&helix.spline, 4.0, DEFAULT_TOLERANCE).expect("3 mm apart");
        assert!((turns.gap - 3.0).abs() <= 0.02, "{turns:?}");
        assert_eq!(
            spline_near_pass(&helix.spline, 2.0, DEFAULT_TOLERANCE),
            None
        );
        // A coil of radius 0.5 mm, its turns 0.6 mm apart: under a 2 mm
        // section a bend tighter than the section (the Pipe's fold), never
        // a near pass, as the curve between never leaves the section's
        // reach.
        let coil = place(
            &def("0.5*cos(t)", "0.5*sin(t)", "0.6*t/(2*PI)", "0", "6*PI"),
            &table,
        )
        .unwrap();
        assert_eq!(spline_near_pass(&coil.spline, 2.0, DEFAULT_TOLERANCE), None);
        // Not a spline: nothing to check.
        let line = Curve3::Line {
            start: [0.0; 3],
            end: [1.0, 0.0, 0.0],
        };
        assert_eq!(spline_near_pass(&line, 2.0, DEFAULT_TOLERANCE), None);
    }

    #[test]
    fn a_part_of_a_spline_counts_only_the_near_passes_inside_it() {
        // mitcad#3590: what a Pipe or a Sweep along a part of its path
        // checks. The figure-eight from its lowest point: it passes over
        // the origin a quarter and three quarters along its length, 1 mm
        // apart, and ends where it starts.
        let table = table();
        let eight = place(
            &def("10*sin(2*t)", "10*sin(t)", "0.5*cos(t)", "-PI/2", "3*PI/2"),
            &table,
        )
        .unwrap();
        assert!(eight.crossing.is_none(), "{eight:?}");
        let near_in = |from: f64, to: f64| {
            spline_near_pass_in(&eight.spline, 2.0, DEFAULT_TOLERANCE, from, to)
        };
        let at_the_origin = |near: &NearPass| {
            assert!((near.gap - 1.0).abs() <= 0.02, "{near:?}");
            for p in near.near {
                assert!(p[0].abs() <= 0.05 && p[1].abs() <= 0.05, "{near:?}");
            }
        };
        // Both passes inside the part.
        at_the_origin(&near_in(0.1, 0.9).expect("both passes"));
        // One pass only: the other lies beyond the part.
        assert_eq!(near_in(0.0, 0.5), None);
        assert_eq!(near_in(0.5, 1.0), None);
        assert_eq!(near_in(0.2, 0.7), None);
        // Across its start: three fifths on to a third past the start
        // takes both, a fifth either side of the start neither.
        at_the_origin(&near_in(-0.4, 0.3).expect("across the start"));
        at_the_origin(&near_in(0.6, 1.3).expect("across the end"));
        assert_eq!(near_in(-0.2, 0.2), None);
        // The whole curve, as the whole path checks it.
        assert_eq!(
            near_in(0.0, 1.0),
            spline_near_pass(&eight.spline, 2.0, DEFAULT_TOLERANCE)
        );
        // An open curve's part beyond its ends is its end: the helix's
        // turns 3 mm apart, its first turn alone has none.
        let helix = place(
            &def("10*cos(t)", "10*sin(t)", "3*t/(2*PI)", "0", "6*PI"),
            &table,
        )
        .unwrap();
        assert!(spline_near_pass_in(&helix.spline, 4.0, DEFAULT_TOLERANCE, 0.0, 0.3).is_none());
        let turns = spline_near_pass_in(&helix.spline, 4.0, DEFAULT_TOLERANCE, 0.2, 1.5)
            .expect("two turns and more");
        assert!((turns.gap - 3.0).abs() <= 0.02, "{turns:?}");
    }

    #[test]
    fn refusals_say_what_is_wrong() {
        let table = table();
        let refused = |d: EquationCurveDef| place(&d, &table).unwrap_err();
        let message = refused(def("t", "0", "0", "5", "1"));
        assert!(message.contains("empty or reversed"), "{message}");
        let message = refused(def("t", "0", "0", "1", "1"));
        assert!(message.contains("empty or reversed"), "{message}");
        let message = refused(def("t", "0", "1 deg", "0", "1"));
        assert!(message.contains("formula z gives no length"), "{message}");
        let message = refused(def("t", "0", "sqrt(t - 1)", "0", "2"));
        assert!(message.contains("formula z"), "{message}");
        let message = refused(def("t", "(", "0", "0", "1"));
        assert!(message.contains("formula y does not read"), "{message}");
        let message = refused(def("t", "0", "", "0", "1"));
        assert!(message.contains("needs the formula z"), "{message}");
        let message = refused(def("t", "0", "0", "0", "1 mm"));
        assert!(message.contains("plain number"), "{message}");
        let message = refused(def("0", "0", "0", "0", "1"));
        assert!(message.contains("the same point"), "{message}");
        let message = refused(def("t", "0", "0", "0", "pitch"));
        assert!(message.contains("pitch"), "{message}");
    }

    #[test]
    fn a_renamed_parameter_is_renamed_in_the_formulas_but_not_t() {
        let mut d = def("r*cos(t)", "r*sin(t)", "p*t", "0", "n*2*PI");
        assert_eq!(
            d.parameter_names().into_iter().collect::<Vec<_>>(),
            ["n", "p", "r"]
        );
        assert!(d.rename_parameter("r", "radius"));
        assert!(d.rename_parameter("n", "turns"));
        assert!(!d.rename_parameter("t", "u"));
        assert_eq!(d.x, "radius*cos(t)");
        assert_eq!(d.y, "radius*sin(t)");
        assert_eq!(d.end, "turns*2*PI");
    }

    #[test]
    fn numbers_read_as_their_text() {
        let d: EquationCurveDef = serde_json::from_value(serde_json::json!({
            "x": "t", "y": 0, "z": 2.5, "start": 0, "end": "10"
        }))
        .unwrap();
        assert_eq!(
            (d.y.as_str(), d.z.as_str(), d.start.as_str()),
            ("0", "2.5", "0")
        );
        assert_eq!(d.tolerance, DEFAULT_TOLERANCE);
        let saved = serde_json::to_value(&d).unwrap();
        assert!(saved.get("tolerance").is_none(), "{saved}");
        assert!(saved.get("variable_unit").is_none(), "{saved}");
    }

    #[test]
    fn segments_apart_and_crossing() {
        let d = segment_distance(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, -1.0, 2.0],
            [0.5, 1.0, 2.0],
        );
        assert!((d - 2.0).abs() < 1e-12, "{d}");
        let d = segment_distance(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
        );
        assert!((d - 2.0).abs() < 1e-12, "{d}");
    }
}
