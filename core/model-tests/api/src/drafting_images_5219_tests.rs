// SPDX-License-Identifier: MIT
//! Raster images and PDF underlays of 2D drafting (mitcad#5219) through
//! the JSON commands: `drafting_attach_image` attaches a PNG found against
//! the design's folder (its path stored relative to it), `drafting_images`
//! lists it found, `drafting_clip_image`, `drafting_adjust_image` and
//! `drafting_image_settings` change it, `drafting_detach_image` takes it
//! out (undone as one step); `drafting_attach_pdf` attaches a PDF page,
//! `drafting_underlay_layer` turns a layer of it off; what is out of range
//! or not there is refused in words; attaching reads a file and MCP may
//! not run it, while clip and adjust are its own. A drawing with both is
//! exported as DXF in every version and imported again: the image and its
//! clip and adjustments come back in each, the underlay from R2010 on, and
//! the import counts an image whose file is not there. With
//! `MITCAD_DXF_PROBE_DIR` set, the exports are left as `5219/<version>/`
//! with their image and PDF files and a manifest, for the strict reader's
//! probe (`mitcad_private/tools/drafting-2d/probe-dxf.ps1`).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::underlay::samples;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes::{self, ApiClass};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A design's folder with `pictures/site.png` (200 by 100 pixels at 100
/// dpi, black on its left half) and `pictures/plan.pdf` (A4, two layers).
fn design_folder(name: &str) -> PathBuf {
    let dir = unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("pictures")).unwrap();
    write_files(&dir.join("pictures"));
    dir
}

fn write_files(dir: &Path) {
    let png = samples::png(200, 100, Some(100.0), |x, _| {
        if x < 100 {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        }
    });
    std::fs::write(dir.join("site.png"), png).unwrap();
    std::fs::write(dir.join("plan.pdf"), samples::pdf()).unwrap();
}

fn images(doc: &Document<MockKernel>, base: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_images", "drawing": "D1", "base": base}),
    )["images"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn an_image_is_attached_listed_clipped_adjusted_and_detached() {
    let dir = design_folder("drafting-images-5219");
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_image", "drawing": "D1",
               "path": "pictures/site.png", "base": base, "at": [10, 20]}),
    );
    assert_eq!(r["path"], "pictures/site.png", "{r}");
    assert_eq!(r["pixels"], json!([200, 100]), "{r}");
    let image = r["image"].as_str().unwrap().to_owned();
    let listed = images(&doc, &base);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["kind"], "image");
    assert_eq!(listed[0]["name"], "site");
    assert_eq!(listed[0]["found"], true);
    let placed = &listed[0]["placed"][0];
    assert_eq!(placed["handle"], image.as_str());
    assert_eq!(placed["at"], json!([10.0, 20.0]));
    assert_eq!(placed["clip"], "none");
    assert_eq!(placed["brightness"], 50);

    // Clipped by a rectangle, then adjusted and made transparent.
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": image,
               "op": "new", "points": [[20, 25], [50, 40]]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [image],
               "brightness": 70, "contrast": 40, "fade": 30, "transparent": true}),
    );
    let placed = images(&doc, &base)[0]["placed"][0].clone();
    assert_eq!(placed["clip"], "on", "{placed}");
    assert_eq!(placed["boundary"].as_array().unwrap().len(), 4);
    assert_eq!(
        (&placed["brightness"], &placed["contrast"], &placed["fade"]),
        (&json!(70), &json!(40), &json!(30))
    );
    assert_eq!(placed["transparent"], true);
    // Out of range, a boundary of no area: refused in words.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [image], "fade": 120}),
    );
    assert!(e.contains("0 to 100"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": image,
               "op": "new", "points": [[20, 25], [20, 25]]}),
    );
    assert!(e.contains("clip boundary"), "{e}");
    // Inverted, off.
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": image, "op": "invert"}),
    );
    assert_eq!(images(&doc, &base)[0]["placed"][0]["clip_inverted"], true);
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": image, "op": "off"}),
    );
    assert_eq!(images(&doc, &base)[0]["placed"][0]["clip"], "off");

    // The drawing's frame setting.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_image_settings", "drawing": "D1", "image_frame": 2,
               "underlay_snaps": false}),
    );
    assert_eq!(
        (r["image_frame"].clone(), r["underlay_snaps"].clone()),
        (json!(2), json!(false))
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_image_settings", "drawing": "D1", "image_frame": 3}),
    );
    assert!(e.contains("0, 1 or 2"), "{e}");

    // A file that is not there.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_attach_image", "drawing": "D1",
               "path": "pictures/none.png", "base": base}),
    );
    assert!(e.contains("cannot be read"), "{e}");

    // Detached by its name: the image goes; undone, it is back.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_detach_image", "drawing": "D1", "image": "site"}),
    );
    assert_eq!(r["removed"], 1, "{r}");
    assert!(images(&doc, &base).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(images(&doc, &base).len(), 1);
    // Moved away from its folder: not found.
    let elsewhere = unique_temp_dir("drafting-images-5219-elsewhere");
    assert_eq!(images(&doc, elsewhere.to_str().unwrap())[0]["found"], false);
}

