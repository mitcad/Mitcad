// SPDX-License-Identifier: MIT
// The dressups' tangent chains where a face beside an edge has no normal
// at the edge's end (mitcad#5921, MitCad Cloud report #2276): the reporter's
// body had such a face (an earlier rounding that narrows to a point), and
// the rule that sorts the edges at a vertex into chains measured the
// faces' normals there exactly, so its error ("a face has no normal at an
// edge") ended the whole tangent chain query the hover asks and the
// fillet's preview and build with it.
//
// The body: a dome of revolution about +Z cut to a wedge of pi - 0.005
// rad. Its profile in the plane y = 0 is a quadratic arc from (10, 0, 0)
// up to the pole (0, 0, 10) on the axis, level there (not a circle:
// revolved, a circle becomes a sphere, whose normal OCCT finds at its pole
// from the derivatives' rounding), the axis down to the origin and the x
// axis back. On the axis the surface of revolution's derivative along its
// turn is zero, so the dome has no normal at the pole. At the pole meet:
// - A, the dome's edge with the wedge's first side (the profile's arc),
// - B, the dome's edge with the other side, which runs on from A within
//   0.005 rad (a valid continuation),
// - Z, the axis, between the two sides at 0.005 rad: sharp and convex as A
//   is, but at right angles to it, so the rule weighs whether A runs on
//   into Z across a crease that fades out (mitcad#1435), at the pole, where
//   the dome has no normal (the undefined sample beside B).
// The dome's normal at the pole is taken as its limit along the edge
// (detail::normal_near_edge, straight up), each edge at the vertex is
// weighed on its own, and A and B form one chain from either of them; Z
// stays alone.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_select.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/tangent_chain.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 10.0;
constexpr double kGap = 0.005; // radians the wedge lacks of a half turn

// The wedge, its faces and edges named as an import names them.
ShapePtr dome_wedge() {
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(kRadius, 0.0, 0.0);
  poles(2) = gp_Pnt(kRadius, 0.0, kRadius);
  poles(3) = gp_Pnt(0.0, 0.0, kRadius);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, kRadius), gp_Pnt(0.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(kRadius, 0.0, 0.0)).Edge());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const double turn = 4.0 * std::atan(1.0) - kGap;
  const TopoDS_Shape wedge = BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), turn).Shape();
  return import_body(wedge, "F1", 0);
}

// The edge of the body whose middle (by parameter) lies nearest to p.
int edge_near(const Shape& body, const gp_Pnt& p) {
  int best = -1;
  double nearest = 1e100;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(e));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = e;
    }
  }
  return best;
}

// The chain that holds the edge, or the edge alone.
std::vector<int> chain_of(const std::vector<std::vector<int>>& chains, int edge) {
  for (const std::vector<int>& chain : chains) {
    if (std::find(chain.begin(), chain.end(), edge) != chain.end()) {
      return chain;
    }
  }
  return {edge};
}

bool holds(const std::vector<int>& list, int item) { return std::find(list.begin(), list.end(), item) != list.end(); }

// The edges a dressup's selection of `seed` alone grows to with a tangent
// chain (detail::follow_tangent_chains): seed first.
std::vector<int> grown_from(const Shape& body, int seed) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  owner[static_cast<std::size_t>(seed)] = 0;
  detail::follow_tangent_chains(body, owner, std::vector<char>{1});
  std::vector<int> grown{seed};
  for (int e = 0; e < body.edge_count(); ++e) {
    if (e != seed && owner[static_cast<std::size_t>(e)] == 0) {
      grown.push_back(e);
    }
  }
  return grown;
}

