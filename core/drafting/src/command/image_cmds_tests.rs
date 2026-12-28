// SPDX-License-Identifier: MIT
//! The image and PDF underlay commands typed on the command line
//! (mitcad#5219): Attach Image (IAT) refused without the caller's leave
//! to read files, then placed; Image Clip (ICL) with a rectangle, off and
//! delete; Image Adjust, Image Frame, Transparency and PDF Object Snap;
//! Attach PDF, Underlay Layers, PDF Clip with a polygon, PDF Adjust and
//! External References' Detach of both by name.

use std::path::PathBuf;

use crate::command::{CommandLine, Input, Response};
use crate::entity::EntityKind;
use crate::kinds::{Image, PdfUnderlay};
use crate::space::{Drafting, SpaceId};
use crate::underlay::{image_clip_ring, samples};
use crate::xref::XrefFiles;

fn typed(line: &mut CommandLine, d: &mut Drafting, text: &str) -> Response {
    let input = if text.is_empty() {
        Input::Enter
    } else {
        Input::Text {
            text: text.to_string(),
            cursor: None,
        }
    };
    line.input(d, &SpaceId::Model, input)
}

/// Types each input, none refused.
fn type_all(line: &mut CommandLine, d: &mut Drafting, inputs: &[&str]) {
    for text in inputs {
        let r = typed(line, d, text);
        assert!(
            r.message.is_none() || r.ended.is_some(),
            "“{text}”: {:?}",
            r.message
        );
    }
}

/// A folder of its own for a test, with an image and a PDF file: the tests
/// run beside each other, and one must not read a file while another writes
/// it.
fn folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mitcad-image-cmds-5219-{test}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("pictures")).unwrap();
    std::fs::write(
        dir.join("pictures/site.png"),
        samples::png(200, 100, Some(100.0), |x, _| {
            if x < 100 {
                [0, 0, 0, 255]
            } else {
                [255, 255, 255, 255]
            }
        }),
    )
    .unwrap();
    std::fs::write(dir.join("pictures/plan.pdf"), samples::pdf()).unwrap();
    dir
}

fn the_image(d: &Drafting) -> Image {
    d.model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Image(i) => Some((**i).clone()),
            _ => None,
        })
        .expect("an image")
}

fn the_underlay(d: &Drafting) -> PdfUnderlay {
    d.model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::PdfUnderlay(u) => Some((**u).clone()),
            _ => None,
        })
        .expect("an underlay")
}

#[test]
fn images_are_attached_clipped_adjusted_and_detached_on_the_command_line() {
    let dir = folder("image");
    let mut d = Drafting::new();
    let mut line = CommandLine::default();

    // Without the caller's leave no file is read.
    let r = typed(&mut line, &mut d, "imageattach");
    assert_eq!(r.prompt.unwrap().prompt, "Image file to attach");
    let r = typed(&mut line, &mut d, "pictures/site.png");
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("cannot open here")),
        "{:?}",
        r.message
    );
    line.input(&mut d, &SpaceId::Model, Input::Cancel);

    // IAT: at 10,10, scale 2, not turned.
    line.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));
    type_all(&mut line, &mut d, &["iat"]);
    let r = typed(&mut line, &mut d, "pictures/none.png");
    assert!(r.message.is_some(), "a file that is not there is refused");
    type_all(&mut line, &mut d, &["pictures/site.png", "10,10", "2", ""]);
    let i = the_image(&d);
    assert_eq!(i.at, [10.0, 10.0]);
    // 200 pixels at 100 dpi, twice: 101.6 mm.
    assert!((i.u[0] * i.size[0] - 101.6).abs() < 1e-6, "{:?}", i.u);
    let def = d.tables.image_defs.get(i.definition).unwrap();
    assert_eq!(def.path, "pictures/site.png");
    assert_eq!(def.name, "site");

    let whole = i.clip.clone();

    // ICL: picked on its left edge, a new rectangular boundary, of the
    // corners typed.
    type_all(
        &mut line,
        &mut d,
        &["icl", "10,20", "", "", "20,15", "60,40"],
    );
    let i = the_image(&d);
    assert!(i.clipping && i.clip_type == 1, "{i:?}");
    let ring = image_clip_ring(&i).expect("clipped");
    for (axis, least, greatest) in [(0, 20.0, 60.0), (1, 15.0, 40.0)] {
        let low = ring.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let high = ring
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (low - least).abs() < 1e-6 && (high - greatest).abs() < 1e-6,
            "{ring:?}"
        );
    }
    // Off keeps the boundary, Delete gives back the whole image's.
    type_all(&mut line, &mut d, &["icl", "10,20", "off"]);
    let off = the_image(&d);
    assert!(!off.clipping);
    assert_eq!(off.clip, i.clip);
    assert_ne!(off.clip, whole);
    type_all(&mut line, &mut d, &["imageclip", "10,20", "delete"]);
    let i = the_image(&d);
    assert!(!i.clipping && i.clip_type == 1, "{i:?}");
    assert_eq!(i.clip, whole);

    // Image Adjust on every image, then Transparency on.
    type_all(
        &mut line,
        &mut d,
        &["imageadjust", "all", "", "70", "40", "30"],
    );
    let i = the_image(&d);
    assert_eq!((i.brightness, i.contrast, i.fade), (70, 40, 30));
    let r = typed(&mut line, &mut d, "imageadjust");
    assert!(r.message.is_none());
    type_all(&mut line, &mut d, &["all", ""]);
    let r = typed(&mut line, &mut d, "101");
    assert!(r.message.is_some_and(|m| m.contains("0 to 100")));
    line.input(&mut d, &SpaceId::Model, Input::Cancel);
    type_all(&mut line, &mut d, &["transparency", "all", "", "on"]);
    assert!(the_image(&d).display & 8 != 0);

    // Image Frame and PDF Object Snap, the drawing's.
    type_all(&mut line, &mut d, &["imageframe", "2"]);
    assert_eq!(d.header.image_frame, 2);
    type_all(&mut line, &mut d, &["pdfosnap", "0"]);
    assert!(!d.header.snaps.underlay_snaps);

    // Detached through External References by its name.
    type_all(&mut line, &mut d, &["xref", "detach", "site"]);
    assert!(d.tables.image_defs.is_empty());
    assert_eq!(d.model.len(), 0);
}

