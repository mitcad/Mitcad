// SPDX-License-Identifier: MIT
//! Annotation scaling of 2D drafting (mitcad#4901): a DXF file's
//! annotative text with its scales read from its context data; two model
//! space viewports, at 1:50 and 1:5, each showing the text's
//! representation at its scale, the same size on the paper;
//! `drafting_annotation_scale`, `drafting_scale_list`,
//! `drafting_object_scales` and the `drafting_scales` query, and the
//! established commands on the command line.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} answered {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A text 125 high at the origin, annotative at 1:50 (its default) and
/// 1:5 (moved by 5, -3), with the file's scale list of those two.
const ANNOTATIVE: &str = "
    0|SECTION|2|HEADER|9|$CANNOSCALE|2|1:50|0|ENDSEC
    0|SECTION|2|ENTITIES
    0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|0|40|125|1|NOTE
    1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
    0|ENDSEC
    0|SECTION|2|OBJECTS
    0|DICTIONARY|5|40|330|0|3|A0|350|30|3|A1|350|31
    0|DICTIONARY|5|21|330|20|3|AcDbContextDataManager|360|22
    0|DICTIONARY|5|22|330|21|3|ACDB_ANNOTATIONSCALES|360|23
    0|DICTIONARY|5|23|330|22|3|*A1|360|24|3|*A2|360|25
    0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
    100|AcDbAnnotScaleObjectContextData|340|30|70|0|50|0|10|0|20|0|30|0|11|0|21|0|31|0
    0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|25|330|23|100|AcDbObjectContextData|70|4|290|0
    100|AcDbAnnotScaleObjectContextData|340|31|70|0|50|0|10|5|20|-3|30|0|11|0|21|0|31|0
    0|SCALE|5|30|330|40|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
    0|SCALE|5|31|330|40|100|AcDbScale|70|0|300|1:5|140|1|141|5|290|0
    0|ENDSEC
    0|EOF";

/// The file read as drawing D1, with two model space viewports of the
/// text on its sheet: at 1:50 and at 1:5.
fn annotated() -> Document<MockKernel> {
    let dir = unique_temp_dir("drafting-annotation-4901");
    let path = dir.join("annotative.dxf");
    std::fs::write(&path, dxf(ANNOTATIVE)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    for (scale, at) in [(0.02, [100, 150]), (0.2, [300, 150])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "subject": {"type": "model_space",
                               "window": {"min": [-100.0, -100.0], "max": [700.0, 200.0]},
                               "scale": scale},
                   "at": at}),
        );
    }
    doc
}

fn viewport_ids(doc: &Document<MockKernel>) -> Vec<Value> {
    let drawn = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    drawn["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].clone())
        .collect()
}

/// The texts an answer of `drafting_view` draws: where and how high.
fn texts(answer: &Value) -> Vec<(Value, f64)> {
    answer["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap().iter())
        .flat_map(|g| {
            g.get("texts")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .map(|t| (t["at"].clone(), t["height"].as_f64().unwrap()))
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * b.abs().max(1.0)
}

/// The scale names of `drafting_scales`.
fn scale_names(answer: &Value) -> Vec<String> {
    answer["scales"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn viewports_of_two_scales_show_the_text_at_the_same_paper_size() {
    let doc = annotated();
    let views = viewport_ids(&doc);
    assert_eq!(views.len(), 2);
    for (view, scale, height) in [(&views[0], 0.02, 125.0), (&views[1], 0.2, 12.5)] {
        let answer = query(
            &doc,
            json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": view,
                   "pixel": 0.01}),
        );
        let drawn = texts(&answer);
        assert_eq!(drawn.len(), 1, "{answer}");
        assert!(near(drawn[0].1, height), "{scale}: {}", drawn[0].1);
        // 2.5 on the paper in both.
        assert!(near(drawn[0].1 * scale, 2.5), "{scale}: {}", drawn[0].1);
    }
    // The model space's own view: the current scale's, 1:50.
    let model = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-100, -100], [700, 200]], "pixel": 0.01}),
    );
    let drawn = texts(&model);
    assert_eq!(drawn.len(), 1, "{model}");
    assert!(near(drawn[0].1, 125.0), "{}", drawn[0].1);
}

