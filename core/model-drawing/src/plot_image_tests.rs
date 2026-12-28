// SPDX-License-Identifier: MIT
//! Writer tests of a 2D drafting image as plotted (mitcad#5219): a PNG
//! attached in the model space, clipped, faded and brightened, shown
//! through a sheet's model space viewport and written as a PDF (an image
//! object drawn onto its place, clipped, faded and its tones mapped by
//! `/Decode`) and an SVG (the file embedded, its clip, opacity and tone
//! filter); an image whose file is not there plots its frame alone.

use serde_json::json;

use super::def::{Drawing, DrawingSheet};
use super::drafting_def::DrawingDrafting;
use super::pdf;
use super::plot::sheet_plot;
use super::plot_image::{mime_of, tone_map};
use super::sheet::Sheet;
use super::svg;
use mitcad_model::drafting::underlay::{
    self, Adjust, ClipEdit, Placing, image_info, remember_found, samples,
};
use mitcad_model::drafting::{Drafting, SpaceId};

/// The model space's window the viewport shows, and where it is placed.
const WINDOW: [[f64; 2]; 2] = [[0.0, 0.0], [100.0, 60.0]];
const PLACE: [f64; 2] = [210.0, 148.5];

/// A drawing whose model space holds a PNG of 200 by 100 pixels at 100 dpi
/// (50.8 by 25.4 mm) at 10,10, its file at `file` (None: not there).
fn image_drawing(file: Option<&std::path::Path>, adjust: bool) -> Drawing {
    let png = samples::png(200, 100, Some(100.0), |x, _| {
        if x < 100 {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        }
    });
    let info = image_info(&png).unwrap();
    let stored = file.map_or_else(
        || "pictures/none.png".to_owned(),
        |f| f.to_string_lossy().into_owned(),
    );
    let mut d = Drafting::new();
    let h = underlay::attach_image(
        &mut d,
        &SpaceId::Model,
        &stored,
        &info,
        &Placing {
            at: [10.0, 10.0],
            ..Placing::default()
        },
    )
    .unwrap();
    if let Some(file) = file {
        std::fs::write(file, &png).unwrap();
        remember_found(&mut d, &stored, file);
    }
    if adjust {
        underlay::clip(
            &mut d,
            &SpaceId::Model,
            h,
            &ClipEdit::Boundary {
                points: vec![[20.0, 15.0], [40.0, 30.0]],
                inverted: false,
            },
        )
        .unwrap();
        let a = Adjust {
            brightness: Some(70),
            contrast: Some(50),
            fade: Some(50),
            monochrome: None,
        };
        underlay::adjust(&mut d, &SpaceId::Model, &[h], &a).unwrap();
    }
    let views = json!([{
        "id": 1,
        "kind": {"type": "base", "direction": "front"},
        "place": PLACE,
        "subject": {
            "type": "model_space",
            "window": {"min": WINDOW[0], "max": WINDOW[1]},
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
    drawing
}

/// The sheet's PDF and SVG with its drafting plotted.
fn written(drawing: &Drawing) -> (String, String) {
    let (w, h) = drawing.sheets[0].dimensions();
    let plot = sheet_plot(drawing, 0, w, h).unwrap();
    let sheet = Sheet {
        width: w,
        height: h,
        title: "Plot".to_owned(),
        groups: Vec::new(),
        widths: Default::default(),
    };
    let bytes = pdf::write_plotted(std::slice::from_ref(&sheet), &[Some(plot.clone())], "Plot");
    let text = svg::write_plotted(&sheet, Some(&plot));
    (String::from_utf8_lossy(&bytes).into_owned(), text)
}

/// A new folder: its name counts the calls beside the process.
fn folder() -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mitcad-plot-image-5219-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_image_s_kind_and_tones_are_read() {
    assert_eq!(mime_of(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
    assert_eq!(mime_of(&[0xff, 0xd8, 0xff]), Some("image/jpeg"));
    assert_eq!(mime_of(b"BM...."), Some("image/bmp"));
    assert_eq!(mime_of(b"II*\0...."), Some("image/tiff"));
    assert_eq!(mime_of(b"%PDF-1.5"), None);
    assert_eq!(tone_map(50, 50), None);
    let (slope, intercept) = tone_map(100, 50).unwrap();
    assert!((slope - 1.0).abs() < 1e-12 && (intercept - 1.0).abs() < 1e-12);
    let (slope, intercept) = tone_map(50, 0).unwrap();
    assert!(slope.abs() < 1e-12 && (intercept - 0.5).abs() < 1e-12);
}

#[test]
fn an_image_is_plotted_through_a_viewport_clipped_faded_and_brightened() {
    let dir = folder();
    let (pdf, svg) = written(&image_drawing(Some(&dir.join("site.png")), true));
    std::fs::remove_dir_all(&dir).unwrap();
    // The PDF: the image object with its tones lifted (brightness 70:
    // every tone plus 0.4) is the one drawn, not the file's own; clipped
    // even-odd, half faded.
    assert!(pdf.contains("/Im1 Do"), "{pdf}");
    assert!(!pdf.contains("/Im0 Do"), "{pdf}");
    assert!(pdf.contains("/Subtype /Image"));
    assert!(pdf.contains("W* n"));
    assert!(pdf.contains("/Gf500 gs"));
    assert!(pdf.contains("/Decode [0.4 1.4"), "the tone map");
    // The SVG: the PNG embedded, clipped, faded and filtered.
    assert!(svg.contains("href=\"data:image/png;base64,"), "{svg}");
    assert!(svg.contains("clip-path=\"url(#plot-image-clip-1)\""));
    assert!(svg.contains("opacity=\"0.5\""));
    assert!(svg.contains("filter=\"url(#plot-image-tone-1)\""));
}

#[test]
fn an_image_whose_file_is_not_there_plots_its_frame_alone() {
    let (pdf, svg) = written(&image_drawing(None, false));
    assert!(!pdf.contains("/Subtype /Image"), "no image object");
    assert!(!svg.contains("<image"), "no image");
    assert!(svg.contains("<polyline"), "its frame");
}