#[test]
fn a_pdf_page_is_attached_its_layer_turned_off_clipped_and_adjusted() {
    let dir = folder("pdf");
    let mut d = Drafting::new();
    let mut line = CommandLine::default();
    line.set_files(Some(XrefFiles {
        folder: Some(dir.clone()),
        ..XrefFiles::default()
    }));
    let r = typed(&mut line, &mut d, "pdfattach");
    assert_eq!(r.prompt.unwrap().prompt, "PDF file to attach");
    let r = typed(&mut line, &mut d, "pictures/plan.pdf");
    let prompt = r.prompt.unwrap();
    assert_eq!(prompt.prompt, "Page number");
    let r = typed(&mut line, &mut d, "2");
    assert!(r.message.is_some_and(|m| m.contains("no page 2")));
    line.input(&mut d, &SpaceId::Model, Input::Cancel);
    type_all(
        &mut line,
        &mut d,
        &["pdfattach", "pictures/plan.pdf", "", "", "", ""],
    );
    let u = the_underlay(&d);
    assert!((u.page[0] - 210.0).abs() < 0.01, "{:?}", u.page);
    let def = d.tables.pdf_defs.get(u.definition).unwrap();
    assert_eq!(def.name, "plan - 1");

    // ULAYERS: picked on the page's frame, Walls off.
    type_all(&mut line, &mut d, &["ulayers", "0,100", "Walls", "off"]);
    assert_eq!(the_underlay(&d).layers_off, ["Walls"]);

    // PDFCLIP: a polygon of three points, closed with Enter.
    type_all(
        &mut line,
        &mut d,
        &[
            "pdfclip",
            "0,100",
            "",
            "polygonal",
            "0,0",
            "200,0",
            "100,200",
            "",
        ],
    );
    let u = the_underlay(&d);
    assert!(u.clipped());
    assert_eq!(u.clip.len(), 3);
    // PDFADJUST: faded, then monochrome.
    type_all(&mut line, &mut d, &["pdfadjust", "all", "", "fade", "40"]);
    assert_eq!(the_underlay(&d).fade, 40);
    type_all(
        &mut line,
        &mut d,
        &["pdfadjust", "all", "", "monochrome", "yes"],
    );
    assert!(the_underlay(&d).flags & crate::kinds::UNDERLAY_MONOCHROME != 0);

    // Detached by its name.
    type_all(&mut line, &mut d, &["xref", "detach", "plan - 1"]);
    assert!(d.tables.pdf_defs.is_empty());
}
