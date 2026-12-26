// SPDX-License-Identifier: MIT
//! View › Show's finer kinds and its subassembly scope (mitcad#5530, GitHub
//! mitcad/Mitcad#1759): `set_view_show` hides planes, axes, points and
//! curves apart, planar and 3D sketches apart, surface and mesh bodies,
//! joints and annotations; Construction and Sketches stay groups, so that
//! designs and scripts made before work as they did; with `occurrence` a
//! kind is hidden in that occurrence and everything below it only. No
//! light bulb changes, and the surface and mesh bodies hidden are left out
//! of the shown instances that Export's Visible bodies writes.

use serde_json::{Value, json};

use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn display(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["display"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The `show` of the `document` query with these kinds hidden.
fn show_without(hidden: &[&str]) -> Value {
    let mut show = serde_json::Map::new();
    for key in [
        "origins",
        "construction",
        "planes",
        "axes",
        "points",
        "curves",
        "sketches",
        "planar_sketches",
        "sketches_3d",
        "surface_bodies",
        "mesh_bodies",
        "joints",
        "annotations",
    ] {
        let group: &[&str] = match key {
            "construction" => &["planes", "axes", "points", "curves"],
            "sketches" => &["planar_sketches", "sketches_3d"],
            other => &[other][..],
        };
        let shown = group.iter().all(|k| !hidden.contains(k)) && !hidden.contains(&key);
        show.insert(key.to_owned(), json!(shown));
    }
    Value::Object(show)
}

fn body(name: &str, history: &str, faces: usize) -> ImportBody<MockShape> {
    ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, faces),
        face_colors: Vec::new(),
    }
}

/// The bodies of a base feature in the active component: a solid, a
/// surface body and, with `mesh`, a mesh body.
fn bodies(doc: &mut Document<MockKernel>, mesh: bool) -> Vec<BodyUid> {
    let mut made = vec![body("Solid", "solid", 6), body("Surface", "sheet", 4)];
    if mesh {
        made.push(body("Scan", "mesh triangles", 4));
    }
    doc.add_base_feature(BaseInput::new(made))
        .unwrap()
        .bodies
        .iter()
        .map(|b| b.uid)
        .collect()
}

/// The root with a solid, a surface and a mesh body; Frame placed in the
/// root with Skin (a solid and a surface body) placed in Frame; and Skin
/// placed once more in the root.
struct Design {
    doc: Document<MockKernel>,
    root: Vec<BodyUid>,
    skin: Vec<BodyUid>,
    frame: OccurrenceUid,
    inner: OccurrenceUid,
    outer: OccurrenceUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let root = bodies(&mut doc, true);
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    let (_, inner) = doc
        .create_component(Some("Skin"), Transform::IDENTITY, true)
        .unwrap();
    let skin = bodies(&mut doc, false);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let outer = doc
        .copy_occurrence(inner, Some(Transform::translation([50.0, 0.0, 0.0])))
        .unwrap();
    Design {
        doc,
        root,
        skin,
        frame,
        inner,
        outer,
    }
}

/// `path:body` of each placement the view shows (`shown`: as Export's
/// Visible bodies writes them; else the visible ones).
fn placed(doc: &Document<MockKernel>, shown: bool) -> Vec<String> {
    let instances = if shown {
        doc.shown_instances()
    } else {
        doc.instances().into_iter().filter(|i| i.visible).collect()
    };
    instances
        .iter()
        .map(|i| {
            let path: Vec<String> = i.path.iter().map(ToString::to_string).collect();
            format!("{}:{}", path.join("/"), i.body)
        })
        .collect()
}

fn at(path: &[OccurrenceUid], body: BodyUid) -> String {
    let path: Vec<String> = path.iter().map(ToString::to_string).collect();
    format!("{}:{}", path.join("/"), body)
}

/// The bodies' own light bulbs, from the `bodies` query.
fn body_bulbs(doc: &Document<MockKernel>) -> Vec<(Value, bool)> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["uid"].clone(),
                b.get("visible").and_then(Value::as_bool).unwrap_or(true),
            )
        })
        .collect()
}

