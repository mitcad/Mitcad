// SPDX-License-Identifier: MIT
//! Writer tests of plotted JPEG-coded TIFF images that are not one JPEG
//! stream (mitcad#5349): an image in tiles, or in strips that cannot be
//! joined, is a form of the image's pixels drawing one `DCTDecode` image
//! object a tile or strip in its cell (clipped to the image, toned tile by
//! tile); a CMYK image is `/DeviceCMYK`, inverted when an Adobe marker
//! stores it so. Each file is written here, attached, shown through a
//! sheet's viewport and plotted ([`super::plot_image_5318_tests::plotted`]).

use super::pdf_image;
use super::plot_image_5318_tests::{Adjusted, image_objects, plotted};
use super::plot_image_5332_tests::{tables_head, tiff_file};
use super::tiff_jpeg::tests::{strip, tables};

/// A JPEG segment: its marker, its length and its contents.
fn segment(out: &mut Vec<u8>, marker: u8, contents: &[u8]) {
    out.extend([0xff, marker]);
    out.extend(((contents.len() + 2) as u16).to_be_bytes());
    out.extend(contents);
}

/// The number of the object a form's resource `name` (`/T0`) names.
fn resource(pdf: &str, name: &str) -> usize {
    let key = format!("{name} ");
    pdf.split(key.as_str())
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no resource {name} in {pdf}"))
}

/// The text of the PDF's object `number` up to its stream.
fn object(pdf: &str, number: usize) -> &str {
    let head = format!("\n{number} 0 obj\n");
    let start = pdf
        .find(&head)
        .unwrap_or_else(|| panic!("no object {number}"));
    let rest = &pdf[start + head.len()..];
    &rest[..rest.find("stream").unwrap_or(rest.len())]
}

/// The entries of a grey JPEG-coded TIFF image of `w` × `h` pixels in
/// tiles of `tile` × `tile`.
fn tiled_grey(w: u32, h: u32, tile: u32) -> Vec<(u16, u32)> {
    vec![
        (256, w),
        (257, h),
        (258, 8),
        (259, 7),
        (262, 1),
        (277, 1),
        (322, tile),
        (323, tile),
    ]
}

/// The entries of a grey JPEG-coded TIFF image of `w` × `h` pixels in
/// strips of `rows` rows.
fn striped_grey(w: u32, h: u32, rows: u32) -> Vec<(u16, u32)> {
    vec![
        (256, w),
        (257, h),
        (258, 8),
        (259, 7),
        (262, 1),
        (277, 1),
        (278, rows),
    ]
}

/// Each image object of the PDF holds the tables and its tile or strip,
/// in their order, and its dictionary has `entries`.
fn assert_parts(pdf_bytes: &[u8], parts: &[Vec<u8>], entries: &[&str], name: &str) {
    let images = image_objects(pdf_bytes);
    assert_eq!(images.len(), parts.len(), "{name}: one image object a part");
    for ((dict, stream), (part, wanted)) in images.iter().zip(parts.iter().zip(entries)) {
        assert!(dict.contains(wanted), "{name}: {dict}");
        let mut expected = tables_head();
        expected.extend(&part[2..]);
        assert_eq!(stream, &expected, "{name}: a part's stream");
    }
}

/// The image is a form whose resources name image objects of these
/// sizes, drawn on the page.
fn assert_form_resources(pdf: &str, sizes: &[&str], name: &str) {
    for (k, size) in sizes.iter().enumerate() {
        let number = resource(pdf, &format!("/T{k}"));
        let dict = object(pdf, number);
        assert!(
            dict.contains(&format!("/Subtype /Image {size}")),
            "{name}: /T{k} is {dict}"
        );
    }
    assert!(pdf.contains("/Im0 Do"), "{name}: the image drawn");
}

