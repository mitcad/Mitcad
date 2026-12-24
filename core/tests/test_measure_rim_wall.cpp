// SPDX-License-Identifier: MIT
// Measure's wall of a rim that is no circle (`analysis_measure`,
// mitcad#6404), on synthetic bodies:
//   - a 6.2 mm hole out of a ball of radius 6.5 mm, its axis 0.1 mm off the
//     ball's centre: the hole's radius 3.1 mm within 1e-6 mm, no circle, the
//     rim's own length; the same with every face and edge stored as splines;
//   - a 6 mm hole that leaves a plane 30 degrees off square (an ellipse):
//     3 mm;
//   - two crossing holes, and an elbow of two equal cylinders that meet in
//     one closed ellipse: no wall, the length alone;
//   - rims that are true circles: their circle as before, no wall;
//   - a ball's cut into the side of a shaft, whose edge does not go round
//     the shaft: no wall.

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bridge/analysis.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/kernel/analysis.h"
#include "rust/cxx.h"

namespace {

using mitcad::bridge::AnalysisMeasure;
using mitcad::geometry::Shape;

constexpr double kPi = 3.14159265358979323846;

int failures = 0;

void check(bool condition, const char* expression, const std::string& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_measure_rim_wall.cpp:%d: %s: check failed: %s\n", line, what.c_str(), expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, what, __LINE__)

// The body with a name for every face, so that its edges have names too.
Shape named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer face(body, TopAbs_FACE); face.More(); face.Next()) {
    faces.push_back({face.Current(), {"F1:side" + std::to_string(faces.size())}});
  }
  return Shape(body, faces);
}

TopoDS_Shape drilled(const TopoDS_Shape& body, const gp_Ax2& axes, double radius, double depth) {
  return BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(axes, radius, depth).Shape()).Shape();
}

struct Rims {
  std::vector<int> circles; // round edges beside a cylindrical face
  std::vector<int> one;     // other edges beside one cylindrical face
  std::vector<int> two;     // other edges between two cylindrical faces
};

bool cylindrical(const Shape& shape, int face) {
  const char* kind = face >= 0 ? mitcad::geometry::analytic_kind(shape.face(face)) : nullptr;
  return kind != nullptr && std::string(kind) == "cylinder";
}

Rims rims_of(const Shape& shape) {
  Rims result;
  for (int i = 0; i < shape.edge_count(); ++i) {
    const std::array<int, 2> beside = shape.edge_faces(i);
    if (BRep_Tool::Degenerated(shape.edge(i)) || beside[0] == beside[1]) {
      continue; // a pole or a seam
    }
    const int cylinders = (cylindrical(shape, beside[0]) ? 1 : 0) + (cylindrical(shape, beside[1]) ? 1 : 0);
    if (cylinders == 0) {
      continue;
    }
    if (mitcad::geometry::edge_circle(shape.edge(i))) {
      result.circles.push_back(i);
    } else {
      (cylinders == 1 ? result.one : result.two).push_back(i);
    }
  }
  return result;
}

bool closed(const Shape& shape, int edge) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(shape.edge(edge), first, last);
  return !first.IsNull() && first.IsSame(last);
}

// The edge measured by its name, as a pick is.
AnalysisMeasure measured(const Shape& shape, int edge, const std::string& what) {
  const std::string& name = shape.edge_name(edge);
  CHECK(!name.empty());
  const AnalysisMeasure found = mitcad::bridge::analysis_measure(shape, rust::Str(name));
  CHECK(std::string(found.kind) == "edge");
  CHECK(found.has_length && found.length > 0.0);
  return found;
}

// The body's one rim that is no circle has the hole's radius and none of a
// circle's values.
AnalysisMeasure wall_found(const Shape& shape, double radius, const std::string& what) {
  const Rims rims = rims_of(shape);
  CHECK(rims.one.size() == 1);
  CHECK(rims.two.empty());
  if (rims.one.size() != 1) {
    return AnalysisMeasure{};
  }
  const AnalysisMeasure found = measured(shape, rims.one.front(), what);
  CHECK(closed(shape, rims.one.front()));
  CHECK(found.has_wall);
  CHECK(std::abs(found.wall_radius - radius) < 1e-6);
  CHECK(!found.has_circle);
  std::printf("measure_rim_wall: %s: radius %.9f, length %.6f\n", what.c_str(), found.wall_radius, found.length);
  return found;
}

void no_wall(const Shape& shape, const std::vector<int>& edges, const std::string& what) {
  CHECK(!edges.empty());
  for (const int edge : edges) {
    const AnalysisMeasure found = measured(shape, edge, what);
    CHECK(!found.has_wall);
    CHECK(!found.has_circle);
    std::printf("measure_rim_wall: %s: no wall, %s edge of length %.6f\n", what.c_str(),
                closed(shape, edge) ? "a closed" : "an open", found.length);
  }
}

