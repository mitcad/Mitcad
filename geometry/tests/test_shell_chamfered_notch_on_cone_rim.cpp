// SPDX-License-Identifier: MIT
// Shell with Sharp corners and no face removed of a cone whose top's rim
// and a round notch on that rim are chamfered (mitcad#5337, the stress
// corpus's S4776 reduced: the notch 0.5 rad from the cone's seam, the body
// made by booleans, without MitCad's chamfer).
//
// The cone is 1000 to 400 over 2000; the notch, 48 in radius and 400 deep,
// stands on the top's rim; the rim's bevel runs 80 across the top and 40
// down the cone's side, the notch's bevel 80 across the top and 40 down the
// notch's wall. Shelled 48 inside, the short edge where the notch's bevel
// meets the cone's side (4.1 long) runs backwards moved with the wall (its
// ends come 9.2 the other way round), and the notch's wall moved in meets
// the rim's bevel moved in, a face it does not border: the inside of the
// wall has an edge the body has not. The geometry kernel's offset, which
// keeps every edge of the body, fails there, and before, the shell ran past
// two minutes through the cavity's steps that run that offset again.
//
// Expected: the shell builds a valid hollow solid or refuses in words that
// the inside of the wall would turn back on itself, within a minute.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 48.0;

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

// The body with its faces named N1, N2, ... in TopExp order.
ShapePtr named(const TopoDS_Shape& shape) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(shape, faces);
}

// The chamfered cone with the chamfered notch, or a null shape.
TopoDS_Shape body() {
  const gp_Dir up(0, 0, 1);
  const gp_Dir x(1, 0, 0);
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, 0), up, x), 1000.0, 400.0, 2000.0).Shape();
  // The rim's bevel: from 320 on the top (z = 2000) to the cone's side 40
  // down along it. The body is kept under the cone through those two lines.
  const double down = 40.0 / std::sqrt(1.09);
  const double outward = 400.0 + 0.3 * down - 320.0;
  const double base = 1900.0;
  const double at_base = 320.0 + (2000.0 - base) * outward / down;
  const double apex = 2000.0 + 320.0 * down / outward;
  const TopoDS_Shape under =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, base), up, x), at_base, 0.0, apex - base).Shape();
  BRepAlgoAPI_Common rim(cone, under);
  if (!rim.IsDone() || rim.HasErrors()) {
    return TopoDS_Shape();
  }
  // The notch (48 in radius, 400 deep) on the rim 0.5 rad from the seam, and
  // its bevel: from 48 at 40 under the top to 128 on the top.
  const gp_Pnt axis(400.0 * std::cos(0.5), 400.0 * std::sin(0.5), 1600.0);
  const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(gp_Ax2(axis, up, x), 48.0, 500.0).Shape();
  const TopoDS_Shape mouth =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(axis.X(), axis.Y(), 1960.0), up, x), 48.0, 48.0 + 2.0 * 140.0, 140.0)
          .Shape();
  BRepAlgoAPI_Fuse notch(bore, mouth);
  if (!notch.IsDone() || notch.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(rim.Shape(), notch.Shape());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(cut.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

void test_closed_sharp_shell() {
  const TopoDS_Shape made = body();
  CHECK(!made.IsNull());
  if (made.IsNull()) {
    return;
  }
  CHECK(BRepCheck_Analyzer(made).IsValid());
  CHECK(count_of(made, TopAbs_SOLID) == 1);
  const ShapePtr shape = named(made);
  ShellSpec spec;
  spec.inside = kWall;
  const auto start = std::chrono::steady_clock::now();
  ShapePtr result;
  std::string refusal;
  try {
    result = shell("F9", *shape, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("chamfered notch on the cone's rim, shelled %g: %s after %.1f s\n", kWall,
              result ? "built" : refusal.c_str(), seconds);
  CHECK(seconds < 60.0);
  if (!result) {
    CHECK(refusal.find("would turn back on itself") != std::string::npos);
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 1000.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1976.0)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_chamfered_notch_on_cone_rim) {
  test::guarded("test_closed_sharp_shell", test::test_closed_sharp_shell);
  if (test::failures == 0) {
    std::puts("test_shell_chamfered_notch_on_cone_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
