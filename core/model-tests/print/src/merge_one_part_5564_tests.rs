// SPDX-License-Identifier: MIT
//! Send to Slicer's Merge into One Part (mitcad#5564, the export's
//! `merge`): two touching boxes and a separate cylinder sent as one part
//! are one 3MF object of one part with one mesh, and one STL mesh, their
//! solids joined by the kernel's union; the design's bodies stay as they
//! were. Without `merge` the files are as before. A mesh body, and solids
//! the union cannot take, go into the part as they are, with a warning;
//! bodies of different materials are refused for a slicer's project.
//! The mock kernel's meshes are the shapes' boxes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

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

/// Two 20 mm boxes side by side, touching (F2.b0 and F4.b0), and a
/// cylinder apart from them (F6.b0).
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    // A sketch with one shape, extruded as a new body.
    let mut body = |shape: Value, height: f64| {
        let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
        let mut add = shape;
        add["sketch"] = sketch.clone();
        let added = command(&mut doc, add);
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "extrude",
                   "profiles": [{"sketch": sketch, "region": added["region"]}],
                   "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}),
        );
    };
    body(
        json!({"cmd": "sketch.add_rectangle", "corner": [0, 0], "width": 20, "height": 20}),
        20.0,
    );
    body(
        json!({"cmd": "sketch.add_rectangle", "corner": [20, 0], "width": 20, "height": 20}),
        20.0,
    );
    body(
        json!({"cmd": "sketch.add_circle", "center": [70, 10], "diameter": 10}),
        15.0,
    );
    doc
}

const BODIES: [&str; 3] = ["F2.b0", "F4.b0", "F6.b0"];

/// What the design holds: its file and each body's shape.
fn state(doc: &Document<MockKernel>) -> (String, Vec<String>) {
    let shapes = doc
        .bodies()
        .iter()
        .map(|b| format!("{:?}", b.shape))
        .collect();
    (doc.to_json(), shapes)
}

/// Sends the bodies as Send to Slicer does, with more of the export's
/// fields: the result and the file's bytes.
fn send(doc: &mut Document<MockKernel>, file: &str, more: Value) -> (Value, Vec<u8>) {
    let dir = mitcad_model::testing::unique_temp_dir("merge-one-part");
    let path = dir.join(file).to_str().unwrap().to_owned();
    let format = if file.ends_with(".stl") { "stl" } else { "3mf" };
    let mut export = json!({"cmd": "export", "path": path, "format": format, "bodies": BODIES,
                            "refinement": "medium", "on_bed": true});
    for (key, value) in more.as_object().unwrap() {
        export[key] = value.clone();
    }
    let result = command(doc, export);
    let data = std::fs::read(&path).unwrap();
    mitcad_model::testing::remove_temp(&dir);
    (result, data)
}

#[test]
fn bodies_sent_as_one_part_are_one_object_of_one_part_and_the_design_stays() {
    let mut doc = design();
    let before = state(&doc);

    // As before: a part per body in the file's one object.
    let (result, data) = send(&mut doc, "Design.3mf", json!({}));
    let model = mitcad_3mf::read(&data).unwrap();
    assert_eq!(model.parts.len(), 3, "{result}");
    assert!(result.get("merged").is_none(), "{result}");

    // As one part: one object (the file's own), one part, one mesh, the
    // solids joined by the kernel's union of placed copies.
    let (result, data) = send(&mut doc, "Design.3mf", json!({"merge": true}));
    let model = mitcad_3mf::read(&data).unwrap();
    assert_eq!(model.parts.len(), 1, "{result}");
    assert!(model.objects.len() < 2, "{:?}", model.objects);
    assert_eq!(model.parts[0].name, "Design");
    assert_eq!(model.parts[0].placements.len(), 1);
    let merged = &result["merged"];
    assert_eq!(merged["joined"], json!(BODIES), "{result}");
    assert_eq!(merged["apart"], json!([]));
    assert_eq!(merged["triangles"], model.parts[0].mesh.triangles.len());
    assert!(
        doc.kernel()
            .calls
            .borrow()
            .get("unite")
            .copied()
            .unwrap_or(0)
            > 0
    );
    // Every body is still written and lies on the bed as one piece.
    assert_eq!(result["bodies"], json!(BODIES));
    assert_eq!(result["bed"]["objects"], json!([]), "{result}");

    // The design did not change.
    assert_eq!(state(&doc), before);
}

#[test]
fn bodies_sent_as_one_part_are_one_stl_mesh() {
    let mut doc = design();
    let before = state(&doc);
    let (_, apart) = send(&mut doc, "Design.stl", json!({}));
    let (result, merged) = send(&mut doc, "Design.stl", json!({"merge": true}));
    // The mock's box of each body, and one box of the union.
    let triangles = |data: &[u8]| mitcad_model::exchange::read_stl(data).len();
    assert_eq!(triangles(&apart), 36);
    assert_eq!(triangles(&merged), 12, "{result}");
    assert_eq!(result["merged"]["joined"], json!(BODIES));
    assert_eq!(state(&doc), before);
}

#[test]
fn without_merge_the_files_are_as_before() {
    let mut doc = design();
    for file in ["Design.3mf", "Design.stl"] {
        let (_, plain) = send(&mut doc, file, json!({}));
        let (result, off) = send(&mut doc, file, json!({"merge": false}));
        assert_eq!(plain, off, "{file}");
        assert!(result.get("merged").is_none(), "{result}");
    }
}

