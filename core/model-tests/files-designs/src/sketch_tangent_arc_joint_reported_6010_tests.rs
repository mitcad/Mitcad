// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #2323 (mitcad#6010;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2323`, when it is there, the archive
//! found by its content id): a sketch whose point p3 is the start of the
//! arc c1 and the end of the arc c5, which continues c1 smoothly there
//! (three more arcs start at p3 tangent to c1). A Tangent Arc from p3
//! always continued c1, the first curve in the sketch, so one ended to
//! the left of p3 looped nearly a full turn round. `sketch.arc` without
//! `curve` now continues c5 for an end to the left, a short arc tangent
//! to c5, and still c1 for an end to the right.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, Sha256};
use mitcad_model_api::DocumentApi;

/// The first 8 hex digits of the SHA-256 of the report's archive.
const ARCHIVE: &str = "8f5e05d7";
/// The joint, the arc that starts there and the arc that ends there, as
/// the design names them.
const JOINT: &str = "p3";
const STARTS: &str = "c1";
const ENDS: &str = "c5";

/// The reporter's design unpacked from its archive into `dir` and loaded
/// with the mock kernel; None, and a note, when the private test files are
/// not here.
fn reported(dir: &Path) -> Option<Document<MockKernel>> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2323");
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

fn at(s: &Value, id: &str) -> [f64; 2] {
    let v = &entity(s, id)["at"];
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// The unit direction the arc `arc` runs into itself from its end `from`.
fn into_arc(s: &Value, arc: &str, from: &str) -> [f64; 2] {
    let e = entity(s, arc);
    let c = at(s, e["center"].as_str().unwrap());
    let p = at(s, from);
    let r = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
    let t = [-(p[1] - c[1]) / r, (p[0] - c[0]) / r];
    if e["start"] == from {
        t
    } else {
        assert_eq!(e["end"], from, "{arc} does not end at {from}: {e}");
        [-t[0], -t[1]]
    }
}

/// The counter-clockwise sweep of the arc `id`, degrees.
fn sweep_of(s: &Value, id: &str) -> f64 {
    let geometry = &entity(s, id)["geometry"];
    let (start, end) = (
        geometry["start_angle"].as_f64().unwrap(),
        geometry["end_angle"].as_f64().unwrap(),
    );
    (end - start).rem_euclid(std::f64::consts::TAU).to_degrees()
}

fn tangent_between(s: &Value, a: &str, b: &str) -> bool {
    s["constraints"].as_array().unwrap().iter().any(|c| {
        c["type"] == "tangent" && ((c["a"] == a && c["b"] == b) || (c["a"] == b && c["b"] == a))
    })
}

fn same_way(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-5
}

/// A Tangent Arc from the joint to `end` as the tool sends it without a
/// curve; the arc, the sketch after it, and the arc's way out of the joint.
fn tangent_arc(doc: &mut Document<MockKernel>, end: [f64; 2]) -> (String, Value, [f64; 2]) {
    let made = command(
        doc,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": JOINT, "end": end}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(doc);
    let way = into_arc(&s, &arc, JOINT);
    (arc, s, way)
}

#[test]
fn a_tangent_arc_from_the_reported_joint_continues_the_arc_on_its_side() {
    let dir = unique_temp_dir("mitcad-tangent-arc-joint-6010");
    let Some(mut doc) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let s = sketch(&doc);
    let joint = at(&s, JOINT);
    // c5 goes on past the joint up and to the left, c1 down and to the
    // right (both ways out of the joint, the way the curve would continue).
    let past_c5 = {
        let t = into_arc(&s, ENDS, JOINT);
        [-t[0], -t[1]]
    };
    let past_c1 = {
        let t = into_arc(&s, STARTS, JOINT);
        [-t[0], -t[1]]
    };
    assert!(past_c5[0] < 0.0 && past_c5[1] > 0.0, "{past_c5:?}");
    assert!(past_c1[0] > 0.0 && past_c1[1] < 0.0, "{past_c1:?}");

    // Ended to the left, below the joint's height: along c5, a short arc
    // (it swept nearly a full turn from c1's side before).
    for end in [
        [joint[0] - 55.0, joint[1] - 20.0],
        [joint[0] - 35.0, joint[1] + 25.0],
    ] {
        let (arc, s, way) = tangent_arc(&mut doc, end);
        assert!(
            same_way(way, past_c5),
            "to {end:?}: leaves {way:?}, c5 {past_c5:?}"
        );
        assert!(tangent_between(&s, &arc, ENDS), "{}", s["constraints"]);
        assert!(!tangent_between(&s, &arc, STARTS), "{}", s["constraints"]);
        let sweep = sweep_of(&s, &arc);
        assert!(sweep < 90.0, "to {end:?}: sweeps {sweep} degrees");
    }
    // Ended to the right: along c1, as before.
    let end = [joint[0] + 35.0, joint[1] - 20.0];
    let (arc, s, way) = tangent_arc(&mut doc, end);
    assert!(
        same_way(way, past_c1),
        "to {end:?}: leaves {way:?}, c1 {past_c1:?}"
    );
    assert!(tangent_between(&s, &arc, STARTS), "{}", s["constraints"]);
    let sweep = sweep_of(&s, &arc);
    assert!(sweep < 90.0, "to {end:?}: sweeps {sweep} degrees");
    remove_temp(&dir);
}
