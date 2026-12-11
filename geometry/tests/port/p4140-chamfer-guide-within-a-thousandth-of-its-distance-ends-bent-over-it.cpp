// SPDX-License-Identifier: MIT
// Port patch 4140: the C2 approximation of a chamfer's guide edge that is
// not C2 strays from the edge by a thousandth of the chamfer's smallest
// distance at most (mitcad#3916, taken out again and replaced with
// mitcad#4140, whose bend of the guide's ends, over three fifths of the
// chamfer's distance since mitcad#4216, keeps a thin plate's chamfer
// building with that tighter guide and its ends where the file has them).
//
// The stress corpus' small items: MitCad's closed fitted-spline outline
// (the solver's clamped cubic through eight points, closing at +X)
// extruded 2, the top's rim rounded 0.12, a 0.29 square notch 1 deep
// centred on the outline at +Y (its sides on the top 0.027 long). The
// rim's two pieces and the notch's back (not its sides) are chamfered 0.24
// across the top and 0.12 down, as MitCad's chamfer calls the kernel
// (SetTangentEdges, StopChainsAtTurns of the given edges). The rim's
// tangent edges are not C2; their guide was a C2 approximation within an
// absolute 1e-3, which waved the chamfer's contacts so that the piece from
// the outline's closing point to the notch was approximated within 0.0053
// instead of 1e-4. The corner at the +x wall then took the side's point
// for the stripe's end (0.0085 apart, within that piece's tolerances), the
// side was cut off its line and the shape was invalid. Now one valid solid
// with the top's edge on each wall's plane from the back's contact (the
// back less 0.24) to the rim's, as at fifteen times the size (port patch
// 3781's test), also moved 10000 along X and turned 17 degrees about X and
// 31 about Z (the corpus' other placements).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 2.0;
constexpr double kRound  = 0.12;
constexpr double kHalf   = 0.145; // the notch's half width
constexpr double kBack   = 1.205; // the notch's back
constexpr double kDepth  = 1.0;
constexpr double kAcross = 0.24;
constexpr double kDown   = 0.12;

// The outline through (2, 0), (1.51, 1.14), (0, 1.35), (-1.51, 1.14),
// (-2, 0), (-1.31, -0.986), (0, -1.65), (1.31, -0.986): knots at the
// chord-length parameters, poles as MitCad's sketch solver fits them.
TopoDS_Shape notched() {
  const std::vector<double> knot_values = {0.0,
                                           0.11410077562847813,
                                           0.2542876298052958,
                                           0.3944744839821135,
                                           0.5085752596105916,
                                           0.6192374360402839,
                                           0.7542876298052958,
                                           0.8893378235703078,
                                           1.0};
  const std::vector<std::array<double, 2>> pole_values = {{{1.9999999999999998, -2.5444833448318456e-16}},
                                                          {{2.0521531162105906, 0.4045854068236034}},
                                                          {{1.565106477859757, 1.506312177822932}},
                                                          {{1.076425382644953e-17, 1.2638262742261486}},
                                                          {{-1.5651064778597579, 1.5063121778229318}},
                                                          {{-2.26410853482036, -0.07486961976575378}},
                                                          {{-1.2717438820322493, -1.076168226146283}},
                                                          {{4.570211577316631e-16, -1.965393531819568}},
                                                          {{1.2717438820322473, -1.0761682261462835}},
                                                          {{1.9494185967127327, -0.39239261454781904}},
                                                          {{2.0, 0.0}}};
  const int                  nk = static_cast<int>(knot_values.size());
  const int                  np = static_cast<int>(pole_values.size());
  NCollection_Array1<double> knots(1, nk);
  NCollection_Array1<int>    mults(1, nk);
  NCollection_Array1<gp_Pnt> poles(1, np);
  for (int i = 0; i < nk; ++i) {
    knots(i + 1) = knot_values[static_cast<std::size_t>(i)];
    mults(i + 1) = (i == 0 || i == nk - 1) ? 4 : 1;
  }
  for (int i = 0; i < np; ++i) {
    const std::array<double, 2>& p = pole_values[static_cast<std::size_t>(i)];
    poles(i + 1)                   = gp_Pnt(p[0], p[1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve)).Wire());
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
  const TopoDS_Shape rounded =
    port::rounded(prism, port::edges_where(prism, [](const gp_Pnt& m) { return std::abs(m.Z() - kHeight) < 1e-9; }),
                  kRound);
  if (rounded.IsNull()) {
    return rounded;
  }
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, kBack, kHeight - kDepth), 2.0 * kHalf, 2.0 * kHalf, kDepth).Shape();
  return BRepAlgoAPI_Cut(rounded, notch).Shape();
}

