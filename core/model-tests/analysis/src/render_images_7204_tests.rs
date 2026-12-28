// SPDX-License-Identifier: MIT
//! Image references and decals in `model_render`'s pictures (mitcad#7204):
//! the reported design (a white image with a red rectangle on the xy plane,
//! a 20 mm box over it) seen from the top and the side, faded, through the
//! box, hidden and flipped; a picture without them the same bytes as
//! before; a decal on a body drawn with the body only and moved with it;
//! files that cannot be read named in a warning; the line art's outlines.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::preview::{Preview, RenderArgs, png};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255; 3];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A PNG file of these pixels, base64.
fn image(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> String {
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| color(x, y))
        .collect();
    base64(&png::encode(width, height, 3, &pixels))
}

fn base64(bytes: &[u8]) -> String {
    mitcad_model::internal::base64::encode(bytes)
}

/// The report's: 200 x 100 pixels, white with a red rectangle, 40 x 20 mm
/// about its middle when it is 100 mm wide.
fn reported() -> String {
    image(200, 100, |x, y| {
        if (60..140).contains(&x) && (30..70).contains(&y) {
            RED
        } else {
            WHITE
        }
    })
}

/// A 20 x 20 x 10 box on the xy plane about `(x, 0)`, its sketch `sketch`.
fn add_box(doc: &mut Document<MockKernel>, sketch: &str, x: f64) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x - 10.0, -10], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
}

/// The report's box, F2.b0.
fn boxed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add_box(&mut doc, "F1", 0.0);
    doc
}

fn insert(doc: &mut Document<MockKernel>, data: &str, opacity: f64, through: bool) {
    command(
        doc,
        json!({"cmd": "insert_image_reference", "data": data, "file_name": "test_image.png",
               "plane": "xy", "width": 100, "opacity": opacity, "through": through}),
    );
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) {
    let mut edit = json!({"cmd": "edit_image_reference", "name": "Image1"});
    for (key, value) in fields.as_object().unwrap() {
        edit[key] = value.clone();
    }
    command(doc, edit);
}

/// The report's arguments, orthographic on white, with `more`.
fn arguments(view: &str, more: Value) -> RenderArgs {
    let mut arguments = json!({"view": view, "projection": "orthographic", "background": "white",
        "fit": {"min": [-55, -30, 0], "max": [55, 30, 10]}, "size": [320, 200]});
    for (key, value) in more.as_object().unwrap() {
        arguments[key] = value.clone();
    }
    RenderArgs::from_json(&arguments).unwrap_or_else(|e| panic!("{arguments}: {e}"))
}

fn picture(doc: &Document<MockKernel>, view: &str, more: Value) -> Preview {
    doc.render_preview(&arguments(view, more), None).unwrap()
}

fn top(doc: &Document<MockKernel>) -> Preview {
    picture(doc, "top", json!({}))
}

