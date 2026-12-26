#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""cpp-slips.py on the slips of the bundles in small, each beside a near
miss that is right (mitcad#6777)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "cpp-slips.py"


class Slips(lctest.Case):
    def told(self, letter, before, after):
        self.base(before)
        self.commit(after)
        status, lines = self.check(CHECK, "--base", "base", "--checks", letter)
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        self.assertFalse([line for line in lines if "skipped" in line], lines)
        return found

    # -- C: bundles 1229 and 1269 -----------------------------------------

    def test_two_values_of_one_name_in_a_block(self):
        """1229, hiddenText; 1269, millimetres."""
        before = {"app/a.cpp": "void log(int n) {\n  const QString shown = one();\n  use(shown);\n}\n"}
        found = self.told("C", before, {"app/a.cpp": "void log(int n) {\n  const QString shown = one();\n  use(shown);\n"
                                        "  const std::vector<int> shown{1, 2};\n  auto [n, m] = two();\n}\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("app/a.cpp:4: C: log() has a second shown in one block (the first: line 2)", found[0])
        self.assertIn("app/a.cpp:5: C: log() has a second n in one block (the first: a parameter)", found[1])

    def test_one_name_in_blocks_of_their_own(self):
        before = {"app/a.cpp": "\n"}
        self.assertEqual(self.told("C", before, {
            "app/a.cpp": "int log(int n) {\n  if (n > 1) {\n    const int shown = 1;\n    return shown;\n  }\n  int shown = 2;\n  shown = 3;\n"
            "  for (int i = 0; i < 3; ++i) {\n    int k = i;\n  }\n  for (int i = 0; i < 3; ++i) {\n    int k = i;\n  }\n"
            "  auto call = [](int a) {\n    int shown = a;\n    return shown;\n  };\n  struct Local {\n    int shown;\n  };\n"
            "#ifdef _WIN32\n  int path = 1;\n#else\n  int path = 2;\n#endif\n  return shown * n;\n}\n"}), [])

    # -- D: bundles 1234 and 1269 -----------------------------------------

    def test_a_member_twice_in_a_class(self):
        """1234, m_hoverWaits: two branches, two places of one class."""
        before = {"app/S.hpp": "class S {\nprivate:\n  bool m_waits = false;\n  void ask();\n  int m_other = 0;\n};\n"}
        found = self.told("D", before, {"app/S.hpp": "class S {\nprivate:\n  bool m_waits = false;\n  void ask();\n  int m_other = 0;\n"
                                        "  bool m_waits = false; // the light preview's\n  void ask();\n};\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("app/S.hpp:6: D: S has m_waits twice (first at line 3)", found[0])
        self.assertIn("app/S.hpp:7: D: S::ask() is declared twice", found[1])

    def test_a_function_in_two_sources_of_a_program(self):
        """1269, withUnit: one in each branch's new source."""
        before = {"app/simulate/Units.cpp": "namespace mitcad {\nQString withUnit(const QString& number, const QString& unit) {\n"
                  "  return number + unit;\n}\n} // namespace mitcad\n"}
        found = self.told("D", before, {"app/simulate/Flow.cpp": "namespace mitcad {\nQString withUnit(const QString& n, const QString& u) {\n"
                                        "  return n + u;\n}\n} // namespace mitcad\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/simulate/Flow.cpp:2: D: withUnit() is also defined in app/simulate/Units.cpp:2", found[0])

    def test_overloads_and_functions_of_one_file(self):
        before = {"app/a.cpp": "QString text(int n) {\n  return {};\n}\n"}
        self.assertEqual(self.told("D", before, {
            "app/b.cpp": "namespace {\nQString text(int n) {\n  return {};\n}\n}\nstatic int own() {\n  return 1;\n}\n",
            "app/c.cpp": "QString text(double n) {\n  return {};\n}\nstatic int own() {\n  return 1;\n}\n",
            "app/T.hpp": "class T {\npublic:\n  int at(int i);\n  int at(int i) const;\n  int at(double i);\n"
            "  std::function<QString(int)> toKept;\n  std::function<QString(int)> fromKept;\n"
            "#ifdef _WIN32\n  int m_h;\n#else\n  int m_h;\n#endif\n};\nclass U {\n  int m_h;\n  int at(int i);\n};\n"}), [])

    HOOKS = "struct Hooks {\n  std::function<void(const QString& drawing, const std::function<void()>& rename)> menu;\n" \
            "  std::function<void(const QString& drawing, const QList<int>& views, int sheet)> moveViews;\n%s};\n"

    def test_parameters_of_a_function_member(self):
        """mitcad#6996: a parameter is no member, whatever brackets the
        types after it have."""
        self.assertEqual(self.told("D", {"app/H.hpp": "\n"}, {
            "app/H.hpp": self.HOOKS % "",
            "app/K.hpp": "struct Kept {\n  std::array<const Size, Size{3, 4}.area()> cells;\n  std::array<const Size, (4 > 3)> more;\n"
                         "  QMap <const Size, QList<int>> spaced;\n  std::array<const Size, sizeof(int[2])> last{}, other;\n};\n"}), [])

    def test_a_function_member_twice(self):
        found = self.told("D", {"app/H.hpp": "\n"}, {
            "app/H.hpp": self.HOOKS % "  std::function<void(const QString& drawing, const QList<int>& views, int sheet)> moveViews;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/H.hpp:4: D: Hooks has moveViews twice (first at line 3)", found[0])

    def test_a_member_with_brackets_twice(self):
        """Commas in each kind of bracket, and a value after the name."""
        found = self.told("D", {"app/K.hpp": "\n"}, {
            "app/K.hpp": "struct Kept {\n  std::array<int, Size{3, 4}.area()> cells;\n  QMap<QString, QList<int>> kept = made(1, 2);\n"
                         "  int row[at(1, 2)], column;\n  int cells = 0;\n  bool kept{false};\n  int row;\n};\n"})
        self.assertEqual(len(found), 3, found)
        self.assertIn("app/K.hpp:5: D: Kept has cells twice (first at line 2)", found[0])
        self.assertIn("app/K.hpp:6: D: Kept has kept twice (first at line 3)", found[1])
        self.assertIn("app/K.hpp:7: D: Kept has row twice (first at line 4)", found[2])

    TWO = {"app/A.hpp": "#pragma once\nnamespace mitcad {\nstruct Placed {\n  int a;\n};\n}\n", "app/main.cpp": '#include "A.hpp"\nvoid f() {\n}\n'}

    def test_a_class_in_two_headers_of_one_file(self):
        """1272, PlacedBody."""
        found = self.told("D", self.TWO, {
            "app/B.hpp": "#pragma once\nnamespace mitcad {\nstruct Placed {\n  int b;\n};\n}\n", "app/C.hpp": '#pragma once\n#include "B.hpp"\n',
            "app/main.cpp": '#include "A.hpp"\n#include "C.hpp"\nvoid f() {\n}\n'})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/B.hpp:3: D: Placed is defined here and in app/A.hpp:3, and app/main.cpp includes both", found[0])

    def test_classes_of_one_name_that_never_meet(self):
        """In a namespace or a class of its own, or in headers no file
        includes together."""
        self.assertEqual(self.told("D", self.TWO, {
            "app/B.hpp": "#pragma once\nnamespace mitcad::other {\nstruct Placed {\n  int b;\n};\n}\nnamespace mitcad {\n"
                         "class Own {\n  struct Placed {\n    int c;\n  };\n};\n}\n",
            "app/D.hpp": "#pragma once\nnamespace mitcad {\nstruct Placed {\n  int d;\n};\n}\n", "app/d.cpp": '#include "D.hpp"\n',
            "app/main.cpp": '#include "A.hpp"\n#include "B.hpp"\nvoid f() {\n}\n'}), [])

    # -- E: bundles 1247 and 1269 -----------------------------------------

    CALLS = {"app/U.hpp": "#pragma once\nnamespace mitcad {\nQString lengthLabel(double v, int digits = 2);\nvoid leftOver(int n);\n}\n",
             "app/use.cpp": '#include "U.hpp"\nnamespace mitcad {\nvoid f() {\n  lengthLabel(1.0);\n  leftOver(1);\n}\n}\n'}

    def test_calls_in_the_old_way(self):
        """A parameter more, and a function that is gone."""
        found = self.told("E", self.CALLS, {"app/U.hpp": "#pragma once\nnamespace mitcad {\n"
                                            "QString lengthLabel(double v, const Units& units, int digits = 2);\n}\n"})
        self.assertEqual(len(found), 2, found)
        self.assertTrue(any("app/use.cpp:4: E: lengthLabel() is given 1, as it took before, but takes 2 to 3" in line for line in found), found)
        self.assertTrue(any("app/use.cpp:5: E: leftOver() is called, and nothing of ours declares it" in line for line in found), found)

    def test_a_value_whose_declaration_is_gone(self):
        """1247 and 1269, createSketch's result."""
        before = {"app/W.cpp": "void W::create(int n) {\n  QJsonObject result;\n  run(result);\n  log(result);\n}\n"}
        found = self.told("E", before, {"app/W.cpp": "void W::create(int n) {\n  const QString uid = make(n);\n  log(result);\n}\n"
                                        "QString W::make(int n) {\n  QJsonObject result;\n  run(result);\n  return {};\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/W.cpp:3: E: create() uses result, whose declaration it has no more", found[0])

    def test_calls_in_the_new_way(self):
        after = {"app/U.hpp": "#pragma once\nnamespace mitcad {\nQString lengthLabel(double v, const Units& units, int digits = 2);\n"
                 "class V {\n  int m_n;\n  int total;\n  void f();\n};\n}\n",
                 "app/other.cpp": "namespace {\nQString lengthLabel(double v) { return {}; }\n}\nvoid g() {\n  lengthLabel(1.0);\n}\n",
                 "app/use.cpp": '#include "U.hpp"\nnamespace mitcad {\nvoid f() {\n  lengthLabel(1.0, std::map<int, int>{{1, 2}});\n'
                 "  const auto leftOver = [](int n) { return n; };\n  leftOver(1);\n}\n}\n"}
        self.assertEqual(self.told("E", self.CALLS, after), [])

    def test_a_call_of_a_value_a_class_holds(self):
        """1222: hooks.press(at, scale) is no call of the changed press()."""
        before = {"app/U.hpp": "#pragma once\nvoid press(int n, int m);\n",
                  "app/C.hpp": '#pragma once\n#include "U.hpp"\nstruct Hooks {\n  std::function<bool(int, int)> press;\n};\n',
                  "app/use.cpp": '#include "C.hpp"\nvoid f(Hooks& hooks) {\n  hooks.press(1, 2);\n}\n'}
        self.assertEqual(self.told("E", before, {"app/U.hpp": "#pragma once\nvoid press(int n, int m, int k);\n"}), [])

    # -- F: bundles 1217, 1221, 1229, 1270 --------------------------------

    def test_a_function_without_its_header(self):
        """1270, simulate::lightestLines."""
        before = {"app/main.cpp": '#include "Other.hpp"\nvoid f() {\n}\n', "app/Other.hpp": "#pragma once\nint other();\n"}
        after = {"app/sim/Lightest.hpp": "#pragma once\nnamespace mitcad::simulate {\nQStringList lightestLines(int n);\n}\n",
                 "app/main.cpp": '#include "Other.hpp"\nvoid f() {\n  simulate::lightestLines(1);\n  other();\n}\n'}
        found = self.told("F", before, after)
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/main.cpp:3: F: simulate::lightestLines() is called without app/sim/Lightest.hpp", found[0])

    def test_a_function_whose_header_another_brings(self):
        before = {"app/main.cpp": '#include "Other.hpp"\nvoid f() {\n}\n', "app/Other.hpp": "#pragma once\nint other();\n"}
        self.assertEqual(self.told("F", before, {
            "app/sim/Lightest.hpp": "#pragma once\nnamespace mitcad::simulate {\nQStringList lightestLines(int n);\nint shell();\n}\n",
            "app/Other.hpp": '#pragma once\n#include "sim/Lightest.hpp"\n',
            "app/main.cpp": '#include "Other.hpp"\nvoid f() {\n  simulate::lightestLines(1);\n  Explorer shell(1);\n}\n',
            "app/third.cpp": "void g() {\n  Explorer shell(1);\n}\n"}), [])

    def test_a_kernel_class_only_declared(self):
        """1221, MakeSolid's Solid(); 1229, PointsToBSpline's Curve()."""
        before = {"geometry/tests/t.cpp": "int main() {\n}\n"}
        found = self.told("F", before, {"geometry/tests/t.cpp": "#include <BRepBuilderAPI_MakeEdge.hxx>\n#include <BRepBuilderAPI_MakeSolid.hxx>\n"
                                        "#include <GeomAPI_PointsToBSpline.hxx>\n#include <TopoDS_Edge.hxx>\nint main() {\n"
                                        "  const TopoDS_Shape s = BRepBuilderAPI_MakeSolid(shell).Solid();\n"
                                        "  const TopoDS_Edge e = BRepBuilderAPI_MakeEdge(GeomAPI_PointsToBSpline(points).Curve()).Edge();\n}\n"})
        self.assertEqual(len(found), 2, found)
        self.assertTrue(any("t.cpp:6: F: " in line and "without <TopoDS_Solid.hxx>" in line for line in found), found)
        self.assertTrue(any("t.cpp:7: F: " in line and "without <Geom_BSplineCurve.hxx>" in line for line in found), found)

    def test_a_kernel_class_with_its_header(self):
        before = {"geometry/tests/t.cpp": "int main() {\n}\n"}
        self.assertEqual(self.told("F", before, {
            "geometry/tests/t.cpp": "#include <BRepBuilderAPI_MakeFace.hxx>\n#include <BRepBuilderAPI_MakeSolid.hxx>\n#include <BRepBuilderAPI_MakeWire.hxx>\n"
            "#include <TopoDS_Solid.hxx>\nint main() {\n  const TopoDS_Shape s = BRepBuilderAPI_MakeSolid(shell).Solid();\n"
            "  const TopoDS_Shape f = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);\n}\n"}), [])

    def test_a_class_declared_in_another_namespace(self):
        """1217, SketchHost."""
        before = {"app/Host.hpp": "#pragma once\nnamespace mitcad {\nclass SketchHost {\n};\n}\n"}
        found = self.told("F", before, {"app/Presses.hpp": "#pragma once\nnamespace mitcad {\nnamespace sketch {\nclass SketchHost;\nclass Presses;\n}\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/Presses.hpp:4: F: class SketchHost is declared in mitcad::sketch, but app/Host.hpp has it in mitcad", found[0])

    def test_a_class_declared_in_its_own_namespace(self):
        before = {"app/Host.hpp": "#pragma once\nnamespace mitcad {\nclass SketchHost {\n};\n}\n"}
        self.assertEqual(self.told("F", before, {
            "app/Presses.hpp": "#pragma once\nclass QWidget;\nnamespace mitcad {\nclass SketchHost;\nnamespace sketch {\nclass Presses;\n}\n}\n"}), [])

    def test_a_local_value_named_like_a_function(self):
        """`NCollection_Array1<double> bounds(1, 5)`, read as bounds(2) in a
        line of the change."""
        before = {"app/Box.hpp": "#pragma once\nint bounds(int a);\n",
                  "app/P.cpp": "void f() {\n  Array<double> bounds(1, 5);\n}\n"}
        self.assertEqual(self.told("F", before, {
            "app/P.cpp": "void f() {\n  Array<double> bounds(1, 5);\n  take(bounds(2));\n}\n"}), [])

    def test_a_member_two_classes_have(self):
        """m_activity of MainWindow, and of a page its headers show: the
        two point to two classes, one of them whole."""
        before = {"app/Host.hpp": "#pragma once\nclass Host {\npublic:\n  void go();\n};\n", "app/Line.hpp": "#pragma once\nclass Line {\npublic:\n  void go();\n};\n",
                  "app/Page.hpp": "#pragma once\nclass Host;\nclass Page {\n  Host* m_own;\n};\n",
                  "app/P.hpp": '#pragma once\n#include "Page.hpp"\nclass Line;\nclass P {\n  Line* m_own;\n  void f();\n};\n',
                  "app/P.cpp": '#include "P.hpp"\n#include "Line.hpp"\nvoid P::f() {\n}\n'}
        self.assertEqual(self.told("F", before, {
            "app/P.cpp": '#include "P.hpp"\n#include "Line.hpp"\nvoid P::f() {\n  m_own->go();\n}\n'}), [])

    def test_a_class_used_whole_but_only_declared(self):
        before = {"app/Host.hpp": "#pragma once\nclass Host {\npublic:\n  void go();\n};\n", "app/P.hpp": "#pragma once\nclass Host;\nclass P {\n  Host* m_host;\n  void f();\n};\n",
                  "app/P.cpp": '#include "P.hpp"\nvoid P::f() {\n}\n'}
        found = self.told("F", before, {"app/P.cpp": '#include "P.hpp"\nvoid P::f() {\n  m_host->go();\n}\n',
                                        "app/Q.cpp": '#include "P.hpp"\n#include "Host.hpp"\nvoid g(Host* host) {\n  host->go();\n}\n',
                                        "app/R.cpp": '#include "P.hpp"\nvoid g(Host* host);\nvoid h(Host* host) {\n  g(host);\n}\n'})
        self.assertEqual(len(found), 1, found)
        self.assertIn("app/P.cpp:3: F: Host is used, but only declared here: app/Host.hpp is not included", found[0])

    def test_a_property_of_objective_c(self):
        """1273: `@property(…)` in a header is no function."""
        self.assertEqual(self.told("F", {"app/main.cpp": "void f() {\n}\n"}, {
            "app/mac/Color.hpp": "#pragma once\n@interface Color : NSButton\n@property(nonatomic, strong) NSColor* swatch;\n@end\n",
            "app/main.cpp": 'void f() {\n  if (property("x").toBool()) {\n  }\n}\n'}), [])

    def test_a_librarys_public_header_from_a_new_folder(self):
        """1272, PlacedLooks.hpp: the program's other folders include it so."""
        before = {"geometry/include/mitcad/geometry/shape.hpp": "#pragma once\n", "app/main.cpp": '#include "mitcad/geometry/shape.hpp"\n'}
        self.assertEqual(self.told("F", before, {"app/library/Looks.hpp": '#pragma once\n#include "mitcad/geometry/shape.hpp"\n'}), [])

    def test_an_include_that_leads_nowhere(self):
        """1217, union_groups.hpp: a private header by its bare name."""
        before = {"geometry/src/groups.hpp": "#pragma once\n", "geometry/include/mitcad/shape.hpp": "#pragma once\n",
                  "geometry/tests/check.hpp": "#pragma once\n", "geometry/tests/a.cpp": '#include "check.hpp"\n#include "mitcad/shape.hpp"\n'}
        found = self.told("F", before, {"geometry/tests/b.cpp": '#include "check.hpp"\n#include "groups.hpp"\n#include "mitcad/shape.hpp"\n',
                                        "geometry/tests/c.cpp": '#include "../src/groups.hpp"\n#include "rust/cxx.h"\n'})
        self.assertEqual(len(found), 1, found)
        self.assertIn('geometry/tests/b.cpp:2: F: #include "groups.hpp" leads nowhere from here: it is geometry/src/groups.hpp', found[0])

    # -- G: bundles 1064, 1065, 1167, 1178 --------------------------------

    HELPERS = {"geometry/CMakeLists.txt": "add_executable(test_geometry tests/test_main.cpp)\nadd_library(mitcad_geometry src/shape.cpp)\n",
               "geometry/src/shape.cpp": "int shape() { return 1; }\n",
               "geometry/tests/check.hpp": "#pragma once\nnamespace test {\nint rectangle(double a, double b);\ninline int half(int n) {\n  return n / 2;\n}\n}\n",
               "geometry/tests/test_main.cpp": '#include "check.hpp"\nnamespace test {\nint rectangle(double a, double b) {\n  return 1;\n}\n}\n',
               "geometry/tests/bundled/old.cmake": "target_sources(test_geometry_loft PRIVATE tests/test_old.cpp)\n",
               "geometry/tests/test_old.cpp": '#include "check.hpp"\nint old() {\n  return 1;\n}\n'}

    def test_a_helper_the_program_does_not_build(self):
        """The named four: a bundled test calls test_main.cpp's helper."""
        found = self.told("G", self.HELPERS, {"geometry/tests/bundled/new.cmake": "target_sources(test_geometry_loft PRIVATE tests/test_new.cpp)\n",
                                              "geometry/tests/test_new.cpp": '#include "check.hpp"\nint fresh() {\n  return test::rectangle(1, 2);\n}\n'})
        self.assertEqual(len(found), 1, found)
        self.assertIn("geometry/tests/test_new.cpp:3: G: test::rectangle() is defined in geometry/tests/test_main.cpp", found[0])

    def test_a_helper_of_the_header_and_of_the_test(self):
        self.assertEqual(self.told("G", self.HELPERS, {
            "geometry/tests/bundled/new.cmake": "target_sources(test_geometry_loft PRIVATE tests/test_new.cpp)\n",
            "geometry/tests/test_new.cpp": '#include "check.hpp"\nstatic int rectangle(double a) {\n  return 1;\n}\nint fresh() {\n  return test::half(2) + rectangle(1);\n}\n'}), [])


if __name__ == "__main__":
    lctest.main()