#[test]
fn hiding_surface_bodies_leaves_the_solids_and_export_writes_what_is_shown() {
    let Design {
        mut doc,
        root,
        skin,
        frame,
        inner,
        outer,
    } = design();
    let everything = placed(&doc, false);
    assert_eq!(everything.len(), 7, "{everything:?}");
    let bulbs = body_bulbs(&doc);

    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false}),
    );
    assert_eq!(undo_label(&doc), "Hide All Surface Bodies");
    assert_eq!(display(&doc)["show"], show_without(&["surface_bodies"]));
    let solids_and_mesh = vec![
        at(&[], root[0]),
        at(&[], root[2]),
        at(&[frame, inner], skin[0]),
        at(&[outer], skin[0]),
    ];
    let mut found = placed(&doc, false);
    found.sort();
    let mut wanted = solids_and_mesh.clone();
    wanted.sort();
    assert_eq!(
        found, wanted,
        "every surface body is left out, every solid stays"
    );
    let mut exported = placed(&doc, true);
    exported.sort();
    assert_eq!(
        exported, wanted,
        "Export's Visible bodies writes only what is shown"
    );
    assert_eq!(body_bulbs(&doc), bulbs, "no light bulb changes");

    // Mesh bodies too, then both shown again in one step.
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "mesh_bodies": false}),
    );
    assert_eq!(undo_label(&doc), "Hide All Mesh Bodies");
    assert!(!placed(&doc, false).contains(&at(&[], root[2])));
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": true, "mesh_bodies": true}),
    );
    assert_eq!(
        undo_label(&doc),
        "Show All Surface Bodies, Show All Mesh Bodies"
    );
    assert_eq!(display(&doc).get("show"), None);
    assert_eq!(placed(&doc, false), everything);
    assert_eq!(body_bulbs(&doc), bulbs);
    // Undo takes the steps back one at a time.
    doc.undo();
    assert!(!placed(&doc, false).contains(&at(&[], root[1])));
}

#[test]
fn construction_and_sketches_stay_groups_for_designs_and_scripts_made_before() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    // A design saved before: Construction and Sketches hidden as it kept
    // them.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["display"] = json!({"hidden": {"construction": true, "sketches": true}});
    let mut old = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    old.recompute();
    assert_eq!(
        display(&old)["show"],
        show_without(&[
            "planes",
            "axes",
            "points",
            "curves",
            "planar_sketches",
            "sketches_3d"
        ])
    );
    // Saved again as it was read.
    let saved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert_eq!(
        saved["display"]["hidden"],
        json!({"construction": true, "sketches": true})
    );

    // Planes shown alone: Construction is no longer hidden whole, and the
    // file keeps the three kinds still hidden by their keys.
    command(&mut old, json!({"cmd": "set_view_show", "planes": true}));
    assert_eq!(undo_label(&old), "Show All Planes");
    assert_eq!(
        display(&old)["show"],
        show_without(&["axes", "points", "curves", "planar_sketches", "sketches_3d"])
    );
    let saved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert_eq!(
        saved["display"]["hidden"],
        json!({"axes": true, "points": true, "curves": true, "sketches": true})
    );

    // A script that sends `construction` and `sketches` as before.
    command(
        &mut old,
        json!({"cmd": "set_view_show", "construction": true, "sketches": true}),
    );
    assert_eq!(undo_label(&old), "Show All Construction, Show All Sketches");
    assert_eq!(display(&old).get("show"), None);
    // Nothing of it is left in the file.
    let saved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert_eq!(saved.get("display"), None);
    command(
        &mut old,
        json!({"cmd": "set_view_show", "construction": false}),
    );
    assert_eq!(undo_label(&old), "Hide All Construction");
    assert_eq!(
        display(&old)["show"],
        show_without(&["planes", "axes", "points", "curves"])
    );
    // A group and one of its kinds in one command: the group first.
    command(
        &mut old,
        json!({"cmd": "set_view_show", "construction": false, "axes": true}),
    );
    assert_eq!(undo_label(&old), "Show All Axes");
    assert_eq!(
        display(&old)["show"],
        show_without(&["planes", "points", "curves"])
    );
    // 3D sketches apart from the planar ones.
    command(
        &mut old,
        json!({"cmd": "set_view_show", "sketches_3d": false}),
    );
    assert_eq!(undo_label(&old), "Hide All 3D Sketches");
    let saved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert_eq!(
        saved["display"]["hidden"],
        json!({"planes": true, "points": true, "curves": true, "sketches_3d": true})
    );
    let mut opened = Document::from_json(&old.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(display(&opened), display(&old), "read back as saved");
}

