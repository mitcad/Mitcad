// SPDX-License-Identifier: MIT
// Port patch 6082 (mitcad#6082): the guide of a contour whose first edge
// is shorter than the approximation's tolerance. Three tubes of radius
// 19.5, each 60 degrees from the others, end at one node and are cut by a
// plane 5.828 past it: the cut's three outer rims are arcs of ellipses
// 40.327 long, which meet in three points. In the reported body such a rim
// starts with an edge 1e-6 long; here a vertex on each rim, 1e-6 or 5e-5
// from its start or from both its ends (1e-6 also from its end alone),
// splits such an edge off.
//
// Before the patch the guide of a rim that starts so was the chord between
// the rim's ends, and the fillet of the three rims at the kernel's default
// tolerances failed ("Geom_BSplineSurface: Weights values too small") after
// seconds in the approximation: here with 1.5 for the edge at the start,
// with 1 for the edges at both ends. Now every split gives the rims' rounding
// without one.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <NCollection_List.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi  = 3.14159265358979323846;
constexpr double kCut = -5.828; // the plane's height, the node at 0
constexpr double kRim = 40.3274; // the length of an outer rim

double length_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return GCPnts_AbscissaPoint::Length(curve, curve.FirstParameter(), curve.LastParameter());
}

// The three tubes from the node up, cut by the plane below it.
TopoDS_Shape node() {
  const double c = std::sqrt(2.0 / 3.0), s = std::sqrt(1.0 / 3.0);
  TopoDS_Shape body;
  for (int k = 0; k < 3; ++k) {
    const double f = 2.0 * kPi * k / 3.0;
    const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(s * std::cos(f), s * std::sin(f), c),
                      gp_Dir(-std::sin(f), std::cos(f), 0));
    const TopoDS_Shape tube = BRepPrimAPI_MakeCylinder(axes, 19.5, 50.0).Shape();
    if (body.IsNull()) {
      body = tube;
      continue;
    }
    BRepAlgoAPI_Fuse fuse(body, tube);
    body = fuse.Shape();
  }
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-200, -200, kCut - 200), gp_Pnt(200, 200, kCut)).Shape();
  return BRepAlgoAPI_Cut(body, below).Shape();
}

// The edges of the cut plane with the outer rims' length, the slivers left out.
std::vector<TopoDS_Edge> outer_rims(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> rims;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [](const gp_Pnt& m) { return std::abs(m.Z() - kCut) < 1e-6; })) {
    if (std::abs(length_of(edge) - kRim) < 0.01) {
      rims.push_back(edge);
    }
  }
  return rims;
}

// The body with a vertex on each outer rim `sliver` from its curve's start,
// its end, or both.
TopoDS_Shape split(const TopoDS_Shape& body, bool at_start, bool at_end, double sliver) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body);
  for (const TopoDS_Edge& edge : outer_rims(body)) {
    const BRepAdaptor_Curve curve(edge);
    for (const bool last : {false, true}) {
      if (last ? !at_end : !at_start) {
        continue;
      }
      const double from = last ? curve.LastParameter() : curve.FirstParameter();
      gp_Pnt       p;
      gp_Vec       d;
      curve.D1(from, p, d);
      const double step = sliver / d.Magnitude();
      arguments.Append(BRepBuilderAPI_MakeVertex(curve.Value(last ? from - step : from + step)).Vertex());
    }
  }
  BRepAlgoAPI_BuilderAlgo parts;
  parts.SetArguments(arguments);
  parts.Build();
  TopExp_Explorer solid(parts.Shape(), TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

void test_rims_starting_with_an_edge_shorter_than_the_tolerance() {
  const TopoDS_Shape body = node();
  CHECK(port::valid(body));
  CHECK(outer_rims(body).size() == 3);
  struct Split {
    const char* name;
    bool        at_start, at_end;
    double      sliver;
  };
  const Split splits[] = {
    {"no split", false, false, 0.0},     {"1e-6 at the start", true, false, 1e-6},
    {"5e-5 at the start", true, false, 5e-5}, {"1e-6 at the end", false, true, 1e-6},
    {"1e-6 at both ends", true, true, 1e-6},
    {"5e-5 at both ends", true, true, 5e-5}};
  const double radii[2]   = {1.0, 1.5};
  const double removed[2] = {6.9966, 15.7881};
  for (const Split& s : splits) {
    std::printf("  %s\n", s.name);
    const TopoDS_Shape cut = s.sliver > 0.0 ? split(body, s.at_start, s.at_end, s.sliver) : body;
    CHECK(port::valid(cut));
    if (!port::valid(cut)) {
      continue;
    }
    const std::vector<TopoDS_Edge> rims = outer_rims(cut);
    CHECK(rims.size() == 3);
    const int slivers = 3 * ((s.at_start ? 1 : 0) + (s.at_end ? 1 : 0));
    CHECK(port::count_of(cut, TopAbs_EDGE) == port::count_of(body, TopAbs_EDGE) + slivers);
    for (int i = 0; i < 2; ++i) {
      // (At the kernel's default tolerances, 1e-4 in space.)
      const TopoDS_Shape rounded = port::rounded(cut, rims, radii[i]);
      CHECK(port::valid(rounded));
      if (port::valid(rounded)) {
        CHECK(port::count_of(rounded, TopAbs_SOLID) == 1);
        CHECK_NEAR_TOL(port::volume_of(cut) - port::volume_of(rounded), removed[i], 1e-3);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6082", test_rims_starting_with_an_edge_shorter_than_the_tolerance);
