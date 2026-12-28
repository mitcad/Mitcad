// SPDX-License-Identifier: MIT
//! Support Regions (mitcad#4406): areas of a body marked as support
//! enforcers or blockers, written by the 3MF export for a slicer as its
//! per-triangle support painting (`paint_supports` for the Bambu Studio
//! family, `slic3rpe:custom_supports` for PrusaSlicer), read back by
//! MitCad's own 3MF reader. The body stays as it was; exports without a
//! slicer that reads them (no dialect, Cura, OBJ, STL) are unchanged.
//!
//! The mock kernel meshes a body as its box, two triangles a side (-Z, +Z,
//! -Y, +Y, -X, +X), triangle `t` on face `t / 2` modulo the faces; a body
//! of seven faces gets a mesh of its own here, so that each face has two
//! triangles.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::exchange::TriangleMesh;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A block 20 x 20 x 20 from the origin: F1 its sketch, F2.b0 its body.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// A sketch on XY with a circle: the sketch's uid, the circle's curve,
/// its region and its diameter's dimension.
fn circle_sketch(
    doc: &mut Document<MockKernel>,
    center: [f64; 2],
    diameter: f64,
) -> (String, String, String, String) {
    let sketch = command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    let circle = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": center, "diameter": diameter}),
    );
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    (
        sketch,
        text(&circle["curves"][0]),
        text(&circle["region"]),
        text(&circle["dimensions"][0]),
    )
}

fn status(doc: &Document<MockKernel>, uid: &str) -> FeatureStatus {
    doc.status(uid.parse().unwrap())
        .cloned()
        .expect("recomputed")
}

/// The feature's failure, as the person and as agents read it.
fn failure(doc: &Document<MockKernel>, uid: &str) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => format!("{message} | {}", message.agent_text()),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// Adds the feature: its uid.
fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// The names of the body's faces, in the kernel's order.
fn face_names(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let shape = doc.body_shape(body.parse().unwrap()).unwrap();
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|f| f.names[0].clone())
        .collect()
}

fn folder(name: &str) -> PathBuf {
    mitcad_model::testing::unique_temp_dir(&format!("support-regions-{name}"))
}

/// Exports the body to `name` with the fields `more`: the result and the
/// file.
fn export(doc: &mut Document<MockKernel>, name: &str, more: Value) -> (Value, Vec<u8>) {
    let path = folder(name).join(name);
    let mut export = json!({"cmd": "export", "path": path.to_str().unwrap(), "bodies": ["F2.b0"]});
    for (key, value) in more.as_object().unwrap() {
        export[key] = value.clone();
    }
    let result = command(doc, export);
    (result, std::fs::read(&path).unwrap())
}

/// Exports the body to the OBJ file `name`, which the kernel writes (the
/// mock kernel records it and writes no file): what the kernel was given
/// to write, without the path.
fn export_obj(doc: &mut Document<MockKernel>, name: &str) -> String {
    let path = folder(name).join(name);
    command(
        doc,
        json!({"cmd": "export", "path": path.to_str().unwrap(), "bodies": ["F2.b0"]}),
    );
    let kernel = doc.kernel();
    let (_, format, bodies) = kernel.written.borrow().last().cloned().unwrap();
    format!(
        "{format:?} {bodies:?} {:?} {:?}",
        kernel.written_placements.borrow().last(),
        kernel.written_face_colors.borrow().last()
    )
}

fn model_xml(data: &[u8]) -> String {
    let archive = mitcad_zip::Archive::new(data.to_vec()).unwrap();
    String::from_utf8(archive.read_by_name("3D/3dmodel.model").unwrap()).unwrap()
}

/// The triangles of the first part painted `value` with `attribute`, as
/// MitCad's own 3MF reader reads the file.
fn painted(data: &[u8], attribute: &str, value: &str) -> Vec<usize> {
    let model = mitcad_3mf::read(data).unwrap();
    let mesh = &model.parts[0].mesh;
    let Some(paint) = mesh
        .triangle_paint
        .iter()
        .find(|p| p.attribute == attribute)
    else {
        return Vec::new();
    };
    assert_eq!(paint.values.len(), mesh.triangles.len());
    (0..paint.values.len())
        .filter(|&t| paint.values[t] == value)
        .collect()
}

