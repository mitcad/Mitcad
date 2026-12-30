// SPDX-License-Identifier: MIT
// Port patch 7780: two arcs rounded that meet over a ridge between two uneven
// slopes, with the seam or the border of the round wall at the ridge
// (mitcad#7780).
//
// A round boss of radius 10 across the straight ridge between two flat slopes
// of a block, both arcs of its foot rounded with 1.5; and a round post of
// radius 10 whose top is such a ridge, both arcs of its rim rounded. The wall is
// one face with its seam at the one or the other end of the ridge, or two half
// faces whose borders lie at both ends. Each is one valid solid as large as the
// same with the seam away from the ridge.
//
// Without the patch the boss across 3 and 8 or 20 and 21 degrees, and the post
// under any two uneven slopes, were not valid with the seam at the ridge, nor
// was the boss with the borders there.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kPost   = 10.0; // the boss's and the post's radius
constexpr double kRadius = 1.5;  // of the roundings
constexpr double kRidge  = 30.0; // the height of the post's ridge

struct Slopes {
  double left;  // degrees the slope at x < 0 falls by from the ridge, the y axis
  double right; // and the one at x > 0
};

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

TopoDS_Shape without(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut cut(a, b);
  return cut.IsDone() && !cut.HasErrors() ? cut.Shape() : TopoDS_Shape();
}

// A round post about the z axis from z0 to z1: its seam at the angle `from`, or
// in two halves with borders there and across from it.
TopoDS_Shape post(double z0, double z1, double from, bool halves) {
  const auto part = [&](double start, double angle) {
    const gp_Ax2 axes(gp_Pnt(0, 0, z0), gp_Dir(0, 0, 1), gp_Dir(std::cos(start), std::sin(start), 0));
    return BRepPrimAPI_MakeCylinder(axes, kPost, z1 - z0, angle).Shape();
  };
  return halves ? joined(part(from, kPi), part(from + kPi, kPi)) : part(from, 2.0 * kPi);
}

// `body` without what lies over the two slopes that fall from the ridge at height z.
TopoDS_Shape under_ridge(TopoDS_Shape body, const Slopes& slopes, double z) {
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Pnt(-90, -90, 0), 180, 180, 60).Shape();
  for (const double turn : {-slopes.left, slopes.right}) {
    gp_Trsf rotation, move;
    rotation.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), turn * kPi / 180.0);
    move.SetTranslation(gp_Vec(0, 0, z));
    if (body.IsNull()) {
      return body;
    }
    body = without(body, BRepBuilderAPI_Transform(above, move * rotation, true).Shape());
  }
  return body;
}

TopoDS_Shape boss_across_ridge(const Slopes& slopes, double from, bool halves) {
  const TopoDS_Shape block = under_ridge(BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, -30), 80, 80, 40).Shape(), slopes, 0.0);
  const TopoDS_Shape boss  = post(-10.0, 20.0, from, halves);
  return block.IsNull() || boss.IsNull() ? TopoDS_Shape() : joined(block, boss);
}

TopoDS_Shape post_under_ridge(const Slopes& slopes, double from, bool halves) {
  return under_ridge(post(0.0, kRidge + 10.0, from, halves), slopes, kRidge);
}

// The volume with both arcs rounded, 0 where that is not one valid solid.
double rounded_volume(const TopoDS_Shape& body, double low, double high, const char* what, const char* where,
                      const Slopes& slopes) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return 0.0;
  }
  const std::vector<TopoDS_Edge> arcs = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - kPost) < 1e-6 && std::abs(p.X()) > 1e-3 && p.Z() > low && p.Z() < high;
  });
  CHECK(arcs.size() >= 2);
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = port::rounded(body, arcs, kRadius);
  const bool         right  = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s, %g and %g degrees, %s: %.4f mm3%s\n", what, slopes.left, slopes.right, where, volume,
              right ? "" : ", not one valid solid");
  CHECK(right);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return right ? volume : 0.0;
}

template <typename Make>
void check_each_side(Make make, double low, double high, const char* what, const Slopes& slopes) {
  const double free = rounded_volume(make(slopes, 0.0, false), low, high, what, "seam away from the ridge", slopes);
  const auto   as_free = [&](double from, bool halves, const char* where) {
    CHECK(std::abs(rounded_volume(make(slopes, from, halves), low, high, what, where, slopes) - free) <= 1.0);
  };
  as_free(-0.5 * kPi, false, "seam at the ridge's end at y < 0");
  as_free(0.5 * kPi, false, "seam at the ridge's end at y > 0");
  as_free(0.5 * kPi, true, "borders at both ends");
}

// (15 and 25 degrees: the roundings end 0.011 mm apart on the ridge, 4e-5 mm
// off one another, past the limit within which that is one point; the others
// up to 0.0036 mm, 4.3e-6 mm.)
void test_foot_of_a_boss_across_an_uneven_ridge() {
  for (const Slopes& slopes : {Slopes{3, 8}, Slopes{20, 21}, Slopes{10, 15}, Slopes{15, 25}}) {
    check_each_side(boss_across_ridge, -9.0, 0.5, "boss", slopes);
  }
}

void test_rim_of_a_post_under_an_uneven_ridge() {
  for (const Slopes& slopes : {Slopes{10, 15}, Slopes{15, 10}, Slopes{20, 21}}) {
    check_each_side(post_under_ridge, 15.0, kRidge + 5.0, "post", slopes);
  }
}

} // namespace

MITCAD_PORT_TEST("7780", test_foot_of_a_boss_across_an_uneven_ridge);
MITCAD_PORT_TEST("7780", test_rim_of_a_post_under_an_uneven_ridge);
