// SPDX-License-Identifier: MIT
//! The drafting view (mitcad#4737): `drafting_view` gives a window of a
//! space as tiles by chunk token, leaving out the tiles the asker holds,
//! so that an edit sends again only its chunk's; dashes follow `$LTSCALE`
//! and, in a model space viewport, `$PSLTSCALE` on and off; a sheet's own
//! items are left to the sheet.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn refusal(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} answered {answer}"),
        Err(e) => e.to_string(),
    }
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// How many polylines the answer's tiles draw.
fn line_count(answer: &Value) -> usize {
    answer["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap().iter())
        .map(|g| g.get("lines").and_then(Value::as_array).map_or(0, Vec::len))
        .sum()
}

fn tokens(answer: &Value) -> Vec<Value> {
    answer["chunks"].as_array().unwrap().clone()
}

/// 3000 lines, a column of a hundred lines 10 apart each 10 wide.
fn many_lines(doc: &mut Document<MockKernel>) {
    let entities: Vec<Value> = (0..3000)
        .map(|i| {
            let x = f64::from(i % 100) * 10.0;
            let y = f64::from(i / 100) * 10.0;
            json!({"type": "LINE", "start": [x, y], "end": [x + 5.0, y]})
        })
        .collect();
    command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": entities}),
    );
}

#[test]
fn an_edit_sends_again_only_its_chunks_tile() {
    let mut doc = drawing();
    many_lines(&mut doc);
    let ask = |known: Vec<Value>| {
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-10, -10], [1000, 300]], "pixel": 0.5, "known": known})
    };
    let first = query(&doc, ask(Vec::new()));
    let chunks = tokens(&first);
    assert!(chunks.len() >= 3, "{}", first["chunks"]);
    assert_eq!(first["tiles"].as_array().unwrap().len(), chunks.len());
    assert_eq!(first["shown"], 3000);
    assert_eq!(line_count(&first), 3000);
    assert_eq!(first["units"]["unit"], "millimeters", "{}", first["units"]);

    // Every tile held: none sent again.
    let again = query(&doc, ask(chunks.clone()));
    assert_eq!(again["tiles"], json!([]));
    assert_eq!(tokens(&again), chunks);

    // One line moved: its chunk's tile alone.
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [2.5, 0.0], "tolerance": 0.1}),
    );
    let mut line = picked["entity"].clone();
    line["end"] = json!([5.0, 3.0]);
    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [line]}),
    );
    let edited = query(&doc, ask(chunks.clone()));
    let tiles = edited["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 1, "{}", edited["chunks"]);
    assert!(!chunks.contains(&tiles[0]["token"]));
    assert_eq!(tokens(&edited).len(), chunks.len());
    assert_eq!(edited["style"], first["style"]);
}

#[test]
fn a_window_sends_only_what_it_shows() {
    let mut doc = drawing();
    many_lines(&mut doc);
    let small = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-1, -1], [25, 25]], "pixel": 0.05}),
    );
    // Three columns of three rows.
    assert_eq!(small["shown"], 9, "{small}");
    assert_eq!(line_count(&small), 9);
    assert_eq!(small["extents"]["min"], json!([0.0, 0.0]));
    // Seen from far away, lines shorter than a pixel are left out.
    let far = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-10, -10], [1000, 300]], "pixel": 20.0}),
    );
    assert_eq!(far["shown"], 0, "{}", far["shown"]);
    assert_eq!(far["culled"], 3000);
}

#[test]
fn the_view_refuses_what_it_cannot_draw() {
    let doc = drawing();
    let e = refusal(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[0, 0], [1, 1]], "pixel": 0}),
    );
    assert!(e.contains("pixel"), "{e}");
    let e = refusal(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "view": 1, "pixel": 1}),
    );
    assert!(e.contains("sheet"), "{e}");
    let e = refusal(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "pixel": 1}),
    );
    assert!(e.contains("window"), "{e}");
}

