// SPDX-License-Identifier: MIT
//! Texture sets fetched for library appearances (mitcad#4092): the
//! `appearances` query names each look's CC0 set (`online_texture`), and
//! `embed_library_texture` embeds a fetched set in the design without an
//! undo step; the file keeps it (`library_textures`) and opens with it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn listed(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "appearances"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no appearance {id}"))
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

/// The walnut set as the application sends it: the maps Poly Haven has,
/// laid as `online_texture` says.
fn walnut_set() -> Value {
    json!({
        "path": "walnut_veneer_diff_2k.jpg", "size": [1800, 1800],
        "rotation": std::f64::consts::FRAC_PI_2, "projection": "grain",
        "data": base64(&png(1)),
        "normal": {"path": "walnut_veneer_nor_gl_2k.jpg", "data": base64(&png(2))},
        "roughness": {"path": "walnut_veneer_rough_2k.jpg", "data": base64(&png(3))},
        "occlusion": {"path": "walnut_veneer_ao_2k.jpg", "data": base64(&png(4))},
        "source": {"id": "polyhaven", "asset": "walnut_veneer", "resolution": "2k",
                   "license": "CC0-1.0", "url": "https://polyhaven.com/a/walnut_veneer"}
    })
}

#[test]
fn the_library_looks_name_their_sets() {
    let doc = Document::new(MockKernel::default());
    let walnut = listed(&doc, "wood_walnut");
    assert_eq!(walnut["library"], true);
    let set = &walnut["online_texture"];
    assert_eq!(set["source"], "polyhaven");
    assert_eq!(set["source_name"], "Poly Haven");
    assert_eq!(set["asset"], "walnut_veneer");
    assert_eq!(set["url"], "https://polyhaven.com/a/walnut_veneer");
    assert_eq!(set["license"], "CC0-1.0");
    assert_eq!(set["resolution"], "2k");
    assert_eq!(set["size"], json!([1800.0, 1800.0]));
    assert_eq!(set["projection"], "grain");
    assert_eq!(set["embedded"], false);
    assert!(set["bytes"].as_u64().unwrap() > 1_000_000);
    // Walnut has no texture of its own before a set is embedded.
    assert!(walnut.get("texture").is_none(), "{walnut}");
    // A metal names an ambientCG set, laid from the three axes.
    let steel = &listed(&doc, "steel_satin")["online_texture"];
    assert_eq!(steel["source"], "ambientcg");
    assert_eq!(steel["url"], "https://ambientcg.com/view?id=Metal009");
    assert_eq!(steel["projection"], "box");
    // A gloss paint and glass name none.
    for id in ["paint_red", "glass_clear"] {
        assert!(listed(&doc, id).get("online_texture").is_none(), "{id}");
    }
}

#[test]
fn an_embedded_set_is_no_undo_step_and_undo_keeps_it() {
    let mut doc = Document::new(MockKernel::default());
    doc.mark_saved();
    // A step of the user's before the set arrives.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "mine", "name": "Mine"}),
    );
    let answer = command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": walnut_set()}),
    );
    assert_eq!(answer["changed"], true, "{answer}");
    let walnut = listed(&doc, "wood_walnut");
    assert_eq!(walnut["library"], true);
    assert_eq!(walnut["name"], "Wood - Walnut");
    assert_eq!(walnut["online_texture"]["embedded"], true);
    let texture = &walnut["texture"];
    assert_eq!(texture["embedded"], true);
    assert_eq!(texture["image_sha256"], sha(&png(1)));
    assert_eq!(texture["normal"]["image_sha256"], sha(&png(2)));
    assert_eq!(texture["projection"], "grain");
    assert_eq!(texture["source"]["asset"], "walnut_veneer");
    // The look keeps the library's colour and parameters.
    assert_eq!(
        walnut["base_color"],
        listed(&Document::new(MockKernel::default()), "wood_walnut")["base_color"]
    );
    // The images are the design's: the views read them by the query.
    let image = query(
        &doc,
        json!({"query": "appearance_image", "id": "wood_walnut", "map": "roughness"}),
    );
    assert_eq!(image["data"], base64(&png(3)));
    // The same set again changes nothing.
    let again = command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": walnut_set()}),
    );
    assert_eq!(again["changed"], false, "{again}");
    // Undo takes back the user's step, not the set; redo too.
    assert!(doc.is_modified());
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        query(&doc, json!({"query": "appearances"}))
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"] != "mine")
    );
    assert_eq!(
        listed(&doc, "wood_walnut")["online_texture"]["embedded"],
        true
    );
    // Back at the state that was saved, the design is still modified: the
    // saved file has no set.
    assert!(doc.is_modified());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(
        listed(&doc, "wood_walnut")["online_texture"]["embedded"],
        true
    );
    // A copy of the look (New from it in Edit Appearances) takes the set,
    // its images shared.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "dark_walnut", "name": "Dark Walnut",
               "based_on": "wood_walnut"}),
    );
    assert_eq!(
        listed(&doc, "dark_walnut")["texture"]["image_sha256"],
        sha(&png(1))
    );
    // null takes the set away: the library's own look again.
    let answer = command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut", "texture": null}),
    );
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(
        listed(&doc, "wood_walnut")["online_texture"]["embedded"],
        false
    );
    assert!(listed(&doc, "wood_walnut").get("texture").is_none());
}

