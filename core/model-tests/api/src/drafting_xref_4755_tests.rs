// SPDX-License-Identifier: MIT
//! External references and dynamic blocks of 2D drafting (mitcad#4755)
//! through the JSON commands: `drafting_attach_xref` attaches a DXF file
//! found against the design's folder and stores its path relative to it,
//! `drafting_xrefs` lists it, `drafting_reload_xref` takes the file's new
//! content, `drafting_bind_xref` makes it a block (undone as one step),
//! `drafting_detach_xref` takes it and its reference out; a missing file
//! and a block that is no reference are refused in words;
//! `drafting_dynamic_blocks` lists none for a drawing without them.
//! Since mitcad#5192: `drafting_import_dxf` loads a file's references from
//! their files and counts those not found; a reference's base point is its
//! drawing's; an attached drawing brings its attachments as nested
//! references, not its overlays; a loop of references is refused.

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
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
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

fn xrefs(doc: &Document<MockKernel>, base: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_xrefs", "drawing": "D1", "base": base}),
    )["xrefs"]
        .as_array()
        .unwrap()
        .clone()
}

/// The drawing's block of a name, as `drafting_blocks` gives it.
fn block(doc: &Document<MockKernel>, name: &str) -> Option<Value> {
    query(doc, json!({"query": "drafting_blocks", "drawing": "D1"}))["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == name)
        .cloned()
}

#[test]
fn an_external_reference_is_attached_reloaded_bound_and_detached() {
    let dir = unique_temp_dir("drafting-xref-4755");
    let plans = dir.join("plans");
    std::fs::create_dir_all(&plans).unwrap();
    let file = plans.join("site.dxf");
    std::fs::write(&file, site(&[[0.0, 0.0, 100.0, 0.0]])).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1",
               "path": "plans/site.dxf", "base": base, "at": [10, 20]}),
    );
    assert_eq!(r["name"], "site", "{r}");
    assert_eq!(r["path"], "plans/site.dxf", "{r}");
    assert_eq!(r["entities"], 1, "{r}");
    assert!(r["reference"].is_string(), "{r}");
    let listed = xrefs(&doc, &base);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["name"], "site");
    assert_eq!(listed[0]["path"], "plans/site.dxf");
    assert_eq!(listed[0]["found"], true);
    assert_eq!(listed[0]["overlay"], false);
    assert_eq!(block(&doc, "site").unwrap()["xref"], true);
    // Its drawing's layer came along named as the reference's.
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(layers.to_string().contains("site|Walls"), "{layers}");

    // The file changed: a reload takes its two lines.
    std::fs::write(
        &file,
        site(&[[0.0, 0.0, 100.0, 0.0], [100.0, 0.0, 100.0, 50.0]]),
    )
    .unwrap();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_reload_xref", "drawing": "D1", "xref": "site", "base": base}),
    );
    assert_eq!(r["entities"], 2, "{r}");
    assert_eq!(xrefs(&doc, &base)[0]["entities"], 2);

    // Bound, it is a block of the drawing; undone, a reference again.
    command(
        &mut doc,
        json!({"cmd": "drafting_bind_xref", "drawing": "D1", "xref": "site"}),
    );
    assert!(xrefs(&doc, &base).is_empty());
    assert_eq!(block(&doc, "site").unwrap()["xref"], false);
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(layers.to_string().contains("site$0$Walls"), "{layers}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(xrefs(&doc, &base).len(), 1);

    // Detached: the block and its reference go.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_detach_xref", "drawing": "D1", "xref": "site"}),
    );
    assert_eq!(r["references"], 1, "{r}");
    assert!(xrefs(&doc, &base).is_empty());
    assert!(block(&doc, "site").is_none());
}

#[test]
fn a_missing_file_and_a_block_that_is_no_reference_are_refused() {
    let dir = unique_temp_dir("drafting-xref-4755-refused");
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    refused(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1",
               "path": "plans/none.dxf", "base": base}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]}
        ]}),
    );
    let handles = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-100, -100], [100, 100]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["handle"].clone())
        .collect::<Vec<_>>();
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Mark",
               "base": [0, 0], "handles": handles}),
    );
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_detach_xref", "drawing": "D1", "xref": "Mark"}),
    );
    assert!(why.contains("not an external reference"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_reload_xref", "drawing": "D1", "xref": "Nothing"}),
    );
    assert!(why.contains("no block"), "{why}");

    let r = query(
        &doc,
        json!({"query": "drafting_dynamic_blocks", "drawing": "D1"}),
    );
    assert_eq!(r["blocks"], json!([]), "{r}");
    assert_eq!(r["references"], json!([]), "{r}");
}

