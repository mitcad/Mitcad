// SPDX-License-Identifier: MIT
//! Thread undercuts from the public tables (mitcad#3137), with the mock
//! kernel: an M6x1 external thread's undercut is ISO 4755's row for pitch
//! 1 (3 wide, 4.4 across), an M10 tapped hole's recess IS 1369-3's row
//! for pitch 1.5 (form C 7.8 wide, form D 5.6, both 10.5 across). A size
//! change takes the new size's row, a value given is kept, a groove that
//! does not fit is refused in words; saved and read again as it was.
//! Threads and holes without one reach the kernel as before. The threads
//! query (the cosmetic thread's display, the drawings' thread
//! representation) ends a thread at its groove (mitcad#3309). A modelled
//! thread made or edited by a command has its grooves run into the
//! undercut (`grooves: run_in`); one of a design saved before keeps them
//! as they were cut (`flat`) until it is edited (mitcad#5242).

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

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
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
/// (the free end; its end, the low one, ends inside the face where a
/// shoulder would be), with `extra` fields; `thread` replaces the size.
fn shaft_thread(extra: Value) -> FeatureDef<mitcad_model::ValueInput> {
    let mut value = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
                           "thread": {"designation": "M6x1", "class": "6g"},
                           "modeled": true, "length": 15});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    def(value)
}

/// The undercut the kernel was last asked for: `width/diameter/radius deg
/// angle at ends`.
fn undercut_of(spec: &str) -> &str {
    spec.split(" undercut ").nth(1).unwrap_or("")
}

#[test]
fn an_m6_external_threads_undercut_is_the_tables_row_for_pitch_1() {
    let mut doc = rod();
    // Without an undercut, as before.
    let uid = doc.add_feature(&shaft_thread(json!({})), None).unwrap().uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(!last_spec(&doc).contains("undercut"), "{}", last_spec(&doc));

    // At the thread's end (the low end of the face's axis): ISO 4755's
    // row for pitch 1, g2 3 wide, dg = 6 - 1.6 = 4.4, r 0.6, at 30
    // degrees.
    doc.edit_feature(uid, &shaft_thread(json!({"undercut": {}})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(spec.contains("part Some((15.0, 0.0, true))"), "{spec}");
    assert_eq!(
        undercut_of(&spec),
        "3.0000/4.4000/0.6000 deg 30.0000 at [(true, false)]"
    );
    // Over the whole face it takes the face's last 3 at that end: the same
    // groove asked for.
    doc.edit_feature(uid, &shaft_thread(json!({"undercut": {}, "length": null})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(
        undercut_of(&last_spec(&doc)),
        "3.0000/4.4000/0.6000 deg 30.0000 at [(true, false)]"
    );

    // A size change takes the new size's row: M6x0.75's (2.25 wide, 4.8
    // across, r 0.4).
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"undercut": {},
                             "thread": {"designation": "M6x0.75", "class": "6g"}})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(
        undercut_of(&last_spec(&doc)),
        "2.2500/4.8000/0.4000 deg 30.0000 at [(true, false)]"
    );

    // A width given is kept through the size change; the others follow.
    doc.edit_feature(uid, &shaft_thread(json!({"undercut": {"width": 4}})))
        .unwrap();
    assert_eq!(
        undercut_of(&last_spec(&doc)),
        "4.0000/4.4000/0.6000 deg 30.0000 at [(true, false)]"
    );
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"undercut": {"width": 4},
                             "thread": {"designation": "M6x0.75", "class": "6g"}})),
    )
    .unwrap();
    assert_eq!(
        undercut_of(&last_spec(&doc)),
        "4.0000/4.8000/0.4000 deg 30.0000 at [(true, false)]"
    );

    // Saved and read again as it was.
    let text = doc.to_json();
    assert!(text.contains("\"undercut\": {"), "{text}");
    let loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    // (The definitions' parameter ids are numbered afresh on reading, so
    // the saved text is what is compared.)
    assert_eq!(loaded.to_json(), text);

    // A cosmetic thread's undercut is cut into the geometry too.
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"undercut": {}, "modeled": false})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(spec.contains(" cosmetic"), "{spec}");
    assert_eq!(
        undercut_of(&spec),
        "3.0000/4.4000/0.6000 deg 30.0000 at [(true, false)]"
    );
}

