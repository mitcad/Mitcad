// SPDX-License-Identifier: MIT
// Fillet's sets of picked faces (mitcad#8064, src/face_sets.hpp).
//
// Topology: a plate's top face round a boss has outside edges (its rim) and
// inside edges (the boss's foot). Each choice rounds its own edges, both
// together all of them, also after the body changed (a second boss).
//
// Taper: the top of a block 100 x 40 x 20 with a variable radius of 4 at the
// start vertex and 1 at the far end: both long sides narrow the same way,
// the short sides keep 4 and 1, and the body is closed at the corners. From
// the other end the same body mirrored; a square top gives no direction.
//
// A narrowing face: a top 1.15 wide that narrows to a point, rounded with 0.95
// and with a taper from 0.95 to 0.3, wider than itself all along; and the same of
// the end of a thin wing, 2.2 high at the front, between free-form sides. Where
// that wing is blunt behind, a taper that is small there, and a constant radius
// whose roundings meet in a ridge.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/dressup_words.hpp"
#include "../src/face_sets.hpp"
#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using mitcad::geometry::FaceEdges;
using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kQuarterLoss = 1.0 - 3.14159265358979323846 / 4.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The area of the shape's cross-section in a thin slab from `low` to `high`.
double area_within(const Shape& shape, const gp_Pnt& low, const gp_Pnt& high, double thickness) {
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(shape.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(BRepPrimAPI_MakeBox(low, high).Shape());
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  common.Build();
  return volume_of(common.Shape()) / thickness;
}

constexpr double kSlab = 0.02;

double area_across_x(const Shape& shape, double x) {
  return area_within(shape, gp_Pnt(x - kSlab / 2, -500, -500), gp_Pnt(x + kSlab / 2, 500, 500), kSlab);
}

double area_across_y(const Shape& shape, double y) {
  return area_within(shape, gp_Pnt(-500, y - kSlab / 2, -500), gp_Pnt(500, y + kSlab / 2, 500), kSlab);
}

// The name of the body's largest face whose centre lies at height z.
std::string face_at_height(const Shape& body, double z) {
  std::string best;
  double largest = 0.0;
  for (int i = 0; i < body.face_count(); ++i) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(i), props);
    if (std::abs(props.CentreOfMass().Z() - z) < 1e-6 && props.Mass() > largest && !body.face_names(i).empty()) {
      largest = props.Mass();
      best = body.face_names(i).front();
    }
  }
  return best;
}

std::string vertex_at(const Shape& body, const gp_Pnt& p) {
  for (int i = 0; i < body.vertex_count(); ++i) {
    if (BRep_Tool::Pnt(body.vertex(i)).Distance(p) < 1e-6) {
      return body.vertex_name(i);
    }
  }
  return std::string();
}

// How many of the body's edges have a rounding of their own in `made`.
int rounded_edges(const Shape& body, const Shape& made) {
  int count = 0;
  for (int i = 0; i < body.edge_count(); ++i) {
    count += made.find_faces("F2:fillet(" + body.edge_name(i) + ")").empty() ? 0 : 1;
  }
  return count;
}

// Whether the fillet of the set is refused.
bool refused(const Shape& body, const FilletSet& set) {
  try {
    mitcad::geometry::fillet("F2", body, std::vector<FilletSet>{set});
  } catch (const std::invalid_argument&) {
    return true;
  }
  return false;
}

// A plate 80 x 40 x 10 with `bosses` square bosses standing on its top.
ShapePtr plate(int bosses) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(80, 40, 10)).Shape();
  for (int i = 0; i < bosses; ++i) {
    const double x = 10.0 + 35.0 * i;
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeBox(gp_Pnt(x, 10, 10), gp_Pnt(x + 20, 30, 18)).Shape()).Shape();
  }
  return import_body(body, "F1", 0);
}

