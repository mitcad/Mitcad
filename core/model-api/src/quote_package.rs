// SPDX-License-Identifier: MIT
//! `export_quote_package` (mitcad#2043; `reference/import-export.md`, "A
//! quote package for a manufacturing service"): bodies written for a
//! manufacturing service's online quote, one Zip of
//!
//! - a STEP file of each body, in millimetres, the body once in its own
//!   component's coordinates and the file named after the body;
//! - the drawings of those bodies as PDF: the sheets whose views show only
//!   bodies that are sent, so that no other part of the design goes to the
//!   service with them;
//! - for sheet metal, each body's Flat Pattern as DXF, in millimetres.
//!
//! Each file is written by its single export's command (`export`,
//! `export_drawing`, `export_flat_pattern_dxf`) into a folder of its own
//! that goes when the Zip is made. What a service cannot take is refused in
//! words before anything is written, and a Zip over its size limit is not
//! written at all. Which service it is for the model does not know: the
//! application's table of services (`app/files/ManufacturingServices.cpp`)
//! gives the process, the formats and the limit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing::{DrawingOps, ExportDrawingCommand};
use super::drawings::DrawingsOps;
use super::exchange::{ExchangeOps, ExportCommand, ExportFlatPatternCommand};
use super::pack::pack_file_names;
use mitcad_model::Document;
use mitcad_model::drawing::def::Drawing;
use mitcad_model::exchange::BodyKind;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::{FeatureError, NoticePlace};

/// How the service makes the bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Process {
    /// CNC machining: solids, with their drawings.
    #[default]
    Machining,
    /// Sheet metal: sheet-metal bodies, with their Flat Patterns too.
    SheetMetal,
}

/// A file format the service takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Step,
    Pdf,
    Dxf,
}

