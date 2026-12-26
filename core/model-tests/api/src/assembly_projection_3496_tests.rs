// SPDX-License-Identifier: MIT
//! Assembly projections (mitcad#3496) with the mock kernel: `holder.mitcad`
//! holds a plate (a block in the component Plate) and links `part.mitcad`
//! (one block) at x = 100. The part, edited in place, projects a round
//! edge of the plate (a hole's place; the mock gives a face's curves by
//! name) with Link to Assembly: the projection stays linked to the
//! holder's file, with the plate's face by the holder's name; the part
//! opens on its own with the circle where it was; Update Assembly
//! Projections moves it to where the hole is now, a feature on it keeping
//! its profile; the placement it was made in stays its reference, another
//! placement and another assembly do not take it; a moved assembly is
//! repaired deliberately, another assembly's geometry refused; a second
//! placement of the part itself is a circular reference; Freeze
//! Projection keeps the circle where it is, fixed, and Undo links it again.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::sketch::EntityKind;
use mitcad_model::test_support::{extrude, fails_and_leaves_redo, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};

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

/// An assembly that holds a plate of its own (named `plate`) and links the
/// part, saved as `name` in `dir`; the part's component and occurrence.
fn assembly(
    dir: &Path,
    name: &str,
    plate: &str,
    part: &Path,
) -> (PathBuf, ComponentUid, OccurrenceUid) {
    let mut holder = Document::new(MockKernel::default());
    holder
        .create_component(Some(plate), Transform::IDENTITY, true)
        .unwrap();
    block(&mut holder, 0.0);
    holder.activate_component(ComponentUid::ROOT).unwrap();
    let options = InsertOptions {
        base: Some(dir.to_path_buf()),
        transform: Transform::translation([100.0, 0.0, 0.0]),
        ..InsertOptions::default()
    };
    let (component, occurrence) = holder
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    let path = dir.join(name);
    holder.save_file(&path, FileFormat::Single).unwrap();
    (path, component, occurrence)
}

struct Pair {
    dir: PathBuf,
    holder: PathBuf,
    part: PathBuf,
    component: ComponentUid,
    occurrence: OccurrenceUid,
}

fn pair(name: &str) -> Pair {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let part = dir.join("part.mitcad");
    let mut design = Document::new(MockKernel::default());
    block(&mut design, 0.0);
    design.save_file(&part, FileFormat::Single).unwrap();
    let (holder, component, occurrence) = assembly(&dir, "holder.mitcad", "Plate", &part);
    Pair {
        dir,
        holder,
        part,
        component,
        occurrence,
    }
}

impl Pair {
    fn begin(&self, linked: &mut Document<MockKernel>, holder: &Document<MockKernel>) -> Value {
        let request = json!({"component": self.component.to_string(), "holder": "holder.mitcad",
                             "path": self.holder});
        let answer = begin_edit_in_place(linked, holder, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}"));
        serde_json::from_str(&answer).unwrap()
    }

    fn finish(&self, holder: &mut Document<MockKernel>, linked: &mut Document<MockKernel>) {
        let request = json!({"component": self.component.to_string(), "base": self.dir});
        finish_edit_in_place(holder, linked, &request.to_string())
            .unwrap_or_else(|e| panic!("finish: {e}"));
    }
}

/// The plate's body in the holder and the name the holder gives its first
/// face (the face the part's first face of the assembly is).
fn plate_face(holder: &Document<MockKernel>, part: ComponentUid) -> String {
    let instance = holder
        .instances()
        .into_iter()
        .find(|i| i.component != part)
        .expect("the plate");
    let shape = holder.body_shape(instance.body).unwrap();
    holder.kernel().faces(shape).unwrap()[0].names[0].clone()
}

fn sketch_entities(doc: &Document<MockKernel>, sketch: FeatureUid) -> FeatureDef {
    doc.features()
        .find(|f| f.uid == sketch)
        .map(|f| f.def.clone())
        .expect("the sketch")
}

/// The sketch's circle and its centre.
fn the_circle(doc: &Document<MockKernel>, sketch: FeatureUid) -> (EntityUid, [f64; 2]) {
    let FeatureDef::Sketch(def) = sketch_entities(doc, sketch) else {
        panic!("not a sketch");
    };
    for e in &def.entities {
        if let EntityKind::Circle { center, .. } = &e.kind
            && let Some(EntityKind::Point { at }) = def.entity(*center).map(|c| c.kind.clone())
        {
            return (e.id, at);
        }
    }
    panic!("no circle in {def:?}");
}

