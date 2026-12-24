// SPDX-License-Identifier: MIT
//! A DXF file's regions whose body MitCad cannot read (mitcad#5317)
//! through `drafting_import_dxf`: counted in words among the answer's
//! `warnings` (the import's notes), without their handles, which the
//! answer's `unread_regions` gives with their count and the note, for
//! agents and the log; a file whose regions all read has no such note.
//! Exported in a version that keeps a region's body in another form
//! (mitcad#6171), the drawing's own or one chosen, they are left out and
//! the export's `notes` say so; in one that keeps it so they are written.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A DXF file's text of a line and a region for each body given (its
/// handle and its body's text lines).
fn dxf_text(regions: &[(&str, &[&str])]) -> String {
    let mut out = String::from(
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n2A\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n\
         10\n0\n20\n0\n30\n0\n11\n10\n21\n0\n31\n0\n",
    );
    for (handle, lines) in regions {
        out.push_str(&format!(
            "0\nREGION\n5\n{handle}\n100\nAcDbEntity\n8\n0\n100\nAcDbModelerGeometry\n70\n1\n"
        ));
        for line in *lines {
            out.push_str(&format!("1\n{line}\n"));
        }
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

#[test]
fn regions_whose_body_does_not_read_are_counted_in_the_import_notes() {
    let dir = unique_temp_dir("drafting-unread-regions-5317");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("regions.dxf");
    // A body that is no body's text and one cut off after its header.
    std::fs::write(
        &path,
        dxf_text(&[
            ("2B", &["body line"]),
            ("2C", &["400 0 1 0", "4 Test 7 ASM 4.0 4 date"]),
        ]),
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(answer["read"]["REGION"], 2, "{answer}");
    let note = "2 regions could not be read: they are kept as stored and not drawn";
    let warnings: Vec<&str> = answer["warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(warnings.contains(&note), "{answer}");
    assert!(
        warnings
            .iter()
            .all(|w| !w.contains("2B") && !w.contains("2C")),
        "{answer}"
    );
    // The details for agents and the log.
    let unread = &answer["unread_regions"];
    assert_eq!(unread["count"], 2, "{answer}");
    assert_eq!(unread["note"], note, "{answer}");
    assert_eq!(unread["handles"], json!(["2B", "2C"]), "{answer}");

    // A file without regions: no note, none counted.
    let plain = dir.join("plain.dxf");
    std::fs::write(&plain, dxf_text(&[])).unwrap();
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": plain.to_str().unwrap()}),
    );
    let unread = &answer["unread_regions"];
    assert_eq!(unread["count"], 0, "{answer}");
    assert_eq!(unread["note"], Value::Null, "{answer}");
    assert_eq!(unread["handles"], json!([]), "{answer}");
    assert!(
        answer["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| !w.as_str().unwrap_or_default().contains("regions could")),
        "{answer}"
    );
}

#[test]
fn an_export_that_cannot_keep_an_unread_region_says_so_in_its_notes() {
    let dir = unique_temp_dir("drafting-unread-regions-6171");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("regions.dxf");
    std::fs::write(&path, dxf_text(&[("2B", &["body line"])])).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let drawing = answer["drawing"].clone();
    let out = dir.join("out.dxf");
    // The file names no version, so the drawing's own is R2013's.
    for (version, left_out) in [
        (None, Some("R2013")),
        (Some("r2018"), Some("R2018")),
        (Some("r2010"), None),
    ] {
        let mut export = json!({"cmd": "drafting_export_dxf", "drawing": drawing,
                                "path": out.to_str().unwrap()});
        if let Some(v) = version {
            export["version"] = json!(v);
        }
        let exported = command(&mut doc, export);
        let notes: Vec<&str> = exported["notes"]
            .as_array()
            .unwrap_or_else(|| panic!("{exported}"))
            .iter()
            .filter_map(Value::as_str)
            .filter(|n| n.contains("region"))
            .collect();
        let text = std::fs::read_to_string(&out).unwrap();
        match left_out {
            Some(label) => {
                let note = format!(
                    "1 region that could not be read left out: a DXF file of {label} keeps a \
                     region's shape in another form"
                );
                assert_eq!(notes, [note.as_str()], "{exported}");
                assert!(!text.contains("\nREGION\n"), "{version:?}");
            }
            None => {
                assert!(notes.is_empty(), "{exported}");
                assert!(text.contains("\nbody line\n"), "{version:?}");
            }
        }
    }
}
