// SPDX-License-Identifier: MIT
//! Releases of designs (mitcad#3548): a saved version marked as the
//! design's current release, kept through later saves, reopening, renames
//! and syncs, each design with releases of its own; the release a
//! snapshot's content is, and none for any other content.

use serde_json::{Value, json};

use super::remote::{bare, connected, new_version, run, system_git};
use super::*;
use crate::releases::{MAX_RELEASE_NAME, RELEASES_DIR};
use crate::remote::{SyncCase, SyncOptions, clone_project};

/// The names of a design's releases in the order they became current,
/// the current one marked with `*`.
fn names(repo: &ProjectRepo, file: &Path) -> Vec<String> {
    repo.releases(file)
        .unwrap()
        .into_iter()
        .map(|r| {
            if r.current {
                format!("{}*", r.name)
            } else {
                r.name
            }
        })
        .collect()
}

/// The release a design's content is, by name: the folder's file (`rev`
/// None) or a version's.
fn release_of(repo: &ProjectRepo, file: &Path, rev: Option<&str>) -> Option<String> {
    repo.release_of(file, rev).unwrap().map(|r| r.name)
}

/// A project whose design has versions v1 (d3 20) and v2 (d3 25), their
/// ids oldest first.
fn two_versions(scratch: &Scratch) -> (ProjectRepo, PathBuf, Vec<String>) {
    let (repo, _, part) = project(scratch);
    let v1 = repo
        .commit(std::slice::from_ref(&part), "First", &author())
        .unwrap()
        .commit
        .unwrap();
    let v2 = new_version(&repo, &part, 25.0);
    (repo, part, vec![v1, v2])
}

#[test]
fn a_release_marks_a_version_and_stays_through_saves_and_reopening() {
    let scratch = Scratch::new("release-mark");
    let (repo, part, ids) = two_versions(&scratch);
    let (v1, v2) = (ids[0].clone(), ids[1].clone());
    assert_eq!(names(&repo, &part), Vec::<String>::new());
    assert_eq!(release_of(&repo, &part, None), None);

    // v1 marked while v2 is the working version: R1 offered and taken.
    let marked = repo.mark_release(&part, &v1, None, &author()).unwrap();
    assert!(marked.created);
    assert_eq!(
        (marked.release.name.as_str(), marked.release.number),
        ("R1", 1)
    );
    assert!(marked.release.current);
    assert_eq!(marked.release.id.len(), 12);
    let mark_commit = marked.commit.clone().unwrap();
    // Recorded as a version of its own: the release's file, nothing else.
    let changes = repo.changes(&v2, Some(&mark_commit)).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(
        changes[0].path,
        format!("{RELEASES_DIR}/{}.json", marked.release.id)
    );
    // The design's versions and numbers stay as they were.
    assert_eq!(repo.history(&part).unwrap().len(), 2);
    // The working file is v2's content: no release; v1's content is R1.
    assert_eq!(release_of(&repo, &part, None), None);
    assert_eq!(release_of(&repo, &part, Some(&v1)), Some("R1".to_owned()));
    assert_eq!(release_of(&repo, &part, Some(&v2)), None);

    // v3 saved, the project opened again: v1 is still the current release
    // and its snapshot is read from its version.
    let v3 = new_version(&repo, &part, 30.0);
    drop(repo);
    let repo = ProjectRepo::open(&part).unwrap();
    assert_eq!(names(&repo, &part), ["R1*"]);
    let r1 = repo.releases(&part).unwrap().remove(0);
    assert_eq!((r1.version.as_str(), r1.number), (v1.as_str(), 1));
    assert_eq!(release_of(&repo, &part, None), None, "v3 is in development");
    let snapshot = repo
        .load_version(&r1.version, &part, MockKernel::default())
        .unwrap();
    let parameters = snapshot.parameters();
    assert_eq!(
        parameters.find("d3").and_then(|d3| parameters.value(d3)),
        Some(20.0),
        "Open retrieves v1"
    );
    assert_eq!(
        repo.entry_at(ObjectId::from_hex(v1.as_bytes()).unwrap(), "part.mitcad")
            .unwrap()
            .unwrap()
            .to_string(),
        r1.blob
    );

    // v3 marked: the current release; R1 stays as an earlier one.
    let marked = repo
        .mark_release(&part, &v3, Some("R2"), &author())
        .unwrap();
    assert!(marked.created && marked.release.current);
    assert_eq!(names(&repo, &part), ["R1", "R2*"]);
    assert_eq!(release_of(&repo, &part, None), Some("R2".to_owned()));
    assert_eq!(release_of(&repo, &part, Some(&v1)), Some("R1".to_owned()));
    assert_eq!(repo.history(&part).unwrap().len(), 3);

    // v1 marked again: R1 current again, under its own id and name.
    let again = repo
        .mark_release(&part, &v1, Some("ignored"), &author())
        .unwrap();
    assert!(!again.created);
    assert!(again.commit.is_some());
    assert_eq!(
        (again.release.id.as_str(), again.release.name.as_str()),
        (r1.id.as_str(), "R1")
    );
    assert_eq!(names(&repo, &part), ["R2", "R1*"]);
    // Current already: nothing recorded.
    let head_before = repo.resolve("HEAD").unwrap();
    let same = repo.mark_release(&part, &v1, None, &author()).unwrap();
    assert_eq!((same.created, same.commit), (false, None));
    assert_eq!(repo.resolve("HEAD").unwrap(), head_before);
    if has_git() {
        assert_eq!(git(repo.root(), &["status", "--porcelain"]).unwrap(), "");
    }
}

