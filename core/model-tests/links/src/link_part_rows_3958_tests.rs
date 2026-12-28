// SPDX-License-Identifier: MIT
//! Chosen parts of a design linked in one of its presets (mitcad#3958)
//! with the mock kernel. The source is a chess set: two root bodies, a
//! queen (as wide as its option QueenWidth, suppressed while HasQueen is 0)
//! and a king (black while Dark is over 0, else white), and a pawn placed
//! inside a Pawns component; its open table's presets are White (the
//! default), Black (the king black), Tall queen (the queen wider) and No
//! queen (the queen suppressed).
//!
//! - `link_part_rows` offers the default row and the rows that change a
//!   ticked part; a row that changes only parts not ticked is left out.
//! - The king alone comes in each preset; with the pawn, both come in and
//!   nothing else; no insert shares the component of another subset or
//!   preset.
//! - The king's body id and the pawn's occurrence stay through Edit
//!   Options (`set_component_parameters` with `config`), Choose Linked
//!   Parts (`set_link_parts`), Update Link and save and reopen; undo
//!   takes each change back.
//! - A preset that leaves a chosen part out and an unknown row are
//!   refused in words; a design with Only these rows offers its rows the
//!   same way; the copy into the project takes the preset too; a design
//!   without rows links chosen parts as before.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A block `width` × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64, width: ValueInput) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &width, &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// The chess set's parts, the same uids in every variant of it.
struct Chess {
    queen: BodyUid,
    king: BodyUid,
    /// Pawns:1 at (0, 100, 0), with Pawn:1 in it.
    pawns: OccurrenceUid,
    pawn: OccurrenceUid,
}

impl Chess {
    /// The pawn's occurrence path from the design's root.
    fn pawn_path(&self) -> String {
        format!("{}/{}", self.pawns, self.pawn)
    }
}

/// The chess set (see the module docs), its pawn `pawn_width` wide; with
/// its presets when `presets`.
fn chess(presets: bool, pawn_width: f64) -> (Document<MockKernel>, Chess) {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Dark", "expression": "0", "unit": ""},
            {"cmd": "add_parameter", "name": "QueenWidth", "expression": "20 mm"},
            {"cmd": "add_parameter", "name": "HasQueen", "expression": "1", "unit": ""}
        ]),
    );
    let queen = block(&mut doc, 0.0, ValueInput::Name("QueenWidth".into()));
    let king = block(&mut doc, 40.0, num(10.0));
    run(
        &mut doc,
        json!([
            {"cmd": "set_body_appearance", "uid": king.to_string(),
             "expression": "if(Dark > 0; 'paint_black'; 'paint_white')"},
            {"cmd": "suppress_feature", "uid": queen.feature.to_string(),
             "expression": "HasQueen == 0"}
        ]),
    );
    let (_, pawns) = doc
        .create_component(
            Some("Pawns"),
            Transform::translation([0.0, 100.0, 0.0]),
            true,
        )
        .unwrap();
    let (_, pawn) = doc
        .create_component(Some("Pawn"), Transform::translation([10.0, 0.0, 0.0]), true)
        .unwrap();
    block(&mut doc, 0.0, num(pawn_width));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    if presets {
        run(
            &mut doc,
            json!({"cmd": "set_configurations", "configurations": {
                "options": ["Dark", "QueenWidth", "HasQueen"], "closed": false,
                "default": "White",
                "rows": [
                    {"name": "White", "values": {"Dark": "0", "QueenWidth": "20 mm", "HasQueen": "1"}},
                    {"name": "Black", "values": {"Dark": "1", "QueenWidth": "20 mm", "HasQueen": "1"}},
                    {"name": "Tall queen",
                     "values": {"Dark": "0", "QueenWidth": "30 mm", "HasQueen": "1"}},
                    {"name": "No queen",
                     "values": {"Dark": "0", "QueenWidth": "20 mm", "HasQueen": "0"}}]}}),
        );
    }
    (
        doc,
        Chess {
            queen,
            king,
            pawns,
            pawn,
        },
    )
}

