// SPDX-License-Identifier: MIT
//! Remote repositories (P12 remote) against repositories in temporary
//! folders: a bare repository (`git init --bare`) as the remote, projects
//! connected to it and opened from it, and an SSH path through a fake `ssh`
//! (a script that runs git's command on this computer). Nothing goes over
//! the network. Without the system's git these tests are skipped.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::remote::cli::{locate, locate_in, progress_of};
use crate::remote::{
    CONFIGURE_MESSAGE, Control, ErrorClass, GitCli, GitVersion, check_url, classify, clone_project,
    git_info, redact,
};

pub(super) const AUTHOR: &str = "Mitcad Test <test@example.invalid>";

/// The system's git for the remote work, or None (the test is skipped).
pub(super) fn system_git() -> Option<GitCli> {
    if !has_git() {
        return None;
    }
    // A proxy of the environment must not catch connections to this
    // computer.
    Some(
        GitCli::find()
            .ok()?
            .with_env("NO_PROXY", "127.0.0.1,localhost")
            .with_env("no_proxy", "127.0.0.1,localhost"),
    )
}

/// A bare repository `name` in the scratch folder: an empty remote.
pub(super) fn bare(scratch: &Scratch, name: &str) -> PathBuf {
    git(&scratch.0, &["init", "-q", "--bare", name]).unwrap();
    scratch.join(name)
}

/// A path with forward slashes, for the shell of git (also on Windows).
pub(super) fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs a JSON command, which must not fail as a command.
pub(super) fn run(repo: &ProjectRepo, command: Value) -> Value {
    serde_json::from_str(&repo.command(&command.to_string()).unwrap()).unwrap()
}

/// The class of a remote failure.
fn class_of<T: std::fmt::Debug>(result: Result<T, VcsError>) -> ErrorClass {
    match result {
        Err(VcsError::Remote(error)) => error.class,
        other => panic!("not a remote failure: {other:?}"),
    }
}

/// The class of a JSON answer's error.
pub(super) fn error_class(answer: &Value) -> &str {
    answer["error"]["class"].as_str().unwrap_or("none")
}

