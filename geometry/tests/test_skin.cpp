// SPDX-License-Identifier: MIT
// Curve and surface fitting (P2): interpolation with end derivatives,
// vector fields in a curve's basis, polynomial forms of rational curves and
// Gordon surfaces through curve networks.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "../src/skin.hpp"
#include "check.hpp"
#include "loft_outermost.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using detail::EndDerivatives;

bool near_point(const gp_Pnt& a, const gp_Pnt& b, double tolerance = 1e-9) {
  if (a.Distance(b) <= tolerance) {
    return true;
  }
  std::fprintf(stderr, "(%.12g, %.12g, %.12g) != (%.12g, %.12g, %.12g)\n", a.X(), a.Y(), a.Z(), b.X(), b.Y(),
               b.Z());
  return false;
}

bool near_vec(const gp_Vec& a, const gp_Vec& b, double tolerance = 1e-9) {
  return near_point(gp_Pnt(a.XYZ()), gp_Pnt(b.XYZ()), tolerance);
}

// A whole circle as a non-periodic B-spline starting at angle `seam`.
occ::handle<Geom_BSplineCurve> circle_curve(const gp_Pnt& center, double radius, double seam = 0.0) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(center, gp_Dir(0, 0, 1)), radius);
  occ::handle<Geom_BSplineCurve> curve =
      GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(circle, seam, seam + 2 * kPi));
  if (curve->IsPeriodic()) {
    curve->SetNotPeriodic();
  }
  return curve;
}

occ::handle<Geom_BSplineCurve> line_curve(const gp_Pnt& a, const gp_Pnt& b) {
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles(1) = a;
  poles(2) = b;
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = a.Distance(b);
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 2;
  return new Geom_BSplineCurve(poles, knots, mults, 1);
}

using Curves = std::vector<occ::handle<Geom_Curve>>;

Curves curves(std::initializer_list<occ::handle<Geom_Curve>> list) { return Curves(list); }

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-8);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props, 1.0e-8);
  return props.Mass();
}

// The faces sewn into a solid with its material inside.
TopoDS_Shape sewn_solid(const std::vector<TopoDS_Face>& faces) {
  BRepBuilderAPI_Sewing sewing(1.0e-6);
  for (const TopoDS_Face& face : faces) {
    sewing.Add(face);
  }
  sewing.Perform();
  TopoDS_Shell shell;
  for (TopExp_Explorer s(sewing.SewedShape(), TopAbs_SHELL); s.More(); s.Next()) {
    shell = TopoDS::Shell(s.Current());
  }
  if (shell.IsNull()) {
    throw std::runtime_error("no shell was sewn");
  }
  const TopoDS_Shape solid = BRepBuilderAPI_MakeSolid(shell).Solid();
  return solid;
}

void test_interpolation() {
  // A cubic through four points with its end tangents is reproduced.
  const auto cubic = [](double t) { return gp_Pnt(t, t * t - 2 * t, 0.5 * t * t * t - t); };
  const auto cubic_d1 = [](double t) { return gp_Vec(1, 2 * t - 2, 1.5 * t * t - 1); };
  const std::vector<double> params{0.0, 1.0, 2.5, 4.0};
  std::vector<gp_Pnt> points;
  for (const double t : params) {
    points.push_back(cubic(t));
  }
  EndDerivatives start;
  start.first = cubic_d1(0);
  EndDerivatives end;
  end.first = cubic_d1(4);
  const occ::handle<Geom_BSplineCurve> curve = detail::interpolate_with_ends(points, params, start, end);
  CHECK(curve->Degree() == 3 && curve->NbPoles() == 6);
  for (const double t : {0.3, 1.7, 3.2, 4.0}) {
    CHECK(near_point(curve->Value(t), cubic(t)));
  }
  CHECK(near_vec(curve->DN(0.0, 1), cubic_d1(0)) && near_vec(curve->DN(4.0, 1), cubic_d1(4)));

  // Second derivatives at both ends: degree 5, a quintic reproduced.
  const auto quintic = [](double t) { return gp_Pnt(t, std::pow(t, 5) / 100, t * t); };
  const auto quintic_d1 = [](double t) { return gp_Vec(1, std::pow(t, 4) / 20, 2 * t); };
  const auto quintic_d2 = [](double t) { return gp_Vec(0, std::pow(t, 3) / 5, 2); };
  const std::vector<double> few{0.0, 1.5, 3.0};
  EndDerivatives start2;
  start2.first = quintic_d1(0);
  start2.second = quintic_d2(0);
  EndDerivatives end2;
  end2.first = quintic_d1(3);
  end2.second = quintic_d2(3);
  const occ::handle<Geom_BSplineCurve> fifth = detail::interpolate_with_ends(
      {quintic(0), quintic(1.5), quintic(3)}, few, start2, end2);
  CHECK(fifth->Degree() == 5);
  for (const double t : {0.4, 2.2}) {
    CHECK(near_point(fifth->Value(t), quintic(t)));
  }
  CHECK(near_vec(fifth->DN(3.0, 2), quintic_d2(3), 1e-8));

  // Fewer conditions, lower degree: two points and a start tangent make
  // a parabola (the radius of a Direction loft, 20 - v^2 / 90).
  EndDerivatives up;
  up.first = gp_Vec(0, 0, 1);
  const occ::handle<Geom_BSplineCurve> parabola =
      detail::interpolate_with_ends({gp_Pnt(20, 0, 0), gp_Pnt(10, 0, 30)}, {0.0, 30.0}, up, {});
  CHECK(parabola->Degree() == 2);
  CHECK(near_point(parabola->Value(15), gp_Pnt(20 - 225.0 / 90, 0, 15)));

  // The basis depends only on the parameters and the numbers of
  // derivatives; close parameters still give a regular system.
  const detail::EndInterpolation basis({0.0, 0.001, 50.0}, 2, 2);
  CHECK(basis.degree() == 5 && basis.pole_count() == 7);
  CHECK(throws_with([] { detail::EndInterpolation({0.0, 0.0}, 0, 0); }, "must increase"));
}

// The curve of the piecewise cubic Hermite interpolation of the points.
occ::handle<Geom_BSplineCurve> hermite_curve(const std::vector<gp_Pnt>& points, const std::vector<double>& parameters,
                                             bool periodic) {
  const detail::HermiteInterpolation basis(parameters, periodic);
  std::array<std::vector<double>, 3> coordinates;
  for (int c = 1; c <= 3; ++c) {
    std::vector<double> values;
    for (const gp_Pnt& point : points) {
      values.push_back(point.Coord(c));
    }
    coordinates[static_cast<std::size_t>(c) - 1] = basis.solve(values);
  }
  NCollection_Array1<gp_Pnt> poles(1, basis.pole_count());
  for (int i = 1; i <= basis.pole_count(); ++i) {
    const std::size_t k = static_cast<std::size_t>(i) - 1;
    poles(i) = gp_Pnt(coordinates[0][k], coordinates[1][k], coordinates[2][k]);
  }
  return new Geom_BSplineCurve(poles, basis.knots(), basis.multiplicities(), basis.degree(), periodic);
}

void test_hermite() {
  // Four points a quarter turn apart on a circle of 30, parameters 0 to 3:
  // the first piece is the parabola y = 30 - x^2 / 30 that arrives at the
  // second point with the tangent along the neighbours' chord, the middle
  // piece the cubic Hermite one (the stored ring's centre line).
  const std::vector<gp_Pnt> square{gp_Pnt(30, 0, 0), gp_Pnt(0, 30, 0), gp_Pnt(-30, 0, 0), gp_Pnt(0, -30, 0)};
  const occ::handle<Geom_BSplineCurve> open = hermite_curve(square, {0, 1, 2, 3}, false);
  CHECK(open->Degree() == 3 && open->NbPoles() == 10);
  for (std::size_t i = 0; i < square.size(); ++i) {
    CHECK(near_point(open->Value(static_cast<double>(i)), square[i]));
  }
  const gp_Pnt first = open->Value(0.25);
  CHECK(near_point(first, gp_Pnt(22.5, 30 - 22.5 * 22.5 / 30, 0)));
  CHECK(near_point(open->Value(1.0 + 1.0 / 12.0), gp_Pnt(-2.6909, 29.6007, 0), 5e-3));
  // Periodic: tangent-continuous at the closing point, the diagonal at 18.75.
  const occ::handle<Geom_BSplineCurve> closed = hermite_curve(square, {0, 1, 2, 3, 4}, true);
  CHECK(closed->IsPeriodic() && closed->NbPoles() == 12);
  for (std::size_t i = 0; i < square.size(); ++i) {
    CHECK(near_point(closed->Value(static_cast<double>(i)), square[i]));
  }
  CHECK(near_point(closed->Value(0.5), gp_Pnt(18.75, 18.75, 0)));
  CHECK(near_vec(closed->DN(0.0, 1), gp_Vec(0, 30, 0)) && near_vec(closed->DN(4.0, 1), gp_Vec(0, 30, 0)));
  // Uneven spans: the tangent follows the parabola through three points.
  const std::vector<gp_Pnt> three{gp_Pnt(0, 0, 0), gp_Pnt(1, 1, 0), gp_Pnt(4, 4, 0)};
  const occ::handle<Geom_BSplineCurve> uneven = hermite_curve(three, {0, 1, 3}, false);
  CHECK(uneven->Degree() == 2 && uneven->NbPoles() == 3);
  CHECK(near_point(uneven->Value(2.0), gp_Pnt(7.0 / 3.0, 7.0 / 3.0, 0)));
}

