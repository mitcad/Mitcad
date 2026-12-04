// SPDX-License-Identifier: MIT
//! Components not sectioned in drawings (mitcad#3135): a manifest's
//! `not_sectioned` on the library (every component) and on a component
//! (over the library's, both ways), sectioned by default; a value that is
//! not true or false refuses the manifest with the reason.

use serde_json::{Value, json};

use crate::library::manifest::{Manifest, read_json};

/// A library of bearing parts: `ball` not sectioned, `ring` sectioned by
/// its own `false`, `pin` taking the library's.
fn bearings_manifest(library: Option<Value>) -> Value {
    let mut manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-bearings",
    "name": "Test bearings", "license": "CC0-1.0",
    "components": [
        {"id": "ball", "path": "parts/ball.mitcad", "name": "Ball", "not_sectioned": true},
        {"id": "ring", "path": "parts/ring.mitcad", "name": "Ring", "not_sectioned": false},
        {"id": "pin", "path": "parts/pin.mitcad", "name": "Pin"}
    ]});
    if let Some(flag) = library {
        manifest["not_sectioned"] = flag;
    }
    manifest
}

fn manifest(value: &Value) -> Result<Manifest, String> {
    read_json(value.to_string().as_bytes(), "mitcad-library.json")
}

fn flags(manifest: &Manifest) -> Vec<(&str, bool)> {
    manifest
        .components
        .iter()
        .map(|c| (c.id.as_str(), manifest.not_sectioned_of(c)))
        .collect()
}

#[test]
fn the_library_flag_and_a_components_override_both_ways() {
    let whole = manifest(&bearings_manifest(Some(json!(true)))).unwrap();
    assert!(whole.problems().is_ok(), "{:?}", whole.problems());
    assert_eq!(
        flags(&whole),
        [("ball", true), ("ring", false), ("pin", true)]
    );
    let cut = manifest(&bearings_manifest(Some(json!(false)))).unwrap();
    assert_eq!(
        flags(&cut),
        [("ball", true), ("ring", false), ("pin", false)]
    );
    // Left out: sectioned by default, and written back without it.
    let default = manifest(&bearings_manifest(None)).unwrap();
    assert_eq!(default.not_sectioned, None);
    assert_eq!(
        flags(&default),
        [("ball", true), ("ring", false), ("pin", false)]
    );
    let again: Manifest = serde_json::from_value(serde_json::to_value(&whole).unwrap()).unwrap();
    assert_eq!(again, whole);
    let written = serde_json::to_value(&default).unwrap();
    assert_eq!(written.get("not_sectioned"), None);
    assert_eq!(written["components"][2].get("not_sectioned"), None);
}

#[test]
fn a_malformed_flag_is_refused_with_the_reason() {
    for bad in [json!("yes"), json!(1), json!(null)] {
        let error = manifest(&bearings_manifest(Some(bad.clone()))).unwrap_err();
        assert!(
            error.contains("not_sectioned is true or false, not "),
            "{error}"
        );
        let mut value = bearings_manifest(None);
        value["components"][2]["not_sectioned"] = bad;
        let error = manifest(&value).unwrap_err();
        assert!(
            error.contains("not_sectioned is true or false, not "),
            "{error}"
        );
    }
}