/// The chess set written to `chess.mitcad` in a folder of its own.
fn saved(name: &str, presets: bool) -> (PathBuf, Chess) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let (doc, ids) = chess(presets, 10.0);
    std::fs::write(dir.join("chess.mitcad"), doc.to_json()).unwrap();
    (dir, ids)
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// `insert_component` of the chess set's `parts`, in `config` when given.
fn try_insert(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    parts: Value,
    config: Option<&str>,
) -> Result<Value, String> {
    let mut cmd = json!({"cmd": "insert_component", "path": "chess.mitcad", "base": base(dir),
                         "parts": parts});
    if let Some(row) = config {
        cmd["config"] = json!(row);
    }
    command(doc, cmd)
}

fn insert(doc: &mut Document<MockKernel>, dir: &Path, parts: Value, config: Option<&str>) -> Value {
    try_insert(doc, dir, parts.clone(), config)
        .unwrap_or_else(|e| panic!("{parts} in {config:?}: {e}"))
}

fn component(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

/// The rows `link_part_rows` offers for `parts`.
fn rows(doc: &Document<MockKernel>, dir: &Path, parts: Value) -> Value {
    query(
        doc,
        json!({"query": "link_part_rows", "path": "chess.mitcad", "base": base(dir),
               "parts": parts}),
    )["rows"]
        .clone()
}

fn names(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The linked component's bodies: its own and those of the components
/// made for the design's.
fn linked_bodies(doc: &Document<MockKernel>, linked: ComponentUid) -> Vec<BodyUid> {
    let tree = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .and_then(|l| l.tree);
    let made: Vec<ComponentUid> = tree
        .iter()
        .flat_map(|t| t.components.iter().filter(|c| !c.gone).map(|c| c.component))
        .collect();
    std::iter::once(linked)
        .chain(made)
        .flat_map(|c| doc.component_bodies(c))
        .collect()
}

/// The linked component's own bodies: the root bodies chosen.
fn root_bodies(doc: &Document<MockKernel>, linked: ComponentUid) -> Vec<BodyUid> {
    doc.component_bodies(linked)
}

fn look(doc: &Document<MockKernel>, body: BodyUid) -> String {
    doc.body_look(body, None).unwrap_or_default().to_owned()
}

/// The occurrence made in this design for the design's occurrence
/// `source`.
fn made_occurrence(
    doc: &Document<MockKernel>,
    linked: ComponentUid,
    source: OccurrenceUid,
) -> OccurrenceUid {
    let tree = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .and_then(|l| l.tree)
        .expect("linked with its components");
    tree.occurrences
        .iter()
        .find(|o| o.source == source && !o.gone)
        .unwrap_or_else(|| panic!("no occurrence for {source} in {tree:?}"))
        .occurrence
}

/// The row a linked component's chosen parts are read in.
fn linked_row(doc: &Document<MockKernel>, linked: ComponentUid) -> Option<String> {
    doc.assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .and_then(|l| l.tree)
        .and_then(|t| t.options)
        .and_then(|o| o.config)
}

#[test]
fn the_rows_offered_are_the_default_and_those_that_change_a_ticked_part() {
    let (dir, ids) = saved("3958-rows", true);
    let doc = Document::new(MockKernel::default());
    // The king: Black changes it; Tall queen and No queen change only the
    // queen.
    let king = rows(&doc, &dir, json!({"bodies": [ids.king.to_string()]}));
    assert_eq!(names(&king), ["White", "Black"], "{king}");
    assert_eq!(king[0]["default"], json!(true), "{king}");
    assert_eq!(king[0]["affected"], json!([]), "{king}");
    assert_eq!(king[1]["default"], json!(false), "{king}");
    assert_eq!(king[1]["affected"].as_array().unwrap().len(), 1, "{king}");
    assert_eq!(king[1]["removed"], json!([]), "{king}");
    // The queen: wider in one, left out in another.
    let queen = rows(&doc, &dir, json!({"bodies": [ids.queen.to_string()]}));
    assert_eq!(
        names(&queen),
        ["White", "Tall queen", "No queen"],
        "{queen}"
    );
    assert_eq!(queen[1]["removed"], json!([]), "{queen}");
    assert_eq!(queen[2]["removed"].as_array().unwrap().len(), 1, "{queen}");
    // The pawn: no preset changes it, the default stays offered.
    let pawn = rows(&doc, &dir, json!({"occurrences": [ids.pawn_path()]}));
    assert_eq!(names(&pawn), ["White"], "{pawn}");
    // The king with the pawn: Black, which changes one of them.
    let both = rows(
        &doc,
        &dir,
        json!({"bodies": [ids.king.to_string()], "occurrences": [ids.pawn_path()]}),
    );
    assert_eq!(names(&both), ["White", "Black"], "{both}");
    assert_eq!(both[1]["affected"].as_array().unwrap().len(), 1, "{both}");

    // A design without rows offers none.
    let (plain, plain_ids) = saved("3958-rows-plain", false);
    let none = rows(
        &doc,
        &plain,
        json!({"bodies": [plain_ids.king.to_string()]}),
    );
    assert_eq!(none, json!([]));
}

#[test]
fn the_king_alone_comes_in_each_preset_and_with_the_pawn_nothing_else() {
    let (dir, ids) = saved("3958-king", true);
    let mut doc = Document::new(MockKernel::default());
    let king = json!({"bodies": [ids.king.to_string()]});
    let white = insert(&mut doc, &dir, king.clone(), Some("White"));
    let black = insert(&mut doc, &dir, king.clone(), Some("Black"));
    let (white, black) = (component(&white), component(&black));
    assert_ne!(white, black, "each preset makes a component of its own");
    for linked in [white, black] {
        assert_eq!(linked_bodies(&doc, linked).len(), 1, "only the king");
    }
    assert!(look(&doc, root_bodies(&doc, white)[0]).contains("white"));
    assert!(look(&doc, root_bodies(&doc, black)[0]).contains("black"));
    assert_eq!(linked_row(&doc, black).as_deref(), Some("Black"));

    // The king and the pawn in Black: both, the pawn as the design has it.
    let mixed = insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.king.to_string()], "occurrences": [ids.pawn_path()]}),
        Some("Black"),
    );
    assert_eq!(
        mixed["parts"]["bodies"],
        json!([ids.king.to_string()]),
        "{mixed}"
    );
    let mixed = component(&mixed);
    let bodies = linked_bodies(&doc, mixed);
    assert_eq!(
        bodies.len(),
        2,
        "the king and the pawn, no queen: {bodies:?}"
    );
    let king_body = root_bodies(&doc, mixed)[0];
    assert!(look(&doc, king_body).contains("black"));
    let pawn_body = bodies.iter().find(|b| **b != king_body).copied().unwrap();
    assert!(!look(&doc, pawn_body).contains("black"));
    made_occurrence(&doc, mixed, ids.pawn);

    // The same king in Black again, and the whole design in Black: each a
    // component of its own, none sharing another subset's.
    let again = component(&insert(&mut doc, &dir, king, Some("Black")));
    assert!(![white, black, mixed].contains(&again));
    let whole = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "chess.mitcad", "base": base(&dir),
               "config": "Black"}),
    );
    let whole = component(&whole);
    assert!(![white, black, mixed, again].contains(&whole));
    assert_eq!(linked_bodies(&doc, whole).len(), 3, "the whole design");
    assert_eq!(linked_bodies(&doc, black).len(), 1, "the king's link holds");

    // Undo takes the last insert back.
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().component(whole).is_none());
}

