// SPDX-License-Identifier: MIT
//! Writer tests of plotted BMP, TIFF and GIF images (mitcad#5318): each
//! attached in the model space, shown through a sheet's viewport and
//! plotted. The PDF holds the image's pixels as an image object (the
//! stream inflated is the file's pixels, its transparent pixels a soft
//! mask) with the clip, fade, tones and transparency a PNG image has; the
//! SVG holds the file as it is, whose pixels decode the same.

use serde_json::json;

use super::def::{Drawing, DrawingSheet};
use super::drafting_def::DrawingDrafting;
use super::pdf;
use super::pdf_image;
use super::plot::sheet_plot;
use super::plot_image::mime_of;
use super::sheet::Sheet;
use super::svg;
use mitcad_model::drafting::underlay::{
    self, Adjust, ClipEdit, Placing, image_info, remember_found, set_transparency,
};
use mitcad_model::drafting::{Drafting, SpaceId};

/// The images' colours: black, red, blue and white.
const PALETTE: [[u8; 3]; 4] = [[0, 0, 0], [255, 0, 0], [0, 0, 255], [255, 255, 255]];

/// The images' pixels, 4 by 2, as indices of [`PALETTE`], rows from the
/// top.
const INDICES: [[u8; 4]; 2] = [[0, 1, 2, 3], [3, 2, 1, 0]];

fn colour(x: usize, y: usize) -> [u8; 3] {
    PALETTE[usize::from(INDICES[y][x])]
}

/// The images' pixels as RGB samples, rows from the top.
fn expected_rgb() -> Vec<u8> {
    (0..2)
        .flat_map(|y| (0..4).flat_map(move |x| colour(x, y)))
        .collect()
}

