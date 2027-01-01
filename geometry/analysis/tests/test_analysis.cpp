// SPDX-License-Identifier: MIT
// Geometry analysis tests against analytic values.

#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/compare.hpp"
#include "mitcad/analysis/interference.hpp"
#include "mitcad/analysis/measure.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/analysis/section.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Wire.hxx>
#include <BRepLib.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomAPI.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pln.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <Extrema_ExtAlgo.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Precision.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <gp_GTrsf.hxx>
#include <math.hxx>
#include <math_Vector.hxx>
#include <gp_Ax1.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax2d.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>

#include "bundled_test.hpp"

// windows.h (which OCCT headers such as Message_ProgressIndicator.hxx may
// bring in on Windows) defines near and far as empty macros, which would
// break near() below.
#ifdef near
#undef near
#endif
#ifdef far
#undef far
#endif

namespace {

constexpr double kPi = 3.14159265358979323846;
int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_analysis.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Relative closeness for values of any size.
bool near(double a, double b, double tolerance = 1e-9) {
  return std::abs(a - b) <= tolerance * std::max(1.0, std::abs(b));
}

bool near_vec(const mitcad::analysis::Vec3& a, double x, double y, double z,
              double tolerance = 1e-9) {
  return near(a.x, x, tolerance) && near(a.y, y, tolerance) && near(a.z, z, tolerance);
}

// A unit vector parallel (or antiparallel) to (x, y, z).
bool parallel(const mitcad::analysis::Vec3& a, double x, double y, double z) {
  return std::abs(std::abs(a.x * x + a.y * y + a.z * z) - 1.0) < 1e-9;
}

template <class F>
bool throws(F&& f) {
  try {
    f();
  } catch (const mitcad::analysis::Error&) {
    return true;
  }
  return false;
}

using mitcad::analysis::Plane;

TopoDS_Shape box(double x, double y, double z, double dx, double dy, double dz) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape();
}

TopoDS_Shape moved(const TopoDS_Shape& shape, const gp_Trsf& transform) {
  return BRepBuilderAPI_Transform(shape, transform, true).Shape();
}

TopoDS_Face face_with_normal(const TopoDS_Shape& shape, double x, double y, double z) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    // Box faces: the outward normal is the plane axis, flipped for reversed faces.
    gp_Dir normal = BRepAdaptor_Surface(face).Plane().Axis().Direction();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    if (normal.IsParallel(gp_Dir(x, y, z), 1e-9) && normal.Dot(gp_Dir(x, y, z)) > 0.0) {
      return face;
    }
  }
  return TopoDS_Face();
}

TopoDS_Edge circular_edge(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    if (BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() == GeomAbs_Circle) {
      return TopoDS::Edge(it.Current());
    }
  }
  return TopoDS_Edge();
}

TopoDS_Face face_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == type) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

void test_box_properties() {
  const double a = 10.0;
  const double b = 20.0;
  const double c = 30.0;
  const double density = 7.85; // steel, g/cm^3
  const auto p = mitcad::analysis::physical_properties(box(0, 0, 0, a, b, c), density);
  const double m = a * b * c * density * 1e-6;
  CHECK(near(p.volume, 6000.0));
  CHECK(near(p.area, 2200.0));
  CHECK(near(p.mass, m));
  CHECK(near_vec(p.center_of_mass, 5.0, 10.0, 15.0));
  CHECK(near(p.inertia[0][0], m * (b * b + c * c) / 12.0));
  CHECK(near(p.inertia[1][1], m * (a * a + c * c) / 12.0));
  CHECK(near(p.inertia[2][2], m * (a * a + b * b) / 12.0));
  CHECK(std::abs(p.inertia[0][1]) < 1e-12 && std::abs(p.inertia[1][2]) < 1e-12);
  // Ascending principal moments: about z, y, x.
  CHECK(near(p.principal_moments[0], m * (a * a + b * b) / 12.0));
  CHECK(near(p.principal_moments[2], m * (b * b + c * c) / 12.0));
  CHECK(parallel(p.principal_axes[0], 0, 0, 1));
  CHECK(parallel(p.principal_axes[1], 0, 1, 0));
  CHECK(parallel(p.principal_axes[2], 1, 0, 0));
  CHECK(!p.bounds.empty && near_vec(p.bounds.max, 10.0, 20.0, 30.0));

  // Turned 30 degrees about z: same moments, rotated axes.
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), kPi / 6.0);
  const auto r = mitcad::analysis::physical_properties(moved(box(0, 0, 0, a, b, c), turn), density);
  for (int i = 0; i < 3; ++i) {
    CHECK(near(r.principal_moments[static_cast<std::size_t>(i)],
               p.principal_moments[static_cast<std::size_t>(i)], 1e-9));
  }
  CHECK(parallel(r.principal_axes[2], std::cos(kPi / 6.0), std::sin(kPi / 6.0), 0.0));
  CHECK(near(r.inertia[0][1], r.inertia[1][0]));
  CHECK(std::abs(r.inertia[0][1]) > 1e-6);
}

void test_round_properties() {
  const double radius = 5.0;
  const double height = 20.0;
  const auto cyl = mitcad::analysis::physical_properties(
      BRepPrimAPI_MakeCylinder(radius, height).Shape(), 2.7);
  const double v = kPi * radius * radius * height;
  const double m = v * 2.7e-6;
  CHECK(near(cyl.volume, v, 1e-9));
  CHECK(near(cyl.area, 2.0 * kPi * radius * (radius + height), 1e-9));
  CHECK(near_vec(cyl.center_of_mass, 0.0, 0.0, 10.0, 1e-9));
  CHECK(near(cyl.inertia[2][2], m * radius * radius / 2.0, 1e-9));
  CHECK(near(cyl.inertia[0][0], m * (3.0 * radius * radius + height * height) / 12.0, 1e-9));

  const double r = 10.0;
  const auto sphere = mitcad::analysis::physical_properties(
      BRepPrimAPI_MakeSphere(gp_Pnt(1.0, 2.0, 3.0), r).Shape());
  const double ms = 4.0 / 3.0 * kPi * r * r * r * 1e-6;
  CHECK(near(sphere.volume, 4.0 / 3.0 * kPi * r * r * r, 1e-9));
  CHECK(near(sphere.area, 4.0 * kPi * r * r, 1e-9));
  CHECK(near(sphere.mass, ms, 1e-9));
  CHECK(near_vec(sphere.center_of_mass, 1.0, 2.0, 3.0, 1e-9));
  for (std::size_t i = 0; i < 3; ++i) {
    CHECK(near(sphere.principal_moments[i], 0.4 * ms * r * r, 1e-9));
  }
}

// Faces bounded by B-splines of many spans (mitcad#139): a hole through a
// cylinder of a stored body was bounded by a cubic of 132 spans fitted to
// the intersection, and the face measured 141 mm² too small with OCCT's
// fixed Gauss rule (at most 61 points along a boundary curve, not split at
// its knots, integrated from the far side of the face to the curve, so its
// error on the curve is multiplied by that distance). Faces are integrated
// span by span (mitcad#140). Here a plate of 500 mm with a hole near one
// side bounded by a closed cubic of 132 spans through points alternately
// 0.01 mm out of and into a circle, whose area is exact span by span
// (x y' is a polynomial of degree 5 on each), and a thread's band, bounded
// by helices that are lines in the cylinder's parameter space stored as
// cubics of 200 spans.
void test_spline_bounded_properties() {
  const double radius = 25.0;
  const double cx = 450.0;
  const double cy = 250.0;
  const int count = 132;
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 0; i < count; ++i) {
    const double angle = 2.0 * kPi * i / count;
    const double r = radius + (i % 2 == 0 ? 0.01 : -0.01);
    points->SetValue(i + 1, gp_Pnt(cx + r * std::cos(angle), cy + r * std::sin(angle), 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
  CHECK(curve->Degree() == 3 && curve->NbKnots() > 61);
  math_Vector gauss(1, 4);
  math_Vector weights(1, 4);
  math::GaussPoints(4, gauss);
  math::GaussWeights(4, weights);
  double hole = 0.0;
  for (int k = 1; k < curve->NbKnots(); ++k) {
    const double a = curve->Knot(k);
    const double b = curve->Knot(k + 1);
    for (int g = 1; g <= 4; ++g) {
      gp_Pnt p;
      gp_Vec d;
      curve->D1(0.5 * (a + b) + 0.5 * (b - a) * gauss(g), p, d);
      hole += weights(g) * 0.5 * (b - a) * (p.X() - cx) * d.Y();
    }
  }
  CHECK(near(hole, kPi * radius * radius, 1e-5));
  BRepBuilderAPI_MakeFace plate(gp_Pln(gp::XOY()),
                                BRepBuilderAPI_MakePolygon(gp_Pnt(0, 0, 0), gp_Pnt(500, 0, 0),
                                                           gp_Pnt(500, 500, 0), gp_Pnt(0, 500, 0), true)
                                    .Wire());
  plate.Add(TopoDS::Wire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire().Reversed()));
  CHECK(plate.IsDone());
  const GProp_GProps p = mitcad::analysis::surface_properties(plate.Face());
  CHECK(near(p.Mass(), 500.0 * 500.0 - hole, 1e-10));

  // The band: 1 rad wide, two turns up 20 mm on a cylinder of 5 mm, its
  // area 5 mm times its parallelogram's in the parameter space.
  const double r = 5.0;
  const double width = 1.0;
  const double turns = 4.0 * kPi;
  const double height = 20.0;
  const occ::handle<Geom_CylindricalSurface> cylinder = new Geom_CylindricalSurface(gp::XOY(), r);
  const auto helix = [&](const gp_Pnt2d& from) {
    const gp_Vec2d along(turns, height);
    occ::handle<Geom2d_BSplineCurve> spline = Geom2dConvert::CurveToBSplineCurve(
        new Geom2d_TrimmedCurve(new Geom2d_Line(from, gp_Dir2d(along)), 0.0, along.Magnitude()));
    spline->IncreaseDegree(3);
    for (int k = 1; k < 200; ++k) {
      spline->InsertKnot(along.Magnitude() * k / 200.0);
    }
    return spline;
  };
  const auto line = [&](const gp_Pnt2d& from, const gp_Pnt2d& to) {
    return occ::handle<Geom2d_Curve>(new Geom2d_TrimmedCurve(
        new Geom2d_Line(from, gp_Dir2d(gp_Vec2d(from, to))), 0.0, from.Distance(to)));
  };
  const gp_Pnt2d a(0.0, 0.0);
  const gp_Pnt2d b(width, 0.0);
  const gp_Pnt2d c(width + turns, height);
  const gp_Pnt2d d(turns, height);
  const occ::handle<Geom2d_BSplineCurve> left = helix(a);
  CHECK(left->NbKnots() > 61);
  BRepBuilderAPI_MakeWire band;
  band.Add(BRepBuilderAPI_MakeEdge(line(a, b), cylinder).Edge());
  band.Add(BRepBuilderAPI_MakeEdge(helix(b), cylinder).Edge());
  band.Add(BRepBuilderAPI_MakeEdge(line(c, d), cylinder).Edge());
  band.Add(BRepBuilderAPI_MakeEdge(left->Reversed(), cylinder).Edge());
  CHECK(band.IsDone());
  TopoDS_Wire wire = band.Wire();
  BRepLib::BuildCurves3d(wire);
  const BRepBuilderAPI_MakeFace face(cylinder, wire);
  CHECK(face.IsDone());
  const GProp_GProps q = mitcad::analysis::surface_properties(face.Face());
  CHECK(near(q.Mass(), r * width * height, 1e-9));
}

// The integral of f over [a, b] with n Gauss points.
template <class F>
double gauss_sum(int n, double a, double b, const F& f) {
  math_Vector points(1, n);
  math_Vector weights(1, n);
  math::GaussPoints(n, points);
  math::GaussWeights(n, weights);
  double sum = 0.0;
  for (int i = 1; i <= n; ++i) {
    sum += weights(i) * 0.5 * (b - a) * f(0.5 * (a + b) + 0.5 * (b - a) * points(i));
  }
  return sum;
}

// The integral of f(t) over the curve's spans, n points on each: exact for
// the polynomials of a polynomial curve, to rounding for its arc length
// with 30.
template <class Curve, class F>
double span_sum(const occ::handle<Curve>& curve, int n, const F& f) {
  double sum = 0.0;
  for (int k = 1; k < curve->NbKnots(); ++k) {
    sum += gauss_sum(n, curve->Knot(k), curve->Knot(k + 1), f);
  }
  return sum;
}

occ::handle<Geom2d_Curve> segment(const gp_Pnt2d& from, const gp_Pnt2d& to) {
  return new Geom2d_TrimmedCurve(new Geom2d_Line(from, gp_Dir2d(gp_Vec2d(from, to))), 0.0, from.Distance(to));
}

// A line in the parameter space as a cubic of `spans` spans, as a thread's
// helix is stored.
occ::handle<Geom2d_BSplineCurve> spline_segment(const gp_Pnt2d& from, const gp_Pnt2d& to, int spans) {
  const double length = from.Distance(to);
  occ::handle<Geom2d_BSplineCurve> spline = Geom2dConvert::CurveToBSplineCurve(segment(from, to));
  spline->IncreaseDegree(3);
  NCollection_Array1<double> knots(1, spans - 1);
  NCollection_Array1<int> multiplicities(1, spans - 1);
  for (int k = 1; k < spans; ++k) {
    knots(k) = length * k / spans;
    multiplicities(k) = 1;
  }
  spline->InsertKnots(knots, multiplicities);
  return spline;
}

// A face of `surface` bounded by the curves in its parameter space, in turn.
TopoDS_Face face_from_pcurves(const occ::handle<Geom_Surface>& surface,
                              const std::vector<occ::handle<Geom2d_Curve>>& curves) {
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (const auto& curve : curves) {
    builder.Add(wire, BRepBuilderAPI_MakeEdge(curve, surface).Edge());
  }
  TopoDS_Face face;
  builder.MakeFace(face, surface, 1e-7);
  builder.Add(face, wire);
  BRepLib::BuildCurves3d(face);
  return face;
}

// A planar face turned so that its normal points along `outward`.
TopoDS_Face facing(const TopoDS_Face& face, const gp_Dir& outward) {
  gp_Dir normal = BRepAdaptor_Surface(face).Plane().Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal.Dot(outward) < 0.0 ? TopoDS::Face(face.Reversed()) : face;
}

TopoDS_Compound compound_of(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const auto& shape : shapes) {
    builder.Add(compound, shape);
  }
  return compound;
}

