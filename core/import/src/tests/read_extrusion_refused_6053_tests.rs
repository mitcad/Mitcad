// SPDX-License-Identifier: MIT
//! An extrusion read whole from the file whose result the geometry kernel
//! refuses (mitcad#6053): its regions, extent, direction and bodies are the
//! file's own, so other regions or the other direction are not its item and
//! are not evaluated. A cut of a reported frame had nine such guesses after
//! it, 6 to 56 s each in the kernel, on the replay's body and again on the
//! file's state, and none could give the item. Where an input is not read,
//! or the kernel did not refuse the result, the guesses follow as before.

use super::*;
use std::sync::atomic::AtomicUsize;

/// The kernel's refusal of a boolean's result, with its cause in words.
const REFUSED: &str = "the boolean operation produced an invalid shape: the outline of a face of \
                       the result crosses itself";
/// An extrusion that misses the bodies: no refusal.
const MISSED: &str = "the extrusion does not cut into any participant body";

/// The decoded small rectangle's extrusion, every input in the stream
/// (`read`) or its thin-wall block left out, which leaves an input open, by a
/// kernel that fails every extrusion with `error`: the report and how many
/// extrusions the kernel was asked for. The history's state after it is the extrusion as the file made it.
fn run(read: bool, error: &str) -> (DesignReport, usize) {
    let mut items = decoded_small_rectangle();
    let mut raw = json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
                         "direction": 1.0, "direction_vector": [0.0, 0.0, 1.0],
                         "flag": 0, "solid": true, "start": 0, "sides": [1, 0],
                         "thin": false, "thin_location": 0});
    if !read {
        raw.as_object_mut().unwrap().remove("thin");
    }
    items[1]["_f3d"]["extrude"] = raw;
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    let made = reference(vec![extrusion_of(small)]);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&made)],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let kernel = TestKernel::default();
    kernel
        .mock
        .fail_text
        .borrow_mut()
        .insert("extrude", error.to_owned());
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    *kernel.on_call.borrow_mut() = Some((
        "extrude_feature",
        Box::new(move |_: &MockKernel| {
            counted.fetch_add(1, Ordering::Relaxed);
        }),
    ));
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    (report, asked.load(Ordering::Relaxed))
}

#[test]
fn no_other_profiles_are_tried_for_a_read_extrusion_the_kernel_refuses() {
    let (read, read_asked) = run(true, REFUSED);
    let (open, open_asked) = run(false, REFUSED);
    for report in [&read, &open] {
        let text = report.text();
        assert_eq!(report.items[1].outcome, Outcome::Fallback, "{text}");
        let note = report.items[1].note.as_deref().unwrap_or_default();
        assert!(note.contains("crosses itself"), "{text}");
    }
    assert!(read_asked > 0, "{}", read.text());
    assert!(
        read_asked < open_asked,
        "{read_asked} extrusions with every input read, {open_asked} with one open"
    );
}

#[test]
fn a_read_extrusion_that_misses_the_bodies_has_its_guesses_as_before() {
    let (read, read_asked) = run(true, MISSED);
    let (_, open_asked) = run(false, MISSED);
    assert_eq!(read_asked, open_asked, "{}", read.text());
    assert!(read_asked > 1, "{}", read.text());
}

#[test]
fn only_the_kernels_refusal_of_a_read_definition_counts() {
    let candidate = |input_provenance| Candidate {
        core: CandidateCore::new(json!({"type": "extrude", "operation": "cut"})),
        note: None,
        guess: false,
        predicted: None,
        input_provenance,
        first: true,
    };
    let read = candidate(InputProvenance::Read);
    assert!(crate::read_extrusion_refused(&read, REFUSED));
    assert!(!crate::read_extrusion_refused(&read, MISSED));
    for open in [InputProvenance::Inferred, InputProvenance::Unknown] {
        assert!(!crate::read_extrusion_refused(&candidate(open), REFUSED));
    }
}
