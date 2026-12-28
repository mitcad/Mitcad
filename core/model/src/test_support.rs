// SPDX-License-Identifier: MIT
//! Fixtures the model's tests share (mitcad#777): values and feature
//! definitions, the names of an extruded rectangle's faces and edges, the
//! block document most tests start from, a policy that lets every owner
//! attach to every other, the check that a command that fails after its
//! first step leaves the design, Undo and Redo as they were, and the folder
//! of a test whose point clouds keep their points in files. Public under
//! the `testing` feature, so that test crates above the model use them too.

use std::fmt::Display;
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::json;

use crate::features::{FeatureDef, SketchPlane, ValueInput};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid};
use crate::point_cloud_store;
use crate::policy::Policy;
use crate::testing::{MockKernel, TempFolder};
use crate::topo::{EdgeName, FaceName, RegionKey, SegmentKey};
use crate::{Document, FeatureStatus, RecomputeMonitor, Transform};

pub fn num(value: f64) -> ValueInput {
    ValueInput::Number(value)
}

pub fn def(value: serde_json::Value) -> FeatureDef<ValueInput> {
    serde_json::from_value(value).unwrap()
}

pub fn extrude(
    sketch: FeatureUid,
    regions: &[&RegionKey],
    distance: f64,
    operation: &str,
    participants: &[BodyUid],
) -> FeatureDef<ValueInput> {
    let profiles: Vec<_> = regions
        .iter()
        .map(|r| json!({"sketch": sketch, "region": r}))
        .collect();
    def(json!({"type": "extrude", "profiles": profiles,
               "extent": {"type": "distance", "distance": distance},
               "operation": operation, "participants": participants}))
}

/// Line i of a rectangle with lines c<first>..c<first+3>.
fn segment(first: u32, i: usize) -> SegmentKey {
    let c = |k: usize| EntityUid(first + ((k + 4) % 4) as u32);
    SegmentKey::between(c(i), c(i + 3), c(i + 1))
}

pub fn side(feature: FeatureUid, first: u32, i: usize) -> FaceName {
    FaceName::side(feature, segment(first, i))
}

/// The edge along corner i of the extruded rectangle.
pub fn corner(feature: FeatureUid, first: u32, i: usize) -> EdgeName {
    EdgeName::new(side(feature, first, (i + 3) % 4), side(feature, first, i))
}

/// The edge of line i at the far cap.
pub fn top_edge(feature: FeatureUid, first: u32, region: &RegionKey, i: usize) -> EdgeName {
    EdgeName::new(
        side(feature, first, i),
        FaceName::end(feature, region.clone()),
    )
}

pub struct Block {
    pub doc: Document<MockKernel>,
    pub sketch: FeatureUid,
    pub region: RegionKey,
    pub extrude: FeatureUid,
    pub body: BodyUid,
}

/// Sketch1 (F1) with a 60 x 40 rectangle (c1..c4; d1, d2) extruded 20 mm
/// (d3) by Extrude1 (F2) into Body1 (F2.b0).
pub fn block() -> Block {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let extrude = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    Block {
        doc,
        sketch,
        region,
        extrude,
        body: BodyUid::new(extrude, 0),
    }
}

impl Block {
    pub fn history(&self, body: BodyUid) -> String {
        self.doc
            .body_shape(body)
            .map_or_else(|| "none".to_owned(), |s| s.history.clone())
    }

    pub fn evaluated(&self) -> Vec<FeatureUid> {
        self.doc.stats().evaluated
    }

    pub fn status(&self, uid: FeatureUid) -> FeatureStatus {
        self.doc.status(uid).cloned().expect("recomputed")
    }

    pub fn fillet(&mut self, edges: &[&EdgeName], radius: f64) -> FeatureUid {
        let fillet =
            def(json!({"type": "fillet", "body": self.body, "edges": edges, "radius": radius}));
        self.doc.add_feature(&fillet, None).unwrap().uid
    }

