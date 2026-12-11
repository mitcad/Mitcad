// SPDX-License-Identifier: MIT
//! A texture's images set one by one (mitcad#4093): a `displacement`
//! (height) map with its `amount` in mm, listed by `appearances` and
//! `appearance_image`, saved, opened again and taken back by undo; a set
//! whose base colour image is removed keeps its other maps; what older
//! versions refuse.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::appearance::{DEFAULT_DISPLACEMENT_AMOUNT, TextureMap};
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

fn listed(doc: &Document<MockKernel>, id: &str) -> Value {
    let all: Value =
        serde_json::from_str(&doc.query(r#"{"query": "appearances"}"#).unwrap()).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no appearance {id}"))
}

/// A small PNG file's first bytes, told apart by `tag`: what the model
/// checks of an image.
fn png(tag: u8) -> String {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 7, 2, tag]);
    mitcad_model::internal::base64::encode(&bytes)
}

/// The keys a texture had before mitcad#4093, and a map's: an older
/// version (`deny_unknown_fields`) refuses any other, and needs `path`.
const OLDER_TEXTURE_KEYS: [&str; 12] = [
    "path",
    "size",
    "rotation",
    "projection",
    "data",
    "image",
    "normal",
    "roughness",
    "metalness",
    "occlusion",
    "source",
    "tint",
];
const OLDER_MAP_KEYS: [&str; 5] = ["path", "data", "image", "channel", "factor"];

/// Why an older version refuses a texture as a design file keeps it, or
/// none when it opens it.
fn older_refusal(texture: &Value) -> Option<String> {
    let texture = texture.as_object().expect("a texture object");
    if !texture.contains_key("path") {
        return Some("missing field `path`".to_owned());
    }
    for (key, value) in texture {
        if !OLDER_TEXTURE_KEYS.contains(&key.as_str()) {
            return Some(format!("unknown field `{key}`"));
        }
        if ["normal", "roughness", "metalness", "occlusion"].contains(&key.as_str()) {
            for map_key in value.as_object().expect("a map object").keys() {
                if !OLDER_MAP_KEYS.contains(&map_key.as_str()) {
                    return Some(format!("{key}: unknown field `{map_key}`"));
                }
            }
        }
    }
    None
}

/// The textures of a saved design, by appearance id.
fn saved_texture(saved: &str, id: &str) -> Value {
    let file: Value = serde_json::from_str(saved).unwrap();
    file["appearances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap_or_else(|| panic!("no appearance {id} in the file"))["texture"]
        .clone()
}

#[test]
fn a_displacement_map_round_trips_with_its_amount() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "walnut", "name": "Walnut veneer",
               "based_on": "wood_walnut", "texture": {
                   "path": "walnut-veneer.png", "data": png(1), "size": [100, 100],
                   "occlusion": {"path": "walnut-ao.png", "data": png(2)},
                   "displacement": {"path": "walnut-height.png", "data": png(3), "amount": 0.8}}}),
    );
    // Listed as the other maps are: embedded, by its digest, with its
    // amount.
    let walnut = listed(&doc, "walnut");
    let displacement = &walnut["texture"]["displacement"];
    assert_eq!(displacement["path"], "walnut-height.png", "{walnut}");
    assert_eq!(displacement["embedded"], true, "{walnut}");
    assert_eq!(displacement["amount"], 0.8, "{walnut}");
    assert!(displacement.get("data").is_none(), "{walnut}");
    let image: Value = serde_json::from_str(
        &doc.query(r#"{"query": "appearance_image", "id": "walnut", "map": "displacement"}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(image["data"], png(3));
    assert_eq!(image["format"], "png");
    assert_eq!(image["sha256"], displacement["image_sha256"]);
    // A map name it does not know is refused with the names it knows.
    let error = doc
        .query(r#"{"query": "appearance_image", "id": "walnut", "map": "height"}"#)
        .unwrap_err()
        .to_string();
    assert!(error.contains("occlusion or displacement"), "{error}");

    // Saved and opened again: the same, the amount kept.
    let saved = doc.to_json();
    let texture = saved_texture(&saved, "walnut");
    assert_eq!(texture["displacement"]["amount"], 0.8, "{texture}");
    assert_eq!(texture["displacement"]["path"], "walnut-height.png");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(listed(&loaded, "walnut"), walnut);

    // The listed texture sent back with a new amount keeps the images.
    let mut deeper = walnut["texture"].clone();
    deeper["displacement"]["amount"] = json!(1.5);
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "walnut", "texture": deeper}),
    );
    let edited = listed(&doc, "walnut");
    assert_eq!(edited["texture"]["displacement"]["amount"], 1.5);
    assert_eq!(
        edited["texture"]["displacement"]["image_sha256"],
        displacement["image_sha256"]
    );
    assert_eq!(
        edited["texture"]["image_sha256"],
        walnut["texture"]["image_sha256"]
    );
    // Undo takes it back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed(&doc, "walnut"), walnut);

    // Without an amount: none listed or saved, the default 0.5 mm.
    let mut plain = walnut["texture"].clone();
    plain["displacement"]
        .as_object_mut()
        .unwrap()
        .remove("amount");
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "walnut", "texture": plain}),
    );
    let defaulted = listed(&doc, "walnut");
    assert!(
        defaulted["texture"]["displacement"].get("amount").is_none(),
        "{defaulted}"
    );
    assert!(
        saved_texture(&doc.to_json(), "walnut")["displacement"]
            .get("amount")
            .is_none()
    );
    assert_eq!(TextureMap::default().displacement_amount(), 0.5);
    assert_eq!(DEFAULT_DISPLACEMENT_AMOUNT, 0.5);
}

