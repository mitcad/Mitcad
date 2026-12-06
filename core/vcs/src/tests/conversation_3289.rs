// SPDX-License-Identifier: MIT
//! A chat conversation saved with a single-file design (mitcad#3289) never
//! enters the version history: recording leaves it out of the version and
//! of the project's copy of the file, the file it was copied from keeps
//! its own, and versions that hold one (recorded by git itself, as an
//! earlier MitCad could) are not sent: not by a push, a sync nor when a
//! remote is connected (Project Settings' Share). Before the project's
//! file is written without it, the conversation is kept in a single-file
//! copy outside the project (mitcad#3472: a folder of designs made a
//! project); without such a copy the project's file keeps it.

use serde_json::{Value, json};

use mitcad_model::file::conversation;

use super::remote::{AUTHOR, bare, error_class, run, system_git, tip};
use super::*;
use crate::remote::ErrorClass;

fn snapshot() -> Value {
    json!({"format": conversation::FORMAT, "version": 1, "saved": "2026-12-04T12:30:00Z",
           "entries": [{"v": 1, "role": "user", "time": "2026-12-04T12:00:00Z",
                        "agent": "claude", "text": "a 30 mm box with a 2 mm fillet"}]})
}

/// A single-file design with a saved conversation outside the project.
fn chat_design(scratch: &Scratch) -> PathBuf {
    let outside = scratch.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let file = outside.join("chat.mitcad");
    let doc = design();
    doc.set_design_conversation(Some(snapshot())).unwrap();
    doc.save_file(&file, FileFormat::Single).unwrap();
    assert!(conversation::has_conversation(
        &fs::read_to_string(&file).unwrap()
    ));
    file
}

#[test]
fn recording_a_copied_design_leaves_its_conversation_out() {
    let scratch = Scratch::new("conversation-record");
    let (repo, _, part) = project(&scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    let original = chat_design(&scratch);
    let before = fs::read(&original).unwrap();
    let copied = repo.root().join("copied.mitcad");
    fs::copy(&original, &copied).unwrap();

    let outcome = repo
        .commit(std::slice::from_ref(&copied), "", &author())
        .unwrap();
    assert!(outcome.commit.is_some(), "{outcome:?}");
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("chat conversation")),
        "{outcome:?}"
    );
    let recorded = String::from_utf8(repo.read("HEAD", &copied).unwrap()).unwrap();
    assert!(!conversation::has_conversation(&recorded));
    assert!(!recorded.contains("a 30 mm box"));
    // The project's file matches the version: nothing left to record.
    assert_eq!(fs::read_to_string(&copied).unwrap(), recorded);
    let again = repo
        .commit(std::slice::from_ref(&copied), "", &author())
        .unwrap();
    assert_eq!(again.commit, None, "{again:?}");
    // It opens, without a conversation; the file it was copied from keeps
    // its own and opens with it.
    let opened = Document::load_design(&copied, MockKernel::default()).unwrap();
    assert_eq!(opened.design_conversation(), None);
    assert_eq!(fs::read(&original).unwrap(), before);
    let local = Document::load_design(&original, MockKernel::default()).unwrap();
    assert_eq!(local.design_conversation(), Some(snapshot()));
    if has_git() {
        let status = git(
            repo.root(),
            &["status", "--porcelain", "--", "copied.mitcad"],
        )
        .unwrap();
        assert_eq!(status.trim(), "", "{status}");
    }
}

/// A design file with its conversation recorded by git itself, as an
/// earlier MitCad would have recorded a copied one; HEAD afterwards.
fn recorded_by_git(scratch: &Scratch, repo: &ProjectRepo) -> String {
    let original = chat_design(scratch);
    fs::copy(&original, repo.root().join("copied.mitcad")).unwrap();
    git(repo.root(), &["add", "copied.mitcad"]).unwrap();
    git(repo.root(), &["commit", "-q", "-m", "Copied"]).unwrap();
    tip(repo.root(), "HEAD")
}

