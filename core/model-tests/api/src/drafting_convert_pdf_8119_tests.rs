// SPDX-License-Identifier: MIT
//! A PDF underlay converted to entities (mitcad#8119) through the JSON
//! commands, on pages made here: what is visible of a scaled and turned page
//! becomes lines, polylines, hatches and texts that are edited and go out as
//! DXF and DWG without the PDF file; another underlay of the page and the
//! file itself stay; a page that is only an image is refused.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::underlay::samples::{self, Object};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Millimetres in PDF points.
fn pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

/// A gray image of one pixel, its corner and its side in millimetres.
fn image(at: [f64; 2], side: f64) -> Vec<u8> {
    let mut out = format!(
        "q {side} 0 0 {side} {} {} cm BI /W 1 /H 1 /CS /G /BPC 8 ID ",
        pt(at[0]),
        pt(at[1]),
        side = pt(side)
    )
    .into_bytes();
    out.push(0x80);
    out.extend(b" EI Q\n");
    out
}

/// A page with a line of 100 mm from (20, 20), an outline of 40 by 20 mm at
/// (30, 50), a line at y = 40 clipped to x from 10 to 60 mm, `ROOM 1` at
/// (30, 100) in Helvetica, 12 points high, `AA` at (100, 100) in a font the
/// file embeds, and an image.
fn plan() -> Vec<u8> {
    let mut content = format!(
        "{} {} m {} {} l S\n{} {} {} {} re S\n",
        pt(20.0),
        pt(20.0),
        pt(120.0),
        pt(20.0),
        pt(30.0),
        pt(50.0),
        pt(40.0),
        pt(20.0)
    );
    content += &format!(
        "q {} {} {} {} re W n {} {} m {} {} l S Q\n",
        pt(10.0),
        pt(30.0),
        pt(50.0),
        pt(20.0),
        pt(20.0),
        pt(40.0),
        pt(190.0),
        pt(40.0)
    );
    content += &format!(
        "BT /F2 12 Tf 1 0 0 1 {} {} Tm (ROOM 1) Tj ET\n",
        pt(30.0),
        pt(100.0)
    );
    content += &format!(
        "BT /F1 10 Tf 1 0 0 1 {} {} Tm (AA) Tj ET\n",
        pt(100.0),
        pt(100.0)
    );
    let mut content = content.into_bytes();
    content.extend(image([150.0, 150.0], 20.0));
    let widths = vec!["500"; 95].join(" ");
    let objects = [
        Object::Dict(
            "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Square /FirstChar 65 \
             /LastChar 65 /Widths [600] /FontDescriptor 6 0 R >>"
                .to_owned(),
        ),
        Object::Dict(
            "<< /Type /FontDescriptor /FontName /ABCDEF+Square /Flags 4 \
             /FontBBox [0 0 600 800] /ItalicAngle 0 /Ascent 800 /Descent -200 \
             /CapHeight 700 /StemV 80 /FontFile2 7 0 R >>"
                .to_owned(),
        ),
        Object::Stream(String::new(), samples::square_font()),
        Object::Dict(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 32 \
             /LastChar 126 /Widths [{widths}] /Encoding /WinAnsiEncoding >>"
        )),
    ];
    samples::pdf_page(&content, "/Font << /F1 5 0 R /F2 8 0 R >>", &objects)
}

/// A design with a drawing, and a folder with a PDF file of these bytes.
fn design(name: &str, pdf: &[u8]) -> (Doc, PathBuf) {
    let dir = unique_temp_dir(name);
    let file = dir.join("plan.pdf");
    std::fs::write(&file, pdf).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    (doc, file)
}

fn attach(doc: &mut Doc, file: &Path, at: [f64; 2], scale: f64, rotation: f64) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_attach_pdf", "drawing": "D1", "path": file.to_str().unwrap(),
               "at": at, "scale": scale, "rotation": rotation}),
    )["underlay"]
        .clone()
}

