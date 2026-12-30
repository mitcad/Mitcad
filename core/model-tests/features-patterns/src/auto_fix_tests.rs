// SPDX-License-Identifier: MIT
//! Auto Fix (mitcad#1223) with the mock kernel: a region found as another
//! and as the sum of two, a renamed face, a face the fix renames followed
//! in a later feature, a face whole again and an edge on a renumbered piece
//! (mitcad#7261), and an ambiguous reference that is left with its error.
//! After Auto Fix the definitions name what was found, the bodies are the
//! same (volume, faces), no warning is left, and one undo restores them.

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The front face of the block: line c1 between c4 and c2.
const FRONT: &str = "F2:side(c1[c4,c2])";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
}

fn warnings(doc: &Document<MockKernel>, uid: u64) -> Vec<String> {
    doc.warnings(FeatureUid(uid)).to_vec()
}

/// A feature's definition as the `feature` query gives it.
fn def(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

/// The timeline entry of a feature.
fn timeline_entry(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .cloned()
        .unwrap_or_else(|| panic!("no {uid} in the timeline"))
}

/// The bodies at the marker: uid, volume and the number of faces.
///
/// The tests compare these for equality on purpose, the volumes too: a fix
/// that writes the name the computation already found makes the same bodies
/// by the same computation, not near ones.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, f64, usize)> {
    doc.bodies()
        .iter()
        .map(|b| {
            let volume = doc.kernel().mass_properties(b.shape).unwrap().volume;
            (b.uid.to_string(), volume, b.shape.faces.len())
        })
        .collect()
}

/// The keys a region warning says the reference was found as, the main
/// one first.
fn found_keys(warning: &str) -> Vec<String> {
    let (_, rest) = warning
        .split_once(" found as ")
        .expect("a found-as warning");
    let (found, _) = rest.split_once(" after a change in ").unwrap();
    found.split(" + ").map(str::to_owned).collect()
}

fn profile(region: &str) -> Value {
    json!({"sketch": "F1", "region": region})
}

/// Sketch1 (F1) with a 40 x 10 rectangle (c1..c4), the kernel measuring.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 40, "height": 10}),
    );
    doc
}

fn extrude(doc: &mut Document<MockKernel>, profiles: Value) {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": profiles,
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_eq!(status(doc, 2), FeatureStatus::Ok);
}

fn auto_fix(doc: &mut Document<MockKernel>, features: &[&str]) -> Value {
    command(doc, json!({"cmd": "auto_fix", "features": features}))
}

/// Sketch1 (F1) with a 60 x 40 rectangle (c1..c4) extruded by Extrude1
/// (F2).
fn block() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.measures.set(true);
    block_with(kernel)
}

fn block_with(kernel: MockKernel) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    extrude(&mut doc, json!([profile(RECT)]));
    doc
}

fn round_corner(doc: &mut Document<MockKernel>, a: &str, b: &str) {
    command(
        doc,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": a, "b": b, "radius": 3}),
    );
}

/// The one side face of Extrude1 (F2) on `curve` in the body.
fn side(doc: &Document<MockKernel>, curve: &str) -> String {
    let prefix = format!("F2:side({curve}[");
    let found: Vec<String> = doc
        .bodies()
        .iter()
        .flat_map(|b| b.shape.faces.iter().map(ToString::to_string))
        .filter(|f| f.starts_with(&prefix))
        .collect();
    assert_eq!(found.len(), 1, "{prefix}: {found:?}");
    found[0].clone()
}

