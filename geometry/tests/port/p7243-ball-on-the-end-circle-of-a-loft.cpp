// SPDX-License-Identifier: MIT
// Port patch 7243 (mitcad#7243): a loft joined with the ball that has the
// loft's end circle on it keeps the ball's bulges beside it, and the wall of
// such a loft standing on a plate closes at the plate's corners.
//
// test_ball_on_the_end_of_a_loft: a loft from an ellipse up to a circle joined
// with the ball that has this circle on it. The section ends on the loft's
// border, which lies on the ball all round, and the walk gave its last point
// another place of that border. The section was taken for the circle and the
// ball's bulges beside the loft, 30 to 130 mm3, were lost in a valid body. In
// one of the 25 one bulge was lost for another reason: a step round the circle
// was taken back, but the starting points it had passed stayed used.
// test_shared_edge_beside_a_widened_vertex: a strip and a cubic face tangent to
// it along the edge they share, their copies of that edge drifting 0.007 to
// 0.024 mm apart towards its far end, fused. A vertex widened for the time of
// the section step, up to 0.18 mm, to reach the section decided that the
// section was the shared edge, which got 0.12 to 0.18 mm; it now decides only
// up to 0.001 mm or by its own tolerance: below 0.02 mm.
// test_wall_of_a_loft_in_several_faces: a plate with rounded corners and a
// ruled loft in eight faces on it, offset inward with the arc join. At each
// corner of the plate the sections along the loft's foot end on two seams that
// lie 0.06 mm apart, and the offsets that cross between them were not
// intersected: the offset was not done.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Convert_ParameterisationType.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

constexpr double kStrip = 4.5;  // the strip's length
constexpr double kBeside = 4.8; // the cubic face's, on the other side of the edge
constexpr int kPoles = 7;       // of a cubic with the knots 0 1 2 3 4
constexpr double kLastKnot = 4.0;

// The average of the three knots of a pole: where a cubic linear in its
// parameter has it.
double average(int pole) {
  constexpr std::array<double, 11> flat = {0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0};
  const auto at = static_cast<std::size_t>(pole);
  return (flat[at + 1] + flat[at + 2] + flat[at + 3]) / 3.0;
}

struct Pair {
  double width;  // of the profile z = rise y^2
  double rise;
  double offset; // the strip is the profile along x, offset by this
  double bend;   // the cubic face leaves the strip's plane by bend t^2
  double twist;  // and by twist t y
  double across; // its edge drifts from the strip's by across y in z
  double aside;  // and by aside y in x
  gp_XYZ tail;   // its edge's far end lies this far off
};

struct Faces {
  TopoDS_Face strip;
  TopoDS_Face beside;
};

