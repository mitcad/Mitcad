// SPDX-License-Identifier: MIT
//! External references clipped, opened and edited in place through the
//! JSON commands (mitcad#5215): `drafting_clip_xref` clips a reference by
//! a rectangle and a polygon, inverts it, turns it off and deletes it,
//! each one undo step, and `drafting_xrefs` gives the clip and the clip
//! frame; `drafting_set_clip_frame` sets the frame; `drafting_xref_file`
//! gives the file Open Reference opens; `drafting_edit_xref` opens a
//! reference for editing, the drawing round it locked
//! (`drafting_erase` of its entities refused in words), and
//! `drafting_close_xref_edit` saves a line back into the file with its
//! `.bak` and loads the reference again, or discards and writes nothing;
//! a read-only file is refused before anything opens; a save that would
//! leave a 3D body of a `.dwg` out is refused unless `leave_out_bodies`
//! says so (mitcad#6601). The classes: MCP may
//! clip, set the frame and open and discard an edit; Save, an edit checked
//! against its file and Open Reference's file are file IO, which it
//! refuses.

use serde_json::{Value, json};

use mitcad_model::Document;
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

/// A millimeter DXF file with a layer Walls and these lines on it.
fn site(lines: &[[f64; 4]]) -> String {
    let mut text = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n\
         0\nLAYER\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
         0\nLAYER\n2\nWalls\n70\n0\n62\n1\n6\nContinuous\n\
         0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for [x1, y1, x2, y2] in lines {
        text.push_str(&format!(
            "0\nLINE\n8\nWalls\n10\n{x1}\n20\n{y1}\n11\n{x2}\n21\n{y2}\n"
        ));
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    text
}

/// A design with a drawing and `site.dxf` (two lines) attached at the
/// origin; its folder and the reference's handle.
fn attached(test: &str) -> (Document<MockKernel>, std::path::PathBuf, String, String) {
    let dir = unique_temp_dir(test);
    std::fs::write(
        dir.join("site.dxf"),
        site(&[[0.0, 0.0, 100.0, 0.0], [0.0, 0.0, 0.0, 20.0]]),
    )
    .unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1", "path": "site.dxf", "base": base}),
    );
    let reference = r["reference"].as_str().unwrap().to_owned();
    (doc, dir, base, reference)
}

fn xref(doc: &Document<MockKernel>, base: &str) -> Value {
    query(
        doc,
        json!({"query": "drafting_xrefs", "drawing": "D1", "base": base}),
    )
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn a_reference_is_clipped_inverted_turned_off_and_deleted_one_undo_step_each() {
    let (mut doc, _dir, base, reference) = attached("drafting-xclip-5215");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": reference,
               "boundary": [[10, -5], [60, 30]]}),
    );
    assert_eq!(r["clip"]["boundary"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(undo_label(&doc), "Clip the reference");
    let listed = xref(&doc, &base);
    let clip = &listed["xrefs"][0]["references"][0]["clip"];
    assert_eq!(clip["boundary"][0], json!([10.0, -5.0]), "{listed}");
    assert_eq!(listed["xrefs"][0]["writable"], true);
    // A new drawing's frame: shown, not plotted.
    assert_eq!(listed["clip_frame"], "shown");

    // A polygon, inverted; then off, the boundary kept.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": reference,
               "boundary": [[0, 0], [50, 0], [25, 30]], "invert": true}),
    );
    assert_eq!(r["clip"]["inverted"], true, "{r}");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": reference, "on": false}),
    );
    assert_eq!(r["clip"]["on"], false, "{r}");
    assert_eq!(r["clip"]["boundary"].as_array().unwrap().len(), 3, "{r}");
    // A boundary whose sides cross is refused in words.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": reference,
               "boundary": [[0, 0], [50, 50], [50, 0], [0, 50]]}),
    );
    assert!(why.contains("cross"), "{why}");
    // Deleted, then the delete undone.
    command(
        &mut doc,
        json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": reference, "delete": true}),
    );
    assert!(xref(&doc, &base)["xrefs"][0]["references"][0]["clip"].is_null());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        xref(&doc, &base)["xrefs"][0]["references"][0]["clip"]["on"],
        false
    );

    // The clip frame.
    command(
        &mut doc,
        json!({"cmd": "drafting_set_clip_frame", "drawing": "D1", "frame": "plotted"}),
    );
    assert_eq!(xref(&doc, &base)["clip_frame"], "plotted");
}