TopoDS_Face top_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - kHeight) < 1e-9) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The top's rim pieces and the notch's back; not its sides.
std::vector<TopoDS_Edge> picked(const TopoDS_Face& top) {
  return port::edges_where(top, [](const gp_Pnt& m) { return std::abs(std::abs(m.X()) - kHalf) >= 1e-9; });
}

// The sub-shape of `moved` (the body placed elsewhere) that is `shape` of
// the body; null where there is none.
TopoDS_Shape counterpart(const TopoDS_Shape& moved, const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(moved, shape.ShapeType()); it.More(); it.Next()) {
    if (it.Current().IsPartner(shape)) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

// As MitCad's chamfer: the contours stop where their edges turn.
TopoDS_Shape bevelled(const TopoDS_Shape& body, const TopoDS_Face& top, const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kAcross, kDown, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

void test_small_rim_and_back_past_the_short_sides() {
  const TopoDS_Shape body = notched();
  CHECK(!body.IsNull() && port::valid(body));
  const TopoDS_Face top = body.IsNull() ? TopoDS_Face() : top_of(body);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = picked(top);
  CHECK(edges.size() == 3);
  const TopoDS_Shape result = bevelled(body, top, edges);
  CHECK(!result.IsNull() && port::valid(result));
  if (result.IsNull()) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // On each wall's plane the top's edge from the back's contact to the
  // rim's, inside the bevel's width; the side's own vertices gone.
  const double contact = kBack - kAcross;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all_edges;
  TopExp::MapShapes(result, TopAbs_EDGE, all_edges);
  for (const double sign : {1.0, -1.0}) {
    const double x = sign * kHalf;
    for (TopExp_Explorer it(result, TopAbs_VERTEX); it.More(); it.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
      CHECK(!(std::abs(p.X() - x) < 1e-6 && std::abs(p.Z() - kHeight) < 1e-6 && p.Y() > kBack - 1e-6));
    }
    int found = 0;
    for (int i = 1; i <= all_edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(all_edges(i));
      const gp_Pnt       a    = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
      const gp_Pnt       b    = BRep_Tool::Pnt(TopExp::LastVertex(edge));
      if (std::abs(a.X() - x) > 1e-6 || std::abs(b.X() - x) > 1e-6 || std::abs(a.Z() - kHeight) > 1e-6 ||
          std::abs(b.Z() - kHeight) > 1e-6) {
        continue;
      }
      ++found;
      const double low = std::min(a.Y(), b.Y()), high = std::max(a.Y(), b.Y());
      std::fprintf(stderr, "small: the top's edge at x = %g from y = %.6f to %.6f\n", x, low, high);
      CHECK(std::abs(low - contact) < 1e-5);
      CHECK(high > contact + 1e-4 && high < kBack);
    }
    CHECK(found == 1);
  }
}

void test_small_item_moved_and_turned() {
  const TopoDS_Shape body = notched();
  const TopoDS_Face  top  = body.IsNull() ? TopoDS_Face() : top_of(body);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = picked(top);
  constexpr double               kDegree = 3.14159265358979323846 / 180.0;
  gp_Trsf                        moved;
  moved.SetTranslation(gp_Vec(10000.0, 0.0, 0.0));
  gp_Trsf about_x, about_z;
  about_x.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 17.0 * kDegree);
  about_z.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 31.0 * kDegree);
  const gp_Trsf turned = about_z * about_x;
  for (const gp_Trsf& trsf : {moved, turned}) {
    const TopoDS_Shape placed     = body.Moved(TopLoc_Location(trsf));
    const TopoDS_Shape placed_top = counterpart(placed, top);
    CHECK(!placed_top.IsNull());
    std::vector<TopoDS_Edge> placed_edges;
    bool                     all = !placed_top.IsNull();
    for (const TopoDS_Edge& edge : edges) {
      const TopoDS_Shape placed_edge = counterpart(placed, edge);
      CHECK(!placed_edge.IsNull());
      all = all && !placed_edge.IsNull();
      if (!placed_edge.IsNull()) {
        placed_edges.push_back(TopoDS::Edge(placed_edge));
      }
    }
    if (!all) {
      continue;
    }
    const TopoDS_Shape result = bevelled(placed, TopoDS::Face(placed_top), placed_edges);
    CHECK(!result.IsNull() && port::valid(result));
    CHECK(result.IsNull() || port::count_of(result, TopAbs_SOLID) == 1);
  }
}

MITCAD_PORT_TEST("4140", test_small_rim_and_back_past_the_short_sides);
MITCAD_PORT_TEST("4140", test_small_item_moved_and_turned);

} // namespace
