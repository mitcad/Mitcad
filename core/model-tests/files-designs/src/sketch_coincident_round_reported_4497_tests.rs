// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#1458 (mitcad#4497;
//! `MITCAD_MITCAD_REPORTED`/`github-1458`, the report's zip with content id
//! `2b818427`, when it is there): its one sketch has a set of circles about
//! a fixed centre, each the offset of the one inside it, and inside a
//! rounded outline a line held vertical (an offset's line whose top end
//! was dragged down from its source's end). Coincident of that top end and
//! the outermost circle of the set, which the line crosses above and below
//! the end's height, put the end at the far crossing: once the Coincident
//! held it, the solve started the end back on its source's end, halfway
//! between the crossings. Now it goes to the near crossing, every circle of
//! the set keeps its centre and size, and a recompute keeps it there.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

/// The sketch, the line's top end, the circle it is put on and the set of
/// circles, as the design names them.
const SKETCH: &str = "F48";
const END: &str = "p43";
const TARGET: &str = "c50";
const CIRCLES: [&str; 5] = ["c2", "c3", "c7", "c11", "c50"];

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-1458");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    zips.sort();
    let by_id = zips.iter().find(|zip| {
        let mut note = zip.as_os_str().to_owned();
        note.push(".md");
        std::fs::read_to_string(PathBuf::from(note))
            .is_ok_and(|text| text.contains("SHA-256 2b818427"))
    });
    let zip = by_id
        .cloned()
        .or_else(|| (zips.len() == 1).then(|| zips[0].clone()));
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The reporter's design unpacked into `dir` and loaded with the mock
/// kernel.
fn reported(dir: &Path) -> Option<Document<MockKernel>> {
    let zip = report_zip()?;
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
        &doc.query(&json!({"query": "sketch", "uid": SKETCH}).to_string())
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

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn at(s: &Value, point: &str) -> [f64; 2] {
    xy(&entity(s, point)["at"])
}

/// A circle's centre and radius.
fn circle(s: &Value, id: &str) -> ([f64; 2], f64) {
    let g = &entity(s, id)["geometry"];
    (xy(&g["center"]), g["radius"].as_f64().unwrap())
}

fn solves(s: &Value) {
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
}

#[test]
fn the_reported_line_end_goes_to_the_near_crossing_of_the_circle() {
    let dir = unique_temp_dir("coincident-round-4497");
    let Some(mut d) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let s = sketch(&d);
    solves(&s);
    let circles: Vec<([f64; 2], f64)> = CIRCLES.iter().map(|c| circle(&s, c)).collect();
    let start = at(&s, END);
    let (center, r) = circle(&s, TARGET);
    // The end stands below the circle's lower crossing with the line.
    let half = (r * r - (start[0] - center[0]).powi(2)).sqrt();
    let near_crossing = [start[0], center[1] - half];
    let far_crossing = [start[0], center[1] + half];
    assert!(start[1] < near_crossing[1], "{start:?} {near_crossing:?}");
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": SKETCH,
               "constraint": {"type": "coincident", "point": END, "entity": TARGET}}),
    );
    let check = |d: &Document<MockKernel>| {
        let s = sketch(d);
        solves(&s);
        let end = at(&s, END);
        assert!(
            dist(end, near_crossing) < TOL,
            "the end is at the near crossing {near_crossing:?}, not the far one \
             {far_crossing:?}: {end:?}"
        );
        for (id, (c, radius)) in CIRCLES.iter().zip(&circles) {
            let (c2, r2) = circle(&s, id);
            assert!(dist(c2, *c) < TOL, "{id} keeps its centre: {s}");
            assert!((r2 - radius).abs() < TOL, "{id} keeps its size: {s}");
        }
    };
    check(&d);
    command(&mut d, json!({"cmd": "recompute"}));
    check(&d);
    remove_temp(&dir);
}
