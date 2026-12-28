// SPDX-License-Identifier: MIT
//! The reporter's two designs of GitHub mitcad/Mitcad#1603 (mitcad#4588;
//! `MITCAD_MITCAD_REPORTED`/`github-1603`, when they are there), found by
//! their archives' content ids: the same engine of five components and 55
//! features, whose three cuts of their own components only (a revolve cut
//! of the crank and two cuts of the piston) are saved with an explicit
//! scope that includes their own component alone in the first design, and
//! as Local Bodies cuts in the second. Dragging the mechanism leaves every
//! moved occurrence at its new placement (`drag_occurrence` keeps where
//! the joints put them); here the piston, the crank, the rod and the pin
//! are each moved so. In both designs the three cuts and the four features
//! after them in their components (two chamfers, a join and a fillet)
//! reuse their results, as do the engine block's two cuts of its own
//! component (explicit in both designs): none of their actual inputs
//! changed.

use std::path::PathBuf;

use serde_json::Value;

use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FeatureStatus, Sha256, Transform};

use crate::posed_cut_reported_4340_tests::{gunzip, tar_file};

/// The archives' content ids: the first design (explicit scopes) and the
/// second (Local Bodies).
const EXPLICIT: &str = "d5ff7b23";
const LOCAL: &str = "74a95d2e";

/// The three cuts of their own components only.
const CUTS: [&str; 3] = ["F27", "F32", "F34"];
/// The features after them in their components.
const AFTER: [&str; 4] = ["F28", "F33", "F35", "F36"];
/// The engine block's cuts of its own component, explicit in both.
const BLOCK: [&str; 2] = ["F4", "F49"];

/// The design in the reported archive with content id `id`, loaded with
/// the mock kernel and recomputed, and the design as stored; None, and a
/// note, when the private test files are not here.
fn reported(id: &str) -> Option<(Document<MockKernel>, Value)> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-1603");
    let archive = std::fs::read_dir(&folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "gz"))
        .find(|path| {
            std::fs::read(path).is_ok_and(|data| Sha256::of(&data).to_string().starts_with(id))
        });
    let Some(archive) = archive else {
        eprintln!("skipped: no archive {id} in {}", folder.display());
        return None;
    };
    let tar = gunzip(&std::fs::read(&archive).unwrap());
    let bytes = tar_file(&tar, ".mitcad").unwrap_or_else(|| panic!("no design in archive {id}"));
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let dir = unique_temp_dir("4588-reported");
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("archive {id}: {e}"));
    remove_temp(&dir);
    doc.recompute();
    Some((doc, stored))
}

fn uid(text: &str) -> FeatureUid {
    text.parse().unwrap()
}

/// The stored feature `uid`.
fn feature<'a>(stored: &'a Value, uid: &str) -> &'a Value {
    stored["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .unwrap_or_else(|| panic!("no feature {uid}"))
}

/// Moves `occurrence` from its own placement by `motion`, as a drag leaves
/// it, and returns the watched features evaluated again for it.
fn drag(doc: &mut Document<MockKernel>, occurrence: u32, motion: Transform) -> Vec<String> {
    let occurrence = OccurrenceUid(occurrence);
    let own = doc.assembly().occurrence(occurrence).unwrap().transform;
    doc.set_occurrence_transform(occurrence, motion.after(&own), false)
        .unwrap_or_else(|e| panic!("O{}: {e}", occurrence.0));
    let evaluated = doc.stats().evaluated;
    CUTS.iter()
        .chain(&AFTER)
        .chain(&BLOCK)
        .filter(|f| evaluated.contains(&uid(f)))
        .map(|f| (*f).to_owned())
        .collect()
}

fn drags_reuse_the_cuts(id: &str, explicit: bool) {
    let Some((mut doc, stored)) = reported(id) else {
        return;
    };
    for cut in CUTS {
        let scope = &feature(&stored, cut)["cut_scope"];
        if explicit {
            let context = &scope["context"];
            assert_eq!(scope["targets"]["type"], "explicit", "{cut}: {scope}");
            assert_eq!(
                scope["targets"]["included"],
                Value::Array(vec![context.clone()]),
                "{cut}: its own component only"
            );
        } else {
            assert!(scope.is_null(), "{cut}: a Local Bodies cut");
        }
        assert!(doc.status(uid(cut)).is_some(), "{cut} evaluated");
    }
    // The mock kernel does not build every cut: the piston's cut through
    // all both ways (F32) fails in both designs, as the mock's revolve
    // gives the piston's body (Revolve3, F30, its only body there) no
    // bounds, and through all has no box to measure its length against
    // (`through_all_length`; mitcad#4766). The real kernel builds it,
    // and `cli.explicit_cut_drag_reported` checks the same drags with it.
    // What the drags must keep here is each cut's result as it was.
    match doc.status(uid("F32")) {
        Some(FeatureStatus::Failed(error)) => assert!(
            error
                .message
                .contains("there are no bodies to extrude through"),
            "archive {id}: F32: {error:?}"
        ),
        other => panic!("archive {id}: F32 is {other:?}"),
    }
    let before: Vec<Option<FeatureStatus>> = CUTS
        .iter()
        .map(|cut| doc.status(uid(cut)).cloned())
        .collect();
    let turn = |angle: f64| Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], angle).unwrap();
    // The piston slides, the crank turns, the rod and the pin follow.
    for (occurrence, motion) in [
        (3, Transform::translation([0.0, 0.0, 7.0])),
        (2, turn(0.4)),
        (4, Transform::translation([0.0, 3.0, 5.0])),
        (5, Transform::translation([0.0, 0.0, 7.0])),
        (3, Transform::translation([0.0, 0.0, -7.0])),
    ] {
        let evaluated = drag(&mut doc, occurrence, motion);
        assert!(
            evaluated.is_empty(),
            "archive {id}: O{occurrence} moved, evaluated again: {evaluated:?}"
        );
    }
    for (cut, before) in CUTS.iter().zip(&before) {
        assert_eq!(doc.status(uid(cut)), before.as_ref(), "{cut}");
    }
}

#[test]
fn dragging_keeps_the_explicit_own_component_cuts_cached() {
    drags_reuse_the_cuts(EXPLICIT, true);
}

#[test]
fn dragging_keeps_the_local_bodies_cuts_cached() {
    drags_reuse_the_cuts(LOCAL, false);
}
