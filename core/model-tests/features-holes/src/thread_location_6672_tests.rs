// SPDX-License-Identifier: MIT
//! Thread Location on a straight thread (mitcad#6672, GitHub
//! mitcad/Mitcad#1796), with the mock kernel: over the whole face the
//! location is stored and read again and says which end is the start of the
//! end treatments; without one it is the high end. On part of the face the
//! length and the offset are measured from the end it names, and a fade's
//! and an undercut's Start and End follow it.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

/// A rod 6 across and 30 long (Sketch1 F1, Extrude1 F2): its side runs
/// from z 0, the low end of its axis, to z 30, the high end, both free.
fn rod() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 6}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    doc
}

/// An M6x1 6g thread on the rod's side with `extra` fields.
fn thread(extra: Value) -> FeatureDef<mitcad_model::ValueInput> {
    let mut value = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
                           "thread": {"designation": "M6x1", "class": "6g"}});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    def(value)
}

/// The rod threaded with `extra` fields, the feature made without a fault.
fn threaded(extra: Value) -> (Document<MockKernel>, FeatureUid) {
    let mut doc = rod();
    let uid = doc
        .add_feature(&thread(extra.clone()), None)
        .unwrap_or_else(|e| panic!("{extra}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{extra}");
    (doc, uid)
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

/// Where the one thread listed runs, from and to along z.
fn span(doc: &Document<MockKernel>) -> (f64, f64) {
    let answer = doc.query(&json!({"query": "threads"}).to_string()).unwrap();
    let threads: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    let z = |key: &str| threads[0][key][2].as_f64().unwrap();
    (z("start"), z("end"))
}

fn assert_span(doc: &Document<MockKernel>, (from, to): (f64, f64), what: &str) {
    let (start, end) = span(doc);
    assert!(
        (start - from).abs() < 1e-9 && (end - to).abs() < 1e-9,
        "{what}: listed from {start} to {end}, not {from} to {to}"
    );
}

#[test]
fn a_whole_face_threads_chamfer_ends_follow_its_location() {
    for modeled in [false, true] {
        for (location, ends, wanted) in [
            // (Without a location: the high end.)
            (None, "start", "[(false, true)]"),
            (None, "end", "[(true, false)]"),
            (None, "both", "[(true, true)]"),
            (Some("low_end"), "start", "[(true, false)]"),
            (Some("low_end"), "end", "[(false, true)]"),
            (Some("low_end"), "both", "[(true, true)]"),
        ] {
            let mut extra = json!({"modeled": modeled, "chamfer": ends,
                                   "chamfer_angle": "45 deg", "chamfer_diameter": 4.5});
            if let Some(location) = location {
                extra["location"] = json!(location);
            }
            let (doc, _) = threaded(extra.clone());
            let spec = last_spec(&doc);
            assert!(spec.contains(" part None"), "{extra}: {spec}");
            assert!(
                spec.contains(&format!("chamfer 45.0000 deg 4.5000 ends {wanted}")),
                "{extra}: {spec}"
            );
        }
    }
}

#[test]
fn a_whole_face_threads_low_end_is_saved_and_read_again() {
    let (doc, uid) = threaded(json!({"location": "low_end", "chamfer": "start"}));
    let text = doc.to_json();
    assert!(text.contains("\"location\": \"low_end\""), "{text}");
    let mut loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), text);
    loaded.recompute();
    assert_eq!(loaded.status(uid), Some(&FeatureStatus::Ok));
    assert!(
        last_spec(&loaded).ends_with("ends [(true, false)]"),
        "{}",
        last_spec(&loaded)
    );
    // Without one nothing is written, and the high end is read.
    let (doc, uid) = threaded(json!({"chamfer": "start"}));
    let text = doc.to_json();
    assert!(!text.contains("\"location\""), "{text}");
    let mut loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.status(uid), Some(&FeatureStatus::Ok));
    assert!(
        last_spec(&loaded).ends_with("ends [(false, true)]"),
        "{}",
        last_spec(&loaded)
    );
}

#[test]
fn a_partial_threads_length_and_offset_are_measured_from_its_location() {
    // 10 long, 2 from the end: 2 to 12 from the low end, 18 to 28 from it
    // when measured from the high end.
    for (location, high, (from, to)) in [
        ("low_end", false, (2.0, 12.0)),
        ("high_end", true, (18.0, 28.0)),
    ] {
        let part = json!({"length": 10, "offset": 2, "location": location});
        let (doc, _) = threaded(part.clone());
        assert_span(&doc, (from, to), location);
        // Modelled the same, cut there.
        let mut modeled = part;
        modeled["modeled"] = json!(true);
        let (doc, _) = threaded(modeled.clone());
        assert_span(&doc, (from, to), location);
        let spec = last_spec(&doc);
        assert!(
            spec.contains(&format!("part Some((10.0, 2.0, {high}))")),
            "{spec}"
        );
        // Its fade at one end: Start is the end `location` names.
        for (ends, low) in [("start", !high), ("end", high)] {
            let mut fading = modeled.clone();
            fading["fade"] = json!({"length": 1.5, "ends": ends});
            let (doc, _) = threaded(fading);
            let spec = last_spec(&doc);
            assert!(
                spec.ends_with(&format!("fade 1.5000 at [({low}, {})]", !low)),
                "{location} {ends}: {spec}"
            );
        }
    }
}

#[test]
fn a_whole_face_threads_undercut_follows_its_location() {
    // 3 wide for pitch 1 (ISO 4755): the thread ends at the groove.
    for (location, ends, wanted) in [
        ("low_end", "start", (3.0, 30.0)),
        ("low_end", "end", (0.0, 27.0)),
        ("high_end", "start", (0.0, 27.0)),
        ("high_end", "end", (3.0, 30.0)),
    ] {
        let (doc, _) = threaded(json!({"location": location, "undercut": {"ends": ends}}));
        assert_span(&doc, wanted, &format!("{location} {ends}"));
    }
}
