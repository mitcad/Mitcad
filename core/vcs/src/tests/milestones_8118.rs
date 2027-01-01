// SPDX-License-Identifier: MIT
//! Milestones of designs (mitcad#8118): saved versions named as points to
//! find again, beside the releases and without touching them, the versions
//! or their numbers; renamed and removed; the milestone of the content that
//! a link took; the same milestones in a second working copy after a sync.

use mitcad_model::InsertOptions;

use super::remote::{bare, connected, new_version, system_git};
use super::*;
use crate::milestones::{DesignMilestone, MILESTONES_DIR};
use crate::remote::{SyncCase, SyncOptions, clone_project};

/// A design's milestones as `v<number> <name>`, the oldest version first.
fn listed(repo: &ProjectRepo, file: &Path) -> Vec<String> {
    let line = |m: DesignMilestone| format!("v{} {}", m.number, m.name);
    let all = repo.milestones(file).unwrap();
    all.into_iter().map(line).collect()
}

/// A project whose design has the versions v1 to v4 (d3 20 to 23), their
/// ids oldest first.
fn four_versions(scratch: &Scratch) -> (ProjectRepo, PathBuf, Vec<String>) {
    let (repo, _, part) = project(scratch);
    let first = repo
        .commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    let mut ids = vec![first.commit.unwrap()];
    for d3 in [21.0, 22.0, 23.0] {
        ids.push(new_version(&repo, &part, d3));
    }
    (repo, part, ids)
}

/// The digest that a design beside `part` records when it links it now.
fn link_digest(part: &Path) -> String {
    let mut holder = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: part.parent().map(Path::to_path_buf),
        ..InsertOptions::default()
    };
    holder
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    holder.link_states(part.parent()).remove(0).digest
}

#[test]
fn milestones_name_versions_and_leave_versions_and_releases_alone() {
    let scratch = Scratch::new("milestone-mark");
    let (repo, part, ids) = four_versions(&scratch);
    repo.mark_release(&part, &ids[2], None, &author()).unwrap();
    let history = repo.history(&part).unwrap();
    let releases = repo.releases(&part).unwrap();
    let head = repo.resolve("HEAD").unwrap();

    let marked = repo
        .mark_milestone(
            &part,
            &ids[1],
            " Before fillets ",
            "Holes are final.\r\nWalls are not.",
            &author(),
        )
        .unwrap();
    assert_eq!(marked.milestone.name, "Before fillets");
    assert_eq!(marked.milestone.note, "Holes are final.\nWalls are not.");
    assert_eq!(marked.milestone.version, ids[1]);
    // Recorded as a version of its own that holds its file alone.
    let commit = marked.commit.unwrap();
    let changes = repo.changes(&head, Some(&commit)).unwrap();
    let id = marked.milestone.id;
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].path, format!("{MILESTONES_DIR}/{id}.json"));
    repo.mark_milestone(&part, &ids[3], "As tested", "", &author())
        .unwrap();
    assert_eq!(listed(&repo, &part), ["v2 Before fillets", "v4 As tested"]);
    let of = |rev: Option<&str>| repo.milestone_of(&part, rev).unwrap().map(|m| m.name);
    assert_eq!(of(None).as_deref(), Some("As tested"));
    assert_eq!(of(Some(&ids[1])).as_deref(), Some("Before fillets"));
    assert_eq!(of(Some(&ids[2])), None);

    // Refused: nothing is written.
    let refused = |rev: &str, name: &str| {
        let error = repo.mark_milestone(&part, rev, name, "", &author());
        error.unwrap_err().to_string()
    };
    assert!(refused(&ids[0], "as TESTED").contains("another milestone"));
    assert!(refused(&ids[1], "Again").contains("“Before fillets” already"));
    assert!(refused(&ids[0], " ").contains("needs a name"));
    assert_eq!(repo.milestone_records().unwrap().len(), 2);

    // Renamed, in the letters' case alone too; the same name is no version.
    let renamed = repo
        .rename_milestone(&part, &id, "before Fillets", &author())
        .unwrap();
    assert!(renamed.commit.is_some());
    assert_eq!(renamed.milestone.note, "Holes are final.\nWalls are not.");
    let same = repo.rename_milestone(&part, &id, "before Fillets", &author());
    assert_eq!(same.unwrap().commit, None);
    assert_eq!(listed(&repo, &part), ["v2 before Fillets", "v4 As tested"]);
    let removed = repo.remove_milestone(&part, &id, &author()).unwrap();
    assert!(removed.commit.is_some());
    assert_eq!(listed(&repo, &part), ["v4 As tested"]);
    let gone = repo.remove_milestone(&part, &id, &author());
    assert!(matches!(gone, Err(VcsError::NotFound(_))), "{gone:?}");

    assert_eq!(repo.history(&part).unwrap(), history);
    assert_eq!(repo.releases(&part).unwrap(), releases);
    assert_eq!(repo.release_of(&part, None).unwrap(), None);
    if has_git() {
        assert_eq!(git(repo.root(), &["status", "--porcelain"]).unwrap(), "");
    }
}

