// SPDX-License-Identifier: MIT
//! The thumbnails of design files' previews (mitcad#1539): the PNG reader
//! on every colour type, the scaling.

use super::*;
use crate::png_read::{ReadError, Rgba};

/// A picture with something in every channel and row filter.
fn pixels(width: u32, height: u32, channels: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let all = [
                (x * 7 % 256) as u8,
                (y * 5 % 256) as u8,
                ((x * y) % 256) as u8,
                (255 - (x + y) % 128) as u8,
            ];
            out.extend_from_slice(&all[..channels]);
        }
    }
    out
}

/// A PNG file made by hand: `rows` (each a filter type and its bytes),
/// IHDR's bit depth, colour type and interlace, and more chunks before the
/// pixel data. CRCs are left zero: the reader does not check them.
fn png_file(
    width: u32,
    height: u32,
    header: [u8; 3],
    chunks: &[(&[u8; 4], &[u8])],
    rows: &[u8],
) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut add = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out.extend_from_slice(&[0; 4]);
    };
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[header[0], header[1], 0, 0, header[2]]);
    add(b"IHDR", &ihdr);
    for (kind, body) in chunks {
        add(kind, body);
    }
    add(
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(rows, 6),
    );
    add(b"IEND", &[]);
    out
}

#[test]
fn grey_and_palette_pictures_read_as_rgba() {
    // Grey, then grey with alpha: two pixels a row, filter "up" below.
    let grey = png_file(2, 2, [8, 0, 0], &[], &[0, 10, 20, 2, 1, 1]);
    assert_eq!(
        png_read::read(&grey).unwrap().pixels,
        [
            10, 10, 10, 255, 20, 20, 20, 255, 11, 11, 11, 255, 21, 21, 21, 255
        ]
    );
    let grey_alpha = png_file(1, 1, [8, 4, 0], &[], &[0, 50, 128]);
    assert_eq!(
        png_read::read(&grey_alpha).unwrap().pixels,
        [50, 50, 50, 128]
    );
    // A palette of two colours, the second half transparent.
    let palette: &[u8] = &[255, 0, 0, 0, 0, 255];
    let alpha: &[u8] = &[255, 128];
    let indexed = png_file(
        2,
        1,
        [8, 3, 0],
        &[(b"PLTE", palette), (b"tRNS", alpha)],
        &[0, 1, 0],
    );
    assert_eq!(
        png_read::read(&indexed).unwrap().pixels,
        [0, 0, 255, 128, 255, 0, 0, 255]
    );
    // An index outside the palette: damaged.
    let outside = png_file(1, 1, [8, 3, 0], &[(b"PLTE", palette)], &[0, 7]);
    assert!(matches!(
        png_read::read(&outside),
        Err(ReadError::Broken(_))
    ));
}

#[test]
fn other_pngs_are_unsupported_and_damaged_ones_broken() {
    let sixteen = png_file(1, 1, [16, 2, 0], &[], &[0, 0, 0, 0, 0, 0, 0]);
    assert!(matches!(
        png_read::read(&sixteen),
        Err(ReadError::Unsupported)
    ));
    let interlaced = png_file(1, 1, [8, 2, 1], &[], &[0, 1, 2, 3]);
    assert!(matches!(
        png_read::read(&interlaced),
        Err(ReadError::Unsupported)
    ));
    // Too few rows, an unknown filter, no PNG, cut short.
    let short = png_file(2, 2, [8, 0, 0], &[], &[0, 1, 2]);
    assert!(matches!(png_read::read(&short), Err(ReadError::Broken(_))));
    let filter = png_file(1, 1, [8, 0, 0], &[], &[9, 1]);
    assert!(matches!(png_read::read(&filter), Err(ReadError::Broken(_))));
    assert!(matches!(
        png_read::read(b"GIF89a"),
        Err(ReadError::Broken(_))
    ));
    let good = mitcad_preview::png::encode(4, 4, 3, &pixels(4, 4, 3));
    assert!(matches!(
        png_read::read(&good[..good.len() / 2]),
        Err(ReadError::Broken(_))
    ));
}

#[test]
fn scaling_averages_the_pixels_by_their_alpha() {
    // Opaque red beside transparent blue: red, half covered.
    let image = Rgba {
        width: 2,
        height: 1,
        pixels: vec![255, 0, 0, 255, 0, 0, 255, 0],
    };
    let one = scale::fit(&image, 1);
    assert_eq!((one.width, one.height), (1, 1));
    assert_eq!(one.pixels, [255, 0, 0, 128]);
    // Fitting already: as it is.
    assert_eq!(scale::fit(&image, 2), image);
    // A wide picture keeps its aspect ratio and at least one row.
    let wide = Rgba {
        width: 300,
        height: 2,
        pixels: vec![200; 300 * 2 * 4],
    };
    let small = scale::fit(&wide, 100);
    assert_eq!((small.width, small.height), (100, 1));
    assert!(small.pixels.iter().all(|&p| p == 200));
}
