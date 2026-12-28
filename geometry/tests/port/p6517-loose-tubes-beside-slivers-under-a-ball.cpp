// SPDX-License-Identifier: MIT
// Port patch 6517: the closed offset outside of a body with slivers beside a
// ball leaves no loose faces (mitcad#6517).
//
// The body: a cone narrowing upwards at 45 degrees to a circle of radius 10
// at z = 0, and a ball of radius 11 sunk into it, 0.3 off the cone's axis; it
// cuts the cone's flat end in a circle of radius 10 as well. On one side the
// ball leaves a crescent of the flat end, 0.3 wide; on the other it stands out
// over the cone's rim and meets the cone's side in a common edge just below.
// Outside, arc join, the crescent has no offset: the offsets of the ball and
// the cone meet each other in front of it, and in front of the whole tube
// along its edge on the cone, which nothing cuts. Without the patch that tube
// stays in the offset, an open shell beside the closed one: the ball's pole,
// an edge of no length with one face, was taken for a free border, and a body
// with free borders is not unwound.
//
// Two things are as in the reported body:
// - The ball and the cone share an edge beside the crescent. The arc join
//   intersects the offsets of two faces along their common edges; two circles
//   crossing with a crescent on each side leave the faces touching at the
//   crescents' tips only, and their offsets are not intersected at all.
// - The crescent has three edges: the ball's seam points along -x and cuts
//   its side, the cone's points along +x, away from it.
//
// Wanted: the offset is one closed shell, one valid solid, for 1 and 2. Its
// volume is that of the same waist without the 0.3 (a surface of revolution,
// integrated here; the 0.3 adds a ten-thousandth) within a thousandth. The
// same body without the ball's top has no pole and is unwound: one closed
// shell as well.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kNeck = 10.0;
constexpr double kDepth = 8.0; // the cone's height; it is kNeck + kDepth wide at its foot
constexpr double kBall = 11.0;
constexpr double kShift = 0.3;

double ball_height() { return std::sqrt(kBall * kBall - kNeck * kNeck); }

// The cone with the ball in it, whole or cut off flat at z = 12 (without its
// pole then; the lower one lies inside the cone).
TopoDS_Shape waist(bool flat_top) {
  const gp_Ax2 foot(gp_Pnt(0, 0, -kDepth), gp_Dir(0, 0, 1));
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(foot, kNeck + kDepth, kNeck, kDepth).Shape();
  // (the ball's seam along -x, see the top)
  const gp_Ax2 turned(gp_Pnt(kShift, 0, ball_height()), gp_Dir(0, 0, 1), gp_Dir(-1, 0, 0));
  TopoDS_Shape ball = BRepPrimAPI_MakeSphere(turned, kBall).Shape();
  if (flat_top) {
    const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, -30), gp_Pnt(30, 30, 12)).Shape();
    ball = BRepAlgoAPI_Common(ball, below).Shape();
  }
  const TopoDS_Shape joined = BRepAlgoAPI_Fuse(cone, ball).Shape();
  TopExp_Explorer solid(joined, TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

int poles(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    count += BRep_Tool::Degenerated(TopoDS::Edge(it.Current())) ? 1 : 0;
  }
  return count;
}

// The radius at height z of the waist's offset (both circles on one axis): the
// larger of the ball's and of the cone's with the tube round its foot.
double radius_at(double z, double offset) {
  const double up = z - ball_height();
  const double reach = kBall + offset;
  const double ball = std::sqrt(std::max(0.0, reach * reach - up * up));
  const double foot = z + kDepth;
  const double side = offset * std::sqrt(0.5);
  const double cone = foot <= side ? kNeck + kDepth + std::sqrt(std::max(0.0, offset * offset - foot * foot))
                                   : kNeck - z + offset * std::sqrt(2.0);
  return z < kNeck ? std::max(ball, cone) : ball;
}