// A closed cubic through `count` points around an ellipse, every other
// point `wobble` out of it.
occ::handle<Geom_BSplineCurve> closed_spline(double cx, double cy, double a, double b, int count,
                                            double wobble) {
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 0; i < count; ++i) {
    const double angle = 2.0 * kPi * i / count;
    const double out = i % 2 == 0 ? wobble : -wobble;
    points->SetValue(i + 1, gp_Pnt(cx + (a + out) * std::cos(angle), cy + (b + out) * std::sin(angle), 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-9);
  interpolate.Perform();
  return interpolate.Curve();
}

gp_Pnt as_pnt(const mitcad::analysis::Vec3& v) { return gp_Pnt(v.x, v.y, v.z); }

bool near_point(const gp_Pnt& a, const gp_Pnt& b, double size, double tolerance = 1e-9) {
  return a.Distance(b) <= tolerance * size;
}

// Measures against exact values (mitcad#140): each face is integrated span
// by span, so these come out within 1e-9 where OCCT's fixed Gauss rule
// (61 points across a whole face) and its adaptive rule (which refines
// along the boundary curves only) did not.
void test_span_by_span_properties() {
  // Bands on a cylinder of 5 mm between helices over 2.25 turns up 20 mm,
  // cubics of 2574 spans: 1 rad wide, and 2 pi wide, the whole side of a
  // cylinder, closed by its two discs.
  const double r = 5.0;
  const double height = 20.0;
  const double turns = 4.5 * kPi;
  const occ::handle<Geom_CylindricalSurface> cylinder = new Geom_CylindricalSurface(gp::XOY(), r);
  const auto band = [&](double width) {
    const gp_Pnt2d a(0.0, 0.0);
    const gp_Pnt2d b(width, 0.0);
    const gp_Pnt2d c(width + turns, height);
    const gp_Pnt2d d(turns, height);
    return face_from_pcurves(cylinder, {segment(a, b), spline_segment(b, c, 2574), segment(c, d),
                                        spline_segment(d, a, 2574)});
  };
  const double width = 1.0;
  const GProp_GProps narrow = mitcad::analysis::surface_properties(band(width));
  const double k = turns / height;
  const double cosines = (-std::cos(turns + width) + std::cos(turns) + std::cos(width) - 1.0) / k;
  const double sines = (std::sin(turns) - std::sin(turns + width) + std::sin(width)) / k;
  CHECK(near(narrow.Mass(), r * width * height));
  CHECK(near_point(narrow.CentreOfMass(),
                   gp_Pnt(r * cosines / (width * height), r * sines / (width * height), height / 2.0), height));
  const TopoDS_Shape solid = BRepPrimAPI_MakeCylinder(r, height).Shape();
  std::vector<TopoDS_Shape> faces{band(2.0 * kPi)};
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Plane) {
      faces.push_back(it.Current());
    }
  }
  const GProp_GProps inside = mitcad::analysis::volume_properties(compound_of(faces));
  CHECK(near(inside.Mass(), kPi * r * r * height));
  CHECK(near(mitcad::analysis::surface_properties(compound_of(faces)).Mass(), 2.0 * kPi * r * (r + height)));
  CHECK(near_point(inside.CentreOfMass(), gp_Pnt(0.0, 0.0, height / 2.0), height));

  // A prism 40 mm high over a closed cubic of 200 spans around an ellipse,
  // its side a surface of extrusion: its volume, centre and area from the
  // spans of the curve (x y', x² y' and y² x' are polynomials on each).
  const occ::handle<Geom_BSplineCurve> curve = closed_spline(100.0, 50.0, 30.0, 20.0, 200, 0.01);
  CHECK(curve->NbKnots() > 200);
  const auto at = [&](double t) {
    gp_Pnt p;
    gp_Vec d;
    curve->D1(t, p, d);
    return std::make_pair(p, d);
  };
  const double area = span_sum(curve, 8, [&](double t) { const auto [p, d] = at(t); return p.X() * d.Y(); });
  const double mx = span_sum(curve, 8, [&](double t) { const auto [p, d] = at(t); return 0.5 * p.X() * p.X() * d.Y(); });
  const double my = span_sum(curve, 8, [&](double t) { const auto [p, d] = at(t); return -0.5 * p.Y() * p.Y() * d.X(); });
  const double length = span_sum(curve, 30, [&](double t) { return at(t).second.Magnitude(); });
  const double h = 40.0;
  const TopoDS_Face profile =
      BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire()).Face();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 0.0, h)).Shape();
  const auto p = mitcad::analysis::physical_properties(prism);
  CHECK(near(p.volume, area * h));
  CHECK(near(p.area, 2.0 * area + length * h));
  CHECK(near_point(as_pnt(p.center_of_mass), gp_Pnt(mx / area, my / area, h / 2.0), 100.0));
  // The same as B-spline surfaces, the side of 200 spans across.
  const TopoDS_Shape nurbs = BRepBuilderAPI_NurbsConvert(prism).Shape();
  const auto n = mitcad::analysis::physical_properties(nurbs);
  CHECK(near(n.volume, area * h));
  CHECK(near(n.area, 2.0 * area + length * h));
  CHECK(near_point(as_pnt(n.center_of_mass), gp_Pnt(mx / area, my / area, h / 2.0), 100.0));

  // The side offset 1.5 mm out, a surface of 200 spans whose curve is not
  // a polynomial, closed by planes: against its curve's spans (30 points
  // integrate an offset span to rounding).
  const double offset = 1.5;
  const occ::handle<Geom_BSplineCurve> oval = closed_spline(0.0, 0.0, 30.0, 20.0, 200, 0.0);
  const occ::handle<Geom_OffsetCurve> out = new Geom_OffsetCurve(oval, offset, gp::DZ());
  const auto out_at = [&](double t) {
    gp_Pnt q;
    gp_Vec d;
    out->D1(t, q, d);
    return std::make_pair(q, d);
  };
  const double out_area = span_sum(oval, 30, [&](double t) { const auto [q, d] = out_at(t); return q.X() * d.Y(); });
  const double out_length = span_sum(oval, 30, [&](double t) { return out_at(t).second.Magnitude(); });
  const double out_mx = span_sum(oval, 30, [&](double t) { const auto [q, d] = out_at(t); return 0.5 * q.X() * q.X() * d.Y(); });
  const double out_my = span_sum(oval, 30, [&](double t) { const auto [q, d] = out_at(t); return -0.5 * q.Y() * q.Y() * d.X(); });
  const double oval_length = span_sum(oval, 30, [&](double t) { gp_Pnt q; gp_Vec d; oval->D1(t, q, d); return d.Magnitude(); });
  CHECK(near(out_length, oval_length + 2.0 * kPi * offset, 1e-12));
  const occ::handle<Geom_OffsetSurface> side =
      new Geom_OffsetSurface(new Geom_SurfaceOfLinearExtrusion(oval, gp::DZ()), offset);
  const TopoDS_Face side_face =
      BRepBuilderAPI_MakeFace(side, oval->FirstParameter(), oval->LastParameter(), 0.0, h, 1e-7).Face();
  CHECK(BRepAdaptor_Surface(side_face).GetType() == GeomAbs_OffsetSurface);
  const GProp_GProps s = mitcad::analysis::surface_properties(side_face);
  CHECK(near(s.Mass(), out_length * h));
  CHECK(near_point(s.CentreOfMass(),
                   gp_Pnt(span_sum(oval, 30, [&](double t) { const auto [q, d] = out_at(t); return q.X() * d.Magnitude(); }) / out_length,
                          span_sum(oval, 30, [&](double t) { const auto [q, d] = out_at(t); return q.Y() * d.Magnitude(); }) / out_length,
                          h / 2.0),
                   100.0));
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, h));
  const TopoDS_Face bottom = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(out).Edge()).Wire()).Face();
  const TopoDS_Face top = TopoDS::Face(moved(bottom, up));
  const TopoDS_Compound closed = compound_of({side_face, facing(bottom, -gp::DZ()), facing(top, gp::DZ())});
  const GProp_GProps o = mitcad::analysis::volume_properties(closed);
  const double oval_area = span_sum(oval, 8, [&](double t) { gp_Pnt q; gp_Vec d; oval->D1(t, q, d); return q.X() * d.Y(); });
  CHECK(near(out_area, oval_area + oval_length * offset + kPi * offset * offset, 1e-12));
  CHECK(near(o.Mass(), out_area * h));
  CHECK(near(mitcad::analysis::surface_properties(closed).Mass(), out_length * h + 2.0 * out_area));
  CHECK(near_point(o.CentreOfMass(), gp_Pnt(out_mx / out_area, out_my / out_area, h / 2.0), 100.0));

  // A profile from the axis out to a cubic of 200 spans, turned about it by
  // 2 pi and by 1.5 pi: surfaces of revolution of 200 spans along, the
  // volume and centre by Pappus from the profile's spans.
  const int count = 201;
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 0; i < count; ++i) {
    const double t = static_cast<double>(i) / (count - 1);
    const double out_x = i % 2 == 0 ? 0.01 : -0.01;
    points->SetValue(i + 1, gp_Pnt(10.0 + 3.0 * std::sin(3.0 * kPi * t) + out_x, 0.0, 30.0 * t));
  }
  GeomAPI_Interpolate interpolate(points, false, 1e-9);
  interpolate.Perform();
  const occ::handle<Geom_BSplineCurve> meridian = interpolate.Curve();
  CHECK(meridian->NbKnots() > 200);
  const auto m_at = [&](double t) {
    gp_Pnt q;
    gp_Vec d;
    meridian->D1(t, q, d);
    return std::make_pair(q, d);
  };
  const double moment = span_sum(meridian, 8, [&](double t) { const auto [q, d] = m_at(t); return 0.5 * q.X() * q.X() * d.Z(); });
  const double square = span_sum(meridian, 8, [&](double t) { const auto [q, d] = m_at(t); return q.X() * q.X() * q.X() / 3.0 * d.Z(); });
  const double raised = span_sum(meridian, 8, [&](double t) { const auto [q, d] = m_at(t); return 0.5 * q.X() * q.X() * q.Z() * d.Z(); });
  const double flat = span_sum(meridian, 8, [&](double t) { const auto [q, d] = m_at(t); return q.X() * d.Z(); });
  const double swept = span_sum(meridian, 30, [&](double t) { const auto [q, d] = m_at(t); return q.X() * d.Magnitude(); });
  const gp_Pnt first = meridian->StartPoint();
  const gp_Pnt last = meridian->EndPoint();
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(meridian).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(last, gp_Pnt(0.0, 0.0, last.Z())).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, last.Z()), gp::Origin()).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(gp::Origin(), first).Edge());
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const double r0 = first.X();
  const double r1 = last.X();
  for (const double angle : {2.0 * kPi, 1.5 * kPi}) {
    const TopoDS_Shape turned_profile = BRepPrimAPI_MakeRevol(section, gp_Ax1(gp::Origin(), gp::DZ()), angle).Shape();
    const auto t = mitcad::analysis::physical_properties(turned_profile);
    const double volume = angle * moment;
    const bool whole = angle > 6.0;
    CHECK(near(t.volume, volume));
    CHECK(near(t.area, angle * swept + angle * (r0 * r0 + r1 * r1) / 2.0 + (whole ? 0.0 : 2.0 * flat)));
    CHECK(near_point(as_pnt(t.center_of_mass),
                     gp_Pnt(square * std::sin(angle) / volume, square * (1.0 - std::cos(angle)) / volume,
                            angle * raised / volume),
                     30.0));
  }

  // A cylinder of 5 mm scaled 2 times along x: rational B-spline patches
  // and curves around an ellipse of 10 by 5 mm.
  gp_GTrsf stretch;
  stretch.SetValue(1, 1, 2.0);
  const TopoDS_Shape elliptic = BRepBuilderAPI_GTransform(solid, stretch, true).Shape();
  double perimeter = 0.0;
  for (int i = 0; i < 16; ++i) {
    perimeter += gauss_sum(30, kPi * i / 8.0, kPi * (i + 1) / 8.0, [](double t) {
      return std::hypot(10.0 * std::sin(t), 5.0 * std::cos(t));
    });
  }
  const auto e = mitcad::analysis::physical_properties(elliptic);
  CHECK(near(e.volume, kPi * 10.0 * 5.0 * height));
  CHECK(near(e.area, 2.0 * kPi * 10.0 * 5.0 + perimeter * height));
  CHECK(near_vec(e.center_of_mass, 0.0, 0.0, height / 2.0));

  // A torus and a truncated cone, moved off the origin.
  gp_Trsf away;
  away.SetTranslation(gp_Vec(7.0, -3.0, 11.0));
  const auto torus = mitcad::analysis::physical_properties(moved(BRepPrimAPI_MakeTorus(20.0, 5.0).Shape(), away));
  CHECK(near(torus.volume, 2.0 * kPi * kPi * 20.0 * 25.0));
  CHECK(near(torus.area, 4.0 * kPi * kPi * 20.0 * 5.0));
  CHECK(near_vec(torus.center_of_mass, 7.0, -3.0, 11.0));
  const double base = 10.0;
  const double top_radius = 4.0;
  const double tall = 12.0;
  const auto cone =
      mitcad::analysis::physical_properties(moved(BRepPrimAPI_MakeCone(base, top_radius, tall).Shape(), away));
  const double sum = base * base + base * top_radius + top_radius * top_radius;
  CHECK(near(cone.volume, kPi * tall * sum / 3.0));
  CHECK(near(cone.area, kPi * (base + top_radius) * std::hypot(base - top_radius, tall) +
                            kPi * (base * base + top_radius * top_radius)));
  CHECK(near_vec(cone.center_of_mass, 7.0, -3.0,
                 11.0 + tall * (base * base + 2.0 * base * top_radius + 3.0 * top_radius * top_radius) / (4.0 * sum)));
}

// A face swept by an offset of a B-spline is split at the B-spline's knots
// (mitcad#7155): OCCT reports one interval for the extrusion or revolution
// of any curve that is not a B-spline itself. The closed cubic through
// (140, 0), (120, 10), (100, 0) and (120, -10), its parameter from 0 to 1
// as a sketch's, offset 2 out: it turns sharply at its knots at the long
// ends. Its length is the curve's and 2 pi t, its area the curve's, the
// curve's length times t and pi t^2. Extruded, and turned about the y axis,
// 120 from its middle.
void test_swept_offset_curve() {
  // From its poles, each knot's point (before + 4 pole + after) / 6: smooth
  // to the second derivative at every knot. GeomAPI_Interpolate takes a
  // closed curve's tangent at its first point from the first four points and
  // doubles the knot there, which leaves a curve of four points lopsided.
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(150.0, 0.0, 0.0);
  poles(2) = gp_Pnt(120.0, 15.0, 0.0);
  poles(3) = gp_Pnt(90.0, 0.0, 0.0);
  poles(4) = gp_Pnt(120.0, -15.0, 0.0);
  NCollection_Array1<double> knots(1, 5);
  NCollection_Array1<int> multiplicities(1, 5);
  for (int i = 1; i <= 5; ++i) {
    knots(i) = (i - 1) / 4.0;
    multiplicities(i) = 1;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, 3, true);
  const auto at = [&](double t) {
    gp_Pnt p;
    gp_Vec d;
    curve->D1(t, p, d);
    return std::make_pair(p, d);
  };
  const double length = span_sum(curve, 30, [&](double t) { return at(t).second.Magnitude(); });
  const double area = span_sum(curve, 8, [&](double t) { const auto [p, d] = at(t); return p.X() * d.Y(); });
  CHECK(near(length, 95.79559501506556, 1e-9));
  const double t = 2.0;
  const double out_length = length + 2.0 * kPi * t;
  const double out_area = area + length * t + kPi * t * t;
  const occ::handle<Geom_OffsetCurve> out = new Geom_OffsetCurve(curve, t, gp::DZ());
  const gp_Pln ground{gp_Ax3{gp::XOY()}};
  const TopoDS_Face disc =
      BRepBuilderAPI_MakeFace(ground, BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(out).Edge()).Wire()).Face();
  // The edge's exact 2D curve, as a thin wall's edges have it (OCCT's own is
  // an approximation of it).
  const occ::handle<Geom2d_Curve> flat = GeomAPI::To2d(curve, ground);
  BRep_Builder().UpdateEdge(TopoDS::Edge(TopExp_Explorer(disc, TopAbs_EDGE).Current()),
                            new Geom2d_OffsetCurve(flat, t), disc, 1e-7);

  const double h = 10.0;
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(disc, gp_Vec(0.0, 0.0, h)).Shape();
  CHECK(!face_of_type(prism, GeomAbs_SurfaceOfExtrusion).IsNull());
  const auto p = mitcad::analysis::physical_properties(prism);
  CHECK(near(p.volume, out_area * h, 1e-7));
  CHECK(near(p.area, 2.0 * out_area + out_length * h, 1e-7));
  CHECK(near_point(as_pnt(p.center_of_mass), gp_Pnt(120.0, 0.0, h / 2.0), 100.0, 1e-7));

  const TopoDS_Shape ring = BRepPrimAPI_MakeRevol(disc, gp_Ax1(gp::Origin(), gp::DY()), 2.0 * kPi).Shape();
  CHECK(!face_of_type(ring, GeomAbs_SurfaceOfRevolution).IsNull());
  const auto r = mitcad::analysis::physical_properties(ring);
  CHECK(near(r.volume, 2.0 * kPi * 120.0 * out_area, 1e-7));
  CHECK(near(r.area, 2.0 * kPi * 120.0 * out_length, 1e-7));
}

// A face whose boundary curve stops short of its vertex, which the vertex's
// tolerance bridges (a fillet's corner, mitcad#325: the curve on the blend
// face 0.36 mm short of a vertex of 0.74 mm tolerance): the face is measured
// to the vertex. A unit square on z = 0 whose right edge ends 0.1 short of
// its upper corner, a vertex of 0.2 tolerance.
void test_boundary_gap_bridged_by_a_vertex() {
  BRep_Builder builder;
  const auto vertex = [&](double x, double y, double tolerance) {
    TopoDS_Vertex v;
    builder.MakeVertex(v, gp_Pnt(x, y, 0.0), tolerance);
    return v;
  };
  const TopoDS_Vertex corners[4] = {vertex(0.0, 0.0, 1e-7), vertex(1.0, 0.0, 1e-7), vertex(1.0, 1.0, 0.2),
                                    vertex(0.0, 1.0, 1e-7)};
  const auto edge = [&](int from, int to, double length) {
    const gp_Pnt a = BRep_Tool::Pnt(corners[from]);
    const gp_Pnt b = BRep_Tool::Pnt(corners[to]);
    TopoDS_Edge e;
    builder.MakeEdge(e, new Geom_Line(a, gp_Dir(gp_Vec(a, b))), 1e-7);
    TopoDS_Vertex start = corners[from];
    start.Orientation(TopAbs_FORWARD);
    TopoDS_Vertex end = corners[to];
    end.Orientation(TopAbs_REVERSED);
    builder.Add(e, start);
    builder.Add(e, end);
    builder.Range(e, 0.0, length);
    return e;
  };
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, edge(0, 1, 1.0));
  builder.Add(wire, edge(1, 2, 0.9));
  builder.Add(wire, edge(2, 3, 1.0));
  builder.Add(wire, edge(3, 0, 1.0));
  TopoDS_Face face;
  builder.MakeFace(face, new Geom_Plane(gp_Pln()), 1e-7);
  builder.Add(face, wire);
  CHECK(near(mitcad::analysis::area(face), 1.0, 1e-12));
  // The same with the face reversed, and a closed square stays as it was.
  CHECK(near(mitcad::analysis::area(face.Reversed()), 1.0, 1e-12));
  const TopoDS_Face square = BRepBuilderAPI_MakeFace(gp_Pln(), 0.0, 1.0, 0.0, 1.0).Face();
  CHECK(near(mitcad::analysis::area(square), 1.0, 1e-12));
}

// A face on a trimmed surface whose boundary runs past the trim (a fillet's
// corner extends a cone stored trimmed at its rim, mitcad#236): the face is
// measured as its boundary bounds it. A cylinder of radius 2 about the z
// axis from z = 0 up to the plane z = 2 + x / 2, whose side lies on its
// surface trimmed at z = 1.5: every edge of the side that reaches above the
// trim crosses it (the top ellipse, from z = 1 to 3, and the seam), so the
// face's parameter bounds stop there.
void test_face_past_its_trimmed_surface() {
  gp_Trsf tilt;
  tilt.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), -std::atan(0.5));
  gp_Trsf lift;
  lift.SetTranslation(gp_Vec(0, 0, 2));
  const TopoDS_Shape above =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, 0), gp_Pnt(10, 10, 10)).Shape(), lift * tilt).Shape();
  const TopoDS_Shape solid =
      BRepBuilderAPI_Copy(BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(2.0, 6.0).Shape(), above).Shape()).Shape();
  BRep_Builder       builder;
  int                trimmed = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    TopLoc_Location   location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    struct Curves {
      TopoDS_Edge               edge;
      occ::handle<Geom2d_Curve> c1, c2;
      double                    first = 0.0, last = 0.0;
    };
    std::vector<Curves> curves;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      Curves c;
      c.edge = TopoDS::Edge(e.Current().Oriented(TopAbs_FORWARD));
      c.c1   = BRep_Tool::CurveOnSurface(c.edge, face, c.first, c.last);
      if (BRep_Tool::IsClosed(c.edge, face)) {
        c.c2 = BRep_Tool::CurveOnSurface(TopoDS::Edge(c.edge.Reversed()), face, c.first, c.last);
      }
      curves.push_back(c);
    }
    builder.UpdateFace(face, new Geom_RectangularTrimmedSurface(surface, 0.0, 2.0 * M_PI, 0.0, 1.5), location,
                       BRep_Tool::Tolerance(face));
    for (const Curves& c : curves) {
      if (c.c2.IsNull()) {
        builder.UpdateEdge(c.edge, c.c1, face, BRep_Tool::Tolerance(c.edge));
      } else {
        builder.UpdateEdge(c.edge, c.c1, c.c2, face, BRep_Tool::Tolerance(c.edge));
      }
      builder.Range(c.edge, face, c.first, c.last);
    }
    CHECK(near(mitcad::analysis::area(face), 8.0 * M_PI, 1e-9));
    ++trimmed;
  }
  CHECK(trimmed == 1);
  CHECK(near(mitcad::analysis::volume_properties(solid).Mass(), 8.0 * M_PI, 1e-9));
}