// The curve of the blend between neighbouring points (mitcad#2533) with
// the end derivatives.
occ::handle<Geom_BSplineCurve> blend_curve(const std::vector<gp_Pnt>& points, const std::vector<double>& parameters,
                                           const EndDerivatives& start, const EndDerivatives& end) {
  const detail::BlendInterpolation basis(parameters, start.count(), end.count());
  const auto derivatives = [](const EndDerivatives& at, int c) {
    std::vector<double> d;
    if (at.first) {
      d.push_back(at.first->Coord(c));
    }
    if (at.second) {
      d.push_back(at.second->Coord(c));
    }
    return d;
  };
  std::array<std::vector<double>, 3> coordinates;
  for (int c = 1; c <= 3; ++c) {
    std::vector<double> values;
    for (const gp_Pnt& point : points) {
      values.push_back(point.Coord(c));
    }
    coordinates[static_cast<std::size_t>(c) - 1] = basis.solve(values, derivatives(start, c), derivatives(end, c));
  }
  NCollection_Array1<gp_Pnt> poles(1, basis.pole_count());
  for (int i = 1; i <= basis.pole_count(); ++i) {
    const std::size_t k = static_cast<std::size_t>(i) - 1;
    poles(i) = gp_Pnt(coordinates[0][k], coordinates[1][k], coordinates[2][k]);
  }
  return new Geom_BSplineCurve(poles, basis.knots(), basis.multiplicities(), basis.degree());
}

void test_blend() {
  // Three points whose x is 1, 1 and 0.2 (a rail's side of two rectangles
  // and a circle that curves in, GitHub #607's case in one coordinate).
  // One interpolation through all three (a quadratic) gives the third a
  // weight of -0.125 halfway between the first two and carries x to 1.1
  // there; the blend keeps every x between its neighbours' values.
  const std::vector<gp_Pnt> points{gp_Pnt(1, 0, 0), gp_Pnt(1, 0, 100), gp_Pnt(0.2, 0, 200)};
  const std::vector<double> params{0.0, 1.0, 2.0};
  const occ::handle<Geom_BSplineCurve> once = detail::interpolate_with_ends(points, params, {}, {});
  CHECK(near(once->Value(0.5).X(), 1.1, 1e-12));
  const occ::handle<Geom_BSplineCurve> blend = blend_curve(points, params, {}, {});
  CHECK(blend->Degree() == 3 && blend->NbPoles() == 7);
  for (std::size_t i = 0; i < points.size(); ++i) {
    CHECK(near_point(blend->Value(params[i]), points[i]));
  }
  double most = 0.0;
  double least = 1.0;
  for (int k = 0; k <= 200; ++k) {
    const double x = blend->Value(0.01 * k).X();
    if (k <= 100) {
      most = std::max(most, x);
    } else {
      least = std::min(least, x);
    }
  }
  CHECK(most <= 1.0 + 1e-12 && least >= 0.2 - 1e-12);
  // Halfway along each span the two neighbours' mean (the smooth step
  // 3t^2 - 2t^3 at a half); still at the inner point and the free ends.
  CHECK(near_point(blend->Value(1.5), gp_Pnt(0.6, 0, 150)));
  CHECK(near_vec(blend->DN(1.0, 1), gp_Vec(0, 0, 0)) && near_vec(blend->DN(1.0 - 1e-9, 1), gp_Vec(0, 0, 0), 1e-6));
  CHECK(near_vec(blend->DN(0.0, 1), gp_Vec(0, 0, 0)) && near_vec(blend->DN(2.0, 1), gp_Vec(0, 0, 0)));

  // End derivatives at the ends (an end condition's takeoff), cubic with
  // first ones, quintic with a second one, still at the inner points.
  EndDerivatives up;
  up.first = gp_Vec(0, 0, 150);
  EndDerivatives in;
  in.first = gp_Vec(-1, 0, 80);
  const occ::handle<Geom_BSplineCurve> taken = blend_curve(points, params, up, in);
  CHECK(taken->Degree() == 3);
  CHECK(near_vec(taken->DN(0.0, 1), *up.first) && near_vec(taken->DN(2.0, 1), *in.first));
  CHECK(near_vec(taken->DN(1.0, 1), gp_Vec(0, 0, 0)));
  EndDerivatives curving = up;
  curving.second = gp_Vec(2, 0, -40);
  const occ::handle<Geom_BSplineCurve> fifth = blend_curve(points, params, curving, {});
  CHECK(fifth->Degree() == 5 && fifth->NbPoles() == 11);
  CHECK(near_vec(fifth->DN(0.0, 1), *curving.first) && near_vec(fifth->DN(0.0, 2), *curving.second, 1e-8));
  CHECK(near_vec(fifth->DN(1.0, 1), gp_Vec(0, 0, 0)) && near_vec(fifth->DN(1.0, 2), gp_Vec(0, 0, 0), 1e-8));
  CHECK(near_point(fifth->Value(1.0), points[1]) && near_point(fifth->Value(2.0), points[2]));
  CHECK(throws_with([] { detail::BlendInterpolation({0.0, 0.0}, 0, 0); }, "must increase"));
}

void test_fields() {
  // The radial unit field of a circle is an affine image of it: exact.
  const gp_Pnt center(1, 2, 3);
  const occ::handle<Geom_BSplineCurve> circle = circle_curve(center, 7);
  const std::vector<gp_Vec> field =
      detail::fit_field(*circle, [&](double u) { return gp_Vec(center, circle->Value(u)) / 7; });
  NCollection_Array1<gp_Pnt> poles(1, circle->NbPoles());
  for (int k = 1; k <= circle->NbPoles(); ++k) {
    poles(k) = gp_Pnt(field[static_cast<std::size_t>(k) - 1].XYZ());
  }
  const occ::handle<Geom_BSplineCurve> radial = new Geom_BSplineCurve(
      poles, circle->WeightsArray(), circle->Knots(), circle->Multiplicities(), circle->Degree());
  for (const double u : {0.1, 1.3, 2.9, 4.4, 6.0}) {
    CHECK(near_vec(gp_Vec(radial->Value(u).XYZ()), gp_Vec(center, circle->Value(u)) / 7, 1e-12));
  }

  // Polynomial forms of rational curves stay within the tolerance.
  const occ::handle<Geom_BSplineCurve> plain = detail::polynomial(circle, 1.0e-7);
  CHECK(!plain->IsRational());
  double worst = 0.0;
  for (int i = 0; i <= 100; ++i) {
    const double u = 2 * kPi * i / 100;
    worst = std::max(worst, plain->Value(u).Distance(circle->Value(u)));
  }
  CHECK(worst < 1.0e-7);
  const occ::handle<Geom_BSplineCurve> line = line_curve(gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0));
  CHECK(detail::polynomial(line) == line);
}

// Gordon surfaces through open and closed networks.
void test_gordon() {
  // Two circles and two straight rails: a cylinder.
  for (const bool rational : {true, false}) {
    Curves profiles;
    for (const double z : {0.0, 40.0}) {
      const occ::handle<Geom_BSplineCurve> c = circle_curve(gp_Pnt(0, 0, z), 10);
      profiles.push_back(rational ? c : detail::polynomial(c));
    }
    const Curves guides = curves({line_curve(gp_Pnt(10, 0, 0), gp_Pnt(10, 0, 40)),
                                  line_curve(gp_Pnt(-10, 0, 0), gp_Pnt(-10, 0, 40))});
    const occ::handle<Geom_BSplineSurface> surface = detail::gordon_surface(profiles, guides, 1.0e-6);
    double worst = 0.0;
    for (int i = 0; i <= 20; ++i) {
      for (int j = 0; j <= 4; ++j) {
        double u0, u1, v0, v1;
        surface->Bounds(u0, u1, v0, v1);
        const gp_Pnt p = surface->Value(u0 + (u1 - u0) * i / 20, v0 + (v1 - v0) * j / 4);
        worst = std::max(worst, std::abs(std::hypot(p.X(), p.Y()) - 10));
      }
    }
    CHECK(worst < (rational ? 1e-9 : 1e-6));
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();
    CHECK_NEAR_TOL(area_of(face), 2 * kPi * 10 * 40, 1e-6);
  }

  // Two squares and four corner rails: each side a Gordon surface between
  // two rails, sewn with the caps into the frustum of loft_two_squares.
  {
    const auto corner = [](double h, double z, int k) {
      const double x[4] = {-h, h, h, -h};
      const double y[4] = {-h, -h, h, h};
      return gp_Pnt(x[k % 4], y[k % 4], z);
    };
    std::vector<TopoDS_Face> faces;
    for (int k = 0; k < 4; ++k) {
      const Curves profiles = curves({line_curve(corner(20, 0, k), corner(20, 0, k + 1)),
                                      line_curve(corner(10, 30, k), corner(10, 30, k + 1))});
      const Curves guides = curves({line_curve(corner(20, 0, k), corner(10, 30, k)),
                                    line_curve(corner(20, 0, k + 1), corner(10, 30, k + 1))});
      faces.push_back(BRepBuilderAPI_MakeFace(detail::gordon_surface(profiles, guides, 1.0e-6), 1.0e-7).Face());
    }
    for (const auto& [h, z] : {std::pair{20.0, 0.0}, {10.0, 30.0}}) {
      BRepBuilderAPI_MakePolygon polygon(corner(h, z, 0), corner(h, z, 1), corner(h, z, 2), corner(h, z, 3), true);
      faces.push_back(BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face());
    }
    CHECK_NEAR_TOL(std::abs(volume_of(sewn_solid(faces))), 28000, 1e-9);
  }

  // A guide that misses a profile.
  const Curves profiles = curves({line_curve(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)),
                                  line_curve(gp_Pnt(0, 0, 10), gp_Pnt(10, 0, 10))});
  const Curves guides = curves({line_curve(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 10)),
                                line_curve(gp_Pnt(10, 5, 0), gp_Pnt(10, 5, 10))});
  CHECK(throws_with([&] { detail::gordon_surface(profiles, guides, 1.0e-6); },
                    "no surface could be built through the curve network"));
}

Frame xy_at(double z) {
  Frame frame;
  frame.origin = gp_Pnt(0, 0, z);
  return frame;
}

LoftSection region_at(double z, const Region& region) {
  LoftSection section;
  section.frame = xy_at(z);
  section.region = region;
  return section;
}

LoftEnd condition(LoftEnd::Kind kind, double weight = 1.0, double angle = 0.0) {
  LoftEnd end;
  end.kind = kind;
  end.weight = weight;
  end.angle = angle;
  return end;
}

// The surface of the loft's face named `name` and its parameter bounds.
struct FaceSurface {
  occ::handle<Geom_Surface> surface;
  double u0, u1, v0, v1;
};