Faces faces_of(const Pair& pair) {
  NCollection_Array1<double> knots(1, 5);
  NCollection_Array1<int> mults(1, 5);
  for (int k = 1; k <= 5; ++k) {
    knots(k) = k - 1.0;
    mults(k) = k == 1 || k == 5 ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> profile(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const double y = average(i) / kLastKnot * pair.width;
    profile(i + 1) = gp_Pnt(0.0, y, pair.rise * y * y);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(profile, knots, mults, 3);
  const occ::handle<Geom_SurfaceOfLinearExtrusion> extruded =
      new Geom_SurfaceOfLinearExtrusion(curve, gp_Dir(1.0, 0.0, 0.0));
  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(extruded, pair.offset);
  const occ::handle<Geom_RectangularTrimmedSurface> strip =
      new Geom_RectangularTrimmedSurface(offset, 0.0, kLastKnot, 0.0, kStrip);

  // The poles of the shared edge's copy: points of the strip's edge, beside
  // each end the one its tangent there asks for, then the drift.
  std::array<gp_XYZ, kPoles> edge;
  for (int i = 0; i < kPoles; ++i) {
    edge[static_cast<std::size_t>(i)] = offset->Value(average(i), 0.0).XYZ();
  }
  const auto beside_end = [&](double end, double step) {
    const gp_XYZ p0 = offset->Value(end, 0.0).XYZ();
    const gp_XYZ p1 = offset->Value(end + step, 0.0).XYZ();
    const gp_XYZ p2 = offset->Value(end + 2.0 * step, 0.0).XYZ();
    return p0 + (p1 * 4.0 - p0 * 3.0 - p2) / 6.0e-4;
  };
  edge[1] = beside_end(0.0, 1.0e-4);
  edge[kPoles - 2] = beside_end(kLastKnot, -1.0e-4);
  edge[kPoles - 2] += pair.tail * 0.5;
  edge[kPoles - 1] += pair.tail;

  const double y0 = edge[0].Y();
  NCollection_Array2<gp_Pnt> poles(1, kPoles, 1, kPoles);
  for (int j = 0; j < kPoles; ++j) {
    gp_XYZ at = edge[static_cast<std::size_t>(j)];
    const double along = at.Y() - y0;
    at.SetZ(at.Z() + pair.across * along);
    at.SetX(at.X() + pair.aside * along);
    for (int i = 0; i < kPoles; ++i) {
      const double t = -kBeside * (1.0 - average(i) / kLastKnot);
      const double h = pair.bend * t * t + pair.twist * t * at.Y();
      poles(i + 1, j + 1) = gp_Pnt(at.X() + t, at.Y(), at.Z() + h);
    }
  }
  const occ::handle<Geom_BSplineSurface> beside = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
  return {BRepBuilderAPI_MakeFace(strip, Precision::Confusion()).Face(),
          BRepBuilderAPI_MakeFace(beside, Precision::Confusion()).Face()};
}

void test_shared_edge_beside_a_widened_vertex() {
  constexpr double kTolerance = 0.002;
  const std::vector<Pair> pairs = {{1.2, 0.14, 2.0, 0.05, 0.0, 0.0, 0.0, gp_XYZ(0.007, -0.02, -0.007)},
                                   {0.9, 0.2, 2.0, 0.1, 0.0, 0.0, 0.0, gp_XYZ(0.007, -0.002, -0.002)},
                                   {1.2, 0.14, 2.0, 0.05, 0.0, 0.0, 0.0, gp_XYZ(0.007, 0.002, 0.0)},
                                   {1.2, 0.14, 2.0, 0.05, 0.0, 0.0, 0.0, gp_XYZ(0.007, 0.02, 0.004)},
                                   {0.9, 0.2, 2.0, 0.1, 0.0, 0.0, 0.0, gp_XYZ(0.012, 0.02, 0.004)}};
  for (const Pair& pair : pairs) {
    const Faces faces = faces_of(pair);
    ShapeFix_ShapeTolerance tolerance;
    for (const TopoDS_Face& face : {faces.strip, faces.beside}) {
      tolerance.SetTolerance(face, kTolerance, TopAbs_VERTEX);
      tolerance.SetTolerance(face, kTolerance, TopAbs_EDGE);
    }
    NCollection_List<TopoDS_Shape> objects;
    objects.Append(faces.strip);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(faces.beside);
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(objects);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    fuse.SetRunParallel(false);
    fuse.Build();
    const bool done = fuse.IsDone() && !fuse.HasErrors();
    CHECK(done);
    if (!done) {
      continue;
    }
    const double widest = port::max_tolerance(fuse.Shape());
    const double area = port::area_of(faces.strip) + port::area_of(faces.beside);
    std::printf("fuse width %g tail %g %g %g: valid %d widest %.4f area %.4f of %.4f\n", pair.width, pair.tail.X(),
                pair.tail.Y(), pair.tail.Z(), port::valid(fuse.Shape()) ? 1 : 0, widest, port::area_of(fuse.Shape()),
                area);
    CHECK(port::valid(fuse.Shape()));
    // (The copies of the edge are up to 0.024 apart and 0.004 wide together.)
    CHECK(widest < 0.02);
    CHECK(std::abs(port::area_of(fuse.Shape()) - area) < 0.02);
    CHECK(port::valid(faces.strip));
    CHECK(port::valid(faces.beside));
  }
}

constexpr double kPi = 3.14159265358979323846;

// The area an ellipse with the half axes a and b covers together with a circle
// of the same centre.
double joined_area(double a, double b, double radius) {
  const double longer = std::max(a, b);
  const double shorter = std::min(a, b);
  if (radius <= shorter) {
    return kPi * a * b;
  }
  if (radius >= longer) {
    return kPi * radius * radius;
  }
  // The ellipse's parameter where they cross, and the angle there.
  const double t =
      std::acos(std::sqrt((radius * radius - shorter * shorter) / (longer * longer - shorter * shorter)));
  const double angle = std::atan2(shorter * std::sin(t), longer * std::cos(t));
  return 2.0 * longer * shorter * t + 2.0 * radius * radius * (kPi / 2.0 - angle);
}

struct Loft {
  double a; // the ellipse's half axes, at z = 0
  double b;
  double radius; // the circle's and the ball's
  double height; // of the circle
  double start;  // where both curves start, degrees
};

// The volume of the loft and the ball together: the levels up to the circle
// summed (Simpson), half the ball above it and what hangs out below the loft.
double joined_volume(const Loft& loft) {
  constexpr int kLevels = 4000;
  double sum = 0.0;
  for (int i = 0; i <= kLevels; ++i) {
    const double s = static_cast<double>(i) / kLevels;
    const double down = loft.height * (1.0 - s);
    const double ball = std::sqrt(std::max(0.0, loft.radius * loft.radius - down * down));
    const double weight = i == 0 || i == kLevels ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += weight *
           joined_area(loft.a + (loft.radius - loft.a) * s, loft.b + (loft.radius - loft.b) * s, ball);
  }
  const double deep = std::max(0.0, loft.radius - loft.height);
  return sum * loft.height / kLevels / 3.0 + 2.0 / 3.0 * kPi * loft.radius * loft.radius * loft.radius +
         kPi * deep * deep * (3.0 * loft.radius - deep) / 3.0;
}

void test_ball_on_the_end_of_a_loft() {
  // The OCCT lab's case 6799-ball-on-the-end-of-a-loft: five shapes, five starts.
  const std::vector<Loft> shapes = {{32.0, 13.0, 19.0, 20.0, 0.0},
                                    {28.0, 14.0, 19.0, 20.0, 0.0},
                                    {30.0, 12.0, 18.0, 19.0, 0.0},
                                    {40.0, 10.0, 15.0, 16.0, 0.0},
                                    {32.0, 15.0, 19.05, 18.0, 0.0}};
  std::vector<Loft> lofts;
  for (const double start : {0.0, 90.0, 195.0, 200.0, 250.0}) {
    for (Loft loft : shapes) {
      loft.start = start;
      lofts.push_back(loft);
    }
  }
  for (const Loft& loft : lofts) {
    const double start = loft.start * kPi / 180.0;
    const gp_Ax2 axes(gp_Pnt(0.0, 0.0, loft.height), gp_Dir(0.0, 0.0, 1.0),
                      gp_Dir(std::cos(start), std::sin(start), 0.0));
    const occ::handle<Geom_BSplineCurve> top =
        GeomConvert::CurveToBSplineCurve(new Geom_Circle(axes, loft.radius), Convert_RationalC1);
    // The ellipse is the circle's B-spline stretched, with the same parameters.
    const occ::handle<Geom_BSplineCurve> base = occ::down_cast<Geom_BSplineCurve>(top->Copy());
    for (int i = 1; i <= base->NbPoles(); ++i) {
      const gp_Pnt pole = base->Pole(i);
      base->SetPole(i, gp_Pnt(pole.X() * loft.a / loft.radius, pole.Y() * loft.b / loft.radius, 0.0));
    }
    BRepOffsetAPI_ThruSections sections(true, true);
    // The curves run together already. The check would turn the circle's start
    // to the angle of the ellipse's, which its parameter is not: a loft twisted
    // by that difference, another body than joined_volume's.
    sections.CheckCompatibility(false);
    for (const occ::handle<Geom_BSplineCurve>& curve : {base, top}) {
      sections.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire());
    }
    sections.Build();
    CHECK(sections.IsDone());
    if (!sections.IsDone()) {
      continue;
    }
    const TopoDS_Shape body = sections.Shape();
    const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, loft.height), loft.radius).Shape();
    NCollection_List<TopoDS_Shape> objects;
    objects.Append(body);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(ball);
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(objects);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    fuse.SetRunParallel(false);
    fuse.Build();
    const bool done = fuse.IsDone() && !fuse.HasErrors();
    CHECK(done);
    if (!done) {
      continue;
    }
    const double volume = port::volume_of(fuse.Shape());
    const double expected = joined_volume(loft);
    const double widest = port::max_tolerance(fuse.Shape());
    std::printf("loft %g %g ball %g height %g start %g: valid %d volume %.3f of %.3f widest %.3g faces %d\n", loft.a,
                loft.b, loft.radius, loft.height, loft.start, port::valid(fuse.Shape()) ? 1 : 0, volume, expected,
                widest, port::count_of(fuse.Shape(), TopAbs_FACE));
    CHECK(port::valid(fuse.Shape()));
    CHECK(std::abs(volume - expected) < 0.3);
    CHECK(widest < 1.0e-3);
    CHECK(port::valid(body));
  }
}

