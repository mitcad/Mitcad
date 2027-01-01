// SPDX-License-Identifier: MIT
//! Tests of the height images' place on the faces (mitcad#6169): the parts
//! of the relief that need no document; the documents' are in
//! `core/model-tests/print/src/print_appearance_6169_tests.rs`.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::*;

fn texture(size: [f64; 2], rotation: f64) -> Texture {
    Texture {
        size,
        rotation,
        ..Texture::default()
    }
}

fn full() -> Round {
    Round {
        turn: TAU,
        start: 0.0,
        hollow: false,
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

/// Whole repeats apart: the image is the same there.
fn same_place(a: [f64; 2], b: [f64; 2]) {
    for k in 0..2 {
        let turns = a[k] - b[k];
        assert!((turns - turns.round()).abs() < 1e-9, "{a:?} and {b:?}");
    }
}

#[test]
fn a_full_turn_has_whole_repeats_whatever_the_rotation() {
    // 2π · 7 mm round is 4.4 repeats of 10 mm: 4 whole ones.
    let plain = Unrolled::new(&texture([10.0, 10.0], 0.0), 7.0, full(), false);
    near(plain.at(PI, 3.0)[0] - plain.at(0.0, 3.0)[0], 2.0);
    // Along the axis the image keeps its size.
    near(plain.at(1.0, 13.0)[1] - plain.at(1.0, 3.0)[1], 1.0);
    for rotation in [0.0, 0.3, FRAC_PI_2, 2.0, PI] {
        for along in [false, true] {
            let unrolled = Unrolled::new(&texture([9.0, 5.0], rotation), 7.0, full(), along);
            // Across the seam at both of its sides.
            let round = unrolled.round.map(|r| r * TAU * 7.0);
            same_place(round, [0.0, 0.0]);
            assert!(round != [0.0, 0.0]);
        }
    }
    // A cylinder smaller than half a repeat still has one.
    let small = Unrolled::new(&texture([100.0, 100.0], 0.0), 1.0, full(), false);
    assert_eq!(small.round.map(|r| (r * TAU).round()), [1.0, 0.0]);
}

#[test]
fn a_part_of_a_turn_keeps_the_images_size_and_starts_at_its_edge() {
    let part = Round {
        turn: PI,
        start: 1.0,
        hollow: false,
    };
    let unrolled = Unrolled::new(&texture([10.0, 10.0], 0.0), 7.0, part, false);
    near(unrolled.at(1.0, 0.0)[0], 0.0);
    near(unrolled.at(2.0, 0.0)[0], 0.7);
    // Over the angles' own seam it goes on.
    near(unrolled.at(3.5 - TAU, 0.0)[0], 1.75);
    // In a bore the image is not mirrored: it runs the other way.
    let bore = Round {
        hollow: true,
        ..part
    };
    let unrolled = Unrolled::new(&texture([10.0, 10.0], 0.0), 7.0, bore, false);
    near(unrolled.at(2.0, 0.0)[0], -0.7);
}

#[test]
fn the_covered_turn_counts_overlaps_once() {
    near(covered_turn(&[(0.0, 1.0), (0.5, 1.0)]), 1.5);
    // Over the start of the turn.
    near(covered_turn(&[(TAU - 0.5, 1.0), (0.2, 0.6)]), 1.3);
    near(covered_turn(&[(0.0, PI), (PI, PI)]), TAU);
    assert!(greatest_gap(&[(0.0, PI), (PI, PI)]).is_none());
    let (end, gap) = greatest_gap(&[(1.0, 1.0), (4.0, 0.5)]).expect("a gap");
    // From 4.5 round to 1.
    near(end.rem_euclid(TAU), 1.0);
    near(gap, 1.0 + TAU - 4.5);
}

#[test]
fn the_brightness_is_read_between_the_pixels_and_repeats() {
    let grey = Grey {
        width: 2,
        height: 1,
        values: vec![0.0, 1.0],
    };
    let image = Heights {
        grey: Arc::new(grey),
        lowest: 0.0,
        span: 1.0,
    };
    near(image.at([0.25, 0.5]), 0.0);
    near(image.at([0.75, 0.5]), 1.0);
    near(image.at([0.5, 0.5]), 0.5);
    near(image.at([1.0, 0.5]), 0.5);
    near(image.at([-0.25, 7.1]), 1.0);
}

/// An image of two pixels, darker and brighter, 10 x 10 mm.
fn two_pixels(dark: u8, bright: u8) -> Texture {
    let mut pixels = vec![dark; 3];
    pixels.extend([bright; 3]);
    let file = mitcad_preview::png::encode(2, 1, 3, &pixels);
    Texture {
        size: [10.0, 10.0],
        displacement: Some(crate::appearance::TextureMap {
            path: "height.png".to_owned(),
            data: Some(crate::appearance::ImageData::from_bytes(&file)),
            ..crate::appearance::TextureMap::default()
        }),
        ..Texture::default()
    }
}

/// The images of the metals' finishes (mitcad#8222) are made by the program
/// itself: every reader opens them, their mean is the look's colour and
/// roughness, and their normals point out of the surface.
#[test]
fn the_metals_finishes_images_open_and_keep_the_looks_values() {
    use crate::appearance::{ImageData, library_appearance, other_finishes, srgb_to_linear};
    let mut images = 0;
    for metal in [
        "steel_satin",
        "aluminum_anodized",
        "brass_polished",
        "copper",
    ] {
        for id in other_finishes(metal) {
            let look = library_appearance(&id).unwrap();
            let Some(texture) = &look.texture else {
                continue;
            };
            let read = |data: Option<&ImageData>, path: &str| {
                let (bytes, format) = super::super::usdz::image_file(data, path, None).unwrap();
                assert_eq!(format, "png", "{id}");
                let image = image_trace::decode_rgba("png", &bytes).unwrap();
                assert_eq!(image.pixels.len(), image.width * image.height);
                image.pixels
            };
            let mean = |pixels: &[[u8; 4]], k: usize, value: fn(f64) -> f64| {
                let sum: f64 = pixels
                    .iter()
                    .map(|pixel| value(f64::from(pixel[k]) / 255.0))
                    .sum();
                sum / pixels.len() as f64
            };
            if texture.data.is_some() {
                let pixels = read(texture.data.as_ref(), &texture.path);
                for k in 0..3 {
                    let colour = srgb_to_linear(look.base_color[k]);
                    let found = mean(&pixels, k, srgb_to_linear);
                    assert!((found - colour).abs() < 0.01, "{id}: {found} for {colour}");
                }
                images += 1;
            }
            let rough = texture.roughness.as_ref().unwrap();
            let found = mean(&read(rough.data.as_ref(), &rough.path), 0, |v| v);
            assert!((found - look.roughness).abs() < 0.01, "{id}: {found}");
            let normal = texture.normal.as_ref().unwrap();
            let pixels = read(normal.data.as_ref(), &normal.path);
            assert!((mean(&pixels, 0, |v| v) - 0.5).abs() < 0.01, "{id}");
            assert!((mean(&pixels, 1, |v| v) - 0.5).abs() < 0.01, "{id}");
            assert!(mean(&pixels, 2, |v| v) > 0.95, "{id}");
        }
    }
    // Milled, turned and engine turned of each metal.
    assert_eq!(images, 12);
}

#[test]
fn the_relief_is_as_deep_as_asked_whatever_the_images_range() {
    let image = heights(&two_pixels(250, 253), None, 0.4).unwrap().unwrap();
    near(image.at([0.25, 0.5]), 0.0);
    near(image.at([0.75, 0.5]), 1.0);
    // One brightness: no relief.
    assert!(heights(&two_pixels(127, 127), None, 0.4).unwrap().is_none());
    // None at all is an error in words.
    let error = heights(&texture([10.0, 10.0], 0.0), None, 0.4)
        .map(|_| ())
        .unwrap_err();
    assert!(error.contains("no height image"), "{error}");
}
