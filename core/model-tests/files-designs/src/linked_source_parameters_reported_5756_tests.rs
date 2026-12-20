// SPDX-License-Identifier: MIT
//! The reporter's project of cloud report #2206 (mitcad#5756;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2206`, the report's zip with content id
//! `b23338f9`, when it is there): a part that links a design of common
//! parameters for its sketches, projects a circle of each of its two
//! sketches with Projection Link on and measures each with a driven
//! diameter dimension (d1 and d4, both 30 mm). Both circles are driven by
//! the same common diameter there.
//!
//! Opened as the application opens it (the links read again), the
//! `parameters` query names that common diameter and the linked component
//! beside d1 and d4, and nothing beside d2 and d5 (formulas of d1) and d3
//! (the extrusion's distance); the local names, expressions and values stay
//! as they were.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, Sha256};
use mitcad_model_api::DocumentApi;

/// The report's zip by its content id; None, and a note, when the
/// private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2206");
    let zip = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with("b23338f9"))
        });
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The project of the zip unpacked into `dir` (its designs and its project
/// file, so that the link is read from the project), and the design that
/// links the other one opened as the application opens it.
fn reported(dir: &Path) -> Option<(Document<MockKernel>, Vec<String>)> {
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
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    let messages = doc.update_links(design.parent()).unwrap();
    doc.recompute();
    Some((doc, messages))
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

#[test]
fn driven_dimensions_of_the_linked_circles_name_the_common_diameter() {
    let dir = unique_temp_dir("5756-reported");
    let Some((doc, messages)) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    assert!(
        messages.iter().all(|m| !m.contains("cannot read")),
        "{messages:?}"
    );
    let parameters: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parameters"}).to_string())
            .unwrap(),
    )
    .unwrap();
    for name in ["d1", "d4"] {
        let measured = row(&parameters, name);
        assert_eq!(measured["kind"], "reference", "{measured}");
        assert_eq!(
            measured["source_parameter"], "Rør_Ydre_Diameter",
            "{measured}"
        );
        assert_eq!(measured["source_component"], "CommonThings", "{measured}");
        // Its own name, value and comment as before.
        assert_eq!(measured["name"], name);
        assert!((measured["value"].as_f64().unwrap() - 30.0).abs() < 1e-6);
        assert!(
            measured["comment"]
                .as_str()
                .is_some_and(|c| c.ends_with("diameter (driven)")),
            "{measured}"
        );
    }
    for (name, expression) in [("d2", "d1+8"), ("d5", "d1+8"), ("d3", "d1*3+6")] {
        let other = row(&parameters, name);
        assert!(other.get("source_parameter").is_none(), "{other}");
        assert_eq!(other["expression"], expression, "{other}");
    }
    remove_temp(&dir);
}
