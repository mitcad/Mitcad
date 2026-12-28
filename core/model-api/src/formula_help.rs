// SPDX-License-Identifier: MIT
//! Read-only assistance for formula fields and the larger formula editor.

use super::tables::TablesOps;
use super::{ApiError, evaluate::ValueKind};
use mitcad_model::Document;
use mitcad_model::expr::assistance::TokenKind;
use mitcad_model::expr::{self, Dims, Expr, Span, Unit, assistance};
use mitcad_model::features::ValueInput;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::unit_for;
use mitcad_model::ratio::{format_percent, ratio_input};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FormulaHelpQuery {
    /// The unit the value is to have, a new parameter's as Add User
    /// Parameter checks it while it is typed (mitcad#2181): "mm", "deg",
    /// "mm^2", "" for a number, "Text"; in place of `kind`'s.
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    expression: String,
    #[serde(default)]
    cursor: usize,
    #[serde(default)]
    selection_end: Option<usize>,
    #[serde(default)]
    kind: ValueKind,
    #[serde(default)]
    parameter: Option<String>,
    /// Only `tokens`, for colouring the text on each key (mitcad#2179).
    #[serde(default)]
    tokens_only: bool,
    /// An equation curve's formula (mitcad#2237): the name of its
    /// variable (`x`, `t`), a plain number, evaluated at
    /// `variable_value` (1 when left out) as the curve evaluates its
    /// formulas: plain numbers given to `sin`, `cos` and `tan` in radians,
    /// the result a length or a plain number in the design's length unit.
    #[serde(default)]
    variable: Option<String>,
    #[serde(default)]
    variable_value: Option<f64>,
    /// What the variable is (mitcad#2264): `none` (a plain number, the
    /// default), `length` or `angle`, `variable_value` then in the
    /// design's length or angle unit.
    #[serde(default)]
    variable_unit: Option<mitcad_model::sketch::equation::VariableUnit>,
    /// The curve's own default units (mitcad#6908), as its record has them:
    /// its formula and `variable_value` are read in them instead of the
    /// design's; the result is still told in the design's length unit.
    #[serde(default)]
    expression_units: Option<mitcad_model::sketch::equation::ExpressionUnits>,
}