/// The entities of a type in a drawing's model space.
fn entities(doc: &Doc, drawing: &str, kind: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing, "types": [kind], "crossing": true,
               "window": [[-1e6, -1e6], [1e6, 1e6]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn point(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 2e-3
}

/// Whether a line of these ends is among them, either way round.
fn has_line(lines: &[Value], a: [f64; 2], b: [f64; 2]) -> bool {
    lines.iter().any(|l| {
        let (s, e) = (point(&l["start"]), point(&l["end"]));
        (near(s, a) && near(e, b)) || (near(s, b) && near(e, a))
    })
}

fn placed(doc: &Doc) -> usize {
    query(doc, json!({"query": "drafting_images", "drawing": "D1"}))["images"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["placed"].as_array().unwrap().len())
        .sum()
}

#[test]
fn a_turned_and_scaled_page_is_converted_edited_and_exported_without_its_file() {
    let bytes = plan();
    let (mut doc, file) = design("convert-pdf-8119", &bytes);
    let first = attach(&mut doc, &file, [1000.0, 500.0], 2.0, 0.5);
    let second = attach(&mut doc, &file, [0.0, 0.0], 1.0, 0.0);
    // A point of the page in the model space.
    let on = |x: f64, y: f64| {
        let (s, c) = 0.5f64.sin_cos();
        [
            1000.0 + 2.0 * (x * c - y * s),
            500.0 + 2.0 * (x * s + y * c),
        ]
    };

    // Asked first: what it becomes and what is left out; nothing changes.
    let before = doc.to_json();
    let ask = json!({"query": "drafting_pdf_conversion", "drawing": "D1", "handle": first});
    let asked = query(&doc, ask);
    assert_eq!(doc.to_json(), before);
    assert_eq!(asked["left_out"]["images"], 1, "{asked}");
    assert_eq!(asked["notes"].as_array().unwrap().len(), 1, "{asked}");
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_convert_pdf", "drawing": "D1", "handle": first}),
    );
    for (key, count) in [
        ("lines", 2),
        ("polylines", 1),
        ("closed", 1),
        // The embedded font's letters are not there a second time.
        ("fills", 0),
        ("texts", 2),
    ] {
        assert_eq!(made[key], count, "{key}: {made}");
        assert_eq!(asked[key], made[key], "{key}");
    }

    // At the page's place, scale and turn, cut at the page's clip.
    let lines = entities(&doc, "D1", "LINE");
    assert!(
        has_line(&lines, on(20.0, 20.0), on(120.0, 20.0)),
        "{lines:?}"
    );
    assert!(
        has_line(&lines, on(20.0, 40.0), on(60.0, 40.0)),
        "{lines:?}"
    );
    let outline = &entities(&doc, "D1", "LWPOLYLINE")[0];
    assert_eq!(outline["closed"], true, "{outline}");
    assert_eq!(outline["vertices"].as_array().unwrap().len(), 4);
    let texts = entities(&doc, "D1", "TEXT");
    let room = texts.iter().find(|t| t["text"] == "ROOM 1").unwrap();
    assert!(near(point(&room["at"]), on(30.0, 100.0)), "{room}");
    assert!((room["rotation"].as_f64().unwrap() - 0.5).abs() < 1e-6);
    let capitals = 2.0 * 0.7 * 12.0 * 25.4 / 72.0;
    assert!(
        (room["height"].as_f64().unwrap() - capitals).abs() < 1e-2,
        "{room}"
    );
    assert!(texts.iter().any(|t| t["text"] == "AA"), "{texts:?}");
    // The other underlay and the file as they were; one undo step.
    assert_eq!(placed(&doc), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(placed(&doc), 2);
    assert!(entities(&doc, "D1", "LINE").is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": [second]}),
    );

    // An end moved, a text changed; then out without the PDF file.
    let mut line = entities(&doc, "D1", "LINE")
        .into_iter()
        .find(|l| near(point(&l["start"]), on(20.0, 20.0)))
        .unwrap();
    line["end"] = json!([1300, 700]);
    let mut room = room.clone();
    room["text"] = json!("ROOM 2");
    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [line, room]}),
    );
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    std::fs::remove_file(&file).unwrap();
    for (format, export, import) in [
        ("dxf", "drafting_export_dxf", "drafting_import_dxf"),
        ("dwg", "drafting_export_dwg", "drafting_import_dwg"),
    ] {
        let path = file.with_extension(format);
        let written = command(
            &mut doc,
            json!({"cmd": export, "drawing": "D1", "path": path.to_str().unwrap()}),
        );
        assert_eq!(written["layouts"], 1, "{written}");
        let read = command(
            &mut doc,
            json!({"cmd": import, "path": path.to_str().unwrap(), "name": format}),
        );
        let id = read["drawing"].as_str().unwrap().to_owned();
        let lines = entities(&doc, &id, "LINE");
        assert!(
            has_line(&lines, on(20.0, 20.0), [1300.0, 700.0]),
            "{format}: {lines:?}"
        );
        assert_eq!(
            entities(&doc, &id, "LWPOLYLINE")[0]["closed"],
            true,
            "{format}"
        );
        let texts = entities(&doc, &id, "TEXT");
        for text in ["ROOM 2", "AA"] {
            assert!(
                texts.iter().any(|t| t["text"] == text),
                "{format}: {texts:?}"
            );
        }
        assert!(entities(&doc, &id, "PDFUNDERLAY").is_empty());
    }
}

