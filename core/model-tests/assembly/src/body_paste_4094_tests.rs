// SPDX-License-Identifier: MIT
//! Copy and Paste of bodies between designs, and Insert as a Copy of
//! chosen parts (mitcad#4094) on the mock kernel, whose shapes record where
//! they were moved (`moved(…,x,y,z)` in a body's data).
//!
//! `copy_bodies` takes bodies where they are shown and the visible bodies
//! of occurrences, placed as they are, with their names, materials and
//! appearances and the filament materials of their painted faces
//! (mitcad#7699), and changes nothing; `paste_bodies` adds them to another
//! design's active component as the bodies of one base feature, at the
//! same relative placement, in one undo step, and Combine cuts with them.
//! A board out of a turned component keeps its wood grain along the same
//! edge, and its print orientation (mitcad#7670).
//! A paste of nothing, of a body without shape data or of data that cannot
//! be read is refused in words. `insert_component` with `link: false` and
//! `parts` copies only the chosen root bodies and occurrences with their
//! history (the rest deleted from the copy, the root bodies left out taken
//! out by Remove Bodies), in one undo step; a component placed more than
//! once and ticked differently in its places is refused before anything
//! changes; one cancelled at any point leaves the design as it was
//! (mitcad#6473). Through the application: `tools/ui-body-paste-test.sh`.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A block of `size` × `size` × `height` at (`x`, `y`) in the active
/// component.
fn block(doc: &mut Document<MockKernel>, x: f64, y: f64, size: f64, height: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, y], &num(size), &num(size))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// The data of a base feature's bodies.
fn data(doc: &Document<MockKernel>, feature: &str) -> Vec<String> {
    let uid = feature.parse().unwrap();
    let FeatureDef::Base(base) = &doc.feature(uid).unwrap().def else {
        panic!("{feature} is no base feature");
    };
    base.bodies
        .iter()
        .map(|b| String::from_utf8_lossy(b.brep.data().unwrap()).into_owned())
        .collect()
}

fn body(value: &Value) -> BodyUid {
    value.as_str().unwrap().parse().unwrap()
}

/// The hardware library: a screw at the root (aluminum) and a nut in a
/// component placed 20 mm above it (painted red).
struct Library {
    doc: Document<MockKernel>,
    screw: BodyUid,
    nut: BodyUid,
    nut_occurrence: OccurrenceUid,
}

fn library() -> Library {
    let mut doc = Document::new(MockKernel::default());
    let screw = block(&mut doc, 0.0, 0.0, 3.0, 16.0);
    let (_, nut_occurrence) = doc
        .create_component(Some("Square nut"), shift(0.0, 0.0, 20.0), true)
        .unwrap();
    let nut = block(&mut doc, -1.0, -1.0, 5.0, 2.4);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.rename_body(screw, "Screw").unwrap();
    doc.rename_body(nut, "Nut").unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": screw.to_string(), "material": "aluminum"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": nut.to_string(), "appearance": "paint_red"}),
    )
    .unwrap();
    Library {
        doc,
        screw,
        nut,
        nut_occurrence,
    }
}

/// The design pasted into: a plate of 60 × 60 × 30.
fn plate() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    let plate = block(&mut doc, -30.0, -30.0, 60.0, 30.0);
    (doc, plate)
}

fn paste(doc: &mut Document<MockKernel>, copied: &Value) -> Result<Value, String> {
    command(
        doc,
        json!({"cmd": "paste_bodies", "bodies": copied["bodies"], "source": copied["source"]}),
    )
}

