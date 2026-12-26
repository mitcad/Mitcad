// SPDX-License-Identifier: MIT
//! Two occurrences of one component saved with the same number
//! (mitcad#6555), as Replace Component in all occurrences left them before
//! mitcad#6486: the design opens, the later one takes the next free number
//! with a warning, and saved it opens again without one.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{LARGEST_U32_ID, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;

const WARNING: &str = "an occurrence had the same number as an earlier one of its component \
                       and has been given the next free number";

/// A design with the components Plain and Hub, their occurrences in the
/// order and with the numbers given, as an older MitCad saved it.
fn saved(occurrences: &[(&str, u32)]) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut made = Vec::new();
    for name in ["Plain", "Hub"] {
        let (component, _) = doc
            .create_component(Some(name), Transform::IDENTITY, false)
            .unwrap();
        made.push((name, component));
    }
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let list: Vec<Value> = occurrences
        .iter()
        .zip(1u32..)
        .map(|((name, number), uid)| {
            let (_, component) = made.iter().find(|(n, _)| n == name).unwrap();
            json!({"uid": OccurrenceUid(uid), "component": component,
                   "parent": "C0", "number": number})
        })
        .collect();
    file["occurrences"] = Value::from(list);
    file.to_string()
}

fn open(json: &str) -> Document<MockKernel> {
    Document::from_json(json, MockKernel::default()).unwrap()
}

/// The occurrences' names, in the design's order.
fn names(doc: &Document<MockKernel>) -> Vec<String> {
    let assembly = doc.assembly();
    assembly
        .occurrences
        .iter()
        .map(|o| assembly.occurrence_name(o.uid))
        .collect()
}

/// Saved and opened again: the same names, no warning.
fn opens_again_silently(doc: &Document<MockKernel>) {
    let again = open(&doc.to_json());
    assert!(
        again.load_warnings().is_empty(),
        "{:?}",
        again.load_warnings()
    );
    assert_eq!(names(&again), names(doc));
}

#[test]
fn a_number_saved_twice_opens_with_the_later_one_renumbered() {
    let mut doc = open(&saved(&[
        ("Plain", 1),
        ("Hub", 1),
        ("Plain", 1),
        ("Plain", 2),
    ]));
    // Past the component's largest, not the 2 a still later one has.
    assert_eq!(names(&doc), ["Plain:1", "Hub:1", "Plain:3", "Plain:2"]);
    assert_eq!(doc.load_warnings(), [WARNING]);
    opens_again_silently(&doc);

    // The next occurrence counts on from the new number.
    let plain = doc.assembly().occurrences[0].component;
    let parent = doc.assembly().occurrences[0].parent;
    let next = doc
        .add_occurrence(plain, parent, Transform::IDENTITY)
        .unwrap();
    assert_eq!(doc.assembly().occurrence_name(next), "Plain:4");
}

#[test]
fn several_numbers_saved_twice_are_told_in_one_warning() {
    let doc = open(&saved(&[
        ("Plain", 1),
        ("Plain", 1),
        ("Hub", 2),
        ("Plain", 1),
        ("Hub", 2),
    ]));
    assert_eq!(
        names(&doc),
        ["Plain:1", "Plain:2", "Hub:2", "Plain:3", "Hub:3"]
    );
    assert_eq!(
        doc.load_warnings(),
        [
            "3 occurrences had the same numbers as earlier ones of their components \
             and have been given the next free numbers"
        ]
    );
    opens_again_silently(&doc);
}

/// One past the largest number a file may have would not open again
/// (mitcad#944): the smallest free one is taken.
#[test]
fn a_repeated_largest_number_takes_the_smallest_free_one() {
    let doc = open(&saved(&[
        ("Plain", 1),
        ("Plain", LARGEST_U32_ID),
        ("Plain", LARGEST_U32_ID),
    ]));
    assert_eq!(
        names(&doc),
        [
            "Plain:1".to_owned(),
            format!("Plain:{LARGEST_U32_ID}"),
            "Plain:2".to_owned()
        ]
    );
    assert_eq!(doc.load_warnings(), [WARNING]);
    opens_again_silently(&doc);
}
