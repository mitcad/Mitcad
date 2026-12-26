// SPDX-License-Identifier: MIT
//! Recover of a damaged DXF or DWG file (mitcad#5229) through the JSON
//! commands: `drafting_import_dxf` and `drafting_import_dwg` refuse a file
//! the tests damage from the line's synthetic drawings and read it with
//! `recover: true`, answering `recovered` (the repairs by kind with their
//! counts and words, the summary, the details and Audit's report); the
//! damaged file is never written. MCP refuses both as file IO, and the
//! command line's Recover reads no file where it may read none. The
//! autosave's form of a design (its JSON, as `to_json` writes it) keeps a
//! drawing of several chunks of entities with an edit made after the last
//! save, its constraints with it, and a design read back from it has them;
//! the app's `draft_autosave.cpp` does it with 100 000 entities.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::sample_drawing;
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
    doc.command(&command.to_string())
        .map(|ok| panic!("{command} was taken: {ok}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The repair of a kind in an answer's `recovered`: its count, 0 for none.
fn repaired(answer: &Value, kind: &str) -> u64 {
    answer["recovered"]["repairs"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .find(|r| r["kind"] == kind)
        .map_or(0, |r| r["count"].as_u64().unwrap())
}

/// The model space's entities of a drawing, counted.
fn model_count(doc: &Document<MockKernel>, drawing: &str) -> u64 {
    let page = query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1.0e8, -1.0e8], [1.0e8, 1.0e8]], "crossing": true,
               "limit": 1}),
    );
    page["total"].as_u64().unwrap_or_else(|| panic!("{page}"))
}

/// The end of a group code line of the 40th entity, before its line
/// break: the file cut there ends with a code whose value is lost (with
/// the break, the reader takes an empty value).
fn cut_inside_an_entity(text: &str) -> usize {
    let mut at = 0;
    let mut entities = 0;
    let mut in_entities = false;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    for pair in lines.chunks(2) {
        let [code, value] = pair else {
            break;
        };
        match (code.trim(), value.trim()) {
            ("2", "ENTITIES") => in_entities = true,
            ("0", _) if in_entities => entities += 1,
            ("10", _) if in_entities && entities == 41 => return at + code.trim_end().len(),
            _ => {}
        }
        at += code.len() + value.len();
    }
    panic!("the drawing has no 41st entity");
}

#[test]
fn a_cut_dxf_file_is_refused_then_recovered_into_a_drawing() {
    let dir = unique_temp_dir("drafting-recover-5229-dxf");
    let path = dir.join("cut.dxf");
    let text = sample_drawing(80);
    let cut = &text.as_bytes()[..cut_inside_an_entity(&text)];
    std::fs::write(&path, cut).unwrap();
    let mut doc = Document::new(MockKernel::default());

    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert!(error.contains("without a value"), "{error}");
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));

    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "recover": true}),
    );
    assert_eq!(answer["drawing"], "D1", "{answer}");
    assert_eq!(answer["name"], "cut", "{answer}");
    // The 40 entities before the cut, and the door block's two.
    assert_eq!(answer["entities"], 42, "{answer}");
    assert_eq!(model_count(&doc, "D1"), 40);
    assert_eq!(repaired(&answer, "lines_skipped"), 1);
    assert_eq!(repaired(&answer, "entries_cut"), 1);
    assert_eq!(repaired(&answer, "sections_closed"), 1);
    assert_eq!(repaired(&answer, "end_made"), 1);
    let recovered = &answer["recovered"];
    assert_eq!(recovered["entities"], 42);
    let summary = recovered["summary"].as_str().unwrap();
    assert!(summary.starts_with("Recovered 42 entities: "), "{summary}");
    assert!(
        summary.contains("1 section closed where it broke off"),
        "{summary}"
    );
    // Audit ran with its fixes, its report as drafting_audit gives it.
    assert_eq!(recovered["audit"]["fixed"], true, "{recovered}");
    assert_eq!(recovered["audit"]["drawing"], "D1", "{recovered}");
    assert!(recovered["audit"]["message"].is_string(), "{recovered}");
    // Where each fault was: for agents and the log, not in the summary.
    let details = recovered["details"].as_array().unwrap();
    assert!(!details.is_empty(), "{recovered}");
    assert!(
        details
            .iter()
            .all(|d| !summary.contains(d.as_str().unwrap())),
        "{recovered}"
    );
    // The damaged file is never written.
    assert_eq!(std::fs::read(&path).unwrap(), cut);
    // One undo step, as opening a file adds one.
    assert_eq!(query(&doc, json!({"query": "document"}))["undo"], "Add cut");
}

#[test]
fn a_whole_dxf_file_recovers_with_nothing_mended() {
    let dir = unique_temp_dir("drafting-recover-5229-whole");
    let path = dir.join("whole.dxf");
    std::fs::write(&path, sample_drawing(16)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let plain = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert!(plain.get("recovered").is_none(), "{plain}");
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "recover": true}),
    );
    assert_eq!(answer["entities"], plain["entities"]);
    assert_eq!(answer["recovered"]["repairs"], json!([]), "{answer}");
    let summary = answer["recovered"]["summary"].as_str().unwrap();
    assert!(summary.contains("nothing was found damaged"), "{summary}");
}

#[test]
fn a_dxf_file_beyond_recovery_is_refused_in_words() {
    let dir = unique_temp_dir("drafting-recover-5229-beyond");
    let path = dir.join("notes.dxf");
    std::fs::write(&path, "just some text\nand more\n").unwrap();
    let mut doc = Document::new(MockKernel::default());
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "recover": true}),
    );
    assert!(
        error.contains("none of its lines are DXF groups"),
        "{error}"
    );
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));
}

