// SPDX-License-Identifier: MIT
// A fillet on two edges of a symmetric body that mirror each other
// (mitcad#6944, MitCad Cloud report #2496, reduced).
//
// The body is symmetric about the plane x = 0: a block under a sphere
// (centre (0, 0, -120), radius 160) with a pocket cut down to a floor that
// rises 20 degrees towards the front (-y), from z = 20 at y = 0. The floor's
// two sides are the lines from (+-37.314, 0) to (+-29.315, -65.505) seen from
// above. Above the floor a wall leans 15 degrees out of the pocket from each
// line. Towards the front the floor rises out of the sphere, and a boss under
// it, its sides leaning 15 degrees out going down from the same lines, holds
// it. The boss's corners are rounded with 10, then its foot on the sphere
// with 6. That rounding runs on beside the walls and takes their tops away,
// lower and lower towards the front, until at V nothing is left of the wall:
// there the rounding touches the boss's side at the height of the floor.
//
// The edge between each wall and the floor is then rounded with 6: the ball
// rests on the floor and on the wall, then on the wall's lowering top edge,
// and the rounding ends at V. In the report one side did, the other ran on
// 14 mm past it: the kernel walks one of the two from V and the other to V, and
// left the stretch along the top edge out at a contour's last end (port patch
// 6944). Both edges picked together, in both orders, and each alone: a valid
// body, each side's rounding of the exact area and volume, ending at V, and the
// two sides mirror images. Then the same on the body with its faces listed the
// other way round: the first face of the roundings is the floor on one of the
// two and the wall on the other, and the patch mends a fault of each.
//
// Everything is printed before it is checked, each line at once: the body's
// faces and the floor's edges, each pick's chain, each side's faces and where
// it ends. The ctest traces the kernel's contours beside it
// (MITCAD_DRESSUP_TRACE=contours).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/tangent_chain.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kDegree = kPi / 180.0;
constexpr double kBall = 6.0;
// V: where the earlier rounding's contact with the boss's side reaches the
// floor, worked out apart from the program (the ball of 6 that rests on the
// sphere and on the boss's side, at the place where it touches that side on
// the floor's plane).
constexpr double kEndY = -40.42329;
constexpr double kNear = 0.05; // mm
// One side's rounding, integrated apart from the program: the cylinder where
// the ball rests on the floor and the wall, 221.3406 mm2, and the ball's tube
// on from there along the wall's top edge (cut out of the wall by the torus of
// the earlier rounding), 64.0259 mm2; and the volume it adds.
constexpr double kArea = 285.3665;   // mm2
constexpr double kAdded = 142.5577;  // mm3
constexpr double kAreaNear = 0.05;   // mm2
constexpr double kAddedNear = 0.05;  // mm3

// The floor's normal (up), and a point of it.
gp_Vec floor_up() { return {0.0, std::sin(20.0 * kDegree), std::cos(20.0 * kDegree)}; }
gp_Pnt floor_point() { return {0.0, 0.0, 20.0}; }

// The floor's side line at `side` (1 or -1) at the depth y.
gp_Pnt on_line(double side, double y) {
  constexpr double back = 37.31427457796527;
  constexpr double front = 29.314847510009514;
  constexpr double depth = 65.50479802249785;
  return {side * (back + (front - back) * (-y / depth)), y, 20.0 - std::tan(20.0 * kDegree) * y};
}

// The direction out of the floor at `side`, square to its side line.
gp_Vec floor_out(double side) {
  const gp_Vec along(on_line(side, 0.0), on_line(side, -60.0));
  gp_Vec out = along.Crossed(floor_up());
  out.Normalize();
  return out.X() * side > 0.0 ? out : out.Reversed();
}

// The part of `shape` on the side of the plane its normal points away from.
TopoDS_Shape behind(const TopoDS_Shape& shape, const gp_Pnt& point, const gp_Vec& normal) {
  const TopoDS_Face face =
      BRepBuilderAPI_MakeFace(gp_Pln(point, gp_Dir(normal)), -300.0, 300.0, -300.0, 300.0).Face();
  const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(face, point.Translated(normal * -1.0)).Solid();
  return BRepAlgoAPI_Common(shape, half).Shape();
}