fn line_input(doc: &mut Document<MockKernel>, base: Option<&str>, text: &str) -> Value {
    let input = if text.is_empty() {
        json!({"input": "enter"})
    } else {
        json!({"input": "text", "text": text})
    };
    let mut cmd = json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input});
    if let Some(base) = base {
        cmd["base"] = json!(base);
    }
    command(doc, cmd)
}

#[test]
fn the_command_line_attaches_reloads_and_binds_from_the_design_s_folder() {
    let dir = unique_temp_dir("drafting-xref-4755-line");
    std::fs::write(dir.join("site.dxf"), site(&[[0.0, 0.0, 100.0, 0.0]])).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));

    // Without the design's folder the command line reads no file.
    line_input(&mut doc, None, "xattach");
    let r = line_input(&mut doc, None, "site.dxf");
    assert!(
        r["message"]
            .as_str()
            .is_some_and(|m| m.contains("cannot open here")),
        "{r}"
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "cancel"}}),
    );

    for text in ["xa", "site.dxf", "", "10,10", "", ""] {
        let r = line_input(&mut doc, Some(&base), text);
        // A command that ended says what it did; a refusal keeps it running.
        assert!(
            r.get("message").is_none() || r.get("ended").is_some(),
            "{text}: {r}"
        );
    }
    let listed = xrefs(&doc, &base);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["path"], "site.dxf");
    assert_eq!(listed[0]["entities"], 1);
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(
        undo,
        "Attach External Reference in the model space of Drawing1"
    );

    std::fs::write(
        dir.join("site.dxf"),
        site(&[[0.0, 0.0, 100.0, 0.0], [100.0, 0.0, 100.0, 50.0]]),
    )
    .unwrap();
    for text in ["xref", "reload", ""] {
        let r = line_input(&mut doc, Some(&base), text);
        // A command that ended says what it did; a refusal keeps it running.
        assert!(
            r.get("message").is_none() || r.get("ended").is_some(),
            "{text}: {r}"
        );
    }
    assert_eq!(xrefs(&doc, &base)[0]["entities"], 2);
    for text in ["xr", "bind", "", "insert"] {
        let r = line_input(&mut doc, Some(&base), text);
        // A command that ended says what it did; a refusal keeps it running.
        assert!(
            r.get("message").is_none() || r.get("ended").is_some(),
            "{text}: {r}"
        );
    }
    assert!(xrefs(&doc, &base).is_empty());
    // Bound by insert: its layer merged under its own name.
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(layers.to_string().contains("\"Walls\""), "{layers}");
    assert!(!layers.to_string().contains("site|Walls"), "{layers}");
}

#[test]
fn a_visibility_state_is_refused_for_what_is_no_dynamic_block_s_reference() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]}
        ]}),
    );
    let handle = r["handles"][0].clone();
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_set_visibility_state", "drawing": "D1",
               "reference": handle, "state": "Open"}),
    );
    assert!(why.contains("no dynamic block's reference"), "{why}");
}

/// A millimeter DXF file with a line on layer Walls and an external
/// reference of each `(name, overlay, path)` placed at the origin, its
/// base point at `base`.
fn holder(base: [f64; 2], references: &[(&str, bool, &str)]) -> String {
    let [x, y] = base;
    let mut text = format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n\
         9\n$INSBASE\n10\n{x}\n20\n{y}\n30\n0\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n\
         0\nLAYER\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
         0\nLAYER\n2\nWalls\n70\n0\n62\n1\n6\nContinuous\n\
         0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n"
    );
    for (name, overlay, path) in references {
        let flags = if *overlay { 12 } else { 4 };
        text.push_str(&format!(
            "0\nBLOCK\n8\n0\n2\n{name}\n70\n{flags}\n10\n0\n20\n0\n30\n0\n3\n{name}\n1\n{path}\n\
             0\nENDBLK\n8\n0\n"
        ));
    }
    text.push_str(
        "0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
         0\nLINE\n8\nWalls\n10\n0\n20\n0\n11\n1000\n21\n0\n",
    );
    for (name, _, _) in references {
        text.push_str(&format!("0\nINSERT\n8\n0\n2\n{name}\n10\n0\n20\n0\n"));
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    text
}

