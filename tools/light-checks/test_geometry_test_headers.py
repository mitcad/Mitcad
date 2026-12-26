#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""geometry-test-headers.py on fixture headers and on this repository's own,
and tools/geometry-test-includes.py on fixture tests (mitcad#6631)."""

import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "geometry-test-headers.py"
INCLUDES = os.path.join(lctest.REPO, "tools", "geometry-test-includes.py")
SPDX = "// SPDX-License-Identifier: MIT\n#pragma once\n"
API = "geometry/include/mitcad/geometry/"
CORE = "geometry/tests/check_core.hpp"
CHECK_HPP = "geometry/tests/check.hpp"
PORT = "geometry/tests/port/port_test.hpp"
HELPER = "geometry/tests/plate.hpp"
TEST = "geometry/tests/test_part.cpp"
UMBRELLA = '#include "mitcad/geometry/geometry.hpp"\n'


def api(body, *includes):
    return (SPDX + "".join(f'#include "mitcad/geometry/{name}.hpp"\n' for name in includes)
            + "namespace mitcad::geometry {\n" + body + "\n} // namespace mitcad::geometry\n")


def clean():
    """A tree as it is after the split."""
    return {
        API + "geometry.hpp": SPDX + "".join(f'#include "mitcad/geometry/{name}.hpp"\n'
                                             for name in ("shape", "query", "dressup", "datum")),
        API + "shape.hpp": SPDX + "#include <TopoDS_Shape.hxx>\n" + api("class Shape {};\nusing ShapePtr = Shape*;"),
        API + "query.hpp": api("struct BoundingBox { double low = 0; };\ndouble volume(const Shape& shape);\n"
                               "BoundingBox bounding_box(const Shape& shape);", "shape"),
        API + "dressup.hpp": api("ShapePtr fillet(const Shape& body, double r = {});", "shape"),
        API + "datum.hpp": SPDX + "#include <variant>\n#include <Geom_Surface.hxx>\n#include <gp_Pln.hxx>\n"
                           + api("struct Plane { gp_Pln plane; };", "shape"),
        CORE: SPDX + "#include <string>\n",
        CHECK_HPP: SPDX + '#include "check_core.hpp"\n#include "mitcad/geometry/shape.hpp"\nnamespace test {\n'
                          "using mitcad::geometry::ShapePtr;\nShapePtr block();\n}\n",
        PORT: SPDX + '#include <TopoDS_Shape.hxx>\n#include "../check_core.hpp"\n#include "test_time_scale.hpp"\n',
        HELPER: SPDX + '#include "check.hpp"\n#include "mitcad/geometry/query.hpp"\n',
        "tools/test-bundle/test_time_scale.hpp": SPDX + "#include <cstdio>\n",
    }


class GeometryTestHeaders(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def test_the_split_headers(self):
        self.assertEqual(self.places(clean()), [])

    def test_the_umbrella_in_a_shared_header(self):
        for name in (CHECK_HPP, HELPER):
            files = clean()
            files[name] = SPDX + UMBRELLA
            self.assertEqual(self.places(files), [name + ":3"])

    def test_the_umbrella_written_another_way(self):
        files = clean()
        files[HELPER] = SPDX + "#  include <mitcad/geometry/geometry.hpp>\n"
        self.assertEqual(self.places(files), [HELPER + ":3"])
        files[HELPER] = SPDX + '#include "../include/mitcad/geometry/geometry.hpp"\n'
        self.assertEqual(self.places(files), [HELPER + ":3"])

    def test_the_umbrella_through_another_header(self):
        files = clean()
        files[API + "query.hpp"] = SPDX + UMBRELLA
        self.assertEqual(self.places(files), [HELPER + ":4"])

    def test_a_comment_or_a_test_is_no_finding(self):
        files = clean()
        files[HELPER] = SPDX + "// " + UMBRELLA + "/*\n" + UMBRELLA + "*/\n"
        files[TEST] = '#include "check.hpp"\n' + UMBRELLA
        self.assertEqual(self.places(files), [])

    def test_a_mitcad_header_in_the_core_headers(self):
        for name in (CORE, PORT):
            for header in ("mitcad/geometry/shape.hpp", "mitcad/analysis/not_here.hpp"):
                files = clean()
                files[name] += f'#include "{header}"\n'
                self.assertEqual(self.places(files), [f"{name}:{files[name].count(chr(10))}"])

    def test_a_source_header_in_the_core_headers(self):
        files = clean()
        files["geometry/src/util.hpp"] = SPDX
        files[PORT] += '#include "../../src/util.hpp"\n'
        self.assertEqual(self.places(files), [PORT + ":6"])

    def test_check_hpp_in_port_test_hpp(self):
        # As it was: the port's tests got the API through check.hpp.
        files = clean()
        files[PORT] = files[PORT].replace("check_core.hpp", "check.hpp")
        self.assertEqual(self.places(files), [CHECK_HPP + ":4"])

    def test_only_once_a_header_changed(self):
        files = clean()
        files[HELPER] = SPDX + UMBRELLA
        self.base(files)
        self.commit({TEST: '#include "plate.hpp"\n'})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({API + "query.hpp": files[API + "query.hpp"] + "// more\n"})
        self.assertEqual(self.places({}, "--base", "base"), [HELPER + ":3"])

    def test_without_the_core_header(self):
        self.write({CHECK_HPP: SPDX})
        self.assertEqual(self.check(CHECK, "--all")[0], 2)

    def test_the_headers_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


class GeometryTestIncludes(lctest.Case):
    """The script that puts in a test's includes, with a stand-in for OCCT."""

    def setUp(self):
        super().setUp()
        self.write(clean())
        self.write({
            "occt/TopoDS_Shape.hxx": "class TopoDS_Shape {};\n",
            "occt/gp_Pln.hxx": "class gp_Pln {};\n",
            "occt/Geom_Surface.hxx": "class Geom_Surface : public Geom_Geometry {};\n",
            "occt/BRep_Tool.hxx": "class Geom_Surface;\nclass BRep_Tool {\n"
                                  "  static const occ::handle<Geom_Surface>& Surface(const TopoDS_Face& F);\n};\n"})

    def run_on(self, text, name=TEST, *args):
        """The includes the script puts into a test, in their order; a second
        run changes nothing."""
        self.write({name: text})
        command = [sys.executable, "-I", INCLUDES, self.root, "--occt", os.path.join(self.root, "occt")]
        first = subprocess.run([*command, *args], capture_output=True, text=True)
        path = os.path.join(self.root, name)
        with open(path, encoding="utf-8") as handle:
            after = handle.read()
        if not args:
            self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
            again = subprocess.run([*command, "--check"], capture_output=True, text=True)
            self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        before = text.split("\n")
        self.status = first.returncode
        self.after = after
        return [line[len("#include "):] for line in after.split("\n") if line not in before and line]

    USING = "using namespace mitcad::geometry;\n"
    START = '// A test.\n#include <cmath>\n\n#include "check.hpp"\n#include "bundled_test.hpp"\n\n'

    def test_the_headers_of_the_names_used(self):
        self.assertEqual(self.run_on(self.START + self.USING + "double v() { return volume(*fillet(*block())); }\n"),
                         ['"mitcad/geometry/dressup.hpp"', '"mitcad/geometry/query.hpp"'])
        self.assertIn('#include "check.hpp"\n#include "mitcad/geometry/dressup.hpp"\n'
                      '#include "mitcad/geometry/query.hpp"\n#include "bundled_test.hpp"\n', self.after)

    def test_a_name_with_its_namespace(self):
        self.assertEqual(self.run_on(self.START + "namespace g = mitcad::geometry;\ng::BoundingBox box;\n"),
                         ['"mitcad/geometry/query.hpp"'])
        # A call finds the function by its argument's type.
        self.assertEqual(self.run_on(self.START + "double v(test::ShapePtr s) { return volume(*s); }\n"),
                         ['"mitcad/geometry/query.hpp"'])

    def test_a_test_with_what_it_uses(self):
        text = self.START + self.USING + "ShapePtr body = block();\n"
        self.assertEqual(self.run_on(text), [])
        self.assertEqual(self.after, text)
        # Through a shared header of the tests.
        self.assertEqual(self.run_on('#include "plate.hpp"\n' + self.USING + "double v = volume(*block());\n"), [])

    def test_names_of_the_tests_own(self):
        self.assertEqual(self.run_on(self.START + self.USING + "// volume(*body)\nconst char* text = \"volume(\";\n"
                                     "double volume(const TopoDS_Shape& shape) {\n  return 1.0;\n}\n"
                                     "struct BoundingBox {\n};\nBoundingBox box;\n"
                                     "BRepFilletAPI_MakeFillet fillet(body);\ndouble v = volume(body) + part.volume();\n"),
                         [])

    def test_an_overload_of_the_tests_own(self):
        self.assertEqual(self.run_on(self.START + self.USING + "double volume(const TopoDS_Shape& shape) {\n  return 1.0;\n}\n"
                                     "double v = volume(*block());\n"), ['"mitcad/geometry/query.hpp"'])

    def test_what_came_through_the_umbrella(self):
        self.assertEqual(self.run_on(self.START + "gp_Pln plane;\nstd::variant<int, double> one;\n"),
                         ["<variant>", "<gp_Pln.hxx>"])
        # A class the test does not name, given by a function whose header
        # only declares it.
        self.assertEqual(self.run_on('#include <BRep_Tool.hxx>\n\n#include "check.hpp"\n'
                                     "auto p = BRep_Tool::Surface(face)->Value(0, 0);\n"), ["<Geom_Surface.hxx>"])

    def test_a_test_with_the_umbrella(self):
        self.assertEqual(self.run_on('#include "check.hpp"\n' + UMBRELLA + self.USING + "double v = volume(*block());\n"),
                         ['"mitcad/geometry/query.hpp"'])
        self.assertNotIn(UMBRELLA, self.after)

    def test_a_port_test(self):
        port = "geometry/tests/port/p0001-part.cpp"
        self.assertEqual(self.run_on('#include "port_test.hpp"\nTopoDS_Shape volume(double r);\n'
                                     "TopoDS_Shape one = volume(2.0);\n", port), [])
        self.assertEqual(self.run_on('#include "port_test.hpp"\n' + self.USING + "ShapePtr body = fillet(*made());\n", port),
                         ['"mitcad/geometry/dressup.hpp"'])

    def test_check_writes_nothing(self):
        self.assertEqual(self.run_on(self.START + self.USING + "double v = volume(*block());\n", TEST, "--check"), [])
        self.assertEqual(self.status, 1)


if __name__ == "__main__":
    lctest.main()