void test_topology_chooses_edges() {
  for (const int bosses : {1, 2}) {
    const ShapePtr body = plate(bosses);
    const double before = volume_of(body->occt());
    FilletSet set;
    set.faces = {face_at_height(*body, 10.0)};
    set.radius = 2.0;
    set.tangent_chain = false;
    const auto made = [&](FaceEdges edges) {
      set.face_edges = edges;
      return mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{set});
    };
    const ShapePtr outside = made(FaceEdges::Outside);
    const ShapePtr inside = made(FaceEdges::Inside);
    const ShapePtr both = made(FaceEdges::All);
    for (const ShapePtr& shape : {outside, inside, both}) {
      CHECK(mitcad::geometry::detail::is_valid(shape->occt()));
    }
    CHECK(rounded_edges(*body, *outside) == 4);
    CHECK(rounded_edges(*body, *inside) == 4 * bosses);
    CHECK(rounded_edges(*body, *both) == 4 + 4 * bosses);
    // The rim loses material, the foot gains it, and both do both.
    const double lost = before - volume_of(outside->occt());
    const double gained = volume_of(inside->occt()) - before;
    CHECK(lost > 0.0);
    CHECK(gained > 0.0);
    CHECK(near(volume_of(both->occt()), before - lost + gained, 1e-4));
  }
  // A block's top has no inside edge: refused, never a fillet of nothing.
  const ShapePtr block = plate(0);
  FilletSet set;
  set.faces = {face_at_height(*block, 10.0)};
  set.radius = 2.0;
  set.face_edges = FaceEdges::Inside;
  CHECK(refused(*block, set));
}

// The radius of the two long sides' roundings at x, from the area they take.
double side_radius(const Shape& made, double x) {
  return std::sqrt(std::max(0.0, 800.0 - area_across_x(made, x)) / (2.0 * kQuarterLoss));
}

void test_taper_along_a_face() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(100, 40, 20)).Shape(), "F1", 0);
  FilletSet set;
  set.faces = {face_at_height(*block, 20.0)};
  set.size = FilletSize::Variable;
  set.radius = 4.0;
  set.radius2 = 1.0;
  set.tangent_chain = false;
  double volume = 0.0;
  for (const bool turned : {false, true}) {
    set.start_vertex = vertex_at(*block, turned ? gp_Pnt(100, 40, 20) : gp_Pnt(0, 0, 20));
    CHECK(!set.start_vertex.empty());
    const ShapePtr made = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
    CHECK(mitcad::geometry::detail::is_valid(made->occt()));
    CHECK(rounded_edges(*block, *made) == 4);
    const auto at = [turned](double x) { return turned ? 100.0 - x : x; };
    double last = 4.0 + 1e-3;
    for (const double x : {6.0, 25.0, 50.0, 75.0, 97.0}) {
      const double radius = side_radius(*made, at(x));
      CHECK(radius < last);
      last = radius;
    }
    CHECK(side_radius(*made, at(6.0)) > 3.8);
    CHECK(side_radius(*made, at(97.0)) > 1.0 - 1e-3);
    CHECK(side_radius(*made, at(97.0)) < 1.1);
    // The short sides keep the radius of their end all along.
    for (const double y : {12.0, 20.0, 28.0}) {
      CHECK_NEAR_TOL(2000.0 - area_across_y(*made, y), kQuarterLoss * (16.0 + 1.0), 2e-3);
    }
    if (turned) {
      CHECK(near(volume_of(made->occt()), volume, 1e-3));
    }
    volume = volume_of(made->occt());
  }

  // No corner of the picked face, and a top that runs no way more than the
  // other: refused.
  set.start_vertex = vertex_at(*block, gp_Pnt(0, 0, 0));
  CHECK(refused(*block, set));
  const ShapePtr square = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 40, 20)).Shape(), "F1", 0);
  set.faces = {face_at_height(*square, 20.0)};
  set.start_vertex = vertex_at(*square, gp_Pnt(0, 0, 20));
  CHECK(refused(*square, set));
}

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

// A narrowing face of planes and an arc: a body 10 deep whose top is 60 long and narrows from
// 1.15 to a point. One long side is straight, the other a line that runs on
// smoothly into an arc, so the top has four edges and three corners.
ShapePtr narrowing_body() {
  const gp_Pnt a(0, 0, 0), tip(60, 0, 0), joint(30, 0.85, 0), b(0, 1.15, 0);
  const occ::handle<Geom_TrimmedCurve> arc = GC_MakeArcOfCircle(joint, gp_Vec(1.0, -0.01, 0.0), tip).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(a, tip));
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(segment(joint, b));
  wire.Add(segment(b, a));
  const TopoDS_Shape face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return import_body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape(), "F1", 0);
}

