// SPDX-License-Identifier: MIT
//! What a Combine › Cut leaves of its target and its tools (mitcad#4589, a
//! report of a pasted and turned cutter that left its target whole), with
//! the mock kernel, which cuts by the bodies' bounds: a cut that removes
//! material changes the target, the tool kept or removed as Keep Tools
//! says, in the preview and on OK alike; a cut that removes none says so
//! in the preview and on OK (information), the target as it was; a cut the
//! geometry kernel cannot build from overlapping bodies (its words as
//! `geometry/src/boolean.cpp` gives them) fails in those words in the
//! preview and on OK, and changes no body: the target as it was and the
//! tool still there, also with Keep Tools off, also after a recompute.
//! The geometry itself (a cutter turned into place by Move, the overlap
//! proof) is `geometry.combine_turned_cutter`; the whole workflow on the
//! real kernel (copy at an earlier point, paste, turn, cut) is
//! `cli.combine_pasted_cutter`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::combine::{CUT_UNCHANGED, CUT_UNCHANGED_TOOLS_GONE};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The geometry kernel's words for a cut it left without the common
/// material of overlapping bodies.
const MISSED: &str = "the cut removes nothing though the bodies overlap: the geometry kernel did not find where their faces cross; move, turn or resize the cutting shape a little and try again";

fn cube(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
           "length": size, "width": size, "height": size, "operation": "new_body"})
}

/// A 10 mm cube at the origin (`F1.b0`, the target) and a tool cube of
/// `size` at `corner` (`F2.b0`), on a kernel that cuts by the bounds.
fn target_and_tool(corner: [f64; 2], size: f64) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    doc.add_feature(&def(cube([0.0, 0.0], 10.0)), None).unwrap();
    doc.add_feature(&def(cube(corner, size)), None).unwrap();
    doc
}

