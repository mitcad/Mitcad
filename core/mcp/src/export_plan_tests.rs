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
               "print_colors": false, "effort": 100, "velocity": 1,
               "print_textures": false}),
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
        (
            json!({"print_textures": true}),
            "print_textures is for a 3MF or STL export",
        ),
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

// The bodies the design shows by default (mitcad#5702, GitHub #1788): an
// STL or a 3MF of the bodies with no `bodies` asks `export` for the
// visible ones, as File › Export's Visible bodies does; listed bodies,
// the print plates and the placements chosen keep their own scopes.

#[test]
fn an_stl_or_3mf_without_bodies_writes_the_shown_bodies() {
    for (arguments, path) in [
        (json!({"format": "stl"}), "hidden.stl"),
        (json!({"format": "3mf"}), "hidden-plain.3mf"),
        (
            json!({"format": "3mf", "dialect": "bambu_studio"}),
            "hidden-bambu.3mf",
        ),
        (json!({"format": "3mf", "on_bed": true}), "bed.3mf"),
        (json!({"format": "stl", "on_bed": true}), "bed.stl"),
        (
            json!({"format": "3mf", "dialect": "orcaslicer", "on_bed": true,
                   "bed_face": {"body": "F2.b0"}}),
            "face.3mf",
        ),
        (json!({"format": "stl", "refinement": "high"}), "fine.stl"),
    ] {
        let command = plan(arguments.clone(), path).unwrap();
        assert_eq!(command["cmd"], "export", "{arguments}");
        assert_eq!(command["visible"], true, "{arguments}: {command}");
        assert!(command.get("bodies").is_none(), "{arguments}: {command}");
    }
}

#[test]
fn listed_bodies_keep_their_scope_hidden_ones_and_every_body_too() {
    // A hidden body listed is written; [] is every body, hidden ones too.
    for bodies in [json!(["F4.b0"]), json!(["F2.b0", "F4.b0"]), json!([])] {
        for (format, path) in [("stl", "listed.stl"), ("3mf", "listed.3mf")] {
            let command = plan(json!({"format": format, "bodies": bodies}), path).unwrap();
            assert_eq!(command["bodies"], bodies, "{command}");
            assert!(command.get("visible").is_none(), "{command}");
        }
    }
    let command = plan(
        json!({"format": "3mf", "dialect": "bambu_studio", "bodies": []}),
        "all.3mf",
    )
    .unwrap();
    assert_eq!(command["bodies"], json!([]), "{command}");
    assert!(command.get("visible").is_none(), "{command}");
}

#[test]
fn plates_and_placements_chosen_keep_their_own_scopes() {
    for arguments in [
        json!({"format": "3mf", "plates": "one_file", "dialect": "bambu_studio"}),
        json!({"format": "3mf", "plates": "file_per_plate"}),
        json!({"format": "3mf", "plate": "Red"}),
        json!({"format": "3mf", "occurrence": "Arm:1"}),
        json!({"format": "stl", "occurrence": "Arm:1"}),
        json!({"format": "3mf", "occurrences": {"F2.b0": ["Nuts:1"]}}),
        json!({"format": "3mf", "on_bed": true, "whole": ["Arm:1"]}),
    ] {
        let path = if arguments["format"] == "stl" {
            "scoped.stl"
        } else {
            "scoped.3mf"
        };
        let command = plan(arguments.clone(), path).unwrap();
        assert!(command.get("visible").is_none(), "{arguments}: {command}");
        for key in ["plates", "plate", "occurrence", "occurrences", "whole"] {
            if let Some(value) = arguments.get(key) {
                assert_eq!(&command[key], value, "{arguments}: {command}");
            }
        }
    }
}

#[test]
fn the_other_formats_keep_every_body() {
    for (format, path) in [
        ("step", "all.step"),
        ("iges", "all.iges"),
        ("brep", "all.brep"),
        ("obj", "all.obj"),
        ("usdz", "all.usdz"),
    ] {
        let command = plan(json!({"format": format}), path).unwrap();
        assert_eq!(command["cmd"], "export", "{command}");
        assert!(command.get("visible").is_none(), "{format}: {command}");
    }
    // A drawing, a sketch and a Flat Pattern are not body exports.
    for (arguments, path) in [
        (json!({"format": "svg"}), "sheet.svg"),
        (json!({"format": "dxf", "sketch": "F1"}), "sketch.dxf"),
        (
            json!({"format": "dxf", "flat_pattern": "F3.b0"}),
            "flat.dxf",
        ),
    ] {
        let command = plan(arguments.clone(), path).unwrap();
        assert!(command.get("visible").is_none(), "{arguments}: {command}");
    }
}

// The visible bodies by a Display State (mitcad#6142, GitHub #1871): passed
// on to `export`, which works them out without applying the state and
// refuses it with listed bodies and with the print plates.

