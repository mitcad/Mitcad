// SPDX-License-Identifier: MIT
//! The crates' tests as soon as their crate's test binaries are linked
//! (mitcad#2906, README.md "The crates' tests by crate"). The crates' tests
//! (`core/cargo-tests.cmake run|parts <package>`) require the fixture that
//! the cargo test build sets up (`core/cargo-tests.cmake build`, the ctests
//! `core.cargo_build` and `core.cargo_build_release`), which builds every
//! crate's test binaries in one cargo run of 25 to 33 minutes: no Rust test
//! started before all of it had ended.
//!
//! The build writes cargo's JSON messages, as cargo prints them, into
//! `MITCAD_CARGO_MESSAGES/<debug|release>.json` when that variable names a
//! folder: the runner gives its own build test a folder of its own, and
//! the check script's build beside its build step names its folder with
//! `--cargo-messages`. The runner reads those files while the build runs:
//! once every test target of a package (`cargo metadata`: the targets
//! with `test` set, without build scripts) has its test binary in a
//! `compiler-artifact` message, it writes the package's lines in the form
//! of the build's list (`package`, folder, `kind target`, binary) into a
//! table of its own, and the package's tests may start: their ctest gets
//! the table as `MITCAD_CARGO_BINARIES`, which `cargo-tests.cmake run`
//! reads instead of the build's list (written only at the build's end).
//! The fixture's rules stay: a test whose crate is not complete waits for
//! the build's end as before. The build goes on after a crate that does not
//! compile: when it fails, the runner reads its messages once more and runs
//! the tests of the crates it linked, always from their table and never from
//! the list; the tests of the other crates are not run.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// The variable naming the folder the cargo test build writes its
/// messages into (`core/cargo-tests.cmake build`).
pub const MESSAGES: &str = "MITCAD_CARGO_MESSAGES";
/// The variable naming a crate's table of test binaries for its tests
/// (`core/cargo-tests.cmake run|parts`).
pub const BINARIES: &str = "MITCAD_CARGO_BINARIES";

/// What a ctest's command does with `core/cargo-tests.cmake`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Script {
    /// Builds the test binaries and lists them in `list`.
    Build {
        list: String,
        profile: &'static str,
        cargo: Option<String>,
        manifest: Option<String>,
    },
    /// Runs (or checks the parts of) a package's tests from `list`.
    Run { list: String, package: String },
}

/// The script a ctest's command runs: `cmake -D... -P .../cargo-tests.cmake
/// -- build [--release] <package>...` or `-- run|parts <package> ...`.
pub fn script(command: &[String]) -> Option<Script> {
    let p = command.iter().position(|w| w == "-P")?;
    if !command.get(p + 1)?.ends_with("cargo-tests.cmake") {
        return None;
    }
    let define = |name: &str| {
        let prefix = format!("-D{name}=");
        command
            .iter()
            .find_map(|w| w.strip_prefix(&prefix).map(str::to_owned))
    };
    let list = define("LIST")?;
    let dash = command.iter().position(|w| w == "--")?;
    let rest = &command[dash + 1..];
    match rest.first()?.as_str() {
        "build" => Some(Script::Build {
            list,
            profile: if rest.iter().any(|w| w == "--release") {
                "release"
            } else {
                "debug"
            },
            cargo: define("CARGO"),
            manifest: define("MANIFEST"),
        }),
        "run" | "parts" => Some(Script::Run {
            list,
            package: rest.get(1)?.clone(),
        }),
        _ => None,
    }
}

/// The name in a cargo package id, as `core/cargo-tests.cmake` reads it:
/// `path+file:///.../vcs#mitcad-vcs@0.2.0`, `path+file:///.../name#0.2.0`
/// (the folder's name) or the older `mitcad-vcs 0.2.0 (path+file:///...)`.
pub fn package_name(id: &str) -> Option<String> {
    if let Some((head, tail)) = id.rsplit_once('#') {
        if let Some((name, _)) = tail.split_once('@')
            && !name.is_empty()
        {
            return Some(name.to_owned());
        }
        return head
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
    }
    id.split_once(' ').map(|(name, _)| name.to_owned())
}

