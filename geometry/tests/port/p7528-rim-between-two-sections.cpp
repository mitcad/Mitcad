// SPDX-License-Identifier: MIT
// Port patch 7528 (mitcad#7528): a ring whose sharp rim, a circle closed on one
// vertex, dips 1e-6 mm into a plate joins to it and is cut by it as a wedge is.
//
// The ring's side rises at 1 / run, so the circle it cuts from the plate's top
// lies depth * run outside the rim, and the ring's seam crosses the top there.
// - At 1/10 and 1/12 that crossing and the rim's vertex were both put on the
//   circle, one at its start and one at its end, which are one point: an edge
//   of a closed curve with two vertices cannot be made, and the boolean failed.
// - At 1/3 to 1/8 the rim was taken for the circles on both its sides, as its
//   vertex reaches over them: the plate's top ended on the rim, and the two
//   joined were two solids that touched along it.
// - Where the face's box holds the rim (a tilted plate, a cone) the rim was put
//   on the face by its vertex's reach before the faces were intersected.
// - A cone has a seam of its own through that vertex: the two circles leave it
//   side by side, once at each end of the turn.
// - So do the edges of a strip 6e-6 mm wide between a plate's seam and a notch
//   beside it: they are told apart at both ends of the strip or at neither,
//   however wide the vertex at one of them has grown.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi              = 3.14159265358979323846;
constexpr double kDepth           = 1.0e-6; // mm, how far the rim lies below the plate's top
constexpr double kVertexTolerance = 6.4e-6; // mm, more than that
constexpr double kEdgeTolerance   = 1.0e-7; // mm, less than that
constexpr double kVolumeOff       = 1.0e-2; // mm3, how finely the round faces integrate (of 180 and more)

// The ring round the z axis: its rim at radius 3 and z = -depth, its side
// rising outwards at 1 / run, its inner side steeply to z = `inner`.
TopoDS_Shape ring(double depth, double run, double inner, double angle) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(3.0, 0.0, -depth));
  outline.Add(gp_Pnt(4.0, 0.0, 1.0 / run - depth));
  outline.Add(gp_Pnt(4.0, 0.0, 1.0));
  outline.Add(gp_Pnt(2.0, 0.0, 1.0));
  outline.Add(gp_Pnt(2.0, 0.0, inner));
  outline.Close();
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape body = BRepPrimAPI_MakeRevol(face, gp::OZ(), angle).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(body, kEdgeTolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(body, kVertexTolerance, TopAbs_VERTEX);
  return body;
}

TopoDS_Shape full_ring(double depth, double run) { return ring(depth, run, 0.5, 2.0 * kPi); }

TopoDS_Shape plate() { return BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -6.0, -1.0), 12.0, 12.0, 1.0).Shape(); }

void check_solids(const char* what, BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                  const TopoDS_Shape& tool, int expected, double volume) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  if (!operation.IsDone() || operation.HasErrors()) {
    std::printf("  %s: no result\n", what);
    return;
  }
  const TopoDS_Shape result = operation.Shape();
  const int          solids = port::count_of(result, TopAbs_SOLID);
  const double       held   = port::volume_of(result);
  std::printf("  %s: %d solids, volume %.5f of %.5f, tolerance %.2e\n", what, solids, held, volume,
              port::max_tolerance(result));
  CHECK(port::valid(result));
  CHECK(solids == expected);
  CHECK(std::abs(held - volume) <= kVolumeOff);
}

// Joined in both orders to `joined` solids, and each cut from the other. What
// dips into the other body is under 1e-9 mm3.
void check_joined_and_cut(const TopoDS_Shape& body, const TopoDS_Shape& base, int joined) {
  const double     of_body = port::volume_of(body);
  const double     of_base = port::volume_of(base);
  BRepAlgoAPI_Fuse onto_base, onto_body;
  check_solids("base first", onto_base, base, body, joined, of_body + of_base);
  check_solids("body first", onto_body, body, base, joined, of_body + of_base);
  BRepAlgoAPI_Cut base_from_body, body_from_base;
  check_solids("base cut from it", base_from_body, body, base, 1, of_body);
  check_solids("cut from the base", body_from_base, base, body, 1, of_base);
}

void test_ring_and_plate_make_one_solid() {
  for (const double run : {3.0, 5.0, 8.0, 10.0, 12.0}) {
    std::printf("ring at 1/%.0f\n", run);
    check_joined_and_cut(full_ring(kDepth, run), plate(), 1);
  }
}

// The rim on the plate's top itself has no circle beside it: the two touch
// along it and stay two solids.
void test_rim_on_the_plate_stays_two_solids() {
  std::printf("ring at 1/10, on the plate\n");
  check_joined_and_cut(full_ring(0.0, 10.0), plate(), 2);
}

