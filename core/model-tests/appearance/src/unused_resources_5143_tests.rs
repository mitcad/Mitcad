// SPDX-License-Identifier: MIT
//! Optimize Design (mitcad#5143): the `unused_resources` query lists what
//! the design keeps that nothing in it uses, with what each adds to the
//! file, and `remove_unused_resources` takes the chosen items out in one
//! undo step that recomputes nothing.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const SIDE_2: &str = "F2:side(c1[c4,c2])";
const SIDE_3: &str = "F3:side(c1[c4,c2])";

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

/// Every listed item, as the command takes them.
fn all_items(answer: &Value) -> Value {
    listed(answer)
        .into_iter()
        .map(|(kind, id)| json!({"kind": kind, "id": id}))
        .collect()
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

fn sha(bytes: &[u8]) -> String {
    mitcad_model::internal::sha256::Sha256::of(bytes).to_string()
}

/// A library look's fetched set, its images told apart by `first`.
fn library_set(asset: &str, first: u8) -> Value {
    json!({
        "path": format!("{asset}_diff_2k.jpg"), "size": [1800, 1800], "projection": "grain",
        "data": base64(&png(first)),
        "normal": {"path": format!("{asset}_nor_gl_2k.jpg"), "data": base64(&png(first + 1))},
        "roughness": {"path": format!("{asset}_rough_2k.jpg"), "data": base64(&png(first + 2))},
        "source": {"id": "polyhaven", "asset": asset, "resolution": "2k",
                   "license": "CC0-1.0", "url": format!("https://polyhaven.com/a/{asset}")}
    })
}

/// A router whose tool 1 is in the shop holder (named as a tool names
/// it, case and spaces free), writing with the shop's own post.
fn router(id: &str, controller: &str) -> Value {
    json!({
        "id": id,
        "machine": {
            "name": format!("Router {id}"),
            "controller": controller,
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

/// A post of the user's own, `id`, made from the grbl post.
fn put_post(doc: &mut Document<MockKernel>, name: &str) -> String {
    let template = query(
        doc,
        json!({"query": "cam_my_post_template", "dialect": "grbl", "name": name}),
    );
    let id = template["id"].as_str().unwrap().to_owned();
    let put = command(
        doc,
        json!({"cmd": "cam_my_post_put", "id": id, "post": template["post"]}),
    );
    put["controller"].as_str().unwrap().to_owned()
}

/// A design with one unused item of every kind and one used item of
/// every kind, each used through a different naming place: a body, a face,
/// a binding by name, a material's list, a component, a filament change, a
/// plastic rule, a profile owner, a block instance, a property, a setup, a
/// tool, a post's machine, a table lookup and a feature's value. Two
/// chains: an appearance only an unused material lists, and a user
/// parameter only an unused one refers to.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "depth", "value": 20},
            {"cmd": "set_table", "name": "Sizes", "table": {
                "columns": [{"name": "Width", "unit": "mm"}], "rows": [[30]]}},
            {"cmd": "set_table", "name": "Spares", "table": {
                "columns": [{"name": "Count", "unit": ""}], "rows": [[3]]}},
            {"cmd": "add_parameter", "name": "width_from_table", "expression": "INDEX(Sizes.Width; 1)"},
            {"cmd": "add_parameter", "name": "spare_param", "value": 5},
            {"cmd": "add_parameter", "name": "chain_a", "value": 7},
            {"cmd": "add_parameter", "name": "chain_b", "expression": "chain_a * 2"},
            {"cmd": "add_parameter", "name": "finish", "expression": "'Bound look'"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "depth"}, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "width_from_table"}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [40, 0], "width": 10, "height": 10},
            {"cmd": "add_sketch_block", "sketch": "F4", "items": ["c1", "c2", "c3", "c4"],
             "name": "Used block", "base": [40, 0]},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [60, 0], "width": 10, "height": 10},
            {"cmd": "add_sketch_block", "sketch": "F5", "items": ["c1", "c2", "c3", "c4"],
             "name": "Spare block", "base": [60, 0]},
            {"cmd": "delete_feature", "uid": "F5"},
        ]),
    );
    command(
        &mut doc,
        json!([
            // Appearances: two share a base colour image.
            {"cmd": "create_appearance", "id": "a_body", "name": "Body look",
             "texture": {"path": "shared.png", "size": [100, 100], "data": base64(&png(7))}},
            {"cmd": "create_appearance", "id": "a_unused", "name": "Unused look",
             "texture": {"path": "shared.png", "size": [100, 100], "data": base64(&png(7)),
                         "normal": {"path": "unused_nor.png", "data": base64(&png(8))}}},
            {"cmd": "create_appearance", "id": "a_face", "name": "Face look"},
            {"cmd": "create_appearance", "id": "a_bound", "name": "Bound look"},
            {"cmd": "create_appearance", "id": "a_listed", "name": "Listed look"},
            {"cmd": "create_appearance", "id": "a_component", "name": "Component look"},
            {"cmd": "create_appearance", "id": "a_filament", "name": "Filament look"},
            {"cmd": "create_appearance", "id": "a_chain", "name": "Chain look"},
            // Materials.
            {"cmd": "create_material", "id": "m_body", "name": "Body material", "density": 1.0},
            {"cmd": "create_material", "id": "m_listed", "name": "Listed material", "density": 1.0,
             "appearances": ["a_listed"]},
            {"cmd": "create_material", "id": "m_component", "name": "Component material",
             "density": 1.0, "appearances": ["a_component"]},
            {"cmd": "create_material", "id": "m_filament", "name": "Filament material", "density": 1.2},
            {"cmd": "create_material", "id": "m_rule", "name": "Rule material", "density": 1.1},
            {"cmd": "create_material", "id": "m_unused", "name": "Unused material", "density": 2.0,
             "appearance": "wood_oak"},
            {"cmd": "create_material", "id": "m_chain", "name": "Chain material", "density": 2.0,
             "appearances": ["a_chain"]},
            // A hand-set purge volume goes with its unused material.
            {"cmd": "set_purge_volumes", "volumes": [{"from": "m_unused", "to": "m_filament", "volume": 120}]},
        ]),
    );
    command(
        &mut doc,
        json!([
            // The uses.
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "a_body"},
            {"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE_2], "appearance": "a_face"},
            {"cmd": "set_body_appearance", "uid": "F3.b0", "expression": "finish"},
            {"cmd": "set_body_material", "uid": "F2.b0", "material": "m_body"},
            {"cmd": "set_body_material", "uid": "F3.b0", "material": "m_listed"},
            {"cmd": "set_component_material", "component": "C0", "material": "m_component",
             "appearance_id": "a_component"},
            {"cmd": "set_filament_changes", "changes": [
                {"height": 2.5, "material": "m_filament", "appearance": "a_filament"}]},
            {"cmd": "add_feature", "def": {"type": "plastic_rule", "rule_name": "Walls",
              "material": "Rule material", "thickness": 1.5}},
        ]),
    );
    command(
        &mut doc,
        json!([
            // Print profiles.
            {"cmd": "create_print_profile", "kind": "printer", "name": "Bench",
             "values": {"nozzle_diameter": 0.4}},
            {"cmd": "create_print_profile", "kind": "process", "name": "Spare",
             "values": {"layer_height": 0.2}},
            {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
             "value": "bench"},
            // Property types.
            {"cmd": "define_property_type", "name": "FireRating", "base": "text",
             "values": ["EI30", "EI60"]},
            {"cmd": "define_property_type", "name": "Unused Kind", "base": "text"},
            {"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Fire",
             "type": "FireRating", "value": "EI60"},
        ]),
    );
    // CAM: the shop post writes for the router, which a setup uses.
    let shop = put_post(&mut doc, "Shop post");
    put_post(&mut doc, "Spare post");
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router("router", &shop)}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router("spare-mill", "grbl")}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "router",
               "stock": {"kind": "around_bodies", "top": 1}}}),
    );
    // The holders of the user's own the design keeps, as its file holds
    // them: the router's tool names the shop holder.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let cam = file["cam"].as_object_mut().unwrap();
    cam.insert(
        "holders".to_owned(),
        json!([
            {"id": "shop-holder", "holder": {"format": "mitcad-holder", "version": 1,
             "name": "Shop Holder", "gauge_length": 60, "outline": [[10, 0], [10, -60]]}},
            {"id": "spare-holder", "holder": {"format": "mitcad-holder", "version": 1,
             "name": "Spare Holder", "gauge_length": 60, "outline": [[12, 0], [12, -60]]}}
        ]),
    );
    let machines = cam["machines"].as_array_mut().unwrap();
    let router = machines.iter_mut().find(|m| m["id"] == "router").unwrap();
    router["tools"]["tools"][0]["holder"] = json!("SHOP  holder");
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    // The library looks' sets: walnut on a face, oak only on the unused
    // material. Embedded in the open design after the file is read: the
    // save writes a set only while something uses its look, here also an
    // unused item, so the file holds both (mitcad#5142).
    command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": library_set("walnut_veneer", 1)}),
    );
    command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_oak",
               "texture": library_set("oak_veneer_01", 4)}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F3.b0", "faces": [SIDE_3],
               "appearance": "wood_walnut"}),
    );
    doc
}