/// A BMP file of 24 bits a pixel, rows bottom-up, at 100 dpi.
fn bmp_24() -> Vec<u8> {
    let (w, h) = (4u32, 2u32);
    let stride = (w * 3).div_ceil(4) * 4;
    let mut f = b"BM".to_vec();
    f.extend((54 + stride * h).to_le_bytes());
    f.extend([0; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend((w as i32).to_le_bytes());
    f.extend((h as i32).to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(24u16.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    f.extend((stride * h).to_le_bytes());
    f.extend(3937u32.to_le_bytes());
    f.extend(3937u32.to_le_bytes());
    f.extend([0; 8]);
    for y in (0..h as usize).rev() {
        let mut row = Vec::new();
        for x in 0..w as usize {
            let [r, g, b] = colour(x, y);
            row.extend([b, g, r]);
        }
        row.resize(stride as usize, 0);
        f.extend(row);
    }
    f
}

/// A BMP file of 8 bits a pixel through a palette of four colours, rows
/// top-down (a negative height).
fn bmp_8_top_down() -> Vec<u8> {
    let (w, h) = (4u32, 2u32);
    let stride = (w * 8).div_ceil(32) * 4;
    let data_at = 54 + 4 * 4;
    let mut f = b"BM".to_vec();
    f.extend((data_at + stride * h).to_le_bytes());
    f.extend([0; 4]);
    f.extend(data_at.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend((w as i32).to_le_bytes());
    f.extend((-(h as i32)).to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(8u16.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    f.extend((stride * h).to_le_bytes());
    f.extend([0; 8]);
    f.extend(4u32.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    for [r, g, b] in PALETTE {
        f.extend([b, g, r, 0]);
    }
    for row in INDICES {
        let mut line = row.to_vec();
        line.resize(stride as usize, 0);
        f.extend(line);
    }
    f
}

/// A TIFF file of RGB samples (with an unassociated alpha sample when
/// `alpha` gives each pixel's) in one strip, uncompressed or PackBits
/// (literal runs), in either byte order.
fn tiff_rgb(big_endian: bool, packbits: bool, alpha: Option<[[u8; 4]; 2]>) -> Vec<u8> {
    let (w, h) = (4u16, 2u16);
    let mut pixels = Vec::new();
    for y in 0..2 {
        for x in 0..4 {
            pixels.extend(colour(x, y));
            if let Some(a) = alpha {
                pixels.push(a[y][x]);
            }
        }
    }
    let spp: u16 = if alpha.is_some() { 4 } else { 3 };
    let data = if packbits {
        // Each row a literal run of its bytes.
        let row = usize::from(w * spp);
        pixels
            .chunks(row)
            .flat_map(|r| {
                let mut run = vec![(r.len() - 1) as u8];
                run.extend(r);
                run
            })
            .collect()
    } else {
        pixels
    };
    let mut entries: Vec<(u16, u16, u32)> = vec![
        (256, 3, u32::from(w)),
        (257, 3, u32::from(h)),
        (258, 3, 8),
        (259, 3, if packbits { 32773 } else { 1 }),
        (262, 3, 2),
        (273, 4, 0),
        (277, 3, u32::from(spp)),
        (278, 3, u32::from(h)),
        (279, 4, data.len() as u32),
    ];
    if alpha.is_some() {
        entries.push((338, 3, 2));
    }
    // The strip after the header and the directory.
    let offset = 8 + 2 + 12 * entries.len() + 4;
    entries[5].2 = offset as u32;
    let u16b = |v: u16| {
        if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let u32b = |v: u32| {
        if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let mut f = if big_endian {
        b"MM\0*".to_vec()
    } else {
        b"II*\0".to_vec()
    };
    f.extend(u32b(8));
    f.extend(u16b(entries.len() as u16));
    for (tag, kind, value) in entries {
        f.extend(u16b(tag));
        f.extend(u16b(kind));
        f.extend(u32b(1));
        if kind == 3 {
            f.extend(u16b(value as u16));
            f.extend([0, 0]);
        } else {
            f.extend(u32b(value));
        }
    }
    f.extend(u32b(0));
    assert_eq!(f.len(), offset);
    f.extend(data);
    f
}

/// A GIF file of the four colours, its LZW codes of 3 bits each (a clear
/// code before every two pixels keeps them that wide), with a transparent
/// colour when given.
fn gif_file(transparent: Option<u8>) -> Vec<u8> {
    let (w, h) = (4u16, 2u16);
    let mut codes: Vec<u32> = Vec::new();
    for pair in INDICES.concat().chunks(2) {
        codes.push(4);
        codes.extend(pair.iter().map(|i| u32::from(*i)));
    }
    codes.push(5);
    let mut data = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for code in codes {
        acc |= code << bits;
        bits += 3;
        while bits >= 8 {
            data.push(acc as u8);
            acc >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        data.push(acc as u8);
    }
    let mut f = b"GIF89a".to_vec();
    f.extend(w.to_le_bytes());
    f.extend(h.to_le_bytes());
    // A global colour table of four colours.
    f.extend([0x81, 0, 0]);
    for c in PALETTE {
        f.extend(c);
    }
    if let Some(t) = transparent {
        f.extend([0x21, 0xf9, 4, 1, 0, 0, t, 0]);
    }
    f.push(0x2c);
    f.extend([0, 0, 0, 0]);
    f.extend(w.to_le_bytes());
    f.extend(h.to_le_bytes());
    f.push(0);
    // The LZW code size, the data's sub-blocks and the trailer.
    f.push(2);
    for chunk in data.chunks(255) {
        f.push(chunk.len() as u8);
        f.extend(chunk);
    }
    f.push(0);
    f.push(0x3b);
    f
}

/// How a plotted image is adjusted (the plot helpers here are also
/// mitcad#5332's tests').
#[derive(Default)]
pub(super) struct Adjusted {
    pub(super) clip_inverted: bool,
    pub(super) brighter: bool,
    pub(super) transparent: bool,
}

/// A new folder for one plotted file: tests run at the same time, so its
/// name counts the calls beside the process.
fn folder() -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mitcad-plot-image-5318-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The PDF and the SVG of a sheet whose model space viewport shows the
/// image file `bytes`, written as `name` and attached at 10,10. The file
/// and its folder are gone again after it.
pub(super) fn plotted(bytes: &[u8], name: &str, adjusted: Option<Adjusted>) -> (Vec<u8>, String) {
    let dir = folder();
    let file = dir.join(name);
    std::fs::write(&file, bytes).unwrap();
    let stored = file.to_string_lossy().into_owned();
    let info = image_info(bytes).unwrap();
    let mut d = Drafting::new();
    let h = underlay::attach_image(
        &mut d,
        &SpaceId::Model,
        &stored,
        &info,
        // About 20 mm wide (one unit a pixel's width without a resolution).
        &Placing {
            at: [10.0, 10.0],
            scale: 20.0,
            ..Placing::default()
        },
    )
    .unwrap();
    remember_found(&mut d, &stored, &file);
    if let Some(a) = adjusted {
        if a.clip_inverted {
            underlay::clip(
                &mut d,
                &SpaceId::Model,
                h,
                &ClipEdit::Boundary {
                    points: vec![[12.0, 11.0], [16.0, 13.0]],
                    inverted: true,
                },
            )
            .unwrap();
        }
        if a.brighter {
            let adjust = Adjust {
                brightness: Some(70),
                contrast: Some(50),
                fade: Some(50),
                monochrome: None,
            };
            underlay::adjust(&mut d, &SpaceId::Model, &[h], &adjust).unwrap();
        }
        if a.transparent {
            assert_eq!(set_transparency(&mut d, &SpaceId::Model, &[h], true), 1);
        }
    }
    let views = json!([{
        "id": 1,
        "kind": {"type": "base", "direction": "front"},
        "place": [210.0, 148.5],
        "subject": {
            "type": "model_space",
            "window": {"min": [0.0, 0.0], "max": [100.0, 60.0]},
            "scale": 1.0,
            "frozen_layers": [],
        }
    }]);
    let mut drawing: Drawing =
        serde_json::from_value(json!({"uid": "D1", "name": "Drawing1", "sheets": []})).unwrap();
    let mut sheet = DrawingSheet::new("Sheet1");
    sheet.size = super::SheetSize::A3;
    sheet.paper = Some("P1".to_owned());
    sheet.views = serde_json::from_value(views).unwrap_or_else(|e| panic!("{e}"));
    drawing.sheets.push(sheet.into());
    drawing.drafting = DrawingDrafting::of(d);
    let (w, h) = drawing.sheets[0].dimensions();
    let plot = sheet_plot(&drawing, 0, w, h).unwrap();
    let page = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups: Vec::new(),
        widths: Default::default(),
    };
    let pdf_bytes = pdf::write_plotted(std::slice::from_ref(&page), &[Some(plot.clone())], "Plot");
    let svg_text = svg::write_plotted(&page, Some(&plot));
    std::fs::remove_dir_all(&dir).unwrap();
    (pdf_bytes, svg_text)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// The image objects of a PDF: each one's dictionary and its stream.
pub(super) fn image_objects(pdf: &[u8]) -> Vec<(String, Vec<u8>)> {
    const STREAM: &[u8] = b">>\nstream\n";
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(k) = find(&pdf[at..], b"/Subtype /Image") {
        let key = at + k;
        let open = pdf[..key]
            .windows(3)
            .rposition(|w| w == b"<< ")
            .expect("the dictionary's start");
        let head = key + find(&pdf[key..], STREAM).expect("the stream");
        let dict = String::from_utf8_lossy(&pdf[open..head]).into_owned();
        let length: usize = dict
            .split("/Length ")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse().ok())
            .expect("the stream's length");
        let start = head + STREAM.len();
        out.push((dict, pdf[start..start + length].to_vec()));
        at = start + length;
    }
    out
}

pub(super) fn inflated(stream: &[u8]) -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec_zlib(stream).expect("a Deflate stream")
}

/// The PDF holds the image's pixels as an RGB image object (its soft
/// mask's samples `mask` when given) drawn on the page; the SVG holds the
/// file as it is, whose pixels decode the same.
fn assert_pixels_plotted(file: &[u8], name: &str, mask: Option<Vec<u8>>) {
    let (pdf_bytes, svg_text) = plotted(file, name, None);
    let pdf_text = String::from_utf8_lossy(&pdf_bytes).into_owned();
    let images = image_objects(&pdf_bytes);
    let (dict, stream) = images
        .iter()
        .find(|(d, _)| d.contains("/DeviceRGB"))
        .unwrap_or_else(|| panic!("{name}: no RGB image object in {pdf_text}"));
    assert!(dict.contains("/Width 4 /Height 2"), "{name}: {dict}");
    assert!(
        dict.contains("/BitsPerComponent 8 /Filter /FlateDecode"),
        "{name}: {dict}"
    );
    assert_eq!(
        inflated(stream),
        expected_rgb(),
        "{name}: the image's pixels"
    );
    match &mask {
        Some(alpha) => {
            assert!(dict.contains("/SMask"), "{name}: {dict}");
            let (_, mask_stream) = images
                .iter()
                .find(|(d, _)| d.contains("/DeviceGray"))
                .unwrap_or_else(|| panic!("{name}: no soft mask"));
            assert_eq!(&inflated(mask_stream), alpha, "{name}: the soft mask");
        }
        None => assert!(!dict.contains("/SMask"), "{name}: opaque, {dict}"),
    }
    assert!(pdf_text.contains("/Im0 Do"), "{name}: the image drawn");
    // The SVG: the file embedded as it is.
    let mime = mime_of(file).unwrap();
    let prefix = format!("href=\"data:{mime};base64,");
    let start = svg_text
        .find(&prefix)
        .unwrap_or_else(|| panic!("{name}: no {mime} image in {svg_text}"))
        + prefix.len();
    let end = start + svg_text[start..].find('"').unwrap();
    let embedded = mitcad_model::library::decode_base64(&svg_text[start..end]).unwrap();
    assert_eq!(embedded, file, "{name}: the SVG's file");
    let decoded = pdf_image::of_bitmap(&embedded, mime).unwrap();
    assert_eq!(
        inflated(&decoded.stream),
        expected_rgb(),
        "{name}: the SVG's pixels"
    );
}

#[test]
fn a_bmp_image_s_pixels_are_plotted_in_pdf_and_svg() {
    assert_pixels_plotted(&bmp_24(), "site-24.bmp", None);
    assert_pixels_plotted(&bmp_8_top_down(), "site-8.bmp", None);
}

#[test]
fn a_tiff_image_s_pixels_are_plotted_in_pdf_and_svg() {
    assert_pixels_plotted(&tiff_rgb(false, false, None), "site-le.tif", None);
    assert_pixels_plotted(&tiff_rgb(true, true, None), "site-be-packbits.tif", None);
    // An alpha sample: the soft mask.
    let alpha = [[255, 0, 255, 128], [255, 255, 0, 255]];
    let mask: Vec<u8> = alpha.concat();
    assert_pixels_plotted(
        &tiff_rgb(false, true, Some(alpha)),
        "site-alpha.tif",
        Some(mask),
    );
}

#[test]
fn a_gif_image_s_pixels_are_plotted_in_pdf_and_svg() {
    assert_pixels_plotted(&gif_file(None), "site.gif", None);
    // Its transparent colour (white): the soft mask.
    let mask: Vec<u8> = INDICES
        .concat()
        .iter()
        .map(|i| if *i == 3 { 0 } else { 255 })
        .collect();
    assert_pixels_plotted(&gif_file(Some(3)), "site-clear.gif", Some(mask));
}

#[test]
fn a_bmp_tiff_or_gif_image_is_clipped_faded_brightened_and_transparent_as_a_png_is() {
    let files = [
        (bmp_24(), "adjusted.bmp"),
        (tiff_rgb(true, false, None), "adjusted.tif"),
        (gif_file(None), "adjusted.gif"),
    ];
    for (file, name) in files {
        let adjusted = Adjusted {
            clip_inverted: true,
            brighter: true,
            transparent: true,
        };
        let (pdf_bytes, _) = plotted(&file, name, Some(adjusted));
        let pdf = String::from_utf8_lossy(&pdf_bytes);
        // Its tones lifted by 0.4 in each of its three components.
        assert!(
            pdf.contains("/Decode [0.4 1.4 0.4 1.4 0.4 1.4]"),
            "{name}: the tone map, {pdf}"
        );
        assert!(pdf.contains("/Gf500 gs"), "{name}: half faded");
        assert!(pdf.contains("W* n"), "{name}: clipped");
        assert!(
            !pdf.contains("q 1 g"),
            "{name}: transparent, no white under it"
        );
        // The toned image is the one drawn, not the file's own.
        assert!(pdf.contains("/Im1 Do"), "{name}: drawn");
        assert!(!pdf.contains("/Im0 Do"), "{name}: its own tones");
        // Opaque under white when not transparent.
        let (pdf_bytes, _) = plotted(&file, name, Some(Adjusted::default()));
        assert!(
            String::from_utf8_lossy(&pdf_bytes).contains("q 1 g"),
            "{name}: white under it"
        );
    }
}

#[test]
fn an_image_that_cannot_be_decoded_plots_no_image_object() {
    // A GIF cut short in its colour table.
    let mut broken = gif_file(None);
    broken.truncate(16);
    let (pdf_bytes, _) = plotted(&broken, "broken.gif", None);
    assert!(image_objects(&pdf_bytes).is_empty(), "no image object");
    assert!(pdf_image::of_bitmap(&[0u8; 2], "image/png").is_err());
}
