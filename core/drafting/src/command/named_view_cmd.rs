// SPDX-License-Identifier: MIT
//! View (mitcad#5226): the command `view` of the command line, which saves,
//! restores, lists and deletes the drawing's named views
//! ([`crate::named_views`]).
//!
//! View asks for one of its options:
//!
//! - ?: lists the drawing's named views (a report, a group each);
//! - Delete: a view by its name;
//! - Restore: a view by its name: shows it, on the Model tab for a model
//!   space view and on its sheet for a paper space one
//!   ([`ViewChange::Restore`]), a view change as Zoom's is (no undo step;
//!   Zoom Previous gives the view before it back);
//! - Save: the window the view shows now under a name (the caller gives it,
//!   [`super::CommandLine::set_shown`]), with the place's UCS;
//! - Window: a name, then two corners of the window saved.
//!
//! The names asked for are offered from the drawing's views. Saving under
//! a name a view has already gives that view the new window. The UCS saved
//! with a view is kept and written with it; restoring shows its window
//! and leaves the UCS as it is.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value, ViewChange};
use crate::inquiry::{Report, ReportGroup, ReportRow};
use crate::named_views::{ViewWindow, check_view_name};
use crate::properties::GeometryValue;
use crate::space::{Drafting, SpaceId};
use crate::ucs::UcsPlace;

/// How many named views a Restore or Delete prompt offers as options (the
/// others are typed by name).
const NAMES_OFFERED: usize = 20;

/// The step View is at.
#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    /// One of the options.
    #[default]
    Start,
    /// The name to save the window shown as.
    Save,
    /// The name to save a window as, before its corners.
    WindowName,
    /// The window's first corner, for the name.
    FirstCorner(String),
    /// Its opposite corner.
    OppositeCorner(String, P2),
    Restore,
    Delete,
}

/// The command `view`.
#[derive(Default)]
pub struct ViewCommand {
    stage: Stage,
    /// What the view shows as the command starts, in the space's
    /// coordinates; none when the caller does not say.
    shown: Option<ViewWindow>,
    change: Option<ViewChange>,
    report: Option<Report>,
}

/// A new run of View.
pub fn make_view() -> Box<dyn Command> {
    Box::<ViewCommand>::default()
}

/// A named-view prompt offering the drawing's names as options.
fn names_request(prompt: &str, drafting: &Drafting) -> Request {
    let mut request = Request::new(Ask::Text, prompt);
    for view in drafting.tables.views.iter().take(NAMES_OFFERED) {
        request = request.option(&view.name, &view.name);
    }
    request
}

/// A length of a view's space as the report shows it: the drawing's
/// formats in the model space, millimetres on a sheet.
fn shown_length(drafting: &Drafting, paper: bool, v: f64) -> String {
    if paper {
        format!("{} mm", super::input::show_number(v))
    } else {
        drafting.units().show_length(v)
    }
}

/// The report of `?`: a group of rows for each named view.
fn list_report(drafting: &Drafting) -> Report {
    let groups = drafting
        .tables
        .views
        .iter()
        .map(|v| {
            let paper = v.paper.is_some();
            let text = |key: &str, name: &str, value: &str| ReportRow {
                key: key.to_string(),
                name: name.to_string(),
                shown: value.to_string(),
                value: GeometryValue::Text(value.to_string()),
                main: false,
            };
            let length = |key: &str, name: &str, value: f64| ReportRow {
                key: key.to_string(),
                name: name.to_string(),
                shown: shown_length(drafting, paper, value),
                value: GeometryValue::Number(value),
                main: false,
            };
            let c = v.window.center;
            let mut rows = vec![
                text("space", "Space", if paper { "Sheet" } else { "Model" }),
                ReportRow {
                    key: "center".to_string(),
                    name: "Center".to_string(),
                    shown: format!(
                        "{}, {}",
                        shown_length(drafting, paper, c[0]),
                        shown_length(drafting, paper, c[1])
                    ),
                    value: GeometryValue::Point(c),
                    main: false,
                },
                length("height", "Height", v.window.height),
                length("width", "Width", v.window.width),
            ];
            if !v.category.is_empty() {
                rows.push(text("category", "Category", &v.category));
            }
            if !v.description.is_empty() {
                rows.push(text("description", "Description", &v.description));
            }
            ReportGroup {
                title: v.name.clone(),
                handle: v.handle,
                rows,
            }
        })
        .collect();
    Report {
        kind: "views".to_string(),
        rows: Vec::new(),
        groups,
    }
}