#[test]
fn an_external_undercut_that_does_not_fit_is_refused_in_words() {
    let mut doc = rod();
    let uid = doc
        .add_feature(&shaft_thread(json!({"undercut": {}})), None)
        .unwrap()
        .uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Past the thread's end only 15 of the face is left.
    doc.edit_feature(uid, &shaft_thread(json!({"undercut": {"width": 16}})))
        .unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the thread's undercut runs past the end of the face: narrow the undercut or \
             shorten the thread"
        )
    );
    // At the face's end (the start, the rod's free end the thread
    // reaches), wider than the thread is long.
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"undercut": {"width": 15, "ends": "start"}})),
    )
    .unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the thread's undercut is wider than the thread is long: lengthen the thread or \
             narrow the undercut"
        )
    );
    // ISO 4755 has one form.
    doc.edit_feature(uid, &shaft_thread(json!({"undercut": {"form": "short"}})))
        .unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the short undercut is for tapped holes: an external thread's undercut has one form"
        )
    );
    // A pitch the tables do not list needs its values.
    let custom = json!({"undercut": {}, "thread": {"standard": "custom"},
                        "custom": {"major": 6, "pitch": 1.1}});
    doc.edit_feature(uid, &shaft_thread(custom)).unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::failed(
            "the undercut table has no row for this thread's pitch: give the undercut's width, \
             diameter and radius"
        )
    );
    // A fade and an undercut at the same end, or a radius below zero,
    // are refused before they are made.
    for (extra, expected) in [
        (
            json!({"undercut": {}, "fade": {}}),
            "an end of a thread has a fade or an undercut, not both",
        ),
        (
            json!({"undercut": {"radius": -1}}),
            "the undercut's radius must not be negative",
        ),
    ] {
        let error = doc
            .edit_feature(uid, &shaft_thread(extra))
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "'{expected}' not in '{error}'");
    }
    // A fade at the start and an undercut at the end go together.
    doc.edit_feature(
        uid,
        &shaft_thread(
            json!({"undercut": {}, "fade": {"ends": "start"}, "length": 10,
                             "offset": 5}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}

/// An M10x1.5 6H tapped hole drilled `depth` deep up from the XY plane
/// into the block's bottom (along the mock wall's axis, +Z), its thread
/// with `thread`'s fields.
fn m10_hole(depth: f64, thread: Value) -> FeatureDef<mitcad_model::ValueInput> {
    let mut fields = json!({"designation": "M10x1.5", "class": "6H"});
    for (key, field) in thread.as_object().unwrap() {
        fields[key] = field.clone();
    }
    def(json!({"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[20, 20, 0]]},
               "flip": true, "diameter": 10,
               "extent": {"type": "distance", "depth": depth},
               "thread": fields}))
}

#[test]
fn an_m10_tapped_holes_recess_is_the_tables_row_for_pitch_1_5() {
    let mut b = block();
    // Without an undercut, as before.
    let uid = b
        .doc
        .add_feature(
            &m10_hole(19.0, json!({"length": 10, "modeled": true})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        !last_spec(&b.doc).contains("undercut"),
        "{}",
        last_spec(&b.doc)
    );

    // Past the thread's deep end (the high end of the mock wall's axis):
    // form C, g2 7.8, dg = 10 + 0.5, r 0.8.
    b.doc
        .edit_feature(
            uid,
            &m10_hole(19.0, json!({"length": 10, "modeled": true, "undercut": {}})),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(spec.contains("part Some((10.0, 0.0, false))"), "{spec}");
    assert_eq!(
        undercut_of(&spec),
        "7.8000/10.5000/0.8000 deg 30.0000 at [(false, true)]"
    );
    // Form D, the short one: g2 5.6.
    b.doc
        .edit_feature(
            uid,
            &m10_hole(
                19.0,
                json!({"length": 10, "modeled": true, "undercut": {"form": "short"}}),
            ),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        undercut_of(&last_spec(&b.doc)),
        "5.6000/10.5000/0.8000 deg 30.0000 at [(false, true)]"
    );
    // A diameter given is kept through a size change to M10x1.25, whose
    // row gives the rest (6.7 wide, r 0.6).
    b.doc
        .edit_feature(
            uid,
            &m10_hole(
                19.0,
                json!({"length": 10, "modeled": true, "undercut": {"diameter": 10.8},
                       "designation": "M10x1.25"}),
            ),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        undercut_of(&last_spec(&b.doc)),
        "6.7000/10.8000/0.6000 deg 30.0000 at [(false, true)]"
    );
    // A cosmetic thread's recess is cut too.
    b.doc
        .edit_feature(uid, &m10_hole(19.0, json!({"length": 10, "undercut": {}})))
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(spec.contains(" cosmetic"), "{spec}");
    assert_eq!(
        undercut_of(&spec),
        "7.8000/10.5000/0.8000 deg 30.0000 at [(false, true)]"
    );
    // Saved and read again as it was.
    let text = b.doc.to_json();
    assert!(text.contains("\"undercut\": {"), "{text}");
    let loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), text);

    // The mock wall is 20 long: a thread 15 deep leaves 5 for a recess
    // 7.8 wide.
    b.doc
        .edit_feature(
            uid,
            &m10_hole(19.0, json!({"length": 15, "modeled": true, "undercut": {}})),
        )
        .unwrap();
    assert_eq!(
        status(&b.doc, uid),
        FeatureStatus::failed(
            "the thread's undercut runs past the end of the wall: narrow the undercut or \
             shorten the thread"
        )
    );
}

#[test]
fn the_thread_undercut_query_gives_the_tables_rows() {
    let doc = rod();
    let near = |answer: &Value, key: &str, expected: f64| {
        let value = answer[key].as_f64().unwrap_or(f64::NAN);
        assert!((value - expected).abs() < 1e-9, "{key}: {answer}");
    };
    let answer = query(
        &doc,
        json!({"query": "thread_undercut", "designation": "M6x1"}),
    );
    near(&answer, "width", 3.0);
    near(&answer, "diameter", 4.4);
    near(&answer, "radius", 0.6);
    near(&answer, "clear_width", 1.6);
    near(&answer, "angle", 30.0);
    let answer = query(
        &doc,
        json!({"query": "thread_undercut", "designation": "M10", "internal": true,
               "form": "short"}),
    );
    near(&answer, "width", 5.6);
    near(&answer, "diameter", 10.5);
    near(&answer, "radius", 0.8);
    let error = doc
        .query(
            &json!({"query": "thread_undercut", "designation": "M6x1", "form": "short"})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("no row"), "{error}");
}

/// Where the threads query has the only thread start and end along the
/// mock faces' axis (+Z), and how many threads it lists.
fn listed_span(doc: &Document<MockKernel>) -> (f64, f64, usize) {
    let threads = query(doc, json!({"query": "threads"}));
    let listed = threads.as_array().map_or(0, Vec::len);
    let z = |key: &str| threads[0][key][2].as_f64().unwrap_or(f64::NAN);
    (z("start"), z("end"), listed)
}

fn assert_span(doc: &Document<MockKernel>, (from, to): (f64, f64), what: &str) {
    let (start, end, listed) = listed_span(doc);
    assert_eq!(listed, 1, "{what}");
    assert!(
        (start - from).abs() < 1e-9 && (end - to).abs() < 1e-9,
        "{what}: listed from {start} to {end}, not {from} to {to}"
    );
}

#[test]
fn the_threads_query_ends_a_thread_with_an_undercut_at_its_groove() {
    // (mitcad#3309.) The rod's side runs from z 0 to z 30 along its axis;
    // the thread is measured from the high end (z 30), so the undercut at
    // its end is at the low end (z 0), where a shoulder would be.
    let mut doc = rod();
    let whole = |extra: Value| {
        let mut fields = json!({"length": null, "modeled": false});
        for (key, field) in extra.as_object().unwrap() {
            fields[key] = field.clone();
        }
        shaft_thread(fields)
    };
    // Without an undercut: an M6x1 thread over the whole face, 30 long.
    let uid = doc.add_feature(&whole(json!({})), None).unwrap().uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (0.0, 30.0), "no undercut");

    // With ISO 4755's undercut (3 wide for pitch 1): the threaded length
    // is 27, the groove's 3 left out, cosmetic or modelled; the drawing's
    // thread representation reads the same query.
    doc.edit_feature(uid, &whole(json!({"undercut": {}})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (3.0, 30.0), "a cosmetic thread's undercut");
    doc.edit_feature(uid, &whole(json!({"undercut": {}, "modeled": true})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (3.0, 30.0), "a modelled thread's undercut");
    // A width given, and the undercut at both ends.
    doc.edit_feature(uid, &whole(json!({"undercut": {"width": 4}})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (4.0, 30.0), "a width of its own");
    doc.edit_feature(uid, &whole(json!({"undercut": {"ends": "both"}})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (3.0, 27.0), "an undercut at both ends");

    // A thread 15 long from the high end: its end lies inside the face,
    // the groove past it, and the thread keeps its 15.
    doc.edit_feature(uid, &whole(json!({"undercut": {}, "length": 15})))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_span(&doc, (15.0, 30.0), "a partial thread's undercut");
}

#[test]
fn the_threads_query_ends_a_tapped_holes_thread_at_its_recess() {
    // (mitcad#3309.) The mock wall runs from the hole's start (z 0) to
    // z 20 along its axis; the thread over the whole wall.
    let mut b = block();
    let uid = b
        .doc
        .add_feature(&m10_hole(19.0, json!({})), None)
        .unwrap()
        .uid;
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_span(&b.doc, (0.0, 20.0), "no recess");
    // A cosmetic thread's short recess (form D, 5.6 wide for pitch 1.5)
    // at the deep end: the thread stops 5.6 short of it.
    b.doc
        .edit_feature(uid, &m10_hole(19.0, json!({"undercut": {"form": "short"}})))
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_span(&b.doc, (0.0, 14.4), "a cosmetic thread's short recess");
    // A modelled one's normal recess (form C, 7.8 wide).
    b.doc
        .edit_feature(
            uid,
            &m10_hole(19.0, json!({"modeled": true, "undercut": {}})),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_span(&b.doc, (0.0, 12.2), "a modelled thread's recess");
    // A thread 10 deep keeps its 10, the recess past it.
    b.doc
        .edit_feature(uid, &m10_hole(19.0, json!({"length": 10, "undercut": {}})))
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_span(&b.doc, (0.0, 10.0), "a partial thread's recess");
}

/// A saved design's text without its undercuts' `grooves`, as a file
/// written before mitcad#5242 has it.
fn without_grooves(text: &str) -> String {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Object(undercut)) = map.get_mut("undercut") {
                    undercut.remove("grooves");
                }
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value: Value = serde_json::from_str(text).unwrap();
    strip(&mut value);
    serde_json::to_string_pretty(&value).unwrap()
}

#[test]
fn a_modelled_threads_grooves_run_into_its_undercut_and_saved_ones_keep_theirs() {
    // (mitcad#5242) A thread made by a command: its grooves run into the
    // undercut (`grooves: run_in`, stored), the kernel not asked for the
    // flat ends.
    let mut doc = rod();
    let uid = doc
        .add_feature(&shaft_thread(json!({"undercut": {}})), None)
        .unwrap()
        .uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(spec.contains(" undercut "), "{spec}");
    assert!(!spec.contains("grooves flat"), "{spec}");
    let text = doc.to_json();
    assert!(text.contains("\"grooves\": \"run_in\""), "{text}");

    // A design saved before: its undercut's grooves stay as they were cut
    // (`flat`), kept through saving, until the thread is edited.
    let old = without_grooves(&text);
    assert!(!old.contains("\"grooves\""), "{old}");
    let mut loaded = Document::from_json(&old, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    let spec = last_spec(&loaded);
    assert!(spec.contains(" grooves flat"), "{spec}");
    assert!(loaded.to_json().contains("\"grooves\": \"flat\""));
    loaded
        .edit_feature(uid, &shaft_thread(json!({"undercut": {}})))
        .unwrap();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert!(!last_spec(&loaded).contains("grooves flat"));
    assert!(loaded.to_json().contains("\"grooves\": \"run_in\""));

    // A cosmetic thread has no grooves: nothing stored, nothing asked.
    doc.edit_feature(
        uid,
        &shaft_thread(json!({"undercut": {}, "modeled": false})),
    )
    .unwrap();
    assert!(!last_spec(&doc).contains("grooves flat"));
    assert!(!doc.to_json().contains("\"grooves\""));

    // A tapped hole's modelled thread with its recess: the same.
    let mut b = block();
    let hole = b
        .doc
        .add_feature(
            &m10_hole(19.0, json!({"length": 10, "modeled": true, "undercut": {}})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(status(&b.doc, hole), FeatureStatus::Ok);
    assert!(!last_spec(&b.doc).contains("grooves flat"));
    let text = b.doc.to_json();
    assert!(text.contains("\"grooves\": \"run_in\""), "{text}");
    let mut loaded = Document::from_json(&without_grooves(&text), MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, hole), FeatureStatus::Ok);
    assert!(last_spec(&loaded).contains(" grooves flat"));
    loaded
        .edit_feature(
            hole,
            &m10_hole(19.0, json!({"length": 10, "modeled": true, "undercut": {}})),
        )
        .unwrap();
    assert!(!last_spec(&loaded).contains("grooves flat"));
}
