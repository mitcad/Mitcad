// SPDX-License-Identifier: MIT
//! A texture's tint (mitcad#3712): a colour that multiplies the base
//! colour image, so one grain set gives every wood. Set by
//! `create_appearance` and `edit_appearance`, kept from `based_on` and
//! when the listed texture is sent back, listed by the `appearances`
//! query, saved in the design file and shown by the comparison of
//! versions. The base colour keeps its meaning; the display colour is
//! the base colour tinted.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::appearance::{linear_to_srgb, srgb_to_linear};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_diff::diff_states;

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

fn colour(value: &Value) -> [f64; 3] {
    let v = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is no colour"));
    [0, 1, 2].map(|i| v[i].as_f64().unwrap())
}

/// The base colour tinted in linear light, as the display colour is.
fn tinted(base: [f64; 3], tint: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| linear_to_srgb(srgb_to_linear(base[i]) * srgb_to_linear(tint[i])))
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// A small PNG file's first bytes: what the model checks of an image.
fn png() -> String {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 7, 2, 3]);
    mitcad_model::internal::base64::encode(&bytes)
}

const WALNUT: [f64; 3] = [0.36, 0.24, 0.15];

#[test]
fn a_walnut_made_from_cherrys_grain_is_tinted() {
    // The reported case: Cherry's grain set with a walnut tint.
    let mut doc = Document::new(MockKernel::default());
    let cherry = listed(&doc, "wood_cherry");
    assert!(cherry["texture"].get("tint").is_none(), "{cherry}");
    let mut texture = cherry["texture"].clone();
    texture["tint"] = json!(WALNUT);
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "walnut_grain", "name": "Wood - Walnut (grain)",
               "based_on": "wood_cherry", "roughness": 0.45, "texture": texture}),
    );
    let walnut = listed(&doc, "walnut_grain");
    // Cherry's images (the same digests), its base colour, the tint.
    assert_eq!(walnut["texture"]["tint"], json!(WALNUT), "{walnut}");
    assert_eq!(
        walnut["texture"]["image_sha256"],
        cherry["texture"]["image_sha256"]
    );
    assert_eq!(
        walnut["texture"]["normal"]["image_sha256"],
        cherry["texture"]["normal"]["image_sha256"]
    );
    assert_eq!(walnut["base_color"], cherry["base_color"]);
    // The display colour (views without textures, exports, drawings) is
    // the base colour tinted, darker than Cherry's.
    let base = colour(&cherry["base_color"]);
    let shown = colour(&walnut["display_color"]);
    assert!(close(shown, tinted(base, WALNUT)), "{shown:?}");
    assert!((0..3).all(|i| shown[i] < base[i]), "{shown:?}");
    // The library's woods are as they were.
    assert_eq!(cherry["display_color"], cherry["base_color"]);

    // A copy based on the tinted one keeps the tint; the listed texture
    // sent back keeps it too (a change of the size only).
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "walnut_copy", "name": "Walnut copy",
               "based_on": "walnut_grain"}),
    );
    assert_eq!(
        listed(&doc, "walnut_copy")["texture"]["tint"],
        json!(WALNUT)
    );
    let mut resized = listed(&doc, "walnut_copy")["texture"].clone();
    resized["size"] = json!([500, 500]);
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "walnut_copy", "texture": resized}),
    );
    let copy = listed(&doc, "walnut_copy");
    assert_eq!(copy["texture"]["tint"], json!(WALNUT));
    assert_eq!(copy["texture"]["size"], json!([500.0, 500.0]));
}

#[test]
fn a_tint_is_edited_saved_opened_compared_and_checked() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "grain", "name": "Grain", "base_color": [0.8, 0.6, 0.4],
               "texture": {"path": "grain.png", "data": png()}}),
    );
    // Without a tint: listed without one, the display colour the base
    // colour, the file without the field (older versions open it).
    let plain = listed(&doc, "grain");
    assert!(plain["texture"].get("tint").is_none(), "{plain}");
    assert_eq!(plain["display_color"], plain["base_color"]);
    assert!(!doc.to_json().contains("\"tint\""));

    // Set by edit_appearance.
    let before = doc.state().clone();
    let mut texture = plain["texture"].clone();
    texture["tint"] = json!([0.5, 0.25, 1.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "grain", "texture": texture}),
    );
    let edited = listed(&doc, "grain");
    assert_eq!(edited["texture"]["tint"], json!([0.5, 0.25, 1.0]));
    assert_eq!(edited["base_color"], json!([0.8, 0.6, 0.4]));
    assert!(close(
        colour(&edited["display_color"]),
        tinted([0.8, 0.6, 0.4], [0.5, 0.25, 1.0])
    ));
    // The comparison of versions shows it.
    let diff = format!("{:?}", diff_states(&before, doc.state()).appearances);
    assert!(diff.contains("tint"), "{diff}");

    // Saved and opened again: the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["appearances"][0]["texture"]["tint"],
        json!([0.5, 0.25, 1.0]),
        "{saved}"
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(listed(&loaded, "grain"), edited);

    // Undo takes it back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(listed(&doc, "grain")["texture"].get("tint").is_none());
    command(&mut doc, json!({"cmd": "redo"}));

    // Out of range: refused in words, nothing changes.
    let mut wrong = edited["texture"].clone();
    wrong["tint"] = json!([0.5, 1.5, 0.5]);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "grain", "texture": wrong}),
    );
    assert!(
        error.contains("texture: tint: color components must be between 0 and 1"),
        "{error}"
    );
    let mut short = edited["texture"].clone();
    short["tint"] = json!([0.5, 0.5]);
    refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "grain", "texture": short}),
    );
    assert_eq!(listed(&doc, "grain"), edited);

    // White is the image as it is: not kept.
    let mut white = edited["texture"].clone();
    white["tint"] = json!([1, 1, 1]);
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "grain", "texture": white}),
    );
    let whitened = listed(&doc, "grain");
    assert!(whitened["texture"].get("tint").is_none(), "{whitened}");
    assert_eq!(whitened["display_color"], whitened["base_color"]);

    // A design file with a tint out of range is refused on opening.
    let mut broken: Value = serde_json::from_str(&saved).unwrap();
    broken["appearances"][0]["texture"]["tint"] = json!([2, 0, 0]);
    assert!(Document::from_json(&broken.to_string(), MockKernel::default()).is_err());
}