// A body whose faces do not meet along an edge, as a fillet's walked faces
// and the faces a conversion put on their surfaces leave it (mitcad#7186): a
// cylinder of radius 5, 10 high, its side's curve of the top edge 0.001 above
// the edge, within the edge's tolerance. The faces alone bound the side's
// strip above the edge too, 2 pi 5 * 0.001 * 5 / 3 = 0.0524 more; closed
// along the edges' own curves they bound the cylinder.
void test_closed_volume() {
  constexpr double kUp = 1e-3;
  const TopoDS_Shape solid = BRepBuilderAPI_Copy(BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape()).Shape();
  const double exact = 250.0 * kPi;
  CHECK(near(mitcad::analysis::closed_volume(solid), exact));
  BRep_Builder builder;
  int moved = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current().Oriented(TopAbs_FORWARD));
      const BRepAdaptor_Curve curve(edge);
      const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
      if (curve.GetType() != GeomAbs_Circle || middle.Z() < 9.0) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(edge, face, first, last);
      const occ::handle<Geom2d_Curve> above =
          occ::down_cast<Geom2d_Curve>(on->Translated(gp_Vec2d(0.0, kUp)));
      builder.UpdateEdge(edge, above, face, 2.0 * kUp);
      ++moved;
    }
  }
  CHECK(moved == 1);
  const double faces_alone = mitcad::analysis::volume_properties(solid).Mass();
  const double closed = mitcad::analysis::closed_volume(solid);
  std::printf("a side 0.001 past its edge: %.9f along its faces' curves, %.9f closed, %.9f worked out\n", faces_alone,
              closed, exact);
  CHECK(near(faces_alone - exact, 2.0 * kPi * 5.0 * kUp * 5.0 / 3.0, 1e-6));
  CHECK(near(closed, exact));
  CHECK(near(mitcad::analysis::closed_volume(solid.Reversed()), -exact));
}

// Whether two integrals are the same to the last bit: mass, centre and
// matrix of inertia.
bool same_props(const GProp_GProps& a, const GProp_GProps& b) {
  if (a.Mass() != b.Mass()) {
    return false;
  }
  const gp_Pnt ca = a.CentreOfMass();
  const gp_Pnt cb = b.CentreOfMass();
  if (ca.X() != cb.X() || ca.Y() != cb.Y() || ca.Z() != cb.Z()) {
    return false;
  }
  const gp_Mat ma = a.MatrixOfInertia();
  const gp_Mat mb = b.MatrixOfInertia();
  for (int i = 1; i <= 3; ++i) {
    for (int j = 1; j <= 3; ++j) {
      if (ma.Value(i, j) != mb.Value(i, j)) {
        return false;
      }
    }
  }
  return true;
}

void test_measures_in_one_pass() {
  // mitcad#4882: a built body's volume before and after its solids are
  // oriented, and its area, from one pass over its faces, the same to the
  // last bit as each integral on its own; and the bodies query's volume and
  // area from one pass.
  using mitcad::analysis::body_measures;
  using mitcad::analysis::surface_properties;
  using mitcad::analysis::volume_and_surface_properties;
  using mitcad::analysis::volume_properties;
  // A block with a rounded edge as B-spline faces (spans to integrate
  // across), and a cylinder beside it.
  const TopoDS_Shape block = box(0.0, 0.0, 0.0, 30.0, 20.0, 10.0);
  BRepFilletAPI_MakeFillet fillet(block);
  for (TopExp_Explorer it(block, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt p0 = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt p1 = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (p0.X() == 0.0 && p1.X() == 0.0 && p0.Y() == 0.0 && p1.Y() == 0.0) {
      fillet.Add(4.0, edge);
    }
  }
  const TopoDS_Shape splines = BRepBuilderAPI_NurbsConvert(fillet.Shape()).Shape();
  CHECK(face_of_type(splines, GeomAbs_BSplineSurface).IsNull() == false);
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(50.0, 0.0, 0.0));
  const TopoDS_Shape cylinder = moved(BRepPrimAPI_MakeCylinder(6.0, 15.0).Shape(), aside);
  // As built, the cylinder inside out; oriented, the right way round.
  const TopoDS_Shape raw = compound_of({splines, cylinder.Reversed()});
  const TopoDS_Shape oriented = compound_of({splines, cylinder});
  const mitcad::analysis::BodyMeasures m = body_measures(raw, oriented);
  CHECK(same_props(m.raw_volume, volume_properties(raw)));
  CHECK(same_props(m.volume, volume_properties(oriented)));
  CHECK(same_props(m.surface, surface_properties(oriented)));
  CHECK(m.raw_volume.Mass() < m.volume.Mass());
  CHECK(near(m.volume.Mass(), 30.0 * 20.0 * 10.0 - (16.0 - 4.0 * kPi) * 10.0 + kPi * 36.0 * 15.0, 1e-7));
  // Shapes that share no faces: each measured on its own, the same.
  const TopoDS_Shape other = box(0.0, 0.0, 0.0, 5.0, 5.0, 5.0);
  const mitcad::analysis::BodyMeasures apart = body_measures(other, oriented);
  CHECK(same_props(apart.raw_volume, volume_properties(other)));
  CHECK(same_props(apart.volume, volume_properties(oriented)));

  const mitcad::analysis::Measures both = volume_and_surface_properties(oriented);
  CHECK(same_props(both.volume, volume_properties(oriented)));
  CHECK(same_props(both.surface, surface_properties(oriented)));
  // Closed shells only: a sheet beside the solids is counted in the area
  // and left out of the volume.
  const TopoDS_Shape sheet =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 40.0), gp::DZ()), 0.0, 10.0, 0.0, 10.0).Face();
  const TopoDS_Shape with_sheet = compound_of({oriented, sheet});
  const mitcad::analysis::Measures closed = volume_and_surface_properties(with_sheet, true);
  CHECK(same_props(closed.volume, volume_properties(with_sheet, true)));
  CHECK(same_props(closed.surface, surface_properties(with_sheet)));
  CHECK(near(closed.surface.Mass(), surface_properties(oriented).Mass() + 100.0, 1e-9));
}

void test_properties_stopped_and_gone_on_with() {
  // mitcad#7910: a body's measurement that is stopped keeps the faces it
  // finished, so that the next one integrates the others only, and what it
  // gives is the same to the last bit as measured without a stop. Counted by
  // the questions whether to stop, the same number for each of a box's faces.
  using mitcad::analysis::BodyIntegrals;
  using mitcad::analysis::PhysicalProperties;
  const TopoDS_Shape body = box(3.0, 4.0, 5.0, 30.0, 20.0, 10.0);
  const double density = 7.85;
  int asked = 0;
  int answers = std::numeric_limits<int>::max(); // the questions answered no
  const mitcad::analysis::StopAsked stop = [&] { return ++asked > answers; };
  BodyIntegrals whole(body);
  const PhysicalProperties p = whole.properties(density, stop);
  const int all = asked;
  CHECK(all >= 6 && all % 6 == 0);

  BodyIntegrals halting(body);
  CHECK(halting.of(body) && !halting.of(body.Reversed()));
  asked = 0;
  answers = all / 2;
  bool stopped = false;
  try {
    halting.properties(density, stop);
  } catch (const mitcad::analysis::Stopped&) {
    stopped = true;
  }
  CHECK(stopped);
  asked = 0;
  answers = std::numeric_limits<int>::max();
  const PhysicalProperties q = halting.properties(density, stop);
  CHECK(asked == all / 2); // the three faces left
  asked = 0;
  const PhysicalProperties again = halting.properties(1.0, stop);
  CHECK(asked == 0); // measured: nothing is integrated again
  CHECK(again.volume == p.volume && again.area == p.area && near(again.mass * density, p.mass));

  // As physical_properties, but for the bounds.
  const PhysicalProperties direct = mitcad::analysis::physical_properties(body, density);
  for (const PhysicalProperties& found : {p, q}) {
    CHECK(found.bounds.empty);
    CHECK(found.volume == direct.volume && found.area == direct.area && found.mass == direct.mass);
    CHECK(found.center_of_mass.x == direct.center_of_mass.x && found.center_of_mass.z == direct.center_of_mass.z);
    CHECK(found.inertia == direct.inertia);
  }

  // Two solids, one inside out, and a sheet: each solid about its own point,
  // the right way round, the sheet in the area alone.
  const TopoDS_Shape sheet =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 40.0), gp::DZ()), 0.0, 10.0, 0.0, 10.0).Face();
  const TopoDS_Shape several = compound_of({body, box(50.0, 0.0, 0.0, 2.0, 3.0, 4.0).Reversed(), sheet});
  const PhysicalProperties s = BodyIntegrals(several).properties(1.0);
  CHECK(near(s.volume, 6000.0 + 24.0) && near(s.area, 2200.0 + 52.0 + 100.0));
}

void test_integrals_of_a_moved_copy() {
  // mitcad#8051: a rigid copy takes the integrals of the body it is a copy
  // of, moved: what integrating its own faces gives, without integrating one.
  // Two solids of curved and plane faces, one inside out, and a sheet.
  using mitcad::analysis::BodyIntegrals;
  using mitcad::analysis::PhysicalProperties;
  const TopoDS_Shape sheet =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 40.0), gp::DZ()), 0.0, 10.0, 0.0, 10.0).Face();
  const TopoDS_Shape rod = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(70.0, 5.0, -3.0), gp::DX()), 4.0, 25.0).Shape();
  const TopoDS_Shape body = compound_of({box(3.0, 4.0, 5.0, 30.0, 20.0, 10.0), rod.Reversed(), sheet});
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(1.0, 2.0, 3.0), gp_Dir(1.0, 2.0, -0.5)), 0.8);
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(200.0, -50.0, 10.0));
  const gp_Trsf motion = shift * turn;
  const TopoDS_Shape moved = body.Moved(TopLoc_Location(motion));

  BodyIntegrals source(body);
  CHECK(!source.sums());
  source.properties(1.0);
  const std::size_t before = mitcad::analysis::faces_integrated();
  BodyIntegrals copy(moved, source.sums(), motion);
  CHECK(copy.of(moved) && copy.sums());
  const PhysicalProperties told = copy.properties(7.85);
  CHECK(mitcad::analysis::faces_integrated() == before);
  const PhysicalProperties own = BodyIntegrals(moved).properties(7.85);
  CHECK(mitcad::analysis::faces_integrated() > before);
  CHECK(near(told.volume, own.volume) && near(told.area, own.area) && near(told.mass, own.mass));
  CHECK(near_vec(told.center_of_mass, own.center_of_mass.x, own.center_of_mass.y, own.center_of_mass.z));
  for (std::size_t i = 0; i < 3; ++i) {
    CHECK(near(told.principal_moments[i], own.principal_moments[i]));
    for (std::size_t j = 0; j < 3; ++j) {
      CHECK(near(told.inertia[i][j], own.inertia[i][j]));
    }
  }
}

void test_products_and_several_bodies() {
  // Two 2 mm cubes centred at (5, 5, 0) and (-5, -5, 0): Ixy = -sum x y m.
  const TopoDS_Shape c1 = box(4, 4, -1, 2, 2, 2);
  const TopoDS_Shape c2 = box(-6, -6, -1, 2, 2, 2);
  const auto p = mitcad::analysis::physical_properties({c1, c2});
  const double mc = 8e-6;
  CHECK(near(p.mass, 2.0 * mc));
  CHECK(near_vec(p.center_of_mass, 0.0, 0.0, 0.0));
  CHECK(near(p.inertia[0][1], -2.0 * mc * 25.0));
  CHECK(near(p.inertia[1][0], -2.0 * mc * 25.0));
  CHECK(std::abs(p.inertia[0][2]) < 1e-15);
  CHECK(near(p.inertia[0][0], 2.0 * mc * (8.0 / 12.0 + 25.0)));

  // Different densities move the centre of mass towards the heavier body.
  const auto w = mitcad::analysis::physical_properties({c1, c2}, {3.0, 1.0});
  CHECK(near(w.mass, 4.0 * mc));
  CHECK(near_vec(w.center_of_mass, 2.5, 2.5, 0.0));
  CHECK(near(w.volume, 16.0));
  // Zero density: no mass, but the centre of the volume.
  const auto z = mitcad::analysis::physical_properties(c1, 0.0);
  CHECK(z.mass == 0.0 && near_vec(z.center_of_mass, 5.0, 5.0, 0.0));
  CHECK(throws([&] { mitcad::analysis::physical_properties({c1, c2}, {1.0}); }));

  // An inside-out solid measures the same.
  const auto inverted = mitcad::analysis::physical_properties(c1.Reversed());
  CHECK(near(inverted.volume, 8.0));
  // A face has area but no volume; its centre is the area centre.
  const TopoDS_Face top = face_with_normal(c1, 0, 0, 1);
  const auto face = mitcad::analysis::physical_properties(top);
  CHECK(face.volume == 0.0 && face.mass == 0.0 && near(face.area, 4.0));
  CHECK(near_vec(face.center_of_mass, 5.0, 5.0, 1.0));
}

void test_distances() {
  using mitcad::analysis::min_distance;
  const TopoDS_Shape a = box(0, 0, 0, 10, 10, 10);
  const TopoDS_Shape b = box(15, 0, 0, 10, 10, 10);
  const auto d = min_distance(a, b);
  CHECK(near(d.value, 5.0) && !d.inside);
  CHECK(near(d.on_a.x, 10.0) && near(d.on_b.x, 15.0));

  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(gp_Pnt(3.0, 4.0, 22.0)).Vertex();
  const auto dv = min_distance(vertex, face_with_normal(a, 0, 0, 1));
  CHECK(near(dv.value, 12.0) && near_vec(dv.on_b, 3.0, 4.0, 10.0));

  // Skew lines.
  const TopoDS_Shape e1 = BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)).Edge();
  const TopoDS_Shape e2 = BRepBuilderAPI_MakeEdge(gp_Pnt(5, -5, 3), gp_Pnt(5, 5, 3)).Edge();
  const auto de = min_distance(e1, e2);
  CHECK(near(de.value, 3.0) && near_vec(de.on_a, 5, 0, 0, 1e-7) && near_vec(de.on_b, 5, 0, 3, 1e-7));

  const auto inside = min_distance(box(2, 2, 2, 1, 1, 1), a);
  CHECK(inside.inside && near(inside.value, 0.0));
  CHECK(throws([&] { min_distance(TopoDS_Shape(), a); }));
  CHECK(!d.parallel_faces && !dv.parallel_faces);
}

// Where an annotation's arrow meets its pick (mitcad#6677): on the bounded
// edge or face, not on its curve or surface continued past it.
void test_nearest_points() {
  using mitcad::analysis::nearest_point;
  using mitcad::analysis::Vec3;
  // A quarter of a circle of radius 4 about Z, from X to Y.
  const TopoDS_Edge arc =
      BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0, 0, 3), gp::DZ()), 4.0), 0.0, kPi / 2.0).Edge();
  const double half = 4.0 / std::sqrt(2.0);
  CHECK(near_vec(nearest_point(arc, Vec3{half, half, 3.0}), half, half, 3.0, 1e-7));
  CHECK(near_vec(nearest_point(arc, Vec3{half, -half, 3.0}), 4.0, 0.0, 3.0, 1e-7));
  // A cylinder's wall, 20 high: past its end on its rim, straight below.
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape();
  const TopoDS_Face wall = face_of_type(cylinder, GeomAbs_Cylinder);
  CHECK(near_vec(nearest_point(wall, Vec3{3.0, 4.0, 12.0}), 3.0, 4.0, 12.0, 1e-7));
  CHECK(near_vec(nearest_point(wall, Vec3{3.0, 4.0, 35.0}), 3.0, 4.0, 20.0, 1e-7));
  // A solid's faces, from outside and from inside it.
  const TopoDS_Shape block = box(0, 0, 0, 10, 10, 10);
  CHECK(near_vec(nearest_point(block, Vec3{4.0, 5.0, 30.0}), 4.0, 5.0, 10.0, 1e-7));
  CHECK(near_vec(nearest_point(block, Vec3{4.0, 5.0, 9.0}), 4.0, 5.0, 10.0, 1e-7));
  CHECK(throws([&] { nearest_point(TopoDS_Shape(), Vec3{}); }));
}

// The distance between two solids, and whether one lies partly inside the
// other, as OCCT's extrema give them, though only the vertices in the other
// solid's box are looked for inside it (mitcad#6055).
void test_distance_of_solids() {
  using mitcad::analysis::min_distance;
  const TopoDS_Shape corner = BRepAlgoAPI_Cut(box(0, 0, 0, 20, 20, 10), box(8, 8, -1, 20, 20, 12)).Shape();
  TopExp_Explorer first(corner, TopAbs_SOLID);
  CHECK(first.More());
  const TopoDS_Shape bracket = first.Current(); // an L, 8 mm wide
  CHECK(bracket.ShapeType() == TopAbs_SOLID);
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(40, 4, 5), 5.0).Shape();
  struct Case {
    TopoDS_Shape other;
    double distance;
    bool inside;
  };
  const std::vector<Case> cases = {
      {box(30, 0, 0, 5, 5, 5), 10.0, false},   // the boxes apart
      {box(11, 12, 2, 5, 5, 5), 3.0, false},   // in the L's box, not in the L
      {box(20, 0, 0, 5, 5, 5), 0.0, false},    // face to face
      {box(2, 2, 2, 3, 3, 3), 0.0, true},      // wholly inside
      {box(6, 12, 2, 10, 5, 5), 0.0, true},    // partly inside
      {ball, 15.0, false},
  };
  for (const Case& c : cases) {
    for (const bool turned : {false, true}) {
      const TopoDS_Shape& a = turned ? c.other : bracket;
      const TopoDS_Shape& b = turned ? bracket : c.other;
      const auto measured = min_distance(a, b);
      CHECK(near(measured.value, c.distance, 1e-6) && measured.inside == c.inside);
      BRepExtrema_DistShapeShape full(a, b);
      CHECK(full.IsDone() && near(measured.value, full.Value(), 1e-6) && measured.inside == full.InnerSolution());
      const auto& p = measured.on_a;
      const auto& q = measured.on_b;
      CHECK(near(std::hypot(p.x - q.x, p.y - q.y, p.z - q.z), c.distance, 1e-6));
    }
  }
}

// A cancel pressed before a measurement starts (a cancelled model job).
class StopAtOnce : public Message_ProgressIndicator {
public:
  bool UserBreak() override { return true; }
  void Show(const Message_ProgressScope&, const bool) override {}
};

// A distance between detailed bodies stops at its range's user break
// (mitcad#2577: one measurement in an assembly path's probe could not be
// interrupted); an empty range measures as before.
void test_distance_cancelled() {
  using mitcad::analysis::min_distance;
  const TopoDS_Shape a = BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 0), 5.0).Shape();
  const TopoDS_Shape b = box(8, -5, -5, 10, 10, 10);
  const occ::handle<Message_ProgressIndicator> stop = new StopAtOnce;
  CHECK(throws([&] { min_distance(a, b, stop->Start()); }));
  const auto measured = min_distance(a, b, Message_ProgressRange());
  CHECK(near(measured.value, 3.0, 1e-6) && !measured.inside);
}