#[test]
fn ids_stay_through_edit_options_choose_linked_parts_update_link_and_reopening() {
    let (dir, ids) = saved("3958-ids", true);
    let mut doc = Document::new(MockKernel::default());
    let reply = insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.king.to_string()], "occurrences": [ids.pawn_path()]}),
        Some("White"),
    );
    let linked = component(&reply);
    let king = root_bodies(&doc, linked);
    assert_eq!(king.len(), 1, "{reply}");
    let king = king[0];
    let pawn = made_occurrence(&doc, linked, ids.pawn);
    assert!(look(&doc, king).contains("white"));

    // Edit Options: No queen leaves the queen out before the king, which
    // keeps its id; Black makes it black.
    for row in ["No queen", "Black"] {
        run(
            &mut doc,
            json!({"cmd": "set_component_parameters", "component": linked.to_string(),
                   "config": row}),
        );
        assert_eq!(root_bodies(&doc, linked), [king], "in {row}");
        assert_eq!(made_occurrence(&doc, linked, ids.pawn), pawn, "in {row}");
        assert_eq!(linked_row(&doc, linked).as_deref(), Some(row));
    }
    assert!(look(&doc, king).contains("black"));
    let listed = query(
        &doc,
        json!({"query": "link_parts", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(listed["config"], json!("Black"), "{listed}");
    // Undo: back in No queen, the king white again.
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("No queen"));
    assert!(look(&doc, king).contains("white"));
    run(&mut doc, json!({"cmd": "redo"}));
    assert!(look(&doc, king).contains("black"));

    // Choose Linked Parts: the queen added, read in Black too; the king
    // and the pawn keep their ids.
    let set = run(
        &mut doc,
        json!({"cmd": "set_link_parts", "component": linked.to_string(), "base": base(&dir),
               "parts": {"bodies": [ids.king.to_string(), ids.queen.to_string()],
                         "occurrences": [ids.pawn_path()]}}),
    );
    assert_eq!(set["changed"], json!(true), "{set}");
    let roots = root_bodies(&doc, linked);
    assert_eq!(roots.len(), 2, "{set}");
    assert!(roots.contains(&king), "{roots:?}");
    assert_eq!(made_occurrence(&doc, linked, ids.pawn), pawn);
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("Black"));
    assert!(look(&doc, king).contains("black"));
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(root_bodies(&doc, linked), [king]);

    // The file changed (a wider pawn): Update Link reads it in Black, the
    // ids stay.
    let (changed, _) = chess(true, 12.0);
    std::fs::write(dir.join("chess.mitcad"), changed.to_json()).unwrap();
    let done = doc.update_link(Some(linked), Some(&dir)).unwrap();
    assert!(done.updated.contains(&linked), "{:?}", done.messages);
    assert_eq!(root_bodies(&doc, linked), [king]);
    assert_eq!(made_occurrence(&doc, linked, ids.pawn), pawn);
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("Black"));
    assert!(look(&doc, king).contains("black"));

    // Saved and opened again: the parts, the preset and the ids.
    let path = dir.join("holder.mitcad");
    let text = doc.to_json();
    std::fs::write(&path, &text).unwrap();
    let mut opened = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    // Opening reads the design; the recompute gives its bodies.
    opened.recompute();
    assert_eq!(
        root_bodies(&opened, linked),
        [king],
        "the linked bodies' feature after reopening: {:?}; before: {:?}",
        opened.status(king.feature),
        doc.status(king.feature)
    );
    assert_eq!(made_occurrence(&opened, linked, ids.pawn), pawn);
    assert_eq!(linked_row(&opened, linked).as_deref(), Some("Black"));
    let parts = opened
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .and_then(|l| l.parts)
        .unwrap();
    assert_eq!(parts.len(), 2, "{parts:?}");
}

