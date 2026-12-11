// SPDX-License-Identifier: MIT
// Faces laid flat at their own size (mitcad#4131, Export Face as DXF):
// face_development of a cylinder's half strip across its seam, its full wrap (2 pi R
// wide, opened at its seam), a hole across the seam (half of it at each
// side), a cone frustum (its arcs as long as its circles), a whole cone and
// three quarters of one to their apex (a sector about the chart's origin),
// and a sphere's face refused.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>

#include "check.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/sheet_develop.hpp"
#include "bundled_test.hpp"

namespace {
using namespace mitcad::geometry;

constexpr double kR = 20;
constexpr double kH = 50;

// The shape with its faces that are no plane (those of radius `radius`
// when given) named `name`.
Shape named(const TopoDS_Shape& shape, const std::string& name, double radius = 0) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer e(shape, TopAbs_FACE); e.More(); e.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(e.Current()));
    if (surface.GetType() == GeomAbs_Plane) continue;
    if (radius > 0 && (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - radius) > 1e-9)) {
      continue;
    }
    faces.push_back({e.Current(), {name}});
  }
  CHECK(!faces.empty());
  return Shape(shape, faces);
}

ShapePtr cylinder(const std::string& feature) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = kR;
  spec.c = kH;
  return primitive(spec);
}

ShapePtr cone(const std::string& feature, double base, double top) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cone;
  spec.a = base;
  spec.b = top;
  spec.c = 40;
  return primitive(spec);
}

occ::handle<Geom2d_BSplineCurve> spline_of(const Segment& s) {
  NCollection_Array1<gp_Pnt2d> poles(1, static_cast<int>(s.poles.size()));
  for (std::size_t i = 0; i < s.poles.size(); ++i) poles(static_cast<int>(i) + 1) = s.poles[i];
  NCollection_Array1<double> knots(1, static_cast<int>(s.knots.size()));
  NCollection_Array1<int> mults(1, static_cast<int>(s.knots.size()));
  for (std::size_t i = 0; i < s.knots.size(); ++i) {
    knots(static_cast<int>(i) + 1) = s.knots[i];
    mults(static_cast<int>(i) + 1) = s.multiplicities[i];
  }
  if (s.weights.empty()) return new Geom2d_BSplineCurve(poles, knots, mults, s.degree, s.periodic);
  NCollection_Array1<double> weights(1, static_cast<int>(s.weights.size()));
  for (std::size_t i = 0; i < s.weights.size(); ++i) weights(static_cast<int>(i) + 1) = s.weights[i];
  return new Geom2d_BSplineCurve(poles, weights, knots, mults, s.degree, s.periodic);
}

// Points along an edge of the development.
std::vector<gp_Pnt2d> points_of(const BoundedCurve2& edge) {
  const Segment& s = edge.geometry;
  std::vector<gp_Pnt2d> out;
  constexpr int kAlong = 1024;
  for (int i = 0; i <= kAlong; ++i) {
    const double f = static_cast<double>(i) / kAlong;
    if (s.kind == SegmentKind::Line) {
      out.emplace_back(s.start.XY() + (s.end.XY() - s.start.XY()) * f);
    } else if (s.kind == SegmentKind::Arc) {
      const double a = s.start_angle + (s.end_angle - s.start_angle) * f;
      out.emplace_back(s.center.X() + s.radius * std::cos(a), s.center.Y() + s.radius * std::sin(a));
    } else if (s.kind == SegmentKind::BSpline) {
      const occ::handle<Geom2d_BSplineCurve> curve = spline_of(s);
      out.push_back(curve->Value(curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * f));
    }
  }
  return out;
}

// The box of every edge's points.
struct Box2 {
  double x0 = 1e300, x1 = -1e300, y0 = 1e300, y1 = -1e300;
};

Box2 box_of(const SheetFaceDevelopment& developed) {
  Box2 box;
  for (const auto& face : developed.faces) {
    for (const auto& edge : face) {
      for (const gp_Pnt2d& p : points_of(edge)) {
        box.x0 = std::min(box.x0, p.X());
        box.x1 = std::max(box.x1, p.X());
        box.y0 = std::min(box.y0, p.Y());
        box.y1 = std::max(box.y1, p.Y());
      }
    }
  }
  return box;
}

int count(const SheetFaceDevelopment& developed, SegmentKind kind) {
  int n = 0;
  for (const auto& face : developed.faces) {
    for (const auto& edge : face) n += edge.geometry.kind == kind ? 1 : 0;
  }
  return n;
}

// Lines of the development with no other line in the same place (a seam
// inside a face comes as two lines in one place, which the model leaves
// out of the outline).
std::vector<Segment> unpaired_lines(const SheetFaceDevelopment& developed) {
  std::vector<Segment> lines;
  for (const auto& face : developed.faces) {
    for (const auto& edge : face) {
      if (edge.geometry.kind == SegmentKind::Line) lines.push_back(edge.geometry);
    }
  }
  std::vector<Segment> out;
  for (std::size_t i = 0; i < lines.size(); ++i) {
    bool paired = false;
    for (std::size_t j = 0; j < lines.size() && !paired; ++j) {
      if (j == i) continue;
      const Segment &a = lines[i], &b = lines[j];
      paired = (a.start.Distance(b.start) < 1e-6 && a.end.Distance(b.end) < 1e-6) ||
               (a.start.Distance(b.end) < 1e-6 && a.end.Distance(b.start) < 1e-6);
    }
    if (!paired) out.push_back(lines[i]);
  }
  return out;
}

