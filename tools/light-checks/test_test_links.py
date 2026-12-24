#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""test-links.py on fixture repositories and its C++ and CMake reading
(mitcad#5806)."""

import importlib.util
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402


def load():
    spec = importlib.util.spec_from_file_location("test_links", os.path.join(lctest.HERE, "test-links.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


links = load()

APP_CMAKE = "# SPDX-License-Identifier: MIT\nqt_add_executable(test_app tests/test_app.cpp)\n" \
            "target_sources(test_app PRIVATE framework/Numbers.cpp)\n"
TREE_HPP = ("#pragma once\n#include <QVector>\nnamespace mitcad {\nstruct Row {};\n"
            "QVector<Row> projectRows(const QJsonObject& answer);\n"
            "class Panel {\npublic:\n  void refresh();\n};\n}  // namespace mitcad\n")
TREE_CPP = ('#include "projects/Tree.hpp"\nnamespace mitcad {\n'
            "QVector<Row> projectRows(const QJsonObject& answer) {\n  return {};\n}\n"
            "void Panel::refresh() {}\n}  // namespace mitcad\n")
GROUPS = ('#include "UnitTests.hpp"\n#include "projects/Tree.hpp"\n\nnamespace {\n\n'
          "bool nameTests() {\n  QJsonObject answer;\n  return true;\n}\n\n}  // namespace\n")
REGISTRATION = "# SPDX-License-Identifier: MIT\ntarget_sources(test_app PRIVATE tests/groups.cpp)\n"


def app_tree(extra=None):
    files = {"app/CMakeLists.txt": APP_CMAKE, "app/tests/test_app.cpp": "int main() { return 0; }\n",
             "app/framework/Numbers.cpp": "int numbers() { return 1; }\n",
             "app/tests/UnitTests.hpp": "#pragma once\n", "app/projects/Tree.hpp": TREE_HPP,
             "app/projects/Tree.cpp": TREE_CPP, "app/tests/unit/groups.cmake": REGISTRATION,
             "app/tests/groups.cpp": GROUPS}
    files.update(extra or {})
    return files


def with_call(call):
    return GROUPS.replace("  QJsonObject answer;\n", "  QJsonObject answer;\n" + call + "\n")


GEOMETRY_CMAKE = ("# SPDX-License-Identifier: MIT\nadd_library(mitcad_geometry src/kernel.cpp)\n"
                  "add_executable(test_geometry tests/test_main.cpp)\n"
                  "foreach(bundle IN ITEMS loft_shell)\n  mitcad_add_test_bundle(test_geometry_${bundle})\n"
                  "  target_link_libraries(test_geometry_${bundle} PRIVATE mitcad_geometry)\nendforeach()\n"
                  'mitcad_include_bundled_tests("${CMAKE_CURRENT_SOURCE_DIR}/tests/bundled")\n')
CHECK_HPP = "#pragma once\nnamespace test {\nstruct Region {};\nRegion circle(int curve, double radius);\n}\n"
TEST_MAIN = ('#include "check.hpp"\nnamespace test {\n'
             "Region circle(int curve, double radius) {\n  return Region{};\n}\n}  // namespace test\n"
             "int main() { return 0; }\n")
PIECES = ('#include "check.hpp"\n#include "bundled_test.hpp"\n\nnamespace test {\nnamespace {\n\n'
          "void test_sweeps() {\n  int spec = 0;\n  (void)spec;\n}\n\n}  // namespace\n}  // namespace test\n")
PIECES_CMAKE = ("# SPDX-License-Identifier: MIT\n"
                "target_sources(test_geometry_loft_shell PRIVATE tests/test_path_piece_names.cpp)\n"
                "add_test(NAME geometry.path_piece_names COMMAND test_geometry_loft_shell path_piece_names)\n")


def geometry_tree(extra=None):
    files = {"geometry/CMakeLists.txt": GEOMETRY_CMAKE, "geometry/src/kernel.cpp": "int kernel() { return 0; }\n",
             "geometry/tests/check.hpp": CHECK_HPP, "geometry/tests/test_main.cpp": TEST_MAIN,
             "geometry/tests/test_path_piece_names.cpp": PIECES,
             "geometry/tests/bundled/test_path_piece_names.cmake": PIECES_CMAKE,
             "tools/test-bundle/bundle_main.cpp": "int main() { return 0; }\n",
             "tools/test-bundle/bundled_test.hpp": "#pragma once\n"}
    files.update(extra or {})
    return files


class TestLinks(lctest.Case):
    def run_check(self, *args):
        return self.check("test-links.py", "--base", "base", *args)

    def test_a_test_app_call_of_a_source_test_app_does_not_build(self):
        # bundle-dev-1065: the start page's test called projectRows, whose
        # .cpp only the application builds.
        self.base(app_tree())
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)
        self.commit({"app/tests/groups.cpp": with_call("  const QVector<Row> read = projectRows(answer);")})
        status, lines = self.run_check()
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        self.assertEqual(len(found), 1, lines)
        self.assertTrue(found[0].startswith("app/tests/groups.cpp:8: projectRows() is defined in "
                                            "app/projects/Tree.cpp, which test_app does not build"), lines)
        # The source added to the test's registration: it links.
        self.write({"app/tests/unit/groups.cmake": REGISTRATION.replace(
            "tests/groups.cpp", "tests/groups.cpp projects/Tree.cpp")})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)

    def test_a_qualified_call_of_the_namespace_and_of_another(self):
        self.base(app_tree())
        self.commit({"app/tests/groups.cpp": with_call("  auto rows = mitcad::projectRows(answer);")})
        status, lines = self.run_check()
        self.assertEqual(len(self.findings(lines)), 1, lines)
        self.write({"app/tests/groups.cpp": with_call("  auto rows = other::projectRows(answer);")})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)

    def test_a_geometry_bundle_calling_the_helpers_of_test_main(self):
        # bundle-dev-1064: a loft_shell test called test::circle of
        # test_main.cpp, which only test_geometry builds.
        self.base(geometry_tree())
        self.commit({"geometry/tests/test_path_piece_names.cpp":
                     PIECES.replace("  (void)spec;\n", "  (void)spec;\n  Region r = circle(1, 3.0);\n")})
        status, lines = self.run_check()
        found = self.findings(lines)
        self.assertEqual(len(found), 1, lines)
        self.assertTrue(found[0].startswith("geometry/tests/test_path_piece_names.cpp:10: circle() is defined in "
                                            "geometry/tests/test_main.cpp, which test_geometry_loft_shell"), lines)
        # The test's own helper (the fix): quiet.
        self.write({"geometry/tests/test_path_piece_names.cpp": PIECES.replace(
            "void test_sweeps() {", "Region circle(int, double) { return Region{}; }\n\nvoid test_sweeps() {")
            .replace("  (void)spec;\n", "  (void)spec;\n  Region r = circle(1, 3.0);\n")})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)

    def test_a_new_registration_is_read_whole(self):
        self.base(app_tree({"app/tests/unit/groups.cmake": "# SPDX-License-Identifier: MIT\n",
                            "app/tests/groups.cpp": with_call("  auto rows = projectRows(answer);")}))
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)      # not yet a source of test_app
        self.commit({"app/tests/unit/groups.cmake": REGISTRATION})
        status, lines = self.run_check()
        self.assertEqual(len(self.findings(lines)), 1, lines)

    def test_calls_that_are_not_the_free_function_are_quiet(self):
        self.base(app_tree())
        for call in ("  Panel panel; panel.projectRows(answer);",
                     "  Panel* panel = nullptr; panel->projectRows(answer);",
                     "  auto projectRows = [](const QJsonObject&) { return 0; };\n  projectRows(answer);",
                     "  Panel().refresh();",
                     "  if (projectRows) {}"):
            self.write({"app/tests/groups.cpp": with_call(call)})
            status, lines = self.run_check()
            self.assertEqual(status, 0, (call, lines))

    def test_definitions_the_program_cannot_link_anyway_are_quiet(self):
        # static, inline, in an anonymous namespace: the call cannot mean
        # them; a header's inline definition, a library header's
        # declaration: the call may mean those.
        for tree in ({"app/projects/Tree.cpp": TREE_CPP.replace("QVector<Row> projectRows",
                                                                "static QVector<Row> projectRows")},
                     {"app/projects/Tree.cpp": TREE_CPP.replace("namespace mitcad {", "namespace mitcad {\nnamespace {")
                      .replace("}  // namespace mitcad", "}\n}  // namespace mitcad")},
                     {"app/projects/Tree.hpp": TREE_HPP.replace("const QJsonObject& answer);",
                                                                "const QJsonObject& answer) { return {}; }")},
                     {"app/tests/groups.cpp": GROUPS.replace('#include "projects/Tree.hpp"\n', "")},
                     {"geometry/include/mitcad/geometry/rows.hpp": "#pragma once\nint projectRows(int);\n",
                      "app/tests/groups.cpp": GROUPS.replace('#include "projects/Tree.hpp"\n',
                                                             '#include "projects/Tree.hpp"\n'
                                                             '#include "mitcad/geometry/rows.hpp"\n')}):
            with self.subTest(tree=sorted(tree)):
                self.tearDown()
                self.setUp()
                files = app_tree(tree)
                self.base(files)
                self.commit({"app/tests/groups.cpp": files["app/tests/groups.cpp"].replace(
                    "  QJsonObject answer;\n", "  QJsonObject answer;\n  auto rows = projectRows(answer);\n")})
                status, lines = self.run_check()
                self.assertEqual(status, 0, lines)

    def test_a_registration_handing_its_program_to_other_cmake_is_not_checked(self):
        self.base(app_tree())
        self.commit({"app/tests/unit/groups.cmake": REGISTRATION + "mitcad_more_sources(test_app)\n",
                     "app/tests/groups.cpp": with_call("  auto rows = projectRows(answer);")})
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)

    def test_all_and_files(self):
        self.base(app_tree({"app/tests/groups.cpp": with_call("  auto rows = projectRows(answer);")}))
        status, lines = self.run_check()
        self.assertEqual(status, 0, lines)
        status, lines = self.check("test-links.py", "--all")
        self.assertEqual(len(self.findings(lines)), 1, lines)
        status, lines = self.check("test-links.py", "--files", "app/tests/unit/groups.cmake")
        self.assertEqual(len(self.findings(lines)), 1, lines)

    def test_run_all_prints_a_warning_and_does_not_fail(self):
        self.base(app_tree())
        self.commit({"app/tests/groups.cpp": with_call("  auto rows = projectRows(answer);")})
        command = [sys.executable, "-I", os.path.join(lctest.HERE, "run-all.py"), self.root, "--base", "base",
                   "--only", "test-links"]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        lines = result.stdout.splitlines()
        at = lines.index("WARN  test-links (tests' calls of functions their program does not build)")
        self.assertTrue(lines[at + 1].startswith("      app/tests/groups.cpp:8: projectRows() is defined"), lines)