/// A region a sketch change renamed (the left half of the plate, whose
/// dividing line is deleted) is found as the whole plate: Auto Fix writes
/// the plate's key.
#[test]
fn a_region_found_as_another_takes_its_key() {
    let mut doc = plate();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [20, 0], "end": [20, 10]}),
    );
    let left: Vec<String> = query(&doc, json!({"query": "profiles"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["region"].as_str().unwrap().to_owned())
        .filter(|r| r.contains("c4["))
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    let left = left[0].clone();
    extrude(&mut doc, json!([profile(&left)]));
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [line["made"][0]]}),
    );
    let regions = query(&doc, json!({"query": "profiles"}));
    assert_eq!(regions.as_array().unwrap().len(), 1, "{regions}");
    let whole = regions[0]["region"].as_str().unwrap().to_owned();
    let said = format!("region {left} found as {whole} after a change in Sketch1");
    assert_eq!(warnings(&doc, 2), [said.as_str()]);
    assert_eq!(timeline_entry(&doc, "F2")["auto_fix"], json!(1));
    let before = bodies(&doc);
    let depth = doc.undo_depth();

    let report = auto_fix(&mut doc, &["F2"]);
    assert_eq!(
        report["message"], "Auto Fix: 1 of 1 warning fixed",
        "{report}"
    );
    assert_eq!(report["fixed"], 1);
    assert_eq!(report["changed"], json!(["F2"]));
    assert_eq!(report["left"], json!([]));
    assert_eq!(report["label"], "Auto Fix Extrude1");
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(&whole)]));
    assert_eq!(status(&doc, 2), FeatureStatus::Ok);
    assert!(warnings(&doc, 2).is_empty());
    assert_eq!(timeline_entry(&doc, "F2")["auto_fix"], Value::Null);
    assert_eq!(bodies(&doc), before);
    // One undo step, which restores the reference and its warning.
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Auto Fix Extrude1"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(&left)]));
    assert_eq!(warnings(&doc, 2), [said.as_str()]);
    assert_eq!(bodies(&doc), before);
}

/// The plate split by a line: its reference is found as the two pieces,
/// and Auto Fix lists both, the main one first, as the computation used
/// them; the mock kernel's body per piece keeps its number.
#[test]
fn a_region_found_as_the_sum_of_two_lists_both() {
    let mut doc = plate();
    extrude(&mut doc, json!([profile(RECT)]));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [30, 0], "end": [30, 10]}),
    );
    let said = warnings(&doc, 2);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(&format!("region {RECT} found as r{{")),
        "{said:?}"
    );
    let pieces = found_keys(&said[0]);
    assert_eq!(pieces.len(), 2, "{said:?}");
    let before = bodies(&doc);
    assert_eq!(before.len(), 2, "a body per piece: {before:?}");
    let depth = doc.undo_depth();

    let report = auto_fix(&mut doc, &["F2"]);
    assert_eq!(
        report["message"], "Auto Fix: 1 of 1 warning fixed",
        "{report}"
    );
    let expected: Vec<Value> = pieces.iter().map(|k| profile(k.as_str())).collect();
    assert_eq!(def(&doc, "F2")["profiles"], json!(expected));
    assert!(warnings(&doc, 2).is_empty());
    assert_eq!(bodies(&doc), before);
    assert_eq!(doc.undo_depth(), depth + 1);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(RECT)]));
    assert_eq!(warnings(&doc, 2), said);
    // Redone, it is fixed again.
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(def(&doc, "F2")["profiles"], json!(expected));
    assert!(warnings(&doc, 2).is_empty());
}