/// Whether the design file holds the set of the library look `id`: the
/// save leaves out the set of a look nothing uses (mitcad#5142).
fn file_holds_set(doc: &Document<MockKernel>, id: &str) -> bool {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["library_textures"]
        .as_array()
        .is_some_and(|sets| sets.iter().any(|s| s["appearance"] == id))
}

/// What the design keeps unused: exactly these.
fn expected() -> BTreeSet<(String, String)> {
    [
        ("library_texture", "wood_oak"),
        ("appearance", "a_unused"),
        ("appearance", "a_chain"),
        ("material", "m_unused"),
        ("material", "m_chain"),
        ("print_profile", "spare"),
        ("property_type", "Unused Kind"),
        ("cam_machine", "spare-mill"),
        ("cam_post", "spare-post"),
        ("cam_holder", "spare-holder"),
        ("table", "Spares"),
        ("parameter", "spare_param"),
        ("parameter", "chain_a"),
        ("parameter", "chain_b"),
    ]
    .into_iter()
    .map(|(kind, id)| (kind.to_owned(), id.to_owned()))
    .collect()
}

fn spare_block(doc: &Document<MockKernel>) -> String {
    doc.sketch_blocks()
        .iter()
        .find(|b| b.name == "Spare block")
        .expect("the spare block is kept")
        .id
        .to_string()
}