// A 600 x 2000 x 18 mm plate at height z with 3 x 60 through holes of
// 5 mm, like a cabinet wall with rows of shelf-pin holes.
TopoDS_Shape perforated_plate(double z) {
  TopoDS_Compound holes;
  BRep_Builder builder;
  builder.MakeCompound(holes);
  for (int column = 0; column < 3; ++column) {
    for (int row = 0; row < 60; ++row) {
      const gp_Ax2 axis(gp_Pnt(100.0 + 200.0 * column, 32.0 + 32.0 * row, z - 1.0), gp::DZ());
      builder.Add(holes, BRepPrimAPI_MakeCylinder(axis, 2.5, 20.0).Shape());
    }
  }
  return BRepAlgoAPI_Cut(box(0, 0, z, 600, 2000, 18), holes).Shape();
}

// How far a point is from a face.
double off_face(const mitcad::analysis::Vec3& p, const TopoDS_Face& face) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(gp_Pnt(p.x, p.y, p.z)).Vertex(), face);
  return distance.IsDone() ? distance.Value() : 1e9;
}

// Two planar faces in parallel planes (mitcad#716): their gap from a point
// of one over the other, the same as the full extrema, without them.
void test_parallel_faces() {
  using mitcad::analysis::min_distance;
  const TopoDS_Face lower = face_with_normal(perforated_plate(0.0), 0, 0, 1);
  const TopoDS_Face upper = face_with_normal(perforated_plate(500.0), 0, 0, -1);
  CHECK(!lower.IsNull() && !upper.IsNull());
  int holes = 0;
  for (TopExp_Explorer it(lower, TopAbs_WIRE); it.More(); it.Next()) {
    ++holes;
  }
  CHECK(holes == 181); // the outer wire and 180 holes
  const auto fast = min_distance(lower, upper);
  CHECK(fast.parallel_faces && !fast.inside);
  CHECK(near(fast.value, 482.0));
  BRepExtrema_DistShapeShape full(lower, upper);
  CHECK(full.IsDone() && near(fast.value, full.Value(), 1e-6));
  // The closest points: one on each face, straight across.
  CHECK(off_face(fast.on_a, lower) < 1e-6 && off_face(fast.on_b, upper) < 1e-6);
  CHECK(near(fast.on_a.z, 18.0) && near(fast.on_b.z, 500.0));
  CHECK(near(fast.on_a.x, fast.on_b.x) && near(fast.on_a.y, fast.on_b.y));
  // Turned around: the same, the ends swapped.
  const auto back = min_distance(upper, lower);
  CHECK(back.parallel_faces && near(back.value, 482.0));
  CHECK(off_face(back.on_a, upper) < 1e-6 && off_face(back.on_b, lower) < 1e-6);

  // Overlapping in a corner only: a vertex of the one over the other.
  const TopoDS_Face low = face_with_normal(box(0, 0, 0, 10, 10, 1), 0, 0, 1);
  const TopoDS_Face corner = face_with_normal(box(5, 5, 4, 10, 10, 1), 0, 0, -1);
  const auto overlap = min_distance(low, corner);
  CHECK(overlap.parallel_faces && near(overlap.value, 3.0));
  CHECK(off_face(overlap.on_a, low) < 1e-9 && off_face(overlap.on_b, corner) < 1e-9);
  // Side by side, nothing of one over the other: the full extrema.
  const TopoDS_Face aside = face_with_normal(box(20, 0, 5, 10, 10, 1), 0, 0, -1);
  const auto apart = min_distance(low, aside);
  CHECK(!apart.parallel_faces && near(apart.value, std::sqrt(10.0 * 10.0 + 4.0 * 4.0)));
  // Not parallel: the full extrema.
  const auto tilted = min_distance(low, face_with_normal(box(0, 0, 5, 10, 10, 1), 1, 0, 0));
  CHECK(!tilted.parallel_faces && near(tilted.value, 4.0));
}

// A synthetic stepped shell (mitcad#1161). Its separated annuli and disc
// must retain the true oblique minimum, independent of the UI's plane gap.
void test_stepped_shell_face_minima() {
  const auto cylinder = [](double radius, double z, double height) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, z), gp::DZ()), radius, height).Shape();
  };
  TopoDS_Shape shell = BRepAlgoAPI_Cut(cylinder(80, 0, 42), cylinder(74, 0, 36)).Shape();
  shell = BRepAlgoAPI_Fuse(shell, cylinder(49, 42, 6)).Shape();
  shell = BRepAlgoAPI_Fuse(shell, cylinder(34, 48, 10)).Shape();
  const auto at_height = [&](double z) {
    for (TopExp_Explorer it(shell, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face face = TopoDS::Face(it.Current());
      const BRepAdaptor_Surface surface(face);
      if (surface.GetType() == GeomAbs_Plane &&
          std::abs(surface.Plane().Location().Z() - z) < 1e-6) return face;
    }
    return TopoDS_Face();
  };
  const TopoDS_Face bottom = at_height(0);
  const TopoDS_Face rim = at_height(42);
  const TopoDS_Face step = at_height(48);
  const TopoDS_Face end = at_height(58);
  CHECK(!bottom.IsNull() && !rim.IsNull() && !step.IsNull() && !end.IsNull());
  const auto check_gap = [](const TopoDS_Face& a, const TopoDS_Face& b, double gap, double radial) {
    const auto measured = mitcad::analysis::min_distance(a, b);
    CHECK(std::abs(measured.value - std::hypot(gap, radial)) < 1e-6);
    const gp_Pln pa = BRepAdaptor_Surface(a).Plane();
    const gp_Pln pb = BRepAdaptor_Surface(b).Plane();
    CHECK(std::abs(pa.Distance(pb.Location()) - gap) < 1e-6);
    CHECK(off_face(measured.on_a, a) < 1e-6 && off_face(measured.on_b, b) < 1e-6);
  };
  check_gap(rim, end, 16, 15);
  check_gap(bottom, step, 48, 25);
  check_gap(bottom, end, 58, 40);
  check_gap(rim, step, 6, 0);
}

void test_angles() {
  using mitcad::analysis::angle;
  const TopoDS_Shape a = box(0, 0, 0, 10, 10, 10);
  const TopoDS_Face top = face_with_normal(a, 0, 0, 1);
  const TopoDS_Face bottom = face_with_normal(a, 0, 0, -1);
  const TopoDS_Face side = face_with_normal(a, 1, 0, 0);
  CHECK(near(angle(top, side), kPi / 2.0));
  CHECK(near(angle(top, bottom), kPi));
  CHECK(near(angle(top, top), 0.0));

  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), kPi / 6.0);
  const TopoDS_Face turned = face_with_normal(moved(a, turn), std::cos(kPi / 6.0), std::sin(kPi / 6.0), 0.0);
  CHECK(!turned.IsNull() && near(angle(side, turned), kPi / 6.0));

  // Edges from a common vertex: the angle between them; otherwise acute.
  const gp_Pnt o(0, 0, 0);
  const TopoDS_Edge x_axis = BRepBuilderAPI_MakeEdge(o, gp_Pnt(1, 0, 0)).Edge();
  const TopoDS_Vertex start = TopExp::FirstVertex(x_axis);
  const TopoDS_Edge sixty =
      BRepBuilderAPI_MakeEdge(start, BRepBuilderAPI_MakeVertex(gp_Pnt(-0.5, std::sqrt(3.0) / 2.0, 0)))
          .Edge();
  CHECK(near(angle(x_axis, sixty), 2.0 * kPi / 3.0));
  const TopoDS_Edge diagonal = BRepBuilderAPI_MakeEdge(gp_Pnt(0, 1, 0), gp_Pnt(1, 2, 0)).Edge();
  const TopoDS_Edge backwards = BRepBuilderAPI_MakeEdge(gp_Pnt(1, 2, 0), gp_Pnt(0, 1, 0)).Edge();
  CHECK(near(angle(x_axis, diagonal), kPi / 4.0));
  CHECK(near(angle(x_axis, backwards), kPi / 4.0));
  // Edge against a face: angle to the plane.
  const TopoDS_Edge rising = BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 20), gp_Pnt(1, 0, 21)).Edge();
  CHECK(near(angle(rising, top), kPi / 4.0));
  CHECK(near(angle(top, rising), kPi / 4.0));

  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape();
  CHECK(throws([&] { angle(face_of_type(cylinder, GeomAbs_Cylinder), top); }));
}

void test_lengths_and_circles() {
  using mitcad::analysis::circle;
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape();
  const TopoDS_Edge rim = circular_edge(cylinder);
  CHECK(near(mitcad::analysis::length(rim), 10.0 * kPi));
  const auto c = circle(rim);
  CHECK(c && near(c->radius, 5.0) && parallel(c->axis, 0, 0, 1) && near(c->sweep, 2.0 * kPi));
  CHECK(c && near(c->center.x, 0.0) && near(c->center.y, 0.0));

  const TopoDS_Edge arc =
      BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(1, 2, 3), gp::DX()), 4.0), 0.0, kPi / 2.0).Edge();
  const auto ca = circle(arc);
  CHECK(ca && near(ca->radius, 4.0) && near_vec(ca->center, 1, 2, 3) && near(ca->sweep, kPi / 2.0));
  CHECK(ca && parallel(ca->axis, 1, 0, 0));
  CHECK(near(mitcad::analysis::length(arc), 2.0 * kPi));

  const auto wall = circle(face_of_type(cylinder, GeomAbs_Cylinder));
  CHECK(wall && near(wall->radius, 5.0) && near_vec(wall->center, 0, 0, 10, 1e-7));
  const auto ball = circle(face_of_type(BRepPrimAPI_MakeSphere(gp_Pnt(1, 1, 1), 3.0).Shape(), GeomAbs_Sphere));
  CHECK(ball && near(ball->radius, 3.0) && near_vec(ball->center, 1, 1, 1));
  CHECK(!circle(face_of_type(cylinder, GeomAbs_Plane)));
  CHECK(!circle(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0)).Edge()));

  const TopoDS_Shape a = box(0, 0, 0, 10, 20, 30);
  CHECK(near(mitcad::analysis::area(face_with_normal(a, 0, 0, 1)), 200.0));
  CHECK(near(mitcad::analysis::area(a), 2200.0));
  CHECK(near(mitcad::analysis::length(a), 4.0 * (10 + 20 + 30)));
  const TopoDS_Vertex corner = TopExp::FirstVertex(rim);
  const auto p = mitcad::analysis::point(corner);
  CHECK(near(std::hypot(p.x, p.y), 5.0));
  CHECK(throws([&] { mitcad::analysis::point(rim); }));
}

// A face's total boundary length (mitcad#3551): the outer boundary and
// every hole's added together; a cylinder's seam bounds nothing.
void test_boundary_lengths() {
  using mitcad::analysis::boundary_length;
  // A 30 x 20 face of a box: its outline.
  const TopoDS_Shape plain = box(0, 0, 0, 30, 20, 10);
  CHECK(near(boundary_length(face_with_normal(plain, 0, 0, 1)), 100.0));
  // The same face with a round hole of radius 4 through it: the hole's
  // circle is added to the outline.
  const TopoDS_Shape drilled =
      BRepAlgoAPI_Cut(plain, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(15, 10, -1), gp::DZ()), 4.0, 12.0).Shape())
          .Shape();
  CHECK(near(boundary_length(face_with_normal(drilled, 0, 0, 1)), 100.0 + 8.0 * kPi, 1e-6));
  // A cylinder's wall: its two rims, not its seam.
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape();
  CHECK(near(boundary_length(face_of_type(cylinder, GeomAbs_Cylinder)), 20.0 * kPi, 1e-6));
  // A cone's side: its base rim; the apex is a degenerated edge.
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(5.0, 0.0, 10.0).Shape();
  CHECK(near(boundary_length(face_of_type(cone, GeomAbs_Cone)), 10.0 * kPi, 1e-6));
  CHECK(throws([&] { boundary_length(circular_edge(cylinder)); }));
}

// A planar face's boundary split into its outline and its holes
// (mitcad#4132, Measure's Outer and Inner): a 30 x 20 plate's top face with
// holes of radius 2 and 4 has the outline's 100 mm and the holes' 12π mm,
// together its total; a face without holes and a curved face have none.
void test_boundary_split() {
  using mitcad::analysis::boundary_length;
  using mitcad::analysis::boundary_split;
  const TopoDS_Shape plain = box(0, 0, 0, 30, 20, 10);
  const TopoDS_Shape small = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(22, 10, -1), gp::DZ()), 2.0, 12.0).Shape();
  const TopoDS_Shape large = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(8, 10, -1), gp::DZ()), 4.0, 12.0).Shape();
  const TopoDS_Shape drilled = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plain, large).Shape(), small).Shape();
  const TopoDS_Face top = face_with_normal(drilled, 0, 0, 1);
  const auto split = boundary_split(top);
  CHECK(split && near(split->outer, 100.0, 1e-6));
  CHECK(split && near(split->inner, 12.0 * kPi, 1e-6));
  CHECK(split && near(split->outer + split->inner, boundary_length(top), 1e-9));
  CHECK(near(boundary_length(top), 100.0 + 12.0 * kPi, 1e-6));
  // The same face as a flat spline (an imported face): planar, the same
  // split.
  const TopoDS_Shape spline = BRepBuilderAPI_NurbsConvert(top).Shape();
  TopExp_Explorer spline_faces(spline, TopAbs_FACE);
  CHECK(spline_faces.More());
  if (spline_faces.More()) {
    const TopoDS_Face& flat = TopoDS::Face(spline_faces.Current());
    CHECK(BRepAdaptor_Surface(flat).GetType() != GeomAbs_Plane);
    const auto spline_split = boundary_split(flat);
    CHECK(spline_split && near(spline_split->outer, 100.0, 1e-5));
    CHECK(spline_split && near(spline_split->inner, 12.0 * kPi, 1e-5));
  }
  // No holes: the total alone.
  CHECK(!boundary_split(face_with_normal(plain, 0, 0, 1)));
  // A cylinder's wall has two boundaries but no hole (mitcad#4688).
  CHECK(!boundary_split(face_of_type(BRepPrimAPI_MakeCylinder(5.0, 20.0).Shape(), GeomAbs_Cylinder)));
  CHECK(throws([&] { boundary_split(circular_edge(small)); }));
}

// The face of a type with the largest area (a drilled body's wall, not its
// holes' walls).
TopoDS_Face largest_face_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  TopoDS_Face largest;
  double most = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() != type) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    if (props.Mass() > most) {
      most = props.Mass();
      largest = face;
    }
  }
  return largest;
}

// The length of the rim a round drill of radius r leaves in a cylinder of
// radius big when its axis crosses the cylinder's at right angles, d from
// it: the drill's circle x = d + r cos t lifted onto the cylinder,
// integrated over t by the trapezoid rule (smooth and periodic, so exact
// to rounding with a few thousand steps), independent of the kernel.
double drilled_rim_length(double big, double d, double r) {
  constexpr int kSteps = 4096;
  double total = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double t = 2.0 * kPi * i / kSteps;
    const double x = d + r * std::cos(t);
    const double dx = -r * std::sin(t);
    const double dz = r * std::cos(t);
    const double dy = -x * dx / std::sqrt(big * big - x * x);
    total += std::sqrt(dx * dx + dy * dy + dz * dz);
  }
  return total * 2.0 * kPi / kSteps;
}

// A curved face's boundary split into its outline and its holes
// (mitcad#4688, GitHub #1544, Measure's Outer and Inner on curved faces):
// through-going rims and a trimmed patch's outline are outer, the rims of
// cutouts inner, also where a cutout crosses the surface's seam; a closed
// surface with cutouts alone has outer 0; a band without holes has none;
// outer + inner is always the total.
void test_curved_boundary_split() {
  using mitcad::analysis::boundary_length;
  using mitcad::analysis::boundary_split;
  const auto sums = [](const TopoDS_Face& face, const std::optional<mitcad::analysis::BoundarySplit>& split) {
    return split && near(split->outer + split->inner, boundary_length(face), 1e-9);
  };

  // The reported kind of face: a trimmed cylindrical wall (half a
  // cylinder of radius 10, 40 high) with two round holes drilled into it,
  // one radially along y, one along x 3 off the axis. Its outline is the
  // two half circles and the two straight sides, its holes the drilled
  // rims.
  const TopoDS_Shape half = BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ()), 10.0, 40.0, kPi).Shape();
  const TopoDS_Shape radial = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 5, 20), gp::DY()), 2.0, 10.0).Shape();
  const TopoDS_Shape aside = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(5, 3, 10), gp::DX()), 2.0, 10.0).Shape();
  const TopoDS_Shape perforated = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(half, radial).Shape(), aside).Shape();
  const TopoDS_Face wall = largest_face_of_type(perforated, GeomAbs_Cylinder);
  CHECK(!wall.IsNull());
  const double holes = drilled_rim_length(10.0, 0.0, 2.0) + drilled_rim_length(10.0, 3.0, 2.0);
  const auto wall_split = boundary_split(wall);
  CHECK(wall_split && near(wall_split->outer, 20.0 * kPi + 80.0, 1e-6));
  CHECK(wall_split && near(wall_split->inner, holes, 1e-5));
  CHECK(sums(wall, wall_split));

  // The same wall as a free-form (spline) face: the same split.
  const TopoDS_Shape converted = BRepBuilderAPI_NurbsConvert(perforated).Shape();
  const TopoDS_Face free_form = largest_face_of_type(converted, GeomAbs_BSplineSurface);
  CHECK(!free_form.IsNull());
  const auto free_split = boundary_split(free_form);
  CHECK(free_split && near(free_split->outer, 20.0 * kPi + 80.0, 1e-5));
  CHECK(free_split && near(free_split->inner, holes, 1e-5));
  CHECK(sums(free_form, free_split));

  // A full cylindrical band (radius 10, 40 high) drilled through across
  // its axis: both rims go through and are outer, the two holes inner.
  // Drilled along y the holes keep off the seam (at +x); drilled along x
  // one hole crosses it, its halves joined into one hole: the same split.
  const TopoDS_Shape band = BRepPrimAPI_MakeCylinder(10.0, 40.0).Shape();
  for (const gp_Dir& across : {gp::DY(), gp::DX()}) {
    const gp_Pnt start = gp_Pnt(0, 0, 20).Translated(gp_Vec(across) * -15.0);
    const TopoDS_Shape drilled =
        BRepAlgoAPI_Cut(band, BRepPrimAPI_MakeCylinder(gp_Ax2(start, across), 2.0, 30.0).Shape()).Shape();
    const TopoDS_Face face = largest_face_of_type(drilled, GeomAbs_Cylinder);
    CHECK(!face.IsNull());
    const auto split = boundary_split(face);
    CHECK(split && near(split->outer, 40.0 * kPi, 1e-6));
    CHECK(split && near(split->inner, 2.0 * drilled_rim_length(10.0, 0.0, 2.0), 1e-5));
    CHECK(sums(face, split));
  }

  // A conical frustum (radii 10 and 5, 20 high) drilled through: both
  // rims outer, the holes inner.
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(10.0, 5.0, 20.0).Shape();
  const TopoDS_Shape drilled_cone =
      BRepAlgoAPI_Cut(cone, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -15, 10), gp::DY()), 1.5, 30.0).Shape())
          .Shape();
  const TopoDS_Face cone_face = largest_face_of_type(drilled_cone, GeomAbs_Cone);
  CHECK(!cone_face.IsNull());
  const auto cone_split = boundary_split(cone_face);
  CHECK(cone_split && near(cone_split->outer, 30.0 * kPi, 1e-6));
  CHECK(cone_split && cone_split->inner > 2.0 * 2.0 * kPi * 1.5);
  CHECK(sums(cone_face, cone_split));

  // A punctured closed surface: a ball of radius 20 drilled through its
  // centre with radius 3 has two circles of radius 3 for holes and no
  // outline, outer 0.
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(20.0).Shape();
  const TopoDS_Shape drilled_ball =
      BRepAlgoAPI_Cut(ball, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -25, 0), gp::DY()), 3.0, 50.0).Shape())
          .Shape();
  const TopoDS_Face sphere = largest_face_of_type(drilled_ball, GeomAbs_Sphere);
  CHECK(!sphere.IsNull());
  const auto sphere_split = boundary_split(sphere);
  CHECK(sphere_split && near(sphere_split->outer, 0.0, 1e-9));
  CHECK(sphere_split && near(sphere_split->inner, 12.0 * kPi, 1e-6));
  CHECK(sums(sphere, sphere_split));
  // A whole ball has no boundary and no split.
  CHECK(!boundary_split(face_of_type(ball, GeomAbs_Sphere)));

  // A ring (torus 20 / 5) drilled along its axis's direction through the
  // tube's middle: holes alone, outer 0; at (0, 20) the holes keep off the
  // seams, at (20, 0) they cross the seam where the ring meets itself
  // round its axis: the same split.
  const TopoDS_Shape ring = BRepPrimAPI_MakeTorus(20.0, 5.0).Shape();
  double ring_holes = 0.0;
  for (const gp_Pnt& at : {gp_Pnt(0, 20, -10), gp_Pnt(20, 0, -10)}) {
    const TopoDS_Shape drilled =
        BRepAlgoAPI_Cut(ring, BRepPrimAPI_MakeCylinder(gp_Ax2(at, gp::DZ()), 2.0, 20.0).Shape()).Shape();
    const TopoDS_Face face = largest_face_of_type(drilled, GeomAbs_Torus);
    CHECK(!face.IsNull());
    const auto split = boundary_split(face);
    CHECK(split && near(split->outer, 0.0, 1e-9));
    CHECK(split && split->inner > 2.0 * 2.0 * 2.0 * kPi);
    CHECK(sums(face, split));
    if (split && ring_holes == 0.0) {
      ring_holes = split->inner;
    } else if (split) {
      CHECK(near(split->inner, ring_holes, 1e-5));
    }
  }
}