#[test]
fn a_jpeg_coded_tiff_image_in_two_tiles_is_plotted_as_its_tiles() {
    // Grey, 24 by 16 pixels in two tiles of 16 by 16: the second reaches 8
    // pixels past the image's right edge.
    let tiles = vec![
        strip(16, 16, None, &[0x0f]),
        strip(16, 16, None, &[0xbc, 0x7f]),
    ];
    let file = tiff_file(&tiled_grey(24, 16, 16), true, &tiles, &tables());
    let name = "jpeg-tiles.tif";
    let (pdf_bytes, _) = plotted(&file, name, None);
    let pdf = String::from_utf8_lossy(&pdf_bytes).into_owned();
    // Each tile an image object of its own: the tables and the tile.
    let tile =
        "/Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode";
    assert_parts(&pdf_bytes, &tiles, &[tile, tile], name);
    // The image a form of its 24 by 16 pixels (the unit square the image
    // is drawn in), which clips the second tile, each tile in its cell.
    let form = "/Subtype /Form /BBox [0 0 24 16] /Matrix [0.041666666667 0 0 0.0625 0 0]";
    assert!(pdf.contains(form), "{pdf}");
    assert!(
        pdf.contains("q 16 0 0 16 0 0 cm /T0 Do Q\nq 16 0 0 16 16 0 cm /T1 Do Q\n"),
        "the tiles' cells, {pdf}"
    );
    assert_form_resources(&pdf, &["/Width 16 /Height 16"; 2], name);
    // The same through the decoder alone.
    let image = pdf_image::of_bitmap(&file, "image/tiff").unwrap();
    assert_eq!(image.tiles.len(), 2);
    assert!(
        image.entries.contains("/Subtype /Form"),
        "{}",
        image.entries
    );
}

#[test]
fn a_tiled_jpeg_coded_tiff_image_is_clipped_faded_brightened_and_transparent() {
    let tiles = vec![
        strip(16, 16, None, &[0x0f]),
        strip(16, 16, None, &[0xbc, 0x7f]),
    ];
    let file = tiff_file(&tiled_grey(24, 16, 16), true, &tiles, &tables());
    let adjusted = Adjusted {
        clip_inverted: true,
        brighter: true,
        transparent: true,
    };
    let (pdf_bytes, _) = plotted(&file, "jpeg-tiles-adjusted.tif", Some(adjusted));
    let pdf = String::from_utf8_lossy(&pdf_bytes).into_owned();
    // Each tile's grey tones lifted by 0.4 (the toned form drawn, its
    // tiles toned).
    assert!(pdf.contains("/Im1 Do"), "the toned image drawn, {pdf}");
    let toned = image_objects(&pdf_bytes)
        .into_iter()
        .filter(|(d, _)| d.contains("/DCTDecode /Decode [0.4 1.4]"))
        .count();
    assert_eq!(toned, 2, "both tiles toned, {pdf}");
    let forms: Vec<&str> = pdf
        .match_indices("/Subtype /Form")
        .map(|(k, _)| &pdf[k..])
        .collect();
    let toned_form = forms.last().expect("the toned form");
    let number = resource(toned_form, "/T1");
    assert!(object(&pdf, number).contains("/Decode [0.4 1.4]"));
    assert!(pdf.contains("/Gf500 gs"), "half faded");
    assert!(pdf.contains("W* n"), "clipped");
    assert!(!pdf.contains("q 1 g"), "transparent, no white under it");
}

#[test]
fn jpeg_coded_tiff_strips_that_cannot_be_joined_are_plotted_in_their_bands() {
    // Strips coded differently (a restart interval in the second alone):
    // each strip an image object in its band, the first on top.
    let strips = vec![strip(8, 8, None, &[0x3f]), strip(8, 8, Some(1), &[0xbd])];
    let file = tiff_file(&striped_grey(8, 16, 8), false, &strips, &tables());
    let name = "jpeg-strips-apart.tif";
    let (pdf_bytes, _) = plotted(&file, name, None);
    let pdf = String::from_utf8_lossy(&pdf_bytes).into_owned();
    let band = "/Width 8 /Height 8 /ColorSpace /DeviceGray";
    assert_parts(&pdf_bytes, &strips, &[band, band], name);
    assert!(
        pdf.contains("/BBox [0 0 8 16] /Matrix [0.125 0 0 0.0625 0 0]"),
        "{pdf}"
    );
    assert!(
        pdf.contains("q 8 0 0 8 0 8 cm /T0 Do Q\nq 8 0 0 8 0 0 cm /T1 Do Q\n"),
        "the strips' bands, {pdf}"
    );
    assert_form_resources(&pdf, &["/Width 8 /Height 8"; 2], name);
    // Strips of 6 rows (no whole rows of blocks), the last of 4.
    let strips = vec![strip(8, 6, None, &[0x3f]), strip(8, 4, None, &[0xbd])];
    let file = tiff_file(&striped_grey(8, 10, 6), false, &strips, &tables());
    let name = "jpeg-strips-of-six.tif";
    let (pdf_bytes, _) = plotted(&file, name, None);
    let pdf = String::from_utf8_lossy(&pdf_bytes).into_owned();
    assert_parts(
        &pdf_bytes,
        &strips,
        &["/Width 8 /Height 6", "/Width 8 /Height 4"],
        name,
    );
    assert!(
        pdf.contains("q 8 0 0 6 0 4 cm /T0 Do Q\nq 8 0 0 4 0 0 cm /T1 Do Q\n"),
        "the strips' bands, {pdf}"
    );
    // A strip whose JPEG data is wider than the image: refused.
    let strips = vec![strip(16, 8, None, &[0x3f]), strip(8, 8, Some(1), &[0xbd])];
    let file = tiff_file(&striped_grey(8, 16, 8), false, &strips, &tables());
    assert!(pdf_image::of_bitmap(&file, "image/tiff").is_err());
}