// A circle's arc as a rational quadratic: at its ends it runs at twice its
// radius times the sine of half its angle.
TopoDS_Edge arc(double x, double y, double z, double radius, double from, double to) {
  const double half = 0.5 * (to - from);
  const double middle = 0.5 * (from + to);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles(1) = gp_Pnt(x + radius * std::cos(from), y + radius * std::sin(from), z);
  poles(2) = gp_Pnt(x + radius * std::cos(middle) / std::cos(half), y + radius * std::sin(middle) / std::cos(half), z);
  poles(3) = gp_Pnt(x + radius * std::cos(to), y + radius * std::sin(to), z);
  NCollection_Array1<double> weights(1, 3);
  weights(1) = weights(3) = 1.0;
  weights(2) = std::cos(half);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = mults(2) = 3;
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, weights, knots, mults, 2);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// A plate of 64 x 26 x 2 with corners of radius 4 and a ruled loft on it, in a
// face for each of its eight sides, up to a circle of radius 19.05 at z = 20.
// The circle's pieces run in the same proportion to the plate's sides, so the
// loft's faces go on smoothly in each other.
TopoDS_Shape plate_and_loft() {
  constexpr double kCorner = 4.0;
  const double long_side = 56.0;
  const double short_side = 18.0;
  const double corner = kCorner * std::sqrt(2.0);
  double low = 0.0;
  double high = 1.0 / long_side;
  for (int i = 0; i < 60; ++i) {
    const double c = 0.5 * (low + high);
    const double sum = std::asin(long_side * c) + std::asin(short_side * c) + 2.0 * std::asin(corner * c);
    (sum > kPi / 2.0 ? high : low) = c;
  }
  const double half_long = std::asin(long_side * low);
  const double half_short = std::asin(short_side * low);
  const double half_corner = std::asin(corner * low);

  BRepBuilderAPI_MakeWire foot;
  foot.Add(arc(28.0, -9.0, 2.0, kCorner, -kPi / 2.0, 0.0));
  foot.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(32.0, -9.0, 2.0), gp_Pnt(32.0, 9.0, 2.0)).Edge());
  foot.Add(arc(28.0, 9.0, 2.0, kCorner, 0.0, kPi / 2.0));
  foot.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(28.0, 13.0, 2.0), gp_Pnt(-28.0, 13.0, 2.0)).Edge());
  foot.Add(arc(-28.0, 9.0, 2.0, kCorner, kPi / 2.0, kPi));
  foot.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-32.0, 9.0, 2.0), gp_Pnt(-32.0, -9.0, 2.0)).Edge());
  foot.Add(arc(-28.0, -9.0, 2.0, kCorner, kPi, 1.5 * kPi));
  foot.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-28.0, -13.0, 2.0), gp_Pnt(28.0, -13.0, 2.0)).Edge());
  BRepBuilderAPI_MakeWire end;
  double at = -half_short - 2.0 * half_corner;
  for (const double half : {half_corner, half_short, half_corner, half_long, half_corner, half_short, half_corner,
                            half_long}) {
    end.Add(arc(0.0, 0.0, 20.0, 19.05, at, at + 2.0 * half));
    at += 2.0 * half;
  }
  if (!foot.IsDone() || !end.IsDone()) {
    return TopoDS_Shape();
  }
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(foot.Wire());
  loft.AddWire(end.Wire());
  loft.Build();
  if (!loft.IsDone()) {
    return TopoDS_Shape();
  }
  gp_Trsf down;
  down.SetTranslation(gp_Vec(0.0, 0.0, -2.0));
  const TopoDS_Wire base = TopoDS::Wire(BRepBuilderAPI_Transform(foot.Wire(), down, true).Shape());
  const TopoDS_Shape plate =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(base).Face(), gp_Vec(0.0, 0.0, 2.0)).Shape();
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(plate);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(loft.Shape());
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(false);
  fuse.Build();
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

