// SPDX-License-Identifier: MIT
//! An older version restored over a later one with one more sketch and one
//! more component, or opened and saved over it (mitcad#6880): the numbers
//! of that sketch, the component and its occurrence are given to no other
//! one, since the designs that link the file follow them by their numbers.
//! Nothing else of the version changes.

use mitcad_model::features::SketchPlane;
use mitcad_model::file::parameter_numbers::{NextNumbers, numbers_had, with_next_numbers};
use mitcad_model::transform::Transform;

use super::*;

/// Adds a sketch and a component `name` with its occurrence; the numbers
/// after theirs.
fn add_sketch_and_component(doc: &mut Document<MockKernel>, name: &str) -> NextNumbers {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let (component, occurrence) = doc
        .create_component(Some(name), Transform::IDENTITY, false)
        .unwrap();
    NextNumbers {
        parameters: 0,
        features: sketch.0 + 1,
        occurrences: occurrence.0 + 1,
        components: component.0 + 1,
    }
}

/// The design recorded (the version's id and text), and then with one more
/// sketch and the component `Lid` (the numbers after theirs).
fn with_and_without_lid(repo: &ProjectRepo, part: &Path) -> (String, String, NextNumbers) {
    let commit = |message: &str| {
        repo.commit(&[part.to_path_buf()], message, &author())
            .unwrap()
            .commit
            .unwrap()
    };
    let first = commit("First");
    let first_text = fs::read_to_string(part).unwrap();
    let mut doc = Document::load_design(part, MockKernel::default()).unwrap();
    let after_lid = add_sketch_and_component(&mut doc, "Lid");
    doc.save_file(part, FileFormat::Auto).unwrap();
    commit("Lid");
    let had = numbers_had(&fs::read_to_string(part).unwrap());
    assert_eq!(
        after_lid,
        NextNumbers {
            parameters: 0,
            ..had
        }
    );
    (first, first_text, after_lid)
}

/// `text` is `first` but for the three numbers, which are after the `Lid`'s.
fn only_the_numbers_changed(text: &str, first: &str, after_lid: NextNumbers) {
    assert_eq!(text, with_next_numbers(first, after_lid).unwrap());
    let read = |text: &str| -> serde_json::Map<String, serde_json::Value> {
        serde_json::from_str(text).unwrap()
    };
    let (mut text, first) = (read(text), read(first));
    for (field, next) in [
        ("next_feature", after_lid.features),
        ("next_occurrence", after_lid.occurrences.into()),
        ("next_component", after_lid.components.into()),
    ] {
        assert!(!first.contains_key(field), "{field}");
        assert_eq!(text.remove(field), Some(next.into()), "{field}");
    }
    assert_eq!(text, first);
}

/// A sketch and a component added to `doc` have the numbers right after the
/// `Lid`'s.
fn the_next_ones_have_their_own(doc: &mut Document<MockKernel>, after_lid: NextNumbers) {
    assert_eq!(
        add_sketch_and_component(doc, "Box"),
        NextNumbers {
            parameters: 0,
            features: after_lid.features + 1,
            occurrences: after_lid.occurrences + 1,
            components: after_lid.components + 1,
        }
    );
}

#[test]
fn a_restored_version_gives_no_number_of_a_later_sketch_or_component() {
    let scratch = Scratch::new("next-numbers-restore");
    let (repo, _, part) = project(&scratch);
    let (first, first_text, after_lid) = with_and_without_lid(&repo, &part);
    repo.mark_release(&part, &first, None, &author()).unwrap();

    let outcome = repo.restore(&part, &first, None, &author()).unwrap();
    assert!(outcome.commit.is_some());
    let restored = fs::read_to_string(&part).unwrap();
    only_the_numbers_changed(&restored, &first_text, after_lid);
    // The same design as the version: nothing to list, and its release.
    let diff = repo.diff(&part, &first, Some("HEAD")).unwrap();
    assert_eq!(diff.summary, "no changes");
    let release = repo.release_of(&part, None).unwrap();
    assert_eq!(release.map(|r| r.name), Some("R1".to_owned()));
    // Restored again, there is nothing to record.
    let again = repo.restore(&part, &first, None, &author()).unwrap();
    assert_eq!(again.commit, None);

    let mut doc = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(doc.load_warnings().is_empty(), "{:?}", doc.load_warnings());
    // As a save writes it.
    doc.save_file(&part, FileFormat::Auto).unwrap();
    assert_eq!(fs::read_to_string(&part).unwrap(), restored);
    the_next_ones_have_their_own(&mut doc, after_lid);
}

#[test]
fn a_version_opened_and_saved_over_the_design_gives_none_either() {
    let scratch = Scratch::new("next-numbers-save");
    let (repo, _, part) = project(&scratch);
    let (first, first_text, after_lid) = with_and_without_lid(&repo, &part);
    let mut doc = repo
        .load_version(&first, &part, MockKernel::default())
        .unwrap();
    let written = doc.save_file(&part, FileFormat::Auto).unwrap();
    only_the_numbers_changed(&written, &first_text, after_lid);
    assert_eq!(fs::read_to_string(&part).unwrap(), written);
    // The open design knows them too, also after an undo there.
    let depth = doc.undo_depth();
    the_next_ones_have_their_own(&mut doc, after_lid);
    while doc.undo_depth() > depth {
        doc.undo().unwrap();
    }
    the_next_ones_have_their_own(&mut doc, after_lid);
}
