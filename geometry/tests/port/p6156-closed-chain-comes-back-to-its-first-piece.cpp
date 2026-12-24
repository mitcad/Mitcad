// SPDX-License-Identifier: MIT
// Port patch 6156: a closed tangent chain of roundings ends on its first
// piece (ChFi3d_Builder::PerformSetOfKPart, RemoveSD).
//
// Pockets and a boss whose walls lean and whose corners are rounded: the
// chain round the floor runs along planes, where the rounding is a cylinder,
// and round the corners' slanted cylinders, where it is walked. In the
// reported pocket the walk round each corner reaches the next straight
// piece's first points 0.0026 of its guide before the guide's end, in the
// steep one 0.0013; a walk within 0.001 of that end counts as done. Before
// the patch the walk round the last corner did not know the first straight
// piece as the next one and went on to the guide's end: a strip 0.002 wide, a
// ninth face whose short edges lie within one vertex. The oblong pocket (the
// steep one leaning less, below 0.001), the boss and the chamfer had no strip
// before either and stay as they were.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFloor = 13.0;
constexpr double kTop = 50.0;
constexpr int kChainEdges = 8; // four straight ones and four round corners

// A pocket in a block, or a boss on a plate: a rectangle of half sides hx
// and hy at the level kFloor, its walls leaning by `lean` degrees (a
// pocket's outwards, a boss's inwards), its upright edges rounded with
// `corner`.
struct Shape {
  bool pocket;
  double hx, hy, lean, corner;
};

constexpr Shape kReported{true, 35.0, 35.0, 10.0, 10.0};
constexpr Shape kSteep{true, 45.0, 28.0, 15.0, 12.0};
constexpr Shape kOblong{true, 45.0, 28.0, 5.0, 12.0};
constexpr Shape kBoss{false, 35.0, 25.0, 8.0, 10.0};

// The walls of the rectangle leaning by `angle` about the level kFloor.
TopoDS_Shape leaning(const TopoDS_Shape& solid, const Shape& s, double angle) {
  BRepOffsetAPI_DraftAngle draft(solid);
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const gp_Pnt m = props.CentreOfMass();
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) < 0.5 &&
        std::abs(m.X()) <= s.hx + 1e-6 && std::abs(m.Y()) <= s.hy + 1e-6) {
      draft.Add(face, gp_Dir(0, 0, 1), angle, gp_Pln(gp_Pnt(0, 0, kFloor), gp_Dir(0, 0, 1)));
    }
  }
  draft.Build();
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

TopoDS_Shape unrounded(const Shape& s) {
  const TopoDS_Shape core = BRepPrimAPI_MakeBox(gp_Pnt(-s.hx, -s.hy, kFloor), gp_Pnt(s.hx, s.hy, kTop)).Shape();
  const TopoDS_Shape straight =
      s.pocket ? BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, 0), gp_Pnt(60, 60, kTop)).Shape(), core).Shape()
               : BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, 0), gp_Pnt(60, 60, kFloor)).Shape(), core).Shape();
  // (Both lose material by leaning: the pocket opens, the boss narrows.)
  const double lean = s.lean * test::kPi / 180.0;
  TopoDS_Shape body = leaning(straight, s, lean);
  if (!body.IsNull() && port::volume_of(body) > port::volume_of(straight)) {
    body = leaning(straight, s, -lean);
  }
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return body;
  }
  const double grown = (s.pocket ? 1.0 : -1.0) * 0.5 * (kTop - kFloor) * std::tan(lean);
  const std::vector<TopoDS_Edge> corners = port::edges_where(body, [&](const gp_Pnt& m) {
    return std::abs(m.Z() - 0.5 * (kFloor + kTop)) < 1e-6 && std::abs(std::abs(m.X()) - s.hx - grown) < 1e-6 &&
           std::abs(std::abs(m.Y()) - s.hy - grown) < 1e-6;
  });
  CHECK(corners.size() == 4);
  return port::rounded(body, corners, s.corner);
}

// The chain's edges at the level kFloor (not the plate's own top edges).
std::vector<TopoDS_Edge> chain_edges(const TopoDS_Shape& body, const Shape& s) {
  return port::edges_where(body, [&](const gp_Pnt& m) {
    return std::abs(m.Z() - kFloor) < 1e-6 && std::abs(m.X()) <= s.hx + 1e-6 && std::abs(m.Y()) <= s.hy + 1e-6;
  });
}

// The edges no longer than the tolerance of a vertex at their ends.
int edges_within_their_vertices(const TopoDS_Shape& body) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(body, TopAbs_EDGE, all);
  int within = 0;
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    double tolerance = 0.0;
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
    }
    within += props.Mass() <= tolerance ? 1 : 0;
  }
  return within;
}

enum class Blend { Rounding, Chamfer };

