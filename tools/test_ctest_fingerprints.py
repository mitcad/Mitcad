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

The scratch folders go under CTEST_FINGERPRINTS_WORK (the ctest's build
folder), else the system's temporary folder.
"""

import importlib.util
import json
import os
import shutil
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("ctest_fingerprints",
                                              os.path.join(HERE, "ctest-fingerprints.py"))
fingerprints = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fingerprints)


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

    def test_an_unknown_test_has_no_lines(self):
        self.assertIsNone(self.checkout.lines("cli.missing"))


if __name__ == "__main__":
    unittest.main()
