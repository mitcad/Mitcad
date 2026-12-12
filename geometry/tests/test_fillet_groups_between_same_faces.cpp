// SPDX-License-Identifier: MIT
// A fillet built group by group (its edges lie in groups the geometry
// kernel rounds apart, and they do not build at their exact size
// together, mitcad#2161) whose groups have edges between the same two
// faces (mitcad#4450). Such edges are named with a number, their place in
// a geometric order of the edges between those faces (`E{…|…}#0`, `#1`,
// `#2`); a group rounded first takes one of them away and the others'
// numbers shift, so the later groups' edges are found on the body the
// earlier ones made where they lie, not by their numbers. Before, a later
// group's edge was found by its name: another edge, or none, and the
// groups one by one were given up.
//
// The body: an L of a floor and a wall along x, 72 long, with four blocks
// 6 wide against the wall on the floor (at both ends and between), so
// that the floor and the wall meet in three concave edges, 16 long each,
// between the same two faces; and a rib 2 wide along the floor, its top
// taken away by a full round (which the kernel does not build at its exact
// size), as in test_fillet_independent_groups. The rib's two top edges
// and the three concave edges rounded with 1 in one fillet: four groups
// apart. The body also turned half round about the vertical (the edges'
// geometric order then runs the other way against their indices, so that
// some order of the groups shifts a later number in one of the two). The
// check: one valid closed solid; exactly three roundings of the concave
// edges, each a quarter cylinder of radius 1 along one of the three
// edges (none rounded twice, none missed); the rib's top edges rounded.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 72.0;   // the body along x
constexpr double kWall = 15.0;     // the wall's face (y)
constexpr double kFloor = 5.0;     // the floor's face (z)
constexpr double kBlock = 6.0;     // the blocks' width (x)
constexpr double kRibTop = 9.0;    // the rib's top (z)
constexpr double kRadius = 1.0;
constexpr double kSegment = 16.0;  // each concave edge's length
// The concave edges' middles (x): between the blocks at 0, 22, 44 and 66.
const std::vector<double> kMiddles = {14.0, 36.0, 58.0};

// The body with its faces named N1, N2, ... in TopExp order.
ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

bool closed_valid_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

// Half a turn about the vertical through the body's middle (its own
// inverse).
gp_Trsf half_turn() {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.5 * kLength, 10.0, 0.0), gp::DZ()), kPi);
  return turn;
}

// The L with the blocks and the rib, turned half round where `turned`.
ShapePtr body(bool turned) {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(0, 0, 0));
  profile.Add(gp_Pnt(0, 20, 0));
  profile.Add(gp_Pnt(0, 20, 15));
  profile.Add(gp_Pnt(0, kWall, 15));
  profile.Add(gp_Pnt(0, kWall, kFloor));
  profile.Add(gp_Pnt(0, 0, kFloor));
  profile.Close();
  TopoDS_Shape shape =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(kLength, 0, 0)).Shape();
  for (const double x : {0.0, 22.0, 44.0, 66.0}) {
    shape = BRepAlgoAPI_Fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x, 11, kFloor), gp_Pnt(x + kBlock, kWall, 9)).Shape())
                .Shape();
  }
  shape = BRepAlgoAPI_Fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(0, 2, kFloor), gp_Pnt(kLength, 4, kRibTop)).Shape())
              .Shape();
  if (turned) {
    shape = BRepBuilderAPI_Transform(shape, half_turn(), true).Shape();
  }
  return named(shape);
}

// `shape` as built, turned back where `turned`.
TopoDS_Shape unturned(const TopoDS_Shape& shape, bool turned) {
  return turned ? BRepBuilderAPI_Transform(shape, half_turn(), true).Shape() : shape;
}

// The middle of a line edge (turned back where `turned`); false for
// another edge.
bool line_middle(const TopoDS_Edge& edge, bool turned, gp_Pnt& middle) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() != GeomAbs_Line) {
    return false;
  }
  middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  if (turned) {
    middle.Transform(half_turn());
  }
  return true;
}

