// SPDX-License-Identifier: MIT
//! A PDF underlay's page drawn whole (mitcad#5319), on synthetic pages:
//! a text in an embedded font drawn as its glyphs' outlines and snapped to
//! (its insertion point and its outline's nearest point), a text in a font
//! the file does not embed drawn as a run in a font MitCad has at its size
//! and place, an image decoded and handed to the view from its file, an
//! inline image, an axial and a radial shading painted as bands within
//! their area, a clipping path (a rectangle and an L-shaped one) cutting
//! lines, fills, texts and images, a dash pattern cutting a line, and the
//! note counting only what is still not drawn.

use std::collections::HashSet;
use std::fmt::Write as _;

use super::pdf_clip::signed_area2;
use super::samples::{self, Object};
use super::*;
use crate::rect::Rect;
use crate::render::{PenGroup, ViewSpec, ViewTiles, render_view};
use crate::snap::{SnapAsk, SnapKind, SnapSettings, snap_in};

/// Millimetres in PDF points.
fn pt(mm: f64) -> String {
    format!("{:.4}", mm * 72.0 / 25.4)
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn points(page: &PdfPage) -> Vec<[f64; 2]> {
    page.paths
        .iter()
        .flat_map(|p| p.parts.iter())
        .flat_map(|part| part.as_chunks::<2>().0.to_vec())
        .collect()
}

/// The area of a path's rings (even-odd), square millimetres.
fn area(p: &PdfPath) -> f64 {
    p.parts
        .iter()
        .map(|part| {
            let ring: Vec<[f64; 2]> = part.as_chunks::<2>().0.to_vec();
            signed_area2(&ring) / 2.0
        })
        .sum::<f64>()
        .abs()
}

fn spec(window: Rect) -> ViewSpec {
    ViewSpec {
        window,
        pixel: 0.05,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    }
}

fn view(d: &Drafting) -> ViewTiles {
    let window = Rect::new([0.0, 0.0], [210.0, 297.0]);
    render_view(d, &SpaceId::Model, &spec(window), &HashSet::new(), &|_| {
        false
    })
    .unwrap()
}

fn groups(v: &ViewTiles) -> Vec<&PenGroup> {
    v.tiles.iter().flat_map(|t| t.groups.iter()).collect()
}

fn attached(page: PdfPage) -> Drafting {
    let mut d = Drafting::new();
    attach_pdf(
        &mut d,
        &SpaceId::Model,
        "plan.pdf",
        1,
        page,
        &Placing::default(),
    )
    .unwrap();
    d
}

fn snap(d: &Drafting, cursor: [f64; 2], kinds: &[SnapKind]) -> crate::snap::Snapped {
    let settings = SnapSettings {
        running: kinds.to_vec(),
        ..SnapSettings::default()
    };
    let s = SnapAsk {
        cursor,
        aperture: 1.0,
        base: None,
        only: None,
        acquired: &[],
        ucs: crate::command::Ucs::WORLD,
        settings: &settings,
    };
    snap_in(&d.tables, &d.model, &s)
}

/// The folder the tests' page images are written to.
fn image_folder() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mitcad-underlay-5319-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    set_image_dir(Some(dir.clone()));
    dir
}

// --- Texts ----------------------------------------------------------------------------