#[test]
fn amounts_out_of_range_or_on_other_maps_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "relief", "name": "Relief",
               "texture": {"path": "base.png", "data": png(1),
                           "displacement": {"path": "height.png", "data": png(2), "amount": 0.5}}}),
    );
    let before = listed(&doc, "relief");
    for (amount, wanted) in [
        (
            json!(-0.1),
            "texture: displacement: the amount must be from 0 to 100 mm",
        ),
        (
            json!(150),
            "texture: displacement: the amount must be from 0 to 100 mm",
        ),
    ] {
        let mut wrong = before["texture"].clone();
        wrong["displacement"]["amount"] = amount;
        let error = refused(
            &mut doc,
            json!({"cmd": "edit_appearance", "id": "relief", "texture": wrong}),
        );
        assert!(error.contains(wanted), "{error}");
    }
    let mut wrong = before["texture"].clone();
    wrong["occlusion"] = json!({"path": "ao.png", "data": png(3), "amount": 1});
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "relief", "texture": wrong}),
    );
    assert!(
        error.contains("texture: occlusion: only the displacement map takes an amount"),
        "{error}"
    );
    // A design file with an amount out of range is refused on opening.
    let mut broken: Value = serde_json::from_str(&doc.to_json()).unwrap();
    broken["appearances"][0]["texture"]["displacement"]["amount"] = json!(-1);
    assert!(Document::from_json(&broken.to_string(), MockKernel::default()).is_err());
    assert_eq!(listed(&doc, "relief"), before);
}

#[test]
fn the_base_colour_image_removed_keeps_the_occlusion() {
    // The editor's rows (mitcad#4093): Base color set, then Ambient
    // occlusion, then Base color's image removed.
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "steel", "name": "Brushed steel",
               "based_on": "steel_satin"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel",
               "texture": {"path": "brushed.png", "data": png(1), "size": [50, 50],
                           "projection": "planar"}}),
    );
    let mut texture = listed(&doc, "steel")["texture"].clone();
    texture["occlusion"] = json!({"path": "brushed-ao.png", "data": png(2)});
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel", "texture": texture}),
    );
    let both = listed(&doc, "steel");
    let occlusion = both["texture"]["occlusion"].clone();
    assert_eq!(occlusion["embedded"], true, "{both}");

    // The base colour's image removed from the listed texture: the
    // occlusion map, the size and the projection stay.
    let mut without = both["texture"].clone();
    for key in ["path", "embedded", "image_sha256"] {
        without.as_object_mut().unwrap().remove(key);
    }
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel", "texture": without}),
    );
    let kept = listed(&doc, "steel");
    assert!(kept["texture"].get("path").is_none(), "{kept}");
    assert!(kept["texture"].get("embedded").is_none(), "{kept}");
    assert_eq!(kept["texture"]["occlusion"], occlusion, "{kept}");
    assert_eq!(kept["texture"]["size"], json!([50.0, 50.0]));
    assert_eq!(kept["texture"]["projection"], "planar");
    let error = doc
        .query(r#"{"query": "appearance_image", "id": "steel"}"#)
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no embedded texture image"), "{error}");

    // Saved and opened again without a base colour path.
    let saved = doc.to_json();
    assert!(saved_texture(&saved, "steel").get("path").is_none());
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(listed(&loaded, "steel"), kept);

    // A base colour image given back keeps the occlusion too.
    let mut again = kept["texture"].clone();
    again["path"] = json!("brushed-2.png");
    again["data"] = json!(png(3));
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel", "texture": again}),
    );
    let given = listed(&doc, "steel");
    assert_eq!(given["texture"]["path"], "brushed-2.png");
    assert_eq!(given["texture"]["occlusion"], occlusion);

    // The last image removed leaves no texture to keep: refused in words
    // (the editor sends null instead).
    let empty = json!({"size": [50, 50]});
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel", "texture": empty}),
    );
    assert!(error.contains("texture: it has no image"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "steel", "texture": null}),
    );
    assert!(listed(&doc, "steel").get("texture").is_none());
}

#[test]
fn older_versions_refuse_only_what_is_new() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "plain", "name": "Plain set",
               "texture": {"path": "base.png", "data": png(1),
                           "occlusion": {"path": "ao.png", "data": png(2)}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "relief", "name": "Relief",
               "texture": {"path": "base.png", "data": png(1),
                           "displacement": {"path": "height.png", "data": png(3), "amount": 0.3}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "maps_only", "name": "Maps only",
               "texture": {"occlusion": {"path": "ao.png", "data": png(2)}}}),
    );
    let saved = doc.to_json();
    // A set as before opens in an older version.
    assert_eq!(older_refusal(&saved_texture(&saved, "plain")), None);
    // A displacement map, and a set without a base colour image, do not.
    assert_eq!(
        older_refusal(&saved_texture(&saved, "relief")).as_deref(),
        Some("unknown field `displacement`")
    );
    assert_eq!(
        older_refusal(&saved_texture(&saved, "maps_only")).as_deref(),
        Some("missing field `path`")
    );
    // The library's woods are saved as before: none of them has the new
    // map, and each has its base colour image.
    for id in ["wood_pine", "wood_cherry", "plywood_birch"] {
        let wood = listed(&doc, id);
        assert!(wood["texture"].get("displacement").is_none(), "{id}");
        assert!(wood["texture"]["path"].is_string(), "{id}");
    }
}
