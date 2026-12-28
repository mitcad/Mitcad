// SPDX-License-Identifier: MIT
// Outlines of faces seen along a direction (mitcad#1265): Project of a
// cylinder's or a cone's side face gives the rectangle or the
// trapezoid it is seen as, its seam only where it is on the outline; seen
// along the axis only the circles; a part of a cylinder the generators its
// angle holds; another curved face OCCT's outline, its hidden parts too
// (mitcad#5041). The curves where a face's draft along a direction is 0 (the
// silhouette) or an angle (mitcad#7003): on a B-spline torus, cylinders
// and cones, on the faces within a micrometre, on the side the
// angle's sign says, also of a hole's wall and a mirrored body; on a torus
// about the direction exact circles.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/face_outline.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace test {
namespace {

using mitcad::geometry::ModelCurve;
using mitcad::geometry::ModelCurveKind;
using mitcad::geometry::Shape;

// The comparisons' tolerance (mm).
constexpr double kTolerance = 1e-6;

bool at(const gp_Pnt& p, double x, double y, double z) {
  return p.Distance(gp_Pnt(x, y, z)) <= kTolerance;
}

// A solid's faces named: the first face for which `pick` holds "F1:side",
// the others "F1:other<i>".
template <class Pick>
Shape named(const TopoDS_Shape& solid, Pick pick) {
  std::vector<Shape::NamedFace> faces;
  bool found = false;
  int i = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next(), ++i) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (!found && pick(face)) {
      found = true;
      faces.push_back({face, {"F1:side"}});
    } else {
      faces.push_back({face, {"F1:other" + std::to_string(i)}});
    }
  }
  CHECK(found);
  return Shape(solid, faces);
}

bool is_kind(const TopoDS_Face& face, GeomAbs_SurfaceType kind) {
  return BRepAdaptor_Surface(face).GetType() == kind;
}

std::vector<ModelCurve> of_kind(const std::vector<ModelCurve>& curves, ModelCurveKind kind) {
  std::vector<ModelCurve> out;
  for (const ModelCurve& c : curves) {
    if (c.kind == kind) {
      out.push_back(c);
    }
  }
  return out;
}

// Whether a line from (x0, z0) to (x1, z1) seen along Y (y anywhere on it,
// as long as it is the same at both ends) is among the lines, either way
// round.
bool has_line_seen_along_y(const std::vector<ModelCurve>& lines, double x0, double z0, double x1, double z1) {
  for (const ModelCurve& c : lines) {
    const auto is = [](const gp_Pnt& p, double x, double z) {
      return std::abs(p.X() - x) <= kTolerance && std::abs(p.Z() - z) <= kTolerance;
    };
    if ((is(c.start, x0, z0) && is(c.end, x1, z1)) || (is(c.start, x1, z1) && is(c.end, x0, z0))) {
      return true;
    }
  }
  return false;
}

// A cylinder of radius r and height h standing on the origin along +Z,
// its seam toward `seam`, seen along +Y (a sketch on the XZ plane): its
// circles seen edge on and its two silhouettes, the rectangle; the seam a
// line of its own only where it is a silhouette.
void check_rectangle(const Shape& shape, double r, double h) {
  const std::vector<ModelCurve> curves = mitcad::geometry::face_outline(shape, "F1:side", gp_Dir(0.0, 1.0, 0.0));
  const std::vector<ModelCurve> lines = of_kind(curves, ModelCurveKind::Line);
  const std::vector<ModelCurve> circles = of_kind(curves, ModelCurveKind::Conic);
  CHECK(curves.size() == 4);
  CHECK(lines.size() == 2);
  CHECK(circles.size() == 2);
  CHECK(has_line_seen_along_y(lines, r, 0.0, r, h));
  CHECK(has_line_seen_along_y(lines, -r, 0.0, -r, h));
  for (const ModelCurve& line : lines) {
    // On the outline: where the cylinder's normal is along X.
    CHECK(std::abs(line.start.Y()) <= kTolerance && std::abs(line.end.Y()) <= kTolerance);
  }
  for (const ModelCurve& c : circles) {
    CHECK_NEAR_TOL(c.major, r, 1e-9);
  }
}