// How many flat faces at z = 0 have three edges: the crescent.
int crescents(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    int edges = 0;
    bool flat = true;
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++edges;
      for (TopExp_Explorer corner(edge.Current(), TopAbs_VERTEX); corner.More(); corner.Next()) {
        flat = flat && std::abs(BRep_Tool::Pnt(TopoDS::Vertex(corner.Current())).Z()) < 1e-6;
      }
    }
    count += flat && edges == 3 ? 1 : 0;
  }
  return count;
}

// How many edges the ball and the cone share: those running just below z = 0.
int common_edges(const TopoDS_Shape& shape) {
  const auto below = [](const gp_Pnt& p) { return p.Z() < -1e-3 && p.Z() > -1.0; };
  return static_cast<int>(port::edges_where(shape, below).size());
}

double waist_volume(double offset) {
  const double from = -kDepth - offset;
  const double to = ball_height() + kBall + offset;
  constexpr int kSteps = 200000;
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double r = radius_at(from + (to - from) * (i + 0.5) / kSteps, offset);
    sum += test::kPi * r * r;
  }
  return sum * (to - from) / kSteps;
}

void check_offset(bool flat_top, double offset, double wanted_volume, const char* what) {
  // (A fresh body each time: the offset widens the tolerances of its input.)
  const TopoDS_Shape body = waist(flat_top);
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // the cone's side and foot, the crescent and the ball (and its flat top)
  CHECK(port::count_of(body, TopAbs_FACE) == (flat_top ? 5 : 4));
  CHECK(poles(body) == (flat_top ? 0 : 1));
  CHECK(crescents(body) == 1);
  CHECK(common_edges(body) >= 1);
  std::printf("%s, offset %g: the body's faces have", what, offset);
  for (TopExp_Explorer face(body, TopAbs_FACE); face.More(); face.Next()) {
    std::printf(" %d", port::count_of(face.Current(), TopAbs_EDGE));
  }
  std::printf(" edges; the ball and the cone share %d\n", common_edges(body));
  BRepOffsetAPI_MakeOffsetShape maker;
  maker.PerformByJoin(body, offset, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s, offset %g: not done, error %d\n", what, offset, static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  int shells = 0;
  int open = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    ++shells;
    const bool closed = BRep_Tool::IsClosed(it.Current());
    open += closed ? 0 : 1;
    std::printf("%s, offset %g: %s shell of %d faces, areas", what, offset, closed ? "a closed" : "an open",
                port::count_of(it.Current(), TopAbs_FACE));
    for (TopExp_Explorer face(it.Current(), TopAbs_FACE); face.More(); face.Next()) {
      std::printf(" %.3f", port::area_of(face.Current()));
    }
    std::printf("\n");
  }
  const double volume = port::volume_of(result);
  std::printf("%s, offset %g: %d shells, %d of them open, %d faces, volume %.3f\n", what, offset, shells, open,
              port::count_of(result, TopAbs_FACE), volume);
  CHECK(shells == 1);
  CHECK(open == 0);
  CHECK(result.ShapeType() == TopAbs_SOLID);
  CHECK(port::valid(result));
  if (wanted_volume > 0.0) {
    CHECK(std::abs(volume - wanted_volume) < 1e-3 * wanted_volume);
  }
}

void test_no_loose_tubes_beside_slivers_under_a_ball() {
  for (const double offset : {1.0, 2.0}) {
    check_offset(false, offset, waist_volume(offset), "a ball in a cone");
  }
}

void test_slivers_under_a_ball_cut_off_flat() {
  for (const double offset : {1.0, 2.0}) {
    check_offset(true, offset, 0.0, "a ball cut off flat in a cone");
  }
}

} // namespace

MITCAD_PORT_TEST("6517", test_no_loose_tubes_beside_slivers_under_a_ball);
MITCAD_PORT_TEST("6517", test_slivers_under_a_ball_cut_off_flat);