/// A CMYK strip of one block a component, 8 by 8 pixels, with an Adobe
/// marker of this colour transform when given.
fn cmyk_strip(adobe: Option<u8>) -> Vec<u8> {
    let mut s = vec![0xff, 0xd8];
    if let Some(transform) = adobe {
        let mut app14 = b"Adobe".to_vec();
        app14.extend([0, 100, 0, 0, 0, 0, transform]);
        segment(&mut s, 0xee, &app14);
    }
    segment(
        &mut s,
        0xc0,
        &[
            8, 0, 8, 0, 8, 4, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0, 4, 0x11, 0,
        ],
    );
    segment(&mut s, 0xda, &[4, 1, 0, 2, 0, 3, 0, 4, 0, 0, 63, 0]);
    s.extend([0x0f, 0xff, 0xd9]);
    s
}

/// The entries of a CMYK JPEG-coded TIFF image, 8 by 8 pixels in a strip.
const CMYK_SHORTS: [(u16, u32); 7] = [
    (256, 8),
    (257, 8),
    (258, 8),
    (259, 7),
    (262, 5),
    (277, 4),
    (278, 8),
];

#[test]
fn a_cmyk_jpeg_coded_tiff_image_is_device_cmyk() {
    // Without an Adobe marker the file's samples as they are; with one
    // inverted, its transform 2 YCCK.
    let cases = [
        (None, "/ColorTransform 0 >>", false),
        (Some(0), "/ColorTransform 0 >>", true),
        (Some(2), "/ColorTransform 1 >>", true),
    ];
    for (adobe, transform, inverted) in cases {
        let file = tiff_file(&CMYK_SHORTS, false, &[cmyk_strip(adobe)], &tables());
        let image = pdf_image::of_bitmap(&file, "image/tiff").unwrap();
        let e = &image.entries;
        assert!(
            e.contains("/Width 8 /Height 8 /ColorSpace /DeviceCMYK /BitsPerComponent 8")
                && e.contains("/Filter /DCTDecode")
                && e.contains(transform),
            "{adobe:?}: {e}"
        );
        assert_eq!(
            e.contains("/Decode [1 0 1 0 1 0 1 0]"),
            inverted,
            "{adobe:?}: {e}"
        );
        let mut expected = tables_head();
        expected.extend(&cmyk_strip(adobe)[2..]);
        assert_eq!(
            image.stream, expected,
            "{adobe:?}: the tables and the strip"
        );
    }
    // A CMYK file whose JPEG data is grey: refused.
    let file = tiff_file(
        &CMYK_SHORTS,
        false,
        &[strip(8, 8, None, &[0x3f])],
        &tables(),
    );
    assert!(pdf_image::of_bitmap(&file, "image/tiff").is_err());
}

#[test]
fn a_cmyk_jpeg_coded_tiff_image_s_tones_map_its_inks() {
    // Brightness 70: each tone lifted by 0.4, so each ink shown 0.4 less
    // (0 to 1 as -0.4 to 0.6), inverted samples the other way round.
    let brighter = || Adjusted {
        clip_inverted: false,
        brighter: true,
        transparent: false,
    };
    for (adobe, decode) in [
        (None, "/Decode [-0.4 0.6 -0.4 0.6 -0.4 0.6 -0.4 0.6]"),
        (Some(0), "/Decode [0.6 -0.4 0.6 -0.4 0.6 -0.4 0.6 -0.4]"),
    ] {
        let file = tiff_file(&CMYK_SHORTS, false, &[cmyk_strip(adobe)], &tables());
        let (pdf_bytes, _) = plotted(&file, "jpeg-cmyk.tif", Some(brighter()));
        let dicts: Vec<String> = image_objects(&pdf_bytes)
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        let toned: Vec<&String> = dicts.iter().filter(|d| d.contains(decode)).collect();
        assert_eq!(toned.len(), 1, "{adobe:?}: {dicts:?}");
        assert!(
            !toned[0].contains("/Decode [1 0"),
            "{adobe:?}: one /Decode, {}",
            toned[0]
        );
        assert!(String::from_utf8_lossy(&pdf_bytes).contains("/Im1 Do"));
    }
}