bool holds(const Shape& shape, const gp_Pnt& p) {
  return BRepClass3d_SolidClassifier(shape.occt(), p, 1e-6).State() == TopAbs_IN;
}

// The whole boundary of a face narrower than its roundings, which narrows to
// a point: every edge is rounded with the radii asked for and the body is
// closed at the three corners.
void test_face_narrowing_to_a_point() {
  const ShapePtr body = narrowing_body();
  const double before = volume_of(body->occt());
  FilletSet constant;
  constant.faces = {face_at_height(*body, 10.0)};
  constant.radius = 0.95;
  constant.tangent_chain = false;
  FilletSet taper = constant;
  taper.size = FilletSize::Variable;
  taper.radius2 = 0.3;
  taper.start_vertex = vertex_at(*body, gp_Pnt(0, 0, 10));
  CHECK(!taper.start_vertex.empty());
  double lost_constant = 0.0;
  for (const FilletSet* set : {&constant, &taper}) {
    const char* const what = set == &constant ? "constant" : "taper";
    const mitcad::geometry::detail::DressupTraceLines trace;
    ShapePtr made;
    try {
      made = mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{*set});
    } catch (const std::exception& error) {
      std::printf("FAIL: narrowing face, %s: %s\n", what, error.what());
      for (const std::string& line : trace.lines()) {
        if (line.find("sides rounded apart") != std::string::npos) {
          std::printf("FAIL: narrowing face, %s: %s\n", what, line.c_str());
        }
      }
    }
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(made->occt()));
    CHECK(made->infos().empty()); // (At the radii asked for, not 0.1 % smaller.)
    CHECK(rounded_edges(*body, *made) == 4);
    // The original edges are gone all along, the body below stays.
    for (const double x : {5.0, 20.0, 45.0}) {
      const double width = x < 30.0 ? 1.15 - 0.01 * x : 0.6;
      CHECK(!holds(*made, gp_Pnt(x, 0.005, 9.995)));
      CHECK(x > 30.0 || !holds(*made, gp_Pnt(x, width - 0.005, 9.995)));
      CHECK(holds(*made, gp_Pnt(x, 0.3 * width, 8.5)));
    }
    const double lost = before - volume_of(made->occt());
    CHECK(lost > 0.0);
    if (set == &constant) {
      lost_constant = lost;
    } else {
      CHECK(lost < lost_constant || lost_constant == 0.0);
    }
  }
}