/// A page with `AA` at (50, 60) mm, 10 points high, in the embedded
/// square font, and `Hello` and `World` at (20, 100) mm, 12 points high,
/// in Helvetica, which the file does not embed (500 units wide each; a gap
/// of two ems before `World`).
fn text_page() -> PdfPage {
    let mut content = String::new();
    let _ = writeln!(
        content,
        "BT /F1 10 Tf 1 0 0 1 {} {} Tm (AA) Tj ET",
        pt(50.0),
        pt(60.0)
    );
    let _ = writeln!(
        content,
        "BT /F2 12 Tf 1 0 0 1 {} {} Tm [(Hello) -2000 (World)] TJ ET",
        pt(20.0),
        pt(100.0)
    );
    let widths = vec!["500"; 95].join(" ");
    let objects = [
        Object::Dict(
            "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Square /FirstChar 65 \
             /LastChar 65 /Widths [600] /FontDescriptor 6 0 R >>"
                .to_string(),
        ),
        Object::Dict(
            "<< /Type /FontDescriptor /FontName /ABCDEF+Square /Flags 4 \
             /FontBBox [0 0 600 800] /ItalicAngle 0 /Ascent 800 /Descent -200 \
             /CapHeight 700 /StemV 80 /FontFile2 7 0 R >>"
                .to_string(),
        ),
        Object::Stream(String::new(), samples::square_font()),
        Object::Dict(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 32 \
             /LastChar 126 /Widths [{widths}] /Encoding /WinAnsiEncoding >>"
        )),
    ];
    let pdf = samples::pdf_page(
        content.as_bytes(),
        "/Font << /F1 5 0 R /F2 8 0 R >>",
        &objects,
    );
    read_page(pdf, 1).unwrap()
}

#[test]
fn an_embedded_font_s_text_is_drawn_as_its_glyphs_outlines() {
    let page = text_page();
    let em = 10.0 * MM;
    // Each `A` a square from 0.1 to 0.5 em across and up to 0.4 em, the
    // second 0.6 em on.
    let fills: Vec<&PdfPath> = page.paths.iter().filter(|p| p.fill.is_some()).collect();
    assert_eq!(fills.len(), 1, "{:#?}", page.paths);
    assert_eq!(fills[0].fill, Some([0, 0, 0]));
    assert_eq!(fills[0].parts.len(), 2, "{:?}", fills[0].parts);
    let all = points(&page);
    for k in 0..2 {
        let x0 = 50.0 + (0.6 * k as f64 + 0.1) * em;
        let x1 = 50.0 + (0.6 * k as f64 + 0.5) * em;
        for corner in [
            [x0, 60.0],
            [x1, 60.0],
            [x1, 60.0 + 0.4 * em],
            [x0, 60.0 + 0.4 * em],
        ] {
            assert!(
                all.iter()
                    .any(|p| near(p[0], corner[0], 1e-3) && near(p[1], corner[1], 1e-3)),
                "no corner {corner:?} in {all:?}"
            );
        }
    }
    assert!((area(fills[0]) - 2.0 * 0.16 * em * em).abs() < 1e-3);
    // Its insertion point is kept; it is not drawn again as a run.
    let text = page.runs.iter().find(|t| t.outlined).unwrap();
    assert_eq!(text.text, "AA");
    assert!(near(text.at[0], 50.0, 1e-3) && near(text.at[1], 60.0, 1e-3));
    assert!(near(text.along[0], 1.2 * em, 1e-3), "{:?}", text.along);
    assert_eq!(text.font, "Square");
    assert!(page.left_out_note().is_none(), "{:?}", page.left_out_note());
}

/// Millimetres per point.
const MM: f64 = 25.4 / 72.0;

