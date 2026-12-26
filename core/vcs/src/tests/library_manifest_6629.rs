// SPDX-License-Identifier: MIT
//! A library version's manifest is read once in the process (mitcad#6629):
//! for the parts of a design, the part picker's pictures and the
//! comparison of two versions; an updated library gives its new one, one
//! with problems is refused with the same words every time, and the folder
//! of a library being made is read each time. Nothing goes over the
//! network; without git these tests are skipped.

use std::sync::{Arc, Barrier};

use serde_json::{Value, json};

use super::remote::{slashes, system_git, tip};
use super::*;
use crate::library::kept::{KeptManifests, MOST_KEPT};
use crate::library::{LibraryCache, LibraryRepo, LibraryResolver, RepoKind, api};
use crate::remote::GitCli;
use mitcad_model::{LibraryRequest, LinkResolver};

const PARTS: usize = 20;

fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

/// The manifests this test has read from repositories.
fn reads() -> usize {
    KeptManifests::shared().reads()
}

/// A picture of part `n` in the version `mark`.
fn picture(n: usize, mark: &str) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n ".to_vec();
    data.extend(format!("{n} {mark}").bytes());
    data
}

/// The folder of the library `id`: [`PARTS`] parts with a picture each,
/// `length` long, in the library format `version`.
fn write_library(dir: &Path, id: &str, length: &str, version: u32) {
    fs::create_dir_all(dir.join("parts")).unwrap();
    let components: Vec<Value> = (0..PARTS)
        .map(|n| {
            json!({"id": format!("part-{n}"), "path": format!("parts/{n}.mitcad"),
                   "name": format!("Part {n} of {length}"), "preview": format!("parts/{n}.png")})
        })
        .collect();
    let manifest = json!({"format": "mitcad-library", "version": version, "id": id,
        "name": "Test parts", "license": "MIT", "components": components});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join(".gitattributes"), "* -text\n").unwrap();
    let mut doc = Document::new(MockKernel::default());
    let parameter = json!({"cmd": "add_parameter", "name": "L", "expression": length});
    doc.command(&parameter.to_string()).unwrap();
    let text = doc.to_json();
    for n in 0..PARTS {
        fs::write(dir.join(format!("parts/{n}.mitcad")), &text).unwrap();
        fs::write(dir.join(format!("parts/{n}.png")), picture(n, length)).unwrap();
    }
}

/// Records the folder as a version; its commit.
fn record(dir: &Path, message: &str) -> String {
    if !dir.join(".git").exists() {
        git(dir, &["init", "-q"]).unwrap();
    }
    git(dir, &["add", "-A"]).unwrap();
    git(dir, &["commit", "-q", "--allow-empty", "-m", message]).unwrap();
    tip(dir, "HEAD")
}

#[test]
fn a_version_is_read_once_for_all_its_parts_and_pictures() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-manifest");
    let cache = LibraryCache::new(scratch.join("cache"));
    let resolver = LibraryResolver::new(cache.clone());
    let dir = scratch.join("parts");
    let url = slashes(&dir);
    let fetch = || {
        let fetched = library_command(
            &cache,
            Some(&cli),
            json!({"cmd": "library_fetch", "url": url}),
        );
        assert_eq!(fetched["error"], Value::Null, "{fetched}");
        assert_eq!(fetched["problems"]["errors"], json!([]), "{fetched}");
    };
    // As a design with the parts is opened: each found and read by itself.
    let open_parts = |rev: &str, length: &str| {
        for n in 0..PARTS {
            let source = resolver
                .library_source(&LibraryRequest {
                    library: "test-manifest".to_owned(),
                    url: url.clone(),
                    rev: rev.to_owned(),
                    component: format!("part-{n}"),
                })
                .unwrap();
            assert_eq!(source.rev, rev);
            assert_eq!(source.name, format!("Part {n} of {length}"));
            assert!(source.text.contains(length), "{}", source.text);
        }
    };
    // As the part picker's tiles ask, at the newest version: by the
    // library's address, and by its id alone.
    let show_pictures = |length: &str| {
        for n in 0..PARTS {
            for by in [json!({"url": url}), json!({"id": "test-manifest"})] {
                let mut command = by;
                command["cmd"] = json!("library_preview");
                command["component"] = json!(format!("part-{n}"));
                let shown = library_command(&cache, None, command);
                assert_eq!(
                    mitcad_model::library::decode_base64(shown["png"].as_str().unwrap()).unwrap(),
                    picture(n, length)
                );
            }
        }
    };

    write_library(&dir, "test-manifest", "16 mm", 1);
    let first = record(&dir, "16 mm");
    let before = reads();
    fetch();
    open_parts(&first, "16 mm");
    assert_eq!(reads() - before, 1, "20 parts of one version");
    show_pictures("16 mm");
    assert_eq!(reads() - before, 1, "20 pictures of one version");

    // The updated library is another commit: read once, its parts new.
    write_library(&dir, "test-manifest", "18 mm", 1);
    let second = record(&dir, "18 mm");
    fetch();
    show_pictures("18 mm");
    open_parts(&second, "18 mm");
    assert_eq!(reads() - before, 2, "the new version");
    // A design made with the version before still has its parts, and the
    // two versions are compared, from what was read.
    open_parts(&first, "16 mm");
    let parts: Vec<Value> = (0..PARTS)
        .map(|n| json!({"component": format!("part-{n}"), "config": null}))
        .collect();
    let diff = library_command(
        &cache,
        None,
        json!({"cmd": "library_diff", "id": "test-manifest", "url": url,
               "from": first, "to": second, "parts": parts}),
    );
    let compared = diff["parts"].as_array().unwrap();
    assert_eq!(compared.len(), PARTS, "{diff}");
    assert!(compared.iter().all(|p| p["changed"] == true), "{diff}");
    assert_eq!(reads() - before, 2, "both versions were read before");
}