// The free end of a thin wing (mitcad#8064) whose upper and lower side are
// free-form. The end is cut by a wall extruded along a slightly bent curve; it is
// 2.2 high at the front, where the front's two faces meet it in two short edges
// at an angle, and narrows over 31 to the trailing edge. There the two sides meet
// in a sharp edge or, `blunt` as in the report, run into each other round a
// bend with a radius of 0.02. The wing runs along X, the front lies at Y = 0. With
// `flat` the wall that cuts it is a plane.
ShapePtr thin_wing_end(bool blunt, bool flat = false) {
  // The wing's section at `x`: half as high as `half`, `depth` deep.
  const auto section = [blunt](double x, double half, double depth) {
    const double front = 0.28 * half;
    const gp_Pnt nose(x, 0, 0), top(x, front, half), tail(x, depth, 0), bottom(x, front, -half);
    const auto side = [&](const gp_Pnt& from, const gp_Pnt& to, double sign) {
      if (blunt) {
        // (Half a parabola, square to the depth at the tail: it bends there
        // with a radius of half^2 / (2 (depth - front)).)
        NCollection_Array1<gp_Pnt> poles(1, 3);
        poles(1) = from;
        poles(2) = gp_Pnt(x, depth, sign * 0.5 * half);
        poles(3) = to;
        const occ::handle<Geom_BezierCurve> bow = new Geom_BezierCurve(poles);
        return BRepBuilderAPI_MakeEdge(bow).Edge();
      }
      occ::handle<NCollection_HArray1<gp_Pnt>> through = new NCollection_HArray1<gp_Pnt>(1, 3);
      through->SetValue(1, from);
      through->SetValue(2, gp_Pnt(x, front + 0.5 * (depth - front), sign * 0.6 * half));
      through->SetValue(3, to);
      GeomAPI_Interpolate curve(through, false, 1e-9);
      curve.Perform();
      return BRepBuilderAPI_MakeEdge(curve.Curve()).Edge();
    };
    BRepBuilderAPI_MakeWire wire;
    wire.Add(segment(nose, top));
    wire.Add(side(top, tail, 1.0));
    wire.Add(side(tail, bottom, -1.0));
    wire.Add(segment(bottom, nose));
    return wire.Wire();
  };
  BRepOffsetAPI_ThruSections wing(true, true);
  wing.AddWire(section(0.0, 1.6, 33.3));
  wing.AddWire(section(80.0, 0.67, 29.3));
  wing.Build();
  // What lies past the bent wall is cut off.
  occ::handle<NCollection_HArray1<gp_Pnt>> bend = new NCollection_HArray1<gp_Pnt>(1, 4);
  bend->SetValue(1, gp_Pnt(42.3, -5, -10));
  bend->SetValue(2, gp_Pnt(43.4, 10, -10));
  bend->SetValue(3, gp_Pnt(44.3, 25, -10));
  bend->SetValue(4, gp_Pnt(44.7, 40, -10));
  GeomAPI_Interpolate curve(bend, false, 1e-9);
  curve.Perform();
  BRepBuilderAPI_MakeWire outline;
  outline.Add(flat ? segment(gp_Pnt(42.3, -5, -10), gp_Pnt(44.7, 40, -10))
                   : BRepBuilderAPI_MakeEdge(curve.Curve()).Edge());
  outline.Add(segment(gp_Pnt(44.7, 40, -10), gp_Pnt(100, 40, -10)));
  outline.Add(segment(gp_Pnt(100, 40, -10), gp_Pnt(100, -5, -10)));
  outline.Add(segment(gp_Pnt(100, -5, -10), gp_Pnt(42.3, -5, -10)));
  const TopoDS_Shape past =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 20)).Shape();
  return import_body(BRepAlgoAPI_Cut(wing.Shape(), past).Shape(), "F1", 0);
}

// The wing's end face, its edges and the vertex at its upper front corner.
struct WingEnd {
  std::string face;
  std::vector<std::string> sides;
  std::string top;
};

WingEnd wing_end_of(const Shape& body) {
  // (The face whose centre lies farthest along the wing.)
  WingEnd found;
  int end = -1;
  double farthest = 0.0;
  for (int i = 0; i < body.face_count(); ++i) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(i), props);
    if (props.CentreOfMass().X() > farthest && !body.face_names(i).empty()) {
      farthest = props.CentreOfMass().X();
      end = i;
    }
  }
  if (end < 0) {
    return found;
  }
  found.face = body.face_names(end).front();
  for (TopExp_Explorer x(body.face(end), TopAbs_EDGE); x.More(); x.Next()) {
    found.sides.push_back(body.edge_name(body.edge_index(TopoDS::Edge(x.Current()))));
  }
  double highest = 0.0;
  for (TopExp_Explorer x(body.face(end), TopAbs_VERTEX); x.More(); x.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(x.Current()));
    if (p.Z() > highest) {
      highest = p.Z();
      found.top = vertex_at(body, p);
    }
  }
  return found;
}

// The fillet of the set; its steps are printed where it fails or is not as
// asked, null where it fails.
ShapePtr rounded_or_told(const Shape& body, const std::string& what, const FilletSet& set) {
  const mitcad::geometry::detail::DressupTraceLines trace;
  ShapePtr made;
  std::string said;
  try {
    made = mitcad::geometry::fillet("F2", body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    said = error.what();
  }
  if (!made || !made->infos().empty()) {
    std::printf("wing's end, %s: %s\n", what.c_str(), made ? "built, but not as asked" : said.c_str());
    for (const std::string& line : trace.lines()) {
      std::printf("  %s\n", line.c_str());
    }
  }
  return made;
}

// All four edges of the end with the sharp trailing edge at 0.95 and with a
// taper from 0.95 to 0.3: each is rounded with the radii asked for, one valid
// solid.
void test_end_of_a_thin_wing() {
  const ShapePtr body = thin_wing_end(false);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  const WingEnd end = wing_end_of(*body);
  CHECK(end.sides.size() == 4 && !end.top.empty());
  if (end.sides.size() != 4 || end.top.empty()) {
    return;
  }
  const double before = volume_of(body->occt());
  FilletSet constant;
  constant.faces = {end.face};
  constant.radius = 0.95;
  constant.tangent_chain = false;
  FilletSet taper = constant;
  taper.size = FilletSize::Variable;
  taper.radius2 = 0.3;
  taper.start_vertex = end.top;
  double lost_constant = 0.0;
  for (const FilletSet* set : {&constant, &taper}) {
    const ShapePtr made = rounded_or_told(*body, set == &constant ? "constant" : "taper", *set);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(made->occt()));
    CHECK(made->infos().empty()); // (At the radii asked for, not 0.1 % smaller.)
    CHECK(rounded_edges(*body, *made) == 4);
    const double lost = before - volume_of(made->occt());
    CHECK(lost > 0.0);
    if (set == &constant) {
      lost_constant = lost;
    } else {
      CHECK(lost < lost_constant || lost_constant == 0.0);
    }
  }
}

