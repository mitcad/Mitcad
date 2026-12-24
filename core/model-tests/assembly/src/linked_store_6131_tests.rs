// SPDX-License-Identifier: MIT
//! Linked designs read with the document's result store (mitcad#6131,
//! GitHub mitcad/Mitcad#1877), with the mock kernel: a part linked into an
//! assembly, the part changed and saved after the assembly. A plain link, a
//! link with its components and a link with its construction geometry each:
//! opening the assembly takes the part's results from the store when the
//! part was opened alone with it before; else the first opening evaluates
//! them once and writes them under the part's file name, and the second
//! takes them. What the assembly gets is what it gets without a store. The
//! ctest `cli.linked_result_store` runs the report's steps with the real
//! kernel.
//!
//! What was evaluated is told by `update_links`' counts, the recompute's
//! own: they are the same with workers (`MITCAD_RECOMPUTE_WORKERS`,
//! mitcad#842), which evaluate the components of a part on forks of the
//! kernel, whose calls the document's kernel does not count, and ahead of
//! the recompute, also what it then takes from the store.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::store::testing::store_files;
use mitcad_model::store::{self, ResultStore};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InsertOptions, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

const BUILD: &str = "test build";
const PART: &str = "part.mitcad";
const HOLDER: &str = "asm.mitcad";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// `count` blocks 20 mm apart in the active component: a sketch, which the
/// store does not take, and an extrusion each.
fn blocks(doc: &mut Document<MockKernel>, count: usize) {
    for i in 0..count {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [20.0 * i as f64, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
            .unwrap();
    }
}

/// How the part is linked, by what it holds.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Bodies only.
    Plain,
    /// A component too, so that it is linked with its components.
    Components,
    /// A construction plane too, so that it is linked with it.
    References,
}

const KINDS: [Kind; 3] = [Kind::Plain, Kind::Components, Kind::References];

impl Kind {
    /// The part with `count` blocks in its root.
    fn part(self, count: usize) -> Document<MockKernel> {
        let mut doc = Document::new(MockKernel::default());
        blocks(&mut doc, count);
        match self {
            Self::Plain => {}
            Self::Components => {
                doc.create_component(Some("Frame"), Transform::IDENTITY, true)
                    .unwrap();
                blocks(&mut doc, 1);
                doc.activate_component(ComponentUid::ROOT).unwrap();
            }
            Self::References => {
                command(
                    &mut doc,
                    json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                           "definition": {"type": "offset", "plane": "xy", "distance": 8}}}),
                );
            }
        }
        doc
    }

    /// The extrusions of the changed part (two blocks in its root).
    fn extrusions(self) -> usize {
        match self {
            Self::Plain | Self::References => 2,
            Self::Components => 3,
        }
    }

    /// The evaluations one reading takes: the construction geometry and
    /// the bodies are read one after the other.
    fn reads(self) -> usize {
        match self {
            Self::Plain | Self::Components => 1,
            Self::References => 2,
        }
    }
}

/// A folder with the part and the assembly that links it, the part changed
/// after the assembly was saved, and a store folder; removed afterwards.
struct Pair {
    dir: PathBuf,
    kind: Kind,
}

impl Pair {
    fn new(kind: Kind) -> Self {
        let pair = Self {
            dir: mitcad_model::testing::unique_temp_path("6131"),
            kind,
        };
        std::fs::create_dir_all(&pair.dir).unwrap();
        pair.write(PART, &kind.part(1));
        let mut holder = Document::new(MockKernel::default());
        let options = InsertOptions {
            base: Some(pair.dir.clone()),
            ..InsertOptions::default()
        };
        let (component, _) = holder.insert_component(PART, &options).unwrap();
        // Linked as the kind says.
        let link = holder
            .assembly()
            .component(component)
            .and_then(|c| c.link.clone())
            .unwrap();
        assert_eq!(link.tree.is_some(), kind == Kind::Components, "{kind:?}");
        assert_eq!(
            link.references.is_some(),
            kind == Kind::References,
            "{kind:?}"
        );
        pair.write(HOLDER, &holder);
        pair
    }

    fn write(&self, name: &str, doc: &Document<MockKernel>) {
        std::fs::write(self.dir.join(name), doc.to_json()).unwrap();
    }

    fn change_the_part(&self) {
        self.write(PART, &self.kind.part(2));
    }

    fn store_dir(&self) -> PathBuf {
        self.dir.join("store")
    }

    fn store(&self, label: &str) -> ResultStore {
        ResultStore::new(self.store_dir(), BUILD).with_label(label)
    }

    /// The design file `name` read, not yet evaluated.
    fn read(&self, name: &str, store: Option<ResultStore>) -> Document<MockKernel> {
        let path = self.dir.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut doc = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
        doc.set_result_store(store);
        doc.set_linked_min_time(Duration::ZERO);
        doc
    }

    /// The assembly opened as `mitcad-cli` and the application open it,
    /// and `update_links`' answer.
    fn open(&self, store: Option<ResultStore>) -> (Document<MockKernel>, Value) {
        let mut doc = self.read(HOLDER, store);
        let answer = command(&mut doc, update_links(&self.dir));
        doc.recompute();
        (doc, answer)
    }

