// SPDX-License-Identifier: MIT
//! Assembly cuts (mitcad#2131) with the mock kernel: an Extrude Cut made in
//! the root machines occurrences of a linked component and of a component
//! placed twice, in this assembly only. The linked design's file and the
//! shared definition stay as they are; the occurrence reached shows pieces
//! of its own (`instances`), the others the definition; the pieces keep
//! where the cut lay on the part when a joint moves it; Update Link applies
//! the cut again to the new geometry, or warns when it no longer reaches
//! it; save and reopen keep it all. A cut whose scope `follows`
//! (mitcad#6892: a mount's holes) goes with its references instead. Copy
//! and paste and Save Component as Design keep a Revolve's and a Hole's
//! scope by the copy's paths (mitcad#2160).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::extrude_scope::CutScope;
use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{
    Document, FeatureStatus, FileFormat, InsertOptions, InstanceView, SaveComponentOptions,
    Transform,
};
use mitcad_model_api::DocumentApi;

/// The mock cuts only what the tool overlaps by its bounds.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    kernel
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let uid = doc
        .add_feature(
            &def(json!({"type":"box", "plane":"xy", "corner":[x, 0],
                "length":10, "width":10, "height":5, "operation":"new_body"})),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A cut of a 4 × 4 square at (3, 3) in the root's XY plane, 10 mm up
/// through the blocks there, that includes `targets` by name.
fn cut(doc: &mut Document<MockKernel>, targets: &[(ComponentUid, OccurrenceUid)]) -> Value {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let included: Vec<Value> = targets
        .iter()
        .map(|(c, o)| json!({"component": c, "occurrence": o.to_string()}))
        .collect();
    json!({"type":"extrude",
        "profiles":[{"sketch":sketch, "region":region}],
        "extent":{"type":"distance","distance":10}, "operation":"cut",
        "cut_scope":{"context":{"component":"C0","occurrence":""},
            "targets":{"type":"explicit","included":included}}})
}

fn cut_definition(value: &Value) -> FeatureDef<ValueInput> {
    def(value.clone())
}

fn is_cut(shape: &MockShape) -> bool {
    shape.history.starts_with("cut(")
}

/// What the occurrence at `path` shows.
fn shown(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> Vec<InstanceView> {
    doc.instances()
        .into_iter()
        .filter(|i| i.path == path)
        .collect()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The design file at `path` opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, kernel()).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc
}

/// A project with a part (one block at x = 0) linked into a holder at its
/// origin, and the holder's cut machining the linked occurrence; the
/// holder saved.
struct Linked {
    dir: PathBuf,
    holder: PathBuf,
    part: PathBuf,
    doc: Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
    cut: FeatureUid,
}

fn save_part(path: &Path, x: f64) {
    let mut part = Document::new(kernel());
    block(&mut part, x);
    part.save_file(path, FileFormat::Project).unwrap();
}

fn linked(name: &str) -> Linked {
    let dir = mitcad_model::testing::unique_temp_path(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    let parts = project.join("parts");
    std::fs::create_dir_all(&designs).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    let part = parts.join("plate.mitcad");
    save_part(&part, 0.0);
    let mut doc = Document::new(kernel());
    let options = InsertOptions {
        base: Some(designs.clone()),
        ..InsertOptions::default()
    };
    let (component, occurrence) = doc
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    let value = cut(&mut doc, &[(component, occurrence)]);
    let cut = doc.add_feature(&cut_definition(&value), None).unwrap().uid;
    let holder = designs.join("holder.mitcad");
    doc.save_file(&holder, FileFormat::Project).unwrap();
    Linked {
        dir,
        holder,
        part,
        doc,
        component,
        occurrence,
        cut,
    }
}

/// The occurrence is machined by the cut alone, its one piece cut, and the
/// definition's body as it was.
fn assert_machined(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    o: OccurrenceUid,
    cut: FeatureUid,
) {
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    let machined = doc.machined_occurrences().at(&[o]).expect("machined");
    assert_eq!(machined.component, component);
    assert_eq!(machined.cuts, vec![cut]);
    let definition = doc.component_bodies(component);
    assert_eq!(definition.len(), 1);
    assert!(
        !is_cut(doc.body_shape(definition[0]).unwrap()),
        "the definition stays as it is"
    );
    let shown = shown(doc, &[o]);
    assert_eq!(shown.len(), 1);
    let piece = shown[0].body;
    assert_ne!(piece, definition[0]);
    assert_eq!(piece.feature, cut, "a piece is the cut's");
    assert_eq!(shown[0].component, component);
    assert!(is_cut(doc.body_shape(piece).unwrap()));
    assert_eq!(doc.body_component(piece), Some(component));
    assert_eq!(
        doc.machined_occurrences().replaced_by(piece),
        Some(definition[0])
    );
}

#[test]
fn a_cut_in_an_assembly_machines_a_linked_part_and_leaves_its_file() {
    let before = {
        let dir = mitcad_model::testing::unique_temp_path("2131-file");
        let project = dir.join("project");
        mitcad_model::Project::init(&project).unwrap();
        let path = project.join("plate.mitcad");
        save_part(&path, 0.0);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        text
    };
    let l = linked("2131-linked");
    assert_machined(&l.doc, l.component, l.occurrence, l.cut);
    // The linked design's file is as it was written: nothing of the cut
    // went into it.
    assert_eq!(std::fs::read_to_string(&l.part).unwrap(), before);
    let reopened_part = open(&l.part);
    assert!(reopened_part.machined_occurrences().is_empty());
    for body in reopened_part.bodies() {
        assert!(!is_cut(body.shape), "the part opens without the cut");
    }
    // The queries say which occurrence is machined, and by what.
    let components = query(&l.doc, json!({"query": "components"}));
    let row = &components["occurrences"][0];
    assert_eq!(row["machined"]["cuts"], json!([l.cut]), "{components}");
    assert!(
        row["machined"]["note"]
            .as_str()
            .unwrap()
            .contains("Machined in this assembly"),
        "{components}"
    );
    let instances = query(&l.doc, json!({"query": "instances"}));
    let definition = l.doc.component_bodies(l.component)[0];
    assert_eq!(
        instances[0]["machined_from"],
        json!(definition),
        "{instances}"
    );
    // Saved and opened again: the cut machines the occurrence as before.
    let reopened = open(&l.holder);
    assert_machined(&reopened, l.component, l.occurrence, l.cut);
    let _ = std::fs::remove_dir_all(&l.dir);
}

#[test]
fn a_part_placed_twice_and_reached_once_is_machined_there_only() {
    let mut doc = Document::new(kernel());
    let (plate, first) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let body = block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();

    // An automatic scope leaves the shared definition out, and says that
    // checking it machines that occurrence only.
    let mut automatic = cut(&mut doc, &[]);
    automatic["cut_scope"]["targets"] = json!({"type": "automatic"});
    let report = doc.preview_add(&cut_definition(&automatic), None).unwrap();
    let targets = report.cut_targets.unwrap();
    let row = targets.rows.iter().find(|r| r.component == plate).unwrap();
    assert_eq!(row.occurrence.0, vec![first]);
    assert!(!row.eligible && !row.checked && row.assembly_cut);
    assert!(
        row.reason
            .as_deref()
            .unwrap()
            .contains("Placed more than once")
    );
    assert!(
        targets.rows.iter().all(|r| r.occurrence.0 != vec![second]),
        "the occurrence the cut does not reach has no row"
    );

    // Included by name: machined at the first occurrence only.
    let value = cut(&mut doc, &[(plate, first)]);
    let uid = doc.add_feature(&cut_definition(&value), None).unwrap().uid;
    assert_machined(&doc, plate, first, uid);
    let other = shown(&doc, &[second]);
    assert_eq!(other.len(), 1);
    assert_eq!(
        other[0].body, body,
        "the second occurrence shows the definition"
    );
    assert!(!is_cut(doc.body_shape(body).unwrap()));
    assert!(doc.machined_occurrences().at(&[second]).is_none());
    // The pieces are no component's own bodies: the definition lists its
    // body alone, and the Bill of Materials one row of two.
    assert_eq!(doc.component_bodies(plate), vec![body]);
    let rows: Vec<_> = doc
        .bom_rows(false)
        .into_iter()
        .filter(|r| r.part.component == plate)
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].part.quantity, 2);
    // The frame it was made in is kept with the scope.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let frames = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|f| f["cut_scope"]["frames"].as_array().cloned())
        .expect("frames kept");
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["occurrence"], json!(first.to_string()));

    // Saved and opened again, all of it holds.
    let mut loaded = Document::from_json(&doc.to_json(), kernel()).unwrap();
    loaded.recompute();
    assert_machined(&loaded, plate, first, uid);
    assert_eq!(shown(&loaded, &[second])[0].body, body);
    assert_eq!(loaded.to_json(), doc.to_json());
    // Undone, the occurrence is the definition again.
    doc.undo();
    assert!(doc.machined_occurrences().is_empty());
    assert_eq!(shown(&doc, &[first])[0].body, body);
}