#[test]
fn two_bodies_copied_in_one_design_paste_into_another_at_their_relative_placement() {
    let mut lib = library();
    // A face of the nut is painted and prints in a filament material of
    // its own, which only the library has (mitcad#7699).
    let face = lib.doc.body_shape(lib.nut).unwrap().faces[2].to_string();
    command(
        &mut lib.doc,
        json!({"cmd": "create_material", "id": "galaxy", "name": "Galaxy", "based_on": "pla"}),
    )
    .unwrap();
    command(
        &mut lib.doc,
        json!({"cmd": "set_face_appearance", "uid": lib.nut.to_string(), "faces": [face],
               "appearance": "paint_yellow", "filament_material": "galaxy"}),
    )
    .unwrap();
    let before = lib.doc.to_json();
    let copied = query(
        &lib.doc,
        json!({"query": "copy_bodies", "bodies": [
            {"body": lib.screw.to_string()},
            {"body": lib.nut.to_string(), "occurrence": lib.nut_occurrence.to_string()}]}),
    )
    .unwrap();
    assert_eq!(copied["count"], 2, "{copied}");
    // The copy changes nothing in the design copied from.
    assert_eq!(lib.doc.to_json(), before);
    // Kept as text on a clipboard and read again.
    let copied: Value = serde_json::from_str(&copied.to_string()).unwrap();

    let (mut doc, plate) = plate();
    let depth = doc.undo_depth();
    let pasted = paste(&mut doc, &copied).unwrap();
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    let feature = pasted["feature"].as_str().unwrap().to_owned();
    let bodies: Vec<BodyUid> = pasted["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(body)
        .collect();
    assert_eq!(bodies.len(), 2, "{pasted}");
    assert_eq!(copied["names"], json!(["Screw", "Nut"]), "{copied}");
    assert_eq!(
        pasted["names"], copied["names"],
        "the bodies keep their names"
    );
    // The plate keeps its name; a name the design has already gets a
    // number (checked on a copy of the design, the undo steps below stay
    // as they are).
    assert_eq!(doc.body_name(plate), "Body1");
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let twice = paste(&mut again, &copied).unwrap();
    assert_eq!(twice["names"], json!(["Screw (2)", "Nut (2)"]), "{twice}");
    assert_eq!(pasted["component"], ComponentUid::ROOT.to_string());
    // The screw where it is, the nut 20 mm above it, as in the library.
    let placed = data(&doc, &feature);
    assert!(!placed[0].contains("moved("), "{placed:?}");
    assert!(placed[1].ends_with(",0,0,20)"), "{placed:?}");
    // Independent bodies: no link, the library's name as a label only.
    let FeatureDef::Base(base) = &doc.feature(feature.parse().unwrap()).unwrap().def else {
        panic!("a base feature");
    };
    assert!(!base.linked_tree);
    assert!(doc.assembly().components.iter().all(|c| c.link.is_none()));
    // Their material and appearance came with them.
    assert_eq!(doc.body_material(bodies[0], None).0.id, "aluminum");
    assert_eq!(doc.body_appearance(bodies[1]), Some("paint_red"));
    // So did the nut's painted face and its filament material (mitcad#7699).
    let painted = doc.face_appearances(bodies[1]);
    assert_eq!(painted.len(), 1, "{painted:?}");
    let face = doc.body_shape(bodies[1]).unwrap().faces[2].to_string();
    assert_eq!(painted[0].faces, [face]);
    assert_eq!(painted[0].appearance, "paint_yellow");
    let material = painted[0]
        .material
        .as_deref()
        .and_then(|id| doc.material(id));
    assert_eq!(
        material.expect("a filament material of its own").name,
        "Galaxy"
    );
    assert!(doc.face_appearances(bodies[0]).is_empty());
    // Combine › Cut with them works here.
    let cut = doc
        .add_feature(
            &def(json!({"type": "combine", "target": plate.to_string(),
                        "tools": [bodies[0].to_string(), bodies[1].to_string()],
                        "operation": "cut"})),
            None,
        )
        .unwrap()
        .uid;
    assert!(
        doc.status(cut).is_some_and(|s| s.is_ok()),
        "{:?}",
        doc.status(cut)
    );
    doc.undo();
    // Undo takes the paste back in one step.
    doc.undo();
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.feature(feature.parse().unwrap()).is_none());
}

#[test]
fn an_occurrence_copied_pastes_as_its_visible_bodies() {
    let mut lib = library();
    // A hidden body of the occurrence stays out.
    let nut_component = lib
        .doc
        .assembly()
        .occurrence(lib.nut_occurrence)
        .unwrap()
        .component;
    lib.doc.activate_component(nut_component).unwrap();
    let hidden = block(&mut lib.doc, 10.0, 10.0, 2.0, 2.0);
    lib.doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut lib.doc,
        json!({"cmd": "set_body_visible", "uid": hidden.to_string(), "visible": false}),
    )
    .unwrap();
    let copied = query(
        &lib.doc,
        json!({"query": "copy_bodies", "occurrences": [lib.nut_occurrence.to_string()]}),
    )
    .unwrap();
    assert_eq!(copied["count"], 1, "{copied}");

    let (mut doc, _) = plate();
    let pasted = paste(&mut doc, &copied).unwrap();
    let placed = data(&doc, pasted["feature"].as_str().unwrap());
    assert_eq!(placed.len(), 1);
    assert!(placed[0].ends_with(",0,0,20)"), "{placed:?}");
    assert_eq!(
        doc.body_appearance(body(&pasted["bodies"][0])),
        Some("paint_red")
    );
}

