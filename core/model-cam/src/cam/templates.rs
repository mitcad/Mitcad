// SPDX-License-Identifier: MIT
//! CAM templates (idea C1, docs/cam.md "Templates"): operations, or a
//! whole setup with its operations, saved in the CAM library's folder and
//! put into another job.
//!
//! - A template is a file `cam/templates/<id>.json` beside the tool
//!   libraries, in the user's library folder (which may be a folder the
//!   shop shares): `{"format": "mitcad-cam-template", "version": N, "name":
//!   …, "description": …, "tools": […], "operations": […]}`, and for a
//!   whole setup its `setup`, `machine` and the holders its tools name. Its
//!   `id` (`m-` and 12 hexadecimal digits) is made once; its `version`
//!   counts its saves, and a save names the version it read, so that one
//!   made elsewhere in between refuses it (two people on a shared folder).
//! - Nothing in it is tied to the design it came from: no bodies, faces,
//!   edges or sketches. Operation ids and tool numbers are kept only as
//!   the template's own keys (its patterns and manual code name operations
//!   by them; a Rest operation's bigger tool is one of its tools).
//! - An operation's picks are kept only where they are a rule that finds
//!   them again on another part: the stock, a drilling's Hole Selection.
//!   For Same Diameter and Same Thread the picked holes are kept as
//!   [`HoleSeed`]s (diameter, thread, depth): a hole like each is picked on
//!   the new part. Any other pick is left for the user to make again.
//! - Each tool is kept whole (kind, sizes, holder, stick-out, cutting
//!   data, its library tool): on insert the same tool on the setup's
//!   machine is used, else the user is asked: a
//!   slightly different tool, with other flutes or another stick-out, may
//!   crash.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::library::MAX_FILE;
use super::tool_library::{check_expected, current_version, differences};
use super::{
    CamMachine, CamOperation, CamSetup, CamTool, DesignHolder, MAX_NAME, MAX_OPERATIONS, SetupRef,
    valid_id,
};
use crate::sha256::Sha256;

/// The `format` of a template's file.
pub const TEMPLATE_FORMAT: &str = "mitcad-cam-template";
/// The templates' folder in a library folder.
pub const TEMPLATES_DIR: &str = "cam/templates";
/// The longest description.
pub const MAX_DESCRIPTION: usize = 2000;

/// A picked hole of a drilling whose Hole Selection compares with it (Same
/// Diameter, Same Thread, Only Same Hole Depth): what a hole on another
/// part must have to be picked in its place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoleSeed {
    /// The hole's smallest step (mm).
    pub diameter: f64,
    /// The thread its Hole or a Thread feature gives it (`M6x1 - 6H`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// From its top to its bottom (mm).
    pub depth: f64,
}

/// An operation of a template: the operation as a design saves it, its
/// picks left out but for the rules (the module's documentation), and the
/// holes its Hole Selection compares with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateOperation {
    pub operation: CamOperation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seeds: Vec<HoleSeed>,
    /// Picks were left out: the user picks them again after the insert.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_picks: bool,
}

/// A template as its file holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamTemplate {
    pub format: String,
    #[serde(default)]
    pub version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The machine it was made on, by name: shown, never used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_on: Option<String>,
    /// A whole setup's template: the setup, without its bodies, fixtures,
    /// operations or picked work zero; its patterns and manual code name
    /// the template's operations by their ids.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<CamSetup>,
    /// A setup's machine, with its tools: put into a design that keeps
    /// none of its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<CamMachine>,
    /// The holders of the user's own its tools name, as the design kept
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holders: Vec<DesignHolder>,
    /// The tools its operations cut with (and a Rest operation's bigger
    /// tool), by their numbers in the design it came from.
    #[serde(default)]
    pub tools: Vec<CamTool>,
    #[serde(default)]
    pub operations: Vec<TemplateOperation>,
}

impl CamTemplate {
    /// A template's tool by its number there.
    pub fn tool(&self, number: u32) -> Option<&CamTool> {
        self.tools.iter().find(|t| t.number == number)
    }

    /// Whether it makes a whole setup.
    pub fn is_setup(&self) -> bool {
        self.setup.is_some()
    }
}

/// A template file of a library folder.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateFile {
    pub id: String,
    pub path: PathBuf,
    pub template: CamTemplate,
}

/// A new template id: `m-` and 12 hexadecimal digits of a hash of the
/// time, the process and a counter.
pub fn new_template_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seed = format!(
        "{nanos}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    format!("m-{}", &Sha256::of(seed.as_bytes()).to_string()[..12])
}

/// Whether a text is a template id: `m-` and 1 to 62 letters, digits, `_`
/// or `-`.
pub fn valid_template_id(id: &str) -> bool {
    id.starts_with("m-") && id.len() > 2 && valid_id(id)
}