// The points of the plate's long foot edges where the angle to the loft turns
// from convex to concave: the loft's normal is level there.
std::vector<gp_Pnt> turning_points(const TopoDS_Shape& body) {
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      const double middle = 0.5 * (first + last);
      if (curve.IsNull()) {
        continue;
      }
      const gp_Pnt at_middle = curve->Value(middle);
      if (gp_Pnt(at_middle.X(), std::abs(at_middle.Y()), at_middle.Z()).Distance(gp_Pnt(0.0, 13.0, 2.0)) > 1.0e-3) {
        continue;
      }
      double from = 0.0;
      double to = 0.0;
      const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(edge, face, from, to);
      const auto level = [&](double t) {
        const gp_Pnt2d uv = on_face->Value(t);
        gp_Pnt at;
        gp_Vec du;
        gp_Vec dv;
        surface.D1(uv.X(), uv.Y(), at, du, dv);
        return du.Crossed(dv).Normalized().Z();
      };
      const double inside = level(middle);
      for (const double end : {first, last}) {
        if (inside * level(end) >= 0.0) {
          continue;
        }
        double before = middle;
        double after = end;
        for (int i = 0; i < 60; ++i) {
          const double t = 0.5 * (before + after);
          (inside * level(t) > 0.0 ? before : after) = t;
        }
        points.push_back(curve->Value(before));
      }
    }
  }
  return points;
}