/// A board 40 × 10 × 5 at y = `y` in the active component.
fn board(doc: &mut Document<MockKernel>, y: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, y], &num(40.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// How long a body is along each axis of its own coordinates.
fn lengths(doc: &Document<MockKernel>, body: BodyUid) -> [f64; 3] {
    let bounds = doc.body_shape(body).unwrap().bounds.unwrap();
    std::array::from_fn(|i| (bounds.max[i] - bounds.min[i]).round())
}

/// How long a body is along `direction`, which runs along an axis.
fn length_along(doc: &Document<MockKernel>, body: BodyUid, direction: [f64; 3]) -> f64 {
    let axis = (0..3)
        .find(|i| (direction[*i].abs() - 1.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("{direction:?} runs along no axis"));
    lengths(doc, body)[axis]
}

/// A board whose grain runs along its short end, as the reported one, in a
/// component that is turned a quarter and moved, pasted into another
/// design's turned component: the grain runs along the short end there too.
/// The board beside it has no grain direction and gets none.
#[test]
fn a_pasted_board_keeps_its_grain_direction_and_print_orientation() {
    let kernel = MockKernel::default();
    kernel.data_holds_bounds.set(true);
    let mut source = Document::new(kernel);
    let quarter = shift(50.0, 7.0, 100.0).after(
        &Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).unwrap(),
    );
    let (_, turned) = source
        .create_component(Some("Shelf"), quarter, true)
        .unwrap();
    let plain = board(&mut source, 0.0);
    let grained = board(&mut source, 20.0);
    source
        .set_body_grain(grained, Some([0.0, 3.0, 0.0]))
        .unwrap();
    assert_eq!(length_along(&source, grained, [0.0, 1.0, 0.0]), 10.0);
    // One lies on its long side's end, the other on its top face.
    command(
        &mut source,
        json!({"cmd": "set_print_orientation", "uid": plain.to_string(), "down": [1, 0, 0]}),
    )
    .unwrap();
    let faces: Vec<String> = source
        .body_shape(grained)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let top = faces.iter().position(|f| f.contains(":end(")).unwrap();
    command(
        &mut source,
        json!({"cmd": "set_print_orientation", "uid": grained.to_string(), "face": faces[top]}),
    )
    .unwrap();
    source.activate_component(ComponentUid::ROOT).unwrap();

    let occurrence = turned.to_string();
    let copied = query(
        &source,
        json!({"query": "copy_bodies", "bodies": [
            {"body": plain.to_string(), "occurrence": occurrence},
            {"body": grained.to_string(), "occurrence": occurrence}]}),
    )
    .unwrap();
    // Nothing is written for a body without one: what an older version
    // copied has no such field either, and pastes as this board does.
    assert!(copied["bodies"][0].get("grain").is_none(), "{copied}");
    let copied: Value = serde_json::from_str(&copied.to_string()).unwrap();

    let (mut doc, _) = plate();
    doc.create_component(Some("Cabinet"), quarter, true)
        .unwrap();
    let pasted = paste(&mut doc, &copied).unwrap();
    let (plain, grained) = (body(&pasted["bodies"][0]), body(&pasted["bodies"][1]));
    // The shape came in turned, and the grain with it, once.
    assert_eq!(lengths(&doc, grained), [10.0, 40.0, 5.0]);
    let grain = doc.body_own_grain(grained).expect("its grain direction");
    assert_eq!(length_along(&doc, grained, grain), 10.0, "{grain:?}");
    assert_eq!(doc.body_own_grain(plain), None);
    // Down along its length still; the face on the bed is the same face,
    // counted after those of the board before it.
    let down = doc.body_attributes(plain).print_down.expect("a side down");
    assert_eq!(length_along(&doc, plain, down.0), 40.0, "{down:?}");
    assert_eq!(doc.body_attributes(plain).print_bed_face, None);
    let before = doc.body_shape(plain).unwrap().faces.len();
    assert_eq!(
        doc.body_attributes(grained).print_bed_face,
        Some(format!("{}:import({})", grained.feature, before + top))
    );
    assert_eq!(doc.body_attributes(grained).print_down, None);
}

#[test]
fn a_copy_of_nothing_and_a_paste_of_nothing_or_of_unreadable_data_are_refused() {
    let lib = library();
    let refused = query(&lib.doc, json!({"query": "copy_bodies"})).unwrap_err();
    assert!(
        refused.contains("choose the bodies or components to copy"),
        "{refused}"
    );
    let refused = query(
        &lib.doc,
        json!({"query": "copy_bodies", "bodies": [{"body": "F99.b0"}]}),
    )
    .unwrap_err();
    assert!(refused.contains("not in the design"), "{refused}");

    let (mut doc, _) = plate();
    let depth = doc.undo_depth();
    let refused = command(&mut doc, json!({"cmd": "paste_bodies", "bodies": []})).unwrap_err();
    assert!(refused.contains("nothing was copied to paste"), "{refused}");
    // A body kept in a project's store only: its data is not here.
    let stored = json!({"name": "Body1", "brep": {"format": "occt", "compression": "zlib",
        "size": 10, "sha256": "0".repeat(64)}});
    let refused =
        command(&mut doc, json!({"cmd": "paste_bodies", "bodies": [stored]})).unwrap_err();
    assert!(refused.contains("has no shape data"), "{refused}");
    // Data that is no body.
    let copied = query(
        &lib.doc,
        json!({"query": "copy_bodies", "bodies": [{"body": lib.screw.to_string()}]}),
    )
    .unwrap();
    let mut broken = copied["bodies"][0].clone();
    let garbage = mitcad_model::features::Brep::new(b"no body".to_vec());
    broken["brep"] = serde_json::to_value(&garbage).unwrap();
    let refused =
        command(&mut doc, json!({"cmd": "paste_bodies", "bodies": [broken]})).unwrap_err();
    assert!(refused.contains("could not be read"), "{refused}");
    assert_eq!(doc.undo_depth(), depth, "nothing changed");
}

/// The design to insert: root bodies A and B (B at x = 50), a Bracket once, and a Board
/// placed twice with a Chip and a Cap in it.
struct Assembly {
    dir: PathBuf,
    a: BodyUid,
    board1: OccurrenceUid,
    board2: OccurrenceUid,
    cap: OccurrenceUid,
}

fn assembly(name: &str) -> Assembly {
    let mut doc = Document::new(MockKernel::default());
    let a = block(&mut doc, 0.0, 0.0, 10.0, 5.0);
    block(&mut doc, 50.0, 0.0, 10.0, 5.0);
    doc.create_component(Some("Bracket"), shift(100.0, 0.0, 0.0), true)
        .unwrap();
    block(&mut doc, 0.0, 0.0, 10.0, 5.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (board, board1) = doc
        .create_component(Some("Board"), shift(0.0, 200.0, 0.0), true)
        .unwrap();
    block(&mut doc, 0.0, 0.0, 40.0, 2.0);
    doc.create_component(Some("Chip"), shift(0.0, 0.0, 10.0), true)
        .unwrap();
    block(&mut doc, 0.0, 0.0, 5.0, 1.0);
    doc.activate_component(board).unwrap();
    let (_, cap) = doc
        .create_component(Some("Cap"), shift(20.0, 0.0, 10.0), true)
        .unwrap();
    block(&mut doc, 0.0, 0.0, 5.0, 8.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let board2 = doc
        .copy_occurrence(board1, Some(shift(0.0, 400.0, 0.0)))
        .unwrap();
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join("assembly.mitcad"), doc.to_json()).unwrap();
    Assembly {
        dir,
        a,
        board1,
        board2,
        cap,
    }
}

fn insert_copy(
    doc: &mut Document<MockKernel>,
    source: &Assembly,
    parts: Value,
) -> Result<Value, String> {
    command(
        doc,
        json!({"cmd": "insert_component", "path": "assembly.mitcad",
               "base": source.dir.to_string_lossy(), "link": false, "parts": parts}),
    )
}

fn component(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

/// The names of the components placed in `component`.
fn placed_in(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<String> {
    let a = doc.assembly();
    a.children(component).map(|o| a.name(o.component)).collect()
}

#[test]
fn insert_as_a_copy_with_chosen_parts_brings_only_them_with_their_history() {
    let source = assembly("4094-parts");
    let (mut doc, _) = plate();
    let depth = doc.undo_depth();
    let reply = insert_copy(
        &mut doc,
        &source,
        json!({"bodies": [source.a.to_string()], "occurrences": [source.board1.to_string()]}),
    )
    .unwrap();
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    let made = component(&reply);
    let copy = doc.assembly().component(made).unwrap();
    assert!(copy.link.is_none(), "a copy, not a link");
    // The chosen board with what is in it; the other board and the bracket
    // left out.
    assert_eq!(placed_in(&doc, made), ["Board"]);
    let board = doc.assembly().children(made).next().unwrap().component;
    let mut inside = placed_in(&doc, board);
    inside.sort();
    assert_eq!(inside, ["Cap", "Chip"]);
    // Root body A with the features that make it; B taken out by Remove
    // Bodies at the end of the copy's timeline.
    let bodies = doc.component_bodies(made);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let entries: Vec<_> = doc
        .state()
        .features
        .iter()
        .filter(|f| f.component == made)
        .cloned()
        .collect();
    let maker = entries.iter().find(|f| f.uid == bodies[0].feature).unwrap();
    assert_eq!(maker.def.type_name(), "extrude");
    let last = entries.last().unwrap();
    let FeatureDef::RemoveBody(removed) = &last.def else {
        panic!("Remove Bodies last, not {}", last.def.type_name());
    };
    // The copy of B, made by the second extrude of the copy.
    assert_eq!(removed.bodies.len(), 1);
    assert_ne!(removed.bodies[0], bodies[0]);
    let remover = entries
        .iter()
        .find(|f| f.uid == removed.bodies[0].feature)
        .unwrap();
    assert_eq!(remover.def.type_name(), "extrude");
    assert!(doc.status(last.uid).is_some_and(|s| s.is_ok()));
    // Undo takes the whole insert back.
    doc.undo();
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.assembly().component(made).is_none());

    // A part chosen inside an occurrence comes with that one alone: not
    // what is beside it, and no root body.
    let cap = format!("{}/{}", source.board1, source.cap);
    let reply = insert_copy(&mut doc, &source, json!({"occurrences": [cap]})).unwrap();
    let made = component(&reply);
    assert_eq!(placed_in(&doc, made), ["Board"]);
    let board = doc.assembly().children(made).next().unwrap().component;
    assert_eq!(placed_in(&doc, board), ["Cap"]);
    assert!(doc.component_bodies(made).is_empty());
    mitcad_model::testing::remove_temp(&source.dir);
}

#[test]
fn a_component_placed_twice_and_ticked_differently_is_refused_before_anything_changes() {
    let source = assembly("4094-mixed");
    let (mut doc, _) = plate();
    let depth = doc.undo_depth();
    let components = doc.assembly().components.len();
    let refused = insert_copy(
        &mut doc,
        &source,
        json!({"occurrences": [source.board1.to_string(),
                               format!("{}/{}", source.board2, source.cap)]}),
    )
    .unwrap_err();
    assert!(
        refused.contains("ticked differently in its places"),
        "{refused}"
    );
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(doc.assembly().components.len(), components);
    // Linked, the same choice is taken as before (mitcad#2130).
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "assembly.mitcad",
               "base": source.dir.to_string_lossy(),
               "parts": {"occurrences": [source.board1.to_string(),
                                         format!("{}/{}", source.board2, source.cap)]}}),
    )
    .unwrap();
    mitcad_model::testing::remove_temp(&source.dir);
}

