// SPDX-License-Identifier: MIT
//! Edit in Place (mitcad#2321) with the mock kernel: `holder.mitcad` holds
//! a plate of its own (a 10 × 10 × 5 block in the component Plate) and
//! links `part.mitcad` (one block) as the component `part` at x = 100, both
//! in one folder. The part's own document, edited in place, shows the
//! plate in a read-only component of its own that no save writes; an edit
//! changes the part and, at Finish, the holder's bodies in one undo step;
//! a sketch on the plate's face is frozen at once with a line in words;
//! Undo in the mode goes back only through the steps made in it; undoing
//! the holder's step after the part was saved leaves the file as it is and
//! marks the link changed, and Update brings the edits back; the part's
//! file opens on its own. A command the mode refuses or a cancel stops
//! leaves the design, Undo and Redo as before it (mitcad#6784).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::features::extrude_scope::AROUND_THE_DESIGN;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Plane;
use mitcad_model::test_support::{
    cancelled_leaves_redo, def, extrude, fails_and_leaves_redo, num, undo_a_step,
};
use mitcad_model::testing::MockKernel;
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

/// A design of `blocks` blocks 20 mm apart.
fn design(blocks: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for i in 0..blocks {
        block(&mut doc, 20.0 * i as f64);
    }
    doc
}

/// A design file opened as the application opens it: read, its links
/// followed from its folder, computed, not modified.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// The folder with `part.mitcad` (its blocks) and `holder.mitcad` (Plate's
/// block, and the part linked as `part`).
struct Pair {
    dir: PathBuf,
    holder: PathBuf,
    part: PathBuf,
    component: ComponentUid,
}

/// The part has one block and is placed at x = 100.
fn pair(name: &str) -> Pair {
    pair_of(name, 1, [100.0, 0.0, 0.0])
}

/// The part has `blocks` blocks and is placed at `at`.
fn pair_of(name: &str, blocks: usize, at: [f64; 3]) -> Pair {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let part = dir.join("part.mitcad");
    design(blocks).save_file(&part, FileFormat::Single).unwrap();
    let mut holder = Document::new(MockKernel::default());
    holder
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut holder, 0.0);
    holder.activate_component(ComponentUid::ROOT).unwrap();
    let options = InsertOptions {
        base: Some(dir.clone()),
        transform: Transform::translation(at),
        ..InsertOptions::default()
    };
    let (component, _) = holder
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    let path = dir.join("holder.mitcad");
    holder.save_file(&path, FileFormat::Single).unwrap();
    Pair {
        dir,
        holder: path,
        part,
        component,
    }
}

