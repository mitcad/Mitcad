// SPDX-License-Identifier: MIT
//! `model_export`'s plan (mitcad#4333): a field left at its schema's
//! default, or null, is not refused where the export does not take it, so
//! that a client that fills the schema's defaults exports a drawing; only
//! a value that asks for something the export does not do is refused. In
//! the bridges' crate, where it was first, it never ran (mitcad#4444).

use std::path::Path;

use serde_json::{Value, json};

use super::export_plan;

fn plan(arguments: Value, path: &str) -> Result<Value, String> {
    export_plan(&arguments, Path::new(path)).map(|p| p.command)
}

#[test]
fn a_drawings_pdf_takes_labels_at_its_default() {
    for labels in [json!(false), Value::Null] {
        let command = plan(
            json!({"format": "pdf", "drawing": {"drawing": "D1"}, "overwrite": true,
                   "labels": labels}),
            "out.pdf",
        )
        .unwrap_or_else(|e| panic!("labels {labels}: {e}"));
        assert_eq!(command["cmd"], "export_drawing", "{command}");
        assert_eq!(command["drawing"], "D1", "{command}");
        assert!(command.get("labels").is_none(), "{command}");
    }
    // Left out, as before.
    let command = plan(
        json!({"format": "pdf", "drawing": {"drawing": "D1"}}),
        "out.pdf",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export_drawing", "{command}");
}

#[test]
fn labels_true_without_a_cut_sheet_is_refused() {
    let error = plan(
        json!({"format": "pdf", "drawing": {"drawing": "D1"}, "labels": true}),
        "out.pdf",
    )
    .unwrap_err();
    assert_eq!(error, "labels is only accepted with cut_sheet");
    let error = plan(json!({"format": "pdf", "labels": "yes"}), "out.pdf").unwrap_err();
    assert_eq!(error, "labels must be true or false");
    // With a cut sheet it is its own, as before.
    let command = plan(
        json!({"format": "dxf", "cut_sheet": "C1", "labels": true}),
        "sheet.dxf",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export_cut_sheet", "{command}");
    assert_eq!(command["labels"], true, "{command}");
}

#[test]
fn every_schema_default_filled_in_exports_a_drawing() {
    // What a client that fills every default of model_export's schema
    // sends with a drawing's PDF.
    let command = plan(
        json!({"format": "pdf", "drawing": {"drawing": "D1"}, "overwrite": false,
               "labels": false, "construction": false, "points": true, "on_bed": false,
               "center": true, "drop": true, "auto_orient": true, "spacing": 5,
               "print_colors": false, "effort": 100, "velocity": 1}),
        "out.pdf",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export_drawing", "{command}");
    for key in [
        "labels",
        "construction",
        "points",
        "on_bed",
        "center",
        "drop",
        "auto_orient",
        "spacing",
        "print_colors",
        "effort",
        "velocity",
    ] {
        assert!(command.get(key).is_none(), "{key}: {command}");
    }
    // A cut sheet with the same defaults.
    let command = plan(
        json!({"format": "svg", "cut_sheet": "C1", "construction": false, "points": true,
               "on_bed": false, "center": true, "spacing": 5, "effort": 100}),
        "sheet.svg",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export_cut_sheet", "{command}");
}

#[test]
fn a_value_other_than_the_default_is_still_refused_where_it_does_not_belong() {
    for (extra, words) in [
        (
            json!({"points": false}),
            "points is only accepted with sketch",
        ),
        (
            json!({"construction": true}),
            "construction is only accepted with sketch",
        ),
        (json!({"on_bed": true}), "on_bed is for the print bed"),
        (json!({"spacing": 8}), "spacing is for the print bed"),
        (
            json!({"print_colors": true}),
            "print_colors is for a USDZ export",
        ),
        (json!({"effort": 50}), "effort is for URDF export"),
    ] {
        let mut arguments = json!({"format": "pdf", "drawing": {"drawing": "D1"}});
        for (key, value) in extra.as_object().unwrap() {
            arguments[key] = value.clone();
        }
        let error = plan(arguments, "out.pdf").unwrap_err();
        assert!(error.starts_with(words), "{extra}: {error}");
    }
    let error = plan(
        json!({"format": "dxf", "cut_sheet": "C1", "on_bed": true}),
        "sheet.dxf",
    )
    .unwrap_err();
    assert_eq!(error, "cut_sheet does not take on_bed");
}

#[test]
fn a_bed_field_given_for_its_own_format_is_passed_on() {
    let command = plan(
        json!({"format": "stl", "on_bed": true, "spacing": 8, "center": false}),
        "out.stl",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export", "{command}");
    assert_eq!(command["on_bed"], true, "{command}");
    assert_eq!(command["spacing"], 8, "{command}");
    assert_eq!(command["center"], false, "{command}");
}
