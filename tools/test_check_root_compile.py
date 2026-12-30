#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""check-root-compile.py on OCCT's files (mitcad#7334): which files a changed
port patch selects, that a handle of a derived class copy-initialized as one
of its base, which the build root's GCC 13 refuses, fails the check, and that a
source no patch changes is compiled with the patched headers (mitcad#7682). On
a small checkout with a port of its own: OCCT's archive of a few files and
four patches. And that a file finds the includes the port's own build finds
(mitcad#7617).

    python3 tools/test_check_root_compile.py StandInRoot
        the ctest repo.root-compile-port: a stand-in build root, whose
        compiler refuses that handle by its text, or is the host's own on
        three files of a few lines
    python3 tools/test_check_root_compile.py BuildRootGcc
        the check itself runs it after compiling OCCT's files (check-all's
        root-compile row): the build root's own GCC
        (MITCAD_LINUX_BUILD_ROOT) on the headers of the OCCT that the build
        $ROOT_COMPILE_BUILD installed

    python3 tools/test_check_root_compile.py
        the ctest repo.check-root-compile, HeaderUsersTest alone: the choice
        of files for changed headers, what ninja's dependency log says, and
        the few files that compile each header once (--header-users one);
        nothing is compiled

The checkouts go to $ROOT_COMPILE_WORK (default
build/root-compile-self-test), overwritten by each run and never removed.
"""

import gzip
import hashlib
import importlib.util
import io
import os
import re
import shutil
import subprocess
import sys
import tarfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("check_root_compile", os.path.join(HERE, "check-root-compile.py"))
root_compile = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(root_compile)
WORK = os.path.abspath(os.environ.get("ROOT_COMPILE_WORK")
                       or os.path.join(HERE, "..", "build", "root-compile-self-test"))
PORT = "third_party/vcpkg-ports/opencascade"
PACKAGE = "src/ModelingAlgorithms/TKFillet/Some"
NEIGHBOUR = "src/ModelingAlgorithms/TKFillet/Near"

# OCCT's archive. Some_Unlisted.cxx is not in FILES.cmake and Draw is not
# among the installed toolkits: the port's build compiles neither.
ARCHIVE = {
    f"{PACKAGE}/FILES.cmake": "set(OCCT_Some_FILES\n  Some_Rim.cxx\n  Some_Walk.hxx\n  Some_Walk.cxx\n"
                              "  Some_Chain.cxx\n  Some_Other.cxx\n  Some_Shade.cxx)\n",
    f"{PACKAGE}/Some_Rim.cxx": """#include <Adaptor2d_Curve2d.hxx>
#include <BRepAdaptor_Curve2d.hxx>

bool RimAtCorner(const occ::handle<BRepAdaptor_Curve2d>& theRim)
{
  return theRim.IsNull();
}
""",
    f"{PACKAGE}/Some_Walk.hxx": "int Walk();\n",
    f"{PACKAGE}/Some_Walk.cxx": "#include <Some_Walk.hxx>\n",
    # No patch touches it, but both files it includes.
    f"{PACKAGE}/Some_Chain.cxx": '#include "Some_Walk.hxx"\n#include <Some_Step.gxx>\n',
    f"{PACKAGE}/Some_Step.gxx": "int Step() { return Walk(); }\n",
    # A patch touches it, but not the file it includes by a relative path.
    f"{PACKAGE}/Some_Shade.cxx": '#include "../Shades/Shades_Rim.pxx"\nint Shade() { return THE_SHADE; }\n',
    "src/ModelingAlgorithms/TKFillet/Shades/Shades_Rim.pxx": "static const int THE_SHADE = 1;\n",
    f"{PACKAGE}/Some_Other.cxx": "int Other();\n",
    f"{PACKAGE}/Some_Unlisted.cxx": "#include <Some_Walk.hxx>\n",
    "src/Draw/TKTopTest/SomeTest/FILES.cmake": "set(OCCT_SomeTest_FILES\n  SomeTest.cxx\n)\n",
    "src/Draw/TKTopTest/SomeTest/SomeTest.cxx": "#include <Some_Walk.hxx>\n",
}
# BuildRootGcc's besides, which compile only with the patched header: WalkOn is
# declared only in the header as 0002-walk.patch leaves it.
WALK_ON = {
    f"{PACKAGE}/Some_Walk.cxx": "#include <Some_Walk.hxx>\n\nint Angles()\n{\n  return WalkOn();\n}\n",
    f"{NEIGHBOUR}/FILES.cmake": "set(OCCT_Near_FILES\n  Near_Walk.cxx\n)\n",
    f"{NEIGHBOUR}/Near_Walk.cxx": '#include "../Some/Some_Walk.hxx"\n\nint Neighbour()\n{\n  return WalkOn();\n}\n',
}
DIRECT = "occ::handle<Adaptor2d_Curve2d> aLong(theRim);"
COPY = "occ::handle<Adaptor2d_Curve2d> aLong = theRim;"


def rim_patch(line):
    return f"""The rim at a corner.

diff --git a/{PACKAGE}/Some_Rim.cxx b/{PACKAGE}/Some_Rim.cxx
--- a/{PACKAGE}/Some_Rim.cxx
+++ b/{PACKAGE}/Some_Rim.cxx
@@ -3,5 +3,6 @@

 bool RimAtCorner(const occ::handle<BRepAdaptor_Curve2d>& theRim)
 {{
-  return theRim.IsNull();
+  {line}
+  return aLong.IsNull();
 }}
"""


def step_patch(line):
    return f"""The step.

--- a/{PACKAGE}/Some_Step.gxx
+++ b/{PACKAGE}/Some_Step.gxx
@@ -1 +1 @@
-int Step() {{ return Walk(); }}
+{line}
"""


def walk_patch(name):
    return f"""The walk's header, and the step that needs it.

--- a/{PACKAGE}/Some_Walk.hxx
+++ b/{PACKAGE}/Some_Walk.hxx
@@ -1 +1,2 @@
 int Walk();
+int {name}();
""" + step_patch(f"int Step() {{ return {name}(); }}").split("\n\n", 1)[1]


SHADE_PATCH = f"""The shade.

--- a/{PACKAGE}/Some_Shade.cxx
+++ b/{PACKAGE}/Some_Shade.cxx
@@ -1,2 +1,2 @@
 #include "../Shades/Shades_Rim.pxx"
-int Shade() {{ return THE_SHADE; }}
+int Shade() {{ return 2 * THE_SHADE; }}
"""


NEW_FILE_PATCH = f"""A file of the port's own.

diff --git a/{PACKAGE}/FILES.cmake b/{PACKAGE}/FILES.cmake
--- a/{PACKAGE}/FILES.cmake
+++ b/{PACKAGE}/FILES.cmake
@@ -1,3 +1,4 @@
 set(OCCT_Some_FILES
+  Some_New.cxx
   Some_Rim.cxx
   Some_Walk.hxx
diff --git a/{PACKAGE}/Some_New.cxx b/{PACKAGE}/Some_New.cxx
new file mode 100644
--- /dev/null
+++ b/{PACKAGE}/Some_New.cxx
@@ -0,0 +1 @@
+int New();
"""
PATCHES = {"0001-rim.patch": rim_patch(DIRECT), "0002-walk.patch": walk_patch("WalkOn"),
           "0003-new.patch": NEW_FILE_PATCH, "0004-shade.patch": SHADE_PATCH}

# Stands in for tools/dev-env/build-root.sh: build-root.sh run [--bind DIR]...
# ROOT HOME COMMAND...
STAND_IN = """#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
shift
while [ "$1" = --bind ]; do shift 2; done
home=$2
shift 2
if [ "$2" = -dumpfullversion ]; then echo 13.3.0; exit 0; fi
"""
# Its compiler reads the source, the command's last word.
# It notes its priority in the root's home.
BUILD_ROOT = STAND_IN + """source=${!#}
nice > "$home/priority"
if grep -nE 'handle<[A-Za-z0-9_]+> [A-Za-z]+ = the' "$source"; then
  echo "$source: error: conversion to non-scalar type requested" >&2
  exit 1
fi
"""
# Its compiler is the host's.
HOST_COMPILER = STAND_IN + 'exec "$@"\n'


class Checkout(unittest.TestCase):
    """A checkout with the port above, committed, and a build folder."""

    # Files of OCCT's archive besides ARCHIVE's, or in their place.
    archived = {}

    def write(self, name, text, mode=0o644):
        path = os.path.join(self.root, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.chmod(path, mode)
        return path

    def git(self, *args):
        env = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
        done = subprocess.run(["git", "-C", self.root, "-c", "core.hooksPath=/dev/null", "-c", "user.name=test",
                               "-c", "user.email=test@localhost", *args], env=env, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def make(self, build_root_sh):
        self.root = os.path.join(WORK, type(self).__name__, self._testMethodName)
        self.build = os.path.join(self.root, "build")
        for name in ("check-root-compile.py", "root_compile_port.py"):
            with open(os.path.join(HERE, name), encoding="utf-8") as handle:
                self.write(f"tools/{name}", handle.read())
        self.write("tools/dev-env/build-root.sh", build_root_sh, 0o755)
        self.write(".gitignore", "/build/\n__pycache__/\n")
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode="w") as tar:
            for name, text in {**ARCHIVE, **self.archived}.items():
                info = tarfile.TarInfo(f"OCCT-1_0/{name}")
                info.size = len(text.encode())
                tar.addfile(info, io.BytesIO(text.encode()))
        # The same bytes in every run: the check keeps one unpacked by its hash.
        archive = gzip.compress(data.getvalue(), mtime=0)
        downloads = os.path.join(self.build, "downloads")
        os.makedirs(downloads, exist_ok=True)
        with open(os.path.join(downloads, "Some-OCCT-V1_0.tar.gz"), "wb") as handle:
            handle.write(archive)
        listed = "".join(f"        {name}\n" for name in PATCHES)
        self.write(f"{PORT}/portfile.cmake", "vcpkg_from_github(\n    OUT_SOURCE_PATH SOURCE_PATH\n    REPO Some/OCCT\n"
                   f"    REF V1_0\n    SHA512 {hashlib.sha512(archive).hexdigest()}\n    PATCHES\n{listed})\n")
        self.write(f"{PORT}/vcpkg.json", '{"name": "opencascade", "version": "1.0"}\n')
        for name, text in PATCHES.items():
            self.write(f"{PORT}/{name}", text)
        self.write("build/compile_commands.json", "[]\n")
        self.write("build/CMakeFiles/4/CMakeCXXCompiler.cmake",
                   'set(CMAKE_CXX_COMPILER_ID "GNU")\nset(CMAKE_CXX_COMPILER_VERSION "99.0.0")\n')
        self.git("init", "-q")
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "base")
        self.base = self.git("rev-parse", "HEAD")

    def check(self, root, *more, path=None, jobs=("--jobs", "2"), variables=None):
        """The check on what changed since the commit: status and output."""
        env = {name: value for name, value in os.environ.items() if not name.startswith(("MITCAD_", "GIT_"))}
        env["VCPKG_DOWNLOADS"] = os.path.join(self.build, "downloads")
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        if path:
            env["PATH"] = path + os.pathsep + env["PATH"]
        env.update(variables or {})
        done = subprocess.run([sys.executable, os.path.join(self.root, "tools", "check-root-compile.py"),
                               "--build", self.build, "--root", root, "--base", self.base, *jobs, *more],
                              env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        return done.returncode, done.stdout


class StandInRoot(Checkout):
    def setUp(self):
        self.make(BUILD_ROOT)
        installed = "build/vcpkg_installed/x64/share/opencascade"
        self.write(f"{installed}/OpenCASCADEConfig.cmake", "set (OpenCASCADE_LIBRARIES TKernel;TKFillet)\n")
        self.write(f"{installed}/OpenCASCADECompileDefinitionsAndFlags-release.cmake",
                   'set (OpenCASCADE_CXX_FLAGS_RELEASE    "-O3 -DNo_Exception")\n')
        self.write("build/root/usr/bin/apt-get", "", 0o755)
        self.write("build/root/usr/bin/c++", "")
        self.write("build/bin/bwrap", "", 0o755)

    def run_check(self, *more, **options):
        return self.check(os.path.join(self.build, "root"), *more, path=os.path.join(self.build, "bin"), **options)

    def listed(self):
        status, output = self.run_check("--list")
        self.assertEqual(status, 0, output)
        return re.findall(rf"^  OCCT {PACKAGE}/(\S+)$", output, re.M), output

    def test_a_changed_patch_selects_its_files(self):
        files, output = self.listed()
        self.assertEqual(files, [], output)
        self.assertIn("no port patch changed", output)
        # A source, then a header too: the sources that include it, of those
        # the port's build compiles.
        self.write(f"{PORT}/0001-rim.patch", "Said better.\n" + PATCHES["0001-rim.patch"])
        files, output = self.listed()
        self.assertEqual(files, ["Some_Rim.cxx"], output)
        self.write(f"{PORT}/0002-walk.patch", walk_patch("WalkBack"))
        files, output = self.listed()
        self.assertEqual(files, ["Some_Chain.cxx", "Some_Rim.cxx", "Some_Walk.cxx"], output)
        # Every patch when the check itself changed: the port's own file too.
        with open(os.path.join(self.root, "tools", "root_compile_port.py"), "a", encoding="utf-8") as handle:
            handle.write("# changed\n")
        files, output = self.listed()
        self.assertEqual(files, ["Some_Chain.cxx", "Some_New.cxx", "Some_Rim.cxx", "Some_Shade.cxx", "Some_Walk.cxx"],
                         output)

    def test_a_refused_file_fails_the_check(self):
        self.write(f"{PORT}/0001-rim.patch", rim_patch(COPY))
        status, output = self.run_check()
        self.assertEqual(status, 1, output)
        self.assertIn(f"---- OCCT {PACKAGE}/Some_Rim.cxx: errors with GCC 13.3.0\nchanged by port patches: 0001\n", output)
        self.write(f"{PORT}/0001-rim.patch", "Said better.\n" + rim_patch(DIRECT))
        status, output = self.run_check()
        self.assertEqual(status, 0, output)
        self.assertIn("ok: 0 files and 1 of OCCT's compile cleanly", output)

    def test_the_compilers_take_only_what_is_free(self):
        # mitcad#7560: a distributed build's 32 are not this machine's.
        distributed = {"CMAKE_BUILD_PARALLEL_LEVEL": "32"}
        for threads, slots, jobs in ((32, "", 16), (32, "3", 10), (1, "", 1), (128, "", 32)):
            with mock.patch.dict(os.environ, {**distributed, "MITCAD_TEST_SLOTS": slots}), \
                    mock.patch.object(root_compile.os, "cpu_count", return_value=threads):
                self.assertEqual(root_compile.default_jobs(), jobs, f"{threads} threads, slots {slots!r}")
        self.write(f"{PORT}/0001-rim.patch", "Said better.\n" + PATCHES["0001-rim.patch"])
        status, output = self.run_check(jobs=(), variables={**distributed, "MITCAD_TEST_SLOTS": "2"})
        self.assertEqual(status, 0, output)
        self.assertIn(f"-fsyntax-only, {min(32, max(1, os.cpu_count() // 2))} at once", output)
        with open(os.path.join(self.build, "root-compile", "home", "priority"), encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "19\n")

    def test_a_file_finds_what_the_ports_build_finds(self):
        self.write("tools/dev-env/build-root.sh", HOST_COMPILER, 0o755)
        # Some_Chain.cxx is as the archive has it and needs the patched
        # header beside it; Some_Shade.cxx is patched and includes an unpatched
        # file by a relative path.
        self.write(f"{PORT}/0002-walk.patch", "Said better.\n" + PATCHES["0002-walk.patch"])
        self.write(f"{PORT}/0004-shade.patch", "Said better.\n" + PATCHES["0004-shade.patch"])
        status, output = self.run_check()
        self.assertEqual(status, 0, output)
        self.assertIn("ok: 0 files and 3 of OCCT's compile cleanly", output)
        # The next chain leaves that header alone: the last one's, whose
        # int WalkOn() would clash with this step, is gone.
        self.write(f"{PORT}/0002-walk.patch", step_patch("double WalkOn() { return Walk(); }"))
        status, output = self.run_check()
        self.assertEqual(status, 0, output)
        self.assertIn("ok: 0 files and 3 of OCCT's compile cleanly", output)


class BuildRootGcc(Checkout):
    archived = WALK_ON

    def setUp(self):
        self.gcc_root = os.environ.get("MITCAD_LINUX_BUILD_ROOT", "")
        build = os.path.abspath(os.environ.get("ROOT_COMPILE_BUILD") or os.path.join(HERE, "..", "build", "dev"))
        if not self.gcc_root or not shutil.which("bwrap"):
            self.skipTest("no build root to compile in")
        with open(os.path.join(HERE, "dev-env", "build-root.sh"), encoding="utf-8") as handle:
            self.make(handle.read())
        installed = os.path.join(self.build, "vcpkg_installed")
        if not os.path.islink(installed):
            os.symlink(os.path.join(build, "vcpkg_installed"), installed)

    def test_gcc_13_refuses_a_derived_handle_copied_as_its_base(self):
        self.write(f"{PORT}/0001-rim.patch", rim_patch(COPY))
        status, output = self.check(self.gcc_root)
        self.assertEqual(status, 1, output)
        self.assertIn("error: conversion from", output)
        self.write(f"{PORT}/0001-rim.patch", "Said better.\n" + rim_patch(DIRECT))
        status, output = self.check(self.gcc_root)
        self.assertEqual(status, 0, output)
        self.assertIn("ok: 0 files and 1 of OCCT's compile cleanly", output)

    def test_an_unpatched_source_gets_the_patched_header(self):
        # By angle brackets, by quotes and from the neighbour package's folder;
        # the header without WalkOn lies beside the archive's sources.
        self.write(f"{PORT}/0002-walk.patch", "Said better.\n" + PATCHES["0002-walk.patch"])
        status, output = self.check(self.gcc_root)
        self.assertEqual(status, 0, output)
        self.assertIn("ok: 0 files and 3 of OCCT's compile cleanly", output)


SOURCE = os.path.abspath(os.path.join(os.sep, "src"))
BUILD = os.path.join(SOURCE, "build", "dev")
DEPS = """\
a.o: #deps 3, deps mtime 1 (VALID)
    ../../a.cpp
    ../../wide.hpp
    ../../narrow.hpp

b.o: #deps 2, deps mtime 1 (VALID)
    ../../b.cpp
    ../../wide.hpp

moc.o: #deps 1, deps mtime 1 (VALID)
    ../../wide.hpp

c.o: #deps 2, deps mtime 1 (STALE)
    ../../c.cpp
    ../../other.hpp

d.o: #deps 2, deps mtime 1 (VALID)
    ../../d.cpp
    ../../calm.hpp
"""


def path(name):
    return os.path.join(SOURCE, name)


def entry(name):
    return {"directory": BUILD, "file": path(name + ".cpp"), "output": name + ".o"}


class HeaderUsersTest(unittest.TestCase):
    ENTRIES = [entry(name) for name in "abcd"]
    HEADERS = {path("wide.hpp"), path("narrow.hpp"), path("other.hpp")}

    def users(self, headers, status=0):
        done = subprocess.CompletedProcess([], status, DEPS, "")
        with mock.patch.object(root_compile.subprocess, "run", return_value=done):
            return root_compile.header_users(BUILD, headers, self.ENTRIES)

    def chosen(self, headers, sources=()):
        users = self.users(headers)
        return [os.path.basename(e["file"]) for e in root_compile.one_user_each(users, {path(s) for s in sources})]

    def test_the_users_with_their_headers(self):
        self.assertEqual([(e["output"], {os.path.basename(h) for h in named}) for e, named in self.users(self.HEADERS)],
                         [("a.o", {"wide.hpp", "narrow.hpp"}), ("b.o", {"wide.hpp"}), ("c.o", {"other.hpp"})])
        self.assertIsNone(self.users(self.HEADERS, status=1), "no dependency log")

    def test_each_header_once(self):
        self.assertEqual(self.chosen(self.HEADERS), ["a.cpp", "c.cpp"])
        self.assertEqual(self.chosen({path("wide.hpp")}), ["a.cpp"], "the first of equals")
        # A changed source that includes it compiles it already.
        self.assertEqual(self.chosen(self.HEADERS, ["a.cpp"]), ["c.cpp"])
        self.assertEqual(self.chosen(self.HEADERS, ["b.cpp"]), ["a.cpp", "c.cpp"])

    def test_no_user(self):
        self.assertEqual(self.chosen({path("unused.hpp")}), [])
        self.assertEqual(self.chosen(set()), [])


if __name__ == "__main__":
    # The others need their environment: only by name.
    unittest.main(defaultTest="HeaderUsersTest")