#[test]
fn a_pdf_page_is_attached_its_layer_turned_off_and_clipped() {
    let dir = design_folder("drafting-images-5219-pdf");
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_attach_pdf", "drawing": "D1",
               "path": "pictures/plan.pdf", "base": base, "page": 3}),
    );
    assert!(e.contains("no page 3"), "{e}");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_pdf", "drawing": "D1",
               "path": "pictures/plan.pdf", "base": base}),
    );
    assert_eq!(r["page"], 1, "{r}");
    assert_eq!(r["layers"], json!(["Walls", "Notes"]), "{r}");
    let underlay = r["underlay"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "drafting_underlay_layer", "drawing": "D1", "handle": underlay,
               "layer": "notes", "on": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": underlay,
               "op": "new", "points": [[0, 0], [100, 0], [50, 120]], "inverted": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [underlay],
               "fade": 40, "contrast": 60, "monochrome": true}),
    );
    let listed = images(&doc, &base);
    let pdf = listed.iter().find(|a| a["kind"] == "pdf").unwrap();
    assert_eq!(pdf["name"], "plan - 1");
    assert_eq!(pdf["page"], "1");
    assert_eq!(pdf["found"], true);
    let placed = &pdf["placed"][0];
    assert_eq!(placed["layers_off"], json!(["Notes"]));
    assert_eq!(placed["clip"], "on");
    assert_eq!(placed["clip_inverted"], true);
    assert_eq!(
        (placed["fade"].clone(), placed["contrast"].clone()),
        (json!(40), json!(60))
    );
    assert_eq!(placed["monochrome"], true);
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [underlay],
               "fade": 90}),
    );
    assert!(e.contains("0 to 80"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_underlay_layer", "drawing": "D1", "handle": underlay,
               "layer": "Roof", "on": false}),
    );
    assert!(e.contains("no layer"), "{e}");
}

#[test]
fn attaching_reads_a_file_while_clip_and_adjust_are_the_model_s_own() {
    for name in ["drafting_attach_image", "drafting_attach_pdf"] {
        assert_eq!(
            classes::command_class(name),
            Some(ApiClass::FileIo),
            "{name}"
        );
        assert!(!classes::external_commands().contains(&name), "{name}");
    }
    for name in [
        "drafting_clip_image",
        "drafting_adjust_image",
        "drafting_underlay_layer",
        "drafting_detach_image",
        "drafting_image_settings",
    ] {
        assert_eq!(
            classes::command_class(name),
            Some(ApiClass::Model),
            "{name}"
        );
        assert!(classes::external_commands().contains(&name), "{name}");
    }
}

/// The DXF versions exported: the export's name and whether it has PDF
/// underlays (R2010 on).
const VERSIONS: [(&str, bool); 6] = [
    ("r2000", false),
    ("r2004", false),
    ("r2007", false),
    ("r2010", true),
    ("r2013", true),
    ("r2018", true),
];