#[test]
fn open_reference_gives_the_file_and_a_missing_one_is_refused() {
    let (doc, dir, base, reference) = attached("drafting-xopen-5215");
    let r = query(
        &doc,
        json!({"query": "drafting_xref_file", "drawing": "D1", "reference": reference, "base": base}),
    );
    assert!(r["file"].as_str().unwrap().ends_with("site.dxf"), "{r}");
    let r = query(
        &doc,
        json!({"query": "drafting_xref_file", "drawing": "D1", "xref": "site", "base": base}),
    );
    assert!(r["file"].as_str().unwrap().ends_with("site.dxf"), "{r}");
    // Moved away: refused in words.
    std::fs::rename(dir.join("site.dxf"), dir.join("elsewhere.dxf")).unwrap();
    let error = doc
        .query(
            &json!({"query": "drafting_xref_file", "drawing": "D1", "xref": "site", "base": base})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn an_edit_in_place_is_saved_back_into_the_file_or_discarded() {
    let (mut doc, dir, base, reference) = attached("drafting-refedit-5215");
    let file = dir.join("site.dxf");
    let before = std::fs::read(&file).unwrap();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": reference, "base": base}),
    );
    assert_eq!(r["editing"]["name"], "site", "{r}");
    assert_eq!(r["editing"]["working"], 2, "{r}");
    assert_eq!(
        xref(&doc, &base)["editing"]["path"],
        "site.dxf",
        "the running edit is given"
    );
    // The drawing round it is locked: its reference cannot be erased.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": [reference]}),
    );
    assert!(why.contains("locked"), "{why}");
    // Detach waits for Close Reference.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_detach_xref", "drawing": "D1", "xref": "site"}),
    );
    assert!(why.contains("Close Reference"), "{why}");
    // A line drawn belongs to the reference.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 50], "end": [80, 50]}
        ]}),
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "base": base}),
    );
    assert_eq!(r["saved"]["added"], 1, "{r}");
    assert_eq!(undo_label(&doc), "Save the external reference site");
    assert_eq!(std::fs::read(dir.join("site.bak")).unwrap(), before);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("AC1015"), "its own version");
    assert_eq!(xref(&doc, &base)["xrefs"][0]["entities"], 3);
    assert!(xref(&doc, &base)["editing"].is_null());
    // Undone, the edit is open again; the file keeps what was written.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(xref(&doc, &base)["editing"].is_object());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);

    // Discarded: nothing written.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false}),
    );
    assert!(r["saved"].is_null(), "{r}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
}

#[test]
fn a_read_only_file_is_refused_before_anything_opens() {
    let (mut doc, dir, base, reference) = attached("drafting-refedit-ro-5215");
    let file = dir.join("site.dxf");
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions.clone()).unwrap();
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": reference, "base": base}),
    );
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&file, permissions).unwrap();
    assert!(
        why.contains("read-only") && why.contains("site.dxf"),
        "{why}"
    );
    assert!(xref(&doc, &base)["editing"].is_null());
}