FaceSurface face_surface(const Shape& shape, const std::string& name) {
  const std::vector<int> faces = shape.find_faces(name);
  if (faces.empty()) {
    throw std::runtime_error("no face " + name);
  }
  FaceSurface result;
  const TopoDS_Face& face = shape.face(faces.front());
  result.surface = BRep_Tool::Surface(face);
  BRepTools::UVBounds(face, result.u0, result.u1, result.v0, result.v1);
  return result;
}

// The largest |n . z| along the edge of the face at its lowest v (where the
// loft leaves its first section), and the largest normal curvature across
// it there.
std::pair<double, double> leaving(const Shape& shape, const std::string& name) {
  const FaceSurface f = face_surface(shape, name);
  double tilt = 0.0;
  double bend = 0.0;
  for (int i = 1; i < 10; ++i) {
    const double u = f.u0 + (f.u1 - f.u0) * i / 10;
    gp_Pnt p;
    gp_Vec su, sv, suu, svv, suv;
    f.surface->D2(u, f.v0, p, su, sv, suu, svv, suv);
    const gp_Vec n = su.Crossed(sv).Normalized();
    tilt = std::max(tilt, std::abs(n.Z()));
    bend = std::max(bend, std::abs(svv.Dot(n)) / sv.SquareMagnitude());
  }
  return {tilt, bend};
}

// Lofts with end conditions: volumes from the interpolation's polynomials,
// with Mitcad's rules (loft_skin.cpp, far_end): over the span t from
// the conditioned section to the free one, a cubic leaving with the
// takeoff and reaching the free section with 2 c - (c.d) d (c the chord
// between corresponding points, d the unit takeoff).
void test_loft_conditions() {
  // Direction (angle 0, weight 1) at a 20 mm circle up to a 10 mm one 30 mm
  // above: the takeoff 30 t, so z = 30 t, r = 20 - 10 t^2, V = 8600 pi.
  LoftSpec cone;
  cone.feature = "F5";
  cone.sections = {region_at(0, circle(1, 0, 0, 20)), region_at(30, circle(2, 0, 0, 10))};
  cone.start = condition(LoftEnd::Kind::Direction);
  const ShapePtr bulged = loft(cone);
  CHECK_NEAR_TOL(volume(*bulged), 8600 * kPi, 1e-6);
  CHECK(faces_named(*bulged, "F5:side(c1)") == 1 && faces_named(*bulged, "F5:start(r{c1})") == 1 &&
        faces_named(*bulged, "F5:end(r{c2})") == 1 && edge_names_unique(*bulged));
  // Above weight 1 the free end's z'(1) is 30 - (w - 1)(30 - |c| / w), |c|
  // = sqrt(1000) the chord between corresponding points; the same radius.
  // Weight 2: z'(0) = 60, z'(1) = |c| / 2, V = pi (10200 - 3200 sqrt(10) / 21);
  // 1.5: z'(1) = 15 + |c| / 3; 3: z'(1) = -30 + 2 |c| / 3, below 0.
  cone.start.weight = 2;
  CHECK_NEAR_TOL(volume(*loft(cone)), kPi * (10200 - 3200 * std::sqrt(10.0) / 21), 1e-6);
  cone.start.weight = 1.5;
  CHECK_NEAR_TOL(volume(*loft(cone)), kPi * (9400 - 6400 * std::sqrt(10.0) / 63), 1e-6);
  cone.start.weight = 3;
  CHECK_NEAR_TOL(volume(*loft(cone)), kPi * (11800 - 12800 * std::sqrt(10.0) / 63), 1e-6);
  // Weight 0.5: z'(0) = 15, z'(1) = 30: z = 15 t + 30 t^2 - 15 t^3,
  // V = 57800 pi / 7.
  cone.start.weight = 0.5;
  CHECK_NEAR_TOL(volume(*loft(cone)), 57800 * kPi / 7, 1e-6);
  // At the end instead: the mirror image.
  cone.start = condition(LoftEnd::Kind::Free);
  cone.end = condition(LoftEnd::Kind::Direction);
  cone.sections = {region_at(0, circle(2, 0, 0, 10)), region_at(30, circle(1, 0, 0, 20))};
  CHECK_NEAR_TOL(volume(*loft(cone)), 8600 * kPi, 1e-6);
  // A positive angle is measured along the loft: it arrives at the end
  // section moving outward, here a wider circle, so the radius grows late
  // and the loft is slimmer (at the start the takeoff leaves outward, fuller).
  cone.end.angle = 10 * kPi / 180;
  const double tilted = volume(*loft(cone));
  CHECK(tilted < 8600 * kPi * 0.99);

  // Three sections, conditions at both ends (degree 5 with a smooth one):
  // symmetric about the middle section.
  LoftSpec waist;
  waist.feature = "F5";
  waist.sections = {region_at(0, circle(1, 0, 0, 20)), region_at(20, circle(2, 0, 0, 10)),
                    region_at(40, circle(3, 0, 0, 20))};
  waist.start = condition(LoftEnd::Kind::Direction);
  waist.end = condition(LoftEnd::Kind::Direction);
  const MassProperties pinched = mass_properties(*loft(waist));
  CHECK(near(pinched.center.Z(), 20, 1e-9) && pinched.volume > kPi * 100 * 40 && pinched.volume < kPi * 400 * 40);
  // A square to a circle: the circle is cut where the square's corners
  // fall, and the square where the circle starts (its right side in two
  // pieces); the curves of different kinds are lofted in polynomial form.
  LoftSpec rounded_off;
  rounded_off.feature = "F5";
  rounded_off.sections = {region_at(0, rectangle(1, -20, -20, 40, 40)), region_at(30, circle(5, 0, 0, 10))};
  rounded_off.start = condition(LoftEnd::Kind::Direction, 1.0, 10 * kPi / 180);
  const ShapePtr transition = loft(rounded_off);
  CHECK(transition->face_count() == 7 && faces_named(*transition, side("F5", 1, 2)) == 1 &&
        faces_named(*transition, side("F5", 1, 1) + "#1") == 1 &&
        faces_named(*transition, "F5:end(r{c5})") == 1 && edge_names_unique(*transition));

  // Squares with corners: the takeoff at an angle leaves each corner with
  // one vector, so the faces still close into a solid.
  LoftSpec squares;
  squares.feature = "F5";
  squares.sections = {region_at(0, rectangle(1, -20, -20, 40, 40)), region_at(30, rectangle(5, -10, -10, 20, 20))};
  squares.start = condition(LoftEnd::Kind::Direction);
  CHECK_NEAR_TOL(volume(*loft(squares)), 34400, 1e-6);
  // Weight 2: z'(1) = |c| / 2 with the corners' chord sqrt(1100) along the
  // whole of each face, as in the reference model loft_direction_squares_w2.
  squares.start.weight = 2;
  CHECK_NEAR_TOL(volume(*loft(squares)), 40800 - 1280 * std::sqrt(1100.0) / 21, 1e-6);
  squares.start.weight = 1;
  squares.start.angle = -15 * kPi / 180;
  squares.end = condition(LoftEnd::Kind::Direction, 1.5, 20 * kPi / 180);
  const ShapePtr twisted = loft(squares);
  CHECK(twisted->face_count() == 6 && edge_names_unique(*twisted));
  CHECK(faces_named(*twisted, side("F5", 1, 0)) == 1 && faces_named(*twisted, start_cap("F5", 1)) == 1);

  // Tangent to the walls of a 40 x 40 x 20 block from its top to a 20 mm
  // square at z = 50 (the reference model loft_tangent_face): the takeoff
  // as long as the corners are apart, M = sqrt(1100); the half width
  // 20 - 10 t^2, z' = M + (120 - 4 M) t + (3 M - 90) t^2:
  // V = (640 M + 221600) / 7.
  const ShapePtr block = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, 0, 20);
  LoftSpec onto;
  onto.feature = "F7";
  LoftSection top;
  top.kind = LoftSection::Kind::Face;
  top.body = block;
  top.face = end_cap("F2", 1);
  onto.sections = {top, region_at(50, rectangle(5, -10, -10, 20, 20))};
  onto.start = condition(LoftEnd::Kind::Tangent);
  const ShapePtr tangent = loft(onto);
  const double corners = std::sqrt(1100.0);
  CHECK_NEAR_TOL(volume(*tangent), (640 * corners + 221600) / 7, 1e-6);
  const std::string wall = "F7:side(" + edge(side("F2", 1, 0), end_cap("F2", 1)) + ")";
  CHECK(faces_named(*tangent, wall) == 1 && faces_named(*tangent, "F7:start(" + end_cap("F2", 1) + ")") == 1);
  CHECK(leaving(*tangent, wall).first < 1e-9);
  // Smooth (loft_smooth_face): the walls are flat, so the curvature across
  // is 0 too; quintic, the half width 20 - 30 t^3 + 30 t^4 - 10 t^5, the
  // height as the tangent loft's: V = (270700 M + 3244760 * 30) / 3003.
  onto.start = condition(LoftEnd::Kind::Smooth);
  const ShapePtr smooth = loft(onto);
  CHECK_NEAR_TOL(volume(*smooth), (270700 * corners + 3244760.0 * 30) / 3003, 1e-6);
  const auto [tilt, bend] = leaving(*smooth, wall);
  CHECK(tilt < 1e-9 && bend < 1e-9);
  CHECK(edge_names_unique(*smooth));

  // Tangent to a curved wall: from the top of a 10 mm cylinder 20 high to
  // a 5 mm circle 20 above it, M = sqrt(425), r = 10 - 5 t^2:
  // V = pi (40 M / 7 + 27700 / 21); Smooth, the wall straight upwards,
  // r = 10 - 15 t^3 + 15 t^4 - 5 t^5: V = pi (67675 M / 12012 + 405595 * 20 / 6006).
  const ShapePtr post = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  LoftSpec up;
  up.feature = "F7";
  LoftSection disc;
  disc.kind = LoftSection::Kind::Face;
  disc.body = post;
  disc.face = "F2:end(r{c1})";
  up.sections = {disc, region_at(40, circle(3, 0, 0, 5))};
  up.start = condition(LoftEnd::Kind::Tangent);
  const double seam = std::sqrt(425.0);
  CHECK_NEAR_TOL(volume(*loft(up)), kPi * (40 * seam / 7 + 27700.0 / 21), 1e-6);
  up.start = condition(LoftEnd::Kind::Smooth);
  CHECK_NEAR_TOL(volume(*loft(up)), kPi * (67675 * seam / 12012 + 405595.0 * 20 / 6006), 1e-6);

  // Tangent to slanted walls: from the top of the frustum of
  // loft_two_squares; the loft leaves along them (its corner lines along
  // the frustum's edges).
  LoftSpec frustum;
  frustum.feature = "F3";
  frustum.sections = {region_at(0, rectangle(1, -20, -20, 40, 40)), region_at(30, rectangle(5, -10, -10, 20, 20))};
  const ShapePtr pyramid = loft(frustum);
  LoftSpec beyond;
  beyond.feature = "F7";
  LoftSection roof;
  roof.kind = LoftSection::Kind::Face;
  roof.body = pyramid;
  roof.face = end_cap("F3", 5);
  beyond.sections = {roof, region_at(50, rectangle(9, -5, -5, 10, 10))};
  beyond.start = condition(LoftEnd::Kind::Tangent);
  const ShapePtr steeple = loft(beyond);
  CHECK(steeple->face_count() == 6 && edge_names_unique(*steeple));
  {
    // Along the middle of an edge the side face continues the wall's plane.
    const std::string name = "F7:side(" + edge(side("F3", 1, 0), end_cap("F3", 5)) + ")";
    const FaceSurface f = face_surface(*steeple, name);
    gp_Pnt p;
    gp_Vec su, sv;
    f.surface->D1((f.u0 + f.u1) / 2, f.v0, p, su, sv);
    const gp_Vec slant = gp_Vec(gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0)).Crossed(gp_Vec(gp_Pnt(-20, -20, 0), gp_Pnt(-10, -10, 30)));
    CHECK(std::abs(su.Crossed(sv).Normalized().Dot(slant.Normalized())) > 1 - 1e-9);
  }

  // A rounded tip (loft_point_tangent): a 10 mm circle up to a point 20 mm
  // above, the tip leaving each point by its distance from the axis per
  // the span: r = 10 (1 - t), z = 20 - 20 (1 - t)^2, the paraboloid,
  // V = 1000 pi, the tip's tangent plane level.
  LoftSpec dome;
  dome.feature = "F5";
  LoftSection tip;
  tip.kind = LoftSection::Kind::Point;
  tip.point = gp_Pnt(0, 0, 20);
  dome.sections = {region_at(0, circle(1, 0, 0, 10)), tip};
  dome.end = condition(LoftEnd::Kind::PointTangent);
  const ShapePtr rounded = loft(dome);
  CHECK_NEAR_TOL(volume(*rounded), 1000 * kPi, 1e-6);
  {
    const FaceSurface f = face_surface(*rounded, "F5:side(c1)");
    gp_Pnt p;
    gp_Vec su, sv;
    f.surface->D1((f.u0 + f.u1) / 3, f.v1, p, su, sv);
    CHECK(near_point(p, gp_Pnt(0, 0, 20)) && std::abs(sv.Z()) < 1e-9);
  }

  // Conditions that do not fit their sections, and options they exclude.
  LoftSpec wrong = cone;
  wrong.end = condition(LoftEnd::Kind::Tangent);
  CHECK(throws_with([&] { loft(wrong); }, "need a face of a body"));
  wrong.end = condition(LoftEnd::Kind::PointTangent);
  CHECK(throws_with([&] { loft(wrong); }, "does not fit a curve section"));
  wrong.end = condition(LoftEnd::Kind::Direction, 0);
  CHECK(throws_with([&] { loft(wrong); }, "weight must be positive"));
  wrong.end = condition(LoftEnd::Kind::Direction);
  wrong.ruled = true;
  CHECK(throws_with([&] { loft(wrong); }, "a ruled loft has no end conditions or rails"));
  wrong.ruled = false;
  wrong.centerline = {{"c9", ModelCurve{}}};
  wrong.centerline.front().curve.kind = ModelCurveKind::Line;
  wrong.centerline.front().curve.end = gp_Pnt(0, 0, 30);
  CHECK(throws_with([&] { loft(wrong); }, "unsupported: end conditions of a loft along a centre line"));
}

