#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Which ctests tools/check-all.sh runs: those whose sources changed.

Each test gets a fingerprint, a digest of the contents of what it depends
on, found from the build itself rather than from a list kept by hand:

- its own registration (command, properties; the checkout's and the build
  folder's paths left out, so that checkouts share the fingerprints);
- the files and folders of the source tree its command names (a cli
  test's JSON script, a cmake -P script, a design);
- the files and folders it declares it reads (ctest's REQUIRED_FILES):
  repo.translations names app/translations/languages.txt and reads the
  catalogues beside it, so it declares that folder (mitcad#4815). Unlike a
  file the command names, a declared one still counts for the targets
  whose folder holds it;
- for each executable its command names (the test program, mitcad-cli
  as -DCLI=..., ...), the CMake targets it is built from, through their
  dependencies (CMake's file API, codemodel-v2): each target's folder
  (every file under it, less the folders of other CMake directories and
  of Rust crates, and less the files that tests name: a cli test's JSON
  counts only for its test), its listed sources, and for a crate that
  Corrosion builds (cargo-build_<crate>) the crate's Rust closure, and
  for a target that links a Rust library by its file (RUST_LINKED: the
  bridge, with mold, has no dependency on the cargo build) that library's
  Rust closure (a program over the shared core of a Linux debug build,
  SHARED_CORE, counts with the core's libraries it names, not with the
  whole shared library); with them the build files (BUILD_FILES, excluding
  UI test registrations), the compiler and the build's options;
- for a crate's tests (core/cargo-tests.cmake run <package>, the fixture
  build, the doctests' cargo test --doc -p ..., a script that runs them
  through its -DRUNNER=<core/cargo-tests.cmake> for its
  -DPACKAGE=<package>,...: core/fea/gpu-check.cmake, mitcad#7063) the Rust
  closure of each package: the folders of the workspace crates it depends on (with dev-
  dependencies at the top), the files they include with include_str! or
  include_bytes!, the modules they take in from outside their folder with
  #[path = "..."] (mitcad#6482), the resolved external crates with their
  versions and features (cargo metadata) and RUST_FILES;
- for a script run by an interpreter (bash, python) the files beside it;
- for cargo-deny the workspace's manifests, its lock and deny.toml;
- the fingerprints of the fixtures the test requires.

A test whose command is none of these (an unknown program), or one in
WHOLE_TREE, depends on the whole tree; so does every test when the file
API's reply is missing (a build configured before check-all asked for it).
Markdown documents count for no test except through an include_str! (the
MCP server embeds the API reference's topic files).

  ctest-fingerprints.py plan --source DIR --build DIR --passed DIR
      [--mode auto|all] [--exclude REGEX] [--force NAME]... [--forced-only]
      [--extra-slow leave|add|only] [--explain NAME]...
    prints a line per test: name, run or skip, fingerprint, reason. A test
    runs when its fingerprint is not among those it passed with
    (<passed>/<name>), unless it is in FULL_ONLY (long and seldom
    affected: only with --mode all). Forced tests (named in check-all's
    --only) always run; with --forced-only no other test is listed. A test
    labelled extra-slow (EXTRA_SLOW, mitcad#5264) is skipped in every mode
    ("extra-slow (changed)" when its fingerprint would have run it) unless
    --extra-slow add (then it is planned as any other test) or only (then
    only the extra-slow tests run, whatever changed). A test labelled
    every-check (EVERY_CHECK, mitcad#5411) runs where a pass with its
    fingerprint would skip it ("every check").
      [--categories LIST --categories-file FILE [--changes DIFF]]
    with --categories (mitcad#4909) a test whose category
    (tools/test-categories.tsv; a test not in it is in "bundle") is not in
    LIST is skipped ("category <name>"), in every mode, unless named in
    --only or unless its own files changed (DIFF: git diff -U0 of the
    checked tree against the branch it is checked for): the files its
    command and REQUIRED_FILES name, the sources its registration file of
    its own adds with target_sources (a bundled test's source, mitcad#5881),
    or the lines of its registration (a changed line that names it, or its
    add_test call). Such a test runs
    ("category <name>, own files changed").
  ctest-fingerprints.py record --plan FILE --log FILE --passed DIR
    keeps the fingerprint of each test the ctest log shows passed.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

# Tests that check the whole tree (every source file's licence header).
WHOLE_TREE = {"repo.spdx"}
# Files no folder walk counts (a script's files beside it, a target's folder,
# the whole tree): the test categories (mitcad#4909), so that moving a test
# between categories does not run it again; a test that names the file
# (REQUIRED_FILES: the tests that check it) still counts it. As the Rust
# twin, tools/testrun/src/fingerprint.rs, NO_INPUT.
NO_INPUT = {"tools/test-categories.tsv"}
# Tests that run only in the full check (--mode all, check-all --full):
# long, and seldom what a change breaks.
FULL_ONLY = {"app.appimage", "core.doctests_release",
             # The whole .sldprt corpus read in twelve shards: containers, XT
             # bodies, feature histories, mates (mitcad#2929, mitcad#2930).
             *(f"sldprt.corpus_reads.{i}" for i in range(1, 13))}
# The ctest label of the tests that run only on request (mitcad#5264): never
# in a check of its own accord, not even the full one; check-all
# --extra-slow adds them, --only-extra-slow runs only them.
EXTRA_SLOW = "extra-slow"
# The ctest label of the tests that run in every check, whatever passed
# (mitcad#5411): a test that follows an open ticket's goal by what each run
# prints and writes (a count of items still falling back, a layer's input
# written for a port patch), which passes while the goal is not met yet;
# skipped after a pass with the same sources, a bundle's second check
# printed nothing of it, and the next bundle's run wrote over the files the
# first one wrote. Its category and the extra-slow label still leave it out.
EVERY_CHECK = "every-check"
# What every C++ build depends on beyond its targets' folders.
BUILD_FILES = ["CMakeLists.txt", "CMakePresets.json", "cmake", "triplets", "vcpkg.json",
               "third_party", "rust-toolchain.toml"]
# What every Rust build depends on beyond its crates.
RUST_FILES = ["rust-toolchain.toml", "core/Cargo.toml", "core/.cargo"]
# The CMake targets that link a Rust library, by the library's crate. With
# mold the bridge links the library by its file (MITCAD_RUST_LINK_ONLY,
# core/CMakeLists.txt), so no target of the bridge's closure depends on
# cargo-build_mitcad_ffi; every program with the bridge (mitcad-cli, the
# application, test_core_bridge, ...) is still built from the crate's
# closure (mitcad#4428).
RUST_LINKED = {"mitcad_bridge": "mitcad_ffi"}
# The shared library a Linux debug build links the core into once
# (cmake/SharedCore.cmake, mitcad#2042). It holds more than each program over
# it uses, so a program's closure does not go through it: the program keeps a
# dependency on each of the core's libraries it names (the geometry, the
# bridge), which says what it is built from. A change in core/model runs no
# test of the geometry alone. A test that names the library's own file is
# built from all of it.
SHARED_CORE = "mitcad_core"
# The test categories (mitcad#4909): where a test runs. "bundle" is every
# check's, "twice-daily" the category the two carrying bundle checks a day
# run with the rest. A test with no line of its own follows the longest
# "<beginning>*" line that fits its name, and "*" fits every name (without
# such a line: bundle). The file's other words declare numbered groups
# (<stem>.<number>): "family" (numbered parts of one test, which change
# category only as a whole, by a "<stem>.*" line) or "distinct" (distinct
# tests that only share a stem).
CATEGORIES = ("bundle", "twice-daily")
GROUP_KINDS = ("family", "distinct")
NUMBERED = re.compile(r"^(.+)\.(\d+)$")
INTERPRETERS = re.compile(r"^(bash|sh|python[0-9.]*)(\.exe)?$")
INCLUDE = re.compile(rb'include_(?:str|bytes)!\s*\(\s*"([^"]+)"')
MODULE = re.compile(rb'#\s*\[\s*path\s*=\s*"([^"]+)"')
OPTIONS = re.compile(r"^(MITCAD_[A-Z0-9_]+:BOOL|CMAKE_BUILD_TYPE:STRING)=")


def md5(data):
    return hashlib.md5(data).hexdigest()


def posix(path):
    """A relative path with forward slashes, on every platform (as the
    Rust twin in tools/testrun writes them)."""
    return path.replace(os.sep, "/") if os.sep != "/" else path


class Tree:
    """The source tree's files and their digests, by path relative to it
    (forward slashes)."""

    def __init__(self, source, build):
        self.source = os.path.realpath(source)
        self.build = os.path.realpath(build)
        self.digests = {}
        # Folders that are not walked into: other CMake directories and
        # Rust crates (each has a fingerprint of its own).
        self.cmake_dirs = set()
        self.crate_dirs = set()
        # Files that tests name, which count only for those tests.
        self.test_files = set()

    def rel(self, path):
        """path relative to the source tree, or None outside it (or in the
        build folder)."""
        path = os.path.realpath(path)
        if path == self.build or path.startswith(self.build + os.sep):
            return None
        if path == self.source:
            return "."
        if path.startswith(self.source + os.sep):
            return posix(os.path.relpath(path, self.source))
        return None

    def abs(self, rel):
        return os.path.join(self.source, rel)

    def digest(self, rel):
        if rel not in self.digests:
            try:
                with open(self.abs(rel), "rb") as f:
                    self.digests[rel] = md5(f.read())
            except OSError:
                self.digests[rel] = "missing"
        return self.digests[rel]

    def skipped_dir(self, rel, top):
        name = os.path.basename(rel)
        if name.startswith(".") and rel != top or name == "__pycache__":
            return True
        if os.path.realpath(self.abs(rel)) == self.build or rel == "build":
            return True
        if rel == top:
            return False
        if name == "target" and os.path.exists(os.path.join(self.abs(rel), "..", "Cargo.toml")):
            return True
        return False

    def files(self, rel, *, nested=True, flat=False, docs=False, test_files=True):
        """The files under rel (a file: itself), sorted. nested=False stops at
        other CMake directories and crates; flat: only rel's own files."""
        path = self.abs(rel)
        if os.path.isfile(path):
            return [rel]
        if not os.path.isdir(path):
            return []
        found = []
        for current, dirs, names in os.walk(path):
            crel = posix(os.path.relpath(current, self.source))
            keep = []
            for d in dirs:
                drel = posix(os.path.normpath(os.path.join(crel, d)))
                if flat or self.skipped_dir(drel, rel):
                    continue
                if not nested and (drel in self.cmake_dirs or drel in self.crate_dirs or
                                   os.path.exists(os.path.join(current, d, "Cargo.toml"))):
                    continue
                keep.append(d)
            dirs[:] = keep
            for n in names:
                frel = posix(os.path.normpath(os.path.join(crel, n)))
                if frel in NO_INPUT:
                    continue
                if not docs and n.endswith(".md"):
                    continue
                if not test_files and frel in self.test_files:
                    continue
                found.append(frel)
        return sorted(found)

    def lines(self, rels):
        return [f"{r} {self.digest(r)}" for r in rels]


class Cargo:
    """The workspace's crates and their resolved dependencies."""

    def __init__(self, tree, meta=None):
        """meta: this `cargo metadata` output instead of running cargo."""
        self.tree = tree
        self.ok = False
        self.memo = {}
        manifest = tree.abs("core/Cargo.toml")
        if meta is None:
            try:
                out = subprocess.run(["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
                                      "--manifest-path", manifest],
                                     capture_output=True, check=True, timeout=300).stdout
                meta = json.loads(out)
            except (OSError, subprocess.SubprocessError, ValueError):
                return
        self.packages = {p["id"]: p for p in meta["packages"]}
        self.nodes = {n["id"]: n for n in (meta.get("resolve") or {}).get("nodes", [])}
        self.by_name = {}
        self.by_lib = {}
        for pid in meta["workspace_members"]:
            p = self.packages[pid]
            self.by_name[p["name"]] = pid
            # Corrosion names its targets after the crate's library or
            # program (cargo-build_mitcad_ffi, cargo-build_mitcad-release).
            for t in p["targets"]:
                if any(k in ("lib", "staticlib", "cdylib", "rlib", "bin") for k in t["kind"]):
                    self.by_lib[t["name"].replace("-", "_")] = pid
        for p in self.packages.values():
            if p["source"] is None:
                rel = tree.rel(os.path.dirname(p["manifest_path"]))
                if rel:
                    tree.crate_dirs.add(rel)
        self.ok = True

    def source_lines(self, files):
        """The files, what their Rust sources include, and the modules they
        take in with #[path = "..."] from elsewhere (mitcad#6482), which are
        read as the files are."""
        lines = []
        queue = list(files)
        counted = set(queue)
        for f in queue:  # grows by the modules found
            lines.append(f"{f} {self.tree.digest(f)}")
            if not f.endswith(".rs"):
                continue
            try:
                with open(self.tree.abs(f), "rb") as handle:
                    text = handle.read()
            except OSError:
                continue
            folder = os.path.dirname(self.tree.abs(f))
            for m in INCLUDE.finditer(text):
                trel = self.tree.rel(os.path.join(folder, m.group(1).decode()))
                if trel:
                    lines.append(f"{f} includes {trel} {self.tree.digest(trel)}")
            for m in MODULE.finditer(text):
                trel = self.tree.rel(os.path.join(folder, m.group(1).decode()))
                if trel and trel not in counted:
                    counted.add(trel)
                    queue.append(trel)
        return lines

    def crate_lines(self, rel):
        """A workspace crate's files and what its sources take in."""
        return self.source_lines(self.tree.files(rel, nested=False))

    def closure(self, name, dev):
        """The lines of a package's Rust closure (dev: with its
        dev-dependencies), or None for an unknown package."""
        key = (name, dev)
        if key in self.memo:
            return self.memo[key]
        if not self.ok:
            # Without cargo's resolution: the whole workspace and its lock.
            lines = self.source_lines(self.tree.files("core") + ["core/Cargo.lock"])
            self.memo[key] = lines
            return lines
        pid = self.by_name.get(name) or self.by_lib.get(name.replace("-", "_"))
        if pid is None:
            return None
        lines = []
        seen = set()
        stack = [(pid, True)]
        while stack:
            current, top = stack.pop()
            if current in seen:
                continue
            seen.add(current)
            p = self.packages[current]
            node = self.nodes.get(current, {})
            features = ",".join(sorted(node.get("features", [])))
            if p["source"] is None:
                rel = self.tree.rel(os.path.dirname(p["manifest_path"]))
                lines.append(f"crate {p['name']} {features}")
                lines += self.crate_lines(rel) if rel else []
            else:
                lines.append(f"external {p['name']} {p['version']} {p['source']} {features}")
            for dep in node.get("deps", []):
                kinds = {k.get("kind") for k in dep.get("dep_kinds", [])}
                if (top and dev) or None in kinds or "build" in kinds:
                    stack.append((dep["pkg"], False))
        lines += self.tree.lines(f for r in RUST_FILES for f in self.tree.files(r))
        self.memo[key] = sorted(lines)
        return self.memo[key]


class CMake:
    """The build's targets (CMake's file API) and options."""

    def __init__(self, tree, build):
        self.tree = tree
        self.ok = False
        self.targets = {}
        self.artifacts = {}
        self.toolchain = []
        self.options = []
        self.memo = {}
        reply = os.path.join(build, ".cmake", "api", "v1", "reply")
        try:
            index_name = max(n for n in os.listdir(reply) if n.startswith("index-"))
            index = self.load(reply, index_name)
            codemodel = toolchains = None
            for obj in index["objects"]:
                if obj["kind"] == "codemodel":
                    codemodel = self.load(reply, obj["jsonFile"])
                elif obj["kind"] == "toolchains":
                    toolchains = self.load(reply, obj["jsonFile"])
            config = codemodel["configurations"][0]
        except (OSError, ValueError, KeyError, TypeError, IndexError):
            return
        dirs = [d["source"] for d in config["directories"]]
        for d in dirs:
            tree.cmake_dirs.add(posix(os.path.normpath(d)))
        for ref in config["targets"]:
            t = self.load(reply, ref["jsonFile"])
            t["dir"] = posix(os.path.normpath(dirs[ref["directoryIndex"]]))
            self.targets[t["id"]] = t
            for a in t.get("artifacts", []):
                path = a["path"] if os.path.isabs(a["path"]) else os.path.join(build, a["path"])
                self.artifacts[os.path.realpath(path)] = t["id"]
        for tc in (toolchains or {}).get("toolchains", []):
            c = tc.get("compiler", {})
            self.toolchain.append(f"toolchain {tc.get('language')} {c.get('id')} {c.get('version')}")
        try:
            with open(os.path.join(build, "CMakeCache.txt"), encoding="utf-8", errors="replace") as f:
                self.options = sorted("option " + line.strip() for line in f if OPTIONS.match(line))
        except OSError:
            pass
        self.ok = True

    @staticmethod
    def load(reply, name):
        with open(os.path.join(reply, name), encoding="utf-8") as f:
            return json.load(f)

    def closure(self, tid):
        seen = []
        stack = [tid]
        while stack:
            current = stack.pop()
            if current in seen or current not in self.targets:
                continue
            if current != tid and self.targets[current].get("name") == SHARED_CORE:
                continue
            seen.append(current)
            stack += [d["id"] for d in self.targets[current].get("dependencies", [])]
        return seen

    def dir_lines(self, rel):
        if ("dir", rel) not in self.memo:
            if rel == ".":
                # Self-registering UI tests do not build any target. On the
                # registering platform their own CTest commands and properties
                # already contribute to their fingerprints.
                files = (f for path in BUILD_FILES for f in self.tree.files(path)
                         if not f.startswith("cmake/ui-tests/"))
            else:
                files = self.tree.files(rel, nested=False, test_files=False)
            self.memo[("dir", rel)] = self.tree.lines(files)
        return self.memo[("dir", rel)]

    def target_lines(self, tid, cargo):
        """The lines of what a target is built from, through its
        dependencies."""
        if tid in self.memo:
            return self.memo[tid]
        lines = set(self.toolchain) | set(self.options)
        for current in self.closure(tid):
            t = self.targets[current]
            lines.add(f"target {t['name']} {t['type']} {t['dir']}")
            lines.update(self.dir_lines(t["dir"]))
            for s in t.get("sources", []):
                if s.get("isGenerated"):
                    continue
                rel = self.tree.rel(s["path"] if os.path.isabs(s["path"]) else self.tree.abs(s["path"]))
                if rel:
                    lines.add(f"{rel} {self.tree.digest(rel)}")
            m = re.match(r"^_?cargo-build_(.+)$", t["name"])
            linked = m.group(1) if m else RUST_LINKED.get(t["name"])
            if linked:
                crate = cargo.closure(linked, dev=False)
                lines.update(crate if crate is not None else ["unknown crate " + linked])
        lines.update(self.dir_lines("."))
        self.memo[tid] = sorted(lines)
        return self.memo[tid]


def properties(test):
    return {p["name"]: p["value"] for p in test.get("properties", [])}


def test_strings(test):
    """The command's words and the environment's values."""
    words = list(test.get("command", []))
    env = properties(test).get("ENVIRONMENT", [])
    words += [e.split("=", 1)[1] for e in env if "=" in e]
    return words


def read_paths(test):
    """The files and folders the test declares it reads (REQUIRED_FILES):
    the folder of the data its command names, when it reads more of that
    folder than the named file (mitcad#4815)."""
    value = properties(test).get("REQUIRED_FILES", [])
    return [v for v in value.split(";") if v] if isinstance(value, str) else list(value)


def path_value(word):
    m = re.match(r"^-D[A-Za-z0-9_]+(?::[A-Z]+)?=(.*)$", word)
    return m.group(1) if m else word


def cargo_packages(command):
    """(packages, dev) a crate test runs, or None for another command."""
    names = [os.path.basename(w) for w in command]
    if "cargo-tests.cmake" in names and "--" in command:
        rest = command[command.index("--") + 1:]
        if rest and rest[0] in ("run", "parts") and len(rest) > 1:
            return [rest[1]]
        if rest and rest[0] in ("build", "doc"):
            return [w for w in rest[1:] if not w.startswith("-")]
    elif any(w.startswith("-DRUNNER=") and n == "cargo-tests.cmake" for w, n in zip(command, names)):
        # A script that runs the crates' tests itself (mitcad#7063).
        return [p for w in command if w.startswith("-DPACKAGE=") for p in path_value(w).split(",") if p]
    if command and re.match(r"^cargo(\.exe)?$", names[0]) and "--doc" in command:
        return [command[i + 1] for i, w in enumerate(command[:-1]) if w in ("-p", "--package")]
    return None


def normalized(test, tree):
    """The test's registration without the checkout's and build's paths."""
    text = json.dumps({"command": test.get("command", []), "properties": test.get("properties", [])},
                      sort_keys=True)
    return text.replace(tree.build, "<build>").replace(tree.source, "<source>")


def fingerprint_lines(tests, tree, cmake, cargo):
    """A function giving what a test's fingerprint is made of (its lines,
    with its fixtures'), for the tests of ctest's listing."""
    # The files tests name.
    for test in tests:
        for word in test_strings(test):
            value = path_value(word)
            if os.path.isabs(value) and os.path.isfile(value):
                rel = tree.rel(value)
                if rel:
                    tree.test_files.add(rel)
    whole = None
    own = {}
    for test in tests:
        name = test["name"]
        lines = ["test " + normalized(test, tree)]
        command = test.get("command", [])
        known = False
        packages = cargo_packages(command)
        if packages is not None:
            known = True
            for package in packages:
                crate = cargo.closure(package, dev=True)
                lines += crate if crate is not None else ["unknown crate " + package]
        if name in WHOLE_TREE:
            known = False
        elif command and re.match(r"^cargo-deny(\.exe)?$", os.path.basename(command[0])):
            # The dependency policy: the manifests, the lock and the policy.
            known = True
            lines += tree.lines(f for f in tree.files("core")
                                if os.path.basename(f) in ("Cargo.toml", "Cargo.lock", "deny.toml"))
        elif command and os.path.realpath(command[0]) in cmake.artifacts:
            known = True
        elif command and re.match(r"^(cmake|ctest|cargo)(\.exe)?$", os.path.basename(command[0])):
            known = True
        interpreter = bool(command) and INTERPRETERS.match(os.path.basename(command[0]))
        if interpreter and name not in WHOLE_TREE:
            known = True
        for word in test_strings(test) + read_paths(test):
            value = path_value(word)
            if not os.path.isabs(value):
                continue
            real = os.path.realpath(value)
            if real in cmake.artifacts:
                lines += cmake.target_lines(cmake.artifacts[real], cargo)
                continue
            rel = tree.rel(real)
            if not rel or rel == ".":
                continue
            lines += tree.lines(tree.files(rel))
            if interpreter and real.endswith((".py", ".sh")):
                lines += tree.lines(tree.files(os.path.dirname(rel), flat=True))
        if not known or not cmake.ok:
            if whole is None:
                whole = tree.lines(tree.files("."))
            lines += whole
        own[name] = lines
    # The fixtures a test requires, through their setups. Not the fixtures
    # that build the crates' test binaries (cargo-tests.cmake build): a
    # crate's test depends on its own closure, not on every crate's.
    setups = {}
    for test in tests:
        command = test.get("command", [])
        if (cargo_packages(command) is not None and "--" in command and
                command[command.index("--") + 1:][:1] == ["build"]):
            continue
        for fixture in properties(test).get("FIXTURES_SETUP", []):
            setups.setdefault(fixture, []).append(test["name"])
    required = {t["name"]: properties(t).get("FIXTURES_REQUIRED", []) for t in tests}

    def with_fixtures(name, seen):
        lines = list(own[name])
        for fixture in required.get(name, []):
            for setup in setups.get(fixture, []):
                if setup not in seen and setup != name:
                    seen.add(setup)
                    lines += [f"fixture {fixture} {setup} {md5(chr(10).join(with_fixtures(setup, seen)).encode())}"]
        return sorted(set(lines))

    return lambda name: with_fixtures(name, {name}) if name in own else None


class Categories:
    """tools/test-categories.tsv (mitcad#4909): a line per test, family or
    beginning of names, "<name, stem.* or beginning*> TAB <category or group
    kind> TAB <since> TAB <reason>"; # comments. names: {name: category},
    families: {stem: category} of the declared families' "<stem>.*" lines,
    patterns: {beginning: category} of the other lines that end in "*" (""
    of the line "*", the default), groups: {stem: "family" | "distinct"};
    problems: the lines that say nothing valid, one text each."""

    def __init__(self, text=""):
        self.names, self.families, self.groups, self.problems = {}, {}, {}, []
        self.patterns = {}
        for number, line in enumerate(text.splitlines(), 1):
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            fields = line.split("\t")
            name, word = fields[0].strip(), (fields[1].strip() if len(fields) > 1 else "")
            stem = name[:-2] if name.endswith(".*") else None
            if word in GROUP_KINDS and stem:
                self.groups[stem] = word
            elif word in CATEGORIES and name.endswith("*") and "*" not in name[:-1]:
                self.patterns[name[:-1]] = word
            elif word in CATEGORIES and name and "*" not in name:
                self.names[name] = word
            else:
                self.problems.append(f"line {number}: {line.strip()}")
        # A family's declaration may stand after its category's line.
        for stem, kind in self.groups.items():
            if kind == "family" and stem + "." in self.patterns:
                self.families[stem] = self.patterns.pop(stem + ".")
        for name in self.names:
            m = NUMBERED.match(name)
            if m and self.groups.get(m.group(1)) == "family":
                self.problems.append(f"{name} is a part of the family {m.group(1)}.*, which moves only as a whole")

    @classmethod
    def read(cls, path):
        try:
            with open(path, encoding="utf-8") as f:
                return cls(f.read())
        except OSError:
            return cls()

    def of(self, name):
        """The test's category: its own line, else that of the longest
        beginning that fits, else bundle. A part of a family has no line of
        its own: the family's counts for it."""
        m = NUMBERED.match(name)
        if m and self.groups.get(m.group(1)) == "family":
            if m.group(1) in self.families:
                return self.families[m.group(1)]
        elif name in self.names:
            return self.names[name]
        fits = [beginning for beginning in self.patterns if name.startswith(beginning)]
        return self.patterns[max(fits, key=len)] if fits else "bundle"


def read_changes(path):
    """{path: [(first, last) new-side line ranges, ...], ...} and the changed
    lines' texts by path, from `git diff -U0` output: what the checked tree
    changes."""
    ranges, texts = {}, {}
    current = None
    hunk = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            lines = f.read().splitlines()
    except OSError:
        return ranges, texts
    old = None
    for line in lines:
        if line.startswith("--- "):
            old = line[6:] if line.startswith("--- a/") else None
            continue
        if line.startswith("+++ "):
            current = line[6:] if line.startswith("+++ b/") else old
            if current:
                ranges.setdefault(current, [])
                texts.setdefault(current, [])
            continue
        if current is None:
            continue
        m = hunk.match(line)
        if m:
            first = int(m.group(1))
            count = 1 if m.group(2) is None else int(m.group(2))
            ranges[current].append((first, first + max(count, 1) - 1))
        elif line.startswith(("+", "-")):
            texts[current].append(line[1:])
    return ranges, texts


def registration(test, graph, tree):
    """[(file, line), ...] of the test's registration: its add_test call (the
    backtrace's own node) and the calls that led there (the node's parents:
    a function or macro's call site), each file relative to the source tree."""
    out, seen = [], set()
    try:
        index = test["backtrace"]
        while index is not None and index not in seen:
            seen.add(index)
            node = graph["nodes"][index]
            path = graph["files"][node["file"]]
            rel = tree.rel(path if os.path.isabs(path) else tree.abs(path))
            if rel:
                out.append((rel, node.get("line", 0)))
            index = node.get("parent")
    except (KeyError, IndexError, TypeError):
        pass
    return out


TARGET_SOURCES = re.compile(r"\btarget_sources\s*\(", re.IGNORECASE)
SOURCE_KEYWORDS = {"PRIVATE", "PUBLIC", "INTERFACE", "FILE_SET", "TYPE", "BASE_DIRS", "FILES",
                   "HEADERS", "CXX_MODULES"}


def cmake_arguments(text):
    """The words of a CMake argument list (quotes removed), comments left out."""
    words, word, quoted, i = [], [], False, 0
    while i < len(text):
        c = text[i]
        if quoted:
            if c == "\\" and i + 1 < len(text):
                word.append(text[i + 1])
                i += 1
            elif c == '"':
                quoted = False
            else:
                word.append(c)
        elif c == '"':
            quoted = True
        elif c == "#":
            while i < len(text) and text[i] != "\n":
                i += 1
            continue
        elif c.isspace():
            if word:
                words.append("".join(word))
                word = []
        else:
            word.append(c)
        i += 1
    if word:
        words.append("".join(word))
    return words


def target_sources_calls(text):
    """[(target, [source word, ...]), ...] of the text's target_sources(...)
    calls, the scope and file-set keywords left out."""
    calls = []
    for m in TARGET_SOURCES.finditer(text):
        start = m.start()
        line_start = text.rfind("\n", 0, start) + 1
        if "#" in text[line_start:start]:
            continue
        depth, quoted, i = 1, False, m.end()
        while i < len(text) and depth:
            c = text[i]
            if quoted:
                if c == "\\":
                    i += 1
                elif c == '"':
                    quoted = False
            elif c == '"':
                quoted = True
            elif c == "#":
                end = text.find("\n", i)
                i = len(text) if end < 0 else end
                continue
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            i += 1
        words = cmake_arguments(text[m.end():i - 1])
        if words:
            calls.append((words[0], [w for w in words[1:] if w not in SOURCE_KEYWORDS]))
    return calls


def registered_sources(test, graph, tree):
    """The source files the test's registration file of its own adds to a
    target with target_sources(...) (mitcad#5881: a bundled test's
    <folder>/<stem>.cmake adds its test file to the bundle beside its
    add_test), each relative to the source tree. A relative path is resolved
    as CMake resolves it, against the current source directory: that of the
    nearest CMakeLists.txt among the calls that led to the add_test (the one
    that includes the file), else the file's own folder. A directory's
    CMakeLists.txt is no registration of its own (its sources serve every
    test and target it holds), so its target_sources do not count; neither
    does a word with another variable or a generator expression."""
    sites = registration(test, graph, tree)
    if not sites:
        return []
    own = sites[0][0]
    if os.path.basename(own) == "CMakeLists.txt":
        return []
    try:
        with open(tree.abs(own), encoding="utf-8", errors="replace") as f:
            text = f.read()
    except OSError:
        return []
    lists = [p for p, _ in sites[1:] if os.path.basename(p) == "CMakeLists.txt"]
    current = os.path.dirname(lists[0]) if lists else os.path.dirname(own)
    roots = {"CMAKE_CURRENT_SOURCE_DIR": current, "CMAKE_CURRENT_LIST_DIR": os.path.dirname(own),
             "CMAKE_SOURCE_DIR": "", "PROJECT_SOURCE_DIR": ""}
    out = []
    for _target, words in target_sources_calls(text):
        for word in words:
            base = current
            m = re.match(r"^\$\{(\w+)\}/(.*)$", word)
            if m:
                if m.group(1) not in roots:
                    continue
                base, word = roots[m.group(1)], m.group(2)
            if "$" in word or not word or os.path.isabs(word):
                continue
            rel = posix(os.path.normpath(os.path.join(base, word)))
            if rel != "." and not rel.startswith("../") and rel not in out:
                out.append(rel)
    return out


def own_crates(test, tree, cargo):
    """The folders of the crates whose tests the test runs (core.*: its
    command names the package, not the folder)."""
    if cargo is None or not cargo.ok:
        return []
    ids = [cargo.by_name.get(name) for name in cargo_packages(test.get("command") or [""]) or []]
    folders = [tree.rel(os.path.dirname(cargo.packages[pid]["manifest_path"])) for pid in ids if pid]
    return [folder for folder in folders if folder and folder != "."]


def own_changed(test, graph, tree, changes, cargo=None):
    """Whether the checked tree changes the test's own files: what its
    command and REQUIRED_FILES name (a folder: anything under it), the
    crate whose tests it runs (own_crates), the sources its registration
    file of its own adds with target_sources (registered_sources), or its
    registration (a changed line naming it, or the line of its add_test
    call or of a call that led there)."""
    ranges, texts = changes
    if not ranges:
        return False
    for word in test_strings(test) + read_paths(test):
        value = path_value(word)
        if not os.path.isabs(value):
            continue
        rel = tree.rel(os.path.realpath(value))
        if not rel or rel == ".":
            continue
        if any(p == rel or p.startswith(rel + "/") for p in ranges):
            return True
    if any(rel in ranges for rel in registered_sources(test, graph, tree)):
        return True
    if any(p.startswith(folder + "/") for folder in own_crates(test, tree, cargo) for p in ranges):
        return True
    named = re.compile(r"(?<![\w.-])" + re.escape(test["name"]) + r"(?![\w.-])")
    for path, line in registration(test, graph, tree):
        if path not in ranges:
            continue
        if any(first <= line <= last for first, last in ranges[path]):
            return True
        if any(named.search(text) for text in texts.get(path, [])):
            return True
    return False


def plan(args):
    tree = Tree(args.source, args.build)
    listing = subprocess.run(["ctest", "--test-dir", args.build, "--show-only=json-v1"],
                             capture_output=True, check=True).stdout
    shown = json.loads(listing)
    tests = shown["tests"]
    categories = wanted = None
    changes = ({}, {})
    # Callers that build their own arguments (gate scripts mapping what a
    # change touches) may leave the newer options out.
    if getattr(args, "categories", None):
        path = getattr(args, "categories_file", None)
        categories = Categories.read(path) if path else Categories()
        wanted = {c for c in args.categories.split(",") if c}
        if getattr(args, "changes", None):
            changes = read_changes(args.changes)
    graph = shown.get("backtraceGraph", {})
    exclude = re.compile(args.exclude) if args.exclude else None
    cmake = CMake(tree, args.build)
    cargo = Cargo(tree)
    lines_of = fingerprint_lines(tests, tree, cmake, cargo)
    for name in args.explain or []:
        lines = lines_of(name)
        if lines is not None:
            sys.stderr.write(f"== {name}\n" + "".join(x + "\n" for x in lines))
    forced = set(args.force or [])
    out = []
    for test in tests:
        name = test["name"]
        if exclude and exclude.search(name):
            continue
        fingerprint = md5("\n".join(lines_of(name)).encode())

        def passed_with(name=name):
            try:
                with open(os.path.join(args.passed, name), encoding="utf-8") as f:
                    return {line.strip() for line in f}
            except OSError:
                return set()

        category = categories.of(name) if categories is not None else "bundle"
        own = (wanted is not None and category not in wanted
               and own_changed(test, graph, tree, changes, cargo))
        decided = decision(name, extra_slow(test), fingerprint, passed_with, forced=name in forced,
                           forced_only=args.forced_only, mode=args.mode,
                           extra=getattr(args, "extra_slow", "leave"),
                           category=category, categories=wanted, own=own, every=every_check(test))
        if decided is None:
            continue
        action, reason = decided
        out.append(f"{name}\t{action}\t{fingerprint}\t{reason}")
    sys.stdout.write("".join(line + "\n" for line in out))
    return 0


def extra_slow(test):
    """Whether the test of ctest's listing carries the EXTRA_SLOW label."""
    labels = properties(test).get("LABELS", [])
    if isinstance(labels, str):
        labels = labels.split(";")
    return EXTRA_SLOW in labels


def every_check(test):
    """Whether the test of ctest's listing carries the EVERY_CHECK label."""
    labels = properties(test).get("LABELS", [])
    if isinstance(labels, str):
        labels = labels.split(";")
    return EVERY_CHECK in labels


def decision(name, slow, fingerprint, passed_with, *, forced=False, forced_only=False, mode="auto",
             extra="leave", category="bundle", categories=None, own=False, every=False):
    """A test's line of the plan: (action, reason), or None when it is not
    listed. passed_with() gives the fingerprints the test passed with. An
    extra-slow test (slow) is skipped unless extra is "add" (planned as any
    other) or "only" (it runs whatever changed, and the other tests are
    skipped); a test named in --only (forced) runs in every case. With
    categories (--categories, mitcad#4909) a test of another category is
    skipped before the mode is asked, so that --ctest all runs exactly the
    categories given, unless its own files changed (own): then it runs; the
    extra-slow skip stays last. A test labelled every-check (every,
    mitcad#5411) runs where it would be skipped for having passed with these
    sources ("every check")."""
    if forced:
        return "run", "named"
    if forced_only:
        return None
    if extra == "only":
        return ("run", "extra-slow, asked") if slow else ("skip", "not extra-slow (--only-extra-slow)")
    if categories is not None and category not in categories:
        planned = ("run", f"category {category}, own files changed") if own else ("skip", f"category {category}")
    elif mode == "all":
        planned = ("run", "all")
    elif name in FULL_ONLY:
        planned = ("skip", "full check only")
    elif every:
        planned = ("run", "every check")
    elif fingerprint in passed_with():
        planned = ("skip", "passed with these sources")
    else:
        planned = ("run", "changed")
    if slow and extra != "add":
        return "skip", f"extra-slow ({planned[1]})"
    return planned


def record(args):
    passed = set()
    line = re.compile(r"^\s*\d+/\d+ +Test +#\d+: +(\S+) [ .]*Passed +[0-9.]+ sec$")
    with open(args.log, encoding="utf-8", errors="replace") as f:
        for text in f:
            m = line.match(text.rstrip("\n"))
            if m:
                passed.add(m.group(1))
    os.makedirs(args.passed, exist_ok=True)
    kept = 0
    with open(args.plan, encoding="utf-8") as f:
        for text in f:
            fields = text.rstrip("\n").split("\t")
            if len(fields) < 3 or fields[0] not in passed:
                continue
            path = os.path.join(args.passed, fields[0])
            try:
                with open(path, encoding="utf-8") as old:
                    if fields[2] in {x.strip() for x in old}:
                        continue
            except OSError:
                pass
            with open(path, "a", encoding="utf-8") as new:
                new.write(fields[2] + "\n")
            kept += 1
    print(f"{len(passed)} tests passed, {kept} new fingerprints kept")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="action", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--source", required=True)
    p.add_argument("--build", required=True)
    p.add_argument("--passed", required=True)
    p.add_argument("--mode", choices=("auto", "all"), default="auto")
    p.add_argument("--exclude")
    p.add_argument("--force", action="append")
    p.add_argument("--forced-only", action="store_true")
    p.add_argument("--extra-slow", choices=("leave", "add", "only"), default="leave",
                   help=f"the tests labelled {EXTRA_SLOW}: left out (default), added, or only they")
    p.add_argument("--explain", action="append", help="print what a test's fingerprint is made of")
    p.add_argument("--categories", help="the test categories that run, comma-separated (mitcad#4909): "
                   + ", ".join(CATEGORIES))
    p.add_argument("--categories-file", help="the categories file (tools/test-categories.tsv of the branch "
                   "the tree is checked for)")
    p.add_argument("--changes", help="git diff -U0 of the tree against that branch: a test of another "
                   "category whose own files it changes runs")
    r = sub.add_parser("record")
    r.add_argument("--plan", required=True)
    r.add_argument("--log", required=True)
    r.add_argument("--passed", required=True)
    args = parser.parse_args()
    if args.action == "plan" and args.categories:
        unknown = [c for c in args.categories.split(",") if c not in CATEGORIES]
        if unknown:
            parser.error(f"--categories: unknown {', '.join(unknown)} (known: {', '.join(CATEGORIES)})")
    return plan(args) if args.action == "plan" else record(args)


if __name__ == "__main__":
    sys.exit(main())
