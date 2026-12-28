// SPDX-License-Identifier: MIT
// Boundary Surface leaving a plane at right angles along a curve in it
// (mitcad#6981, GitHub mitcad/Mitcad#1961): the half of a symmetric part,
// whose mirror image in the plane is to join it without a crease.
//
// Here: arcs over one chord of 60 mm in the planes y = 0, 10 and 60, each
// higher than the one before, so that the plain surface leaves y = 0 off
// square; the highest turns more than 150 degrees, whose spline as the kernel
// converts it has a knot that is not C2. Lofted with G1 and with G2 it leaves
// the plane along its normal at every station and still runs through every
// arc; a network with straight crossing lines square to the plane too. A loop
// of an arc in y = 0 and a half circle in z = 0 is filled square to y = 0.
// Refused in words: a curve off its plane, a crossing line that leaves the
// plane askew, curves that all lie in the plane.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/surface_fills.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kHalfChord = 30.0;
// The network's tolerance: the surface lies on its curves within it.
constexpr double kOnCurve = 1.0e-3;

// The plane y = `y`.
gp_Pln across_y(double y) { return gp_Pln(gp_Pnt(0, y, 0), gp_Dir(0, 1, 0)); }

// An arc in the plane y = `y` over the chord from x = 30 + dx to -30 + dx
// at z = 0, `height` high.
struct Arc {
  double y = 0.0;
  double height = 0.0;
  double dx = 0.0;

  double radius() const { return (kHalfChord * kHalfChord + height * height) / (2.0 * height); }
  double first() const { return std::atan2(radius() - height, kHalfChord); }
  double angle(double t) const { return first() + (kPi - 2.0 * first()) * t; }
  gp_Pnt at(double t) const {
    const double a = angle(t);
    return gp_Pnt(dx + radius() * std::cos(a), y, height - radius() + radius() * std::sin(a));
  }
  gp_Vec along(double t) const { return gp_Vec(-std::sin(angle(t)), 0.0, std::cos(angle(t))); }

  g::BoundaryCurve curve() const {
    g::PathCurve piece;
    piece.name = "c1";
    piece.curve.kind = g::ModelCurveKind::Conic;
    piece.curve.center = gp_Pnt(dx, y, height - radius());
    piece.curve.normal = gp_Dir(0, -1, 0);
    piece.curve.x_axis = gp_Dir(1, 0, 0);
    piece.curve.major = radius();
    piece.curve.minor = radius();
    piece.curve.first = first();
    piece.curve.last = kPi - first();
    g::BoundaryCurve made;
    made.curves = {piece};
    made.plane = across_y(y);
    return made;
  }
  // The arc's curve leaving `plane` at right angles.
  g::BoundaryCurve square(g::Continuity continuity, const gp_Pln& plane) const {
    g::BoundaryCurve made = curve();
    made.continuity = continuity;
    made.normal_to = plane;
    return made;
  }
};

const Arc kLow{0.0, 15.0, 0.0};
const Arc kMiddle{10.0, 20.0, 0.0};
const Arc kHigh{60.0, 25.0, 0.0};

g::BoundaryCurve line(gp_Pnt from, gp_Pnt to) {
  g::PathCurve piece;
  piece.name = "c2";
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = from;
  piece.curve.end = to;
  g::BoundaryCurve curve;
  curve.curves = {piece};
  curve.plane = gp_Pln(from, gp_Dir(0, 0, 1));
  return curve;
}

// How the sheet's face leaves the arc's plane at the arc's points from
// `from` to `to` of it: the most its slope across the arc is off the
// plane's normal (radians) and the largest part of the bending across along
// the normal, as a share of the slope; the most its normal is off square.
struct Leaving {
  double lean = 0.0;
  double pace = 0.0;
  double normal_lean = 0.0;
};

