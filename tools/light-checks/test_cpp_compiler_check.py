#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""cpp-compiler-check.py with a stand-in compiler (mitcad#5410): the
commands it builds from another tree's compile_commands.json and the
findings it reads from the compiler's output."""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

# A stand-in compiler: it refuses a source with REFUSED in it, as GCC words
# an error, warns of one with WARNED, and writes its arguments to a log.
FAKE = """# SPDX-License-Identifier: MIT
import sys
args = sys.argv[1:]
with open(sys.argv[0] + ".log", "a", encoding="utf-8") as log:
    log.write(" ".join(args) + "\\n")
source = args[-1]
text = open(source, encoding="utf-8").read()
status = 0
for number, line in enumerate(text.split("\\n"), 1):
    if "REFUSED" in line:
        print(f"{source}:{number}:5: error: could not convert a handle", file=sys.stderr)
        status = 1
    if "WARNED" in line:
        print(f"{source}:{number}:1: warning: unused variable [-Wunused-variable]", file=sys.stderr)
sys.exit(status)
"""


class CppCompilerCheck(lctest.Case):
    def fixture(self):
        slot = os.path.join(self.folder, "slot")
        build = os.path.join(slot, "build", "dev")
        os.makedirs(build)
        entries = [
            {"directory": build, "file": f"{slot}/geometry/src/join.cpp",
             "command": f"/usr/bin/c++ -DX=1 -I{build}/gen -I{slot}/geometry/include -isystem {build}/vcpkg/include "
                        f"-std=c++17 -o geometry/join.cpp.o -c {slot}/geometry/src/join.cpp"},
            {"directory": build, "file": f"{slot}/geometry/src/fine.cpp",
             "command": f"ccache /usr/bin/c++ -I{slot}/geometry/include -MD -MF fine.d -o fine.o -c "
                        f"{slot}/geometry/src/fine.cpp"},
        ]
        commands = os.path.join(self.folder, "compile_commands.json")
        with open(commands, "w", encoding="utf-8") as handle:
            json.dump(entries, handle)
        fake = os.path.join(self.folder, "fakecc.py")
        with open(fake, "w", encoding="utf-8") as handle:
            handle.write(FAKE)
        self.base({"geometry/src/join.cpp": "int a;\n", "geometry/src/fine.cpp": "int b;\n",
                   "geometry/src/join.hpp": "int c;\n", "geometry/src/other/x.cpp": "int d;\n"})
        return slot, build, commands, fake

    def run_check(self, commands, slot, fake, *more):
        return self.check("cpp-compiler-check.py", "--base", "base", "--compile-commands", commands,
                          "--from-tree", slot, "--compiler", f"{sys.executable} {fake}", *more)

    def test_the_compilers_errors_and_warnings_are_findings(self):
        slot, build, commands, fake = self.fixture()
        status, lines = self.run_check(commands, slot, fake)
        self.assertEqual(status, 0, lines)
        self.assertIn("cpp-compiler-check: no C or C++ source to compile", lines)
        self.write({"geometry/src/join.cpp": "int a;\nauto f = REFUSED;\n", "geometry/src/fine.cpp": "WARNED\n"})
        status, lines = self.run_check(commands, slot, fake)
        self.assertEqual(status, 1, lines)
        self.assertEqual(self.findings(lines), [
            "geometry/src/fine.cpp:1:1: warning: unused variable [-Wunused-variable]",
            "geometry/src/join.cpp:2:5: error: could not convert a handle"], lines)
        with open(fake + ".log", encoding="utf-8") as handle:
            calls = sorted(handle.read().splitlines())
        # The worktree's source and include folder, the build's generated
        # and installed headers, no output or dependency file.
        self.assertEqual(calls, [
            f"-fsyntax-only -DX=1 -I{build}/gen -I{self.root}/geometry/include -isystem {build}/vcpkg/include "
            f"-std=c++17 {self.root}/geometry/src/join.cpp",
            f"-fsyntax-only -I{self.root}/geometry/include {self.root}/geometry/src/fine.cpp"])

    def test_a_header_brings_its_source_and_a_new_file_its_folders_command(self):
        slot, _, commands, fake = self.fixture()
        self.write({"geometry/src/join.hpp": "int c2;\n", "geometry/src/new.cpp": "REFUSED\n",
                    "geometry/src/other/x.cpp": "int e;\n"})
        status, lines = self.run_check(commands, slot, fake, "--list")
        self.assertEqual(status, 0, lines)
        listed = [line.split(":")[0] for line in lines if line.startswith("geometry/")]
        self.assertEqual(listed, ["geometry/src/join.cpp", "geometry/src/new.cpp"], lines)
        self.assertIn("skip geometry/src/other/x.cpp: no compile command for it or its folder", lines)
        self.assertIn(f"{self.root}/geometry/src/new.cpp", [line for line in lines if "new.cpp" in line][0])
        status, lines = self.run_check(commands, slot, fake)
        self.assertEqual(self.findings(lines), ["geometry/src/new.cpp:1:5: error: could not convert a handle"])

    def test_a_compiler_is_needed(self):
        slot, _, commands, _ = self.fixture()
        status, lines = self.check("cpp-compiler-check.py", "--compile-commands", commands, "--from-tree", slot)
        self.assertEqual(status, 2, lines)


if __name__ == "__main__":
    lctest.main()