// The chain rounded (or chamfered) with r from each of its edges: a face for
// each edge, no edge within its own vertices, the same volume whichever edge
// comes first. Gives the volume it changes.
double check_chain(const char* what, const Shape& s, double r, Blend blend = Blend::Rounding) {
  const TopoDS_Shape body = unrounded(s);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return 0.0;
  }
  const std::vector<TopoDS_Edge> edges = chain_edges(body, s);
  CHECK(edges.size() == static_cast<std::size_t>(kChainEdges));
  const int faces = port::count_of(body, TopAbs_FACE);
  double first = 0.0;
  for (std::size_t k = 0; k < edges.size(); ++k) {
    const TopoDS_Shape made =
        blend == Blend::Rounding ? port::rounded(body, {edges[k]}, r) : port::chamfered(body, {edges[k]}, r);
    CHECK(port::valid(made));
    if (made.IsNull()) {
      continue;
    }
    const int added = port::count_of(made, TopAbs_FACE) - faces;
    const int within = edges_within_their_vertices(made);
    const double change = port::volume_of(made) - port::volume_of(body);
    std::printf("%s, from edge %zu: %d faces, %d edges within their vertices, volume by %.6f\n", what, k, added, within,
                change);
    CHECK(added == kChainEdges);
    CHECK(within == 0);
    first = k == 0 ? change : first;
    CHECK(std::abs(change - first) <= 1e-3);
  }
  return first;
}

// (The volume of the rounding with the strip and without it: the strip lies
// on the rounding's own surface.)
void test_reported_pockets_floor() {
  CHECK(std::abs(check_chain("the reported pocket", kReported, 5.0) - 891.889) <= 1e-3);
}

void test_steep_pockets_floor() { CHECK(check_chain("a steep pocket", kSteep, 4.0) > 0.0); }

void test_oblong_pockets_floor() { CHECK(check_chain("an oblong pocket", kOblong, 4.0) > 0.0); }

void test_leaning_boss_foot() { CHECK(check_chain("a boss", kBoss, 5.0) > 0.0); }

void test_reported_pockets_floor_chamfered() {
  CHECK(check_chain("the reported pocket chamfered", kReported, 5.0, Blend::Chamfer) > 0.0);
}

// The computation walked twice on one spine: the second walk takes away the
// first one's pieces, also those between the last straight piece and the
// first one, and leaves the straight ones.
void test_chain_simulated_twice() {
  const TopoDS_Shape body = unrounded(kReported);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = chain_edges(body, kReported);
  CHECK(!edges.empty());
  if (edges.empty()) {
    return;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(5.0, edges.front());
  try {
    OCC_CATCH_SIGNALS
    int first = 0;
    for (int k = 0; k < 2; ++k) {
      fillet.Simulate(1);
      const int pieces = fillet.NbSurf(1);
      std::printf("simulated %d: %d pieces\n", k, pieces);
      first = k == 0 ? pieces : first;
      CHECK(pieces >= kChainEdges);
      CHECK(pieces == first);
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "simulated: %s\n", failure.what());
    CHECK(false);
  }
}

// A box with its side in the plane where the chain starts and ends, and the
// same box turned onto the opposite wall: the same volume from both.
void test_box_along_the_chains_start() {
  const TopoDS_Shape body = unrounded(kReported);
  if (body.IsNull()) {
    CHECK(false);
    return;
  }
  const std::vector<TopoDS_Edge> back = port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(m.Z() - kFloor) < 1e-6 && std::abs(m.X()) < 1e-6 && std::abs(m.Y() - kReported.hy) < 1e-6;
  });
  CHECK(back.size() == 1);
  const TopoDS_Shape rounded = port::rounded(body, back, 5.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  gp_Trsf half;
  half.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), test::kPi);
  const double whole = port::volume_of(rounded);
  // The straight edge's ends, exactly and as the ticket gives them.
  for (const double x : {-25.880463, -25.8805, -25.879, 25.880463}) {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x, 20, 10), gp_Pnt(x + 8, 50, 30)).Shape();
    double taken[2] = {-1.0, -1.0};
    for (int k = 0; k < 2; ++k) {
      BRepAlgoAPI_Cut cut(rounded, k == 0 ? box : BRepBuilderAPI_Transform(box, half, true).Shape());
      if (cut.IsDone() && port::count_of(cut.Shape(), TopAbs_SOLID) == 1 && port::valid(cut.Shape())) {
        taken[k] = whole - port::volume_of(cut.Shape());
      }
    }
    std::printf("a box from x = %.6f takes %.6f, on the opposite wall %.6f\n", x, taken[0], taken[1]);
    CHECK(taken[0] > 100.0);
    CHECK(std::abs(taken[0] - taken[1]) <= 1e-3);
  }
}

} // namespace

MITCAD_PORT_TEST("6156", test_reported_pockets_floor);
MITCAD_PORT_TEST("6156", test_steep_pockets_floor);
MITCAD_PORT_TEST("6156", test_oblong_pockets_floor);
MITCAD_PORT_TEST("6156", test_leaning_boss_foot);
MITCAD_PORT_TEST("6156", test_reported_pockets_floor_chamfered);
MITCAD_PORT_TEST("6156", test_chain_simulated_twice);
MITCAD_PORT_TEST("6156", test_box_along_the_chains_start);
