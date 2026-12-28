// SPDX-License-Identifier: MIT
//! A design's history in a project with many versions (mitcad#7379): every
//! save asks for it, and each time the whole project's history was walked.
//! After the first read only the versions since are, through another
//! design's versions and a move too, and what is found is what a full walk
//! finds.

use super::*;
use crate::history::{COMMITS_WALKED, Version, forget_histories};

/// The history of `file` and how many commits were walked for it.
fn walked(repo: &ProjectRepo, file: &Path) -> (Vec<Version>, usize) {
    let before = COMMITS_WALKED.get();
    let history = repo.history(file).unwrap();
    (history, COMMITS_WALKED.get() - before)
}

/// The same read with nothing kept.
fn in_full(repo: &ProjectRepo, file: &Path) -> (Vec<Version>, usize) {
    forget_histories(repo.repo.git_dir());
    walked(repo, file)
}

#[test]
fn a_history_read_again_walks_only_the_versions_since() {
    let scratch = Scratch::new("kept-history");
    let (repo, mut doc, part) = project(&scratch);
    let save = |doc: &mut Document<MockKernel>, file: &Path, value: f64| {
        set_parameter(doc, "d3", value);
        doc.save_file(file, FileFormat::Auto).unwrap();
        repo.commit(&[file.to_path_buf()], "", &author()).unwrap();
    };
    for value in 0..5 {
        save(&mut doc, &part, 21.0 + f64::from(value));
    }
    let (first, all) = in_full(&repo, &part);
    assert_eq!(first.len(), 5);
    assert!(all >= 5, "{all} commits walked");
    assert_eq!(walked(&repo, &part), (first, 0));

    // A version of its own, one of another design, then a move: one commit
    // each to walk.
    save(&mut doc, &part, 30.0);
    let (after_save, one) = walked(&repo, &part);
    assert_eq!((after_save.len(), one), (6, 1));
    save(&mut doc, &part.with_file_name("other.mitcad"), 31.0);
    assert_eq!(walked(&repo, &part), (after_save, 1));
    let moved = part.with_file_name("moved.mitcad");
    std::fs::rename(&part, &moved).unwrap();
    repo.commit(&[part.clone(), moved.clone()], "Move", &author())
        .unwrap();
    let (after_move, one) = walked(&repo, &moved);
    assert_eq!((after_move.len(), one), (7, 1));
    assert_eq!(in_full(&repo, &moved).0, after_move);
}
