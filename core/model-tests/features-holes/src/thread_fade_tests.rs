// SPDX-License-Identifier: MIT
//! A tapped hole's thread depth of its own and a modelled thread's fade
//! (mitcad#3136), with the mock kernel: the M6 countersunk hole drilled
//! 15 deep keeps its drill while its thread runs 10; its cosmetic span,
//! its modelled thread's part and the hole callout follow the thread. A
//! fade of 2.5 pitches (or a length given) past the thread's end reaches
//! the kernel, refused where the face has no room for it; saved and read
//! again as it was. Threads and holes without one are as before.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The reported hole (Hole1, F3) in the block (60 x 40 x 20, Extrude1
/// F2): M6x1 6H with a 90-degree countersink, drilled 15 deep up from the
/// XY plane into the block's bottom (so that the hole goes along the mock
/// walls' axis, +Z), its thread with `thread`'s fields.
fn tapped(thread: Value) -> FeatureDef<mitcad_model::ValueInput> {
    tapped_to(15.0, thread)
}

/// The reported hole drilled `depth` deep.
fn tapped_to(depth: f64, thread: Value) -> FeatureDef<mitcad_model::ValueInput> {
    let mut fields = json!({"designation": "M6x1", "class": "6H"});
    for (key, field) in thread.as_object().unwrap() {
        fields[key] = field.clone();
    }
    def(json!({"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[10, 10, 0]]},
               "flip": true, "diameter": 6,
               "kind": {"type": "countersink", "diameter": 7,
                        "angle": std::f64::consts::FRAC_PI_2},
               "extent": {"type": "distance", "depth": depth},
               "thread": fields}))
}

/// The hole tools the kernel was last asked for: the drill 15 deep.
fn last_hole_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.contains("Countersink"))
        .cloned()
        .unwrap_or_default()
}

#[test]
fn a_tapped_holes_thread_takes_a_depth_of_its_own() {
    let mut b = block();
    // Cosmetic, 10 of the 15 deep: the drill as it was, the thread listed
    // from the wall's start 10 along it.
    let uid = b
        .doc
        .add_feature(&tapped(json!({"length": 10})), None)
        .unwrap()
        .uid;
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let hole = last_hole_spec(&b.doc);
    assert!(hole.contains("depth 15"), "{hole}");
    let threads = query(&b.doc, json!({"query": "threads"}));
    let thread = threads
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["feature"] == "F3")
        .unwrap_or_else(|| panic!("{threads}"))
        .clone();
    assert_eq!(thread["face"], "F3:hole0.wall");
    let z = |at: &Value| at[2].as_f64().unwrap();
    assert!(z(&thread["start"]).abs() < 1e-9, "{thread}");
    assert!((z(&thread["end"]) - 10.0).abs() < 1e-9, "{thread}");
    // Its callout: the thread's depth, then the drill's, then the
    // countersink. (A callout measures its pick: the mock measures only
    // when asked to.)
    b.doc.kernel().measures_selections.set(true);
    let added = command(
        &mut b.doc,
        json!({"cmd": "add_annotation", "kind": "hole_callout",
               "a": {"body": "F2.b0", "face": "F3:hole0.wall"}, "at": [10.0, 10.0, 0.0]}),
    );
    let name = added["name"].as_str().unwrap().to_owned();
    let lines = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "annotations"}))
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name.as_str())
            .map(|a| a["label"]["lines"].clone())
            .unwrap_or_default()
    };
    assert_eq!(
        lines(&b.doc),
        json!(["M6x1 - 6H ↧ 10", "Ø4.92 ↧ 15", "⌵ Ø7 × 90°"])
    );

    // Modelled: the thread cut 10 along the wall from the hole's start
    // (the low end of the mock wall's axis), the drill still 15 deep, no
    // fade asked for.
    b.doc
        .edit_feature(uid, &tapped(json!({"length": 10, "modeled": true})))
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).starts_with(
            "thread F3:hole0.wall pitch 1 diameters 6.0000/4.9175/5.3505 angle 0.000000 \
             right true part Some((10.0, 0.0, false))"
        ),
        "{}",
        last_spec(&b.doc)
    );
    assert!(!last_spec(&b.doc).contains("fade"), "{}", last_spec(&b.doc));
    assert!(last_hole_spec(&b.doc).contains("depth 15"));

    // A stored offset (an import's span) stays with its length through an
    // edit of something else: the drill made 16 deep.
    b.doc
        .edit_feature(
            uid,
            &tapped(json!({"length": 8, "offset": 1, "modeled": true})),
        )
        .unwrap();
    assert!(
        last_spec(&b.doc).contains("part Some((8.0, 1.0, false))"),
        "{}",
        last_spec(&b.doc)
    );
    b.doc
        .edit_feature(
            uid,
            &tapped_to(16.0, json!({"length": 8, "offset": 1, "modeled": true})),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).contains("part Some((8.0, 1.0, false))"),
        "{}",
        last_spec(&b.doc)
    );
    assert!(last_hole_spec(&b.doc).contains("depth 16"));
    assert_eq!(
        lines(&b.doc),
        json!(["M6x1 - 6H ↧ 9", "Ø4.92 ↧ 16", "⌵ Ø7 × 90°"])
    );
}