/// A lever on a slider along x, cut by a square at x = 3 to 7 of the root,
/// the scope with `follows`; the lever slid by 5 mm: the least x of its
/// piece before and after, in its own coordinates, and the cut's status.
fn slid_lever(follows: bool) -> (Document<MockKernel>, FeatureUid, [f64; 2], f64) {
    let mut doc = Document::new(kernel());
    let (lever, first) = doc
        .create_component(Some("Lever"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Placed twice, so that the cut machines the one occurrence.
    doc.copy_occurrence(first, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Lever:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}, "position": {"tx": 0}}),
    );
    let mut value = cut(&mut doc, &[(lever, first)]);
    if follows {
        value["cut_scope"]["follows"] = json!(true);
    }
    let uid = doc.add_feature(&cut_definition(&value), None).unwrap().uid;
    assert_machined(&doc, lever, first, uid);
    let least = |doc: &Document<MockKernel>| {
        let piece = shown(doc, &[first])[0].body;
        doc.body_shape(piece).unwrap().bounds.unwrap()
    };
    let before = least(&doc);
    let placed = doc.placement(first).unwrap();
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 5}}),
    );
    assert_machined(&doc, lever, first, uid);
    let after = least(&doc);
    // How far the lever slid along its own x.
    let slid = {
        let now = doc.placement(first).unwrap();
        let by: [f64; 3] = std::array::from_fn(|i| now.translation[i] - placed.translation[i]);
        by[0]
    };
    (doc, uid, [before.min[0], after.min[0]], slid)
}

