// SPDX-License-Identifier: MIT
//! Designs without bodies linked for their sketches and construction
//! geometry (mitcad#3537), with the mock kernel: "skeleton" designs saved
//! in a project (a sketch of a square and an offset construction plane,
//! or only one of them, in the design's root or in its one component)
//! linked whole into a part design and an assembly design.
//!
//! - The linked component holds no body: a base feature without bodies,
//!   then the skeleton's sketch and construction features, fixed where
//!   the skeleton places them.
//! - A sketch on the linked plane and a linked projection of the linked
//!   square, with an extrusion of it, follow the skeleton through Update
//!   Link, Update All Links and save and reopen, also with the link moved
//!   and turned, and from a component placed away from the origin; the
//!   linked features keep their uids.
//! - A plane the skeleton no longer has stays while a sketch uses it, with
//!   a line naming the component and the plane, said again on open; one
//!   nothing uses goes. A curve the skeleton lost that a projection uses
//!   stays. A missing file keeps everything, with a line.
//! - A design that links back is found by `link_check`; a body-based link,
//!   a copy and an empty design are as before.

use std::f64::consts::FRAC_PI_2;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Datum;
use mitcad_model::assembly::LinkReferences;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::sketch::Ref;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, ValueInput};
use mitcad_model_api::DocumentApi;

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

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6)
}

/// What a skeleton holds.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Sketch,
    Construction,
    Both,
}

/// A skeleton saved at `path`: a square sketch of side `size` at the
/// origin of the XY plane (a second square of side 3 at x = 50 with
/// `second`), then a construction plane `offset` above XY, an axis along
/// Z and a point at (1, 2, 3); in the design's one component "Frame"
/// placed at `child` when given, else in its root.
fn skeleton(
    path: &Path,
    kind: Kind,
    offset: f64,
    size: f64,
    second: bool,
    child: Option<Transform>,
) {
    let mut doc = Document::new(MockKernel::default());
    if let Some(at) = child {
        doc.create_component(Some("Frame"), at, true).unwrap();
    }
    if kind != Kind::Construction {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        doc.add_rectangle(sketch, [0.0, 0.0], &num(size), &num(size))
            .unwrap();
        if second {
            doc.add_rectangle(sketch, [50.0, 0.0], &num(3.0), &num(3.0))
                .unwrap();
        }
    }
    if kind != Kind::Sketch {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": offset}}}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_axis",
                   "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [0, 0, 1]}}}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_point",
                   "definition": {"type": "fixed", "point": [1, 2, 3]}}}),
        );
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.save_file(path, FileFormat::Project).unwrap();
}

/// A project with `parts/` and `designs/`.
fn project(name: &str) -> (PathBuf, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_path(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    let parts = project.join("parts");
    std::fs::create_dir_all(&designs).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    (parts, designs)
}

/// The skeleton at `path` linked whole into the active component at `at`.
fn link(
    doc: &mut Document<MockKernel>,
    path: &Path,
    designs: &Path,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    let options = InsertOptions {
        base: Some(designs.to_path_buf()),
        transform: at,
        ..InsertOptions::default()
    };
    doc.insert_component(path.to_str().unwrap(), &options)
        .unwrap()
}

fn references(doc: &Document<MockKernel>, component: ComponentUid) -> LinkReferences {
    doc.assembly()
        .component(component)
        .and_then(|c| c.link.as_ref())
        .and_then(|l| l.references.clone())
        .expect("linked for its sketches and construction geometry")
}

/// The linked component's feature of type `kind` (`sketch`,
/// `construction_plane`, …), the `n`th of it.
fn linked(doc: &Document<MockKernel>, component: ComponentUid, kind: &str, n: usize) -> FeatureUid {
    references(doc, component)
        .items
        .iter()
        .map(|r| r.feature)
        .filter(|uid| doc.feature(*uid).is_some_and(|f| f.def.type_name() == kind))
        .nth(n)
        .unwrap_or_else(|| panic!("no {kind} {n} in the link"))
}

fn plane_origin(doc: &Document<MockKernel>, plane: FeatureUid) -> [f64; 3] {
    match doc.datum(plane) {
        Some(Datum::Plane(p)) => p.origin,
        other => panic!("not a plane: {other:?}"),
    }
}

fn frame_origin(doc: &Document<MockKernel>, sketch: FeatureUid) -> [f64; 3] {
    doc.sketch_output(sketch)
        .unwrap_or_else(|| panic!("{sketch} not evaluated: {:?}", doc.status(sketch)))
        .frame
        .origin
}

/// Whether the evaluated sketch has a point at `at` (in its coordinates).
fn has_point(doc: &Document<MockKernel>, sketch: FeatureUid, at: [f64; 2]) -> bool {
    doc.sketch_output(sketch).is_some_and(|out| {
        out.solved
            .points
            .values()
            .any(|p| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6)
    })
}

fn all_built(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
}

/// A design file opened as the application opens it, with its lines.
fn open(path: &Path) -> (Document<MockKernel>, Vec<String>) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    let messages = doc.update_links(path.parent()).unwrap();
    doc.recompute();
    (doc, messages)
}

