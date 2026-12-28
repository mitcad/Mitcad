// SPDX-License-Identifier: MIT
// Port patch 5452: a walk's contact that may go on onto a tangent face
// looks for the edge it lies on before it asks whether the faces of that
// edge are tangent (mitcad#5452, a reported pinion whose end face, picked
// whole, was rounded with 1 mm).
//
// The gear: module 1.5, 34 teeth, pressure angle 20 degrees, no backlash,
// 10 wide, no bore, its outline as MitCad's gear makes it
// (core/model-leaves/src/features/gear_profile.rs): per tooth the root rounding
// the generating rack's tip cuts, the involute flank (cubic B-splines
// through the curves within 1e-7, C1 Hermite pieces), the tip arc, the
// other flank and rounding, and the root arc. Every edge of its end face
// (204: 34 tips and 170 edges of 34 chains from tip to tip) is rounded with
// 1 as MitCad rounds (contours stopped at turns, carried across notches,
// the lab's mitcadblend): 68 stripes. The tip land (about 1.1) is narrower
// than twice the radius, so the rounds of a tooth's two flanks meet across
// its tip.
//
// Without the patch two searches of PerformSetOfSurfOnElSpine (a contact
// going on across a tangent edge or a seam of its face) asked, for every
// edge of the end face, whether its faces are tangent before whether the
// contact lies on it at all: three quarters of the build went there, each
// question projecting the edge onto the plane of the end face again. The
// build took 35 to 57 s in the OCCT lab; with the patch 12 to 18 s, the
// same result. Checks: the build is done within 60 s (times
// MITCAD_TEST_TIME_SCALE; 35 s on the check machine under a full check's
// load, where the build without the patch takes about three times as
// long), valid, with a face for each rounded edge (410 faces), and the
// exact volume, 20199.8183, within 0.88.
//
// The exact volume: a point of the end face at the distance D < 1 from the
// outline loses the height 1 - sqrt(1 - (1 - D)^2) to the rounding.
// Integrated along the outline over the normals' feet up to the medial axis
// (half a tooth, times 68; steps halved: the same within 0.0002), the tips
// lose 6.123, the flanks 38.332, the root roundings 20.533 and the root arcs
// 1.293: 66.281 off the gear's 20266.0993. The kernel's rounding lies about
// it by some 1e-5 of the volume with the edges' order and the build of OCCT,
// as in port test 5380: 20199.8147 in the OCCT lab, 20200.0233 in a check.
// The limit is half of what one chain from tip to tip loses
// ((38.332 + 20.533 + 1.293) / 34 = 1.77), so that one chain left sharp
// fails.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <functional>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using P2 = std::array<double, 2>;

constexpr double kModule    = 1.5;
constexpr double kTeeth     = 34.0;
constexpr double kWidth     = 10.0;
constexpr double kRadius    = 1.0;
constexpr double kTolerance = 1.0e-7;

double involute(double a) { return std::tan(a) - a; }

// A cubic B-spline through f on [a, b] within kTolerance: C1 Hermite pieces
// (double interior knots), split until each is within the tolerance at its
// quarter points (gear_profile.rs, fit).
struct Spline {
  std::vector<double> knots;
  std::vector<int>    multiplicities;
  std::vector<P2>     poles;
};