// The least and the largest distance from the Z axis of the side face's
// points halfway along the loft (sampled finely round it).
std::pair<double, double> radii_halfway(const Shape& shape, const std::string& name) {
  const FaceSurface f = face_surface(shape, name);
  const double v = (f.v0 + f.v1) / 2;
  double least = 1.0e300;
  double most = 0.0;
  for (int i = 0; i < 4096; ++i) {
    const gp_Pnt p = f.surface->Value(f.u0 + (f.u1 - f.u0) * i / 4096, v);
    const double r = std::hypot(p.X(), p.Y());
    least = std::min(least, r);
    most = std::max(most, r);
  }
  return {least, most};
}

// (mitcad#2794) Direction ends by quarters round whole circles, as the
// `.f3d` files' lofts store them: the takeoff and the free far end's
// derivative cubic in the angle between the circles' quarter points, the
// chord's part of the far end's derivative with its own derivative there,
// the rest with its derivative by the angle as over the quarter. The stored
// bodies of the reference models have these volumes (to 1e-8): a 20 mm
// circle on XY up to a 10 mm one 30 mm above, the condition at the large
// one (loft_direction_0, _20, _w05, _w15) or at the small one
// (diff_loft_condition_end).
void test_loft_conditions_by_quarters() {
  LoftSpec cone;
  cone.feature = "F5";
  cone.sections = {region_at(0, circle(1, 0, 0, 20)), region_at(30, circle(2, 0, 0, 10))};
  cone.start = condition(LoftEnd::Kind::Direction);
  cone.start.quarters = true;
  const ShapePtr bulged = loft(cone);
  CHECK_NEAR_TOL(volume(*bulged), 26843.821903, 1e-6);
  CHECK(faces_named(*bulged, "F5:side(c1)") == 1 && edge_names_unique(*bulged));
  // Not round between the sections: halfway up 20 - 10 / 4 at the quarter
  // points, pulled in between them; the far end's derivative there 20 (1 +
  // pi / 2) / 2 per quarter by the angle instead of 20 pi / 2, so its middle
  // row is (4 + 3 k) / 8 sqrt(2) of the way out at 45 degrees, k = (1 + pi /
  // 2) / 6.
  const double k = (1 + kPi / 2) / 6;
  const double middle_row = 10 + 20 * (4 + 3 * k) / 8 * std::sqrt(2.0) / 3;
  const auto [least, most] = radii_halfway(*bulged, "F5:side(c1)");
  CHECK_NEAR_TOL(most, 17.5, 1e-6);
  CHECK_NEAR_TOL(least, (20 + 3 * 20 + 3 * middle_row + 10) / 8.0, 1e-6);
  // Tilted 20 degrees out of the large circle; weights 0.5 and 1.5.
  cone.start.angle = 20 * kPi / 180;
  CHECK_NEAR_TOL(volume(*loft(cone)), 31037.250363, 1e-6);
  // With Tangent Edges: Merge, as the `.f3d` dumps ask for: each circle one
  // B-spline edge by arc length, measured as a circle all the same.
  cone.merge_tangent = true;
  CHECK_NEAR_TOL(volume(*loft(cone)), 31037.250363, 1e-6);
  cone.start.angle = 0;
  CHECK_NEAR_TOL(volume(*loft(cone)), 26843.821903, 1e-6);
  cone.merge_tangent = false;
  cone.start.angle = 0;
  cone.start.weight = 0.5;
  CHECK_NEAR_TOL(volume(*loft(cone)), 25750.378314, 1e-6);
  cone.start.weight = 1.5;
  CHECK_NEAR_TOL(volume(*loft(cone)), 28363.045748, 1e-6);
  // At the small circle, 20 degrees: arriving there moving outward.
  cone.start = condition(LoftEnd::Kind::Free);
  cone.end = condition(LoftEnd::Kind::Direction, 1.0, 20 * kPi / 180);
  cone.end.quarters = true;
  CHECK_NEAR_TOL(volume(*loft(cone)), 15059.345200, 1e-6);
  // Without quarters the fields themselves: a round loft (V = 8600 pi at
  // weight 1 from the large circle).
  cone.end = condition(LoftEnd::Kind::Free);
  cone.start = condition(LoftEnd::Kind::Direction);
  const ShapePtr even = loft(cone);
  CHECK_NEAR_TOL(volume(*even), 8600 * kPi, 1e-6);
  const auto [even_least, even_most] = radii_halfway(*even, "F5:side(c1)");
  CHECK_NEAR_TOL(even_least, 17.5, 1e-6);
  CHECK_NEAR_TOL(even_most, 17.5, 1e-6);
  // Sections that are not whole circles take the fields themselves: a
  // square to a square by quarters is the square loft without them.
  LoftSpec squares;
  squares.feature = "F5";
  squares.sections = {region_at(0, rectangle(1, -20, -20, 40, 40)), region_at(30, rectangle(5, -10, -10, 20, 20))};
  squares.start = condition(LoftEnd::Kind::Direction, 1.0, 10 * kPi / 180);
  const double plain = volume(*loft(squares));
  squares.start.quarters = true;
  CHECK_NEAR_TOL(volume(*loft(squares)), plain, 1e-9);
}

Path line_rail(const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = "c9";
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return {piece};
}

// A quadratic Bezier rail.
Path bent_rail(const gp_Pnt& a, const gp_Pnt& middle, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = "c9";
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = 2;
  piece.curve.poles = {a, middle, b};
  piece.curve.knots = {0, 0, 0, 1, 1, 1};
  return {piece};
}

// The largest angle between the u derivatives where a closed face meets
// itself (at its seam).
double seam_angle(const Shape& shape, const std::string& name) {
  const FaceSurface f = face_surface(shape, name);
  double worst = 0.0;
  for (int j = 0; j <= 8; ++j) {
    const double v = f.v0 + (f.v1 - f.v0) * j / 8;
    gp_Pnt a, b;
    gp_Vec au, av, bu, bv;
    f.surface->D1(f.u0, v, a, au, av);
    f.surface->D1(f.u1, v, b, bu, bv);
    worst = std::max(worst, au.Angle(bu));
  }
  return worst;
}