// Half of the cylinder (x above 0, across the seam where the primitive
// has it): a strip 20 pi by 50.
void half_strip() {
  const TopoDS_Shape half =
      BRepAlgoAPI_Common(cylinder("F1")->occt(), BRepPrimAPI_MakeBox(gp_Pnt(0, -30, -1), 30, 60, kH + 2).Shape())
          .Shape();
  const SheetFaceDevelopment developed = face_development(named(half, "Q:side", kR), "Q:side");
  CHECK(!developed.cone);
  CHECK(!developed.closed);
  CHECK_NEAR(developed.neutral_radius, kR);
  CHECK_NEAR(developed.turn, test::kPi);
  CHECK(count(developed, SegmentKind::Line) >= 4);
  const Box2 box = box_of(developed);
  CHECK(std::abs(box.x0) < 1e-9);
  CHECK_NEAR(box.x1, kR * test::kPi);
  CHECK_NEAR(box.y1 - box.y0, kH);
}

// The whole round face: 2 pi R by 50, opened at its seam (the seam a line
// at each side), at its own radius.
void full_wrap() {
  const ShapePtr rod = cylinder("F2");
  const SheetFaceDevelopment developed = face_development(*rod, "F2:side0");
  CHECK(developed.closed);
  CHECK(!developed.inner_is_front);
  CHECK_NEAR(developed.neutral_radius, kR);
  CHECK(count(developed, SegmentKind::Line) == 4);
  const Box2 box = box_of(developed);
  CHECK(std::abs(box.x0) < 1e-9);
  CHECK_NEAR(box.x1, 2 * test::kPi * kR);
  CHECK_NEAR(box.y1 - box.y0, kH);
  // The same each time.
  const SheetFaceDevelopment again = face_development(*rod, "F2:side0");
  const Box2 second = box_of(again);
  CHECK(second.x0 == box.x0 && second.x1 == box.x1 && second.y0 == box.y0 && second.y1 == box.y1);
}

// A blind hole of radius 5 drilled towards the axis at the middle of the
// seam: the hole reaches asin(5/20) round the axis to each side, so each
// side of the outline has a notch 20 asin(1/4) deep, and the seam's lines
// are 40 long together at each side.
void hole_across_seam() {
  const ShapePtr rod = cylinder("F3");
  const TopoDS_Shape& solid = rod->occt();
  gp_Pnt at;
  bool found = false;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More() && !found; f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Cylinder) continue;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && !found; e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      if (!BRep_Tool::IsClosed(edge, face)) continue;
      const BRepAdaptor_Curve curve(edge);
      at = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2);
      found = true;
    }
  }
  CHECK(found);
  const gp_Dir out(at.X(), at.Y(), 0);
  const TopoDS_Shape tool =
      BRepPrimAPI_MakeCylinder(gp_Ax2(at.Translated(10 * gp_Vec(out)), out.Reversed()), 5, 20).Shape();
  const TopoDS_Shape drilled = BRepAlgoAPI_Cut(solid, tool).Shape();
  const SheetFaceDevelopment developed = face_development(named(drilled, "S:side", kR), "S:side");
  CHECK(developed.closed);
  const double w = 2 * test::kPi * kR;
  const double notch = kR * std::asin(5 / kR);
  double left = 0, right = 0, deepest_left = 0, deepest_right = w;
  int curves = 0;
  for (const auto& face : developed.faces) {
    for (const auto& edge : face) {
      const Segment& s = edge.geometry;
      if (s.kind == SegmentKind::Line) {
        if (std::abs(s.start.X()) < 1e-7 && std::abs(s.end.X()) < 1e-7) left += s.start.Distance(s.end);
        if (std::abs(s.start.X() - w) < 1e-7 && std::abs(s.end.X() - w) < 1e-7) right += s.start.Distance(s.end);
        continue;
      }
      ++curves;
      for (const gp_Pnt2d& p : points_of(edge)) {
        if (p.X() < w / 2) {
          deepest_left = std::max(deepest_left, p.X());
        } else {
          deepest_right = std::min(deepest_right, p.X());
        }
      }
    }
  }
  CHECK(curves >= 2);
  CHECK_NEAR(left, kH - 10);
  CHECK_NEAR(right, kH - 10);
  CHECK_NEAR_TOL(deepest_left, notch, 1e-4);
  CHECK_NEAR_TOL(w - deepest_right, notch, 1e-4);
  const Box2 box = box_of(developed);
  CHECK(std::abs(box.x0) < 1e-7);
  CHECK_NEAR(box.x1, w);
}

