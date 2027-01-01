// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #2862 (mitcad#8174;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2862`, the report's zip with content id
//! `0bb6867e`, when it is there): the four inside corners of the mirrored
//! tabs of Sketch2 (F3). The upper two are shared ends (p92, p72); at the
//! lower two Mirror and Trim left two ends 0.0003 mm apart, one held on the
//! other's line (p101 beside p89, p103 beside p69).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, Sha256};
use mitcad_model_api::DocumentApi;

/// The report's zip by its content id; None, and a note, when the private
/// test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2862");
    let zip = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with("0bb6867e"))
        });
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The design of the zip, unpacked into `dir` and loaded with the mock
/// kernel.
fn load(zip: &Path, dir: &Path) -> Document<MockKernel> {
    let archive = mitcad_zip::Archive::open(zip).unwrap();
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
    doc
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    let s: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F3"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(s["error"].is_null(), "{}", s["error"]);
    s
}

fn items<'a>(s: &'a Value, list: &str, kind: &str) -> Vec<&'a Value> {
    s[list]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .collect()
}

fn ids(s: &Value, list: &str) -> Vec<Value> {
    let list = s[list].as_array().unwrap();
    list.iter().map(|e| e["id"].clone()).collect()
}

fn close(a: &Value, b: &Value) -> bool {
    (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-6
}

/// Every dimension of `before` is there with the size it had, every mirror
/// relationship too, the holes are as large as they were, and every point
/// (the outline's and the holes' centres) is at most `slide` mm from where
/// it was.
fn assert_kept(before: &Value, after: &Value, slide: f64, picked: &Value) {
    for old in before["dimensions"].as_array().unwrap() {
        let now = after["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == old["id"])
            .unwrap_or_else(|| panic!("{picked}: {old} is gone"));
        assert!(
            close(&old["measured"], &now["measured"]),
            "{picked}: {old} became {now}"
        );
    }
    assert_eq!(
        items(after, "constraints", "symmetric").len(),
        items(before, "constraints", "symmetric").len(),
        "{picked}"
    );
    let holes = items(after, "entities", "circle");
    for hole in items(before, "entities", "circle") {
        let now = holes
            .iter()
            .find(|c| c["id"] == hole["id"])
            .unwrap_or_else(|| panic!("{picked}: {hole} is gone"));
        assert!(
            close(&hole["geometry"]["radius"], &now["geometry"]["radius"]),
            "{picked}: {hole} became {now}"
        );
    }
    let points = items(after, "entities", "point");
    let at = |p: &Value, k: usize| p["at"][k].as_f64().unwrap();
    let mut moved = Vec::new();
    for old in items(before, "entities", "point") {
        let now = points
            .iter()
            .find(|p| p["id"] == old["id"])
            .unwrap_or_else(|| panic!("{picked}: {old} is gone"));
        let by = (at(now, 0) - at(old, 0)).hypot(at(now, 1) - at(old, 1));
        if by > slide {
            moved.push(format!("{} by {by:.3e}", old["id"]));
        }
    }
    assert!(
        moved.is_empty(),
        "{picked}: moved more than {slide} mm: {}",
        moved.join(", ")
    );
}

/// The `made` arcs have the radius `r`.
fn assert_radius(s: &Value, made: &Value, r: f64, picked: &Value) {
    let arcs = items(s, "entities", "arc");
    for id in made.as_array().unwrap() {
        let arc = arcs
            .iter()
            .find(|a| a["id"] == *id)
            .unwrap_or_else(|| panic!("{picked}: no arc {id}"));
        assert!(
            close(&arc["geometry"]["radius"], &json!(r)),
            "{picked}: {arc}"
        );
    }
}

#[test]
fn the_reported_tab_corners_are_rounded_by_points_or_lines() {
    let Some(zip) = report_zip() else {
        return;
    };
    let dir = unique_temp_dir("8174-reported");
    let mut d = load(&zip, &dir);
    let before = sketch(&d);
    let eight = json!({"curves": ["c100", "c88", "c26", "c67", "c28", "c87", "c102", "c65"]});
    for (picked, corners) in [
        (json!({"points": ["p92", "p72", "p101", "p103"]}), 4),
        (json!({"points": ["p92", "p72", "p89", "p69"]}), 4),
        (eight, 4),
        (json!({"points": ["p101"]}), 1),
        (json!({"points": ["p69"]}), 1),
        (json!({"curves": ["c28", "c87"]}), 1),
        (json!({"a": "c65", "b": "c102"}), 1),
        (
            json!({"curves": ["c102", "c65"], "points": ["p103", "p69"]}),
            1,
        ),
    ] {
        let mut fillet = json!({"cmd": "sketch.fillet", "sketch": "F3", "radius": 2});
        for (key, value) in picked.as_object().unwrap() {
            fillet[key] = value.clone();
        }
        let result = command(&mut d, fillet);
        let made = &result["made"];
        assert_eq!(made.as_array().unwrap().len(), corners, "{result}");
        let s = sketch(&d);
        assert_radius(&s, made, 2.0, &picked);
        assert_kept(&before, &s, 1e-6, &picked);
        for (list, kind, more) in [
            ("constraints", "tangent", 2 * corners),
            ("constraints", "equal", corners - 1),
            ("dimensions", "radius", 1),
        ] {
            assert_eq!(
                items(&s, list, kind).len(),
                items(&before, list, kind).len() + more,
                "{picked}: {kind}"
            );
        }
        command(
            &mut d,
            json!({"cmd": "set_parameter", "name": result["parameters"][0], "value": 1.5}),
        );
        let s = sketch(&d);
        assert_radius(&s, made, 1.5, &picked);
        // The outline has no dimension to fixed geometry (8 degrees of
        // freedom): the solve shares the change among all that is free, and
        // the holes go along. Measured (W-693): the holes by up to 0.08 mm,
        // the outline by up to 0.13 mm. More is a jump to look into, not a
        // reason for a wider limit.
        assert_kept(&before, &s, 0.15, &picked);
        // One step back for the radius, one for all the arcs.
        command(&mut d, json!({"cmd": "undo"}));
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        for list in ["entities", "constraints", "dimensions"] {
            assert_eq!(ids(&s, list), ids(&before, list), "{picked}");
        }
    }
    remove_temp(&dir);
}