void test_a_cylinder_seen_from_the_side_is_its_rectangle() {
  // The seam toward the view's side (on the outline), toward the viewer (at
  // right angles to it: a line down the middle that is left out) and in
  // between.
  for (const gp_Dir& seam : {gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(-0.6, 0.8, 0.0)}) {
    const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), seam);
    const Shape shape = named(BRepPrimAPI_MakeCylinder(axes, 31.6, 200.0).Shape(),
                              [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cylinder); });
    check_rectangle(shape, 31.6, 200.0);
  }
}

void test_a_cone_seen_from_the_side_is_its_trapezoid() {
  // Radius 10 at the base, 5 at the top, 50 high; the seam toward the
  // viewer.
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0));
  const Shape shape = named(BRepPrimAPI_MakeCone(axes, 10.0, 5.0, 50.0).Shape(),
                            [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cone); });
  const std::vector<ModelCurve> curves = mitcad::geometry::face_outline(shape, "F1:side", gp_Dir(0.0, 1.0, 0.0));
  const std::vector<ModelCurve> lines = of_kind(curves, ModelCurveKind::Line);
  CHECK(curves.size() == 4);
  CHECK(of_kind(curves, ModelCurveKind::Conic).size() == 2);
  CHECK(lines.size() == 2);
  CHECK(has_line_seen_along_y(lines, 10.0, 0.0, 5.0, 50.0));
  CHECK(has_line_seen_along_y(lines, -10.0, 0.0, -5.0, 50.0));
}

void test_a_round_face_seen_along_its_axis_is_its_circles() {
  // Seen along Z (a sketch on XY): the two circles, no silhouettes, and the
  // seam, seen end on, left out.
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const Shape cylinder = named(BRepPrimAPI_MakeCylinder(axes, 10.0, 50.0).Shape(),
                               [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cylinder); });
  for (const gp_Dir& along : {gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 0.0, -1.0)}) {
    const std::vector<ModelCurve> curves = mitcad::geometry::face_outline(cylinder, "F1:side", along);
    CHECK(curves.size() == 2);
    CHECK(of_kind(curves, ModelCurveKind::Conic).size() == 2);
  }
  const Shape cone = named(BRepPrimAPI_MakeCone(axes, 10.0, 5.0, 50.0).Shape(),
                           [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cone); });
  const std::vector<ModelCurve> curves = mitcad::geometry::face_outline(cone, "F1:side", gp_Dir(0.0, 0.0, 1.0));
  CHECK(curves.size() == 2);
  CHECK(of_kind(curves, ModelCurveKind::Conic).size() == 2);
  // Seen almost along the axis, from inside the cone's angle (its half
  // angle is atan(5 / 50)): no silhouettes either.
  const gp_Dir steep(0.05, 0.0, 1.0);
  const TopoDS_Face& side = cone.face(cone.find_faces("F1:side").front());
  CHECK(mitcad::geometry::face_silhouettes(side, steep).empty());
}