#[test]
fn a_display_state_is_passed_on_for_every_format_of_the_bodies() {
    for (format, path) in [
        ("stl", "i.stl"),
        ("3mf", "i.3mf"),
        ("step", "i.step"),
        ("iges", "i.iges"),
        ("brep", "i.brep"),
        ("obj", "i.obj"),
        ("usdz", "i.usdz"),
    ] {
        let command = plan(json!({"format": format, "display_state": "One"}), path).unwrap();
        assert_eq!(
            command,
            json!({"cmd": "export", "path": path, "format": format, "display_state": "One"})
        );
    }
    // With the fields of the same export.
    let command = plan(
        json!({"format": "3mf", "display_state": "One", "dialect": "bambu_studio",
               "on_bed": true, "occurrence": "Arm:1"}),
        "bed.3mf",
    )
    .unwrap();
    for (key, value) in [
        ("display_state", json!("One")),
        ("dialect", json!("bambu_studio")),
        ("on_bed", json!(true)),
        ("occurrence", json!("Arm:1")),
    ] {
        assert_eq!(command[key], value, "{command}");
    }
    // Null is not given: the shown bodies by default, as before.
    let command = plan(json!({"format": "stl", "display_state": null}), "i.stl").unwrap();
    assert_eq!(
        command,
        json!({"cmd": "export", "path": "i.stl", "format": "stl", "visible": true})
    );
}

#[test]
fn a_display_state_with_bodies_or_plates_is_left_to_export_to_refuse() {
    for (key, value) in [
        ("bodies", json!(["F1.b0"])),
        ("plates", json!("one_file")),
        ("plate", json!("Red")),
    ] {
        let mut arguments = json!({"format": "3mf", "display_state": "One"});
        arguments[key] = value.clone();
        let command = plan(arguments, "i.3mf").unwrap();
        assert_eq!(command["display_state"], "One", "{command}");
        assert_eq!(command[key], value, "{command}");
    }
    // `export` reads [] as no bodies listed, model_export as every body.
    let error = plan(
        json!({"format": "stl", "display_state": "One", "bodies": []}),
        "i.stl",
    )
    .unwrap_err();
    assert!(
        error.ends_with("give bodies or display_state, not both"),
        "{error}"
    );
}

#[test]
fn a_display_state_is_refused_where_no_bodies_are_exported() {
    for (mut arguments, path) in [
        (json!({"format": "pdf"}), "sheet.pdf"),
        (
            json!({"format": "dxf", "drawing": {"drawing": "D1"}}),
            "sheet.dxf",
        ),
        (json!({"format": "dxf", "sketch": "F1"}), "sketch.dxf"),
        (json!({"format": "iges", "sketch": "F1"}), "sketch.igs"),
        (
            json!({"format": "dxf", "flat_pattern": "F3.b0"}),
            "flat.dxf",
        ),
    ] {
        arguments["display_state"] = json!("One");
        let error = plan(arguments.clone(), path).unwrap_err();
        assert_eq!(
            error,
            "display_state is for an export of the bodies, not of a drawing, sketch or Flat \
             Pattern",
            "{arguments}"
        );
    }
    for (key, path) in [("cut_sheet", "sheet.dxf"), ("drafting", "drawing.dxf")] {
        let mut arguments = json!({"format": "dxf", "display_state": "One"});
        arguments[key] = json!("D1");
        let error = plan(arguments, path).unwrap_err();
        assert_eq!(error, format!("{key} does not take display_state"));
    }
    // A URDF package is the design as it is shown.
    let error = plan(
        json!({"format": "urdf", "display_state": "One"}),
        "robot.urdf",
    )
    .unwrap_err();
    assert!(
        error.starts_with("display_state is not for URDF export"),
        "{error}"
    );
    for value in [json!(""), json!(1)] {
        let error = plan(json!({"format": "stl", "display_state": value}), "i.stl").unwrap_err();
        assert_eq!(error, "display_state must be a nonempty string");
    }
}

// A drawing's 2D drafting written as DXF (mitcad#5131): drafting_export_dxf
// with the drawing, a block and the version given; refused for another
// format and with what it does not take; block and version only with it.