#[test]
fn an_ordinary_cut_keeps_its_place_and_a_following_one_goes_with_its_references() {
    // The mock's piece reaches as far as the block and the tool.
    let (doc, uid, [before, after], slid) = slid_lever(false);
    assert!((slid.abs() - 5.0).abs() < 1e-9, "the lever slid: {slid}");
    assert!(
        before.abs() < 1e-9 && after.abs() < 1e-9,
        "{before} {after}"
    );
    let scope = stored_scope(&doc, uid);
    assert_eq!(scope.frames.len(), 1, "where it lay is kept");
    assert!(!scope.follows);
    // A following cut is made again where the square is now against the
    // lever: 5 mm nearer its end or further along it, so past one of its
    // ends.
    let (doc, uid, [before, after], slid) = slid_lever(true);
    assert!(before.abs() < 1e-9);
    let expected = (3.0 - slid).min(0.0);
    assert!((after - expected).abs() < 1e-9, "{after}, slid {slid}");
    let scope = stored_scope(&doc, uid);
    assert!(scope.follows && scope.frames.is_empty(), "{scope:?}");
    // Written and read again it is the same.
    let mut loaded = Document::from_json(&doc.to_json(), kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), doc.to_json());
    assert_eq!(loaded.status(uid), Some(&FeatureStatus::Ok));
}

#[test]
fn a_following_cut_names_its_occurrences() {
    let mut doc = Document::new(kernel());
    plate_twice(&mut doc);
    let mut value = cut(&mut doc, &[]);
    value["cut_scope"] = json!({"context": {"component": "C0", "occurrence": ""},
        "targets": {"type": "automatic"}, "follows": true});
    let refused = doc.add_feature(&cut_definition(&value), None);
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("explicit scope")),
        "{:?}",
        refused.map(|added| added.uid)
    );
}

