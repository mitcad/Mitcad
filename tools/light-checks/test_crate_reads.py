#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""crate-reads.py on fixture crates and on this repository's own (mitcad#6474)."""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "crate-reads.py"
CMAKE = "core/CMakeLists.txt"
SOURCE = "core/part/src/tests.rs"
OUTER = "tools/runner/src/tests.rs"
DIR = 'env!("CARGO_MANIFEST_DIR")'
TREE = {
    "core/Cargo.toml": '[workspace]\nmembers = ["part", "deep/api", "../tools/runner", "zip"]\n',
    "core/part/Cargo.toml": '[package]\nname = "x-part"\n',
    "core/deep/api/Cargo.toml": '[package]\nname = "x-api"\n',
    "tools/runner/Cargo.toml": '[package]\nname = "x-runner"\n',
    "core/zip/Cargo.toml": '[package]\nname = "x-zip"\n',
    "app/Snapshot.hpp": "\n", "docs/guide/a.md": "\n", "cmake/Scale.cmake": "\n",
}
# The reads that no registration declared, and what each opens.
REPORTED = {
    "core/model/src/features/mod.rs": "app/browser/DocumentSnapshot.hpp",
    "core/model-leaves/src/features/drives.rs": "tools/libraries/profiles/linear-belts.json",
    "core/model-base/src/notice.rs": "app/framework/ModelMessageTemplates.cpp",
    "core/model-base/src/appearance/online_textures.rs": "docs/user-guide",
    "core/vcs/src/tests/library_build.rs": "tools/libraries/profiles/timber-fasteners.json",
    "core/model-tests/print/src/print_library_tests.rs": "tools/libraries/print-library",
    "core/model-tests/api/src/script_export_tests.rs": "tools/cli/tests",
    "core/model-tests/api/src/drafting_viewport_5584_tests.rs": "tools/cli/tests/drafting_viewport_5584.json",
    "core/model-tests/api/src/drafting_dynamic_5191_tests.rs": "tools/ui-scripts/drafting-dynamic-door.dxf",
    "core/model-tests/api/src/drafting_dynamic_5230_tests.rs": "tools/ui-scripts/drafting-dynamic-door.dxf",
    "core/model-tests/api/src/drafting_properties_5217_tests.rs": "tools/ui-scripts/drafting-dynamic-door.dxf",
}


def cmake(*calls):
    return "".join(f"  mitcad_cargo_test({call})\n" for call in calls)


def real(name):
    with open(os.path.join(lctest.REPO, name), encoding="utf-8") as handle:
        return handle.read()