void test_a_part_of_a_cylinder_has_the_generators_its_angle_holds() {
  // A half cylinder from +X through +Y to -X (its angle 0 to pi).
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const Shape half = named(BRepPrimAPI_MakeCylinder(axes, 10.0, 50.0, kPi).Shape(),
                           [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cylinder); });
  const TopoDS_Face& face = half.face(half.find_faces("F1:side").front());
  // Seen along X: one generator inside its angle, at +Y.
  const std::vector<ModelCurve> one = mitcad::geometry::face_silhouettes(face, gp_Dir(1.0, 0.0, 0.0));
  CHECK(one.size() == 1);
  CHECK(!one.empty() && one[0].kind == ModelCurveKind::Line &&
        ((at(one[0].start, 0.0, 10.0, 0.0) && at(one[0].end, 0.0, 10.0, 50.0)) ||
         (at(one[0].start, 0.0, 10.0, 50.0) && at(one[0].end, 0.0, 10.0, 0.0))));
  // Its outline seen along X: the arcs, its two straight sides and the
  // generator.
  const std::vector<ModelCurve> outline = mitcad::geometry::face_outline(half, "F1:side", gp_Dir(1.0, 0.0, 0.0));
  CHECK(of_kind(outline, ModelCurveKind::Line).size() == 3);
  CHECK(of_kind(outline, ModelCurveKind::Conic).size() == 2);
  // Seen along Y: the two generators are its straight sides, which the
  // outline lists once.
  CHECK(mitcad::geometry::face_silhouettes(face, gp_Dir(0.0, 1.0, 0.0)).size() == 2);
  const std::vector<ModelCurve> sides = mitcad::geometry::face_outline(half, "F1:side", gp_Dir(0.0, 1.0, 0.0));
  CHECK(sides.size() == 4);
  CHECK(has_line_seen_along_y(of_kind(sides, ModelCurveKind::Line), 10.0, 0.0, 10.0, 50.0));
  CHECK(has_line_seen_along_y(of_kind(sides, ModelCurveKind::Line), -10.0, 0.0, -10.0, 50.0));
  // A quarter (0 to pi/2) seen along (1, 1, 0): its generators would be at
  // 3pi/4 and -pi/4, off the face.
  const Shape quarter = named(BRepPrimAPI_MakeCylinder(axes, 10.0, 50.0, kPi / 2.0).Shape(),
                              [](const TopoDS_Face& candidate) { return is_kind(candidate, GeomAbs_Cylinder); });
  const TopoDS_Face& piece = quarter.face(quarter.find_faces("F1:side").front());
  CHECK(mitcad::geometry::face_silhouettes(piece, gp_Dir(1.0, 1.0, 0.0)).empty());
}

void test_a_cylinder_cut_slanted_is_clipped_to_its_boundary() {
  // A cylinder cut by a plane through its top at 45 degrees (z = 40 + x):
  // seen along Y, each silhouette runs from the base to the cut, 30 high
  // at x = -10 and 50 at x = 10.
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(axes, 10.0, 80.0).Shape();
  // What lies above the plane: a wide cylinder standing on it, along its
  // normal, that holds everything of the first one above it.
  const gp_Ax2 tilted(gp_Pnt(0.0, 0.0, 40.0), gp_Dir(-1.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 1.0));
  const TopoDS_Shape above = BRepPrimAPI_MakeCylinder(tilted, 100.0, 100.0).Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(cylinder, above).Shape();
  const Shape shape = named(cut, [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_Cylinder); });
  const TopoDS_Face& side = shape.face(shape.find_faces("F1:side").front());
  const std::vector<ModelCurve> lines = mitcad::geometry::face_silhouettes(side, gp_Dir(0.0, 1.0, 0.0));
  CHECK(lines.size() == 2);
  CHECK(has_line_seen_along_y(lines, 10.0, 0.0, 10.0, 50.0));
  CHECK(has_line_seen_along_y(lines, -10.0, 0.0, -10.0, 30.0));
}

