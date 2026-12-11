// SPDX-License-Identifier: MIT
//! The occurrences picked, in every format (mitcad#4107), with the mock
//! kernel: `export`'s `occurrences` limits a body of a component placed
//! twice to the placements of the occurrences listed for it, in STEP (its
//! component tree, and the flat assembly of a kernel without trees), IGES,
//! OBJ, BRep, STL and 3MF, as Export…'s Selected bodies sends it for the
//! occurrence a body or a component was picked in; a body not listed is
//! written as the design shows it, and `whole` stays 3MF's.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::*;
use mitcad_model::test_support::block;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

/// Body1 (a 60 x 40 x 20 block) in a component placed twice, Body1:1 (O1)
/// and its copy 50 mm up, Body1:2 (O2); Part in the root.
fn design() -> Document<MockKernel> {
    let mut b = block();
    b.doc.components_from_bodies(&[b.body]).unwrap();
    command(
        &mut b.doc,
        json!({"cmd": "copy_occurrence", "occurrence": "O1", "transform": {"translation": [0, 0, 50]}}),
    )
    .unwrap();
    b.doc
        .add_base_feature(BaseInput::new(vec![ImportBody {
            name: Some("Part".to_owned()),
            color: None,
            shape: MockShape::imported("part", 6),
            face_colors: Vec::new(),
        }]))
        .unwrap();
    b.doc
}

/// The placements of each body the kernel wrote last, by name.
fn last_placements(doc: &Document<MockKernel>) -> Vec<Vec<String>> {
    doc.kernel()
        .written_placements
        .borrow()
        .last()
        .cloned()
        .unwrap()
        .iter()
        .map(|placements| placements.iter().map(|p| p.name.clone()).collect())
        .collect()
}

#[test]
fn kernel_formats_write_only_the_occurrences_picked() {
    let mut doc = design();
    // As the design shows them: both copies (the reported behaviour of
    // Export… before mitcad#4107, which sent the bodies alone).
    for path in ["all.step", "all.igs", "all.obj", "all.brep"] {
        command(
            &mut doc,
            json!({"cmd": "export", "path": path, "bodies": ["Body1"]}),
        )
        .unwrap();
        assert_eq!(
            last_placements(&doc),
            [vec!["Body1:1", "Body1:2"]],
            "{path}"
        );
    }
    // One occurrence picked: one instance (STEP) or one copy.
    for path in ["one.step", "one.igs", "one.obj", "one.brep"] {
        let result = command(
            &mut doc,
            json!({"cmd": "export", "path": path, "bodies": ["Body1"],
                   "occurrences": {"Body1": ["O2"]}}),
        )
        .unwrap();
        assert_eq!(result["bodies"].as_array().unwrap().len(), 1, "{path}");
        assert_eq!(last_placements(&doc), [vec!["Body1:2"]], "{path}");
    }
    // Per-body placements: Body1 at Arm's first occurrence by its name,
    // Part (the root's) once as it is; Body1 at both when both are picked.
    command(
        &mut doc,
        json!({"cmd": "export", "path": "mixed.igs", "bodies": ["Body1", "Part"],
               "occurrences": {"Body1": ["Body1:1"], "Part": [""]}}),
    )
    .unwrap();
    assert_eq!(last_placements(&doc), [vec!["Body1:1"], vec![""]]);
    command(
        &mut doc,
        json!({"cmd": "export", "path": "both.obj", "bodies": ["Body1"],
               "occurrences": {"Body1": ["O1", "O2"]}}),
    )
    .unwrap();
    assert_eq!(last_placements(&doc), [vec!["Body1:1", "Body1:2"]]);
    // A hidden occurrence picked is written, as `occurrence`'s is.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": "O2", "visible": false}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "export", "path": "hidden.step", "bodies": ["Body1"],
               "occurrences": {"Body1": ["O2"]}}),
    )
    .unwrap();
    assert_eq!(last_placements(&doc), [vec!["Body1:2"]]);
}

#[test]
fn a_step_tree_instances_only_the_occurrence_picked() {
    let mut doc = design();
    doc.kernel().step_trees.set(true);
    let instances = |doc: &Document<MockKernel>| -> Vec<String> {
        let trees = doc.kernel().written_trees.borrow();
        let (_, tree) = trees.last().unwrap();
        tree[0].instances.iter().map(|i| i.name.clone()).collect()
    };
    command(
        &mut doc,
        json!({"cmd": "export", "path": "all.step", "bodies": ["Body1"]}),
    )
    .unwrap();
    assert_eq!(instances(&doc), ["Body1:1", "Body1:2"]);
    command(
        &mut doc,
        json!({"cmd": "export", "path": "one.step", "bodies": ["Body1"],
               "occurrences": {"Body1": ["O1"]}}),
    )
    .unwrap();
    assert_eq!(instances(&doc), ["Body1:1"]);
}

#[test]
fn stl_and_3mf_write_only_the_occurrences_picked() {
    let mut doc = design();
    let dir = mitcad_model::testing::unique_temp_dir("picked-4107");
    let file = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let triangles = |path: &str| read_stl(&std::fs::read(path).unwrap()).len();

    // STL: one copy's triangles, half of both copies'.
    let all = file("all.stl");
    command(
        &mut doc,
        json!({"cmd": "export", "path": all, "bodies": ["Body1"]}),
    )
    .unwrap();
    let one = file("one.stl");
    command(
        &mut doc,
        json!({"cmd": "export", "path": one, "bodies": ["Body1"],
               "occurrences": {"Body1": ["O1"]}}),
    )
    .unwrap();
    assert_eq!(triangles(&one), 12);
    assert_eq!(triangles(&all), 2 * triangles(&one));

    // 3MF: the part placed once.
    let three_mf = file("one.3mf");
    command(
        &mut doc,
        json!({"cmd": "export", "path": three_mf, "bodies": ["Body1"],
               "occurrences": {"Body1": ["O2"]}}),
    )
    .unwrap();
    let model = mitcad_3mf::read(&std::fs::read(&three_mf).unwrap()).unwrap();
    assert_eq!(model.parts.len(), 1);
    assert_eq!(model.parts[0].placements.len(), 1);
    // Its placement is the copy's, 50 mm up.
    assert!(
        (model.parts[0].placements[0].translation[2] - 50.0).abs() < 1e-9,
        "{:?}",
        model.parts[0].placements[0]
    );
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn picked_occurrences_are_refused_in_words_where_they_do_not_apply() {
    let mut doc = design();
    for (bad, expected) in [
        (
            json!({"cmd": "export", "path": "a.step", "bodies": ["Body1"],
                   "occurrences": {"Body1": ["O9"]}}),
            "there is no occurrence O9",
        ),
        (
            json!({"cmd": "export", "path": "a.igs", "bodies": ["Part"],
                   "occurrences": {"Part": ["O1"]}}),
            "Part is not placed by Body1:1",
        ),
        (
            json!({"cmd": "export", "path": "a.obj", "bodies": ["Body1"],
                   "occurrences": {"Part": [""]}}),
            "Part is not among the bodies written",
        ),
        (
            json!({"cmd": "export", "path": "a.stl", "bodies": ["Body1"],
                   "coordinates": "component", "occurrences": {"Body1": ["O1"]}}),
            "the occurrences to write are in the design's coordinates",
        ),
        (
            json!({"cmd": "export", "path": "a.stl", "bodies": ["Body1"], "whole": ["O1"]}),
            "only 3MF files take the occurrences sent whole",
        ),
    ] {
        let error = command(&mut doc, bad.clone()).unwrap_err();
        assert!(error.contains(expected), "{bad}: {error}");
    }
}