void test_interference() {
  const std::vector<TopoDS_Shape> bodies = {
      box(0, 0, 0, 10, 10, 10),  // 0
      box(5, 0, 0, 10, 10, 10),  // 1: overlaps 0 by 500
      box(40, 0, 0, 10, 10, 10), // 2: apart
      box(10, 0, 0, 10, 10, 10), // 3: touches 0, overlaps 1 by 500
      box(1, 1, 1, 2, 2, 2),     // 4: inside 0
  };
  const auto found = mitcad::analysis::interferences(bodies);
  CHECK(found.size() == 3);
  if (found.size() == 3) {
    CHECK(found[0].first == 0 && found[0].second == 1 && near(found[0].volume, 500.0, 1e-7));
    CHECK(found[1].first == 0 && found[1].second == 4 && near(found[1].volume, 8.0, 1e-7));
    CHECK(found[2].first == 1 && found[2].second == 3 && near(found[2].volume, 500.0, 1e-7));
    CHECK(near(mitcad::analysis::physical_properties(found[0].common).volume, 500.0, 1e-7));
  }
  mitcad::analysis::InterferenceOptions options;
  options.keep_shapes = false;
  options.min_volume = 10.0;
  const auto large = mitcad::analysis::interferences(bodies, options);
  CHECK(large.size() == 2 && large[0].common.IsNull());
  // The check that tells the pairs it could not compute apart
  // (mitcad#6392): none here, the same pairs.
  const mitcad::analysis::InterferenceCheck checked = mitcad::analysis::check_interferences(bodies);
  CHECK(checked.uncomputed.empty() && checked.pairs.size() == found.size());
}

// Bodies that only touch do not overlap, along planes and curved faces,
// from outside and in a hole they fill (mitcad#6097: the points an empty
// result is checked by lie inside neither or in one of them).
void test_touching_bodies_do_not_interfere() {
  const TopoDS_Shape block = box(0, 0, 0, 30, 30, 10);
  const auto post = [](double radius, double z, double height) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(15.0, 15.0, z), gp::DZ()), radius, height).Shape();
  };
  const TopoDS_Shape bored = BRepAlgoAPI_Cut(block, post(5.0, -5.0, 20.0)).Shape();
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(15.0, 15.0, 14.0), 4.0).Shape();
  CHECK(mitcad::analysis::interferences({block, box(10, 10, 10, 5, 5, 5)}).empty()); // on its top
  CHECK(mitcad::analysis::interferences({block, box(30, 5, -5, 5, 5, 30)}).empty()); // along its side
  CHECK(mitcad::analysis::interferences({block, post(5.0, 10.0, 8.0)}).empty());     // a post on it
  CHECK(mitcad::analysis::interferences({bored, post(5.0, 0.0, 10.0)}).empty());     // a plug in its bore
  CHECK(mitcad::analysis::interferences({bored, post(5.0, -8.0, 26.0)}).empty());    // a pin through its bore
  CHECK(mitcad::analysis::interferences({block, ball}).empty());                     // a ball on its top
}

// Rings taken off an overlap (mitcad#6575): what of a tapped plate and a
// threaded rod's overlap lies in the ring their threads share, and what is
// left; the overlap stays as it was.
void test_rings_taken_off_an_overlap() {
  using mitcad::analysis::Ring;
  using mitcad::analysis::without_rings;
  const double minor = 4.188101;
  const auto rod = [](double radius, double z, double height) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, z), gp::DZ()), radius, height).Shape();
  };
  const TopoDS_Shape plate = BRepAlgoAPI_Cut(box(-20, -20, 0, 40, 40, 5), rod(minor, -1.0, 7.0)).Shape();
  const auto shared = mitcad::analysis::interferences({plate, rod(5.0, -15.0, 20.0)});
  CHECK(shared.size() == 1);
  if (shared.size() != 1) {
    return;
  }
  const double area = kPi * (25.0 - minor * minor);
  const TopoDS_Shape& overlap = shared[0].common;
  CHECK(near(shared[0].volume, 5.0 * area, 1e-6));
  // The whole ring, along the axis or against it: nothing left.
  const std::vector<Ring> either_way = {Ring{{0, 0, 0}, {0, 0, 1}, 5.0, minor, 5.0},
                                        Ring{{0, 0, 5}, {0, 0, -2}, 5.0, minor, 5.0}};
  for (const Ring& ring : either_way) {
    const auto none = without_rings(overlap, {ring});
    CHECK(near(none.excused, 5.0 * area, 1e-6) && std::abs(none.remaining) < 1e-9);
  }
  // Two of its five millimetres, given twice: counted once.
  const Ring part{{0, 0, 0}, {0, 0, 1}, 2.0, minor, 5.0};
  const auto left = without_rings(overlap, {part, part});
  CHECK(near(left.excused, 2.0 * area, 1e-4) && near(left.remaining, 3.0 * area, 1e-4));
  CHECK(near(left.excused + left.remaining, 5.0 * area, 1e-6));
  CHECK(near(mitcad::analysis::physical_properties(left.shape).volume, left.remaining, 1e-7));
  // No rings, and one beside it: the overlap as it is.
  const auto as_is = without_rings(overlap, {});
  CHECK(as_is.excused == 0.0 && near(as_is.remaining, 5.0 * area, 1e-6));
  const auto beside = without_rings(overlap, {Ring{{0, 0, 10}, {0, 0, 1}, 2.0, minor, 5.0}});
  CHECK(std::abs(beside.excused) < 1e-9 && near(beside.remaining, 5.0 * area, 1e-6));
  // A solid cylinder: no inner wall.
  const auto full = mitcad::analysis::interferences({box(-20, -20, 0, 40, 40, 5), rod(5.0, -15.0, 20.0)});
  CHECK(full.size() == 1);
  if (full.size() == 1) {
    const auto core = without_rings(full[0].common, {Ring{{0, 0, 0}, {0, 0, 1}, 5.0, minor, 5.0}});
    CHECK(near(core.remaining, 5.0 * kPi * minor * minor, 1e-4));
    const auto all = without_rings(full[0].common, {Ring{{0, 0, 0}, {0, 0, 1}, 5.0, 0.0, 5.0}});
    CHECK(near(all.excused, 125.0 * kPi, 1e-6) && std::abs(all.remaining) < 1e-9);
  }
  CHECK(near(mitcad::analysis::physical_properties(overlap).volume, 5.0 * area, 1e-6));
  // A ring without room is refused.
  bool refused = false;
  try {
    (void)without_rings(overlap, {Ring{{0, 0, 0}, {0, 0, 1}, 5.0, 5.0, 5.0}});
  } catch (const mitcad::analysis::Error&) {
    refused = true;
  }
  CHECK(refused);
}

// A bead laid along a pipe in straight steps, as a fillet weld's leg is
// (cli.weld_pipe_branch): each step dips up to 0.001 mm into the pipe,
// 0.04 mm3 in all. It touches the pipe; the check does not refuse it.
void test_a_bead_laid_in_steps_touches_its_pipe() {
  constexpr double radius = 70.0;
  constexpr double step = 0.75;
  const TopoDS_Shape pipe = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -10), gp::DZ()), radius, 40.0).Shape();
  BRepBuilderAPI_MakePolygon outline;
  for (int i = 0; i <= 4; ++i) {
    const double angle = i * step / radius;
    outline.Add(gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 0.0));
  }
  outline.Add(gp_Pnt(radius + 3.0, 0.0, 0.0));
  outline.Close();
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape bead = BRepPrimAPI_MakePrism(section, gp_Vec(0.0, 0.0, 20.0)).Shape();
  mitcad::analysis::InterferenceOptions options;
  options.min_volume = 0.1;
  CHECK(mitcad::analysis::interferences({pipe, bead}, options).empty());
}

// A thin tube between a curve of 30 waves and the same one a hundredth
// smaller, begun half a wave on, 20 high: OCCT's fixed rule (18 points round
// a side) misses its 3131.5 mm3 by far more than they are, on the other side
// of nothing, and the tube was taken for inside out and turned
// (mitcad#7449: so was a fillet weld's thin bead, which then had the whole
// of the pipe it touches in common with it). oriented_solids leaves it as
// it is, and turns the one that is inside out.
void test_a_thin_tube_keeps_its_side() {
  constexpr int waves = 30;
  constexpr int count = 12 * waves;
  constexpr double radius = 50.0;
  constexpr double wave = 3.0;
  constexpr double inner = 0.99;
  constexpr double height = 20.0;
  const auto outline = [](double scale, double begin) {
    occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
    for (int i = 0; i < count; ++i) {
      const double angle = begin + 2.0 * kPi * i / count;
      const double r = scale * (radius + wave * std::cos(waves * angle));
      points->SetValue(i + 1, gp_Pnt(r * std::cos(angle), r * std::sin(angle), 0.0));
    }
    GeomAPI_Interpolate interpolate(points, true, 1e-9);
    interpolate.Perform();
    const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
    return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire();
  };
  BRepBuilderAPI_MakeFace ring(gp_Pln(gp::Origin(), gp::DZ()), outline(1.0, 0.0), true);
  ring.Add(TopoDS::Wire(outline(inner, kPi / waves).Reversed()));
  const TopoDS_Shape tube = BRepPrimAPI_MakePrism(ring.Face(), gp_Vec(0.0, 0.0, height)).Shape();
  const double exact = kPi * (radius * radius + 0.5 * wave * wave) * (1.0 - inner * inner) * height;
  const double volume = mitcad::analysis::volume_properties(tube).Mass();
  GProp_GProps fixed;
  BRepGProp::VolumeProperties(tube, fixed);
  std::printf("  thin tube: %.6g mm3 (%.6g exact), %.6g by OCCT's fixed rule\n", volume, exact, fixed.Mass());
  CHECK(near(volume, exact, 1e-3));
  CHECK(fixed.Mass() < 0.0); // the case is one the fixed rule gets wrong
  for (const TopoDS_Shape& given : {tube, tube.Reversed()}) {
    const TopoDS_Shape solids = mitcad::analysis::oriented_solids(given);
    TopExp_Explorer it(solids, TopAbs_SOLID);
    CHECK(it.More());
    CHECK(it.More() && it.Current().IsEqual(tube));
    CHECK(near(mitcad::analysis::volume_properties(solids).Mass(), exact, 1e-3));
  }
}

void test_sections() {
  using mitcad::analysis::section;
  const TopoDS_Shape a = box(0, 0, 0, 10, 20, 30);
  const auto s = section(a, Plane{{0, 0, 10}, {0, 0, 1}});
  CHECK(s.edge_count == 4 && s.face_count == 1 && s.hole_count == 0);
  CHECK(near(s.length, 60.0, 1e-7) && near(s.area, 200.0, 1e-7));

  const auto x = section(a, Plane{{5, 0, 0}, {2, 0, 0}});
  CHECK(near(x.area, 600.0, 1e-7));
  const auto miss = section(a, Plane{{0, 0, 100}, {0, 0, 1}});
  CHECK(miss.edge_count == 0 && miss.face_count == 0 && miss.area == 0.0 && miss.hole_count == 0);

  // A block with a hole: the cut face has the hole in it, one inner loop
  // (mitcad#6051).
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(25, 15, -1), gp::DZ()), 6.0, 22.0).Shape();
  const TopoDS_Shape holed = BRepAlgoAPI_Cut(box(0, 0, 0, 50, 30, 20), hole).Shape();
  const auto h = section(holed, Plane{{0, 0, 10}, {0, 0, 1}});
  CHECK(h.face_count == 1 && h.hole_count == 1 && near(h.area, 1500.0 - 36.0 * kPi, 1e-6));
  CHECK(near(h.length, 160.0 + 12.0 * kPi, 1e-6));

  const auto ball = section(BRepPrimAPI_MakeSphere(10.0).Shape(), Plane{{0, 0, 0}, {0, 1, 0}});
  CHECK(near(ball.area, 100.0 * kPi, 1e-6) && near(ball.length, 20.0 * kPi, 1e-6));

  // Clipping keeps the side behind the plane.
  using mitcad::analysis::clip;
  CHECK(near(mitcad::analysis::physical_properties(clip(a, Plane{{0, 0, 10}, {0, 0, 1}})).volume,
             2000.0, 1e-7));
  CHECK(near(mitcad::analysis::physical_properties(clip(a, Plane{{0, 0, 10}, {0, 0, -1}})).volume,
             4000.0, 1e-7));
  CHECK(near(mitcad::analysis::physical_properties(clip(a, Plane{{0, 0, -50}, {0, 0, 1}})).volume,
             0.0, 1e-7));
  // What became of each face (mitcad#233): at z = 10 the top is gone, the
  // four sides are cut and the bottom is whole; the cap comes from none.
  const auto pieces = [](const std::vector<mitcad::analysis::ClippedFace>& faces) {
    std::vector<std::pair<double, double>> found; // (face's area, its pieces' area)
    for (const auto& face : faces) {
      double area = 0.0;
      for (const TopoDS_Shape& piece : face.pieces) {
        area += mitcad::analysis::surface_properties(piece).Mass();
      }
      found.emplace_back(mitcad::analysis::surface_properties(face.face).Mass(), area);
    }
    return found;
  };
  std::vector<mitcad::analysis::ClippedFace> faces;
  const TopoDS_Shape cut = clip(a, Plane{{0, 0, 10}, {0, 0, 1}}, &faces);
  CHECK(faces.size() == 6);
  double left = 0.0;
  for (const auto& [area, kept] : pieces(faces)) {
    left += kept;
    CHECK(near(area, 200.0, 1e-7) ? (near(kept, 200.0, 1e-7) || near(kept, 0.0, 1e-7))
                                  : near(kept, area / 3.0, 1e-7));
  }
  CHECK(near(left, 200.0 + 2.0 * (100.0 + 200.0), 1e-7));
  CHECK(near(mitcad::analysis::surface_properties(cut).Mass(), left + 200.0, 1e-7));
  // On the top face's plane nothing is removed and every face is whole,
  // the top face too.
  const TopoDS_Shape touched = clip(a, Plane{{0, 0, 30}, {0, 0, 1}}, &faces);
  CHECK(faces.size() == 6);
  for (const auto& [area, kept] : pieces(faces)) {
    CHECK(near(kept, area, 1e-7));
  }
  CHECK(near(mitcad::analysis::surface_properties(touched).Mass(), 2200.0, 1e-7));
  CHECK(throws([&] { section(a, Plane{{0, 0, 0}, {0, 0, 0}}); }));

  // A shape the plane does not reach is not cut (mitcad#438): behind the
  // plane (touching it at most) the result is the shape itself, each face
  // its own piece; in front (touching at most) an empty compound, no face
  // with a piece. A boolean would have made new shapes.
  CHECK(touched.IsEqual(a));
  for (const Plane& plane : {Plane{{0, 0, 40}, {0, 0, 1}}, Plane{{0, 0, 0}, {0, 0, -1}},
                             Plane{{10, 20, 30}, {1, 1, 1}}}) {
    CHECK(clip(a, plane, &faces).IsEqual(a) && faces.size() == 6);
    for (const auto& face : faces) {
      CHECK(face.pieces.size() == 1 && face.pieces[0].IsEqual(face.face));
    }
  }
  for (const Plane& plane : {Plane{{0, 0, -5}, {0, 0, 1}}, Plane{{0, 0, 0}, {0, 0, 1}},
                             Plane{{0, 0, 0}, {1, 1, 1}}}) {
    const TopoDS_Shape gone = clip(a, plane, &faces);
    CHECK(gone.ShapeType() == TopAbs_COMPOUND && !TopExp_Explorer(gone, TopAbs_FACE).More());
    CHECK(faces.size() == 6);
    for (const auto& face : faces) {
      CHECK(face.pieces.empty());
    }
  }
  // A plane across the corner (10, 20, 30) is cut as before: 3 mm along
  // each edge from it.
  const TopoDS_Shape corner = clip(a, Plane{{9, 19, 29}, {1, 1, 1}});
  CHECK(!corner.IsEqual(a) &&
        near(mitcad::analysis::physical_properties(corner).volume, 6000.0 - 27.0 / 6.0, 1e-7));
}