#[test]
fn a_drawing_with_an_image_and_a_pdf_underlay_is_exported_in_every_version() {
    let dir = design_folder("drafting-images-5219-dxf");
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let image = command(
        &mut doc,
        json!({"cmd": "drafting_attach_image", "drawing": "D1",
               "path": "pictures/site.png", "base": base, "at": [10, 20]}),
    )["image"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": image,
               "op": "new", "points": [[20, 25], [50, 40]]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [image],
               "brightness": 60, "contrast": 45, "fade": 20}),
    );
    let underlay = command(
        &mut doc,
        json!({"cmd": "drafting_attach_pdf", "drawing": "D1",
               "path": "pictures/plan.pdf", "base": base, "at": [300, 0]}),
    )["underlay"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": underlay,
               "op": "new", "points": [[300, 0], [420, 150]]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_adjust_image", "drawing": "D1", "handles": [underlay],
               "fade": 30}),
    );
    // The exports beside the image and PDF files (their paths are relative
    // to the drawing's folder), or in the probe's folder.
    let probe = std::env::var_os("MITCAD_DXF_PROBE_DIR").map(|p| PathBuf::from(p).join("5219"));
    let out = probe.clone().unwrap_or_else(|| dir.join("exports"));
    let mut manifest = String::from("file\tversion\tholds\n");
    for (name, has_pdf) in VERSIONS {
        let folder = out.join(name);
        std::fs::create_dir_all(folder.join("pictures")).unwrap();
        write_files(&folder.join("pictures"));
        let path = folder.join("images.dxf");
        command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": name}),
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nIMAGEDEF_REACTOR\n"), "{name}");
        assert!(text.contains("\nRASTERVARIABLES\n"), "{name}");
        assert_eq!(text.contains("\nPDFUNDERLAY\n"), has_pdf, "{name}");
        // Opened again: the image with its clip and adjustments, the
        // underlay with its page read from its file.
        let mut back = Document::new(MockKernel::default());
        let opened = command(
            &mut back,
            json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "name": "Back"}),
        );
        let listed = query(
            &back,
            json!({"query": "drafting_images", "drawing": "Back",
                   "base": folder.to_str().unwrap()}),
        )["images"]
            .as_array()
            .unwrap()
            .clone();
        let img = listed.iter().find(|a| a["kind"] == "image").unwrap();
        assert_eq!(img["found"], true, "{name}");
        let placed = &img["placed"][0];
        assert_eq!(placed["clip"], "on", "{name}");
        assert_eq!(
            (&placed["brightness"], &placed["contrast"], &placed["fade"]),
            (&json!(60), &json!(45), &json!(20)),
            "{name}"
        );
        let pdf = listed.iter().find(|a| a["kind"] == "pdf");
        assert_eq!(pdf.is_some(), has_pdf, "{name}");
        if let Some(pdf) = pdf {
            assert_eq!(pdf["found"], true, "{name}");
            assert_eq!(pdf["placed"][0]["fade"], 30, "{name}");
            assert_eq!(pdf["placed"][0]["clip"], "on", "{name}");
        }
        let holds = if has_pdf {
            "an image (PNG, clipped by a rectangle, brightness 60, contrast 45, fade 20) and a \
             PDF underlay (page 1, clipped, fade 30)"
        } else {
            "an image (PNG, clipped by a rectangle, brightness 60, contrast 45, fade 20); the \
             PDF underlay left out of the version"
        };
        manifest.push_str(&format!("{name}/images.dxf\t{name}\t{holds}\n"));
        assert!(opened["entities"].as_u64().unwrap() >= 1, "{opened}");
    }
    if probe.is_some() {
        std::fs::write(out.join("manifest.tsv"), manifest).unwrap();
    }
    // An image whose file is not there: drawn as its frame, counted.
    let lonely = unique_temp_dir("drafting-images-5219-lonely");
    let moved = lonely.join("images.dxf");
    std::fs::copy(out.join("r2018/images.dxf"), &moved).unwrap();
    let mut back = Document::new(MockKernel::default());
    let opened = command(
        &mut back,
        json!({"cmd": "drafting_import_dxf", "path": moved.to_str().unwrap(), "name": "Lonely"}),
    );
    let warnings = opened.to_string();
    assert!(warnings.contains("image’s file was not found"), "{opened}");
    assert!(
        warnings.contains("PDF underlay’s page could not be read"),
        "{opened}"
    );
}