#[test]
fn a_preset_that_leaves_a_chosen_part_out_and_an_unknown_row_are_refused() {
    let (dir, ids) = saved("3958-refused", true);
    let mut doc = Document::new(MockKernel::default());
    let refused = try_insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.queen.to_string()]}),
        Some("No queen"),
    )
    .unwrap_err();
    assert!(
        refused.contains("is not in chess.mitcad in the preset No queen"),
        "{refused}"
    );
    let refused = try_insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.king.to_string()]}),
        Some("Purple"),
    )
    .unwrap_err();
    assert!(refused.contains("has no configuration Purple"), "{refused}");
    assert!(doc.assembly().components.iter().all(|c| c.link.is_none()));

    // Edit Options to an unknown row: refused, the link as it was.
    let linked = component(&insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.king.to_string()]}),
        Some("Black"),
    ));
    let refused = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "config": "Purple"}),
    )
    .unwrap_err();
    assert!(refused.contains("Purple"), "{refused}");
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("Black"));
}

#[test]
fn only_these_rows_offer_their_rows_for_the_parts_they_change() {
    let dir = mitcad_model::testing::unique_temp_dir("3958-closed");
    let mut source = Document::new(MockKernel::default());
    run(
        &mut source,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "10 mm"}),
    );
    let sized = block(&mut source, 0.0, ValueInput::Name("Width".into()));
    let fixed = block(&mut source, 50.0, num(10.0));
    run(
        &mut source,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width"], "closed": true, "default": "Small",
            "rows": [{"name": "Small", "values": {"Width": "10 mm"}},
                     {"name": "Large", "values": {"Width": "20 mm"}}]}}),
    );
    std::fs::write(dir.join("chess.mitcad"), source.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let listed = query(
        &doc,
        json!({"query": "link_parts", "path": "chess.mitcad", "base": base(&dir)}),
    );
    assert_eq!(listed["closed"], json!(true), "{listed}");
    let changed = rows(&doc, &dir, json!({"bodies": [sized.to_string()]}));
    assert_eq!(names(&changed), ["Small", "Large"], "{changed}");
    let unchanged = rows(&doc, &dir, json!({"bodies": [fixed.to_string()]}));
    assert_eq!(names(&unchanged), ["Small"], "{unchanged}");
    let linked = component(&insert(
        &mut doc,
        &dir,
        json!({"bodies": [sized.to_string()]}),
        Some("Large"),
    ));
    assert_eq!(linked_bodies(&doc, linked).len(), 1);
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("Large"));
}