// Each of clip's attempts (mitcad#1230) on its own: the plain cut, the cut
// with a fuzzy value and the cut at the plane moved by kClipShift keep the
// same side, the last 1e-6 mm more of it; clip reports the attempt that
// worked. The input is left as it was.
void test_clip_attempts() {
  using mitcad::analysis::clip;
  using mitcad::analysis::clip_by;
  using mitcad::analysis::ClipAttempt;
  using mitcad::analysis::ClipReport;
  using mitcad::analysis::kClipShift;
  const TopoDS_Shape a = box(0, 0, 0, 10, 20, 30);
  const Plane plane{{0, 0, 10}, {0, 0, 1}};
  const auto volume_of = [](const TopoDS_Shape& shape) {
    return mitcad::analysis::physical_properties(shape).volume;
  };
  // At least the baseline tolerance of 1e-6 mm on every length.
  for (const ClipAttempt attempt : {ClipAttempt::Plain, ClipAttempt::Fuzzy, ClipAttempt::Moved}) {
    std::vector<mitcad::analysis::ClippedFace> faces;
    const TopoDS_Shape cut = clip_by(a, plane, attempt, &faces);
    const double shift = attempt == ClipAttempt::Moved ? kClipShift : 0.0;
    CHECK(near(volume_of(cut), 200.0 * (10.0 + shift), 1e-6));
    CHECK(faces.size() == 6);
    const auto reach = mitcad::analysis::bounds(cut);
    CHECK(near(reach.max.z, 10.0 + shift, 1e-6) && near(reach.min.z, 0.0, 1e-6));
    // The top is gone, the bottom whole, each side cut once.
    std::size_t pieces = 0;
    for (const auto& face : faces) {
      pieces += face.pieces.size();
    }
    CHECK(pieces == 5);
  }
  CHECK(near(volume_of(a), 6000.0, 1e-9));
  CHECK(near(mitcad::analysis::bounds(a).max.z, 30.0, 1e-9));

  ClipReport report;
  report.attempt = ClipAttempt::Moved;
  report.failed = "left from before";
  const TopoDS_Shape plain = clip(a, plane, nullptr, &report);
  CHECK(near(volume_of(plain), 2000.0, 1e-7));
  CHECK(report.attempt == ClipAttempt::Plain && report.fuzzy == 0.0 && report.shift == 0.0 &&
        report.failed.empty());
  // A shape the plane does not reach needs no attempt.
  report.attempt = ClipAttempt::Fuzzy;
  CHECK(clip(a, Plane{{0, 0, 40}, {0, 0, 1}}, nullptr, &report).IsEqual(a));
  CHECK(report.attempt == ClipAttempt::Plain);
  CHECK(throws([&] { clip_by(TopoDS_Shape(), plane, ClipAttempt::Fuzzy); }));
}

// Which side of a plane a box lies on, for clip (mitcad#438).
void test_clip_sides() {
  using mitcad::analysis::Bounds;
  using mitcad::analysis::clip_side;
  using mitcad::analysis::ClipSide;
  Bounds box;
  box.min = {0, 0, 0};
  box.max = {10, 20, 30};
  box.empty = false;
  const auto reach = mitcad::analysis::plane_reach(box, Plane{{0, 0, 10}, {0, 0, 2}});
  CHECK(near(reach.min, -10.0) && near(reach.max, 20.0));
  const auto oblique = mitcad::analysis::plane_reach(box, Plane{{0, 0, 0}, {1, 1, 1}});
  CHECK(near(oblique.min, 0.0) && near(oblique.max, 60.0 / std::sqrt(3.0)));
  CHECK(clip_side(box, Plane{{0, 0, 30}, {0, 0, 1}}) == ClipSide::Kept);
  CHECK(clip_side(box, Plane{{0, 0, 40}, {0, 0, 1}}) == ClipSide::Kept);
  CHECK(clip_side(box, Plane{{0, 0, 0}, {0, 0, 1}}) == ClipSide::Removed);
  CHECK(clip_side(box, Plane{{0, 0, -1}, {0, 0, 1}}) == ClipSide::Removed);
  CHECK(clip_side(box, Plane{{0, 0, 10}, {0, 0, 1}}) == ClipSide::Cut);
  CHECK(clip_side(box, Plane{{0, 0, 10}, {0, 0, -1}}) == ClipSide::Cut);
  // Within Precision::Confusion of touching it still touches; beyond, it
  // crosses.
  CHECK(clip_side(box, Plane{{0, 0, 30 - 5e-8}, {0, 0, 1}}) == ClipSide::Kept);
  CHECK(clip_side(box, Plane{{0, 0, 30 - 1e-3}, {0, 0, 1}}) == ClipSide::Cut);
  CHECK(clip_side(box, Plane{{0, 0, 1e-3}, {0, 0, 1}}) == ClipSide::Cut);
  // An oblique plane is told from the box's corners.
  CHECK(clip_side(box, Plane{{10, 20, 30}, {1, 1, 1}}) == ClipSide::Kept);
  CHECK(clip_side(box, Plane{{0, 0, 0}, {1, 1, 1}}) == ClipSide::Removed);
  CHECK(clip_side(box, Plane{{5, 10, 15}, {1, 1, 1}}) == ClipSide::Cut);
  // A sheet lying in the plane stays, as clip leaves faces on the plane.
  Bounds flat = box;
  flat.max.z = 0.0;
  CHECK(clip_side(flat, Plane{{0, 0, 0}, {0, 0, 1}}) == ClipSide::Kept);
  CHECK(clip_side(Bounds{}, Plane{{0, 0, 0}, {0, 0, 1}}) == ClipSide::Cut);
  CHECK(throws([&] { clip_side(box, Plane{{0, 0, 0}, {0, 0, 0}}); }));
}

// A mesh body as the STL and OBJ imports make it: one face with the
// triangles of a box and no surface, the nodes given once per triangle
// (as STL repeats them).
TopoDS_Shape mesh_box(double dx, double dy, double dz) {
  const gp_Pnt c[8] = {{0, 0, 0},   {dx, 0, 0},   {dx, dy, 0},   {0, dy, 0},
                       {0, 0, dz}, {dx, 0, dz}, {dx, dy, dz}, {0, dy, dz}};
  // Counter-clockwise seen from outside.
  const int t[12][3] = {{0, 2, 1}, {0, 3, 2}, {4, 5, 6}, {4, 6, 7}, {0, 1, 5}, {0, 5, 4},
                        {1, 2, 6}, {1, 6, 5}, {2, 3, 7}, {2, 7, 6}, {3, 0, 4}, {3, 4, 7}};
  const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(36, 12, false);
  for (int i = 0; i < 12; ++i) {
    for (int k = 0; k < 3; ++k) {
      mesh->SetNode(3 * i + k + 1, c[t[i][k]]);
    }
    mesh->SetTriangle(i + 1, Poly_Triangle(3 * i + 1, 3 * i + 2, 3 * i + 3));
  }
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, mesh);
  return face;
}

// Where an annotation's arrow meets a mesh's face (mitcad#6849): on its
// triangles, as nothing else of it is there.
void test_nearest_points_on_meshes() {
  using mitcad::analysis::nearest_point;
  using mitcad::analysis::Vec3;
  const TopoDS_Shape mesh = mesh_box(10, 20, 30);
  // Over a triangle, over the side two of them share, past an edge and past
  // a corner; from inside the box too.
  CHECK(near_vec(nearest_point(mesh, Vec3{7.0, 4.0, 42.0}), 7.0, 4.0, 30.0, 1e-9));
  CHECK(near_vec(nearest_point(mesh, Vec3{5.0, 10.0, 42.0}), 5.0, 10.0, 30.0, 1e-9));
  CHECK(near_vec(nearest_point(mesh, Vec3{14.0, 4.0, 33.0}), 10.0, 4.0, 30.0, 1e-9));
  CHECK(near_vec(nearest_point(mesh, Vec3{-3.0, 25.0, 31.0}), 0.0, 20.0, 30.0, 1e-9));
  CHECK(near_vec(nearest_point(mesh, Vec3{4.0, 9.0, 29.0}), 4.0, 9.0, 30.0, 1e-9));
  // On it already: the point itself.
  CHECK(near_vec(nearest_point(mesh, Vec3{10.0, 7.0, 11.0}), 10.0, 7.0, 11.0, 1e-9));
  // Placed: in the place's coordinates.
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(100.0, 0.0, 0.0));
  CHECK(near_vec(nearest_point(mesh.Moved(TopLoc_Location(aside)), Vec3{107.0, 4.0, 42.0}), 107.0, 4.0, 30.0, 1e-9));
  // Beside a solid: whichever is nearer.
  TopoDS_Compound both;
  BRep_Builder builder;
  builder.MakeCompound(both);
  builder.Add(both, mesh);
  builder.Add(both, box(50, 0, 0, 10, 10, 10));
  CHECK(near_vec(nearest_point(both, Vec3{14.0, 4.0, 5.0}), 10.0, 4.0, 5.0, 1e-7));
  CHECK(near_vec(nearest_point(both, Vec3{47.0, 4.0, 5.0}), 50.0, 4.0, 5.0, 1e-7));
}

// Sections and clips of mesh bodies work on the triangles (mitcad#392):
// OCCT's booleans read a null surface handle on a face without a surface
// and crash (Windows) or fail, so Section Analysis through a mesh body
// crashed the application or showed nothing.
void test_mesh_sections() {
  using mitcad::analysis::clip;
  using mitcad::analysis::section;
  const TopoDS_Shape a = mesh_box(10, 20, 30);
  const auto s = section(a, Plane{{0, 0, 10}, {0, 0, 1}});
  CHECK(s.edge_count == 8 && s.face_count == 1);
  CHECK(near(s.length, 60.0, 1e-9) && near(s.area, 200.0, 1e-9));
  const auto x = section(a, Plane{{5, 0, 0}, {2, 0, 0}});
  CHECK(x.face_count == 1 && near(x.area, 600.0, 1e-9) && near(x.length, 100.0, 1e-9));
  // In the plane of the top: its edges once, its triangles add nothing.
  const auto top = section(a, Plane{{0, 0, 30}, {0, 0, 1}});
  CHECK(top.edge_count == 4 && near(top.length, 60.0, 1e-9) && near(top.area, 200.0, 1e-9));
  const auto miss = section(a, Plane{{0, 0, 100}, {0, 0, 1}});
  CHECK(miss.edge_count == 0 && miss.face_count == 0 && miss.area == 0.0);

  // Clipping keeps the triangles behind the plane, cut along it, and caps
  // the closed mesh with the section face, facing along the normal.
  std::vector<mitcad::analysis::ClippedFace> faces;
  const TopoDS_Shape cut = clip(a, Plane{{0, 0, 10}, {0, 0, 1}}, &faces);
  CHECK(faces.size() == 1 && faces[0].pieces.size() == 1);
  CHECK(faces.size() == 1 && faces[0].pieces.size() == 1 &&
        near(mitcad::analysis::surface_properties(faces[0].pieces[0]).Mass(), 800.0, 1e-9));
  CHECK(near(mitcad::analysis::bounds(cut).max.z, 10.0, 1e-9));
  CHECK(near(mitcad::analysis::surface_properties(cut).Mass(), 1000.0, 1e-9));
  int caps = 0;
  for (TopExp_Explorer it(cut, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      continue;
    }
    ++caps;
    gp_Dir normal = BRepAdaptor_Surface(face).Plane().Axis().Direction();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    CHECK(normal.Dot(gp::DZ()) > 0.0);
  }
  CHECK(caps == 1);
  // The other side: the cut triangles in the other half.
  const TopoDS_Shape other = clip(a, Plane{{0, 0, 10}, {0, 0, -1}});
  CHECK(near(mitcad::analysis::surface_properties(other).Mass(), 200.0 + 1200.0 + 200.0, 1e-9));
  // Nothing removed: the body itself; everything removed: no faces.
  CHECK(clip(a, Plane{{0, 0, 30}, {0, 0, 1}}, &faces).IsSame(a));
  CHECK(faces.size() == 1 && faces[0].pieces.size() == 1 && faces[0].pieces[0].IsSame(a));
  const TopoDS_Shape gone = clip(a, Plane{{0, 0, -50}, {0, 0, 1}}, &faces);
  CHECK(!TopExp_Explorer(gone, TopAbs_FACE).More() && faces.size() == 1 && faces[0].pieces.empty());

  // An open mesh (one side of the box) has section curves but no faces.
  TopoDS_Face side;
  {
    const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(4, 2, false);
    mesh->SetNode(1, gp_Pnt(0, 0, 0));
    mesh->SetNode(2, gp_Pnt(10, 0, 0));
    mesh->SetNode(3, gp_Pnt(10, 0, 30));
    mesh->SetNode(4, gp_Pnt(0, 0, 30));
    mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
    mesh->SetTriangle(2, Poly_Triangle(1, 3, 4));
    BRep_Builder().MakeFace(side, mesh);
  }
  const auto open = section(side, Plane{{0, 0, 10}, {0, 0, 1}});
  CHECK(open.edge_count == 2 && near(open.length, 10.0, 1e-9) && open.face_count == 0);
  CHECK(near(mitcad::analysis::surface_properties(clip(side, Plane{{0, 0, 10}, {0, 0, 1}})).Mass(),
             100.0, 1e-9));

  // A shape mixing mesh faces with faces on surfaces is refused.
  TopoDS_Compound mixed;
  BRep_Builder builder;
  builder.MakeCompound(mixed);
  builder.Add(mixed, a);
  builder.Add(mixed, box(50, 0, 0, 10, 10, 10));
  CHECK(throws([&] { section(mixed, Plane{{0, 0, 5}, {0, 0, 1}}); }));
  CHECK(throws([&] { clip(mixed, Plane{{0, 0, 5}, {0, 0, 1}}); }));
}

void test_compare() {
  using mitcad::analysis::compare;
  const TopoDS_Shape a = box(0, 0, 0, 10, 20, 30);

  const auto same = compare(a, BRepBuilderAPI_Copy(a).Shape());
  CHECK(near(same.volume_a, 6000.0) && near(same.volume_b, 6000.0));
  CHECK(same.a_minus_b && *same.a_minus_b < 1e-6 && same.b_minus_a && *same.b_minus_a < 1e-6);
  CHECK(same.relative_difference && *same.relative_difference < 1e-9);
  CHECK(same.max_deviation < 1e-7 && same.a_to_b.samples > 1000 && same.b_to_a.samples > 1000);
  CHECK(same.bounds_difference < 1e-9);

  // Same geometry, different topology (side faces split in two) and
  // orientation.
  const TopoDS_Shape halves =
      BRepAlgoAPI_Fuse(box(0, 0, 0, 10, 20, 15), box(0, 0, 15, 10, 20, 15)).Shape();
  const auto split = compare(a, halves.Reversed());
  CHECK(near(split.volume_b, 6000.0, 1e-9));
  CHECK(split.relative_difference && *split.relative_difference < 1e-9);
  CHECK(split.max_deviation < 1e-7);

  // Shifted by 0.1 mm.
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(0.1, 0.0, 0.0));
  const auto shifted = compare(a, moved(a, shift));
  CHECK(shifted.a_minus_b && near(*shifted.a_minus_b, 60.0, 1e-6));
  CHECK(shifted.b_minus_a && near(*shifted.b_minus_a, 60.0, 1e-6));
  CHECK(shifted.relative_difference && near(*shifted.relative_difference, 0.02, 1e-6));
  CHECK(near(shifted.max_deviation, 0.1, 1e-7));
  CHECK(shifted.a_to_b.rms > 0.0 && shifted.a_to_b.rms < 0.1);
  CHECK(near(shifted.bounds_difference, 0.1, 1e-9));

  // One vertical edge rounded by 2 mm.
  BRepFilletAPI_MakeFillet fillet(a);
  for (TopExp_Explorer it(a, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt p0 = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt p1 = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (p0.X() == 0.0 && p1.X() == 0.0 && p0.Y() == 0.0 && p1.Y() == 0.0) {
      fillet.Add(2.0, edge);
    }
  }
  const auto rounded = compare(a, fillet.Shape());
  CHECK(rounded.a_minus_b && near(*rounded.a_minus_b, (1.0 - kPi / 4.0) * 4.0 * 30.0, 1e-6));
  CHECK(rounded.b_minus_a && *rounded.b_minus_a < 1e-6);
  // The sharp edge is 2 (sqrt 2 - 1) from the fillet; the fillet's middle
  // is 2 (1 - 1/sqrt 2) inside the box faces.
  CHECK(near(rounded.a_to_b.max, 2.0 * (std::sqrt(2.0) - 1.0), 1e-6));
  CHECK(near(rounded.b_to_a.max, 2.0 * (1.0 - 1.0 / std::sqrt(2.0)), 1e-3));
  CHECK(near(rounded.max_deviation, rounded.a_to_b.max));
  CHECK(near(rounded.a_to_b.at.x, 0.0) && near(rounded.a_to_b.at.y, 0.0));
  CHECK(rounded.bounds_difference < 1e-9);

  mitcad::analysis::CompareOptions one_way;
  one_way.symmetric = false;
  one_way.samples = 100;
  const auto quick = compare(a, fillet.Shape(), one_way);
  CHECK(quick.b_to_a.samples == 0 && quick.a_to_b.samples > 100);

  // Nearly coincident shapes: the booleans are left out when no sample
  // lies farther than asked (mitcad#69), not otherwise.
  mitcad::analysis::CompareOptions close;
  close.booleans_above = 1e-3;
  const auto near_same = compare(a, BRepBuilderAPI_Copy(a).Shape(), close);
  CHECK(!near_same.a_minus_b && !near_same.b_minus_a && !near_same.relative_difference);
  CHECK(near_same.max_deviation < 1e-7 && near_same.b_to_a.samples > 1000);
  const auto apart = compare(a, moved(a, shift), close);
  CHECK(apart.relative_difference && near(*apart.relative_difference, 0.02, 1e-6));
  // An infinite limit: the deviations only, however far apart and however
  // few points were sampled (mitcad#4917: bodies whose measures agree).
  mitcad::analysis::CompareOptions deviations_only;
  deviations_only.booleans_above = std::numeric_limits<double>::infinity();
  const auto measured = compare(a, moved(a, shift), deviations_only);
  CHECK(!measured.a_minus_b && !measured.b_minus_a && !measured.relative_difference);
  CHECK(near(measured.max_deviation, 0.1, 1e-7) && measured.b_to_a.samples > 1000);
  // Without the volumes, which the caller has: 0, the deviations as with
  // them, and the booleans' difference where they run (mitcad#6072).
  deviations_only.volumes = false;
  const auto unmeasured = compare(a, moved(a, shift), deviations_only);
  CHECK(measured.volume_a > 0.0 && unmeasured.volume_a == 0.0 && unmeasured.volume_b == 0.0);
  CHECK(unmeasured.max_deviation == measured.max_deviation && unmeasured.b_to_a.samples == measured.b_to_a.samples);
  close.volumes = false;
  const auto differing = compare(a, moved(a, shift), close);
  CHECK(differing.volume_a == 0.0 && differing.relative_difference &&
        near(*differing.relative_difference, *apart.relative_difference, 1e-12));
  deviations_only.symmetric = false;
  const auto one_side = compare(a, moved(a, shift), deviations_only);
  CHECK(!one_side.a_minus_b && !one_side.b_minus_a && one_side.a_to_b.samples > 1000);
  // Booleans that took nearly coincident shapes as apart are unknown; the
  // shift's and the rounding's differences are within what their
  // deviations allow.
  using mitcad::analysis::plausible_differences;
  const double area = 2.0 * 2.0 * (200.0 + 300.0 + 600.0);
  CHECK(plausible_differences(120.0, 0.1, area, 1e-4));
  CHECK(plausible_differences(*rounded.a_minus_b, rounded.max_deviation, area, 1e-4));
  CHECK(!plausible_differences(12000.0, 1e-5, area, 1e-4));
}