// Lofts through rails.
void test_loft_rails() {
  // loft_two_squares with straight rails at the corners: the same frustum,
  // faces and names.
  LoftSpec frustum;
  frustum.feature = "F5";
  frustum.sections = {region_at(0, rectangle(1, -20, -20, 40, 40)), region_at(30, rectangle(5, -10, -10, 20, 20))};
  for (const auto& [x, y] : {std::pair{-1.0, -1.0}, {1.0, -1.0}, {1.0, 1.0}, {-1.0, 1.0}}) {
    frustum.rails.push_back(line_rail(gp_Pnt(20 * x, 20 * y, 0), gp_Pnt(10 * x, 10 * y, 30)));
  }
  const ShapePtr railed = loft(frustum);
  CHECK_NEAR_TOL(volume(*railed), 28000, 1e-9);
  CHECK(railed->face_count() == 6 && faces_named(*railed, side("F5", 1, 0)) == 1 &&
        faces_named(*railed, start_cap("F5", 1)) == 1 && faces_named(*railed, end_cap("F5", 5)) == 1);
  CHECK(edge_names_unique(*railed));
  // A rail through the middles of two edges splits them.
  LoftSpec middle = frustum;
  middle.rails = {line_rail(gp_Pnt(0, -20, 0), gp_Pnt(0, -10, 30))};
  const ShapePtr split = loft(middle);
  CHECK_NEAR_TOL(volume(*split), 28000, 1e-9);
  CHECK(faces_named(*split, side("F5", 1, 0) + "#0") == 1 && faces_named(*split, side("F5", 1, 0) + "#1") == 1);

  // Circles and two straight rails on their cylinder: the cylinder, the
  // side in two halves.
  LoftSpec tube;
  tube.feature = "F5";
  tube.sections = {region_at(0, circle(1, 0, 0, 10)), region_at(40, circle(2, 0, 0, 10))};
  tube.rails = {line_rail(gp_Pnt(10, 0, 0), gp_Pnt(10, 0, 40)), line_rail(gp_Pnt(-10, 0, 0), gp_Pnt(-10, 0, 40))};
  const ShapePtr cylinder = loft(tube);
  CHECK_NEAR_TOL(volume(*cylinder), kPi * 100 * 40, 1e-6);
  CHECK(cylinder->face_count() == 4);
  CHECK(faces_named(*cylinder, "F5:side(c1)#0") == 1 && faces_named(*cylinder, "F5:side(c1)#1") == 1);

  // One bent rail through the circles' start points (the reference model
  // loft_rail_circle_one): the circles move along it, so the loft is the
  // cylinder shifted (its volume stays), smooth at its seam along the rail,
  // symmetric about XZ.
  tube.rails = {bent_rail(gp_Pnt(10, 0, 0), gp_Pnt(16, 0, 20), gp_Pnt(10, 0, 40))};
  const ShapePtr bulge = loft(tube);
  CHECK(bulge->face_count() == 3 && faces_named(*bulge, "F5:side(c1)") == 1);
  CHECK(seam_angle(*bulge, "F5:side(c1)") < 1e-6);
  // (Bent, the faces are polynomial B-splines of high degree, which the
  // fixed Gauss points of volume() integrate only to about 1e-4.)
  const MassProperties props = mass_properties(*bulge);
  CHECK_NEAR_TOL(volume_of(bulge->occt()), kPi * 100 * 40, 1e-3);
  CHECK(std::abs(props.center.Y()) < 1e-6 && props.center.X() > 0);
  CHECK(near(bounding_box(*bulge).max.X(), 13, 1e-6) && near(bounding_box(*bulge).min.X(), -10, 1e-6));
  {
    // Halfway up, the far side has moved by as much as the rail.
    const FaceSurface f = face_surface(*bulge, "F5:side(c1)");
    gp_Pnt near_side;
    gp_Pnt far_side;
    const double halfway = (f.v0 + f.v1) / 2;
    f.surface->D0(f.u0, halfway, near_side);
    f.surface->D0((f.u0 + f.u1) / 2, halfway, far_side);
    CHECK(near(near_side.X() - far_side.X(), 20, 1e-6) && near(far_side.Z(), near_side.Z(), 1e-6));
  }

  // Bent rails on all corners of the squares.
  for (std::size_t r = 0; r < frustum.rails.size(); ++r) {
    const gp_Pnt a = frustum.rails[r].front().curve.start;
    const gp_Pnt b = frustum.rails[r].front().curve.end;
    const gp_Pnt mid((a.X() + b.X()) * 0.6, (a.Y() + b.Y()) * 0.6, 15);
    frustum.rails[r] = bent_rail(a, mid, b);
  }
  const ShapePtr bowed = loft(frustum);
  CHECK(bowed->face_count() == 6 && volume(*bowed) > 28000 && edge_names_unique(*bowed));

  // Rails that miss a section, and with a point.
  LoftSpec missing = tube;
  missing.rails = {line_rail(gp_Pnt(10, 0, 0), gp_Pnt(12, 0, 40))};
  CHECK(throws_with([&] { loft(missing); }, "rail 1 misses the second profile by 2 mm"));
  LoftSpec pointed = tube;
  pointed.sections[1].kind = LoftSection::Kind::Point;
  pointed.sections[1].point = gp_Pnt(0, 0, 40);
  pointed.rails = {line_rail(gp_Pnt(10, 0, 0), gp_Pnt(0, 0, 40))};
  CHECK(throws_with([&] { loft(pointed); }, "unsupported: loft rails with a point section"));
}

// A regular octagon of lines c<first>..c<first + 7> counter-clockwise round
// the origin, its corners `radius` from it, its sides along the axes,
// named as the sketch names them.
Region octagon(int first, double radius) {
  const auto curve = [first](int k) { return "c" + std::to_string(first + (k + 8) % 8); };
  Region region;
  region.loops.emplace_back();
  std::string name = "r{";
  for (int i = 0; i < 8; ++i) {
    const double a = kPi / 8 + kPi / 4 * i;
    const double b = a + kPi / 4;
    Segment line;
    line.kind = SegmentKind::Line;
    line.start = gp_Pnt2d(radius * std::cos(a), radius * std::sin(a));
    line.end = gp_Pnt2d(radius * std::cos(b), radius * std::sin(b));
    line.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    name += (i == 0 ? "" : ",") + line.name;
    region.loops.front().segments.push_back(line);
  }
  region.name = name + "}";
  return region;
}

// The region with a round hole of `radius` round the origin, the circle
// c<curve>.
Region with_hole(Region region, int curve, double radius) {
  region.loops.push_back(circle(curve, 0, 0, radius).loops.front());
  return region;
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// A circle of `radius` round the origin cut by a chord `depth` below its
// centre: the arc c<first> and the chord c<first + 1>.
Region chord_cut(int first, double radius, double depth) {
  const double half = std::asin(depth / radius);
  Segment arc;
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(0, 0);
  arc.radius = radius;
  arc.start_angle = -half;
  arc.end_angle = kPi + half;
  arc.name = "c" + std::to_string(first);
  Segment chord;
  chord.kind = SegmentKind::Line;
  chord.start = gp_Pnt2d(radius * std::cos(kPi + half), -depth);
  chord.end = gp_Pnt2d(radius * std::cos(-half), -depth);
  chord.name = "c" + std::to_string(first + 1);
  Region region;
  region.loops.push_back(Loop{{arc, chord}});
  region.name = "r{" + arc.name + "," + chord.name + "}";
  return region;
}

// The largest distance of points along the straight rail a-b from the
// body's boundary.
double off_boundary(const Shape& body, const gp_Pnt& a, const gp_Pnt& b) {
  TopoDS_Shape shell;
  for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    shell = s.Current();
  }
  if (shell.IsNull()) {
    return 1.0e9;
  }
  double worst = 0.0;
  for (int k = 0; k <= 8; ++k) {
    const gp_Pnt p(a.XYZ() + (b.XYZ() - a.XYZ()) * (k / 8.0));
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), shell);
    worst = std::max(worst, distance.IsDone() ? distance.Value() : 1.0e9);
  }
  return worst;
}

// Lofts whose sections' edges do not line up at the rails (mitcad#1944,
// GitHub #387): matched from the rails, valid solids through them.
void test_loft_rails_unmatched() {
  const double depth = 10 * std::sqrt(3.0) / 2;
  LoftSpec cut;
  cut.feature = "F5";
  cut.sections = {region_at(0, circle(1, 0, 0, 10)), region_at(40, chord_cut(3, 10, depth))};
  const gp_Pnt top_a(0, 10, 0);
  const gp_Pnt top_b(0, 10, 40);
  const gp_Pnt bottom_a(0, -10, 0);
  const gp_Pnt bottom_b(0, -depth, 40);
  const double cut_area = kPi * 100 - 50 * (kPi / 3 - std::sin(kPi / 3));
  // One rail over the top of both.
  cut.rails = {line_rail(top_a, top_b)};
  const ShapePtr one = loft(cut);
  CHECK(valid(*one) && edge_names_unique(*one));
  CHECK(off_boundary(*one, top_a, top_b) < 1e-4);
  CHECK(volume(*one) > 0.9 * cut_area * 40 && volume(*one) < 1.1 * kPi * 100 * 40);
  // And a second through the chord's middle.
  cut.rails.push_back(line_rail(bottom_a, bottom_b));
  const ShapePtr two = loft(cut);
  CHECK(valid(*two) && edge_names_unique(*two));
  CHECK(off_boundary(*two, top_a, top_b) < 1e-4 && off_boundary(*two, bottom_a, bottom_b) < 1e-4);
  CHECK(volume(*two) > 0.9 * cut_area * 40 && volume(*two) < 1.1 * kPi * 100 * 40);

  // A circle to a square with two rails meeting its sides' middles: each
  // half of the circle against three pieces of the square's outline.
  LoftSpec square;
  square.feature = "F5";
  square.sections = {region_at(0, circle(1, 0, 0, 10)), region_at(40, rectangle(5, -10, -10, 20, 20))};
  const gp_Pnt right_a(10, 0, 0);
  const gp_Pnt right_b(10, 0, 40);
  const gp_Pnt left_a(-10, 0, 0);
  const gp_Pnt left_b(-10, 0, 40);
  square.rails = {line_rail(right_a, right_b), line_rail(left_a, left_b)};
  const ShapePtr squared = loft(square);
  CHECK(valid(*squared) && edge_names_unique(*squared));
  CHECK(off_boundary(*squared, right_a, right_b) < 1e-4 && off_boundary(*squared, left_a, left_b) < 1e-4);
  CHECK(volume(*squared) > 0.95 * kPi * 100 * 40 && volume(*squared) < 1.05 * 400 * 40);
  CHECK(faces_named(*squared, "F5:start(r{c1})") == 1 && faces_named(*squared, end_cap("F5", 5)) == 1);
}

