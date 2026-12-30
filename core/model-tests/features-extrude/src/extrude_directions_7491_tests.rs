// SPDX-License-Identifier: MIT
//! Extrusions up to an object of a design saved before MitCad 0.97 keep the
//! way they went, which their offset had a say in (mitcad#7491), with the
//! mock kernel: which ones are asked of the kernel so, by the program that
//! saved the file, by the list the file has since, and by a sketch on an
//! extrusion's end; after an edit, a save and beside new ones. The ends
//! themselves are the kernel's: geometry.suite.extrude_feature,
//! geometry.suite.face_extrude, cli.extrude_direction_reported and
//! cli.extrude_face_direction_saved.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;

/// How far behind the sketch's plane the object lies, and the offset.
const GAP: f64 = 37.4;
const OFFSET: f64 = 46.0;

/// An extrusion of the block's sketch up to a plane [`GAP`] behind it, with
/// the fields of `extra`.
fn to_plane(b: &Block, extra: &Value) -> Value {
    let mut value = json!({"type": "extrude",
        "profiles": [{"sketch": b.sketch, "region": b.region}],
        "extent": {"type": "to_object", "offset": OFFSET, "object": {"type": "plane",
            "plane": {"origin": [0, 0, -GAP], "normal": [0, 0, 1]}}},
        "operation": "new_body"});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

fn add(b: &mut Block, extra: &Value) -> FeatureUid {
    let value = to_plane(b, extra);
    b.doc.add_feature(&def(value), None).unwrap().uid
}

/// Whether the kernel was last asked for the extrusion by its offset.
fn directed(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    let specs = doc.kernel().specs.borrow();
    let asked = specs
        .iter()
        .rfind(|spec| spec.contains(&format!("{uid} ")))
        .unwrap_or_else(|| panic!("{uid} was not asked for: {specs:?}"));
    asked.ends_with(" directed by its offset")
}

/// The design's file with `statistics`, and without the list of its
/// extrusions, as a program before it wrote it.
fn file_before(doc: &Document<MockKernel>, statistics: &Value) -> Value {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["statistics"] = statistics.clone();
    file.as_object_mut().unwrap().remove("directions_by_offset");
    file
}

fn open(file: &Value) -> Document<MockKernel> {
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

fn saved(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.to_json()).unwrap()
}

/// Puts the sketch `sketch` of a file on the end of the extrusion `uid` of
/// the block's profile, as placed there when that lay at the height `z`.
fn put_on_end(file: &mut Value, sketch: FeatureUid, b: &Block, uid: FeatureUid, z: f64) {
    for feature in file["features"].as_array_mut().unwrap() {
        if feature["uid"] == json!(sketch) {
            feature["plane"] = json!({"face": format!("{uid}:end({})", b.region),
                "body": format!("{uid}.b0"), "placed": {"origin": [0, 0, z],
                "x_axis": [1, 0, 0], "y_axis": [0, 1, 0]}});
        }
    }
}

fn stamp(version: &str) -> Value {
    json!({"last_saved": "2026-12-22T15:00:28Z", "last_saved_with": version})
}

#[test]
fn an_older_designs_extrusions_keep_their_direction_beside_new_ones() {
    let mut b = block();
    // Those whose offset had no say, or that have none.
    let plane = to_plane(&b, &json!({}))["extent"]["object"].clone();
    let top = format!("F2:end({})", b.region);
    let others: Vec<FeatureUid> = [
        json!({"extent": {"type": "to_object", "object": plane}}),
        json!({"extent": {"type": "to_object", "object": plane, "offset": 46,
                          "both_sides": true}}),
        json!({"extent": {"type": "two_sides", "side2": {"type": "distance", "distance": 3},
                          "side1": {"type": "to_object", "object": plane, "offset": 46}}}),
    ]
    .iter()
    .map(|extra| add(&mut b, extra))
    .collect();
    // Every operation, either way, a body face's own (mitcad#7495), along a
    // direction and with thin walls.
    let older: Vec<FeatureUid> = [
        json!({}),
        json!({"profiles": [], "profile_face": {"body": b.body, "face": top}}),
        json!({"flip": true}),
        json!({"operation": "join"}),
        json!({"operation": "cut"}),
        json!({"operation": "intersect"}),
        json!({"operation": "new_component"}),
        json!({"direction": [0, 1, 1]}),
        json!({"thin": {"location": "side1", "thickness": 1}}),
    ]
    .iter()
    .map(|extra| add(&mut b, extra))
    .collect();
    for uid in older.iter().chain(&others) {
        assert!(!directed(&b.doc, *uid), "{uid}, made now");
    }
    assert_eq!(saved(&b.doc)["directions_by_offset"], json!([]));

    let mut doc = open(&file_before(&b.doc, &stamp("MitCad 0.95.0")));
    for uid in &older {
        assert!(directed(&doc, *uid), "{uid}");
    }
    for uid in &others {
        assert!(!directed(&doc, *uid), "{uid}");
    }
    // Edits that say nothing of it keep it, whatever they change, also in
    // their preview.
    for extra in [json!({}), json!({"flip": true}), json!({"flip": false})] {
        let edit = def(to_plane(&b, &extra));
        doc.preview_edit(older[0], &edit).unwrap();
        assert!(directed(&doc, older[0]), "{extra}, previewed");
        doc.clear_preview();
        doc.edit_feature(older[0], &edit).unwrap();
        assert!(directed(&doc, older[0]), "{extra}");
    }
    // An extrusion added now goes toward the object, also in the next file,
    // which another program stamps or none.
    let new = doc
        .add_feature(&def(to_plane(&b, &json!({}))), None)
        .unwrap()
        .uid;
    let listed = saved(&doc);
    assert_eq!(listed["directions_by_offset"], json!(older));
    for statistics in [stamp("MitCad 0.95.0"), stamp("MitCad 0.98.0"), json!({})] {
        let mut file = listed.clone();
        file["statistics"] = statistics;
        let again = open(&file);
        for uid in &older {
            assert!(directed(&again, *uid), "{uid}");
        }
        assert!(!directed(&again, new));
        assert_eq!(saved(&again)["directions_by_offset"], json!(older));
    }
    // Said to be off, it is.
    doc.edit_feature(
        older[0],
        &def(to_plane(&b, &json!({"direction_by_offset": false}))),
    )
    .unwrap();
    assert!(!directed(&doc, older[0]));
    assert_eq!(saved(&doc)["directions_by_offset"], json!(older[1..]));
}

/// A new extrusion stays a new one in the files saved since, by the list
/// though that is empty: under the older stamp that a program without
/// statistics keeps, and under any other with a sketch on its end that was
/// placed there before the offset became longer, where the older way ends.
#[test]
fn a_new_extrusion_is_not_taken_for_an_older_one() {
    let mut b = block();
    b.doc = open(&file_before(&b.doc, &stamp("MitCad 0.95.0")));
    let new = add(&mut b, &json!({}));
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let mut file = saved(&b.doc);
    assert_eq!(file["statistics"]["last_saved_with"], "MitCad 0.95.0");
    assert_eq!(file["directions_by_offset"], json!([]));
    put_on_end(&mut file, sketch, &b, new, OFFSET - GAP);
    for statistics in [stamp("MitCad 0.95.0"), stamp("MitCad 0.98.0"), json!({})] {
        file["statistics"] = statistics;
        let again = open(&file);
        assert!(!directed(&again, new));
        assert_eq!(saved(&again)["directions_by_offset"], json!([]));
    }
}

/// Where the file does not tell when its extrusions were made, one goes the
/// older way only when a sketch on its end was placed where that way alone
/// ends.
#[test]
fn a_sketch_on_the_end_tells_the_way_of_an_extrusion_of_an_unknown_time() {
    // (The last with a field that no program of its stamp wrote.)
    let unknown = [
        json!({}),
        stamp("MitCad 0.97.0"),
        stamp("Another 0.95.0"),
        stamp("MitCad 0.95.0"),
    ];
    // (Flip, where the sketch lay, whether a body was moved before it, the
    // older way.)
    let cases = [
        (false, OFFSET - GAP, false, true),
        (false, -GAP - OFFSET, false, false),
        (true, -GAP - OFFSET, false, false),
        (false, OFFSET - GAP, true, false),
    ];
    for (flip, z, moved, expected) in cases {
        let mut b = block();
        let uid = add(&mut b, &json!({"flip": flip}));
        if moved {
            let shift = json!({"type": "move", "bodies": [b.body],
                "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 5}});
            b.doc.add_feature(&def(shift), None).unwrap();
        }
        let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        for (k, statistics) in unknown.iter().enumerate() {
            let mut file = file_before(&b.doc, statistics);
            if k == 3 {
                file["nozzle_assignments"] = json!([]);
            }
            put_on_end(&mut file, sketch, &b, uid, z);
            let doc = open(&file);
            assert_eq!(directed(&doc, uid), expected, "{flip} {z} {moved}: {k}");
        }
    }
}