// compare's distances from points to a surface, each face's and edge's
// projection set up once for all the points (mitcad#2595), against
// BRepExtrema_DistShapeShape from each point on its own: B-spline faces (a
// box with a rounded edge, converted to B-splines), faces whose surfaces
// run on past them (a cylinder cut at a slant, converted too) and a plate
// with a hole bounded by a cubic of 40 spans, from points around, inside
// and on them.
void test_surface_distances() {
  std::vector<TopoDS_Shape> shapes;
  const TopoDS_Shape block = box(0, 0, 0, 10, 20, 30);
  BRepFilletAPI_MakeFillet fillet(block);
  fillet.Add(2.0, TopoDS::Edge(TopExp_Explorer(block, TopAbs_EDGE).Current()));
  shapes.push_back(BRepBuilderAPI_NurbsConvert(fillet.Shape()).Shape());

  gp_Trsf tilt;
  tilt.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), -std::atan(0.5));
  gp_Trsf lift;
  lift.SetTranslation(gp_Vec(0, 0, 2));
  const TopoDS_Shape above = moved(box(-10, -10, 0, 20, 20, 10), lift * tilt);
  shapes.push_back(
      BRepBuilderAPI_NurbsConvert(BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(2.0, 6.0).Shape(), above).Shape())
          .Shape());

  const int count = 40;
  occ::handle<NCollection_HArray1<gp_Pnt>> around = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 0; i < count; ++i) {
    const double angle = 2.0 * kPi * i / count;
    const double r = 3.0 + (i % 2 == 0 ? 0.1 : -0.1);
    around->SetValue(i + 1, gp_Pnt(5.0 + r * std::cos(angle), 5.0 + r * std::sin(angle), 0.0));
  }
  GeomAPI_Interpolate interpolate(around, true, 1e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  BRepBuilderAPI_MakeFace plate(gp_Pln(gp::XOY()),
                                BRepBuilderAPI_MakePolygon(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0),
                                                           gp_Pnt(10, 10, 0), gp_Pnt(0, 10, 0), true)
                                    .Wire());
  plate.Add(TopoDS::Wire(
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge()).Wire().Reversed()));
  CHECK(plate.IsDone());
  shapes.push_back(plate.Face());

  int compared = 0;
  for (const TopoDS_Shape& shape : shapes) {
    // Points on a grid round the shape (inside a solid too: a sample of
    // one body lies inside the other where it bulges less) and on it.
    std::vector<gp_Pnt> points;
    const mitcad::analysis::Bounds b = mitcad::analysis::bounds(shape);
    CHECK(!b.empty);
    const int steps = 6;
    const auto at = [&](double lo, double hi, int n) {
      return lo - 2.0 + (hi - lo + 4.0) * n / (steps - 1);
    };
    for (int i = 0; i < steps; ++i) {
      for (int j = 0; j < steps; ++j) {
        for (int k = 0; k < steps; ++k) {
          points.emplace_back(at(b.min.x, b.max.x, i), at(b.min.y, b.max.y, j), at(b.min.z, b.max.z, k));
        }
      }
    }
    for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
      points.push_back(curve.Value(0.3 * curve.FirstParameter() + 0.7 * curve.LastParameter()));
    }
    BRep_Builder builder;
    TopoDS_Compound faces;
    builder.MakeCompound(faces);
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      builder.Add(faces, it.Current());
    }
    const std::vector<std::optional<double>> found = mitcad::analysis::surface_distances(points, shape);
    CHECK(found.size() == points.size());
    BRepExtrema_DistShapeShape reference;
    reference.LoadS2(faces);
    for (std::size_t n = 0; n < points.size() && n < found.size(); ++n) {
      reference.LoadS1(BRepBuilderAPI_MakeVertex(points[n]).Vertex());
      CHECK(reference.Perform() && reference.IsDone());
      CHECK(found[n].has_value() && near(*found[n], reference.Value(), 1e-6));
      ++compared;
    }
  }
  CHECK(compared > 3 * 216);

  // A body against itself with its faces as B-splines: the same surface.
  mitcad::analysis::CompareOptions close;
  close.booleans_above = 1e-3;
  const auto converted =
      mitcad::analysis::compare(shapes[0], BRepBuilderAPI_NurbsConvert(fillet.Shape()).Shape(), close);
  CHECK(converted.max_deviation < 1e-7 && converted.a_to_b.samples > 1000 && converted.b_to_a.samples > 1000);
}

// A cylinder of radius `r` and height `h` whose side face's curves start
// two whole turns below the surface's range and wind round it: its seam is
// a helix of two turns, so its curves span three turns (from -4 pi to
// 2 pi) where each height has one. The same solid as
// BRepPrimAPI_MakeCylinder's, its side face set up as a stored body's
// winding wall may be (mitcad#4604).
TopoDS_Shape winding_cylinder(double r, double h) {
  const double start = -4.0 * kPi;
  const double turns = 4.0 * kPi;
  const double tolerance = 1e-7;
  BRep_Builder builder;
  const occ::handle<Geom_CylindricalSurface> side = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), r);
  const gp_Dir up(0, 0, 1);
  const gp_Dir along(1, 0, 0);
  const occ::handle<Geom_Plane> bottom = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), up, along));
  const occ::handle<Geom_Plane> top = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, h), up, along));
  TopoDS_Vertex low;
  TopoDS_Vertex high;
  builder.MakeVertex(low, gp_Pnt(r, 0, 0), tolerance);
  builder.MakeVertex(high, gp_Pnt(r, 0, h), tolerance);
  TopoDS_Face side_face;
  TopoDS_Face bottom_face;
  TopoDS_Face top_face;
  builder.MakeFace(side_face, side, tolerance);
  builder.MakeFace(bottom_face, bottom, tolerance);
  builder.MakeFace(top_face, top, tolerance);

  // The rims: circles from the seam's ends, on the side face whole turns
  // off the surface's range.
  const auto rim = [&](double z, const TopoDS_Vertex& vertex, double u, const TopoDS_Face& cap) {
    TopoDS_Edge edge;
    builder.MakeEdge(edge, new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, z), up, along), r), tolerance);
    builder.UpdateEdge(edge, new Geom2d_Line(gp_Pnt2d(u, z), gp_Dir2d(1, 0)), side_face, tolerance);
    builder.UpdateEdge(edge, new Geom2d_Circle(gp_Ax2d(gp_Pnt2d(0, 0), gp_Dir2d(1, 0)), r), cap, tolerance);
    builder.Add(edge, vertex.Oriented(TopAbs_FORWARD));
    builder.Add(edge, vertex.Oriented(TopAbs_REVERSED));
    builder.Range(edge, 0.0, 2.0 * kPi);
    return edge;
  };
  const TopoDS_Edge lower = rim(0.0, low, start, bottom_face);
  const TopoDS_Edge upper = rim(h, high, start + turns, top_face);

  // The seam: a helix of two turns, a slanted line on the side face, its
  // forward curve on the right of the face's parameters, its reversed one
  // a turn to the left.
  const double length = std::hypot(turns, h);
  const gp_Dir2d slant(turns, h);
  TopoDS_Edge seam;
  builder.MakeEdge(seam);
  builder.UpdateEdge(seam, new Geom2d_Line(gp_Pnt2d(start + 2.0 * kPi, 0), slant),
                     new Geom2d_Line(gp_Pnt2d(start, 0), slant), side_face, tolerance);
  builder.Add(seam, low.Oriented(TopAbs_FORWARD));
  builder.Add(seam, high.Oriented(TopAbs_REVERSED));
  builder.Range(seam, 0.0, length);
  CHECK(BRepLib::BuildCurve3d(seam, 1e-6));

  // The side face's parameters: a parallelogram from (start, 0) over
  // (start + 2 pi, 0) and (start + 2 pi + turns, h) to (start + turns, h).
  TopoDS_Wire around;
  builder.MakeWire(around);
  builder.Add(around, lower.Oriented(TopAbs_FORWARD));
  builder.Add(around, seam.Oriented(TopAbs_FORWARD));
  builder.Add(around, upper.Oriented(TopAbs_REVERSED));
  builder.Add(around, seam.Oriented(TopAbs_REVERSED));
  around.Closed(true);
  builder.Add(side_face, around);
  // The caps, facing down and up.
  TopoDS_Wire lower_rim;
  builder.MakeWire(lower_rim);
  builder.Add(lower_rim, lower.Oriented(TopAbs_FORWARD));
  lower_rim.Closed(true);
  builder.Add(bottom_face, lower_rim);
  TopoDS_Wire upper_rim;
  builder.MakeWire(upper_rim);
  builder.Add(upper_rim, upper.Oriented(TopAbs_FORWARD));
  upper_rim.Closed(true);
  builder.Add(top_face, upper_rim);

  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, side_face);
  builder.Add(shell, bottom_face.Reversed());
  builder.Add(shell, top_face);
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  // The vertices cover the helix's approximation.
  BRepLib::UpdateTolerances(solid, false);
  return solid;
}

// The comparison finds a face of a periodic surface on each turn its curves
// run over, not only on the turn its projection starts from (mitcad#4604:
// a stored winding wall measured as absent, its distance taken to its
// edges, 1.67 mm).
void test_compare_winding_face() {
  const double r = 5.0;
  const double h = 10.0;
  const TopoDS_Shape winding = winding_cylinder(r, h);
  CHECK(BRepCheck_Analyzer(winding).IsValid());
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  for (TopExp_Explorer it(winding, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      BRepTools::UVBounds(face, u0, u1, v0, v1);
    }
  }
  CHECK(near(u0, -4.0 * kPi, 1e-6) && near(u1, 2.0 * kPi, 1e-6));
  const double volume = kPi * r * r * h;
  CHECK(near(mitcad::analysis::volume_properties(winding, true).Mass(), volume, 1e-6 * volume));

  // Points on the wall at every height and angle lie on it; points a
  // millimetre outside it lie a millimetre off.
  std::vector<gp_Pnt> points;
  for (int i = 0; i < 12; ++i) {
    const double angle = 2.0 * kPi * (i + 0.25) / 12.0;
    for (int j = 1; j < 10; ++j) {
      const double z = h * j / 10.0;
      points.emplace_back(r * std::cos(angle), r * std::sin(angle), z);
      points.emplace_back((r + 1.0) * std::cos(angle), (r + 1.0) * std::sin(angle), z);
    }
  }
  const std::vector<std::optional<double>> found = mitcad::analysis::surface_distances(points, winding);
  CHECK(found.size() == points.size());
  for (std::size_t n = 0; n < points.size() && n < found.size(); ++n) {
    CHECK(found[n].has_value() && near(*found[n], n % 2 == 0 ? 0.0 : 1.0, 1e-6));
  }

  // Against the same cylinder with its curves in the surface's range.
  mitcad::analysis::CompareOptions close;
  close.booleans_above = 1e-3;
  const auto same = mitcad::analysis::compare(BRepPrimAPI_MakeCylinder(r, h).Shape(), winding, close);
  CHECK(same.max_deviation < 1e-5 && same.a_to_b.samples > 1000 && same.b_to_a.samples > 1000);
  CHECK(near(same.volume_a, same.volume_b, 1e-6 * same.volume_a));
}

// A rounding's torus made as a spline measures as the torus: every point
// of the torus lies on the spline face, wherever on it (its far side from
// the parameters' start too), and a point a millimetre off the torus lies
// a millimetre off the spline (mitcad#4866: a point lying on a torus read
// 0.95 mm from the spline that replaced it, of the same area, as the
// spline's projection was not found and the distance fell to its edges).
void test_compare_torus_as_spline() {
  // A boss's foot rounded with 2 round an axis 9.5 from the tube's middle:
  // the quarter of the tube from its top to its inside, over most of a
  // turn, as the spline of that piece of the torus. (A cubic spline
  // through a grid of the torus's points lies up to 0.05 mm off the torus
  // at its first spans, where its end conditions bend it: every measure
  // agrees there, so it is no test of the measure.)
  const double major = 9.5;
  const double minor = 2.0;
  const gp_Pnt centre(14.0, 25.0, -0.8775);
  const double u0 = 0.0;
  const double u1 = 1.8 * kPi;
  const double v0 = 0.5 * kPi;
  const double v1 = kPi;
  const auto on_torus = [&](double u, double v, double r) {
    const double radial = major + r * std::cos(v);
    return gp_Pnt(centre.X() + radial * std::cos(u), centre.Y() + radial * std::sin(u),
                  centre.Z() + r * std::sin(v));
  };
  const occ::handle<Geom_ToroidalSurface> torus =
      new Geom_ToroidalSurface(gp_Ax3(centre, gp::DZ(), gp::DX()), major, minor);
  const occ::handle<Geom_BSplineSurface> spline =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(torus, u0, u1, v0, v1));
  CHECK(!spline.IsNull());
  if (spline.IsNull()) {
    return;
  }
  BRepBuilderAPI_MakeFace spline_face(spline, Precision::Confusion());
  CHECK(spline_face.IsDone());
  BRepBuilderAPI_MakeFace torus_face(torus, u0, u1, v0, v1, Precision::Confusion());
  CHECK(torus_face.IsDone());
  if (!spline_face.IsDone() || !torus_face.IsDone()) {
    return;
  }
  CHECK(BRepAdaptor_Surface(spline_face.Face()).GetType() == GeomAbs_BSplineSurface);
  // The same surface: the areas agree.
  const double area = mitcad::analysis::surface_properties(torus_face.Face()).Mass();
  CHECK(near(mitcad::analysis::surface_properties(spline_face.Face()).Mass(), area, 1e-4 * area));

  // Points on the torus over the whole face, between the spline's knots,
  // and points a millimetre outside them.
  std::vector<gp_Pnt> points;
  for (int i = 0; i < 40; ++i) {
    const double u = u0 + (u1 - u0) * (i + 0.37) / 40.0;
    for (int j = 0; j < 6; ++j) {
      const double v = v0 + (v1 - v0) * (j + 0.41) / 6.0;
      points.push_back(on_torus(u, v, minor));
      points.push_back(on_torus(u, v, minor + 1.0));
    }
  }
  const std::vector<std::optional<double>> found =
      mitcad::analysis::surface_distances(points, spline_face.Face());
  CHECK(found.size() == points.size());
  BRepExtrema_DistShapeShape reference;
  reference.LoadS2(spline_face.Face());
  for (std::size_t n = 0; n < points.size() && n < found.size(); ++n) {
    const bool right = found[n].has_value() && near(*found[n], n % 2 == 0 ? 0.0 : 1.0, 1e-4);
    CHECK(right);
    if (!right) {
      // What the point measures otherwise: from a vertex, and its
      // projection onto the whole spline surface.
      reference.LoadS1(BRepBuilderAPI_MakeVertex(points[n]).Vertex());
      const bool measured = reference.Perform() && reference.IsDone();
      GeomAPI_ProjectPointOnSurf projection(points[n], spline, Extrema_ExtAlgo_Tree);
      std::fprintf(stderr,
                   "  point %zu (u step %zu, v step %zu, %s): measured %.9g, from a vertex %.9g, "
                   "projected onto the surface %.9g\n",
                   n, n / 12, (n % 12) / 2, n % 2 == 0 ? "on the torus" : "1 mm off",
                   found[n].value_or(-1.0), measured ? reference.Value() : -1.0,
                   projection.NbPoints() > 0 ? projection.LowerDistance() : -1.0);
    }
  }

  // The torus against its spline, both ways.
  mitcad::analysis::CompareOptions options;
  options.booleans_above = 1e-3;
  const auto both = mitcad::analysis::compare(torus_face.Face(), spline_face.Face(), options);
  CHECK(both.max_deviation < 1e-4 && both.a_to_b.samples > 1000 && both.b_to_a.samples > 1000);
  if (!(both.max_deviation < 1e-4)) {
    std::fprintf(stderr,
                 "  the torus's samples up to %.9g from the spline (at %.6f %.6f %.6f), the spline's up to "
                 "%.9g from the torus (at %.6f %.6f %.6f)\n",
                 both.a_to_b.max, both.a_to_b.at.x, both.a_to_b.at.y, both.a_to_b.at.z, both.b_to_a.max,
                 both.b_to_a.at.x, both.b_to_a.at.y, both.b_to_a.at.z);
  }
}