Leaving leaving(const g::Shape& sheet, const Arc& arc, double from = 0.0, double to = 1.0) {
  Leaving worst;
  const gp_Vec normal(0, 1, 0);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(sheet.face(0)));
  ShapeAnalysis_Surface projection(surface);
  constexpr int kStations = 40;
  for (int i = 0; i <= kStations; ++i) {
    const double t = from + (to - from) * i / kStations;
    const gp_Pnt2d uv = projection.ValueOfUV(arc.at(t), 1.0e-7);
    gp_Pnt p;
    gp_Vec du, dv, duu, dvv, duv;
    surface->D2(uv.X(), uv.Y(), p, du, dv, duu, dvv, duv);
    // Of the two derivatives, the one that does not run along the arc.
    const gp_Vec along = arc.along(t);
    const bool u_across = du.Normalized().Crossed(along).Magnitude() > dv.Normalized().Crossed(along).Magnitude();
    const gp_Vec slope = u_across ? du : dv;
    const gp_Vec bend = u_across ? duu : dvv;
    worst.lean = std::max(worst.lean, std::atan2(slope.Crossed(normal).Magnitude(), std::abs(slope.Dot(normal))));
    worst.pace = std::max(worst.pace, std::abs(bend.Dot(normal)) / slope.Magnitude());
    worst.normal_lean =
        std::max(worst.normal_lean, std::asin(std::min(1.0, std::abs(du.Crossed(dv).Normalized().Dot(normal)))));
  }
  return worst;
}

// The farthest of points along the arcs from the sheet.
double off(const g::Shape& sheet, const std::vector<Arc>& arcs) {
  double worst = 0.0;
  for (const Arc& arc : arcs) {
    for (int i = 0; i <= 12; ++i) {
      BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(arc.at(i / 12.0)).Vertex(), sheet.occt());
      worst = std::max(worst, measure.IsDone() ? measure.Value() : 1.0e9);
    }
  }
  return worst;
}

template <typename Run> void refused(const char* what, const std::string& words, Run&& run) {
  try {
    run();
    std::fprintf(stderr, "%s: no error, expected \"%s\"\n", what, words.c_str());
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string message = error.what();
    std::printf("%s: %s\n", what, message.c_str());
    CHECK(message.find(words) != std::string::npos);
  }
}

void test_a_loft_leaves_the_plane_square_at_every_station() {
  const std::vector<Arc> arcs{kLow, kMiddle, kHigh};
  const g::ShapePtr plain = g::boundary_network("F4", {kLow.curve(), kMiddle.curve(), kHigh.curve()}, {});
  const Leaving before = leaving(*plain, kLow);
  std::printf("without continuity: %g rad off the plane's normal\n", before.lean);
  CHECK(before.lean > 0.05);
  for (const g::Continuity continuity : {g::Continuity::G1, g::Continuity::G2}) {
    const g::ShapePtr sheet =
        g::boundary_network("F4", {kLow.square(continuity, across_y(0)), kMiddle.curve(), kHigh.curve()}, {});
    CHECK(sheet->face_count() == 1);
    CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
    const Leaving after = leaving(*sheet, kLow);
    const double gap = off(*sheet, arcs);
    std::printf("G%d: %g rad off the plane's normal, bending along it %g of the slope, %g mm off the arcs\n",
                continuity == g::Continuity::G1 ? 1 : 2, after.lean, after.pace, gap);
    CHECK(after.lean <= g::kTangentTolerance);
    CHECK(gap <= kOnCurve);
    if (continuity == g::Continuity::G2) {
      CHECK(after.pace <= 1.0e-3);
    }
  }
}

void test_a_network_with_crossing_lines_leaves_the_plane_square() {
  const std::vector<g::BoundaryCurve> crossing{line(gp_Pnt(30, 0, 0), gp_Pnt(30, 60, 0)),
                                               line(gp_Pnt(-30, 0, 0), gp_Pnt(-30, 60, 0))};
  for (const g::Continuity continuity : {g::Continuity::G1, g::Continuity::G2}) {
    const g::ShapePtr sheet =
        g::boundary_network("F4", {kLow.square(continuity, across_y(0)), kHigh.curve()}, crossing);
    CHECK(sheet->face_count() == 1);
    CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
    CHECK(leaving(*sheet, kLow).lean <= g::kTangentTolerance);
    CHECK(off(*sheet, {kLow, kHigh}) <= kOnCurve);
  }
}

