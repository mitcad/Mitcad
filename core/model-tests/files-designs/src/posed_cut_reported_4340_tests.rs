// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#1508 (mitcad#4340;
//! `MITCAD_MITCAD_REPORTED`/`github-1508`, when it is there): two boxes in
//! separate, unjoined components, stacked, and an Extrude Cut made in the
//! first through both. Posing the second component and moving it sideways
//! keeps the hole where it is on that box: the pose moves the box with its
//! hole and changes no shape; Reset Pose gives the same shapes again. As
//! the design stores the cut (an automatic scope) and with both components
//! explicitly selected, as the reporter's steps did.
//!
//! The mock kernel's histories write where the cut's tool lay on each box
//! in its own coordinates. The design's sketch lies on a side face of the
//! first box, so the mock's boxes have their faces on their bounds
//! (`box_faces`) and those sides are planes (`box_face_outlines`); without
//! them the sketch has no plane and the cut no profile.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FeatureStatus, Transform};

/// The data of a gzip file (also the reported archives of mitcad#4588).
pub(crate) fn gunzip(data: &[u8]) -> Vec<u8> {
    assert!(
        data.len() > 18 && data[..3] == [0x1f, 0x8b, 8],
        "not a gzip file"
    );
    let flags = data[3];
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + usize::from(u16::from_le_bytes([data[at], data[at + 1]]));
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += data[at..].iter().position(|b| *b == 0).unwrap() + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    miniz_oxide::inflate::decompress_to_vec(&data[at..data.len() - 8]).unwrap()
}

/// The first regular file of a tar archive whose name ends in `suffix`.
pub(crate) fn tar_file(tar: &[u8], suffix: &str) -> Option<Vec<u8>> {
    let mut at = 0;
    while at + 512 <= tar.len() {
        let header = &tar[at..at + 512];
        if header.iter().all(|b| *b == 0) {
            return None;
        }
        let end = header[..100].iter().position(|b| *b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&header[..end]).into_owned();
        let size = String::from_utf8_lossy(&header[124..136]).into_owned();
        let size = usize::from_str_radix(size.trim_matches(|c: char| c == '\0' || c == ' '), 8)
            .unwrap_or(0);
        let start = at + 512;
        if matches!(header[156], b'0' | 0) && name.ends_with(suffix) {
            return Some(tar[start..start + size].to_vec());
        }
        at = start + size.div_ceil(512) * 512;
    }
    None
}

/// The reporter's design unpacked from its report's archive into `dir`,
/// loaded with the mock kernel, and the design file as it is stored; None,
/// and a note, when the private test files are not here.
fn reported(dir: &Path) -> Option<(Document<MockKernel>, Value)> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let archive = PathBuf::from(root)
        .join("github-1508")
        .join("Cut_Posing_reproduction.tar.gz");
    if !archive.is_file() {
        eprintln!("skipped: {} is not here", archive.display());
        return None;
    }
    let tar = gunzip(&std::fs::read(&archive).unwrap());
    let bytes =
        tar_file(&tar, ".mitcad").unwrap_or_else(|| panic!("no design in {}", archive.display()));
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    let mut doc = Document::load_design(&design, kernel)
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    Some((doc, stored))
}

/// The design's cut: its uid and the occurrence of the component it is
/// made in.
fn the_cut(stored: &Value) -> (FeatureUid, String) {
    let cut = stored["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["operation"] == "cut" && f.get("cut_scope").is_some())
        .expect("the design's cut");
    (
        cut["uid"].as_str().unwrap().parse().unwrap(),
        cut["cut_scope"]["context"]["occurrence"]
            .as_str()
            .unwrap()
            .to_owned(),
    )
}

/// The components placed in the root, each with its occurrence there.
fn root_occurrences(stored: &Value) -> Vec<(ComponentUid, OccurrenceUid)> {
    stored["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["parent"] == "C0")
        .map(|o| {
            (
                o["component"].as_str().unwrap().parse().unwrap(),
                o["uid"].as_str().unwrap().parse().unwrap(),
            )
        })
        .collect()
}

/// Every body's shape, by the components placed in the root.
fn shapes(doc: &Document<MockKernel>, parts: &[(ComponentUid, OccurrenceUid)]) -> Vec<String> {
    let mut bodies: Vec<BodyUid> = parts
        .iter()
        .flat_map(|(component, _)| doc.component_bodies(*component))
        .collect();
    bodies.sort();
    bodies
        .into_iter()
        .map(|b| doc.body_shape(b).unwrap().history.clone())
        .collect()
}

/// Poses `occurrence` 30 mm sideways and resets it: the cut stays Ok and
/// no shape changes either time.
fn assert_pose_keeps_the_shapes(
    doc: &mut Document<MockKernel>,
    parts: &[(ComponentUid, OccurrenceUid)],
    cut: FeatureUid,
    occurrence: OccurrenceUid,
) {
    let built = shapes(doc, parts);
    let before = doc.placement(occurrence).unwrap().translation;
    doc.pose_occurrence(&[occurrence], &Transform::translation([30.0, 0.0, 0.0]))
        .unwrap();
    let shown = doc.placement(occurrence).unwrap().translation;
    assert!((shown[0] - before[0] - 30.0).abs() < 1e-9, "{shown:?}");
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    assert_eq!(shapes(doc, parts), built, "the pose changes no shape");
    assert!(doc.reset_assembly_pose(occurrence).unwrap());
    assert_eq!(doc.placement(occurrence).unwrap().translation, before);
    assert_eq!(shapes(doc, parts), built, "Reset Pose changes no shape");
}

#[test]
fn posing_the_second_box_keeps_the_hole_in_place_on_it() {
    let dir = unique_temp_dir("4340-reported");
    let Some((mut doc, stored)) = reported(&dir) else {
        remove_temp(&dir);
        return;
    };
    let (cut, context) = the_cut(&stored);
    let parts = root_occurrences(&stored);
    assert_eq!(parts.len(), 2, "two components: {parts:?}");
    for feature in stored["features"].as_array().unwrap() {
        let uid: FeatureUid = feature["uid"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            doc.status(uid),
            Some(&FeatureStatus::Ok),
            "{} builds",
            feature["name"]
        );
    }
    let second = parts
        .iter()
        .find(|(_, o)| o.to_string() != context)
        .expect("the second box's component")
        .1;

    // As stored.
    assert_pose_keeps_the_shapes(&mut doc, &parts, cut, second);

    // Both boxes explicitly selected, as the reporter's steps did: both
    // are cut.
    let included: Vec<Value> = parts
        .iter()
        .map(|(c, o)| json!({"component": c, "occurrence": o.to_string()}))
        .collect();
    // The stored definition, its distance by its parameter's value.
    let mut value = stored["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == cut.to_string())
        .unwrap()
        .clone();
    let object = value.as_object_mut().unwrap();
    for key in ["uid", "name", "component"] {
        object.remove(key);
    }
    if let Some(name) = value["extent"]["distance"].as_str().map(str::to_owned) {
        value["extent"]["distance"] = stored["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name.as_str())
            .map(|p| p["value"].clone())
            .unwrap_or_else(|| panic!("the parameter {name}"));
    }
    value["cut_scope"]["targets"] = json!({"type": "explicit", "included": included});
    doc.edit_feature(cut, &def(value)).unwrap();
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    for shape in shapes(&doc, &parts) {
        assert!(shape.starts_with("cut("), "both boxes are cut: {shape}");
    }
    assert_pose_keeps_the_shapes(&mut doc, &parts, cut, second);
    remove_temp(&dir);
}
