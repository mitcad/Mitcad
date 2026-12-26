// SPDX-License-Identifier: MIT
//! Assembly projections, the follow-up of mitcad#3496 (mitcad#3557), with
//! the mock kernel. Designs in one folder: `part.mitcad` (one block, the
//! design edited in place) linked into `holder.mitcad`, which holds a plate
//! of its own (a block in the component Plate) and places the part at
//! x = 100.
//!
//! - A vertex of the plate is linked with Link to Assembly, by the
//!   holder's name, and Update Assembly Projections moves its point.
//! - The holder's name of the picked face or edge is the one of the item
//!   with the picked one's geometry moved back, not the one the kernel
//!   lists in the same place; geometry the holder has nowhere is refused.
//! - Circular references through other designs: another design whose own
//!   projection comes from the part (A projects from B, whose geometry
//!   follows A) is refused at Link to Assembly and is not updated; a
//!   placement of the part inside a subassembly is refused, while the
//!   plate and the subassembly's own body stay linkable.

use mitcad_model_commands::prelude::*;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, OccurrencePath, SketchDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::sketch::EntityKind;
use mitcad_model::sketch::assembly_projection::AssemblyNames;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FaceName, FileFormat, InsertOptions, TopoName, VertexName};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};
use mitcad_model_commands::AssemblyProjectionRequest;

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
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

/// A design of one block at the origin, saved as `path`.
fn one_block(path: &Path) {
    let mut design = Document::new(MockKernel::default());
    block(&mut design, 0.0);
    design.save_file(path, FileFormat::Single).unwrap();
}

/// `file` linked into `holder` at x = `x`: its component and occurrence.
fn link(
    holder: &mut Document<MockKernel>,
    dir: &Path,
    file: &Path,
    x: f64,
) -> (ComponentUid, OccurrenceUid) {
    let options = InsertOptions {
        base: Some(dir.to_path_buf()),
        transform: Transform::translation([x, 0.0, 0.0]),
        ..InsertOptions::default()
    };
    holder
        .insert_component(file.to_str().unwrap(), &options)
        .unwrap()
}

/// A holder with a plate of its own (the component Plate), not saved yet.
fn holder_with_plate() -> Document<MockKernel> {
    let mut holder = Document::new(MockKernel::default());
    holder
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut holder, 0.0);
    holder.activate_component(ComponentUid::ROOT).unwrap();
    holder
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

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

fn shifted(p: [f64; 3], dx: f64) -> [f64; 3] {
    [p[0] + dx, p[1], p[2]]
}