impl Pair {
    fn base(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    fn begin(&self, linked: &mut Document<MockKernel>, holder: &Document<MockKernel>) -> Value {
        let request = json!({"component": self.component.to_string(), "holder": "holder.mitcad"});
        let answer = begin_edit_in_place(linked, holder, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}"));
        serde_json::from_str(&answer).unwrap()
    }

    fn finish(
        &self,
        holder: &mut Document<MockKernel>,
        linked: &mut Document<MockKernel>,
    ) -> Value {
        let request = json!({"component": self.component.to_string(), "base": self.base()});
        let answer = finish_edit_in_place(holder, linked, &request.to_string())
            .unwrap_or_else(|e| panic!("finish: {e}"));
        serde_json::from_str(&answer).unwrap()
    }

    /// Whether the `links` query says the part's file changed.
    fn link_changed(&self, holder: &Document<MockKernel>) -> bool {
        let links = query(holder, json!({"query": "links", "base": self.base()}));
        links["links"][0]["changed"].as_bool().unwrap()
    }
}

/// Every feature of a design built.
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

#[test]
fn an_edit_in_place_changes_the_linked_design_and_the_holders_bodies() {
    let pair = pair("2321-edit");
    let mut holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let saved = std::fs::read_to_string(&pair.part).unwrap();
    assert_eq!(holder.component_bodies(pair.component).len(), 1);

    let begun = pair.begin(&mut linked, &holder);
    // The assembly around it: the plate's block, in a component of its own
    // that is no change to the design.
    assert_eq!(begun["name"], json!("part"), "{begun}");
    assert_eq!(begun["bodies"].as_array().unwrap().len(), 1, "{begun}");
    assert!(!linked.is_modified());
    assert_eq!(linked.undo_depth(), 0);
    let doc = query(&linked, json!({"query": "document"}));
    assert_eq!(doc["in_place"]["holder"], json!("holder.mitcad"), "{doc}");
    assert_eq!(doc["in_place"]["context"], begun["context"], "{doc}");
    // Read only: it cannot be activated or changed.
    let refused = linked
        .command(&json!({"cmd": "activate_component", "component": begun["context"]}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("the assembly around the design"),
        "{refused}"
    );
    // What a save writes has no assembly in it.
    let written = Document::from_json(&linked.to_json(), MockKernel::default()).unwrap();
    assert!(written.assembly().components.is_empty());

    // An edit: a second block in the part.
    block(&mut linked, 30.0);
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);
    assert!(linked.is_modified());

    let request = json!({"component": pair.component.to_string(), "base": pair.base()});
    let refused = finish_edit_in_place(&mut holder, &mut linked, &request.to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Save or discard"), "{refused}");
    assert!(linked.in_place_mode().is_some());
    assert_eq!(holder.component_bodies(pair.component).len(), 1);
    assert_eq!(std::fs::read_to_string(&pair.part).unwrap(), saved);

    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    linked.mark_saved();
    let done = pair.finish(&mut holder, &mut linked);
    assert_eq!(done["changed"], json!(true), "{done}");
    assert_eq!(done["saved"], json!(true), "{done}");
    assert_eq!(done["label"], json!("Edit in Place part"), "{done}");
    assert_eq!(
        done["messages"],
        json!(["part takes the edits made in place"]),
        "{done}"
    );
    assert_eq!(holder.component_bodies(pair.component).len(), 2);
    assert_eq!(holder.undo_depth(), 1);
    assert_eq!(holder.undo_label(), Some("Edit in Place part"));
    assert!(linked.in_place_mode().is_none());
    assert!(linked.assembly().components.is_empty());
    assert!(linked.assembly().occurrences.is_empty());
    assert_ne!(std::fs::read_to_string(&pair.part).unwrap(), saved);
    assert!(!pair.link_changed(&holder));

    // Nothing changed in the mode: no undo step in the holder.
    pair.begin(&mut linked, &holder);
    let done = pair.finish(&mut holder, &mut linked);
    assert_eq!(done["changed"], json!(false), "{done}");
    assert_eq!(holder.undo_depth(), 1);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// The mock kernel has the geometry of an imported body's faces only where
/// a test gives it: the plane of the plate's top `face`, and the surface a
/// sketch's plane is read from.
fn give_plate_top(linked: &Document<MockKernel>, face: &str) {
    let (origin, normal) = ([5.0, 5.0, 5.0], [0.0, 0.0, 1.0]);
    linked.kernel().measures_selections.set(true);
    linked
        .kernel()
        .side_planes
        .borrow_mut()
        .insert(face.to_owned(), Plane { origin, normal });
    linked
        .kernel()
        .surfaces
        .borrow_mut()
        .insert(face.to_owned(), SurfaceGeometry::Plane { origin, normal });
}

#[test]
fn a_pick_of_the_assembly_is_frozen_with_its_notice() {
    let pair = pair("2321-pick");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, &holder);
    let body = begun["bodies"][0].as_str().unwrap().to_owned();
    let feature = begun["feature"].as_str().unwrap();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    // The plate's top face, 5 mm up (in the part's coordinates as in the
    // holder's: the plate is not turned).
    let face = format!("{feature}:import(0)");
    give_plate_top(&linked, &face);
    let depth = linked.undo_depth();

    // A sketch on it: frozen at once, in the same undo step, with a line.
    let made = command(
        &mut linked,
        json!({"cmd": "sketch.create", "plane": {"face": face, "body": body},
               "occurrence": occurrence}),
    );
    let sketch = made["uid"].as_str().unwrap().to_owned();
    let name = linked
        .features()
        .find(|f| f.uid.to_string() == sketch)
        .map(|f| f.name.clone())
        .unwrap();
    assert_eq!(
        made["in_place_notices"],
        json!([format!(
            "{name}: its plane on the assembly is fixed where it is now; it will not follow \
             the assembly"
        )]),
        "{made}"
    );
    assert_eq!(linked.undo_depth(), depth + 1);
    let s = query(&linked, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(s["plane_link"], Value::Null, "{s}");
    assert!(s["frame"].is_object(), "{s}");
    all_built(&linked);

    // A command that refers to nothing of the assembly says nothing.
    let renamed = command(
        &mut linked,
        json!({"cmd": "rename_feature", "uid": sketch, "name": "On the plate"}),
    );
    assert!(renamed.get("in_place_notices").is_none(), "{renamed}");

    // Saved, the part opens on its own: the sketch on its fixed plane.
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    let opened = open(&pair.part);
    assert!(opened.assembly().components.is_empty());
    assert!(opened.features().any(|f| f.name == "On the plate"));
    all_built(&opened);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn undo_in_the_mode_goes_back_through_its_own_steps_only() {
    let pair = pair("2321-undo");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    // A step before the mode (the part edited in its tab before).
    block(&mut linked, 60.0);
    let before = linked.undo_depth();
    pair.begin(&mut linked, &holder);
    assert_eq!(linked.undo_depth(), before);
    block(&mut linked, 30.0);
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 3);
    let steps = linked.undo_depth() - before;
    assert!(steps > 0);

    // Undo: the part's steps made in the mode.
    for _ in 0..steps {
        assert!(linked.undo().is_some());
    }
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);
    assert_eq!(linked.undo_depth(), before);
    // Not past the mode's start: the assembly stays.
    assert_eq!(linked.undo(), None);
    assert_eq!(linked.undo_depth(), before);
    assert!(linked.in_place_mode().is_some());
    let context = linked.in_place_mode().unwrap().component;
    assert!(linked.assembly().component(context).is_some());
    // Redo takes them again.
    for _ in 0..steps {
        assert!(linked.redo().is_some());
    }
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 3);

    // Once the mode ends, the steps before it are there again, without the
    // assembly.
    linked.end_in_place().unwrap();
    while linked.undo().is_some() {}
    assert_eq!(linked.undo_depth(), 0);
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 1);
    assert!(linked.assembly().components.is_empty());
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn undoing_the_holders_step_after_save_marks_the_link_changed() {
    let pair = pair("2321-saved");
    let mut holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    pair.begin(&mut linked, &holder);
    block(&mut linked, 30.0);
    // Saved in the mode: the file has the edit and no assembly.
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    linked.mark_saved();
    let saved = std::fs::read_to_string(&pair.part).unwrap();

    let done = pair.finish(&mut holder, &mut linked);
    assert_eq!(done["saved"], json!(true), "{done}");
    assert!(!linked.is_modified());
    assert_eq!(holder.component_bodies(pair.component).len(), 2);
    assert_eq!(holder.undo_depth(), 1);
    // The link has the file's digest: nothing to update.
    assert!(!pair.link_changed(&holder));

    // Undone: the holder's bodies only; the file keeps the edit, so the
    // link says it changed, and Update brings the edit back.
    assert_eq!(holder.undo().as_deref(), Some("Edit in Place part"));
    assert_eq!(holder.component_bodies(pair.component).len(), 1);
    assert_eq!(std::fs::read_to_string(&pair.part).unwrap(), saved);
    assert!(pair.link_changed(&holder));
    let updated = command(
        &mut holder,
        json!({"cmd": "update_link", "component": pair.component.to_string(),
               "base": pair.base()}),
    );
    assert_eq!(updated["updated"], json!([pair.component]), "{updated}");
    assert_eq!(holder.component_bodies(pair.component).len(), 2);

    // The part's file opens on its own, with both blocks.
    let opened = open(&pair.part);
    assert_eq!(opened.component_bodies(ComponentUid::ROOT).len(), 2);
    assert!(opened.assembly().components.is_empty());
    all_built(&opened);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn discarding_source_edits_keeps_both_holders_and_the_source_file() {
    let pair = pair("2781-discard-source");
    let mut holder = open(&pair.holder);
    let second_holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let saved = std::fs::read(&pair.part).unwrap();
    pair.begin(&mut linked, &holder);
    block(&mut linked, 30.0);
    let request =
        json!({"component": pair.component.to_string(), "base": pair.base(), "discard": true});
    let answer: Value = serde_json::from_str(
        &finish_edit_in_place(&mut holder, &mut linked, &request.to_string()).unwrap(),
    )
    .unwrap();
    assert_eq!(answer["changed"], false);
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 1);
    assert_eq!(holder.component_bodies(pair.component).len(), 1);
    assert_eq!(second_holder.component_bodies(pair.component).len(), 1);
    holder.save_file(&pair.holder, FileFormat::Single).unwrap();
    assert_eq!(std::fs::read(&pair.part).unwrap(), saved);
    assert_eq!(holder.undo_depth(), 0);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn discarding_after_an_explicit_save_keeps_the_saved_edits() {
    let pair = pair("2781-discard-after-save");
    let mut holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    pair.begin(&mut linked, &holder);
    block(&mut linked, 30.0);
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    linked.mark_saved();
    block(&mut linked, 60.0);
    let request =
        json!({"component": pair.component.to_string(), "base": pair.base(), "discard": true});
    finish_edit_in_place(&mut holder, &mut linked, &request.to_string()).unwrap();
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);
    assert_eq!(holder.component_bodies(pair.component).len(), 2);
    assert_eq!(
        open(&pair.part).component_bodies(ComponentUid::ROOT).len(),
        2
    );
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// The uids of a `timeline` query's features, in order.
fn timeline_uids(timeline: &Value) -> Vec<String> {
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["uid"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_timeline_in_the_mode_lists_the_linked_designs_features_only() {
    // mitcad#2353: the assembly around the design is drawn, picked and
    // measured, but it is no row of the design's timeline, and the
    // timeline's positions are the design's own.
    let pair = pair("2353-timeline");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    // Two blocks: Sketch, Extrude, Sketch, Extrude.
    block(&mut linked, 60.0);
    let before = query(&linked, json!({"query": "timeline"}));
    let own = timeline_uids(&before);
    assert_eq!(own.len(), 4, "{before}");
    let document_before = query(&linked, json!({"query": "document"}));

    let begun = pair.begin(&mut linked, &holder);
    let feature = begun["feature"].as_str().unwrap().to_owned();
    let context: ComponentUid = begun["context"].as_str().unwrap().parse().unwrap();
    // In the design, first, so that it is computed whatever the marker.
    assert_eq!(
        linked.features().next().map(|f| f.uid.to_string()),
        Some(feature.clone())
    );
    assert_eq!(linked.in_place_leading(), 1);
    // The timeline lists the design's features only, with its marker.
    let timeline = query(&linked, json!({"query": "timeline"}));
    assert_eq!(timeline_uids(&timeline), own, "{timeline}");
    assert!(!timeline_uids(&timeline).contains(&feature), "{timeline}");
    assert_eq!(timeline["marker"], before["marker"], "{timeline}");
    assert!(
        timeline["features"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f.get("component").is_none()),
        "{timeline}"
    );
    let document = query(&linked, json!({"query": "document"}));
    assert_eq!(
        document["features"], document_before["features"],
        "{document}"
    );
    assert_eq!(document["marker"], document_before["marker"], "{document}");
    assert_eq!(linked.component_bodies(context).len(), 1);

    // The marker at the timeline's start: the design's features rolled
    // back, the assembly still there.
    command(&mut linked, json!({"cmd": "set_marker", "position": 0}));
    assert_eq!(
        query(&linked, json!({"query": "timeline"}))["marker"],
        json!(0)
    );
    assert!(linked.component_bodies(ComponentUid::ROOT).is_empty());
    assert_eq!(linked.component_bodies(context).len(), 1);
    command(&mut linked, json!({"cmd": "set_marker", "position": 4}));
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);

    // A position of the design's timeline: the second sketch first.
    let ok = query(
        &linked,
        json!({"query": "can_reorder", "uid": own[2], "index": 0}),
    );
    assert_eq!(ok["ok"], json!(true), "{ok}");
    command(
        &mut linked,
        json!({"cmd": "reorder_feature", "uid": own[2], "index": 0}),
    );
    let moved = query(&linked, json!({"query": "timeline"}));
    assert_eq!(
        timeline_uids(&moved),
        vec![
            own[2].clone(),
            own[0].clone(),
            own[1].clone(),
            own[3].clone()
        ],
        "{moved}"
    );
    assert_eq!(
        linked.features().next().map(|f| f.uid.to_string()),
        Some(feature.clone())
    );
    all_built(&linked);

    // Once the mode ends, the design's timeline is as it was in the mode.
    linked.end_in_place().unwrap();
    assert_eq!(linked.in_place_leading(), 0);
    let after = query(&linked, json!({"query": "timeline"}));
    assert_eq!(timeline_uids(&after), timeline_uids(&moved), "{after}");
    assert_eq!(after["marker"], json!(4), "{after}");
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn only_a_linked_design_is_edited_in_place() {
    let pair = pair("2321-refused");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let plate = holder
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Plate")
        .unwrap()
        .uid;
    let request = json!({"component": plate.to_string()});
    let refused = begin_edit_in_place(&mut linked, &holder, &request.to_string()).unwrap_err();
    assert!(
        refused.to_string().contains("Plate is not a linked design"),
        "{refused}"
    );
    assert!(linked.in_place_mode().is_none());
    // Nor the design's own top component.
    let refused = holder
        .in_place_context(ComponentUid::ROOT)
        .err()
        .expect("the root is refused")
        .to_string();
    assert!(refused.contains("is not a linked design"), "{refused}");
    // Not twice at once.
    pair.begin(&mut linked, &holder);
    let request = json!({"component": pair.component.to_string()});
    let refused = begin_edit_in_place(&mut linked, &holder, &request.to_string()).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("edited in place in holder.mitcad already"),
        "{refused}"
    );
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// Makes `path` read-only or writable again, as a project's access does.
#[allow(clippy::permissions_set_readonly_false)]
fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn a_source_whose_write_access_is_revoked_keeps_its_pending_edits() {
    // mitcad#2781: write access to the shared source taken away after its
    // edit in place began. The source's save is refused and its file stays
    // as it was; Finish is refused while the edits are pending; ended
    // keeping them, they stay in the source's document; the holder's Save
    // writes the holder only; with access back, the source saves them.
    let pair = pair("2781-read-only-source");
    let mut holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let saved = std::fs::read(&pair.part).unwrap();
    pair.begin(&mut linked, &holder);
    block(&mut linked, 30.0);
    set_read_only(&pair.part, true);
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&pair.part)
        .is_ok()
    {
        // A user the file system lets write anyway: nothing to check here.
        set_read_only(&pair.part, false);
        let _ = std::fs::remove_dir_all(&pair.dir);
        return;
    }
    let refused = linked
        .save_file(&pair.part, FileFormat::Single)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("cannot write"), "{refused}");
    assert_eq!(std::fs::read(&pair.part).unwrap(), saved);
    assert!(linked.is_modified());
    assert!(linked.in_place_mode().is_some());
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);

    let request = json!({"component": pair.component.to_string(), "base": pair.base()});
    let refused = finish_edit_in_place(&mut holder, &mut linked, &request.to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Save or discard"), "{refused}");
    assert!(linked.in_place_mode().is_some());

    let request = json!({"component": pair.component.to_string(), "base": pair.base(),
                         "keep_pending": true});
    let answer: Value = serde_json::from_str(
        &finish_edit_in_place(&mut holder, &mut linked, &request.to_string()).unwrap(),
    )
    .unwrap();
    assert_eq!(answer["saved"], json!(false), "{answer}");
    assert_eq!(answer["label"], Value::Null, "{answer}");
    assert!(linked.in_place_mode().is_none());
    assert!(linked.is_modified(), "the pending edits stay recoverable");
    assert_eq!(linked.component_bodies(ComponentUid::ROOT).len(), 2);
    assert_eq!(holder.component_bodies(pair.component).len(), 1);
    assert_eq!(holder.undo_depth(), 0);

    holder.save_file(&pair.holder, FileFormat::Single).unwrap();
    assert_eq!(std::fs::read(&pair.part).unwrap(), saved);

    set_read_only(&pair.part, false);
    linked.save_file(&pair.part, FileFormat::Single).unwrap();
    assert_eq!(
        open(&pair.part).component_bodies(ComponentUid::ROOT).len(),
        2
    );
    let _ = std::fs::remove_dir_all(&pair.dir);
}

/// Every `cut_scope` in a design file's JSON, wherever its feature is.
fn cut_scopes<'a>(value: &'a mut Value, found: &mut Vec<&'a mut Value>) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                if key == "cut_scope" {
                    found.push(field);
                } else {
                    cut_scopes(field, found);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                cut_scopes(item, found);
            }
        }
        _ => {}
    }
}

