// SPDX-License-Identifier: MIT
//! The reporter's ellipse of GitHub mitcad/Mitcad#1348 (mitcad#3899;
//! `MITCAD_MITCAD_REPORTED`/`github-1348`, the report's zip with content id
//! `f8b0bf0a`, when it is there): in its second sketch an ellipse's centre
//! lies on the sketch's level axis, its major point on a projected point and
//! a second projected point on the far end of its major axis, about
//! 21.5 mm from the centre; a minor radius dimension drives 30 mm, more
//! than the major radius. The ellipse solves, shows and closes one profile
//! at that value and when the dimension goes below and above the major
//! radius; with the dimension removed (one degree of freedom left) a drag
//! of its rim changes the minor radius and nothing else, in one undo step;
//! with the dimension driving, the drag changes nothing and adds nothing.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

/// The sketch, its ellipse, the ellipse's centre and major point and its
/// minor radius dimension, as the design names them.
const SKETCH: &str = "F4";
const ELLIPSE: &str = "c3";
const CENTER: &str = "p4";
const MAJOR: &str = "p5";
const MINOR: &str = "k5";

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-1348");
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
            .is_ok_and(|text| text.contains("SHA-256 f8b0bf0a"))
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

/// The ellipse as solved: its centre, the distance from it to the major
/// point and its minor radius; the sketch solves without a conflict and
/// shows the ellipse.
fn ellipse(s: &Value) -> ([f64; 2], f64, f64) {
    assert!(s["error"].is_null(), "{s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{s}"
    );
    let geometry = &entity(s, ELLIPSE)["geometry"];
    assert!(geometry.is_object(), "the ellipse is not shown: {s}");
    let center = xy(&entity(s, CENTER)["at"]);
    let major = dist(center, xy(&entity(s, MAJOR)["at"]));
    (center, major, geometry["minor_radius"].as_f64().unwrap())
}

/// The sketch's one profile, the ellipse's whole area.
fn one_profile(doc: &Document<MockKernel>, major: f64, minor: f64) {
    let found: Value = serde_json::from_str(
        &doc.query(&json!({"query": "profiles", "sketch": SKETCH, "measures": true}).to_string())
            .unwrap(),
    )
    .unwrap();
    let regions = found.as_array().unwrap();
    assert_eq!(regions.len(), 1, "{found}");
    let area = regions[0]["area"].as_f64().unwrap();
    let whole = std::f64::consts::PI * major * minor;
    assert!((area - whole).abs() <= 1e-4 * whole, "{area} {whole}");
}

fn counts(s: &Value) -> (usize, usize, usize) {
    let n = |key: &str| s[key].as_array().map_or(0, Vec::len);
    (n("entities"), n("constraints"), n("dimensions"))
}

fn drag(doc: &mut Document<MockKernel>, from: [f64; 2], to: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": SKETCH, "entity": ELLIPSE,
               "from": from, "to": to}),
    );
}

#[test]
fn the_reported_ellipse_takes_its_minor_radius_from_a_rim_drag() {
    let dir = unique_temp_dir("3899-ellipse-rim");
    let Some(mut doc) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    // As stored: 30 mm, more than the major radius, solved and shown.
    let s = sketch(&doc);
    let (center, major, minor) = ellipse(&s);
    assert!((minor - 30.0).abs() <= 1e-9, "{minor}");
    assert!(major > 21.0 && major < 22.0, "{major}");
    assert_eq!(s["dof"], 0, "{s}");
    one_profile(&doc, major, minor);
    // The dimension below and above the major radius.
    for value in [15.0, 40.0] {
        command(
            &mut doc,
            json!({"cmd": "sketch.set_dimension", "sketch": SKETCH, "dimension": MINOR,
                   "value": value}),
        );
        let s = sketch(&doc);
        let (_, now, minor) = ellipse(&s);
        assert!((minor - value).abs() <= 1e-6, "{minor}");
        assert!((now - major).abs() <= 1e-6, "{now}");
        one_profile(&doc, major, minor);
    }
    // Removed, as the reporter had it: one degree of freedom, the minor
    // radius.
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": SKETCH, "items": [MINOR]}),
    );
    let s = sketch(&doc);
    assert_eq!(s["dof"], 1, "{s}");
    let made = counts(&s);
    // The top of the rim up by 5 mm: the minor radius follows.
    let top = |r: f64| [center[0], center[1] + r];
    drag(&mut doc, top(40.0), top(45.0));
    let s = sketch(&doc);
    let (now, big, minor) = ellipse(&s);
    assert!((minor - 45.0).abs() <= 1e-6, "{minor}");
    assert!(dist(now, center) <= 1e-6 && (big - major).abs() <= 1e-6);
    // Down past the major radius: the radii cross back.
    drag(&mut doc, top(45.0), top(12.0));
    let s = sketch(&doc);
    let (now, big, minor) = ellipse(&s);
    assert!((minor - 12.0).abs() <= 1e-6, "{minor}");
    assert!(dist(now, center) <= 1e-6 && (big - major).abs() <= 1e-6);
    one_profile(&doc, major, minor);
    assert_eq!(s["dof"], 1, "{s}");
    assert_eq!(counts(&s), made);
    // One undo takes back one drag.
    command(&mut doc, json!({"cmd": "undo"}));
    let (_, _, minor) = ellipse(&sketch(&doc));
    assert!((minor - 45.0).abs() <= 1e-6, "{minor}");
    remove_temp(&dir);
}

#[test]
fn the_reported_minor_radius_dimension_holds_the_rim() {
    let dir = unique_temp_dir("3899-ellipse-rim-held");
    let Some(mut doc) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let s = sketch(&doc);
    let (center, major, _) = ellipse(&s);
    let made = counts(&s);
    drag(
        &mut doc,
        [center[0], center[1] + 30.0],
        [center[0], center[1] + 36.0],
    );
    let s = sketch(&doc);
    let (now, big, minor) = ellipse(&s);
    assert!((minor - 30.0).abs() <= 1e-9, "{minor}");
    assert!(dist(now, center) <= 1e-6 && (big - major).abs() <= 1e-6);
    assert_eq!(counts(&s), made);
    remove_temp(&dir);
}
