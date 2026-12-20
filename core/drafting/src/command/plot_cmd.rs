// SPDX-License-Identifier: MIT
//! Plot (mitcad#4756): the sheets to plot on the system's printer, typed
//! at the command line (`plot`, or its classic alias `print`). The
//! command changes no drawing and the model prints nothing: the
//! response's `plot` asks the app for the printer, which plots each sheet
//! with its plot settings (mitcad#4749: page setup, plot style table,
//! line weights, paper, quarter turns, fit) through the system's print
//! dialog. Typed on a sheet it plots that sheet (the default) or every
//! sheet; typed in the model space every sheet, as the model space is
//! plotted through the sheets' viewports.

use serde::{Deserialize, Serialize};

use super::{Ask, Command, Context, Request, Step, Value};
use crate::space::{Drafting, SpaceId};

/// Which sheets a plot asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlotScope {
    /// The sheet whose paper space the command ran in.
    Current,
    /// Every sheet of the drawing.
    All,
}

/// What a plot that finished asks the app to print.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlotRequest {
    pub scope: PlotScope,
}

/// The command `plot`.
#[derive(Default)]
pub struct PlotCommand {
    scope: Option<PlotScope>,
}

/// A new run of Plot.
pub fn make_plot() -> Box<dyn Command> {
    Box::<PlotCommand>::default()
}

impl Command for PlotCommand {
    fn request(&self, _drafting: &Drafting, space: &SpaceId) -> Request {
        match space {
            SpaceId::Paper(_) => Request::new(Ask::Choice, "Sheets to plot")
                .option("current", "Current")
                .option("all", "All")
                .default(Value::Option("current".to_string())),
            SpaceId::Model => Request::new(Ask::Choice, "Sheets to plot")
                .option("all", "All")
                .default(Value::Option("all".to_string())),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let on_sheet = matches!(cx.space, SpaceId::Paper(_));
        let scope = match &value {
            Value::Option(id) if id == "current" && on_sheet => PlotScope::Current,
            Value::Option(id) if id == "all" => PlotScope::All,
            _ if on_sheet => return Err("Choose Current or All.".to_string()),
            _ => {
                return Err(
                    "Choose All: the model space is plotted through the sheets' viewports."
                        .to_string(),
                );
            }
        };
        self.scope = Some(scope);
        Ok(Step::Done)
    }

    fn plot(&self) -> Option<PlotRequest> {
        self.scope.map(|scope| PlotRequest { scope })
    }
}