#[test]
fn sharing_versions_that_hold_a_conversation_sends_nothing() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("conversation-share");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (repo, _, part) = project(&scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    repo.set_git(cli.clone());
    let head = recorded_by_git(&scratch, &repo);

    // Share (connect with a push): the remote is set, nothing is sent.
    let answer = run(
        &repo,
        json!({"cmd": "connect", "url": url, "author": AUTHOR}),
    );
    assert_eq!(error_class(&answer), "unsupported", "{answer}");
    let message = answer["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("chat conversation"), "{answer}");
    assert!(!message.contains("copied.mitcad"), "{answer}");
    assert!(
        answer["error"]["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("copied.mitcad")
    );
    assert_eq!(git(&remote, &["branch", "--list"]).unwrap().trim(), "");
    assert_eq!(tip(repo.root(), "HEAD"), head);
}

#[test]
fn pushing_or_syncing_versions_that_hold_a_conversation_sends_nothing() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("conversation-push");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (repo, _) = super::remote::connected(&scratch, &cli, &url);
    let sent = tip(&remote, "refs/heads/main");
    let head = recorded_by_git(&scratch, &repo);

    match repo.push(None) {
        Err(VcsError::Remote(error)) => {
            assert_eq!(error.class, ErrorClass::Unsupported);
            assert!(error.message.contains("chat conversation"), "{error:?}");
            assert!(error.detail.contains("copied.mitcad"), "{error:?}");
        }
        other => panic!("sent: {other:?}"),
    }
    let pushed = run(&repo, json!({"cmd": "push"}));
    assert_eq!(error_class(&pushed), "unsupported", "{pushed}");
    let synced = run(&repo, json!({"cmd": "sync", "author": AUTHOR}));
    assert!(
        synced["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("chat conversation"),
        "{synced}"
    );
    // The remote as it was; the project's versions and file too.
    assert_eq!(tip(&remote, "refs/heads/main"), sent);
    assert_eq!(tip(repo.root(), "HEAD"), head);
    assert!(conversation::has_conversation(
        &fs::read_to_string(repo.root().join("copied.mitcad")).unwrap()
    ));
}

#[test]
fn versions_recorded_by_mitcad_are_sent_without_it() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("conversation-send");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (repo, _, part) = project(&scratch);
    // Copied in before the first version, then recorded by MitCad.
    let original = chat_design(&scratch);
    let copied = repo.root().join("copied.mitcad");
    fs::copy(&original, &copied).unwrap();
    repo.commit(&[part.clone(), copied.clone()], "First", &author())
        .unwrap();
    repo.set_git(cli.clone());
    let answer = run(
        &repo,
        json!({"cmd": "connect", "url": url, "author": AUTHOR}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(answer["push"]["pushed"], true, "{answer}");
    // Copied in again as another design and sent at once: the remote's
    // whole history is free of it.
    let second = repo.root().join("second.mitcad");
    fs::copy(&original, &second).unwrap();
    let recorded = repo
        .commit(std::slice::from_ref(&second), "Again", &author())
        .unwrap();
    assert!(recorded.commit.is_some(), "{recorded:?}");
    let pushed = repo.push(None).unwrap();
    assert!(pushed.pushed);
    let log = git(&remote, &["log", "--format=%H", "refs/heads/main"]).unwrap();
    for commit in log.lines() {
        let files = git(&remote, &["ls-tree", "-r", "--name-only", commit]).unwrap();
        for file in files.lines().filter(|file| file.ends_with(".mitcad")) {
            let text = git(&remote, &["show", &format!("{commit}:{file}")]).unwrap();
            assert!(!conversation::has_conversation(&text), "{commit}:{file}");
        }
    }
    // The original keeps its conversation.
    let local = Document::load_design(&original, MockKernel::default()).unwrap();
    assert_eq!(local.design_conversation(), Some(snapshot()));
}

/// mitcad#3472: a folder with a single-file design that holds a saved
/// conversation made a project (New Project with the folder's designs):
/// the first version and the project's file hold no conversation, and it
/// is kept in a single-file copy outside the project, which a warning
/// names and which opens with the chat and the design.
#[test]
fn a_folder_made_a_project_keeps_a_designs_conversation_outside_it() {
    use crate::projects::{Context, CreateOptions, create_project};

    let scratch = Scratch::new("conversation-folder");
    let folder = scratch.join("folder");
    fs::create_dir_all(folder.join("parts")).unwrap();
    let file = folder.join("parts").join("chat.mitcad");
    let doc = design();
    doc.set_design_conversation(Some(snapshot())).unwrap();
    doc.save_file(&file, FileFormat::Single).unwrap();
    assert!(conversation::has_conversation(
        &fs::read_to_string(&file).unwrap()
    ));

    let options = CreateOptions {
        author: author(),
        design: None,
        include_designs: true,
        url: None,
        push: false,
        shared: None,
        local: None,
    };
    let mut log = Vec::new();
    let created = create_project(&folder, &options, &Context::default(), None, &mut log).unwrap();
    assert!(
        created.files.contains(&"parts/chat.mitcad".to_owned()),
        "{created:?}"
    );
    let kept = scratch.join("chat with conversation.mitcad");
    assert!(
        created
            .warnings
            .iter()
            .any(|warning| warning.contains("chat conversation")
                && warning.contains(&kept.display().to_string())),
        "{created:?}"
    );

    // The version and the project's file hold none.
    let repo = ProjectRepo::open(&folder).unwrap();
    let recorded = String::from_utf8(repo.read("HEAD", &file).unwrap()).unwrap();
    assert!(!conversation::has_conversation(&recorded));
    assert!(!recorded.contains("a 30 mm box"));
    assert_eq!(fs::read_to_string(&file).unwrap(), recorded);
    if has_git() {
        let status = git(repo.root(), &["status", "--porcelain"]).unwrap();
        assert_eq!(status.trim(), "", "{status}");
    }

    // The kept copy is in no project and opens with its chat, a design
    // that stands on its own (its bodies inside).
    assert!(mitcad_model::Project::find(&kept).is_none());
    let text = fs::read_to_string(&kept).unwrap();
    assert!(
        mitcad_model::file::brep_references(&text)
            .unwrap()
            .is_empty()
    );
    let mut opened = Document::load_design(&kept, MockKernel::default()).unwrap();
    assert_eq!(opened.design_conversation(), Some(snapshot()));
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );
    let mut original = Document::load_design(&file, MockKernel::default()).unwrap();
    assert_eq!(bodies(&mut opened), bodies(&mut original));

    // Recorded again: nothing changed, and no other copy.
    let again = repo
        .commit(std::slice::from_ref(&file), "", &author())
        .unwrap();
    assert_eq!(again.commit, None, "{again:?}");
    assert!(!scratch.join("chat with conversation 2.mitcad").exists());
}

/// mitcad#3472: a design file with a saved conversation in a project whose
/// conversation cannot be kept outside the project (the folder that holds
/// the project cannot be written) is recorded without it, while the
/// project's file keeps it: nothing is lost.
#[cfg(unix)]
#[test]
fn without_a_kept_copy_the_projects_file_keeps_the_conversation() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("conversation-unkept");
    let holder = scratch.join("holder");
    fs::create_dir_all(&holder).unwrap();
    let (repo, _) = ProjectRepo::init(&holder.join("project"), Some(&author())).unwrap();
    let original = chat_design(&scratch);
    let copied = repo.root().join("copied.mitcad");
    fs::copy(&original, &copied).unwrap();
    let before = fs::read(&copied).unwrap();
    fs::set_permissions(&holder, fs::Permissions::from_mode(0o555)).unwrap();
    // Root ignores the permission: then there is nothing to check.
    let writable = fs::write(holder.join("probe"), "").is_ok();
    let outcome = repo.commit(std::slice::from_ref(&copied), "", &author());
    fs::set_permissions(&holder, fs::Permissions::from_mode(0o755)).unwrap();
    if writable {
        return;
    }
    let outcome = outcome.unwrap();
    assert!(outcome.commit.is_some(), "{outcome:?}");
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("the project's file keeps it")),
        "{outcome:?}"
    );
    let recorded = String::from_utf8(repo.read("HEAD", &copied).unwrap()).unwrap();
    assert!(!conversation::has_conversation(&recorded));
    assert_eq!(fs::read(&copied).unwrap(), before);
}

