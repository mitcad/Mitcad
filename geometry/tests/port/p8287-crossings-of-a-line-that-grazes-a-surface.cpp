// SPDX-License-Identifier: MIT
// Port patch 8287 (W-287): a line or curve that dips through a sampled surface
// by less than the surface's polyhedron lies off it crosses it twice, close
// together, and both crossings are found.
//
// IntCurvesFace_Intersector starts its exact solutions where the line comes near
// the polyhedron. For such a pair the starts lie anywhere about the two
// crossings, and all of them could end in the same one. The classifier of a solid
// that was left with the way out of a face it had never entered told a point
// outside as inside: 0.001 mm outside an arch of a fluted body, whose line to the
// arch beside it grazes the point's own one.
//
// Here that body, and as the other callers a line and a curve through a dome,
// where the two crossings are known exactly, at depths on both sides of what the
// polyhedron can miss.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Line.hxx>
#include <IntCurveSurface_TransitionOnCurve.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfTurn = 3.14159265358979323846;
constexpr double kCorner   = 10.0; // mm, the fluted body's corners from its axis, and
constexpr double kApex     = 10.3; // the middles of its arches
constexpr double kReach    = 0.8;  // mm, a line over the dome to each side of its lowest point, and
constexpr double kShort    = 0.55; // a bent curve to the one side
constexpr double kBend     = 0.25; // a curve over the dome: z = -kBend t^2, the dome -0.5 t^2

// A round body of so many arches from corner to corner and two ends, all of them
// B-splines (the body of port patch 7122's test).
TopoDS_Shape fluted_body(const int arches) {
  const double            half = kHalfTurn / arches;
  const double            pole = 2.0 * kApex - kCorner * std::cos(half);
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < arches; ++i) {
    NCollection_Array1<gp_Pnt> poles(1, 3);
    for (int k = 0; k < 3; ++k) {
      const double angle = (2 * i + k - 1) * half;
      const double r     = k == 1 ? pole : kCorner;
      poles.SetValue(k + 1, gp_Pnt(r * std::cos(angle), r * std::sin(angle), 0.0));
    }
    wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  }
  const TopoDS_Shape prism =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0.0, 0.0, 2.0)).Shape();
  return BRepBuilderAPI_NurbsConvert(prism, true).Shape();
}

// The reported case: points beside the middle of each arch of bodies of 63 and
// 64 faces (the polyhedra kept, and made again), 0.001 mm off and from 0.00001 to
// 0.05 mm off.
void test_points_a_hair_outside_an_arch_are_outside() {
  for (const int arches : {61, 62}) {
    const TopoDS_Shape          body = fluted_body(arches);
    BRepClass3d_SolidClassifier classifier(body);
    int                         told_in = 0, told_out = 0;
    for (const double off : {0.00001, 0.0001, 0.001, 0.003, 0.01, 0.05}) {
      for (int i = 0; i < arches; ++i) {
        const double angle = 2 * i * kHalfTurn / arches;
        for (const double side : {-1.0, 1.0}) {
          const double r = kApex + side * off;
          classifier.Perform(gp_Pnt(r * std::cos(angle), r * std::sin(angle), 0.9), Precision::Confusion());
          told_in += side > 0.0 && classifier.State() != TopAbs_OUT ? 1 : 0;
          told_out += side < 0.0 && classifier.State() != TopAbs_IN ? 1 : 0;
        }
      }
    }
    std::printf("%d arches: %d points outside told in, %d inside told out\n", arches, told_in, told_out);
    CHECK(told_in == 0);
    CHECK(told_out == 0);
  }
}

// z = -(x^2 + y^2) / 2 for x and y from -1 to 1.
TopoDS_Face dome() {
  const double               square[3] = {1.0, -1.0, 1.0}; // the poles of x^2 from -1 to 1
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < 3; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(i - 1.0, j - 1.0, -0.5 * (square[i] + square[j])));
    }
  }
  return BRepBuilderAPI_MakeFace(new Geom_BezierSurface(poles), Precision::Confusion()).Face();
}

// Lines, the same handed over as curves, or curves of kBend.
enum class By { line, straight_curve, bent_curve };

