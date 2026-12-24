// SPDX-License-Identifier: MIT
//! The `dependencies` query during Edit in Place (mitcad#5752, GitHub
//! mitcad/Mitcad#1809): `holder.mitcad` holds a plate and links
//! `part.mitcad`; the part, edited in place, projects the plate's round
//! edge with Link to Assembly and extrudes it. The sketch's parents name
//! the assembly around the design as an external object through the
//! linked projection, and the assembly's children are the sketch and the
//! extrusion. Inspecting it ends nothing and changes nothing. With the
//! part in a subfolder of the project, the projection's recorded path to
//! the holder differs from the holder's name, and the assembly is still
//! one node (mitcad#5799).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A design file opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// A circle of radius 1 around `center`, in the plane z = `center[2]`.
fn circle(center: [f64; 3]) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 1.0,
        minor: 1.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    }
}

/// The holder (a plate of its own, the part linked at x = 100) and the
/// part, saved in a folder of the test's own; the part's component. With
/// `parts`, the folder is a project and the part is in its subfolder
/// `parts` (mitcad#5799).
fn designs(parts: Option<&str>) -> (PathBuf, PathBuf, ComponentUid) {
    let dir = mitcad_model::testing::unique_temp_dir("5752-in-place");
    let part = match parts {
        Some(folder) => {
            mitcad_model::Project::init(&dir).unwrap();
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            dir.join(folder).join("part.mitcad")
        }
        None => dir.join("part.mitcad"),
    };
    let mut design = Document::new(MockKernel::default());
    block(&mut design);
    design.save_file(&part, FileFormat::Single).unwrap();
    let mut holder = Document::new(MockKernel::default());
    holder
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut holder);
    holder.activate_component(ComponentUid::ROOT).unwrap();
    let options = InsertOptions {
        base: Some(dir.clone()),
        transform: Transform::translation([100.0, 0.0, 0.0]),
        ..InsertOptions::default()
    };
    let (component, _) = holder
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    let path = dir.join("holder.mitcad");
    holder.save_file(&path, FileFormat::Single).unwrap();
    (path, part, component)
}

/// The name the holder gives the plate's first face.
fn plate_face(holder: &Document<MockKernel>, part: ComponentUid) -> String {
    let instance = holder
        .instances()
        .into_iter()
        .find(|i| i.component != part)
        .expect("the plate");
    let shape = holder.body_shape(instance.body).unwrap();
    holder.kernel().faces(shape).unwrap()[0].names[0].clone()
}

fn tree_nodes(branches: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for branch in branches.as_array().into_iter().flatten() {
        out.push(branch["node"].as_str().unwrap().to_owned());
        out.extend(tree_nodes(&branch["branches"]));
    }
    out
}