/// The shell's removed face renamed by a rounded corner: Auto Fix writes
/// the new name, and the shelled body is the same.
#[test]
fn a_renamed_face_takes_its_new_name() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [FRONT], "inside": 2}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    round_corner(&mut doc, "c1", "c2");
    // The front face's name now, on the body before the shell.
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    let front = side(&doc, "c1");
    assert_ne!(front, FRONT);
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    let said = format!("face {FRONT} found as {front} after a change in Sketch1");
    assert_eq!(warnings(&doc, 3), [said.as_str()]);
    assert_eq!(timeline_entry(&doc, "F3")["auto_fix"], json!(1));
    let before = bodies(&doc);
    let extrusion = warnings(&doc, 2);
    let depth = doc.undo_depth();

    let report = auto_fix(&mut doc, &["F3"]);
    assert_eq!(
        report["message"], "Auto Fix: 1 of 1 warning fixed",
        "{report}"
    );
    assert_eq!(report["label"], "Auto Fix Shell1");
    assert_eq!(def(&doc, "F3")["faces"], json!([front]));
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty());
    assert_eq!(bodies(&doc), before);
    // The extrusion was not asked for: it keeps what it says.
    assert_eq!(warnings(&doc, 2), extrusion);
    assert_eq!(doc.undo_depth(), depth + 1);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(def(&doc, "F3")["faces"], json!([FRONT]));
    assert_eq!(warnings(&doc, 3), [said.as_str()]);
    assert_eq!(bodies(&doc), before);
}

/// A shell on an end face by the number MitCad gave it before the ends had
/// names of their own (`turned_ends.rs`). A rounded corner changes the
/// profile's region; the extrusion's faces keep the key it holds, so the
/// shell says nothing. Once the extrusion holds the region's new key, by an
/// edit or by Auto Fix, the shell keeps that end with a warning, and Auto
/// Fix writes the end's own name (mitcad#7259).
#[test]
fn a_former_end_name_takes_the_ends_name_after_a_sketch_edit() {
    let extrusion = |region: &str| {
        json!({"type": "extrude", "profiles": [profile(region)],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"})
    };
    let mut doc = block();
    let stored = format!("F2:start({RECT})#0");
    let was_start = |doc: &Document<MockKernel>, region: &str| {
        for (role, number) in [("end", 0), ("start", 1)] {
            doc.kernel().face_aliases.lock().unwrap().insert(
                format!("F2:{role}({region})"),
                vec![format!("F2:was_start({region})#{number}")],
            );
        }
    };
    was_start(&doc, RECT);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [stored], "inside": 2}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert_eq!(warnings(&doc, 3), Vec::<String>::new());

    round_corner(&mut doc, "c1", "c2");
    let said = warnings(&doc, 2);
    assert_eq!(said.len(), 1, "{said:?}");
    let new = found_keys(&said[0]).remove(0);
    assert_ne!(new, RECT);
    was_start(&doc, &new);
    let end = format!("F2:end({new})");
    assert_eq!(warnings(&doc, 3), Vec::<String>::new());

    // The profile picked again.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrusion(&new)}),
    );
    assert!(warnings(&doc, 2).is_empty());
    assert_eq!(
        warnings(&doc, 3),
        [format!(
            "face {stored} found as {end} after a change in Sketch1"
        )]
    );
    let before = bodies(&doc);
    auto_fix(&mut doc, &["F3"]);
    assert_eq!(def(&doc, "F3")["faces"], json!([end]));
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty());
    assert_eq!(bodies(&doc), before);

    // Auto Fix of the extrusion instead writes both.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(warnings(&doc, 2), said);
    let report = auto_fix(&mut doc, &["F2"]);
    assert_eq!(report["followed"], json!(["F3"]), "{report}");
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(&new)]));
    assert_eq!(def(&doc, "F3")["faces"], json!([end]));
    for uid in [2, 3] {
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        assert!(warnings(&doc, uid).is_empty(), "F{uid}");
    }
}