// A `width` x `height` rectangle round the origin with its corners rounded
// by `radius`: lines and arcs c<first>..c<first + 7> counter-clockwise from
// its bottom line, keyed as the sketch keys them.
Region rounded_rectangle(int first, double width, double height, double radius) {
  const double a = width / 2;
  const double b = height / 2;
  const auto name = [first](int k) { return "c" + std::to_string(first + (k + 8) % 8); };
  std::vector<Segment> segments(8);
  for (int k = 0; k < 8; ++k) {
    segments[static_cast<std::size_t>(k)].name = name(k) + "[" + name(k - 1) + "," + name(k + 1) + "]";
  }
  const auto line = [&](int k, double x0, double y0, double x1, double y1) {
    Segment& s = segments[static_cast<std::size_t>(k)];
    s.kind = SegmentKind::Line;
    s.start = gp_Pnt2d(x0, y0);
    s.end = gp_Pnt2d(x1, y1);
  };
  const auto arc = [&](int k, double cx, double cy, double from) {
    Segment& s = segments[static_cast<std::size_t>(k)];
    s.kind = SegmentKind::Arc;
    s.center = gp_Pnt2d(cx, cy);
    s.radius = radius;
    s.start_angle = from;
    s.end_angle = from + kPi / 2;
  };
  line(0, -a + radius, -b, a - radius, -b);
  arc(1, a - radius, -b + radius, -kPi / 2);
  line(2, a, -b + radius, a, b - radius);
  arc(3, a - radius, b - radius, 0);
  line(4, a - radius, b, -a + radius, b);
  arc(5, -a + radius, b - radius, kPi / 2);
  line(6, -a, b - radius, -a, -b + radius);
  arc(7, -a + radius, -b + radius, kPi);
  Region region;
  region.name = "r{";
  for (const Segment& s : segments) {
    region.name += (region.name.size() > 2 ? "," : "") + s.name;
  }
  region.name += "}";
  region.loops.push_back(Loop{segments});
  return region;
}

// A cubic Bezier rail.
Path cubic_rail(const std::array<gp_Pnt, 4>& poles) {
  PathCurve piece;
  piece.name = "c9";
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles = {poles[0], poles[1], poles[2], poles[3]};
  piece.curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {piece};
}

gp_Pnt bezier_point(const std::array<gp_Pnt, 4>& p, double t) {
  const double s = 1 - t;
  return gp_Pnt(p[0].XYZ() * (s * s * s) + p[1].XYZ() * (3 * s * s * t) + p[2].XYZ() * (3 * s * t * t) +
                p[3].XYZ() * (t * t * t));
}

gp_Pnt mirrored_in_x(const gp_Pnt& p) { return gp_Pnt(-p.X(), p.Y(), p.Z()); }

TopoDS_Shape shell_of(const Shape& body) {
  TopoDS_Shape shell;
  for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    shell = s.Current();
  }
  return shell;
}

double off_shell(const TopoDS_Shape& shell, const gp_Pnt& p) {
  if (shell.IsNull()) {
    return 1.0e9;
  }
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), shell);
  return distance.IsDone() ? distance.Value() : 1.0e9;
}

// How far points lie from a body's boundary, for many points that lie on it
// or all but. off_shell searches every face anew for each point, a tenth of
// a second on the bent faces of a loft along rails, whose bends have
// hundreds of knots: nearly all the time of the lofts below was these
// distances, not the lofts (mitcad#6057). So each free-form face is looked at
// at a net of places once, and a point is stepped from the nearest of them
// along the face to its foot (Newton's steps for a point on a surface).
class Boundary {
public:
  explicit Boundary(const Shape& body) : m_shell(shell_of(body)) {
    for (TopExp_Explorer f(m_shell, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current());
      Side side;
      side.surface = new BRepAdaptor_Surface(face);
      if (side.surface->GetType() == GeomAbs_Plane) {
        // (A cap: its parameter range reaches beyond its outline.)
        continue;
      }
      BRepTools::UVBounds(face, side.u0, side.u1, side.v0, side.v1);
      for (int i = 0; i <= kAcross; ++i) {
        for (int j = 0; j <= kAlong; ++j) {
          const double u = side.u0 + (side.u1 - side.u0) * i / kAcross;
          const double v = side.v0 + (side.v1 - side.v0) * j / kAlong;
          side.net.push_back({u, v, side.surface->Value(u, v)});
        }
      }
      m_sides.push_back(std::move(side));
    }
  }

  // The point's distance from a place of a side face when that is below
  // `limit` (the boundary is then no farther), else its distance from the
  // boundary. (The side faces are whole surfaces, so every place of their
  // parameter ranges is on the boundary.)
  double off(const gp_Pnt& p, double limit) const {
    for (const Side& side : m_sides) {
      const double here = foot_distance(side, p);
      if (here < limit) {
        return here;
      }
    }
    return off_shell(m_shell, p);
  }

private:
  static constexpr int kAcross = 16;
  static constexpr int kAlong = 48;

  struct Place {
    double u = 0.0;
    double v = 0.0;
    gp_Pnt point;
  };
  struct Side {
    occ::handle<BRepAdaptor_Surface> surface;
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    std::vector<Place> net;
  };

  static double foot_distance(const Side& side, const gp_Pnt& p) {
    const Place* start = &side.net.front();
    for (const Place& place : side.net) {
      if (p.SquareDistance(place.point) < p.SquareDistance(start->point)) {
        start = &place;
      }
    }
    double u = start->u;
    double v = start->v;
    double least = p.Distance(start->point);
    for (int step = 0; step < 20; ++step) {
      gp_Pnt on;
      gp_Vec du;
      gp_Vec dv;
      side.surface->D1(u, v, on, du, dv);
      const gp_Vec to(on, p);
      least = std::min(least, to.Magnitude());
      const double uu = du.Dot(du);
      const double uv = du.Dot(dv);
      const double vv = dv.Dot(dv);
      const double det = uu * vv - uv * uv;
      if (!(det > 1.0e-14 * uu * vv)) {
        break;
      }
      const double a = to.Dot(du);
      const double b = to.Dot(dv);
      const double next_u = std::clamp(u + (a * vv - b * uv) / det, side.u0, side.u1);
      const double next_v = std::clamp(v + (b * uu - a * uv) / det, side.v0, side.v1);
      if (next_u == u && next_v == v) {
        break;
      }
      u = next_u;
      v = next_v;
    }
    return least;
  }

  TopoDS_Shape m_shell;
  std::vector<Side> m_sides;
};

// The largest distance from the body's boundary of points of the rail
// (within `limit` each, that of a place on it).
double off_rail(const Shape& body, const std::array<gp_Pnt, 4>& rail, double limit) {
  const Boundary boundary(body);
  double worst = 0.0;
  for (int k = 0; k <= 16; ++k) {
    worst = std::max(worst, boundary.off(bezier_point(rail, k / 16.0), limit));
  }
  return worst;
}

// The largest distance from the body's boundary of points of its side
// faces mirrored in x: 0 for a body that is its own mirror image. The side
// faces are whole surfaces, so every point of their parameter ranges is on
// them; the planar caps are left out, their parameter ranges reaching
// beyond their round outlines (points there are off the body, mirrored or
// not).
double off_mirror(const Shape& body, double limit) {
  const Boundary boundary(body);
  double worst = 0.0;
  for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane) {
      continue;
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i <= 4; ++i) {
      for (int j = 0; j <= 5; ++j) {
        const gp_Pnt p = surface.Value(u0 + (u1 - u0) * (0.05 + 0.9 * i / 4), v0 + (v1 - v0) * j / 5);
        worst = std::max(worst, boundary.off(mirrored_in_x(p), limit));
      }
    }
  }
  return worst;
}

// How far the body's side stands out beyond either of its two mirrored
// rails in the plane y = 0 (mitcad#2374), at the levels from z0 to z1 in
// `steps` steps (the sections' heights among them), printed: the largest
// amount on either side, or 1e9 where a level could not be cut.
double beyond_rails(const Shape& body, double z0, double z1, int steps) {
  const std::vector<loft_outermost::Level> levels = loft_outermost::levels(body.occt(), z0, z1, steps);
  double worst = 0.0;
  double at = z0;
  for (const loft_outermost::Level& level : levels) {
    const double beyond = std::max(level.right_beyond, level.left_beyond);
    if (beyond > worst) {
      worst = beyond;
      at = level.z;
    }
  }
  std::fprintf(stderr, "  the side beyond its rails: %.3g mm at most (z = %.4g, %zu of %d levels)\n", worst, at,
               levels.size(), steps - 1);
  return levels.size() + 1 == static_cast<std::size_t>(steps) ? worst : 1.0e9;
}

