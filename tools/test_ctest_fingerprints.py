#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Tests of the scoped check's ctest selection (tools/ctest-fingerprints.py).

A small checkout with a build folder: the bridge (core), mitcad-cli linking
it, a geometry test program without it, two workspace crates (mitcad-ffi
depending on mitcad-model), CMake's file API reply and cargo's metadata for
them. With mold the bridge links the Rust library by its file and no
target depends on cargo-build_mitcad_ffi (mitcad#4428): a change in
core/model must still change the fingerprint of a test that runs
mitcad-cli.

With them the catalogues' check (mitcad-translations), which names
app/translations/languages.txt and declares the folder it reads with
REQUIRED_FILES: a change of a .ts file alone must change its fingerprint
(mitcad#4815), a change elsewhere must not.

A module a crate takes in from outside its folder with #[path = "..."]
counts for the tests of the crate and of the crates that depend on it
(mitcad#6482).

The plan's decision for a test labelled extra-slow (mitcad#5264): left out
of every check unless asked for.

The scratch folders go on Linux to the temporary folder the test runner
gives each test (TMPDIR), else under CTEST_FINGERPRINTS_WORK (the ctest's
build folder), else the system's temporary folder. On a cluster node the
build folder is on the shared file system: with the scratch repositories
there the test took 21 to 111 s for 6 to 9 s of CPU time, against 12 to 36 s
on the machine that has the disk (mitcad#7341).
"""

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("ctest_fingerprints",
                                              os.path.join(HERE, "ctest-fingerprints.py"))
fingerprints = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fingerprints)

# In a check this test runs with what the check exports: its settings (the
# pending rows' MITCAD_TEST_CATEGORIES_FILE among them) are not the test's.
for _name in [n for n in os.environ if n.startswith("MITCAD_")]:
    del os.environ[_name]

if sys.platform.startswith("linux") and os.environ.get("TMPDIR"):
    os.environ["CTEST_FINGERPRINTS_WORK"] = os.path.join(os.environ["TMPDIR"], "ctest-fingerprints-self-test")

# The tests that source tools/check-all.sh's function blocks need bash: on
# Windows the bash on the PATH may be the WSL launcher without a
# distribution, and CMakeLists.txt registers the check script's other bash
# tests only off Windows.
NO_CHECK_SCRIPT = "tools/check-all.sh's bash tests run off Windows"


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def write_json(path, value):
    write(path, json.dumps(value))


class Checkout:
    """The small checkout and its build folder."""

    def __init__(self, root):
        self.source = os.path.join(root, "src")
        self.build = os.path.join(self.source, "build", "dev")
        s = self.source
        write(os.path.join(s, "CMakeLists.txt"), "project(x)\n")
        write(os.path.join(s, "core", "CMakeLists.txt"), "add_library(mitcad_bridge)\n")
        write(os.path.join(s, "core", "Cargo.toml"), "[workspace]\n")
        write(os.path.join(s, "core", "cpp", "bridge", "kernel.cpp"), "int kernel() { return 1; }\n")
        write(os.path.join(s, "core", "ffi", "Cargo.toml"), "[package]\nname = \"mitcad-ffi\"\n")
        write(os.path.join(s, "core", "ffi", "src", "lib.rs"), "pub fn ffi() {}\n")
        write(os.path.join(s, "core", "model", "Cargo.toml"), "[package]\nname = \"mitcad-model\"\n")
        write(os.path.join(s, "core", "model", "src", "lib.rs"), "pub fn model() -> i32 { 1 }\n")
        write(os.path.join(s, "tools", "cli", "CMakeLists.txt"), "add_executable(mitcad-cli)\n")
        write(os.path.join(s, "tools", "cli", "main.cpp"), "int main() {}\n")
        write(os.path.join(s, "tools", "cli", "scripts", "fillet.json"), "{}\n")
        write(os.path.join(s, "geometry", "CMakeLists.txt"), "add_executable(test_sheet)\n")
        write(os.path.join(s, "geometry", "tests", "test_sheet.cpp"), "int main() {}\n")
        write(os.path.join(s, "tools", "translations", "CMakeLists.txt"), "add_executable(mitcad-translations)\n")
        write(os.path.join(s, "tools", "translations", "mitcad-translations.cpp"), "int main() {}\n")
        write(os.path.join(s, "app", "translations", "languages.txt"), "de 10\n")
        write(os.path.join(s, "app", "translations", "mitcad_de.ts"), "<TS/>\n")
        write(os.path.join(self.build, "CMakeCache.txt"), "CMAKE_BUILD_TYPE:STRING=Debug\n")
        reply = os.path.join(self.build, ".cmake", "api", "v1", "reply")
        write_json(os.path.join(reply, "index-1.json"), {"objects": [
            {"kind": "codemodel", "jsonFile": "codemodel-v2-1.json"},
            {"kind": "toolchains", "jsonFile": "toolchains-v1-1.json"}]})
        write_json(os.path.join(reply, "codemodel-v2-1.json"), {"configurations": [{
            "directories": [{"source": "."}, {"source": "core"}, {"source": "tools/cli"},
                            {"source": "geometry"}, {"source": "tools/translations"}],
            "targets": [
                {"jsonFile": "target-bridge.json", "directoryIndex": 1},
                {"jsonFile": "target-cargo.json", "directoryIndex": 1},
                {"jsonFile": "target-cli.json", "directoryIndex": 2},
                {"jsonFile": "target-sheet.json", "directoryIndex": 3},
                {"jsonFile": "target-translations.json", "directoryIndex": 4}]}]})
        # As with mold (MITCAD_RUST_LINK_ONLY): the cargo build is a target
        # of its own that nothing in the bridge's closure depends on.
        write_json(os.path.join(reply, "target-bridge.json"), {
            "id": "mitcad_bridge::@1", "name": "mitcad_bridge", "type": "STATIC_LIBRARY",
            "sources": [{"path": "core/cpp/bridge/kernel.cpp"}],
            "artifacts": [{"path": "core/libmitcad_bridge.a"}]})
        write_json(os.path.join(reply, "target-cargo.json"), {
            "id": "cargo-build_mitcad_ffi::@1", "name": "cargo-build_mitcad_ffi", "type": "UTILITY"})
        write_json(os.path.join(reply, "target-cli.json"), {
            "id": "mitcad-cli::@2", "name": "mitcad-cli", "type": "EXECUTABLE",
            "dependencies": [{"id": "mitcad_bridge::@1"}],
            "sources": [{"path": "tools/cli/main.cpp"}],
            "artifacts": [{"path": "tools/cli/mitcad-cli"}]})
        write_json(os.path.join(reply, "target-sheet.json"), {
            "id": "test_sheet::@3", "name": "test_sheet", "type": "EXECUTABLE",
            "sources": [{"path": "geometry/tests/test_sheet.cpp"}],
            "artifacts": [{"path": "geometry/test_sheet"}]})
        write_json(os.path.join(reply, "target-translations.json"), {
            "id": "mitcad-translations::@4", "name": "mitcad-translations", "type": "EXECUTABLE",
            "sources": [{"path": "tools/translations/mitcad-translations.cpp"}],
            "artifacts": [{"path": "tools/translations/mitcad-translations"}]})
        write_json(os.path.join(reply, "toolchains-v1-1.json"), {"toolchains": [
            {"language": "CXX", "compiler": {"id": "GNU", "version": "13.2.0"}}]})
        self.tests = [
            {"name": "cli.fillet",
             "command": [os.path.join(self.build, "tools", "cli", "mitcad-cli"), "run",
                         os.path.join(s, "tools", "cli", "scripts", "fillet.json")]},
            {"name": "geometry.sheet",
             "command": [os.path.join(self.build, "geometry", "test_sheet")]}]
        # The catalogues' check names their list and reads the .ts files
        # beside it: declared with REQUIRED_FILES (mitcad#4815). Its twin
        # without the declaration counts only the named list.
        translations = [os.path.join(self.build, "tools", "translations", "mitcad-translations"), "check",
                        os.path.join(s, "app", "translations", "languages.txt")]
        self.tests += [
            {"name": "repo.translations", "command": translations,
             "properties": [{"name": "REQUIRED_FILES", "value": [os.path.join(s, "app", "translations")]}]},
            {"name": "repo.translations-undeclared", "command": translations}]

    def metadata(self):
        """cargo metadata of the two crates: mitcad-ffi (the library the
        bridge links) depends on mitcad-model."""
        def package(pid, name, folder, kinds):
            return {"id": pid, "name": name, "version": "0.1.0", "source": None,
                    "manifest_path": os.path.join(self.source, "core", folder, "Cargo.toml"),
                    "targets": [{"name": name.replace("-", "_"), "kind": kinds}]}
        return {
            "packages": [package("ffi", "mitcad-ffi", "ffi", ["staticlib", "rlib"]),
                         package("model", "mitcad-model", "model", ["lib"])],
            "workspace_members": ["ffi", "model"],
            "resolve": {"nodes": [
                {"id": "ffi", "features": [], "deps": [{"pkg": "model", "dep_kinds": [{"kind": None}]}]},
                {"id": "model", "features": [], "deps": []}]}}

    def lines(self, name):
        """What the test's fingerprint is made of, as --explain prints it."""
        tree = fingerprints.Tree(self.source, self.build)
        cmake = fingerprints.CMake(tree, self.build)
        cargo = fingerprints.Cargo(tree, self.metadata())
        self.read_ok = cmake.ok and cargo.ok
        return fingerprints.fingerprint_lines(self.tests, tree, cmake, cargo)(name)

    def fingerprint(self, name):
        return fingerprints.md5("\n".join(self.lines(name)).encode())


class RustLibraryTest(unittest.TestCase):
    def setUp(self):
        work = os.environ.get("CTEST_FINGERPRINTS_WORK")
        if work:
            os.makedirs(work, exist_ok=True)
        self.root = tempfile.mkdtemp(prefix="ctest-fingerprints-", dir=work or None)
        self.checkout = Checkout(self.root)

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def test_a_cli_test_is_built_from_the_library_crates(self):
        lines = self.checkout.lines("cli.fillet")
        self.assertTrue(self.checkout.read_ok, "the file API reply and the metadata are read")
        self.assertIn("crate mitcad-ffi ", lines)
        self.assertIn("crate mitcad-model ", lines)
        self.assertTrue(any(x.startswith("core/model/src/lib.rs ") for x in lines))
        self.assertTrue(any(x.startswith("core/cpp/bridge/kernel.cpp ") for x in lines))
        # A program without the bridge is not built from the Rust library.
        sheet = self.checkout.lines("geometry.sheet")
        self.assertFalse(any(x.startswith("crate ") for x in sheet))

    def test_a_program_over_the_shared_core_counts_the_libraries_it_names(self):
        """A Linux debug build (mitcad#2042): the programs link the shared
        core and depend on the core's libraries they name. A change in the
        model runs the cli test, not the geometry's; a test that names the
        shared library itself is built from all of it."""
        c = self.checkout
        reply = os.path.join(c.build, ".cmake", "api", "v1", "reply")

        def edit(name, change):
            path = os.path.join(reply, name)
            with open(path, encoding="utf-8") as f:
                value = json.load(f)
            change(value)
            write_json(path, value)

        write_json(os.path.join(reply, "target-core.json"), {
            "id": "mitcad_core::@1", "name": "mitcad_core", "type": "SHARED_LIBRARY",
            "dependencies": [{"id": "mitcad_bridge::@1"}],
            "artifacts": [{"path": "core/libmitcad-core.so"}]})
        edit("codemodel-v2-1.json", lambda v: v["configurations"][0]["targets"].append(
            {"jsonFile": "target-core.json", "directoryIndex": 1}))
        edit("target-cli.json", lambda v: v["dependencies"].append({"id": "mitcad_core::@1"}))
        edit("target-sheet.json", lambda v: v.update(dependencies=[{"id": "mitcad_core::@1"}]))
        c.tests.append({"name": "repo.shared_core",
                        "command": ["bash", os.path.join(c.build, "core", "libmitcad-core.so")]})
        self.assertIn("crate mitcad-model ", c.lines("cli.fillet"))
        self.assertIn("crate mitcad-model ", c.lines("repo.shared_core"))
        self.assertFalse(any(x.startswith(("crate ", "core/")) for x in c.lines("geometry.sheet")))
        names = ("cli.fillet", "repo.shared_core", "geometry.sheet")
        before = [c.fingerprint(name) for name in names]
        write(os.path.join(c.source, "core", "model", "src", "lib.rs"), "pub fn model() -> i32 { 3 }\n")
        after = [c.fingerprint(name) for name in names]
        self.assertNotEqual(after[0], before[0])
        self.assertNotEqual(after[1], before[1])
        self.assertEqual(after[2], before[2])

    def test_a_model_change_selects_the_cli_test(self):
        cli = self.checkout.fingerprint("cli.fillet")
        sheet = self.checkout.fingerprint("geometry.sheet")
        write(os.path.join(self.checkout.source, "core", "model", "src", "lib.rs"),
              "pub fn model() -> i32 { 2 }\n")
        self.assertNotEqual(self.checkout.fingerprint("cli.fillet"), cli)
        self.assertEqual(self.checkout.fingerprint("geometry.sheet"), sheet)

    def test_a_module_from_outside_a_crate_counts_for_it_and_its_dependents(self):
        """mitcad-model takes in a module of third_party/ with #[path], which
        takes in another; mitcad-ffi depends on it and takes in one of its
        own (mitcad#6482)."""
        c = self.checkout
        reader = os.path.join(c.source, "third_party", "reader")
        write(os.path.join(c.source, "core", "model", "src", "lib.rs"),
              '#[path = "../../../third_party/reader/format.rs"]\npub mod format;\n')
        write(os.path.join(c.source, "core", "ffi", "src", "lib.rs"),
              '#[path = "../../../third_party/reader/store.rs"]\nmod store;\n')
        write(os.path.join(reader, "format.rs"), '#[path = "rules.rs"]\nmod rules;\n')
        write(os.path.join(reader, "rules.rs"), "pub fn rules() {}\n")
        write(os.path.join(reader, "store.rs"), "pub fn store() {}\n")
        names = ("core.model", "core.ffi")
        for name in names:
            c.tests.append({"name": name, "command": [
                "cmake", "-P", os.path.join(c.source, "core", "cargo-tests.cmake"),
                "--", "run", "mitcad-" + name.split(".")[1]]})

        def both():
            return [c.fingerprint(name) for name in names]

        def unresolved():
            tree = fingerprints.Tree(c.source, c.build)
            cargo = fingerprints.Cargo(tree, c.metadata())
            cargo.ok = False
            return cargo.closure("mitcad-model", dev=True)

        first = both()
        self.assertTrue(c.read_ok, "the file API reply and the metadata are read")
        workspace = unresolved()
        # The module itself: the crate's test and the dependent crate's.
        write(os.path.join(reader, "format.rs"),
              '#[path = "rules.rs"]\nmod rules;\npub fn format() {}\n')
        changed = both()
        self.assertNotEqual(changed[0], first[0])
        self.assertNotEqual(changed[1], first[1])
        # Without cargo's resolution the workspace's modules count too.
        self.assertNotEqual(unresolved(), workspace)
        # The module that one takes in.
        write(os.path.join(reader, "rules.rs"), "pub fn rules2() {}\n")
        rules = both()
        self.assertNotEqual(rules[0], changed[0])
        self.assertNotEqual(rules[1], changed[1])
        # The dependent crate's own module does not count for the other.
        write(os.path.join(reader, "store.rs"), "pub fn store2() {}\n")
        store = both()
        self.assertEqual(store[0], rules[0])
        self.assertNotEqual(store[1], rules[1])

    def test_a_script_running_a_crates_tests_follows_the_crate(self):
        """core.flow_gpu runs a crate's tests through a script that is given
        cargo-tests.cmake and the crate: a change in the crate runs it again,
        one elsewhere does not (mitcad#7063)."""
        c = self.checkout

        def check(packages):
            core = os.path.join(c.source, "core")
            return ["cmake", "-DRUNNER=" + os.path.join(core, "cargo-tests.cmake"), "-DPACKAGE=" + packages,
                    "-P", os.path.join(core, "fea", "gpu-check.cmake")]
        c.tests += [{"name": "core.model_gpu", "command": check("mitcad-model")},
                    {"name": "core.both_gpu", "command": check("mitcad-model,mitcad-ffi")}]
        model, both = c.fingerprint("core.model_gpu"), c.fingerprint("core.both_gpu")
        self.assertTrue(c.read_ok, "the file API reply and the metadata are read")
        # mitcad-model does not depend on mitcad-ffi.
        write(os.path.join(c.source, "core", "ffi", "src", "lib.rs"), "pub fn ffi2() {}\n")
        self.assertEqual(c.fingerprint("core.model_gpu"), model)
        changed = c.fingerprint("core.both_gpu")
        self.assertNotEqual(changed, both)
        write(os.path.join(c.source, "core", "model", "src", "lib.rs"), "pub fn model() -> i32 { 2 }\n")
        self.assertNotEqual(c.fingerprint("core.model_gpu"), model)
        self.assertNotEqual(c.fingerprint("core.both_gpu"), changed)
        # Another script's runner is no crate's.
        self.assertIsNone(fingerprints.cargo_packages(
            ["cmake", "-DRUNNER=/b/mitcad_run_parallel", "-DPACKAGE=a", "-P", "/s/corpus.cmake"]))

    def test_a_catalogue_change_selects_the_translations_check(self):
        c = self.checkout
        lines = c.lines("repo.translations")
        self.assertTrue(c.read_ok, "the file API reply and the metadata are read")
        self.assertTrue(any(x.startswith("app/translations/mitcad_de.ts ") for x in lines))
        declared = c.fingerprint("repo.translations")
        undeclared = c.fingerprint("repo.translations-undeclared")
        cli = c.fingerprint("cli.fillet")
        # A .ts file alone changed: the check that declares its folder runs.
        write(os.path.join(c.source, "app", "translations", "mitcad_de.ts"), "<TS version=\"2.1\"/>\n")
        changed = c.fingerprint("repo.translations")
        self.assertNotEqual(changed, declared)
        # Without the declaration only the named list counts (the gap of
        # mitcad#4815), and a test that does not read the folder stays.
        self.assertEqual(c.fingerprint("repo.translations-undeclared"), undeclared)
        self.assertEqual(c.fingerprint("cli.fillet"), cli)
        # A new language's catalogue counts too.
        write(os.path.join(c.source, "app", "translations", "mitcad_fi.ts"), "<TS/>\n")
        added = c.fingerprint("repo.translations")
        self.assertNotEqual(added, changed)
        # A change elsewhere does not select it; its own program's does.
        write(os.path.join(c.source, "tools", "cli", "main.cpp"), "int main() { return 0; }\n")
        self.assertEqual(c.fingerprint("repo.translations"), added)
        write(os.path.join(c.source, "tools", "translations", "mitcad-translations.cpp"),
              "int main() { return 0; }\n")
        self.assertNotEqual(c.fingerprint("repo.translations"), added)

    def test_a_file_a_crates_test_opens_selects_it(self):
        """A crate's test that opens a file outside core/ at run time counts
        it only when its registration declares it (READS of
        mitcad_cargo_test, mitcad#6474); core.model did not."""
        c = self.checkout
        header = os.path.join(c.source, "app", "browser", "DocumentSnapshot.hpp")
        chapter = os.path.join(c.source, "docs", "user-guide", "textures.md")
        write(header, "static bool makesCurve();\n")
        write(chapter, "| a set |\n")
        run = ["cmake", "-P", os.path.join(c.source, "core", "cargo-tests.cmake"), "--", "run", "mitcad-model"]
        c.tests += [
            {"name": "core.model", "command": run,
             "properties": [{"name": "REQUIRED_FILES", "value": [header, chapter]}]},
            {"name": "core.model-undeclared", "command": run}]
        declared, undeclared = c.fingerprint("core.model"), c.fingerprint("core.model-undeclared")
        for path in (header, chapter):
            write(path, "changed\n")
            changed = c.fingerprint("core.model")
            self.assertNotEqual(changed, declared, path)
            declared = changed
        self.assertEqual(c.fingerprint("core.model-undeclared"), undeclared)

    def test_ui_registration_is_not_a_global_build_input(self):
        c = self.checkout
        cmake = os.path.join(c.source, "cmake")
        build_file = os.path.join(cmake, "Build.cmake")
        write(build_file, "set(BUILD_SETTING 1)\n")
        c.tests.append({"name": "repo.spdx", "command": ["bash", "check-spdx.sh"]})

        compiled_tests = [t["name"] for t in c.tests if t["name"] != "repo.spdx"]
        baseline = {name: c.fingerprint(name) for name in compiled_tests}
        spdx = c.fingerprint("repo.spdx")
        for platform in ("macos", "windows"):
            write(os.path.join(cmake, "ui-tests", platform, "smoke.cmake"),
                  "# SPDX-License-Identifier: MIT\nadd_test(NAME smoke COMMAND mitcad)\n")
        self.assertEqual({name: c.fingerprint(name) for name in compiled_tests}, baseline)
        # The repository licence audit still reads the added files.
        self.assertNotEqual(c.fingerprint("repo.spdx"), spdx)

        write(build_file, "set(BUILD_SETTING 2)\n")
        for name in compiled_tests:
            with self.subTest(name=name):
                self.assertNotEqual(c.fingerprint(name), baseline[name])

    def test_a_registered_test_follows_its_own_properties(self):
        c = self.checkout
        registration = {
            "name": "app.ui-macos-smoke",
            "command": c.tests[0]["command"],
            "properties": [{"name": "TIMEOUT", "value": 60}],
        }
        c.tests.append(registration)
        ui = c.fingerprint("app.ui-macos-smoke")
        cli = c.fingerprint("cli.fillet")
        registration["properties"][0]["value"] = 120
        self.assertNotEqual(c.fingerprint("app.ui-macos-smoke"), ui)
        self.assertEqual(c.fingerprint("cli.fillet"), cli)

    def test_an_unknown_test_has_no_lines(self):
        self.assertIsNone(self.checkout.lines("cli.missing"))


class ExtraSlowTest(unittest.TestCase):
    """The tests labelled extra-slow run only on request (mitcad#5264): a
    scoped check that would run one by its changed sources skips it and
    says so in its reason, the full check skips it too, --extra-slow add
    plans it as any other test and --extra-slow only runs only them."""

    SLOW = {"name": "cli.export_large", "properties": [{"name": "LABELS", "value": ["extra-slow"]}]}
    PLAIN = {"name": "cli.fillet", "properties": [{"name": "LABELS", "value": ["timing"]}]}

    def decide(self, test, passed=(), **options):
        return fingerprints.decision(test["name"], fingerprints.extra_slow(test), "f1", lambda: set(passed),
                                     **options)

    def test_the_label_is_read(self):
        self.assertTrue(fingerprints.extra_slow(self.SLOW))
        self.assertTrue(fingerprints.extra_slow({"name": "x", "properties": [
            {"name": "LABELS", "value": "cli;extra-slow"}]}))
        self.assertFalse(fingerprints.extra_slow(self.PLAIN))
        self.assertFalse(fingerprints.extra_slow({"name": "x"}))

    def test_left_out_by_default_in_every_mode(self):
        self.assertEqual(self.decide(self.SLOW), ("skip", "extra-slow (changed)"))
        self.assertEqual(self.decide(self.SLOW, passed=["f1"]), ("skip", "extra-slow (passed with these sources)"))
        self.assertEqual(self.decide(self.SLOW, mode="all"), ("skip", "extra-slow (all)"))
        # The other tests are planned as before.
        self.assertEqual(self.decide(self.PLAIN), ("run", "changed"))
        self.assertEqual(self.decide(self.PLAIN, passed=["f1"]), ("skip", "passed with these sources"))
        self.assertEqual(self.decide(self.PLAIN, mode="all"), ("run", "all"))

    def test_on_request(self):
        self.assertEqual(self.decide(self.SLOW, extra="add"), ("run", "changed"))
        self.assertEqual(self.decide(self.SLOW, passed=["f1"], extra="add"),
                         ("skip", "passed with these sources"))
        self.assertEqual(self.decide(self.SLOW, mode="all", extra="add"), ("run", "all"))
        self.assertEqual(self.decide(self.SLOW, passed=["f1"], extra="only"), ("run", "extra-slow, asked"))
        self.assertEqual(self.decide(self.PLAIN, extra="only"), ("skip", "not extra-slow (--only-extra-slow)"))
        # A test named in --only runs; with --forced-only no other is listed.
        self.assertEqual(self.decide(self.SLOW, forced=True), ("run", "named"))
        self.assertIsNone(self.decide(self.SLOW, forced_only=True))


class EveryCheckTest(unittest.TestCase):
    """The tests labelled every-check run in every check (mitcad#5411): a
    pass with the same sources does not skip them; the full-only list, a
    category left out, --forced-only and the extra-slow label still do."""

    EVERY = {"name": "cli.plate", "properties": [{"name": "LABELS", "value": ["every-check"]}]}
    PLAIN = {"name": "cli.fillet", "properties": [{"name": "LABELS", "value": ["timing"]}]}

    def decide(self, test, passed=(), slow=False, **options):
        return fingerprints.decision(test["name"], slow, "f1", lambda: set(passed),
                                     every=fingerprints.every_check(test), **options)

    def test_the_label_is_read(self):
        self.assertTrue(fingerprints.every_check(self.EVERY))
        self.assertTrue(fingerprints.every_check({"name": "x", "properties": [
            {"name": "LABELS", "value": "cli;every-check"}]}))
        self.assertFalse(fingerprints.every_check(self.PLAIN))
        self.assertFalse(fingerprints.every_check({"name": "x"}))

    def test_runs_after_a_pass(self):
        self.assertEqual(self.decide(self.EVERY, passed=["f1"]), ("run", "every check"))
        self.assertEqual(self.decide(self.EVERY), ("run", "every check"))
        self.assertEqual(self.decide(self.EVERY, mode="all"), ("run", "all"))
        self.assertEqual(self.decide(self.PLAIN, passed=["f1"]), ("skip", "passed with these sources"))

    def test_what_still_leaves_it_out(self):
        self.assertIsNone(self.decide(self.EVERY, forced_only=True))
        self.assertEqual(self.decide(self.EVERY, passed=["f1"], slow=True), ("skip", "extra-slow (every check)"))
        self.assertEqual(self.decide(self.EVERY, passed=["f1"], category="twice-daily", categories={"bundle"}),
                         ("skip", "category twice-daily"))


class CategoryTest(unittest.TestCase):
    """The test categories (mitcad#4909): tools/test-categories.tsv's lines,
    the plan's decision with --categories (before the mode, after a forced
    name, the extra-slow skip last), a test whose own files the tree changes,
    and that the file is no test's input."""

    FILE = ("# comment\n"
            "rvt.corpus\ttwice-daily\t2026-12-21\trule C\n"
            "ui-gear\ttwice-daily\t2026-12-21\trule C\n"
            "cli.fillet\tbundle\t2026-12-21\tpinned: covers rvt.corpus\n"
            "geometry.suite.thread.*\tfamily\t2026-12-16\tparts\n"
            "geometry.suite.thread.*\ttwice-daily\t2026-12-21\trule C, the family as a whole\n"
            "geometry.port.*\tdistinct\t2026-12-16\tdistinct tests\n"
            "geometry.port.7\ttwice-daily\t2026-12-21\trule C\n")

    def setUp(self):
        work = os.environ.get("CTEST_FINGERPRINTS_WORK")
        if work:
            os.makedirs(work, exist_ok=True)
        self.root = tempfile.mkdtemp(prefix="ctest-categories-", dir=work or None)

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def test_the_file(self):
        c = fingerprints.Categories(self.FILE)
        self.assertEqual(c.problems, [])
        self.assertEqual(c.of("rvt.corpus"), "twice-daily")
        self.assertEqual(c.of("ui-gear"), "twice-daily")
        self.assertEqual(c.of("cli.fillet"), "bundle")
        self.assertEqual(c.of("cli.new_test"), "bundle", "a test not in the file is in bundle")
        self.assertEqual(c.of("geometry.suite.thread.2"), "twice-daily", "a family's part follows the family")
        self.assertEqual(c.of("geometry.suite.sweeps.1"), "bundle")
        self.assertEqual(c.of("geometry.port.7"), "twice-daily", "a distinct test by its own line")
        self.assertEqual(c.of("geometry.port.8"), "bundle")
        self.assertEqual(c.groups, {"geometry.suite.thread": "family", "geometry.port": "distinct"})

    def test_lines_that_say_nothing_valid(self):
        c = fingerprints.Categories("cli.*x\ttwice-daily\n"
                                    "geometry.suite.skin.*\tfamily\n"
                                    "geometry.suite.skin.1\ttwice-daily\n"
                                    "cli.x\tnightly\n")
        self.assertEqual(len(c.problems), 3, c.problems)
        # A part's own line never moves it: the family's category decides.
        self.assertEqual(c.of("geometry.suite.skin.1"), "bundle")

    # The default turned round, with beginnings of names; the longest wins,
    # wherever it stands, and a name's or a family's own line before it.
    TURNED = ("cli.*\tbundle\t2026-12-27\tshort tests\n"
              "cli.script_round_trip.*\ttwice-daily\t2026-12-27\tno finds\n"
              "*\ttwice-daily\t2026-12-27\tthe default\n"
              "app.unit-*\tbundle\t2026-12-27\tfinds\n"
              "ui-sketch*\tbundle\t2026-12-27\tan area\n"
              "ui-sketch-spline\ttwice-daily\t2026-12-27\tlong\n"
              "ui-gear\tbundle\t2026-12-27\tfinds\n"
              "cli.slow\ttwice-daily\t2026-12-27\tlong\n"
              "geometry.suite.skin.*\tbundle\t2026-12-27\tthe family as a whole\n"
              "geometry.suite.skin.*\tfamily\t2026-12-16\tparts\n"
              "cli.parts.*\tfamily\t2026-12-16\tparts\n")

    def test_the_default_and_beginnings_of_names(self):
        c = fingerprints.Categories(self.TURNED)
        self.assertEqual(c.problems, [])
        for name, category in (("cli.new_test", "bundle"), ("cli.slow", "twice-daily"),
                               ("cli.script_round_trip.plate", "twice-daily"), ("cli.script_round_trip", "bundle"),
                               ("rvt.corpus", "twice-daily"), ("app.unit-3", "bundle"), ("app.ui-linux", "twice-daily"),
                               ("ui-sketch-arc", "bundle"), ("ui-sketch-spline", "twice-daily"), ("ui-gear", "bundle"),
                               ("ui-gear-docked", "twice-daily"), ("geometry.suite.skin.2", "bundle"),
                               ("geometry.suite.sweeps.1", "twice-daily"),
                               # A family without a category's line of its own.
                               ("cli.parts.1", "bundle")):
            with self.subTest(name=name):
                self.assertEqual(c.of(name), category)
        self.assertEqual(c.families, {"geometry.suite.skin": "bundle"})

    def test_own_crate(self):
        """A crates' test names its package: a change in the crate's folder is its own."""
        source = os.path.join(self.root, "src")
        build = os.path.join(source, "build", "dev")
        os.makedirs(build, exist_ok=True)
        tree = fingerprints.Tree(source, build)
        cargo = fingerprints.Cargo(tree, {
            "packages": [{"id": "a", "name": "mitcad-import-rvt", "version": "0.1.0", "source": None, "targets": [],
                          "manifest_path": os.path.join(source, "core", "import-rvt", "Cargo.toml")}],
            "workspace_members": ["a"]})
        test = {"name": "core.import-rvt",
                "command": ["cmake", "-P", os.path.join(source, "core", "cargo-tests.cmake"), "--", "run",
                            "mitcad-import-rvt"]}

        def changed(path, crates=cargo):
            return fingerprints.own_changed(test, {}, tree, ({path: [(1, 1)]}, {}), crates)

        self.assertTrue(changed("core/import-rvt/tests/walls.rs"))
        self.assertFalse(changed("core/import-rvt-x/src/lib.rs"))
        self.assertFalse(changed("core/model/src/lib.rs"))
        self.assertFalse(changed("core/import-rvt/src/lib.rs", None), "without cargo's metadata: as before")

    def decide(self, name, category, categories, passed=(), slow=False, **options):
        return fingerprints.decision(name, slow, "f1", lambda: set(passed), category=category,
                                     categories=categories, **options)

    def test_left_out_before_the_mode(self):
        bundle = {"bundle"}
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", bundle), ("skip", "category twice-daily"))
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", bundle, mode="all"),
                         ("skip", "category twice-daily"))
        self.assertEqual(self.decide("cli.fillet", "bundle", bundle), ("run", "changed"))
        self.assertEqual(self.decide("cli.fillet", "bundle", bundle, passed=["f1"]),
                         ("skip", "passed with these sources"))
        # --ctest all --categories twice-daily runs exactly the category.
        daily = {"twice-daily"}
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", daily, passed=["f1"], mode="all"), ("run", "all"))
        self.assertEqual(self.decide("cli.fillet", "bundle", daily, mode="all"), ("skip", "category bundle"))
        # Without --categories nothing changes.
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", None), ("run", "changed"))

    def test_named_own_files_and_extra_slow(self):
        bundle = {"bundle"}
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", bundle, forced=True), ("run", "named"))
        self.assertIsNone(self.decide("rvt.corpus", "twice-daily", bundle, forced_only=True))
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", bundle, passed=["f1"], own=True),
                         ("run", "category twice-daily, own files changed"))
        self.assertEqual(self.decide("rvt.corpus", "twice-daily", bundle, slow=True),
                         ("skip", "extra-slow (category twice-daily)"))

    def test_own_files(self):
        source = os.path.join(self.root, "src")
        build = os.path.join(source, "build", "dev")
        write(os.path.join(source, "tools", "cli", "scripts", "fillet.json"), "{}\n")
        write(os.path.join(source, "tools", "cli", "CMakeLists.txt"), "x\n" * 30)
        os.makedirs(build, exist_ok=True)
        write(os.path.join(source, "cmake", "CliTests.cmake"), "x\n" * 30)
        tree = fingerprints.Tree(source, build)
        # Registered by a function (cmake/CliTests.cmake:5) called at tools/cli/CMakeLists.txt:12.
        test = {"name": "cli.fillet", "backtrace": 1,
                "command": [os.path.join(build, "mitcad-cli"), os.path.join(source, "tools/cli/scripts/fillet.json")]}
        graph = {"files": [os.path.join(source, "tools/cli/CMakeLists.txt"),
                           os.path.join(source, "cmake/CliTests.cmake")],
                 "nodes": [{"file": 0}, {"file": 1, "line": 5, "parent": 2}, {"file": 0, "line": 12, "parent": 0}]}
        diff = os.path.join(self.root, "changes.diff")

        def changed(text):
            write(diff, text)
            return fingerprints.own_changed(test, graph, tree, fingerprints.read_changes(diff))

        self.assertFalse(changed(""))
        # The file its command names.
        self.assertTrue(changed("--- a/tools/cli/scripts/fillet.json\n+++ b/tools/cli/scripts/fillet.json\n"
                                "@@ -1 +1 @@\n-{}\n+{\"a\": 1}\n"))
        # Its registration's add_test line, the call site that led there, or a changed line naming it.
        self.assertTrue(changed("--- a/cmake/CliTests.cmake\n+++ b/cmake/CliTests.cmake\n"
                                "@@ -5 +5 @@\n-x\n+y\n"))
        self.assertTrue(changed("--- a/tools/cli/CMakeLists.txt\n+++ b/tools/cli/CMakeLists.txt\n"
                                "@@ -12 +12 @@\n-x\n+y\n"))
        self.assertFalse(changed("--- a/cmake/CliTests.cmake\n+++ b/cmake/CliTests.cmake\n"
                                 "@@ -20 +20 @@\n-x\n+y\n"))
        self.assertTrue(changed("--- a/tools/cli/CMakeLists.txt\n+++ b/tools/cli/CMakeLists.txt\n"
                                "@@ -25 +25 @@\n-x\n+set_tests_properties(cli.fillet PROPERTIES TIMEOUT 60)\n"))
        # Another test's lines of the same file.
        self.assertFalse(changed("--- a/tools/cli/CMakeLists.txt\n+++ b/tools/cli/CMakeLists.txt\n"
                                 "@@ -25 +25 @@\n-x\n+set_tests_properties(cli.chamfer PROPERTIES TIMEOUT 60)\n"))
        # A file it does not name.
        self.assertFalse(changed("--- a/core/model/src/lib.rs\n+++ b/core/model/src/lib.rs\n@@ -1 +1 @@\n-a\n+b\n"))

    def test_own_source_of_a_bundled_test(self):
        """mitcad#5881: a bundled test's registration file adds its source to
        the bundle with target_sources beside its add_test; the command names
        only the bundle and a case, so the source counts through that file,
        resolved against the directory of the CMakeLists.txt that includes
        it."""
        source = os.path.join(self.root, "src")
        build = os.path.join(source, "build", "dev")
        os.makedirs(build, exist_ok=True)
        write(os.path.join(source, "geometry", "tests", "test_drawing.cpp"), "x\n" * 500)
        write(os.path.join(source, "geometry", "tests", "test_sections.cpp"), "x\n")
        write(os.path.join(source, "geometry", "tests", "bundled", "drawing_data.hpp"), "x\n")
        write(os.path.join(source, "geometry", "tests", "bundled", "test_drawing.cmake"),
              "# SPDX-License-Identifier: MIT\n"
              "# Drawings (mitcad#471).\n"
              "target_sources(test_geometry_surfaces PRIVATE tests/test_drawing.cpp\n"
              "  \"${CMAKE_CURRENT_LIST_DIR}/drawing_data.hpp\") # tests/test_hidden.cpp\n"
              "# target_sources(test_geometry_surfaces PRIVATE tests/test_sections.cpp)\n"
              "add_test(NAME geometry.drawing COMMAND test_geometry_surfaces drawing)\n")
        write(os.path.join(source, "geometry", "CMakeLists.txt"),
              "target_sources(mitcad_geometry PRIVATE src/drawing.cpp)\n" + "x\n" * 760)
        write(os.path.join(source, "cmake", "TestBundles.cmake"), "x\n" * 50)
        tree = fingerprints.Tree(source, build)
        # As CMake's backtrace graph records it: the add_test in the included
        # file, the include() in the macro, the macro's call in
        # geometry/CMakeLists.txt, that file's own frame.
        graph = {"commands": ["add_test", "include", "mitcad_include_bundled_tests"],
                 "files": [os.path.join(source, "geometry/CMakeLists.txt"),
                           os.path.join(source, "cmake/TestBundles.cmake"),
                           os.path.join(source, "geometry/tests/bundled/test_drawing.cmake")],
                 "nodes": [{"file": 0},
                           {"command": 2, "file": 0, "line": 750, "parent": 0},
                           {"command": 1, "file": 1, "line": 43, "parent": 1},
                           {"command": 0, "file": 2, "line": 6, "parent": 2}]}
        test = {"name": "geometry.drawing", "backtrace": 3,
                "command": [os.path.join(build, "bin", "test_geometry_surfaces"), "drawing"]}
        self.assertEqual(fingerprints.registered_sources(test, graph, tree),
                         ["geometry/tests/test_drawing.cpp", "geometry/tests/bundled/drawing_data.hpp"])
        diff = os.path.join(self.root, "changes.diff")

        def changed(path):
            write(diff, f"--- a/{path}\n+++ b/{path}\n@@ -10,0 +11,431 @@\n+y\n")
            return fingerprints.own_changed(test, graph, tree, fingerprints.read_changes(diff))

        # The reported case: only the test's own source changes, and the
        # plan runs the twice-daily test in a bundle check.
        self.assertTrue(changed("geometry/tests/test_drawing.cpp"))
        self.assertEqual(fingerprints.decision("geometry.drawing", False, "f1", lambda: {"f1"},
                                               category="twice-daily", categories={"bundle"},
                                               own=changed("geometry/tests/test_drawing.cpp")),
                         ("run", "category twice-daily, own files changed"))
        self.assertTrue(changed("geometry/tests/bundled/drawing_data.hpp"))
        # A source the file only names in a comment, another test's source,
        # and a source the including CMakeLists.txt adds to another target.
        self.assertFalse(changed("geometry/tests/test_hidden.cpp"))
        self.assertFalse(changed("geometry/tests/test_sections.cpp"))
        self.assertFalse(changed("geometry/src/drawing.cpp"))
        self.assertEqual(fingerprints.decision("geometry.drawing", False, "f1", lambda: {"f1"},
                                               category="twice-daily", categories={"bundle"},
                                               own=changed("geometry/tests/test_sections.cpp")),
                         ("skip", "category twice-daily"))
        # A test registered in a directory's own CMakeLists.txt: the sources
        # it adds serve every test there, none is the test's own.
        listed = {"name": "geometry.listed", "backtrace": 1,
                  "command": [os.path.join(build, "bin", "test_geometry"), "listed"]}
        listed_graph = {"files": [os.path.join(source, "geometry/CMakeLists.txt")],
                        "nodes": [{"file": 0}, {"command": 0, "file": 0, "line": 700, "parent": 0}]}
        self.assertEqual(fingerprints.registered_sources(listed, listed_graph, tree), [])

    def test_the_file_is_no_input(self):
        source = os.path.join(self.root, "src")
        write(os.path.join(source, "tools", "test-categories.tsv"), "x\tbundle\n")
        write(os.path.join(source, "tools", "check.sh"), "exit 0\n")
        tree = fingerprints.Tree(source, os.path.join(source, "build", "dev"))
        # No folder walk counts it; a test that names it (REQUIRED_FILES) does.
        self.assertEqual(tree.files("tools", flat=True), ["tools/check.sh"])
        self.assertNotIn("tools/test-categories.tsv", tree.files("."))
        self.assertEqual(tree.files("tools/test-categories.tsv"), ["tools/test-categories.tsv"])

    def ui_out(self, categories, text, names):
        """The check script's UI decision: its "category functions" block, sourced alone."""
        path = os.path.join(self.root, "cats.tsv")
        write(path, text)
        script = ("set -u\n"
                  "eval \"$(sed -n '/^# BEGIN category functions/,/^# END category functions/p' \"$1\")\"\n"
                  "CATEGORIES=$2\ncategory_ui_load \"$3\"\nshift 3\n"
                  "for n in \"$@\"; do if ui_category_out \"$n\"; then echo \"$n\"; fi; done\n")
        out = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), categories, path]
                             + list(names), capture_output=True, text=True, check=True).stdout
        return out.split()

    @unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
    def test_the_check_scripts_ui_decision(self):
        text = "ui-gear\ttwice-daily\t2026-12-21\trule C\nui-pinned\tbundle\t2026-12-21\tpinned\n"
        names = ["gear", "pinned", "unlisted"]
        self.assertEqual(self.ui_out("bundle", text, names), ["gear"])
        # A UI test not in the file is in bundle: left out of a twice-daily run.
        self.assertEqual(self.ui_out("twice-daily", text, names), ["pinned", "unlisted"])
        self.assertEqual(self.ui_out("bundle,twice-daily", text, names), [])
        # No --categories: nothing is left out.
        self.assertEqual(self.ui_out("", text, names), [])
        # The default turned round: both readers say the same.
        names = ["gear", "gear-docked", "sketch-arc", "sketch-spline", "sketch"]
        read = fingerprints.Categories(self.TURNED)
        self.assertEqual(self.ui_out("bundle", self.TURNED, names), ["gear-docked", "sketch-spline"])
        self.assertEqual([n for n in names if read.of("ui-" + n) != "bundle"], ["gear-docked", "sketch-spline"])
        self.assertEqual(self.ui_out("twice-daily", self.TURNED, names), ["gear", "sketch-arc", "sketch"])
        self.assertEqual(self.ui_out("", self.TURNED, names), [])

    @unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
    def test_a_ui_tests_own_files(self):
        """Its script, the scripts of its name, and a changed script that no test has the name of."""
        for name, runs in (("gear", "gear.json"), ("gear-docked", "gear.json"), ("place", "place-part.json"),
                           ("place-again", "place-part.json"), ("other", "other.json")):
            write(os.path.join(self.root, "tools", f"ui-{name}-test.sh"), f'run "$root/tools/ui-scripts/{runs}"\n')
        changed = os.path.join(self.root, "changed.txt")
        script = ("set -u\n"
                  "eval \"$(sed -n '/^# BEGIN category functions/,/^# END category functions/p' \"$1\")\"\n"
                  "CATEGORY_CHANGED=$2\ncategory_shared_scripts \"$2\"\nshift 2\n"
                  "for n in \"$@\"; do if ui_own_changed \"$n\"; then echo \"$n\"; fi; done\n")
        names = ["gear", "gear-docked", "place", "place-again", "other"]
        for paths, own in ((["tools/ui-gear-test.sh"], ["gear"]),
                           # A docked twin runs its base's script: the base's test tells of its change.
                           (["tools/ui-scripts/gear.json", "app/main.cpp"], ["gear"]),
                           (["tools/ui-scripts/place-part.json"], ["place", "place-again"]),
                           (["tools/ui-scripts/unused.json", "tools/ui-other-test.sh"], ["other"]),
                           (["core/model/src/lib.rs"], []), ([], [])):
            with self.subTest(paths=paths):
                write(changed, "".join(p + "\n" for p in paths))
                out = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), changed] + names,
                                     capture_output=True, text=True, check=True, cwd=self.root)
                self.assertEqual((out.stdout.split(), out.stderr), (own, ""))

    def test_parts_of_a_shared_program_stay_in_the_bundle(self):
        """No own file of such a part is known (own_changed): the repository's list leaves none out."""
        with open(os.path.join(HERE, "test-categories.tsv"), encoding="utf-8") as f:
            read = fingerprints.Categories(f.read())
        listed = list(read.names) + [stem + ".1" for stem in read.families]
        for name in ["app.unit-1", "app.unit-9", "geometry.suite.skin.2", "geometry.suite.new_part"] + listed:
            if name.startswith(("app.unit-", "geometry.suite.")):
                with self.subTest(name=name):
                    self.assertEqual(read.of(name), "bundle")

    @unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
    def test_the_check_scripts_skip_lines(self):
        """The check script's "plan summary functions" block, sourced alone:
        a log line per skip reason, the extra-slow and category skips left to
        their own lines."""
        path = os.path.join(self.root, "plan.tsv")
        write(path, "core.cam\tskip\tf1\tpassed with these sources\n"
                    "core.model\trun\tf2\tchanged\n"
                    "app.appimage\tskip\tf3\tfull check only\n"
                    "core.expr\tskip\tf4\tpassed with these sources\n"
                    "cli.big\tskip\tf5\textra-slow (changed)\n"
                    "ui.other\tskip\tf6\tcategory twice-daily\n")
        script = ("set -u\n"
                  "eval \"$(sed -n '/^# BEGIN plan summary functions/,/^# END plan summary functions/p' \"$1\")\"\n"
                  "skipped_left_out \"$2\"\n")
        out = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), path],
                             capture_output=True, text=True, check=True).stdout
        self.assertEqual(out.splitlines(), ["== ctest: skipped, passed with these sources: core.cam core.expr",
                                            "== ctest: skipped, full check only: app.appimage"])
        # A plan that skips nothing: no line.
        write(path, "core.model\trun\tf2\tchanged\n")
        out = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), path],
                             capture_output=True, text=True, check=True).stdout
        self.assertEqual(out, "")


@unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
class ChangedCategoryLinesTest(unittest.TestCase):
    """A tree that changes tools/test-categories.tsv: the check script's
    categories_setup in a scratch repository whose origin/dev has BASE."""

    BASE = ("# The categories.\n"
            "parts.of.one.*\tfamily\t2026-12-16\tparts\n"
            "parts.of.one.*\ttwice-daily\t2026-12-16\tslow\n"
            "port.*\tdistinct\t2026-12-16\tdistinct tests\n"
            "port.7\ttwice-daily\t2026-12-16\tslow\n"
            "cli.slow\ttwice-daily\t2026-12-16\tslow\n"
            "cli.other\ttwice-daily\t2026-12-16\tslow\n"
            "ui-gear\ttwice-daily\t2026-12-16\tslow\n"
            "ui-other\ttwice-daily\t2026-12-16\tslow\n")
    LISTED = ("parts.of.one.1", "parts.of.one.2", "port.7", "cli.slow", "cli.other", "ui-gear", "ui-other")

    def setUp(self):
        # A folder per test, used again by the next run and never removed.
        work = os.environ.get("CTEST_FINGERPRINTS_WORK") or os.path.join(HERE, "..", "build",
                                                                          "ctest-fingerprints-self-test")
        self.root = os.path.join(os.path.abspath(work), "category-lines", self.id().rsplit(".", 1)[-1])
        self.logs = os.path.join(self.root, "logs")
        self.repo = os.path.join(self.root, "repo")
        os.makedirs(self.logs, exist_ok=True)
        os.makedirs(self.repo, exist_ok=True)
        self.git("init", "-q")
        self.commit(self.BASE)
        self.git("update-ref", "refs/remotes/origin/dev", "HEAD")

    def git(self, *args):
        subprocess.run(["git", "-C", self.repo, *args], capture_output=True, check=True, env=dict(os.environ, **GIT_ENV))

    def commit(self, text):
        path = os.path.join(self.repo, "tools", "test-categories.tsv")
        if text is None:
            self.git("rm", "-q", "tools/test-categories.tsv")
        else:
            write(path, text)
            self.git("add", "tools")
        self.git("commit", "-q", "--allow-empty", "-m", "x")

    def setup_run(self, text, categories="bundle", **env):
        """The set-up's lines and, by the planner's reader and by the script's
        own for the UI tests, which of LISTED a run of `categories` runs."""
        if text != self.BASE:
            self.commit(text)
        # Without mapfile, as in macOS's bash 3.2, where this test runs too.
        script = ("enable -n mapfile readarray 2> /dev/null\n"
                  "set -uo pipefail\ncd \"$2\" || exit 2\nLOGS=$3 CATEGORIES=$4\n"
                  "eval \"$(sed -n '/^# BEGIN category functions/,/^# END category functions/p' \"$1\")\"\n"
                  "eval \"$(sed -n '/^categories_setup() {/,/^}/p' \"$1\")\"\n"
                  "categories_setup\necho \"runs ${CATEGORIES:-every}\"\n"
                  "for n in gear other; do if ui_category_out \"$n\"; then echo \"out ui-$n\"; fi; done\n")
        done = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), self.repo, self.logs,
                               categories], capture_output=True, text=True, env=dict(os.environ, **GIT_ENV, **env))
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        lines = done.stdout.splitlines()
        wanted = next(x[5:] for x in lines if x.startswith("runs "))
        read = fingerprints.Categories.read(os.path.join(self.logs, "test-categories.tsv"))
        runs = {n for n in self.LISTED if wanted == "every" or read.of(n) in wanted.split(",")}
        ui_out = {x[4:] for x in lines if x.startswith("out ")}
        self.assertEqual(ui_out, {"ui-gear", "ui-other"} - runs, "both readers say the same")
        return [x for x in lines if x.startswith("== ")], runs

    def changed(self, *pairs):
        text = self.BASE
        for old, new in pairs:
            self.assertIn(old, text)
            text = text.replace(old, new)
        return text

    def only_lines(self, text, names, **options):
        """The run stays one of `bundle`, with these names' lines besides."""
        said, runs = self.setup_run(text, **options)
        self.assertRegex(said[0], r"^== categories: bundle \(tools/test-categories\.tsv of ")
        # The line gate tools read as "no category was left out" never comes.
        self.assertFalse([x for x in said if x.startswith("== categories: every category")])
        self.assertEqual(said[1:], ["== categories: %d tests of changed lines are not left out: %s"
                                    % (len(names), " ".join(names))] if names else [])
        return runs

    def test_an_unchanged_file(self):
        self.assertEqual(self.only_lines(self.BASE, []), set())

    def test_a_running_checks_settings_are_not_the_tests(self):
        # As in a bundle's check with pending rows: this file run with the
        # check's own categories file and ref set.
        path = os.path.join(self.root, "check.tsv")
        write(path, "cli.pending\tbundle\t2026-12-22\tpending row\n")
        done = subprocess.run([sys.executable, os.path.abspath(__file__), "ChangedCategoryLinesTest.test_an_unchanged_file"],
                              capture_output=True, text=True,
                              env=dict(os.environ, MITCAD_TEST_CATEGORIES_FILE=path, MITCAD_TEST_CATEGORIES_REF="no/ref",
                                       TMPDIR=os.path.join(self.root, "inner"),
                                       CTEST_FINGERPRINTS_WORK=os.path.join(self.root, "inner")))
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_the_tests_of_changed_lines_run(self):
        # Removed, moved, added with another reason: each of them, and no other.
        text = self.changed(("cli.slow\ttwice-daily\t2026-12-16\tslow\n", ""),
                            ("ui-gear\ttwice-daily\t2026-12-16\tslow", "ui-gear\tbundle\t2026-12-22\tpinned"),
                            ("port.7\ttwice-daily\t2026-12-16\tslow", "port.7\ttwice-daily\t2026-12-22\tslower"))
        self.assertEqual(self.only_lines(text, ["cli.slow", "port.7", "ui-gear"]), {"cli.slow", "port.7", "ui-gear"})

    def test_a_branch_does_not_move_its_own_test_out(self):
        # cli.new is in bundle on dev; the branch's line says twice-daily: it runs.
        text = self.BASE + "cli.new\ttwice-daily\t2026-12-22\tslow\n"
        self.only_lines(text, ["cli.new"])
        read = fingerprints.Categories.read(os.path.join(self.logs, "test-categories.tsv"))
        self.assertEqual(read.of("cli.new"), "bundle")

    def test_a_familys_category_line(self):
        text = self.changed(("parts.of.one.*\ttwice-daily\t2026-12-16\tslow\n", ""))
        self.assertEqual(self.only_lines(text, ["parts.of.one.*"]), {"parts.of.one.1", "parts.of.one.2"})

    def test_comments_and_a_missing_last_line_end(self):
        self.assertEqual(self.only_lines(self.changed(("# The categories.\n", "# The test categories.\n\n# More.\n")), []),
                         set())
        # The last line without its line break: it is changed, and dev's file is whole.
        self.assertEqual(self.only_lines(self.BASE.rstrip("\n"), ["ui-other"]), {"ui-other"})

    def test_a_pending_rows_file_keeps_its_lines(self):
        path = os.path.join(self.root, "pending.tsv")
        write(path, self.BASE + "cli.other\tbundle\t2026-12-22\tpending row")
        text = self.changed(("cli.slow\ttwice-daily\t2026-12-16\tslow\n", ""))
        self.assertEqual(self.only_lines(text, ["cli.slow"], MITCAD_TEST_CATEGORIES_FILE=path), {"cli.slow", "cli.other"})

    def test_a_run_without_bundle(self):
        # The changed lines' tests run there too, whatever dev has them in.
        text = self.changed(("cli.slow\ttwice-daily", "cli.slow\tbundle"))
        said, runs = self.setup_run(text, categories="twice-daily")
        self.assertRegex(said[0], r"^== categories: twice-daily \(")
        self.assertEqual(runs, set(self.LISTED))

    def test_lines_that_tell_no_test_run_every_category(self):
        for text in (self.changed(("port.*\tdistinct", "port.*\tfamily")),
                     self.BASE + "new.group.*\tfamily\t2026-12-22\tparts\n",
                     self.BASE + "cli.new\tnightly\t2026-12-22\tx\n",
                     self.BASE + "cli.new twice-daily\n",
                     self.BASE + "cli.*x\ttwice-daily\t2026-12-22\tx\n",
                     self.BASE + "*\ttwice-daily\t2026-12-27\tthe default\n",
                     self.BASE + "ui-ge*\ttwice-daily\t2026-12-27\ta beginning\n",
                     self.BASE + "parts.of.one.2\ttwice-daily\t2026-12-22\tx\n",
                     None):
            with self.subTest(text=text and text[-40:]):
                said, runs = self.setup_run(text)
                self.assertEqual(len(said), 1)
                self.assertRegex(said[0], "^== categories: every category runs: ")
                self.assertEqual(runs, set(self.LISTED))


@unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
class ChangedFilesTest(unittest.TestCase):
    """The check script's changed_files, whose tests run and report first:
    what the branch changes against the branch it goes to, not everything dev
    is ahead of main (mitcad#6474). A scratch repository: main, a dev ahead of
    it, a branch from dev."""

    def setUp(self):
        # A folder per test, used again by the next run and never removed: what
        # is committed is new in every run.
        work = os.environ.get("CTEST_FINGERPRINTS_WORK") or os.path.join(HERE, "..", "build",
                                                                          "ctest-fingerprints-self-test")
        self.repo = os.path.join(os.path.abspath(work), "changed-files", self.id().rsplit(".", 1)[-1])
        self.new = str(time.time_ns())
        os.makedirs(self.repo, exist_ok=True)
        self.git("init", "-q")
        self.main = self.commit("main.txt", "uncommitted.txt")
        self.dev = self.commit("dev.txt", "app/dev.cpp")
        self.commit("branch.txt")
        write(os.path.join(self.repo, "uncommitted.txt"), self.new + " changed\n")

    def git(self, *args):
        return subprocess.run(["git", "-C", self.repo, *args], capture_output=True, text=True, check=True,
                              env=dict(os.environ, **GIT_ENV)).stdout.strip()

    def commit(self, *names):
        for name in names:
            write(os.path.join(self.repo, name), self.new + "\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        return self.git("rev-parse", "HEAD")

    def changed(self, refs, **env):
        for ref, commit in refs.items():
            self.git("update-ref", "refs/remotes/" + ref, commit)
        script = ("set -uo pipefail\nROOT=$2\n"
                  "eval \"$(sed -n '/^changed_files() {/,/^}/p' \"$1\")\"\nchanged_files\n")
        done = subprocess.run(["bash", "-c", script, "bash", os.path.join(HERE, "check-all.sh"), self.repo],
                              capture_output=True, text=True, env=dict(os.environ, **GIT_ENV, **env))
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        return done.stdout.splitlines()

    def test_the_branchs_own_files(self):
        self.assertEqual(self.changed({"origin/main": self.main, "origin/dev": self.dev}),
                         ["branch.txt", "uncommitted.txt"])

    def test_the_categories_ref(self):
        self.assertEqual(self.changed({"origin/dev": self.main, "origin/features": self.dev},
                                      MITCAD_TEST_CATEGORIES_REF="origin/features"),
                         ["branch.txt", "uncommitted.txt"])

    def test_main_without_dev(self):
        self.assertEqual(self.changed({"origin/main": self.main}),
                         ["app/dev.cpp", "branch.txt", "dev.txt", "uncommitted.txt"])

    def test_neither(self):
        self.assertEqual(self.changed({}), [])


def bash_has_maps():
    """The check script's test drop block uses associative arrays (bash 4)."""
    try:
        return subprocess.run(["bash", "-c", "declare -A m=([a]=1)"], capture_output=True).returncode == 0
    except OSError:
        return False


# The check script's "test drop functions" block, sourced alone, with what it
# reads of the script: ROOT (a git repository), LOGS, ONLY, TEST_DROP_FILE,
# TEST_DROP_OFF, TIMINGS and CORPUS_TESTS. The "plan summary functions" block
# too, for the plan's dropped line.
DROP_SCRIPT = (
    "set -u\n"
    "eval \"$(sed -n '/^# BEGIN test drop functions/,/^# END test drop functions/p' \"$1\")\"\n"
    "eval \"$(sed -n '/^# BEGIN plan summary functions/,/^# END plan summary functions/p' \"$1\")\"\n"
    "ROOT=$2 LOGS=$3 ONLY=$4 TEST_DROP_FILE=$5 TEST_DROP_OFF=$6\n"
    "TIMINGS=$LOGS/timings.tsv\n"
    "CORPUS_TESTS='^(f3d\\.corpus|ipt\\.corpus$)'\n"
    "shift 6\n")

GIT_ENV = {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid", "GIT_COMMITTER_NAME": "t",
           "GIT_COMMITTER_EMAIL": "t@example.invalid", "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}


@unittest.skipIf(os.name == "nt", NO_CHECK_SCRIPT)
@unittest.skipUnless(bash_has_maps(), "the check script needs bash 4")
class TestDropTest(unittest.TestCase):
    """The dropped tests (MITCAD_TEST_DROP_FILE, docs/development.md
    "Dropped tests"): the list's lines, the rule "the tree has the fix of N"
    (carried, published or none), the decision table, the forced leads in
    --only runs, the file of the dropped names, the tests that need a dropped
    fixture setup, the corpus pass, the plan's rows and the leads' result
    lines."""

    def setUp(self):
        work = os.environ.get("CTEST_FINGERPRINTS_WORK")
        if work:
            os.makedirs(work, exist_ok=True)
        self.root = tempfile.mkdtemp(prefix="test-drop-", dir=work or None)
        self.repo = os.path.join(self.root, "repo")
        self.logs = os.path.join(self.root, "logs")
        os.makedirs(self.repo)
        os.makedirs(self.logs)
        self.git("init", "-q")
        self.git("commit", "-q", "--allow-empty", "-m", "base")
        self.base = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "-b", "bundle-dev-5")
        self.git("update-ref", "refs/remotes/origin/dev", self.base)

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def git(self, *args):
        return subprocess.run(["git", "-C", self.repo] + list(args), capture_output=True, text=True, check=True,
                              env=dict(os.environ, **GIT_ENV)).stdout.strip()

    def merge(self, branch, subject):
        """A commit on branch (from the base) merged into the current branch with this subject."""
        here = self.git("rev-parse", "--abbrev-ref", "HEAD")
        self.git("checkout", "-q", "-B", branch, self.base)
        self.git("commit", "-q", "--allow-empty", "-m", "work of " + branch)
        self.git("checkout", "-q", here)
        self.git("merge", "-q", "--no-ff", "-m", subject, branch)
        return self.git("rev-parse", "HEAD")

    def run_block(self, body, only="", lines=None, off="0", args=()):
        path = os.path.join(self.root, "test-drop.tsv")
        if lines is not None:
            write(path, "".join("\t".join(str(f) for f in line) + "\n" for line in lines))
        given = path if lines is not None else ""
        return subprocess.run(["bash", "-c", DROP_SCRIPT + body, "bash", os.path.join(HERE, "check-all.sh"),
                               self.repo, self.logs, only, given, off] + list(args),
                              capture_output=True, text=True, check=True).stdout

    def fixed(self, n, sha):
        return self.run_block('drop_fixed "$1" "$2" > /dev/null; echo "$DROP_FIXED"', args=(str(n), sha)).strip()

    def line(self, name, role="lead", group=None, ticket=12, proven="0", sha=None):
        return (name, ticket, 1797900000, sha or self.base, group or name, role, proven, "stalls the checks")

    def decisions(self, lines, only=""):
        out = self.run_block('drop_decide ctest > /dev/null\n'
                             'for n in "${DROP_NAMES[@]}"; do echo "$n ${DROP_DECISION[$n]}"; done',
                             only=only, lines=lines)
        return dict(x.split() for x in out.splitlines())

    def test_the_lines(self):
        lines = [self.line("core.lead"),
                 ("core.member", "mitcad#12", 1797900000, self.base, "core.lead", "member", "0", ""),
                 ("core.bad_ticket", "x12", 1797900000, self.base, "core.bad_ticket", "lead", "0", "r"),
                 ("core.bad_role", 12, 1797900000, self.base, "core.bad_role", "boss", "0", "r"),
                 ("core.bad_proven", 12, 1797900000, self.base, "core.bad_proven", "lead", "yes", "r"),
                 ("core.(bad)", 12, 1797900000, self.base, "core.bad", "lead", "0", "r")]
        path = os.path.join(self.root, "test-drop.tsv")
        out = self.run_block('drop_read\necho "names: ${DROP_NAMES[*]}"\necho "ticket: ${DROP_TICKET[core.member]}"\n'
                             'echo "lead: ${DROP_LEAD[core.lead]}"', lines=lines)
        self.assertIn("names: core.lead core.member", out)
        self.assertIn("ticket: 12", out)
        self.assertIn("lead: core.lead", out)
        for n, why in ((3, "ticket"), (4, "lead or member"), (5, "proven"), (6, "name")):
            self.assertIn("== test drop: line %d of %s ignored (%s)" % (n, path, why), out)
        # Comments and blank lines are no lines; a missing file drops nothing.
        write(path, "# a comment\n\n")
        out = subprocess.run(["bash", "-c", DROP_SCRIPT + 'drop_read\necho "names: ${#DROP_NAMES[@]}"',
                              "bash", os.path.join(HERE, "check-all.sh"), self.repo, self.logs, "", path, "0"],
                             capture_output=True, text=True, check=True).stdout
        self.assertEqual(out.strip(), "names: 0")
        self.assertEqual(self.run_block('drop_read "$LOGS/none.tsv"; echo "${#DROP_NAMES[@]}"').strip(), "0")

    def test_the_fix_rule(self):
        # Nothing merged: no fix.
        self.assertEqual(self.fixed(12, self.base), "none")
        # A bundle carrying fix-12: carried; another number does not match.
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        self.assertEqual(self.fixed(12, self.base), "carried")
        self.assertEqual(self.fixed(123, self.base), "none")
        self.assertEqual(self.fixed(1, self.base), "none")
        # Published: the merge is on origin/dev.
        self.git("update-ref", "refs/remotes/origin/dev", "HEAD")
        self.assertEqual(self.fixed(12, self.base), "published")
        # An earlier round published before the drop: dev's commit at the drop
        # holds it, so it does not count.
        dev = self.git("rev-parse", "HEAD")
        self.assertEqual(self.fixed(12, dev), "none")
        # A later round (fix-12-r2) and an intake of the ticket carry it.
        self.merge("fix-12-r2", "Merge branch 'fix-12-r2' into bundle-dev-6")
        self.assertEqual(self.fixed(12, dev), "carried")
        self.git("reset", "-q", "--hard", dev)
        self.merge("intake-red-12-guide", "Merge remote-tracking branch 'origin/intake-red-12-guide' into bundle-dev-6")
        self.assertEqual(self.fixed(12, dev), "carried")
        self.git("reset", "-q", "--hard", dev)
        # dev merged into the fix branch is no fix.
        self.merge("other", "Merge remote-tracking branch 'origin/dev' into fix-12")
        self.assertEqual(self.fixed(12, dev), "none")
        # A commit not in the repository: no fix, with a line.
        out = self.run_block('drop_fixed 12 0123456789abcdef; echo "$DROP_FIXED"')
        self.assertIn("is not in this repository: no fix", out)
        self.assertEqual(out.splitlines()[-1], "none")

    def test_a_features_bundle(self):
        # fix-12 published to features after the drop: a features bundle on
        # top of it does not carry it (it is on origin/features), the fix is
        # published there.
        self.merge("fix-12", "Merge branch 'fix-12' into publish-features-2")
        self.git("update-ref", "refs/remotes/origin/features", "HEAD")
        self.merge("fix-40", "Merge branch 'fix-40' into bundle-features-3")
        self.assertEqual(self.fixed(12, self.base), "published")
        self.assertEqual(self.fixed(40, self.base), "carried")

    def test_the_table(self):
        lead, member = self.line("core.lead"), self.line("core.member", role="member", group="core.lead")
        proven_lead = self.line("core.lead", proven="1797910000:/logs/check-bundle-dev-4.log")
        # No fix in the tree: everything is dropped, proven or not.
        self.assertEqual(self.decisions([lead, member]), {"core.lead": "drop", "core.member": "drop"})
        self.assertEqual(self.decisions([proven_lead, member]), {"core.lead": "drop", "core.member": "drop"})
        # The fix carried: the unproven lead is forced, its members stay out;
        # once the lead is proven all run by the usual rules.
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        self.assertEqual(self.decisions([lead, member]), {"core.lead": "force", "core.member": "drop"})
        self.assertEqual(self.decisions([proven_lead, member]), {"core.lead": "run", "core.member": "run"})
        # A member without a lead line waits as for an unproven lead.
        self.assertEqual(self.decisions([member]), {"core.member": "drop"})
        # The fix published only: an unproven lead is dropped (never forced
        # into every bundle) unless --only names it (the hand route to its
        # proof); a proven group runs.
        self.git("update-ref", "refs/remotes/origin/dev", "HEAD")
        self.assertEqual(self.decisions([lead, member]), {"core.lead": "drop", "core.member": "drop"})
        self.assertEqual(self.decisions([lead, member], only="ctest:core.lead"),
                         {"core.lead": "force", "core.member": "drop"})
        self.assertEqual(self.decisions([lead], only="ctest:core.other"), {"core.lead": "drop"})
        self.assertEqual(self.decisions([proven_lead, member]), {"core.lead": "run", "core.member": "run"})
        # A dropped test named in --only is dropped all the same.
        self.git("update-ref", "refs/remotes/origin/dev", self.base)
        self.assertEqual(self.decisions([self.line("core.x", ticket=99)], only="ctest:core.x"), {"core.x": "drop"})

    def test_forced_leads_in_only_runs(self):
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        lines = [self.line("core.lead"), self.line("ui-gear", ticket=12), self.line("f3d.corpus_x", ticket=12)]
        body = ('drop_decide start > /dev/null\n'
                'echo "ctest: $(drop_ctest_forced | tr "\\n" " ")"\n'
                'if drop_ui_forced gear; then echo "ui: gear"; else echo "ui: none"; fi\n'
                'if drop_corpus_forced; then echo "corpus: $(drop_corpus_leads)"; else echo "corpus: none"; fi\n')
        for only in ("", "ui", "ctest:core.other", "fmt"):
            out = self.run_block(body, only=only, lines=lines)
            self.assertIn("ctest: core.lead ", out, only)
            self.assertIn("ui: gear", out, only)
            self.assertIn("corpus: ^f3d\\.corpus_x$", out, only)
        # recheck.sh's build-only first run runs no test, no forced lead.
        for only in ("build", "configure,build"):
            out = self.run_block(body, only=only, lines=lines)
            self.assertIn("ctest: \n", out, only)
            self.assertIn("ui: none", out, only)
            self.assertIn("corpus: none", out, only)
        # The decision's lines in the log.
        out = self.run_block("drop_decide start", lines=lines)
        self.assertIn("== test drop: core.lead force (mitcad#12, lead, group core.lead, since ", out)
        self.assertIn("== test drop: at start: 0 dropped, forced: core.lead ui-gear f3d.corpus_x", out)

    def test_the_excluded_names(self):
        lines = [self.line("core.foo"), self.line("a+b.c"), self.line("ui-gear"), self.line("ipt.corpus")]
        out = self.run_block('drop_decide ctest > /dev/null\necho "${DROP_OUT[*]}"\ncat "$DROP_FILE"\n'
                             'if drop_corpus_dropped; then echo corpus-dropped; fi', lines=lines)
        # The names as they are, a line each, in a file of the point's own; a
        # UI test is none of ctest's.
        path = os.path.join(self.logs, "test-drop-ctest.names")
        self.assertEqual(out.splitlines(), ["--exclude-from-file " + path, "core.foo", "a+b.c", "ipt.corpus",
                                            "corpus-dropped"])
        # Only UI tests dropped: ctest is told nothing.
        out = self.run_block('drop_decide ctest > /dev/null\necho "[${DROP_OUT[*]+x}]"', lines=[self.line("ui-gear")])
        self.assertEqual(out.strip(), "[]")
        # No corpus test dropped: the corpus step keeps its pass.
        out = self.run_block('drop_decide ctest > /dev/null\n'
                             'if drop_corpus_dropped; then echo corpus-dropped; else echo kept; fi',
                             lines=[self.line("core.foo")])
        self.assertEqual(out.strip(), "kept")

    def test_the_plan_rows(self):
        plan = os.path.join(self.logs, "ctest-plan.tsv")
        write(plan, "core.foo\trun\tf1\tchanged\ncore.bar\trun\tf2\tchanged\ncore.old\tskip\tf3\tpassed with these sources\n")
        out = self.run_block('drop_decide ctest > /dev/null\ndrop_plan_rows "$LOGS/ctest-plan.tsv"\n'
                             'skipped_left_out "$LOGS/ctest-plan.tsv"', lines=[self.line("core.foo")])
        with open(plan) as f:
            self.assertEqual(f.read(), "core.foo\tskip\tf1\tdropped mitcad#12\ncore.bar\trun\tf2\tchanged\n"
                                       "core.old\tskip\tf3\tpassed with these sources\n")
        self.assertEqual(out.splitlines(), ["== ctest: skipped, passed with these sources: core.old",
                                            "== ctest: dropped: core.foo (mitcad#12)"])

    def test_any_number_of_names(self):
        """More names than one ctest expression takes (about 1400): none is ignored."""
        lines = [self.line("core.part_%04d" % i, role="member" if i else "lead", group="core.part_0000")
                 for i in range(1500)]
        # The fix and the date are looked up once per name: replaced here, they are not what is tested.
        out = self.run_block('drop_fixed() { DROP_FIXED=none; }\ndate() { echo then; }\n'
                             'drop_decide ctest | tail -n 1\nwc -l < "$LOGS/test-drop-ctest.names"', lines=lines)
        self.assertEqual([x.strip() for x in out.splitlines()], ["== test drop: at ctest: 1500 dropped", "1500"])

    # A setup and its fixture's tests: "one" sets up fx, "two" and "three" need
    # it, "three" sets up more, which "four" needs; "tidy" cleans fx up.
    LISTING = {"tests": [
        {"name": "cli.one", "properties": [{"name": "FIXTURES_SETUP", "value": ["fx"]}]},
        {"name": "cli.two", "properties": [{"name": "FIXTURES_REQUIRED", "value": ["fx"]}]},
        {"name": "cli.three", "properties": [{"name": "FIXTURES_REQUIRED", "value": ["fx"]},
                                             {"name": "FIXTURES_SETUP", "value": ["more"]}]},
        {"name": "cli.four", "properties": [{"name": "FIXTURES_REQUIRED", "value": ["more"]}]},
        {"name": "cli.tidy", "properties": [{"name": "FIXTURES_CLEANUP", "value": ["fx"]}]},
        {"name": "cli.alone", "properties": [{"name": "TIMEOUT", "value": 60.0}]}]}

    def needs(self, lines, listing=None):
        """drop_decide and drop_needs over LISTING: (the names left out, the plan's rows, the output)."""
        path = os.path.join(self.logs, "listing.json")
        write(path, json.dumps(self.LISTING) if listing is None else listing)
        plan = os.path.join(self.logs, "ctest-plan.tsv")
        names = [t["name"] for t in self.LISTING["tests"]]
        write(plan, "".join("%s\trun\tf\tchanged\n" % n for n in names))
        out = self.run_block('drop_listing() { cat "$LOGS/listing.json"; }\ndrop_decide ctest\ndrop_needs ctest\n'
                             'drop_plan_rows "$LOGS/ctest-plan.tsv"', lines=lines)
        with open(os.path.join(self.logs, "test-drop-ctest.names")) as f:
            left_out = f.read().split()
        with open(plan) as f:
            rows = {x.split("\t")[0]: (x.split("\t")[1], x.rstrip("\n").split("\t")[3]) for x in f}
        return left_out, rows, out

    def test_what_needs_a_dropped_setup_is_dropped(self):
        left_out, rows, out = self.needs([self.line("cli.one")])
        self.assertEqual(sorted(left_out), ["cli.four", "cli.one", "cli.three", "cli.tidy", "cli.two"])
        self.assertEqual(rows["cli.two"], ("skip", "dropped mitcad#12"))
        self.assertEqual(rows["cli.four"], ("skip", "dropped mitcad#12"))
        self.assertEqual(rows["cli.alone"], ("run", "changed"))
        self.assertIn("== test drop: cli.two drop (mitcad#12, member, group cli.one, since ", out)
        self.assertIn("ctest: it needs cli.one, which is dropped)", out)
        # A test that only needs a fixture drops alone; its setup stays.
        self.assertEqual(self.needs([self.line("cli.two")])[0], ["cli.two"])

    def test_a_member_does_not_return_before_its_setup(self):
        # cli.two's own group is proven and its fix is here, but cli.one was
        # dropped again as a group of its own, with a later drop's commit.
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        later = self.git("rev-parse", "HEAD")
        lines = [self.line("cli.lead", proven="1797910000:/x.log"),
                 self.line("cli.two", role="member", group="cli.lead"), self.line("cli.one", sha=later)]
        self.assertEqual(self.decisions(lines), {"cli.lead": "run", "cli.two": "run", "cli.one": "drop"})
        left_out, rows, out = self.needs(lines)
        self.assertIn("cli.two", left_out)
        self.assertEqual(rows["cli.two"], ("skip", "dropped mitcad#12"))
        self.assertIn("== test drop: cli.two drop (mitcad#12, member, group cli.lead, since ", out)

    def test_a_forced_lead_runs_with_its_setup(self):
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        left_out, rows, _ = self.needs([self.line("cli.two"), self.line("cli.one", ticket=99)])
        self.assertNotIn("cli.two", left_out)
        self.assertEqual(rows["cli.two"][0], "run")
        self.assertEqual(rows["cli.three"], ("skip", "dropped mitcad#99"))

    def test_a_listing_that_cannot_be_read(self):
        left_out, rows, out = self.needs([self.line("cli.one")], listing="")
        self.assertEqual(left_out, ["cli.one"])
        self.assertEqual(rows["cli.two"][0], "run")
        self.assertIn("== test drop: no listing of the tests", out)

    def test_the_leads_results(self):
        self.merge("fix-12", "Merge branch 'fix-12' into bundle-dev-5")
        log = os.path.join(self.logs, "ctest.log")
        write(log, "  1/2 Test #1: core.lead ...................   Passed    0.50 sec\n"
                   "  2/2 Test #2: core.failing ................***Failed    1.00 sec\n")
        write(os.path.join(self.logs, "timings.tsv"), "step\tseconds\tresult\nui-gear\t20\tFAIL\nui-gear\t30\tok-again\n")
        lines = [self.line("core.lead"), self.line("core.failing", ticket=12), self.line("core.absent"),
                 self.line("ui-gear")]
        out = self.run_block('drop_decide start > /dev/null\n'
                             'drop_lead_result ctest "$LOGS/ctest.log" core.lead core.failing core.absent\n'
                             'drop_lead_result ui "" gear', lines=lines)
        result = [x.split(" (")[0] for x in out.splitlines()]
        self.assertEqual(result, ["== test drop: core.lead ran: ok", "== test drop: core.failing ran: FAIL",
                                  "== test drop: core.absent ran: not run",
                                  "== test drop: ui-gear ran: FAIL"])
        self.assertIn("(passed only when run again) (mitcad#12, carried, bundle-dev-5 ", out.splitlines()[3])
        with open(os.path.join(self.logs, "test-drop.tsv")) as f:
            self.assertIn("ctest\tcore.lead\tran\tok\n", f.read())

    def test_no_test_drop(self):
        # --no-test-drop empties the list's name: nothing is dropped, the log says so.
        out = self.run_block('drop_decide start\necho "[${DROP_OUT[*]+x}]"', off="1")
        self.assertEqual(out.splitlines(), ["== test drop: off (--no-test-drop): no test is dropped or forced", "[]"])
        with open(os.path.join(HERE, "check-all.sh"), encoding="utf-8") as f:
            self.assertIn('--no-test-drop) TEST_DROP_FILE=""; TEST_DROP_OFF=1; shift ;;', f.read())
        # Without a list nothing is dropped and nothing is said.
        self.assertEqual(self.run_block('drop_decide start\necho "[${DROP_OUT[*]+x}]"').strip(), "[]")


if __name__ == "__main__":
    unittest.main()
