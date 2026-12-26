// SPDX-License-Identifier: MIT
// Port patch 3171: the exact intersection of a curve with a quadric finds two
// roots hidden next to an end of the curve's range, and the draft of a spline
// plate's side places a notch's vertices beside the side's seam (mitcad#3171).
//
// The plate of port patch 2979's test: 1 mm thick, its outline the clamped
// cubic B-spline MitCad's sketch solver makes of a closed fitted spline
// through (500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0),
// (-329, -65.7), (0, -110), (329, -65.7) (chord length parameters over
// [0, 1], closing at (500, 0)), extruded along +Z, so its side is one face
// whose seam is the line through (500, 0).
//
// - The outline at the top against the cylinder of a notch 0.48 across
//   centred on it, its side 0.0001 mm clear of the closing point: the curve
//   crosses the cylinder 0.0001 mm and 0.48 mm from its start, both before
//   its second root-search sample. IntCurveSurface_HInter found neither
//   (math_FunctionAllRoots looks between samples for two roots only around
//   an inner sample); with the patch it finds both, on the cylinder. The
//   same at the curve's end (a notch on the other side of the closing
//   point).
// - The notch cut into the plate (0.0001 and 0.00001 mm clear) and the side
//   drafted 3 degrees about z = 0, in and out: the draft places the notch's
//   vertices where the side's new sections (closed B-splines from the seam)
//   cross the notch's cylinder. It found no crossing, put the vertex at the
//   section's nearest point to the cylinder, next to the seam, and the body
//   was invalid (a self-intersecting wire). With the patch each body is one
//   valid solid of five faces and the notch's wall vertices lie on its
//   cylinder.
// - The notch on the other side of the closing point, the side drafted
//   inward: the side's seam, tilted with its draft, runs into the notch
//   (0.2374 mm from its axis at the notch's floor, inside its radius 0.24),
//   so no draft keeps the body's topology. The draft gives no valid body,
//   without a failure: not done before port patch 4499 (the notch's edge
//   took an intersection line below the notch's floor), an invalid body
//   since (the edge takes the line passing nearest its vertex, and the
//   draft goes on to a seam crossing the notch). MitCad's Draft refuses
//   both alike (faceops.cpp, check_result).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <IntCurveSurface_HInter.hxx>
#include <IntCurveSurface_IntersectionPoint.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate's outline at height z (the poles and knots of p2979's test).
occ::handle<Geom_BSplineCurve> outline_at(double z) {
  const double knots[9] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                           0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double xy[11][2] = {{500, 2.6175130485686526e-17},
                            {497.57717286550189, 24.408742026855318},
                            {271.28641300038203, 141.15679919328019},
                            {-2.0187205634984714e-14, 52.830877387892812},
                            {-271.28641300038191, 141.15679919328022},
                            {-576.99031436478583, -16.562130973217403},
                            {-236.44921176585279, -84.621695498091256},
                            {-1.7661388911768267e-13, -126.35390207682782},
                            {236.44921176585305, -84.621695498091242},
                            {503.1096088675597, -31.327716109804115},
                            {500, 2.6175130485686526e-17}};
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int>    m(1, 9);
  for (int i = 1; i <= 9; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 1; i <= 11; ++i) {
    poles(i) = gp_Pnt(xy[i - 1][0], xy[i - 1][1], z);
  }
  return new Geom_BSplineCurve(poles, k, m, 3);
}

TopoDS_Shape plate() {
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(outline_at(0.0)).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// A notch's centre: on the outline, its side 0.0001 mm clear of the closing
// point (the stress items' centre); 0.00001 mm clear; on the other side.
constexpr double kClear4X = 499.97443718225014;
constexpr double kClear4Y = 0.23873292279060757;
constexpr double kClear5X = 499.974446;
constexpr double kClear5Y = 0.238653;
constexpr double kOtherX  = 499.97;
constexpr double kOtherY  = -0.24;
constexpr double kRadius  = 0.24;

// The crossings of the outline at the top with the notch's cylinder.
std::vector<IntCurveSurface_IntersectionPoint> crossings(double cx, double cy) {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(cx, cy, 0.0), gp::DZ()), kRadius);
  IntCurveSurface_HInter intersection;
  intersection.Perform(new GeomAdaptor_Curve(outline_at(1.0)), new GeomAdaptor_Surface(cylinder));
  std::vector<IntCurveSurface_IntersectionPoint> points;
  CHECK(intersection.IsDone());
  if (!intersection.IsDone()) {
    return points;
  }
  for (int i = 1; i <= intersection.NbPoints(); ++i) {
    points.push_back(intersection.Point(i));
  }
  return points;
}