#[test]
fn a_rename_keeps_the_release_and_designs_have_their_own() {
    let scratch = Scratch::new("release-rename");
    let (repo, part, ids) = two_versions(&scratch);
    let other = repo.root().join("other.mitcad");
    let mut doc = design();
    set_parameter(&mut doc, "d3", 50.0);
    doc.save_file(&other, FileFormat::Auto).unwrap();
    let other_v1 = repo
        .commit(std::slice::from_ref(&other), "Other part", &author())
        .unwrap()
        .commit
        .unwrap();

    // Each design's first release is its own R1.
    repo.mark_release(&part, &ids[0], None, &author()).unwrap();
    let other_r1 = repo
        .mark_release(&other, &other_v1, None, &author())
        .unwrap();
    assert_eq!(other_r1.release.name, "R1");
    assert_eq!(names(&repo, &part), ["R1*"]);
    assert_eq!(names(&repo, &other), ["R1*"]);
    // A version of one design is not the other's.
    let refused = repo.mark_release(&other, &ids[1], None, &author());
    assert!(matches!(refused, Err(VcsError::NotFound(_))), "{refused:?}");
    // The second design's next release leaves the first's current one.
    let mut doc = Document::load_design(&other, MockKernel::default()).unwrap();
    set_parameter(&mut doc, "d3", 55.0);
    doc.save_file(&other, FileFormat::Auto).unwrap();
    let other_v2 = repo
        .commit(std::slice::from_ref(&other), "Other part again", &author())
        .unwrap()
        .commit
        .unwrap();
    repo.mark_release(&other, &other_v2, None, &author())
        .unwrap();
    assert_eq!(names(&repo, &other), ["R1", "R2*"]);
    assert_eq!(names(&repo, &part), ["R1*"]);

    // The design moved within the project: its history follows, and so
    // does its release.
    let folder = repo.root().join("released");
    fs::create_dir_all(&folder).unwrap();
    let moved = folder.join("bracket.mitcad");
    fs::rename(&part, &moved).unwrap();
    repo.commit(&[part.clone(), moved.clone()], "Move part", &author())
        .unwrap();
    let releases = repo.releases(&moved).unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(
        (
            releases[0].name.as_str(),
            releases[0].version.as_str(),
            releases[0].path.as_str()
        ),
        ("R1", ids[0].as_str(), "part.mitcad")
    );
    assert!(releases[0].current);
    assert_eq!(
        release_of(&repo, &moved, Some(&ids[0])),
        Some("R1".to_owned())
    );
    // Its working file is v2's content, no release's.
    assert_eq!(release_of(&repo, &moved, None), None);
}

#[test]
fn a_release_needs_a_versions_content_and_a_name_of_its_own() {
    let scratch = Scratch::new("release-names");
    let (repo, part, ids) = two_versions(&scratch);
    let refused = |rev: &str, name: Option<&str>| {
        repo.mark_release(&part, rev, name, &author())
            .unwrap_err()
            .to_string()
    };
    let long = "x".repeat(MAX_RELEASE_NAME + 1);
    assert!(refused(&ids[0], Some(&long)).contains("at most"));
    assert!(refused(&ids[0], Some("two\nlines")).contains("one line"));
    assert!(refused("abcdef12", None).contains("there is no version"));
    repo.mark_release(&part, &ids[0], Some("Production A"), &author())
        .unwrap();
    assert!(refused(&ids[1], Some("production a")).contains("another release"));
    // The next offered name counts R<n> names only.
    let next = repo.mark_release(&part, &ids[1], None, &author()).unwrap();
    assert_eq!(next.release.name, "R1");

    // A version that deleted the design has nothing to release.
    fs::remove_file(&part).unwrap();
    let deleted = repo
        .commit(std::slice::from_ref(&part), "Delete part", &author())
        .unwrap()
        .commit
        .unwrap();
    // Its history ends with the deletion, under the same path.
    assert!(refused(&deleted, None).contains("deleted the design"));
}