    /// The part opened alone with the store, its results written there.
    fn open_the_part_alone(&self) {
        let mut part = self.read(PART, Some(self.store(PART)));
        part.recompute();
        let written = part.persist_results(Duration::ZERO);
        assert_eq!(written.results, self.kind.extrusions(), "{written:?}");
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn update_links(base: &Path) -> Value {
    json!({"cmd": "update_links", "base": base.to_string_lossy()})
}

/// The counts of `update_links`' answer: restored, evaluated, stored.
fn counts(answer: &Value) -> [u64; 3] {
    ["restored", "evaluated", "stored"].map(|key| {
        answer["linked_designs"][key]
            .as_u64()
            .unwrap_or_else(|| panic!("{key}: {answer}"))
    })
}

/// The design's bodies and what built them.
fn bodies(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies()
        .iter()
        .map(|b| format!("{} {} {}", b.uid, b.name, b.shape.history))
        .collect()
}

#[test]
fn a_part_opened_alone_before_is_not_evaluated_for_its_assembly() {
    for kind in KINDS {
        let pair = Pair::new(kind);
        pair.change_the_part();
        let extrusions = (kind.extrusions() * kind.reads()) as u64;
        let (without, plain) = pair.open(None);
        let [restored, all, stored] = counts(&plain);
        assert_eq!((restored, stored), (0, 0), "{kind:?}: {plain}");
        assert!(all >= extrusions, "{kind:?}: {plain}");

        pair.open_the_part_alone();
        let (opened, answer) = pair.open(Some(pair.store(HOLDER)));
        // Every extrusion restored; evaluated only what the store does not
        // take (the sketches, the construction plane).
        assert_eq!(
            counts(&answer),
            [extrusions, all - extrusions, 0],
            "{kind:?}: {answer}"
        );
        assert_eq!(answer["linked_designs"]["reads"], json!(kind.reads()));
        // What the assembly takes and says is as without the store.
        assert_eq!(bodies(&opened), bodies(&without), "{kind:?}");
        assert_eq!(answer["messages"], plain["messages"], "{kind:?}");
        assert_eq!(answer["updated"], plain["updated"], "{kind:?}");
    }
}

#[test]
fn the_first_opening_stores_the_parts_results_for_the_second() {
    for kind in KINDS {
        let pair = Pair::new(kind);
        pair.change_the_part();
        // What the readings evaluate without a store, and the extrusions
        // of one reading and of all of them.
        let [_, all, _] = counts(&pair.open(None).1);
        let once = kind.extrusions() as u64;
        let extrusions = once * kind.reads() as u64;
        let (first, answer) = pair.open(Some(pair.store(HOLDER)));
        // Each evaluated once, also where two evaluations read the part:
        // the second takes them from the store.
        let again = extrusions - once;
        assert_eq!(
            counts(&answer),
            [again, all - again, once],
            "{kind:?}: {answer}"
        );
        // Marked with the part's file, not the assembly's (whose own
        // results nobody has asked to be written here).
        let kept = store::usage(&pair.store_dir(), BUILD);
        assert_eq!(kept.entries.len(), kind.extrusions(), "{kind:?}");
        assert!(kept.entries.iter().all(|e| e.document == PART), "{kind:?}");

        let (second, answer) = pair.open(Some(pair.store(HOLDER)));
        assert_eq!(
            counts(&answer),
            [extrusions, all - extrusions, 0],
            "{kind:?}: {answer}"
        );
        assert_eq!(bodies(&second), bodies(&first), "{kind:?}");
        // And the part opened alone finds them.
        let mut part = pair.read(PART, Some(pair.store(PART)));
        part.recompute();
        assert_eq!(part.stats().restored.len(), kind.extrusions(), "{kind:?}");
    }
}

#[test]
fn an_unchanged_part_is_not_read_and_update_link_uses_the_store() {
    let pair = Pair::new(Kind::Plain);
    let (mut opened, answer) = pair.open(Some(pair.store(HOLDER)));
    assert_eq!(answer["linked_designs"]["reads"], json!(0), "{answer}");
    assert_eq!(counts(&answer), [0, 0, 0]);
    // Changed and opened alone while the assembly is open: Update Link.
    pair.change_the_part();
    pair.open_the_part_alone();
    let done = command(
        &mut opened,
        json!({"cmd": "update_link", "base": pair.dir.to_string_lossy()}),
    );
    assert_eq!(
        done["messages"],
        json!(["part is updated from part.mitcad"])
    );
    assert_eq!(opened.bodies().len(), 2);
    // (`update_link` answers no counts. The part has one component, which
    // no worker evaluates ahead: the kernel's own count is all there is.)
    assert_eq!(opened.kernel().count("extrude"), 0);
}

#[test]
fn quick_results_and_a_cancelled_read_are_not_stored() {
    let pair = Pair::new(Kind::Plain);
    pair.change_the_part();
    // Quicker than the least time, and no quick results wanted.
    let store = pair.store(HOLDER).with_quick_results(None);
    let mut doc = pair.read(HOLDER, Some(store));
    doc.set_linked_min_time(Duration::from_secs(3600));
    let answer = command(&mut doc, update_links(&pair.dir));
    assert_eq!(counts(&answer)[2], 0, "{answer}");
    assert!(store_files(&pair.store_dir()).is_empty());

    // A cancel stops the read; the assembly keeps its bodies.
    let mut doc = pair.read(HOLDER, Some(pair.store(HOLDER)));
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    assert!(doc.update_links(Some(&pair.dir)).is_err());
    assert!(store_files(&pair.store_dir()).is_empty());
    doc.set_monitor(None);
    doc.recompute();
    assert_eq!(doc.bodies().len(), 1);
}