fn assembly_projections(doc: &Document<MockKernel>, sketch: FeatureUid) -> usize {
    match sketch_entities(doc, sketch) {
        FeatureDef::Sketch(def) => def.assembly_projections.len(),
        _ => 0,
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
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

/// Update Assembly Projections as the application runs it: the design's
/// list, the sources from `holder` (read from `file`), the update.
fn update(
    design: &mut Document<MockKernel>,
    design_file: &Path,
    holder: &Document<MockKernel>,
    file: &Path,
    repair: Option<&str>,
) -> Result<Value, String> {
    let lists = query(
        design,
        json!({"query": "assembly_projections", "design": design_file}),
    );
    let list = &lists["assemblies"][0];
    let assembly = repair.map_or_else(
        || list["assembly"].as_str().unwrap().to_owned(),
        str::to_owned,
    );
    let sources = query(
        holder,
        json!({"query": "assembly_projection_sources", "requests": list["requests"],
               "check_names": repair.is_some()}),
    );
    let command = json!({"cmd": "update_assembly_projections", "assembly": assembly,
                         "file": file, "repair": repair.is_some(),
                         "sources": sources["sources"]});
    design
        .command(&command.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

/// The part edited in place projects the plate's face (a circle at x = 3,
/// y = 3 in the plate, x = -97 in the part's coordinates) with Link to
/// Assembly, and extrudes it; saved and finished. The sketch's uid.
fn linked_hole(pair: &Pair, holder: &mut Document<MockKernel>) -> FeatureUid {
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, holder);
    let body = begun["bodies"][0].as_str().unwrap().to_owned();
    let feature = begun["feature"].as_str().unwrap();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    let face = format!("{feature}:import(0)");
    {
        // The holder's face is found by its geometry moved into the part
        // (mitcad#3557): the holder's circle at x = 3 is the copy's at -97.
        let mut curves = linked.kernel().named_curves.borrow_mut();
        curves.insert(face.clone(), circle([-97.0, 3.0, 5.0]));
        curves.insert(plate_face(holder, pair.component), circle([3.0, 3.0, 5.0]));
    }
    let made = command(&mut linked, json!({"cmd": "sketch.create"}));
    let sketch: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    let projected = command(
        &mut linked,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": true, "assembly_link": true, "occurrence": occurrence}),
    );
    assert_eq!(projected["assembly_projections"], json!(1), "{projected}");
    let notices = projected["in_place_notices"].to_string();
    assert!(notices.contains("stays linked"), "{projected}");
    assert!(!notices.contains("fixed where it is now"), "{projected}");
    // Recorded with the holder's names, not the copy's; no linked
    // projection of the assembly is left in the design.
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    let record = &s["assembly_projections"][0];
    assert_eq!(record["assembly"], json!("holder.mitcad"), "{s}");
    assert_eq!(
        record["source"],
        json!(plate_face(holder, pair.component)),
        "{s}"
    );
    assert_eq!(record["component"], json!(pair.component), "{s}");
    assert_eq!(record["edited"], json!(pair.occurrence), "{s}");
    assert_eq!(s["projections"], json!([]), "{s}");
    assert!(near(the_circle(&linked, sketch).1, [-97.0, 3.0]));
    // A feature on the circle.
    let region: RegionKey = s["regions"][0]["key"].as_str().unwrap().parse().unwrap();
    linked
        .add_feature(&extrude(sketch, &[&region], 2.0, "new_body", &[]), None)
        .unwrap();
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    linked.mark_saved();
    pair.finish(holder, &mut linked);
    sketch
}

#[test]
fn a_linked_hole_projection_follows_its_source_after_an_update() {
    let pair = pair("3496-follow");
    let mut holder = open(&pair.holder);
    let sketch = linked_hole(&pair, &mut holder);

    // The part opens on its own: the circle where it was, all built.
    let mut part = open(&pair.part);
    assert!(part.assembly().components.is_empty());
    assert_eq!(assembly_projections(&part, sketch), 1);
    assert!(near(the_circle(&part, sketch).1, [-97.0, 3.0]));
    all_built(&part);
    let lists = query(
        &part,
        json!({"query": "assembly_projections", "design": pair.part}),
    );
    assert_eq!(
        lists["assemblies"][0]["file"],
        json!(pair.holder),
        "{lists}"
    );

    // The hole moves 3 mm along x in the plate; both designs opened again.
    let holder = open(&pair.holder);
    let name = plate_face(&holder, pair.component);
    holder
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(name, circle([6.0, 3.0, 5.0]));
    let updated = update(&mut part, &pair.part, &holder, &pair.holder, None).unwrap();
    assert_eq!(
        updated["label"],
        json!("Update Assembly Projections"),
        "{updated}"
    );
    assert_eq!(updated["updated"], json!([sketch]), "{updated}");
    let (curve, center) = the_circle(&part, sketch);
    assert!(near(center, [-94.0, 3.0]), "{center:?}");
    // The feature on it keeps its profile (the curve's id stays).
    all_built(&part);
    // Nothing changed since: no undo step.
    let depth = part.undo_depth();
    let again = update(&mut part, &pair.part, &holder, &pair.holder, None).unwrap();
    assert_eq!(again["label"], Value::Null, "{again}");
    assert_eq!(part.undo_depth(), depth);
    // Undo takes the update back.
    assert_eq!(part.undo().as_deref(), Some("Update Assembly Projections"));
    assert!(near(the_circle(&part, sketch).1, [-97.0, 3.0]));
    assert!(part.redo().is_some());

    // Freeze Projection: the circle stays where it is, fixed, no longer
    // linked; Undo links it again.
    let frozen = command(
        &mut part,
        json!({"cmd": "sketch.freeze_projection", "sketch": sketch,
               "entities": [format!("c{}", curve.0)]}),
    );
    assert_eq!(frozen["assembly"], json!(1), "{frozen}");
    assert_eq!(assembly_projections(&part, sketch), 0);
    let FeatureDef::Sketch(def) = sketch_entities(&part, sketch) else {
        panic!("not a sketch");
    };
    let entity = def.entity(curve).unwrap();
    assert!(entity.fixed && entity.reference, "{entity:?}");
    assert!(near(the_circle(&part, sketch).1, [-94.0, 3.0]));
    all_built(&part);
    // Saved, it opens on its own with nothing to update.
    part.save_file(&pair.part, FileFormat::Single).unwrap();
    let reopened = open(&pair.part);
    all_built(&reopened);
    let lists = query(
        &reopened,
        json!({"query": "assembly_projections", "design": pair.part}),
    );
    assert_eq!(lists["assemblies"], json!([]), "{lists}");
    assert!(part.undo().is_some());
    assert_eq!(assembly_projections(&part, sketch), 1);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn the_chosen_placement_stays_the_reference_and_a_moved_assembly_is_repaired() {
    let pair = pair("3496-reuse");
    // A second placement of the part, at x = 200.
    let mut holder = open(&pair.holder);
    let second = holder
        .copy_occurrence(
            pair.occurrence,
            Some(Transform::translation([200.0, 0.0, 0.0])),
        )
        .unwrap();
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();
    let mut holder = open(&pair.holder);
    let sketch = linked_hole(&pair, &mut holder);
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();
    let mut part = open(&pair.part);
    let name = plate_face(&holder, pair.component);

    // The second placement moves: the projection is not about it.
    let mut holder = open(&pair.holder);
    holder
        .set_occurrence_transform(second, Transform::translation([250.0, 0.0, 0.0]), false)
        .unwrap();
    holder
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(name.clone(), circle([3.0, 3.0, 5.0]));
    let same = update(&mut part, &pair.part, &holder, &pair.holder, None).unwrap();
    assert_eq!(same["label"], Value::Null, "{same}");
    assert!(near(the_circle(&part, sketch).1, [-97.0, 3.0]));
    // The placement it was made in moves 10 mm: the plate is 10 mm further
    // away from the part.
    holder
        .set_occurrence_transform(
            pair.occurrence,
            Transform::translation([110.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    let moved = update(&mut part, &pair.part, &holder, &pair.holder, None).unwrap();
    assert_eq!(moved["updated"], json!([sketch]), "{moved}");
    assert!(near(the_circle(&part, sketch).1, [-107.0, 3.0]));
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();

    // The plate's body gone from the assembly: the circle keeps its last
    // geometry, and the line says why in words.
    let emptied = open(&pair.holder);
    emptied.kernel().named_curves.borrow_mut().clear();
    let kept = update(&mut part, &pair.part, &emptied, &pair.holder, None).unwrap();
    assert_eq!(kept["label"], Value::Null, "{kept}");
    assert!(
        kept["messages"][0]
            .as_str()
            .unwrap()
            .contains("keeps its last geometry"),
        "{kept}"
    );
    assert!(near(the_circle(&part, sketch).1, [-107.0, 3.0]));

    // The assembly moved: the design says it is not there and keeps the
    // circle; a repair with the moved file binds it there again.
    let moved_file = pair.dir.join("holder-moved.mitcad");
    std::fs::rename(&pair.holder, &moved_file).unwrap();
    let lists = query(
        &part,
        json!({"query": "assembly_projections", "design": pair.part}),
    );
    let list = &lists["assemblies"][0];
    assert_eq!(list["file"], Value::Null, "{lists}");
    assert!(
        list["problem"].as_str().unwrap().contains("not there"),
        "{lists}"
    );
    // Another assembly with other components is refused.
    let (other, _, _) = assembly(&pair.dir, "other.mitcad", "Base", &pair.part);
    let other_doc = open(&other);
    other_doc.kernel().named_curves.borrow_mut().insert(
        plate_face(&other_doc, pair.component),
        circle([3.0, 3.0, 5.0]),
    );
    let wrong = update(
        &mut part,
        &pair.part,
        &other_doc,
        &other,
        Some("holder.mitcad"),
    )
    .unwrap_err();
    assert!(wrong.contains("cannot take the place"), "{wrong}");
    let repaired_doc = open(&moved_file);
    repaired_doc
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(name, circle([3.0, 3.0, 5.0]));
    let repaired = update(
        &mut part,
        &pair.part,
        &repaired_doc,
        &moved_file,
        Some("holder.mitcad"),
    )
    .unwrap();
    assert_eq!(
        repaired["label"],
        json!("Repair Assembly Projections"),
        "{repaired}"
    );
    let s = query(&part, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(
        s["assembly_projections"][0]["assembly"],
        json!("holder-moved.mitcad"),
        "{s}"
    );
    all_built(&part);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_circular_reference_is_refused_and_unlinked_picks_stay_fixed() {
    let pair = pair("3496-circular");
    // The part linked a second time as a component of its own.
    let mut holder = open(&pair.holder);
    let options = InsertOptions {
        base: Some(pair.dir.clone()),
        transform: Transform::translation([200.0, 0.0, 0.0]),
        name: Some("part again".to_owned()),
        ..InsertOptions::default()
    };
    holder
        .insert_component(pair.part.to_str().unwrap(), &options)
        .unwrap();
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, &holder);
    let feature = begun["feature"].as_str().unwrap().to_owned();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    let bodies: Vec<String> = begun["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(bodies.len(), 2, "{begun}");
    // The second body of the assembly is the part again; its faces come
    // after the plate's (the mock's blocks have as many faces each).
    let faces = linked
        .kernel()
        .faces(
            linked
                .body_shape(bodies[0].parse().unwrap())
                .expect("the plate's copy"),
        )
        .unwrap()
        .len();
    let face = format!("{feature}:import({faces})");
    linked
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(face.clone(), circle([103.0, 3.0, 5.0]));
    let made = command(&mut linked, json!({"cmd": "sketch.create"}));
    let sketch = made["uid"].as_str().unwrap().to_owned();
    let project = |assembly_link: bool| {
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": bodies[1],
               "linked": true, "assembly_link": assembly_link, "occurrence": occurrence})
    };
    // A sketch undone before it: Redo offers it still when the projection,
    // made and then not linked, is taken back (mitcad#6778).
    command(&mut linked, json!({"cmd": "sketch.create"}));
    linked.undo().expect("the sketch is undone");
    let error = fails_and_leaves_redo(&mut linked, |doc| doc.command(&project(true).to_string()));
    assert!(error.contains("circular reference"), "{error}");
    // Without Link to Assembly the pick is fixed where it is, as before.
    let fixed = command(&mut linked, project(false));
    let notices = fixed["in_place_notices"].to_string();
    assert!(notices.contains("fixed where it is now"), "{fixed}");
    let uid: FeatureUid = sketch.parse().unwrap();
    assert_eq!(assembly_projections(&linked, uid), 0);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// Projection Link off while the part is edited in place (mitcad#3928, the
/// per-pick Project with Preferences › Sketch's "Link projected geometry by
/// default" off): a pick of the assembly around it asked to keep its source
/// is fixed where it is, as without the flag, and remembers no source that
/// the part, which opens on its own, could not follow later.
#[test]
fn an_unlinked_pick_of_the_assembly_keeps_no_source() {
    let pair = pair("3928-unlinked");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, &holder);
    let body = begun["bodies"][0].as_str().unwrap().to_owned();
    let feature = begun["feature"].as_str().unwrap();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    let face = format!("{feature}:import(0)");
    linked
        .kernel()
        .named_curves
        .borrow_mut()
        .insert(face.clone(), circle([-97.0, 3.0, 5.0]));
    let made = command(&mut linked, json!({"cmd": "sketch.create"}));
    let sketch: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    let projected = command(
        &mut linked,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": false, "keep_source": true, "occurrence": occurrence}),
    );
    assert!(
        projected["entities"]
            .as_array()
            .is_some_and(|e| !e.is_empty()),
        "{projected}"
    );
    let FeatureDef::Sketch(def) = sketch_entities(&linked, sketch) else {
        panic!("not a sketch");
    };
    assert!(def.unlinked_projections.is_empty(), "{def:?}");
    assert!(def.projections.is_empty(), "{def:?}");
    assert!(def.assembly_projections.is_empty(), "{def:?}");
    // The circle stays where the plate's face is now.
    assert!(near(the_circle(&linked, sketch).1, [-97.0, 3.0]));
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    assert!(
        s["unlinked_projections"]
            .as_array()
            .is_none_or(Vec::is_empty),
        "{s}"
    );
    let _ = std::fs::remove_dir_all(&pair.dir);
}