// Points along a curve (a line, a conic or a B-spline), its ends included.
std::vector<gp_Pnt> points_along(const ModelCurve& c) {
  constexpr int kSteps = 16;
  std::vector<gp_Pnt> points;
  if (c.kind == ModelCurveKind::Line) {
    for (int i = 0; i <= kSteps; ++i) {
      points.emplace_back(c.start.XYZ() + (c.end.XYZ() - c.start.XYZ()) * (i / static_cast<double>(kSteps)));
    }
  } else if (c.kind == ModelCurveKind::Conic) {
    const gp_Vec x(c.x_axis);
    const gp_Vec y = gp_Vec(c.normal).Crossed(x);
    for (int i = 0; i <= kSteps; ++i) {
      const double t = c.first + (c.last - c.first) * (i / static_cast<double>(kSteps));
      points.push_back(c.center.Translated(x * (c.major * std::cos(t)) + y * (c.minor * std::sin(t))));
    }
  } else if (c.kind == ModelCurveKind::BSpline && !c.poles.empty()) {
    std::vector<double> distinct;
    std::vector<int> mults;
    for (const double k : c.knots) {
      if (!distinct.empty() && std::abs(k - distinct.back()) <= 1e-12) {
        ++mults.back();
      } else {
        distinct.push_back(k);
        mults.push_back(1);
      }
    }
    NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
    for (std::size_t i = 0; i < c.poles.size(); ++i) {
      poles.SetValue(static_cast<int>(i) + 1, c.poles[i]);
    }
    NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
    NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
    for (std::size_t i = 0; i < distinct.size(); ++i) {
      knots.SetValue(static_cast<int>(i) + 1, distinct[i]);
      multiplicities.SetValue(static_cast<int>(i) + 1, mults[i]);
    }
    occ::handle<Geom_BSplineCurve> spline;
    if (c.weights.empty()) {
      spline = new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
    } else {
      NCollection_Array1<double> weights(1, static_cast<int>(c.weights.size()));
      for (std::size_t i = 0; i < c.weights.size(); ++i) {
        weights.SetValue(static_cast<int>(i) + 1, c.weights[i]);
      }
      spline = new Geom_BSplineCurve(poles, weights, knots, multiplicities, c.degree);
    }
    const double first = spline->FirstParameter();
    const double last = spline->LastParameter();
    for (int i = 0; i <= kSteps; ++i) {
      points.push_back(spline->Value(first + (last - first) * (i / static_cast<double>(kSteps))));
    }
  }
  return points;
}

// Whether a curve's points lie on the face's surface (within off_surface,
// mm) where its normal is at right angles to the view (the cosine between
// them within off_square): an outline.
bool on_outline(const ModelCurve& c, const TopoDS_Face& face, const gp_Dir& view, double off_surface,
                double off_square) {
  const std::vector<gp_Pnt> points = points_along(c);
  if (points.empty()) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double from_surface = 0.0;
  double from_square = 0.0;
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0) {
      return false;
    }
    from_surface = std::max(from_surface, projection.LowerDistance());
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, at, du, dv);
    const gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() > 1e-12) {
      from_square = std::max(from_square, std::abs(normal.Normalized().Dot(gp_Vec(view))));
    }
  }
  std::printf("an outline: off the surface by at most %.2e mm, its normal off square by %.2e\n", from_surface,
              from_square);
  return from_surface <= off_surface && from_square <= off_square;
}

void test_a_free_form_faces_outline_is_its_contour_whole() {
  // Another curved face (mitcad#5041): the contour lines where its normal
  // is at right angles to the view, seen and hidden parts alike. A torus
  // as a B-spline face (a free-form face) seen slanted: its outer outline
  // runs round it, partly behind the torus's near side; all of it is
  // there, on the surface, the normal square to the view along it.
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(20.0, 5.0).Shape();
  const TopoDS_Shape nurbs = BRepBuilderAPI_NurbsConvert(torus, true).Shape();
  const Shape shape = named(nurbs, [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_BSplineSurface); });
  const TopoDS_Face& face = shape.face(shape.find_faces("F1:side").front());
  const gp_Dir view(0.0, std::sin(0.6), std::cos(0.6));
  const std::vector<ModelCurve> curves = mitcad::geometry::face_silhouettes(face, view);
  CHECK(!curves.empty());
  // Near the eye and far from it along the view: the parts the near side
  // hides are kept too.
  double nearest = 0.0;
  double farthest = 0.0;
  for (const ModelCurve& c : curves) {
    // (Not nearer: the kernel walks the contour in steps and fits a B-spline
    // to them; the misses are printed, to set the limits from.)
    CHECK(on_outline(c, face, view, 1e-2, 1e-2));
    for (const gp_Pnt& p : points_along(c)) {
      const double along = gp_Vec(p.XYZ()).Dot(gp_Vec(view));
      nearest = std::max(nearest, along);
      farthest = std::min(farthest, along);
    }
  }
  CHECK(nearest > 5.0);
  CHECK(farthest < -5.0);
  // The face is left as it is: asked again, the same curves.
  CHECK(mitcad::geometry::face_silhouettes(face, view).size() == curves.size());
}