fn cut(keep_tools: bool) -> Value {
    json!({"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
           "operation": "cut", "keep_tools": keep_tools})
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn preview(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let report = serde_json::from_str(&doc.preview(&value.to_string()).unwrap()).unwrap();
    doc.clear_preview();
    report
}

fn uids(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies().iter().map(|b| b.uid.to_string()).collect()
}

fn history(doc: &Document<MockKernel>, body: &str) -> String {
    doc.body_shape(body.parse().unwrap())
        .unwrap()
        .history
        .clone()
}

#[test]
fn a_cut_that_removes_material_keeps_or_removes_its_tool_as_keep_tools_says() {
    // The tool cube 4 mm across reaches 2 mm into the target.
    for keep in [true, false] {
        let mut doc = target_and_tool([8.0, 0.0], 4.0);
        let tool = history(&doc, "F2.b0");
        let report = preview(&mut doc, json!({"cmd": "add_feature", "def": cut(keep)}));
        assert_eq!(report["status"], "ok", "{report}");
        assert!(report.get("remarks").is_none(), "{report}");
        let reply = command(&mut doc, json!({"cmd": "add_feature", "def": cut(keep)}));
        assert!(reply.get("remarks").is_none(), "{reply}");
        for _ in 0..2 {
            assert!(history(&doc, "F1.b0").starts_with("cut("), "keep {keep}");
            let expected: &[&str] = if keep {
                &["F1.b0", "F2.b0"]
            } else {
                &["F1.b0"]
            };
            assert_eq!(uids(&doc), expected, "keep {keep}");
            if keep {
                assert_eq!(history(&doc, "F2.b0"), tool);
            }
            // The same after a recompute.
            command(&mut doc, json!({"cmd": "recompute", "all": true}));
        }
    }
}

#[test]
fn a_cut_that_removes_no_material_says_so_in_the_preview_and_on_ok() {
    // The tool cube on the target's face x = 10, and 5 mm apart from it.
    for corner in [[10.0, 0.0], [15.0, 0.0]] {
        for (keep, message) in [(true, CUT_UNCHANGED), (false, CUT_UNCHANGED_TOOLS_GONE)] {
            let mut doc = target_and_tool(corner, 2.0);
            let before = history(&doc, "F1.b0");
            let report = preview(&mut doc, json!({"cmd": "add_feature", "def": cut(keep)}));
            assert_eq!(report["status"], "ok", "{report}");
            assert_eq!(report["remarks"], json!([message]), "{report}");
            let reply = command(&mut doc, json!({"cmd": "add_feature", "def": cut(keep)}));
            assert_eq!(reply["remarks"], json!([message]), "{reply}");
            command(&mut doc, json!({"cmd": "recompute", "all": true}));
            assert_eq!(history(&doc, "F1.b0"), before, "{corner:?}");
            // Keep Tools as documented for a cut that removes nothing.
            let expected: &[&str] = if keep {
                &["F1.b0", "F2.b0"]
            } else {
                &["F1.b0"]
            };
            assert_eq!(uids(&doc), expected, "{corner:?} keep {keep}");
        }
    }
}

#[test]
fn a_cut_the_kernel_cannot_build_from_overlapping_bodies_changes_no_body() {
    for keep in [true, false] {
        let mut doc = target_and_tool([8.0, 0.0], 4.0);
        doc.kernel()
            .fail_text
            .borrow_mut()
            .insert("cut", MISSED.to_owned());
        let target = history(&doc, "F1.b0");
        let tool = history(&doc, "F2.b0");
        // The preview says why, in the kernel's words with what to do.
        let report = preview(&mut doc, json!({"cmd": "add_feature", "def": cut(keep)}));
        assert_eq!(report["status"], "error", "{report}");
        assert!(
            report["error"]
                .as_str()
                .unwrap_or_default()
                .contains(MISSED),
            "{report}"
        );
        assert!(report.get("remarks").is_none(), "{report}");
        // On OK the feature fails in the same words and changes no body:
        // the target as it was, the tool still there with Keep Tools off.
        let uid = doc.add_feature(&def(cut(keep)), None).unwrap().uid;
        for _ in 0..2 {
            assert!(
                matches!(doc.status(uid), Some(FeatureStatus::Failed(m)) if m.contains(MISSED)),
                "{:?}",
                doc.status(uid)
            );
            assert!(doc.remarks(uid).is_empty());
            assert_eq!(uids(&doc), ["F1.b0", "F2.b0"], "keep {keep}");
            assert_eq!(history(&doc, "F1.b0"), target);
            assert_eq!(history(&doc, "F2.b0"), tool);
            command(&mut doc, json!({"cmd": "recompute", "all": true}));
        }
    }
}

/// The geometry kernel's words for a join it left apart from a body it
/// overlaps (mitcad#8094, `whole_join` in `geometry/src/boolean.cpp`).
const LEFT_APART: &str = "the join leaves the bodies apart though they overlap: the geometry kernel did not find where their faces cross; move, turn or resize the joined shape a little and try again";

#[test]
fn a_join_the_kernel_leaves_apart_from_an_overlapping_body_changes_no_body() {
    let kernel = MockKernel::default();
    let mut doc = Document::new(kernel);
    doc.add_feature(&def(cube([0.0, 0.0], 10.0)), None).unwrap();
    let target = history(&doc, "F1.b0");
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("join", LEFT_APART.to_owned());
    let mut joined = cube([8.0, 0.0], 4.0);
    joined["operation"] = json!("join");
    joined["participants"] = json!(["F1.b0"]);
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": joined.clone()}),
    );
    assert_eq!(report["status"], "error", "{report}");
    assert!(
        report["error"]
            .as_str()
            .unwrap_or_default()
            .contains(LEFT_APART),
        "{report}"
    );
    let uid = doc.add_feature(&def(joined), None).unwrap().uid;
    for _ in 0..2 {
        assert!(
            matches!(doc.status(uid), Some(FeatureStatus::Failed(m)) if m.contains(LEFT_APART)),
            "{:?}",
            doc.status(uid)
        );
        assert!(doc.warnings(uid).is_empty());
        assert_eq!(uids(&doc), ["F1.b0"]);
        assert_eq!(history(&doc, "F1.b0"), target);
        command(&mut doc, json!({"cmd": "recompute", "all": true}));
    }
}