// The same end where the wing's upper and lower side run into each other round
// the trailing edge, as in the report: the bend there has a radius of 0.02, and
// the two long edges are one smooth chain that runs out to it and back. A taper
// from 0.95 at a front corner to 0.01 fits everywhere: it is small at the trailing
// edge and large at both front corners, so that the body stays the same above and
// below.
void test_taper_to_a_blunt_trailing_edge() {
  const ShapePtr body = thin_wing_end(true);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  const WingEnd end = wing_end_of(*body);
  CHECK(end.sides.size() == 4 && !end.top.empty());
  if (end.sides.size() != 4 || end.top.empty()) {
    return;
  }
  FilletSet taper;
  taper.faces = {end.face};
  taper.size = FilletSize::Variable;
  taper.radius = 0.95;
  taper.radius2 = 0.01;
  taper.start_vertex = end.top;
  taper.tangent_chain = false;
  const ShapePtr made = rounded_or_told(*body, "blunt, taper", taper);
  CHECK(made != nullptr);
  if (made) {
    CHECK(mitcad::geometry::detail::is_valid(made->occt()));
    CHECK(made->infos().empty());
    // (The kernel builds it in one and gives both long sides' roundings to the
    // first of the two edges.)
    CHECK(rounded_edges(*body, *made) == 4);
    if (rounded_edges(*body, *made) != 4) {
      for (int f = 0; f < made->face_count(); ++f) {
        for (const std::string& name : made->face_names(f)) {
          std::printf("wing's end, blunt, taper: face %d %s\n", f, name.c_str());
        }
      }
    }
    const double lost = volume_of(body->occt()) - volume_of(made->occt());
    CHECK(lost > 0.0);
    // What is taken away above and below is the same.
    GProp_GProps before;
    GProp_GProps after;
    BRepGProp::VolumeProperties(body->occt(), before);
    BRepGProp::VolumeProperties(made->occt(), after);
    const double moved = after.CentreOfMass().Z() * after.Mass() - before.CentreOfMass().Z() * before.Mass();
    CHECK(std::abs(moved) < 0.01 * lost);
  }
}

// How far the ball of `radius` that touches the rounding of the edge `edge` from
// inside is from touching the picked face `end` and the edge's other face too, at
// the most, over a grid on the rounding's faces.
double ball_off(const Shape& body, const Shape& made, int end, int edge, double radius) {
  int wall = -1;
  for (int f = 0; f < body.face_count(); ++f) {
    for (TopExp_Explorer x(body.face(f), TopAbs_EDGE); x.More() && f != end; x.Next()) {
      wall = x.Current().IsSame(body.edge(edge)) ? f : wall;
    }
  }
  const std::vector<int> rounding = made.find_faces("F2:fillet(" + body.edge_name(edge) + ")");
  CHECK(wall >= 0 && !rounding.empty());
  if (wall < 0) {
    return 1.0;
  }
  constexpr int kGrid = 20;
  double off = 0.0;
  int points = 0;
  for (const int f : rounding) {
    const TopoDS_Face& face = made.face(f);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    BRepClass_FaceClassifier classifier;
    for (int i = 0; i <= kGrid; ++i) {
      for (int j = 0; j <= kGrid; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
        classifier.Perform(face, uv, 1e-7);
        if (classifier.State() == TopAbs_OUT) {
          continue;
        }
        gp_Pnt p;
        gp_Vec du, dv;
        surface->D1(uv.X(), uv.Y(), p, du, dv);
        const gp_Vec inward = du.Crossed(dv).Normalized() * (face.Orientation() == TopAbs_REVERSED ? radius : -radius);
        ++points;
        for (const int touched : {end, wall}) {
          const GeomAPI_ProjectPointOnSurf foot(p.Translated(inward), BRep_Tool::Surface(body.face(touched)));
          off = std::max(off, foot.NbPoints() > 0 ? std::abs(foot.LowerDistance() - radius) : 1.0);
        }
      }
    }
  }
  CHECK(points > 100);
  return off;
}