constexpr double kThreeDegrees = kPi / 60.0;

// Whether a curve's points lie on the face's surface (within off_surface,
// mm) where the face's normal out of the material has normal . direction =
// sin(angle) (within off_sine).
bool at_draft(const ModelCurve& c, const TopoDS_Face& face, const gp_Dir& direction, double angle,
              double off_surface, double off_sine) {
  const std::vector<gp_Pnt> points = points_along(c);
  if (points.empty()) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  for (const gp_Pnt& p : points) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > off_surface) {
      return false;
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, at, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    if (!(normal.Magnitude() > 1e-12) ||
        std::abs(normal.Normalized().Dot(gp_Vec(direction)) - std::sin(angle)) > off_sine) {
      return false;
    }
  }
  return true;
}

// Whether the curves run all the way round the Z axis at this radius and
// height, those at another radius left out: no gap of their points as wide
// as a sixth of a turn.
bool round_the_axis(const std::vector<ModelCurve>& curves, double radius, double z, double tolerance) {
  std::vector<double> angles;
  for (const ModelCurve& c : curves) {
    for (const gp_Pnt& p : points_along(c)) {
      if (std::abs(std::hypot(p.X(), p.Y()) - radius) <= tolerance && std::abs(p.Z() - z) <= tolerance) {
        angles.push_back(std::atan2(p.Y(), p.X()));
      }
    }
  }
  if (angles.empty()) {
    return false;
  }
  std::sort(angles.begin(), angles.end());
  double gap = angles.front() + 2.0 * kPi - angles.back();
  for (std::size_t i = 1; i < angles.size(); ++i) {
    gap = std::max(gap, angles[i] - angles[i - 1]);
  }
  return gap < kPi / 3.0;
}

void test_the_isoclines_of_a_b_spline_torus() {
  // mitcad#7003: along its axis a torus (20 and 5) made a B-spline face has
  // two silhouettes, circles of radius 25 and 15 at height 0; where its
  // draft is 3 degrees they are at height 5 sin 3 and radius 20 +- 5 cos 3,
  // and where it is -3 degrees as far below.
  const TopoDS_Shape nurbs =
      BRepBuilderAPI_NurbsConvert(BRepPrimAPI_MakeTorus(20.0, 5.0).Shape(), true).Shape();
  const Shape shape = named(nurbs, [](const TopoDS_Face& face) { return is_kind(face, GeomAbs_BSplineSurface); });
  const TopoDS_Face& face = shape.face(shape.find_faces("F1:side").front());
  const gp_Dir up(0.0, 0.0, 1.0);
  for (const double angle : {0.0, kThreeDegrees, -kThreeDegrees}) {
    const std::vector<ModelCurve> curves = mitcad::geometry::isoclines(shape, {"F1:side"}, up, angle);
    CHECK(curves.size() >= 2);
    for (const ModelCurve& c : curves) {
      CHECK(at_draft(c, face, up, angle, 1e-6, 1e-5));
    }
    const double z = 5.0 * std::sin(angle);
    CHECK(round_the_axis(curves, 20.0 + 5.0 * std::cos(angle), z, 1e-4));
    CHECK(round_the_axis(curves, 20.0 - 5.0 * std::cos(angle), z, 1e-4));
    // No names: every face of the shape, the same curves.
    CHECK(mitcad::geometry::isoclines(shape, {}, up, angle).size() == curves.size());
  }
  // A large one, seen slanted: still within a tenth of a micrometre or so,
  // where the outline edges of the hidden lines may be 0.05 mm off it.
  const TopoDS_Shape large =
      BRepBuilderAPI_NurbsConvert(BRepPrimAPI_MakeTorus(200.0, 50.0).Shape(), true).Shape();
  const Shape ring = named(large, [](const TopoDS_Face& f) { return is_kind(f, GeomAbs_BSplineSurface); });
  const TopoDS_Face& side = ring.face(ring.find_faces("F1:side").front());
  const gp_Dir slanted(0.0, std::sin(0.6), std::cos(0.6));
  for (const double angle : {0.0, kThreeDegrees}) {
    const std::vector<ModelCurve> curves = mitcad::geometry::face_isoclines(side, slanted, angle);
    CHECK(!curves.empty());
    for (const ModelCurve& c : curves) {
      CHECK(at_draft(c, side, slanted, angle, 1e-4, 1e-5));
    }
  }
}