fn every_format() -> Vec<Format> {
    vec![Format::Step, Format::Pdf, Format::Dxf]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportQuotePackageCommand {
    /// The Zip file, made or written over, whole or not at all.
    path: String,
    /// The bodies to send, by uid or name.
    bodies: Vec<String>,
    #[serde(default)]
    process: Process,
    /// The formats the service takes; all three when left out. STEP is
    /// always among them.
    #[serde(default = "every_format")]
    formats: Vec<Format>,
    /// The Zip must be smaller than this many bytes; no limit when left
    /// out.
    #[serde(default)]
    max_bytes: Option<u64>,
    /// A drawing's title where it has none of its own (the design's file
    /// name), as `export_drawing` takes it.
    #[serde(default)]
    title: Option<String>,
}

/// The folder the files are written into on their way to the Zip, removed
/// with them at the end, also of an export that fails.
struct WorkFolder(PathBuf);

impl WorkFolder {
    fn new() -> Result<Self, ApiError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let failed = |e: std::io::Error| {
            ApiError(format!(
                "cannot make a temporary folder for the Zip's files: {e}"
            ))
        };
        let base = std::env::temp_dir();
        // `create_dir` refuses a folder that is there: never another's.
        for _ in 0..100 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos());
            let path = base.join(format!(
                "mitcad-quote-{}-{}-{nanos}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(failed(e)),
            }
        }
        Err(failed(std::io::ErrorKind::AlreadyExists.into()))
    }

    /// The path of a file in it, as the exports take one.
    fn file(&self, name: &str) -> Result<String, ApiError> {
        self.0
            .join(name)
            .into_os_string()
            .into_string()
            .map_err(|_| ApiError("the temporary folder's name is not readable as text".to_owned()))
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        // Left behind only when another program holds a file in it; the
        // system's cleaning of temporary files takes it then.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A refusal in words, about a body: its box in the design as the place,
/// its name and uid for agents.
fn refused<K: Kernel>(doc: &Document<K>, body: BodyUid, words: &str) -> ApiError {
    let mut error =
        FeatureError::new(words).with_detail(format!("{} ({body}): {words}", doc.body_name(body)));
    let found = doc
        .body_shape(body)
        .and_then(|shape| doc.kernel().bounding_box(shape).ok().flatten());
    let placed = doc.instances().into_iter().find(|i| i.body == body);
    if let (Some(found), Some(placed)) = (found, placed) {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for corner in found.corners() {
            let p = placed.transform.apply_point(corner);
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        error = error.at(NoticePlace::Box { min, max });
    }
    ApiError(error.text())
}

/// The bodies to send, each once and in the order given; refused in words
/// when the service cannot take one.
fn bodies_to_send<K: Kernel>(
    doc: &Document<K>,
    command: &ExportQuotePackageCommand,
) -> Result<Vec<BodyUid>, ApiError> {
    let mut bodies: Vec<BodyUid> = Vec::new();
    for text in &command.bodies {
        let body = doc.body_by_uid_or_name(text)?;
        if !bodies.contains(&body) {
            bodies.push(body);
        }
    }
    if bodies.is_empty() {
        return Err(ApiError("select a body to send first".to_owned()));
    }
    let sheets: BTreeSet<String> = match command.process {
        Process::Machining => BTreeSet::new(),
        Process::SheetMetal => doc
            .sheet_bodies_json()
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["body"].as_str().map(str::to_owned))
            .collect(),
    };
    for &body in &bodies {
        let Some(shape) = doc.body_shape(body) else {
            return Err(refused(doc, body, "a body to send is gone"));
        };
        match doc.kernel().body_kind(shape) {
            Ok(BodyKind::Sheet) => {
                return Err(refused(
                    doc,
                    body,
                    "a body to send is an open surface, and the service makes closed solids: \
                     thicken it or stitch it closed first",
                ));
            }
            Ok(BodyKind::Mesh) => {
                return Err(refused(
                    doc,
                    body,
                    "a body to send is a mesh, and the service makes solids: convert it to a \
                     solid first",
                ));
            }
            Ok(BodyKind::Empty) => {
                return Err(refused(doc, body, "a body to send is empty"));
            }
            // A kernel that cannot tell leaves it to the STEP export.
            Ok(BodyKind::Solid) | Err(_) => {}
        }
        if command.process == Process::SheetMetal && !sheets.contains(&body.to_string()) {
            return Err(refused(
                doc,
                body,
                "a body to send is not sheet metal, so it has no Flat Pattern: convert it to \
                 sheet metal first, or send it to be machined",
            ));
        }
    }
    Ok(bodies)
}

/// The sheets of a drawing that are of the bodies sent, each with the ones
/// it shows: every body its views show is sent, and there is one. A sheet
/// with a view of another design is not.
fn sheets_of_sent<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sent: &[BodyUid],
) -> Vec<(usize, BTreeSet<BodyUid>)> {
    let mut found = Vec::new();
    for (index, sheet) in drawing.sheets.iter().enumerate() {
        if !sheet.linked.is_empty() {
            continue;
        }
        let mut shown = BTreeSet::new();
        // The views that have a subject of their own; the others show their
        // parents'.
        for view in &sheet.views {
            if sheet.subject_view(view.id) != Some(view.id) {
                continue;
            }
            if let Ok((bodies, _)) = doc.subject_shown(drawing.component, &sheet.subject(view.id)) {
                shown.extend(bodies.iter().map(|s| s.body));
            }
        }
        if !shown.is_empty() && shown.iter().all(|body| sent.contains(body)) {
            found.push((index, shown));
        }
    }
    found
}