/// Each package's test targets from `cargo metadata --no-deps`: the
/// targets with `test` set, without build scripts, each as `kind name`
/// (the form of the build's list).
pub fn expected(metadata: &str) -> Result<HashMap<String, BTreeSet<String>>, String> {
    let root: Value = serde_json::from_str(metadata)
        .map_err(|e| format!("cargo metadata does not parse: {e}"))?;
    let packages = root["packages"]
        .as_array()
        .ok_or("cargo metadata names no packages")?;
    let mut out = HashMap::new();
    for package in packages {
        let Some(name) = package["name"].as_str() else {
            continue;
        };
        let mut targets = BTreeSet::new();
        for target in package["targets"].as_array().into_iter().flatten() {
            let kinds: Vec<&str> = target["kind"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let (Some(kind), Some(target_name)) = (kinds.first(), target["name"].as_str()) else {
                continue;
            };
            if kinds.contains(&"custom-build") || target["test"].as_bool() != Some(true) {
                continue;
            }
            targets.insert(format!("{kind} {target_name}"));
        }
        out.insert(name.to_owned(), targets);
    }
    Ok(out)
}

/// The workspace's packages that link the C++ bridge (mitcad#2964,
/// `gate`): those named `mitcad-ffi…` (the bridges and the static library
/// the C++ build links), those that link native code of their own (a
/// `links` key or a build script), and every package that depends on one
/// of them, directly or through other packages of the workspace (normal,
/// dev and build dependencies alike). Their tests need what the C++ build
/// makes and wait for it.
pub fn bridged(metadata: &str) -> Result<BTreeSet<String>, String> {
    let root: Value = serde_json::from_str(metadata)
        .map_err(|e| format!("cargo metadata does not parse: {e}"))?;
    let packages = root["packages"]
        .as_array()
        .ok_or("cargo metadata names no packages")?;
    let mut depends: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut bridged = BTreeSet::new();
    for package in packages {
        let Some(name) = package["name"].as_str() else {
            continue;
        };
        let native = package["links"].as_str().is_some()
            || package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|target| {
                    target["kind"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|kind| kind.as_str() == Some("custom-build"))
                });
        if native || name.starts_with("mitcad-ffi") {
            bridged.insert(name.to_owned());
        }
        let names = package["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["name"].as_str().map(str::to_owned))
            .collect();
        depends.insert(name.to_owned(), names);
    }
    // Through the workspace's own packages, until nothing more is added.
    loop {
        let more: Vec<String> = depends
            .iter()
            .filter(|(name, _)| !bridged.contains(*name))
            .filter(|(_, deps)| deps.iter().any(|d| bridged.contains(d)))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        bridged.extend(more);
    }
    Ok(bridged)
}

/// What the runner reads of the workspace (`cargo metadata --no-deps`):
/// each package's test targets (`expected`) and the packages that link the
/// C++ bridge (`bridged`).
#[derive(Clone, Debug, Default)]
pub struct Workspace {
    pub targets: HashMap<String, BTreeSet<String>>,
    pub bridged: BTreeSet<String>,
}

/// The workspace from `cargo metadata --no-deps`'s output.
pub fn workspace(metadata: &str) -> Result<Workspace, String> {
    Ok(Workspace {
        targets: expected(metadata)?,
        bridged: bridged(metadata)?,
    })
}

/// A test binary cargo has linked: its package, its target (`kind name`)
/// and its line of the build's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub package: String,
    pub target: String,
    pub line: String,
}

/// A path as CMake writes it (forward slashes).
fn cmake_path(path: &str) -> String {
    path.replace('\\', "/")
}

/// A message line of cargo: a test binary's `compiler-artifact` (built as a
/// test, with an executable), None for anything else.
pub fn artifact(line: &str) -> Option<Artifact> {
    let message: Value = serde_json::from_str(line).ok()?;
    if message["reason"].as_str() != Some("compiler-artifact")
        || message["profile"]["test"].as_bool() != Some(true)
    {
        return None;
    }
    let executable = message["executable"].as_str()?;
    let package = package_name(message["package_id"].as_str()?)?;
    let manifest = message["manifest_path"].as_str()?;
    let folder = Path::new(manifest).parent()?.to_string_lossy().into_owned();
    let kind = message["target"]["kind"][0].as_str()?;
    let name = message["target"]["name"].as_str()?;
    let target = format!("{kind} {name}");
    let line = format!(
        "{package}\t{}\t{target}\t{}",
        cmake_path(&folder),
        cmake_path(executable)
    );
    Some(Artifact {
        package,
        target,
        line,
    })
}

