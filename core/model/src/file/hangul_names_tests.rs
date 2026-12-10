// SPDX-License-Identifier: MIT
//! Korean names round-trip (mitcad#4011): a project in a folder named in
//! Hangul, a design saved in a sub-folder and under a file name in Hangul,
//! with bodies and an import source named in Hangul and mixed scripts, is
//! found in its project, saved as version 3 with its store, and opened
//! again with every name as it was, as a single file too.

use serde_json::{Value, json};

use super::*;
use crate::BodyUid;
use crate::features::Brep;
use crate::test_support::{block, def};
use crate::testing::MockKernel;

fn brep(data: &str) -> Value {
    serde_json::to_value(Brep::new(data.as_bytes().to_vec())).unwrap()
}

/// The bodies' names after a recompute.
fn body_names(doc: &mut Document<MockKernel>) -> Vec<String> {
    doc.recompute();
    doc.bodies().into_iter().map(|b| b.name).collect()
}

#[test]
fn hangul_folder_project_file_and_body_names_round_trip() {
    let mut b = block();
    // An imported base feature keeps its file's body names and source in its
    // definition; the bodies take the names the user gives them.
    let base = b
        .doc
        .add_feature(
            &def(json!({"type": "base", "bodies": [
                {"name": "가져온 본체", "brep": brep("6 bolt")},
                {"name": "가져온 볼트", "brep": brep("4 wedge")}],
                "source": "브래킷.step"})),
            None,
        )
        .unwrap();
    let mut doc = b.doc;
    doc.recompute();
    doc.rename_body(b.body, "브래킷 본체").unwrap();
    doc.rename_body(BodyUid::new(base.uid, 0), "M10 볼트")
        .unwrap();
    doc.rename_body(BodyUid::new(base.uid, 1), "와셔 Ø10")
        .unwrap();
    let names = body_names(&mut doc);
    for name in ["브래킷 본체", "M10 볼트", "와셔 Ø10"] {
        assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
    }

    let dir = crate::testing::unique_temp_dir("hangul-names");
    let root = dir.join("설계 프로젝트");
    let (project, _) = Project::init(&root).unwrap();
    let path = root.join("부품").join("브래킷 조립도.mitcad");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert_eq!(Project::find(&path), Some(project.clone()));
    assert!(project.root().ends_with("설계 프로젝트"));

    // Saved in the project: version 3, the file under its own name.
    let text = doc.save_file(&path, FileFormat::Auto).unwrap();
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["version"], 3);
    assert!(path.is_file());
    for name in ["브래킷 본체", "M10 볼트", "가져온 볼트", "브래킷.step"] {
        assert!(text.contains(name), "{name}");
    }

    // Opened again: the same names, no warning.
    let mut back = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    assert_eq!(body_names(&mut back), names);

    // A single copy beside it, in a folder of mixed scripts, opens too.
    let copy = root.join("Export 내보내기").join("브래킷 v2.mitcad");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    doc.save_file(&copy, FileFormat::Single).unwrap();
    let mut single = Document::load_design(&copy, MockKernel::default()).unwrap();
    assert_eq!(body_names(&mut single), names);
}