/// The part edited in place in the holder, Sketch2 projecting the plate's
/// round edge with Link to Assembly, Extrude2 of it: the part, the
/// sketch, the extrusion and the base feature that holds the assembly.
fn edited_in_place(
    holder_file: &Path,
    part: &Path,
    component: ComponentUid,
) -> (Document<MockKernel>, FeatureUid, FeatureUid, String) {
    let holder = open(holder_file);
    let mut linked = open(part);
    let request = json!({"component": component.to_string(), "holder": "holder.mitcad",
                         "path": holder_file});
    let begun: Value = serde_json::from_str(
        &begin_edit_in_place(&mut linked, &holder, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}")),
    )
    .unwrap();
    let body = begun["bodies"][0].as_str().unwrap().to_owned();
    let feature = begun["feature"].as_str().unwrap().to_owned();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    let face = format!("{feature}:import(0)");
    {
        let mut curves = linked.kernel().named_curves.borrow_mut();
        curves.insert(face.clone(), circle([-97.0, 3.0, 5.0]));
        curves.insert(plate_face(&holder, component), circle([3.0, 3.0, 5.0]));
    }
    let sketch: FeatureUid = command(&mut linked, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let projected = command(
        &mut linked,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": true, "assembly_link": true, "occurrence": occurrence}),
    );
    assert_eq!(projected["assembly_projections"], json!(1), "{projected}");
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    let region: RegionKey = s["regions"][0]["key"].as_str().unwrap().parse().unwrap();
    let hole = linked
        .add_feature(&extrude(sketch, &[&region], 2.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (linked, sketch, hole, feature)
}

/// Every node key of an answer.
fn node_keys(answer: &Value) -> Vec<String> {
    answer["nodes"]
        .as_object()
        .map(|nodes| nodes.keys().cloned().collect())
        .unwrap_or_default()
}

// The part in a subfolder of the project records the holder as
// `../holder.mitcad` in its projection; the mode names it holder.mitcad.
// Both stand for one assembly node (mitcad#5799): the projection's parent
// is the node the base feature stands for, and no second assembly node is
// listed.
#[test]
fn a_part_in_a_subfolder_shows_one_assembly_node() {
    let (holder_file, part, component) = designs(Some("parts"));
    let (linked, sketch, hole, feature) = edited_in_place(&holder_file, &part, component);
    let recorded = query(&linked, json!({"query": "sketch", "uid": sketch}));
    assert!(
        recorded["assembly_projections"]
            .to_string()
            .contains("\"../holder.mitcad\""),
        "the projection records the holder by its path from the part's folder: {recorded}"
    );
    let base = query(
        &linked,
        json!({"query": "dependencies", "of": {"feature": feature}, "direction": "children"}),
    );
    assert_eq!(base["of"], json!(["assembly:holder.mitcad"]), "{base}");
    let reached = tree_nodes(&base["children"]);
    assert!(reached.contains(&format!("feature:{sketch}")), "{base}");
    assert!(reached.contains(&format!("feature:{hole}")), "{base}");
    let parents = query(
        &linked,
        json!({"query": "dependencies", "of": {"feature": hole}, "direction": "parents"}),
    );
    let assemblies: Vec<String> = node_keys(&parents)
        .into_iter()
        .filter(|key| key.starts_with("assembly:"))
        .collect();
    assert_eq!(
        assemblies,
        vec!["assembly:holder.mitcad".to_owned()],
        "{parents}"
    );
    let projection = tree_nodes(&parents["parents"]);
    assert!(
        projection.contains(&"assembly:holder.mitcad".to_owned()),
        "{parents}"
    );
}

#[test]
fn a_projection_linked_to_the_assembly_is_an_external_parent_during_edit_in_place() {
    let (holder_file, part, component) = designs(None);
    let (linked, sketch, hole, feature) = edited_in_place(&holder_file, &part, component);
    let before = query(&linked, json!({"query": "document"}));

    // The sketch's parents: the assembly around the design, external,
    // through the projection that stays linked to it.
    let answer = query(
        &linked,
        json!({"query": "dependencies", "of": {"feature": sketch}, "direction": "parents"}),
    );
    let assembly = answer["parents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["reason"] == "assembly_projection")
        .cloned()
        .unwrap_or_else(|| panic!("no linked projection: {answer}"));
    let node = assembly["node"].as_str().unwrap().to_owned();
    assert_eq!(node, "assembly:holder.mitcad", "{answer}");
    assert_eq!(answer["nodes"][&node]["kind"], "assembly", "{answer}");
    assert_eq!(answer["nodes"][&node]["external"], true, "{answer}");
    // The assembly's base feature is no feature of the design's own.
    assert!(
        !tree_nodes(&answer["parents"]).contains(&format!("feature:{feature}")),
        "{answer}"
    );

    // Down from the assembly: the sketch and the extrusion of its circle.
    let down = query(
        &linked,
        json!({"query": "dependencies", "of": {"node": node}, "direction": "children"}),
    );
    let reached = tree_nodes(&down["children"]);
    assert!(reached.contains(&format!("feature:{sketch}")), "{down}");
    assert!(reached.contains(&format!("feature:{hole}")), "{down}");
    // The base feature stands for the assembly too.
    let base = query(
        &linked,
        json!({"query": "dependencies", "of": {"feature": feature}, "direction": "children"}),
    );
    assert_eq!(base["of"], json!([node]), "{base}");

    // Still edited in place; nothing changed.
    assert!(linked.in_place_mode().is_some());
    let after = query(&linked, json!({"query": "document"}));
    assert_eq!(after["revision"], before["revision"]);
    assert_eq!(after["undo"], before["undo"]);
}