#[test]
fn a_design_without_anything_unused_lists_nothing() {
    let doc = Document::new(MockKernel::default());
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
}

#[test]
fn the_query_lists_exactly_the_unused_items_with_their_sizes() {
    let doc = design();
    let answer = unused(&doc);
    let mut wanted = expected();
    wanted.insert(("sketch_block".to_owned(), spare_block(&doc)));
    assert_eq!(listed(&answer), wanted, "{answer}");
    // The kinds in their order, each with its total; the total of all.
    let kinds: Vec<&str> = answer["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "library_texture",
            "appearance",
            "material",
            "print_profile",
            "sketch_block",
            "property_type",
            "cam_machine",
            "cam_post",
            "cam_holder",
            "table",
            "parameter"
        ]
    );
    let mut all = 0;
    for kind in answer["kinds"].as_array().unwrap() {
        let sum: u64 = kind["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["bytes"].as_u64().unwrap())
            .sum();
        assert_eq!(kind["bytes"].as_u64().unwrap(), sum, "{kind}");
        all += sum;
    }
    assert_eq!(answer["bytes"].as_u64().unwrap(), all);
    // Names as the design shows them; no item without a size.
    assert_eq!(
        item(&answer, "library_texture", "wood_oak")["name"],
        "Wood - Oak"
    );
    assert_eq!(
        item(&answer, "material", "m_unused")["name"],
        "Unused material"
    );
    assert_eq!(
        item(&answer, "cam_holder", "spare-holder")["name"],
        "Spare Holder"
    );
    for (kind, id) in listed(&answer) {
        assert!(
            item(&answer, &kind, &id)["bytes"].as_u64().unwrap() > 0,
            "{kind} {id}"
        );
    }
    // The chains: freed by the items that alone use them.
    assert_eq!(
        item(&answer, "appearance", "a_chain")["freed_by"],
        json!([{"kind": "material", "id": "m_chain"}])
    );
    assert_eq!(
        item(&answer, "parameter", "chain_a")["freed_by"],
        json!([{"kind": "parameter", "id": "chain_b"}])
    );
    assert!(
        item(&answer, "material", "m_chain")
            .get("freed_by")
            .is_none()
    );
    // The unused appearance's size: its own normal map, not the image it
    // shares with an appearance that stays.
    let a_unused = item(&answer, "appearance", "a_unused")["bytes"]
        .as_u64()
        .unwrap();
    let normal = base64(&png(8)).len() as u64;
    assert!(a_unused > normal, "{a_unused}");
    // The oak set: in the file because the unused material uses its look,
    // freed with that material, its three images in its size.
    assert!(file_holds_set(&doc, "wood_oak"));
    assert_eq!(
        item(&answer, "library_texture", "wood_oak")["freed_by"],
        json!([{"kind": "material", "id": "m_unused"}])
    );
    let oak = item(&answer, "library_texture", "wood_oak")["bytes"]
        .as_u64()
        .unwrap();
    let images: u64 = (4..7).map(|t| base64(&png(t)).len() as u64).sum();
    assert!(oak > images, "{oak}");
}

