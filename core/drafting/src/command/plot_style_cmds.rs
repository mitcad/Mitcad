// SPDX-License-Identifier: MIT
//! Convert Plot Styles (mitcad#5225): a drawing's plot style mode
//! converted at the command line (`convertpstyles`, the established
//! command's word), with the established command's steps:
//!
//! - A drawing of color-dependent plot styles asks for the
//!   color-dependent plot style table whose colors become the named
//!   styles (the drawing's own, then MitCad's, by file name); the drawing
//!   gets the named table made of it, each layer the style of its color,
//!   each entity of a color of its own the style of its color, and each
//!   sheet plotting with a color-dependent table the named one
//!   ([`crate::plot::names::convert_to_named`]).
//! - A drawing of named plot styles asks whether to convert it back, No
//!   by default (Enter changes nothing): every layer's and entity's named
//!   style is dropped, the current plot style is by layer again, and the
//!   sheets plotting with a named table plot without a table
//!   ([`crate::plot::names::convert_to_color`]).
//!
//! The conversion is one undo step, as every command that changes the
//! drawing is; what it did is said on the command line ([`Command::note`]).

use super::{Ask, Command, Context, Request, Step, Value};
use crate::plot::names::{convert_to_color, convert_to_named};
use crate::plot::{BUILTIN_TABLES, TableKind, color_dependent, find_table};
use crate::space::{Drafting, SpaceId};

pub(super) fn make_convert_plot_styles() -> Box<dyn Command> {
    Box::new(ConvertPlotStyles::default())
}

/// The color-dependent plot style tables a drawing can convert through:
/// its own, then MitCad's that it has none of the name of.
fn color_tables(d: &Drafting) -> Vec<String> {
    let own = &d.tables.plot_style_tables;
    let mut out: Vec<String> = own
        .iter()
        .filter(|t| t.kind == TableKind::Color)
        .map(|t| t.name.clone())
        .collect();
    for name in BUILTIN_TABLES {
        if !own.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out
}

/// A count in words: `1 layer`, `3 layers`.
fn counted(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The command `convertpstyles`.
#[derive(Default)]
struct ConvertPlotStyles {
    note: Option<String>,
}

impl Command for ConvertPlotStyles {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if color_dependent(&drafting.header) {
            let mut request = Request::new(
                Ask::Choice,
                "Color-dependent plot style table whose colors become the named plot styles",
            );
            for name in color_tables(drafting) {
                request = request.option(&name, &name);
            }
            request
        } else {
            Request::new(
                Ask::Choice,
                "Convert the drawing to color-dependent plot styles? Its named plot styles are dropped",
            )
            .option("yes", "Yes")
            .option("no", "No")
            .default(Value::Option("no".to_string()))
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if color_dependent(&cx.drafting.header) {
            let Value::Option(name) = value else {
                return Err(
                    "Choose the color-dependent plot style table to convert through.".to_string(),
                );
            };
            let Some(table) = find_table(cx.drafting, &name) else {
                return Err("The drawing has no such plot style table: load it first.".to_string());
            };
            let done = convert_to_named(cx.drafting, &table)?;
            self.note = Some(format!(
                "Converted to named plot styles: {} and {} given a plot style; {} now plotted with {}.",
                counted(done.layers, "layer", "layers"),
                counted(done.entities, "entity", "entities"),
                counted(done.sheets, "sheet", "sheets"),
                done.table.unwrap_or_default()
            ));
            return Ok(Step::Done);
        }
        match value {
            Value::Option(id) if id == "yes" => {
                let done = convert_to_color(cx.drafting, "")?;
                self.note = Some(format!(
                    "Converted to color-dependent plot styles: the plot styles of {} and {} dropped; {} plotted without a plot style table.",
                    counted(done.layers, "layer", "layers"),
                    counted(done.entities, "entity", "entities"),
                    counted(done.sheets, "sheet", "sheets")
                ));
                Ok(Step::Done)
            }
            Value::Option(id) if id == "no" => {
                self.note = Some("Nothing converted.".to_string());
                Ok(Step::Done)
            }
            _ => Err("Choose Yes or No.".to_string()),
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}