/// A messages file read as it grows.
struct Tail {
    path: PathBuf,
    offset: u64,
    partial: String,
}

/// One cargo test build's messages, read while it runs: which packages
/// have all their test binaries linked.
pub struct Watch {
    pub profile: &'static str,
    tails: Vec<Tail>,
    expected: HashMap<String, BTreeSet<String>>,
    seen: HashMap<String, BTreeMap<String, String>>,
    complete: BTreeSet<String>,
}

impl Watch {
    pub fn new(profile: &'static str, expected: HashMap<String, BTreeSet<String>>) -> Watch {
        Watch {
            profile,
            tails: Vec::new(),
            expected,
            seen: HashMap::new(),
            complete: BTreeSet::new(),
        }
    }

    /// Reads this messages file too.
    pub fn follow(&mut self, path: PathBuf) {
        if !self.tails.iter().any(|t| t.path == path) {
            self.tails.push(Tail {
                path,
                offset: 0,
                partial: String::new(),
            });
        }
    }

    /// Reads a messages file the run's own build test writes, emptied
    /// first (mitcad#3021): what an earlier run left in it names the
    /// binaries that run's build linked, which may since be gone or about
    /// to be linked again by this run's build. Read as this run's, they
    /// made each crate's tests start at once with the earlier check's
    /// binaries (five checks in a row in one check slot ran the previous
    /// check's test counts). A file that cannot be emptied is not read:
    /// the tests of its build then wait for the build's end. Whether it is
    /// read.
    pub fn follow_fresh(&mut self, path: PathBuf) -> bool {
        let emptied = path
            .parent()
            .is_some_and(|dir| fs::create_dir_all(dir).is_ok())
            && fs::write(&path, "").is_ok();
        if emptied {
            self.follow(path);
        }
        emptied
    }

    /// Whether the package is expected (it has test targets).
    pub fn knows(&self, package: &str) -> bool {
        self.expected.get(package).is_some_and(|t| !t.is_empty())
    }

    /// Takes complete message lines; the packages complete by them.
    pub fn feed(&mut self, text: &str) -> Vec<String> {
        let mut done = Vec::new();
        for line in text.lines() {
            let Some(a) = artifact(line.trim()) else {
                continue;
            };
            let package = a.package.clone();
            self.seen
                .entry(a.package)
                .or_default()
                .insert(a.target, a.line);
            if self.complete.contains(&package) {
                continue;
            }
            let Some(wanted) = self.expected.get(&package).filter(|t| !t.is_empty()) else {
                continue;
            };
            let seen = &self.seen[&package];
            if wanted.iter().all(|t| seen.contains_key(t)) {
                self.complete.insert(package.clone());
                done.push(package);
            }
        }
        done
    }

    /// Reads what the files have gained since the last poll; the packages
    /// that became complete. A file that shrank (a new build began
    /// writing it) is read again from its start.
    pub fn poll(&mut self) -> Vec<String> {
        let mut text = String::new();
        for tail in &mut self.tails {
            let Ok(mut file) = fs::File::open(&tail.path) else {
                continue;
            };
            let length = file.metadata().map_or(0, |m| m.len());
            if length < tail.offset {
                tail.offset = 0;
                tail.partial.clear();
            }
            if length == tail.offset || file.seek(SeekFrom::Start(tail.offset)).is_err() {
                continue;
            }
            let mut bytes = Vec::new();
            if file.read_to_end(&mut bytes).is_err() {
                continue;
            }
            tail.offset += bytes.len() as u64;
            tail.partial.push_str(&String::from_utf8_lossy(&bytes));
            // Only whole lines: the last may still be written.
            if let Some(end) = tail.partial.rfind('\n') {
                text.push_str(&tail.partial[..=end]);
                tail.partial.drain(..=end);
            }
        }
        if text.is_empty() {
            return Vec::new();
        }
        self.feed(&text)
    }

