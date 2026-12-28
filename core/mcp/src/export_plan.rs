// SPDX-License-Identifier: MIT
//! `model_export`'s plan (mitcad#689, mitcad#4333, mitcad#5131): the model command a
//! `model_export` call runs to write `path`, the same in the headless and
//! the live server, from the call's arguments and the path alone. The
//! servers check the path and complete the command for their document
//! (`core/ffi/src/mcp.rs`); the plan is here, below the bridges, where its
//! tests run (mitcad#4444).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// A `model_export` call's model command writing to `path`, and the other
/// files it writes (an OBJ's .mtl beside it); the same in the headless and
/// the live server (mitcad#689). A drawing's further sheets are checked as
/// the drawing names them.
pub struct ExportPlan {
    pub command: Value,
    pub extra: Vec<PathBuf>,
}

/// The plan of a `model_export` call with `arguments` writing to `path`;
/// an error in words for what the export does not take.
pub fn export_plan(arguments: &Value, path: &Path) -> Result<ExportPlan, String> {
    let format = string(arguments, "format")?;
    if !matches!(
        format,
        "step" | "iges" | "brep" | "stl" | "obj" | "3mf" | "usdz" | "urdf" | "dxf" | "pdf" | "svg"
    ) {
        return Err(format!("unknown export format “{format}”"));
    }
    // A drawing's 2D drafting (mitcad#5131): DXF of its model space with
    // its sheets as layouts, or of one of its blocks, in its own DXF
    // version or one chosen (drafting_export_dxf).
    if given_field(arguments, "drafting") {
        if format != "dxf" {
            return Err("a drawing's 2D drafting is written as DXF".to_owned());
        }
        if let Some(key) = [
            "drawing",
            "cut_sheet",
            "labels",
            "sketch",
            "flat_pattern",
            "bodies",
            "construction",
            "points",
        ]
        .into_iter()
        .chain(THREE_MF_FIELDS)
        .chain(BED_FIELDS)
        .chain(BODY_FIELDS)
        .chain(URDF_FIELDS)
        .chain(STEP_FIELDS)
        .find(|k| given_field(arguments, k))
        {
            return Err(format!("drafting does not take {key}"));
        }
        let drawing = string(arguments, "drafting")?;
        require_extension(path, "dxf")?;
        let text = path_text(path)?;
        let mut command = json!({"cmd": "drafting_export_dxf", "path": text, "drawing": drawing});
        for key in DRAFTING_FIELDS {
            if given_field(arguments, key) {
                command[key] = match key {
                    // Write Block's objects (mitcad#5223): as given;
                    // drafting_export_dxf reads and checks them.
                    "handles" | "sheet" | "base" => arguments[key].clone(),
                    _ => json!(string(arguments, key)?),
                };
            }
        }
        return Ok(ExportPlan {
            command,
            extra: Vec::new(),
        });
    }
    if let Some(key) = DRAFTING_FIELDS
        .into_iter()
        .find(|k| given_field(arguments, k))
    {
        return Err(format!(
            "{key} is only accepted with drafting (a drawing's 2D drafting written as DXF)"
        ));
    }
    // A cut sheet kept in the design (mitcad#853): DXF or SVG of its parts'
    // outlines, their names on the layer LABEL with labels.
    if arguments.get("cut_sheet").is_some() {
        if !matches!(format, "dxf" | "svg") {
            return Err("a cut sheet is written as DXF or SVG".to_owned());
        }
        if let Some(key) = [
            "drawing",
            "sketch",
            "flat_pattern",
            "bodies",
            "construction",
            "points",
        ]
        .into_iter()
        .chain(THREE_MF_FIELDS)
        .chain(BED_FIELDS)
        .chain(BODY_FIELDS)
        .chain(URDF_FIELDS)
        .chain(STEP_FIELDS)
        .find(|k| given_field(arguments, k))
        {
            return Err(format!("cut_sheet does not take {key}"));
        }
        let cut_sheet = string(arguments, "cut_sheet")?;
        let labels = match arguments.get("labels") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(labels)) => *labels,
            Some(_) => return Err("labels must be true or false".to_owned()),
        };
        require_extension(path, format)?;
        let text = path_text(path)?;
        return Ok(ExportPlan {
            command: json!({"cmd": "export_cut_sheet", "path": text, "drawing": cut_sheet,
                            "labels": labels}),
            extra: Vec::new(),
        });
    }
    // Its default (false) or null is not refused without a cut sheet
    // (mitcad#4333: a client that fills the schema's defaults sends it).
    match arguments.get("labels") {
        None | Some(Value::Null | Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            return Err("labels is only accepted with cut_sheet".to_owned());
        }
        Some(_) => return Err("labels must be true or false".to_owned()),
    }
    // Drawings (mitcad#471): PDF and SVG, and DXF with drawing.
    let drawing = match arguments.get("drawing") {
        Some(options) => Some(
            options
                .as_object()
                .ok_or_else(|| "drawing must be an object".to_owned())?
                .clone(),
        ),
        None if matches!(format, "pdf" | "svg") => Some(Map::new()),
        None => None,
    };
    if let Some(options) = &drawing {
        if !matches!(format, "pdf" | "svg" | "dxf") {
            return Err("drawing is only accepted for PDF, SVG or DXF export".to_owned());
        }
        if arguments.get("sketch").is_some() || arguments.get("flat_pattern").is_some() {
            return Err("a drawing uses bodies, not sketch or flat_pattern".to_owned());
        }
        if let Some(key) = ["cmd", "path", "bodies", "format"]
            .into_iter()
            .find(|k| options.contains_key(*k))
        {
            return Err(format!("drawing must not hold {key}"));
        }
    }
    // DXF: a sketch, or a sheet body's Flat Pattern (mitcad#210).
    let (sketch, flat) = if format == "dxf" && drawing.is_none() {
        if arguments.get("bodies").is_some() {
            return Err("DXF export uses sketch or flat_pattern, not bodies".to_owned());
        }
        match (arguments.get("sketch"), arguments.get("flat_pattern")) {
            (Some(_), None) => (Some(string(arguments, "sketch")?), None),
            (None, Some(_)) => (None, Some(string(arguments, "flat_pattern")?)),
            _ => {
                return Err("DXF export needs either sketch or flat_pattern".to_owned());
            }
        }
    } else if format == "iges" && arguments.get("sketch").is_some() {
        // IGES: a sketch's curves as wire geometry (mitcad#3540).
        if arguments.get("bodies").is_some() {
            return Err("an IGES export of a sketch does not take bodies".to_owned());
        }
        if arguments.get("flat_pattern").is_some() {
            return Err("flat_pattern is only accepted for DXF export".to_owned());
        }
        (Some(string(arguments, "sketch")?), None)
    } else {
        if arguments.get("sketch").is_some() || arguments.get("flat_pattern").is_some() {
            return Err(
                "sketch is only accepted for DXF and IGES export, flat_pattern for DXF".to_owned(),
            );
        }
        (None, None)
    };
    // A sketch's construction geometry only when asked for (mitcad#1445).
    let construction = match arguments.get("construction") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(construction)) => *construction,
        Some(_) => return Err("construction must be true or false".to_owned()),
    };
    if construction && sketch.is_none() {
        return Err("construction is only accepted with sketch".to_owned());
    }
    // A sketch's free-standing points unless left out (mitcad#1963).
    let points = match arguments.get("points") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(points)) => *points,
        Some(_) => return Err("points must be true or false".to_owned()),
    };
    if !points && sketch.is_none() {
        return Err("points is only accepted with sketch".to_owned());
    }
    // A 3MF's print plates, slicer and placements, and the print bed of a
    // 3MF, STL or OBJ (mitcad#1490): passed on to `export` as given, which
    // checks them and refuses what it does not take together (bodies with
    // plates).
    // A mesh's tolerances (mitcad#1569), checked by `export` as the CLI's
    // and the application's are.
    // A USDZ's animation (mitcad#1597), checked by `export`.
    // A field at its schema's default or null is not given (mitcad#4333):
    // neither refused nor passed on, `export` taking the same default.
    let given: Vec<&str> = THREE_MF_FIELDS
        .into_iter()
        .chain(BED_FIELDS)
        .chain(BODY_FIELDS)
        .chain(URDF_FIELDS)
        .chain(STEP_FIELDS)
        .filter(|k| given_field(arguments, k))
        .collect();
    if given.contains(&"refinement") && !matches!(format, "stl" | "obj" | "3mf" | "usdz" | "urdf") {
        return Err(format!(
            "refinement is for the mesh of an STL, OBJ, 3MF, USDZ or URDF export, not {format}"
        ));
    }
    // A URDF package's name and its joints' effort and velocity
    // (mitcad#2100).
    if let Some(key) = given.iter().copied().find(|k| URDF_FIELDS.contains(k))
        && format != "urdf"
    {
        return Err(format!("{key} is for URDF export (format urdf)"));
    }
    if given.contains(&"animation") && format != "usdz" {
        return Err(format!(
            "animation is for USDZ export (format usdz), not {format}: time-sampled placements \
             of the occurrences and bodies"
        ));
    }
    // Print colours by height (mitcad#1596): a USDZ's.
    if given.contains(&"print_colors") && format != "usdz" {
        return Err(format!(
            "print_colors is for a USDZ export, not {format}: a 3MF for a slicer gets the \
             filament changes themselves with dialect"
        ));
    }
    // The visible bodies by a Display State (mitcad#6142): not a URDF's,
    // which is the design as it is shown.
    if given.contains(&"display_state") {
        string(arguments, "display_state")?;
        if format == "urdf" {
            return Err(
                "display_state is not for URDF export: the package is written from the design as \
                 it is shown; apply the Display State first (apply_display_state)"
                    .to_owned(),
            );
        }
    }
    // The print appearances' relief (mitcad#6169): 3MF and STL.
    if given.contains(&"print_textures") && !matches!(format, "3mf" | "stl") {
        return Err(format!(
            "print_textures is for a 3MF or STL export, not {format}"
        ));
    }
    // A STEP file's schema and the annotations it has (mitcad#7236),
    // checked by `export`.
    if let Some(key) = given.iter().copied().find(|k| STEP_FIELDS.contains(k))
        && format != "step"
    {
        return Err(format!("{key} is for STEP export (format step)"));
    }
    let body_export = drawing.is_none() && sketch.is_none() && flat.is_none();
    if let Some(key) = given.iter().copied().find(|k| THREE_MF_FIELDS.contains(k))
        && format != "3mf"
    {
        return Err(format!(
            "{key} is for 3MF export (format 3mf): the print plates, a slicer's settings and the \
             placements picked go into 3MF files"
        ));
    }
    if let Some(key) = given.iter().copied().find(|k| BED_FIELDS.contains(k))
        && !matches!(format, "3mf" | "stl" | "obj")
    {
        return Err(format!(
            "{key} is for the print bed of a 3MF, STL or OBJ export"
        ));
    }
    if let Some(key) = given.first()
        && !body_export
    {
        return Err(format!(
            "{key} is for an export of the bodies, not of a drawing, sketch or Flat Pattern"
        ));
    }
    let bodies = arguments.get("bodies");
    if let Some(bodies) = bodies
        && !bodies
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string))
    {
        return Err("bodies must be an array of strings".to_owned());
    }
    // Listed bodies with a Display State are refused by `export`, which
    // reads [] as none listed; here [] asks for every body (mitcad#6142).
    if given.contains(&"display_state")
        && bodies
            .and_then(Value::as_array)
            .is_some_and(|items| items.is_empty())
    {
        return Err(
            "a Display State chooses the bodies written, and [] asks for every body: give bodies \
             or display_state, not both"
                .to_owned(),
        );
    }
    let text = path_text(path)?;
    let mut extra = Vec::new();
    let mut command = if let Some(options) = drawing {
        require_extension(path, format)?;
        let mut command = Value::Object(options);
        command["cmd"] = json!("export_drawing");
        command["path"] = json!(text);
        command
    } else if let Some(sketch) = sketch {
        // A sketch to IGES (mitcad#3540): .igs or .iges.
        if format == "dxf" || require_extension(path, "igs").is_err() {
            require_extension(path, format)?;
        }
        json!({"cmd": "export_sketch", "path": text, "sketch": sketch,
               "construction": construction, "points": points})
    } else if let Some(body) = flat {
        require_extension(path, "dxf")?;
        json!({"cmd": "export_flat_pattern_dxf", "path": text, "body": body})
    } else {
        if format == "obj" {
            // OCCT also writes <name>.mtl beside an OBJ.
            require_extension(path, "obj")?;
            extra.push(path.with_extension("mtl"));
        }
        json!({"cmd": "export", "path": text, "format": format})
    };
    if let Some(bodies) = bodies {
        command["bodies"] = bodies.clone();
    }
    if shown_bodies_by_default(format, body_export, bodies.is_some(), &given) {
        command["visible"] = json!(true);
    }
    for key in given {
        command[key] = arguments[key].clone();
    }
    Ok(ExportPlan { command, extra })
}