#[test]
fn removing_every_unused_item_shortens_the_file_by_their_bytes_and_round_trips() {
    let mut doc = design();
    let before = doc.to_json();
    let answer = unused(&doc);
    let items = all_items(&answer);
    let count = items.as_array().unwrap().len();
    let result = command(
        &mut doc,
        json!({"cmd": "remove_unused_resources", "items": items}),
    );
    assert_eq!(result["bytes"], answer["bytes"]);
    let removed: BTreeSet<(String, String)> = result["removed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_owned(),
                r["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(removed, listed(&answer));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    // One undo step that recomputes nothing.
    let document = query(&doc, json!({"query": "document"}));
    assert_eq!(document["undo"], "Optimize Design", "{document}");
    let after = doc.to_json();
    // Shorter by the reported bytes, give or take the separators.
    let reported = answer["bytes"].as_u64().unwrap();
    let shrunk = (before.len() - after.len()) as i64;
    let slack = 16 * count as i64 + 64;
    assert!(
        (shrunk - reported as i64).abs() <= slack,
        "the file shrank by {shrunk}, the items were {reported} bytes"
    );
    // The shared image stays once; the removed appearance's own map, the
    // material's purge volume and the oak set's images are gone.
    let shared = sha(&png(7));
    assert_eq!(
        after.matches(&shared).count(),
        2,
        "the image and a_body's reference"
    );
    assert!(!after.contains(&sha(&png(8))));
    assert!(!after.contains(&base64(&png(8))));
    for tag in 4..7 {
        assert!(!after.contains(&base64(&png(tag))), "an oak image is kept");
    }
    let after_file: Value = serde_json::from_str(&after).unwrap();
    assert!(
        after_file.get("purge_volumes").is_none(),
        "{}",
        after_file["purge_volumes"]
    );
    for (section, id) in [
        ("appearances", "a_unused"),
        ("appearances", "a_chain"),
        ("materials", "m_unused"),
        ("materials", "m_chain"),
        ("print_profiles", "spare"),
    ] {
        assert!(
            !after_file[section]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["id"] == id),
            "{section} keeps {id}"
        );
    }
    // What stays is untouched: the used items are all there.
    for id in [
        "a_body",
        "a_face",
        "a_bound",
        "a_listed",
        "a_component",
        "a_filament",
    ] {
        assert!(doc.appearance(id).is_some(), "{id}");
    }
    assert_eq!(doc.library_looks().len(), 1);
    assert_eq!(doc.library_looks()[0].id, "wood_walnut");
    assert_eq!(doc.sketch_blocks().len(), 1);
    // The file reopens and round-trips.
    let reopened = Document::from_json(&after, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), after);
    // Undo brings every item back as it was; redo removes them again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(listed(&unused(&doc)), listed(&answer));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), after);
}