/// Cancelled at any point, also when the whole copy is in and the parts not
/// chosen are being taken out, the insert leaves the design, its undo steps
/// and its Redo step as they were (mitcad#6473: the whole design stayed
/// inserted).
#[test]
fn a_cancelled_copy_of_chosen_parts_leaves_the_design_as_it_was() {
    let source = assembly("6473-cancelled-copy");
    let parts = json!({"bodies": [source.a.to_string()],
                       "occurrences": [source.board1.to_string()]});
    let watched = |doc: &mut Document<MockKernel>| {
        let monitor = Arc::new(RecomputeMonitor::new());
        doc.set_monitor(Some(Arc::clone(&monitor)));
        monitor
    };
    let (mut doc, _) = plate();
    let monitor = watched(&mut doc);
    insert_copy(&mut doc, &source, parts.clone()).unwrap();
    let evaluated = monitor.progress().evaluated;
    assert!(evaluated > 2, "{evaluated}");
    for after in 1..evaluated {
        let (mut doc, _) = plate();
        doc.create_component(Some("Undone"), shift(0.0, 0.0, 0.0), false)
            .unwrap();
        doc.undo().unwrap();
        let state = |doc: &Document<MockKernel>| {
            (
                doc.to_json(),
                doc.revision(),
                doc.undo_depth(),
                doc.redo_label().map(str::to_owned),
                doc.bodies().len(),
            )
        };
        let before = state(&doc);
        assert!(before.3.is_some());
        let monitor = watched(&mut doc);
        monitor.cancel_after(after);
        let error = insert_copy(&mut doc, &source, parts.clone()).unwrap_err();
        assert_eq!(error, "the computation was canceled", "after {after}");
        assert_eq!(state(&doc), before, "after {after}");
        assert!(doc.monitor().is_some(), "the job's monitor stays");
        doc.set_monitor(None);
        insert_copy(&mut doc, &source, parts.clone()).unwrap();
        assert_eq!(doc.undo_depth(), before.2 + 1);
    }
    mitcad_model::testing::remove_temp(&source.dir);
}
