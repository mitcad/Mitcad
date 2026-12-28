// SPDX-License-Identifier: MIT
//! Images and PDF underlays (mitcad#5219): an image placed by its file's
//! resolution and the drawing's unit, its definition shared, clipped by a
//! rectangle and a polygon, inverted, turned off and deleted, adjusted
//! within its ranges, transparent, its file missing (a frame with its path
//! and a note), handed to the view to paint with its clip; a PDF page read
//! as vectors on its layers, attached, a layer turned off, clipped, faded,
//! snapped to and detached; both written to DXF and read back in the
//! versions that have them.

use std::collections::HashSet;
use std::path::PathBuf;

use super::samples;
use super::*;
use crate::dxf::{DxfVersion, WriteOptions, read, write_bytes};
use crate::kinds::{UNDERLAY_INVERTED as INVERTED, UNDERLAY_SHOWN};
use crate::rect::Rect;
use crate::render::{PenGroup, ViewSpec, ViewTiles, render_view};
use crate::snap::{SnapAsk, SnapKind, SnapSettings, snap_in};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near_p(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// An empty folder of its own for a test's files.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mitcad-underlay-5219-{name}-{}",
        std::process::id()
    ));
    // Left by an earlier run with the same process id.
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A PNG of 200 by 100 pixels at 100 dpi: white with a black left half.
fn site_png() -> Vec<u8> {
    samples::png(200, 100, Some(100.0), |x, _| {
        if x < 100 {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        }
    })
}

fn image_of(d: &Drafting, h: Handle) -> Image {
    match &d.model.get(h).unwrap().kind {
        EntityKind::Image(i) => (**i).clone(),
        other => panic!("no image: {other:?}"),
    }
}