/// The targets of the one cut scope a design file's text holds; nothing in
/// it names the component `context` or the occurrence `occurrence`.
fn saved_targets(text: &str, context: &str, occurrence: &str) -> Value {
    let mut file: Value = serde_json::from_str(text).unwrap();
    let mut found = Vec::new();
    cut_scopes(&mut file, &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    let scope = found.remove(0);
    let written = scope.to_string();
    for id in [context, occurrence] {
        assert!(!written.contains(&format!("\"{id}\"")), "{written}");
    }
    scope["targets"].clone()
}

/// A cut through the part's blocks and the plate on them, by `kind`: a
/// rectangle over both blocks, or a hole in the first; its scope with
/// `targets`.
fn through_cut(doc: &mut Document<MockKernel>, kind: &str, targets: &Value) -> Value {
    let scope = json!({"context": {"component": "C0", "occurrence": ""}, "targets": targets});
    if kind == "hole" {
        return json!({"type": "hole",
            "placement": {"type": "plane", "plane": "xy", "points": [[5, 5, 0]]},
            "flip": true, "diameter": 3, "extent": {"type": "through_all"},
            "cut_scope": scope});
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [2.0, 2.0], &num(24.0), &num(4.0))
        .unwrap()
        .region;
    let profiles = json!([{"sketch": sketch, "region": region}]);
    if kind == "revolve" {
        return json!({"type": "revolve", "profiles": profiles, "axis": "y",
            "extent": {"type": "full"}, "operation": "cut", "cut_scope": scope});
    }
    json!({"type": "extrude", "profiles": profiles,
        "extent": {"type": "through_all", "both_sides": true}, "operation": "cut",
        "cut_scope": scope})
}

/// Whether a cut shaped the body (in the holder, inside what it imported).
fn is_cut(doc: &Document<MockKernel>, body: BodyUid) -> bool {
    doc.body_shape(body).unwrap().history.contains("cut(")
}

/// Which bodies of the component are cut.
fn cut_bodies(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<bool> {
    doc.component_bodies(component)
        .into_iter()
        .map(|b| is_cut(doc, b))
        .collect()
}

#[test]
fn a_cut_that_leaves_the_assembly_alone_stays_in_the_design() {
    // mitcad#6250: a through cut made in place with the assembly around the
    // design, which lies on it, unchecked under Affected components, and a
    // body of the design itself too.
    for kind in ["extrude", "hole"] {
        let pair = pair_of(&format!("6250-{kind}"), 2, [0.0, 0.0, -5.0]);
        let mut holder = open(&pair.holder);
        let mut linked = open(&pair.part);
        let begun = pair.begin(&mut linked, &holder);
        let context = begun["context"].as_str().unwrap().to_owned();
        let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
        let around: ComponentUid = context.parse().unwrap();
        let second = linked.component_bodies(ComponentUid::ROOT)[1];
        let own = json!([{"component": "C0", "occurrence": "", "body": second}]);
        let targets = json!({"type": "automatic",
            "excluded": [{"component": context, "occurrence": occurrence}],
            "excluded_bodies": own});
        let cut = through_cut(&mut linked, kind, &targets);
        let depth = linked.undo_depth();
        let made = command(&mut linked, json!({"cmd": "add_feature", "def": cut}));
        assert!(made.get("in_place_notices").is_none(), "{kind}: {made}");
        assert_eq!(linked.undo_depth(), depth + 1, "{kind}");

        // The scope names nothing of the assembly any more, and the cut
        // still leaves it alone while the mode lasts.
        let kept = json!({"type": "automatic", "excluded": [], "excluded_bodies": own});
        let feature = query(&linked, json!({"query": "feature", "uid": made["uid"]}));
        assert_eq!(feature["def"]["cut_scope"]["targets"], kept, "{feature}");
        all_built(&linked);
        assert_eq!(cut_bodies(&linked, ComponentUid::ROOT), [true, false]);
        assert_eq!(cut_bodies(&linked, around), [false], "{kind}");

        linked.save_file(&pair.part, FileFormat::Single).unwrap();
        linked.mark_saved();
        let text = std::fs::read_to_string(&pair.part).unwrap();
        assert_eq!(saved_targets(&text, &context, &occurrence), kept, "{kind}");

        // In the assembly after Finish, and after Update Link.
        pair.finish(&mut holder, &mut linked);
        assert_eq!(cut_bodies(&holder, pair.component), [true, false], "{kind}");
        all_built(&linked);
        assert_eq!(cut_bodies(&linked, ComponentUid::ROOT), [true, false]);
        holder.undo();
        assert_eq!(cut_bodies(&holder, pair.component), [false, false]);
        command(
            &mut holder,
            json!({"cmd": "update_link", "component": pair.component.to_string(),
                   "base": pair.base()}),
        );
        assert_eq!(cut_bodies(&holder, pair.component), [true, false], "{kind}");

        // The design opened on its own.
        let opened = open(&pair.part);
        all_built(&opened);
        assert_eq!(cut_bodies(&opened, ComponentUid::ROOT), [true, false]);
        let _ = std::fs::remove_dir_all(&pair.dir);
    }
}

#[test]
fn an_automatic_cut_in_the_mode_never_reaches_the_assembly() {
    // mitcad#6250: nothing excluded, so the assembly's row says why it is
    // left out.
    let pair = pair_of("6250-automatic", 1, [0.0, 0.0, -5.0]);
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, &holder);
    let context = begun["context"].as_str().unwrap().to_owned();
    let occurrence = begun["occurrence"].as_str().unwrap().to_owned();
    let around: ComponentUid = context.parse().unwrap();
    let cut = through_cut(&mut linked, "extrude", &json!({"type": "automatic"}));
    let report = linked.preview_add(&def(cut), None).unwrap();
    let targets = report.cut_targets.expect("the Affected components");
    assert!(targets.can_commit);
    let row = targets
        .rows
        .iter()
        .find(|r| r.component == around)
        .unwrap_or_else(|| panic!("no row of the assembly: {:?}", targets.rows));
    assert!(!row.eligible && !row.checked, "{row:?}");
    assert_eq!(row.reason.as_deref(), Some(AROUND_THE_DESIGN));

    // A feature the freezing after a command has not seen: what a save
    // writes and what the mode leaves name nothing of the assembly either.
    let excluding = json!({"type": "automatic",
        "excluded": [{"component": context, "occurrence": occurrence}]});
    let revolve = through_cut(&mut linked, "revolve", &excluding);
    let uid = linked.add_feature(&def(revolve), None).unwrap().uid;
    let clean = json!({"type": "automatic", "excluded": [], "excluded_bodies": []});
    let text = linked.to_json();
    assert_eq!(saved_targets(&text, &context, &occurrence), clean);
    linked.end_in_place().unwrap();
    let feature = query(&linked, json!({"query": "feature", "uid": uid.to_string()}));
    assert_eq!(feature["def"]["cut_scope"]["targets"], clean, "{feature}");
    all_built(&linked);
    assert_eq!(cut_bodies(&linked, ComponentUid::ROOT), [true]);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_design_saved_with_an_exclusion_of_the_assembly_cuts() {
    // mitcad#6250: a file as 0.95.0 saved it from Edit in Place, its cut
    // excluding a component and an occurrence the design does not have.
    let pair = pair_of("6250-saved", 1, [0.0, 0.0, -5.0]);
    let mut part = open(&pair.part);
    let cut = through_cut(&mut part, "extrude", &json!({"type": "automatic"}));
    let uid = part.add_feature(&def(cut), None).unwrap().uid;
    let body = part.component_bodies(ComponentUid::ROOT)[0];
    let mut file: Value = serde_json::from_str(&part.to_json()).unwrap();
    let mut found = Vec::new();
    cut_scopes(&mut file, &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)["targets"] = json!({"type": "automatic",
        "excluded": [{"component": "C1", "occurrence": "O1"}],
        "excluded_bodies": [{"component": "C1", "occurrence": "O1", "body": body}]});
    std::fs::write(&pair.part, file.to_string()).unwrap();

    let mut linked = open(&pair.part);
    all_built(&linked);
    assert_eq!(cut_bodies(&linked, ComponentUid::ROOT), [true]);
    let mut holder = open(&pair.holder);
    command(
        &mut holder,
        json!({"cmd": "update_link", "component": pair.component.to_string(),
               "base": pair.base()}),
    );
    assert_eq!(cut_bodies(&holder, pair.component), [true]);

    // Edited in place again: the exclusion, which would name the assembly
    // shown now, is gone from what is saved, without a line.
    let begun = pair.begin(&mut linked, &holder);
    assert!(!linked.is_modified());
    let renamed = command(
        &mut linked,
        json!({"cmd": "rename_feature", "uid": uid.to_string(), "name": "Slot"}),
    );
    assert!(renamed.get("in_place_notices").is_none(), "{renamed}");
    let context = begun["context"].as_str().unwrap();
    let occurrence = begun["occurrence"].as_str().unwrap();
    assert_eq!(
        saved_targets(&linked.to_json(), context, occurrence),
        json!({"type": "automatic", "excluded": [], "excluded_bodies": []})
    );
    assert_eq!(cut_bodies(&linked, ComponentUid::ROOT), [true]);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_joint_to_the_assembly_is_refused_and_leaves_redo() {
    // mitcad#6784: the check after the command refuses it.
    const REFUSED: &str = "make joints to the assembly in the assembly itself";
    let pair = pair("6784-joint");
    let holder = open(&pair.holder);
    let mut linked = open(&pair.part);
    let begun = pair.begin(&mut linked, &holder);
    let (_, arm) = linked
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let at = |occurrence: &str| json!({"occurrence": occurrence, "geometry": {"point": [0, 0, 0]}});
    let around = begun["occurrence"].as_str().unwrap();
    let joint = json!({"cmd": "add_feature", "def": {"type": "joint", "kind": "rigid",
                       "a": at(&arm.to_string()), "b": at(around)}});
    undo_a_step(&mut linked);
    let refused = fails_and_leaves_redo(&mut linked, |doc| doc.command(&joint.to_string()));
    assert!(refused.contains(REFUSED), "{refused}");

    // In an array the commands before it stay, as with any that fails.
    let depth = linked.undo_depth();
    let sketch = json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy"}});
    let refused = linked
        .command(&json!([sketch, joint]).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.starts_with("commands[1]: "), "{refused}");
    assert!(refused.contains(REFUSED), "{refused}");
    assert_eq!(linked.undo_depth(), depth + 1);
    assert_eq!(linked.redo_label(), None);
    all_built(&linked);
    let _ = std::fs::remove_dir_all(&pair.dir);
}

#[test]
fn a_command_cancelled_while_its_picks_are_frozen_leaves_redo() {
    // mitcad#6784: the sketch on the plate's face is made, and the cancel
    // comes before it is fixed where it is.
    let pair = pair("6784-cancel");
    let holder = open(&pair.holder);
    let begin = || {
        let mut linked = open(&pair.part);
        let begun = pair.begin(&mut linked, &holder);
        let face = format!("{}:import(0)", begun["feature"].as_str().unwrap());
        give_plate_top(&linked, &face);
        let sketch = json!({"cmd": "sketch.create",
                            "plane": {"face": face, "body": begun["bodies"][0]},
                            "occurrence": begun["occurrence"]});
        (linked, sketch.to_string())
    };
    let (_, sketch) = begin();
    cancelled_leaves_redo(1, || begin().0, |doc| doc.command(&sketch));
    let _ = std::fs::remove_dir_all(&pair.dir);
}