#[test]
fn the_copy_into_the_project_links_the_parts_in_their_preset() {
    let (outside, ids) = saved("3958-outside", true);
    let dir = mitcad_model::testing::unique_temp_dir("3958-project");
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    let file = outside.join("chess.mitcad");
    let mut doc = Document::new(MockKernel::default());
    // The rows the dialog offers: from the file outside, nothing copied.
    let offered = query(
        &doc,
        json!({"query": "link_part_rows", "path": file.to_string_lossy(),
               "base": base(&designs), "parts": {"bodies": [ids.king.to_string()]}}),
    );
    assert_eq!(names(&offered["rows"]), ["White", "Black"], "{offered}");
    assert!(!project.join("parts").exists());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": file.to_string_lossy(),
               "base": base(&designs), "copy_into_project": true, "config": "Black",
               "parts": {"bodies": [ids.king.to_string()]}}),
    );
    let copy = project.join("parts").join("chess.mitcad");
    assert_eq!(
        reply["copied"],
        json!([{"from": file.to_string_lossy(), "to": copy.to_string_lossy()}]),
        "{reply}"
    );
    let linked = component(&reply);
    let link = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .unwrap();
    assert_eq!(link.path, "../parts/chess.mitcad");
    assert_eq!(linked_row(&doc, linked).as_deref(), Some("Black"));
    let bodies = linked_bodies(&doc, linked);
    assert_eq!(bodies.len(), 1, "{reply}");
    assert!(look(&doc, bodies[0]).contains("black"));
}

