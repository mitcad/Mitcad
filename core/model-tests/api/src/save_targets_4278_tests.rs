// SPDX-License-Identifier: MIT
//! Save targets with a shared source (mitcad#4278), with the mock kernel:
//! three designs in one folder, `top.mitcad` (A: a block of its own, and B
//! linked with its components) linking `holder.mitcad` (B: Plate's block,
//! and C linked at x = 100) linking `part.mitcad` (C: one block), with read
//! access only to C:
//!
//! - A's Save, and B's save while B is edited in place from A, write their
//!   own files and leave C's file as it was (its bytes and its modified
//!   time); A takes B's edit at Finish;
//! - C edited in place from B: its save is refused in words, Finish is
//!   refused while its edits are pending, and ended keeping them they stay
//!   in C's document; B's Save writes B only;
//! - C opened on its own: its save is refused the same way, its edits kept.
//!
//! The project's versions of the same routes, and Finish, Close, Save As
//! and Save with Description with pending source edits:
//! `tools/ui-edit-in-place-versions-test.sh`.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let answer = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&answer).unwrap()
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

/// Makes `path` read-only or writable again, as a project's access does.
#[allow(clippy::permissions_set_readonly_false)]
fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

/// A file's bytes and its modified time: both the same when nothing wrote
/// it.
fn written(path: &Path) -> (Vec<u8>, SystemTime) {
    (
        std::fs::read(path).unwrap(),
        std::fs::metadata(path).unwrap().modified().unwrap(),
    )
}

/// The folder of A, B and C, and the components that link B in A and C in
/// B.
struct Chain {
    dir: PathBuf,
    top: PathBuf,
    holder: PathBuf,
    part: PathBuf,
    b_in_a: ComponentUid,
    c_in_b: ComponentUid,
}

fn chain(name: &str) -> Chain {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    // C: one block.
    let part = dir.join("part.mitcad");
    let mut c = Document::new(MockKernel::default());
    block(&mut c, 0.0);
    c.save_file(&part, FileFormat::Single).unwrap();
    // B: Plate's block, and C linked at x = 100.
    let mut b = Document::new(MockKernel::default());
    b.create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut b, 0.0);
    b.activate_component(ComponentUid::ROOT).unwrap();
    let options = InsertOptions {
        base: Some(dir.clone()),
        transform: Transform::translation([100.0, 0.0, 0.0]),
        ..InsertOptions::default()
    };
    let (c_in_b, _) = b
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    let holder = dir.join("holder.mitcad");
    b.save_file(&holder, FileFormat::Single).unwrap();
    // A: a block of its own, and B linked with its components.
    let mut a = Document::new(MockKernel::default());
    block(&mut a, -40.0);
    let reply = run(
        &mut a,
        json!({"cmd": "insert_component", "path": "holder.mitcad",
               "base": dir.to_string_lossy()}),
    );
    let b_in_a: ComponentUid = reply["component"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    let top = dir.join("top.mitcad");
    a.save_file(&top, FileFormat::Single).unwrap();
    Chain {
        dir,
        top,
        holder,
        part,
        b_in_a,
        c_in_b,
    }
}

