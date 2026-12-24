// SPDX-License-Identifier: MIT
//! What a project's earlier reads found and still holds (mitcad#6128): an
//! untouched project's `project_tree` reads no file's contents and no
//! history again, in the same process and after a restart; a changed, a
//! new, a removed and a just written file, a new version and a moved
//! remote-tracking reference show as a read without any memory gives them;
//! a damaged file or another version's is not used.

use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use super::remote::{AUTHOR, bare, connected, new_version, run, slashes, system_git};
use super::*;
use crate::projects::ProjectReads;
use crate::projects::reads::ReadStore;

/// `project_tree` with what `store` remembers.
fn tree(repo: &ProjectRepo, store: &ReadStore) -> Value {
    repo.project_tree_with(
        &json!({"cmd": "project_tree", "author": AUTHOR}),
        ProjectReads::open_in(store, repo.root()),
    )
    .unwrap()
}

/// `project_tree` with what `store` remembers, which must be what a read
/// without any memory gives; what it had to read, taken out of it.
fn checked(repo: &ProjectRepo, store: &ReadStore) -> (Value, Value) {
    let mut kept = tree(repo, store);
    let mut whole = tree(repo, &ReadStore::default());
    let read = kept["read"].take();
    whole["read"].take();
    assert_eq!(kept, whole);
    (kept, read)
}

/// A store that keeps its reads in `folder`, as a new process has it.
fn started(folder: &Path, made_by: &str) -> ReadStore {
    let store = ReadStore::default();
    store.keep_in(Some(folder.to_path_buf()), made_by);
    store
}

/// The file last changed `minutes` ago.
fn age(file: &Path, minutes: u64) {
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(60 * minutes))
        .unwrap();
}

fn read(files: usize, history: bool) -> Value {
    json!({"files": files, "history": history})
}

fn design<'a>(tree: &'a Value, path: &str) -> &'a Value {
    tree["designs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|design| design["path"] == path)
        .unwrap_or_else(|| panic!("{path} is not listed: {tree}"))
}

fn add(repo: &ProjectRepo, path: &str) {
    let answer = run(
        repo,
        json!({"cmd": "new_design", "path": path, "author": AUTHOR}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
}

#[test]
fn an_untouched_project_is_not_read_again() {
    let scratch = Scratch::new("project-reads");
    let (repo, _) = ProjectRepo::init(&scratch.join("project"), Some(&author())).unwrap();
    let folder = scratch.join("reads");
    let one = repo.root().join("one.mitcad");
    let two = repo.root().join("sub/two.mitcad");
    add(&repo, "one.mitcad");
    add(&repo, "sub/two.mitcad");
    age(&one, 60);
    age(&two, 60);

    // The first read reads both and the history, the next one nothing.
    let store = started(&folder, "1");
    let (first, what) = checked(&repo, &store);
    assert_eq!(what, read(2, true));
    assert_eq!(design(&first, "one.mitcad")["changed"], false);
    assert_eq!(design(&first, "one.mitcad")["version"]["number"], 1);
    let (second, what) = checked(&repo, &store);
    assert_eq!(what, read(0, false));
    assert_eq!(second, first);

    // After a restart neither; with the application's next version, or
    // with nothing kept on disk, everything.
    let store = started(&folder, "1");
    let (after, what) = checked(&repo, &store);
    assert_eq!(what, read(0, false));
    assert_eq!(after, first);
    assert_eq!(tree(&repo, &started(&folder, "2"))["read"], read(2, true));
    assert_eq!(tree(&repo, &ReadStore::default())["read"], read(2, true));

    // A design changed by another program, its size the same: only it is
    // read, and it shows as changed; as recorded again once it is back.
    let recorded = fs::read(&one).unwrap();
    let mut other = recorded.clone();
    other.reverse();
    assert_ne!(other, recorded);
    fs::write(&one, &other).unwrap();
    age(&one, 30);
    let (changed, what) = checked(&repo, &store);
    assert_eq!(what, read(1, false));
    assert_eq!(design(&changed, "one.mitcad")["changed"], true);
    assert_eq!(design(&changed, "sub/two.mitcad")["changed"], false);
    assert_eq!(checked(&repo, &store).1, read(0, false));
    // Written a moment ago: read each time, as its times cannot tell
    // another change right after.
    fs::write(&one, &recorded).unwrap();
    for _ in 0..2 {
        let (back, what) = checked(&repo, &store);
        assert_eq!(what, read(1, false));
        assert_eq!(design(&back, "one.mitcad")["changed"], false);
    }
    age(&one, 20);
    assert_eq!(checked(&repo, &store).1, read(1, false));

    // A new version: the history is read again, the untouched designs are
    // not.
    add(&repo, "three.mitcad");
    age(&repo.root().join("three.mitcad"), 10);
    let (newer, what) = checked(&repo, &store);
    assert_eq!(what, read(1, true));
    assert_eq!(design(&newer, "three.mitcad")["version"]["number"], 1);

    // Files and folders added and removed by another program.
    fs::create_dir(repo.root().join("parts")).unwrap();
    fs::copy(&two, repo.root().join("parts/four.mitcad")).unwrap();
    fs::remove_dir_all(repo.root().join("sub")).unwrap();
    let (moved, what) = checked(&repo, &store);
    assert_eq!(
        what,
        read(0, false),
        "a design no version holds is not read"
    );
    assert_eq!(moved["folders"], json!(["parts"]));
    assert_eq!(design(&moved, "parts/four.mitcad")["recorded"], false);
    assert_eq!(design(&moved, "parts/four.mitcad")["changed"], true);
    assert_eq!(moved["designs"].as_array().unwrap().len(), 3);

    // A damaged file is not used, and the next read replaces it.
    for entry in fs::read_dir(&folder).unwrap() {
        fs::write(entry.unwrap().path(), "{\"history\": 3").unwrap();
    }
    assert_eq!(checked(&repo, &started(&folder, "1")).1, read(2, true));
    assert_eq!(checked(&repo, &started(&folder, "1")).1, read(0, false));
}

#[test]
fn versions_ahead_follow_the_history() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("project-reads-ahead");
    let remote = bare(&scratch, "remote.git");
    let (repo, part) = connected(&scratch, &cli, &slashes(&remote));
    let store = ReadStore::default();
    for _ in 0..2 {
        let (same, _) = checked(&repo, &store);
        assert_eq!((&same["ahead"], &same["behind"]), (&json!(0), &json!(0)));
    }
    new_version(&repo, &part, 7.0);
    for _ in 0..2 {
        let (ahead, _) = checked(&repo, &store);
        assert_eq!((&ahead["ahead"], &ahead["behind"]), (&json!(1), &json!(0)));
    }
    // Sent: the reference moves, HEAD does not.
    let sent = run(&repo, json!({"cmd": "push", "author": AUTHOR}));
    assert_eq!(sent["error"], Value::Null, "{sent}");
    let (same, _) = checked(&repo, &store);
    assert_eq!((&same["ahead"], &same["behind"]), (&json!(0), &json!(0)));
}
