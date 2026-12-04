// SPDX-License-Identifier: MIT
//! Export of the visible bodies (mitcad#3191), with the mock kernel: the
//! `export` command's `visible` writes only the bodies the design shows
//! (their own light bulbs and every occurrence on their paths), as File ›
//! Export's Visible bodies scope does for STL and 3MF files, in the pattern
//! of a reported design whose hidden bodies overlap the one shown; leaving
//! `visible` out still writes every body, and nothing shown is an error,
//! not an export of the hidden bodies.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::*;
use mitcad_model::test_support::block;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn body(name: &str, history: &str, faces: usize) -> ImportBody<MockShape> {
    ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, faces),
        face_colors: Vec::new(),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

/// Three overlapping bodies, as in the reported design: Body1 (F2.b0)
/// and Square (F3.b0) hidden, Bevelled (F3.b1) shown, and a shown sheet
/// (F3.b2) a 3MF file leaves out.
fn design() -> Document<MockKernel> {
    let mut b = block();
    b.doc
        .add_base_feature(BaseInput::new(vec![
            body("Square", "part", 6),
            body("Bevelled", "part", 7),
            body("Surface", "sheet", 4),
        ]))
        .unwrap();
    for uid in ["F2.b0", "F3.b0"] {
        command(
            &mut b.doc,
            json!({"cmd": "set_body_visible", "uid": uid, "visible": false}),
        )
        .unwrap();
    }
    b.doc
}

#[test]
fn stl_and_3mf_of_the_visible_bodies_leave_the_hidden_ones_out() {
    let mut doc = design();
    let dir = mitcad_model::testing::unique_temp_dir("visible-3191");
    let file = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let triangles = |path: &str| read_stl(&std::fs::read(path).unwrap()).len();

    // STL: the shown solid alone, as the shown bodies listed write it.
    let visible = file("visible.stl");
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": visible, "visible": true}),
    )
    .unwrap();
    assert_eq!(result["bodies"], json!(["F3.b1", "F3.b2"]));
    let listed = file("listed.stl");
    command(
        &mut doc,
        json!({"cmd": "export", "path": listed, "bodies": ["F3.b1", "F3.b2"]}),
    )
    .unwrap();
    assert_eq!(triangles(&visible), triangles(&listed));

    // All bodies, chosen by leaving `visible` out, still has the hidden ones.
    let all = file("all.stl");
    let result = command(&mut doc, json!({"cmd": "export", "path": all})).unwrap();
    assert_eq!(
        result["bodies"],
        json!(["F2.b0", "F3.b0", "F3.b1", "F3.b2"])
    );
    assert!(triangles(&all) > triangles(&visible));

    // 3MF: the shown solid alone; the shown sheet left out as All bodies
    // leaves it out, not refused as a listed one is.
    let three_mf = file("visible.3mf");
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": three_mf, "visible": true}),
    )
    .unwrap();
    assert_eq!(result["bodies"], json!(["F3.b1"]));
    assert_eq!(
        result["skipped"],
        json!([{"body": "F3.b2", "name": "Surface", "reason": "a sheet body"}])
    );
    let model = mitcad_3mf::read(&std::fs::read(&three_mf).unwrap()).unwrap();
    let names: Vec<_> = model.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Bevelled"]);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_body_in_a_hidden_occurrence_is_not_visible() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": true}),
    )
    .unwrap();
    // Body1 shown, but its component's only occurrence hidden.
    let body1 = doc
        .bodies()
        .into_iter()
        .find(|b| b.uid.to_string() == "F2.b0")
        .unwrap()
        .uid;
    doc.components_from_bodies(&[body1]).unwrap();
    let occurrence = doc.assembly().occurrences[0].uid;
    doc.set_occurrence_visible(occurrence, false).unwrap();
    let dir = mitcad_model::testing::unique_temp_dir("visible-3191-occurrence");
    let path = dir.join("visible.stl").to_str().unwrap().to_owned();
    for coordinates in ["design", "component"] {
        let result = command(
            &mut doc,
            json!({"cmd": "export", "path": path, "visible": true, "coordinates": coordinates}),
        )
        .unwrap();
        assert_eq!(result["bodies"], json!(["F3.b1", "F3.b2"]), "{coordinates}");
    }
    // Shown again, it is written.
    doc.set_occurrence_visible(occurrence, true).unwrap();
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": path, "visible": true}),
    )
    .unwrap();
    assert_eq!(result["bodies"], json!(["F2.b0", "F3.b1", "F3.b2"]));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn nothing_visible_is_an_error_not_an_export_of_the_hidden_bodies() {
    let mut doc = design();
    for uid in ["F3.b1", "F3.b2"] {
        command(
            &mut doc,
            json!({"cmd": "set_body_visible", "uid": uid, "visible": false}),
        )
        .unwrap();
    }
    let dir = mitcad_model::testing::unique_temp_dir("visible-3191-none");
    for name in ["none.stl", "none.3mf"] {
        let path = dir.join(name).to_str().unwrap().to_owned();
        let error = command(
            &mut doc,
            json!({"cmd": "export", "path": path, "visible": true}),
        )
        .unwrap_err();
        assert!(
            error.contains("there are no visible bodies to export"),
            "{error}"
        );
        assert!(!std::path::Path::new(&path).exists(), "{name}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn visible_is_not_given_with_bodies_or_print_plates() {
    let mut doc = design();
    let error = command(
        &mut doc,
        json!({"cmd": "export", "path": "a.stl", "visible": true, "bodies": ["F3.b1"]}),
    )
    .unwrap_err();
    assert!(error.contains("give the bodies or visible"), "{error}");
    let error = command(
        &mut doc,
        json!({"cmd": "export", "path": "a.3mf", "visible": true, "plates": "one_file"}),
    )
    .unwrap_err();
    assert!(error.contains("leave out visible"), "{error}");
}