// The boss's side at `side`: its normal out of the material. The wall's
// leans the other way.
gp_Vec boss_out(double side) {
  return floor_out(side) * std::cos(15.0 * kDegree) + floor_up() * std::sin(15.0 * kDegree);
}
gp_Vec wall_out(double side) {
  return floor_out(side) * -std::cos(15.0 * kDegree) + floor_up() * std::sin(15.0 * kDegree);
}
gp_Vec front_out() { return {0.0, -std::cos(15.0 * kDegree), std::sin(15.0 * kDegree)}; }

TopoDS_Shape sharp_body() {
  const TopoDS_Shape block =
      BRepAlgoAPI_Common(BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -90.0, 0.0), gp_Pnt(50.0, 0.0, 60.0)).Shape(),
                         BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, -120.0), 160.0).Shape())
          .Shape();
  TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -95.0, -5.0), gp_Pnt(60.0, 10.0, 80.0)).Shape();
  pocket = behind(pocket, floor_point(), floor_up().Reversed());
  TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -89.0, 0.0), gp_Pnt(60.0, 0.0, 80.0)).Shape();
  boss = behind(boss, floor_point(), floor_up());
  boss = behind(boss, on_line(1.0, -66.0), front_out());
  for (const double side : {1.0, -1.0}) {
    pocket = behind(pocket, on_line(side, 0.0), wall_out(side).Reversed());
    boss = behind(boss, on_line(side, 0.0), boss_out(side));
  }
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(block, pocket).Shape();
  ShapeUpgrade_UnifySameDomain joined(BRepAlgoAPI_Fuse(cut, boss).Shape());
  joined.Build();
  return joined.Shape();
}

// The name of a face of the body: by its plane, or the sphere's.
std::string name_of(const TopoDS_Face& face, int number) {
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() == GeomAbs_Sphere) {
    return "S";
  }
  if (surface.GetType() == GeomAbs_Plane) {
    const gp_Pln plane = surface.Plane();
    const auto on = [&](const gp_Pnt& point, const gp_Vec& normal) {
      return plane.Axis().Direction().IsParallel(gp_Dir(normal), 1.0e-6) && plane.Distance(point) < 1.0e-6;
    };
    if (on(floor_point(), floor_up())) {
      return "Floor";
    }
    if (on(on_line(1.0, -66.0), front_out())) {
      return "Front";
    }
    for (const double side : {1.0, -1.0}) {
      const std::string which = side > 0.0 ? "Right" : "Left";
      if (on(on_line(side, 0.0), wall_out(side))) {
        return "Wall" + which;
      }
      if (on(on_line(side, 0.0), boss_out(side))) {
        return "Boss" + which;
      }
    }
  }
  return "N" + std::to_string(number);
}

std::string edge_of(const std::string& a, const std::string& b) {
  return a < b ? "E{" + a + "|" + b + "}" : "E{" + b + "|" + a + "}";
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties, 1.0e-7);
  return properties.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(shape, properties, 1.0e-7);
  return properties.Mass();
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The body with its boss's corners and foot rounded.
ShapePtr rounded_body() {
  const TopoDS_Shape sharp = sharp_body();
  std::vector<Shape::NamedFace> faces;
  int number = 0;
  for (TopExp_Explorer f(sharp, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {name_of(TopoDS::Face(f.Current()), ++number)}});
    std::printf("  the sharp body's face %s\n", faces.back().names.front().c_str());
  }
  std::fflush(stdout);
  const Shape body(sharp, faces);
  for (const char* name : {"Floor", "Front", "WallLeft", "WallRight", "BossLeft", "BossRight", "S"}) {
    CHECK(body.find_faces(name).size() == 1);
  }
  FilletSet corners;
  corners.edges = {edge_of("BossRight", "Front"), edge_of("BossLeft", "Front")};
  corners.radius = 10.0;
  const ShapePtr cornered = fillet("F1", body, std::vector<FilletSet>{corners});
  std::printf("  the boss's corners rounded\n");
  std::fflush(stdout);
  FilletSet foot;
  foot.edges = {edge_of("Front", "S")};
  foot.radius = 6.0;
  return fillet("F2", *cornered, std::vector<FilletSet>{foot});
}