#[test]
fn the_design_file_keeps_the_set_and_opens_with_it() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": walnut_set()}),
    );
    // A second look sharing an image refers to it, not a copy.
    let mut steel = walnut_set();
    steel["projection"] = json!("box");
    steel["source"] = json!({"id": "ambientcg", "asset": "Metal009", "resolution": "2k",
                              "license": "CC0-1.0"});
    steel["normal"] = json!({"path": "Metal009_2K-JPG_NormalGL.jpg", "embedded": true,
                             "image_sha256": sha(&png(2))});
    command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "steel_satin", "texture": steel}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let sets = file["library_textures"].as_array().unwrap();
    // In the library's order: the steel before the walnut.
    assert_eq!(sets[0]["appearance"], "steel_satin");
    assert_eq!(sets[1]["appearance"], "wood_walnut");
    assert_eq!(sets[1]["texture"]["image"], sha(&png(1)));
    assert!(sets[1]["texture"].get("data").is_none());
    assert_eq!(sets[1]["texture"]["normal"]["image"], sha(&png(2)));
    // Each image once.
    assert_eq!(saved.matches(&base64(&png(2))).count(), 1);
    assert_eq!(file["images"].as_array().unwrap().len(), 4);
    // No library look is saved as one of the design's own.
    assert!(file.get("appearances").is_none());
    // Opened again (another machine: nothing but the file), the looks
    // have their sets.
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        listed(&loaded, "wood_walnut")["texture"],
        listed(&doc, "wood_walnut")["texture"]
    );
    assert_eq!(
        listed(&loaded, "steel_satin")["online_texture"]["embedded"],
        true
    );
    // A look a newer version's library has and this one's not is left out.
    let mut newer = file.clone();
    newer["library_textures"][0]["appearance"] = json!("titanium_brushed");
    let loaded = Document::from_json(&newer.to_string(), MockKernel::default()).unwrap();
    assert_eq!(loaded.library_looks().len(), 1);
    assert_eq!(loaded.library_looks()[0].id, "wood_walnut");
    // An image not in `images` is refused.
    let mut damaged = file.clone();
    damaged["library_textures"][1]["texture"]["image"] = json!(sha(&png(9)));
    let error = Document::from_json(&damaged.to_string(), MockKernel::default())
        .err()
        .expect("refused")
        .to_string();
    assert!(error.contains("library_textures[1]"), "{error}");
    // A design without sets is written as before.
    let plain = Document::new(MockKernel::default()).to_json();
    assert!(!plain.contains("library_textures"), "{plain}");
}

#[test]
fn only_a_library_look_with_embedded_images_takes_a_set() {
    let mut doc = Document::new(MockKernel::default());
    let error = refused(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "mine", "texture": walnut_set()}),
    );
    assert!(error.contains("mine is no library appearance"), "{error}");
    // An image by its path only: a design embeds the set.
    let error = refused(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": {"path": "walnut.jpg"}}),
    );
    assert!(error.contains("send the image's `data`"), "{error}");
    // `embedded` needs an image the design has.
    let error = refused(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "wood_walnut",
               "texture": {"path": "walnut.jpg", "embedded": true,
                           "image_sha256": sha(&png(7))}}),
    );
    assert!(error.contains("embeds no image"), "{error}");
    // Nothing changed.
    assert!(doc.library_looks().is_empty());
}