    /// Sketch2 with a 20 x 10 rectangle at (10, 10) (c1..c4), joined 30 mm
    /// into the block by Extrude2.
    pub fn join_boss(&mut self) -> (FeatureUid, RegionKey, FeatureUid) {
        let sketch = self.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = self
            .doc
            .add_rectangle(sketch, [10.0, 10.0], &num(20.0), &num(10.0))
            .unwrap()
            .region;
        let join = extrude(sketch, &[&region], 30.0, "join", &[self.body]);
        let uid = self.doc.add_feature(&join, None).unwrap().uid;
        (sketch, region, uid)
    }

    /// A sketch with a circle (c1) at (30, 20) and the extrude of it.
    pub fn circle_extrude(&mut self, operation: &str, participants: &[BodyUid]) -> FeatureUid {
        let sketch = self.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = self
            .doc
            .add_circle(sketch, [30.0, 20.0], &num(10.0))
            .unwrap()
            .region;
        let def = extrude(sketch, &[&region], 30.0, operation, participants);
        self.doc.add_feature(&def, None).unwrap().uid
    }
}

/// Lets every owner's sketches attach to every other owner's faces and
/// planes (fixtures of linked sketches, made before the policy).
pub fn allow_attachments(doc: &mut Document<MockKernel>) {
    let owners: Vec<ComponentUid> = std::iter::once(ComponentUid::ROOT)
        .chain(doc.assembly().components.iter().map(|c| c.uid))
        .collect();
    for owner in owners {
        let policy = Policy {
            attach_to_others: true,
            attachments_from_others: true,
            ..doc.policy(owner)
        };
        doc.set_policy(owner, policy).unwrap();
    }
}