#[test]
fn a_drawings_2d_drafting_is_written_as_dxf_in_a_version() {
    let command = plan(
        json!({"format": "dxf", "drafting": "D1", "version": "r2000", "overwrite": true,
               "labels": false, "construction": false, "points": true}),
        "drawing.dxf",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "drafting_export_dxf", "path": "drawing.dxf", "drawing": "D1",
               "version": "r2000"})
    );
    let command = plan(
        json!({"format": "dxf", "drafting": "Plate", "block": "Mark"}),
        "mark.DXF",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "drafting_export_dxf", "path": "mark.DXF", "drawing": "Plate",
               "block": "Mark"})
    );
    // Write Block's objects with their sheet and base point, and the model
    // space alone (mitcad#5223): passed as given.
    let command = plan(
        json!({"format": "dxf", "drafting": "D1", "handles": ["2A", "2B"], "sheet": 0,
               "base": [10, 5], "version": "r2018"}),
        "objects.dxf",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "drafting_export_dxf", "path": "objects.dxf", "drawing": "D1",
               "handles": ["2A", "2B"], "sheet": 0, "base": [10, 5], "version": "r2018"})
    );
    let command = plan(
        json!({"format": "dxf", "drafting": "D1", "space": "model"}),
        "model.dxf",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "drafting_export_dxf", "path": "model.dxf", "drawing": "D1",
               "space": "model"})
    );
    // The version as given: drafting_export_dxf refuses one it does not
    // write.
    let command = plan(
        json!({"format": "dxf", "drafting": "D1", "version": "r12"}),
        "drawing.dxf",
    )
    .unwrap();
    assert_eq!(command["version"], "r12");
}

#[test]
fn a_drawings_2d_drafting_refuses_what_it_does_not_take() {
    let error = plan(json!({"format": "pdf", "drafting": "D1"}), "drawing.pdf").unwrap_err();
    assert_eq!(error, "a drawing's 2D drafting is written as DXF");
    let error = plan(json!({"format": "dxf", "drafting": "D1"}), "drawing.svg").unwrap_err();
    assert_eq!(error, "output/input must have the .dxf extension");
    for (key, value) in [
        ("sketch", json!("F2")),
        ("cut_sheet", json!("C1")),
        ("drawing", json!({})),
        ("bodies", json!(["F1.b0"])),
        ("labels", json!(true)),
        ("on_bed", json!(true)),
    ] {
        let mut arguments = json!({"format": "dxf", "drafting": "D1"});
        arguments[key] = value;
        let error = plan(arguments, "drawing.dxf").unwrap_err();
        assert_eq!(error, format!("drafting does not take {key}"));
    }
    let error = plan(json!({"format": "dxf", "drafting": ""}), "drawing.dxf").unwrap_err();
    assert_eq!(error, "drafting must be a nonempty string");
    let error = plan(
        json!({"format": "dxf", "drafting": "D1", "version": 2000}),
        "drawing.dxf",
    )
    .unwrap_err();
    assert_eq!(error, "version must be a nonempty string");
    // Block and version only with drafting; null is not given.
    for key in ["block", "version"] {
        let mut arguments = json!({"format": "dxf", "sketch": "F2"});
        arguments[key] = json!("r2000");
        let error = plan(arguments, "sketch.dxf").unwrap_err();
        assert!(
            error.starts_with(&format!("{key} is only accepted with drafting")),
            "{error}"
        );
    }
    let command = plan(
        json!({"format": "dxf", "sketch": "F2", "version": null, "block": null,
               "drafting": null}),
        "sketch.dxf",
    )
    .unwrap();
    assert_eq!(command["cmd"], "export_sketch", "{command}");
}

// A URDF package's name and its joints' limits (mitcad#6147): passed on to
// `export`.

#[test]
fn a_urdf_packages_name_effort_and_velocity_are_passed_on() {
    let command = plan(
        json!({"format": "urdf", "package": "arm", "effort": 50, "velocity": 2}),
        "arm.urdf",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "export", "path": "arm.urdf", "format": "urdf",
               "package": "arm", "effort": 50, "velocity": 2})
    );
}

// A STEP file's schema and its annotations (mitcad#7236): passed on to
// `export`, for STEP alone.

#[test]
fn a_step_files_schema_and_annotations_are_passed_on() {
    let command = plan(
        json!({"format": "step", "schema": "ap242", "annotations": false,
               "hidden_annotations": false}),
        "part.step",
    )
    .unwrap();
    assert_eq!(
        command,
        json!({"cmd": "export", "path": "part.step", "format": "step",
               "schema": "ap242", "annotations": false})
    );
    // The defaults are not passed on, nor refused elsewhere.
    let defaults = json!({"schema": "ap214", "annotations": true, "hidden_annotations": false});
    for (format, path) in [("step", "part.step"), ("stl", "part.stl")] {
        let mut arguments = defaults.clone();
        arguments["format"] = json!(format);
        let command = plan(arguments, path).unwrap();
        for key in ["schema", "annotations", "hidden_annotations"] {
            assert!(command.get(key).is_none(), "{key}: {command}");
        }
    }
    for (key, value) in [
        ("schema", json!("ap242")),
        ("annotations", json!(false)),
        ("hidden_annotations", json!(true)),
    ] {
        let mut arguments = json!({"format": "iges"});
        arguments[key] = value;
        let error = plan(arguments, "part.igs").unwrap_err();
        assert_eq!(error, format!("{key} is for STEP export (format step)"));
    }
}