#[test]
fn a_cut_dwg_file_is_refused_then_recovered_into_a_drawing() {
    use mitcad_dwg::{Version, container, objmap, sample2d};
    let bytes = sample2d::drawing(Version::R2000);
    // The object map comes last: cut inside the objects, it is lost.
    let (_, sections) = container::read(&bytes).unwrap();
    let mut offsets: Vec<u64> = objmap::read(&sections.handles)
        .unwrap()
        .into_values()
        .collect();
    offsets.sort_unstable();
    let cut = &bytes[..offsets[offsets.len() * 2 / 3] as usize + 3];
    let dir = unique_temp_dir("drafting-recover-5229-dwg");
    let path = dir.join("plan.dwg");
    std::fs::write(&path, cut).unwrap();
    let mut doc = Document::new(MockKernel::default());

    refused(
        &mut doc,
        json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap()}),
    );
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));

    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap(), "recover": true}),
    );
    assert_eq!(answer["drawing"], "D1", "{answer}");
    assert!(answer["entities"].as_u64().unwrap() > 0, "{answer}");
    assert_eq!(repaired(&answer, "cut_short"), 1, "{answer}");
    assert!(repaired(&answer, "objects_found") > 0, "{answer}");
    let summary = answer["recovered"]["summary"].as_str().unwrap();
    assert!(
        summary.contains("the file is cut short: read up to its end"),
        "{summary}"
    );
    assert_eq!(answer["recovered"]["audit"]["fixed"], true, "{answer}");
    assert_eq!(std::fs::read(&path).unwrap(), cut);
}

#[test]
fn mcp_refuses_recover_as_file_io_and_the_command_line_reads_no_file_without_a_folder() {
    for cmd in ["drafting_import_dxf", "drafting_import_dwg"] {
        let request = json!({"cmd": cmd, "path": "damaged", "recover": true});
        assert_eq!(
            classes::command_class_with(&request),
            Some(ApiClass::FileIo),
            "{request}"
        );
    }
    let dir = unique_temp_dir("drafting-recover-5229-line");
    std::fs::write(
        dir.join("cut.dxf"),
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n",
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let line = |doc: &mut Document<MockKernel>, text: &str, base: Option<&str>| {
        let mut cmd = json!({"cmd": "drafting_command_line", "drawing": "D1",
                             "input": {"input": "text", "text": text}});
        if let Some(base) = base {
            cmd["base"] = json!(base);
        }
        command(doc, cmd)
    };
    // Without the design's folder (an agent's command line): refused.
    line(&mut doc, "recover", None);
    let r = line(&mut doc, "cut.dxf", None);
    assert!(
        r["message"]
            .as_str()
            .is_some_and(|m| m.contains("cannot open here")),
        "{r}"
    );
    assert!(r.get("recover").is_none(), "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "cancel"}}),
    );
    // With it (the app's): the file for the app to open, nothing drawn.
    let base = dir.to_str().unwrap().to_owned();
    line(&mut doc, "recover", Some(&base));
    let r = line(&mut doc, "cut.dxf", Some(&base));
    let wanted = std::path::absolute(dir.join("cut.dxf")).unwrap();
    assert_eq!(r["recover"]["path"], wanted.to_str().unwrap(), "{r}");
    assert_eq!(r["ended"], "finished", "{r}");
}

#[test]
fn the_autosave_keeps_a_large_drawing_s_drafting_with_an_edit_after_the_last_save() {
    // Five chunks of the saved form; 100 000 entities, the ticket's size,
    // go through the real autosave in app/tests/draft_autosave.cpp.
    const COUNT: u64 = 5_000;
    let dir = unique_temp_dir("drafting-recover-5229-autosave");
    let path = dir.join("plan.dxf");
    std::fs::write(&path, sample_drawing(COUNT as usize)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(model_count(&doc, "D1"), COUNT);
    // The first wall of the first room: a constraint on it, then saved.
    let first = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1.0e8, -1.0e8], [1.0e8, 1.0e8]], "crossing": true,
               "limit": 1}),
    )["entities"][0]
        .clone();
    assert_eq!(first["type"], "LINE", "{first}");
    let handle = first["handle"].clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal",
               "refs": [{"entity": handle}]}),
    );
    let saved = doc.to_json();

    // Edited after the last save; then the autosave's snapshot is taken
    // (MainWindowAutosave.cpp: `to_json` of the idle document).
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [handle],
               "color": 1}),
    );
    let autosaved = doc.to_json();
    assert_ne!(autosaved, saved);

    // The app stopped: the design is read back from the autosave
    // (`restoreRecovered`: `load_document` of the autosaved text).
    let recovered = Document::from_json(&autosaved, MockKernel::default()).unwrap();
    assert_eq!(model_count(&recovered, "D1"), COUNT);
    let color = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "drafting_properties", "drawing": "D1", "handles": [handle]}),
        )["color"]
            .clone()
    };
    assert_eq!(
        color(&recovered),
        color(&doc),
        "the edit after the save is kept"
    );
    let last_save = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_ne!(color(&last_save), color(&doc), "the last save has no edit");
    let constraints = query(
        &recovered,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    );
    assert_eq!(
        constraints["constraints"].as_array().map_or(0, Vec::len),
        1,
        "{constraints}"
    );
    // The whole drafting as it was (chunks, objects, constraints): the
    // design read back writes the same text.
    assert_eq!(recovered.to_json(), autosaved);
}