#[test]
fn a_text_in_a_font_the_file_does_not_embed_is_drawn_in_one_mitcad_has() {
    let page = text_page();
    let runs: Vec<&PdfText> = page.runs.iter().filter(|t| !t.outlined).collect();
    assert_eq!(runs.len(), 2, "{runs:#?}");
    let (hello, world) = (runs[0], runs[1]);
    assert_eq!(hello.text, "Hello");
    assert_eq!(hello.font, "Helvetica");
    assert!(near(hello.at[0], 20.0, 1e-3) && near(hello.at[1], 100.0, 1e-3));
    // Five glyphs of half an em, 12 points.
    assert!(
        near(hello.along[0], 2.5 * 12.0 * MM, 1e-3),
        "{:?}",
        hello.along
    );
    assert!(near(hello.up[1], 12.0 * MM, 1e-3), "{:?}", hello.up);
    // `World` after the gap of two ems.
    assert_eq!(world.text, "World");
    assert!(
        near(world.at[0], 20.0 + 4.5 * 12.0 * MM, 1e-3),
        "{:?}",
        world.at
    );
    // The view draws it as a run at its place, size and width.
    let d = attached(page);
    let v = view(&d);
    let runs: Vec<&crate::render::TextRun> =
        groups(&v).iter().flat_map(|g| g.texts.iter()).collect();
    let run = runs.iter().find(|r| r.text == "Hello").unwrap();
    assert_eq!(run.font, "Helvetica");
    assert!(
        near(run.at[0], 20.0, 1e-3) && near(run.at[1], 100.0, 1e-3),
        "{run:?}"
    );
    assert!(near(run.width, 2.5 * 12.0 * MM, 1e-3), "{run:?}");
    assert!(near(run.height, 0.7 * 12.0 * MM, 1e-3), "{run:?}");
    assert!(near(run.rotation, 0.0, 1e-9) && near(run.oblique, 0.0, 1e-9));
    assert!(runs.iter().any(|r| r.text == "World"));
    // The embedded font's text is not drawn as a run.
    assert!(!runs.iter().any(|r| r.text == "AA"));
}

#[test]
fn a_page_s_texts_are_snapped_to_their_insertion_and_nearest_points() {
    let d = attached(text_page());
    let s = snap(&d, [50.3, 60.2], &[SnapKind::Insertion]);
    assert_eq!(s.snap, Some(SnapKind::Insertion), "{s:?}");
    assert!(
        near(s.point[0], 50.0, 1e-3) && near(s.point[1], 60.0, 1e-3),
        "{s:?}"
    );
    let s = snap(&d, [20.4, 100.3], &[SnapKind::Insertion]);
    assert_eq!(s.snap, Some(SnapKind::Insertion), "{s:?}");
    assert!(
        near(s.point[0], 20.0, 1e-3) && near(s.point[1], 100.0, 1e-3),
        "{s:?}"
    );
    // The glyph's top edge, 0.4 em up.
    let top = 60.0 + 0.4 * 10.0 * MM;
    let s = snap(&d, [51.0, top + 0.2], &[SnapKind::Nearest]);
    assert_eq!(s.snap, Some(SnapKind::Nearest), "{s:?}");
    assert!(near(s.point[1], top, 1e-3), "{s:?}");
    // The run's baseline.
    let s = snap(&d, [22.0, 100.2], &[SnapKind::Nearest]);
    assert_eq!(s.snap, Some(SnapKind::Nearest), "{s:?}");
    assert!(near(s.point[1], 100.0, 1e-3), "{s:?}");
}

// --- Images ---------------------------------------------------------------------------

/// A page with a 2 by 2 RGB image (red, green / blue, white), 20 by 10 mm
/// with its lower left corner at (30, 40) mm, and an inline gray image of
/// one pixel, 5 mm square at (100, 100) mm.
fn image_page() -> PdfPage {
    let pixels = vec![255u8, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&pixels, 6);
    let mut content = Vec::new();
    content.extend(
        format!(
            "q {} 0 0 {} {} {} cm /Im1 Do Q\n",
            pt(20.0),
            pt(10.0),
            pt(30.0),
            pt(40.0)
        )
        .into_bytes(),
    );
    content.extend(
        format!(
            "q {} 0 0 {} {} {} cm BI /W 1 /H 1 /CS /G /BPC 8 ID ",
            pt(5.0),
            pt(5.0),
            pt(100.0),
            pt(100.0)
        )
        .into_bytes(),
    );
    content.push(0x80);
    content.extend(b" EI Q\n");
    let objects = [Object::Stream(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /Filter /FlateDecode"
            .to_string(),
        packed,
    )];
    let pdf = samples::pdf_page(&content, "/XObject << /Im1 5 0 R >>", &objects);
    read_page(pdf, 1).unwrap()
}

