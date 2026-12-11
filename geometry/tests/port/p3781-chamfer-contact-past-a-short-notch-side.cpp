// SPDX-License-Identifier: MIT
// Port patch 3781: a straight edge a corner cut at a point on its line past
// one of its vertices meets the prolongation another corner made from that
// vertex (mitcad#3781).
//
// The stress corpus' body: MitCad's closed fitted-spline outline (the
// solver's clamped cubic through eight points, closing at +X) extruded,
// the top's rim rounded, a square notch centred on the outline at +Y,
// whose sides on the top are much shorter than the bevel is wide (0.32
// against 3.2; at the small size 0.027 against 0.24). The rim's two pieces
// and the notch's back (not its sides) are chamfered across the top and
// half that down, as MitCad's chamfer calls the kernel (SetTangentEdges,
// StopChainsAtTurns of the given edges). The rim's bevel, cut by the
// notch's wall at the side's outer vertex, reaches the top past the whole
// side; the back's bevel prolongs the side past its inner vertex to its own
// contact. The side was cut outside its range and kept: self-intersecting
// wires, an invalid shape. Now one valid solid: the side gone, the top's
// edge on the wall's plane running from the back's contact (the back less
// the bevel's width) to the rim's, and the wall grown over the step between
// the two bevels. (The rim alone, whose end would need a new face on the
// wall's plane, the kernel does not build: not tested. At the small size
// the rim's end on the +x side lies 0.0085 off the wall's plane and the
// patch leaves it: printed, not checked; port patch 4140 fixes it.)
//
// (No volume check: the volume integration on these spline faces wanders
// by more than the bevels' differences.)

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
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// One of the items: its outline (knots at the chord-length parameters,
// poles as MitCad's sketch solver fits them), sizes and the bevel.
struct Item {
  std::vector<double>                knots;
  std::vector<std::array<double, 2>> poles;
  double                             height;
  double                             round;
  double                             half; // the notch's half width
  double                             back; // the notch's back
  double                             depth;
  double                             across;
  double                             down;
};

// Through (30, 0), (22.7, 15.1), (0, 18), (-22.7, 15.1), (-30, 0),
// (-19.7, -13.1), (0, -22), (19.7, -13.1).
Item large() {
  return {{0.0, 0.10759842079629647, 0.2544106787733473, 0.40122293675039805, 0.5088213575466946, 0.6157290538094816,
           0.7544106787733472, 0.8930923037372128, 1.0},
          {{{30.000000000000025, -9.277435738162057e-15}},
           {{30.673825483413093, 5.320643531232394}},
           {{22.554214021979668, 20.709000754443093}},
           {{1.3656998076412947e-14, 16.436722390982474}},
           {{-22.554214021979668, 20.709000754443085}},
           {{-34.08582438250059, -1.14580602164941}},
           {{-18.476652543115176, -14.737437284647541}},
           {{2.9460826625898633e-15, -26.10109036393134}},
           {{18.476652543115186, -14.73743728464752}},
           {{29.330500117178993, -5.286487834579238}},
           {{30.0, 0.0}}},
          25.0,
          1.6,
          1.9,
          16.1,
          12.5,
          3.2,
          1.6};
}

// Through (2, 0), (1.51, 1.14), (0, 1.35), (-1.51, 1.14), (-2, 0),
// (-1.31, -0.986), (0, -1.65), (1.31, -0.986).
Item small() {
  return {{0.0, 0.11410077562847813, 0.2542876298052958, 0.3944744839821135, 0.5085752596105916, 0.6192374360402839,
           0.7542876298052958, 0.8893378235703078, 1.0},
          {{{1.9999999999999998, -2.5444833448318456e-16}},
           {{2.0521531162105906, 0.4045854068236034}},
           {{1.565106477859757, 1.506312177822932}},
           {{1.076425382644953e-17, 1.2638262742261486}},
           {{-1.5651064778597579, 1.5063121778229318}},
           {{-2.26410853482036, -0.07486961976575378}},
           {{-1.2717438820322493, -1.076168226146283}},
           {{4.570211577316631e-16, -1.965393531819568}},
           {{1.2717438820322473, -1.0761682261462835}},
           {{1.9494185967127327, -0.39239261454781904}},
           {{2.0, 0.0}}},
          2.0,
          0.12,
          0.145,
          1.205,
          1.0,
          0.24,
          0.12};
}

TopoDS_Face top_of(const TopoDS_Shape& shape, double height) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - height) < 1e-9) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