/// Whether a `model_export` writes only the bodies the design shows
/// (mitcad#5702, GitHub #1788), as File › Export's Visible bodies does
/// (mitcad#3191): an STL or a 3MF of the bodies (with a slicer's settings
/// and on the print bed too) with no `bodies` given. `export`'s `visible`
/// then leaves out the hidden bodies, those of hidden occurrences and,
/// while something is isolated, what the isolation hides, each body at its
/// shown placements, and refuses before writing anything when nothing is
/// shown. Listed `bodies` (`[]` for every body, hidden ones too), the print
/// plates (`plates`, `plate`) and the placements chosen (`occurrence`,
/// `occurrences`, `whole`) keep their own scopes; the other formats, the
/// model's `export` and the CLI keep writing every body. A Display State
/// given (`display_state`, mitcad#6142) stands for `visible` in `export`,
/// for every format of the bodies.
fn shown_bodies_by_default(
    format: &str,
    body_export: bool,
    bodies_given: bool,
    given: &[&str],
) -> bool {
    matches!(format, "stl" | "3mf")
        && body_export
        && !bodies_given
        && !given.iter().any(|k| {
            matches!(
                *k,
                "display_state" | "plates" | "plate" | "occurrence" | "occurrences" | "whole"
            )
        })
}

/// The defaults `model_export`'s schema declares for the fields
/// `export_plan` checks by whether they are given (`catalog.rs`, the same
/// as `export`'s and `export_cut_sheet`'s own).
const EXPORT_DEFAULTS: [(&str, ExportDefault); 15] = [
    ("labels", ExportDefault::Bool(false)),
    ("construction", ExportDefault::Bool(false)),
    ("points", ExportDefault::Bool(true)),
    ("on_bed", ExportDefault::Bool(false)),
    ("center", ExportDefault::Bool(true)),
    ("drop", ExportDefault::Bool(true)),
    ("auto_orient", ExportDefault::Bool(true)),
    ("spacing", ExportDefault::Number(5.0)),
    ("print_colors", ExportDefault::Bool(false)),
    ("effort", ExportDefault::Number(100.0)),
    ("velocity", ExportDefault::Number(1.0)),
    ("print_textures", ExportDefault::Bool(false)),
    ("schema", ExportDefault::Text("ap214")),
    ("annotations", ExportDefault::Bool(true)),
    ("hidden_annotations", ExportDefault::Bool(false)),
];

