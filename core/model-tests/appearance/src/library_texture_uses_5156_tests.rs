// SPDX-License-Identifier: MIT
//! One use finder for the texture sets of library looks (mitcad#5156): the
//! save (mitcad#5142) and Optimize Design (mitcad#5143) decide "used" the
//! same way. The save removes nothing together with a look, so a use from
//! inside an item that is unused itself keeps the set until Optimize
//! Design removes both; the default material's look is always used; a
//! name in quotes keeps a set in both, also after an unpaired apostrophe.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn unused(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "unused_resources"}))
}

/// The listed items as (kind, id).
fn listed(answer: &Value) -> BTreeSet<(String, String)> {
    answer["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|kind| {
            let key = kind["kind"].as_str().unwrap().to_owned();
            kind["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |item| (key.clone(), item["id"].as_str().unwrap().to_owned()))
        })
        .collect()
}

/// The listed library looks' sets, sorted.
fn listed_sets(answer: &Value) -> Vec<String> {
    listed(answer)
        .into_iter()
        .filter(|(kind, _)| kind == "library_texture")
        .map(|(_, id)| id)
        .collect()
}

fn item<'a>(answer: &'a Value, kind: &str, id: &str) -> &'a Value {
    answer["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["kind"] == kind)
        .flat_map(|k| k["items"].as_array().unwrap())
        .find(|i| i["id"] == id)
        .unwrap_or_else(|| panic!("{kind} {id} is not listed: {answer}"))
}

/// A small PNG file's first bytes, told apart by `tag`: what the model
/// checks of an embedded image.
fn png(tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', tag, 2, 3]);
    bytes
}

fn base64(bytes: &[u8]) -> String {
    mitcad_model::internal::base64::encode(bytes)
}

/// A library look's fetched set, its images told apart by `first`.
fn library_set(asset: &str, first: u8) -> Value {
    json!({
        "path": format!("{asset}_diff_2k.jpg"), "size": [1800, 1800], "projection": "grain",
        "data": base64(&png(first)),
        "normal": {"path": format!("{asset}_nor_gl_2k.jpg"), "data": base64(&png(first + 1))},
        "source": {"id": "polyhaven", "asset": asset, "resolution": "2k",
                   "license": "CC0-1.0", "url": format!("https://polyhaven.com/a/{asset}")}
    })
}

fn embed(doc: &mut Document<MockKernel>, look: &str, set: Value) {
    let answer = command(
        doc,
        json!({"cmd": "embed_library_texture", "appearance": look, "texture": set}),
    );
    assert_eq!(answer["changed"], true, "{answer}");
}

/// A 20 x 20 x 20 block (F2.b0) on a rectangle on XY, without a material
/// of its own.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// The looks whose sets a saved design file keeps, sorted.
fn kept_sets(doc: &Document<MockKernel>) -> Vec<String> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut looks: Vec<String> = file
        .get("library_textures")
        .and_then(Value::as_array)
        .map(|sets| {
            sets.iter()
                .map(|s| s["appearance"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default();
    looks.sort();
    looks
}

#[test]
fn a_set_only_an_unused_material_lists_stays_until_the_material_goes() {
    let mut doc = block();
    embed(&mut doc, "wood_walnut", library_set("walnut_veneer", 1));
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "m_spare", "name": "Spare material",
               "density": 0.7, "appearances": ["wood_walnut"]}),
    );
    // The save removes nothing with the look: the material stays in the
    // file and lists it, so the set is kept.
    assert_eq!(kept_sets(&doc), ["wood_walnut"]);
    // Optimize Design lists both: the set is freed by the material.
    let answer = unused(&doc);
    assert_eq!(
        listed(&answer),
        BTreeSet::from([
            ("library_texture".to_owned(), "wood_walnut".to_owned()),
            ("material".to_owned(), "m_spare".to_owned()),
        ])
    );
    assert_eq!(
        item(&answer, "library_texture", "wood_walnut")["freed_by"],
        json!([{"kind": "material", "id": "m_spare"}])
    );
    // Alone, the set is in use, as the save says.
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "remove_unused_resources",
               "items": [{"kind": "library_texture", "id": "wood_walnut"}]}),
    );
    assert!(error.contains("is in use: nothing was removed."), "{error}");
    assert_eq!(doc.to_json(), before);

    // The material deleted on its own: now nothing uses the look, for the
    // save and for Optimize Design alike. The save leaves the set out, so
    // Optimize Design has nothing to list (the file does not hold it).
    command(&mut doc, json!({"cmd": "delete_material", "id": "m_spare"}));
    assert!(kept_sets(&doc).is_empty());
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    // The open design keeps the set for undo.
    assert_eq!(doc.library_looks().len(), 1);
}

#[test]
fn the_default_materials_look_keeps_its_set_in_both() {
    // The block has no material: it shows the default material's look,
    // that of steel (satin steel).
    let mut doc = block();
    embed(&mut doc, "steel_satin", library_set("satin_steel", 1));
    embed(&mut doc, "wood_walnut", library_set("walnut_veneer", 3));
    // Satin steel is used, walnut is not: the save keeps the one and
    // leaves the other out, so Optimize Design lists neither.
    assert_eq!(kept_sets(&doc), ["steel_satin"]);
    assert!(listed_sets(&unused(&doc)).is_empty());
    // Optimize Design refuses to remove the used set and removes the
    // unused one.
    let error = refused(
        &mut doc,
        json!({"cmd": "remove_unused_resources",
               "items": [{"kind": "library_texture", "id": "steel_satin"}]}),
    );
    assert!(error.contains("is in use: nothing was removed."), "{error}");
    command(
        &mut doc,
        json!({"cmd": "remove_unused_resources",
               "items": [{"kind": "library_texture", "id": "wood_walnut"}]}),
    );
    assert_eq!(doc.library_looks().len(), 1);
    assert_eq!(kept_sets(&doc), ["steel_satin"]);
}

#[test]
fn a_quoted_name_keeps_the_set_in_both_also_after_an_apostrophe() {
    let mut doc = block();
    embed(&mut doc, "wood_walnut", library_set("walnut_veneer", 1));
    embed(&mut doc, "wood_oak", library_set("oak_veneer_01", 3));
    // A name that quotes the walnut look after an apostrophe: when in
    // doubt, the look is used, by the save and by Optimize Design alike.
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": "F2.b0", "name": "Bob's 'Wood - Walnut' block"}),
    );
    assert_eq!(kept_sets(&doc), ["wood_walnut"]);
    // Oak is left out by the save and so not listed; walnut is in use for
    // Optimize Design too.
    assert!(listed_sets(&unused(&doc)).is_empty());
    let error = refused(
        &mut doc,
        json!({"cmd": "remove_unused_resources",
               "items": [{"kind": "library_texture", "id": "wood_walnut"}]}),
    );
    assert!(error.contains("is in use: nothing was removed."), "{error}");
}