/// The block's box with its bottom (-Z) of four triangles round its
/// middle: 14 triangles, closed and facing outwards, so that each of
/// seven faces has two.
fn fourteen_triangles() -> TriangleMesh {
    let size = 20.0;
    let corner = |i: usize| -> [f64; 3] {
        std::array::from_fn(|axis| if (i >> axis) & 1 == 1 { size } else { 0.0 })
    };
    let mut vertices: Vec<[f64; 3]> = (0..8).map(corner).collect();
    vertices.push([10.0, 10.0, 0.0]);
    let quads: [[u32; 4]; 5] = [
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut triangles: Vec<[u32; 3]> = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    triangles.extend([[0, 2, 8], [2, 3, 8], [3, 1, 8], [1, 0, 8]]);
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// The reported case (GitHub #1535) on a block: a circle split off its
/// bottom by Split Face and marked as an enforcer, another face as a
/// blocker. The Bambu Studio family's 3MF carries `paint_supports` on
/// exactly those faces' triangles, PrusaSlicer's
/// `slic3rpe:custom_supports`, and MitCad's 3MF reader reads both.
#[test]
fn a_split_circle_and_a_face_are_painted_for_the_slicers() {
    let mut doc = block();
    let (sketch, curve, _, _) = circle_sketch(&mut doc, [10.0, 10.0], 10.0);
    let faces = face_names(&doc, "F2.b0");
    assert_eq!(faces.len(), 6, "{faces:?}");
    let bottom = faces[0].clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "split_face", "body": "F2.b0",
               "faces": [bottom], "tool": {"sketch": sketch, "curves": [curve]}}}),
    );
    // The mock kernel's split: the face's two pieces last.
    let faces = face_names(&doc, "F2.b0");
    assert_eq!(faces.len(), 7, "{faces:?}");
    let circle = faces[6].clone();
    let side = faces[1].clone();
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
    let history = shape.history.clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(history.clone(), fourteen_triangles());

    // Before any marks: no support painting. The files compared later
    // have the same names (each in a folder of its own), as the 3MF's
    // title and the STL's header carry it.
    let (_, before) = export(&mut doc, "before.3mf", json!({"dialect": "bambu_studio"}));
    assert!(!model_xml(&before).contains("paint_supports"));
    let (_, plain_before) = export(&mut doc, "plain.3mf", json!({}));
    let (_, stl_before) = export(&mut doc, "body.stl", json!({}));
    let obj_before = export_obj(&mut doc, "before.obj");
    let (_, cura_before) = export(&mut doc, "cura.3mf", json!({"dialect": "cura"}));

    let uid = add(
        &mut doc,
        json!({"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "enforcer", "faces": [circle]},
                           {"state": "blocker", "faces": [side]}]}),
    );
    assert_eq!(status(&doc, &uid), FeatureStatus::Ok);
    // The body stays as it was: one body, the same shape.
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
    assert_eq!(shape.history, history);
    assert_eq!(
        query(&doc, json!({"query": "bodies"}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // The marked areas' outlines are its inputs, drawn while it is selected.
    let inputs = query(&doc, json!({"query": "feature_inputs", "uid": uid}));
    assert_eq!(inputs["stored"], true, "{inputs}");
    assert!(!inputs["edges"].as_array().unwrap().is_empty(), "{inputs}");

    // The Bambu Studio family: the circle's two triangles enforcers, the
    // side's two blockers, nothing else.
    for dialect in ["bambu_studio", "orcaslicer", "qidi_studio"] {
        let (_, data) = export(
            &mut doc,
            &format!("{dialect}.3mf"),
            json!({"dialect": dialect}),
        );
        assert_eq!(
            painted(&data, "paint_supports", "4"),
            vec![12, 13],
            "{dialect}"
        );
        assert_eq!(
            painted(&data, "paint_supports", "8"),
            vec![2, 3],
            "{dialect}"
        );
        let xml = model_xml(&data);
        assert_eq!(xml.matches("paint_supports=").count(), 4, "{dialect}");
        assert!(!xml.contains("custom_supports"));
    }
    // PrusaSlicer under its namespace.
    let (_, data) = export(&mut doc, "prusa.3mf", json!({"dialect": "prusaslicer"}));
    assert_eq!(
        painted(&data, "slic3rpe:custom_supports", "4"),
        vec![12, 13]
    );
    assert_eq!(painted(&data, "slic3rpe:custom_supports", "8"), vec![2, 3]);
    let xml = model_xml(&data);
    assert!(xml.contains("xmlns:slic3rpe=\"http://schemas.slic3r.org/3mf/2017/06\""));
    assert_eq!(xml.matches("slic3rpe:custom_supports=").count(), 4);
    assert!(!xml.contains("paint_supports"));
    // The import of the file reads it too.
    mitcad_3mf::read_for_import(&data).unwrap();

    // Without a slicer that reads them nothing changes: a plain 3MF, Cura,
    // STL and OBJ are as before.
    let (_, plain) = export(&mut doc, "plain.3mf", json!({}));
    assert_eq!(model_xml(&plain), model_xml(&plain_before));
    let (_, cura) = export(&mut doc, "cura.3mf", json!({"dialect": "cura"}));
    assert_eq!(model_xml(&cura), model_xml(&cura_before));
    let (_, stl) = export(&mut doc, "body.stl", json!({}));
    assert_eq!(stl, stl_before);
    let obj = export_obj(&mut doc, "after.obj");
    assert_eq!(obj, obj_before);

    // Suppressed, it marks nothing.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": true}),
    );
    let (_, data) = export(
        &mut doc,
        "suppressed.3mf",
        json!({"dialect": "bambu_studio"}),
    );
    assert!(!model_xml(&data).contains("paint_supports"));
}

/// A sketch profile marks the triangles inside it that its plane sees:
/// a circle round the middle of the block's first bottom triangle marks
/// it alone; the circle made larger, the next recompute marks both
/// bottom triangles (the top's are behind them).
#[test]
fn a_profile_marks_what_it_covers_and_follows_the_sketch() {
    let mut doc = block();
    // The bottom's triangles have their middles at (6.7, 13.3) and
    // (13.3, 6.7).
    let (sketch, _, region, dimension) = circle_sketch(&mut doc, [20.0 / 3.0, 40.0 / 3.0], 4.0);
    let uid = add(
        &mut doc,
        json!({"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "enforcer",
                            "profiles": [{"sketch": sketch, "region": region}]}]}),
    );
    assert_eq!(status(&doc, &uid), FeatureStatus::Ok);
    let (_, data) = export(&mut doc, "small.3mf", json!({"dialect": "bambu_studio"}));
    assert_eq!(painted(&data, "paint_supports", "4"), vec![0]);
    assert!(painted(&data, "paint_supports", "8").is_empty());

    // 26 mm across: the circle reaches the second triangle's middle.
    command(
        &mut doc,
        json!({"cmd": "sketch.set_dimension", "sketch": sketch, "dimension": dimension,
               "value": 26}),
    );
    assert_eq!(status(&doc, &uid), FeatureStatus::Ok);
    let (_, data) = export(&mut doc, "large.3mf", json!({"dialect": "prusaslicer"}));
    assert_eq!(painted(&data, "slic3rpe:custom_supports", "4"), vec![0, 1]);

    // The panel's preview draws the marked areas' outlines.
    let preview = json!({"cmd": "add_feature", "def": {"type": "support_regions", "body": "F2.b0",
        "regions": [{"state": "blocker", "profiles": [{"sketch": sketch, "region": region}]}]}});
    let report: Value = serde_json::from_str(&doc.preview(&preview.to_string()).unwrap()).unwrap();
    assert!(
        !report["support_outlines"].as_array().unwrap().is_empty(),
        "{report}"
    );
}