#[test]
fn a_link_shows_the_milestone_it_took_after_the_file_moved_on() {
    let scratch = Scratch::new("milestone-link");
    let (repo, part, ids) = four_versions(&scratch);
    repo.mark_milestone(&part, &ids[3], "As tested", "", &author())
        .unwrap();
    let taken = link_digest(&part);
    let of = |digest: &str| {
        let found = repo.milestone_of_link(&part, digest).unwrap();
        found.map(|m| m.name)
    };
    assert_eq!(of(&taken).as_deref(), Some("As tested"));
    // Saved again: the link still has the milestone, one made now has none.
    new_version(&repo, &part, 40.0);
    assert_eq!(of(&taken).as_deref(), Some("As tested"));
    assert_eq!(of(&link_digest(&part)), None);
    // The milestone's version restored is its content again.
    repo.restore(&part, &ids[3], None, &author()).unwrap();
    assert_eq!(of(&link_digest(&part)).as_deref(), Some("As tested"));
}

#[test]
fn a_milestone_that_cannot_be_recorded_leaves_the_folder_as_it_was() {
    let scratch = Scratch::new("milestone-refused");
    let (repo, part, ids) = four_versions(&scratch);
    let marked = repo
        .mark_milestone(&part, &ids[0], "First", "", &author())
        .unwrap();
    let file = repo
        .root()
        .join(format!("{MILESTONES_DIR}/{}.json", marked.milestone.id));
    let before = fs::read(&file).unwrap();
    // Another program holds the repository's index.
    let lock = repo.root().join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    let id = &marked.milestone.id;
    assert!(
        repo.rename_milestone(&part, id, "Other", &author())
            .is_err()
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(repo.remove_milestone(&part, id, &author()).is_err());
    assert_eq!(fs::read(&file).unwrap(), before);
    let second = repo.mark_milestone(&part, &ids[1], "Second", "", &author());
    assert!(second.is_err());
    let left = fs::read_dir(file.parent().unwrap()).unwrap().count();
    assert_eq!(left, 1);
    fs::remove_file(&lock).unwrap();
    assert_eq!(listed(&repo, &part), ["v1 First"]);
}

#[test]
fn milestones_of_two_working_copies_meet_in_a_sync_without_a_conflict() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("milestone-sync");
    let url = bare(&scratch, "remote.git").to_string_lossy().into_owned();
    let (a, part_a) = connected(&scratch, &cli, &url);
    let v1 = a.history(&part_a).unwrap()[0].id.clone();
    let v2 = new_version(&a, &part_a, 30.0);
    let sync = |repo: &ProjectRepo| {
        let done = repo
            .sync(&SyncOptions::default(), Some(&author()), None)
            .unwrap();
        assert_eq!(done.error, None, "{done:?}");
        done.case
    };
    assert_eq!(sync(&a), SyncCase::Push);
    let mut log = Vec::new();
    clone_project(&url, &scratch.join("b"), Some(&cli), None, &mut log).unwrap();
    let b = ProjectRepo::open(&scratch.join("b")).unwrap();
    b.set_git(cli.clone());
    let part_b = b.root().join("part.mitcad");

    // Both mark meanwhile.
    a.mark_milestone(&part_a, &v1, "Before fillets", "", &author())
        .unwrap();
    b.mark_milestone(&part_b, &v2, "As tested", "", &author())
        .unwrap();
    assert_eq!(sync(&a), SyncCase::Push);
    assert_eq!(sync(&b), SyncCase::Replay);
    assert_eq!(sync(&a), SyncCase::FastForward);
    for (repo, part) in [(&a, &part_a), (&b, &part_b)] {
        assert_eq!(listed(repo, part), ["v1 Before fillets", "v2 As tested"]);
    }
}
