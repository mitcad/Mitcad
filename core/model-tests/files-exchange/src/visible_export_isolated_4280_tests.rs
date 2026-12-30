// SPDX-License-Identifier: MIT
//! Export of the visible bodies with Isolate on (mitcad#4280, GitHub
//! mitcad/Mitcad#1437), with the mock kernel: `export`'s `visible` writes
//! only what the view shows, visible and, while something is isolated, in
//! the isolation (a body isolated at one placement, an occurrence isolated,
//! a body of the root isolated), each at the placements the isolation
//! shows; nothing isolated writes every visible body as before; without
//! `visible` the isolation changes nothing; an isolation that leaves
//! nothing shown is refused. The `instances` query's `shown` lists the same
//! placements, which File › Export counts as Visible bodies (n).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::*;
use mitcad_model::test_support::block;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

/// Body1 (a 60 x 40 x 20 block) in a component placed twice, Body1:1 (O1)
/// and its copy 50 mm up, Body1:2 (O2), as the reported guide wheel's body
/// in its occurrence; Part in the root. Returns the design and the two
/// bodies' uids (Body1, Part).
fn design() -> (Document<MockKernel>, String, String) {
    let mut b = block();
    let body1 = b.body.to_string();
    b.doc.components_from_bodies(&[b.body]).unwrap();
    command(
        &mut b.doc,
        json!({"cmd": "copy_occurrence", "occurrence": "O1", "transform": {"translation": [0, 0, 50]}}),
    )
    .unwrap();
    b.doc
        .add_base_feature(BaseInput::new(vec![ImportBody {
            name: Some("Part".to_owned()),
            color: None,
            shape: MockShape::imported("part", 6),
            face_colors: Vec::new(),
        }]))
        .unwrap();
    let part = b
        .doc
        .bodies()
        .into_iter()
        .find(|body| body.name == "Part")
        .unwrap()
        .uid
        .to_string();
    (b.doc, body1, part)
}

fn isolate(doc: &mut Document<MockKernel>, items: Value) {
    command(doc, json!({"cmd": "set_isolation", "items": items})).unwrap();
}

/// The placements of each body the kernel wrote last, by name.
fn last_placements(doc: &Document<MockKernel>) -> Vec<Vec<String>> {
    doc.kernel()
        .written_placements
        .borrow()
        .last()
        .cloned()
        .unwrap()
        .iter()
        .map(|placements| placements.iter().map(|p| p.name.clone()).collect())
        .collect()
}

/// The `instances` query's `shown` placements: (body, occurrence path).
fn shown(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    query(doc, json!({"query": "instances", "shown": true}))
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["body"].as_str().unwrap().to_owned(),
                i["occurrence"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_body_isolated_at_one_placement_is_written_there_alone() {
    let (mut doc, body1, part) = design();
    isolate(&mut doc, json!([{"body": body1, "occurrence": "O2"}]));
    // The reported case: the visible bodies were every body with a
    // visible placement, Isolate not asked.
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": "visible.obj", "visible": true}),
    )
    .unwrap();
    assert_eq!(result["bodies"], json!([body1]));
    assert_eq!(last_placements(&doc), [vec!["Body1:2"]]);
    assert_eq!(shown(&doc), [(body1.clone(), "Body1:2".to_owned())]);
    // STL and 3MF, the files File › Export's Visible bodies writes.
    let dir = mitcad_model::testing::unique_temp_dir("visible-4280-body");
    for name in ["visible.stl", "visible.3mf"] {
        let path = dir.join(name).to_str().unwrap().to_owned();
        let result = command(
            &mut doc,
            json!({"cmd": "export", "path": path, "visible": true}),
        )
        .unwrap();
        assert_eq!(result["bodies"], json!([body1]), "{name}");
    }
    let model = mitcad_3mf::read(&std::fs::read(dir.join("visible.3mf")).unwrap()).unwrap();
    let names: Vec<_> = model.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Body1"]);
    mitcad_model::testing::remove_temp(&dir);
    // All bodies (no `visible`) still writes the isolated-out ones, at
    // every placement.
    let result = command(&mut doc, json!({"cmd": "export", "path": "all.obj"})).unwrap();
    assert_eq!(result["bodies"], json!([body1, part]));
    assert_eq!(
        last_placements(&doc),
        [vec!["Body1:1", "Body1:2"], vec![""]]
    );
}

#[test]
fn a_root_body_isolated_leaves_the_components_out() {
    let (mut doc, _, part) = design();
    isolate(&mut doc, json!([{"body": part}]));
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": "visible.obj", "visible": true}),
    )
    .unwrap();
    assert_eq!(result["bodies"], json!([part]));
    assert_eq!(shown(&doc), [(part.clone(), String::new())]);
}
