// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#570 (mitcad#2277;
//! `MITCAD_MITCAD_REPORTED`/`github-570`, when it is there): an open chain
//! of three tangent arcs ending on the y axis at a point a horizontal line
//! leaves. The tangent of the last arc with the line and the line's
//! Horizontal together put that arc's centre on the axis; each takes one
//! degree of freedom away, so neither is redundant.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

/// The reporter's design in the report's zip `name`, unpacked into `dir`
/// and loaded with the mock kernel; None, and a note, when the private test
/// files are not here.
fn reported(dir: &Path, name: &str) -> Option<Document<MockKernel>> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let zip = PathBuf::from(root).join("github-570").join(name);
    if !zip.is_file() {
        eprintln!("skipped: {} is not here", zip.display());
        return None;
    }
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let design = dir.join("design.mitcad");
    std::fs::write(&design, archive.read(entry).unwrap()).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    Some(doc)
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn the_reported_tangent_and_horizontal_on_the_axis_are_not_redundant() {
    let dir = unique_temp_dir("2277-reported-chain");
    let Some(d) = reported(&dir, "Horse Shoe GH Example.zip") else {
        remove_temp(&dir);
        return;
    };
    // Sketch1 (F6): arc c17 ends at p9 on the y axis, where line c19
    // leaves it; k6 is their tangent, k5 the line's Horizontal.
    let s = sketch(&d, "F6");
    assert!(s["error"].is_null(), "{s}");
    let redundant = strings(&s["redundant"]);
    assert!(
        !redundant.iter().any(|k| k == "k5" || k == "k6"),
        "{redundant:?}: {s}"
    );
    let dof = s["dof"].as_u64().unwrap();
    // Without either, the arc's centre leaves the axis: one more degree of
    // freedom.
    for k in ["k5", "k6"] {
        let Some(mut d) = reported(&dir, "Horse Shoe GH Example.zip") else {
            unreachable!("loaded above");
        };
        command(
            &mut d,
            json!({"cmd": "sketch.remove", "sketch": "F6", "items": [k]}),
        );
        let s = sketch(&d, "F6");
        assert!(s["error"].is_null(), "{s}");
        assert_eq!(s["dof"].as_u64().unwrap(), dof + 1, "without {k}: {s}");
    }
    remove_temp(&dir);
}
