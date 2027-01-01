// SPDX-License-Identifier: MIT
// Port patch 9358: a blend that ends on the wall of a hole that is two faces, the
// hole's seam under the blend (W-358).
//
// The outline of port patch 3972's test, a closed spline through eight points,
// extruded 25, with a hole of 1.6, 10 deep, that breaks its top rim, and the rim
// dressed narrower than the hole reaches into the face, so that its two ends stay
// apart on the hole's rim (8333 has the wider ones, which meet over the hole). With
// the hole's seam between the corner's vertex and the contact on the top, the walk took
// the contact on the wall's other half for one on an obstacle, and the corner cut the
// blend with each half by itself: not valid, up to the whole volume wrong, or not built.
//
// Beside those: a tapered hole; a hole of two half cylinders whose axes run against each
// other, so that the halves have surfaces of their own; a hole drilled level into the
// side, whose wall ends the contact on the spline side; the rim chamfered; the seam a
// hair from the contact (0.004), and off the blend, where all was right before.
//
// Each result is one valid solid with the volume of the whole rim dressed first and
// the hole cut after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 25.0;
constexpr double kHole   = 1.6;
constexpr double kDepth  = 10.0;

enum class Drill { Down, Tapered, Halves, Level };

struct Hole {
  Drill  drill;
  double x, y; // of a level one: the axis' height and y
};
const Hole kSide{Drill::Down, -26.8, -4.8};
const Hole kClosing{Drill::Down, 29.8, 0.0};
const Hole kLong{Drill::Down, 0.0, 17.5};

struct Dress {
  double size;
  bool   chamfer;
};

