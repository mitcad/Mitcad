// SPDX-License-Identifier: MIT
//! The dressup failure dump (mitcad#107, mitcad#322): with
//! `MITCAD_IMPORT_DRESSUPS` set to a directory, every fillet or chamfer
//! definition that fails in the geometry kernel or is cut short when its
//! time is over (mitcad#2713) is written there, to study what the kernel
//! does not build or not in time, and so is every offset, move or delete
//! of faces (`offset_face`, `move_face`, `delete_face`) that the kernel
//! fails (mitcad#2573: their failing inputs as geometry test cases). Per
//! design, `<dir>/<design>.jsonl` gets
//! one line per failure (the item, the definition, the error) and
//! `<dir>/<design>/T<item>-<n>.shape` the input body with its face names
//! (the kernel's stored-result bytes, `Kernel::shape_bytes`), which the
//! names in the definition refer to; `…-before.shape` and `…-after.shape`
//! are the stored bodies of the history's states before and after the item
//! nearest to it (by their measures), when the history has them. With
//! `MITCAD_IMPORT_DRESSUPS_ITEMS` (item indices separated by commas) the
//! items it names are written when taken too (mitcad#328): a fillet or
//! chamfer as above with its result as the input, any other item as every
//! body of the replay after it (`I<item>-replay-<k>.shape`) and of its
//! state (`I<item>-stored-<k>.shape`), to find the first item whose result
//! deviates from the file's.
//!
//! With `MITCAD_IMPORT_DRESSUPS_STATES` set too (to anything), only those
//! items' states are written, `I<item>-stored-<k>.shape`, and nothing is
//! replayed (mitcad#6053): a test that needs one stored body of a long
//! timeline (`tools/cli/offset-across-seams-rib-state-test.cmake`) does not
//! wait for the items before it. The import's report then has no items.
//!
//! A fillet or chamfer that a pattern or mirror of features repeats on its
//! copies runs inside the pattern's evaluation, on a body only the pattern
//! has (mitcad#2722). While the dump is on, each candidate is evaluated
//! under a recording of such failures
//! (`mitcad_model::dressup_record`); when the candidate then fails, each
//! one recorded is written as a line of its own, `"kernel": true`: the
//! definition the kernel got (the copies' sets merged, the edge names as on
//! its input, the sizes as numbers), its own error and the candidate's,
//! the elements, the pattern and the feature, and `K<item>-<n>.shape` the
//! body it was run on. `…-before.shape` is the stored body nearest to that
//! input among the history's states of the item (from the state before it
//! to the state after it: a pattern's states come one copied feature at a
//! time), `nearest_state` its state, and `…-after.shape` the nearest body
//! of the state after that one, the file's own result of the copy;
//! `state_distances` gives the signature distance of every state searched,
//! and with `MITCAD_IMPORT_DRESSUPS_ITEMS` naming the item each of those
//! states' nearest body is written too (`…-state<q>.shape`), to compare the
//! replay with the file copy by copy (`mitcad-rounding-specs --names-from`
//! runs the dressup on such an unnamed state, its edges found by place).
//! The files
//! are derived from the designs: keep the directory outside the repository,
//! like the corpora. `tools/f3d-rounding-specs.sh` writes it for every file
//! of the corpora, the rounding specs (mitcad#1398,
//! core/import/docs/rounding-specs.md).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mitcad_dump::TimelineItem;
use mitcad_model::dressup_record::{DressupFailure, Recording};
use serde_json::json;

use crate::history::Sig;
use crate::{Candidate, ImportKernel, Importer, geometric};

/// The dump directory, none without `MITCAD_IMPORT_DRESSUPS`.
fn directory() -> Option<&'static Path> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        std::env::var_os("MITCAD_IMPORT_DRESSUPS")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
    })
    .as_deref()
}

/// A recording of the fillets and chamfers of a pattern's copies that the
/// kernel fails while a candidate is evaluated on this thread
/// (mitcad#2722); none without the dump.
pub(crate) fn recording() -> Option<Recording> {
    directory().map(|_| Recording::start())
}

