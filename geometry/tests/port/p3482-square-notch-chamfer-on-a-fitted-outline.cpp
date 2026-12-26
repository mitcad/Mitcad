// SPDX-License-Identifier: MIT
// Port patch 3482: where a chamfer's walk back from its spine's start runs
// on past it round a closed outline (the guide's extension retracing the
// outline) and its contact there reaches the spine's own edge, the walk
// keeps the start it had (mitcad#3482).
//
// The body: a closed fitted spline outline (the cubic B-spline MitCad's
// sketch solver makes through eight points, closing at +X) extruded 1000,
// with a square notch 150 wide and 500 deep centred on its edge at +Y (side
// walls 75.97 long); the top's loop chamfered across the top and half that
// down. From 100 across on, the rim's first piece (from the notch's -x
// vertex round to the closing point) was walked back from the vertex over
// the notch and along the guide's extension round to the closing point,
// where its contact on the top crossed the rim. The piece then started
// there, its contact on the top held only the last bevel width before the
// closing point, the corner of the rim's and the -x side wall's bevels
// found no crossing of their contacts on the top, and the chamfer failed.
//
// Each result here is one valid solid and takes about the bevel's triangle
// swept round the rim: its area times the rim's length less 2 pi times the
// triangle's centroid's distance from the rim (Pappus), within what the
// notch's corners change.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi   = 3.14159265358979323846;
constexpr double kTall = 1000.0;

// The volume by Gauss-Kronrod (the bevels' faces are B-splines; the
// adaptive integration of port::volume_of is 2 % off on this prism).
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumePropertiesGK(shape, props, 1e-9);
  return props.Mass();
}

// The solver's closed fitted spline through (1200, 0), (909, 606), (0, 720),
// (-909, 606), (-1200, 0), (-789, -526), (0, -880), (789, -526): a clamped
// cubic B-spline closing at +X.
occ::handle<Geom_BSplineCurve> outline() {
  const double knots[] = {0.0,
                          0.10770871942787719,
                          0.25449118685530497,
                          0.40127365428273276,
                          0.50898237371060995,
                          0.61593529524071577,
                          0.75449118685530492,
                          0.89304707846989417,
                          1.0};
  const double xy[] = {1200.0,
                       0.0,
                       1227.0158415171215,
                       213.8847402199338,
                       904.43657653872606,
                       831.35542109334358,
                       9.0771834493352799e-13,
                       655.7737151078835,
                       -904.43657653872629,
                       831.35542109334381,
                       -1362.5835805842132,
                       -45.614592918633782,
                       -741.43721111663046,
                       -592.51407585705556,
                       4.8148984799212258e-13,
                       -1042.2461859354655,
                       741.43721111663012,
                       -592.51407585705397,
                       1173.1737301009762,
                       -212.38389945344642,
                       1200.0,
                       0.0};
  NCollection_Array1<double> knot_values(1, 9);
  NCollection_Array1<int>    multiplicities(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knot_values(i)    = knots[i - 1];
    multiplicities(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 1; i <= 11; ++i) {
    poles(i) = gp_Pnt(xy[2 * (i - 1)], xy[2 * (i - 1) + 1], 0.0);
  }
  return new Geom_BSplineCurve(poles, knot_values, multiplicities, 3);
}

// The outline extruded, less the notch at +Y.
TopoDS_Shape notched_body() {
  const TopoDS_Edge  edge  = BRepBuilderAPI_MakeEdge(outline());
  const TopoDS_Face  base  = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, kTall)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 501.0).Shape();
  return BRepAlgoAPI_Cut(prism, notch).Shape();
}

TopoDS_Face top_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face             face  = TopoDS::Face(ex.Current());
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face));
    if (!plane.IsNull() && std::abs(plane->Location().Z() - kTall) < 1e-9
        && std::abs(std::abs(plane->Axis().Direction().Z()) - 1.0) < 1e-12) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The top's loop chamfered `across` the top and half that down (MitCad's
// call: BRepFilletAPI_MakeChamfer with its tangent edges); the volume it
// takes, or -1 when it is not one valid solid.
double taken_by_chamfer(double across) {
  const TopoDS_Shape body = notched_body();
  CHECK(port::valid(body));
  const TopoDS_Face top = top_of(body);
  CHECK(!top.IsNull());
  const std::vector<TopoDS_Edge> loop = port::edges_where(top, [](const gp_Pnt&) { return true; });
  CHECK(loop.size() == 5);
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : loop) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(across, 0.5 * across, edge, top);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1) {
    std::printf("chamfered %.1f: not one valid solid\n", across);
    return -1.0;
  }
  const double taken = volume_of(body) - volume_of(result);
  std::printf("chamfered %.1f: took %.3f\n", across, taken);
  return taken;
}

// The bevel's triangle swept along the top's loop (Pappus): its area times
// the path of its centroid, the loop's length (the rim less the notch's
// width, the notch's bottom and its two walls) less 2 pi times the
// centroid's distance from the edge. The notch's two convex and two reflex
// corners shorten and lengthen that path alike.
double swept(double across) {
  const TopoDS_Face top = top_of(notched_body());
  double            length = 0.0;
  for (TopExp_Explorer ex(top, TopAbs_EDGE); ex.More(); ex.Next()) {
    BRepAdaptor_Curve curve(TopoDS::Edge(ex.Current()));
    length += GCPnts_AbscissaPoint::Length(curve);
  }
  const double area = 0.5 * across * (0.5 * across);
  return area * (length - 2.0 * kPi * across / 3.0);
}

void check_chamfer(double across) {
  const double taken = taken_by_chamfer(across);
  CHECK(taken > 0.0);
  // (In the OCCT lab the chamfers of 90 to 128 took 0.03 to 0.04 % more
  // than this: the rim curves beside the notch. A rim piece started at the
  // closing point, or a bevel missing at a corner, is far more.)
  const double expected = swept(across);
  std::printf("chamfered %.1f: swept triangle %.3f\n", across, expected);
  CHECK(std::abs(taken - expected) <= 2e-3 * expected);
}

void test_chamfer_100_over_the_notch() {
  check_chamfer(100.0);
}

// (As before the patch: the last size its fault spared.)
void test_chamfer_90_over_the_notch() {
  check_chamfer(90.0);
}

} // namespace

MITCAD_PORT_TEST("3482", test_chamfer_100_over_the_notch);
MITCAD_PORT_TEST("3482", test_chamfer_90_over_the_notch);