void check_crossings(const char* what, double cx, double cy, double near) {
  const std::vector<IntCurveSurface_IntersectionPoint> points = crossings(cx, cy);
  std::printf("%s: %d crossings\n", what, static_cast<int>(points.size()));
  CHECK(points.size() == 2);
  for (const IntCurveSurface_IntersectionPoint& p : points) {
    const gp_Pnt q = p.Pnt();
    CHECK(std::abs(std::hypot(q.X() - cx, q.Y() - cy) - kRadius) < 1e-6);
    // Both within half a millimetre of the closing point, along the curve
    // near its start (near 0) or its end (near 1).
    CHECK(std::abs(p.W() - near) < 5e-4);
  }
}

void test_crossings_next_to_the_curve_start_and_end() {
  check_crossings("notch 0.0001 clear, next to the start", kClear4X, kClear4Y, 0.0);
  check_crossings("notch 0.00001 clear, next to the start", kClear5X, kClear5Y, 0.0);
  check_crossings("notch on the other side, next to the end", kOtherX, kOtherY, 1.0);
}

// The boolean as MitCad runs it (geometry/src/boolean.cpp).
TopoDS_Shape cut(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut                op;
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  op.SetArguments(objects);
  op.SetTools(tools);
  op.SetNonDestructive(true);
  op.SetRunParallel(true);
  op.SetCheckInverted(false);
  op.Build();
  if (!op.IsDone() || op.HasErrors()) {
    return TopoDS_Shape();
  }
  op.SimplifyResult();
  return op.Shape();
}

TopoDS_Face face_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == type) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The plate with a notch 0.5 deep at (cx, cy), its side drafted `degrees`
// about z = 0 (positive: narrowing towards the top). Null where the draft
// is not done; `failed` where OCCT raised a failure.
TopoDS_Shape drafted_notch(double cx, double cy, double degrees, bool& failed) {
  failed = false;
  const TopoDS_Shape notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(cx, cy, 0.5), gp::DZ()), kRadius, 0.5).Shape();
  const TopoDS_Shape body = cut(plate(), notch);
  CHECK(port::valid(body));
  const TopoDS_Face side = face_of(body, GeomAbs_SurfaceOfExtrusion);
  CHECK(!side.IsNull());
  if (!port::valid(body) || side.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffsetAPI_DraftAngle draft(body);
  draft.Add(side, gp::DZ(), degrees * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
  CHECK(draft.AddDone());
  try {
    OCC_CATCH_SIGNALS
    draft.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "draft: %s\n", failure.what());
    failed = true;
    return TopoDS_Shape();
  }
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

void check_drafted(const char* what, double cx, double cy, double degrees) {
  bool               failed = false;
  const TopoDS_Shape result = drafted_notch(cx, cy, degrees, failed);
  const bool         valid  = port::valid(result);
  std::printf("%s: valid %d\n", what, valid ? 1 : 0);
  CHECK(!failed);
  CHECK(valid);
  if (!valid) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 5);
  // The notch's wall: its vertices on the cylinder.
  const TopoDS_Face wall = face_of(result, GeomAbs_Cylinder);
  CHECK(!wall.IsNull());
  if (wall.IsNull()) {
    return;
  }
  double worst = 0.0;
  for (TopExp_Explorer v(wall, TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    worst          = std::max(worst, std::abs(std::hypot(p.X() - cx, p.Y() - cy) - kRadius));
  }
  std::printf("%s: wall vertices off the cylinder by %g mm at most\n", what, worst);
  CHECK(worst < 1e-6);
}

void test_draft_beside_the_seam() {
  check_drafted("notch 0.0001 clear, drafted in", kClear4X, kClear4Y, 3.0);
  check_drafted("notch 0.0001 clear, drafted out", kClear4X, kClear4Y, -3.0);
  check_drafted("notch 0.00001 clear, drafted in", kClear5X, kClear5Y, 3.0);
  check_drafted("notch 0.36 clear, drafted in", 499.955, 0.6, 3.0);
}

void test_draft_seam_into_the_notch_refused() {
  bool               failed = false;
  const TopoDS_Shape result = drafted_notch(kOtherX, kOtherY, 3.0, failed);
  CHECK(!failed);
  CHECK(result.IsNull() || !port::valid(result));
}

} // namespace

MITCAD_PORT_TEST("3171", test_crossings_next_to_the_curve_start_and_end);
MITCAD_PORT_TEST("3171", test_draft_beside_the_seam);
MITCAD_PORT_TEST("3171", test_draft_seam_into_the_notch_refused);