#[test]
fn update_link_applies_the_cut_again_or_warns_when_it_no_longer_reaches() {
    let l = linked("2131-update");
    let mut doc = open(&l.holder);
    assert_machined(&doc, l.component, l.occurrence, l.cut);
    let base = l.holder.parent().unwrap().to_string_lossy().to_string();

    // The part's block moves 1 mm: the cut still reaches it and machines
    // the new geometry.
    save_part(&l.part, 1.0);
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": l.component.to_string(), "base": base}),
    );
    assert_machined(&doc, l.component, l.occurrence, l.cut);
    assert!(doc.warnings(l.cut).is_empty(), "{:?}", doc.warnings(l.cut));
    let definition = doc.component_bodies(l.component)[0];
    let piece = shown(&doc, &[l.occurrence])[0].body;
    // The piece is cut from the definition's new body (the mock's history
    // names what it cut).
    let machined = &doc.body_shape(piece).unwrap().history;
    let source = &doc.body_shape(definition).unwrap().history;
    assert!(machined.contains(source.as_str()), "{machined} / {source}");
    assert_eq!(
        doc.machined_occurrences().replaced_by(piece),
        Some(definition)
    );

    // The block moves out of the cut's way: the part is left as it is,
    // with a warning in words on the cut, which still succeeds. (The mock
    // keeps no bounds of the linked bodies it reads back, so it is told
    // that the cut touches nothing.)
    *doc.kernel().touch.borrow_mut() = Some(vec![false]);
    save_part(&l.part, 100.0);
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": l.component.to_string(), "base": base}),
    );
    assert_eq!(doc.status(l.cut), Some(&FeatureStatus::Ok));
    assert!(
        doc.warnings(l.cut)
            .iter()
            .any(|w| w.contains("no longer reaches a component it machines")),
        "{:?}",
        doc.warnings(l.cut)
    );
    assert!(doc.machined_occurrences().is_empty());
    let shown_now = shown(&doc, &[l.occurrence]);
    assert_eq!(shown_now.len(), 1);
    assert_eq!(shown_now[0].body, doc.component_bodies(l.component)[0]);
    assert!(!is_cut(doc.body_shape(shown_now[0].body).unwrap()));
    let _ = std::fs::remove_dir_all(&l.dir);
}

/// A component with a block (below the root's XY plane) placed twice, the
/// second far away; its component and its two occurrences.
fn plate_twice(doc: &mut Document<MockKernel>) -> (ComponentUid, OccurrenceUid, OccurrenceUid) {
    let (plate, first) = doc
        .create_component(
            Some("Plate"),
            Transform::translation([0.0, 0.0, -5.0]),
            true,
        )
        .unwrap();
    block(doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([100.0, 0.0, -5.0])))
        .unwrap();
    (plate, first, second)
}

#[test]
fn a_hole_and_a_revolve_cut_made_in_the_assembly_machine_one_occurrence() {
    let mut doc = Document::new(kernel());
    let (plate, first, second) = plate_twice(&mut doc);
    let scope = json!({"context": {"component": "C0", "occurrence": ""},
        "targets": {"type": "explicit",
                    "included": [{"component": plate, "occurrence": first.to_string()}]}});
    // A hole from the root's XY plane down through the first plate.
    let hole = json!({"type": "hole",
        "placement": {"type": "plane", "plane": "xy", "points": [[5, 5, 0]]},
        "diameter": 3, "extent": {"type": "through_all"}, "cut_scope": scope});
    // A modelled thread is refused with a scope, in words.
    let mut threaded = hole.clone();
    threaded["thread"] = json!({"designation": "M3x0.5", "modeled": true});
    let refused = doc.add_feature(&def(threaded), None);
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("modeled or taper thread")),
        "{:?}",
        refused.map(|added| added.uid)
    );
    let uid = doc.add_feature(&def(hole), None).unwrap().uid;
    assert_machined(&doc, plate, first, uid);
    assert!(doc.machined_occurrences().at(&[second]).is_none());
    doc.undo();
    assert!(doc.machined_occurrences().is_empty());

    // A Revolve Cut turning a square round the y axis, likewise.
    let value = cut(&mut doc, &[(plate, first)]);
    let revolve = def(
        json!({"type": "revolve", "profiles": value["profiles"].clone(),
        "axis": "y", "operation": "cut", "extent": {"type": "full"},
        "cut_scope": value["cut_scope"].clone()}),
    );
    let uid = doc.add_feature(&revolve, None).unwrap().uid;
    assert_machined(&doc, plate, first, uid);
    assert!(doc.machined_occurrences().at(&[second]).is_none());
}