#[test]
fn a_dxf_file_opened_loads_its_references_and_says_how_many_were_not_found() {
    let dir = unique_temp_dir("drafting-xref-5192-open");
    let site_text = holder([10.0, 20.0], &[]);
    std::fs::write(dir.join("site.dxf"), site_text).unwrap();
    let road_text = holder([0.0, 0.0], &[]);
    std::fs::write(dir.join("road.dxf"), road_text).unwrap();
    let references = [
        ("site", false, "site.dxf"),
        ("road", false, "road.dxf"),
        ("gone", false, "gone.dxf"),
    ];
    let host = dir.join("host.dxf");
    std::fs::write(&host, holder([0.0, 0.0], &references)).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": host.to_str().unwrap()}),
    );
    assert_eq!(r["xrefs"]["loaded"], 2, "{r}");
    assert_eq!(r["xrefs"]["missing"], 1, "{r}");
    assert_eq!(r["xrefs"]["loops"], 0, "{r}");
    let warnings = r["warnings"].to_string();
    assert!(
        warnings.contains("1 external reference of the drawing was not found"),
        "{r}"
    );
    let listed = xrefs(&doc, &base);
    assert_eq!(listed.len(), 3, "{listed:?}");
    for x in &listed {
        let loaded = x["name"] != "gone";
        assert_eq!(x["found"], loaded, "{x}");
        assert_eq!(x["entities"], i32::from(loaded), "{x}");
    }
    // The site drawing's base point is its reference's.
    assert_eq!(block(&doc, "site").unwrap()["base"], json!([10.0, 20.0]));
    assert_eq!(block(&doc, "road").unwrap()["base"], json!([0.0, 0.0]));
}

#[test]
fn an_attached_drawing_brings_its_attachments_and_a_loop_is_refused() {
    let dir = unique_temp_dir("drafting-xref-5192-nested");
    let parts = dir.join("parts");
    let plans = dir.join("plans");
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&plans).unwrap();
    std::fs::write(parts.join("door.dxf"), holder([0.0, 0.0], &[])).unwrap();
    std::fs::write(parts.join("tree.dxf"), holder([0.0, 0.0], &[])).unwrap();
    let site = [
        ("door", false, "../parts/door.dxf"),
        ("tree", true, "../parts/tree.dxf"),
    ];
    std::fs::write(plans.join("site.dxf"), holder([0.0, 0.0], &site)).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1",
               "path": "plans/site.dxf", "base": base}),
    );
    assert_eq!(r["nested"]["loaded"], 1, "{r}");
    assert_eq!(r["nested"]["overlays"], 1, "{r}");
    assert_eq!(r["nested"]["missing"], 0, "{r}");
    let listed = xrefs(&doc, &base);
    let names: Vec<&str> = listed.iter().filter_map(|x| x["name"].as_str()).collect();
    assert!(names.contains(&"site"), "{names:?}");
    assert!(names.contains(&"door"), "{names:?}");
    assert!(!names.contains(&"tree"), "{names:?}");
    let door = listed.iter().find(|x| x["name"] == "door").unwrap();
    // Its path as this design stores it, from the design's folder.
    assert_eq!(door["path"], "parts/door.dxf", "{door}");
    assert_eq!(door["found"], true, "{door}");
    assert_eq!(door["entities"], 1, "{door}");
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(layers.to_string().contains("door|Walls"), "{layers}");
    assert!(!layers.to_string().contains("tree|"), "{layers}");

    // a.dxf attaches b.dxf, which attaches a.dxf: refused in words.
    let a = holder([0.0, 0.0], &[("b", false, "b.dxf")]);
    std::fs::write(dir.join("a.dxf"), a).unwrap();
    let b = holder([0.0, 0.0], &[("a", false, "a.dxf")]);
    std::fs::write(dir.join("b.dxf"), b).unwrap();
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_attach_xref", "drawing": "D1",
               "path": "a.dxf", "base": base}),
    );
    assert!(why.contains("loop"), "{why}");
}