Spline fit(const std::function<P2(double)>& f, double a, double b) {
  const auto   at = [&](double s) { return f(a + (b - a) * s); };
  const double h  = 1.0e-5;
  const auto   tangent = [&](double s) -> P2 {
    const auto one_sided = [&](const P2& p, const P2& q, const P2& w, double sign) -> P2 {
      return {sign * (-3.0 * p[0] + 4.0 * q[0] - w[0]) / (2.0 * h), sign * (-3.0 * p[1] + 4.0 * q[1] - w[1]) / (2.0 * h)};
    };
    if (s < h) {
      return one_sided(at(s), at(s + h), at(s + 2.0 * h), 1.0);
    }
    if (s > 1.0 - h) {
      return one_sided(at(s), at(s - h), at(s - 2.0 * h), -1.0);
    }
    const P2 p = at(s + h);
    const P2 q = at(s - h);
    return {(p[0] - q[0]) / (2.0 * h), (p[1] - q[1]) / (2.0 * h)};
  };
  const auto bezier = [&](double s0, double s1) -> std::array<P2, 4> {
    const P2     p0 = at(s0), p3 = at(s1);
    const P2     d0 = tangent(s0), d1 = tangent(s1);
    const double third = (s1 - s0) / 3.0;
    return {p0, P2{p0[0] + d0[0] * third, p0[1] + d0[1] * third}, P2{p3[0] - d1[0] * third, p3[1] - d1[1] * third}, p3};
  };
  const auto value = [](const std::array<P2, 4>& c, double t) -> P2 {
    const double u    = 1.0 - t;
    const double w[4] = {u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t};
    return {w[0] * c[0][0] + w[1] * c[1][0] + w[2] * c[2][0] + w[3] * c[3][0],
            w[0] * c[0][1] + w[1] * c[1][1] + w[2] * c[2][1] + w[3] * c[3][1]};
  };
  std::vector<double> knots = {0.0, 0.5, 1.0};
  for (int pass = 0; pass < 16; ++pass) {
    std::vector<double> refined = {knots.front()};
    bool                split   = false;
    for (std::size_t k = 0; k + 1 < knots.size(); ++k) {
      const double s0 = knots[k], s1 = knots[k + 1];
      const auto   c  = bezier(s0, s1);
      double       error = 0.0;
      for (const double t : {0.25, 0.5, 0.75}) {
        const P2 p = value(c, t);
        const P2 q = at(s0 + (s1 - s0) * t);
        error      = std::max(error, std::hypot(p[0] - q[0], p[1] - q[1]));
      }
      if (error > kTolerance) {
        refined.push_back(0.5 * (s0 + s1));
        split = true;
      }
      refined.push_back(s1);
    }
    knots = refined;
    if (!split) {
      break;
    }
  }
  Spline spline;
  spline.knots = knots;
  spline.multiplicities.assign(knots.size(), 2);
  spline.multiplicities.front() = 4;
  spline.multiplicities.back()  = 4;
  for (std::size_t k = 0; k + 1 < knots.size(); ++k) {
    const auto c = bezier(knots[k], knots[k + 1]);
    if (k == 0) {
      spline.poles.push_back(c[0]);
    }
    spline.poles.push_back(c[1]);
    spline.poles.push_back(c[2]);
  }
  spline.poles.push_back(at(1.0));
  return spline;
}

P2 rotated(const P2& p, double angle) {
  const double s = std::sin(angle), c = std::cos(angle);
  return {p[0] * c - p[1] * s, p[0] * s + p[1] * c};
}

// The spline turned by `angle` about the axis, mirrored in the x axis first
// when `mirror`, as an edge in the plane z = 0.
TopoDS_Edge spline_edge(const Spline& spline, double angle, bool mirror) {
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(spline.poles.size()));
  for (std::size_t i = 0; i < spline.poles.size(); ++i) {
    const P2 p = rotated(mirror ? P2{spline.poles[i][0], -spline.poles[i][1]} : spline.poles[i], angle);
    poles.SetValue(static_cast<int>(i) + 1, gp_Pnt(p[0], p[1], 0.0));
  }
  NCollection_Array1<double> knots(1, static_cast<int>(spline.knots.size()));
  NCollection_Array1<int>    multiplicities(1, static_cast<int>(spline.knots.size()));
  for (std::size_t i = 0; i < spline.knots.size(); ++i) {
    knots.SetValue(static_cast<int>(i) + 1, spline.knots[i]);
    multiplicities.SetValue(static_cast<int>(i) + 1, spline.multiplicities[i]);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, 3);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

TopoDS_Edge arc_edge(double radius, double from, double to) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), radius);
  return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