impl Chain {
    fn base(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    /// C made read-only; false when the file system lets this user write
    /// it anyway (nothing to check then).
    fn c_read_only(&self) -> bool {
        set_read_only(&self.part, true);
        let refused = std::fs::OpenOptions::new()
            .write(true)
            .open(&self.part)
            .is_err();
        if !refused {
            set_read_only(&self.part, false);
        }
        refused
    }

    fn remove(self) {
        set_read_only(&self.part, false);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn saves_of_a_and_of_b_in_place_leave_read_only_c_as_it_was() {
    let chain = chain("4278-chain-saves");
    if !chain.c_read_only() {
        chain.remove();
        return;
    }
    let c_before = written(&chain.part);

    // A's Save: A's file only.
    let mut a = open(&chain.top);
    let before = a.component_bodies(chain.b_in_a).len();
    a.save_file(&chain.top, FileFormat::Single).unwrap();
    assert_eq!(written(&chain.part), c_before, "A's Save wrote C");

    // B edited in place from A: a block in B's root, saved to B's file.
    let mut b = open(&chain.holder);
    let request = json!({"component": chain.b_in_a.to_string(), "holder": "top.mitcad"});
    let begun: Value = serde_json::from_str(
        &begin_edit_in_place(&mut b, &a, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}")),
    )
    .unwrap();
    assert!(b.in_place_mode().is_some(), "{begun}");
    let own = b.component_bodies(ComponentUid::ROOT).len();
    block(&mut b, 60.0);
    assert_eq!(b.component_bodies(ComponentUid::ROOT).len(), own + 1);
    let b_before = std::fs::read(&chain.holder).unwrap();
    b.save_file(&chain.holder, FileFormat::Single).unwrap();
    b.mark_saved();
    assert_ne!(std::fs::read(&chain.holder).unwrap(), b_before);
    assert_eq!(written(&chain.part), c_before, "B's save in place wrote C");

    // Finish: A takes B's edit as one undo step; A's Save writes A only.
    let depth = a.undo_depth();
    let request = json!({"component": chain.b_in_a.to_string(), "base": chain.base()});
    let done: Value = serde_json::from_str(
        &finish_edit_in_place(&mut a, &mut b, &request.to_string())
            .unwrap_or_else(|e| panic!("finish: {e}")),
    )
    .unwrap();
    assert_eq!(done["changed"], json!(true), "{done}");
    assert_eq!(done["saved"], json!(true), "{done}");
    assert_eq!(a.undo_depth(), depth + 1, "{done}");
    assert_eq!(a.component_bodies(chain.b_in_a).len(), before + 1);
    a.save_file(&chain.top, FileFormat::Single).unwrap();
    assert_eq!(
        written(&chain.part),
        c_before,
        "A's Save after Finish wrote C"
    );

    // Opened again, A has B's edit; C opens on its own as it was.
    let reopened = open(&chain.top);
    assert_eq!(reopened.component_bodies(chain.b_in_a).len(), before + 1);
    let c = open(&chain.part);
    assert_eq!(c.component_bodies(ComponentUid::ROOT).len(), 1);
    assert!(c.assembly().components.is_empty());
    chain.remove();
}

#[test]
fn read_only_c_refuses_its_save_in_place_and_on_its_own_and_keeps_the_edits() {
    let chain = chain("4278-chain-read-only-c");
    if !chain.c_read_only() {
        chain.remove();
        return;
    }
    let c_before = written(&chain.part);

    // C edited in place from B.
    let mut b = open(&chain.holder);
    let mut c = open(&chain.part);
    let request = json!({"component": chain.c_in_b.to_string(), "holder": "holder.mitcad"});
    begin_edit_in_place(&mut c, &b, &request.to_string()).unwrap_or_else(|e| panic!("begin: {e}"));
    block(&mut c, 30.0);
    assert_eq!(c.component_bodies(ComponentUid::ROOT).len(), 2);
    let refused = c
        .save_file(&chain.part, FileFormat::Single)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("cannot write"), "{refused}");
    assert_eq!(written(&chain.part), c_before);
    assert!(c.is_modified());
    assert!(c.in_place_mode().is_some());

    // Finish is refused while the edits are pending; ended keeping them,
    // they stay in C's document, and B takes nothing.
    let request = json!({"component": chain.c_in_b.to_string(), "base": chain.base()});
    let refused = finish_edit_in_place(&mut b, &mut c, &request.to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Save or discard"), "{refused}");
    assert!(c.in_place_mode().is_some());
    let request = json!({"component": chain.c_in_b.to_string(), "base": chain.base(),
                         "keep_pending": true});
    let answer: Value =
        serde_json::from_str(&finish_edit_in_place(&mut b, &mut c, &request.to_string()).unwrap())
            .unwrap();
    assert_eq!(answer["saved"], json!(false), "{answer}");
    assert_eq!(answer["label"], Value::Null, "{answer}");
    assert!(c.in_place_mode().is_none());
    assert!(c.is_modified(), "the pending edits stay recoverable");
    assert_eq!(c.component_bodies(ComponentUid::ROOT).len(), 2);
    assert_eq!(b.component_bodies(chain.c_in_b).len(), 1);
    assert_eq!(b.undo_depth(), 0);

    // B's Save writes B only.
    b.save_file(&chain.holder, FileFormat::Single).unwrap();
    assert_eq!(written(&chain.part), c_before, "B's Save wrote C");

    // The kept edits are refused again the same way, and still kept.
    let refused = c
        .save_file(&chain.part, FileFormat::Single)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("cannot write"), "{refused}");
    assert!(c.is_modified());
    assert_eq!(written(&chain.part), c_before);

    // C opened on its own: its save is refused, its edits kept.
    let mut alone = open(&chain.part);
    block(&mut alone, 60.0);
    let refused = alone
        .save_file(&chain.part, FileFormat::Single)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("cannot write"), "{refused}");
    assert!(alone.is_modified());
    assert_eq!(alone.component_bodies(ComponentUid::ROOT).len(), 2);
    assert_eq!(written(&chain.part), c_before);

    // With access back, the kept edits are saved: C's own file only.
    set_read_only(&chain.part, false);
    let b_before = written(&chain.holder);
    c.save_file(&chain.part, FileFormat::Single).unwrap();
    assert_eq!(
        open(&chain.part).component_bodies(ComponentUid::ROOT).len(),
        2
    );
    assert_eq!(written(&chain.holder), b_before, "C's save wrote B");
    chain.remove();
}