fn underlay_of(d: &Drafting, h: Handle) -> PdfUnderlay {
    match &d.model.get(h).unwrap().kind {
        EntityKind::PdfUnderlay(u) => (**u).clone(),
        other => panic!("no underlay: {other:?}"),
    }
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

fn view(d: &Drafting, window: Rect) -> ViewTiles {
    render_view(d, &SpaceId::Model, &spec(window), &HashSet::new(), &|_| {
        false
    })
    .unwrap()
}

fn groups(v: &ViewTiles) -> Vec<&PenGroup> {
    v.tiles.iter().flat_map(|t| t.groups.iter()).collect()
}

/// Every line point a view draws.
fn line_points(v: &ViewTiles) -> Vec<P2> {
    groups(v)
        .iter()
        .flat_map(|g| g.lines.iter())
        .flat_map(|l| l.as_chunks::<2>().0.to_vec())
        .collect()
}

fn attached_image(d: &mut Drafting, place: Placing) -> Handle {
    let info = image_info(&site_png()).unwrap();
    attach_image(d, &SpaceId::Model, "pictures/site.png", &info, &place).unwrap()
}

#[test]
fn a_png_s_size_and_resolution_are_read_from_its_header() {
    let info = image_info(&site_png()).unwrap();
    assert_eq!(info.pixels, [200, 100]);
    assert_eq!(info.format, "png");
    let [x, y] = info.dpi.unwrap();
    assert!(
        (x - 100.0).abs() < 0.01 && (y - 100.0).abs() < 0.01,
        "{x} {y}"
    );
    let refused = image_info(b"%PDF-1.5").unwrap_err();
    assert!(
        refused.contains("PNG, JPEG, BMP, TIFF and GIF"),
        "{refused}"
    );
}

#[test]
fn an_image_is_placed_at_its_real_size_and_its_definition_is_shared() {
    let mut d = Drafting::new();
    let a = attached_image(&mut d, Placing::default());
    // 200 pixels at 100 dpi are 50.8 mm wide in a millimetre drawing.
    let i = image_of(&d, a);
    assert!(near(i.u[0] * i.size[0], 50.8), "{:?}", i.u);
    assert!(near(i.v[1] * i.size[1], 25.4), "{:?}", i.v);
    assert_eq!(d.tables.image_defs.len(), 1);
    // The same file again, scaled and turned: the definition is shared.
    let b = attached_image(
        &mut d,
        Placing {
            at: [100.0, 0.0],
            scale: 2.0,
            rotation: std::f64::consts::FRAC_PI_2,
        },
    );
    let j = image_of(&d, b);
    assert_eq!(j.definition, i.definition);
    assert_eq!(d.tables.image_defs.len(), 1);
    assert!(near(j.u[1] * j.size[0], 101.6), "{:?}", j.u);
    assert!(near(j.u[0], 0.0));
    // A pixel's place and back.
    let px = image_pixel(&j, [100.0 - 10.0, 30.0]).unwrap();
    assert!(near_p(image_point(&j, px), [90.0, 30.0]));
    // Placing refused in words.
    let info = image_info(&site_png()).unwrap();
    let bad = Placing {
        scale: 0.0,
        ..Placing::default()
    };
    let e = attach_image(&mut d, &SpaceId::Model, "x.png", &info, &bad).unwrap_err();
    assert!(e.contains("scale"), "{e}");
}

#[test]
fn an_image_is_clipped_inverted_turned_off_and_its_clip_deleted() {
    let mut d = Drafting::new();
    let h = attached_image(&mut d, Placing::default());
    assert!(image_clip_ring(&image_of(&d, h)).is_none());
    // A rectangle by two corners in the space.
    clip(
        &mut d,
        &SpaceId::Model,
        h,
        &ClipEdit::Boundary {
            points: vec![[10.0, 5.0], [30.0, 20.0]],
            inverted: false,
        },
    )
    .unwrap();
    let i = image_of(&d, h);
    assert!(i.clipping && i.clip_type == 1 && !i.clip_inverted);
    let ring = image_clip_ring(&i).unwrap();
    assert_eq!(ring.len(), 4);
    for corner in [[10.0, 5.0], [30.0, 20.0]] {
        assert!(ring.iter().any(|p| near_p(*p, corner)), "{ring:?}");
    }
    // Inverted, off, on, then a polygon, then deleted.
    clip(&mut d, &SpaceId::Model, h, &ClipEdit::Invert).unwrap();
    assert!(image_of(&d, h).clip_inverted);
    clip(&mut d, &SpaceId::Model, h, &ClipEdit::Off).unwrap();
    assert!(image_clip_ring(&image_of(&d, h)).is_none());
    let e = clip(&mut d, &SpaceId::Model, h, &ClipEdit::Invert).unwrap_err();
    assert!(e.contains("not clipped"), "{e}");
    clip(&mut d, &SpaceId::Model, h, &ClipEdit::On).unwrap();
    assert!(image_clip_ring(&image_of(&d, h)).is_some());
    clip(
        &mut d,
        &SpaceId::Model,
        h,
        &ClipEdit::Boundary {
            points: vec![[5.0, 5.0], [40.0, 5.0], [20.0, 20.0]],
            inverted: true,
        },
    )
    .unwrap();
    let i = image_of(&d, h);
    assert_eq!(i.clip_type, 2);
    assert!(i.clip_inverted);
    // The polygon closed in pixels, as a file keeps it.
    assert_eq!(i.clip.first(), i.clip.last());
    assert_eq!(image_clip_ring(&i).unwrap().len(), 3);
    let e = clip(
        &mut d,
        &SpaceId::Model,
        h,
        &ClipEdit::Boundary {
            points: vec![[5.0, 5.0], [6.0, 6.0], [7.0, 7.0]],
            inverted: false,
        },
    )
    .unwrap_err();
    assert!(e.contains("no area"), "{e}");
    clip(&mut d, &SpaceId::Model, h, &ClipEdit::Delete).unwrap();
    let i = image_of(&d, h);
    assert!(!i.clipping && !i.clip_inverted && i.clip_type == 1);
}

#[test]
fn images_are_adjusted_within_their_ranges_and_made_transparent() {
    let mut d = Drafting::new();
    let h = attached_image(&mut d, Placing::default());
    let a = Adjust {
        brightness: Some(70),
        contrast: Some(40),
        fade: Some(30),
        monochrome: None,
    };
    assert_eq!(adjust(&mut d, &SpaceId::Model, &[h], &a).unwrap(), 1);
    let i = image_of(&d, h);
    assert_eq!((i.brightness, i.contrast, i.fade), (70, 40, 30));
    let too_much = Adjust {
        fade: Some(101),
        ..Adjust::default()
    };
    let e = adjust(&mut d, &SpaceId::Model, &[h], &too_much).unwrap_err();
    assert!(e.contains("0 to 100"), "{e}");
    assert_eq!(set_transparency(&mut d, &SpaceId::Model, &[h], true), 1);
    assert!(image_of(&d, h).display & 8 != 0);
}

#[test]
fn an_image_is_handed_to_the_view_with_its_clip_and_frame() {
    let mut d = Drafting::new();
    let h = attached_image(&mut d, Placing::default());
    clip(
        &mut d,
        &SpaceId::Model,
        h,
        &ClipEdit::Boundary {
            points: vec![[10.0, 5.0], [30.0, 20.0]],
            inverted: false,
        },
    )
    .unwrap();
    let window = Rect::new([-10.0, -10.0], [80.0, 40.0]);
    let v = view(&d, window);
    let images: Vec<&crate::render::ImagePaint> =
        groups(&v).iter().flat_map(|g| g.images.iter()).collect();
    assert_eq!(images.len(), 1);
    let paint = images[0];
    assert_eq!(paint.file, "pictures/site.png");
    assert!(
        near(paint.u[0], 50.8) && near(paint.v[1], 25.4),
        "{paint:?}"
    );
    // The clip ring, closed.
    assert_eq!(paint.clip.len(), 10);
    // The frame follows the clip.
    let points = line_points(&v);
    assert!(
        points.iter().any(|p| near_p(*p, [30.0, 20.0])),
        "{points:?}"
    );
    assert!(
        !points.iter().any(|p| near_p(*p, [50.8, 25.4])),
        "{points:?}"
    );
    // No frames: none drawn, the pixels still handed over.
    d.header_mut().image_frame = 0;
    let v = view(&d, window);
    assert!(line_points(&v).is_empty());
    assert_eq!(groups(&v).iter().map(|g| g.images.len()).sum::<usize>(), 1);
}

#[test]
fn a_missing_image_file_draws_its_frame_and_path_and_is_counted() {
    let dir = folder("missing");
    let mut d = Drafting::new();
    attached_image(&mut d, Placing::default());
    let found = load_files(
        &mut d,
        &XrefFiles {
            folder: Some(dir.clone()),
            ..XrefFiles::default()
        },
    );
    assert_eq!(found.images_missing, 1);
    assert!(found.notes[0].contains("not found"), "{:?}", found.notes);
    assert!(!d.tables.image_defs.iter().next().unwrap().loaded);
    let v = view(&d, Rect::new([-10.0, -10.0], [80.0, 40.0]));
    let g = groups(&v);
    assert_eq!(g.iter().map(|g| g.images.len()).sum::<usize>(), 0);
    assert!(!line_points(&v).is_empty(), "the frame");
    let texts: Vec<&str> = g
        .iter()
        .flat_map(|g| g.texts.iter())
        .map(|t| t.text.as_str())
        .collect();
    assert!(texts.contains(&"pictures/site.png"), "{texts:?}");
    // The file put there: found again.
    std::fs::create_dir_all(dir.join("pictures")).unwrap();
    std::fs::write(dir.join("pictures/site.png"), site_png()).unwrap();
    let found = load_files(
        &mut d,
        &XrefFiles {
            folder: Some(dir),
            ..XrefFiles::default()
        },
    );
    assert_eq!(found.images_missing, 0);
    assert!(d.tables.image_defs.iter().next().unwrap().loaded);
}

fn sample_page() -> PdfPage {
    read_page(samples::pdf(), 1).unwrap()
}

#[test]
fn a_pdf_page_is_read_as_vectors_on_its_layers() {
    let page = sample_page();
    assert!((page.size[0] - 210.0).abs() < 0.01, "{:?}", page.size);
    assert!((page.size[1] - 297.0).abs() < 0.01, "{:?}", page.size);
    assert_eq!(page.pages, 1);
    let names: Vec<&str> = page.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Walls", "Notes"]);
    // The line, the square, the circle and the filled square.
    assert_eq!(page.paths.len(), 4, "{:#?}", page.paths);
    let walls = page.paths.iter().find(|p| p.layer == Some(0)).unwrap();
    assert_eq!(walls.stroke, Some([0, 0, 255]));
    let first = &walls.parts[0];
    assert!(
        (first[0] - 20.0).abs() < 0.01 && (first[2] - 190.0).abs() < 0.01,
        "{first:?}"
    );
    let filled = page.paths.iter().find(|p| p.fill.is_some()).unwrap();
    assert_eq!(filled.layer, None);
    assert!(page.left_out_note().is_none());
    let e = read_page(samples::pdf(), 2).unwrap_err();
    assert!(e.contains("no page 2"), "{e}");
    assert!(read_page(b"not a pdf".to_vec(), 1).is_err());
}

#[test]
fn a_pdf_underlay_is_drawn_its_layers_turned_off_clipped_and_faded() {
    let mut d = Drafting::new();
    let h = attach_pdf(
        &mut d,
        &SpaceId::Model,
        "plans/plan.pdf",
        1,
        sample_page(),
        &Placing::default(),
    )
    .unwrap();
    let u = underlay_of(&d, h);
    assert_eq!(u.flags, UNDERLAY_SHOWN);
    let window = Rect::new([0.0, 0.0], [210.0, 297.0]);
    let v = view(&d, window);
    let points = line_points(&v);
    // The Walls line's end, the Notes square's corner.
    assert!(
        points
            .iter()
            .any(|p| (p[0] - 190.0).abs() < 0.01 && (p[1] - 20.0).abs() < 0.01)
    );
    assert!(
        points
            .iter()
            .any(|p| (p[0] - 120.0).abs() < 0.01 && (p[1] - 150.0).abs() < 0.01)
    );
    let fills: usize = groups(&v).iter().map(|g| g.fills.len()).sum();
    assert_eq!(fills, 1);
    // Walls turned off: its line is gone, the square stays.
    set_underlay_layer(&mut d, &SpaceId::Model, h, "walls", false).unwrap();
    assert_eq!(underlay_of(&d, h).layers_off, ["Walls"]);
    let points = line_points(&view(&d, window));
    assert!(
        !points
            .iter()
            .any(|p| (p[0] - 190.0).abs() < 0.01 && (p[1] - 20.0).abs() < 0.01)
    );
    assert!(
        points
            .iter()
            .any(|p| (p[0] - 120.0).abs() < 0.01 && (p[1] - 150.0).abs() < 0.01)
    );
    let e = set_underlay_layer(&mut d, &SpaceId::Model, h, "Roof", false).unwrap_err();
    assert!(e.contains("no layer"), "{e}");
    set_underlay_layer(&mut d, &SpaceId::Model, h, "Walls", true).unwrap();
    assert!(underlay_of(&d, h).layers_off.is_empty());
    // Clipped to the lower part: the square's top (y 150) is cut away.
    clip(
        &mut d,
        &SpaceId::Model,
        h,
        &ClipEdit::Boundary {
            points: vec![[0.0, 0.0], [210.0, 100.0]],
            inverted: false,
        },
    )
    .unwrap();
    let points = line_points(&view(&d, window));
    assert!(points.iter().all(|p| p[1] <= 100.0 + 1e-6), "{points:?}");
    assert!(
        points
            .iter()
            .any(|p| (p[0] - 190.0).abs() < 0.01 && (p[1] - 20.0).abs() < 0.01)
    );
    // Inverted: only what is above it.
    clip(&mut d, &SpaceId::Model, h, &ClipEdit::Invert).unwrap();
    assert!(underlay_of(&d, h).flags & INVERTED != 0);
    let points = line_points(&view(&d, window));
    assert!(points.iter().all(|p| p[1] >= 100.0 - 1e-6), "{points:?}");
    // The Notes square's upper corner is drawn.
    assert!(
        points
            .iter()
            .any(|p| (p[0] - 120.0).abs() < 0.01 && (p[1] - 150.0).abs() < 0.01),
        "{points:?}"
    );
    // Faded: drawn see-through; monochrome: in the pen's color.
    let a = Adjust {
        fade: Some(50),
        monochrome: Some(true),
        ..Adjust::default()
    };
    adjust(&mut d, &SpaceId::Model, &[h], &a).unwrap();
    let v = view(&d, window);
    assert!(groups(&v).iter().any(|g| !g.lines.is_empty()));
    assert!(
        groups(&v)
            .iter()
            .all(|g| g.alpha == Some(128) || g.lines.is_empty())
    );
    assert!(
        groups(&v)
            .iter()
            .filter(|g| !g.lines.is_empty())
            .all(|g| g.color.is_none())
    );
    let e = adjust(
        &mut d,
        &SpaceId::Model,
        &[h],
        &Adjust {
            fade: Some(90),
            ..Adjust::default()
        },
    )
    .unwrap_err();
    assert!(e.contains("0 to 80"), "{e}");
}

#[test]
fn the_object_snaps_find_an_underlay_s_geometry_while_pdfosnap_is_on() {
    let mut d = Drafting::new();
    attach_pdf(
        &mut d,
        &SpaceId::Model,
        "plan.pdf",
        1,
        sample_page(),
        &Placing::default(),
    )
    .unwrap();
    let mut settings = SnapSettings {
        running: vec![SnapKind::Endpoint, SnapKind::Midpoint, SnapKind::Center],
        ..SnapSettings::default()
    };
    let ask = |settings: &SnapSettings, cursor: P2| {
        let s = SnapAsk {
            cursor,
            aperture: 2.0,
            base: None,
            only: None,
            acquired: &[],
            ucs: crate::command::Ucs::WORLD,
            settings,
        };
        snap_in(&d.tables, &d.model, &s)
    };
    let s = ask(&settings, [189.5, 20.5]);
    assert_eq!(s.snap, Some(SnapKind::Endpoint), "{s:?}");
    assert!((s.point[0] - 190.0).abs() < 0.01 && (s.point[1] - 20.0).abs() < 0.01);
    let s = ask(&settings, [105.5, 20.5]);
    assert_eq!(s.snap, Some(SnapKind::Midpoint), "{s:?}");
    let s = ask(&settings, [150.5, 150.5]);
    assert_eq!(s.snap, Some(SnapKind::Center), "{s:?}");
    assert!((s.point[0] - 150.0).abs() < 0.05 && (s.point[1] - 150.0).abs() < 0.05);
    settings.underlay_snaps = false;
    let s = ask(&settings, [105.5, 20.5]);
    assert_ne!(s.snap, Some(SnapKind::Midpoint), "{s:?}");
}

#[test]
fn images_and_pdf_pages_are_detached_with_their_entities() {
    let mut d = Drafting::new();
    let a = attached_image(&mut d, Placing::default());
    attached_image(&mut d, Placing::default());
    let def = image_of(&d, a).definition;
    assert_eq!(detach_image(&mut d, def).unwrap(), 2);
    assert!(d.tables.image_defs.is_empty());
    assert_eq!(d.model.len(), 0);
    assert!(detach_image(&mut d, def).is_err());
    let u = attach_pdf(
        &mut d,
        &SpaceId::Model,
        "plan.pdf",
        1,
        sample_page(),
        &Placing::default(),
    )
    .unwrap();
    let def = underlay_of(&d, u).definition;
    assert_eq!(attachments(&d, None)[0].kind, "pdf");
    assert_eq!(detach_pdf(&mut d, def).unwrap(), 1);
    assert!(d.tables.pdf_defs.is_empty());
}

/// A drawing with an attached, clipped and adjusted image, a frame setting
/// of 2 and a clipped PDF underlay with a layer turned off.
fn drawing_with_both() -> (Drafting, Handle, Handle) {
    let mut d = Drafting::new();
    let image = attached_image(&mut d, Placing::default());
    clip(
        &mut d,
        &SpaceId::Model,
        image,
        &ClipEdit::Boundary {
            points: vec![[5.0, 5.0], [40.0, 5.0], [20.0, 20.0]],
            inverted: false,
        },
    )
    .unwrap();
    let a = Adjust {
        brightness: Some(60),
        contrast: Some(45),
        fade: Some(20),
        monochrome: None,
    };
    adjust(&mut d, &SpaceId::Model, &[image], &a).unwrap();
    d.header_mut().image_frame = 2;
    let pdf = attach_pdf(
        &mut d,
        &SpaceId::Model,
        "plans/plan.pdf",
        1,
        sample_page(),
        &Placing {
            at: [300.0, 0.0],
            scale: 1.0,
            rotation: 0.0,
        },
    )
    .unwrap();
    clip(
        &mut d,
        &SpaceId::Model,
        pdf,
        &ClipEdit::Boundary {
            points: vec![[300.0, 0.0], [400.0, 150.0]],
            inverted: false,
        },
    )
    .unwrap();
    set_underlay_layer(&mut d, &SpaceId::Model, pdf, "Notes", false).unwrap();
    (d, image, pdf)
}

fn written(d: &Drafting, version: DxfVersion) -> String {
    let options = WriteOptions {
        version: Some(version),
        ..WriteOptions::default()
    };
    String::from_utf8_lossy(&write_bytes(d, &options)).into_owned()
}

#[test]
fn images_and_pdf_underlays_are_written_to_dxf_and_read_back() {
    let (d, image, pdf) = drawing_with_both();
    let text = written(&d, DxfVersion::R2018);
    for kind in [
        "IMAGE",
        "IMAGEDEF",
        "IMAGEDEF_REACTOR",
        "RASTERVARIABLES",
        "ACAD_IMAGE_DICT",
        "ACAD_IMAGE_VARS",
        "PDFUNDERLAY",
        "PDFDEFINITION",
        "ACAD_PDFDEFINITIONS",
        "AcDbPdfReference",
    ] {
        assert!(text.contains(&format!("\n{kind}\n")), "{kind}");
    }
    let back = read(text.as_bytes()).unwrap().drafting;
    assert_eq!(back.header.image_frame, 2);
    let i = image_of(&back, image);
    let before = image_of(&d, image);
    assert_eq!((i.brightness, i.contrast, i.fade), (60, 45, 20));
    assert_eq!(i.clip_type, 2);
    assert!(i.clipping);
    assert_eq!(i.clip.len(), before.clip.len());
    assert!(!i.reactor.is_none(), "its reactor");
    let def = back.tables.image_defs.get(i.definition).unwrap();
    assert_eq!(def.path, "pictures/site.png");
    assert!(def.attached.reactors.contains(&i.reactor));
    let u = underlay_of(&back, pdf);
    let was = underlay_of(&d, pdf);
    assert_eq!(u.flags, was.flags);
    assert_eq!(u.clip, was.clip);
    assert_eq!(u.layers_off, ["Notes"]);
    assert!(near_p(u.at, was.at));
    let def = back.tables.pdf_defs.get(u.definition).unwrap();
    assert_eq!(
        (def.path.as_str(), def.page.as_str()),
        ("plans/plan.pdf", "1")
    );
    // Written again from what was read: the same reactors, no new ones.
    let again = written(&back, DxfVersion::R2018);
    assert_eq!(
        again.matches("\nIMAGEDEF_REACTOR\n").count(),
        text.matches("\nIMAGEDEF_REACTOR\n").count()
    );
    // One RASTERVARIABLES object (its class aside).
    assert_eq!(again.matches("  0\nRASTERVARIABLES\n").count(), 1);
}

#[test]
fn every_version_has_the_image_and_r2010_on_the_pdf_underlay() {
    let (d, _, _) = drawing_with_both();
    for version in DxfVersion::ALL {
        let text = written(&d, version);
        let back = read(text.as_bytes()).unwrap().drafting;
        let images = back
            .model
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Image(_)))
            .count();
        assert_eq!(images, 1, "{version:?}");
        assert!(text.contains("\nIMAGEDEF_REACTOR\n"), "{version:?}");
        let underlays = back
            .model
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::PdfUnderlay(_)))
            .count();
        let has = version >= DxfVersion::R2010;
        assert_eq!(underlays, usize::from(has), "{version:?}");
        assert_eq!(text.contains("\nPDFDEFINITION\n"), has, "{version:?}");
    }
}