/// A PNG file's pixels (RGB or RGBA, filter 0 rows) and its size.
fn png_pixels(bytes: &[u8]) -> (u32, u32, usize, Vec<u8>) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let mut at = 8;
    let (mut w, mut h, mut channels) = (0, 0, 0);
    let mut idat = Vec::new();
    while at + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind = &bytes[at + 4..at + 8];
        let data = &bytes[at + 8..at + 8 + len];
        match kind {
            b"IHDR" => {
                w = u32::from_be_bytes(data[0..4].try_into().unwrap());
                h = u32::from_be_bytes(data[4..8].try_into().unwrap());
                channels = if data[9] == 6 { 4 } else { 3 };
            }
            b"IDAT" => idat.extend_from_slice(data),
            _ => {}
        }
        at += 12 + len;
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).unwrap();
    let mut out = Vec::new();
    for row in raw.chunks(w as usize * channels + 1) {
        assert_eq!(row[0], 0);
        out.extend_from_slice(&row[1..]);
    }
    (w, h, channels, out)
}

#[test]
fn a_page_s_images_are_decoded_and_drawn_from_their_files() {
    let dir = image_folder();
    let page = image_page();
    assert_eq!(page.rasters.len(), 2, "{:?}", page.reasons);
    let image = &page.rasters[0];
    assert_eq!(image.pixels, [2, 2]);
    assert!(!image.jpeg && !image.alpha);
    assert!(near(image.at[0], 30.0, 1e-3) && near(image.at[1], 40.0, 1e-3));
    assert!(near(image.u[0], 20.0, 1e-3) && near(image.u[1], 0.0, 1e-3));
    assert!(near(image.v[0], 0.0, 1e-3) && near(image.v[1], 10.0, 1e-3));
    let bytes = pdf_image::unbase64(&image.data);
    let (w, h, channels, pixels) = png_pixels(&bytes);
    assert_eq!((w, h, channels), (2, 2, 3));
    assert_eq!(pixels, [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
    // The inline image: one gray pixel.
    let inline = &page.rasters[1];
    assert_eq!(inline.pixels, [1, 1]);
    let (_, _, _, gray) = png_pixels(&pdf_image::unbase64(&inline.data));
    assert_eq!(gray, [128, 128, 128]);
    assert!(near(inline.u[0], 5.0, 1e-3));
    assert!(page.left_out_note().is_none(), "{:?}", page.left_out_note());
    // The view paints it from its file, as an attached image.
    let d = attached(page);
    let v = view(&d);
    let paints: Vec<&crate::render::ImagePaint> =
        groups(&v).iter().flat_map(|g| g.images.iter()).collect();
    assert_eq!(paints.len(), 2, "{paints:#?}");
    let paint = paints.iter().find(|p| p.pixels == [2.0, 2.0]).unwrap();
    assert!(near(paint.at[0], 30.0, 1e-3) && near(paint.at[1], 40.0, 1e-3));
    assert!(near(paint.u[0], 20.0, 1e-3) && near(paint.v[1], 10.0, 1e-3));
    let file = std::path::Path::new(&paint.found);
    assert!(file.starts_with(&dir), "{file:?}");
    assert_eq!(std::fs::read(file).unwrap(), bytes);
    assert!(paint.page_clip.is_empty());
}

#[test]
fn an_image_of_a_coding_mitcad_does_not_read_is_counted_with_why() {
    let content = format!("q {} 0 0 {} 0 0 cm /Im1 Do Q", pt(10.0), pt(10.0));
    let objects = [Object::Stream(
        "/Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /Filter /JPXDecode"
            .to_string(),
        vec![0, 0, 0, 12],
    )];
    let pdf = samples::pdf_page(content.as_bytes(), "/XObject << /Im1 5 0 R >>", &objects);
    let page = read_page(pdf, 1).unwrap();
    assert!(page.rasters.is_empty());
    assert_eq!(page.images, 1);
    assert_eq!(
        page.left_out_note().as_deref(),
        Some("the PDF page’s 1 image is not drawn (a JPEG 2000 image)")
    );
}

// --- Shadings -------------------------------------------------------------------------

#[test]
fn an_axial_shading_is_painted_as_bands_within_its_clip() {
    // Red to blue across a clip of 100 by 20 mm at (50, 50) mm.
    let content = format!(
        "q {} {} {} {} re W n /Sh1 sh Q",
        pt(50.0),
        pt(50.0),
        pt(100.0),
        pt(20.0)
    );
    let objects = [Object::Dict(format!(
        "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [{} 0 {} 0] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> \
         /Extend [true true] >>",
        pt(50.0),
        pt(150.0)
    ))];
    let pdf = samples::pdf_page(content.as_bytes(), "/Shading << /Sh1 5 0 R >>", &objects);
    let page = read_page(pdf, 1).unwrap();
    assert!(page.paths.len() > 100, "{}", page.paths.len());
    assert!(
        page.paths
            .iter()
            .all(|p| p.fill.is_some() && p.stroke.is_none())
    );
    // The bands cover the clip once.
    let total: f64 = page.paths.iter().map(area).sum();
    assert!((total - 2000.0).abs() < 0.01, "{total}");
    let all = points(&page);
    assert!(all.iter().all(|p| p[0] >= 50.0 - 1e-6
        && p[0] <= 150.0 + 1e-6
        && p[1] >= 50.0 - 1e-6
        && p[1] <= 70.0 + 1e-6));
    // Red on the left, blue on the right, purple between.
    let at = |x: f64| {
        page.paths
            .iter()
            .find(|p| {
                let xs: Vec<f64> = p.parts[0].iter().step_by(2).copied().collect();
                xs.iter().copied().fold(f64::INFINITY, f64::min) <= x
                    && xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) >= x
            })
            .and_then(|p| p.fill)
            .unwrap()
    };
    assert_eq!(at(50.1), [255, 0, 0]);
    assert_eq!(at(149.9), [0, 0, 255]);
    let mid = at(100.0);
    assert!(
        (i32::from(mid[0]) - 128).abs() <= 2 && (i32::from(mid[2]) - 128).abs() <= 2,
        "{mid:?}"
    );
    assert!(page.left_out_note().is_none());
}

#[test]
fn a_radial_shading_is_painted_as_rings_that_do_not_overlap() {
    // White in the middle to black at 20 mm round (105, 150) mm.
    let content = "/Sh1 sh";
    let objects = [Object::Dict(format!(
        "<< /ShadingType 3 /ColorSpace /DeviceGray /Coords [{x} {y} 0 {x} {y} {r}] \
         /Function << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >> >>",
        x = pt(105.0),
        y = pt(150.0),
        r = pt(20.0)
    ))];
    let pdf = samples::pdf_page(content.as_bytes(), "/Shading << /Sh1 5 0 R >>", &objects);
    let page = read_page(pdf, 1).unwrap();
    assert!(page.paths.len() > 100, "{}", page.paths.len());
    let total: f64 = page.paths.iter().map(area).sum();
    let disc = std::f64::consts::PI * 400.0;
    assert!((total - disc).abs() < 0.01 * disc, "{total} {disc}");
    let all = points(&page);
    assert!(
        all.iter()
            .all(|p| (p[0] - 105.0).hypot(p[1] - 150.0) <= 20.0 + 1e-3)
    );
    // The innermost band is white, the outermost black.
    let inner = page
        .paths
        .iter()
        .find(|p| {
            p.parts
                .iter()
                .flat_map(|r| r.as_chunks::<2>().0.to_vec())
                .all(|q| (q[0] - 105.0).hypot(q[1] - 150.0) < 0.5)
        })
        .unwrap();
    assert_eq!(inner.fill, Some([255, 255, 255]));
    assert_eq!(page.paths.last().unwrap().fill, Some([0, 0, 0]));
}

// --- Clipping paths and dashes ----------------------------------------------------------

#[test]
fn a_clipping_path_cuts_lines_fills_texts_and_images() {
    let _dir = image_folder();
    let pixels = vec![0u8; 3];
    let mut content = String::new();
    // A clip of 50 mm square at (20, 20) mm.
    let _ = writeln!(
        content,
        "q {} {} {} {} re W n",
        pt(20.0),
        pt(20.0),
        pt(50.0),
        pt(50.0)
    );
    let _ = writeln!(
        content,
        "0 0 1 RG 0 {} m {} {} l S",
        pt(45.0),
        pt(210.0),
        pt(45.0)
    );
    let _ = writeln!(
        content,
        "0 g {} {} {} {} re f",
        pt(60.0),
        pt(60.0),
        pt(30.0),
        pt(30.0)
    );
    let _ = writeln!(
        content,
        "BT /F2 12 Tf 1 0 0 1 {} {} Tm (Hi) Tj ET",
        pt(30.0),
        pt(30.0)
    );
    let _ = writeln!(
        content,
        "q {} 0 0 {} {} {} cm /Im1 Do Q",
        pt(80.0),
        pt(10.0),
        pt(10.0),
        pt(30.0)
    );
    let _ = writeln!(content, "Q");
    let widths = vec!["500"; 95].join(" ");
    let objects = [
        Object::Dict(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 32 \
             /LastChar 126 /Widths [{widths}] /Encoding /WinAnsiEncoding >>"
        )),
        Object::Stream(
            "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB \
             /BitsPerComponent 8"
                .to_string(),
            pixels,
        ),
    ];
    let pdf = samples::pdf_page(
        content.as_bytes(),
        "/Font << /F2 5 0 R >> /XObject << /Im1 6 0 R >>",
        &objects,
    );
    let page = read_page(pdf, 1).unwrap();
    // The line within the clip only.
    let line = page.paths.iter().find(|p| p.stroke.is_some()).unwrap();
    let xs: Vec<f64> = line
        .parts
        .iter()
        .flat_map(|p| p.iter().step_by(2).copied())
        .collect();
    assert!(
        xs.iter().all(|x| *x >= 20.0 - 1e-6 && *x <= 70.0 + 1e-6),
        "{xs:?}"
    );
    assert!(xs.iter().any(|x| near(*x, 20.0, 1e-6)) && xs.iter().any(|x| near(*x, 70.0, 1e-6)));
    // The square's part within it: 10 by 10 mm.
    let fill = page.paths.iter().find(|p| p.fill.is_some()).unwrap();
    assert!((area(fill) - 100.0).abs() < 1e-3, "{}", area(fill));
    // The text and the image keep the clip to be drawn within.
    let text = page.runs.iter().find(|t| t.text == "Hi").unwrap();
    assert_eq!(text.clip.len(), 1);
    let image = &page.rasters[0];
    assert_eq!(image.clip.len(), 1);
    let d = attached(page);
    let v = view(&d);
    let paint = groups(&v)
        .iter()
        .flat_map(|g| g.images.iter())
        .next()
        .cloned()
        .unwrap();
    assert_eq!(paint.page_clip.len(), 1);
    let ring: Vec<[f64; 2]> = paint.page_clip[0].as_chunks::<2>().0.to_vec();
    assert!(
        ring.iter()
            .any(|p| near(p[0], 70.0, 1e-3) && near(p[1], 70.0, 1e-3)),
        "{ring:?}"
    );
    let run = groups(&v)
        .iter()
        .flat_map(|g| g.texts.iter())
        .find(|r| r.text == "Hi")
        .cloned()
        .unwrap();
    assert_eq!(run.clips.len(), 1);
    assert!(!run.clips[0].inverted);
}