#[test]
fn an_item_in_use_an_unknown_one_and_none_are_refused_and_nothing_is_removed() {
    let mut doc = design();
    let before = doc.to_json();
    for (items, expected) in [
        (
            json!([{"kind": "appearance", "id": "a_unused"}, {"kind": "appearance", "id": "a_body"}]),
            "The appearance Body look is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "material", "id": "m_body"}]),
            "The material Body material is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "library_texture", "id": "wood_walnut"}]),
            "is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "table", "id": "Sizes"}]),
            "The table Sizes is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "cam_holder", "id": "shop-holder"}]),
            "The tool holder Shop Holder is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "parameter", "id": "depth"}]),
            "The user parameter depth is in use: nothing was removed.",
        ),
        // Only the unused material uses the chain's appearance: alone it is
        // in use, with the material it goes.
        (
            json!([{"kind": "appearance", "id": "a_chain"}]),
            "The appearance Chain look is in use: nothing was removed.",
        ),
        (
            json!([{"kind": "material", "id": "no_such"}]),
            "The design has no material no_such.",
        ),
        (
            json!([{"kind": "colour", "id": "a_unused"}]),
            "There is no kind of unused item called colour",
        ),
        (json!([]), "Choose at least one unused item to remove."),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "remove_unused_resources", "items": items}),
        );
        assert!(error.contains(expected), "{items}: {error}");
        assert_eq!(doc.to_json(), before, "{items}");
    }
    // The chain goes whole: the material, then its appearance with it.
    command(
        &mut doc,
        json!({"cmd": "remove_unused_resources", "items": [
            {"kind": "appearance", "id": "a_chain"}, {"kind": "material", "id": "m_chain"}]}),
    );
    assert!(doc.appearance("a_chain").is_none());
    let answer = unused(&doc);
    assert!(!listed(&answer).contains(&("appearance".to_owned(), "a_chain".to_owned())));
    // So does the parameter chain.
    command(
        &mut doc,
        json!({"cmd": "remove_unused_resources", "items": [
            {"kind": "parameter", "id": "chain_a"}, {"kind": "parameter", "id": "chain_b"}]}),
    );
    let parameters = query(&doc, json!({"query": "parameters"}));
    assert!(!parameters.to_string().contains("chain_a"), "{parameters}");
}

/// The reporter's case (GitHub mitcad/Mitcad#1699): a textured library
/// look set on a body, then the body back to Default. The save leaves the
/// set out already (mitcad#5142): the file is as small as it was before the
/// look was applied and Optimize Design has nothing to list.
#[test]
fn a_library_look_set_back_to_default_frees_its_set() {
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
    let plain = doc.to_json();
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "wood_walnut"}),
    );
    command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": library_set("walnut_veneer", 1)}),
    );
    // Used: nothing to list.
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    assert!(!file_holds_set(&doc, "wood_walnut"));
    assert_eq!(doc.to_json().len(), plain.len());
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    // The open design keeps the set for undo: back on the body, the file
    // holds it again.
    assert_eq!(doc.library_looks().len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(file_holds_set(&doc, "wood_walnut"));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
}
