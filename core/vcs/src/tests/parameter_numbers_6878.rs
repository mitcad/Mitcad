// SPDX-License-Identifier: MIT
//! An older version restored over a later one with one more user parameter,
//! or opened and saved over it (mitcad#6878): the number that parameter had
//! is given to no other one, since the designs that link the file follow
//! its parameters by their numbers. Nothing else of the version changes.

use mitcad_model::file::parameter_numbers::{NextNumbers, with_next_numbers};

use super::*;

fn add_parameter(doc: &mut Document<MockKernel>, name: &str) {
    doc.command(&format!(
        r#"{{"cmd": "add_parameter", "name": "{name}", "expression": "8 mm"}}"#
    ))
    .unwrap();
}

fn number(doc: &Document<MockKernel>, name: &str) -> u32 {
    doc.parameters().find(name).unwrap().raw()
}

fn commit(repo: &ProjectRepo, part: &Path, message: &str) -> String {
    repo.commit(&[part.to_path_buf()], message, &author())
        .unwrap()
        .commit
        .unwrap()
}

/// The design recorded without `Depth` (the version's id and text) and then
/// with it (its number).
fn with_and_without_depth(repo: &ProjectRepo, part: &Path) -> (String, String, u32) {
    let first = commit(repo, part, "First");
    let first_text = fs::read_to_string(part).unwrap();
    let mut doc = Document::load_design(part, MockKernel::default()).unwrap();
    add_parameter(&mut doc, "Depth");
    doc.save_file(part, FileFormat::Auto).unwrap();
    commit(repo, part, "Depth");
    (first, first_text, number(&doc, "Depth"))
}

/// `first` with its next parameter's number after `depth` and nothing else
/// changed (the function's own tests compare the text).
fn kept(first: &str, depth: u32) -> String {
    assert!(!first.contains("next_parameter"), "{first}");
    let next = NextNumbers {
        parameters: depth + 1,
        ..NextNumbers::default()
    };
    with_next_numbers(first, next).unwrap()
}

#[test]
fn a_restored_version_gives_no_number_of_a_later_parameter() {
    let scratch = Scratch::new("parameter-numbers-restore");
    let (repo, _, part) = project(&scratch);
    let (first, first_text, depth) = with_and_without_depth(&repo, &part);
    repo.mark_release(&part, &first, None, &author()).unwrap();

    let outcome = repo.restore(&part, &first, None, &author()).unwrap();
    assert!(outcome.commit.is_some());
    let restored = fs::read_to_string(&part).unwrap();
    assert_eq!(restored, kept(&first_text, depth));
    // The same design as the version: nothing to list, and its release.
    let diff = repo.diff(&part, &first, Some("HEAD")).unwrap();
    assert_eq!(diff.summary, "no changes");
    for rev in [None, Some("HEAD")] {
        let release = repo.release_of(&part, rev).unwrap();
        assert_eq!(release.map(|r| r.name), Some("R1".to_owned()), "{rev:?}");
    }
    assert_eq!(repo.release_of(&part, Some("HEAD~2")).unwrap(), None);
    // Restored again, there is nothing to record.
    let again = repo.restore(&part, &first, None, &author()).unwrap();
    assert_eq!(again.commit, None);

    let mut doc = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(doc.load_warnings().is_empty(), "{:?}", doc.load_warnings());
    assert!(doc.parameters().find("Depth").is_none());
    // As a save writes it.
    doc.save_file(&part, FileFormat::Auto).unwrap();
    assert_eq!(fs::read_to_string(&part).unwrap(), restored);
    add_parameter(&mut doc, "Gap");
    assert_eq!(number(&doc, "Gap"), depth + 1);
}

#[test]
fn nor_does_one_restored_where_the_file_is_gone_from_the_folder() {
    let scratch = Scratch::new("parameter-numbers-gone");
    let (repo, _, part) = project(&scratch);
    let (first, first_text, depth) = with_and_without_depth(&repo, &part);
    fs::remove_file(&part).unwrap();
    repo.restore(&part, &first, None, &author()).unwrap();
    assert_eq!(fs::read_to_string(&part).unwrap(), kept(&first_text, depth));
}

#[test]
fn a_version_opened_and_saved_over_the_design_gives_none_either() {
    let scratch = Scratch::new("parameter-numbers-save");
    let (repo, _, part) = project(&scratch);
    let (first, first_text, depth) = with_and_without_depth(&repo, &part);
    let mut doc = repo
        .load_version(&first, &part, MockKernel::default())
        .unwrap();
    let written = doc.save_file(&part, FileFormat::Auto).unwrap();
    assert_eq!(written, kept(&first_text, depth));
    assert_eq!(fs::read_to_string(&part).unwrap(), written);
    // The open design knows it too, and a parameter undone there.
    add_parameter(&mut doc, "Gap");
    assert_eq!(number(&doc, "Gap"), depth + 1);
    doc.undo().unwrap();
    add_parameter(&mut doc, "Rise");
    assert_eq!(number(&doc, "Rise"), depth + 1);
}
