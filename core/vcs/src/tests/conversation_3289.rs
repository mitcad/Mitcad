// SPDX-License-Identifier: MIT
//! A chat conversation saved with a single-file design (mitcad#3289) never
//! enters the version history: recording leaves it out of the version and
//! of the project's copy of the file, the file it was copied from keeps
//! its own, and versions that hold one (recorded by git itself, as an
//! earlier MitCad could) are not sent: not by a push, a sync nor when a
//! remote is connected (Project Settings' Share).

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