/// In the root of `doc`: a sketch on the XY plane projecting all curves of
/// the linked `sketch` seen through `occurrence`, linked, and a 5 mm
/// extrusion of its region; the sketch and the extrusion.
fn projected_block(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    occurrence: OccurrenceUid,
) -> (FeatureUid, FeatureUid) {
    let target = uid_of(&command(
        doc,
        json!({"cmd": "sketch.create", "plane": "xy"}),
    ));
    command(
        doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": sketch},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    let s = query(doc, json!({"query": "sketch", "uid": target}));
    let region: RegionKey = s["regions"][0]["key"]
        .as_str()
        .unwrap_or_else(|| panic!("no region: {s}"))
        .parse()
        .unwrap();
    let block = doc
        .add_feature(&extrude(target, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (target, block)
}

#[test]
fn a_skeleton_drives_a_part_and_an_assembly_through_updates_and_reopening() {
    let (parts, designs) = project("3537-drive");
    let skeleton_file = parts.join("skeleton.mitcad");
    skeleton(&skeleton_file, Kind::Both, 7.0, 10.0, false, None);

    // The part: the skeleton turned a quarter about Z and moved to x = 100.
    let turned = Transform::translation([100.0, 0.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap());
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, turned);
    // No body: a base feature without bodies, then the sketch, the plane,
    // the axis and the point, as the skeleton has them.
    assert!(part.component_bodies(frame).is_empty());
    let kinds: Vec<&str> = part
        .features()
        .filter(|f| f.component == frame)
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(
        kinds,
        [
            "base",
            "sketch",
            "construction_plane",
            "construction_axis",
            "construction_point"
        ]
    );
    let items = references(&part, frame).items;
    assert_eq!(items.len(), 4);
    let plane = linked(&part, frame, "construction_plane", 0);
    let square = linked(&part, frame, "sketch", 0);
    let point = linked(&part, frame, "construction_point", 0);
    // Fixed, in the linked component's coordinates.
    assert!(near(plane_origin(&part, plane), [0.0, 0.0, 7.0]));
    match part.datum(point) {
        Some(Datum::Point(p)) => assert!(near(p.point, [1.0, 2.0, 3.0])),
        other => panic!("not a point: {other:?}"),
    }
    let FeatureDef::Sketch(def) = &part.feature(square).unwrap().def else {
        panic!("not a sketch");
    };
    assert!(def.constraints.is_empty() && def.dimensions.is_empty());
    assert!(def.entities.iter().all(|e| e.fixed));
    // Read only, as any linked design.
    let refused = part
        .command(&json!({"cmd": "delete_feature", "uid": plane.to_string()}).to_string())
        .expect_err("a linked feature is read only")
        .to_string();
    assert!(refused.contains("linked from"), "{refused}");

    // A sketch on the linked plane, through the turned occurrence.
    let on_plane = uid_of(&command(
        &mut part,
        json!({"cmd": "sketch.create", "plane": plane.to_string(),
               "occurrence": occurrence.to_string()}),
    ));
    assert!(near(frame_origin(&part, on_plane), [100.0, 0.0, 7.0]));
    // The square projected, linked, and extruded: turned, at x 90 to 100.
    let (target, block) = projected_block(&mut part, square, occurrence);
    assert!(has_point(&part, target, [90.0, 10.0]), "turned and moved");
    assert_eq!(part.component_bodies(ComponentUid::ROOT).len(), 1);
    all_built(&part);
    let part_file = designs.join("part.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();

    // The assembly: the skeleton at the origin, a component Housing at
    // y = 50 with a sketch on the linked plane.
    let mut assembly = Document::new(MockKernel::default());
    let (housing, _) = assembly
        .create_component(
            Some("Housing"),
            Transform::translation([0.0, 50.0, 0.0]),
            true,
        )
        .unwrap();
    assembly.activate_component(ComponentUid::ROOT).unwrap();
    let (frame_a, occurrence_a) =
        link(&mut assembly, &skeleton_file, &designs, Transform::IDENTITY);
    assembly.activate_component(housing).unwrap();
    let plane_a = linked(&assembly, frame_a, "construction_plane", 0);
    let housing_sketch = uid_of(&command(
        &mut assembly,
        json!({"cmd": "sketch.create", "plane": plane_a.to_string(),
               "occurrence": occurrence_a.to_string()}),
    ));
    assert_eq!(assembly.feature(housing_sketch).unwrap().component, housing);
    assert!(near(
        frame_origin(&assembly, housing_sketch),
        [0.0, -50.0, 7.0]
    ));
    let assembly_file = designs.join("assembly.mitcad");
    assembly
        .save_file(&assembly_file, FileFormat::Project)
        .unwrap();

    // The skeleton changes: the plane 12 up, the square 20 wide.
    skeleton(&skeleton_file, Kind::Both, 12.0, 20.0, false, None);

    // The part opened again follows, its picks as they were.
    let (part, messages) = open(&part_file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("is updated from ../parts/skeleton.mitcad")),
        "{messages:?}"
    );
    assert_eq!(references(&part, frame).items, items);
    assert!(near(plane_origin(&part, plane), [0.0, 0.0, 12.0]));
    assert!(near(frame_origin(&part, on_plane), [100.0, 0.0, 12.0]));
    assert!(
        has_point(&part, target, [80.0, 20.0]),
        "the square followed"
    );
    assert!(part.status(block).is_some_and(|s| s.is_ok()));
    all_built(&part);

    // The open assembly takes it with Update Link, one undo step.
    let updated = assembly.update_link(Some(frame_a), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame_a], "{:?}", updated.messages);
    assert!(near(
        frame_origin(&assembly, housing_sketch),
        [0.0, -50.0, 12.0]
    ));
    assembly.undo();
    assert!(near(
        frame_origin(&assembly, housing_sketch),
        [0.0, -50.0, 7.0]
    ));
    assembly.redo();
    assert!(near(
        frame_origin(&assembly, housing_sketch),
        [0.0, -50.0, 12.0]
    ));
    all_built(&assembly);

    // Saved and opened again: the same.
    assembly
        .save_file(&assembly_file, FileFormat::Project)
        .unwrap();
    let (reopened, messages) = open(&assembly_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert!(near(
        frame_origin(&reopened, housing_sketch),
        [0.0, -50.0, 12.0]
    ));
    all_built(&reopened);

    // A skeleton of common parameters names them beside the driven
    // dimensions of linked projections of its circles (mitcad#5756).
    linked_parameter_names(&parts, &designs);
}

/// A design of common parameters at `path` (mitcad#5756): Tube and Rod,
/// both 30 mm, drive the diameters of a circle at the origin and one at
/// x = 50 of a sketch on XY; a third circle at x = 100 has a 30 mm diameter
/// of its own. Its sketch, the Rod circle and the third circle's parameter.
fn common_design(path: &Path) -> (FeatureUid, String, String) {
    let mut doc = Document::new(MockKernel::default());
    for name in ["Tube", "Rod"] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": "30 mm", "unit": "mm"}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_circle(sketch, [0.0, 0.0], &ValueInput::Name("Tube".into()))
        .unwrap();
    let rod = doc
        .add_circle(sketch, [50.0, 0.0], &ValueInput::Name("Rod".into()))
        .unwrap();
    let own = doc.add_circle(sketch, [100.0, 0.0], &num(30.0)).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.save_file(path, FileFormat::Project).unwrap();
    (
        sketch,
        Ref::Curve(rod.curves[0]).to_string(),
        own.parameters[0].clone(),
    )
}

/// The circle of the sketch `sketch` whose centre is at (x, 0), `c<n>`.
fn circle_at(doc: &Document<MockKernel>, sketch: FeatureUid, x: f64) -> String {
    let FeatureDef::Sketch(def) = &doc.feature(sketch).unwrap().def else {
        panic!("not a sketch");
    };
    let entities = serde_json::to_value(&def.entities).unwrap();
    let list = entities.as_array().unwrap();
    let centre_x = |id: &Value| {
        list.iter()
            .find(|e| e["id"] == *id)
            .and_then(|e| e["at"][0].as_f64())
    };
    list.iter()
        .filter(|e| e["type"] == "circle")
        .find(|e| centre_x(&e["center"]).is_some_and(|cx| (cx - x).abs() < 1e-6))
        .and_then(|e| e["id"].as_str())
        .unwrap_or_else(|| panic!("no circle at x = {x}: {entities}"))
        .to_owned()
}

/// A sketch on XY in the root of `doc` projecting the circle `curve` of
/// the linked sketch `sketch` seen through `occurrence`, linked, with a
/// driven diameter dimension of the projected circle; the sketch and the
/// projected circle.
fn measured_projection(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    curve: &str,
    occurrence: OccurrenceUid,
) -> (FeatureUid, String) {
    let target = uid_of(&command(
        doc,
        json!({"cmd": "sketch.create", "plane": "xy"}),
    ));
    command(
        doc,
        json!({"cmd": "sketch.project", "sketch": target,
               "source": {"sketch": sketch, "curve": curve},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    let FeatureDef::Sketch(def) = &doc.feature(target).unwrap().def else {
        panic!("not a sketch");
    };
    let circle = def.projections[0]
        .entities
        .iter()
        .find(|r| matches!(r, Ref::Curve(_)))
        .expect("a projected circle")
        .to_string();
    command(
        doc,
        json!({"cmd": "sketch.add_dimension", "sketch": target,
               "dimension": {"type": "diameter", "curve": circle}, "driven": true}),
    );
    (target, circle)
}

/// The linked parameter the `parameters` query names beside the one
/// driven dimension of each of `sketches` (mitcad#5756), with its
/// component's name; and that no user parameter has one.
fn source_names(
    doc: &Document<MockKernel>,
    sketches: &[FeatureUid],
) -> Vec<Option<(String, String)>> {
    let params = query(doc, json!({"query": "parameters"}));
    let rows = params.as_array().unwrap();
    assert!(
        rows.iter()
            .filter(|p| p["kind"] == "user")
            .all(|p| p.get("source_parameter").is_none()),
        "a user parameter names a linked one: {params}"
    );
    sketches
        .iter()
        .map(|sketch| {
            let owner = sketch.to_string();
            let measured: Vec<&Value> = rows
                .iter()
                .filter(|p| p["kind"] == "reference" && p["owner"] == owner.as_str())
                .collect();
            assert_eq!(measured.len(), 1, "{owner}: {params}");
            let row = measured[0];
            row["source_parameter"].as_str().map(|name| {
                (
                    name.to_owned(),
                    row["source_component"].as_str().unwrap_or("").to_owned(),
                )
            })
        })
        .collect()
}

/// Only the names of [`source_names`].
fn names(doc: &Document<MockKernel>, sketches: &[FeatureUid]) -> Vec<Option<String>> {
    source_names(doc, sketches)
        .into_iter()
        .map(|found| found.map(|(name, _)| name))
        .collect()
}

fn some(names: &[&str]) -> Vec<Option<String>> {
    names
        .iter()
        .map(|n| (!n.is_empty()).then(|| (*n).to_owned()))
        .collect()
}

/// mitcad#5756 (cloud report #2206): the parameter of the linked design
/// that drives a projected circle there named beside the driven dimension
/// of its linked projection, through a rename, Update Link and its undo,
/// save and reopen, Projection Link off and on, and a circle the design
/// lost; never for a local circle of the same size.
fn linked_parameter_names(parts: &Path, designs: &Path) {
    let common_file = parts.join("common.mitcad");
    let (common_sketch, rod, own) = common_design(&common_file);
    let mut part = Document::new(MockKernel::default());
    command(
        &mut part,
        json!({"cmd": "add_parameter", "name": "Other", "expression": "30 mm", "unit": "mm"}),
    );
    let (common, occurrence) = link(&mut part, &common_file, designs, Transform::IDENTITY);
    let linked_sketch = linked(&part, common, "sketch", 0);
    // The source's dimensions are not brought in.
    let FeatureDef::Sketch(def) = &part.feature(linked_sketch).unwrap().def else {
        panic!("not a sketch");
    };
    assert!(def.dimensions.is_empty() && def.constraints.is_empty());
    let mut sketches = Vec::new();
    let mut circles = Vec::new();
    for x in [0.0, 50.0, 100.0] {
        let curve = circle_at(&part, linked_sketch, x);
        let (sketch, circle) = measured_projection(&mut part, linked_sketch, &curve, occurrence);
        sketches.push(sketch);
        circles.push(circle);
    }
    // A local circle of the same size, driven by the part's Other, with a
    // driven dimension too.
    let local = uid_of(&command(
        &mut part,
        json!({"cmd": "sketch.create", "plane": "xy"}),
    ));
    let added = part
        .add_circle(local, [200.0, 0.0], &ValueInput::Name("Other".into()))
        .unwrap();
    command(
        &mut part,
        json!({"cmd": "sketch.add_dimension", "sketch": local,
               "dimension": {"type": "diameter", "curve": Ref::Curve(added.curves[0]).to_string()},
               "driven": true}),
    );
    sketches.push(local);
    all_built(&part);
    // Two drivers of equal values each by its own name, the third circle
    // by its own parameter there, the local circle by nothing.
    let component_name = part.assembly().name(common);
    let found = source_names(&part, &sketches);
    assert_eq!(
        found,
        vec![
            Some(("Tube".to_owned(), component_name.clone())),
            Some(("Rod".to_owned(), component_name.clone())),
            Some((own.clone(), component_name.clone())),
            None,
        ]
    );

    // Renamed in the design, value unchanged: Update Link names the new
    // name, one undo step.
    let text = std::fs::read_to_string(&common_file).unwrap();
    let mut source = Document::from_json_at(&text, &common_file, MockKernel::default()).unwrap();
    source.rename_parameter("Tube", "Tube_Outer").unwrap();
    source.save_file(&common_file, FileFormat::Project).unwrap();
    let updated = part.update_link(Some(common), Some(designs)).unwrap();
    assert_eq!(updated.updated, [common], "{:?}", updated.messages);
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );
    part.undo();
    assert_eq!(names(&part, &sketches), some(&["Tube", "Rod", &own, ""]));
    part.redo();
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );

    // Saved and opened again: read from the unchanged file.
    let part_file = designs.join("part-5756.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();
    let saved = std::fs::read_to_string(&part_file).unwrap();
    // The skeleton's user parameters are saved (mitcad#6566); the names of
    // its dimensions are not, with the link or anywhere else.
    let mut stored: Value = serde_json::from_str(&saved).unwrap();
    let parameters = stored["parameters"].take();
    assert!(parameters.to_string().contains("Tube_Outer"));
    assert!(
        !stored.to_string().contains("Tube_Outer"),
        "the dimensions' names are saved: {stored}"
    );
    let (mut part, messages) = open(&part_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );

    // The part as saved before mitcad#6566, without the skeleton's user
    // parameters: opening it takes them from the unchanged file, and the
    // driven dimensions name theirs as before.
    let mut rows = parameters.as_array().unwrap().clone();
    let all = rows.len();
    rows.retain(|p| p.get("linked").is_none());
    assert_eq!(rows.len(), all - 2, "Tube_Outer and Rod: {parameters}");
    stored["parameters"] = Value::Array(rows);
    let mut links = 0;
    for component in stored["components"].as_array_mut().unwrap() {
        if let Some(Value::Object(record)) = component.pointer_mut("/link/references") {
            links += usize::from(record.remove("parameters").is_some());
        }
    }
    assert_eq!(links, 1, "the skeleton's link: {stored}");
    std::fs::write(&part_file, stored.to_string()).unwrap();
    let (before, messages) = open(&part_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(
        names(&before, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );
    assert!(before.parameters().find("Tube_Outer").is_some());

    // Projection Link off: nothing; on again: the name again; Undo of the
    // off step too.
    command(
        &mut part,
        json!({"cmd": "sketch.set_projection_link", "sketch": sketches[1],
               "entities": [circles[1]], "linked": false}),
    );
    assert_eq!(names(&part, &sketches), some(&["Tube_Outer", "", &own, ""]));
    part.undo();
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );
    part.redo();
    command(
        &mut part,
        json!({"cmd": "sketch.set_projection_link", "sketch": sketches[1],
               "entities": [circles[1]], "linked": true}),
    );
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );

    // The design loses the Rod circle (and its dimension): the linked
    // sketch keeps the circle for the projection, which names nothing; Undo
    // brings the name back.
    let text = std::fs::read_to_string(&common_file).unwrap();
    let mut source = Document::from_json_at(&text, &common_file, MockKernel::default()).unwrap();
    command(
        &mut source,
        json!({"cmd": "sketch.remove", "sketch": common_sketch, "items": [rod]}),
    );
    source.save_file(&common_file, FileFormat::Project).unwrap();
    let updated = part.update_link(Some(common), Some(designs)).unwrap();
    assert_eq!(updated.updated, [common], "{:?}", updated.messages);
    assert_eq!(names(&part, &sketches), some(&["Tube_Outer", "", &own, ""]));
    part.undo();
    assert_eq!(
        names(&part, &sketches),
        some(&["Tube_Outer", "Rod", &own, ""])
    );
}

#[test]
fn two_skeletons_drive_one_design_from_their_one_components() {
    let (parts, designs) = project("3537-two");
    // A sketch-only skeleton and a construction-only one, each in the
    // design's one component, placed away from the design's origin.
    let sketches = parts.join("sketches.mitcad");
    let planes = parts.join("planes.mitcad");
    skeleton(
        &sketches,
        Kind::Sketch,
        0.0,
        10.0,
        false,
        Some(Transform::translation([0.0, 0.0, 30.0])),
    );
    skeleton(
        &planes,
        Kind::Construction,
        4.0,
        0.0,
        false,
        Some(Transform::translation([0.0, 0.0, 30.0])),
    );
    let mut doc = Document::new(MockKernel::default());
    let (a, occurrence_a) = link(
        &mut doc,
        &sketches,
        &designs,
        Transform::translation([5.0, 0.0, 0.0]),
    );
    let (b, occurrence_b) = link(&mut doc, &planes, &designs, Transform::IDENTITY);
    // Each read as its one component: placed where the design places it.
    assert!(references(&doc, a).top && references(&doc, b).top);
    assert_eq!(doc.assembly().name(a), "sketches");
    let placed = doc.path_transform(&[occurrence_b]);
    assert!(near(placed.apply_point([0.0; 3]), [0.0, 0.0, 30.0]));
    let square = linked(&doc, a, "sketch", 0);
    let plane = linked(&doc, b, "construction_plane", 0);
    assert!(near(plane_origin(&doc, plane), [0.0, 0.0, 4.0]));
    let on_plane = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": plane.to_string(),
               "occurrence": occurrence_b.to_string()}),
    ));
    assert!(near(frame_origin(&doc, on_plane), [0.0, 0.0, 34.0]));
    let (target, block) = projected_block(&mut doc, square, occurrence_a);
    assert!(has_point(&doc, target, [15.0, 10.0]));
    let file = designs.join("holder.mitcad");
    doc.save_file(&file, FileFormat::Project).unwrap();

    // Both change; Update All Links takes both as one undo step.
    skeleton(
        &sketches,
        Kind::Sketch,
        0.0,
        6.0,
        false,
        Some(Transform::translation([0.0, 0.0, 30.0])),
    );
    skeleton(
        &planes,
        Kind::Construction,
        9.0,
        0.0,
        false,
        Some(Transform::translation([0.0, 0.0, 30.0])),
    );
    let updated = doc.update_link(None, Some(&designs)).unwrap();
    assert_eq!(updated.updated.len(), 2, "{:?}", updated.messages);
    assert!(near(frame_origin(&doc, on_plane), [0.0, 0.0, 39.0]));
    assert!(has_point(&doc, target, [11.0, 6.0]));
    assert!(doc.status(block).is_some_and(|s| s.is_ok()));
    assert_eq!(linked(&doc, b, "construction_plane", 0), plane);
    assert_eq!(linked(&doc, a, "sketch", 0), square);
    all_built(&doc);
}

#[test]
fn geometry_the_skeleton_lost_stays_while_this_design_uses_it() {
    let (parts, designs) = project("3537-gone");
    let skeleton_file = parts.join("skeleton.mitcad");
    skeleton(&skeleton_file, Kind::Both, 7.0, 10.0, true, None);
    let mut doc = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut doc, &skeleton_file, &designs, Transform::IDENTITY);
    let plane = linked(&doc, frame, "construction_plane", 0);
    let axis = linked(&doc, frame, "construction_axis", 0);
    let square = linked(&doc, frame, "sketch", 0);
    // A sketch on the plane; a projection of a curve of the second square.
    let on_plane = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": plane.to_string(),
               "occurrence": occurrence.to_string()}),
    ));
    let FeatureDef::Sketch(def) = &doc.feature(square).unwrap().def else {
        panic!("not a sketch");
    };
    let small = def
        .entities
        .iter()
        .rev()
        .find(|e| {
            e.axis.is_none()
                && !e.construction
                && !matches!(e.kind, mitcad_model::sketch::EntityKind::Point { .. })
        })
        .map(|e| e.id)
        .unwrap();
    let target = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xy"}),
    ));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target,
               "source": {"sketch": square, "curve": format!("c{}", small.0)},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    all_built(&doc);
    let file = designs.join("holder.mitcad");
    doc.save_file(&file, FileFormat::Project).unwrap();

    // The skeleton keeps only its first square: no plane, axis or point.
    skeleton(&skeleton_file, Kind::Sketch, 0.0, 10.0, false, None);
    let updated = doc.update_link(Some(frame), Some(&designs)).unwrap();
    let lines = updated.messages.join("\n");
    // The plane stays, where it was, and says why; the axis, which nothing
    // uses, goes.
    assert!(
        lines.contains("is not in ../parts/skeleton.mitcad as this design uses it"),
        "{lines}"
    );
    assert!(!lines.contains('F'), "no ids: {lines}");
    assert!(doc.feature(plane).is_some());
    assert!(near(plane_origin(&doc, plane), [0.0, 0.0, 7.0]));
    assert!(doc.feature(axis).is_none());
    let kept = references(&doc, frame);
    assert!(kept.items.iter().any(|r| r.feature == plane && r.gone));
    // The lost curve stays for the projection, the sketch marked too.
    assert!(kept.items.iter().any(|r| r.feature == square && r.gone));
    let FeatureDef::Sketch(def) = &doc.feature(square).unwrap().def else {
        panic!("not a sketch");
    };
    assert!(def.entities.iter().any(|e| e.id == small));
    assert!(near(frame_origin(&doc, on_plane), [0.0, 0.0, 7.0]));
    all_built(&doc);

    // Said again when the design opens, until it is repaired.
    doc.save_file(&file, FileFormat::Project).unwrap();
    let (_, messages) = open(&file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("as this design uses it")),
        "{messages:?}"
    );

    // A missing file keeps everything, with a line naming the component.
    std::fs::rename(&skeleton_file, parts.join("moved.mitcad")).unwrap();
    let missing = doc.update_link(Some(frame), Some(&designs)).unwrap();
    let lines = missing.messages.join("\n");
    assert!(
        lines.contains("skeleton: cannot read ../parts/skeleton.mitcad")
            && lines.contains("keeps the sketches and construction geometry"),
        "{lines}"
    );
    assert!(doc.feature(plane).is_some() && doc.feature(square).is_some());
    assert!(doc.component_bodies(frame).is_empty());
}