// Two mirrored rails, bent, through rounded rectangles to a circle
// (mitcad#2320, GitHub #607): 100 x 50 at z = 0 and 150 x 75 at z = 100,
// rounded by 10, to a circle of radius 15 at z = 200, the rails through
// the middles of the short sides and opposite points of the circle. The
// body is its own mirror image in x and passes through both rails, with
// Tangent Edges Merge (each section one closed edge, its seam off the
// rails) and Keep (the circle starting off the rails too). The section is
// stretched between the rails (mitcad#2374), the short sides' straight runs
// moving with their rails, and the loft without the bend blends
// neighbouring sections (mitcad#2533): each rail is the side's outermost
// line at and between all sections (below).
void test_loft_rails_rounded() {
  const std::array<gp_Pnt, 4> right{gp_Pnt(50, 0, 0), gp_Pnt(100, 0, 50), gp_Pnt(235.0 / 3, 0, 150),
                                    gp_Pnt(15, 0, 200)};
  const std::array<gp_Pnt, 4> left{mirrored_in_x(right[0]), mirrored_in_x(right[1]), mirrored_in_x(right[2]),
                                   mirrored_in_x(right[3])};
  // (The rail crosses the middle section where it meets it.)
  CHECK(near_point(bezier_point(right, 0.5), gp_Pnt(75, 0, 100)));
  Region neck = circle(21, 0, 0, 15);
  neck.loops.front().segments.front().rotation = 0.7;
  LoftSpec bottle;
  bottle.feature = "F7";
  bottle.sections = {region_at(0, rounded_rectangle(1, 100, 50, 10)),
                     region_at(100, rounded_rectangle(11, 150, 75, 10)), region_at(200, neck)};
  bottle.rails = {cubic_rail(right), cubic_rail(left)};
  for (const bool merge : {true, false}) {
    std::fprintf(stderr, "rounded sections, tangent edges %s\n", merge ? "merged" : "kept");
    bottle.merge_tangent = merge;
    const ShapePtr body = loft(bottle);
    CHECK(valid(*body) && edge_names_unique(*body));
    // Merged: each section one closed edge, its seam moved to a rail, so
    // the side is the two halves between the rails, and the caps.
    if (merge) {
      CHECK(body->face_count() == 4);
    }
    CHECK(off_rail(*body, right, 1e-4) < 1e-4 && off_rail(*body, left, 1e-4) < 1e-4);
    const double mirror = off_mirror(*body, 1e-6);
    std::fprintf(stderr, "  side mirrored in x: %.3g mm off the body\n", mirror);
    CHECK(mirror < 1e-6);
    const BoundingBox box = bounding_box(*body);
    CHECK(near(box.max.X(), -box.min.X(), 1e-6));
    CHECK(volume(*body) > 0);
    // Each rail the side's outermost line at and between the sections
    // (mitcad#2374, mitcad#2533), every 10 mm, within the rail tolerance.
    // The stretch moves a straight run through a rail as the rail
    // (mitcad#2374), and the loft without the bend blends the two sections
    // on either side of each place with weights that are never negative
    // (mitcad#2533), so its rails' vertex lines stay outermost between the
    // sections. Before mitcad#2533 the three sections were interpolated
    // along the loft by one quadratic, whose weight of the circle is -0.125
    // halfway between the rectangles; next to the rail the circle curves
    // in where the rectangles' short sides run straight, and the side
    // stood out by 0.107 mm merged and 0.0818 kept at z = 50 (GitHub #607's
    // design 0.108 mm; 2.69 mm before mitcad#2374).
    CHECK(beyond_rails(*body, 100, 200, 10) < 1e-4);
    CHECK(beyond_rails(*body, 0, 100, 10) < 1e-4);
  }
}

// --- Rails of splines and of chains (mitcad#2373)

using Spline = occ::handle<Geom_BSplineCurve>;

// The cubic through the points at their chord lengths, with `end` (a
// derivative per millimetre of chord) at the last.
Spline spline_through(const std::vector<gp_Pnt>& points, const EndDerivatives& end) {
  std::vector<double> params{0.0};
  for (std::size_t i = 1; i < points.size(); ++i) {
    params.push_back(params.back() + points[i].Distance(points[i - 1]));
  }
  return detail::interpolate_with_ends(points, params, {}, end);
}

// The spline mirrored in x, pole by pole.
Spline mirrored_spline(const Spline& spline) {
  Spline copy = Handle(Geom_BSplineCurve)::DownCast(spline->Copy());
  for (int k = 1; k <= copy->NbPoles(); ++k) {
    copy->SetPole(k, mirrored_in_x(copy->Pole(k)));
  }
  return copy;
}

// A rail's piece along the spline (its knots flat, as a sketch's spline
// gives them).
PathCurve spline_piece(const std::string& name, const Spline& spline) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = spline->Degree();
  for (int k = 1; k <= spline->NbPoles(); ++k) {
    piece.curve.poles.push_back(spline->Pole(k));
  }
  const NCollection_Array1<double>& flat = spline->KnotSequence();
  for (int k = flat.Lower(); k <= flat.Upper(); ++k) {
    piece.curve.knots.push_back(flat(k));
  }
  return piece;
}

PathCurve line_piece(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// Points along a spline, and along the line a-b, 32 pieces each.
std::vector<gp_Pnt> along_spline(const Spline& spline) {
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= 32; ++k) {
    points.push_back(spline->Value(spline->FirstParameter() +
                                   (spline->LastParameter() - spline->FirstParameter()) * k / 32.0));
  }
  return points;
}

std::vector<gp_Pnt> along_line(const gp_Pnt& a, const gp_Pnt& b) {
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= 32; ++k) {
    points.emplace_back(a.XYZ() + (b.XYZ() - a.XYZ()) * (k / 32.0));
  }
  return points;
}

// The largest distance of the points from the body's boundary (within
// `limit` each, that of a place on it).
double off_points(const Shape& body, const std::vector<gp_Pnt>& points, double limit) {
  const Boundary boundary(body);
  double worst = 0.0;
  for (const gp_Pnt& p : points) {
    worst = std::max(worst, boundary.off(p, limit));
  }
  return worst;
}

// The bottle of a forum post (mitcad#2373, follow-up of mitcad#2320): four
// sections, rounded rectangles 100 x 50 at z = 0 and 150 x 75 at z = 100
// (rounded by 10) and circles of radius 15 at z = 200 and z = 230, with two
// mirrored spline rails through the middles of the rectangles' short sides
// and opposite points of the circles. It failed with "the loft could not be
// bent to follow its rails": one cubic fitted through the whole bend
// towards a rail missed it near the middle sections, where the arc length
// along the rail (a cubic per span) changes its second derivative. Built
// with Tangent Edges Merge and Keep, it is its own mirror image in x and
// passes through both rails, each the side's outermost line at and between
// all sections (mitcad#2374, mitcad#2533).
void test_loft_rails_four_sections() {
  const Spline right = spline_through({gp_Pnt(50, 0, 0), gp_Pnt(75, 0, 100), gp_Pnt(30, 0, 130),
                                       gp_Pnt(15, 0, 170), gp_Pnt(15, 0, 200), gp_Pnt(15, 0, 230)},
                                      {});
  const Spline left = mirrored_spline(right);
  Region neck = circle(21, 0, 0, 15);
  neck.loops.front().segments.front().rotation = 0.7;
  Region top = circle(31, 0, 0, 15);
  top.loops.front().segments.front().rotation = -0.4;
  LoftSpec bottle;
  bottle.feature = "F9";
  bottle.sections = {region_at(0, rounded_rectangle(1, 100, 50, 10)),
                     region_at(100, rounded_rectangle(11, 150, 75, 10)), region_at(200, neck), region_at(230, top)};
  bottle.rails = {{spline_piece("c1", right)}, {spline_piece("c2", left)}};
  for (const bool merge : {true, false}) {
    std::fprintf(stderr, "four sections, tangent edges %s\n", merge ? "merged" : "kept");
    bottle.merge_tangent = merge;
    const ShapePtr body = loft(bottle);
    CHECK(valid(*body) && edge_names_unique(*body));
    if (merge) {
      CHECK(body->face_count() == 4);
    }
    CHECK(off_points(*body, along_spline(right), 1e-4) < 1e-4 &&
          off_points(*body, along_spline(left), 1e-4) < 1e-4);
    const double mirror = off_mirror(*body, 1e-6);
    std::fprintf(stderr, "  side mirrored in x: %.3g mm off the body\n", mirror);
    CHECK(mirror < 1e-6);
    const BoundingBox box = bounding_box(*body);
    CHECK(near(box.max.X(), -box.min.X(), 1e-6));
    CHECK(volume(*body) > 0);
    // How far the side stands out beyond the rails (mitcad#2374), every
    // 10 mm: nowhere, within the rail tolerance, the loft without the bend
    // blending neighbouring sections (mitcad#2533; as in
    // test_loft_rails_rounded). The cubic interpolation of the four
    // sections along the loft before put the side 0.315 mm merged and
    // 0.235 kept beyond the rails between the rectangles, at z = 50.
    CHECK(beyond_rails(*body, 0, 230, 23) < 1e-4);
  }
}