#[test]
fn hidden_layers_and_what_the_underlay_clips_are_not_converted() {
    let (mut doc, file) = design("convert-pdf-layers-8119", &samples::pdf());
    let underlay = attach(&mut doc, &file, [0.0, 0.0], 1.0, 0.0);
    command(
        &mut doc,
        json!({"cmd": "drafting_underlay_layer", "drawing": "D1", "handle": underlay,
               "layer": "Notes", "on": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_image", "drawing": "D1", "handle": underlay,
               "op": "new", "points": [[0, 0], [130, 200]]}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_convert_pdf", "drawing": "D1", "handle": underlay}),
    );
    // The line of `Walls` and the filled square, both cut at x = 130; not
    // the square and the circle of `Notes`.
    assert_eq!(
        [&made["lines"], &made["polylines"], &made["fills"]],
        [&json!(1), &json!(0), &json!(1)],
        "{made}"
    );
    assert!(has_line(
        &entities(&doc, "D1", "LINE"),
        [20.0, 20.0],
        [130.0, 20.0]
    ));
    let hatch = &entities(&doc, "D1", "HATCH")[0];
    let corners: Vec<[f64; 2]> = hatch["loops"][0]["boundary"]["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| point(&v["at"]))
        .collect();
    for corner in [
        [120.0, 120.0],
        [130.0, 120.0],
        [130.0, 140.0],
        [120.0, 140.0],
    ] {
        assert!(corners.iter().any(|c| near(*c, corner)), "{corners:?}");
    }
    assert_eq!(corners.len(), 4);
}

#[test]
fn a_page_that_is_only_an_image_stays_as_it_is() {
    let scan = samples::pdf_page(&image([0.0, 0.0], 200.0), "", &[]);
    let (mut doc, file) = design("convert-pdf-scan-8119", &scan);
    let underlay = attach(&mut doc, &file, [0.0, 0.0], 1.0, 0.0);
    let before = doc.to_json();
    let convert = json!({"cmd": "drafting_convert_pdf", "drawing": "D1", "handle": underlay});
    let refused = doc.command(&convert.to_string()).unwrap_err().to_string();
    assert!(refused.contains("is an image"), "{refused}");
    assert_eq!(doc.to_json(), before);
}