bool same(double a, double b) { return std::abs(a - b) < 1e-6; }

// The names of the concave edges (`concave`) or the rib's top edges.
std::vector<std::string> edges_of(const Shape& on, bool turned, bool concave) {
  std::vector<std::string> names;
  for (int e = 0; e < on.edge_count(); ++e) {
    gp_Pnt m;
    if (!line_middle(on.edge(e), turned, m)) {
      continue;
    }
    const bool is_concave = same(m.Y(), kWall) && same(m.Z(), kFloor);
    const bool is_rib_top = same(m.Z(), kRibTop) && (same(m.Y(), 2.0) || same(m.Y(), 4.0));
    if (concave ? is_concave : is_rib_top) {
      names.push_back(on.edge_name(e));
    }
  }
  return names;
}

void test_groups_find_their_numbered_edges_where_they_lie(bool turned) {
  const ShapePtr input = body(turned);
  const std::vector<std::string> concave = edges_of(*input, turned, true);
  const std::vector<std::string> rib = edges_of(*input, turned, false);
  CHECK(concave.size() == 3);
  CHECK(rib.size() == 2);
  // Three edges between the same two faces: numbered.
  for (const std::string& name : concave) {
    CHECK(name.find('#') != std::string::npos);
  }
  FilletSet set;
  set.edges = concave;
  set.edges.insert(set.edges.end(), rib.begin(), rib.end());
  set.radius = kRadius;
  ShapePtr result;
  try {
    result = fillet("R", *input, {set}, true);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "fillet (turned %d): %s\n", turned ? 1 : 0, error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape shape = unturned(result->occt(), turned);
  CHECK(closed_valid_solid(shape));
  // The concave edges' roundings: quarter cylinders of radius 1 along x,
  // their axis 1 off the wall and the floor; one at each edge.
  std::vector<int> at(kMiddles.size(), 0);
  int roundings = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Lin axis(cylinder.Axis());
    if (std::abs(std::abs(axis.Direction().X()) - 1.0) > 1e-9 ||
        axis.Distance(gp_Pnt(0.0, kWall - kRadius, kFloor + kRadius)) > 1e-6) {
      continue;
    }
    ++roundings;
    CHECK_NEAR_TOL(cylinder.Radius(), kRadius, 1e-7);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    CHECK_NEAR_TOL(props.Mass(), 0.5 * kPi * kRadius * kSegment, 1e-4);
    // (The centre of a quarter cylinder's surface lies off its axis; its
    // x is the edge's middle.)
    const double x = props.CentreOfMass().X();
    bool found = false;
    for (std::size_t k = 0; k < kMiddles.size(); ++k) {
      if (std::abs(x - kMiddles[k]) < 1e-4) {
        ++at[k];
        found = true;
      }
    }
    CHECK(found);
  }
  CHECK(roundings == 3);
  for (const int count : at) {
    CHECK(count == 1);
  }
  // No sharp concave edge left, and the rib's top rounded.
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    gp_Pnt m;
    if (!line_middle(TopoDS::Edge(e.Current()), false, m)) {
      continue;
    }
    CHECK(!(same(m.Y(), kWall) && same(m.Z(), kFloor)));
    CHECK(!(same(m.Z(), kRibTop) && (same(m.Y(), 2.0) || same(m.Y(), 4.0))));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_groups_between_same_faces) {
  test::guarded("test_groups_find_their_numbered_edges_where_they_lie",
                [] { test::test_groups_find_their_numbered_edges_where_they_lie(false); });
  test::guarded("test_groups_find_their_numbered_edges_where_they_lie (turned)",
                [] { test::test_groups_find_their_numbered_edges_where_they_lie(true); });
  if (test::failures == 0) {
    std::printf("test_fillet_groups_between_same_faces: all tests passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