void test_the_isoclines_round_the_axis_are_circles() {
  // mitcad#7003: on a torus (20 and 5) about the direction the curves are
  // exact circles, not a fit: whole on the ring, arcs of a quarter turn on a
  // quarter of it.
  const auto round = [](const TopoDS_Face& f) { return is_kind(f, GeomAbs_Torus); };
  const gp_Dir up(0.0, 0.0, 1.0);
  for (const double turn : {2.0 * kPi, 0.5 * kPi}) {
    const Shape ring = named(BRepPrimAPI_MakeTorus(20.0, 5.0, turn).Shape(), round);
    for (const double angle : {kThreeDegrees, -kThreeDegrees}) {
      const std::vector<ModelCurve> curves = mitcad::geometry::isoclines(ring, {"F1:side"}, up, angle);
      double outer = 0.0;
      double inner = 0.0;
      for (const ModelCurve& c : curves) {
        CHECK(c.kind == ModelCurveKind::Conic);
        CHECK(c.normal.IsParallel(up, 1e-12));
        CHECK(c.center.Distance(gp_Pnt(0.0, 0.0, 5.0 * std::sin(angle))) <= 1e-9);
        CHECK_NEAR_TOL(c.minor, c.major, 1e-12);
        CHECK_NEAR_TOL(std::abs(c.major - 20.0), 5.0 * std::cos(angle), 1e-9);
        (c.major > 20.0 ? outer : inner) += c.last - c.first;
      }
      CHECK_NEAR_TOL(outer, turn, 1e-6);
      CHECK_NEAR_TOL(inner, turn, 1e-6);
    }
  }
}