/// mitcad#3620: a version restored over a design file that holds a saved
/// conversation (a single-file design copied over it, not recorded) keeps
/// the conversation in a single-file copy outside the project first, which
/// a warning names: the file is then the restored version, without it, and
/// the copy opens with the chat.
#[test]
fn restoring_over_a_design_with_a_conversation_keeps_it_outside() {
    let scratch = Scratch::new("conversation-restore");
    let (repo, _, part) = project(&scratch);
    let first = repo
        .commit(std::slice::from_ref(&part), "First", &author())
        .unwrap()
        .commit
        .unwrap();
    let original = chat_design(&scratch);
    fs::copy(&original, &part).unwrap();

    let outcome = repo.restore(&part, &first, None, &author()).unwrap();
    let kept = scratch.join("part with conversation.mitcad");
    assert!(
        outcome.warnings.iter().any(|warning| warning
            .contains("the restored version leaves it out")
            && warning.contains(&kept.display().to_string())),
        "{outcome:?}"
    );
    assert_eq!(fs::read(&part).unwrap(), repo.read(&first, &part).unwrap());
    let head = String::from_utf8(repo.read("HEAD", &part).unwrap()).unwrap();
    assert!(!conversation::has_conversation(&head));
    assert!(mitcad_model::Project::find(&kept).is_none());
    let opened = Document::load_design(&kept, MockKernel::default()).unwrap();
    assert_eq!(opened.design_conversation(), Some(snapshot()));

    // Restored again over a file that holds none: no other copy.
    let again = repo.restore(&part, &first, None, &author()).unwrap();
    assert!(
        !again
            .warnings
            .iter()
            .any(|warning| warning.contains("chat conversation")),
        "{again:?}"
    );
    assert!(!scratch.join("part with conversation 2.mitcad").exists());
}