/// An assembly component with a plate (below its XY plane) placed twice in
/// it, the second far away; the assembly's component and occurrence, the
/// plate's component and its two occurrences there (mitcad#2160).
struct Holder {
    component: ComponentUid,
    occurrence: OccurrenceUid,
    plate: ComponentUid,
    first: OccurrenceUid,
}

fn holder(doc: &mut Document<MockKernel>) -> Holder {
    let (component, occurrence) = doc
        .create_component(Some("Holder"), Transform::IDENTITY, true)
        .unwrap();
    let (plate, first) = doc
        .create_component(
            Some("Plate"),
            Transform::translation([0.0, 0.0, -5.0]),
            true,
        )
        .unwrap();
    block(doc, 0.0);
    doc.activate_component(component).unwrap();
    doc.copy_occurrence(first, Some(Transform::translation([100.0, 0.0, -5.0])))
        .unwrap();
    Holder {
        component,
        occurrence,
        plate,
        first,
    }
}

/// The scope of a cut made in the holder that includes its first plate.
fn holder_scope(h: &Holder) -> Value {
    json!({"context": {"component": h.component, "occurrence": h.occurrence.to_string()},
        "targets": {"type": "explicit", "included": [{"component": h.plate,
            "occurrence": format!("{}/{}", h.occurrence, h.first)}]}})
}

/// The cut scope stored by the feature `uid`.
fn stored_scope(doc: &Document<MockKernel>, uid: FeatureUid) -> CutScope {
    let entry = doc.features().find(|f| f.uid == uid).unwrap();
    match &entry.def {
        FeatureDef::Revolve(r) => r.cut_scope.clone().unwrap(),
        FeatureDef::Hole(h) => h.cut_scope.clone().unwrap(),
        FeatureDef::Extrude(e) => e.cut_scope.clone().unwrap(),
        _ => panic!("no cut"),
    }
}

/// The occurrence at `path` is machined by `cut` alone, as a copy of
/// `component`'s, and the scope keeps where the cut lies against it.
fn assert_machined_at(
    doc: &Document<MockKernel>,
    path: &[OccurrenceUid],
    component: ComponentUid,
    cut: FeatureUid,
) {
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    let machined = doc.machined_occurrences().at(path).expect("machined");
    assert_eq!(machined.component, component);
    assert_eq!(machined.cuts, vec![cut]);
    let scope = stored_scope(doc, cut);
    assert_eq!(scope.frames.len(), 1, "{scope:?}");
    assert_eq!(scope.frames[0].occurrence.0, path);
    assert_eq!(scope.frames[0].component, component);
}