// The body with its faces in the opposite order.
ShapePtr reordered(const Shape& body) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> faces;
  for (int f = body.face_count() - 1; f >= 0; --f) {
    builder.Add(shell, body.face(f));
    faces.push_back({body.face(f), body.face_names(f)});
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return std::make_shared<Shape>(solid, faces);
}

// The edges between the wall at `side` and the floor, the back one first.
std::vector<int> wall_edges(const Shape& body, double side) {
  std::vector<int> edges = body.find_edges(edge_of(side > 0.0 ? "WallRight" : "WallLeft", "Floor"));
  std::sort(edges.begin(), edges.end(), [&](int a, int b) {
    return middle_of(body.edge(a)).Y() > middle_of(body.edge(b)).Y();
  });
  return edges;
}

void print_edge(const char* what, const Shape& body, int e) {
  const BRepAdaptor_Curve curve(body.edge(e));
  const gp_Pnt a = curve.Value(curve.FirstParameter());
  const gp_Pnt b = curve.Value(curve.LastParameter());
  std::printf("  %s (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f): %s\n", what, a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z(),
              body.edge_name(e).c_str());
  std::fflush(stdout);
}

// The tangent chain that holds the edge.
std::vector<int> chain_of(const Shape& body, int edge) {
  for (const std::vector<int>& chain : edge_tangent_chains(body)) {
    if (std::find(chain.begin(), chain.end(), edge) != chain.end()) {
      return chain;
    }
  }
  return {edge};
}

// One side's rounding: its faces and points along their edges.
struct Side {
  TopoDS_Compound faces;
  int count = 0;
  std::vector<gp_Pnt> points;
  double end = 0.0; // the lowest y of the points
};

Side side_of(const Shape& body, double side) {
  Side out;
  BRep_Builder builder;
  builder.MakeCompound(out.faces);
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (std::none_of(names.begin(), names.end(), [](const std::string& n) { return n.rfind("F3:", 0) == 0; })) {
      continue;
    }
    std::vector<gp_Pnt> points;
    double across = 0.0;
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      constexpr int kSteps = 12;
      for (int i = 0; i <= kSteps; ++i) {
        points.push_back(curve.Value(curve.FirstParameter() +
                                     (curve.LastParameter() - curve.FirstParameter()) * i / kSteps));
        across += points.back().X();
      }
    }
    if (across * side <= 0.0) {
      continue;
    }
    builder.Add(out.faces, body.face(f));
    ++out.count;
    const auto lower = [](const gp_Pnt& a, const gp_Pnt& b) { return a.Y() < b.Y(); };
    const gp_Pnt front = *std::min_element(points.begin(), points.end(), lower);
    const gp_Pnt back = *std::max_element(points.begin(), points.end(), lower);
    std::printf("  %s face from (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f): %s\n", side > 0.0 ? "right" : "left",
                back.X(), back.Y(), back.Z(), front.X(), front.Y(), front.Z(), names.front().c_str());
    out.points.insert(out.points.end(), points.begin(), points.end());
  }
  for (const gp_Pnt& p : out.points) {
    out.end = std::min(out.end, p.Y());
  }
  return out;
}

// How far the mirror images of the points of `side` lie from the faces of
// `other`, at most.
double off_mirrored(const Side& side, const Side& other) {
  double off = 0.0;
  for (const gp_Pnt& p : side.points) {
    const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(gp_Pnt(-p.X(), p.Y(), p.Z())).Vertex(),
                                              other.faces);
    off = std::max(off, distance.IsDone() ? distance.Value() : 1.0e100);
  }
  return off;
}