impl ViewCommand {
    /// Saves a window of the space the command runs in under a name, with
    /// the place's UCS.
    fn save(&self, cx: &mut Context<'_>, name: &str, window: ViewWindow) -> Result<Step, String> {
        if cx.viewport.is_some() {
            return Err(
                "Save a view on the Model tab or on the sheet, not in a viewport.".to_string(),
            );
        }
        let name = check_view_name(name)?.to_string();
        let paper = match cx.space {
            SpaceId::Model => None,
            SpaceId::Paper(key) => Some(key.clone()),
        };
        let place = UcsPlace::of(cx.space, cx.viewport);
        let ucs = cx.drafting.header.ucs.current(&place);
        let ucs = (!ucs.is_world()).then_some(ucs);
        cx.drafting
            .save_named_view(&name, paper, window, 0.0, ucs)?;
        Ok(Step::Done)
    }
}

impl Command for ViewCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        match &self.stage {
            Stage::Start => Request::new(Ask::Choice, "View option")
                .option("list", "?")
                .option("delete", "Delete")
                .option("restore", "Restore")
                .option("save", "Save")
                .option("window", "Window"),
            Stage::Save => Request::new(Ask::Text, "Name to save the view shown as"),
            Stage::WindowName => Request::new(Ask::Text, "Name to save the window as"),
            Stage::FirstCorner(_) => Request::new(Ask::Point, "First corner of the window"),
            Stage::OppositeCorner(_, first) => {
                Request::new(Ask::Point, "Opposite corner").base(Some(*first))
            }
            Stage::Restore => names_request("Name of the view to restore", drafting),
            Stage::Delete => names_request("Name of the view to delete", drafting),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage.clone(), value) {
            (Stage::Start, Value::Option(id)) => {
                self.stage = match id.as_str() {
                    "list" => {
                        self.report = Some(list_report(cx.drafting));
                        return Ok(Step::Done);
                    }
                    "delete" => Stage::Delete,
                    "restore" => Stage::Restore,
                    "save" => {
                        if self.shown.is_none() {
                            return Err(
                                "The window shown is not known here: use Window and give its \
                                 corners."
                                    .to_string(),
                            );
                        }
                        Stage::Save
                    }
                    "window" => Stage::WindowName,
                    _ => return Err("View has no such option.".to_string()),
                };
                Ok(Step::Next)
            }
            // Enter: ends without a change.
            (Stage::Start, Value::Enter) => Ok(Step::Done),
            (Stage::Start, _) => Err("Choose ?, Delete, Restore, Save or Window.".to_string()),
            (Stage::Save, Value::Text(name) | Value::Option(name)) => {
                let Some(window) = self.shown else {
                    return Err("The window shown is not known here: use Window.".to_string());
                };
                self.save(cx, &name, window)
            }
            (Stage::WindowName, Value::Text(name) | Value::Option(name)) => {
                let name = check_view_name(&name)?.to_string();
                self.stage = Stage::FirstCorner(name);
                Ok(Step::Next)
            }
            (Stage::FirstCorner(name), Value::Point(p)) => {
                self.stage = Stage::OppositeCorner(name, p);
                Ok(Step::Next)
            }
            (Stage::OppositeCorner(name, first), Value::Point(p)) => {
                let Some(window) = ViewWindow::of_corners(first, p) else {
                    return Err(
                        "A window needs two corners apart both ways: give another corner."
                            .to_string(),
                    );
                };
                self.save(cx, &name, window)
            }
            (Stage::Restore, Value::Text(name) | Value::Option(name)) => {
                let Some(view) = cx.drafting.named_view(&name) else {
                    return Err("There is no view of that name.".to_string());
                };
                self.change = Some(ViewChange::Restore {
                    name: view.name.clone(),
                    paper: view.paper.clone(),
                    min: view.window.min(),
                    max: view.window.max(),
                });
                Ok(Step::Done)
            }
            (Stage::Delete, Value::Text(name) | Value::Option(name)) => {
                cx.drafting.delete_named_view(&name)?;
                Ok(Step::Done)
            }
            // Enter at a name: nothing is changed.
            (Stage::Save | Stage::WindowName | Stage::Restore | Stage::Delete, Value::Enter) => {
                Ok(Step::Done)
            }
            (Stage::FirstCorner(_) | Stage::OppositeCorner(..), Value::Enter) => Ok(Step::Done),
            (Stage::FirstCorner(_) | Stage::OppositeCorner(..), _) => {
                Err("Give a corner of the window.".to_string())
            }
            _ => Err("Type the view's name.".to_string()),
        }
    }

    fn view(&self) -> Option<ViewChange> {
        self.change.clone()
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn given_shown(&mut self, shown: Option<ViewWindow>) {
        self.shown = shown;
    }
}

#[cfg(test)]
#[path = "named_view_cmd_tests.rs"]
mod tests;