void test_the_isoclines_of_cylinders_and_cones() {
  // Lying along X: a cylinder's generators at y = +-10, z = 0, and where the
  // draft is 3 degrees at height 10 sin 3 on its upper half.
  const gp_Dir up(0.0, 0.0, 1.0);
  const gp_Ax2 lying(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape solid = BRepPrimAPI_MakeCylinder(lying, 10.0, 50.0).Shape();
  const auto round = [](const TopoDS_Face& f) { return is_kind(f, GeomAbs_Cylinder); };
  // The same body mirrored in the XY plane, whose surfaces are left-handed.
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), up));
  const TopoDS_Shape mirrored = BRepBuilderAPI_Transform(solid, mirror, true).Shape();
  for (const TopoDS_Shape& body : {solid, mirrored}) {
    const Shape shape = named(body, round);
    for (const double angle : {0.0, kThreeDegrees, -kThreeDegrees}) {
      const std::vector<ModelCurve> lines = mitcad::geometry::isoclines(shape, {"F1:side"}, up, angle);
      CHECK(lines.size() == 2);
      double sides = 0.0;
      for (const ModelCurve& line : lines) {
        CHECK(line.kind == ModelCurveKind::Line);
        CHECK_NEAR_TOL(line.start.Distance(line.end), 50.0, 1e-9);
        for (const gp_Pnt& p : {line.start, line.end}) {
          CHECK_NEAR_TOL(p.Z(), 10.0 * std::sin(angle), 1e-9);
          CHECK_NEAR_TOL(std::abs(p.Y()), 10.0 * std::cos(angle), 1e-9);
        }
        sides += line.start.Y();
      }
      // One on each side.
      CHECK_NEAR_TOL(sides, 0.0, 1e-9);
    }
  }
  // A hole's wall faces the axis: where its draft is 3 degrees it is below.
  const TopoDS_Shape tube =
      BRepAlgoAPI_Cut(solid, BRepPrimAPI_MakeCylinder(
                                 gp_Ax2(gp_Pnt(-1.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 8.0,
                                 52.0)
                                 .Shape())
          .Shape();
  const Shape bored = named(tube, [](const TopoDS_Face& f) {
    const BRepAdaptor_Surface surface(f);
    return surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - 8.0) < 1e-9;
  });
  const std::vector<ModelCurve> inside = mitcad::geometry::isoclines(bored, {"F1:side"}, up, kThreeDegrees);
  CHECK(inside.size() == 2);
  for (const ModelCurve& line : inside) {
    CHECK_NEAR_TOL(line.start.Z(), -8.0 * std::sin(kThreeDegrees), 1e-9);
  }
  // A cone lying along X, 10 to 5 over 50.
  const Shape lying_cone = named(BRepPrimAPI_MakeCone(lying, 10.0, 5.0, 50.0).Shape(),
                                 [](const TopoDS_Face& f) { return is_kind(f, GeomAbs_Cone); });
  const TopoDS_Face& cone = lying_cone.face(lying_cone.find_faces("F1:side").front());
  for (const double angle : {0.0, kThreeDegrees}) {
    const std::vector<ModelCurve> lines = mitcad::geometry::face_isoclines(cone, up, angle);
    CHECK(lines.size() == 2);
    for (const ModelCurve& line : lines) {
      CHECK(at_draft(line, cone, up, angle, 1e-9, 1e-9));
    }
  }
  // Standing, its draft is the same everywhere: no curve, at that angle
  // either; nor has a cylinder along the direction, nor a plane.
  const Shape standing = named(BRepPrimAPI_MakeCone(10.0, 5.0, 50.0).Shape(),
                               [](const TopoDS_Face& f) { return is_kind(f, GeomAbs_Cone); });
  CHECK(mitcad::geometry::isoclines(standing, {}, up, std::atan(0.1)).empty());
  CHECK(mitcad::geometry::isoclines(standing, {}, up, 0.0).empty());
  // The wall and its ends of a cylinder standing along the direction.
  const Shape post = named(BRepPrimAPI_MakeCylinder(10.0, 50.0).Shape(), round);
  CHECK(mitcad::geometry::isoclines(post, {}, up, 0.0).empty());
}

} // namespace

void face_outline_tests() {
  guarded("test_a_cylinder_seen_from_the_side_is_its_rectangle", test_a_cylinder_seen_from_the_side_is_its_rectangle);
  guarded("test_a_cone_seen_from_the_side_is_its_trapezoid", test_a_cone_seen_from_the_side_is_its_trapezoid);
  guarded("test_a_round_face_seen_along_its_axis_is_its_circles", test_a_round_face_seen_along_its_axis_is_its_circles);
  guarded("test_a_part_of_a_cylinder_has_the_generators_its_angle_holds",
          test_a_part_of_a_cylinder_has_the_generators_its_angle_holds);
  guarded("test_a_cylinder_cut_slanted_is_clipped_to_its_boundary",
          test_a_cylinder_cut_slanted_is_clipped_to_its_boundary);
  guarded("test_a_free_form_faces_outline_is_its_contour_whole", test_a_free_form_faces_outline_is_its_contour_whole);
  guarded("test_the_isoclines_of_a_b_spline_torus", test_the_isoclines_of_a_b_spline_torus);
  guarded("test_the_isoclines_round_the_axis_are_circles", test_the_isoclines_round_the_axis_are_circles);
  guarded("test_the_isoclines_of_cylinders_and_cones", test_the_isoclines_of_cylinders_and_cones);
}

} // namespace test