class CrateReads(lctest.Case):
    def opened(self, source, registration="core.part x-part", name=SOURCE):
        """The (line, path) of the findings with this source and registration."""
        self.write({**TREE, name: source, CMAKE: cmake(registration)})
        status, lines = self.check(CHECK, "--files", name)
        found = [re.match(r"[^:]+:(\d+): the tests of \S+ open (\S+), ", line) for line in self.findings(lines)]
        self.assertEqual(status, 1 if found else 0, lines)
        return [(int(match.group(1)), match.group(2)) for match in found]

    def test_a_read_and_its_declaration(self):
        source = f'fn f() {{\n    Path::new({DIR})\n        .join("../../app/Snapshot.hpp");\n}}\n'
        self.assertEqual(self.opened(source), [(2, "app/Snapshot.hpp")])
        for reads in ("app/Snapshot.hpp", "app", "tools/x app/Snapshot.hpp", "app PARTS a tests::a::"):
            with self.subTest(reads=reads):
                self.assertEqual(self.opened(source, "core.part x-part READS " + reads), [])
        for other in ("core.part x-part READS app/Snap", "core.part x-part PARTS app app", "core.api x-api READS app",
                      "core.part x-part) # READS app"):
            with self.subTest(other=other):
                self.assertEqual(len(self.opened(source, other)), 0 if "x-api" in other else 1)

    def test_other_ways_to_write_the_path(self):
        for source, path in ((f'format!("{{}}/../../app/Snapshot.hpp", {DIR})', "app/Snapshot.hpp"),
                             (f'format!(\n"{{}}/../../app/fonts/{{name}}.ttf",\n{DIR}\n)', "app/fonts"),
                             (f'PathBuf::from({DIR}).join("../..").join("app/x.hpp")', "app/x.hpp")):
            with self.subTest(source=source):
                self.assertEqual([found for _, found in self.opened(source)], [path])

    def test_the_repositorys_root(self):
        source = (f'fn root() -> PathBuf {{\n    Path::new({DIR}).join("../..")\n}}\n'
                  'fn f() { root().join("app"); root().join("core/part"); root().join("no-such"); f.0.join("docs"); }\n')
        self.assertEqual(self.opened(source), [(4, "app")])
        self.assertEqual(self.opened(source, "core.part x-part READS app"), [])

    def test_markdown_documents_are_named(self):
        # A declared folder counts without its Markdown documents.
        source = f'Path::new({DIR}).join("../../docs/guide/a.md")'
        self.assertEqual(self.opened(source, "core.part x-part READS docs/guide"), [(1, "docs/guide/a.md")])
        self.assertEqual(self.opened(source, "core.part x-part READS docs/guide/*.md"), [])
        folder = f'Path::new({DIR}).join("../../docs/guide")'
        self.assertEqual(self.opened(folder, "core.part x-part READS docs/guide/*.md"), [])

    def test_no_finding(self):
        for source in (f'Path::new({DIR}).join("samples/a.json")', f'Path::new({DIR}).join("../zip/a.json")',
                       f'Path::new({DIR}).join("../../build/scratch")', 'dir.join("../../app/x.hpp")',
                       f'// Path::new({DIR}).join("../../app/x.hpp")\n', 'include_str!("../../../app/Snapshot.hpp")'):
            with self.subTest(source=source):
                self.assertEqual(self.opened(source), [])
        # A crate without a ctest of its own.
        self.assertEqual(self.opened(f'Path::new({DIR}).join("../../app/x.hpp")', "core.api x-api"), [])

    def test_a_crate_outside_core(self):
        source = f'Path::new({DIR}).join("tests/a.txt");\nPath::new({DIR}).join("../../cmake/Scale.cmake");\n'
        self.assertEqual(self.opened(source, "tools.runner x-runner", OUTER), [(2, "cmake/Scale.cmake")])
        self.assertEqual(self.opened(source, "tools.runner x-runner READS cmake/Scale.cmake", OUTER), [])

    def test_crates_registered_in_a_loop(self):
        self.write({**TREE, "core/zip/src/lib.rs": f'Path::new({DIR}).join("../../app/x.hpp")',
                    CMAKE: "foreach(crate zip part)\n" + cmake("core.${crate} x-${crate}") + "endforeach()\n"})
        status, lines = self.check(CHECK, "--all")
        self.assertEqual((status, len(self.findings(lines))), (1, 1), lines)

    def test_what_a_branch_changed(self):
        source = f'Path::new({DIR}).join("../../app/Snapshot.hpp")\n'
        declared = cmake("core.part x-part READS app/Snapshot.hpp")
        self.base({**TREE, SOURCE: source, CMAKE: declared})
        self.commit({"core/part/src/lib.rs": "\n"})
        self.assertEqual(self.check(CHECK, "--base", "base")[0], 0)
        # The declaration taken away: every crate's sources are read.
        self.commit({CMAKE: cmake("core.part x-part")})
        status, lines = self.check(CHECK, "--base", "base")
        self.assertEqual((status, len(self.findings(lines))), (1, 1), lines)

    def test_the_reported_reads(self):
        """This repository's sources with its registrations as they were:
        without READS each is a finding, with them none is."""
        registrations = real(CMAKE)
        without = re.sub(r"\s+READS\s[^()]*?(?=\s+PARTS\s|\))", "", registrations)
        self.assertNotEqual(without, registrations)
        members = re.findall(r'"([^"]+)"', re.search(r"^members = \[(.*?)\]", real("core/Cargo.toml"), re.M | re.S).group(1))
        tree = {"core/Cargo.toml": real("core/Cargo.toml")}
        tree.update({f"core/{m}/Cargo.toml": real(f"core/{m}/Cargo.toml") for m in members if not m.startswith("..")})
        tree.update({name: real(name) for name in REPORTED})
        for text, wanted in ((without, set(REPORTED.items())), (registrations, set())):
            self.write({**tree, CMAKE: text})
            lines = self.check(CHECK, "--files", *REPORTED)[1]
            self.assertEqual({(line.split(":")[0], re.search(r" open (\S+), ", line).group(1))
                              for line in self.findings(lines)}, wanted)

    def test_every_crate_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