#[test]
fn the_release_commands_answer_in_json_and_text() {
    let scratch = Scratch::new("release-commands");
    let (repo, part, ids) = two_versions(&scratch);
    let path = part.to_string_lossy().into_owned();
    let answer = run(
        &repo,
        json!({"cmd": "mark_release", "path": path, "rev": ids[0], "author": super::remote::AUTHOR}),
    );
    assert_eq!(answer["created"], true, "{answer}");
    assert_eq!(answer["release"]["name"], "R1", "{answer}");
    assert_eq!(answer["path"], "part.mitcad");
    let listed = run(&repo, json!({"cmd": "releases", "path": path}));
    assert_eq!(listed["current"], answer["release"]["id"], "{listed}");
    assert_eq!(listed["releases"].as_array().map(Vec::len), Some(1));
    let of = run(
        &repo,
        json!({"cmd": "release_of", "path": path, "rev": ids[0]}),
    );
    assert_eq!(of["release"]["name"], "R1", "{of}");
    let none = run(&repo, json!({"cmd": "release_of", "path": path}));
    assert_eq!(none["release"], Value::Null, "{none}");
    let text = repo
        .command_text(&json!({"cmd": "releases", "path": path}).to_string())
        .unwrap();
    assert!(
        text.contains(&format!("R1 (v1 {}, current)", &ids[0][..7])),
        "{text}"
    );
}

#[test]
fn a_second_working_copy_sees_the_releases_after_a_sync() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("release-sync");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (a, part_a) = connected(&scratch, &cli, &url);
    let v1 = a.history(&part_a).unwrap()[0].id.clone();
    a.mark_release(&part_a, &v1, None, &author()).unwrap();
    let pushed = a
        .sync(&SyncOptions::default(), Some(&author()), None)
        .unwrap();
    assert_eq!(pushed.case, SyncCase::Push, "{pushed:?}");

    // B, opened from the remote, sees A's release.
    let mut log = Vec::new();
    clone_project(&url, &scratch.join("b"), Some(&cli), None, &mut log).unwrap();
    let b = ProjectRepo::open(&scratch.join("b")).unwrap();
    b.set_git(cli.clone());
    let part_b = b.root().join("part.mitcad");
    assert_eq!(names(&b, &part_b), ["R1*"]);
    assert_eq!(release_of(&b, &part_b, None), Some("R1".to_owned()));

    // B records v2 and pushes it; A meanwhile records v2' and marks it
    // without knowing of B's: the sync replays A's version after B's
    // (another commit id), and its release follows it.
    new_version(&b, &part_b, 40.0);
    assert!(b.push(None).unwrap().pushed);
    let mine = new_version(&a, &part_a, 30.0);
    a.mark_release(&part_a, &mine, None, &author()).unwrap();
    let replayed = a
        .sync(
            &SyncOptions {
                resolutions: [("part.mitcad".to_owned(), crate::remote::Resolution::Mine)]
                    .into_iter()
                    .collect(),
                ..SyncOptions::default()
            },
            Some(&author()),
            None,
        )
        .unwrap();
    assert_eq!(replayed.case, SyncCase::Replay, "{replayed:?}");
    assert_eq!(replayed.error, None, "{replayed:?}");
    let history = a.history(&part_a).unwrap();
    let releases = a.releases(&part_a).unwrap();
    assert_eq!(names(&a, &part_a), ["R1", "R2*"]);
    assert_ne!(
        releases[1].version, mine,
        "the replayed version has another id"
    );
    assert_eq!(releases[1].version, history[0].id);
    assert_eq!(release_of(&a, &part_a, None), Some("R2".to_owned()));

    // B takes it: the same releases, the same current one.
    let taken = b
        .sync(&SyncOptions::default(), Some(&author()), None)
        .unwrap();
    assert_eq!(taken.case, SyncCase::FastForward, "{taken:?}");
    assert_eq!(names(&b, &part_b), ["R1", "R2*"]);
    assert_eq!(
        b.releases(&part_b).unwrap()[1].version,
        a.releases(&part_a).unwrap()[1].version
    );
}