// Lines or curves so deep under the dome at their lowest place, past
// its top by up to 0.5 mm and in five directions. How many of them cross it once,
// how many of the deep ones never, and how many crossings are not the exact ones.
struct Crossed {
  int once = 0, never = 0, wrong = 0, all = 0;
};

Crossed crossed(IntCurvesFace_ShapeIntersector& face, const double depth, const By by) {
  Crossed      count;
  const double place = depth > 0.0 ? std::sqrt(depth / (by == By::bent_curve ? 0.5 - kBend : 0.5)) : 0.0;
  for (int turn = 0; turn < 5; ++turn) {
    const double angle = 0.1 + 0.3 * turn;
    const gp_Dir along(std::cos(angle), std::sin(angle), 0.0);
    for (int step = 0; step <= 20; ++step) {
      const double past = 0.025 * step;
      const gp_Pnt lowest(-past * std::sin(angle), past * std::cos(angle), -0.5 * past * past - depth);
      if (by == By::line) {
        face.Perform(gp_Lin(lowest, along), -kReach, kReach);
      } else if (by == By::straight_curve) {
        face.Perform(new GeomAdaptor_Curve(new Geom_Line(lowest, along), -kReach, kReach), -kReach, kReach);
      } else {
        const auto at = [&](const double t, const double height) {
          return lowest.Translated(gp_Vec(along) * t + gp_Vec(0.0, 0.0, height));
        };
        NCollection_Array1<gp_Pnt> poles(1, 3);
        poles.SetValue(1, at(-kShort, -kBend * kShort * kShort));
        poles.SetValue(2, at(0.5 * (kReach - kShort), kBend * kShort * kReach));
        poles.SetValue(3, at(kReach, -kBend * kReach * kReach));
        face.Perform(new GeomAdaptor_Curve(new Geom_BezierCurve(poles)), 0.0, 1.0);
      }
      ++count.all;
      const int found = face.NbPnt();
      count.once += found == 1 ? 1 : 0;
      count.never += found == 0 && depth > 0.0 ? 1 : 0;
      count.wrong += found > 2 || (found > 0 && depth <= 0.0) ? 1 : 0;
      if (found == 2 && depth > 0.0) {
        const double first = gp_Vec(lowest, face.Pnt(1)).Dot(gp_Vec(along)), last = gp_Vec(lowest, face.Pnt(2)).Dot(gp_Vec(along));
        const bool   right = std::abs(std::min(first, last) + place) < 1.0e-4 && std::abs(std::max(first, last) - place) < 1.0e-4 &&
                           face.Transition(1) != face.Transition(2);
        count.wrong += right ? 0 : 1;
      }
    }
  }
  return count;
}

void crosses_twice(const By by, const char* const name) {
  IntCurvesFace_ShapeIntersector face;
  face.Load(dome(), Precision::Confusion());
  Crossed sum;
  for (const double depth : {-0.001, -0.00001, 0.00001, 0.0001, 0.0003, 0.001, 0.002, 0.003, 0.005, 0.01, 0.03}) {
    const Crossed count = crossed(face, depth, by);
    std::printf("%s %g:%d,%d", sum.all == 0 ? name : "", depth, count.once, count.never);
    sum.once += count.once;
    sum.never += count.never;
    sum.wrong += count.wrong;
    sum.all += count.all;
  }
  std::printf(" of %d crossed once, never; %d wrong\n", sum.all, sum.wrong);
  CHECK(sum.once == 0);
  CHECK(sum.never == 0);
  CHECK(sum.wrong == 0);
}

void test_a_line_through_a_dome_crosses_it_twice() { crosses_twice(By::line, "lines"); }

void test_a_curve_through_a_dome_crosses_it_twice() {
  crosses_twice(By::straight_curve, "lines as curves");
  crosses_twice(By::bent_curve, "bent curves");
}

} // namespace

MITCAD_PORT_TEST("8287", test_points_a_hair_outside_an_arch_are_outside);
MITCAD_PORT_TEST("8287", test_a_line_through_a_dome_crosses_it_twice);
MITCAD_PORT_TEST("8287", test_a_curve_through_a_dome_crosses_it_twice);