#[test]
fn copy_and_paste_of_an_assembly_keeps_its_revolve_cut_scope() {
    let mut doc = Document::new(kernel());
    let h = holder(&mut doc);
    // A Revolve Cut in the holder, turning a square round its y axis,
    // through the first plate only.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let revolve = def(json!({"type": "revolve",
        "profiles": [{"sketch": sketch, "region": region}],
        "axis": "y", "operation": "cut", "extent": {"type": "full"},
        "cut_scope": holder_scope(&h)}));
    let cut = doc.add_feature(&revolve, None).unwrap().uid;
    assert_machined_at(&doc, &[h.occurrence, h.first], h.plate, cut);

    // The holder copied and pasted as a new component: the copy's cut
    // machines the copy's first plate, there only, and the original's
    // stays as it was.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (copy, occurrence) = doc
        .paste_new(h.occurrence, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    let copied = doc
        .features()
        .find(|f| f.component == copy && f.def.type_name() == "revolve")
        .unwrap()
        .uid;
    let scope = stored_scope(&doc, copied);
    assert_eq!(scope.context.component, copy);
    assert_eq!(scope.context.occurrence.0, vec![occurrence]);
    let targets = scope.stored_targets();
    assert_eq!(targets.len(), 1, "{scope:?}");
    let path = targets[0].occurrence.0.clone();
    assert_eq!(path.len(), 2, "{scope:?}");
    assert_eq!(path[0], occurrence);
    assert_ne!(targets[0].component, h.plate, "the copy's own plate");
    assert_machined_at(&doc, &path, targets[0].component, copied);
    let others: Vec<_> = doc
        .instances()
        .into_iter()
        .filter(|i| i.path.len() == 2 && i.path[0] == occurrence && i.path != path)
        .collect();
    assert!(!others.is_empty());
    assert!(
        others
            .iter()
            .all(|i| doc.machined_occurrences().at(&i.path).is_none())
    );
    assert_machined_at(&doc, &[h.occurrence, h.first], h.plate, cut);
}

#[test]
fn save_component_as_design_keeps_a_hole_cut_scope_inside_it() {
    let mut doc = Document::new(kernel());
    let h = holder(&mut doc);
    // A hole from the holder's XY plane down through its first plate.
    let hole = def(json!({"type": "hole",
        "placement": {"type": "plane", "plane": "xy", "points": [[5, 5, 0]]},
        "diameter": 3, "extent": {"type": "through_all"},
        "cut_scope": holder_scope(&h)}));
    let cut = doc.add_feature(&hole, None).unwrap().uid;
    assert_machined_at(&doc, &[h.occurrence, h.first], h.plate, cut);

    // The holder saved as a design: its root's hole drills the first
    // plate there, by the saved design's own paths.
    let dir = mitcad_model::testing::unique_temp_path("2160-save");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("holder.mitcad");
    doc.save_component_as_design(h.component, &path, &SaveComponentOptions::default())
        .unwrap();
    let saved = open(&path);
    let hole = saved
        .features()
        .find(|f| f.def.type_name() == "hole")
        .unwrap()
        .uid;
    let scope = stored_scope(&saved, hole);
    assert_eq!(scope.context.component, ComponentUid::ROOT);
    assert!(scope.context.occurrence.0.is_empty(), "{scope:?}");
    let targets = scope.stored_targets();
    assert_eq!(targets.len(), 1, "{scope:?}");
    assert_eq!(targets[0].occurrence.0.len(), 1, "{scope:?}");
    assert_machined_at(
        &saved,
        &targets[0].occurrence.0.clone(),
        targets[0].component,
        hole,
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_hole_that_runs_through_the_bodies_places_them_in_its_coordinates() {
    // (mitcad#7526) Three bodies of two components, moved in the assembly.
    // Holes of a given depth copied each of them for every preview.
    let mut doc = Document::new(kernel());
    doc.create_component(
        Some("Plate"),
        Transform::translation([0.0, 0.0, -5.0]),
        true,
    )
    .unwrap();
    block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Far"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();

    let mut transforms = |extent: Value| {
        let count = |doc: &Document<MockKernel>| {
            let calls = doc.kernel().calls.borrow();
            calls.get("transform").copied().unwrap_or(0)
        };
        let before = count(&doc);
        let hole = json!({"type": "hole",
            "placement": {"type": "plane", "plane": "xy", "points": [[5, 5, 0]]},
            "diameter": 3, "extent": extent,
            "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                          "targets": {"type": "automatic"}}});
        let uid = doc.add_feature(&def(hole), None).unwrap().uid;
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        let made = count(&doc) - before;
        doc.undo();
        made
    };
    let blind = transforms(json!({"type": "distance", "depth": 4}));
    let through = transforms(json!({"type": "through_all"}));
    assert_eq!(through, blind + 3);
}