/// What cannot be marked fails in words: a face that is not on the body,
/// a profile that meets none of it; a region without picks is refused.
#[test]
fn picks_off_the_body_are_refused_in_words() {
    let mut doc = block();
    // A circle beside the block.
    let (sketch, _, region, _) = circle_sketch(&mut doc, [60.0, 60.0], 4.0);
    let beside = add(
        &mut doc,
        json!({"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "enforcer",
                            "profiles": [{"sketch": sketch, "region": region}]}]}),
    );
    let error = failure(&doc, &beside);
    assert!(error.contains("meets none of the body"), "{error}");
    doc.undo();
    let off = add(
        &mut doc,
        json!({"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "blocker", "faces": ["F1:end(r{c1})"]}]}),
    );
    let error = failure(&doc, &off);
    // The person reads "no such face", agents its name.
    assert!(
        error.contains("no such face") || error.contains("has no face"),
        "{error}"
    );
    doc.undo();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "blocker"}]}}),
    );
    assert!(error.contains("has no picks"), "{error}");
}

/// A sheet of triangles at z = 0, 20 x 20 from the origin in squares of
/// `20 / count`, two triangles each, facing down as the block's bottom.
fn fine_bottom(count: u32) -> TriangleMesh {
    let at = |i: u32| 20.0 * f64::from(i) / f64::from(count);
    let row = count + 1;
    let vertices = (0..row)
        .flat_map(|j| (0..row).map(move |i| [at(i), at(j), 0.0]))
        .collect();
    let triangles = (0..count)
        .flat_map(|j| (0..count).map(move |i| j * row + i))
        .flat_map(|a| [[a, a + row, a + row + 1], [a, a + row + 1, a + 1]])
        .collect();
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// How many outlines the feature marks, and the area they enclose, an
/// opening's taken off (mm²).
fn marked(doc: &Document<MockKernel>, uid: &str) -> (usize, f64) {
    let inputs = query(doc, json!({"query": "feature_inputs", "uid": uid}));
    let outlines = inputs["edges"].as_array().unwrap();
    let twice: f64 = outlines
        .iter()
        .flat_map(|line| line.as_array().unwrap().windows(2))
        .map(|pair| {
            let c = |p: usize, k: usize| pair[p][k].as_f64().unwrap();
            c(0, 0) * c(1, 1) - c(1, 0) * c(0, 1)
        })
        .sum();
    (outlines.len(), (twice / 2.0).abs())
}

/// A whole sketch text marks each of its letters as the text reads now, the
/// openings in them unmarked (mitcad#7533).
#[test]
fn a_whole_text_marks_its_letters_and_follows_the_text() {
    let mut doc = block();
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
    let history = shape.history.clone();
    // The mock's letters at a height of 8 have their edges on multiples of
    // 0.4: on the squares' sides.
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(history, fine_bottom(50));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'IO'"}),
    );
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}));
    let text = command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": sketch["uid"], "value": "Label",
               "at": [0, 4], "height": 8}),
    );
    let region = format!("r{{{}}}", text["texts"][0].as_str().unwrap());
    let uid = add(
        &mut doc,
        json!({"type": "support_regions", "body": "F2.b0",
               "regions": [{"state": "enforcer",
                            "profiles": [{"sketch": sketch["uid"], "region": region}]}]}),
    );
    // Of the em's square an I covers 0.35, an O 0.29 with an opening, a B
    // 0.27 with two.
    for (label, outlines, ink) in [("'IO'", 3, 0.64), ("'BOX'", 6, 0.91)] {
        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "Label", "expression": label}),
        );
        assert_eq!(status(&doc, &uid), FeatureStatus::Ok, "{label}");
        let (count, area) = marked(&doc, &uid);
        assert_eq!(count, outlines, "{label}");
        assert!((area - ink * 64.0).abs() < 1e-6, "{label}: {area}");
    }
}