void test_wall_of_a_loft_in_several_faces() {
  const TopoDS_Shape joined = plate_and_loft();
  CHECK(port::valid(joined));
  if (joined.IsNull()) {
    return;
  }
  const std::vector<gp_Pnt> points = turning_points(joined);
  CHECK(points.size() == 4);
  // The edges split there, as MitCad gives a body to the offset.
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(joined);
  for (const gp_Pnt& point : points) {
    std::printf("turn at %.6f %.6f %.6f\n", point.X(), point.Y(), point.Z());
    arguments.Append(BRepBuilderAPI_MakeVertex(point).Vertex());
  }
  BRepAlgoAPI_BuilderAlgo split;
  split.SetArguments(arguments);
  split.SetNonDestructive(true);
  split.SetRunParallel(false);
  split.Build();
  CHECK(split.IsDone() && !split.HasErrors());
  CHECK(port::count_of(split.Shape(), TopAbs_SOLID) == 1);
  if (port::count_of(split.Shape(), TopAbs_SOLID) != 1) {
    return;
  }
  const TopoDS_Shape body = TopExp_Explorer(split.Shape(), TopAbs_SOLID).Current();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 18);
  CHECK(port::count_of(body, TopAbs_EDGE) == port::count_of(joined, TopAbs_EDGE) + 4);

  // The plate's bottom is taken away.
  NCollection_List<TopoDS_Shape> open;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 0.5 &&
        std::abs(surface.Plane().Location().Z()) < 1.0e-6) {
      open.Append(f.Current());
    }
  }
  CHECK(open.Extent() == 1);

  struct Wall {
    double thickness;
    double volume; // of a mesh within 0.01 in the OCCT lab
  };
  for (const Wall& wall : {Wall{1.0, 4116.0}, Wall{2.0, 7847.0}}) {
    TopoDS_Shape made;
    try {
      OCC_CATCH_SIGNALS
      BRepOffsetAPI_MakeThickSolid maker;
      maker.MakeThickSolidByJoin(body, open, -wall.thickness, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
      if (maker.IsDone()) {
        made = maker.Shape();
      }
    } catch (const Standard_Failure& failure) {
      std::printf("wall %g: %s\n", wall.thickness, failure.what());
    }
    CHECK(!made.IsNull());
    if (made.IsNull()) {
      continue;
    }
    CHECK(port::valid(made));
    TopoDS_Shape meshed = BRepBuilderAPI_Copy(made).Shape();
    BRepTools::Clean(meshed);
    const BRepMesh_IncrementalMesh mesh(meshed, 0.01, false, 10.0 * kPi / 180.0);
    GProp_GProps props;
    BRepGProp::VolumeProperties(meshed, props, false, false, true);
    std::printf("wall %g: valid %d faces %d volume %.1f\n", wall.thickness, port::valid(made) ? 1 : 0,
                port::count_of(made, TopAbs_FACE), props.Mass());
    CHECK(port::count_of(made, TopAbs_FACE) == 37);
    CHECK(std::abs(props.Mass() - wall.volume) < 0.003 * wall.volume);
    CHECK(port::valid(body));
  }
}

} // namespace

MITCAD_PORT_TEST("7243", test_ball_on_the_end_of_a_loft);
MITCAD_PORT_TEST("7243", test_shared_edge_beside_a_widened_vertex);
MITCAD_PORT_TEST("7243", test_wall_of_a_loft_in_several_faces);