#[test]
fn the_scales_are_read_from_the_file_and_edited_by_commands() {
    let mut doc = annotated();
    let scales = query(&doc, json!({"query": "drafting_scales", "drawing": "D1"}));
    assert_eq!(scale_names(&scales), ["1:50", "1:5"], "{scales}");
    assert_eq!(scales["current"]["name"], "1:50");
    assert_eq!(scales["current"]["factor"], 50.0);
    assert_eq!(scales["own_list"], true);

    // The text's scales, one by one.
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [0.0, 0.0], "tolerance": 1}),
    );
    let reps = picked["entity"]["annotative"]["scales"].clone();
    assert_eq!(reps[0]["name"], "1:50", "{picked}");
    assert_eq!(reps[1]["name"], "1:5");
    assert_eq!(reps[1]["offset"], json!([5.0, -3.0]));

    // 1:10 added to the list, then to the text.
    let list = command(
        &mut doc,
        json!({"cmd": "drafting_scale_list", "drawing": "D1", "add": ["1:10"]}),
    );
    assert_eq!(scale_names(&list), ["1:50", "1:5", "1:10"]);
    let edit = command(
        &mut doc,
        json!({"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["20"],
               "add": ["1:10"]}),
    );
    assert_eq!(edit["changed"], 1, "{edit}");
    assert_eq!(
        edit["entities"][0]["scales"],
        json!(["1:50", "1:5", "1:10"])
    );
    // A scale the list lacks is refused, so is the current one's removal.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["20"],
               "add": ["1:7"]}),
    );
    assert!(e.contains("1:7"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_scale_list", "drawing": "D1", "remove": ["1:50"]}),
    );
    assert!(e.contains("current"), "{e}");

    // The current scale 1:10: the model space's view shows that
    // representation, 25 high.
    let current = command(
        &mut doc,
        json!({"cmd": "drafting_annotation_scale", "drawing": "D1", "scale": "1:10"}),
    );
    assert_eq!(current["current"]["name"], "1:10");
    let model = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-100, -100], [700, 200]], "pixel": 0.01}),
    );
    let drawn = texts(&model);
    assert!(near(drawn[0].1, 25.0), "{model}");

    // Not annotative any more: its default representation stays.
    let edit = command(
        &mut doc,
        json!({"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["20"],
               "annotative": false}),
    );
    assert_eq!(edit["entities"][0]["annotative"], false, "{edit}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["20"]}),
    );
    assert!(e.contains("nothing"), "{e}");
}

/// Types a text on the command line of D1's model space.
fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

#[test]
fn the_established_commands_run_on_the_command_line() {
    let mut doc = annotated();
    typed(&mut doc, "cannoscale");
    typed(&mut doc, "1:5");
    let scales = query(&doc, json!({"query": "drafting_scales", "drawing": "D1"}));
    assert_eq!(scales["current"]["name"], "1:5", "{scales}");
    // Remove Current Scale on the text: 1:5 goes, 1:50 stays.
    typed(&mut doc, "aiobjectscaleremove");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": ["20"]}}),
    );
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [0.0, 0.0], "tolerance": 1}),
    );
    let reps = picked["entity"]["annotative"]["scales"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(reps.len(), 1, "{picked}");
    assert_eq!(reps[0]["name"], "1:50");
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    let ids: Vec<&str> = commands["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["id"].as_str())
        .collect();
    for id in [
        "cannoscale",
        "objectscale",
        "aiobjectscaleadd",
        "aiobjectscaleremove",
        "annoreset",
        "scalelistedit",
    ] {
        assert!(ids.contains(&id), "{id}: {commands}");
    }
}
