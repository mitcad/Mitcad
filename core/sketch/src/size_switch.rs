// SPDX-License-Identifier: MIT
//! A placed radius made a diameter, or a diameter a radius (mitcad#3213,
//! GitHub mitcad/Mitcad#792; `sketch.set_diameter`), in place: the curve,
//! the dimension's id, its text position and whether it drives stay, and
//! the sketch keeps its size.
//!
//! A driving dimension's value is scaled: a plain number by 2 or 0.5, an
//! expression wrapped as `2 * (…)` or `0.5 * (…)` (a bare parameter name as
//! `2 * name`), and switching back takes off only that factor (the
//! dimension's `switched` flag says the switch put it there), so an
//! expression of the user's own that starts with a factor keeps it. A
//! driven dimension measures the other size from then on.
//!
//! What else uses the dimension's parameter keeps the value it had: when
//! the parameter is used anywhere else (another parameter's expression,
//! another dimension or feature, a binding, the form, CAM, the
//! configurations), the dimension takes a new parameter of its own with the
//! new value, and the old one becomes `0.5 * dN` (or `2 * dN`) of it, so it
//! still follows the dimension at its own scale. Switching back finds that
//! parameter and makes it the dimension's again. A parameter that is not
//! the sketch's (a user parameter the dimension uses by name) is never
//! changed: the dimension takes an expression of it.

use super::edit::{DRIVEN_SUFFIX, SketchEdit};
use super::solve::measure_in;
use super::{ConstraintUid, DimensionKind};
use crate::expr::{ParamKind, Unit, is_valid_name};
use crate::parameters::ParamId;
use crate::values::ValueInput;
use mitcad_model_base::internal::values::resolve_value;

/// How a factor is written in an expression: `2`, `0.5`.
fn factor_text(factor: f64) -> &'static str {
    if factor > 1.0 { "2" } else { "0.5" }
}

/// `factor * (text)`, or `factor * name` for a bare parameter name.
pub(crate) fn with_factor(text: &str, factor: f64) -> String {
    let text = text.trim();
    let factor = factor_text(factor);
    if is_valid_name(text) {
        format!("{factor} * {text}")
    } else {
        format!("{factor} * ({text})")
    }
}

/// What is under `factor * (…)` or `factor * name` at the front of `text`
/// when that is all of it; None for any other text (`2 * (a) * (b)`, `20 *
/// (a)`).
pub(crate) fn without_factor(text: &str, factor: f64) -> Option<String> {
    let rest = text
        .trim()
        .strip_prefix(factor_text(factor))?
        .trim_start()
        .strip_prefix('*')?
        .trim();
    if let Some(inner) = rest.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        // The parentheses must enclose all of it.
        let mut depth = 0i32;
        let enclosed = inner.chars().all(|c| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth >= 0
        });
        return (enclosed && depth == 0 && !inner.trim().is_empty())
            .then(|| inner.trim().to_owned());
    }
    is_valid_name(rest).then(|| rest.to_owned())
}