#[test]
fn a_file_s_pdf_page_is_read_from_its_file_when_the_drawing_is_loaded() {
    let dir = folder("load");
    std::fs::create_dir_all(dir.join("plans")).unwrap();
    std::fs::write(dir.join("plans/plan.pdf"), samples::pdf()).unwrap();
    let (d, _, pdf) = drawing_with_both();
    let text = written(&d, DxfVersion::R2018);
    let mut back = read(text.as_bytes()).unwrap().drafting;
    // Read from DXF the page is not known yet: it draws its frame.
    assert!(
        back.tables
            .pdf_defs
            .iter()
            .next()
            .unwrap()
            .content
            .is_empty()
    );
    let found = load_files(
        &mut back,
        &XrefFiles {
            folder: Some(dir),
            ..XrefFiles::default()
        },
    );
    assert_eq!(found.pages_read, 1);
    assert_eq!(found.images_missing, 1, "the image's file is not there");
    let u = underlay_of(&back, pdf);
    assert!((u.page[0] - 210.0).abs() < 0.01, "{:?}", u.page);
    let list = attachments(&back, None);
    let listed = list.iter().find(|a| a.kind == "pdf").unwrap();
    assert!(listed.found);
    assert_eq!(listed.layers, ["Walls", "Notes"]);
    assert_eq!(listed.placed[0].clip, "on");
}