TopoDS_Shape plate() {
  const double points[][2] = {{30, 0},  {22.7, 15.1},   {0, 18},  {-22.7, 15.1},
                              {-30, 0}, {-19.7, -13.1}, {0, -22}, {19.7, -13.1}};
  const occ::handle<NCollection_HArray1<gp_Pnt>> through = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    through->SetValue(i + 1, gp_Pnt(points[i][0], points[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(through, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// The body less the hole, its seam at `seam` degrees from the x axis (of a level hole, from
// the y axis).
TopoDS_Shape less_hole(const TopoDS_Shape& body, const Hole& hole, double seam) {
  const double turn = seam * test::kPi / 180.0;
  const gp_Dir to_seam(std::cos(turn), std::sin(turn), 0.0);
  const gp_Ax2 up(gp_Pnt(hole.x, hole.y, kHeight - kDepth), gp_Dir(0, 0, 1), to_seam);
  const auto   cut = [](const TopoDS_Shape& from, const TopoDS_Shape& tool) { return BRepAlgoAPI_Cut(from, tool).Shape(); };
  switch (hole.drill) {
    case Drill::Tapered:
      return cut(body, BRepPrimAPI_MakeCone(up, 1.1, kHole, kDepth).Shape());
    case Drill::Halves: {
      const gp_Ax2 down(gp_Pnt(hole.x, hole.y, kHeight), gp_Dir(0, 0, -1), to_seam);
      return cut(cut(body, BRepPrimAPI_MakeCylinder(up, kHole, kDepth, test::kPi).Shape()),
                 BRepPrimAPI_MakeCylinder(down, kHole, kDepth, test::kPi).Shape());
    }
    case Drill::Level: {
      const gp_Ax2 inwards(gp_Pnt(40.0, hole.y, hole.x), gp_Dir(-1, 0, 0), gp_Dir(0.0, std::cos(turn), std::sin(turn)));
      return cut(body, BRepPrimAPI_MakeCylinder(inwards, kHole, 2.0 * kDepth).Shape());
    }
    case Drill::Down:
      break;
  }
  return cut(body, BRepPrimAPI_MakeCylinder(up, kHole, kDepth).Shape());
}

// The outline's edges on the top, not the hole's.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body, const Hole* hole) {
  return port::edges_where(body, [hole](const gp_Pnt& p) {
    if (std::abs(p.Z() - kHeight) > 1e-6) {
      return false;
    }
    if (hole == nullptr) {
      return true;
    }
    if (hole->drill == Drill::Level) {
      const double half = std::sqrt(kHole * kHole - (kHeight - hole->x) * (kHeight - hole->x));
      return p.X() < 40.0 - 2.0 * kDepth - 1e-5 || std::abs(p.Y() - hole->y) > half + 1e-5;
    }
    return std::abs(std::hypot(p.X() - hole->x, p.Y() - hole->y) - kHole) > 1e-5;
  });
}

TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, const Dress& dress) {
  return dress.chamfer ? port::chamfered(body, rim, dress.size) : port::rounded(body, rim, dress.size);
}

void check_rim(const Hole& hole, const Dress& dress, const std::vector<double>& seams) {
  const TopoDS_Shape whole = plate();
  const TopoDS_Shape first = dressed(whole, rim_of(whole, nullptr), dress);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(less_hole(first, hole, 0.0));
  for (const double seam : seams) {
    const TopoDS_Shape body = less_hole(whole, hole, seam);
    CHECK(port::valid(body));
    const TopoDS_Shape result    = dressed(body, rim_of(body, &hole), dress);
    const bool         valid     = port::valid(result);
    const double       volume    = result.IsNull() ? 0.0 : port::volume_of(result);
    const double       tolerance = result.IsNull() ? 0.0 : port::max_tolerance(result);
    std::printf("hole %d at (%.1f, %.1f), %s %.2f, seam at %.0f: %s, volume %.6f of %.6f, tolerance %.1e\n",
                static_cast<int>(hole.drill), hole.x, hole.y, dress.chamfer ? "chamfer" : "rounding", dress.size, seam,
                valid ? "valid" : "not valid", volume, wanted, tolerance);
    CHECK(valid);
    CHECK(!result.IsNull() && port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    CHECK(tolerance <= 1e-3);
  }
}

// The cases reported, and others of the same scan.
void test_rim_rounded_narrower_than_the_hole_reaches() {
  check_rim(kSide, {2.4, false}, {90.0, 120.0, 150.0});
  check_rim(kSide, {1.0, false}, {150.0, 270.0, 300.0});
  check_rim(kClosing, {1.75, false}, {90.0, 160.0, 240.0});
  check_rim(kClosing, {1.0, false}, {100.0, 240.0, 270.0});
}

void test_seam_a_hair_from_the_contact_and_off_the_blend() {
  check_rim(kLong, {1.5, false}, {320.0});
  check_rim(kSide, {1.0, false}, {0.0, 200.0});
  check_rim(kClosing, {1.75, false}, {0.0, 180.0});
}

void test_other_walls_in_two_faces() {
  check_rim({Drill::Tapered, kSide.x, kSide.y}, {2.4, false}, {90.0, 300.0});
  check_rim({Drill::Tapered, kClosing.x, kClosing.y}, {1.0, false}, {100.0, 260.0});
  check_rim({Drill::Halves, kSide.x, kSide.y}, {2.4, false}, {90.0, 300.0});
  check_rim({Drill::Halves, kClosing.x, kClosing.y}, {1.0, false}, {100.0, 260.0});
  check_rim({Drill::Level, 24.3, 0.0}, {1.5, false}, {10.0, 20.0, 160.0});
  check_rim({Drill::Level, 24.3, 0.0}, {0.8, false}, {0.0, 170.0});
}

void test_rim_chamfered_narrower_than_the_hole_reaches() {
  check_rim(kClosing, {1.0, true}, {90.0, 110.0, 250.0, 270.0});
  check_rim({Drill::Tapered, kClosing.x, kClosing.y}, {1.0, true}, {100.0});
}

} // namespace

MITCAD_PORT_TEST("9358", test_rim_rounded_narrower_than_the_hole_reaches);
MITCAD_PORT_TEST("9358", test_seam_a_hair_from_the_contact_and_off_the_blend);
MITCAD_PORT_TEST("9358", test_other_walls_in_two_faces);
MITCAD_PORT_TEST("9358", test_rim_chamfered_narrower_than_the_hole_reaches);