/// The extrusion's region renamed: its end face takes the region's new
/// key, so the shell that removes that face finds it again, and the same
/// Auto Fix writes the face's new name into the shell too.
#[test]
fn a_face_the_fix_renames_is_followed_in_a_later_feature() {
    let mut doc = block();
    let top = format!("F2:end({RECT})");
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [top], "inside": 2}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    round_corner(&mut doc, "c1", "c2");
    let said = warnings(&doc, 2);
    assert_eq!(said.len(), 1, "{said:?}");
    let keys = found_keys(&said[0]);
    assert_eq!(keys.len(), 1, "{said:?}");
    // The main region carries the old key: the shell finds its face.
    assert!(warnings(&doc, 3).is_empty());
    let before = bodies(&doc);
    let depth = doc.undo_depth();

    let report = auto_fix(&mut doc, &["F2"]);
    assert_eq!(
        report["message"], "Auto Fix: 1 of 1 warning fixed; also updated: Shell1",
        "{report}"
    );
    assert_eq!(report["changed"], json!(["F2", "F3"]));
    assert_eq!(report["followed"], json!(["F3"]));
    assert_eq!(report["label"], "Auto Fix Extrude1");
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(&keys[0])]));
    assert_eq!(
        def(&doc, "F3")["faces"],
        json!([format!("F2:end({})", keys[0])])
    );
    for uid in [2, 3] {
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        assert!(warnings(&doc, uid).is_empty(), "F{uid}");
    }
    assert_eq!(bodies(&doc).len(), before.len());
    for ((uid, volume, faces), (uid_before, volume_before, faces_before)) in
        bodies(&doc).iter().zip(&before)
    {
        assert_eq!((uid, faces), (uid_before, faces_before));
        assert!(
            (volume - volume_before).abs() < 1e-6,
            "{volume} {volume_before}"
        );
    }
    // One step undoes both.
    assert_eq!(doc.undo_depth(), depth + 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(def(&doc, "F2")["profiles"], json!([profile(RECT)]));
    assert_eq!(def(&doc, "F3")["faces"], json!([top]));
    assert_eq!(warnings(&doc, 2), said);
}

/// A reference that is ambiguous after a sketch change fails its feature:
/// Auto Fix leaves it, says what to do, and fixes what it can beside it.
#[test]
fn an_ambiguous_reference_is_left_with_its_error() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": [FRONT], "inside": 2}}),
    );
    round_corner(&mut doc, "c4", "c1");
    round_corner(&mut doc, "c1", "c2");
    // A notch across c1 splits it into two pieces, each as like the
    // reference.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [20, -5],
               "width": 20, "height": 10}),
    );
    let FeatureStatus::Failed(tie) = status(&doc, 3) else {
        panic!("the shell did not fail");
    };
    assert!(
        tie.contains(" is ambiguous after a sketch change: "),
        "{tie}"
    );
    let extrusion = warnings(&doc, 2);
    assert_eq!(extrusion.len(), 1, "{extrusion:?}");
    assert!(extrusion[0].starts_with("region "), "{extrusion:?}");
    let shell = def(&doc, "F3");

    // The shell alone: nothing to change, no undo step.
    let depth = doc.undo_depth();
    let report = auto_fix(&mut doc, &["F3"]);
    assert_eq!(
        report["message"],
        format!(
            "Auto Fix: 0 of 1 warning fixed; Shell1: {}, pick one of them again",
            mitcad_model::notice::user_message(tie.agent_text())
        ),
        "{report}"
    );
    assert_eq!(report["label"], Value::Null);
    assert_eq!(
        report["left"],
        json!([{"feature": "F3", "name": "Shell1", "message": tie.agent_text(),
                "advice": "pick one of them again"}])
    );
    assert_eq!(doc.undo_depth(), depth);

    // With the extrusion: its region is fixed, the shell is left.
    let report = auto_fix(&mut doc, &["F2", "F3"]);
    assert_eq!(
        report["message"],
        format!(
            "Auto Fix: 1 of 2 warnings fixed; Shell1: {}, pick one of them again",
            mitcad_model::notice::user_message(tie.agent_text())
        ),
        "{report}"
    );
    assert_eq!(report["label"], "Auto Fix Extrude1");
    assert!(warnings(&doc, 2).is_empty());
    assert_eq!(status(&doc, 3), FeatureStatus::Failed(tie.clone()));
    assert_eq!(def(&doc, "F3"), shell);
    assert_eq!(doc.undo_depth(), depth + 1);
}