#[test]
fn a_mesh_body_and_solids_the_union_cannot_take_go_in_as_they_are() {
    let mut doc = design();
    let mesh = ImportBody {
        name: Some("Scan".to_owned()),
        color: None,
        shape: MockShape::imported("mesh", 1),
        face_colors: Vec::new(),
    };
    let added = doc.add_base_feature(BaseInput::new(vec![mesh])).unwrap();
    let scan = added.bodies[0].uid;
    let dir = mitcad_model::testing::unique_temp_dir("merge-one-part-mesh");
    let path = dir.join("Design.3mf").to_str().unwrap().to_owned();
    let mut bodies: Vec<Value> = BODIES.iter().map(|b| json!(b)).collect();
    bodies.push(json!(scan));
    let export = json!({"cmd": "export", "path": path, "format": "3mf", "bodies": bodies,
                        "on_bed": true, "merge": true});
    let result = command(&mut doc, export.clone());
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(model.parts.len(), 1);
    assert_eq!(result["merged"]["joined"], json!(BODIES));
    assert_eq!(result["merged"]["apart"][0]["body"], json!(scan));
    let warnings = result["warnings"].to_string();
    assert!(
        warnings.contains("Scan goes into the one part as it is, not joined: it is a mesh body"),
        "{warnings}"
    );

    // The union fails: every solid goes in as it is, still one part.
    doc.kernel().fail.borrow_mut().insert("unite");
    let result = command(&mut doc, export);
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(model.parts.len(), 1);
    assert_eq!(model.parts[0].mesh.triangles.len(), 48, "{result}");
    assert_eq!(result["merged"]["joined"], json!([]));
    assert_eq!(result["merged"]["apart"].as_array().unwrap().len(), 4);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn one_part_prints_with_one_material_and_only_3mf_and_stl_take_it() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "petg-hf", "name": "PETG HF", "based_on": "pla",
               "filament": {"filament_type": "PETG"}}),
    );
    let dir = mitcad_model::testing::unique_temp_dir("merge-one-part-materials");
    let path = dir.join("Design.3mf").to_str().unwrap().to_owned();
    let export = |materials: Value| {
        json!({"cmd": "export", "path": path, "format": "3mf", "bodies": BODIES, "on_bed": true,
               "merge": true, "dialect": "bambu_studio", "print_materials": materials})
    };
    let error = refused(
        &mut doc,
        export(json!({"F2.b0": "pla", "F4.b0": "petg-hf", "F6.b0": "pla"})),
    );
    assert!(
        error.contains("the bodies sent as one part print with different materials"),
        "{error}"
    );
    // One material: one part, printed with it.
    let result = command(
        &mut doc,
        export(json!({"F2.b0": "petg-hf", "F4.b0": "petg-hf", "F6.b0": "petg-hf"})),
    );
    assert_eq!(result["printed"].as_array().unwrap().len(), 1, "{result}");
    assert_eq!(result["printed"][0]["material"], "petg-hf");

    // Only 3MF and STL files hold one part.
    let error = refused(
        &mut doc,
        json!({"cmd": "export", "path": path, "format": "step", "bodies": BODIES, "merge": true}),
    );
    assert!(
        error.contains("only 3MF and STL files take the bodies as one part"),
        "{error}"
    );
    mitcad_model::testing::remove_temp(&dir);
}

/// Two bodies of one material and one colour, the first kept with an alpha
/// (mitcad#6675), print in two filaments as one part too, joined or not;
/// so does a face of the first in the second's look.
#[test]
fn bodies_of_one_colour_in_two_alphas_keep_them_in_one_part() {
    let mut doc = design();
    let color = [245.0 / 255.0, 219.0 / 255.0, 171.0 / 255.0];
    for (look, opacity, rgba) in [("half", 128.0 / 255.0, true), ("solid", 1.0, false)] {
        command(
            &mut doc,
            json!({"cmd": "create_appearance", "id": look, "name": look, "base_color": color,
                   "opacity": opacity, "filament_rgba": rgba}),
        );
    }
    for (body, look) in [("F2.b0", "half"), ("F4.b0", "solid")] {
        command(
            &mut doc,
            json!({"cmd": "set_body_material", "uid": body, "material": "pla"}),
        );
        command(
            &mut doc,
            json!({"cmd": "set_body_appearance", "uid": body, "appearance": look}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0",
               "faces": ["F2:side(c1[c4,c2])"], "appearance": "solid"}),
    );
    // The mock's union is one box, its sides the first body's faces: the
    // two triangles of the face; apart, the second body's twelve too.
    for (joined, expected) in [(true, [2, 12]), (false, [14, 24])] {
        if !joined {
            doc.kernel().fail.borrow_mut().insert("unite");
        }
        let (result, data) = send(
            &mut doc,
            "Design.3mf",
            json!({"merge": true, "dialect": "bambu_studio", "bodies": ["F2.b0", "F4.b0"],
                   "colors": {"F2.b0": color, "F4.b0": color}}),
        );
        let count = result["merged"]["joined"].as_array().unwrap().len();
        assert_eq!(count, if joined { 2 } else { 0 }, "{result}");
        let package = mitcad_3mf::read_package(&data).unwrap();
        let settings: Value =
            serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap())
                .unwrap();
        assert_eq!(
            settings["filament_colour"],
            json!(["#F5DBAB80", "#F5DBAB"]),
            "{result}"
        );
        let model = mitcad_3mf::read(&data).unwrap();
        assert_eq!(model.parts.len(), 1);
        let mesh = &model.parts[0].mesh;
        let paint = mesh
            .triangle_paint
            .iter()
            .find(|p| p.attribute == "paint_color")
            .expect("the second filament's triangles");
        let painted = paint.values.iter().filter(|v| !v.is_empty()).count();
        assert_eq!([painted, mesh.triangles.len()], expected, "{result}");
    }
}