/// A project with its design recorded as a first version, connected to the
/// empty remote `url` and pushed.
pub(super) fn connected(scratch: &Scratch, cli: &GitCli, url: &str) -> (ProjectRepo, PathBuf) {
    let (repo, _, part) = project(scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    repo.set_git(cli.clone());
    let answer = run(
        &repo,
        json!({"cmd": "connect", "url": url, "author": AUTHOR}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(answer["push"]["pushed"], true, "{answer}");
    (repo, part)
}

/// Changes `d3` of the design file `part` and records it.
pub(super) fn new_version(repo: &ProjectRepo, part: &Path, d3: f64) -> String {
    let mut doc = Document::load_design(part, MockKernel::default()).unwrap();
    set_parameter(&mut doc, "d3", d3);
    doc.save_file(part, FileFormat::Auto).unwrap();
    repo.commit(&[part.to_path_buf()], &format!("d3 = {d3} mm"), &author())
        .unwrap()
        .commit
        .unwrap()
}

/// The commit of a branch of a repository, by the system's git.
pub(super) fn tip(repository: &Path, reference: &str) -> String {
    git(repository, &["rev-parse", reference])
        .unwrap()
        .trim()
        .to_owned()
}

/// A fake `ssh` for git (`GIT_SSH_COMMAND`): runs the command git gives it
/// (`git-upload-pack 'remote.git'`) in the scratch folder, or fails as a
/// server would (`denied`, `hostkey`) or hangs (`hang`, which says so
/// first: [`cancel_once_ssh_hangs`]).
pub(super) fn fake_ssh(scratch: &Scratch, cli: &GitCli, mode: &str) -> GitCli {
    let script = scratch.join("fake-ssh.sh");
    fs::write(
        &script,
        "for last; do :; done\n\
         case \"$FAKE_SSH_MODE\" in\n\
         denied) echo 'git@test: Permission denied (publickey).' >&2; exit 255 ;;\n\
         hostkey) echo 'Host key verification failed.' >&2; exit 255 ;;\n\
         hang) : > \"$FAKE_SSH_ROOT/ssh-hangs\"; sleep 10; exit 255 ;;\n\
         esac\n\
         cd \"$FAKE_SSH_ROOT\" || exit 1\n\
         command=$(printf '%s' \"$last\" | sed \"s#'/#'#\")\n\
         eval \"git ${command#git-}\"\n",
    )
    .unwrap();
    cli.clone()
        .with_env("GIT_SSH_COMMAND", format!("sh \"{}\"", slashes(&script)))
        .with_env("GIT_SSH_VARIANT", "ssh")
        .with_env("FAKE_SSH_ROOT", slashes(&scratch.0))
        .with_env("FAKE_SSH_MODE", mode)
}

/// Cancels `control` once the ssh of [`fake_ssh`]'s `hang` hangs, so that
/// a git that runs is what the cancel stops.
pub(super) fn cancel_once_ssh_hangs(scratch: &Scratch, control: &Control) {
    let hangs = scratch.join("ssh-hangs");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !hangs.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    control.cancel();
    assert!(hangs.exists(), "git never started the ssh");
}

#[test]
fn urls_with_credentials_or_programs_are_refused() {
    for bad in [
        "",
        "https://user:s3cret@example.com/team/part.git",
        "https://ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/team/part.git",
        "http://user%3As3cret@example.com/part.git",
        "ssh://git:s3cret@example.com/part.git",
        "ext::sh -c touch% marker",
        "fd::3",
        "git://example.com/part.git",
        "ftp://example.com/part.git",
        "--upload-pack=touch marker",
        "https://example.com/part.git\nother",
    ] {
        match check_url(bad) {
            Err(error) => {
                assert_eq!(error.class, ErrorClass::InvalidUrl, "{bad}");
                assert!(!error.message.contains("s3cret"), "{}", error.message);
            }
            Ok(url) => panic!("{bad} was taken as {url}"),
        }
    }
    for good in [
        "https://github.com/team/part.git",
        "https://alice@example.com/team/part.git",
        "git@github.com:team/part.git",
        "ssh://git@example.com:2222/team/part.git",
        "file:///srv/git/part.git",
    ] {
        assert_eq!(check_url(good).unwrap(), good);
    }
    // A folder is made absolute (on Windows with the current drive).
    for folder in ["/srv/git/part.git", "remote.git"] {
        let absolute = check_url(folder).unwrap();
        assert!(Path::new(&absolute).is_absolute(), "{absolute}");
        assert!(absolute.ends_with("part.git") || absolute.ends_with("remote.git"));
    }
    if cfg!(windows) {
        assert_eq!(
            check_url("C:\\srv\\git\\part.git").unwrap(),
            "C:\\srv\\git\\part.git"
        );
    } else {
        assert_eq!(check_url("/srv/git/part.git").unwrap(), "/srv/git/part.git");
    }
}

#[test]
fn credentials_are_hidden_in_what_is_shown() {
    assert_eq!(
        redact("fatal: unable to access 'https://user:s3cret@example.com/a.git/': 403"),
        "fatal: unable to access 'https://***@example.com/a.git/': 403"
    );
    assert_eq!(
        redact("https://ghp_abcdefghijklmnopqrstuvwxyz0123@github.com/a/b"),
        "https://***@github.com/a/b"
    );
    assert_eq!(
        redact("ssh://git@example.com/a and ssh://git:pw@example.com/b"),
        "ssh://git@example.com/a and ssh://git:***@example.com/b"
    );
    assert_eq!(
        redact("token github_pat_11ABCDEFG0123456789_abcdef, glpat-abcdefghijk1234 and ghp_x"),
        "token github_pat_***, glpat-*** and ghp_x"
    );
    assert_eq!(
        redact("no secrets here: git@host:a/b.git"),
        "no secrets here: git@host:a/b.git"
    );
}

#[test]
fn failures_are_classified_from_gits_messages() {
    let cases = [
        (
            "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.",
            ErrorClass::AuthFailed,
        ),
        (
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
            ErrorClass::AuthFailed,
        ),
        (
            "fatal: unable to access 'https://x/': The requested URL returned error: 403",
            ErrorClass::AuthFailed,
        ),
        (
            "Host key verification failed.\nfatal: Could not read from remote repository.",
            ErrorClass::HostKeyUnknown,
        ),
        (
            "ssh: Could not resolve hostname nowhere: Name or service not known",
            ErrorClass::Network,
        ),
        (
            "fatal: unable to access 'https://x/': Failed to connect to x port 443: Connection refused",
            ErrorClass::Network,
        ),
        (
            "ERROR: Repository not found.\nfatal: Could not read from remote repository.",
            ErrorClass::NotFound,
        ),
        (
            "fatal: '/srv/none.git' does not appear to be a git repository",
            ErrorClass::NotFound,
        ),
        (
            "! [rejected]        main -> main (fetch first)\nerror: failed to push some refs",
            ErrorClass::Rejected,
        ),
        (
            "remote: error: GH001: Large files detected.\n ! [remote rejected] main -> main (pre-receive hook declined)",
            ErrorClass::TooLarge,
        ),
        (
            "git-lfs filter-process: git-lfs: command not found",
            ErrorClass::LfsMissing,
        ),
        ("fatal: transport 'git' not allowed", ErrorClass::InvalidUrl),
        ("fatal: something else", ErrorClass::Other),
    ];
    for (stderr, class) in cases {
        assert_eq!(classify(stderr), class, "{stderr}");
    }
    let error = crate::remote::RemoteError::from_git(
        "Fetching from origin",
        "fatal: unable to access 'https://u:s3cret@x/a.git/': The requested URL returned error: 401\n",
    );
    assert!(
        error
            .message
            .starts_with("Fetching from origin failed: the server refused"),
        "{}",
        error.message
    );
    assert!(error.message.contains("ssh-add"), "{}", error.message);
    assert!(!error.detail.contains("s3cret") && error.detail.contains("https://***@x/a.git/"));
    let other = crate::remote::RemoteError::from_git("Pushing", "hint: x\nfatal: odd failure\n");
    assert_eq!(other.message, "Pushing failed: odd failure");
}

#[test]
fn git_is_found_with_its_version_and_progress() {
    let version = GitVersion::parse("git version 2.45.1.windows.1\n").unwrap();
    assert_eq!(
        (version.text.as_str(), version.major, version.minor),
        ("2.45.1.windows.1", 2, 45)
    );
    assert!(version.supported());
    assert!(!GitVersion::parse("git version 2.30.2").unwrap().supported());
    assert_eq!(GitVersion::parse("hello"), None);
    for (line, expected) in [
        (
            "Receiving objects:  45% (9/20)",
            Some(("Receiving objects", Some(45))),
        ),
        (
            "remote: Counting objects: 100% (5/5), done.",
            Some(("Counting objects", Some(100))),
        ),
        (
            "remote: Enumerating objects: 5, done.",
            Some(("Enumerating objects", None)),
        ),
        (
            "Writing objects: 100% (3/3), 250 bytes | 250.00 KiB/s, done.",
            Some(("Writing objects", Some(100))),
        ),
        ("fatal: could not read from remote repository", None),
        (
            "warning: You appear to have cloned an empty repository.",
            None,
        ),
        ("Cloning into 'b'...", None),
    ] {
        let parsed = progress_of(line);
        assert_eq!(
            parsed
                .as_ref()
                .map(|(text, percent)| (text.as_str(), *percent)),
            expected,
            "{line}"
        );
    }
    // A program set for Mitcad that is not there.
    let missing = locate(Some("/no/such/folder/git".into()), None, None).unwrap_err();
    assert_eq!(missing.class, ErrorClass::GitMissing);
    #[cfg(unix)]
    {
        // Relative folders on PATH (the project's own) are not searched,
        // also when one holds a git that could be run.
        let scratch = Scratch::new("relative-path");
        write_executable(&scratch.join("git"), "#!/bin/sh\nexit 0\n");
        let mut folder: PathBuf = std::env::current_dir()
            .unwrap()
            .components()
            .skip(1)
            .map(|_| "..")
            .collect();
        folder.push(scratch.0.strip_prefix("/").unwrap());
        assert!(folder.is_relative() && folder.join("git").is_file());
        assert!(locate_in(None, Some(folder.into_os_string()), &[], None).is_err());
        let found = locate_in(None, Some(scratch.0.clone().into_os_string()), &[], None);
        assert_eq!(found.unwrap(), scratch.join("git"));
    }
    let Some(cli) = system_git() else {
        return;
    };
    let info = git_info(Some(&cli));
    assert!(info.error.is_none() && info.supported, "{info:?}");
    assert!(info.version.is_some() && info.path.is_some());
    let text = api::git_info(true);
    assert!(text.starts_with("git "), "{text}");
}

#[test]
fn mac_git_lookup_skips_installer_and_finds_package_manager_folders() {
    let scratch = Scratch::new("mac-git-locations");
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let system = scratch.join("usr/bin");
    let folders = [
        scratch.join("opt/homebrew/bin"),
        scratch.join("usr/local/bin"),
        scratch.join("opt/local/bin"),
    ];
    fs::create_dir_all(&system).unwrap();
    let launcher = system.join(name);
    fs::write(&launcher, "must never execute an installer launcher").unwrap();
    let path = std::env::join_paths([&system]).unwrap();
    let absent =
        locate_in(None, Some(path.clone()), &folders, Some((&launcher, false))).unwrap_err();
    assert_eq!(absent.class, ErrorClass::GitMissing);
    assert!(absent.message.contains("Homebrew") && absent.message.contains("MacPorts"));
    assert!(
        locate_in(
            Some(launcher.clone().into_os_string()),
            Some(path.clone()),
            &folders,
            Some((&launcher, false))
        )
        .is_err()
    );
    for folder in &folders {
        fs::create_dir_all(folder).unwrap();
        let git = folder.join(name);
        fs::write(&git, "a standalone git program").unwrap();
        assert_eq!(
            locate_in(None, Some(path.clone()), &folders, Some((&launcher, false))).unwrap(),
            git
        );
        fs::remove_file(git).unwrap();
    }
    assert_eq!(
        locate_in(None, Some(path), &folders, Some((&launcher, true))).unwrap(),
        launcher
    );
}

#[cfg(unix)]
#[test]
fn mac_git_lookup_does_not_accept_a_symlink_to_the_installer_launcher() {
    let scratch = Scratch::new("mac-git-launcher-link");
    let system = scratch.join("system");
    let extra = scratch.join("extra");
    fs::create_dir_all(&system).unwrap();
    fs::create_dir_all(&extra).unwrap();
    let launcher = system.join("git");
    fs::write(&launcher, "installer launcher").unwrap();
    std::os::unix::fs::symlink(&launcher, extra.join("git")).unwrap();
    let path = std::env::join_paths([&extra]).unwrap();
    assert!(locate_in(None, Some(path), &[], Some((&launcher, false))).is_err());
}

/// Connecting to an empty remote pushes the history (10.1, 1): the remote
/// set, the branch following it, `.gitattributes` with `merge=binary`
/// recorded, nothing ahead or behind; later versions are pushed only when
/// the remote lacks them.
#[test]
fn a_project_connects_to_an_empty_remote() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("connect");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (repo, _, part) = project(&scratch);
    // A project made before design files were merged as whole files.
    let attributes = repo.root().join(".gitattributes");
    fs::write(
        &attributes,
        "*.mitcad text eol=lf\n.mitcad/brep/** binary\n",
    )
    .unwrap();
    repo.commit(&[part.clone(), attributes.clone()], "First", &author())
        .unwrap();
    repo.set_git(cli.clone());

    let info = run(&repo, json!({"cmd": "remote_info"}));
    assert_eq!(info["name"], Value::Null, "{info}");
    assert_eq!(
        repo.command_text(r#"{"cmd": "remote_info"}"#).unwrap(),
        "No remote repository: connect one with mitcad-cli remote add <folder> <url>\n"
    );
    let check = run(&repo, json!({"cmd": "remote_check", "url": url}));
    assert_eq!(check["error"], Value::Null, "{check}");
    assert_eq!(
        (&check["reachable"], &check["empty"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(check["related"], Value::Null);

    let answer = run(
        &repo,
        json!({"cmd": "connect", "url": url, "author": AUTHOR}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(answer["set"]["name"], "origin");
    assert_eq!(answer["set"]["upstream"], "origin/main");
    assert_eq!(answer["set"]["written"], json!([".gitattributes"]));
    assert!(answer["set"]["commit"].is_string(), "{answer}");
    assert_eq!(answer["push"]["pushed"], true);
    assert_eq!(
        (&answer["ahead"], &answer["behind"]),
        (&json!(0), &json!(0))
    );
    let log: Vec<&str> = answer["log"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        log.iter()
            .any(|line| line.starts_with("git push") && line.ends_with(": ok")),
        "{log:?}"
    );
    // Design files are merged as whole files, and that is a version.
    assert_eq!(
        fs::read_to_string(&attributes).unwrap(),
        "*.mitcad text eol=lf merge=binary\n.mitcad/brep/** binary\n.mitcad/drafting/** binary\n"
    );
    assert_eq!(
        repo.history(&attributes).unwrap()[0].summary,
        CONFIGURE_MESSAGE
    );
    // The remote has the history.
    let head = repo.head_commit().unwrap().unwrap().to_string();
    assert_eq!(tip(&remote, "refs/heads/main"), head);
    let info = run(&repo, json!({"cmd": "remote_info", "links": true}));
    assert_eq!(info["url"], url.as_str());
    assert_eq!(info["upstream"], "origin/main");
    assert_eq!((&info["ahead"], &info["behind"]), (&json!(0), &json!(0)));
    assert_eq!(info["last_push"]["error"], Value::Null, "{info}");
    assert_eq!(info["external_links"], json!([]));
    let text = repo.command_text(r#"{"cmd": "remote_info"}"#).unwrap();
    assert!(
        text.contains("Branch main follows origin/main: up to date\n"),
        "{text}"
    );

    // A new version: one to push, then none.
    new_version(&repo, &part, 25.0);
    let info = repo.remote_info(false).unwrap();
    assert_eq!((info.ahead, info.behind), (Some(1), Some(0)));
    let pushed = run(&repo, json!({"cmd": "push"}));
    assert_eq!(pushed["error"], Value::Null, "{pushed}");
    assert_eq!(
        (&pushed["pushed"], &pushed["versions"]),
        (&json!(true), &json!(1))
    );
    assert_eq!(pushed["rejected"], false);
    assert_eq!(
        tip(&remote, "refs/heads/main"),
        repo.resolve("HEAD").unwrap()
    );
    assert_eq!(
        repo.command_text(r#"{"cmd": "push"}"#).unwrap(),
        "Nothing to push: origin/main has every version\n"
    );
    // The repositories as git sees them.
    assert_eq!(git(repo.root(), &["status", "--porcelain"]).unwrap(), "");
    git(&remote, &["fsck", "--strict", "--no-progress"]).unwrap();

    // Removed: no remote, no record of fetches and pushes.
    let removed = run(&repo, json!({"cmd": "remote_remove"}));
    assert_eq!(
        (&removed["name"], &removed["removed"]),
        (&json!("origin"), &json!(true))
    );
    assert!(!repo.root().join(".mitcad/local/remote.json").exists());
    assert_eq!(repo.remote_info(false).unwrap().name, None);
    assert_eq!(
        repo.command_text(r#"{"cmd": "remote_remove"}"#).unwrap(),
        "No remote origin\n"
    );
}

#[test]
fn a_push_accepts_gitlinks_without_the_submodules_commit_objects() {
    let Some(cli) = system_git() else { return };
    let scratch = Scratch::new("push-gitlink");
    let remote = bare(&scratch, "remote.git");
    git(&scratch.0, &["init", "-q", "module"]).unwrap();
    let module = scratch.join("module");
    fs::write(module.join("note.txt"), "a submodule's file").unwrap();
    git(&module, &["add", "note.txt"]).unwrap();
    git(&module, &["commit", "-q", "-m", "Module version"]).unwrap();
    let module_commit = tip(&module, "HEAD");
    let (repo, _, part) = project(&scratch);
    repo.commit(&[part], "First", &author()).unwrap();
    git(
        repo.root(),
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{module_commit},module"),
        ],
    )
    .unwrap();
    git(repo.root(), &["commit", "-q", "-m", "Add a submodule"]).unwrap();
    let id = ObjectId::from_hex(module_commit.as_bytes()).unwrap();
    assert!(
        repo.repo.find_header(id).is_err(),
        "the gitlink is not a local object"
    );
    repo.set_git(cli);
    let answer = run(
        &repo,
        json!({"cmd": "connect", "url": remote, "author": AUTHOR}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(answer["push"]["pushed"], true, "{answer}");
    assert_eq!(
        tip(&remote, "refs/heads/main"),
        repo.head_commit().unwrap().unwrap().to_string()
    );
}

/// A remote that shares the project's history is connected and fetched
/// (its newer versions read first); another history is refused without
/// changing anything (10.1, 2).
#[test]
fn a_remote_with_another_history_is_refused() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("related");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (a, part) = connected(&scratch, &cli, &url);

    // B has A's history without a remote, and A has a version more. (The
    // bare repository's HEAD may name another branch, as git's default.)
    git(&scratch.0, &["clone", "-q", "--branch", "main", &url, "b"]).unwrap();
    let b_root = scratch.join("b");
    git(&b_root, &["remote", "remove", "origin"]).unwrap();
    new_version(&a, &part, 30.0);
    run(&a, json!({"cmd": "push"}));
    let b = ProjectRepo::open(&b_root).unwrap();
    b.set_git(cli.clone());
    let check = b.remote_check(&url, None).unwrap();
    assert!(check.reachable && !check.empty);
    assert_eq!(check.default_branch.as_deref(), Some("main"));
    assert_eq!(
        check.head.as_deref(),
        Some(a.resolve("HEAD").unwrap().as_str())
    );
    assert_eq!((check.has_project, check.related), (Some(true), Some(true)));
    // Connected: fetched, one version behind, nothing pushed.
    let answer = run(&b, json!({"cmd": "connect", "url": url, "author": AUTHOR}));
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(answer["push"], Value::Null);
    assert_eq!(
        answer["fetch"]["updated"].as_array().unwrap().len(),
        1,
        "{answer}"
    );
    assert_eq!(
        (&answer["ahead"], &answer["behind"]),
        (&json!(0), &json!(1))
    );
    let text = b.command_text(r#"{"cmd": "remote_info"}"#).unwrap();
    assert!(
        text.contains("follows origin/main: 1 version newer on the remote"),
        "{text}"
    );

    // C has a history of its own.
    let (c, _) = ProjectRepo::init(&scratch.join("c"), Some(&author())).unwrap();
    c.set_git(cli.clone());
    let config = fs::read_to_string(c.repo.git_dir().join("config")).unwrap();
    let head = c.head_commit().unwrap();
    let refused = run(&c, json!({"cmd": "connect", "url": url, "author": AUTHOR}));
    assert_eq!(error_class(&refused), "unrelated", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("another project's history")
    );
    assert_eq!(refused["set"], Value::Null);
    assert_eq!(
        fs::read_to_string(c.repo.git_dir().join("config")).unwrap(),
        config
    );
    assert_eq!(c.head_commit().unwrap(), head);
    assert_eq!(c.remote_info(false).unwrap().name, None);
    let error = c
        .command_text(&json!({"cmd": "connect", "url": url, "author": AUTHOR}).to_string())
        .unwrap_err();
    assert!(
        error.to_string().contains("another project's history"),
        "{error}"
    );

    // A repository that holds no project.
    let plain = scratch.join("plain");
    git(&scratch.0, &["init", "-q", "plain"]).unwrap();
    fs::write(plain.join("readme.txt"), "not a project\n").unwrap();
    git(&plain, &["add", "readme.txt"]).unwrap();
    git(&plain, &["commit", "-q", "-m", "Readme"]).unwrap();
    let check = c.remote_check(&plain.to_string_lossy(), None).unwrap();
    assert_eq!(
        (check.has_project, check.related),
        (Some(false), Some(false))
    );
    let refused = c.connect(&plain.to_string_lossy(), "origin", &author(), true, None);
    assert_eq!(class_of(refused), ErrorClass::Unrelated);
}

/// Versions go out with a push only when the remote lacks them, and come
/// in with a fast-forward that updates the folder (10.1, 3); when both
/// sides have new versions the remote refuses and nothing is forced.
#[test]
fn versions_go_out_with_a_push_and_come_in_with_a_fast_forward() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("fastforward");
    let remote = bare(&scratch, "remote.git");
    let url = remote.to_string_lossy().into_owned();
    let (a, part_a) = connected(&scratch, &cli, &url);

    // B opened from the remote.
    let mut log = Vec::new();
    let opened = clone_project(&url, &scratch.join("b"), Some(&cli), None, &mut log).unwrap();
    assert_eq!(opened.files, ["part.mitcad"]);
    assert_eq!(opened.branch.as_deref(), Some("main"));
    assert_eq!(
        opened.head.as_deref(),
        Some(a.resolve("HEAD").unwrap().as_str())
    );
    assert!(
        log.iter().any(|line| line.starts_with("git clone")),
        "{log:?}"
    );
    let b = ProjectRepo::open(&scratch.join("b")).unwrap();
    b.set_git(cli.clone());
    let part_b = b.root().join("part.mitcad");
    assert_eq!(fs::read(&part_b).unwrap(), fs::read(&part_a).unwrap());
    let info = b.remote_info(false).unwrap();
    assert_eq!(info.upstream.as_deref(), Some("origin/main"));
    assert_eq!((info.ahead, info.behind), (Some(0), Some(0)));

    // B records a version and pushes it.
    let from_b = new_version(&b, &part_b, 25.0);
    let pushed = b.push(None).unwrap();
    assert!(pushed.pushed);
    assert_eq!(pushed.versions, Some(1));
    // A knows nothing of it until it fetches.
    assert_eq!(a.remote_info(false).unwrap().behind, Some(0));
    let fetched = run(&a, json!({"cmd": "fetch"}));
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
    assert_eq!(
        fetched["updated"],
        json!([{"name": "refs/remotes/origin/main", "old": a.resolve("HEAD").unwrap(),
                "new": from_b}])
    );
    assert_eq!(
        (&fetched["ahead"], &fetched["behind"]),
        (&json!(0), &json!(1))
    );
    let text = a.command_text(r#"{"cmd": "fetch"}"#).unwrap();
    assert_eq!(
        text,
        "Fetched from origin: nothing new; 1 version newer on the remote\n"
    );
    assert!(
        a.remote_info(false)
            .unwrap()
            .last_fetch
            .unwrap()
            .error
            .is_none()
    );
    // The fast-forward brings B's version, the file with it.
    let forward = a.fast_forward(None).unwrap().unwrap();
    assert_eq!(forward.to, from_b);
    assert_eq!(forward.changed_paths, ["part.mitcad"]);
    assert_eq!(fs::read(&part_a).unwrap(), fs::read(&part_b).unwrap());
    let history = a.history(&part_a).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, from_b);
    assert_eq!(git(a.root(), &["status", "--porcelain"]).unwrap(), "");
    assert_eq!(a.fast_forward(None).unwrap(), None);

    // Both record a version: A pushes first, B's push is refused.
    new_version(&a, &part_a, 30.0);
    assert!(a.push(None).unwrap().pushed);
    let remote_head = tip(&remote, "refs/heads/main");
    new_version(&b, &part_b, 35.0);
    let refused = run(&b, json!({"cmd": "push"}));
    assert_eq!(error_class(&refused), "rejected", "{refused}");
    assert_eq!(
        (&refused["pushed"], &refused["rejected"]),
        (&json!(false), &json!(true))
    );
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Sync first")
    );
    assert_eq!(tip(&remote, "refs/heads/main"), remote_head);
    let info = b.remote_info(false).unwrap();
    assert_eq!(
        info.last_push.unwrap().error.unwrap().class,
        ErrorClass::Rejected
    );
    b.fetch(None).unwrap();
    let info = b.remote_info(false).unwrap();
    assert_eq!((info.ahead, info.behind), (Some(1), Some(1)));
    assert_eq!(class_of(b.fast_forward(None)), ErrorClass::Unsupported);
    git(&remote, &["fsck", "--strict", "--no-progress"]).unwrap();
}

/// The SSH path without a server: git runs a fake `ssh` that runs its
/// command here; the server's refusals are told apart (10.1, 13).
#[test]
fn the_ssh_path_and_its_failures() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("ssh");
    bare(&scratch, "remote.git");
    let ssh = fake_ssh(&scratch, &cli, "");
    let url = "ssh://test/remote.git";
    let (a, part) = connected(&scratch, &ssh, url);
    let control = Control::new();
    let mut log = Vec::new();
    let opened = clone_project(
        url,
        &scratch.join("b"),
        Some(&ssh),
        Some(&control),
        &mut log,
    )
    .unwrap();
    assert_eq!(opened.files, ["part.mitcad"]);
    assert_eq!(opened.url, url);
    assert!(!control.progress().text.is_empty(), "{log:?}");
    let b = ProjectRepo::open(&scratch.join("b")).unwrap();
    b.set_git(ssh.clone());
    new_version(&a, &part, 25.0);
    assert!(a.push(None).unwrap().pushed);
    assert_eq!(b.fetch(None).unwrap().behind, Some(1));

    // The server refuses the key.
    a.set_git(fake_ssh(&scratch, &cli, "denied"));
    let error = match a.fetch(None) {
        Err(VcsError::Remote(error)) => error,
        other => panic!("{other:?}"),
    };
    assert_eq!(error.class, ErrorClass::AuthFailed);
    assert!(error.message.contains("ssh-add"), "{}", error.message);
    assert!(error.detail.contains("Permission denied (publickey)"));
    let info = run(&a, json!({"cmd": "remote_info"}));
    assert_eq!(
        info["last_fetch"]["error"]["class"], "auth_failed",
        "{info}"
    );
    let check = run(&a, json!({"cmd": "remote_check", "url": url}));
    assert_eq!(
        (error_class(&check), &check["reachable"]),
        ("auth_failed", &json!(false))
    );
    // The host key is not known.
    a.set_git(fake_ssh(&scratch, &cli, "hostkey"));
    let check = run(&a, json!({"cmd": "remote_check", "url": url}));
    assert_eq!(error_class(&check), "host_key_unknown", "{check}");
    assert!(
        check["error"]["message"]
            .as_str()
            .unwrap()
            .contains("known_hosts")
    );
    let refused = clone_project(
        url,
        &scratch.join("c"),
        Some(&fake_ssh(&scratch, &cli, "denied")),
        None,
        &mut log,
    );
    assert_eq!(class_of(refused), ErrorClass::AuthFailed);
    assert!(!scratch.join("c").exists());
}

/// git runs in a session of its own, without the terminal the program was
/// started from: the ssh it starts cannot wait there for a passphrase or a
/// host key that nobody is asked for. A fake git says its process's number
/// and waits while the test asks the system for that process's session,
/// so the test needs no terminal itself.
#[cfg(unix)]
#[test]
fn git_runs_without_the_terminal() {
    let scratch = Scratch::new("session");
    let program = scratch.join("fake-git");
    // (It ends by itself after some 10 s, when the test has failed.)
    write_executable(
        &program,
        "#!/bin/sh\n\
         echo $$ > \"$FAKE_PID.part\"\n\
         mv \"$FAKE_PID.part\" \"$FAKE_PID\"\n\
         n=0\n\
         while [ ! -e \"$FAKE_SEEN\" ] && [ $n -lt 200 ]; do sleep 0.05; n=$((n + 1)); done\n",
    );
    let (pid_file, seen) = (scratch.join("pid"), scratch.join("seen"));
    let cli = GitCli::at(&program)
        .with_env("FAKE_PID", &pid_file)
        .with_env("FAKE_SEEN", &seen);
    let (pid, session) = thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !pid_file.exists() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            let text = fs::read_to_string(&pid_file).expect("the fake git never started");
            let pid: libc::pid_t = text.trim().parse().unwrap();
            // SAFETY: getsid only reads the session of a process, here one
            // that waits for the file written below.
            let session = unsafe { libc::getsid(pid) };
            fs::write(&seen, "").unwrap();
            (pid, session)
        });
        if let Err(error) = cli.run(Some(&scratch.0), &["status"], None) {
            panic!("the fake git did not run: {error:?}");
        }
        watcher.join().unwrap()
    });
    assert_eq!(session, pid, "git leads a session of its own");
}

/// git that is cancelled, or that shows no sign of life, is stopped and
/// nothing changes.
#[test]
fn a_cancelled_or_silent_git_is_stopped() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("cancel");
    bare(&scratch, "remote.git");
    let url = "ssh://test/remote.git";
    let (a, part) = connected(&scratch, &fake_ssh(&scratch, &cli, ""), url);
    let tracking = || {
        a.fresh()
            .unwrap()
            .find_reference("refs/remotes/origin/main")
            .unwrap()
            .id()
            .detach()
    };
    let before = tracking();
    let hang = fake_ssh(&scratch, &cli, "hang");
    a.set_git(hang.clone());
    let control = Control::new();
    let start = Instant::now();
    let result = thread::scope(|scope| {
        scope.spawn(|| cancel_once_ssh_hangs(&scratch, &control));
        a.fetch(Some(&control))
    });
    assert_eq!(class_of(result), ErrorClass::Cancelled);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    // A control that is cancelled already runs nothing.
    new_version(&a, &part, 25.0);
    assert_eq!(class_of(a.push(Some(&control))), ErrorClass::Cancelled);
    assert_eq!(a.remote_info(false).unwrap().ahead, Some(1));
    let answer: Value =
        serde_json::from_str(&a.command_with(r#"{"cmd": "fetch"}"#, &control).unwrap()).unwrap();
    assert_eq!(error_class(&answer), "cancelled");
    // Silence for longer than the limit.
    a.set_git(hang.with_idle_timeout(Duration::from_millis(500)));
    let start = Instant::now();
    assert_eq!(class_of(a.fetch(None)), ErrorClass::TimedOut);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(tracking(), before);
}

/// Only Mitcad projects are opened from a remote, into a new or empty
/// folder; a failure leaves no folder behind.
#[test]
fn only_projects_are_opened_from_a_remote() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("clone");
    let mut log = Vec::new();
    let empty = bare(&scratch, "empty.git");
    let error = clone_project(
        &empty.to_string_lossy(),
        &scratch.join("x"),
        Some(&cli),
        None,
        &mut log,
    );
    assert_eq!(class_of(error), ErrorClass::NotAProject);
    assert!(!scratch.join("x").exists());
    // A repository of other files.
    let plain = scratch.join("plain");
    git_run(&scratch.0, &["init", "-q", "plain"]);
    fs::write(plain.join("readme.txt"), "not a project\n").unwrap();
    git_run(&plain, &["add", "readme.txt"]);
    git_run(&plain, &["commit", "-q", "-m", "Readme"]);
    let url = plain.to_string_lossy().into_owned();
    let error = clone_project(&url, &scratch.join("x"), Some(&cli), None, &mut log);
    assert_eq!(class_of(error), ErrorClass::NotAProject);
    assert!(!scratch.join("x").exists());
    // An empty folder that was there stays, empty.
    fs::create_dir(scratch.join("kept")).unwrap();
    let error = clone_project(&url, &scratch.join("kept"), Some(&cli), None, &mut log);
    assert_eq!(class_of(error), ErrorClass::NotAProject);
    assert_eq!(fs::read_dir(scratch.join("kept")).unwrap().count(), 0);
    // A folder with files is not used.
    fs::write(scratch.join("kept/mine.txt"), "mine\n").unwrap();
    let error = clone_project(&url, &scratch.join("kept"), Some(&cli), None, &mut log);
    assert!(matches!(error, Err(VcsError::InvalidPath(_))), "{error:?}");
    assert!(scratch.join("kept/mine.txt").is_file());
    // As JSON: the failure is in the answer.
    let answer: Value = serde_json::from_str(
        &api::clone_project(
            "https://u:s3cret@example.com/a.git",
            &scratch.join("y"),
            None,
            false,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(error_class(&answer), "invalid_url");
    assert!(!answer.to_string().contains("s3cret"), "{answer}");
    assert!(!scratch.join("y").exists());
}

#[cfg(unix)]
#[test]
fn cloned_projects_keep_store_symlinks_as_text_and_never_record_their_targets() {
    use std::os::unix::fs::symlink;
    let Some(cli) = system_git() else { return };
    let scratch = Scratch::new("clone-store-link");
    let (source, _, part) = project(&scratch);
    let path = brep_file("6 bolt");
    let file = source.root().join(&path);
    fs::remove_file(&file).unwrap();
    let outside = scratch.join("outside.txt");
    fs::write(&outside, b"private bytes outside the project").unwrap();
    symlink(&outside, &file).unwrap();
    git(source.root(), &["add", "-A"]).unwrap();
    git(source.root(), &["commit", "-q", "-m", "A store link"]).unwrap();
    assert!(part.is_file());
    let target = scratch.join("clone");
    clone_project(
        &slashes(source.root()),
        &target,
        Some(&cli),
        None,
        &mut Vec::new(),
    )
    .unwrap();
    let cloned_file = target.join(&path);
    assert!(
        !fs::symlink_metadata(&cloned_file)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&cloned_file).unwrap(),
        outside.to_string_lossy()
    );
    assert_eq!(
        git(&target, &["config", "--get", "core.symlinks"])
            .unwrap()
            .trim(),
        "false"
    );
    let cloned = ProjectRepo::open(&target).unwrap();
    let before = cloned.head_commit().unwrap();
    let error = cloned
        .commit(&[target.join("part.mitcad")], "Save", &author())
        .unwrap_err();
    assert!(error.to_string().contains("is invalid"), "{error}");
    assert_eq!(cloned.head_commit().unwrap(), before);
    assert_eq!(
        fs::read(outside).unwrap(),
        b"private bytes outside the project"
    );
}

fn git_run(root: &Path, args: &[&str]) {
    git(root, args).unwrap();
}

/// URLs with credentials are refused before git runs, and those set
/// outside Mitcad are hidden in everything shown (10.1, 14).
#[test]
fn credentials_never_reach_what_is_shown() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("secret");
    let (repo, _, part) = project(&scratch);
    repo.commit(std::slice::from_ref(&part), "First", &author())
        .unwrap();
    repo.set_git(cli.clone());
    let config = fs::read_to_string(repo.repo.git_dir().join("config")).unwrap();
    let refused = run(
        &repo,
        json!({"cmd": "remote_set", "url": "https://user:s3cret@127.0.0.1:1/x.git", "author": AUTHOR}),
    );
    assert_eq!(error_class(&refused), "invalid_url");
    assert!(!refused.to_string().contains("s3cret"), "{refused}");
    assert_eq!(
        fs::read_to_string(repo.repo.git_dir().join("config")).unwrap(),
        config
    );
    // ext:: would run a program: it never reaches git.
    let marker = scratch.join("marker");
    let check = run(
        &repo,
        json!({"cmd": "remote_check", "url": format!("ext::sh -c touch% {}", slashes(&marker))}),
    );
    assert_eq!(error_class(&check), "invalid_url");
    assert!(!marker.exists());
    assert!(check["log"].as_array().unwrap().is_empty());

    // A URL with credentials set with git.
    git(
        repo.root(),
        &[
            "remote",
            "add",
            "origin",
            "http://user:s3cret@127.0.0.1:1/x.git",
        ],
    )
    .unwrap();
    let info = run(&repo, json!({"cmd": "remote_info"}));
    assert_eq!(info["url"], "http://***@127.0.0.1:1/x.git");
    // The configured address is checked like a typed one (mitcad#920):
    // git does not fetch from it.
    let fetched = repo.command(r#"{"cmd": "fetch"}"#).unwrap();
    let answer: Value = serde_json::from_str(&fetched).unwrap();
    assert_eq!(error_class(&answer), "invalid_url", "{answer}");
    assert!(!fetched.contains("s3cret"), "{fetched}");
    let state = fs::read_to_string(repo.root().join(".mitcad/local/remote.json")).unwrap();
    assert!(!state.contains("s3cret"), "{state}");
    assert!(state.contains("invalid_url"), "{state}");
    let error = repo
        .command_text(r#"{"cmd": "fetch"}"#)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("The remote origin is not used: “http://***@127.0.0.1:1/x.git”"),
        "{error}"
    );
    assert!(error.contains("holds credentials"), "{error}");
}

/// A cancelled git and the programs it started end on SIGTERM first, as
/// git removes the lock files it holds on that signal: the
/// `git-receive-pack` of a remote in a folder, killed while it wrote an
/// edit lock's ref, left the ref's lock file and every later push of the
/// ref failed (mitcad#2189). A fake git (a script) starts a child that
/// tidies up on SIGTERM, as git's lock files are removed.
#[cfg(unix)]
#[test]
fn a_cancelled_git_and_its_children_end_on_sigterm_first() {
    let scratch = Scratch::new("cancel-term");
    let child = scratch.join("child.sh");
    fs::write(
        &child,
        "trap 'echo tidied > \"$FAKE_TIDIED\"; exit 143' TERM\n\
         echo ready > \"$FAKE_READY\"\n\
         while :; do sleep 0.05; done\n",
    )
    .unwrap();
    let program = scratch.join("fake-git");
    write_executable(&program, "#!/bin/sh\nsh \"$FAKE_CHILD\" &\nwait\n");
    let ready = scratch.join("ready");
    let tidied = scratch.join("tidied");
    let cli = GitCli::at(&program)
        .with_env("FAKE_CHILD", &child)
        .with_env("FAKE_READY", &ready)
        .with_env("FAKE_TIDIED", &tidied);
    let control = Control::new();
    let start = Instant::now();
    let result = thread::scope(|scope| {
        scope.spawn(|| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !ready.exists() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            control.cancel();
        });
        cli.run(Some(&scratch.0), &["status"], Some(&control))
    });
    match result {
        Err(error) => assert_eq!(error.class, ErrorClass::Cancelled, "{error:?}"),
        Ok(output) => panic!("not cancelled: {:?}", output.stderr),
    }
    assert!(ready.exists(), "the fake git's child never started");
    assert!(
        tidied.exists(),
        "the child was not given SIGTERM before it was ended"
    );
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

/// Preferences' git check (mitcad#5518) ends at its short timeout: a git
/// that does not answer `--version` is reported as timed out, and a git-lfs
/// that does not answer is not taken for a missing one.
#[cfg(unix)]
#[test]
fn preferences_git_check_ends_at_its_timeout() {
    let scratch = Scratch::new("git-timeout");
    // A fake git: hangs on what FAKE_GIT_HANG names, else answers as git.
    let script = scratch.join("fake-git");
    write_executable(
        &script,
        "#!/bin/sh\n\
         for argument; do\n\
         case \"$argument\" in\n\
         --version) [ \"$FAKE_GIT_HANG\" = version ] && sleep 10; echo 'git version 2.45.1'; exit 0 ;;\n\
         lfs) [ \"$FAKE_GIT_HANG\" = lfs ] && sleep 10; echo 'git-lfs/3.4.1 (GitHub; linux amd64; go 1.21)'; exit 0 ;;\n\
         esac\n\
         done\n\
         exit 1\n",
    );
    let timeout = Duration::from_millis(500);
    let fake = |hang: &str| GitCli::at(&script).with_env("FAKE_GIT_HANG", hang);

    let answering = crate::remote::git_info_within(Ok(fake("none")), timeout);
    assert_eq!(
        answering.version.as_deref(),
        Some("2.45.1"),
        "{answering:?}"
    );
    assert_eq!(answering.lfs.as_deref(), Some("3.4.1"), "{answering:?}");
    assert!(answering.error.is_none() && answering.lfs_error.is_none());
    // Without an lfs_error the JSON is the one remote work answers.
    assert!(json!(answering).get("lfs_error").is_none());

    let start = Instant::now();
    let silent = crate::remote::git_info_within(Ok(fake("version")), timeout);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    let error = silent.error.expect("a timeout");
    assert_eq!(error.class, ErrorClass::TimedOut);
    assert!(error.message.contains("was stopped"), "{}", error.message);
    assert_eq!(silent.version, None);

    let start = Instant::now();
    let slow_lfs = crate::remote::git_info_within(Ok(fake("lfs")), timeout);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert!(slow_lfs.error.is_none(), "{slow_lfs:?}");
    assert_eq!(slow_lfs.version.as_deref(), Some("2.45.1"));
    assert_eq!(slow_lfs.lfs, None);
    assert_eq!(json!(slow_lfs)["lfs_error"]["class"], "timed_out");
    assert_eq!(
        slow_lfs.lfs_error.map(|error| error.class),
        Some(ErrorClass::TimedOut)
    );

    // The environment taken on the UI thread (mitcad#5518): git is looked
    // for on its PATH and runs with it alone, the process's is not read.
    let folder = scratch.join("taken-bin");
    fs::create_dir_all(&folder).unwrap();
    let git = folder.join("git");
    write_executable(
        &git,
        "#!/bin/sh\n\
         for argument; do\n\
         case \"$argument\" in\n\
         --version) echo \"git version $FAKE_TAKEN_VERSION\"; exit 0 ;;\n\
         lfs) exit 1 ;;\n\
         esac\n\
         done\n\
         exit 1\n",
    );
    let environment = json!({"PATH": slashes(&folder), "FAKE_TAKEN_VERSION": "2.46.0"});
    let answer: Value = serde_json::from_str(&api::git_info_at(
        "",
        &environment.to_string(),
        &slashes(&scratch.0),
    ))
    .unwrap();
    assert_eq!(answer["path"], slashes(&git), "{answer}");
    assert_eq!(answer["version"], "2.46.0", "{answer}");
    assert_eq!(answer["lfs"], Value::Null, "{answer}");
    assert!(answer.get("lfs_error").is_none(), "{answer}");
}