void test_rim_dips_into_a_tilted_plate_and_a_cone() {
  gp_Trsf tilt;
  tilt.SetRotation(gp_Ax1(gp::Origin(), gp_Dir(1.0, 2.0, 0.0)), kPi / 6.0);
  std::printf("ring at 1/5, both tilted\n");
  check_joined_and_cut(BRepBuilderAPI_Transform(full_ring(kDepth, 5.0), tilt).Shape(),
                       BRepBuilderAPI_Transform(plate(), tilt).Shape(), 1);

  // A cone's side in place of the flat top, falling at 1/4 through the rim
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, -3.0));
  outline.Add(gp_Pnt(6.0, 0.0, -3.0));
  outline.Add(gp_Pnt(6.0, 0.0, -0.75));
  outline.Add(gp_Pnt(0.0, 0.0, 0.75));
  outline.Close();
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape hill = BRepPrimAPI_MakeRevol(face, gp::OZ()).Shape();
  std::printf("ring at 1/8 on a cone\n");
  check_joined_and_cut(ring(kDepth, 8.0, 0.7, 2.0 * kPi), hill, 1);
}

// Half a ring on half a plate, their ends in one plane: open arcs between two
// vertices each.
void test_half_ring_and_plate_make_one_solid() {
  const TopoDS_Shape half = BRepPrimAPI_MakeBox(gp_Pnt(-6.0, 0.0, -1.0), 12.0, 6.0, 1.0).Shape();
  std::printf("half ring at 1/8\n");
  check_joined_and_cut(ring(kDepth, 8.0, 0.5, kPi), half, 1);
}

// The spline plate of p4923, not chamfered: 1 mm thick, its side one face with
// the seam at (500, 0).
TopoDS_Shape spline_plate() {
  const double knots[]    = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                             0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double poles[][2] = {{500, 0},
                             {497.57717286550189, 24.408742026855318},
                             {271.28641300038203, 141.15679919328019},
                             {0, 52.830877387892812},
                             {-271.28641300038191, 141.15679919328022},
                             {-576.99031436478583, -16.562130973217403},
                             {-236.44921176585279, -84.621695498091256},
                             {0, -126.35390207682782},
                             {236.44921176585305, -84.621695498091242},
                             {503.1096088675597, -31.327716109804115},
                             {500, 0}};
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int>    m(1, 9);
  for (int i = 1; i <= 9; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> p(1, 11);
  for (int i = 1; i <= 11; ++i) {
    p(i) = gp_Pnt(poles[i - 1][0], poles[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(p, k, m, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// A notch (a cylinder of 0.24 from z = 0.5 up) that ends 1.8e-5 and 9.8e-5 mm
// along the plate's outline from its seam, and what a box round it has of the
// plate from z = 0.55: the vertex where the box's bottom crosses the strip
// between them grows with the box, to 0.007 mm at 2.3. The volumes are
// integrated from the outline and the notch's circle, without a boolean.
void test_notch_a_sliver_from_the_seam_in_a_box() {
  const double       x = 499.97443718225014, y = 0.23873292279060757;
  const double       places[][2] = {{499.97444631152314, 0.2386534453952397}, {x, y}};
  const double       boxes[][2]  = {{1.0, 0.183197}, {2.0, 0.849666}, {2.3, 1.134843}};
  const TopoDS_Shape whole       = spline_plate();
  for (const auto& place : places) {
    const gp_Ax2       axis(gp_Pnt(place[0], place[1], 0.5), gp::DZ());
    const TopoDS_Shape notched = BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeCylinder(axis, 0.24, 0.5).Shape()).Shape();
    CHECK(port::valid(notched));
    for (const auto& box : boxes) {
      const double       half = 0.5 * box[0];
      const TopoDS_Shape around =
          BRepPrimAPI_MakeBox(gp_Pnt(x - half, y - half, 0.55), box[0], box[0], 1.0).Shape();
      const TopoDS_Shape part   = BRepAlgoAPI_Common(notched, around).Shape();
      const int          solids = port::count_of(part, TopAbs_SOLID);
      const double       held   = solids == 0 ? 0.0 : port::volume_of(part);
      std::printf("notch at y = %.6f, box %.1f: %d solids, volume %.6f of %.6f\n", place[1], box[0], solids, held,
                  box[1]);
      CHECK(solids == 1);
      CHECK(port::valid(part));
      CHECK(std::abs(held - box[1]) <= 1.0e-5);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7528", test_ring_and_plate_make_one_solid);
MITCAD_PORT_TEST("7528", test_rim_on_the_plate_stays_two_solids);
MITCAD_PORT_TEST("7528", test_rim_dips_into_a_tilted_plate_and_a_cone);
MITCAD_PORT_TEST("7528", test_half_ring_and_plate_make_one_solid);
MITCAD_PORT_TEST("7528", test_notch_a_sliver_from_the_seam_in_a_box);