// A frustum of radii 30 and 60, 40 high (half angle asin 0.6): about its
// own apex 40 below the base, arcs of radius 50 and 100 over 1.2 pi (60 pi
// and 120 pi long, the circles' lengths), the seam two lines of 50.
void cone_frustum() {
  const SheetFaceDevelopment developed = face_development(*cone("F4", 30, 60), "F4:side0");
  CHECK(developed.cone);
  CHECK(developed.closed);
  CHECK_NEAR(developed.half_angle, std::asin(0.6));
  CHECK(std::abs(developed.origin.Z() + 40) < 1e-9);
  std::vector<double> arcs;
  int lines = 0;
  for (const auto& edge : developed.faces.front()) {
    const Segment& s = edge.geometry;
    if (s.kind == SegmentKind::Arc) {
      CHECK(s.center.Distance(gp_Pnt2d(0, 0)) < 1e-9);
      arcs.push_back(s.radius * std::abs(s.end_angle - s.start_angle));
    } else if (s.kind == SegmentKind::Line) {
      ++lines;
      CHECK_NEAR(s.start.Distance(s.end), 50);
    }
  }
  std::sort(arcs.begin(), arcs.end());
  CHECK(arcs.size() == 2);
  CHECK(lines == 2);
  if (arcs.size() == 2) {
    CHECK_NEAR(arcs[0], 60 * test::kPi);
    CHECK_NEAR(arcs[1], 120 * test::kPi);
  }
}

// A cone of radius 30 at its base and 40 high to its apex (slant 50),
// whole and with a quarter cut away (x and y below 0, three quarters of a
// turn left, the seam inside where the primitive has it at x > 0): a
// sector of radius 50 about the chart's origin, its arcs as long as the
// face's base edges, two lines of 50 from the origin at its sides. The
// sheet's development still refuses the apex.
void cones_to_their_apex() {
  const ShapePtr whole = cone("F5", 30, 0);
  bool refused = false;
  try {
    (void)sheet_face_development(*whole, {"F5:side0"}, 1, 2);
  } catch (const std::exception&) {
    refused = true;
  }
  CHECK(refused);
  const TopoDS_Shape three_quarters =
      BRepAlgoAPI_Cut(whole->occt(), BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, -1), 40, 40, 42).Shape()).Shape();
  struct Case {
    const char* what;
    Shape shape;
    std::string face;
    double turn;
  };
  const std::vector<Case> cases{{"whole", *whole, "F5:side0", 2 * test::kPi},
                                {"three quarters", named(three_quarters, "T:side"), "T:side", 1.5 * test::kPi}};
  for (const Case& c : cases) {
    std::printf("cone to its apex, %s\n", c.what);
    const SheetFaceDevelopment developed = face_development(c.shape, c.face);
    CHECK(developed.cone);
    CHECK_NEAR(developed.turn, c.turn);
    double arcs = 0;
    for (const auto& face : developed.faces) {
      for (const auto& edge : face) {
        const Segment& s = edge.geometry;
        CHECK(s.kind == SegmentKind::Arc || s.kind == SegmentKind::Line);
        if (s.kind == SegmentKind::Arc) {
          CHECK_NEAR(s.radius, 50);
          CHECK(s.center.Distance(gp_Pnt2d(0, 0)) < 1e-9);
          arcs += s.radius * std::abs(s.end_angle - s.start_angle);
        } else if (s.kind == SegmentKind::Line) {
          // Every line runs from the apex, 50 long.
          CHECK_NEAR(s.start.Distance(s.end), 50);
          const double nearer = std::min(s.start.Distance(gp_Pnt2d(0, 0)), s.end.Distance(gp_Pnt2d(0, 0)));
          CHECK(nearer < 1e-6);
        }
      }
    }
    CHECK_NEAR(arcs, 30 * c.turn);
    // Its two sides, the sector's angle (the turn times sin a) apart; a
    // seam inside it comes twice in one place.
    const std::vector<Segment> sides = unpaired_lines(developed);
    CHECK(sides.size() == 2);
    if (sides.size() == 2) {
      const auto outer = [](const Segment& s) { return s.start.Distance(gp_Pnt2d(0, 0)) > 1 ? s.start : s.end; };
      const gp_Pnt2d a = outer(sides[0]), b = outer(sides[1]);
      // The chord between their far ends: 2 * 50 * sin(sector / 2).
      CHECK_NEAR(a.Distance(b), 100 * std::abs(std::sin(0.6 * c.turn / 2)));
    }
  }
}

// A ball's face bends two ways: refused.
void sphere_refused() {
  PrimitiveSpec ball;
  ball.feature = "F6";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = 10;
  bool refused = false;
  try {
    (void)face_development(*primitive(ball), "F6:side0");
  } catch (const std::exception&) {
    refused = true;
  }
  CHECK(refused);
}
} // namespace

MITCAD_BUNDLED_TEST(face_development) {
  test::guarded("half strip", half_strip);
  test::guarded("full wrap", full_wrap);
  test::guarded("hole across the seam", hole_across_seam);
  test::guarded("cone frustum", cone_frustum);
  test::guarded("cones to their apex", cones_to_their_apex);
  test::guarded("sphere refused", sphere_refused);
  if (test::failures == 0) std::puts("test_face_development: all checks passed");
  return test::failures == 0 ? 0 : 1;
}
