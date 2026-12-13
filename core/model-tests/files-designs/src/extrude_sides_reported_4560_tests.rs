// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #1790 (mitcad#4560;
//! `MITCAD_MITCAD_REPORTED`/`cloud-1790`, the report's zip with content id
//! `bb5ceeea`, when it is there): a square extruded by Extrude1 and a
//! second Extrude of that extrusion's cap, with a profile offset, joined.
//! The reporter built the second Extrude while Extrude1 had one side, on
//! its far cap, then gave Extrude1 a second side; the design was saved
//! after that edit, with the second Extrude on side two's cap.
//!
//! The test goes the reporter's way: Extrude1 back to one side and the
//! second Extrude on its far cap, as the reporter built it; then Extrude1
//! to Two Sides with the design's distances: the second Extrude stays on
//! the cap at the end of side one (`start`), and back on one side on the
//! far cap (`end`) again, every feature computing without a warning.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FeatureStatus};

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-1790");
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
            .is_ok_and(|text| text.contains("SHA-256 bb5ceeea"))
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
/// kernel, and the design file as it is stored.
fn reported(dir: &Path) -> Option<(Document<MockKernel>, Value)> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let bytes = archive.read(entry).unwrap();
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    Some((doc, stored))
}

/// The stored feature of `uid`.
fn stored_feature<'a>(stored: &'a Value, uid: &str) -> &'a Value {
    stored["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .unwrap_or_else(|| panic!("no {uid} in the design"))
}

/// The face the second Extrude is made of, as it names it.
fn second_face(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let feature = stored_feature(&file, &uid.to_string());
    feature["profile_face"]["face"].as_str().unwrap().to_owned()
}

fn all_ok(doc: &Document<MockKernel>) {
    for entry in doc.features() {
        assert_eq!(
            doc.status(entry.uid).cloned(),
            Some(FeatureStatus::Ok),
            "{}",
            entry.name
        );
    }
}

#[test]
fn the_reported_second_extrude_stays_on_its_cap_when_the_first_gets_two_sides() {
    let dir = unique_temp_dir("extrude-sides-4560");
    let Some((mut doc, stored)) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    // The design's two extrudes: the first of a sketch profile, the second
    // of the first one's cap.
    let first = stored_feature(&stored, "F2");
    let second = stored_feature(&stored, "F3");
    assert_eq!(first["extent"]["type"], "two_sides", "{first}");
    let region = first["profiles"][0]["region"].as_str().unwrap().to_owned();
    let (far, start) = (format!("F2:end({region})"), format!("F2:start({region})"));
    assert_eq!(second["profile_face"]["face"], far.as_str(), "{second}");
    let (first_uid, second_uid) = (FeatureUid(2), FeatureUid(3));
    let side = |d: f64| json!({"type": "distance", "distance": d});
    let first_with = |extent: Value| {
        json!({"type": "extrude", "profiles": first["profiles"], "extent": extent,
               "operation": "new_body"})
    };
    let one_side = first_with(side(25.0));
    let two_sides = first_with(json!({"type": "two_sides", "signed": true,
                                      "side1": side(25.0), "side2": side(20.0)}));

    // As the reporter built it: Extrude1 with one side, the second Extrude
    // on its far cap.
    doc.edit_feature(first_uid, &def(one_side.clone())).unwrap();
    let built = json!({"type": "extrude", "extent": side(20.0), "operation": "join",
                       "participants": second["participants"],
                       "profile_face": {"body": second["profile_face"]["body"], "face": far},
                       "profile_offset": {"distance": 2.0, "inward": true}});
    doc.edit_feature(second_uid, &def(built)).unwrap();
    assert_eq!(second_face(&doc, second_uid), far);
    all_ok(&doc);

    // The reporter's edit: Two Sides. The second Extrude stays on the cap
    // at the end of side one, which is `start` now.
    doc.edit_feature(first_uid, &def(two_sides)).unwrap();
    assert_eq!(second_face(&doc, second_uid), start);
    all_ok(&doc);

    // Back to one side: on the far cap again.
    doc.edit_feature(first_uid, &def(one_side)).unwrap();
    assert_eq!(second_face(&doc, second_uid), far);
    all_ok(&doc);
    remove_temp(&dir);
}