/// A schema default of [`EXPORT_DEFAULTS`].
#[derive(Clone, Copy)]
enum ExportDefault {
    Bool(bool),
    Number(f64),
    Text(&'static str),
}

/// Whether a `model_export` argument is given (mitcad#4333): present, not
/// null and not its schema's default, so that a client that fills the
/// schema's defaults, or a caller who writes a default, is not refused
/// for a field the export does not take.
fn given_field(arguments: &Value, key: &str) -> bool {
    let Some(value) = arguments.get(key).filter(|v| !v.is_null()) else {
        return false;
    };
    let default = EXPORT_DEFAULTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, d)| *d);
    match (default, value) {
        (Some(ExportDefault::Bool(d)), Value::Bool(b)) => *b != d,
        (Some(ExportDefault::Number(d)), Value::Number(n)) => n.as_f64() != Some(d),
        (Some(ExportDefault::Text(d)), Value::String(s)) => s != d,
        _ => true,
    }
}

/// The `export` fields of the bodies' formats that `model_export` passes
/// on: the placements of an occurrence, the mesh, a USDZ's animation and
/// print colours, the Display State whose visible bodies are written
/// (mitcad#6142) and the print appearances' relief (mitcad#6169).
const BODY_FIELDS: [&str; 6] = [
    "occurrence",
    "refinement",
    "animation",
    "print_colors",
    "display_state",
    "print_textures",
];

