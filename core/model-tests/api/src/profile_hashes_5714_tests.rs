// SPDX-License-Identifier: MIT
//! Profile hashes kept per sketch evaluation (mitcad#5714): the `profiles`
//! query's `hash` is worked out once for a sketch's output and given again
//! while the sketch's evaluation stays the same (the marker rolled back and
//! forward, a refresh's second read), and anew once the sketch changes.

use std::cell::Cell;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureUid, ProfileHashKind, RegionKey};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A rectangle `width` wide, 60 high.
fn rectangle(width: f64) -> Value {
    json!({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, 0]},
        {"id": "p2", "type": "point", "at": [width, 0]},
        {"id": "p3", "type": "point", "at": [width, 60]},
        {"id": "p4", "type": "point", "at": [0, 60]},
        {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
        {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
        {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]})
}

/// Sketch F1's regions with their hashes, by region key.
fn hashes(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    let answer = query(doc, json!({"query": "profiles", "hashes": true}));
    let mut found: Vec<(String, String)> = answer
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["sketch"] == json!("F1"))
        .map(|row| {
            (
                row["region"].as_str().unwrap().to_owned(),
                row["hash"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{row}"))
                    .to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

/// The hash worked out afresh from the sketch's output.
fn made(doc: &Document<MockKernel>, region: &str) -> String {
    let key: RegionKey = region.parse().unwrap();
    let (frame, region) = doc.profile_region(FeatureUid(1), &key).unwrap();
    mitcad_model_api::profile_hash(&frame, region)
}

#[test]
fn the_profiles_hashes_follow_the_sketch_not_the_marker() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": rectangle(100.0)}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [200, 0]},
            {"id": "c2", "type": "circle", "center": "p1", "radius": 10}]}}),
    );
    let first = hashes(&doc);
    assert_eq!(first.len(), 1, "{first:?}");
    for (region, hash) in &first {
        assert_eq!(*hash, made(&doc, region), "{region}");
    }
    // Read again, with the marker rolled back before the second sketch and
    // forward again: the same hashes, as the sketch's face is the same.
    assert_eq!(hashes(&doc), first);
    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    assert_eq!(hashes(&doc), first);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(hashes(&doc), first);

    // The rectangle made wider: another hash, the one its output gives.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": rectangle(120.0)}),
    );
    let wider = hashes(&doc);
    assert_eq!(wider.len(), 1, "{wider:?}");
    assert_ne!(wider, first);
    for (region, hash) in &wider {
        assert_eq!(*hash, made(&doc, region), "{region}");
    }
    // And the first one again after an undo.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(hashes(&doc), first);
}

#[test]
fn a_hash_is_made_once_per_sketch_evaluation_and_kind() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": rectangle(100.0)}),
    );
    let region: RegionKey = hashes(&doc)[0].0.parse().unwrap();
    let made = Cell::new(0);
    let ask = |doc: &Document<MockKernel>, kind: ProfileHashKind| {
        doc.kept_profile_hash(FeatureUid(1), &region, kind, || {
            made.set(made.get() + 1);
            Some(format!("made {}", made.get()))
        })
    };
    // The profiles query above kept the region's hash: not made again.
    let kept = ask(&doc, ProfileHashKind::Region);
    assert_eq!(made.get(), 0);
    assert_eq!(kept, Some(hashes(&doc)[0].1.clone()));
    // The pieces' hash is another one, made once.
    assert_eq!(ask(&doc, ProfileHashKind::Pieces), Some("made 1".into()));
    assert_eq!(ask(&doc, ProfileHashKind::Pieces), Some("made 1".into()));
    assert_eq!(made.get(), 1);
    // The sketch changed: made again for its new evaluation.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": rectangle(120.0)}),
    );
    let region_now: RegionKey = hashes(&doc)[0].0.parse().unwrap();
    assert_eq!(region_now, region, "the same curves bound it");
    assert_eq!(ask(&doc, ProfileHashKind::Pieces), Some("made 2".into()));
    // A sketch that is not there keeps nothing.
    let none = doc.kept_profile_hash(FeatureUid(99), &region, ProfileHashKind::Region, || None);
    assert_eq!(none, None);
}