/// The pixel of a top view where the design's `(x, y)` is.
fn at(preview: &Preview, x: f64, y: f64) -> [u8; 3] {
    let (width, height, channels, pixels) = png::decode(&preview.full.png).unwrap();
    let scale = f64::from(height) / preview.camera.height;
    let [cx, cy, _] = preview.camera.target;
    let column = (f64::from(width) / 2.0 + (x - cx) * scale).floor() as usize;
    let row = (f64::from(height) / 2.0 - (y - cy) * scale).floor() as usize;
    let i = (row * width as usize + column) * channels;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

/// How many pixels of a picture have this colour.
fn count(preview: &Preview, color: [u8; 3]) -> usize {
    let (_, _, channels, pixels) = png::decode(&preview.full.png).unwrap();
    pixels.chunks(channels).filter(|p| p[..3] == color).count()
}

#[test]
fn the_reported_image_is_drawn_at_its_corners_over_or_under_the_box() {
    let mut doc = boxed();
    let plain = top(&doc);
    let face = at(&plain, 0.0, 0.0);
    assert_eq!(count(&plain, RED), 0);
    insert(&mut doc, &reported(), 1.0, true);
    let through = top(&doc);
    assert_eq!(through.warnings, Vec::<String>::new());
    assert_eq!(through.bodies, plain.bodies);
    assert_eq!(through.camera, plain.camera, "the image is not framed");
    // The rectangle's middle (over the box), its ends, and past them.
    for (x, y) in [(0.0, 0.0), (-19.0, 9.0), (19.0, -9.0)] {
        assert_eq!(at(&through, x, y), RED, "{x}, {y}");
    }
    for (x, y) in [(-21.0, 0.0), (21.0, 0.0), (0.0, 12.0), (0.0, -12.0)] {
        assert_eq!(at(&through, x, y), WHITE, "{x}, {y}");
    }
    assert!(count(&picture(&doc, "iso", json!({})), RED) > 500);
    assert_eq!(top(&doc).full.png, through.full.png, "the same bytes");

    // Under the box.
    edit(&mut doc, json!({"through": false}));
    let under = top(&doc);
    assert_eq!(at(&under, 0.0, 0.0), face);
    assert_eq!(at(&under, 15.0, 0.0), RED);
    assert!(count(&picture(&doc, "iso", json!({})), RED) > 100);

    // Half opaque, under and over the box.
    edit(&mut doc, json!({"opacity": 0.5}));
    assert_eq!(at(&top(&doc), 15.0, 0.0), [255, 127, 127]);
    edit(&mut doc, json!({"through": true}));
    let faded = at(&top(&doc), 0.0, 0.0);
    assert!(faded[0] > face[0] && faded[1] < face[1] && faded[1] > 0);

    // It goes by its own light bulb, not by the bodies drawn.
    edit(&mut doc, json!({"opacity": 1}));
    let alone = picture(&doc, "top", json!({"hidden": ["F2"]}));
    assert_eq!(at(&alone, 0.0, 0.0), RED);
    command(
        &mut doc,
        json!({"cmd": "set_image_reference_visible", "name": "Image1", "visible": false}),
    );
    assert_eq!(top(&doc).full.png, plain.full.png, "hidden: as without it");
}

#[test]
fn a_flipped_image_is_mirrored() {
    let mut doc = Document::new(MockKernel::default());
    let halves = image(20, 10, |x, _| if x < 10 { RED } else { [0, 0, 255] });
    insert(&mut doc, &halves, 1.0, false);
    let seen = top(&doc);
    assert_eq!(at(&seen, -30.0, 0.0), RED);
    assert_eq!(at(&seen, 30.0, 0.0), [0, 0, 255]);
    edit(&mut doc, json!({"flip": true}));
    let seen = top(&doc);
    assert_eq!(at(&seen, -30.0, 0.0), [0, 0, 255]);
    assert_eq!(at(&seen, 30.0, 0.0), RED);
}

/// The file of a 16 x 8 lossy WebP image, its header only.
fn webp() -> Vec<u8> {
    let mut bytes = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
    bytes.extend_from_slice(&[0; 7]);
    bytes.extend_from_slice(&[0x9d, 0x01, 0x2a, 16, 0, 8, 0]);
    bytes
}

#[test]
fn an_image_that_cannot_be_read_is_named_in_a_warning() {
    let mut doc = boxed();
    let plain = top(&doc);
    let whole = png::encode(4, 4, 3, &[200; 48]);
    insert(&mut doc, &base64(&whole[..whole.len() - 20]), 1.0, true);
    insert(&mut doc, &base64(&webp()), 1.0, true);
    let seen = top(&doc);
    assert_eq!(seen.full.png, plain.full.png);
    assert_eq!(seen.warnings.len(), 2, "{:?}", seen.warnings);
    assert_eq!(
        seen.warnings[0],
        "image reference Image1 is not drawn: the PNG file is cut short"
    );
    assert!(
        seen.warnings[1].starts_with("image reference Image2 is not drawn: ")
            && seen.warnings[1].contains("WebP"),
        "{:?}",
        seen.warnings
    );
}

#[test]
fn a_decal_is_drawn_on_its_body_and_moves_with_it() {
    let mut doc = boxed();
    add_box(&mut doc, "F3", 30.0);
    let red = image(4, 4, |_, _| RED);
    let top_face = json!({"body": "F4.b0", "face": format!("F4:end({R})")});
    command(
        &mut doc,
        json!({"cmd": "insert_decal", "data": red, "file_name": "label.png",
               "face": top_face, "at": [30, 0, 10], "width": 10}),
    );
    let wide = json!({"fit": {"min": [-60, -30, 0], "max": [60, 30, 10]}});
    let reddish = |pixel: [u8; 3]| {
        let [r, g, b] = pixel.map(u32::from);
        r > 120 && r > 2 * g && r > 2 * b
    };
    let seen = picture(&doc, "top", wide.clone());
    assert_eq!(seen.warnings, Vec::<String>::new());
    assert!(reddish(at(&seen, 30.0, 0.0)));
    for x in [0.0, 22.0, 38.0] {
        assert!(!reddish(at(&seen, x, 0.0)), "{x}");
    }
    // From below it is behind its box.
    let below = picture(&doc, "bottom", wide.clone());
    let (_, _, channels, pixels) = png::decode(&below.full.png).unwrap();
    assert!(!pixels.chunks(channels).any(|p| reddish([p[0], p[1], p[2]])));
    // Moved apart: the second box by 15 mm, from the middle between them.
    let mut apart = wide.clone();
    apart["explode"] = json!(1);
    let apart = picture(&doc, "top", apart);
    assert!(reddish(at(&apart, 45.0, 0.0)));
    assert!(!reddish(at(&apart, 37.0, 0.0)));
    // Without its body, not at all.
    let mut without = wide;
    without["hidden"] = json!(["F4"]);
    let without = picture(&doc, "top", without);
    assert_eq!(at(&without, 30.0, 0.0), WHITE);
    assert_eq!(without.warnings, Vec::<String>::new());
}

#[test]
fn line_art_outlines_an_image_and_other_pictures_say_what_they_leave_out() {
    let mut doc = boxed();
    let svg = |doc: &Document<MockKernel>| {
        doc.render_lines(&arguments("top", json!({"format": "svg"})))
            .unwrap()
    };
    let plain = svg(&doc);
    assert_eq!(plain.images, 0);
    assert!(!plain.svg.contains("id=\"images\""));
    insert(&mut doc, &reported(), 1.0, false);
    let art = svg(&doc);
    assert_eq!((art.images, art.visible), (1, plain.visible));
    assert_eq!(art.warnings, Vec::<String>::new());
    // Its group before the bodies' lines, the rest as without it; four
    // sides about the picture's middle, twice as wide as high.
    let (before, rest) = art.svg.split_once("<g id=\"images\"").unwrap();
    let (group, after) = rest.split_once("</g>\n").unwrap();
    assert_eq!(format!("{before}{after}"), plain.svg);
    let path = group.split("d=\"").nth(1).unwrap();
    let numbers: Vec<f64> = path
        .split(' ')
        .filter_map(|word| {
            word.trim_end_matches(|c: char| c != '.' && !c.is_numeric())
                .parse()
                .ok()
        })
        .collect();
    assert_eq!(numbers.len(), 10, "{path}");
    assert!((numbers[0] + numbers[2] - 320.0).abs() < 0.01, "{path}");
    assert!((numbers[1] + numbers[5] - 200.0).abs() < 0.01, "{path}");
    let (width, height) = (numbers[2] - numbers[0], numbers[5] - numbers[3]);
    assert!(
        (width - 2.0 * height).abs() < 0.01 && width > 100.0,
        "{path}"
    );

    // A decal has no outline; the ray-traced picture draws neither.
    let face = json!({"body": "F2.b0", "face": format!("F2:end({R})")});
    command(
        &mut doc,
        json!({"cmd": "insert_decal", "data": reported(), "face": face, "width": 10}),
    );
    assert_eq!(svg(&doc).warnings, ["decals are not drawn: Decal1"]);
    let plan = doc.preview_camera(&arguments("top", json!({}))).unwrap();
    assert_eq!(
        doc.images_not_drawn(&plan.instances),
        [
            "image references are not drawn: Image1",
            "decals are not drawn: Decal1"
        ]
    );
    command(
        &mut doc,
        json!([
            {"cmd": "set_image_reference_visible", "name": "Image1", "visible": false},
            {"cmd": "set_decal_visible", "name": "Decal1", "visible": false},
        ]),
    );
    assert!(doc.images_not_drawn(&plan.instances).is_empty());
    assert_eq!(svg(&doc).svg, plain.svg);
}
