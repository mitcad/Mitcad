// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #2080 (mitcad#5413;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2080`, the report's zip with content id
//! `0cbce39a`, when it is there): a component built in the root from the
//! sketches of a linked master sketch design (C1, placed once at O1).
//! Extrude1 (New Body) and Extrude2 (Intersect) of the linked Sketch1 and
//! Sketch2 make the root's Body1; both were saved with a dormant cut scope
//! whose context is `{C0, O1}`, an occurrence that places C1, not the
//! root, as Extrude and Revolve wrote the profile's occurrence beside the
//! feature's component.
//!
//! The panels now write the root's own empty path for such a profile
//! (`cmd::cutContextPath`, the unit test `cut_context`) and repair a
//! stored context when the editor opens (`cmd::repairCutContext`). With
//! that context an Extrude Cut of the linked Sketch3's two circles,
//! through all both ways, lists the root and cuts Body1; so does a Revolve
//! Cut of them; Extrude2 turned to Cut cuts too. The model's own check is
//! unchanged: the context written before is refused in words.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FeatureStatus, Sha256};
use mitcad_model_api::DocumentApi;

/// The report's zip by its content id; None, and a note, when the
/// private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2080");
    let zip = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .find(|p| {
            std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with("0cbce39a"))
        });
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The design of the zip that links the other one, unpacked into `dir`
/// with the linked design beside it and loaded with the mock kernel.
fn reported(dir: &Path) -> Option<Document<MockKernel>> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let mut design = None;
    for entry in archive.entries() {
        if !entry.name.ends_with(".mitcad") {
            continue;
        }
        let bytes = archive.read(entry).unwrap();
        let name = Path::new(&entry.name).file_name().unwrap().to_owned();
        let path = dir.join(&name);
        std::fs::write(&path, &bytes).unwrap();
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
    doc.recompute();
    Some(doc)
}

fn query(doc: &Document<MockKernel>, request: Value) -> Value {
    serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
}

/// The linked Sketch3's regions (its two circles), each seen at O1.
fn sketch3_profiles(doc: &Document<MockKernel>) -> Value {
    let regions = query(doc, json!({"query": "profiles", "sketch": "F6"}));
    let profiles: Vec<Value> = regions
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!({"sketch": "F6", "region": p["region"], "link": {"source": "O1"}}))
        .collect();
    assert_eq!(profiles.len(), 2, "Sketch3's regions: {regions}");
    Value::Array(profiles)
}

/// An automatic scope at `context`.
fn scope(occurrence: &str) -> Value {
    json!({"context": {"component": "C0", "occurrence": occurrence},
           "targets": {"type": "automatic", "excluded": [], "excluded_bodies": []}})
}

/// Body1, made by Extrude1 (F4).
fn body1() -> BodyUid {
    BodyUid::new(FeatureUid(4), 0)
}

fn is_cut(doc: &Document<MockKernel>) -> bool {
    doc.body_shape(body1())
        .is_some_and(|s| s.history.starts_with("cut("))
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    doc.status(uid)
        .and_then(FeatureStatus::error)
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn a_root_cut_from_a_linked_sketch_cuts_the_roots_body() {
    let dir = unique_temp_dir("5413-reported");
    let Some(mut doc) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    assert!(doc.body_shape(body1()).is_some(), "Body1 is built");
    assert!(!is_cut(&doc));
    let profiles = sketch3_profiles(&doc);
    let extrude = |occurrence: &str| {
        def(json!({"type": "extrude", "profiles": profiles,
                   "extent": {"type": "through_all", "both_sides": true},
                   "operation": "cut", "cut_scope": scope(occurrence)}))
    };

    // The context written before: refused by the model's check, in words.
    let old = doc.add_feature(&extrude("O1"), None).unwrap().uid;
    assert!(
        error(&doc, old).contains("no longer places component"),
        "{:?}",
        doc.status(old)
    );
    doc.undo();

    // The root's own path: Affected components lists the root, and the
    // cut goes through Body1.
    let report = doc.preview_add(&extrude(""), None).unwrap();
    assert_eq!(report.status, FeatureStatus::Ok);
    let targets = report
        .cut_targets
        .expect("the preview's Affected components");
    assert!(
        targets
            .rows
            .iter()
            .any(|r| r.component == ComponentUid::ROOT && r.checked),
        "{:?}",
        targets.rows
    );
    let cut = doc.add_feature(&extrude(""), None).unwrap().uid;
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    assert!(
        is_cut(&doc),
        "{:?}",
        doc.body_shape(body1()).map(|s| &s.history)
    );
    doc.undo();

    // A Revolve Cut of the same circles, a full turn about the x axis.
    let revolve = def(json!({"type": "revolve", "profiles": profiles, "axis": "x",
                             "extent": {"type": "full"}, "operation": "cut",
                             "cut_scope": scope("")}));
    let turned = doc.add_feature(&revolve, None).unwrap().uid;
    assert_eq!(doc.status(turned), Some(&FeatureStatus::Ok));
    assert!(
        is_cut(&doc),
        "{:?}",
        doc.body_shape(body1()).map(|s| &s.history)
    );
    remove_temp(&dir);
}

#[test]
fn the_reported_intersect_turned_to_cut_cuts_with_its_repaired_context() {
    let dir = unique_temp_dir("5413-reported-edit");
    let Some(mut doc) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let extrude2 = FeatureUid(5);
    let stored = query(&doc, json!({"query": "feature", "uid": "F5"}));
    let saved = stored["def"].clone();
    assert_eq!(saved["operation"], "intersect", "{stored}");
    assert_eq!(
        saved["cut_scope"]["context"],
        json!({"component": "C0", "occurrence": "O1"}),
        "{stored}"
    );
    // Turned to Cut as the panel writes it: without its participants, the
    // scope no longer waiting for a Cut.
    let as_cut = |occurrence: &str| {
        let mut value = saved.clone();
        value["operation"] = json!("cut");
        value.as_object_mut().unwrap().remove("participants");
        let mut cut_scope = value["cut_scope"].clone();
        cut_scope
            .as_object_mut()
            .unwrap()
            .remove("initialize_on_cut");
        cut_scope["context"]["occurrence"] = json!(occurrence);
        value["cut_scope"] = cut_scope;
        def(value)
    };
    // As stored: the model's check refuses it.
    doc.edit_feature(extrude2, &as_cut("O1")).unwrap();
    assert!(
        error(&doc, extrude2).contains("no longer places component"),
        "{:?}",
        doc.status(extrude2)
    );
    doc.undo();
    // Repaired to the root's path: Extrude2 cuts Body1.
    doc.edit_feature(extrude2, &as_cut("")).unwrap();
    assert_eq!(doc.status(extrude2), Some(&FeatureStatus::Ok));
    assert!(
        is_cut(&doc),
        "{:?}",
        doc.body_shape(body1()).map(|s| &s.history)
    );
    remove_temp(&dir);
}