/// A C++ source with its adjacent string literals joined (`"a " "b"`
/// across lines read as `"a b"`), to look for a message of the geometry's
/// in it.
pub fn joined_literals(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b'"' {
                i = j + 1;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Checks that the geometry still says the notes a feature lists as whole
/// messages (mitcad#6141): each note is its row of `pieces` put together,
/// and every piece but those of `put_in` (values, a role's or a corner
/// type's word) is a text of `source`, the geometry's C++.
pub fn assert_geometry_words(source: &str, notes: &[&str], pieces: &[&[&str]], put_in: &[&str]) {
    let source = joined_literals(source);
    assert_eq!(notes.len(), pieces.len(), "a row of pieces for each note");
    for (note, row) in notes.iter().zip(pieces) {
        assert_eq!(row.concat(), *note);
        for piece in row.iter().filter(|piece| !put_in.contains(piece)) {
            assert!(
                source.contains(piece),
                "the geometry no longer says \"{piece}\" (of \"{note}\")"
            );
        }
    }
}

// Commands that fail after their first step (mitcad#6778).

/// A step of the user's, undone: Redo offers it.
pub fn undo_a_step(doc: &mut Document<MockKernel>) {
    doc.add_component(Some("Undone"), ComponentUid::ROOT, Transform::IDENTITY)
        .expect("the component is added");
    doc.undo().expect("the step is undone");
}

/// What a failed command must leave as it was.
#[derive(Debug, PartialEq)]
struct Left {
    json: String,
    revision: u64,
    undo_depth: usize,
    undo: Option<String>,
    redo: Option<String>,
    redo_revision: Option<u64>,
    bodies: usize,
}

fn left(doc: &Document<MockKernel>) -> Left {
    Left {
        json: doc.to_json(),
        revision: doc.revision(),
        undo_depth: doc.undo_depth(),
        undo: doc.undo_label().map(str::to_owned),
        redo: doc.redo_label().map(str::to_owned),
        redo_revision: doc.redo_revision(),
        bodies: doc.bodies().len(),
    }
}

/// The revision the next step gets: each step takes a new one, also one
/// taken back later, so two of these tell how many were made in between.
/// The document stays as it was.
fn next_revision(doc: &mut Document<MockKernel>) -> u64 {
    let aside = doc.set_redo_aside();
    doc.apply(|_| Ok(("Nothing".to_owned(), ())))
        .expect("a step that changes nothing");
    let revision = doc.revision();
    doc.try_undo_dropping().expect("the step is taken back");
    doc.put_redo_back(aside);
    revision
}

/// Runs `command` on a document whose Redo offers one step of the user's
/// ([`undo_a_step`]). When it fails: the design, Undo and Redo are as
/// before it, and Redo brings the user's step back and has nothing more to
/// offer; gives its error and how many steps it had made.
fn failed_and_left_redo<T, E: Display>(
    doc: &mut Document<MockKernel>,
    command: impl FnOnce(&mut Document<MockKernel>) -> Result<T, E>,
) -> Option<(String, u64)> {
    let first = next_revision(doc);
    let before = left(doc);
    assert!(before.redo.is_some(), "Redo offers no step");
    let error = command(doc).err()?.to_string();
    assert_eq!(left(doc), before, "after: {error}");
    doc.set_monitor(None);
    let steps = next_revision(doc) - first - 1;
    assert_eq!(doc.redo(), before.redo, "after: {error}");
    assert_eq!(Some(doc.revision()), before.redo_revision);
    assert_eq!(doc.redo_label(), None, "after: {error}");
    Some((error, steps))
}

/// Runs `command`, which must fail after its first step, on a document
/// whose Redo offers one step of the user's ([`undo_a_step`]), and expects
/// the design, Undo and Redo as before it. The user's step is redone then
/// and the document's monitor gone. Gives the command's error.
pub fn fails_and_leaves_redo<T, E: Display>(
    doc: &mut Document<MockKernel>,
    command: impl FnOnce(&mut Document<MockKernel>) -> Result<T, E>,
) -> String {
    let (error, steps) = failed_and_left_redo(doc, command).expect("the command fails");
    assert!(steps > 0, "it failed before its first step: {error}");
    error
}

/// Runs `command`, which succeeds on the designs `prepare` makes, on such
/// designs with a step of the user's undone, cancelled before its last
/// evaluation and at up to `samples - 1` places spread before that. Each
/// time it fails the design, Undo and Redo are as before it, and at least
/// one of the failures came after its first step.
pub fn cancelled_leaves_redo<T, E: Display>(
    samples: usize,
    prepare: impl Fn() -> Document<MockKernel>,
    command: impl Fn(&mut Document<MockKernel>) -> Result<T, E>,
) {
    let mut doc = prepare();
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(Arc::clone(&monitor)));
    if let Err(e) = command(&mut doc) {
        panic!("the command fails without a cancel: {e}");
    }
    let evaluated = monitor.progress().evaluated;
    let places: Vec<usize> = (1..evaluated)
        .rev()
        .step_by(evaluated.div_ceil(samples.max(1)).max(1))
        .collect();
    let mut late = 0;
    for after in &places {
        let mut doc = prepare();
        undo_a_step(&mut doc);
        let failed = failed_and_left_redo(&mut doc, |doc| {
            let monitor = Arc::new(RecomputeMonitor::new());
            monitor.cancel_after(*after);
            doc.set_monitor(Some(monitor));
            command(doc)
        });
        late += usize::from(failed.is_some_and(|(_, steps)| steps > 0));
    }
    assert!(
        late > 0,
        "no cancel after its first step ({evaluated} evaluations, cancelled after {places:?})"
    );
}

/// The point data folder is the process's: one test sets it at a time.
static POINT_DATA_TURN: Mutex<()> = Mutex::new(());

/// A folder of the test's own, with `point-data` in it as the process's
/// point data folder ([`point_cloud_store::set_data_dir`]) for as long as
/// it lives; then the setting is back and the folder removed. Every test
/// that inserts a point cloud with All Points holds one, else its points go
/// into the folder of a test beside it, which removes them (mitcad#7271).
/// Declared before the document, which lets go of its files first.
pub struct PointDataFolder {
    // Dropped in this order, after the setting is back: the folder is gone
    // before the next test has its turn.
    folder: TempFolder,
    _turn: MutexGuard<'static, ()>,
}

impl PointDataFolder {
    pub fn new(test: &str) -> Self {
        let turn = POINT_DATA_TURN
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let folder = TempFolder::new(test);
        point_cloud_store::set_data_dir(Some(folder.join("point-data")));
        Self {
            folder,
            _turn: turn,
        }
    }
}

impl Deref for PointDataFolder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.folder
    }
}

impl Drop for PointDataFolder {
    fn drop(&mut self) {
        point_cloud_store::set_data_dir(None);
    }
}
