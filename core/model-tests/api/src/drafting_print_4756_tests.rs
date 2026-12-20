// SPDX-License-Identifier: MIT
//! Plot to the system's printer (mitcad#4756) through
//! `drafting_command_line`: Plot typed on a sheet asks which sheets, and
//! its answer's `plot` names the sheets for the app's printer (`current`:
//! the sheet it ran on, `all`: every sheet); in the model space it plots
//! every sheet; the alias `print`; no undo step and no change of the
//! design come of it, and Esc plots nothing.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A design with one drawing, D1, of three sheets.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for name in ["Detail", "Notes"] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_sheet", "drawing": "D1", "name": name}),
        );
    }
    doc
}

/// One input on the command line, on `sheet` (None: the model space).
fn input(doc: &mut Document<MockKernel>, sheet: Option<usize>, input: Value) -> Value {
    let mut c = json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input});
    if let Some(si) = sheet {
        c["sheet"] = json!(si);
    }
    command(doc, c)
}

fn typed(doc: &mut Document<MockKernel>, sheet: Option<usize>, text: &str) -> Value {
    input(doc, sheet, json!({"input": "text", "text": text}))
}

#[test]
fn plot_on_a_sheet_asks_for_the_printer_with_that_sheet() {
    let mut doc = drawing();
    let r = typed(&mut doc, Some(1), "plot");
    assert_eq!(r["command"], "plot", "{r}");
    assert_eq!(r["prompt"]["prompt"], "Sheets to plot", "{r}");
    assert_eq!(r["prompt"]["default"], "Current", "{r}");
    assert!(r.get("plot").is_none(), "{r}");
    let r = input(&mut doc, Some(1), json!({"input": "enter"}));
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["plot"], json!({"scope": "current", "sheets": [1]}), "{r}");
    assert!(r.get("undo").is_none(), "a plot is no undo step: {r}");
}

#[test]
fn all_plots_every_sheet_and_print_is_its_alias() {
    let mut doc = drawing();
    typed(&mut doc, Some(0), "print");
    let r = typed(&mut doc, Some(0), "all");
    assert_eq!(
        r["plot"],
        json!({"scope": "all", "sheets": [0, 1, 2]}),
        "{r}"
    );
    assert!(r.get("undo").is_none(), "{r}");
}

#[test]
fn plot_in_the_model_space_plots_every_sheet() {
    let mut doc = drawing();
    let r = typed(&mut doc, None, "plot");
    assert_eq!(r["prompt"]["default"], "All", "{r}");
    let options: Vec<&str> = r["prompt"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap())
        .collect();
    assert_eq!(options, ["all"]);
    let r = input(&mut doc, None, json!({"input": "enter"}));
    assert_eq!(
        r["plot"],
        json!({"scope": "all", "sheets": [0, 1, 2]}),
        "{r}"
    );
}

#[test]
fn esc_plots_nothing() {
    let mut doc = drawing();
    typed(&mut doc, Some(2), "plot");
    let r = input(&mut doc, Some(2), json!({"input": "cancel"}));
    assert_eq!(r["ended"], "cancelled", "{r}");
    assert!(r.get("plot").is_none(), "{r}");
}