// The fillet of the picks; null, with a failed check, where it does not
// build.
ShapePtr rounded(const char* what, const Shape& body, const std::vector<std::string>& picks) {
  const double before = volume_of(body.occt());
  FilletSet set;
  set.edges = picks;
  set.radius = kBall;
  std::printf("%s:\n", what);
  std::fflush(stdout);
  ShapePtr result;
  try {
    result = fillet("F3", body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::printf("  refused: %s\n", error.what());
  }
  CHECK(result != nullptr);
  if (result) {
    for (const std::string& note : result->notes()) {
      std::printf("  note: %s\n", note.c_str());
    }
    for (const std::string& info : result->infos()) {
      std::printf("  info: %s\n", info.c_str());
    }
    for (const std::string& remark : result->remarks()) {
      std::printf("  remark: %s\n", remark.c_str());
    }
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    const double added = volume_of(result->occt()) - before;
    const double exact = kAdded * static_cast<double>(picks.size());
    std::printf("  adds %.4f mm3, exactly %.4f\n", added, exact);
    CHECK(std::abs(added - exact) < kAddedNear * static_cast<double>(picks.size()));
  }
  std::fflush(stdout);
  return result;
}

void check_end(const char* what, const Side& side) {
  const double area = side.count > 0 ? area_of(side.faces) : 0.0;
  std::printf("  %s: %d face(s), the rounding ends at y %.4f, its wall at %.4f; its area %.4f mm2, exactly %.4f\n", what,
              side.count, side.end, kEndY, area, kArea);
  std::fflush(stdout);
  CHECK(side.count >= 1);
  CHECK(std::abs(side.end - kEndY) < kNear);
  CHECK(std::abs(area - kArea) < kAreaNear);
}

void check_mirrored(const char* what, const Side& right, const Side& left) {
  if (right.count == 0 || left.count == 0) {
    return; // (a failed check already)
  }
  const double off = std::max(off_mirrored(right, left), off_mirrored(left, right));
  std::printf("  %s: the sides are %.6f mm from mirroring each other\n", what, off);
  CHECK(right.count == left.count);
  CHECK(off < kNear);
}

// The pick's tangent chain, back to front.
std::size_t print_chain(const char* what, const Shape& body, int pick) {
  std::vector<int> chain = chain_of(body, pick);
  std::sort(chain.begin(), chain.end(), [&](int a, int b) {
    return middle_of(body.edge(a)).Y() > middle_of(body.edge(b)).Y();
  });
  std::printf("  %s: a tangent chain of %zu edges, begun by\n", what, chain.size());
  print_edge("the pick", body, pick);
  for (const int e : chain) {
    print_edge("its edge", body, e);
  }
  return chain.size();
}

void check_body(const char* which, const ShapePtr& body) {
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  std::printf("%s:\n", which);
  // (Every edge of the floor, whatever face is beside it.)
  for (int e = 0; e < body->edge_count(); ++e) {
    if (body->edge_name(e).find("Floor") != std::string::npos) {
      print_edge("the floor's edge", *body, e);
    }
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  // The picks: the back edge between each wall and the floor.
  const std::vector<int> right = wall_edges(*body, 1.0);
  const std::vector<int> left = wall_edges(*body, -1.0);
  CHECK(!right.empty() && right.size() == left.size());
  if (right.empty() || left.empty()) {
    return;
  }
  const std::size_t right_chain = print_chain("right", *body, right.front());
  const std::size_t left_chain = print_chain("left", *body, left.front());
  CHECK(right_chain == left_chain);

  const std::string right_pick = body->edge_name(right.front());
  const std::string left_pick = body->edge_name(left.front());
  struct Case {
    const char* what;
    std::vector<std::string> picks;
  };
  const std::vector<Case> cases = {{"left and right", {left_pick, right_pick}},
                                   {"right and left", {right_pick, left_pick}}};
  for (const Case& c : cases) {
    if (const ShapePtr both = rounded(c.what, *body, c.picks)) {
      const Side at_right = side_of(*both, 1.0);
      const Side at_left = side_of(*both, -1.0);
      check_end("right", at_right);
      check_end("left", at_left);
      check_mirrored(c.what, at_right, at_left);
    }
  }
  // (Each checked by itself, also where the other does not build.)
  const ShapePtr right_alone = rounded("right alone", *body, {right_pick});
  const Side at_right = right_alone ? side_of(*right_alone, 1.0) : Side{};
  if (right_alone) {
    check_end("right alone", at_right);
  }
  const ShapePtr left_alone = rounded("left alone", *body, {left_pick});
  const Side at_left = left_alone ? side_of(*left_alone, -1.0) : Side{};
  if (left_alone) {
    check_end("left alone", at_left);
  }
  check_mirrored("each alone", at_right, at_left);
}

void test_mirror_edges() {
  const ShapePtr body = rounded_body();
  check_body("the body", body);
  if (body) {
    check_body("the body, its faces in the opposite order", reordered(*body));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_mirror_edges) {
  test::guarded("test_mirror_edges", test::test_mirror_edges);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
