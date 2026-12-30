// SPDX-License-Identifier: MIT
//! The tests' scratch folders go when their guard drops, also after a
//! failed assertion, and a test's start removes its name's stale folders
//! (mitcad#5025).

use super::scratch;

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