/// The `export` fields of a 3MF that `model_export` passes on
/// (mitcad#1490): the design's print plates, the slicer whose settings go
/// with the bodies and the placements picked.
const THREE_MF_FIELDS: [&str; 5] = ["plates", "plate", "dialect", "occurrences", "whole"];

/// The `export` fields of a URDF package that `model_export` passes on
/// (mitcad#2100).
const URDF_FIELDS: [&str; 3] = ["package", "effort", "velocity"];

/// The `export` fields of a STEP file that `model_export` passes on
/// (mitcad#7236): its schema, and whether the design's annotations are in an
/// AP242 file, the hidden ones too.
const STEP_FIELDS: [&str; 3] = ["schema", "annotations", "hidden_annotations"];

/// The `export` fields of the print bed (3MF, STL and OBJ) that
/// `model_export` passes on (mitcad#1490, mitcad#1491).
const BED_FIELDS: [&str; 6] = [
    "on_bed",
    "center",
    "drop",
    "auto_orient",
    "bed_face",
    "spacing",
];

/// The `drafting_export_dxf` fields that `model_export` passes on with
/// `drafting` (mitcad#5131): one of the drawing's blocks alone, and the DXF
/// version written; Write Block's objects of a space with their sheet and
/// base point, and the model space alone (mitcad#5223).
const DRAFTING_FIELDS: [&str; 6] = ["block", "version", "handles", "sheet", "base", "space"];

/// A nonempty string field.
fn string<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{field} must be a nonempty string"))
}

/// The path as text; MCP's paths are UTF-8.
fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "MCP paths must be valid UTF-8".to_owned())
}

/// The path's extension, in any case, must be `expected`.
fn require_extension(path: &Path, expected: &str) -> Result<(), String> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(expected))
    {
        Ok(())
    } else {
        Err(format!("output/input must have the .{expected} extension"))
    }
}

// The plan with its schema's defaults filled in (mitcad#4333), moved here
// from the bridges, where it never ran (mitcad#4444).
#[cfg(test)]
#[path = "export_plan_tests.rs"]
mod tests;