/// Checks what a template holds.
pub fn check_template(template: &CamTemplate) -> Result<(), String> {
    if template.format != TEMPLATE_FORMAT {
        return Err("The file is no CAM template.".to_owned());
    }
    let name = template.name.trim();
    if name.is_empty() {
        return Err("A template needs a name.".to_owned());
    }
    if name.chars().count() > MAX_NAME {
        return Err("The template's name is too long.".to_owned());
    }
    if template.description.chars().count() > MAX_DESCRIPTION {
        return Err("The template's description is too long.".to_owned());
    }
    if template.operations.is_empty() && template.setup.is_none() {
        return Err("A template holds operations or a setup.".to_owned());
    }
    if template.operations.len() > MAX_OPERATIONS {
        return Err(format!(
            "A template holds at most {MAX_OPERATIONS} operations."
        ));
    }
    for op in &template.operations {
        if template.tool(op.operation.tool).is_none() {
            return Err(format!(
                "The template's operation {} names a tool it does not hold.",
                op.operation.name
            ));
        }
    }
    Ok(())
}

/// A template file's text: its template and version.
pub fn parse_template(text: &str) -> Result<CamTemplate, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if value.get("format").and_then(Value::as_str) != Some(TEMPLATE_FORMAT) {
        return Err("The file is no CAM template.".to_owned());
    }
    let template: CamTemplate = serde_json::from_value(value).map_err(|e| e.to_string())?;
    check_template(&template)?;
    Ok(template)
}

/// A template as its file is written.
pub fn template_text(template: &CamTemplate) -> String {
    let mut text = serde_json::to_string_pretty(template).unwrap_or_default();
    text.push('\n');
    text
}

/// The templates of a library folder, by name, and what could not be read.
/// Links are not followed; files larger than [`MAX_FILE`] are left out.
pub fn read_templates(folder: &Path) -> (Vec<TemplateFile>, Vec<String>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder.join(TEMPLATES_DIR)) else {
        return (out, problems);
    };
    for entry in entries.filter_map(Result::ok) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if !valid_template_id(id) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if !entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE) {
            problems.push(format!("{name} is too large"));
            continue;
        }
        match std::fs::read_to_string(entry.path())
            .map_err(|e| e.to_string())
            .and_then(|text| parse_template(&text))
        {
            Ok(template) => out.push(TemplateFile {
                id: id.to_owned(),
                path: entry.path(),
                template,
            }),
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    out.sort_by(|a, b| {
        a.template
            .name
            .to_lowercase()
            .cmp(&b.template.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    (out, problems)
}

/// A library folder's template of an id.
pub fn find_template(folder: &Path, id: &str) -> Result<TemplateFile, String> {
    if !valid_template_id(id) {
        return Err(
            "A template's id is m- and 1 to 62 letters, digits, underscores or hyphens.".to_owned(),
        );
    }
    let path = folder.join(TEMPLATES_DIR).join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("Your library has no template {id}."))?;
    let template =
        parse_template(&text).map_err(|e| format!("The template {id} cannot be read: {e}"))?;
    Ok(TemplateFile {
        id: id.to_owned(),
        path,
        template,
    })
}

/// Writes a template as `id` in a library folder: the next version of its
/// file, version 1 of a new one; refused when the file's version is no
/// longer `expected` (0: it must be new). Returns the file and version.
pub fn write_template(
    folder: &Path,
    id: &str,
    template: &mut CamTemplate,
    expected: Option<u32>,
) -> Result<(PathBuf, u32), String> {
    if !valid_template_id(id) {
        return Err(
            "A template's id is m- and 1 to 62 letters, digits, underscores or hyphens.".to_owned(),
        );
    }
    template.format = TEMPLATE_FORMAT.to_owned();
    template.name = template.name.trim().to_owned();
    template.description = template.description.trim_end().to_owned();
    check_template(template)?;
    let dir = folder.join(TEMPLATES_DIR);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("The template folder cannot be made: {e}"))?;
    let path = dir.join(format!("{id}.json"));
    let now = current_version(&path, |t| parse_template(t).ok().map(|t| t.version));
    check_expected(&format!("The template {}", template.name), expected, now)?;
    template.version = now + 1;
    let text = template_text(template);
    if text.len() as u64 > MAX_FILE {
        return Err("The template is too large to save.".to_owned());
    }
    crate::file::write_atomically(&path, text.as_bytes())
        .map_err(|e| format!("The template cannot be written: {e}"))?;
    Ok((path, template.version))
}

/// Takes a template out of a library folder.
pub fn remove_template(folder: &Path, id: &str) -> Result<(), String> {
    let file = find_template(folder, id)?;
    std::fs::remove_file(&file.path).map_err(|e| format!("The template cannot be deleted: {e}"))
}

/// What a template is saved from.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateSource {
    /// A setup with everything in it.
    Setup(SetupRef),
    /// Operations of one setup, in their order there.
    Operations(Vec<u32>),
}

/// The user's answer for a template's tool that the setup's machine has
/// not got (`cam_template_insert`'s `tools`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateToolChoice {
    /// Put the template's tool on the machine as it is: holder, stick-out
    /// and flutes' length the same (the safe answer).
    Make,
    /// Cut with this tool of the machine instead.
    Use(u32),
    /// Leave the operations that cut with it out.
    Leave,
}