#[test]
fn a_design_that_links_back_is_found_before_it_is_inserted() {
    let (parts, designs) = project("3537-cycle");
    let skeleton_file = parts.join("skeleton.mitcad");
    skeleton(&skeleton_file, Kind::Both, 7.0, 10.0, false, None);
    let mut part = Document::new(MockKernel::default());
    link(&mut part, &skeleton_file, &designs, Transform::IDENTITY);
    let part_file = designs.join("part.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();
    // The part inserted into the skeleton would link the skeleton back.
    let skeleton_doc = Document::new(MockKernel::default());
    let check = query(
        &skeleton_doc,
        json!({"query": "link_check", "path": part_file, "base": parts,
               "design": skeleton_file}),
    );
    let back = check["back"].as_array().expect("links back");
    assert_eq!(back.len(), 2, "{check}");
}

#[test]
fn body_links_copies_and_empty_designs_are_as_before() {
    let (parts, designs) = project("3537-unchanged");
    // A design with a body links its bodies, without references.
    let block_file = parts.join("block.mitcad");
    let mut block = Document::new(MockKernel::default());
    let sketch = block.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = block
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    block
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    block.save_file(&block_file, FileFormat::Project).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (linked_block, _) = link(&mut doc, &block_file, &designs, Transform::IDENTITY);
    let link = doc
        .assembly()
        .component(linked_block)
        .and_then(|c| c.link.clone())
        .unwrap();
    assert!(link.references.is_none());
    assert_eq!(doc.component_bodies(linked_block).len(), 1);
    assert_eq!(
        doc.features()
            .filter(|f| f.component == linked_block)
            .count(),
        1
    );

    // A skeleton inserted as a copy keeps its history, editable.
    let skeleton_file = parts.join("skeleton.mitcad");
    skeleton(&skeleton_file, Kind::Both, 7.0, 10.0, false, None);
    let options = InsertOptions {
        base: Some(designs.clone()),
        link: false,
        ..InsertOptions::default()
    };
    let (copy, _) = doc
        .insert_component(skeleton_file.to_str().unwrap(), &options)
        .unwrap();
    let component = doc.assembly().component(copy).unwrap();
    assert!(component.link.is_none());
    let FeatureDef::Sketch(def) = &doc
        .features()
        .find(|f| f.component == copy && f.def.type_name() == "sketch")
        .unwrap()
        .def
    else {
        panic!("not a sketch");
    };
    assert!(!def.dimensions.is_empty(), "the copy keeps its dimensions");

    // A design with nothing to link is refused as before.
    let empty_file = parts.join("empty.mitcad");
    Document::new(MockKernel::default())
        .save_file(&empty_file, FileFormat::Project)
        .unwrap();
    let error = doc
        .insert_component(
            empty_file.to_str().unwrap(),
            &InsertOptions {
                base: Some(designs.clone()),
                ..InsertOptions::default()
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no bodies to show"), "{error}");
}