    /// The file is written again from its start (the runner emptied it
    /// before its build test starts).
    pub fn restart(&mut self, path: &Path) {
        for tail in self.tails.iter_mut().filter(|t| t.path == path) {
            tail.offset = 0;
            tail.partial.clear();
        }
    }

    pub fn complete(&self, package: &str) -> bool {
        self.complete.contains(package)
    }

    /// The package's lines of the build's list, sorted as the build sorts
    /// them.
    pub fn table(&self, package: &str) -> String {
        let mut lines: Vec<&str> = self
            .seen
            .get(package)
            .map(|targets| targets.values().map(String::as_str).collect())
            .unwrap_or_default();
        lines.sort_unstable();
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }
}

/// The binaries of `package` in a table in the build's list form (package,
/// folder, `kind target`, binary, separated by tabs).
pub fn binaries(table: &str, package: &str) -> Vec<PathBuf> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            if fields.next()? != package {
                return None;
            }
            fields
                .nth(2)
                .map(str::trim_end)
                .filter(|b| !b.is_empty())
                .map(PathBuf::from)
        })
        .collect()
}

/// The first of the package's binaries in a table (the build's list form)
/// that this machine does not see (mitcad#3021): its tests wait for it
/// rather than start and fail with "no such file or directory".
pub fn unlinked(table: &str, package: &str) -> Option<PathBuf> {
    binaries(table, package).into_iter().find(|b| !b.exists())
}

/// The files a crate's test (`cargo-tests.cmake run|parts <package>`) reads
/// as it starts, those this machine sees: the table of test binaries it
/// reads (`BINARIES` of its variables, else the build's list) and the
/// package's binaries in it. A test on a node waits until the node sees
/// them too (`remote::wait_visible`): they may have been written here a
/// moment ago. Empty for any other test, and without the files this
/// machine does not see (a really missing file fails the test as before).
pub fn reads(command: &[String], env: &[(String, String)]) -> Vec<PathBuf> {
    let Some(Script::Run { list, package }) = script(command) else {
        return Vec::new();
    };
    let table = env
        .iter()
        .rev()
        .find(|(name, value)| name == BINARIES && !value.is_empty())
        .map_or(list, |(_, value)| value.clone());
    let table = PathBuf::from(table);
    let Ok(text) = fs::read_to_string(&table) else {
        return Vec::new();
    };
    let mut files = vec![table];
    files.extend(
        binaries(&text, &package)
            .into_iter()
            .filter(|binary| binary.exists()),
    );
    files
}