/// An image is drawn faded as the lines around it are (mitcad#5381): on
/// a locked layer, and while a block is edited in place, where everything
/// but the block's working set is faded; its own fade is faded by half
/// again. The app paints the image's pixels by the fade it is handed.
#[test]
fn an_image_fades_with_a_locked_layer_and_an_edit_in_place() {
    use crate::blocks::{InsertSpec, Originals};
    use crate::entity::{Common, Line};
    use std::sync::Arc;

    let mut d = Drafting::new();
    let h = attached_image(&mut d, Placing::default());
    let window = Rect::new([-10.0, -10.0], [200.0, 40.0]);
    let fades = |d: &Drafting| -> Vec<u8> {
        groups(&view(d, window))
            .iter()
            .flat_map(|g| g.images.iter())
            .map(|i| i.fade)
            .collect()
    };
    assert_eq!(fades(&d), [0], "as the file has it");

    // A block of a line, referenced beside the image and edited in place
    // through the reference: the image is not part of it, so faded.
    let layer = d.tables.layers.by_name("0").unwrap().handle;
    let l = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            }),
        )
        .unwrap();
    let (block, _) = d
        .define_block(&SpaceId::Model, "B", [0.0, 0.0], &[l], Originals::Delete)
        .unwrap();
    let r = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(block, [100.0, 0.0]),
        )
        .unwrap();
    assert_eq!(fades(&d), [0], "nothing is edited in place yet");
    d.open_block_edit(&SpaceId::Model, Some(r), None).unwrap();
    assert_eq!(fades(&d), [50], "the rest of the space is faded");
    let a = Adjust {
        fade: Some(20),
        ..Adjust::default()
    };
    adjust(&mut d, &SpaceId::Model, &[h], &a).unwrap();
    assert_eq!(fades(&d), [60], "its own fade, half the rest faded again");
    d.close_block_edit(false).unwrap();
    assert_eq!(fades(&d), [20], "closed: its own fade alone");

    // On a locked layer.
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .locked = true;
    assert_eq!(fades(&d), [60], "a locked layer's image is faded");
}
