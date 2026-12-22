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

The plan's decision for a test labelled extra-slow (mitcad#5264): left out
of every check unless asked for.

The scratch folders go under CTEST_FINGERPRINTS_WORK (the ctest's build
folder), else the system's temporary folder.
"""

import importlib.util
import json
import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("ctest_fingerprints",
                                              os.path.join(HERE, "ctest-fingerprints.py"))
fingerprints = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fingerprints)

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

    def test_a_model_change_selects_the_cli_test(self):
        cli = self.checkout.fingerprint("cli.fillet")
        sheet = self.checkout.fingerprint("geometry.sheet")
        write(os.path.join(self.checkout.source, "core", "model", "src", "lib.rs"),
              "pub fn model() -> i32 { 2 }\n")
        self.assertNotEqual(self.checkout.fingerprint("cli.fillet"), cli)
        self.assertEqual(self.checkout.fingerprint("geometry.sheet"), sheet)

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
        c = fingerprints.Categories("sldprt.corpus.*\ttwice-daily\n"
                                    "geometry.suite.skin.*\tfamily\n"
                                    "geometry.suite.skin.1\ttwice-daily\n"
                                    "cli.x\tnightly\n")
        self.assertEqual(len(c.problems), 3, c.problems)
        # A part's own line never moves it: the family's category decides.
        self.assertEqual(c.of("geometry.suite.skin.1"), "bundle")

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

    def test_the_repository_file_is_valid(self):
        c = fingerprints.Categories.read(os.path.join(HERE, "test-categories.tsv"))
        self.assertEqual(c.problems, [])
        self.assertIn("sldprt.corpus", c.groups)


if __name__ == "__main__":
    unittest.main()