void circles_stay(const Shape& shape, double radius, std::size_t count, const std::string& what) {
  const Rims rims = rims_of(shape);
  std::size_t of_radius = 0;
  for (const int edge : rims.circles) {
    const AnalysisMeasure found = measured(shape, edge, what);
    CHECK(found.has_circle);
    CHECK(!found.has_wall);
    if (std::abs(found.radius - radius) < 1e-6 && std::abs(found.sweep - 2.0 * kPi) < 1e-6) {
      ++of_radius;
    }
  }
  CHECK(of_radius == count);
}

} // namespace

MITCAD_BUNDLED_TEST(measure_rim_wall) {
  // The reported sizes: the hole comes in along +Y, away from the ball's
  // seam at +X and its poles, and ends inside it.
  const TopoDS_Shape ball =
      BRepPrimAPI_MakeSphere(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 6.5).Shape();
  const TopoDS_Shape holed = drilled(ball, gp_Ax2(gp_Pnt(0.1, -10, 0), gp_Dir(0, 1, 0), gp_Dir(1, 0, 0)), 3.1, 10.0);
  {
    const std::string what = "a hole out of a ball";
    const AnalysisMeasure rim = wall_found(named(holed), 3.1, what);
    // The line's own length, a little more than the 19.477875 mm round the
    // hole.
    CHECK(std::abs(rim.length - 19.479367) < 1e-3);
    // The hole's flat floor inside the ball is a true circle.
    circles_stay(named(holed), 3.1, 1, "the floor in the ball");
  }
  {
    const std::string what = "a hole out of a ball, stored as splines";
    const AnalysisMeasure rim =
        wall_found(named(BRepBuilderAPI_NurbsConvert(holed, true).Shape()), 3.1, what);
    CHECK(std::abs(rim.length - 19.479367) < 1e-3);
  }

  // A box drilled 30 degrees off square from its top.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -30), gp_Pnt(20, 20, 0)).Shape();
  const double sine = 0.5;
  const double cosine = std::sqrt(0.75);
  const gp_Dir slanted(sine, 0, -cosine);
  {
    const Shape body =
        named(drilled(box, gp_Ax2(gp_Pnt(-10 * sine, 0, 10 * cosine), slanted, gp_Dir(0, 1, 0)), 3.0, 22.0));
    wall_found(body, 3.0, "a hole out of a slanted plane");
  }

  // Two holes that cross: a wide one straight through the box, a narrower
  // one from the side to its axis.
  {
    const TopoDS_Shape wide =
        drilled(box, gp_Ax2(gp_Pnt(0, 0, -35), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 4.0, 40.0);
    const Shape body = named(drilled(wide, gp_Ax2(gp_Pnt(0, -25, -15), gp_Dir(0, 1, 0), gp_Dir(1, 0, 0)), 2.0, 25.0));
    const Rims rims = rims_of(body);
    const std::string what = "two crossing holes";
    CHECK(rims.one.empty());
    no_wall(body, rims.two, what);
    circles_stay(body, 4.0, 2, "the wide hole's ends");
    circles_stay(body, 2.0, 1, "the narrow hole's end");
  }

  // Two equal cylinders cut on a slanted plane and joined there: one closed
  // ellipse that goes once round both.
  {
    const gp_Ax2 cut(gp_Pnt(0, 0, 0), gp_Dir(sine, 0, cosine), gp_Dir(0, 1, 0));
    const gp_Pnt corner = gp_Pnt(0, 0, 0)
                              .Translated(gp_Vec(cut.XDirection()) * -50.0)
                              .Translated(gp_Vec(cut.YDirection()) * -50.0);
    const TopoDS_Shape above =
        BRepPrimAPI_MakeBox(gp_Ax2(corner, cut.Direction(), cut.XDirection()), 100.0, 100.0, 100.0).Shape();
    const TopoDS_Shape bar =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -20), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 3.0, 40.0).Shape();
    const TopoDS_Shape leg = BRepAlgoAPI_Cut(bar, above).Shape();
    gp_Trsf mirror;
    mirror.SetMirror(cut);
    const Shape body = named(BRepAlgoAPI_Fuse(leg, BRepBuilderAPI_Transform(leg, mirror, true).Shape()).Shape());
    const Rims rims = rims_of(body);
    const std::string what = "an elbow of two cylinders";
    CHECK(rims.one.empty());
    CHECK(rims.two.size() == 1 && closed(body, rims.two.front()));
    no_wall(body, rims.two, what);
  }

  // A shaft with a ball's cut in its side: the edge stays on one side.
  {
    const TopoDS_Shape shaft =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 10.0, 40.0).Shape();
    const TopoDS_Shape bite =
        BRepPrimAPI_MakeSphere(gp_Ax2(gp_Pnt(0, -10, 20), gp_Dir(0, 1, 0), gp_Dir(1, 0, 0)), 3.0).Shape();
    const Shape body = named(BRepAlgoAPI_Cut(shaft, bite).Shape());
    const Rims rims = rims_of(body);
    no_wall(body, rims.one, "a ball's cut in a shaft's side");
  }

  if (failures == 0) {
    std::printf("measure_rim_wall: all checks passed\n");
  }
  return failures == 0 ? 0 : 1;
}