// A loop of the arc in y = 0 and the half circle in z = 0 between its ends.
std::vector<g::BoundaryCurve> dome(std::optional<g::Continuity> square) {
  g::PathCurve rim;
  rim.name = "c3";
  rim.curve.kind = g::ModelCurveKind::Conic;
  rim.curve.center = gp_Pnt(0, 0, 0);
  rim.curve.normal = gp_Dir(0, 0, -1);
  rim.curve.x_axis = gp_Dir(-1, 0, 0);
  rim.curve.major = kHalfChord;
  rim.curve.minor = kHalfChord;
  rim.curve.first = 0.0;
  rim.curve.last = kPi;
  g::BoundaryCurve edge;
  edge.curves = {rim};
  edge.plane = gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  return {square ? kLow.square(*square, across_y(0)) : kLow.curve(), edge};
}

void test_a_loop_leaves_the_plane_square_along_its_curve_in_it() {
  const Leaving before = leaving(*g::boundary_fill("F6", dome(std::nullopt)), kLow, 0.2, 0.8);
  std::printf("the plain fill: %g rad off square to the plane\n", before.normal_lean);
  CHECK(before.normal_lean > 0.1);
  for (const g::Continuity continuity : {g::Continuity::G1, g::Continuity::G2}) {
    const g::ShapePtr sheet = g::boundary_fill("F6", dome(continuity));
    CHECK(sheet->face_count() == 1);
    CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
    const Leaving after = leaving(*sheet, kLow, 0.2, 0.8);
    std::printf("the fill square to the plane: %g rad off\n", after.normal_lean);
    CHECK(after.normal_lean <= 0.02);
    CHECK(off(*sheet, {kLow}) <= 1.0e-2);
  }
}

void test_what_cannot_leave_the_plane_square_is_refused() {
  refused("a curve off its plane", "does not lie in the plane", [] {
    g::boundary_network("F4", {kLow.square(g::Continuity::G1, across_y(5)), kHigh.curve()}, {});
  });
  refused("a loop's curve off its plane", "does not lie in the plane", [] {
    std::vector<g::BoundaryCurve> loop = dome(g::Continuity::G1);
    loop.front().normal_to = across_y(5);
    g::boundary_fill("F6", loop);
  });
  // The crossing lines run 10 mm aside on their way: off the plane's normal.
  const Arc aside{60.0, 25.0, 10.0};
  refused("a crossing line askew", "does not leave a plane", [&aside] {
    g::boundary_network("F4", {kLow.square(g::Continuity::G1, across_y(0)), aside.curve()},
                        {line(gp_Pnt(30, 0, 0), gp_Pnt(40, 60, 0)), line(gp_Pnt(-30, 0, 0), gp_Pnt(-20, 60, 0))});
  });
  const Arc flat{0.0, 25.0, 100.0};
  refused("a surface in the plane", "leave a plane at right angles", [&flat] {
    g::boundary_network("F4", {kLow.square(g::Continuity::G1, across_y(0)), flat.curve()}, {});
  });
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(boundary_normal_plane) {
  test::guarded("test_a_loft_leaves_the_plane_square_at_every_station",
                test::test_a_loft_leaves_the_plane_square_at_every_station);
  test::guarded("test_a_network_with_crossing_lines_leaves_the_plane_square",
                test::test_a_network_with_crossing_lines_leaves_the_plane_square);
  test::guarded("test_a_loop_leaves_the_plane_square_along_its_curve_in_it",
                test::test_a_loop_leaves_the_plane_square_along_its_curve_in_it);
  test::guarded("test_what_cannot_leave_the_plane_square_is_refused",
                test::test_what_cannot_leave_the_plane_square_is_refused);
  if (test::failures == 0) {
    std::puts("test_boundary_normal_plane: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
