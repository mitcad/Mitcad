// SPDX-License-Identifier: MIT
//! An extrusion of a body face that an older design names by the first of its
//! pieces though it was one face (W-847), with the mock kernel: which names of
//! which files are read so, by the programs that had the design and the
//! features in it (W-1010), after an edit, a save and beside new ones. That the
//! kernel knows the pieces a join made one is cli.whole_profile_face_saved's.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

const LIST: &str = "whole_profile_faces";

fn face_extrusion(b: &Block, face: &str, distance: f64) -> Value {
    json!({"type": "extrude", "profile_face": {"body": b.body, "face": face},
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

fn top(b: &Block) -> String {
    format!("F2:end({})", b.region)
}

fn made_and_saved(created: &str, version: &str) -> Value {
    json!({"created": format!("{created}T09:00:00Z"), "last_saved": "2026-12-20T09:00:00Z",
           "last_saved_with": format!("MitCad {version}")})
}

/// Of programs whose features' joins make one face of the pieces on a plane.
fn joining() -> Value {
    made_and_saved("2026-12-01", "0.84.0")
}

/// The block's file with an extrusion of its top, the top named with
/// `numbers`; without the list, as a program before it wrote it.
fn file_with(b: &Block, uid: FeatureUid, numbers: &str, statistics: &Value) -> Value {
    let mut file = saved(&b.doc);
    file.as_object_mut().unwrap().remove(LIST);
    file["statistics"] = statistics.clone();
    for feature in file["features"].as_array_mut().unwrap() {
        if feature["uid"] == json!(uid) {
            feature["profile_face"]["face"] = json!(format!("{}{numbers}", top(b)));
        }
    }
    file
}

/// Opened by a kernel that knows that a join made the top of `parts` pieces.
fn open(file: &Value, top: &str, parts: usize) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    for part in 0..parts {
        kernel
            .faces_before_merge
            .borrow_mut()
            .insert(format!("{top}#{part}"), (top.to_owned(), part, parts));
    }
    let mut doc = Document::from_json(&file.to_string(), kernel).unwrap();
    doc.recompute();
    doc
}

fn saved(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.to_json()).unwrap()
}

fn built(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    !matches!(
        doc.status(uid).expect("recomputed"),
        FeatureStatus::Failed(_)
    )
}

#[test]
fn an_older_designs_whole_face_named_by_its_first_piece_is_found() {
    let mut b = block();
    let top = top(&b);
    let uid = b
        .doc
        .add_feature(&def(face_extrusion(&b, &top, 5.0)), None)
        .unwrap()
        .uid;
    // A design without such a name has no list.
    assert_eq!(saved(&b.doc).get(LIST), None);

    // The first piece's name, also of a second join; no other piece's, and
    // none where no join made the face of pieces.
    for (numbers, parts, found) in [
        ("#0", 2, true),
        ("#0#0", 2, true),
        ("#1", 2, false),
        ("#0#1", 2, false),
        ("#0#0", 0, false),
    ] {
        let doc = open(&file_with(&b, uid, numbers, &joining()), &top, parts);
        assert_eq!(built(&doc, uid), found, "{numbers} of {parts}");
    }

    // The mark stays through a save and an edit that keeps the face.
    let mut doc = open(&file_with(&b, uid, "#0#0", &joining()), &top, 2);
    let listed = saved(&doc);
    assert_eq!(listed[LIST], json!([uid]));
    assert!(!listed["features"].to_string().contains("whole_profile"));
    let named = format!("{top}#0#0");
    doc.edit_feature(uid, &def(face_extrusion(&b, &named, 7.0)))
        .unwrap();
    assert!(built(&doc, uid));
    assert!(built(&open(&saved(&doc), &top, 2), uid));

    // A name in a file with the list that is not on it is a piece's.
    let mut newer = listed;
    newer[LIST] = json!([]);
    let doc = open(&newer, &top, 2);
    assert!(!built(&doc, uid));
    assert_eq!(saved(&doc)[LIST], json!([]));
}

/// A piece that was a face of its own when the design was saved is not taken
/// for the larger face a join makes of it today (W-1010): the extrusion stays
/// in error and says to pick the face again, also after a save.
#[test]
fn a_piece_that_can_have_been_a_face_of_its_own_stays_lost() {
    let mut b = block();
    let top = top(&b);
    // Two bodies apart from the block, made one.
    for value in [
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [100, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [110, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
        json!({"type": "combine", "target": "F3.b0", "tools": ["F4.b0"], "operation": "join"}),
    ] {
        b.doc.add_feature(&def(value), None).unwrap();
    }
    let extrusion = def(face_extrusion(&b, &top, 5.0));
    let uid = b.doc.add_feature(&extrusion, None).unwrap().uid;
    for (statistics, found) in [
        (joining(), true),
        // Not known, and by a program that left pieces apart: last, or before.
        (json!({}), false),
        (made_and_saved("2026-12-01", "0.77.0"), false),
        (made_and_saved("2026-12-01", "0.48.0"), false),
        (made_and_saved("2026-11-20", "0.84.0"), false),
        (
            json!({"last_saved": "2026-12-20T09:00:00Z", "last_saved_with": "MitCad 0.84.0"}),
            false,
        ),
    ] {
        let doc = open(&file_with(&b, uid, "#0", &statistics), &top, 2);
        assert_eq!(built(&doc, uid), found, "{statistics}");
        let listed = saved(&doc);
        assert_eq!(listed[LIST], if found { json!([uid]) } else { json!([]) });
        assert_eq!(built(&open(&listed, &top, 2), uid), found, "{statistics}");
        if let FeatureStatus::Failed(message) = doc.status(uid).unwrap() {
            assert!(message.contains("pick it again"), "{message}");
        }
    }

    // A Combine of the block itself: its union left pieces apart until later.
    let mut file = file_with(&b, uid, "#0", &joining());
    for feature in file["features"].as_array_mut().unwrap() {
        if feature["type"] == "combine" {
            feature["target"] = json!(b.body);
        }
    }
    assert!(!built(&open(&file, &top, 2), uid));
    file["statistics"] = made_and_saved("2026-12-15", "0.89.0");
    assert!(built(&open(&file, &top, 2), uid));
}