/// mitcad#3620: where the conversation of the design file a version would
/// be restored over cannot be kept outside the project (the folder that
/// holds the project cannot be written), nothing is restored: the error
/// says why, and the file keeps its conversation.
#[cfg(unix)]
#[test]
fn a_restore_that_cannot_keep_the_conversation_restores_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("conversation-restore-unkept");
    let holder = scratch.join("holder");
    fs::create_dir_all(&holder).unwrap();
    let (repo, _) = ProjectRepo::init(&holder.join("project"), Some(&author())).unwrap();
    let part = repo.root().join("part.mitcad");
    design().save_file(&part, FileFormat::Auto).unwrap();
    let first = repo
        .commit(std::slice::from_ref(&part), "First", &author())
        .unwrap()
        .commit
        .unwrap();
    let original = chat_design(&scratch);
    fs::copy(&original, &part).unwrap();
    let before = fs::read(&part).unwrap();
    fs::set_permissions(&holder, fs::Permissions::from_mode(0o555)).unwrap();
    // Root ignores the permission: then there is nothing to check.
    let writable = fs::write(holder.join("probe"), "").is_ok();
    let restored = repo.restore(&part, &first, None, &author());
    fs::set_permissions(&holder, fs::Permissions::from_mode(0o755)).unwrap();
    if writable {
        return;
    }
    let error = restored.expect_err("nothing restored").to_string();
    assert!(
        error.contains("could not be kept in a copy outside the project"),
        "{error}"
    );
    assert_eq!(fs::read(&part).unwrap(), before);
}