/// A sheet's own line is its item, which the sheet draws; a point is the
/// view's.
#[test]
fn a_sheets_own_items_are_left_to_the_sheet() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [10, 10], "end": [100, 10]},
            {"type": "POINT", "at": [50, 50]}
        ]}),
    );
    let paper = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [420, 297]], "pixel": 0.2}),
    );
    let drawn: u64 = paper["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["entities"].as_u64().unwrap())
        .sum();
    assert_eq!(drawn, 1, "{paper}");
    assert_eq!(line_count(&paper), 0, "{paper}");
}

/// A drawing of one dashed line 254 long (DASHED: 12.7 on, 6.35 off) at
/// `$LTSCALE` 2, `$PSLTSCALE` on or off, with a model space viewport at
/// 1:2 on its sheet.
fn dashed(psltscale: bool) -> Document<MockKernel> {
    let flag = i32::from(psltscale);
    let text = dxf(&format!(
        "0|SECTION|2|HEADER|9|$LTSCALE|40|2|9|$PSLTSCALE|70|{flag}|0|ENDSEC
         0|SECTION|2|TABLES|0|TABLE|2|LTYPE
         0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
         0|LTYPE|5|17|2|DASHED|70|0|3|Dashed|72|65|73|2|40|19.05|49|12.7|74|0|49|-6.35|74|0
         0|ENDTAB|0|TABLE|2|LAYER
         0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|20|8|0|6|DASHED|10|0|20|0|11|254|21|0
         0|ENDSEC|0|EOF"
    ));
    let dir = unique_temp_dir("drafting-view-4737");
    let path = dir.join("dashed.dxf");
    std::fs::write(&path, text).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-10.0, -20.0], "max": [270.0, 20.0]},
                           "scale": 0.5},
               "at": [200, 150]}),
    );
    doc
}

fn viewport_id(doc: &Document<MockKernel>) -> Value {
    let drawn = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    drawn["sheets"][0]["views"][0]["id"].clone()
}

/// The model space at `$LTSCALE` 2: the period 38.1, six whole and a dash.
/// In the viewport at 1:2 with `$PSLTSCALE` the dashes are twice as long
/// again (their paper length): three whole and a dash; without it, as in
/// the model space.
#[test]
fn dashes_follow_ltscale_and_psltscale() {
    for (psltscale, in_viewport) in [(true, 4), (false, 7)] {
        let doc = dashed(psltscale);
        let model = query(
            &doc,
            json!({"query": "drafting_view", "drawing": "D1",
                   "window": [[-10, -10], [264, 10]], "pixel": 0.01}),
        );
        assert_eq!(line_count(&model), 7, "{model}");
        let view = viewport_id(&doc);
        let viewport = query(
            &doc,
            json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": view,
                   "pixel": 0.01}),
        );
        assert_eq!(
            line_count(&viewport),
            in_viewport,
            "PSLTSCALE {psltscale}: {viewport}"
        );
        // Where its window lies on the sheet.
        assert_eq!(viewport["viewport"]["place"], json!([200.0, 150.0]));
        assert_eq!(viewport["viewport"]["middle"], json!([130.0, 0.0]));
        assert_eq!(viewport["viewport"]["scale"], json!(0.5));
    }
}

/// With `drafting_drawn` a viewport's group comes without its lines, and
/// an edit of the model space leaves the sheet's answer as it was: the
/// application draws the model space from `drafting_view`.
#[test]
fn a_sheet_drawn_with_drafting_tiles_does_not_change_with_the_model_space() {
    let mut doc = dashed(true);
    let ask = json!({"query": "drawing", "drawing": "D1", "drafting_drawn": true});
    let before = query(&doc, ask.clone());
    let view = &before["sheets"][0]["views"][0];
    let group = before["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == view["group"])
        .unwrap_or_else(|| panic!("no group {}", view["group"]))
        .clone();
    assert_eq!(group["items"], json!([]), "{group}");
    assert_eq!(group["drafting"], true);
    // Without it, the lines are there.
    let plain = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let lines = plain["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == view["group"])
        .map_or(0, |g| g["items"].as_array().unwrap().len());
    assert!(lines > 0, "{plain}");
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 5], "end": [200, 5]}
        ]}),
    );
    let after = query(&doc, ask);
    assert_eq!(after["sheets"][0], before["sheets"][0]);
}