void test_chain_beside_an_undefined_normal() {
  const ShapePtr body = dome_wedge();
  const double c = std::cos(4.0 * std::atan(1.0) - kGap);
  const double s = std::sin(4.0 * std::atan(1.0) - kGap);
  // (The arc's middle: (7.5, 0, 7.5), turned for B.)
  const int a = edge_near(*body, gp_Pnt(7.5, 0.0, 7.5));
  const int b = edge_near(*body, gp_Pnt(7.5 * c, 7.5 * s, 7.5));
  const int z = edge_near(*body, gp_Pnt(0.0, 0.0, 0.5 * kRadius));
  CHECK(a >= 0 && b >= 0 && z >= 0 && a != b && a != z && b != z);
  if (a < 0 || b < 0 || z < 0) {
    return;
  }

  // The case: the dome has no normal at the pole, where A ends.
  const detail::EdgeFaces edge_faces(*body);
  const std::vector<int> faces = edge_faces.at(a);
  CHECK(faces.size() == 2);
  int dome = -1;
  for (const int f : faces) {
    if (BRepAdaptor_Surface(body->face(f)).GetType() != GeomAbs_Plane) {
      dome = f;
    }
  }
  CHECK(dome >= 0);
  if (dome < 0) {
    return;
  }
  const TopoDS_Edge& along = body->edge(a);
  const bool pole_first = BRep_Tool::Pnt(TopExp::FirstVertex(along)).Distance(gp_Pnt(0.0, 0.0, kRadius)) < 1.0e-6;
  const double pole = pole_first ? 0.0 : 1.0;
  bool undefined = false;
  try {
    (void)detail::normal_on_edge(body->face(dome), along, pole);
  } catch (const std::runtime_error&) {
    undefined = true;
  }
  std::printf("  the dome's normal at the pole: %s\n", undefined ? "undefined" : "defined");
  CHECK(undefined);
  // Its limit along the edge: vertical (the profile is level there).
  const std::optional<gp_Dir> limit = detail::normal_near_edge(body->face(dome), along, pole);
  CHECK(limit.has_value());
  if (limit) {
    std::printf("  its limit along the edge: (%.6f, %.6f, %.6f)\n", limit->X(), limit->Y(), limit->Z());
    CHECK(limit->IsParallel(gp::DZ(), 1.0e-3));
  }

  // Each edge at the pole weighed on its own: B continues A and A continues
  // B; Z, at right angles, continues neither and neither continues it.
  const detail::EdgeContinuations continuations(*body);
  const std::vector<int> from_a = continuations.next(a);
  const std::vector<int> from_b = continuations.next(b);
  const std::vector<int> from_z = continuations.next(z);
  CHECK(holds(from_a, b) && !holds(from_a, z));
  CHECK(holds(from_b, a) && !holds(from_b, z));
  CHECK(!holds(from_z, a) && !holds(from_z, b));

  // The query the hover asks: one chain of A and B, Z alone, no error.
  const std::vector<std::vector<int>> chains = edge_tangent_chains(*body);
  const std::vector<int> chain = chain_of(chains, a);
  std::printf("  %zu chains, A's of %zu edges\n", chains.size(), chain.size());
  CHECK(chain.size() == 2 && holds(chain, b));
  CHECK(chain_of(chains, z).size() == 1);

  // A dressup's selection grows the same way from either end of the run.
  const std::vector<int> grown_a = grown_from(*body, a);
  const std::vector<int> grown_b = grown_from(*body, b);
  const std::vector<int> grown_z = grown_from(*body, z);
  CHECK(grown_a.size() == 2 && holds(grown_a, b));
  CHECK(grown_b.size() == 2 && holds(grown_b, a));
  CHECK(grown_z.size() == 1);

  // A fillet of A with its tangent chain no longer stops at the normal's
  // error: it builds one valid solid.
  FilletSet rounding;
  rounding.edges = {body->edge_name(a)};
  rounding.radius = 1.0;
  ShapePtr rounded;
  try {
    rounded = fillet("F9", *body, std::vector<FilletSet>{rounding});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "  the fillet of A refused: %s\n", error.what());
  }
  CHECK(rounded != nullptr);
  if (rounded) {
    int solids = 0;
    for (TopExp_Explorer solid(rounded->occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
      ++solids;
    }
    CHECK(solids == 1);
    CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_chain_undefined_normal) {
  test::guarded("test_chain_beside_an_undefined_normal", test::test_chain_beside_an_undefined_normal);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
