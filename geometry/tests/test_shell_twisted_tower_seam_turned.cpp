// SPDX-License-Identifier: MIT
// The CAD acid tests' acid-9 stage 5 (mitcad#2968) with the ball turned: a
// twisted tower with a bore, cut by a ball whose seam is turned 20 degrees
// about the tower's axis, its edges between the ball's patches and the
// twisted faces rounded 1 mm, shelled 1 mm with its top face removed.
//
// The tower is the ruled loft from a 40 x 40 square at z 0 to the same
// square turned 45 degrees about z at z 100, less a bore 36.94 across along
// z, cut by a ball of radius 55 centred at (0, 0, 50). The bore leaves
// 0.006 mm of wall at mid-height, so the cavity is built with the bore
// filled and the roundings taken away, offset 1 inside with the top face
// moved out, less the bore grown by the wall. With the seam turned 20
// degrees that offset was not done: the section of a twisted face's offset
// and the offset of the ball's patch beside it stopped at the ball's seam,
// short of their corner with the moved top (port patch 4164 keeps the run
// past the seam), and the shell was refused. geometry.shell_twisted_tower
// has the seam along x, as MitCad's sphere has it.
//
// Expected, as the acid test checks it: one valid solid; the point (15.039,
// 17.402, 10) in the cavity, and (17.654, 20.428, 10), near the tower's
// corner, in the wall; and the bottom wall 1 mm thick at (19.5, 0, 0.5).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The rounded tower, the ball's seam turned `degrees` about z; null where a
// step fails.
TopoDS_Shape tower(double degrees) {
  const double h = 20.0 * std::sqrt(2.0);
  BRepBuilderAPI_MakePolygon bottom(gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0),
                                    true);
  BRepBuilderAPI_MakePolygon top(gp_Pnt(0, h, 100), gp_Pnt(-h, 0, 100), gp_Pnt(0, -h, 100), gp_Pnt(h, 0, 100), true);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(bottom.Wire());
  loft.AddWire(top.Wire());
  loft.Build();
  if (!loft.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut bored(loft.Shape(),
                        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -5), gp_Dir(0, 0, 1)), 36.94 / 2, 110).Shape());
  if (!bored.IsDone() || bored.HasErrors()) {
    return TopoDS_Shape();
  }
  const double a = degrees * kPi / 180.0;
  const gp_Ax2 frame(gp_Pnt(0, 0, 50), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  BRepAlgoAPI_Common common(bored.Shape(), BRepPrimAPI_MakeSphere(frame, 55.0).Shape());
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(common.Shape());
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  BRepFilletAPI_MakeFillet fillet(body);
  int edges = 0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (faces_of(i).Extent() != 2) {
      continue;
    }
    const GeomAbs_SurfaceType s = BRepAdaptor_Surface(TopoDS::Face(faces_of(i).First())).GetType();
    const GeomAbs_SurfaceType t = BRepAdaptor_Surface(TopoDS::Face(faces_of(i).Last())).GetType();
    if ((s == GeomAbs_Sphere && t == GeomAbs_BSplineSurface) || (s == GeomAbs_BSplineSurface && t == GeomAbs_Sphere)) {
      fillet.Add(1.0, TopoDS::Edge(faces_of.FindKey(i)));
      ++edges;
    }
  }
  // Sixteen edges, two to each of the eight corner patches; the seam turned
  // 20 degrees crosses none of them.
  CHECK(edges == 16);
  fillet.Build();
  return fillet.IsDone() ? fillet.Shape() : TopoDS_Shape();
}

// How many of the trace's lines hold `words`.
int lines_with(const std::vector<std::string>& lines, const std::string& words) {
  int count = 0;
  for (const std::string& line : lines) {
    count += line.find(words) != std::string::npos ? 1 : 0;
  }
  return count;
}

ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The name of the top face (the plane at z = 100).
std::string top_of(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - 100.0) < 1e-6 &&
        std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) < 1e-9 && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

void test_twisted_tower_seam_turned() {
  const TopoDS_Shape occt = tower(20.0);
  CHECK(!occt.IsNull());
  if (occt.IsNull()) {
    return;
  }
  const ShapePtr body = named(occt);
  const std::string top = top_of(*body);
  CHECK(!top.empty());
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = 1.0;
  ShapePtr result;
  std::string failure;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      result = shell("F9", *body, spec);
    } catch (const std::exception& error) {
      failure = error.what();
    }
    trace = capture.lines();
  }
  // (Captured lines are not printed as they come: the check's log keeps them.)
  for (const std::string& line : trace) {
    std::fprintf(stderr, "shell trace: %s\n", line.c_str());
  }
  if (!failure.empty()) {
    std::fprintf(stderr, "the shell failed: %s\n", failure.c_str());
    CHECK(false);
    return;
  }
  // The roundings are taken away once (mitcad#6327): the cavity with the
  // bore filled goes on from the body without them, where it took them away
  // again and ran the offset that fails on them again.
  CHECK(lines_with(trace, "convex roundings tighter than the wall to take away") == 1);
  CHECK(lines_with(trace, "tight roundings, taken away before") == 1);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(!in_solid(wall, gp_Pnt(15.038909373800143, 17.402045995992143, 10)));
  CHECK(in_solid(wall, gp_Pnt(17.654371873591472, 20.42848877790382, 10)));
  CHECK(in_solid(wall, gp_Pnt(19.5, 0.0, 0.5)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_twisted_tower_seam_turned) {
  test::guarded("test_twisted_tower_seam_turned", test::test_twisted_tower_seam_turned);
  if (test::failures == 0) {
    std::puts("test_shell_twisted_tower_seam_turned: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
