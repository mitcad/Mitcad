// SPDX-License-Identifier: MIT
//! The tests' scratch folders go when their guard drops, also after a
//! failed assertion, and a test's start removes its name's stale folders
//! (mitcad#5025).

use std::time::{Duration, SystemTime};

use super::{
    KEEP_FAILED_SCRATCH, is_scratch_of, keeps_scratch, remove_stale_scratch, scratch,
    scratch_parent,
};

#[test]
fn a_scratch_folder_is_gone_after_its_guard_drops() {
    let guard = scratch("scratch-guard");
    let folder = guard.folder().to_path_buf();
    assert!(folder.is_dir(), "made: {}", folder.display());
    std::fs::create_dir_all(guard.join("inner/deeper")).expect("inner folders");
    std::fs::write(guard.join("inner/deeper/file.txt"), b"text").expect("file");
    drop(guard);
    assert!(!folder.exists(), "removed: {}", folder.display());

    // A guard standing for a path inside its folder removes the whole
    // folder.
    let inside = scratch("scratch-guard-inside").within("Project");
    let folder = inside.folder().to_path_buf();
    assert_eq!(&*inside, folder.join("Project"));
    std::fs::create_dir_all(inside.join(".mitcad")).expect("project");
    drop(inside);
    assert!(!folder.exists(), "removed: {}", folder.display());
}

#[test]
fn a_failed_tests_scratch_folder_goes_too() {
    let (sender, receiver) = std::sync::mpsc::channel();
    let failed = std::thread::spawn(move || {
        let guard = scratch("scratch-guard-failed");
        sender
            .send(guard.folder().to_path_buf())
            .expect("folder sent");
        panic!("a failed assertion of the test");
    })
    .join();
    assert!(failed.is_err(), "the thread failed");
    let folder = receiver.recv().expect("folder");
    // Kept only when the developer asks for it.
    if keeps_scratch(true) {
        assert!(folder.is_dir(), "kept: {}", folder.display());
        let _ = std::fs::remove_dir_all(&folder);
    } else {
        assert!(!folder.exists(), "removed: {}", folder.display());
    }
    assert!(!keeps_scratch(false), "a passed test's folder always goes");
    assert_eq!(KEEP_FAILED_SCRATCH, "MITCAD_KEEP_TEST_SCRATCH");
}

#[test]
fn scratch_folder_names_are_matched_by_their_own_pattern() {
    assert!(is_scratch_of("move-1234-0", "move"));
    assert!(is_scratch_of("move-1234-17", "move"));
    assert!(is_scratch_of("scan-designs-1234", "scan-designs"));
    // Another name that starts with the same words.
    assert!(!is_scratch_of("move-source-1234-0", "move"));
    assert!(!is_scratch_of("move-copy-1234-0", "move"));
    assert!(!is_scratch_of("moved-1234-0", "move"));
    assert!(!is_scratch_of("move", "move"));
    assert!(!is_scratch_of("move-", "move"));
    assert!(!is_scratch_of("move-1234-", "move"));
    assert!(!is_scratch_of("move-1234-0-5", "move"));
    assert!(!is_scratch_of("move-12a4-0", "move"));
}

#[test]
fn stale_scratch_folders_of_the_name_are_removed() {
    // A parent of the test's own, so no other test's folders are touched.
    let parent = scratch("scratch-stale");
    let mine = parent.join("stale-name-4242-0");
    let older_form = parent.join("stale-name-4242");
    let other = parent.join("stale-name-other-4242-0");
    let unrelated = parent.join("notes");
    for folder in [&mine, &older_form, &other, &unrelated] {
        std::fs::create_dir_all(folder.join("inside")).expect("folder");
    }

    // Folders changed after the limit stay.
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
    remove_stale_scratch(&parent, "stale-name", long_ago);
    for folder in [&mine, &older_form, &other, &unrelated] {
        assert!(folder.is_dir(), "kept: {}", folder.display());
    }

    // Changed before it: the name's folders go, the others stay.
    let later = SystemTime::now() + Duration::from_secs(60 * 60);
    remove_stale_scratch(&parent, "stale-name", later);
    assert!(!mine.exists(), "removed: {}", mine.display());
    assert!(!older_form.exists(), "removed: {}", older_form.display());
    assert!(other.is_dir(), "another name's folder stays");
    assert!(unrelated.is_dir(), "an unrelated folder stays");

    // The real parent: a test's start leaves a running test's folder.
    let running = scratch("scratch-stale-running");
    let _again = scratch("scratch-stale-running");
    assert!(running.is_dir(), "a new folder is not stale");
    assert!(running.starts_with(scratch_parent()));
}