#[test]
fn an_occurrence_hides_a_kind_in_itself_and_below_it_only() {
    let Design {
        mut doc,
        root,
        skin,
        frame,
        inner,
        outer,
    } = design();
    let bulbs = body_bulbs(&doc);
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false, "occurrence": frame.to_string()}),
    );
    assert_eq!(undo_label(&doc), "Hide Surface Bodies in Frame:1");
    assert_eq!(
        display(&doc).get("show"),
        None,
        "the whole design's kinds as they were"
    );
    assert_eq!(
        display(&doc)["scoped"],
        json!({frame.to_string(): show_without(&["surface_bodies"])})
    );
    let shown = placed(&doc, true);
    assert!(
        !shown.contains(&at(&[frame, inner], skin[1])),
        "Skin's surface in Frame is hidden: {shown:?}"
    );
    for kept in [
        at(&[frame, inner], skin[0]),
        at(&[outer], skin[1]),
        at(&[], root[1]),
    ] {
        assert!(shown.contains(&kept), "{kept} stays: {shown:?}");
    }
    assert_eq!(body_bulbs(&doc), bulbs, "no light bulb changes");

    // Saved with the design and read back.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        saved["display"]["scoped"],
        json!({frame.to_string(): {"surface_bodies": true}})
    );
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(placed(&opened, true), shown);

    // The inner occurrence by its path, by its uid alone (placed in one
    // place) and by names: the same scope.
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "mesh_bodies": false, "occurrence": format!("{frame}/{inner}")}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "planes": false, "occurrence": inner.to_string()}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "axes": false, "occurrence": "Frame:1/Skin:1"}),
    );
    let scoped = display(&doc)["scoped"].clone();
    assert_eq!(
        scoped[format!("{frame}/{inner}")],
        show_without(&["mesh_bodies", "planes", "axes"]),
        "{scoped}"
    );
    // Showing a kind in an occurrence shows nothing its parent hides.
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": true, "occurrence": format!("{frame}/{inner}")}),
    );
    assert!(!placed(&doc, true).contains(&at(&[frame, inner], skin[1])));
    // Shown again where it was hidden: nothing of it is left.
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": true, "occurrence": frame.to_string()}),
    );
    assert_eq!(undo_label(&doc), "Show Surface Bodies in Frame:1");
    assert!(placed(&doc, true).contains(&at(&[frame, inner], skin[1])));
    command(
        &mut doc,
        json!({"cmd": "set_view_show", "mesh_bodies": true, "planes": true, "axes": true,
               "occurrence": format!("{frame}/{inner}")}),
    );
    assert_eq!(display(&doc).get("scoped"), None);
    assert_eq!(body_bulbs(&doc), bulbs);

    // The design's annotations are the whole design's; an occurrence
    // placed in two places needs its path; one that is not there is
    // refused.
    let refused = refusal(
        &mut doc,
        json!({"cmd": "set_view_show", "annotations": false, "occurrence": frame.to_string()}),
    );
    assert!(refused.contains("whole design"), "{refused}");
    // Frame placed a second time: Skin in it is at two paths.
    doc.copy_occurrence(frame, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    let refused = refusal(
        &mut doc,
        json!({"cmd": "set_view_show", "planes": false, "occurrence": inner.to_string()}),
    );
    assert!(refused.contains("more than one place"), "{refused}");
    let refused = refusal(
        &mut doc,
        json!({"cmd": "set_view_show", "planes": false, "occurrence": "O99"}),
    );
    assert!(refused.contains("no such occurrence"), "{refused}");
}

#[test]
fn an_occurrence_s_kinds_reach_into_a_linked_design_below_it() {
    let dir = mitcad_model::testing::unique_temp_dir("5530-linked");
    let mut part = Document::new(MockKernel::default());
    let linked_bodies = bodies(&mut part, false);
    part.save_file(&dir.join("skin.mitcad"), FileFormat::Single)
        .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "skin.mitcad",
               "base": dir.to_string_lossy(), "name": "Linked"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "skin.mitcad",
               "base": dir.to_string_lossy(), "name": "Beside"}),
    );
    let before = placed(&doc, true);
    assert_eq!(
        before.len(),
        4,
        "the linked design's two bodies twice: {before:?}"
    );

    command(
        &mut doc,
        json!({"cmd": "set_view_show", "surface_bodies": false, "occurrence": frame.to_string()}),
    );
    let shown = placed(&doc, true);
    let in_frame: Vec<&String> = shown
        .iter()
        .filter(|p| p.starts_with(&format!("{frame}/")))
        .collect();
    assert_eq!(
        in_frame.len(),
        1,
        "the linked surface in Frame is hidden, its solid stays: {shown:?}"
    );
    assert_eq!(
        shown.len(),
        3,
        "the linked design beside Frame keeps its surface: {shown:?}"
    );
    assert_eq!(linked_bodies.len(), 2);
    mitcad_model::testing::remove_temp(&dir);
}