#[test]
fn a_tapped_holes_modelled_thread_fades_out_past_its_depth() {
    let mut b = block();
    // 2.5 pitches past the thread's deep end (the high end of the mock
    // wall's axis, which points into the material).
    let uid = b
        .doc
        .add_feature(
            &tapped(json!({"length": 10, "modeled": true, "fade": {}})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with("part Some((10.0, 0.0, false)) fade 2.5000 at [(false, true)]"),
        "{}",
        last_spec(&b.doc)
    );
    // A length of its own changes the span.
    b.doc
        .edit_feature(
            uid,
            &tapped(json!({"length": 10, "modeled": true, "fade": {"length": 4}})),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with("fade 4.0000 at [(false, true)]"),
        "{}",
        last_spec(&b.doc)
    );
    // Saved and read again as it was.
    let text = b.doc.to_json();
    assert!(text.contains("\"fade\": {"), "{text}");
    let mut loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), text);
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&loaded).ends_with("fade 4.0000 at [(false, true)]"),
        "{}",
        last_spec(&loaded)
    );

    // Past the wall's end (the mock wall is 20 long: 10 left past the
    // thread), refused in words.
    b.doc
        .edit_feature(
            uid,
            &tapped(json!({"length": 10, "modeled": true, "fade": {"length": 12}})),
        )
        .unwrap();
    assert_eq!(
        status(&b.doc, uid),
        FeatureStatus::failed(
            "the thread's fade runs past the end of the wall: shorten the fade or the thread"
        )
    );
    b.doc.undo();

    // A thread over the whole wall, a cosmetic one and a fade of no length
    // are refused.
    for (thread, expected) in [
        (
            json!({"modeled": true, "fade": {}}),
            "a thread over the whole wall has no room to fade out: give it a depth",
        ),
        (
            json!({"length": 10, "fade": {}}),
            "only a modeled thread fades out at its end",
        ),
        (
            json!({"length": 10, "modeled": true, "fade": {"length": 0}}),
            "the thread's fade length must be greater than zero",
        ),
    ] {
        let error = b
            .doc
            .edit_feature(uid, &tapped(thread))
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "'{expected}' not in '{error}'");
    }
}

/// A rod 6 across and 30 long (Sketch1 F1, Extrude1 F2).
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

/// A modelled M6x1 6g thread on the rod's side, 15 long from its high end
/// (the free end), with `extra` fields.
fn shaft_thread(extra: Value) -> FeatureDef<mitcad_model::ValueInput> {
    let mut value = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
                           "thread": {"designation": "M6x1", "class": "6g"},
                           "modeled": true, "length": 15});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    def(value)
}

#[test]
fn a_modelled_threads_fade_follows_its_ends_and_length() {
    let mut doc = rod();
    // Without a fade, as before.
    let uid = doc.add_feature(&shaft_thread(json!({})), None).unwrap().uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&doc).ends_with("part Some((15.0, 0.0, true))"),
        "{}",
        last_spec(&doc)
    );
    // Its end (the low end, inside the face), over 2.5 pitches.
    doc.edit_feature(uid, &shaft_thread(json!({"fade": {}})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&doc).ends_with("part Some((15.0, 0.0, true)) fade 2.5000 at [(true, false)]"),
        "{}",
        last_spec(&doc)
    );
    // The length changes the span; the fade takes the place of Chamfer
    // Ends' run-out at that end.
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"fade": {"length": 4}, "chamfer": "end"})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(spec.ends_with("fade 4.0000 at [(true, false)]"), "{spec}");
    assert!(!spec.contains("runouts"), "{spec}");
    // Saved and read again as it was.
    let text = doc.to_json();
    assert!(text.contains("\"fade\": {"), "{text}");
    let loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), text);
    assert_eq!(
        loaded.feature(uid).unwrap().def,
        doc.feature(uid).unwrap().def
    );
    // The start is the rod's free end, which the thread reaches: no room.
    doc.edit_feature(uid, &shaft_thread(json!({"fade": {"ends": "start"}})))
        .unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the thread reaches the end of the face where it is to fade out: a fade needs face \
             past the thread"
        )
    );
    // Longer than the face left past the thread's end (15).
    doc.edit_feature(uid, &shaft_thread(json!({"fade": {"length": 16}})))
        .unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the thread's fade runs past the end of the face: shorten the fade or the thread"
        )
    );
    // Over the whole face, or cosmetic: refused.
    let error = doc
        .edit_feature(uid, &shaft_thread(json!({"fade": {}, "length": null})))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("a thread over the whole face has no room to fade out: give it a length"),
        "{error}"
    );
    let error = doc
        .edit_feature(uid, &shaft_thread(json!({"fade": {}, "modeled": false})))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("only a modeled thread fades out at its end"),
        "{error}"
    );
}