#[test]
fn chosen_parts_of_a_design_without_rows_are_linked_as_before() {
    let (dir, ids) = saved("3958-plain", false);
    let mut doc = Document::new(MockKernel::default());
    let reply = insert(
        &mut doc,
        &dir,
        json!({"bodies": [ids.king.to_string()]}),
        None,
    );
    let linked = component(&reply);
    let link = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .unwrap();
    // A plain link of chosen parts: no tree, no options.
    assert!(link.tree.is_none(), "{link:?}");
    assert_eq!(link.parts.map(|p| p.len()), Some(1));
    assert_eq!(doc.component_bodies(linked).len(), 1);
    let listed = query(
        &doc,
        json!({"query": "link_parts", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(listed["config"], Value::Null, "{listed}");
}

/// The rows `reads` offers for `parts`, as the `link_part_rows` query
/// writes them.
fn rows_read(reads: &mitcad_model::LinkPartReads, parts: &Value) -> Value {
    let input: mitcad_model::LinkPartsInput = serde_json::from_value(parts.clone()).unwrap();
    let rows: Vec<Value> = reads
        .rows_for(&input)
        .unwrap_or_else(|e| panic!("{parts}: {e}"))
        .iter()
        .map(|row| {
            json!({"name": row.name, "default": row.default, "affected": row.affected,
                   "removed": row.removed, "hidden": row.hidden})
        })
        .collect();
    Value::Array(rows)
}

/// mitcad#4336: the rows are read once per file (every row, for any
/// parts), and the rows for some ticked parts are a comparison of what was
/// read, nested ones too, which the `link_part_rows` query writes (the
/// rows of the king, the queen and the pawn by the query:
/// `the_rows_offered_are_the_default_and_those_that_change_a_ticked_part`);
/// asked again, the reads kept are used, and a changed file or document is
/// read again.
#[test]
fn the_rows_read_once_give_every_ticks_rows_as_the_query_does() {
    let (dir, ids) = saved("4336-reads", true);
    let mut doc = Document::new(MockKernel::default());
    let reads = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    assert_eq!(reads.file(), "chess.mitcad");
    assert_eq!(
        reads.row_names(),
        ["White", "Black", "Tall queen", "No queen"]
    );
    let king = json!({"bodies": [ids.king.to_string()]});
    let pawn = json!({"occurrences": [ids.pawn_path()]});
    // The king with the queen: Black and both queen rows; the query
    // writes the same.
    let ticked = json!({"bodies": [ids.king.to_string(), ids.queen.to_string()]});
    let royals = rows_read(&reads, &ticked);
    assert_eq!(rows(&doc, &dir, ticked), royals);
    assert_eq!(
        names(&royals),
        ["White", "Black", "Tall queen", "No queen"],
        "{royals}"
    );
    assert_eq!(
        royals[3]["removed"].as_array().unwrap().len(),
        1,
        "{royals}"
    );
    // The Pawns: no preset changes the pawn in it.
    let pawns = rows_read(&reads, &json!({"occurrences": [ids.pawns.to_string()]}));
    assert_eq!(names(&pawns), ["White"], "{pawns}");
    // The pawn inside its ticked Pawns lies in the pawn, so Pawns brings
    // nothing of its own.
    let nested = rows_read(
        &reads,
        &json!({"occurrences": [ids.pawns.to_string(), ids.pawn_path()]}),
    );
    assert_eq!(names(&nested), ["White"], "{nested}");
    assert_eq!(nested[0]["hidden"].as_array().unwrap().len(), 1, "{nested}");
    assert_eq!(nested[0]["affected"], json!([]), "{nested}");
    // Every part: every row.
    let all = rows_read(
        &reads,
        &json!({"bodies": [ids.king.to_string(), ids.queen.to_string()],
                "occurrences": [ids.pawns.to_string(), ids.pawn_path()]}),
    );
    assert_eq!(
        names(&all),
        ["White", "Black", "Tall queen", "No queen"],
        "{all}"
    );
    // Refused in words as before: no parts, a part the design lacks.
    let none = mitcad_model::LinkPartsInput::default();
    let refused = reads.rows_for(&none).unwrap_err().to_string();
    assert!(refused.contains("at least one"), "{refused}");
    let lacking = mitcad_model::LinkPartsInput {
        occurrences: vec!["O999".into()],
        bodies: Vec::new(),
    };
    let refused = reads.rows_for(&lacking).unwrap_err().to_string();
    assert!(refused.contains("no occurrence O999"), "{refused}");

    // Asked again: what was read is kept, nothing read again.
    let again = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&reads, &again));

    // The file changed: read again, and its rows follow it (the pawn wider
    // in no row still: only White for it; a design without rows: none).
    let (wider, _) = chess(true, 12.0);
    std::fs::write(dir.join("chess.mitcad"), wider.to_json()).unwrap();
    let changed = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&reads, &changed));
    assert_eq!(names(&rows_read(&changed, &pawn)), ["White"]);
    let (plain, _) = chess(false, 10.0);
    std::fs::write(dir.join("chess.mitcad"), plain.to_json()).unwrap();
    let plain_reads = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    assert!(plain_reads.row_names().is_empty());
    assert_eq!(rows_read(&plain_reads, &king), json!([]));
    assert_eq!(rows(&doc, &dir, king.clone()), json!([]));

    // The document changed (its parameters work out a row's values): read
    // again.
    let (chess_again, _) = chess(true, 10.0);
    std::fs::write(dir.join("chess.mitcad"), chess_again.to_json()).unwrap();
    let before = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Spare", "expression": "1", "unit": ""}),
    );
    let after = doc.link_part_reads("chess.mitcad", Some(&dir)).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&before, &after));
    assert_eq!(rows_read(&after, &king), rows_read(&before, &king));
}
