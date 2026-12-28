// SPDX-License-Identifier: MIT
//! A pattern at a Size per Step of a hole, its pattern, a cosmetic Thread
//! feature on the first hole and the thread's own pattern (mitcad#7129), with
//! the mock kernel: the thread goes on the scaled copies by their places, and
//! the `threads` query lists it there at the size each copy takes, straight
//! and tapering, and on the copies of the body. A copy no size is small enough
//! for has no thread, and none is listed on it.
//!
//! The real kernel's: `tools/cli/scaled-placed-threads-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::thread_table::{ThreadStandard, lookup};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
/// How many holes there are along X, and how far apart, the first at x 8.
const HOLES: u32 = 3;
const APART: f64 = 16.0;
/// How far along Y the rows are from one another, the first at y 20.
const ROWS: f64 = 14.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// The Rectangular Pattern of feature `uid` alone over the holes of a row.
fn over_the_holes(uid: &str) -> Value {
    json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": [uid]},
           "direction1": {"axis": "x", "quantity": HOLES, "distance": APART},
           "distance_type": "spacing"})
}

/// The wall of the `k`th hole of row `row` by its name: the copies along X
/// are Pattern1's (F4), the rows the outer pattern's (F7).
fn hole(row: u32, k: u32) -> String {
    let first = if k == 0 {
        WALL.to_owned()
    } else {
        format!("F4:inst{k}({WALL})")
    };
    if row == 0 {
        first
    } else {
        format!("F7:inst{row}({first})")
    }
}

/// The holes of the first `rows` rows, in the order of their names.
fn holes(rows: u32) -> Vec<String> {
    let mut all: Vec<String> = (0..rows)
        .flat_map(|row| (0..HOLES).map(move |k| hole(row, k)))
        .collect();
    all.sort();
    all
}

/// The block with Hole1 (F3), `diameter` across, through it at (8, 20),
/// Pattern1 (F4) of the hole, Thread1 (F5), `thread`'s fields, on the first
/// hole's wall, Pattern2 (F6) of the thread alone over the same places, and
/// Pattern3 (F7) of these four, `rows` rows along Y, each `size_step` % of
/// the one before. A copy of the hole is built again: as deep as the hole.
fn rows(diameter: f64, thread: &Value, rows: u32, size_step: f64) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures.set(true);
    for row in 0..rows {
        for k in 0..HOLES {
            let scaled = (size_step / 100.0).powi(i32::try_from(row).unwrap());
            doc.kernel().face_cylinders.borrow_mut().insert(
                hole(row, k),
                Cylinder {
                    axis: Axis {
                        origin: [
                            8.0 + APART * f64::from(k),
                            20.0 + ROWS * f64::from(row),
                            0.0,
                        ],
                        direction: [0.0, 0.0, 1.0],
                    },
                    radius: diameter / 2.0 * scaled,
                    length: 20.0,
                    internal: true,
                },
            );
        }
    }
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                          "points": [[8, 20, 20]]}}),
    );
    add(&mut doc, &over_the_holes("F3"));
    let mut feature = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                             "location": "low_end"});
    for (key, value) in thread.as_object().unwrap() {
        feature[key] = value.clone();
    }
    assert_eq!(add(&mut doc, &feature), FeatureUid(5));
    assert_eq!(add(&mut doc, &over_the_holes("F5")), FeatureUid(6));
    let outer = json!({"type": "rectangular_pattern",
        "objects": {"type": "features", "features": ["F3", "F4", "F5", "F6"]},
        "direction1": {"axis": "y", "quantity": rows, "distance": ROWS, "size_step": size_step},
        "distance_type": "spacing"});
    assert_eq!(add(&mut doc, &outer), FeatureUid(7));
    doc
}

fn m10() -> Value {
    json!({"thread": {"designation": "M10", "class": "6H"}})
}

/// Pattern4 (F8) of the body: one copy, `size` % of it.
fn copy_the_body(doc: &mut Document<MockKernel>, size: f64) {
    let pattern = json!({"type": "rectangular_pattern",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "direction1": {"axis": "x", "quantity": 2, "distance": 100, "size_step": size},
        "distance_type": "spacing"});
    assert_eq!(add(doc, &pattern), FeatureUid(8));
}

/// The cosmetic threads the query lists.
fn threads(doc: &Document<MockKernel>) -> Vec<Value> {
    let query = json!({"query": "threads", "cosmetic": true}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

/// The faces of the listed threads, in the order of their names.
fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let mut faces: Vec<String> = threads(doc)
        .iter()
        .map(|t| t["face"].as_str().unwrap().to_owned())
        .collect();
    faces.sort();
    faces
}

fn thread_on(doc: &Document<MockKernel>, face: &str) -> Value {
    let threads = threads(doc);
    threads
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads:?}"))
        .clone()
}