/// A template tool's answer: its number in the template and the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateToolAnswer {
    pub tool: u32,
    pub choice: TemplateToolChoice,
}

// Tools on insert.

/// The fields in which a machine's tool must be as a template's to be the
/// same tool, ready to cut as the template did: the cutter, its holder
/// and its stick-out (its name and speeds may differ).
const SAME_FIELDS: &[&str] = &[
    "shape",
    "diameter",
    "shank_diameter",
    "flute_length",
    "flutes",
    "neck",
    "holder",
    "length",
];

/// The fields where a machine's tool (`now`) differs from a template's
/// (`then`) that matter to the cut, as [`SAME_FIELDS`] lists them.
pub fn tool_differences(now: &CamTool, then: &CamTool) -> Vec<super::tool_library::FieldChange> {
    differences(now, then)
        .into_iter()
        .filter(|c| SAME_FIELDS.contains(&c.field.as_str()))
        .map(|mut c| {
            c.own = false;
            c
        })
        .collect()
}

/// The machine's tool that is the template's tool: the same cutter, holder
/// and stick-out, and the same library tool where both came from one. The
/// template's own number first when several are.
pub fn same_tool(tools: &[CamTool], tool: &CamTool) -> Option<u32> {
    let library = |t: &CamTool| t.source.as_ref().map(|s| s.tool.clone());
    let mut same = tools.iter().filter(|t| {
        tool_differences(t, tool).is_empty()
            && (library(t).is_none() || library(tool).is_none() || library(t) == library(tool))
    });
    let first = same.next()?;
    Some(
        std::iter::once(first)
            .chain(same)
            .find(|t| t.number == tool.number)
            .unwrap_or(first)
            .number,
    )
}

/// Why a machine's tool in a template tool's place may crash or cut
/// otherwise, in words (empty: only its name or speeds differ).
pub fn tool_warnings(now: &CamTool, then: &CamTool) -> Vec<String> {
    let mut out = Vec::new();
    if std::mem::discriminant(&now.shape) != std::mem::discriminant(&then.shape) {
        out.push("It is another kind of tool than the template's.".to_owned());
    }
    if (now.diameter - then.diameter).abs() > 1e-6 {
        out.push(format!(
            "Its diameter is {} mm where the template's is {} mm: the toolpath changes.",
            round(now.diameter),
            round(then.diameter)
        ));
    }
    if now.flute_length + 1e-6 < then.flute_length {
        out.push(format!(
            "Its flutes are {} mm long where the template's are {} mm: a cut as deep may rub the shank.",
            round(now.flute_length),
            round(then.flute_length)
        ));
    }
    if now.length + 1e-6 < then.length {
        out.push(format!(
            "It sticks out {} mm where the template's tool sticks out {} mm: the holder comes closer to the part.",
            round(now.length),
            round(then.length)
        ));
    }
    if now.holder != then.holder {
        out.push(match (&now.holder, &then.holder) {
            (Some(now), Some(then)) => format!(
                "It is in the holder {now} where the template's is in {then}: check that the holder clears."
            ),
            (Some(now), None) => {
                format!("It is in the holder {now} where the template's tool has none: check that the holder clears.")
            }
            (None, _) => "It has no holder where the template's tool has one: the holder is not checked.".to_owned(),
        });
    }
    out
}

/// The machine's tools closest to a template's, closest first: the same
/// kind, then by how far the diameter, the flutes' length and the
/// stick-out are from the template's.
pub fn closest_tools<'a>(tools: &'a [CamTool], tool: &CamTool) -> Vec<&'a CamTool> {
    let mut out: Vec<&CamTool> = tools.iter().collect();
    let key = |t: &CamTool| {
        let kind = std::mem::discriminant(&t.shape) != std::mem::discriminant(&tool.shape);
        (
            kind,
            (t.diameter - tool.diameter).abs(),
            (t.flute_length - tool.flute_length).abs() + (t.length - tool.length).abs(),
            t.number,
        )
    };
    out.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(ka.2.total_cmp(&kb.2))
            .then(ka.3.cmp(&kb.3))
    });
    out
}

/// A tool in words: `T3 Ø10 flat end mill, 3 flutes, 22 mm flutes, 30 mm out`,
/// with its holder's name last when it has one.
pub fn tool_words(tool: &CamTool) -> String {
    let (number, wide, kind) = (tool.number, round(tool.diameter), tool.shape.words());
    let (teeth, flutes, out) = (tool.flutes, round(tool.flute_length), round(tool.length));
    // (Two whole sentences: the application shows each in the design's
    // unit by its template, mitcad#6648.)
    match &tool.holder {
        Some(holder) => format!(
            "T{number} Ø{wide} {kind}, {teeth} flutes, {flutes} mm flutes, {out} mm out, {holder}"
        ),
        None => {
            format!("T{number} Ø{wide} {kind}, {teeth} flutes, {flutes} mm flutes, {out} mm out")
        }
    }
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
