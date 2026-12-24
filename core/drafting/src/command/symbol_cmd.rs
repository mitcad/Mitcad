// SPDX-License-Identifier: MIT
//! Add Symbol on the command line (mitcad#6225): a symbol of a library by
//! its name (`mitcad:Lamp`, or a name alone), then one insertion point
//! after another, each placing it; Turn 90° and Rotate, or an angle typed
//! at the point prompt, turn the next ones. The attributes' values are
//! asked after each point, as Insert asks them. Enter ends.
//!
//! The libraries and the sheets' views are the caller's
//! ([`SymbolSource`]); without them no symbol is found. The work is
//! [`Drafting::place_symbol`]'s.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::space::{Drafting, SpaceId};
use crate::symbols::{PlaceSpec, Symbol, SymbolLibrary, SymbolSource};

/// The command `symbol`.
#[derive(Default)]
pub struct SymbolCommand {
    source: Option<Arc<SymbolSource>>,
    symbol: Option<(SymbolLibrary, Arc<Symbol>)>,
    rotation: f64,
    /// Rotate was chosen: its angle is asked next.
    turning: bool,
    /// The insertion point whose attribute values are asked.
    at: Option<P2>,
    values: Vec<String>,
    /// Whether the last one was drawn at the scale of a view beside it.
    beside_view: bool,
}

pub fn make_symbol() -> Box<dyn Command> {
    Box::<SymbolCommand>::default()
}

impl SymbolCommand {
    /// Places the symbol at `at` with the values given so far, the rest
    /// their defaults.
    fn place(&self, cx: &mut Context<'_>, at: P2, values: &[String]) -> Result<bool, String> {
        let (Some((library, symbol)), Some(source)) = (&self.symbol, &self.source) else {
            return Err(NO_SYMBOL.to_string());
        };
        let values: BTreeMap<String, String> = symbol
            .attributes()
            .into_iter()
            .zip(values)
            .map(|((tag, _, _), value)| (tag, value.clone()))
            .collect();
        let placed = cx.drafting.place_symbol(
            cx.space,
            *library,
            symbol,
            &PlaceSpec {
                at,
                rotation: self.rotation,
                values,
            },
            &source.places,
        )?;
        Ok((placed.view_scale - 1.0).abs() > 1e-9)
    }

    fn turn_to(&mut self, angle: f64) {
        self.rotation = angle.rem_euclid(TAU);
    }

    /// Places it once every value is given, and asks the next point.
    fn place_when_ready(&mut self, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(at) = self.at else {
            return Ok(Step::Next);
        };
        let asked = self
            .symbol
            .as_ref()
            .map_or(0, |(_, s)| s.attributes().len());
        if self.values.len() < asked {
            return Ok(Step::Next);
        }
        self.beside_view = self.place(cx, at, &self.values)?;
        self.at = None;
        self.values.clear();
        Ok(Step::Next)
    }
}

const NO_SYMBOL: &str = "The libraries have no symbol of that name.";

impl Command for SymbolCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let Some((_, symbol)) = &self.symbol else {
            return Request::new(Ask::Text, "Symbol");
        };
        if self.turning {
            return Request::new(Ask::Angle, "Rotation").default(Value::Angle(self.rotation));
        }
        if self.at.is_none() {
            return Request::new(Ask::Point, "Insertion point")
                .option("turn", "Turn 90°")
                .option("rotate", "Rotate");
        }
        match symbol.attributes().into_iter().nth(self.values.len()) {
            Some((tag, prompt, default)) => {
                let request = Request::new(
                    Ask::Text,
                    if prompt.trim().is_empty() {
                        &tag
                    } else {
                        &prompt
                    },
                );
                if default.is_empty() {
                    request
                } else {
                    request.default(Value::Text(default))
                }
            }
            None => Request::new(Ask::Point, "Insertion point"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.beside_view = false;
        if self.symbol.is_none() {
            let Value::Text(text) = value else {
                return Err("Type the symbol's name.".to_string());
            };
            let source = self.source.as_ref().ok_or_else(|| NO_SYMBOL.to_string())?;
            self.symbol = Some(source.read(&text)?);
            return Ok(Step::Next);
        }
        if self.turning {
            let Value::Angle(angle) = value else {
                return Err("Give the rotation.".to_string());
            };
            self.turn_to(angle);
            self.turning = false;
            return Ok(Step::Next);
        }
        if self.at.is_none() {
            return match value {
                Value::Point(p) => {
                    self.at = Some(p);
                    self.place_when_ready(cx)
                }
                Value::Angle(angle) => {
                    self.turn_to(angle);
                    Ok(Step::Next)
                }
                Value::Option(id) if id == "turn" => {
                    self.turn_to(self.rotation + FRAC_PI_2);
                    Ok(Step::Next)
                }
                Value::Option(id) if id == "rotate" => {
                    self.turning = true;
                    Ok(Step::Next)
                }
                Value::Enter => Ok(Step::Done),
                _ => Err("Give the insertion point.".to_string()),
            };
        }
        self.values.push(match value {
            Value::Text(t) => t,
            Value::Enter => String::new(),
            _ => return Err("Type the attribute's value.".to_string()),
        });
        self.place_when_ready(cx)
    }

    fn given_symbols(&mut self, symbols: Option<Arc<SymbolSource>>) {
        self.source = symbols;
    }

    /// A number alone at the insertion point is an angle: the symbol under
    /// the pointer turns to it.
    fn typed_as(&self, text: &str) -> Option<Request> {
        if self.symbol.is_none() || self.turning || self.at.is_some() {
            return None;
        }
        let number = text.trim().trim_end_matches('°').trim();
        number
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
            .then(|| Request::new(Ask::Angle, "Rotation"))
    }

    /// The symbol where the pointer is, its attributes with their
    /// defaults, on the drawing as it is: the ones placed before need not
    /// be placed again.
    fn preview(&self, value: &Value, cx: &mut Context<'_>) -> Option<Result<(), String>> {
        let Value::Point(at) = value else { return None };
        if self.symbol.is_none() || self.turning || self.at.is_some() {
            return None;
        }
        Some(self.place(cx, *at, &[]).map(|_| ()))
    }

    fn note(&self) -> Option<String> {
        self.beside_view
            .then(|| "Drawn at the scale of the view beside it.".to_string())
    }
}

#[cfg(test)]
#[path = "symbol_cmd_tests.rs"]
mod tests;