/// The formula's pieces with their kinds (mitcad#2179): byte ranges, and a
/// name no parameter of the design has, or a table it has none of, as
/// `unknown`.
fn tokens_json<K: Kernel>(doc: &Document<K>, text: &str, variable: Option<&str>) -> Value {
    let params = doc.parameters();
    Value::Array(
        assistance::tokens(text)
            .into_iter()
            .map(|token| {
                let source = &text[token.span.start..token.span.end];
                // An equation curve's variable (mitcad#2237) is a name
                // the formula binds, as a `LET` binds one.
                let local = token.kind == TokenKind::Name && Some(source) == variable;
                let unknown = match token.kind {
                    _ if local => false,
                    TokenKind::Name => params.find(source).is_none(),
                    TokenKind::Table => doc.table(source).is_none(),
                    _ => false,
                };
                let kind = if local {
                    TokenKind::Local.name()
                } else if unknown {
                    "unknown"
                } else {
                    token.kind.name()
                };
                json!({"kind": kind, "start": token.span.start, "end": token.span.end})
            })
            .collect(),
    )
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait FormulaHelpOps<K: Kernel> {
    fn formula_help_json(&self, query: &FormulaHelpQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> FormulaHelpOps<K> for Document<K> {
    fn formula_help_json(&self, query: &FormulaHelpQuery) -> Result<Value, ApiError> {
        if query.tokens_only {
            return Ok(
                json!({"tokens": tokens_json(self, &query.expression, query.variable.as_deref())}),
            );
        }
        let catalog: Vec<Value> = assistance::function_catalog()
            .map(|help| {
                json!({
                    "name": help.name.to_ascii_uppercase(), "arguments": help.arguments,
                    "description": help.description, "example": help.example,
                })
            })
            .collect();
        let mut result =
            json!({"functions": catalog,"formatted":assistance::indent_let(&query.expression)});
        // The tables and their columns, for completion (mitcad#667).
        result["tables"] = self.table_names_json();
        // The units and the text's pieces (mitcad#2179).
        result["units"] = json!(assistance::unit_names().collect::<Vec<_>>());
        result["tokens"] = tokens_json(self, &query.expression, query.variable.as_deref());
        if let Some((function, argument)) =
            assistance::signature_at(&query.expression, query.cursor)
        {
            let help = assistance::function_help(function);
            result["signature"] = json!({"name":help.name.to_ascii_uppercase(),
                "arguments":help.arguments,"argument":argument,"description":help.description});
        }
        if query.expression.trim().is_empty() {
            return Ok(result);
        }
        let params = self.parameters();
        let context = params.context();
        let dims = match query.kind {
            ValueKind::Length => Dims::LENGTH,
            ValueKind::Angle => Dims::ANGLE,
            ValueKind::Unitless | ValueKind::Ratio | ValueKind::Text => Dims::NONE,
        };
        let unit = if let Some(name) = &query.parameter {
            let id = params
                .find(name)
                .ok_or_else(|| ApiError(format!("unknown parameter {name}")))?;
            params.get(id).expect("found parameter").unit()
        } else if let Some(unit) = &query.unit {
            super::parse_unit(unit)?
        } else if query.kind == ValueKind::Text {
            Unit::TEXT
        } else {
            unit_for(dims, &context).unwrap_or(Unit::NONE)
        };
        // A percentage of a ratio's field is its value (mitcad#6184).
        if query.kind == ValueKind::Ratio {
            match ratio_input(&query.expression) {
                Ok(Some(ValueInput::Number(value))) => {
                    result["result"] = json!({
                        "value": value,
                        "text": format_percent(value, expr::DEFAULT_DECIMALS),
                    });
                    return Ok(result);
                }
                Ok(_) => {}
                Err(words) => {
                    let whole = Span::new(0, query.expression.len());
                    result["error"] = formula_error(words.clone(), words, whole);
                    return Ok(result);
                }
            }
        }
        let expression = match Expr::parse(&query.expression) {
            Ok(value) => value,
            Err(error) => {
                result["error"] = formula_error(error.message(), error.to_string(), error.span);
                return Ok(result);
            }
        };
        // An equation curve's formula (mitcad#2237).
        if let Some(variable) = &query.variable {
            equation_formula_help(
                &mut result,
                &expression,
                params.table(),
                variable,
                mitcad_model::sketch::equation::variable_value(
                    query.variable_value.unwrap_or(1.0),
                    query.variable_unit.unwrap_or_default(),
                    &mitcad_model::sketch::equation::curve_context(query.expression_units, context),
                ),
                query,
            );
            return Ok(result);
        }
        // A text (mitcad#664): its text as the result; no number to inspect.
        if unit.is_text() {
            match expression.eval_text(params.table(), &context) {
                Ok(text) => result["result"] = json!({"text": text}),
                Err(error) => {
                    let span = error.span().unwrap_or(Span::new(0, query.expression.len()));
                    result["error"] = formula_error(
                        eval_words(&error, params.table(), query),
                        error.to_string(),
                        span,
                    );
                }
            }
            return Ok(result);
        }
        match expression.eval_as(params.table(), &context, unit) {
            Ok(value) => {
                result["result"] = json!({"value":value.value,"text":if query.kind == ValueKind::Ratio {
                    format_percent(value.value, expr::DEFAULT_DECIMALS)
                } else {
                    expr::format_value(value.value, unit, expr::DEFAULT_DECIMALS)
                }});
            }
            Err(error) => {
                let span = error.span().unwrap_or(Span::new(0, query.expression.len()));
                result["error"] = formula_error(
                    eval_words(&error, params.table(), query),
                    error.to_string(),
                    span,
                );
            }
        }
        let selected = Span::new(
            query.cursor,
            query
                .selection_end
                .unwrap_or(query.cursor)
                .max(query.cursor),
        );
        let (span, value) = assistance::inspect(
            &expression,
            selected,
            params.table(),
            &context.for_unit(unit),
        );
        result["selection"] = selection_json(&expression, span, value, &context);
        Ok(result)
    }
}

/// `result` and `selection` of an equation curve's formula (mitcad#2237):
/// its variable `value` (a plain number, a length or an angle,
/// mitcad#2264), evaluated as the curve evaluates it
/// ([`mitcad_model::sketch::equation`]); the result a length in the
/// design's length unit.
fn equation_formula_help(
    result: &mut Value,
    expression: &Expr,
    table: &expr::ParameterTable,
    variable: &str,
    value: expr::Quantity,
    query: &FormulaHelpQuery,
) {
    use mitcad_model::sketch::equation::{
        WithVariable, curve_context, formula_context, formula_length,
    };
    let design = table.context();
    let context = formula_context(curve_context(query.expression_units, design));
    let lookup = WithVariable {
        table,
        name: variable,
        value,
    };
    let whole = Span::new(0, query.expression.len());
    match expression.eval(&lookup, &context) {
        Ok(q) => match formula_length(q, &context) {
            Some(mm) => {
                let unit = Unit::of_length(design.default_length_unit);
                result["result"] = json!({"value": mm, "text": expr::format_value(mm, unit, expr::DEFAULT_DECIMALS)});
            }
            None => {
                let message = format!(
                    "the formula gives a value with units {}: it is to give a length or a plain number",
                    q.dims
                );
                result["error"] = formula_error(message.clone(), message, whole);
            }
        },
        Err(error) => {
            let span = error.span().unwrap_or(whole);
            result["error"] =
                formula_error(table.eval_message(&error, ""), error.to_string(), span);
        }
    }
    let selected = Span::new(
        query.cursor,
        query
            .selection_end
            .unwrap_or(query.cursor)
            .max(query.cursor),
    );
    let (span, value) = assistance::inspect(expression, selected, &lookup, &context);
    result["selection"] = selection_json(expression, span, value, &design);
}

/// `selection`: the piece of a number's formula at the cursor and what it
/// gives, a quantity in the design's units or a text (mitcad#7370: a side
/// of `Color == 'Black'`). A text that is the whole formula is the error it
/// is where a number is wanted.
fn selection_json(
    expression: &Expr,
    span: Span,
    value: Result<expr::Value, expr::EvalError>,
    units: &expr::EvalContext,
) -> Value {
    let value = match value {
        Ok(expr::Value::Text(_)) if span == expression.root().span => {
            Err(expr::EvalError::NotNumber { span })
        }
        value => value,
    };
    match value {
        Ok(expr::Value::Text(text)) => {
            json!({"start": span.start, "end": span.end, "text": text})
        }
        Ok(expr::Value::Number(value)) => {
            let shown = unit_for(value.dims, units)
                .map(|u| expr::format_value(value.value, u, expr::DEFAULT_DECIMALS))
                .unwrap_or_else(|| {
                    format!(
                        "{} {}",
                        expr::format_number(value.value, expr::DEFAULT_DECIMALS),
                        value.dims
                    )
                });
            json!({"start": span.start, "end": span.end, "text": shown, "value": value.value})
        }
        Err(error) => {
            let at = error.span().unwrap_or(span);
            json!({"start": at.start, "end": at.end, "error": error.message(),
                   "detail": error.to_string()})
        }
    }
}

/// The formula's error (mitcad#2181): `message` in words a person reads,
/// without the parser's byte offset, which the field marks from `start`
/// and `end`; `detail` the agents' and the log's text with the offset.
fn formula_error(message: String, detail: String, span: Span) -> Value {
    json!({"message": message, "detail": detail, "start": span.start, "end": span.end})
}

/// An evaluation error in words (mitcad#2181): an unknown name with its
/// near miss among the design's parameters, other than the parameter whose
/// formula it is.
fn eval_words(
    error: &expr::EvalError,
    parameters: &expr::ParameterTable,
    query: &FormulaHelpQuery,
) -> String {
    parameters.eval_message(error, query.parameter.as_deref().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DocumentApi;
    use mitcad_model::testing::MockKernel;
    fn help(doc: &Document<MockKernel>, input: Value) -> Value {
        serde_json::from_str(&doc.query(&input.to_string()).unwrap()).unwrap()
    }
    #[test]
    fn incomplete_signature_and_localized_error_keep_the_catalog_available() {
        let doc = Document::new(MockKernel::default());
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":"FLOOR(","cursor":6}),
        );
        assert_eq!(value["signature"]["name"], "FLOOR");
        assert_eq!(value["signature"]["argument"], 0);
        assert_eq!(
            value["functions"].as_array().unwrap().len(),
            mitcad_model::expr::assistance::function_catalog().count()
        );
        assert!(value["error"]["start"].is_number());
    }
    #[test]
    fn selected_subexpressions_preserve_units_and_never_mutate_parameters() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"add_parameter","name":"length","expression":"40 mm"}"#)
            .unwrap();
        doc.command(r#"{"cmd":"add_parameter","name":"pitch","expression":"5 mm"}"#)
            .unwrap();
        let before = doc.query(r#"{"query":"parameters"}"#).unwrap();
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":"length / pitch","cursor":0,"selection_end":14,"kind":"unitless"}),
        );
        assert_eq!(value["selection"]["text"], "8");
        assert_eq!(value["result"]["value"], 8.0);
        let error = help(
            &doc,
            json!({"query":"formula_help","expression":"length / 0","cursor":10}),
        );
        assert!(error["error"]["message"].as_str().unwrap().contains("zero"));
        assert_eq!(before, doc.query(r#"{"query":"parameters"}"#).unwrap());
    }
    #[test]
    fn tokens_mark_unknown_names_and_come_alone_on_request() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"add_parameter","name":"width","expression":"40 mm"}"#)
            .unwrap();
        let text = "width + spacing * 2 mm";
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0,"tokens_only":true}),
        );
        // Only the tokens: no catalog, no evaluation.
        assert_eq!(value.as_object().unwrap().len(), 1);
        let kinds: Vec<(String, String)> = value["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let start = t["start"].as_u64().unwrap() as usize;
                let end = t["end"].as_u64().unwrap() as usize;
                (
                    text[start..end].to_owned(),
                    t["kind"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        let expected = [
            ("width", "name"),
            ("+", "operator"),
            ("spacing", "unknown"),
            ("*", "operator"),
            ("2", "number"),
            ("mm", "unit"),
        ];
        assert_eq!(
            kinds,
            expected
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect::<Vec<_>>()
        );
        // The whole answer has them too, and the units for completion.
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0}),
        );
        assert_eq!(value["tokens"].as_array().unwrap().len(), expected.len());
        assert!(value["units"].as_array().unwrap().iter().any(|u| u == "mm"));
    }
    #[test]
    fn text_formulas_give_their_text() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"add_parameter","name":"Width","expression":"15 mm"}"#)
            .unwrap();
        doc.command(r#"{"cmd":"add_parameter","name":"Label","expression":"'6qt'"}"#)
            .unwrap();
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":"'Box ' & Width","cursor":0,"kind":"text"}),
        );
        assert_eq!(value["result"]["text"], "Box 15 mm");
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":"Label & \"!\"","cursor":0,"parameter":"Label"}),
        );
        assert_eq!(value["result"]["text"], "6qt!");
        let error = help(
            &doc,
            json!({"query":"formula_help","expression":"Width","cursor":0,"kind":"text"}),
        );
        assert!(error["error"]["message"].is_string());
    }
    /// A side of a condition is told as its text (mitcad#7370); a text
    /// that is the whole formula stays the error it is.
    #[test]
    fn a_text_in_a_comparison_is_told_as_text() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"add_parameter","name":"Color","expression":"'White'"}"#)
            .unwrap();
        let at = |expression: &str, piece: &str| {
            help(
                &doc,
                json!({"query":"formula_help","expression":expression,"kind":"unitless",
                       "cursor":expression.find(piece).unwrap() + 1}),
            )
        };
        for (piece, text) in [("'Black'", "Black"), ("Color", "White")] {
            let value = at("Color == 'Black'", piece);
            assert_eq!(value["result"]["value"], 0.0);
            assert!(value.get("error").is_none(), "{}", value["error"]);
            assert_eq!(value["selection"]["text"], text);
            assert!(value["selection"].get("error").is_none());
        }
        let alone = at("'Black'", "'Black'");
        assert!(alone["error"]["message"].is_string());
        assert!(alone["selection"]["error"].is_string());
    }
    /// An equation curve's formula (mitcad#2237): its variable is a
    /// local name, a plain number, and trigonometry takes radians.
    #[test]
    fn an_equation_curve_s_variable_is_known() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"add_parameter","name":"r","expression":"5 mm"}"#)
            .unwrap();
        let text = "r*(cos(t)+t*sin(t))";
        let value = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0,"variable":"t","variable_value":2}),
        );
        assert!(value.get("error").is_none(), "{value}");
        let want = 5.0 * (2f64.cos() + 2.0 * 2f64.sin());
        assert!((value["result"]["value"].as_f64().unwrap() - want).abs() < 1e-9);
        let kinds: Vec<&str> = value["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["start"].as_u64() == Some(7))
            .map(|t| t["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["local"]);
        // Without the variable, t is unknown.
        let unknown = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0}),
        );
        assert!(unknown["error"]["message"].is_string());
        // A plain number result is in the design's length unit.
        let plain = help(
            &doc,
            json!({"query":"formula_help","expression":"x^2/20","cursor":0,"variable":"x","variable_value":10}),
        );
        assert_eq!(plain["result"]["value"], 5.0);
    }

    /// A variable with a unit (mitcad#2264): `variable_value` in the
    /// design's length unit, the variable a length inside the formula.
    #[test]
    fn an_equation_curve_s_variable_may_be_a_length() {
        let doc = Document::new(MockKernel::default());
        let text = "t^2 / (10 mm)";
        let length = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0,"variable":"t","variable_value":4,"variable_unit":"length"}),
        );
        assert!(length.get("error").is_none(), "{length}");
        assert!((length["result"]["value"].as_f64().unwrap() - 1.6).abs() < 1e-12);
        // A plain t gives no length.
        let plain = help(
            &doc,
            json!({"query":"formula_help","expression":text,"cursor":0,"variable":"t","variable_value":4}),
        );
        assert!(plain["error"]["message"].is_string(), "{plain}");
    }

    /// The formula of a curve copied from a design in millimetres
    /// (mitcad#6908) is read in millimetres in a design in inches, its
    /// value told in inches.
    #[test]
    fn a_copied_equation_curve_s_formula_is_read_in_its_own_units() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd":"set_units","length":"in"}"#).unwrap();
        let ask = |expression: &str, more: Value| {
            let mut query = json!({"query":"formula_help","expression":expression,"cursor":0,
                                   "variable":"x","variable_value":10});
            for (key, value) in more.as_object().unwrap() {
                query[key] = value.clone();
            }
            let value = help(&doc, query);
            assert!(value.get("error").is_none(), "{value}");
            (
                value["result"]["value"].as_f64().unwrap(),
                value["result"]["text"].as_str().unwrap().to_owned(),
            )
        };
        let units = json!({"length":"mm","angle":"deg"});
        let (value, text) = ask("x^2/20", json!({"expression_units": units}));
        assert!((value - 5.0).abs() < 1e-12, "{value}");
        assert!(text.ends_with(" in"), "{text}");
        let (value, _) = ask("x^2/20", json!({}));
        assert!((value - 127.0).abs() < 1e-9, "{value}");
        // A length variable's value too.
        let (value, _) = ask(
            "x / 2",
            json!({"expression_units": units, "variable_unit": "length"}),
        );
        assert!((value - 5.0).abs() < 1e-12, "{value}");
    }
}