// The gear's body (gear_profile.rs, external_half and external_outline),
// the outline's face extruded as the OCCT lab's case makes it (mkplane,
// prism).
TopoDS_Shape gear() {
  const double alpha     = 20.0 * test::kPi / 180.0;
  const double r         = kModule * kTeeth / 2.0;
  const double base      = r * std::cos(alpha);
  const double tip       = r + kModule;
  const double root      = r - 1.25 * kModule;
  const double pitch     = test::kPi * kModule;
  const double thickness = pitch / 2.0;
  const double half      = thickness / (2.0 * r);
  const double sin_a = std::sin(alpha), cos_a = std::cos(alpha);
  // The generating rack's tip rounding.
  const double u0      = pitch / 4.0;
  const double largest = ((pitch / 2.0 - u0) * cos_a - 1.25 * kModule * sin_a) / (1.0 - sin_a);
  const double fillet  = std::min(0.38 * kModule, largest);
  const double wc      = -1.25 * kModule + fillet;
  const double uc      = u0 + (fillet - wc * sin_a) / cos_a;
  const double start   = -uc / r;
  const double end     = -(uc - wc / std::tan(alpha)) / r;
  const auto   envelope = [&](double phi) -> P2 {
    const double dx = -r * phi - uc, dy = -wc;
    const double length = std::hypot(dx, dy);
    const double qx = uc - fillet * dx / length, qy = wc - fillet * dy / length;
    const double x = qx + r * phi, y = r + qy;
    const double s = std::sin(phi), c = std::cos(phi);
    return {x * s + y * c, -(x * c - y * s)};
  };
  const auto involute_point = [&](double t) -> P2 {
    const double radius = base * std::sqrt(1.0 + t * t);
    const double h      = half + involute(alpha) - (t - std::atan(t));
    return {radius * std::cos(h), -radius * std::sin(h)};
  };
  const auto roll = [&](double radius) { return std::sqrt(std::max((radius / base) * (radius / base) - 1.0, 0.0)); };
  const P2     joint      = envelope(end);
  const double form       = std::hypot(joint[0], joint[1]);
  const double tip_angle  = half + involute(alpha) - involute(std::acos(std::min(base / tip, 1.0)));
  const double root_angle = -start;
  const Spline rounding   = fit(envelope, start, end);
  const Spline flank      = fit(involute_point, roll(form), roll(tip));
  const double step       = 2.0 * test::kPi / kTeeth;
  BRepBuilderAPI_MakeWire outline;
  for (int i = 0; i < static_cast<int>(kTeeth); ++i) {
    const double c = step * i;
    outline.Add(spline_edge(rounding, c, false));
    outline.Add(spline_edge(flank, c, false));
    outline.Add(arc_edge(tip, c - tip_angle, c + tip_angle));
    outline.Add(spline_edge(flank, c, true));
    outline.Add(spline_edge(rounding, c, true));
    outline.Add(arc_edge(root, c + root_angle, c + step - root_angle));
  }
  CHECK(outline.IsDone());
  BRepBuilderAPI_MakeFace face(outline.Wire());
  CHECK(face.IsDone());
  return BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0.0, 0.0, kWidth)).Shape();
}

// The edges rounded with kRadius as MitCad rounds them (dressup.cpp,
// round_edges; the lab's mitcadblend): contours stopped where their edges
// turn, an edge added only when no contour holds it yet, the contours
// carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, int& contours) {
  BRepFilletAPI_MakeFillet maker(body);
  maker.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(kRadius, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  contours = maker.NbContours();
  return port::built(maker, "fillet");
}

void test_gear_end_face_rounding() {
  const TopoDS_Shape body = gear();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 206);
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - kWidth) < 1.0e-6; });
  CHECK(edges.size() == 204);
  int                contours = 0;
  const auto         start   = std::chrono::steady_clock::now();
  const TopoDS_Shape result  = rounded_as_mitcad(body, edges, contours);
  const double       seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("the gear's end face rounded in %.2f s, %d contours\n", seconds, contours);
  // 34 tips and 34 chains from tip to tip (flank, root rounding, root arc,
  // root rounding, flank).
  CHECK(contours == 68);
  CHECK(!result.IsNull());
  CHECK(mitcad::test_time::within(seconds, 60.0,"the rounding of the gear's end face"));
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 410);
  // (The exact volume within half of what one chain loses, see the head.)
  constexpr double kExact = 20199.8183;
  CHECK_NEAR_TOL(port::volume_of(result), kExact, 0.88 / kExact);
}

} // namespace

MITCAD_PORT_TEST("5452", test_gear_end_face_rounding);