/// The extrusions from the next one on name the faces of the block so: a
/// face's name and its names in its place (`MockKernel::renamed_faces`).
fn name_faces(kernel: &MockKernel, names: &[(&str, &[&str])]) {
    *kernel.renamed_faces.borrow_mut() = names
        .iter()
        .map(|(face, now)| {
            let now = now.iter().map(|n| (*n).to_owned()).collect();
            ((*face).to_owned(), now)
        })
        .collect();
}

/// The block 61 wide: Extrude1 and what follows are computed again, the
/// sketch's curves and so the faces' keys as they were.
fn widen(doc: &mut Document<MockKernel>) {
    let parameters = query(doc, json!({"query": "parameters"}));
    let width = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["expression"]
                .as_str()
                .is_some_and(|e| e.starts_with("60"))
        })
        .unwrap_or_else(|| panic!("no width: {parameters}"));
    command(
        doc,
        json!({"cmd": "set_parameter", "name": width["name"], "value": 61}),
    );
    assert_eq!(status(doc, 2), FeatureStatus::Ok);
}

/// The messages of the notices of a feature, as the timeline shows them.
fn notices(doc: &Document<MockKernel>, uid: &str) -> Vec<String> {
    timeline_entry(doc, uid)["notices"]
        .as_array()
        .unwrap_or_else(|| panic!("no notices: {}", timeline_entry(doc, uid)))
        .iter()
        .map(|n| n["message"].as_str().unwrap().to_owned())
        .collect()
}

/// mitcad#7261: a plane on a piece of the block's front face, whose pieces an
/// earlier change joined, lies on the whole face. Its warning gives that
/// reason and names no sketch, and Auto Fix writes the whole face.
#[test]
fn a_plane_on_a_face_whole_again_is_fixed_and_blames_no_sketch() {
    let pieces = [format!("{FRONT}#0"), format!("{FRONT}#1")];
    let kernel = MockKernel::default();
    for name in [FRONT, &pieces[0], &pieces[1]] {
        kernel.surfaces.borrow_mut().insert(
            name.to_owned(),
            SurfaceGeometry::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, -1.0, 0.0],
            },
        );
    }
    name_faces(&kernel, &[(FRONT, &[&pieces[0], &pieces[1]])]);
    let mut doc = block_with(kernel);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": {"body": "F2.b0", "face": pieces[0]},
                              "distance": 5}}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));

    name_faces(doc.kernel(), &[]);
    widen(&mut doc);
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert_eq!(
        warnings(&doc, 3),
        [format!(
            "face {} found as {FRONT} after an earlier change joined its pieces",
            pieces[0]
        )]
    );
    assert_eq!(
        notices(&doc, "F3"),
        [
            "a face found again after an earlier change joined its pieces. MitCad used the face \
             it found in its place; Auto Fix in the feature's context menu writes that face into \
             the feature and clears this warning"
        ]
    );
    let report = auto_fix(&mut doc, &["F3"]);
    assert_eq!(report["fixed"], 1, "{report}");
    assert_eq!(
        def(&doc, "F3")["definition"]["plane"]["face"],
        json!(FRONT),
        "{report}"
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));
}

