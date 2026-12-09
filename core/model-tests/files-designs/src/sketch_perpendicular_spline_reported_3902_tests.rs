// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#1344 (mitcad#3902;
//! `MITCAD_MITCAD_REPORTED`/`github-1344`, when it is there, the archive
//! found by its content id): a fit point spline through five points and a
//! line whose start a Coincident holds on the spline between two fit
//! points. Perpendicular of the line and the spline, which was refused, is
//! added: the line is at right angles to the spline's tangent at its start,
//! also after a fit point is dragged and after the design is saved and
//! opened; removing it keeps the Coincident and adds or leaves nothing.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, Sha256};
use mitcad_model_api::DocumentApi;

/// The first 8 hex digits of the SHA-256 of the report's archive.
const ARCHIVE: &str = "b69e2310";
/// The spline, the line, the line's start and the Coincident holding it,
/// as the design names them.
const SPLINE: &str = "c1";
const LINE: &str = "c7";
const START: &str = "p8";
const HELD: &str = "k1";
/// A fit point on the far side of the contact.
const FIT: &str = "p5";

/// The reporter's design unpacked from its archive into `dir` and loaded
/// with the mock kernel; None, and a note, when the private test files are
/// not here.
fn reported(dir: &Path) -> Option<Document<MockKernel>> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-1344");
    let Ok(listing) = std::fs::read_dir(&folder) else {
        eprintln!("skipped: {} is not here", folder.display());
        return None;
    };
    let zip = listing
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|bytes| Sha256::of(&bytes).to_string().starts_with(ARCHIVE))
        });
    let Some(zip) = zip else {
        eprintln!("skipped: no archive {ARCHIVE} in {}", folder.display());
        return None;
    };
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let bytes = archive.read(entry).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// The spline as geometry.
fn spline(s: &Value) -> Curve2 {
    let g = &entity(s, SPLINE)["geometry"];
    let f = |v: &Value| v.as_f64().unwrap();
    Curve2::Nurbs(Nurbs {
        degree: g["degree"].as_u64().unwrap() as usize,
        control: g["control"].as_array().unwrap().iter().map(xy).collect(),
        weights: g["weights"].as_array().unwrap().iter().map(f).collect(),
        knots: g["knots"].as_array().unwrap().iter().map(f).collect(),
    })
}

/// The ids of the sketch's constraints of a type.
fn constraints(s: &Value, kind: &str) -> Vec<String> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == kind)
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Solved without a conflict, the line's start on the spline and the line
/// at right angles to the spline's tangent there.
fn across(s: &Value) {
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{s}"
    );
    let g = &entity(s, LINE)["geometry"];
    let (a, b) = (xy(&g["start"]), xy(&g["end"]));
    let c = spline(s);
    let (t, gap) = c.closest(a);
    assert!(gap < 1e-7, "the start is {gap} off the spline: {s}");
    let d = c.eval(t)[1];
    let u = [b[0] - a[0], b[1] - a[1]];
    let cos = (u[0] * d[0] + u[1] * d[1]) / (u[0].hypot(u[1]) * d[0].hypot(d[1]));
    assert!(cos.abs() < 1e-7, "cos {cos}: {s}");
}

#[test]
fn the_reported_line_takes_perpendicular_to_the_fit_point_spline() {
    let dir = unique_temp_dir("perpendicular-spline-3902");
    let Some(mut d) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let before = sketch(&d);
    assert_eq!(entity(&before, SPLINE)["type"], "fitted_spline", "{before}");
    assert_eq!(entity(&before, LINE)["start"], START, "{before}");
    assert_eq!(constraints(&before, "coincident"), vec![HELD], "{before}");
    let entities = before["entities"].as_array().unwrap().len();

    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "perpendicular", "a": LINE, "b": SPLINE}}),
    );
    let s = sketch(&d);
    across(&s);
    let made = constraints(&s, "perpendicular");
    assert_eq!(made.len(), 1, "{s}");
    assert_eq!(s["entities"].as_array().unwrap().len(), entities, "{s}");

    // The spline is edited: the line keeps to its tangent at the contact.
    let to = xy(&entity(&s, FIT)["at"]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": FIT,
               "to": [to[0] - 1.0, to[1] + 1.5]}),
    );
    across(&sketch(&d));

    // Saved and opened.
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    let again = sketch(&loaded);
    assert_eq!(constraints(&again, "perpendicular"), made, "{again}");
    across(&again);

    // Removed: the Coincident stays, and nothing else changes in number.
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [made[0]]}),
    );
    let removed = sketch(&d);
    assert!(
        constraints(&removed, "perpendicular").is_empty(),
        "{removed}"
    );
    assert_eq!(constraints(&removed, "coincident"), vec![HELD], "{removed}");
    assert_eq!(
        removed["entities"].as_array().unwrap().len(),
        entities,
        "{removed}"
    );
    remove_temp(&dir);
}