/// Starts editing `component` of `holder` (saved as `holder_file`) in
/// place in `linked`: the answer of `begin_edit_in_place`.
fn begin(
    linked: &mut Document<MockKernel>,
    holder: &Document<MockKernel>,
    holder_file: &Path,
    component: ComponentUid,
) -> Value {
    let request = json!({"component": component.to_string(), "holder": "holder.mitcad",
                         "path": holder_file});
    let answer = begin_edit_in_place(linked, holder, &request.to_string())
        .unwrap_or_else(|e| panic!("begin: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn finish(
    holder: &mut Document<MockKernel>,
    linked: &mut Document<MockKernel>,
    dir: &Path,
    component: ComponentUid,
) {
    let request = json!({"component": component.to_string(), "base": dir});
    finish_edit_in_place(holder, linked, &request.to_string())
        .unwrap_or_else(|e| panic!("finish: {e}"));
}

/// Of the holder's bodies the design edited in place as `own` shows (in
/// the order `in_place_context` gives them), the place of the first one
/// `wanted` takes, and that body in the holder.
fn shown(
    holder: &Document<MockKernel>,
    own: ComponentUid,
    wanted: impl Fn(&[OccurrenceUid], ComponentUid) -> bool,
) -> (usize, BodyUid) {
    let a = holder.assembly();
    holder
        .instances()
        .into_iter()
        .filter(|i| {
            i.visible
                && !i
                    .path
                    .iter()
                    .any(|o| a.occurrence(*o).is_some_and(|o| o.component == own))
                && holder.body_shape(i.body).is_some()
        })
        .enumerate()
        .find(|(_, i)| wanted(&i.path, i.component))
        .map(|(k, i)| (k, i.body))
        .expect("the body is shown around the design")
}

/// The names of a body's faces, as its document's kernel lists them.
fn face_names(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    let shape = doc.body_shape(body).expect("the body");
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|f| f.names[0].clone())
        .collect()
}

/// The names of a body's edges, as its document's kernel lists them.
fn edge_names(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    let shape = doc.body_shape(body).expect("the body");
    doc.kernel()
        .edges(shape)
        .unwrap()
        .into_iter()
        .map(|e| e.name.expect("a named edge"))
        .collect()
}

/// A vertex where the first three faces of `faces` meet.
fn vertex(faces: &[String]) -> String {
    VertexName::new(faces[..3].iter().map(|f| f.parse::<FaceName>().unwrap()))
        .unwrap()
        .to_string()
}

fn body_of(begun: &Value, k: usize) -> BodyUid {
    begun["bodies"][k].as_str().unwrap().parse().unwrap()
}

fn sketch_def(doc: &Document<MockKernel>, sketch: FeatureUid) -> SketchDef {
    match doc
        .features()
        .find(|f| f.uid == sketch)
        .map(|f| f.def.clone())
    {
        Some(FeatureDef::Sketch(def)) => def,
        _ => panic!("{sketch} is not a sketch"),
    }
}

/// Where the point of the sketch's first assembly projection is.
fn projected_point(doc: &Document<MockKernel>, sketch: FeatureUid) -> [f64; 2] {
    let def = sketch_def(doc, sketch);
    let uid = def.assembly_projections[0].entities[0].uid();
    match def.entity(uid).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => *at,
        other => panic!("not a point: {other:?}"),
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// A new sketch on XY in the design edited in place.
fn new_sketch(linked: &mut Document<MockKernel>) -> FeatureUid {
    let made = command(linked, json!({"cmd": "sketch.create"}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// Project of `source` on `body` of the assembly, with Link to Assembly
/// or without.
fn project(sketch: FeatureUid, source: &str, body: BodyUid, begun: &Value, link: bool) -> Value {
    json!({"cmd": "sketch.project", "sketch": sketch, "source": source, "body": body,
           "linked": true, "assembly_link": link, "occurrence": begun["occurrence"]})
}

struct Pair {
    dir: PathBuf,
    holder: PathBuf,
    part: PathBuf,
    component: ComponentUid,
    occurrence: OccurrenceUid,
}

/// The part and the holder with its plate, the part at x = 100, saved.
fn pair(name: &str) -> Pair {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let part = dir.join("part.mitcad");
    one_block(&part);
    let mut holder = holder_with_plate();
    let (component, occurrence) = link(&mut holder, &dir, &part, 100.0);
    let path = dir.join("holder.mitcad");
    holder.save_file(&path, FileFormat::Single).unwrap();
    Pair {
        dir,
        holder: path,
        part,
        component,
        occurrence,
    }
}

#[test]
fn a_vertex_of_the_assembly_is_linked_and_follows_an_update() {
    let pair = pair("3557-vertex");
    let mut holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = begin(&mut linked, &holder, &pair.holder, pair.component);
    // The plate: the first body shown (moved by -100 along x).
    let (k, plate) = shown(&holder, pair.component, |_, c| c != pair.component);
    let body = body_of(&begun, k);
    let theirs = face_names(&holder, plate);
    let ours = face_names(&linked, body);
    // Each of the three faces at the corner has a curve of its own; the
    // holder's are the copy's moved back by 100 along x.
    {
        let mut curves = linked.kernel().named_curves.borrow_mut();
        for (i, (start, end)) in [
            ([-100.0, 0.0, 5.0], [-90.0, 0.0, 5.0]),
            ([-100.0, 0.0, 0.0], [-100.0, 10.0, 0.0]),
            ([-100.0, 0.0, 0.0], [-100.0, 0.0, 5.0]),
        ]
        .into_iter()
        .enumerate()
        {
            curves.insert(ours[i].clone(), line(start, end));
            curves.insert(
                theirs[i].clone(),
                line(shifted(start, 100.0), shifted(end, 100.0)),
            );
        }
        curves.insert(vertex(&ours), Curve3::Point([-97.0, 3.0, 5.0]));
        curves.insert(vertex(&theirs), Curve3::Point([3.0, 3.0, 5.0]));
    }
    let sketch = new_sketch(&mut linked);
    let projected = command(
        &mut linked,
        project(sketch, &vertex(&ours), body, &begun, true),
    );
    assert_eq!(projected["assembly_projections"], json!(1), "{projected}");
    // Recorded by the holder's name of the vertex.
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    let record = &s["assembly_projections"][0];
    assert_eq!(record["source"], json!(vertex(&theirs)), "{s}");
    assert_eq!(record["assembly"], json!("holder.mitcad"), "{s}");
    assert_eq!(s["projections"], json!([]), "{s}");
    assert!(near(projected_point(&linked, sketch), [-97.0, 3.0]));
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    linked.mark_saved();
    finish(&mut holder, &mut linked, &pair.dir, pair.component);

    // The corner moves 3 mm along x in the plate; both designs opened
    // again: Update Assembly Projections moves the point.
    let mut part = open(&pair.part);
    assert!(near(projected_point(&part, sketch), [-97.0, 3.0]));
    let holder = open(&pair.holder);
    holder
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(vertex(&theirs), Curve3::Point([6.0, 3.0, 5.0]));
    let lists = query(
        &part,
        json!({"query": "assembly_projections", "design": pair.part}),
    );
    let list = &lists["assemblies"][0];
    let sources = query(
        &holder,
        json!({"query": "assembly_projection_sources", "requests": list["requests"]}),
    );
    assert_eq!(sources["sources"][0]["problem"], Value::Null, "{sources}");
    let updated = command(
        &mut part,
        json!({"cmd": "update_assembly_projections", "assembly": list["assembly"],
               "file": pair.holder, "sources": sources["sources"]}),
    );
    assert_eq!(updated["updated"], json!([sketch]), "{updated}");
    assert!(
        near(projected_point(&part, sketch), [-94.0, 3.0]),
        "{:?}",
        projected_point(&part, sketch)
    );
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn the_holders_names_are_found_by_geometry_not_by_listing_order() {
    let pair = pair("3557-names");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = begin(&mut linked, &holder, &pair.holder, pair.component);
    let (k, plate) = shown(&holder, pair.component, |_, c| c != pair.component);
    let body = body_of(&begun, k);
    let (theirs, ours) = (face_names(&holder, plate), face_names(&linked, body));
    let (their_edges, our_edges) = (edge_names(&holder, plate), edge_names(&linked, body));
    {
        let mut curves = linked.kernel().named_curves.borrow_mut();
        // The copy's first face is the holder's second one: the holder's
        // first face is elsewhere.
        curves.insert(ours[0].clone(), circle([-97.0, 3.0, 5.0]));
        curves.insert(theirs[0].clone(), circle([7.0, 7.0, 5.0]));
        curves.insert(theirs[1].clone(), circle([3.0, 3.0, 5.0]));
        // The copy's first edge is the holder's third one.
        curves.insert(
            our_edges[0].clone(),
            line([-100.0, 2.0, 5.0], [-90.0, 2.0, 5.0]),
        );
        curves.insert(
            their_edges[0].clone(),
            line([0.0, 8.0, 5.0], [10.0, 8.0, 5.0]),
        );
        curves.insert(
            their_edges[2].clone(),
            line([0.0, 2.0, 5.0], [10.0, 2.0, 5.0]),
        );
        // The copy's third face has a circle the holder has nowhere.
        curves.insert(ours[2].clone(), circle([-95.0, 5.0, 5.0]));
    }
    let sketch = new_sketch(&mut linked);
    let face = command(&mut linked, project(sketch, &ours[0], body, &begun, true));
    assert_eq!(face["assembly_projections"], json!(1), "{face}");
    let edge = command(
        &mut linked,
        project(sketch, &our_edges[0], body, &begun, true),
    );
    assert_eq!(edge["assembly_projections"], json!(1), "{edge}");
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    let sources: Vec<&Value> = s["assembly_projections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["source"])
        .collect();
    assert_eq!(sources, [&json!(theirs[1]), &json!(their_edges[2])], "{s}");
    // Nothing of the holder has the third face's geometry: refused in
    // words, nothing bound by the place the kernel lists it in.
    let depth = linked.undo_depth();
    let error = refused(&mut linked, project(sketch, &ours[2], body, &begun, true));
    assert!(error.contains("no lasting name in the assembly"), "{error}");
    assert_eq!(linked.undo_depth(), depth);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_cycle_through_another_designs_projection_is_refused_and_not_updated() {
    // B (other.mitcad) is linked beside the part at x = -100.
    let pair = pair("3557-through");
    let other = pair.dir.join("other.mitcad");
    one_block(&other);
    let mut holder = open(&pair.holder);
    let (b, b_at) = link(&mut holder, &pair.dir, &other, -100.0);
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();

    // B edited in place projects the part's face with Link to Assembly:
    // B's geometry follows the part.
    let mut holder = open(&pair.holder);
    let mut b_doc = open(&other);
    let begun = begin(&mut b_doc, &holder, &pair.holder, b);
    let (k, part_body) = shown(&holder, b, |_, c| c == pair.component);
    let body = body_of(&begun, k);
    let theirs = face_names(&holder, part_body)[0].clone();
    let ours = face_names(&b_doc, body)[0].clone();
    {
        // The part's face, moved from the part's place (x = 100) into B's
        // coordinates (B at x = -100).
        let mut curves = b_doc.kernel().named_curves.borrow_mut();
        curves.insert(ours.clone(), circle([203.0, 3.0, 5.0]));
        curves.insert(theirs.clone(), circle([3.0, 3.0, 5.0]));
    }
    let b_sketch = new_sketch(&mut b_doc);
    let linked_b = command(&mut b_doc, project(b_sketch, &ours, body, &begun, true));
    assert_eq!(linked_b["assembly_projections"], json!(1), "{linked_b}");
    b_doc.save_file(&other, FileFormat::Single).unwrap();
    b_doc.mark_saved();
    finish(&mut holder, &mut b_doc, &pair.dir, b);
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();

    // The part edited in place: B's body is made from the part through
    // B's projection, so linking it is refused in words.
    let holder = open(&pair.holder);
    let mut part = open(&pair.part);
    let begun = begin(&mut part, &holder, &pair.holder, pair.component);
    let (k, b_body) = shown(&holder, pair.component, |_, c| c == b);
    let body = body_of(&begun, k);
    let face = face_names(&part, body)[0].clone();
    part.kernel()
        .named_curves
        .borrow_mut()
        .insert(face.clone(), circle([-197.0, 3.0, 5.0]));
    let sketch = new_sketch(&mut part);
    let depth = part.undo_depth();
    let error = refused(&mut part, project(sketch, &face, body, &begun, true));
    assert!(error.contains("circular reference"), "{error}");
    assert!(error.contains("through another design"), "{error}");
    assert_eq!(part.undo_depth(), depth);
    // Without Link to Assembly the pick is fixed where it is, as before.
    let fixed = command(&mut part, project(sketch, &face, body, &begun, false));
    assert!(
        fixed["in_place_notices"]
            .to_string()
            .contains("fixed where it is now"),
        "{fixed}"
    );

    // A projection of B's body recorded before: the assembly does not give
    // its source, and says why.
    let request = AssemblyProjectionRequest {
        sketch,
        index: 0,
        component: pair.component,
        edited: OccurrencePath(vec![pair.occurrence]),
        occurrence: OccurrencePath(vec![b_at]),
        body: b_body,
        source: face_names(&holder, b_body)[0].parse::<TopoName>().unwrap(),
        outline: false,
        direction: [0.0, 0.0, 1.0],
        design: Some(pair.part.clone()),
        names: AssemblyNames::default(),
        check_names: false,
    };
    let sources = holder.assembly_projection_sources(&[request]);
    let problem = sources[0].problem.clone().unwrap_or_default();
    assert!(problem.contains("through another design"), "{sources:?}");
    assert!(sources[0].curves.is_empty(), "{sources:?}");
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_placement_of_the_design_inside_a_subassembly_is_a_circular_reference() {
    // sub.mitcad: a block of its own and the part linked at x = 50; linked
    // into the holder at x = -100 with its components.
    let pair = pair("3557-nested");
    let sub = pair.dir.join("sub.mitcad");
    {
        let mut design = Document::new(MockKernel::default());
        block(&mut design, 0.0);
        link(&mut design, &pair.dir, &pair.part, 50.0);
        design.save_file(&sub, FileFormat::Single).unwrap();
    }
    let mut holder = open(&pair.holder);
    let (c, c_at) = link(&mut holder, &pair.dir, &sub, -100.0);
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();

    let holder = open(&pair.holder);
    let mut part = open(&pair.part);
    let begun = begin(&mut part, &holder, &pair.holder, pair.component);
    let sketch = new_sketch(&mut part);
    let own = pair.component;
    // The part again, inside the subassembly: a component of its own there,
    // without a link of its own.
    let (k, _) = shown(&holder, own, |path, _| path.len() == 2 && path[0] == c_at);
    let body = body_of(&begun, k);
    let face = face_names(&part, body)[0].clone();
    part.kernel()
        .named_curves
        .borrow_mut()
        .insert(face.clone(), circle([-47.0, 3.0, 5.0]));
    let depth = part.undo_depth();
    let error = refused(&mut part, project(sketch, &face, body, &begun, true));
    assert!(error.contains("circular reference"), "{error}");
    assert!(error.contains("through another design"), "{error}");
    assert_eq!(part.undo_depth(), depth);

    // The plate (the holder's own) and the subassembly's own block are not
    // made from the part: both link. Into the part's coordinates the plate
    // moves by -100 along x, the subassembly's block (at x = -100) by -200.
    let (plate_at, plate) = shown(&holder, own, |path, comp| path.len() == 1 && comp != c);
    let (block_at, sub_block) = shown(&holder, own, |path, comp| path == [c_at] && comp == c);
    for (k, theirs, at, dx) in [
        (plate_at, plate, [3.0, 3.0, 5.0], -100.0),
        (block_at, sub_block, [4.0, 4.0, 5.0], -200.0),
    ] {
        let body = body_of(&begun, k);
        let ours = face_names(&part, body)[0].clone();
        let name = face_names(&holder, theirs)[0].clone();
        {
            let mut curves = part.kernel().named_curves.borrow_mut();
            curves.insert(ours.clone(), circle(shifted(at, dx)));
            curves.insert(name, circle(at));
        }
        let linked = command(&mut part, project(sketch, &ours, body, &begun, true));
        assert_eq!(linked["assembly_projections"], json!(1), "{linked}");
    }
    assert_eq!(sketch_def(&part, sketch).assembly_projections.len(), 2);
    let _ = std::fs::remove_dir_all(&pair.dir);
}