// That end with one radius all round (W-379), about 45 times the bend at its
// trailing edge: the roundings of the two long sides meet in a ridge from where
// the end is narrower than both reach, and run out at the bend. The ball touches
// the end and the edge's own side all along each rounding, and nothing else of
// the body is new: neither a seam of the construction nor a sliver. A radius of
// 0.95 as reported; with 0.5 the lines where the long roundings touch the end run
// along most of it, where slivers would be left; and a flat end, where the fold is
// told before.
void test_ridge_to_a_blunt_trailing_edge() {
  for (const auto& [radius, flat] : {std::pair(0.95, false), std::pair(0.5, false), std::pair(0.95, true)}) {
    const ShapePtr body = thin_wing_end(true, flat);
    const WingEnd end = wing_end_of(*body);
    CHECK(end.sides.size() == 4);
    if (end.sides.size() != 4) {
      return;
    }
    FilletSet constant;
    constant.faces = {end.face};
    constant.radius = radius;
    constant.tangent_chain = false;
    const std::string what = (flat ? "blunt and flat, constant " : "blunt, constant ") + std::to_string(radius);
    const ShapePtr made = rounded_or_told(*body, what, constant);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(made->occt()));
    CHECK(made->infos().empty()); // (At the radius asked for, not 0.1 % smaller.)
    CHECK(rounded_edges(*body, *made) == 4);
    CHECK(made->face_count() == body->face_count() + 4);
    for (int f = 0; f < body->face_count(); ++f) {
      CHECK(made->find_faces(body->face_names(f).front()).size() == 1);
    }
    const int picked = body->find_faces(end.face).front();
    for (const std::string& side : end.sides) {
      const double off = ball_off(*body, *made, picked, body->find_edges(side).front(), radius);
      std::printf("wing's end, %s: the ball %.2g mm off\n", what.c_str(), off);
      CHECK(off < 1e-4);
    }
    // The same is taken away above and below. (Integrated to 1e-7: without that the
    // long faces alone are off by more than a hundredth of what is taken.)
    GProp_GProps before, after;
    BRepGProp::VolumeProperties(body->occt(), before, 1e-7, true);
    BRepGProp::VolumeProperties(made->occt(), after, 1e-7, true);
    const double lost = before.Mass() - after.Mass();
    CHECK(lost > 0.0);
    CHECK(std::abs(after.CentreOfMass().Z() * after.Mass() - before.CentreOfMass().Z() * before.Mass()) < 0.01 * lost);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_face_sets) {
  test::guarded("test_topology_chooses_edges", test::test_topology_chooses_edges);
  test::guarded("test_taper_along_a_face", test::test_taper_along_a_face);
  test::guarded("test_face_narrowing_to_a_point", test::test_face_narrowing_to_a_point);
  if (test::failures == 0) {
    std::puts("test_fillet_face_sets: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}

// (A test of its own: geometry.fillet_wing_end.)
MITCAD_BUNDLED_TEST(fillet_wing_end) {
  test::guarded("test_end_of_a_thin_wing", test::test_end_of_a_thin_wing);
  test::guarded("test_taper_to_a_blunt_trailing_edge", test::test_taper_to_a_blunt_trailing_edge);
  if (test::failures == 0) {
    std::puts("test_fillet_wing_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}

// (A test of its own: geometry.fillet_wing_ridge.)
MITCAD_BUNDLED_TEST(fillet_wing_ridge) {
  test::guarded("test_ridge_to_a_blunt_trailing_edge", test::test_ridge_to_a_blunt_trailing_edge);
  if (test::failures == 0) {
    std::puts("test_fillet_wing_ridge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}

using namespace test;