#[test]
fn an_l_shaped_clip_cuts_a_fill_exactly() {
    // The clip: an L of the square (0, 0)–(40, 40) mm less (20, 20)–(40,
    // 40); the fill: the square (10, 10)–(30, 30). What is left: three
    // quarters of it, 300 mm².
    let l = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 20.0),
        (20.0, 20.0),
        (20.0, 40.0),
        (0.0, 40.0),
    ];
    let mut content = String::from("q ");
    for (i, (x, y)) in l.iter().enumerate() {
        let _ = write!(
            content,
            "{} {} {} ",
            pt(*x),
            pt(*y),
            if i == 0 { "m" } else { "l" }
        );
    }
    let _ = writeln!(content, "h W n");
    let _ = writeln!(
        content,
        "0 g {} {} {} {} re f Q",
        pt(10.0),
        pt(10.0),
        pt(20.0),
        pt(20.0)
    );
    let pdf = samples::pdf_page(content.as_bytes(), "", &[]);
    let page = read_page(pdf, 1).unwrap();
    assert_eq!(page.paths.len(), 1);
    let fill = &page.paths[0];
    assert!((area(fill) - 300.0).abs() < 1e-3, "{}", area(fill));
    // One ring, its corner at (20, 20) mm; nothing in the cut-away
    // quarter.
    assert_eq!(fill.parts.len(), 1, "{:?}", fill.parts);
    let all = points(&page);
    assert!(
        all.iter()
            .any(|p| near(p[0], 20.0, 1e-6) && near(p[1], 20.0, 1e-6))
    );
    assert!(
        !all.iter().any(|p| p[0] > 20.0 + 1e-6 && p[1] > 20.0 + 1e-6),
        "{all:?}"
    );
}