impl SketchEdit<'_> {
    /// Makes a radius dimension a diameter (`diameter` true) or a diameter
    /// a radius, in place (see the module's text). `used_elsewhere` says
    /// whether anything but this dimension's slot uses its parameter,
    /// besides the expressions of other parameters, which the edit reads
    /// itself: the document knows (`parameter_used_besides_slot`).
    pub fn set_diameter(
        &mut self,
        id: ConstraintUid,
        diameter: bool,
        used_elsewhere: bool,
    ) -> Result<(), String> {
        let i = self
            .def
            .dimensions
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| format!("dimension {id} does not exist"))?;
        let (curve, is_diameter) = match &self.def.dimensions[i].kind {
            DimensionKind::Radius { curve } => (*curve, false),
            DimensionKind::Diameter { curve } => (*curve, true),
            _ => {
                return Err(crate::said(
                    "the dimension is not a radius or a diameter",
                    format!("dimension {id} is not a radius or a diameter"),
                ));
            }
        };
        if is_diameter == diameter {
            return Ok(());
        }
        let kind = if diameter {
            DimensionKind::Diameter { curve }
        } else {
            DimensionKind::Radius { curve }
        };
        let factor = if diameter { 2.0 } else { 0.5 };
        let (value, reference) = {
            let d = &self.def.dimensions[i];
            (d.value, d.reference)
        };
        match value {
            Some(param) => self.switch_driving(i, kind, factor, param, used_elsewhere),
            None => self.switch_driven(i, kind, factor, reference, used_elsewhere),
        }
    }

    /// The sketch's parameter that an earlier switch left as `factor * x`
    /// for what used `x` (see the module's text): the one to take back.
    fn switch_alias(&self, x: ParamId, factor: f64) -> Option<ParamId> {
        let wanted = format!("{} * {}", factor_text(factor), self.params.name(x));
        let owner = self.owner();
        let in_slot = |p: ParamId| {
            self.def
                .dimensions
                .iter()
                .any(|d| d.value == Some(p) || d.reference == Some(p))
        };
        self.params.table().dependents(x).into_iter().find(|p| {
            self.params.owner(*p) == Some(owner)
                && !in_slot(*p)
                && self
                    .params
                    .get(*p)
                    .is_some_and(|q| q.expression().trim() == wanted)
        })
    }

    /// Whether anything but `alias` uses `x`: `used_elsewhere` or another
    /// parameter's expression.
    fn used_besides(&self, x: ParamId, alias: Option<ParamId>, used_elsewhere: bool) -> bool {
        used_elsewhere
            || self
                .params
                .table()
                .dependents(x)
                .into_iter()
                .any(|p| Some(p) != alias)
    }

    fn switch_driving(
        &mut self,
        i: usize,
        kind: DimensionKind,
        factor: f64,
        x: ParamId,
        used_elsewhere: bool,
    ) -> Result<(), String> {
        let owner = self.owner();
        let id = self.def.dimensions[i].id;
        let switched = self.def.dimensions[i].switched;
        let p = self
            .params
            .get(x)
            .ok_or_else(|| format!("parameter {} does not exist", self.params.name(x)))?;
        let own = self.params.owner(x) == Some(owner);
        // The new value: a plain number scaled, else the expression with
        // the factor in front, or without the one the last switch put
        // there.
        let (value, wrapped) = if own && p.expr().is_plain_number() {
            (ValueInput::Number(p.value() * factor), false)
        } else {
            let text = if own {
                p.expression().trim().to_owned()
            } else {
                p.name().to_owned()
            };
            match without_factor(&text, 1.0 / factor).filter(|_| switched && own) {
                Some(inner) => (ValueInput::Name(inner), false),
                None => (ValueInput::Name(with_factor(&text, factor)), true),
            }
        };
        let alias = self.switch_alias(x, factor);
        let x_used = self.used_besides(x, alias, used_elsewhere);
        // The parameter that takes the value: the one an earlier switch
        // left, the dimension's own when nothing else uses it, else a new
        // one (or, for a bare name, that parameter).
        let keep = match alias {
            Some(a) => Some(a),
            None if own && !x_used => Some(x),
            None => None,
        };
        let slot = format!("dimensions[{id}].{}", kind.type_name());
        let comment = format!("{} {}", self.owner_name(), kind.type_name());
        let old_comment = format!(
            "{} {}",
            self.owner_name(),
            self.def.dimensions[i].kind.type_name()
        );
        let (param, created) =
            resolve_value(self.params, &slot, &value, owner, &comment, keep.as_ref())
                .map_err(|e| e.to_string())?;
        self.report.parameters.extend(created);
        if param == x
            && self
                .params
                .get(x)
                .is_some_and(|p| p.comment() == old_comment)
        {
            self.params
                .set_comment(x, &comment)
                .map_err(|e| e.to_string())?;
        }
        if param != x && own && x_used {
            // What uses the old parameter keeps its value, and follows the
            // dimension at its own scale.
            let follows = format!(
                "{} * {}",
                factor_text(1.0 / factor),
                self.params.name(param)
            );
            self.params
                .set_expression(x, &follows)
                .map_err(|e| e.to_string())?;
        }
        let d = &mut self.def.dimensions[i];
        d.kind = kind;
        d.value = Some(param);
        d.reference = None;
        d.switched = wrapped;
        d.tolerance = d.tolerance.as_ref().map(|t| t.scaled(factor));
        Ok(())
    }

    fn switch_driven(
        &mut self,
        i: usize,
        kind: DimensionKind,
        factor: f64,
        reference: Option<ParamId>,
        used_elsewhere: bool,
    ) -> Result<(), String> {
        let owner = self.owner();
        let comment = format!("{} {}{DRIVEN_SUFFIX}", self.owner_name(), kind.type_name());
        let old_comment = format!(
            "{} {}{DRIVEN_SUFFIX}",
            self.owner_name(),
            self.def.dimensions[i].kind.type_name()
        );
        let Some(r) = reference.filter(|r| self.params.owner(*r) == Some(owner)) else {
            // No reference yet: the document gives it one when it solves.
            let d = &mut self.def.dimensions[i];
            d.kind = kind;
            d.switched = false;
            d.tolerance = d.tolerance.as_ref().map(|t| t.scaled(factor));
            return Ok(());
        };
        // What it measures now; the reference's value scaled if the sketch
        // cannot say.
        let solved = self.solved()?;
        let measured = measure_in(&kind, &solved, &self.def.constraints)
            .or_else(|| self.params.value(r).map(|v| v * factor))
            .ok_or("the dimension cannot be measured")?;
        let alias = self.switch_alias(r, factor);
        let r_used = self.used_besides(r, alias, used_elsewhere);
        let target = match alias {
            Some(a) => {
                // The parameter an earlier switch left measures again.
                self.params.set_kind(a, ParamKind::Reference);
                self.params
                    .set_comment(a, &comment)
                    .map_err(|e| e.to_string())?;
                a
            }
            None if !r_used => {
                if self
                    .params
                    .get(r)
                    .is_some_and(|p| p.comment() == old_comment)
                {
                    self.params
                        .set_comment(r, &comment)
                        .map_err(|e| e.to_string())?;
                }
                r
            }
            None => {
                let unit = Unit::of_length(self.params.context().default_length_unit);
                let made = self
                    .params
                    .add_reference(measured, unit, &comment, owner)
                    .map_err(|e| e.to_string())?;
                self.report.parameters.push(self.params.name(made));
                made
            }
        };
        self.params
            .set_measured(target, measured)
            .map_err(|e| e.to_string())?;
        if target != r && r_used {
            // What uses the old reference keeps its value, and follows the
            // measure at its own scale.
            let follows = format!(
                "{} * {}",
                factor_text(1.0 / factor),
                self.params.name(target)
            );
            self.params.set_kind(r, ParamKind::Model);
            self.params
                .set_expression(r, &follows)
                .map_err(|e| e.to_string())?;
        }
        let d = &mut self.def.dimensions[i];
        d.kind = kind;
        d.reference = Some(target);
        d.switched = false;
        d.tolerance = d.tolerance.as_ref().map(|t| t.scaled(factor));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_wrap_and_come_off_only_whole() {
        assert_eq!(with_factor("base + 2 mm", 2.0), "2 * (base + 2 mm)");
        assert_eq!(with_factor("r", 0.5), "0.5 * r");
        assert_eq!(
            without_factor("2 * (base + 2 mm)", 2.0).as_deref(),
            Some("base + 2 mm")
        );
        assert_eq!(without_factor("0.5 * r", 0.5).as_deref(), Some("r"));
        assert_eq!(
            without_factor(" 2*(2 * (a))", 2.0).as_deref(),
            Some("2 * (a)")
        );
        assert_eq!(without_factor("2 * (a) * (b)", 2.0), None);
        assert_eq!(without_factor("20 * (a)", 2.0), None);
        assert_eq!(without_factor("0.55 * (a)", 0.5), None);
        assert_eq!(without_factor("2 * a + 1", 2.0), None);
        assert_eq!(without_factor("0.5 * (a)", 2.0), None);
    }
}
