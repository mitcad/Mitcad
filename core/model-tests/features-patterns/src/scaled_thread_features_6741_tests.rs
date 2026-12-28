// SPDX-License-Identifier: MIT
//! Thread features on the copies that patterns and mirrors make in another
//! size (mitcad#6741), with the mock kernel: each copy is threaded at the
//! size it takes, as a tapped hole's copy is (the size of the series at or
//! below the scaled one), a tapering thread's cone too; its length is its
//! own on a hole built again and scaled on a boss scaled whole. A copy that
//! no size is small enough for has no thread, with a warning, and copies of
//! the original's size are threaded as before.
//!
//! The real kernel's: `tools/cli/scaled-thread-features-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::ThreadData;
use mitcad_model::features::thread_table::{ThreadStandard, lookup};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
const SHAFT: &str = "F3:side0";

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// Gives the round face `face` its diameter and its length (its axis up).
fn round(doc: &Document<MockKernel>, face: &str, diameter: f64, length: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [8.0, 20.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: diameter / 2.0,
            length,
            internal: face.contains(".wall"),
        },
    );
}

/// The block with Hole1 (F3), `diameter` across through it, and Thread1
/// (F4) of `size` in it with `extra`'s fields.
fn threaded_hole(diameter: f64, size: &Value, extra: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    round(&doc, WALL, diameter, 20.0);
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]}}),
    );
    thread(&mut doc, WALL, size, extra);
    doc
}

fn thread(doc: &mut Document<MockKernel>, face: &str, size: &Value, extra: &Value) {
    let mut thread = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": face}],
                            "thread": size, "location": "low_end"});
    for (key, value) in extra.as_object().unwrap() {
        thread[key] = value.clone();
    }
    add(doc, &thread);
}

/// Pattern1 of the features `objects`: `quantity` along X, each `size_step`
/// % of the one before.
fn pattern(objects: &[&str], quantity: u32, size_step: f64) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": objects},
           "direction1": {"axis": "x", "quantity": quantity, "distance": 14,
                          "size_step": size_step},
           "distance_type": "spacing", "compute": "adjust"})
}

fn copy(k: u32, face: &str) -> String {
    format!("F5:inst{k}({face})")
}

/// The last thread the kernel was given for `face`, among others or alone.
fn cut(doc: &Document<MockKernel>, face: &str) -> Option<String> {
    let specs = doc.kernel().specs.borrow();
    let on = |spec: &&String| {
        spec.strip_prefix("thread ")
            .and_then(|rest| rest.split(' ').next())
            .is_some_and(|faces| faces.split(',').any(|f| f == face))
    };
    specs.iter().rev().find(on).cloned()
}

/// Checks that the last thread cut into `face` has the pitch of `size` and
/// its `diameters` (major, minor and pitch).
fn assert_cut(
    doc: &Document<MockKernel>,
    face: &str,
    size: &ThreadData,
    (major, minor, pitch): (f64, f64, f64),
) -> String {
    let spec = cut(doc, face).unwrap_or_else(|| panic!("no thread on {face}"));
    let diameters = format!(" diameters {major:.4}/{minor:.4}/{pitch:.4} ");
    assert!(
        spec.contains(&diameters),
        "{}:{diameters}: {spec}",
        size.designation
    );
    let given: f64 = after(&spec, " pitch ").parse().unwrap();
    assert!((given - size.pitch).abs() < 1e-6, "{}: {spec}", size.pitch);
    spec
}

/// The word after `key` in `spec`.
fn after<'a>(spec: &'a str, key: &str) -> &'a str {
    let rest = spec.split(key).nth(1).unwrap_or_else(|| panic!("{spec}"));
    rest.split(' ').next().unwrap()
}

/// Checks the length and the offset of the thread's part in `spec`.
fn assert_part(spec: &str, length: f64, offset: f64) {
    let part = spec.split("part Some((").nth(1).expect("a part");
    let numbers: Vec<f64> = part
        .split(", ")
        .take(2)
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(
        (numbers[0] - length).abs() < 1e-9 && (numbers[1] - offset).abs() < 1e-9,
        "{length} from {offset}: {spec}"
    );
}

fn metric(designation: &str) -> ThreadData {
    lookup(ThreadStandard::IsoMetric, designation).unwrap()
}

/// The pattern's warnings of copies left without their thread.
fn unthreaded(doc: &Document<MockKernel>, pattern: FeatureUid) -> Vec<String> {
    let warnings = doc.warnings(pattern).iter();
    warnings
        .filter(|w| w.contains("without its thread"))
        .cloned()
        .collect()
}