/// mitcad#7604: a fillet or chamfer saved with the edge between the block's
/// top and piece `#0` of its front face still dresses that edge when an
/// earlier feature leaves the front in one face, as the edge's tangent chain
/// holds all of it; it warns, and Auto Fix writes the edge. With Tangent
/// Chain off the edge might run on past what was picked: it stays lost.
#[test]
fn a_dressed_edge_of_a_face_whole_again_is_kept_with_its_tangent_chain() {
    let top = format!("F2:end({RECT})");
    let pieces = [format!("{FRONT}#0"), format!("{FRONT}#1")];
    let edge = |face: &str| EdgeName::new(top.parse().unwrap(), face.parse().unwrap()).to_string();
    let sets = |size: Value, chain: bool| json!([{"edges": [edge(&pieces[0])], "size": size, "tangent_chain": chain}]);
    let radius = json!({"type": "constant", "radius": 1});
    let distance = json!({"type": "equal_distance", "distance": 1});
    for (kind, size, chain) in [
        ("fillet", &radius, true),
        ("chamfer", &distance, true),
        ("fillet", &radius, false),
    ] {
        let kernel = MockKernel::default();
        name_faces(&kernel, &[(FRONT, &[&pieces[0], &pieces[1]])]);
        let mut doc = block_with(kernel);
        command(
            &mut doc,
            json!({"cmd": "add_feature",
                   "def": {"type": kind, "body": "F2.b0", "sets": sets(size.clone(), chain)}}),
        );
        assert_eq!(status(&doc, 3), FeatureStatus::Ok, "{kind}");
        assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));

        name_faces(doc.kernel(), &[]);
        widen(&mut doc);
        if !chain {
            assert_ne!(status(&doc, 3), FeatureStatus::Ok, "{kind}");
            continue;
        }
        assert_eq!(status(&doc, 3), FeatureStatus::Ok, "{kind}");
        assert_eq!(
            warnings(&doc, 3),
            [format!(
                "edge {} found as {} after an earlier change joined its pieces",
                edge(&pieces[0]),
                edge(FRONT)
            )]
        );
        let report = auto_fix(&mut doc, &["F3"]);
        assert_eq!(report["fixed"], 1, "{report}");
        assert_eq!(status(&doc, 3), FeatureStatus::Ok, "{kind}");
        assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));
    }
}

/// mitcad#7261: a fillet on the edge between the block's top and a piece of
/// its front face, whose pieces an earlier change numbered the other way
/// round (the other piece stands for the bottom, which meets the top
/// nowhere), rounds the edge of the piece that meets the top. Its warning
/// gives that reason and names no sketch, the design keeps where the edge
/// was, and Auto Fix writes the edge found.
#[test]
fn a_fillet_on_a_renumbered_piece_is_fixed_and_blames_no_sketch() {
    let (top, bottom) = (format!("F2:end({RECT})"), format!("F2:start({RECT})"));
    let (first, second) = (format!("{FRONT}#0"), format!("{FRONT}#1"));
    let edge =
        |piece: &str| EdgeName::new(top.parse().unwrap(), piece.parse().unwrap()).to_string();
    let kernel = MockKernel::default();
    kernel.edge_curves.borrow_mut().insert(
        edge(&first),
        CurveGeometry::Line {
            start: [0.0, 0.0, 10.0],
            end: [60.0, 0.0, 10.0],
        },
    );
    name_faces(&kernel, &[(FRONT, &[&first]), (&bottom, &[&second])]);
    let mut doc = block_with(kernel);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": [edge(&first)], "radius": 1}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));

    name_faces(doc.kernel(), &[(FRONT, &[&second]), (&bottom, &[&first])]);
    widen(&mut doc);
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert_eq!(
        warnings(&doc, 3),
        [format!(
            "edge {} found as {} after an earlier change renumbered the pieces of its face",
            edge(&first),
            edge(&second)
        )]
    );
    assert_eq!(
        notices(&doc, "F3"),
        [
            "an edge found again after an earlier change renumbered the pieces of its face. \
             MitCad used the edge it found in its place; Auto Fix in the feature's context menu \
             writes that edge into the feature and clears this warning"
        ]
    );
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(
        saved["edge_places"]["F3"][edge(&first)].is_array(),
        "no place: {}",
        saved["edge_places"]
    );
    let report = auto_fix(&mut doc, &["F3"]);
    assert_eq!(report["fixed"], 1, "{report}");
    let fixed = def(&doc, "F3").to_string();
    assert!(
        fixed.contains(&edge(&second)) && !fixed.contains(&edge(&first)),
        "{fixed}"
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(warnings(&doc, 3).is_empty(), "{:?}", warnings(&doc, 3));
}