// A small face off by more than the import's tolerance on an otherwise
// equal body is found when the points are cut short (mitcad#4992): both
// directions are measured in turns, each reaching every face first. A
// block with a 1 mm square boss on top against the same block whose boss
// is 0.05 mm taller: only the boss's top (1 mm2 of some 2200) and the
// boss's sides near it lie apart. Measured face by face and one direction
// first, a comparison its time cut short measured some of one body's faces
// only (a body with four small corner faces 0.067 mm off read as within
// 0.00001 mm).
void test_compare_cut_short() {
  using mitcad::analysis::compare;
  const auto with_boss = [](double height) {
    return BRepAlgoAPI_Fuse(box(0, 0, 0, 10, 20, 30), box(4, 9, 30, 1, 1, height)).Shape();
  };
  const TopoDS_Shape a = with_boss(1.0);
  const TopoDS_Shape b = with_boss(1.05);

  // Cut short by a number of points (exactly where): 60 of some 2000 a
  // side, each side's round over its faces and part of its edges.
  mitcad::analysis::CompareOptions few;
  few.samples = 2000;
  few.most_points = 60;
  const auto cut = compare(a, b, few);
  CHECK(!cut.complete);
  CHECK(cut.a_to_b.samples + cut.b_to_a.samples <= 60);
  CHECK(cut.a_to_b.samples >= 25 && cut.b_to_a.samples >= 25);
  CHECK(cut.a_to_b.points > 1000 && cut.b_to_a.points > 1000);
  CHECK(cut.a_to_b.every_face && cut.b_to_a.every_face);
  CHECK(near(cut.a_to_b.max, 0.05, 1e-6) && near(cut.b_to_a.max, 0.05, 1e-6));
  CHECK(near(cut.max_deviation, 0.05, 1e-6));
  CHECK(near(cut.a_to_b.at.z, 31.0, 1e-6));
  // Every point: the same largest distance, all of them measured.
  const auto all = compare(a, b);
  CHECK(all.complete && all.a_to_b.samples == all.a_to_b.points && all.b_to_a.samples == all.b_to_a.points);
  CHECK(all.a_to_b.every_face && all.b_to_a.every_face);
  CHECK(near(all.max_deviation, 0.05, 1e-6));

  // Cut short by a time limit: far more points than two seconds measure
  // (wherever the deadline falls), both sides at the same share of their
  // points, every face of both measured, the boss's top found.
  mitcad::analysis::CompareOptions timed;
  timed.samples = 300000;
  timed.seconds = 2.0;
  const auto late = compare(a, b, timed);
  CHECK(late.a_to_b.samples > 0 && late.b_to_a.samples > 0);
  CHECK(late.a_to_b.every_face && late.b_to_a.every_face);
  CHECK(near(late.max_deviation, 0.05, 1e-6));
  if (late.complete) {
    std::fprintf(stderr, "  every one of %zu and %zu points measured in two seconds: the time cut nothing short\n",
                 late.a_to_b.points, late.b_to_a.points);
  } else {
    CHECK(late.a_to_b.points > 0 && late.b_to_a.points > 0);
    const double share_a = static_cast<double>(late.a_to_b.samples) / static_cast<double>(late.a_to_b.points);
    const double share_b = static_cast<double>(late.b_to_a.samples) / static_cast<double>(late.b_to_a.points);
    CHECK(share_a < 1.0 && share_b < 1.0 && std::abs(share_a - share_b) < 0.01);
    // Cut short, the volume booleans had no time left.
    CHECK(!late.relative_difference);
  }
}

// A box against itself with a plane strip 2.5 mm tall standing on its top
// (mitcad#5063: a stored body kept such a needle, under a micrometre wide,
// on a rounded tooth's tip). B's faces narrower than `b_sliver_width` give
// no points, nor their vertices and edges: the needle's top no longer
// measures 2.5 mm; a strip wider than that still does, and A's needle is
// measured as before.
void test_compare_leaves_out_slivers() {
  using mitcad::analysis::compare;
  const TopoDS_Shape a = box(0, 0, 0, 10, 10, 10);
  const auto with_strip = [&a](double width) {
    BRepBuilderAPI_MakePolygon outline(gp_Pnt(5, 5, 10), gp_Pnt(5, 5 + width, 10), gp_Pnt(5, 5 + width, 12.5),
                                       gp_Pnt(5, 5, 12.5), true);
    const TopoDS_Face strip = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
    TopoDS_Compound both;
    BRep_Builder builder;
    builder.MakeCompound(both);
    builder.Add(both, BRepBuilderAPI_Copy(a).Shape());
    builder.Add(both, strip);
    return TopoDS_Shape(both);
  };
  const TopoDS_Shape needle = with_strip(1e-4);
  const TopoDS_Shape wide = with_strip(0.5);

  mitcad::analysis::CompareOptions every;
  every.booleans_above = 1e-3;
  const auto measured = compare(a, needle, every);
  CHECK(near(measured.b_to_a.max, 2.5, 1e-6) && near(measured.b_to_a.at.z, 12.5, 1e-6));

  mitcad::analysis::CompareOptions slivers_out = every;
  slivers_out.b_sliver_width = 0.01;
  const auto left_out = compare(a, needle, slivers_out);
  CHECK(left_out.max_deviation < 1e-7 && left_out.b_to_a.samples > 1000);
  if (!(left_out.max_deviation < 1e-7)) {
    std::fprintf(stderr, "  the needle's samples up to %.9g from the box (at %.6f %.6f %.6f)\n",
                 left_out.b_to_a.max, left_out.b_to_a.at.x, left_out.b_to_a.at.y, left_out.b_to_a.at.z);
  }
  const auto wider = compare(a, wide, slivers_out);
  CHECK(near(wider.b_to_a.max, 2.5, 1e-6));
  const auto other_side = compare(needle, a, slivers_out);
  CHECK(near(other_side.a_to_b.max, 2.5, 1e-6));
}

// Where a comparison's time goes (mitcad#4992). A block against itself made
// of splines: every point lies on a face of the other, found within the
// resolution, so no point is searched through every face and edge near it;
// the block's points on the spline faces are found by the descent from the
// faces' grid points, without OCCT's searches on them. A boss 0.05 mm
// taller: its points off the other block are searched in full, the others
// not.
void test_compare_where_the_time_goes() {
  using mitcad::analysis::compare;
  const TopoDS_Shape block = box(0, 0, 0, 10, 20, 30);
  const TopoDS_Shape splines = BRepBuilderAPI_NurbsConvert(block).Shape();
  const auto same = compare(block, splines);
  CHECK(same.complete && same.max_deviation < 1e-7);
  CHECK(same.a_to_b.samples > 1000 && same.b_to_a.samples > 1000);
  CHECK(same.a_to_b.searched == 0 && same.b_to_a.searched == 0);
  CHECK(same.a_to_b.free_form_seconds == 0.0 && same.b_to_a.free_form_seconds == 0.0);
  if (same.a_to_b.searched != 0 || same.a_to_b.free_form_seconds != 0.0) {
    std::fprintf(stderr, "  the block's points: %zu of %zu searched in full, %.3f s in the splines' searches\n",
                 same.a_to_b.searched, same.a_to_b.points, same.a_to_b.free_form_seconds);
  }

  const auto with_boss = [](double height) {
    return BRepAlgoAPI_Fuse(box(0, 0, 0, 10, 20, 30), box(4, 9, 30, 1, 1, height)).Shape();
  };
  const auto boss = compare(with_boss(1.0), with_boss(1.05));
  CHECK(boss.complete && near(boss.max_deviation, 0.05, 1e-6));
  CHECK(boss.a_to_b.searched > 0 && boss.a_to_b.searched < boss.a_to_b.points / 2);
  CHECK(boss.a_to_b.searched_seconds <= boss.a_to_b.seconds && boss.b_to_a.searched_seconds <= boss.b_to_a.seconds);
  // The questions whether points lie in a face are part of the points'
  // time, and asked: every point's minimum on a face is one.
  CHECK(boss.a_to_b.classified_seconds > 0.0 && boss.a_to_b.classified_seconds <= boss.a_to_b.seconds);
  CHECK(boss.b_to_a.classified_seconds > 0.0 && boss.b_to_a.classified_seconds <= boss.b_to_a.seconds);
}

// A box against its top face with a lip of 0.05 mm past the side x = 10
// (its tip at (10.05, 5, 10)), and a strip 1e-4 mm tall hanging from the
// lip's first edge (mitcad#5097: a stored rounding stopped short of its
// edge's end, keeping a piece of the sharp edge and a sliver beside it).
// The edge and the tip are the sliver's boundary and the top face's: with
// `b_sliver_width` they give no points, while the top face's own other lip
// edge still measures its 0.025 mm and its interior lies on the box.
void test_compare_leaves_out_sliver_boundaries() {
  using mitcad::analysis::compare;
  const TopoDS_Shape a = box(0, 0, 0, 10, 10, 10);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0, 0, 10));
  outline.Add(gp_Pnt(10, 0, 10));
  outline.Add(gp_Pnt(10.05, 5, 10));
  const TopoDS_Edge shared = outline.Edge();
  outline.Add(gp_Pnt(10, 10, 10));
  outline.Add(gp_Pnt(0, 10, 10));
  outline.Close();
  // (The plane's axes along x and y, so that its grid's columns end short
  // of the lip and only the edges and vertices measure it.)
  const gp_Pln top(gp_Ax3(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)));
  const TopoDS_Face top_face = BRepBuilderAPI_MakeFace(top, outline.Wire(), true).Face();
  TopoDS_Vertex start;
  TopoDS_Vertex tip;
  TopExp::Vertices(shared, start, tip);
  const gp_Pnt start_point = BRep_Tool::Pnt(start);
  const gp_Pnt tip_point = BRep_Tool::Pnt(tip);
  const TopoDS_Vertex tip_low =
      BRepBuilderAPI_MakeVertex(gp_Pnt(tip_point.X(), tip_point.Y(), tip_point.Z() - 1e-4)).Vertex();
  const TopoDS_Vertex start_low =
      BRepBuilderAPI_MakeVertex(gp_Pnt(start_point.X(), start_point.Y(), start_point.Z() - 1e-4)).Vertex();
  BRepBuilderAPI_MakeWire strip_wire;
  strip_wire.Add(shared);
  strip_wire.Add(BRepBuilderAPI_MakeEdge(tip, tip_low).Edge());
  strip_wire.Add(BRepBuilderAPI_MakeEdge(tip_low, start_low).Edge());
  strip_wire.Add(BRepBuilderAPI_MakeEdge(start_low, start).Edge());
  const TopoDS_Face strip = BRepBuilderAPI_MakeFace(strip_wire.Wire(), true).Face();
  TopoDS_Compound b;
  BRep_Builder builder;
  builder.MakeCompound(b);
  builder.Add(b, top_face);
  builder.Add(b, strip);

  mitcad::analysis::CompareOptions every;
  every.booleans_above = 1.0;
  const auto measured = compare(a, b, every);
  CHECK(near(measured.b_to_a.max, 0.05, 1e-6));

  mitcad::analysis::CompareOptions slivers_out = every;
  slivers_out.b_sliver_width = 0.01;
  const auto left_out = compare(a, b, slivers_out);
  CHECK(near(left_out.b_to_a.max, 0.025, 1e-6) && near(left_out.b_to_a.at.y, 7.5, 1e-6));
  if (!near(left_out.b_to_a.max, 0.025, 1e-6)) {
    std::fprintf(stderr, "  the top face's samples up to %.9g from the box (at %.6f %.6f %.6f)\n",
                 left_out.b_to_a.max, left_out.b_to_a.at.x, left_out.b_to_a.at.y, left_out.b_to_a.at.z);
  }
}

// A block with a bore against the same block whose bore is 0.0001 mm wider
// in radius (mitcad#5394: a stored body's tapped bores, their radius
// rounded where the file stores it). The .f3d import measures its final
// bodies with a resolution of a tenth of its geometric tolerance (0.001 mm),
// so that such a bore's points need not try every face and edge whose box
// holds them: every point is measured, none closer than its true distance
// and none farther than the resolution, and the bore's 0.0001 mm is still
// what the largest distance reads where the bore's own face is found.
// The kernel's own resolution (0.00001 mm) reads the same 0.0001 mm.
void test_compare_resolution_of_a_rounded_bore() {
  using mitcad::analysis::compare;
  const auto bored = [](double radius) {
    const gp_Ax2 axis(gp_Pnt(20, 20, -1), gp_Dir(0, 0, 1));
    return BRepAlgoAPI_Cut(box(0, 0, 0, 40, 40, 30), BRepPrimAPI_MakeCylinder(axis, radius, 32).Shape()).Shape();
  };
  const TopoDS_Shape a = bored(8.7375);
  const TopoDS_Shape b = bored(8.7376);

  mitcad::analysis::CompareOptions fine;
  fine.booleans_above = 0.01;
  const auto exact = compare(a, b, fine);
  CHECK(exact.complete && near(exact.max_deviation, 1e-4, 1e-7));

  mitcad::analysis::CompareOptions import = fine;
  import.resolution = 1e-3;
  const auto measured = compare(a, b, import);
  CHECK(measured.complete);
  CHECK(measured.a_to_b.samples == exact.a_to_b.samples && measured.b_to_a.samples == exact.b_to_a.samples);
  CHECK(measured.max_deviation >= 1e-4 - 1e-7 && measured.max_deviation <= 1e-3);
  CHECK(near(measured.b_to_a.max, 1e-4, 1e-7));
  // Within the booleans' limit with every point measured: no booleans.
  CHECK(!measured.a_minus_b && !measured.b_minus_a);
  if (!(measured.max_deviation <= 1e-3)) {
    std::fprintf(stderr, "  the bores' samples up to %.9g apart (at %.6f %.6f %.6f)\n", measured.max_deviation,
                 measured.b_to_a.at.x, measured.b_to_a.at.y, measured.b_to_a.at.z);
  }
}

// A prism over a closed cubic of 60 spans as B-spline surfaces: its side
// one spline face of 60 spans one way and one span the other, bounded by
// two edges of 60 spans, as a modelled thread's flank over all its turns
// (mitcad#5494). Against a copy of itself with the import's resolution
// (0.001 mm), each point is found by the quick search (the side's seeds,
// the edges' points) where it lies on the other shape: every point is
// measured, within the resolution. Against itself moved 0.05 mm, where
// the quick search finds no point within the resolution, the largest
// distance is the one the kernel's own resolution reads.
void test_compare_quick_search_of_a_many_span_side() {
  using mitcad::analysis::compare;
  const occ::handle<Geom_BSplineCurve> curve = closed_spline(100.0, 50.0, 30.0, 20.0, 60, 0.01);
  CHECK(curve->NbKnots() > 60);
  const TopoDS_Face profile =
      BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire()).Face();
  const TopoDS_Shape prism =
      BRepBuilderAPI_NurbsConvert(BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 0.0, 40.0)).Shape()).Shape();
  CHECK(!face_of_type(prism, GeomAbs_BSplineSurface).IsNull());
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(prism).Shape();

  mitcad::analysis::CompareOptions import;
  import.samples = 600;
  import.booleans_above = std::numeric_limits<double>::infinity();
  import.resolution = 1e-3;
  const auto same = compare(prism, copy, import);
  CHECK(same.complete);
  CHECK(same.a_to_b.samples == same.a_to_b.points && same.b_to_a.samples == same.b_to_a.points);
  CHECK(same.max_deviation <= 1e-3);

  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(0.05, 0.0, 0.0));
  const TopoDS_Shape apart = moved(prism, shift);
  mitcad::analysis::CompareOptions fine = import;
  fine.resolution = 1e-5;
  const auto exact = compare(prism, apart, fine);
  const auto measured = compare(prism, apart, import);
  CHECK(exact.complete && measured.complete);
  CHECK(exact.max_deviation > 0.03 && exact.max_deviation <= 0.05 + 1e-6);
  CHECK(near(measured.max_deviation, exact.max_deviation, 1e-6));
  if (!near(measured.max_deviation, exact.max_deviation, 1e-6)) {
    std::fprintf(stderr, "  moved 0.05 mm: %.9g with the import's resolution, %.9g with the kernel's\n",
                 measured.max_deviation, exact.max_deviation);
  }
}

// The areas compare shares its points out by: a wavy face of 16 x 16 spans
// near its exact area by few points a span, plane faces exactly
// (mitcad#6072).
void test_sampling_areas() {
  constexpr int kSpans = 16;
  NCollection_Array1<double> knots(1, kSpans + 1);
  NCollection_Array1<int> multiplicities(1, kSpans + 1);
  for (int i = 0; i <= kSpans; ++i) {
    knots.SetValue(i + 1, i);
    multiplicities.SetValue(i + 1, i == 0 || i == kSpans ? 4 : 1);
  }
  NCollection_Array2<gp_Pnt> poles(1, kSpans + 3, 1, kSpans + 3);
  for (int i = 1; i <= kSpans + 3; ++i) {
    for (int j = 1; j <= kSpans + 3; ++j) {
      poles.SetValue(i, j, gp_Pnt(2.0 * i, 2.0 * j, std::sin(0.6 * i) * std::cos(0.4 * j)));
    }
  }
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
  std::vector<TopoDS_Face> faces{BRepBuilderAPI_MakeFace(surface, 1e-7).Face()};
  for (TopExp_Explorer it(BRepPrimAPI_MakeBox(3.0, 4.0, 5.0).Shape(), TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back(TopoDS::Face(it.Current()));
  }
  const std::vector<double> areas = mitcad::analysis::sampling_areas(faces);
  CHECK(areas.size() == faces.size());
  const double exact = mitcad::analysis::surface_properties(faces[0]).Mass();
  std::printf("  wavy face: %.9g for sampling, %.9g exact\n", areas[0], exact);
  CHECK(exact > 1000.0 && near(areas[0], exact, 1e-4 * exact));
  for (std::size_t k = 1; k < faces.size(); ++k) {
    CHECK(areas[k] == mitcad::analysis::surface_properties(faces[k]).Mass());
  }
}

} // namespace

MITCAD_BUNDLED_TEST(geometry_analysis) {
  try {
    test_box_properties();
    test_round_properties();
    test_spline_bounded_properties();
    test_span_by_span_properties();
    test_swept_offset_curve();
    test_boundary_gap_bridged_by_a_vertex();
    test_face_past_its_trimmed_surface();
    test_closed_volume();
    test_measures_in_one_pass();
    test_properties_stopped_and_gone_on_with();
    test_integrals_of_a_moved_copy();
    test_products_and_several_bodies();
    test_distances();
    test_nearest_points();
    test_nearest_points_on_meshes();
    test_distance_of_solids();
    test_distance_cancelled();
    test_parallel_faces();
    test_stepped_shell_face_minima();
    test_angles();
    test_lengths_and_circles();
    test_interference();
    test_rings_taken_off_an_overlap();
    test_touching_bodies_do_not_interfere();
    test_a_bead_laid_in_steps_touches_its_pipe();
    test_a_thin_tube_keeps_its_side();
    test_sections();
    test_clip_sides();
    test_clip_attempts();
    test_mesh_sections();
    test_compare();
    test_sampling_areas();
    test_surface_distances();
    test_compare_winding_face();
    test_compare_torus_as_spline();
    test_compare_cut_short();
    test_boundary_lengths();
    test_boundary_split();
    test_curved_boundary_split();
    test_compare_leaves_out_slivers();
    test_compare_where_the_time_goes();
    test_compare_leaves_out_sliver_boundaries();
    test_compare_resolution_of_a_rounded_bore();
    test_compare_quick_search_of_a_many_span_side();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("all geometry analysis tests passed\n");
  return 0;
}