/// The files' names in the Zip for these stems and extensions, each what
/// every file system takes and each once (`Bracket (2).step`), as a drawing
/// pack names its files.
fn file_names(files: &[(String, &str)]) -> Result<Vec<String>, ApiError> {
    let files: Vec<Value> = files
        .iter()
        .map(|(stem, extension)| {
            json!({"stem": stem, "extension": extension, "resolution": "number"})
        })
        .collect();
    let answer = pack_file_names(&json!({"files": files}).to_string())?;
    let answer: Value = serde_json::from_str(&answer).map_err(|e| ApiError(e.to_string()))?;
    Ok(answer["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file["name"].as_str().map(str::to_owned))
        .collect())
}

/// A command's fields as its single export reads them.
fn typed<T: serde::de::DeserializeOwned>(fields: Value) -> Result<T, ApiError> {
    serde_json::from_value(fields).map_err(|e| ApiError(e.to_string()))
}

/// What goes into the Zip besides the STEP files.
enum Extra {
    /// A drawing's PDF: every sheet, or one.
    Drawing {
        drawing: String,
        sheet: Option<usize>,
    },
    FlatPattern {
        body: BodyUid,
    },
}

/// The PDF files of the bodies' drawings with their stems. The only PDF of
/// a body alone is named as its STEP file, which is how a service pairs the
/// two; one of several takes its drawing's name after the body's, and a
/// drawing of several bodies its own name. A sheet written alone, because
/// the drawing's other sheets show something else, adds its name.
fn drawing_files<K: Kernel>(
    doc: &Document<K>,
    bodies: &[BodyUid],
    stems: &BTreeMap<BodyUid, String>,
) -> Vec<(String, Extra)> {
    struct Found {
        body: Option<BodyUid>,
        drawing: String,
        name: String,
        sheet: Option<(usize, String)>,
    }
    let alone = |shown: &BTreeSet<BodyUid>| match shown.len() {
        1 => shown.first().copied(),
        _ => None,
    };
    let mut found: Vec<Found> = Vec::new();
    // Cut sheets are nests for a machine of one's own, not drawings of a
    // part.
    for drawing in doc.drawings().iter().filter(|d| d.cut_sheet.is_none()) {
        let sheets = sheets_of_sent(doc, drawing, bodies);
        if sheets.len() == drawing.sheets.len() {
            let shown: BTreeSet<BodyUid> = sheets.iter().flat_map(|(_, s)| s).copied().collect();
            if !shown.is_empty() {
                found.push(Found {
                    body: alone(&shown),
                    drawing: drawing.uid.to_string(),
                    name: drawing.name.clone(),
                    sheet: None,
                });
            }
            continue;
        }
        for (index, shown) in sheets {
            found.push(Found {
                body: alone(&shown),
                drawing: drawing.uid.to_string(),
                name: drawing.name.clone(),
                sheet: Some((index, drawing.sheets[index].name.clone())),
            });
        }
    }
    let mut counts: BTreeMap<BodyUid, usize> = BTreeMap::new();
    for body in found.iter().filter_map(|f| f.body) {
        *counts.entry(body).or_default() += 1;
    }
    found
        .into_iter()
        .map(|f| {
            let own = match &f.sheet {
                Some((_, sheet)) => format!("{} {sheet}", f.name),
                None => f.name.clone(),
            };
            let stem = match f.body.and_then(|b| Some((b, stems.get(&b)?))) {
                Some((body, stem)) if counts.get(&body) == Some(&1) => stem.clone(),
                Some((_, stem)) => format!("{stem} {own}"),
                None => own,
            };
            let extra = Extra::Drawing {
                drawing: f.drawing,
                sheet: f.sheet.map(|(index, _)| index),
            };
            (stem, extra)
        })
        .collect()
}

/// Megabytes as a service counts them, rounded up to a tenth.
fn megabytes(bytes: u64) -> String {
    let tenths = bytes.div_ceil(100_000);
    if tenths.is_multiple_of(10) {
        (tenths / 10).to_string()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// Runs `export_quote_package`: `path`, `size` (bytes) and `files`, each
/// with its `name` in the Zip and its `kind` (`step`, `flat_pattern`,
/// `drawing`) with what it is of (`body`; `drawing`, and `sheet` for a
/// sheet written alone). Nothing changes in the design.
pub(super) fn export<K: Kernel>(
    doc: &mut Document<K>,
    command: &ExportQuotePackageCommand,
) -> Result<Value, ApiError> {
    let zip = Path::new(&command.path);
    if !zip
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err(ApiError("a quote package is a .zip file".to_owned()));
    }
    if !command.formats.contains(&Format::Step) {
        return Err(ApiError(
            "a quote package has a STEP file of each body: give step among its formats".to_owned(),
        ));
    }
    let bodies = bodies_to_send(doc, command)?;

    // The names: the bodies' first, so that a body's other files share its
    // STEP file's.
    let steps: Vec<(String, &str)> = bodies
        .iter()
        .map(|body| (doc.body_name(*body), "step"))
        .collect();
    let step_names = file_names(&steps)?;
    let stems: BTreeMap<BodyUid, String> = bodies
        .iter()
        .zip(&step_names)
        .map(|(body, name)| {
            let stem = name.strip_suffix(".step").unwrap_or(name);
            (*body, stem.to_owned())
        })
        .collect();
    let mut extras: Vec<(String, Extra)> = Vec::new();
    if command.process == Process::SheetMetal && command.formats.contains(&Format::Dxf) {
        for body in &bodies {
            extras.push((stems[body].clone(), Extra::FlatPattern { body: *body }));
        }
    }
    if command.formats.contains(&Format::Pdf) {
        extras.extend(drawing_files(doc, &bodies, &stems));
    }
    let extra_names = file_names(
        &extras
            .iter()
            .map(|(stem, extra)| {
                let extension = match extra {
                    Extra::Drawing { .. } => "pdf",
                    Extra::FlatPattern { .. } => "dxf",
                };
                (stem.clone(), extension)
            })
            .collect::<Vec<_>>(),
    )?;

    let work = WorkFolder::new()?;
    let mut files: Vec<Value> = Vec::new();
    for (body, name) in bodies.iter().zip(&step_names) {
        // Once, where its component has it: a body placed four times is
        // still one part to quote.
        let step: ExportCommand = typed(json!({
            "path": work.file(name)?, "format": "step", "unit": "mm",
            "bodies": [body], "coordinates": "component",
        }))?;
        doc.export_command(step)?;
        files.push(json!({"name": name, "kind": "step", "body": body}));
    }
    for ((_, extra), name) in extras.iter().zip(&extra_names) {
        let path = work.file(name)?;
        match extra {
            Extra::FlatPattern { body } => {
                let flat: ExportFlatPatternCommand =
                    typed(json!({"path": path, "body": body, "units": "mm"}))?;
                doc.export_flat_pattern_command(flat)?;
                files.push(json!({"name": name, "kind": "flat_pattern", "body": body}));
            }
            Extra::Drawing { drawing, sheet } => {
                let mut fields = json!({"path": path, "format": "pdf", "drawing": drawing});
                let mut file = json!({"name": name, "kind": "drawing", "drawing": drawing});
                if let Some(title) = command.title.as_deref().filter(|t| !t.is_empty()) {
                    fields["title"] = json!(title);
                }
                if let Some(sheet) = sheet {
                    fields["sheet"] = json!(sheet);
                    file["sheet"] = json!(sheet);
                }
                let pdf: ExportDrawingCommand = typed(fields)?;
                doc.export_drawing_command(pdf)?;
                files.push(file);
            }
        }
    }

    let cannot_pack = |e: mitcad_zip::ZipError| ApiError(format!("cannot make the Zip file: {e}"));
    let mut writer = mitcad_zip::Writer::new();
    for name in step_names.iter().chain(&extra_names) {
        let data = std::fs::read(work.file(name)?)
            .map_err(|e| ApiError(format!("cannot read a file for the Zip: {e}")))?;
        writer
            .add(name, &data, mitcad_zip::Method::Deflate)
            .map_err(cannot_pack)?;
    }
    let data = writer.finish().map_err(cannot_pack)?;
    let size = data.len() as u64;
    if let Some(limit) = command.max_bytes
        && size >= limit
    {
        return Err(ApiError(
            FeatureError::new(format!(
                "the Zip file would take {} MB, and the service takes files under {} MB: send \
                 fewer bodies at a time",
                megabytes(size),
                megabytes(limit)
            ))
            .text(),
        ));
    }
    mitcad_model::file::write_atomically(zip, &data)
        .map_err(|e| ApiError(format!("cannot write the Zip file: {e}")))?;
    Ok(json!({"path": command.path, "size": size, "files": files}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_megabytes_never_below_what_they_are() {
        assert_eq!(megabytes(100_000_000), "100");
        assert_eq!(megabytes(100_000_001), "100.1");
        assert_eq!(megabytes(123_450_000), "123.5");
        assert_eq!(megabytes(1), "0.1");
    }

    #[test]
    fn files_have_names_of_their_own() {
        let names = file_names(&[
            ("Side/left".to_owned(), "step"),
            ("Bracket".to_owned(), "step"),
            ("bracket".to_owned(), "step"),
            ("Bracket".to_owned(), "pdf"),
        ])
        .unwrap();
        assert_eq!(
            names,
            [
                "Side-left.step",
                "Bracket.step",
                "bracket (2).step",
                "Bracket.pdf"
            ]
        );
    }

    #[test]
    fn the_work_folder_goes_with_its_files() {
        let work = WorkFolder::new().unwrap();
        let folder = work.0.clone();
        std::fs::write(work.file("a.step").unwrap(), b"a").unwrap();
        let other = WorkFolder::new().unwrap();
        assert_ne!(other.0, folder);
        drop(work);
        assert!(!folder.exists());
    }
}