/// The test targets of the workspace's packages and those that link the
/// C++ bridge (`cargo metadata --no-deps` of the build's manifest, with its
/// cargo).
pub fn metadata(cargo: Option<&str>, manifest: Option<&str>) -> Result<Workspace, String> {
    let cargo = cargo.unwrap_or("cargo");
    let manifest = manifest.ok_or("the build names no manifest")?;
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .arg("--manifest-path")
        .arg(manifest)
        .output()
        .map_err(|e| format!("cannot run {cargo} metadata: {e}"))?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{cargo} metadata failed: {}", errors.trim()));
    }
    workspace(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_scripts_commands_are_read() {
        let build = words(
            "/usr/bin/cmake -DCARGO=/x/cargo -DMANIFEST=/src/core/Cargo.toml -DLIST=/b/core/cargo-test/tests-debug.tsv -P /src/core/cargo-tests.cmake -- build mitcad-model mitcad-sketch",
        );
        assert_eq!(
            script(&build),
            Some(Script::Build {
                list: "/b/core/cargo-test/tests-debug.tsv".to_owned(),
                profile: "debug",
                cargo: Some("/x/cargo".to_owned()),
                manifest: Some("/src/core/Cargo.toml".to_owned()),
            })
        );
        let release = words(
            "cmake -DLIST=/b/tests-release.tsv -P /src/core/cargo-tests.cmake -- build --release mitcad-model",
        );
        assert!(matches!(
            script(&release),
            Some(Script::Build {
                profile: "release",
                ..
            })
        ));
        let run = words(
            "cmake -DLIST=/b/tests-debug.tsv -DTEST_NAME=core.model -P /src/core/cargo-tests.cmake -- run mitcad-model",
        );
        assert_eq!(
            script(&run),
            Some(Script::Run {
                list: "/b/tests-debug.tsv".to_owned(),
                package: "mitcad-model".to_owned()
            })
        );
        let parts = words("cmake -DLIST=/b/t.tsv -P /s/cargo-tests.cmake -- parts mitcad-cam a b");
        assert!(matches!(script(&parts), Some(Script::Run { .. })));
        assert_eq!(script(&words("cmake -P /s/other.cmake -- run x")), None);
        assert_eq!(script(&words("/b/test_geometry_base geometry_io")), None);
    }

    #[test]
    fn package_ids_name_their_package() {
        let name = |id: &str| package_name(id);
        assert_eq!(
            name("path+file:///src/core/vcs#mitcad-vcs@0.2.0").as_deref(),
            Some("mitcad-vcs")
        );
        assert_eq!(
            name("path+file:///src/core/mitcad-model#0.2.0").as_deref(),
            Some("mitcad-model")
        );
        assert_eq!(
            name("mitcad-vcs 0.2.0 (path+file:///src/core/vcs)").as_deref(),
            Some("mitcad-vcs")
        );
    }

    const METADATA: &str = r#"{"packages": [
        {"name": "mitcad-model", "id": "path+file:///s/core/model#mitcad-model@0.2.0", "targets": [
            {"kind": ["lib"], "name": "mitcad_model", "test": true},
            {"kind": ["custom-build"], "name": "build-script-build", "test": false},
            {"kind": ["example"], "name": "demo", "test": false},
            {"kind": ["test"], "name": "model", "test": true}]},
        {"name": "mitcad-vcs", "id": "path+file:///s/core/vcs#mitcad-vcs@0.2.0", "targets": [
            {"kind": ["lib"], "name": "mitcad_vcs", "test": true}]},
        {"name": "mitcad-notests", "id": "path+file:///s/core/n#mitcad-notests@0.2.0", "targets": [
            {"kind": ["lib"], "name": "mitcad_notests", "test": false}]}
    ]}"#;

    fn message(package: &str, kind: &str, name: &str, test: bool) -> String {
        format!(
            "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///s/core/x#{package}@0.2.0\",\"manifest_path\":\"/s/core/x/Cargo.toml\",\"target\":{{\"kind\":[\"{kind}\"],\"name\":\"{name}\"}},\"profile\":{{\"test\":{test}}},\"executable\":\"/t/debug/deps/{name}-0123\"}}\n"
        )
    }

    #[test]
    fn the_test_targets_come_from_the_metadata() {
        let wanted = expected(METADATA).unwrap();
        assert_eq!(
            wanted["mitcad-model"].iter().collect::<Vec<_>>(),
            vec!["lib mitcad_model", "test model"]
        );
        assert!(wanted["mitcad-notests"].is_empty());
    }

    #[test]
    fn the_packages_that_link_the_bridge_are_found() {
        // mitcad-ffi links the C++ side; mitcad-app-glue depends on it,
        // mitcad-app-tests on that (as a dev-dependency); mitcad-native
        // builds native code of its own; mitcad-model and mitcad-vcs (an
        // external crate with a `links` key among their dependencies is
        // not the bridge) do neither.
        const BRIDGES: &str = r#"{"packages": [
            {"name": "mitcad-ffi", "links": null, "targets": [{"kind": ["staticlib"], "name": "mitcad_ffi"}],
             "dependencies": [{"name": "mitcad-model", "kind": null}, {"name": "cxx", "kind": null}]},
            {"name": "mitcad-app-glue", "targets": [{"kind": ["lib"], "name": "glue", "test": true}],
             "dependencies": [{"name": "mitcad-ffi", "kind": null}]},
            {"name": "mitcad-app-tests", "targets": [{"kind": ["test"], "name": "app", "test": true}],
             "dependencies": [{"name": "mitcad-app-glue", "kind": "dev"}]},
            {"name": "mitcad-native", "links": "native", "targets": [
                {"kind": ["lib"], "name": "native", "test": true},
                {"kind": ["custom-build"], "name": "build-script-build", "test": false}],
             "dependencies": []},
            {"name": "mitcad-model", "targets": [{"kind": ["lib"], "name": "mitcad_model", "test": true}],
             "dependencies": [{"name": "serde", "kind": null}, {"name": "libz-sys", "kind": null}]},
            {"name": "mitcad-vcs", "targets": [{"kind": ["lib"], "name": "mitcad_vcs", "test": true}],
             "dependencies": [{"name": "mitcad-model", "kind": null}]}
        ]}"#;
        let found = bridged(BRIDGES).unwrap();
        assert_eq!(
            found.iter().map(String::as_str).collect::<Vec<_>>(),
            vec![
                "mitcad-app-glue",
                "mitcad-app-tests",
                "mitcad-ffi",
                "mitcad-native"
            ]
        );
        // A build script alone counts too.
        let script = r#"{"packages": [{"name": "mitcad-gen", "targets": [
            {"kind": ["custom-build"], "name": "build-script-build"}]}]}"#;
        assert!(bridged(script).unwrap().contains("mitcad-gen"));
        // The workspace reads both.
        let w = workspace(METADATA).unwrap();
        assert!(w.targets["mitcad-model"].contains("test model"));
        // mitcad-model has a build script in METADATA.
        assert!(w.bridged.contains("mitcad-model"));
        assert!(!w.bridged.contains("mitcad-vcs"));
        assert!(bridged("not json").is_err());
    }

    #[test]
    fn a_package_is_complete_once_each_test_binary_is_linked() {
        let mut watch = Watch::new("debug", expected(METADATA).unwrap());
        assert!(watch.knows("mitcad-model"));
        assert!(!watch.knows("mitcad-notests"));
        // A library built for the others (not as a test) and a build
        // script's run are no test binaries.
        let mut text = message("mitcad-model", "lib", "mitcad_model", false);
        text.push_str("{\"reason\":\"build-script-executed\",\"package_id\":\"x\"}\n");
        text.push_str(&message("mitcad-model", "lib", "mitcad_model", true));
        assert!(watch.feed(&text).is_empty());
        assert!(!watch.complete("mitcad-model"));
        let done = watch.feed(&message("mitcad-model", "test", "model", true));
        assert_eq!(done, vec!["mitcad-model".to_owned()]);
        assert!(watch.complete("mitcad-model"));
        // Seen again (cargo prints every unit, fresh or not): not again.
        assert!(
            watch
                .feed(&message("mitcad-model", "test", "model", true))
                .is_empty()
        );
        assert_eq!(
            watch.table("mitcad-model"),
            "mitcad-model\t/s/core/x\tlib mitcad_model\t/t/debug/deps/mitcad_model-0123\n\
             mitcad-model\t/s/core/x\ttest model\t/t/debug/deps/model-0123\n"
        );
        // A package the metadata does not name waits for the build's end.
        assert!(
            watch
                .feed(&message("mitcad-other", "lib", "o", true))
                .is_empty()
        );
    }

    #[test]
    fn a_crates_test_names_the_files_it_reads() {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-crates-reads-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().replace('\\', "/");
        let linked = path("model-0123");
        let gone = path("model-tests-4567");
        fs::write(&linked, "").unwrap();
        let line = |package: &str, target: &str, binary: &str| {
            format!("{package}\t/s/core/x\t{target}\t{binary}\n")
        };
        let list = path("tests-debug.tsv");
        let mut text = line("mitcad-model", "lib mitcad_model", &linked);
        text.push_str(&line("mitcad-model", "test model", &gone));
        text.push_str(&line("mitcad-vcs", "lib mitcad_vcs", &path("vcs-89ab")));
        fs::write(&list, &text).unwrap();
        assert_eq!(
            binaries(&text, "mitcad-model"),
            vec![PathBuf::from(&linked), PathBuf::from(&gone)]
        );
        assert!(binaries(&text, "mitcad-other").is_empty());
        // A word each (the folder may hold a space).
        let command = |list: &str| -> Vec<String> {
            let mut command = vec!["cmake".to_owned(), format!("-DLIST={list}")];
            command.extend(words(
                "-DTEST_NAME=core.model -P /src/core/cargo-tests.cmake -- run mitcad-model",
            ));
            command
        };
        let run = command(&list);
        // The build's list and the binaries of the package this machine
        // sees (a really missing one is not waited for).
        assert_eq!(
            reads(&run, &[]),
            vec![PathBuf::from(&list), PathBuf::from(&linked)]
        );
        // The crate's own table when the test gets one.
        let table = path("mitcad-model.tsv");
        fs::write(&table, line("mitcad-model", "lib mitcad_model", &linked)).unwrap();
        let env = [(BINARIES.to_owned(), table.clone())];
        assert_eq!(
            reads(&run, &env),
            vec![PathBuf::from(&table), PathBuf::from(&linked)]
        );
        // No table here, or not a crate's test: nothing.
        assert!(reads(&command(&path("absent.tsv")), &[]).is_empty());
        assert!(reads(&words("/b/test_geometry_base geometry_io"), &[]).is_empty());
    }

    #[test]
    fn the_messages_are_read_as_the_file_grows() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-crates-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("debug.json");
        let first = message("mitcad-vcs", "lib", "mitcad_vcs", true);
        // Half a line first: nothing until its end is written.
        let (head, rest) = first.split_at(40);
        fs::write(&file, head).unwrap();
        let mut watch = Watch::new("debug", expected(METADATA).unwrap());
        watch.follow(file.clone());
        assert!(watch.poll().is_empty());
        fs::write(&file, &first).unwrap();
        assert_eq!(rest.len() + head.len(), first.len());
        assert_eq!(watch.poll(), vec!["mitcad-vcs".to_owned()]);
        assert!(watch.poll().is_empty());
        // A new build empties the file and writes it from its start again.
        fs::write(&file, "").unwrap();
        assert!(watch.poll().is_empty());
        fs::write(&file, message("mitcad-model", "lib", "mitcad_model", true)).unwrap();
        assert!(watch.poll().is_empty());
        assert!(watch.table("mitcad-model").contains("lib mitcad_model"));
    }

    #[test]
    fn an_earlier_runs_messages_do_not_count() {
        // mitcad#3021: the run's own build test's messages file still holds
        // the whole of the previous check's build (the check slot's last
        // run), its package complete.
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-crates-earlier-{}",
            std::process::id()
        ));
        let file = dir.join("core.cargo_build").join("debug.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, message("mitcad-vcs", "lib", "mitcad_vcs", true)).unwrap();
        let mut watch = Watch::new("debug", expected(METADATA).unwrap());
        assert!(watch.follow_fresh(file.clone()));
        // Nothing of it counts: the package is not linked by this run.
        assert_eq!(fs::read_to_string(&file).unwrap(), "");
        assert!(watch.poll().is_empty());
        assert!(!watch.complete("mitcad-vcs"));
        // This run's build links it.
        fs::write(&file, message("mitcad-vcs", "lib", "mitcad_vcs", true)).unwrap();
        assert_eq!(watch.poll(), vec!["mitcad-vcs".to_owned()]);
        // A folder that cannot be made (a file in its place): not read.
        let blocked = dir.join("blocker");
        fs::write(&blocked, "").unwrap();
        let mut other = Watch::new("debug", expected(METADATA).unwrap());
        assert!(!other.follow_fresh(blocked.join("debug.json")));
        assert!(other.poll().is_empty());
    }

    #[test]
    fn a_binary_not_yet_there_holds_its_crate() {
        // mitcad#3021: a table naming a binary that is not there yet (a
        // check slot after `cargo clean`); its tests wait for it.
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-crates-unlinked-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().replace('\\', "/");
        let lib = path("mitcad_model-0123");
        let tests = path("model-4567");
        fs::write(&lib, "").unwrap();
        let table = format!(
            "mitcad-model\t/s/core/x\tlib mitcad_model\t{lib}\n\
             mitcad-model\t/s/core/x\ttest model\t{tests}\n\
             mitcad-vcs\t/s/core/x\tlib mitcad_vcs\t{}\n",
            path("never-89ab")
        );
        assert_eq!(
            unlinked(&table, "mitcad-model"),
            Some(PathBuf::from(&tests))
        );
        fs::write(&tests, "").unwrap();
        assert_eq!(unlinked(&table, "mitcad-model"), None);
        // Another package's binaries do not count.
        assert_eq!(unlinked(&table, "mitcad-other"), None);
    }
}
