// SPDX-License-Identifier: MIT
//! Writer tests of plotted TIFF images whose blocks are coded on their own
//! (mitcad#5332): a fax-coded image in several strips or in tiles is
//! decoded into grey pixels (each coding: Group 4, Group 3 with
//! two-dimensional rows, Modified Huffman), a JPEG-coded image's strips
//! joined into one JPEG stream (`DCTDecode`). Each file is written here,
//! attached, shown through a sheet's viewport and plotted
//! ([`super::plot_image_5318_tests::plotted`]).

use super::pdf_image;
use super::plot_image_5318_tests::{Adjusted, image_objects, inflated, plotted};
use super::raster_fax::tests::packed;
use super::tiff_jpeg::tests::{strip, tables};

/// A little-endian TIFF file of one image: its short entries (tag,
/// value), its blocks (strips, or tiles when `tiled`) with their offsets
/// and byte counts, and its JPEG tables when there are any.
pub(super) fn tiff_file(
    shorts: &[(u16, u32)],
    tiled: bool,
    blocks: &[Vec<u8>],
    jpeg_tables: &[u8],
) -> Vec<u8> {
    let (offsets_tag, counts_tag) = if tiled { (324, 325) } else { (273, 279) };
    let entries = shorts.len() + 2 + usize::from(!jpeg_tables.is_empty());
    let directory_end = 8 + 2 + 12 * entries + 4;
    let arrays = if blocks.len() > 1 {
        8 * blocks.len()
    } else {
        0
    };
    let tables_out = if jpeg_tables.len() > 4 {
        jpeg_tables.len()
    } else {
        0
    };
    let mut at = directory_end + arrays + tables_out;
    let offsets: Vec<u32> = blocks
        .iter()
        .map(|b| {
            let offset = at as u32;
            at += b.len();
            offset
        })
        .collect();
    let counts: Vec<u32> = blocks.iter().map(|b| b.len() as u32).collect();
    // Each entry: tag, type, count, its value or where its values are.
    let mut directory: Vec<(u16, u16, u32, [u8; 4])> = shorts
        .iter()
        .map(|(tag, v)| (*tag, 3, 1, u32::from(*v as u16).to_le_bytes()))
        .collect();
    let mut outside: Vec<u8> = Vec::new();
    for (tag, values) in [(offsets_tag, &offsets), (counts_tag, &counts)] {
        if values.len() == 1 {
            directory.push((tag, 4, 1, values[0].to_le_bytes()));
        } else {
            let place = (directory_end + outside.len()) as u32;
            for v in values {
                outside.extend(v.to_le_bytes());
            }
            directory.push((tag, 4, values.len() as u32, place.to_le_bytes()));
        }
    }
    if !jpeg_tables.is_empty() {
        let mut value = [0u8; 4];
        if jpeg_tables.len() <= 4 {
            value[..jpeg_tables.len()].copy_from_slice(jpeg_tables);
        } else {
            value = ((directory_end + outside.len()) as u32).to_le_bytes();
            outside.extend(jpeg_tables);
        }
        directory.push((347, 7, jpeg_tables.len() as u32, value));
    }
    directory.sort_by_key(|e| e.0);
    let mut f = b"II*\0".to_vec();
    f.extend(8u32.to_le_bytes());
    f.extend((directory.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in directory {
        f.extend(tag.to_le_bytes());
        f.extend(kind.to_le_bytes());
        f.extend(count.to_le_bytes());
        f.extend(value);
    }
    f.extend(0u32.to_le_bytes());
    f.extend(outside);
    assert_eq!(f.len(), directory_end + arrays + tables_out);
    for b in blocks {
        f.extend(b);
    }
    f
}

/// Rows of `#` (black) and `.` (white) as grey samples.
fn grey(rows: &[&str]) -> Vec<u8> {
    rows.iter()
        .flat_map(|r| r.bytes().map(|b| if b == b'#' { 0 } else { 255 }))
        .collect()
}

/// The image object of a PDF `width` × `height` pixels: its dictionary
/// and its stream.
fn image_of(pdf_bytes: &[u8], width: u32, height: u32, name: &str) -> (String, Vec<u8>) {
    let size = format!("/Width {width} /Height {height}");
    image_objects(pdf_bytes)
        .into_iter()
        .find(|(d, _)| d.contains(&size))
        .unwrap_or_else(|| {
            panic!(
                "{name}: no image object of {size} in {}",
                String::from_utf8_lossy(pdf_bytes)
            )
        })
}

/// The PDF of the fax-coded TIFF `file` holds its pixels `expected`
/// (`width` × `height`) as one grey image object of 8 bits a pixel,
/// drawn on the page.
fn assert_fax_plotted(file: &[u8], name: &str, width: u32, height: u32, expected: &[u8]) {
    let (pdf_bytes, _) = plotted(file, name, None);
    let (dict, stream) = image_of(&pdf_bytes, width, height, name);
    assert!(
        dict.contains("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"),
        "{name}: {dict}"
    );
    assert!(!dict.contains("/CCITTFaxDecode"), "{name}: {dict}");
    assert_eq!(inflated(&stream), expected, "{name}: the image's pixels");
    assert!(
        String::from_utf8_lossy(&pdf_bytes).contains("/Im0 Do"),
        "{name}: the image drawn"
    );
}

/// The image of the fax tests, 8 by 4 pixels in two strips of two rows.
const FAX_ROWS: [&str; 4] = ["....####", "....####", "####....", "####...."];

/// The fax test image's entries: its size, coding and colours.
fn fax_shorts(compression: u32, photometric: u32) -> Vec<(u16, u32)> {
    vec![
        (256, 8),
        (257, 4),
        (258, 1),
        (259, compression),
        (262, photometric),
        (278, 2),
    ]
}

#[test]
fn a_fax_coded_tiff_image_in_two_strips_is_plotted_as_its_pixels() {
    // Group 4: each strip's first row against an imaginary white row
    // (horizontal mode), its second against the first (vertical modes).
    let strips = vec![
        packed("001 1011 011  1 1"),
        packed("001 00110101 011 1  1 1 1"),
    ];
    let file = tiff_file(&fax_shorts(4, 0), false, &strips, &[]);
    assert_fax_plotted(&file, "fax-g4-strips.tif", 8, 4, &grey(&FAX_ROWS));
    // The same with its bits in the reverse fill order.
    let reversed: Vec<Vec<u8>> = strips
        .iter()
        .map(|s| s.iter().map(|b| b.reverse_bits()).collect())
        .collect();
    let mut shorts = fax_shorts(4, 0);
    shorts.push((266, 2));
    let file = tiff_file(&shorts, false, &reversed, &[]);
    assert_fax_plotted(&file, "fax-g4-reversed.tif", 8, 4, &grey(&FAX_ROWS));
}

#[test]
fn group_3_and_modified_huffman_tiff_images_in_strips_are_plotted() {
    // Group 3 with two-dimensional rows: an end-of-line code and the
    // row's coding bit before each row.
    let strips = vec![
        packed("000000000001 1 1011 011  000000000001 0 1 1"),
        packed("000000000001 1 00110101 011 1011  000000000001 0 1 1 1"),
    ];
    let mut shorts = fax_shorts(3, 0);
    shorts.push((292, 1));
    let file = tiff_file(&shorts, false, &strips, &[]);
    assert_fax_plotted(&file, "fax-g3-strips.tif", 8, 4, &grey(&FAX_ROWS));
    // Modified Huffman, each row on a byte of its own; black is zero,
    // so a white run's pixels are black.
    let strips = vec![
        packed("1011011 0  1011011"),
        packed("00110101 011 1011 0  00110101 011 1011"),
    ];
    let file = tiff_file(&fax_shorts(2, 1), false, &strips, &[]);
    let inverted: Vec<u8> = grey(&FAX_ROWS).iter().map(|v| 255 - v).collect();
    assert_fax_plotted(&file, "fax-mh-strips.tif", 8, 4, &inverted);
}

#[test]
fn a_fax_coded_tiff_image_in_tiles_is_plotted_as_its_pixels() {
    // Two tiles of 4 by 2 pixels side by side: ..## and ##.. in each row.
    let tiles = vec![packed("000010 1  1 1"), packed("001 00110101 11 1  1 1 1")];
    let shorts = [
        (256, 8),
        (257, 2),
        (258, 1),
        (259, 4),
        (262, 0),
        (322, 4),
        (323, 2),
    ];
    let file = tiff_file(&shorts, true, &tiles, &[]);
    let expected = grey(&["..####..", "..####.."]);
    assert_fax_plotted(&file, "fax-g4-tiles.tif", 8, 2, &expected);
}

#[test]
fn a_fax_coded_tiff_image_in_strips_is_clipped_faded_brightened_and_transparent() {
    let strips = vec![
        packed("001 1011 011  1 1"),
        packed("001 00110101 011 1  1 1 1"),
    ];
    let file = tiff_file(&fax_shorts(4, 0), false, &strips, &[]);
    let adjusted = Adjusted {
        clip_inverted: true,
        brighter: true,
        transparent: true,
    };
    let (pdf_bytes, _) = plotted(&file, "fax-adjusted.tif", Some(adjusted));
    let pdf = String::from_utf8_lossy(&pdf_bytes);
    // Its grey tones lifted by 0.4.
    assert!(pdf.contains("/Decode [0.4 1.4]"), "the tone map, {pdf}");
    assert!(pdf.contains("/Gf500 gs"), "half faded");
    assert!(pdf.contains("W* n"), "clipped");
    assert!(!pdf.contains("q 1 g"), "transparent, no white under it");
    // The toned image is the one drawn, not the file's own.
    assert!(pdf.contains("/Im1 Do"), "drawn");
    assert!(!pdf.contains("/Im0 Do"), "its own tones");
}

/// The JPEG tables of the JPEG tests without their end of image.
pub(super) fn tables_head() -> Vec<u8> {
    let t = tables();
    t[..t.len() - 2].to_vec()
}

#[test]
fn a_jpeg_coded_tiff_image_in_two_strips_is_plotted_as_one_jpeg_stream() {
    // Grey, 8 by 16 pixels: two strips of one block each.
    let strips = vec![strip(8, 8, None, &[0x3f]), strip(8, 8, None, &[0xbd])];
    let shorts = [
        (256, 8),
        (257, 16),
        (258, 8),
        (259, 7),
        (262, 1),
        (277, 1),
        (278, 8),
    ];
    let file = tiff_file(&shorts, false, &strips, &tables());
    let (pdf_bytes, _) = plotted(&file, "jpeg-strips.tif", None);
    let (dict, stream) = image_of(&pdf_bytes, 8, 16, "jpeg-strips.tif");
    assert!(
        dict.contains("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode"),
        "{dict}"
    );
    // The tables, the frame of the image's 16 rows, a restart after each
    // strip's block, the strips' data with a restart marker between them.
    let mut expected = tables_head();
    expected.extend([0xff, 0xc0, 0, 11, 8, 0, 16, 0, 8, 1, 1, 0x11, 0]);
    expected.extend([0xff, 0xdd, 0, 4, 0, 1]);
    expected.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
    expected.extend([0x3f, 0xff, 0xd0, 0xbd, 0xff, 0xd9]);
    assert_eq!(stream, expected, "the joined JPEG stream");
    assert!(
        String::from_utf8_lossy(&pdf_bytes).contains("/Im0 Do"),
        "the image drawn"
    );
}

/// A colour strip of one block a component, 8 by 8 pixels, each block's
/// value 0.
fn colour_strip() -> Vec<u8> {
    let mut s = vec![0xff, 0xd8];
    s.extend([0xff, 0xc0, 0, 17, 8, 0, 8, 0, 8, 3]);
    s.extend([1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    s.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
    s.extend([0x03, 0xff, 0xd9]);
    s
}

#[test]
fn a_jpeg_coded_colour_tiff_image_keeps_its_colours() {
    for (photometric, transform) in [(6, "/ColorTransform 1"), (2, "/ColorTransform 0")] {
        let shorts = [
            (256, 8),
            (257, 8),
            (258, 8),
            (259, 7),
            (262, photometric),
            (277, 3),
            (278, 8),
        ];
        let file = tiff_file(&shorts, false, &[colour_strip()], &tables());
        let image = pdf_image::of_bitmap(&file, "image/tiff").unwrap();
        assert!(
            image.entries.contains("/ColorSpace /DeviceRGB") && image.entries.contains(transform),
            "{}",
            image.entries
        );
        // One strip: the tables and the strip.
        let mut expected = tables_head();
        expected.extend(&colour_strip()[2..]);
        assert_eq!(image.stream, expected);
    }
    // A grey JPEG stream where the file names colours: refused.
    let shorts = [
        (256, 8),
        (257, 8),
        (258, 8),
        (259, 7),
        (262, 6),
        (277, 3),
        (278, 8),
    ];
    let file = tiff_file(&shorts, false, &[strip(8, 8, None, &[0x3f])], &tables());
    assert!(pdf_image::of_bitmap(&file, "image/tiff").is_err());
}