/// Checks that Thread1 is on each hole of row `row` as `designation`, over
/// the whole of it, about its axis.
fn assert_row(doc: &Document<MockKernel>, row: u32, designation: &str) {
    for k in 0..HOLES {
        let thread = thread_on(doc, &hole(row, k));
        assert_eq!(thread["feature"], "F5", "{thread}");
        assert_eq!(thread["designation"], designation, "{thread}");
        let axis = [8.0 + APART * f64::from(k), 20.0 + ROWS * f64::from(row)];
        for (key, z) in [("start", 0.0), ("end", 20.0)] {
            let at: [f64; 3] = std::array::from_fn(|i| thread[key][i].as_f64().unwrap());
            assert!(
                (0..3).all(|i| (at[i] - [axis[0], axis[1], z][i]).abs() < 1e-9),
                "{key} not at {axis:?}, z {z}: {thread}"
            );
        }
    }
}

/// The outer pattern's warnings of copies without their thread.
fn unthreaded(doc: &Document<MockKernel>) -> Vec<String> {
    doc.warnings(FeatureUid(7))
        .iter()
        .filter(|w| w.contains("without its thread") || w.contains("is not repeated"))
        .cloned()
        .collect()
}

#[test]
fn a_thread_put_on_scaled_copies_by_their_places_is_listed_at_their_size() {
    let doc = rows(8.5, &m10(), 2, 80.0);
    assert_eq!(unthreaded(&doc), Vec::<String>::new());
    assert_eq!(faces(&doc), holes(2));
    assert_row(&doc, 0, "M10x1.5");
    assert_row(&doc, 1, "M8x1.25");
}

#[test]
fn a_taper_thread_put_there_has_the_start_diameters_of_the_copys_size() {
    let rc = json!({"thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
                    "taper": true});
    let doc = rows(22.0, &rc, 2, 50.0);
    assert_eq!(unthreaded(&doc), Vec::<String>::new());
    assert_eq!(faces(&doc), holes(2));
    for (row, designation) in [(0, "Rc 3/4"), (1, "Rc 1/4")] {
        assert_row(&doc, row, designation);
        let size = lookup(ThreadStandard::IsoTaper, designation).unwrap();
        let (major, minor, _) = size.taper_start(true).unwrap();
        for k in 0..HOLES {
            let thread = thread_on(&doc, &hole(row, k));
            for (key, wanted) in [
                ("start_major_diameter", major),
                ("start_minor_diameter", minor),
            ] {
                let value = thread[key].as_f64().unwrap();
                assert!((value - wanted).abs() < 1e-9, "{key}: {thread}");
            }
        }
    }
}

#[test]
fn a_copy_left_without_its_thread_is_not_listed() {
    // 90 %: row 1 (1.08 mm) takes M1, row 2 (0.972 mm) has no size.
    let doc = rows(1.0, &json!({"thread": {"designation": "M1.2"}}), 3, 90.0);
    let warnings = unthreaded(&doc);
    assert!(!warnings.is_empty());
    for warning in &warnings {
        assert!(
            warning.starts_with("copy 2 is left without its thread: its thread has no standard"),
            "{warning}"
        );
    }
    assert_eq!(faces(&doc), holes(2));
    assert_row(&doc, 0, "M1.2x0.25");
    assert_row(&doc, 1, "M1x0.25");
}

#[test]
fn a_copy_of_the_body_has_the_threads_at_the_size_they_take_there() {
    // At 95 % an M9 (9.5 mm). A copy of the body of the same size has that;
    // one at 95 % an M9 on both rows, the size of 9.5 mm and of 9.025 mm:
    // the size comes from the M10, not from the M9 (8.55 mm: M8).
    for (size, wanted) in [
        (100.0, ["M10x1.5", "M9x1.25"]),
        (95.0, ["M9x1.25", "M9x1.25"]),
    ] {
        let mut doc = rows(8.5, &m10(), 2, 95.0);
        copy_the_body(&mut doc, size);
        let mut all = holes(2);
        all.extend(holes(2).iter().map(|face| format!("F8:inst1({face})")));
        all.sort();
        assert_eq!(faces(&doc), all, "{size}");
        for (row, wanted) in (0..).zip(wanted) {
            for k in 0..HOLES {
                let thread = thread_on(&doc, &format!("F8:inst1({})", hole(row, k)));
                assert_eq!(thread["designation"], wanted, "{size}: {thread}");
            }
        }
    }
}