TopoDS_Shape notched(const Item& item) {
  const int                  nk = static_cast<int>(item.knots.size());
  const int                  np = static_cast<int>(item.poles.size());
  NCollection_Array1<double> knots(1, nk);
  NCollection_Array1<int>    mults(1, nk);
  NCollection_Array1<gp_Pnt> poles(1, np);
  for (int i = 0; i < nk; ++i) {
    knots(i + 1) = item.knots[static_cast<std::size_t>(i)];
    mults(i + 1) = (i == 0 || i == nk - 1) ? 4 : 1;
  }
  for (int i = 0; i < np; ++i) {
    const std::array<double, 2>& p = item.poles[static_cast<std::size_t>(i)];
    poles(i + 1)                   = gp_Pnt(p[0], p[1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve)).Wire());
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, item.height)).Shape();
  const double       h     = item.height;
  const TopoDS_Shape rounded =
    port::rounded(prism, port::edges_where(prism, [h](const gp_Pnt& m) { return std::abs(m.Z() - h) < 1e-9; }),
                  item.round);
  if (rounded.IsNull()) {
    return rounded;
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-item.half, item.back, item.height - item.depth),
                                                 2.0 * item.half, 2.0 * item.half, item.depth)
                               .Shape();
  return BRepAlgoAPI_Cut(rounded, notch).Shape();
}

// The top's rim pieces and, with `back`, the notch's back; not its sides.
std::vector<TopoDS_Edge> picked(const Item& item, const TopoDS_Face& top, bool back) {
  return port::edges_where(top, [&item, back](const gp_Pnt& m) {
    const bool on_back = std::abs(m.Y() - item.back) < 1e-9 && std::abs(m.X()) < item.half;
    const bool on_side = std::abs(std::abs(m.X()) - item.half) < 1e-9;
    return on_back ? back : !on_side;
  });
}

// As MitCad's chamfer: the contours stop where their edges turn.
TopoDS_Shape bevelled(const Item& item, const TopoDS_Shape& body, const TopoDS_Face& top,
                      const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(item.across, item.down, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

// `strict`: the top's edge on each wall's plane checked too.
void check_item(const Item& item, const char* name, bool strict) {
  const TopoDS_Shape body = notched(item);
  CHECK(!body.IsNull() && port::valid(body));
  const TopoDS_Face top = body.IsNull() ? TopoDS_Face() : top_of(body, item.height);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  CHECK(picked(item, top, false).size() == 2);
  CHECK(picked(item, top, true).size() == 3);
  const TopoDS_Shape result = bevelled(item, body, top, picked(item, top, true));
  CHECK(!result.IsNull() && port::valid(result));
  if (result.IsNull()) {
    std::fprintf(stderr, "%s: rim and back not built\n", name);
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // On each wall's plane the top's edge from the back's contact to the
  // rim's, inside the bevel's width; the side's own vertices gone.
  const double contact = item.back - item.across;
  for (const double sign : {1.0, -1.0}) {
    const double x = sign * item.half;
    // The back's contact meets the wall's plane at a vertex.
    bool at_contact = false;
    for (TopExp_Explorer it(result, TopAbs_VERTEX); it.More(); it.Next()) {
      at_contact = at_contact || BRep_Tool::Pnt(TopoDS::Vertex(it.Current()))
                                     .IsEqual(gp_Pnt(x, contact, item.height), 1e-5);
    }
    CHECK(at_contact);
    for (TopExp_Explorer it(result, TopAbs_VERTEX); it.More(); it.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
      CHECK(!(std::abs(p.X() - x) < 1e-6 && std::abs(p.Z() - item.height) < 1e-6 && p.Y() > item.back - 1e-6));
    }
    if (!strict) {
      continue;
    }
    // (Each edge once: an explorer meets it on both of its faces.)
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(result, TopAbs_EDGE, edges);
    int found = 0;
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      const gp_Pnt       a    = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
      const gp_Pnt       b    = BRep_Tool::Pnt(TopExp::LastVertex(edge));
      if (std::abs(a.X() - x) > 1e-6 || std::abs(b.X() - x) > 1e-6 || std::abs(a.Z() - item.height) > 1e-6 ||
          std::abs(b.Z() - item.height) > 1e-6) {
        continue;
      }
      ++found;
      const double low = std::min(a.Y(), b.Y()), high = std::max(a.Y(), b.Y());
      std::fprintf(stderr, "%s: the top's edge at x = %g from y = %.6f to %.6f\n", name, x, low, high);
      CHECK(std::abs(low - contact) < 1e-5);
      CHECK(high > contact + 1e-4 && high < item.back);
    }
    CHECK(found == 1);
  }
}

void test_rim_and_back_past_the_short_sides() {
  check_item(large(), "large", true);
}

// At the small size the rim's end section on the +x side ends 0.0085 off
// the wall's plane: the patch leaves it (not on the side's line), and the
// chamfer stays invalid there. Printed only: port patch 4140, later in the
// chain, puts that end on the line (its test checks the small size).
void test_small_size_not_met() {
  const Item         item = small();
  const TopoDS_Shape body = notched(item);
  CHECK(!body.IsNull() && port::valid(body));
  const TopoDS_Face top = body.IsNull() ? TopoDS_Face() : top_of(body, item.height);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const TopoDS_Shape result = bevelled(item, body, top, picked(item, top, true));
  std::fprintf(stderr, "small: %s\n", result.IsNull() ? "not built" : port::valid(result) ? "valid" : "invalid");
}

MITCAD_PORT_TEST("3781", test_rim_and_back_past_the_short_sides);
MITCAD_PORT_TEST("3781", test_small_size_not_met);

} // namespace