class Reading(lctest.Case):
    def test_definitions(self):
        text = links.strip(
            "namespace a {\n"
            "int one(int x) { return x; }\n"
            "static int two() { return 2; }\n"
            "inline int three() { return 3; }\n"
            "namespace {\nint four() { return 4; }\n}\n"
            "namespace b::c {\nstd::vector<int> five(const Opts& o = {}) {\n  if (x) { y(); }\n  return {};\n}\n}\n"
            "class Klass {\n public:\n  int member() { return 0; }\n};\n"
            "int Klass::six() const { return 6; }\n"
            "Klass::Klass(int v) : value_(v) {}\n"
            "const auto seven = [](int) { return 7; };\n"
            "int nested::eight() noexcept { return 8; }\n"
            "}\n"
            'extern "C" {\nint nine(void) { return 9; }\n}\n'
            "template <typename T>\nT ten(T t) { return t; }\n"
            "// int eleven() { return 11; }\n"
            'const char* twelve() { return "{"; }\n')
        found = [(namespace, name) for namespace, name, _ in links.definitions(text)]
        self.assertEqual(found, [(("a",), "one"), (("a", "b", "c"), "five"), (("a", "nested"), "eight"),
                                 ((), "nine"), ((), "ten"), ((), "twelve")])

    def test_calls(self):
        text = links.strip("x = a::b::f(1) + g(2) + o.h(3) + p->i(4) + ::j(5) + ~K(); // l(6)\nif (m) n(\"o(\");\n")
        self.assertEqual([(qualifier, name) for qualifier, name, _ in links.calls(text)],
                         [(["a", "b"], "f"), ([], "g"), ([], "j"), ([], "n")])

    def test_header_declarations(self):
        text = links.strip("namespace n {\nint f(int);\ninline int g() { return 1; }\n"
                           "class C {\n  int h(int);\n};\nint k(int) = delete;\n}\n")
        ranges = links.bodies(text)
        self.assertEqual(links.declares_only(text, "f", ranges), "declared")
        self.assertEqual(links.declares_only(text, "g", ranges), "defined")
        self.assertIsNone(links.declares_only(text, "h", ranges))
        self.assertIsNone(links.declares_only(text, "z", ranges))

    def test_cmake_sources(self):
        self.write({"app/CMakeLists.txt": "qt_add_executable(test_app tests/test_app.cpp)\n"
                    "set(more files/A.cpp files/A.hpp)\nlist(APPEND more files/B.cpp)\n"
                    "target_sources(test_app PRIVATE ${more} \"${CMAKE_CURRENT_SOURCE_DIR}/files/C.cpp\")\n"
                    "# target_sources(test_app PRIVATE files/D.cpp)\n"
                    "target_sources(mitcad PRIVATE files/E.cpp)\n"
                    "target_sources(test_app PRIVATE ${unknown}/F.cpp $<$<BOOL:WIN32>:files/G.cpp>)\n",
                    "app/tests/unit/x.cmake": "target_sources(test_app PRIVATE tests/x.cpp\n  files/H.cpp)\n"})
        sources = links.Sources(self.root, links.PROGRAMS[0])
        self.assertEqual(sorted(sources.targets["test_app"]),
                         ["app/files/A.cpp", "app/files/A.hpp", "app/files/B.cpp", "app/files/C.cpp",
                          "app/files/H.cpp", "app/tests/test_app.cpp", "app/tests/x.cpp"])
        self.assertEqual(sources.programs_of("app/tests/x.cpp"), ["test_app"])
        self.assertEqual(sources.programs_of("app/files/E.cpp"), [])


if __name__ == "__main__":
    lctest.main()