thread_local! {
    /// What the recording of the candidate evaluated last kept (on the
    /// importer's thread; a worker's comes with its result).
    static EVALUATED: std::cell::RefCell<Vec<DressupFailure>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The candidate evaluated last recorded `failures` ([`recording`]).
pub(crate) fn evaluated(failures: Vec<DressupFailure>) {
    if directory().is_some() {
        EVALUATED.with(|e| *e.borrow_mut() = failures);
    }
}

/// [`evaluated`]'s failures, taken.
fn take_evaluated() -> Vec<DressupFailure> {
    EVALUATED.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

/// The most history states searched for the stored body nearest to a
/// pattern's dressup input.
const STATES_SEARCHED: usize = 64;

/// The first this many failures of one item are written.
const PER_ITEM: usize = 4;

/// Past those, failures with an error not written before, up to this many
/// in all.
const PER_ITEM_NEW: usize = 12;

/// The definition types whose failures are written as dressups: fillets
/// and chamfers.
const DRESSUPS: [&str; 2] = ["fillet", "chamfer"];

/// The definition types whose kernel failures are written as face
/// operations (mitcad#2573): the offset, move and delete of a body's faces
/// (`geometry/src/faceops.cpp`).
const FACE_OPERATIONS: [&str; 3] = ["offset_face", "move_face", "delete_face"];

/// Whether a failed candidate of definitions `defs` with `error` is
/// written: fillets and chamfers that the kernel failed, or offsets, moves
/// and deletes of faces that it failed, each definition on a body of its
/// own (a candidate of several definitions has each written, the error
/// being one of theirs, mitcad#323).
fn written(error: &str, defs: &[serde_json::Value]) -> bool {
    if defs.is_empty() || defs.iter().any(|def| !def["body"].is_string()) {
        return false;
    }
    let all = |types: &[&str]| {
        defs.iter()
            .all(|def| def["type"].as_str().is_some_and(|t| types.contains(&t)))
    };
    if all(&DRESSUPS) {
        // ("the fillet would leave the body open: ...", mitcad#1336, is a
        // failure of the kernel's result too.) A fillet or chamfer the
        // kernel did not finish in its time is written too (mitcad#2713):
        // its input is what the kernel spends the time on.
        let error_of =
            |kind: &str| error.starts_with(kind) || error.starts_with(&format!("the {kind}"));
        return error_of("fillet")
            || error_of("chamfer")
            || error == crate::OUT_OF_TIME
            || error == crate::CANDIDATE_OUT_OF_TIME;
    }
    all(&FACE_OPERATIONS) && face_operation_failure(error)
}

/// Whether an offset, move or delete of faces failed in the geometry
/// kernel (`geometry/src/faceops.cpp`): an invalid or open result, faces
/// the kernel's offset refuses or cannot rebuild the body around, or a gap
/// their neighbours do not close; not a face that was not found, nor a
/// result that is not the file's, nor another operation's failure (a
/// fillet, chamfer, boolean or taper that [`crate::kernel_failure`] counts
/// too is no failure of the face operation).
fn face_operation_failure(error: &str) -> bool {
    error.contains("produced an invalid shape")
        || error.contains("the kernel's offset")
        || error.contains("the faces cannot be")
        || error.contains("the faces around the moved faces")
}

/// A file name of a design's label.
fn file_name(label: &str) -> String {
    let name: String = label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        "design".to_owned()
    } else {
        name
    }
}

/// Whether a failure of item `index` of `design` with `error` is written:
/// per item and `kind` of record, the first few, then each new error (a
/// later candidate can fail otherwise, mitcad#323), up to a cap.
fn admitted(design: &str, index: i64, kind: &str, error: &str) -> bool {
    type Seen = HashMap<(String, i64, String), Vec<String>>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let mut seen = SEEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let errors = seen
        .get_or_insert_with(HashMap::new)
        .entry((design.to_owned(), index, kind.to_owned()))
        .or_default();
    let new = !errors.iter().any(|e| e == error);
    if errors.len() >= PER_ITEM_NEW || (errors.len() >= PER_ITEM && !new) {
        return false;
    }
    errors.push(error.to_owned());
    true
}

/// The items whose dressups are written when taken too
/// (`MITCAD_IMPORT_DRESSUPS_ITEMS`, item indices separated by commas): the
/// body the dressup made, beside the stored bodies of the states before and
/// after it, to find the first item whose result deviates from the file's.
fn taken_items() -> &'static [i64] {
    static ITEMS: std::sync::OnceLock<Vec<i64>> = std::sync::OnceLock::new();
    ITEMS.get_or_init(|| {
        std::env::var("MITCAD_IMPORT_DRESSUPS_ITEMS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect()
    })
}

/// Whether only the named items' states are written and nothing is replayed
/// (`MITCAD_IMPORT_DRESSUPS_STATES`, mitcad#6053).
fn states_alone() -> bool {
    std::env::var_os("MITCAD_IMPORT_DRESSUPS_STATES").is_some_and(|v| !v.is_empty())
}

impl<K: ImportKernel> Importer<'_, K> {
    /// Writes the stored bodies of the history states the named items made
    /// (`MITCAD_IMPORT_DRESSUPS_ITEMS`), where only those are asked for
    /// ([`states_alone`], mitcad#6053): whether they were, so that nothing
    /// is replayed. Each item without a state, and each state that cannot
    /// be built, is said on standard error.
    pub(crate) fn dump_states_alone(&mut self) -> bool {
        let Some(dir) = directory().filter(|_| states_alone()) else {
            return false;
        };
        for &index in taken_items() {
            match self.oracle.state_of_item(index) {
                Some(state) => match self.dump_state(dir, index, state) {
                    Ok(count) => eprintln!(
                        "import: item {index}: {count} stored bodies of its state {state} written, \
                         nothing replayed"
                    ),
                    Err(e) => eprintln!("import: item {index}: its state {state}: {e}"),
                },
                None => eprintln!("import: item {index}: no state of its own in the file"),
            }
        }
        true
    }

    /// Writes every stored body of history state `state`, the one item
    /// `index` made, as `I<index>-stored-<k>.shape`: how many.
    fn dump_state(&mut self, dir: &Path, index: i64, state: usize) -> Result<usize, String> {
        let design = file_name(&self.report.label);
        std::fs::create_dir_all(dir.join(&design)).map_err(|e| e.to_string())?;
        let kernel = self.doc.kernel();
        let mut count = 0;
        for (k, (stored, _)) in self.oracle.state(kernel, state)?.iter().enumerate() {
            let bytes = kernel
                .shape_bytes(&stored.shape)
                .map_err(|e| e.to_string())?;
            std::fs::write(
                dir.join(format!("{design}/I{index}-stored-{k}.shape")),
                bytes,
            )
            .map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }

    /// Candidate `c` of item `index` was taken: written to the dump (its
    /// result as the input) when `MITCAD_IMPORT_DRESSUPS_ITEMS` names the
    /// item.
    pub(crate) fn dump_dressup_taken(
        &mut self,
        index: i64,
        item: &TimelineItem,
        c: &Candidate,
        states: Option<geometric::States>,
    ) {
        let Some(dir) = directory() else { return };
        if !taken_items().contains(&index) {
            return;
        }
        let kind = c
            .defs
            .first()
            .and_then(|d| d["type"].as_str())
            .unwrap_or("");
        if c.defs.len() == 1 && (kind == "fillet" || kind == "chamfer") {
            let error = format!("{kind} taken (its result)");
            self.dump_dressup_failure(index, item, c, &error, states);
            return;
        }
        // Any other item: every body of the replay and of the state after it.
        let design = file_name(&self.report.label);
        if std::fs::create_dir_all(dir.join(&design)).is_err() {
            return;
        }
        let kernel = self.doc.kernel();
        for (k, b) in crate::body_scope::bodies(self.doc).iter().enumerate() {
            if let Ok(bytes) = kernel.shape_bytes(b.shape) {
                let _ = std::fs::write(
                    dir.join(format!("{design}/I{index}-replay-{k}.shape")),
                    bytes,
                );
            }
        }
        if let Some(states) = states {
            let _ = self.dump_state(dir, index, states.after);
        }
    }

    /// Candidate `c` of item `index` failed with `error` (`states`: the
    /// history's states before and after the item, when known): written to
    /// the dump when its definitions are fillets and chamfers, or offsets,
    /// moves and deletes of faces, that the geometry kernel failed
    /// ([`written`]).
    pub(crate) fn dump_dressup_failure(
        &mut self,
        index: i64,
        item: &TimelineItem,
        c: &Candidate,
        error: &str,
        states: Option<geometric::States>,
    ) {
        let Some(dir) = directory() else { return };
        let design = file_name(&self.report.label);
        // The fillets and chamfers of a pattern's copies the kernel failed
        // inside the candidate's evaluation (mitcad#2722).
        let inner = take_evaluated();
        if !inner.is_empty() && std::fs::create_dir_all(dir.join(&design)).is_ok() {
            for failure in &inner {
                if admitted(&design, index, "kernel", &failure.error) {
                    self.dump_inner(dir, &design, (index, item, c), failure, error, states);
                }
            }
        }
        if !written(error, &c.defs) || !admitted(&design, index, "definition", error) {
            return;
        }
        if std::fs::create_dir_all(dir.join(&design)).is_err() {
            return;
        }
        for def in &c.defs {
            self.dump_definition(dir, &design, index, item, c, def, error, states);
        }
    }

    /// Writes a fillet or chamfer of a pattern's copies that the kernel
    /// failed inside candidate `c` of item `index` (mitcad#2722; `error`:
    /// the candidate's).
    fn dump_inner(
        &mut self,
        dir: &Path,
        design: &str,
        (index, item, c): (i64, &TimelineItem, &Candidate),
        failure: &DressupFailure,
        error: &str,
        states: Option<geometric::States>,
    ) {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let mut files = serde_json::Map::new();
        let mut write = |suffix: &str, bytes: &[u8]| {
            let relative = format!("{design}/K{index}-{n}{suffix}.shape");
            if std::fs::write(dir.join(&relative), bytes).is_ok() {
                let key = if suffix.is_empty() {
                    "input"
                } else {
                    &suffix[1..]
                };
                files.insert(key.to_owned(), json!(relative));
            }
        };
        if !failure.input.is_empty() {
            write("", &failure.input);
        }
        let kernel = self.doc.kernel();
        let sig = kernel
            .shape_from_bytes(&failure.input)
            .ok()
            .and_then(|s| Sig::of(kernel, &s));
        // The state whose stored body is nearest to the input, among the
        // item's states, and the state after it.
        let mut distances = serde_json::Map::new();
        let mut state_distances = serde_json::Map::new();
        let mut nearest_state = None;
        if let (Some(states), Some(sig)) = (states, sig) {
            let first = states.before.unwrap_or(states.after);
            let last = states.after.min(first + STATES_SEARCHED);
            let mut best: Option<(usize, f64)> = None;
            for q in first..=last {
                let Ok(bodies) = self.oracle.state(kernel, q) else {
                    continue;
                };
                if let Some(d) = bodies
                    .iter()
                    .map(|(_, s)| sig.distance(s))
                    .min_by(f64::total_cmp)
                {
                    state_distances.insert(q.to_string(), json!(d));
                    if best.is_none_or(|(_, b)| d < b) {
                        best = Some((q, d));
                    }
                }
            }
            if let Some((q, _)) = best {
                nearest_state = Some(q);
                for (suffix, state) in [("-before", q), ("-after", q + 1)] {
                    if state > states.after {
                        continue;
                    }
                    if let Some((bytes, d)) = self.nearest_stored(state, &sig) {
                        distances.insert(suffix[1..].to_owned(), json!(d));
                        write(suffix, &bytes);
                    }
                }
            }
            // Every state searched, where the item is named
            // (`MITCAD_IMPORT_DRESSUPS_ITEMS`): an item of several states
            // (a pattern's copies, one feature at a time) is compared with
            // the file state by state.
            if taken_items().contains(&index) {
                for q in first..=last {
                    if let Some((bytes, _)) = self.nearest_stored(q, &sig) {
                        write(&format!("-state{q}"), &bytes);
                    }
                }
            }
        }
        let line = json!({
            "kernel": true,
            "values": {},
            "file": self.report.label,
            "item": index,
            "name": item.name(),
            "type": failure.kind,
            "inside": c.defs.iter().filter_map(|d| d["type"].as_str()).collect::<Vec<_>>(),
            "pattern": failure.pattern.to_string(),
            "feature": failure.feature.to_string(),
            "elements": failure.elements,
            "note": c.note,
            "error": failure.error,
            "candidate_error": error,
            "states": states.map(|s| json!([s.before, s.after])),
            "nearest_state": nearest_state,
            "def": failure.def,
            "files": files,
            "sig_distance": distances,
            "state_distances": state_distances,
        });
        let path = dir.join(format!("{design}.jsonl"));
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    /// The stored body of history state `q` nearest to `sig`, as the
    /// kernel stores it, with its distance.
    fn nearest_stored(&mut self, q: usize, sig: &Sig) -> Option<(Vec<u8>, f64)> {
        let kernel = self.doc.kernel();
        let bodies = self.oracle.state(kernel, q).ok()?;
        let (stored, s) = bodies
            .iter()
            .min_by(|a, b| sig.distance(&a.1).total_cmp(&sig.distance(&b.1)))?;
        let d = sig.distance(s);
        kernel
            .shape_bytes(&stored.shape)
            .ok()
            .map(|bytes| (bytes, d))
    }

    /// Writes one fillet, chamfer or face-operation definition of a failed
    /// candidate.
    #[allow(clippy::too_many_arguments)]
    fn dump_definition(
        &mut self,
        dir: &Path,
        design: &str,
        index: i64,
        item: &TimelineItem,
        c: &Candidate,
        def: &serde_json::Value,
        error: &str,
        states: Option<geometric::States>,
    ) {
        let Some(body) = def["body"].as_str() else {
            return;
        };
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let kernel = self.doc.kernel();
        let input = crate::body_scope::bodies(self.doc)
            .iter()
            .find(|b| b.uid.to_string() == body)
            .map(|b| b.shape);
        let mut files = serde_json::Map::new();
        let mut write = |suffix: &str, bytes: Vec<u8>| {
            let relative = format!("{design}/T{index}-{n}{suffix}.shape");
            if std::fs::write(dir.join(&relative), bytes).is_ok() {
                files.insert(
                    if suffix.is_empty() {
                        "input"
                    } else {
                        &suffix[1..]
                    }
                    .to_owned(),
                    json!(relative),
                );
            }
        };
        let sig = input.and_then(|s| Sig::of(kernel, s));
        if let Some(bytes) = input.and_then(|s| kernel.shape_bytes(s).ok()) {
            write("", bytes);
        }
        // The stored bodies of the states before and after it nearest to the
        // input body.
        let mut distances = serde_json::Map::new();
        if let (Some(states), Some(sig)) = (states, sig) {
            for (suffix, q) in [("-before", states.before), ("-after", Some(states.after))] {
                let Some(q) = q else { continue };
                let Ok(bodies) = self.oracle.state(kernel, q) else {
                    continue;
                };
                let nearest = bodies
                    .iter()
                    .min_by(|a, b| sig.distance(&a.1).total_cmp(&sig.distance(&b.1)));
                if let Some((stored, s)) = nearest {
                    distances.insert(suffix[1..].to_owned(), json!(sig.distance(s)));
                    if let Ok(bytes) = kernel.shape_bytes(&stored.shape) {
                        write(suffix, bytes);
                    }
                }
            }
        }
        // The values of the parameters the sizes (a dressup's sets) or the
        // distance (an offset of faces) name.
        let parameters = self.doc.parameters();
        let mut values = serde_json::Map::new();
        let sizes = def["sets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|set| &set["size"])
            .chain(std::iter::once(&def["distance"]));
        for size in sizes {
            let mut named = Vec::new();
            crate::strings(size, &mut named);
            for name in named {
                if let Some(v) = parameters.find(name).and_then(|id| parameters.value(id)) {
                    values.insert(name.to_owned(), json!(v));
                }
            }
        }
        let line = json!({
            "values": values,
            "file": self.report.label,
            "item": index,
            "name": item.name(),
            "type": def["type"],
            "note": c.note,
            "error": error,
            "states": states.map(|s| json!([s.before, s.after])),
            "def": def,
            "files": files,
            "sig_distance": distances,
        });
        let path = dir.join(format!("{design}.jsonl"));
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{admitted, written};
    use serde_json::json;

    /// The failures written per item: the first few of each kind of
    /// record (a definition's, a pattern's copies' in the kernel,
    /// mitcad#2722), then each new error, up to a cap.
    #[test]
    fn each_kind_of_failure_is_admitted_on_its_own() {
        let design = "admitted-test";
        for _ in 0..super::PER_ITEM {
            assert!(admitted(design, 7, "kernel", "chamfer failed"));
        }
        assert!(!admitted(design, 7, "kernel", "chamfer failed"));
        // Another error, another kind or another item still are.
        assert!(admitted(design, 7, "kernel", "fillet failed"));
        assert!(admitted(design, 7, "definition", "chamfer failed"));
        assert!(admitted(design, 8, "kernel", "chamfer failed"));
        for k in 0..super::PER_ITEM_NEW {
            admitted(design, 7, "kernel", &format!("error {k}"));
        }
        assert!(!admitted(design, 7, "kernel", "a new error"));
    }

    /// The fillets and chamfers the kernel failed are written as before,
    /// and the offsets, moves and deletes of faces it failed now too
    /// (mitcad#2573), with the kernel's own messages of
    /// `geometry/src/faceops.cpp`; a face that was not found, a result that
    /// is not the file's or another type is not.
    #[test]
    fn kernel_failures_of_dressups_and_face_operations_are_written() {
        let fillet = json!({"type": "fillet", "body": "b1", "sets": []});
        let chamfer = json!({"type": "chamfer", "body": "b2", "sets": []});
        assert!(written(
            "fillet failed: the edges",
            std::slice::from_ref(&fillet)
        ));
        assert!(written(
            "the chamfer would leave the body open",
            &[fillet.clone(), chamfer.clone()]
        ));
        assert!(!written(
            "the extrusion does not cut into any participant body",
            std::slice::from_ref(&fillet)
        ));

        let offset = json!({"type": "offset_face", "body": "b1", "faces": ["F2"], "distance": 1.0});
        let delete = json!({"type": "delete_face", "body": "b1", "faces": ["F2", "F3"]});
        let moved = json!({"type": "move_face", "body": "b1", "faces": ["F2"]});
        for error in [
            "the kernel's offset of the body with F2 moved gave no shape: its rebuilt faces leave \
             free edges and the shell that does not close up was dropped",
            "the faces cannot be moved: the body rebuilt around them does not close up",
            "the kernel's offset refuses the body: the surface of F2 cannot be offset",
            "the faces cannot be moved by this distance: the offset surfaces cross",
            "the offset face produced an invalid shape",
        ] {
            assert!(written(error, std::slice::from_ref(&offset)), "{error}");
            assert!(written(error, std::slice::from_ref(&moved)), "{error}");
        }
        assert!(written(
            "the faces cannot be deleted: the neighbouring faces do not close the gap",
            std::slice::from_ref(&delete)
        ));
        // Not the kernel's failure.
        assert!(!written(
            "a face was not found",
            std::slice::from_ref(&delete)
        ));
        assert!(!written(
            crate::NOT_IN_HISTORY,
            std::slice::from_ref(&offset)
        ));
        assert!(!written(crate::OUT_OF_TIME, std::slice::from_ref(&offset)));
        // A fillet or chamfer cut short at the end of the item's time or of
        // its own is written (mitcad#2713), not one that only gave way at
        // its share (it goes on).
        for error in [crate::OUT_OF_TIME, crate::CANDIDATE_OUT_OF_TIME] {
            assert!(written(error, std::slice::from_ref(&fillet)), "{error}");
            assert!(
                written(error, &[fillet.clone(), chamfer.clone()]),
                "{error}"
            );
        }
        assert!(!written(crate::GAVE_WAY, std::slice::from_ref(&fillet)));
        // A face operation with a fillet's error, a fillet with a face
        // operation's, a mix of both, another type, a definition without
        // its body.
        assert!(!written("fillet failed", std::slice::from_ref(&offset)));
        assert!(!written(
            "the faces cannot be deleted: the neighbouring faces do not close the gap",
            std::slice::from_ref(&fillet)
        ));
        assert!(!written("fillet failed", &[fillet.clone(), offset.clone()]));
        assert!(!written(
            "the faces cannot be moved: the body rebuilt around them does not close up",
            &[json!({"type": "shell", "body": "b1"})]
        ));
        assert!(!written(
            "the faces cannot be deleted: the neighbouring faces do not close the gap",
            &[json!({"type": "delete_face", "faces": ["F2"]})]
        ));
        assert!(!written("fillet failed", &[]));
    }
}