#[test]
fn a_manifest_with_problems_is_refused_with_the_same_words() {
    if !has_git() {
        return;
    }
    let scratch = Scratch::new("library-manifest-problems");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    let folder_errors = || {
        library_command(&cache, None, json!({"cmd": "library_check", "dir": dir}))["errors"]
            .to_string()
    };
    const WORDS: &str = "version 2 of the library format is not one this MitCad reads (1)";

    write_library(&dir, "test-problems", "16 mm", 2);
    let commit = record(&dir, "Another format");
    let repo = LibraryRepo::open(&dir).unwrap();
    let id = repo.resolve(&commit).unwrap();
    let before = reads();
    for n in 0..3 {
        let error = repo.source(id, &format!("part-{n}"), "").unwrap_err();
        assert_eq!(
            error,
            VcsError::File(format!(
                "the library's manifest at {}: {WORDS}",
                &commit[..7]
            ))
        );
    }
    assert_eq!(reads() - before, 1);

    // The folder itself is never kept: mended, it is so at once, while the
    // version recorded stays as it is until the next one.
    assert!(folder_errors().contains(WORDS), "{}", folder_errors());
    write_library(&dir, "test-problems", "16 mm", 1);
    assert!(!folder_errors().contains(WORDS), "{}", folder_errors());
    assert!(repo.source(id, "part-0", "").is_err());
    assert_eq!(reads() - before, 1);
    let mended = repo.resolve(&record(&dir, "Mended")).unwrap();
    assert!(repo.source(mended, "part-0", "").is_ok());
    assert_eq!(reads() - before, 2);

    // One that is no JSON, and a version without a manifest.
    fs::write(dir.join("mitcad-library.json"), "{").unwrap();
    let broken = repo.resolve(&record(&dir, "Broken")).unwrap();
    let error = repo.manifest(broken).unwrap_err();
    assert!(matches!(error, VcsError::File(_)), "{error}");
    assert_eq!(repo.manifest(broken).unwrap_err(), error);
    assert_eq!(reads() - before, 3);
    git(&dir, &["rm", "-q", "--cached", "mitcad-library.json"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "No library"]).unwrap();
    let none = repo.resolve(&tip(&dir, "HEAD")).unwrap();
    let error = repo.manifest(none).unwrap_err();
    assert!(matches!(error, VcsError::NotFound(_)), "{error}");
    assert_eq!(repo.manifest(none).unwrap_err(), error);
    assert_eq!(repo.kind(none), RepoKind::Unknown);
    assert_eq!(repo.kind(mended), RepoKind::Library);
    assert_eq!(reads() - before, 3);
}

#[test]
fn a_few_versions_are_kept_and_threads_share_one_read() {
    if !has_git() {
        return;
    }
    let scratch = Scratch::new("library-manifest-kept");
    let dir = scratch.join("parts");
    write_library(&dir, "test-kept", "16 mm", 1);
    let commits: Vec<String> = (0..=MOST_KEPT)
        .map(|n| record(&dir, &format!("Version {n}")))
        .collect();
    let kept = KeptManifests::new();
    let repo = LibraryRepo::open(&dir).unwrap();
    let read = |n: usize| {
        kept.read(&repo, repo.resolve(&commits[n]).unwrap())
            .unwrap()
    };

    for n in 0..MOST_KEPT {
        read(n);
    }
    assert_eq!(kept.reads(), MOST_KEPT);
    // The first is asked for again, so the second makes room for the next.
    read(0);
    read(MOST_KEPT);
    assert_eq!(kept.reads(), MOST_KEPT + 1);
    read(0);
    assert_eq!(kept.reads(), MOST_KEPT + 1);
    read(1);
    assert_eq!(kept.reads(), MOST_KEPT + 2);

    let kept = KeptManifests::new();
    let start = Barrier::new(4);
    let manifests: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let repo = LibraryRepo::open(&dir).unwrap();
                    let commit = repo.resolve(&commits[0]).unwrap();
                    start.wait();
                    kept.read(&repo, commit).unwrap()
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(kept.reads(), 1);
    assert!(manifests.iter().all(|m| Arc::ptr_eq(m, &manifests[0])));
}