#[test]
fn a_dash_pattern_cuts_a_line_into_its_dashes() {
    // In millimetres: dashes of 3 with gaps of 2 along 20 mm; with a phase
    // of 1, the first dash is 2 long.
    let unit = 72.0 / 25.4;
    let content = format!(
        "{unit} 0 0 {unit} 0 0 cm 0.1 w [3 2] 0 d 10 10 m 30 10 l S [3 2] 1 d 10 20 m 30 20 l S"
    );
    let pdf = samples::pdf_page(content.as_bytes(), "", &[]);
    let page = read_page(pdf, 1).unwrap();
    assert_eq!(page.paths.len(), 2);
    let spans = |p: &PdfPath| -> Vec<(f64, f64)> {
        p.parts
            .iter()
            .map(|part| (part[0], part[part.len() - 2]))
            .collect()
    };
    let first = spans(&page.paths[0]);
    let want = [(10.0, 13.0), (15.0, 18.0), (20.0, 23.0), (25.0, 28.0)];
    assert_eq!(first.len(), want.len(), "{first:?}");
    for (got, want) in first.iter().zip(want) {
        assert!(
            near(got.0, want.0, 1e-3) && near(got.1, want.1, 1e-3),
            "{first:?}"
        );
    }
    let second = spans(&page.paths[1]);
    let want = [
        (10.0, 12.0),
        (14.0, 17.0),
        (19.0, 22.0),
        (24.0, 27.0),
        (29.0, 30.0),
    ];
    assert_eq!(second.len(), want.len(), "{second:?}");
    for (got, want) in second.iter().zip(want) {
        assert!(
            near(got.0, want.0, 1e-3) && near(got.1, want.1, 1e-3),
            "{second:?}"
        );
    }
    assert!(near(page.paths[0].width, 0.1, 1e-3));
}

#[test]
fn the_note_counts_only_what_is_still_not_drawn() {
    let mut page = PdfPage {
        texts: 2,
        shadings: 1,
        reasons: vec!["a text's font is not one MitCad reads".to_string()],
        ..PdfPage::default()
    };
    assert_eq!(
        page.left_out_note().as_deref(),
        Some(
            "the PDF page’s 2 texts and 1 shading are not drawn \
             (a text's font is not one MitCad reads)"
        )
    );
    page.texts = 0;
    page.shadings = 0;
    page.reasons.clear();
    assert!(page.left_out_note().is_none());
}