/// The cosmetic threads the `threads` query lists.
fn listed(doc: &Document<MockKernel>) -> Vec<Value> {
    let query = json!({"query": "threads", "cosmetic": true}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

#[test]
fn a_modelled_thread_is_cut_at_the_size_the_copy_takes() {
    let m10 = json!({"designation": "M10", "class": "6H"});
    let part = json!({"modeled": true, "length": 8, "offset": 1});
    let mut doc = threaded_hole(8.5, &m10, &part);
    round(&doc, &copy(1, WALL), 6.8, 20.0);
    let uid = add(&mut doc, &pattern(&["F3", "F4"], 2, 80.0));

    let (m10, m8) = (metric("M10"), metric("M8"));
    assert_cut(&doc, WALL, &m10, m10.profile(true));
    let spec = assert_cut(&doc, &copy(1, WALL), &m8, m8.profile(true));
    // The hole is built again as deep as it is, its thread as long.
    assert_part(&spec, 8.0, 1.0);
    assert_eq!(unthreaded(&doc, uid), Vec::<String>::new());
}

#[test]
fn a_cosmetic_taper_threads_cone_is_that_of_the_copys_size() {
    let rc = json!({"standard": "iso_taper", "designation": "Rc 3/4"});
    let mut doc = threaded_hole(22.0, &rc, &json!({"taper": true}));
    let face = copy(1, WALL);
    round(&doc, &face, 11.0, 20.0);
    add(&mut doc, &pattern(&["F3", "F4"], 2, 50.0));

    let small = lookup(ThreadStandard::IsoTaper, "Rc 1/4").unwrap();
    let start = small.taper_start(true).unwrap();
    assert_cut(&doc, &face, &small, start);
    let threads = listed(&doc);
    let thread = threads
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads:?}"));
    assert_eq!(thread["designation"], "Rc 1/4", "{thread}");
    for (key, wanted) in [
        ("start_major_diameter", start.0),
        ("start_minor_diameter", start.1),
    ] {
        let value = thread[key].as_f64().unwrap();
        assert!((value - wanted).abs() < 1e-9, "{key}: {thread}");
    }
}

#[test]
fn a_copy_with_no_size_that_small_is_left_without_its_thread() {
    // 90 %: copy 1 (1.08 mm) takes M1, copy 2 (0.972 mm) has no size.
    for modeled in [true, false] {
        let mut doc = threaded_hole(1.0, &json!({"designation": "M1.2"}), &json!({}));
        let mut thread = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                                "thread": {"designation": "M1.2"}});
        thread["modeled"] = json!(modeled);
        doc.edit_feature(FeatureUid(4), &def(thread)).unwrap();
        round(&doc, &copy(1, WALL), 0.9, 20.0);
        round(&doc, &copy(2, WALL), 0.81, 20.0);
        let uid = add(&mut doc, &pattern(&["F3", "F4"], 3, 90.0));

        assert_eq!(
            unthreaded(&doc, uid),
            [
                "copy 2 is left without its thread: its thread has no standard size as small as \
              the scaled copy in the same series"
            ],
        );
        if modeled {
            let m1 = metric("M1");
            assert_cut(&doc, &copy(1, WALL), &m1, m1.profile(true));
            assert_eq!(cut(&doc, &copy(2, WALL)), None);
        } else {
            let threads = listed(&doc);
            let mut faces: Vec<&str> = threads
                .iter()
                .map(|t| t["face"].as_str().unwrap())
                .collect();
            faces.sort_unstable();
            assert_eq!(faces, [WALL.to_owned(), copy(1, WALL)]);
        }
    }
}

#[test]
fn copies_of_the_originals_size_are_threaded_as_before() {
    let m10 = json!({"designation": "M10", "class": "6H"});
    let mut doc = threaded_hole(8.5, &m10, &json!({"modeled": true, "length": 8}));
    for k in 1..=2 {
        round(&doc, &copy(k, WALL), 8.5, 20.0);
    }
    let uid = add(&mut doc, &pattern(&["F3", "F4"], 3, 100.0));
    let m10 = metric("M10");
    for k in 1..=2 {
        let spec = assert_cut(&doc, &copy(k, WALL), &m10, m10.profile(true));
        assert_part(&spec, 8.0, 0.0);
    }
    assert_eq!(unthreaded(&doc, uid), Vec::<String>::new());
}

#[test]
fn a_mirrors_smaller_image_has_a_smaller_thread_the_other_way() {
    let m10 = json!({"designation": "M10", "class": "6H"});
    let part = json!({"modeled": true, "length": 10, "offset": 5});
    let mut doc = threaded_hole(8.5, &m10, &part);
    // The image is the hole itself scaled whole, not one built again.
    round(&doc, &copy(1, WALL), 6.8, 16.0);
    add(
        &mut doc,
        &json!({"type": "mirror", "objects": {"type": "features", "features": ["F3", "F4"]},
                "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]},
                "scale": 0.8, "scale_about": "contact"}),
    );
    let m8 = metric("M8");
    let spec = assert_cut(&doc, &copy(1, WALL), &m8, m8.profile(true));
    assert_part(&spec, 8.0, 4.0);
    assert!(spec.contains(" right false "), "{spec}");
}

#[test]
fn a_smaller_boss_has_a_shorter_thread_of_its_size() {
    let mut doc = block().doc;
    doc.kernel().measures.set(true);
    round(&doc, SHAFT, 10.0, 20.0);
    round(&doc, &copy(1, SHAFT), 5.0, 10.0);
    add(
        &mut doc,
        &json!({"type": "cylinder", "plane": {"body": "F2.b0", "face": TOP}, "center": [0, 0],
                "diameter": 10, "height": 20, "operation": "join", "participants": ["F2.b0"]}),
    );
    let m10 = json!({"designation": "M10", "class": "6g"});
    let part = json!({"modeled": true, "length": 10, "offset": 2});
    thread(&mut doc, SHAFT, &m10, &part);
    // Optimized too: the thread's own faces are not copied scaled.
    let mut half = pattern(&["F3", "F4"], 2, 50.0);
    half["compute"] = json!("optimized");
    add(&mut doc, &half);
    let m5 = metric("M5");
    let spec = assert_cut(&doc, &copy(1, SHAFT), &m5, m5.profile(false));
    assert_part(&spec, 5.0, 1.0);
}

#[test]
fn a_thread_is_not_scaled_without_the_feature_it_is_on() {
    let m10 = json!({"designation": "M10", "class": "6H"});
    let mut doc = threaded_hole(8.5, &m10, &json!({}));
    let uid = doc
        .add_feature(&def(pattern(&["F4"], 2, 80.0)), None)
        .unwrap()
        .uid;
    assert_eq!(
        doc.status(uid),
        Some(&FeatureStatus::failed(
            "a thread is scaled only together with the feature it is on: add that feature to the \
             pattern"
        ))
    );
}
