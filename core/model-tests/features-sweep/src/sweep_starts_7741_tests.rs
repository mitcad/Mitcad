// SPDX-License-Identifier: MIT
//! Sweeps of a design saved before MitCad 0.97 keep the faces their sides had
//! round a closed path (mitcad#7741), with the mock kernel: which ones are
//! asked of the kernel so, by the program that saved the file and by the list
//! the file has since; after an edit, a preview, a save and beside new ones.
//! The faces themselves are the kernel's: geometry.swept_ring_ball and
//! cli.revolve_join_swept_ring_reported.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const LIST: &str = "sweeps_with_older_start";

fn command(doc: &mut Document<MockKernel>, value: &Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

/// A path along X (F3, c1) and a circle about its start on YZ (F4, c1).
fn with_path() -> Document<MockKernel> {
    let mut doc = block().doc;
    for step in [
        json!({"cmd": "sketch.create", "plane": "xy"}),
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [0, 0], "end": [40, 0]}),
        json!({"cmd": "sketch.create", "plane": "yz"}),
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 10}),
    ] {
        command(&mut doc, &step);
    }
    doc
}

fn sweep(extra: &Value) -> Value {
    let mut value = json!({"type": "sweep", "profiles": [{"sketch": "F4", "region": "r{c1}"}],
        "path": {"sketch": "F3", "curves": ["c1"]}, "operation": "new_body"});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

fn add(doc: &mut Document<MockKernel>, extra: &Value) -> FeatureUid {
    doc.add_feature(&def(sweep(extra)), None).unwrap().uid
}

/// Whether the kernel was last asked for the sweep as before 0.97.
fn older(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    let specs = doc.kernel().specs.borrow();
    let asked = specs
        .iter()
        .rfind(|spec| spec.starts_with(&format!("sweep {uid} ")))
        .unwrap_or_else(|| panic!("{uid} was not asked for: {specs:?}"));
    asked.ends_with(" with its older start")
}

fn open(file: &Value) -> Document<MockKernel> {
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

fn saved(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.to_json()).unwrap()
}

fn stamp(version: &str) -> Value {
    json!({"last_saved": "2026-12-22T15:00:28Z", "last_saved_with": version})
}

/// The design's file as a program before the list wrote it.
fn file_before(doc: &Document<MockKernel>, statistics: &Value) -> Value {
    let mut file = saved(doc);
    file["statistics"] = statistics.clone();
    file.as_object_mut().unwrap().remove(LIST);
    file
}

#[test]
fn an_older_designs_sweeps_keep_their_faces_beside_new_ones() {
    let mut made = with_path();
    assert_eq!(saved(&made).get(LIST), None);
    let alone = add(&mut made, &json!({}));
    let joined = add(&mut made, &json!({"operation": "join"}));
    assert!(!older(&made, alone) && !older(&made, joined), "made now");
    assert_eq!(saved(&made)[LIST], json!([]));

    let mut doc = open(&file_before(&made, &stamp("MitCad 0.96.0")));
    assert!(older(&doc, alone) && older(&doc, joined));
    // An edit that says nothing of it keeps it, also in its preview.
    let edit = def(sweep(&json!({"flip": true})));
    doc.preview_edit(alone, &edit).unwrap();
    assert!(older(&doc, alone), "previewed");
    doc.clear_preview();
    doc.edit_feature(alone, &edit).unwrap();
    assert!(older(&doc, alone), "edited");

    // A sweep added now has one face to a side, also in the next file, which
    // another program stamps or none.
    let new = add(&mut doc, &json!({}));
    let listed = saved(&doc);
    assert_eq!(listed[LIST], json!([alone, joined]));
    // The mark is in the list alone.
    assert!(!listed["features"].to_string().contains("older_start"));
    for statistics in [stamp("MitCad 0.96.0"), stamp("MitCad 0.99.0"), json!({})] {
        let mut file = listed.clone();
        file["statistics"] = statistics;
        let again = open(&file);
        assert!(older(&again, alone) && older(&again, joined));
        assert!(!older(&again, new));
        assert_eq!(saved(&again)[LIST], json!([alone, joined]));
    }

    // Said to be off, it is.
    doc.edit_feature(alone, &def(sweep(&json!({"older_start": false}))))
        .unwrap();
    assert!(!older(&doc, alone));
    assert_eq!(saved(&doc)[LIST], json!([joined]));
}

/// A design saved by 0.97 or later, or by a program that does not say which,
/// opens with its sweeps as new ones are; so does one whose stamp is older
/// than the program that last wrote it.
#[test]
fn a_later_designs_sweeps_have_one_face_to_a_side() {
    let mut made = with_path();
    let uid = add(&mut made, &json!({}));
    for statistics in [stamp("MitCad 0.97.0"), stamp("MitCad 0.98.0"), json!({})] {
        let doc = open(&file_before(&made, &statistics));
        assert!(!older(&doc, uid), "{statistics}");
        assert_eq!(saved(&doc)[LIST], json!([]));
    }
    // The empty list, and a list only a later program writes, tell so under
    // an older stamp.
    let mut listed = saved(&made);
    listed["statistics"] = stamp("MitCad 0.96.0");
    assert!(!older(&open(&listed), uid));
    let mut later = file_before(&made, &stamp("MitCad 0.96.0"));
    later["directions_by_offset"] = json!([]);
    assert!(!older(&open(&later), uid));
}

/// A surface sweep's walls start where its curves lie, then as now.
#[test]
fn a_surface_sweep_is_not_listed() {
    let mut made = with_path();
    add(&mut made, &json!({"surface": true}));
    assert_eq!(saved(&made).get(LIST), None);
    let doc = open(&file_before(&made, &stamp("MitCad 0.96.0")));
    assert_eq!(saved(&doc).get(LIST), None);
}
