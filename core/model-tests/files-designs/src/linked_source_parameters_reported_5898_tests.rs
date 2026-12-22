// SPDX-License-Identifier: MIT
//! The reporter's project of cloud report #2286 (mitcad#5898;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2286`, the report's zip with content id
//! `c72fc624`, when it is there): a part that links a design of common
//! parameters, projects a circle of two of its sketches with Projection
//! Link on and measures each with a driven diameter dimension (d1 and d4,
//! both 25.7 mm, both circles driven by the same common diameter there);
//! Extrude2's distance d6 is `d1/2+3+d1`, 41.55 mm.
//!
//! What the formula fields show is read from two answers: the `parameters`
//! query names the common diameter beside d1 and d4 (and nothing beside the
//! parameters only calculated from d1), and `formula_help` inspects each d1
//! of d6's formula as one `name` token, the reference the fields look the
//! source up by (`app/framework/ParameterSuggest.hpp`, `inspectedName`). The
//! formula and its value stay as they are through saving and opening again.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FileFormat, Sha256};
use mitcad_model_api::DocumentApi;

/// The report's zip by its content id; None, and a note, when the
/// private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2286");
    let zip = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with("c72fc624"))
        });
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The design at `design` opened as the application opens it: the links
/// read again, then computed.
fn open(design: &Path) -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::load_design(design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    let messages = doc.update_links(design.parent()).unwrap();
    doc.recompute();
    (doc, messages)
}

/// The project of the zip unpacked into `dir` (its designs and its project
/// file, so that the link is read from the project): the design that links
/// the other one, opened, and its path.
fn reported(dir: &Path) -> Option<(Document<MockKernel>, Vec<String>, PathBuf)> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let mut design = None;
    for entry in archive.entries() {
        let relative = Path::new(&entry.name);
        if entry.name.ends_with('/')
            || relative
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let bytes = archive.read(entry).unwrap();
        let path = dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        if !entry.name.ends_with(".mitcad") {
            continue;
        }
        let stored: Value = serde_json::from_slice(&bytes).unwrap();
        let links = stored["components"]
            .as_array()
            .is_some_and(|list| list.iter().any(|c| c.get("link").is_some()));
        if links {
            design = Some(path);
        }
    }
    let design = design.unwrap_or_else(|| panic!("no linking design in {}", zip.display()));
    let (doc, messages) = open(&design);
    Some((doc, messages, design))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The `parameters` query's row of `name`.
fn row(parameters: &Value, name: &str) -> Value {
    parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}: {parameters}"))
        .clone()
}

/// The two driven dimensions name the common diameter; the parameters
/// calculated from d1 name nothing; d6 keeps its formula and 41.55 mm.
fn check_parameters(doc: &Document<MockKernel>) {
    let parameters = query(doc, json!({"query": "parameters"}));
    for name in ["d1", "d4"] {
        let measured = row(&parameters, name);
        assert_eq!(measured["kind"], "reference", "{measured}");
        assert_eq!(
            measured["source_parameter"], "Rør_Ydre_Diameter",
            "{measured}"
        );
        assert_eq!(measured["source_component"], "CommonThings", "{measured}");
        assert!(
            (measured["value"].as_f64().unwrap() - 25.7).abs() < 1e-6,
            "{measured}"
        );
    }
    for name in ["d2", "d5", "d3", "d6", "d18", "d20", "d21"] {
        let calculated = row(&parameters, name);
        assert!(calculated.get("source_parameter").is_none(), "{calculated}");
    }
    let distance = row(&parameters, "d6");
    assert_eq!(distance["expression"], "d1/2+3+d1", "{distance}");
    assert!(
        (distance["value"].as_f64().unwrap() - 41.55).abs() < 1e-6,
        "{distance}"
    );
}

/// `formula_help`'s selection at `cursor` of d6's formula, and the kind of
/// the token of exactly its range (none when no token has it).
fn inspected(doc: &Document<MockKernel>, cursor: usize) -> (Value, Option<String>) {
    let help = query(
        doc,
        json!({"query": "formula_help", "expression": "d1/2+3+d1", "cursor": cursor, "kind": "length"}),
    );
    let selection = help["selection"].clone();
    let kind = help["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["start"] == selection["start"] && t["end"] == selection["end"])
        .and_then(|t| t["kind"].as_str())
        .map(str::to_owned);
    (selection, kind)
}

#[test]
fn both_projections_name_the_common_diameter_and_each_reference_is_inspected_by_its_name() {
    let dir = unique_temp_dir("5898-reported");
    let Some((doc, messages, design)) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    assert!(
        messages.iter().all(|m| !m.contains("cannot read")),
        "{messages:?}"
    );
    check_parameters(&doc);

    // Each d1 of `d1/2+3+d1` is one name token, 25.7 mm; the 3 between them
    // is a number, no name.
    for (cursor, start, end) in [(0, 0, 2), (1, 0, 2), (8, 7, 9)] {
        let (selection, kind) = inspected(&doc, cursor);
        assert_eq!(selection["start"], start, "{selection}");
        assert_eq!(selection["end"], end, "{selection}");
        assert!(
            selection["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("25.7")),
            "{selection}"
        );
        assert!(selection.get("error").is_none(), "{selection}");
        assert_eq!(kind.as_deref(), Some("name"), "{selection}");
    }
    let (selection, kind) = inspected(&doc, 5);
    assert_ne!(kind.as_deref(), Some("name"), "{selection}");

    // Saved and opened again: the formula, its value and the names beside
    // the driven dimensions as before.
    doc.save_file(&design, FileFormat::Project).unwrap();
    let saved = std::fs::read_to_string(&design).unwrap();
    assert!(saved.contains("d1/2+3+d1"));
    let (reopened, messages) = open(&design);
    assert!(
        messages.iter().all(|m| !m.contains("cannot read")),
        "{messages:?}"
    );
    check_parameters(&reopened);
    remove_temp(&dir);
}
