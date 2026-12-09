// SPDX-License-Identifier: MIT
// Port patch 3887: the analytic rounding along a knife edge between a plane
// and a cylinder takes the ball on the side of the edge where the faces are
// (mitcad#3887).
//
// With OCCT alone, a block 8 x 2 x 4.75 with a quarter-round pocket of
// radius 4.75 about the y axis, whose arc meets the block's top
// tangentially: the top plane and the pocket's concave cylinder meet along
// a knife edge (0 degrees, the material between them a wedge that thins to
// nothing), as the top of a reported chain link meets the pocket of the
// next link's pin. Built as the prism of its profile in the x-z plane, the
// pocket on either side (s = 1 or -1), the arc's centre on the knife's line
// or 1e-11 or 1e-9 to either side of it (the noise of a body built by
// joins), each also mirrored across the plane y = 1 (its geometry copied:
// the pocket's cylinder then left-handed, as the reported body's is). The
// knife edge rounded with 0.5: OCCT's analytic plane/cylinder fillet has two
// lines of centres, 3.08 to either side of the edge, as far from it as each
// other.
// - valid, one solid, the wedge beyond the ball taken away (0.698 mm2 per mm
//   of the edge, 1.396 over its 2 mm; the reported design's own rounding of
//   such an edge takes 1.187 over 1.7 mm), and the rounding the analytic
//   fillet's exact cylinder of radius 0.5. Before the patch the centre
//   nearer to the spine by the coordinates' noise was taken, for half of the
//   variants the one beside the pocket's face; the split of the analytic
//   result into the faces' domains then refused it and the walked fillet,
//   a B-spline, came instead (on the reported body the walk built a shape
//   that is not valid, larger than the body).
// (The OCCT lab's case 3887-knife-edge-plane-cylinder-side: the same.)

#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPocket = 4.75; // the pocket's radius, the block's height
constexpr double kRadius = 0.5;  // the rounding's
constexpr double kLength = 2.0;  // the block along y, the knife edge's length
// The wedge beyond the ball, per mm of the edge (as the reported design's
// own rounding of such an edge takes: 1.187 mm3 over 1.7 mm).
constexpr double kRemovedPerLength = 0.698;

// The block with the pocket on the side s (1: x > 0, -1: x < 0), the arc's
// centre at x = dx s.
TopoDS_Shape block(double s, double dx) {
  const TopoDS_Vertex knife = BRepBuilderAPI_MakeVertex(gp_Pnt(0.0, 0.0, kPocket));
  const TopoDS_Vertex top_end = BRepBuilderAPI_MakeVertex(gp_Pnt(8.0 * s, 0.0, kPocket));
  const TopoDS_Vertex bottom_end = BRepBuilderAPI_MakeVertex(gp_Pnt(8.0 * s, 0.0, 0.0));
  const TopoDS_Vertex foot = BRepBuilderAPI_MakeVertex(gp_Pnt((dx + kPocket) * s, 0.0, 0.0));
  const double half = kPocket / std::sqrt(2.0);
  const occ::handle<Geom_TrimmedCurve> arc =
      GC_MakeArcOfCircle(gp_Pnt((dx + kPocket) * s, 0.0, 0.0), gp_Pnt((dx + half) * s, 0.0, half),
                         gp_Pnt(dx * s, 0.0, kPocket))
          .Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(knife, top_end).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(top_end, bottom_end).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(bottom_end, foot).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(arc, foot, knife).Edge());
  CHECK(wire.IsDone());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, kLength, 0.0)).Shape();
}

// The block mirrored across the plane y = kLength / 2, its geometry copied.
TopoDS_Shape mirrored(const TopoDS_Shape& body) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, kLength / 2.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  return BRepBuilderAPI_Transform(body, mirror, true).Shape();
}

// The faces of a shape on a cylinder of radius r.
int cylinders_of_radius(const TopoDS_Shape& shape, double r) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(it.Current()));
    if (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
      surface = trimmed->BasisSurface();
    }
    const auto cylinder = occ::down_cast<Geom_CylindricalSurface>(surface);
    if (!cylinder.IsNull() && std::abs(cylinder->Radius() - r) < 1e-9) {
      ++count;
    }
  }
  return count;
}

void test_knife_edge_between_top_and_pocket_rounded_on_the_faces_side() {
  int variant = 0;
  for (const bool mirror : {false, true}) {
    for (const double s : {1.0, -1.0}) {
      for (const double dx : {0.0, 1e-11, -1e-11, 1e-9, -1e-9}) {
        ++variant;
        const TopoDS_Shape built = block(s, dx);
        if (built.IsNull()) {
          continue;
        }
        const TopoDS_Shape body = mirror ? mirrored(built) : built;
        CHECK(port::valid(body));
        CHECK(test::near(port::volume_of(body), kLength * (8.0 * kPocket - test::kPi * kPocket * kPocket / 4.0),
                         1e-6));
        const std::vector<TopoDS_Edge> knife = port::edges_where(body, [](const gp_Pnt& p) {
          return std::abs(p.X()) < 1e-6 && std::abs(p.Z() - kPocket) < 1e-6 && std::abs(p.Y() - kLength / 2.0) < 1e-6;
        });
        CHECK(knife.size() == 1);
        if (knife.size() != 1) {
          continue;
        }
        const TopoDS_Shape made = port::rounded(body, knife, kRadius);
        const bool ok = port::valid(made);
        const int exact = made.IsNull() ? 0 : cylinders_of_radius(made, kRadius);
        std::printf("variant %d (side %+.0f, centre off %g%s): %s, %.4f taken away, exact rounding faces %d\n",
                    variant, s, dx, mirror ? ", mirrored" : "", ok ? "valid" : "not valid",
                    made.IsNull() ? 0.0 : port::volume_of(body) - port::volume_of(made), exact);
        CHECK(ok);
        if (!ok) {
          continue;
        }
        CHECK(port::count_of(made, TopAbs_SOLID) == 1);
        CHECK(exact == 1);
        CHECK(test::near(port::volume_of(body) - port::volume_of(made), kRemovedPerLength * kLength, 2e-3));
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("3887", test_knife_edge_between_top_and_pocket_rounded_on_the_faces_side);