/// A `.dwg` with a 3D solid whose body its file does not have
/// (mitcad#6601): `drafting_close_xref_edit` is refused, naming it and
/// `leave_out_bodies`, and writes nothing; with it true the file is
/// written without that solid, which the result counts.
#[test]
fn a_save_that_leaves_a_3d_body_out_needs_leave_out_bodies() {
    let dir = unique_temp_dir("drafting-refedit-bodies-6601");
    let file = dir.join("mixed.dwg");
    let before = mitcad_dwg::sample2d::drawing_with_bodies(mitcad_dwg::Version::R2018, true);
    std::fs::write(&file, &before).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1", "path": "mixed.dwg",
               "base": base}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": r["reference"],
               "base": base}),
    );
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "base": base}),
    );
    assert!(
        why.contains("1 3D solid") && why.contains("leave_out_bodies"),
        "{why}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(!dir.join("mixed.bak").exists());
    assert!(xref(&doc, &base)["editing"].is_object());

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "base": base,
               "leave_out_bodies": true}),
    );
    assert_eq!(r["saved"]["bodies_left_out"], 1, "{r}");
    assert_eq!(std::fs::read(dir.join("mixed.bak")).unwrap(), before);
    assert_ne!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn mcp_clips_and_discards_but_saving_and_opening_files_are_file_io() {
    let class = |request: Value| classes::command_class_with(&request);
    assert_eq!(
        class(json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A"})),
        Some(ApiClass::Model)
    );
    assert_eq!(
        class(json!({"cmd": "drafting_set_clip_frame", "drawing": "D1", "frame": "shown"})),
        Some(ApiClass::Model)
    );
    assert_eq!(
        class(json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": "2A"})),
        Some(ApiClass::Model)
    );
    assert_eq!(
        class(
            json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": "2A", "base": "/x"})
        ),
        Some(ApiClass::FileIo)
    );
    assert_eq!(
        class(json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false})),
        Some(ApiClass::Model)
    );
    assert_eq!(
        class(json!({"cmd": "drafting_close_xref_edit", "drawing": "D1"})),
        Some(ApiClass::FileIo)
    );
    assert_eq!(
        classes::query_class("drafting_xref_file"),
        Some(ApiClass::FileIo)
    );

    // Opened without the design's folder (as MCP opens it) and discarded.
    let (mut doc, _dir, base, reference) = attached("drafting-refedit-mcp-5215");
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_xref", "drawing": "D1", "reference": reference}),
    );
    // Save without the folder is refused in words, the edit kept open.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1"}),
    );
    assert!(why.contains("drawing file"), "{why}");
    command(
        &mut doc,
        json!({"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false}),
    );
    assert!(xref(&doc, &base)["editing"].is_null());
}

/// The strict reader's probe set of clips: a drawing with the block Plan
/// (two lines) and three references of it, clipped by a rectangle, a
/// polygon and an inverted rectangle, exported as r2000 and r2018
/// (`5215/<version>/xclip.dxf` with `5215/manifest.tsv` under
/// `MITCAD_DXF_PROBE_DIR`, as mitcad#5193's set, for the probe to open;
/// a temporary folder without it), each read back with its three clips.
#[test]
fn the_clips_are_exported_in_r2000_and_r2018_for_the_strict_reader() {
    let out = match std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        Some(probe) => std::path::PathBuf::from(probe).join("5215"),
        None => unique_temp_dir("drafting-xclip-probe-5215"),
    };
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [100, 0], "end": [100, 50]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Plan",
               "base": [0, 0], "handles": added["handles"], "originals": "delete"}),
    );
    let clips = [
        (json!([[10, -5], [60, 30]]), false),
        (json!([[200, -10], [290, -10], [250, 60]]), false),
        (json!([[410, -5], [460, 30]]), true),
    ];
    for (i, (boundary, invert)) in clips.iter().enumerate() {
        let placed = command(
            &mut doc,
            json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Plan",
                   "at": [200.0 * i as f64, 0]}),
        );
        command(
            &mut doc,
            json!({"cmd": "drafting_clip_xref", "drawing": "D1", "reference": placed["handle"],
                   "boundary": boundary, "invert": invert}),
        );
    }
    let mut manifest = String::from("file\tversion\tholds\n");
    for (name, code) in [("r2000", "AC1015"), ("r2018", "AC1032")] {
        std::fs::create_dir_all(out.join(name)).unwrap();
        let path = out.join(name).join("xclip.dxf");
        let exported = command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": name}),
        );
        assert_eq!(exported["version"], code, "{exported}");
        let back = mitcad_model::drafting::dxf::read_file(&path)
            .unwrap()
            .drafting;
        let read: Vec<_> = back
            .model
            .iter()
            .filter_map(|e| e.common.xclip.as_deref().cloned())
            .collect();
        assert_eq!(read.len(), 3, "{name}: {read:?}");
        assert!(read.iter().all(|c| c.on), "{name}: {read:?}");
        assert_eq!(read.iter().filter(|c| c.inverted).count(), 1, "{name}");
        assert!(read.iter().any(|c| c.boundary.len() == 3), "{name}");
        manifest.push_str(&format!(
            "{name}/xclip.dxf\t{name}\tthree references of a block clipped by a rectangle, a \
             polygon and an inverted rectangle, written as {code}\n"
        ));
    }
    std::fs::write(out.join("manifest.tsv"), manifest).unwrap();
}
