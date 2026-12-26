#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""name-slips.py on the slips of the bundles in small, each beside a near
miss that is right (mitcad#6777)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "name-slips.py"
PORT = ("foreach(test_file IN LISTS TESTS)\n  get_filename_component(test_stem ${test_file} NAME_WE)\n"
        "  string(SUBSTRING ${test_stem} 1 4 test_part)\n  add_test(NAME geometry.port.${test_part} COMMAND t)\nendforeach()\n")
TOML = '[package]\nname = "x"\n\n[profile.dev.package.x-fea]\nopt-level = 3\n'
TABLE = "# key\tdefault\tplatform\n" + "".join(f"view/{name}\t1\n" for name in "abcdef")


class Slips(lctest.Case):
    def told(self, letter, before, after):
        self.base(before)
        self.commit(after)
        status, lines = self.check(CHECK, "--base", "base", "--checks", letter)
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        self.assertFalse([line for line in lines if "skipped" in line], lines)
        return found

    def test_two_port_tests_of_one_patch(self):
        """1080 (4956) and 1247 (6070): the configure stops."""
        before = {"geometry/CMakeLists.txt": PORT, "geometry/tests/port/p4956-one.cpp": "\n", "geometry/tests/port/p4957-other.cpp": "\n"}
        found = self.told("H", before, {"geometry/tests/port/p4956-two.cpp": "\n", "geometry/tests/port/p4958-three.cpp": "\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("geometry/tests/port/p4956-two.cpp:1: H: the test geometry.port.4956 is there twice", found[0])

    def test_a_name_an_if_of_the_loop_sets(self):
        """1269: the loop's tests have names of their own, told by an if."""
        text = ("foreach(part one two)\n  if(part STREQUAL one)\n    set(name cli.a)\n  else()\n    set(name cli.b)\n  endif()\n"
                "  add_test(NAME ${name} COMMAND t)\n  set(other cli.c)\n  if(part STREQUAL one)\n    string(APPEND other -one)\n"
                "  endif()\n  add_test(NAME ${other} COMMAND t)\nendforeach()\n%s")
        found = self.told("H", {"tools/tests.cmake": "\n"}, {
            "tools/tests.cmake": text % "", "tools/more.cmake": "add_test(NAME cli.d COMMAND t)\nif(X)\n  set(name cli.d)\n"
            "  add_test(NAME ${name} COMMAND t)\nendif()\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("the test cli.d is there twice", found[0])

    def test_a_function_that_makes_one_test_or_its_parts(self):
        """core.model.parts is a crate's test, not core.model's parts."""
        text = ("function(cargo_test name)\n  if(NOT arg_PARTS)\n    add_test(NAME ${name} COMMAND t)\n  else()\n"
                "    add_test(NAME ${name}.parts COMMAND t)\n  endif()\nendfunction()\ncargo_test(core.model)\n")
        found = self.told("H", {"core/CMakeLists.txt": text}, {
            "core/CMakeLists.txt": text + "cargo_test(core.model.parts)\ncargo_test(core.model)\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("the test core.model is there twice", found[0])

    def test_port_tests_that_share_a_number_on_purpose(self):
        """The rule makes one test of a number's files."""
        rule = PORT.replace("  add_test", "  if(TEST geometry.port.${test_part})\n    continue()\n  endif()\n  add_test")
        before = {"geometry/CMakeLists.txt": rule, "geometry/tests/port/p4956-one.cpp": "\n"}
        self.assertEqual(self.told("H", before, {"geometry/tests/port/p4956-two.cpp": "\n"}), [])

    def test_two_tests_of_one_name(self):
        before = {"CMakeLists.txt": "function(my_test name)\n  add_test(NAME core.${name} COMMAND x ${ARGN})\nendfunction()\n"
                  "foreach(script one two)\n  add_test(NAME cli.${script} COMMAND y)\nendforeach()\nmy_test(model a)\n"}
        found = self.told("H", before, {"cmake/more.cmake": "my_test(model b)\nadd_test(NAME cli.two COMMAND z)\nadd_test(NAME cli.three COMMAND z)\n"})
        self.assertEqual(sorted(line.split("the test ")[1].split()[0] for line in found), ["cli.two", "core.model"], found)

    def test_tests_that_are_never_both_there(self):
        before = {"CMakeLists.txt": "if(WIN32)\n  add_test(NAME ui.a COMMAND w)\nendif()\n"}
        self.assertEqual(self.told("H", before, {
            "CMakeLists.txt": "if(WIN32)\n  add_test(NAME ui.a COMMAND w)\nendif()\nif(APPLE)\n  add_test(NAME ui.a COMMAND m)\nendif()\n"
            "if(HAVE_X)\n  add_test(NAME b COMMAND x)\nelse()\n  add_test(NAME b COMMAND y)\nendif()\n# add_test(NAME b COMMAND z)\n"}), [])

    GLOBBED = ("file(GLOB files CONFIGURE_DEPENDS \"${CMAKE_CURRENT_SOURCE_DIR}/test_*.py\")\nforeach(file IN LISTS files)\n"
               "  get_filename_component(stem \"${file}\" NAME_WE)\n  string(REGEX REPLACE \"^test_\" \"\" name \"${stem}\")\n"
               "  string(REPLACE \"_\" \"-\" name \"${name}\")\n  add_test(NAME repo.${name} COMMAND t)\n"
               "  set_tests_properties(repo.${name} PROPERTIES TIMEOUT 9)\nendforeach()\n")

    def test_properties_of_a_test_that_is_not_there(self):
        """1278, test_test_kernels.py: CMake takes both `test_` off."""
        found = self.told("P", {"tools/CMakeLists.txt": self.GLOBBED, "tools/test_a.py": "\n"}, {
            "tools/test_test_kernels.py": "\n", "tools/test_one_more.py": "\n",
            "tools/CMakeLists.txt": self.GLOBBED + "set_tests_properties(repo.one-more repo.a PROPERTIES TIMEOUT 1)\n"
                                                   "set_tests_properties(repo.test-kernels PROPERTIES TIMEOUT 1)\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("tools/CMakeLists.txt:10: P: set_tests_properties names the test repo.test-kernels, which nothing makes", found[0])

    def test_properties_of_a_globbed_file_that_is_gone(self):
        self.base({"tools/CMakeLists.txt": self.GLOBBED + "set_tests_properties(repo.a PROPERTIES TIMEOUT 1)\n", "tools/test_a.py": "\n"})
        self.git("mv", "tools/test_a.py", "tools/test_b.py")
        self.commit({})
        status, lines = self.check(CHECK, "--base", "base", "--checks", "P")
        self.assertEqual((status, len(self.findings(lines))), (1, 1), lines)

    def test_properties_of_tests_made_in_other_ways(self):
        """A function's, one in parts, a list's, and a name not worked out."""
        self.assertEqual(self.told("P", {"CMakeLists.txt": "\n"}, {
            "CMakeLists.txt": "function(cargo_test name)\n  cmake_parse_arguments(arg \"\" \"\" PARTS ${ARGN})\n  if(NOT arg_PARTS)\n"
            "    add_test(NAME ${name} COMMAND t)\n  else()\n    add_test(NAME ${name}.${part} COMMAND t)\n  endif()\nendfunction()\n"
            "cargo_test(core.model)\ncargo_test(core.fea PARTS slow quick)\nset(names cli.a cli.b)\n"
            "foreach(kind ${kinds})\n  add_test(NAME ui.${kind}.look COMMAND t)\nendforeach()\n",
            "cmake/more.cmake": "set_tests_properties(core.model core.fea.slow cli.b ui.dark.look ${given} PROPERTIES TIMEOUT 1)\n"}), [])

    def test_a_table_twice_in_a_toml_file(self):
        """1262, [profile.dev.package.mitcad-fea] by two branches."""
        found = self.told("K", {"core/Cargo.toml": TOML}, {"core/Cargo.toml": TOML + "\n[profile.dev.package.x-fea]\nopt-level = 2\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/Cargo.toml:7: K: no TOML reader takes it", found[0])

    def test_a_row_twice_in_a_table(self):
        """1257, documents/idleMinutes."""
        found = self.told("K", {"core/defaults.tsv": TABLE}, {"core/defaults.tsv": TABLE + "view/g\t1\nview/b\t2\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/defaults.tsv:9: K: a second row for view/b (first at line 3)", found[0])

    def test_rows_that_share_a_column_already(self):
        table = TABLE + "view/a\t2\tWindows\n"
        self.assertEqual(self.told("K", {"core/defaults.tsv": table, "core/Cargo.toml": TOML}, {
            "core/defaults.tsv": table + "view/b\t2\tWindows\n", "core/Cargo.toml": TOML + "\n[profile.dev.package.x-geo]\nopt-level = 3\n"}), [])


if __name__ == "__main__":
    lctest.main()