// Rails that are chains of a spline and a line (mitcad#2373, GitHub #610):
// the sections of test_loft_rails_rounded, each rail a spline from the
// bottom rectangle's side through the middle one's up to x = 15 at z = 170
// and on from there as a line straight up to the circle at z = 200. Where
// the spline arrives straight up the rail's curvature jumps at the joint;
// where it arrives slanted the rail turns a corner there. One cubic fitted
// through the whole bend missed either ("the loft could not be bent to
// follow its rails"); fitted on both sides of the joint, the loft follows
// the rail with a crease where the rail has a corner. Both rails, and each
// alone, with Tangent Edges Merge and Keep; the mirrored pair is its own
// mirror image in x.
void test_loft_rails_chained() {
  const std::vector<gp_Pnt> through{gp_Pnt(50, 0, 0), gp_Pnt(75, 0, 100), gp_Pnt(30, 0, 130), gp_Pnt(15, 0, 170)};
  std::vector<gp_Pnt> mirrored;
  for (const gp_Pnt& p : through) {
    mirrored.push_back(mirrored_in_x(p));
  }
  EndDerivatives up;
  up.first = gp_Vec(0, 0, 1);
  EndDerivatives slanted;
  slanted.first = gp_Vec(0.3, 0, 1).Normalized();
  const Spline right = spline_through(through, up);
  const Spline left_smooth = mirrored_spline(right);
  // Arriving inwards, the line then going straight up: a corner.
  const Spline left_corner = spline_through(mirrored, slanted);
  const gp_Pnt joint_right(15, 0, 170);
  const gp_Pnt top_right(15, 0, 200);
  const gp_Pnt joint_left = mirrored_in_x(joint_right);
  const gp_Pnt top_left = mirrored_in_x(top_right);
  Region neck = circle(21, 0, 0, 15);
  neck.loops.front().segments.front().rotation = 0.7;
  LoftSpec bottle;
  bottle.feature = "F7";
  bottle.sections = {region_at(0, rounded_rectangle(1, 100, 50, 10)),
                     region_at(100, rounded_rectangle(11, 150, 75, 10)), region_at(200, neck)};
  const Path right_rail{spline_piece("c1", right), line_piece("c27", joint_right, top_right)};
  std::vector<gp_Pnt> right_points = along_spline(right);
  for (const gp_Pnt& p : along_line(joint_right, top_right)) {
    right_points.push_back(p);
  }
  for (const bool corner : {false, true}) {
    const Spline& left = corner ? left_corner : left_smooth;
    const Path left_rail{spline_piece("c15", left), line_piece("c28", joint_left, top_left)};
    std::vector<gp_Pnt> left_points = along_spline(left);
    for (const gp_Pnt& p : along_line(joint_left, top_left)) {
      left_points.push_back(p);
    }
    for (const bool merge : {true, false}) {
      std::fprintf(stderr, "chained rails, the left one %s, tangent edges %s\n",
                   corner ? "with a corner" : "smooth", merge ? "merged" : "kept");
      bottle.merge_tangent = merge;
      bottle.rails = {right_rail, left_rail};
      const auto started = std::chrono::steady_clock::now();
      const ShapePtr body = loft(bottle);
      std::fprintf(stderr, "  built in %.2f s\n",
                   std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count());
      CHECK(valid(*body) && edge_names_unique(*body));
      const double off_right = off_points(*body, right_points, 1e-4);
      const double off_left = off_points(*body, left_points, 1e-4);
      std::fprintf(stderr, "  rails off the body: %.3g and %.3g mm\n", off_right, off_left);
      CHECK(off_right < 1e-4 && off_left < 1e-4);
      if (!corner) {
        const double mirror = off_mirror(*body, 1e-6);
        std::fprintf(stderr, "  side mirrored in x: %.3g mm off the body\n", mirror);
        CHECK(mirror < 1e-6);
      }
      CHECK(volume(*body) > 0);
      // Each chain alone.
      bottle.rails = {left_rail};
      const ShapePtr left_alone = loft(bottle);
      CHECK(valid(*left_alone) && off_points(*left_alone, left_points, 1e-4) < 1e-4);
      if (!corner) {
        bottle.rails = {right_rail};
        const ShapePtr right_alone = loft(bottle);
        CHECK(valid(*right_alone) && off_points(*right_alone, right_points, 1e-4) < 1e-4);
      }
    }
  }
}

// A rail the loft cannot be bent to follow (mitcad#2373): the circles of
// the tube in test_loft_rails with a straight rail on one side and on the
// other a cubic Bezier from (-10, 0, 0) to (-10, 0, 40) whose derivative
// vanishes halfway (P2 - P1 = P0 - P3): a cusp at (-5.5, 0, 12.5) inside
// its one span, where the rail turns back on itself. No knot or joint
// is there, so no piece of the bends ends there, and no smooth piece
// reaches the corner the bend has there. The error names the rail by its
// place among the rails and says where along the loft, in words; its
// number, how far along it and the point are for agents.
void test_loft_rail_not_followed() {
  const std::array<gp_Pnt, 4> cusp{gp_Pnt(-10, 0, 0), gp_Pnt(-4, 0, 30), gp_Pnt(-4, 0, -10), gp_Pnt(-10, 0, 40)};
  CHECK(near_point(bezier_point(cusp, 0.5), gp_Pnt(-5.5, 0, 12.5)));
  LoftSpec tube;
  tube.feature = "F5";
  tube.sections = {region_at(0, circle(1, 0, 0, 10)), region_at(40, circle(2, 0, 0, 10))};
  tube.rails = {line_rail(gp_Pnt(10, 0, 0), gp_Pnt(10, 0, 40)), cubic_rail(cusp)};
  std::string message;
  try {
    loft(tube);
  } catch (const std::exception& error) {
    message = error_message(error.what());
    std::fprintf(stderr, "rail with a cusp: %s\n", error.what());
  }
  CHECK(message.find("the loft could not be bent to follow the second rail ") == 0);
  CHECK(message.find("from the first profile to the second profile") != std::string::npos);
  CHECK(message.find("rail 2") == std::string::npos && message.find("mm") == std::string::npos);
}

// The number of wires of the body's face `name`: its holes and its outer
// boundary.
int wires_of(const Shape& body, const std::string& name) {
  const std::vector<int> faces = body.find_faces(name);
  if (faces.size() != 1) {
    return -1;
  }
  int count = 0;
  for (TopExp_Explorer w(body.face(faces.front()), TopAbs_WIRE); w.More(); w.Next()) {
    ++count;
  }
  return count;
}

// Face sections with holes loft their outer boundary (mitcad#1183); sketch
// regions with holes are still refused (test_sweeps.cpp).
void test_loft_face_holes() {
  // The post of the tangent and smooth lofts above with a 5 mm hole down
  // its middle: the same lofts, the hole left out.
  const ShapePtr ring = extrude("F2", {with_hole(circle(1, 0, 0, 10), 2, 5)}, 0, 20);
  CHECK_NEAR(volume(*ring), kPi * 75 * 20);
  LoftSpec up;
  up.feature = "F7";
  LoftSection top;
  top.kind = LoftSection::Kind::Face;
  top.body = ring;
  top.face = "F2:end(r{c1})";
  up.sections = {top, region_at(40, circle(3, 0, 0, 5))};
  // Free: the frustum from the outer circle to the 5 mm one 20 mm above.
  const ShapePtr frustum = loft(up);
  CHECK(valid(*frustum));
  CHECK_NEAR_TOL(volume(*frustum), kPi * 20 * (100 + 50 + 25) / 3, 1e-6);
  CHECK(faces_named(*frustum, "F7:start(F2:end(r{c1}))") == 1 && faces_named(*frustum, "F7:end(r{c3})") == 1);
  CHECK(faces_named(*frustum, "F7:side(" + edge("F2:side(c1)", "F2:end(r{c1})") + ")") == 1);
  const double seam = std::sqrt(425.0);
  up.start = condition(LoftEnd::Kind::Tangent);
  const ShapePtr tangent = loft(up);
  CHECK(valid(*tangent) && edge_names_unique(*tangent));
  CHECK_NEAR_TOL(volume(*tangent), kPi * (40 * seam / 7 + 27700.0 / 21), 1e-6);
  up.start = condition(LoftEnd::Kind::Smooth);
  const ShapePtr smooth = loft(up);
  CHECK(valid(*smooth) && edge_names_unique(*smooth));
  CHECK_NEAR_TOL(volume(*smooth), kPi * (67675 * seam / 12012 + 405595.0 * 20 / 6006), 1e-6);
  // The ring keeps its hole.
  CHECK(wires_of(*ring, "F2:end(r{c1})") == 2 && ring->find_faces("F2:side(c2)").size() == 1);

  // An octagonal ring to a round one on another body: the octagon 20 mm
  // to its corners with an 8 mm hole, 10 high, up to the bottom of a
  // 12 mm ring with a 6 mm hole from z = 40 to 50; free, and tangent to
  // the octagon's walls and smooth to the round ring's wall.
  const Region eight = octagon(1, 20);
  const ShapePtr lower = extrude("F2", {with_hole(eight, 9, 8)}, 0, 10);
  const ShapePtr upper = extrude("F3", {with_hole(circle(11, 0, 0, 12), 12, 6)}, 40, 50);
  LoftSpec bridge;
  bridge.feature = "F5";
  LoftSection from;
  from.kind = LoftSection::Kind::Face;
  from.body = lower;
  from.face = face_name("F2", "end", eight.name);
  LoftSection to;
  to.kind = LoftSection::Kind::Face;
  to.body = upper;
  to.face = "F3:start(r{c11})";
  bridge.sections = {from, to};
  // Between the round ring's outline and the octagon's over the 30 mm.
  const double round_area = kPi * 144;
  const double octagon_area = 2 * std::sqrt(2.0) * 400;
  for (const auto& [start, end] :
       {std::pair{LoftEnd::Kind::Free, LoftEnd::Kind::Free}, {LoftEnd::Kind::Tangent, LoftEnd::Kind::Smooth}}) {
    bridge.start = condition(start);
    bridge.end = condition(end);
    const ShapePtr bridged = loft(bridge);
    CHECK(valid(*bridged) && edge_names_unique(*bridged));
    const double v = volume(*bridged);
    CHECK(v > round_area * 30 && v < octagon_area * 30);
    CHECK(faces_named(*bridged, "F5:start(" + from.face + ")") == 1 &&
          faces_named(*bridged, "F5:end(" + to.face + ")") == 1);
    CHECK(faces_named(*bridged, "F5:side(" + edge("F2:side(c1[c8,c2])", from.face) + ")") == 1);
  }
  CHECK(wires_of(*lower, from.face) == 2 && wires_of(*upper, to.face) == 2);
}

} // namespace

// In two parts that run beside each other (mitcad#4858: the whole took
// over five minutes, the lofts with rails of a spline and a line over three
// of them).
void skin_tests_1() {
  guarded("interpolation with end derivatives", test_interpolation);
  guarded("piecewise cubic Hermite interpolation", test_hermite);
  guarded("blends between neighbouring values", test_blend);
  guarded("fields along curves", test_fields);
  guarded("gordon surfaces", test_gordon);
  guarded("lofts with end conditions", test_loft_conditions);
  guarded("lofts with direction ends by quarters round circles", test_loft_conditions_by_quarters);
  guarded("lofts with rails", test_loft_rails);
  guarded("lofts with rails on unmatched sections", test_loft_rails_unmatched);
  guarded("lofts from faces with holes", test_loft_face_holes);
  guarded("lofts with mirrored rails on rounded sections", test_loft_rails_rounded);
  guarded("lofts with mirrored spline rails through four sections", test_loft_rails_four_sections);
}

void skin_tests_2() {
  guarded("lofts with rails of a spline and a line", test_loft_rails_chained);
  guarded("lofts with a rail they cannot follow", test_loft_rail_not_followed);
}

} // namespace test
