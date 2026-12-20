// SPDX-License-Identifier: MIT
// Port patch 5580: a stripe consumed between its neighbours is cut where its
// two corner curves cross when their points there agree within the curves'
// own tolerances (mitcad#5580, the reported pinion of mitcad#5452, its
// second end face rounded with 1 mm).
//
// The gear of geometry.port.5452 (module 1.5, 34 teeth, 20 degrees, no
// backlash, 10 wide, its outline as MitCad's gear makes it), turned 0.49818
// degrees (a tip centred at 138.1452 degrees, as the reported design's
// sketch sees it); a sector of 158.8 degrees outside radius 14 cut away
// through the teeth and a bore of radius 5 (the sketch's region and circle,
// through the whole width), the two inner corners where the sector's sides
// meet the radius 14 arc rounded with 10: the reported pinion. Each end
// face has 119 edges. Every edge of its start face (z = 0) is rounded with 1
// as MitCad rounds (contours stopped at turns, carried across notches, the
// lab's mitcadblend), then every edge of the other end face (z = 10) of
// that result; and the other end face alone on the pinion.
//
// The tips (about 1.1 wide) are narrower than twice the radius: each tip's
// rounding is consumed between its flanks' roundings (ChFi3d_ConsumeStripes,
// mitcad#3939), cut where its two corner curves cross. On the other end face
// one tip's corner curve on one side was approximated to 3.2e-3 and its
// point at the crossing lay 1.8e-3 from the other's, refused against
// 10 * tol3d: the tip was not cut, its contact on the end face kept a
// reversed range, and the check of stripes crossing each other raised for
// it, so the whole rounding failed (in 4 s; in the application the
// rounding before port patch 5452 reached the kernel's 300 s limit first).
// The start face (both corner curves exact) was rounded. With the patch
// both are, valid, each end face's rounding taking the same volume (the
// OCCT lab: 13441.9515, 13386.6266 and 13331.3003).

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <functional>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

// The gear, as geometry.port.5452 builds it.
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

// The edges rounded with `radius` as MitCad rounds them (dressup.cpp,
// round_edges; the lab's mitcadblend): contours stopped where their edges
// turn, an edge added only when no contour holds it yet, the contours
// carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double radius) {
  BRepFilletAPI_MakeFillet maker(body);
  maker.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(radius, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  return port::built(maker, "fillet");
}

// The reported pinion (the OCCT lab's case 5580-cut-gear-second-end-face-
// rounding, by the same steps): the gear turned (trotate: a location), the
// sketch's region (the arc of radius 14 from p19 to p20 through -90 degrees
// and the lines p19-p15-p22-p24-p18-p20) and the bore cut away through the
// whole width, the cut's two inner corners rounded with 10.
TopoDS_Shape pinion() {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)),
                   (138.14523674445946 - 13.0 * 360.0 / kTeeth) * test::kPi / 180.0);
  const TopoDS_Shape turned = gear().Moved(TopLoc_Location(turn));
  const P2           p19    = {-12.492327403517717, -6.319949053854812};
  const P2           p20    = {13.932685072684958, 1.3712354522042292};
  const P2           p15    = {-29.746025959456876, -14.950167346141859};
  const P2           p22    = {-11.158510168035992, -32.978166403464115};
  const P2           p24    = {18.823948486309348, -28.792303669253567};
  const P2           p18    = {40.21790974966048, 4.400453127270591};
  BRepBuilderAPI_MakeWire region;
  region.Add(arc_edge(14.0, std::atan2(p19[1], p19[0]) + 2.0 * test::kPi, std::atan2(p20[1], p20[0]) + 2.0 * test::kPi));
  const std::vector<P2> chain = {p19, p15, p22, p24, p18, p20};
  for (std::size_t i = 0; i + 1 < chain.size(); ++i) {
    const TopoDS_Vertex a = BRepBuilderAPI_MakeVertex(gp_Pnt(chain[i][0], chain[i][1], 0.0)).Vertex();
    const TopoDS_Vertex b = BRepBuilderAPI_MakeVertex(gp_Pnt(chain[i + 1][0], chain[i + 1][1], 0.0)).Vertex();
    region.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  }
  CHECK(region.IsDone());
  BRepBuilderAPI_MakeFace region_face(region.Wire());
  CHECK(region_face.IsDone());
  gp_Trsf down;
  down.SetTranslation(gp_Vec(0.0, 0.0, -1.0));
  const TopoDS_Shape cutter =
      BRepPrimAPI_MakePrism(region_face.Face().Moved(TopLoc_Location(down)), gp_Vec(0.0, 0.0, kWidth + 2.0)).Shape();
  const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(5.0, kWidth + 2.0).Shape().Moved(TopLoc_Location(down));
  const TopoDS_Shape cut  = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(turned, cutter).Shape(), bore).Shape();
  CHECK(port::valid(cut));
  // The cut's two inner corners (vertical edges at p19 and p20).
  const std::vector<TopoDS_Edge> corners = port::edges_where(cut, [&](const gp_Pnt& p) {
    return std::abs(p.Z() - 0.5 * kWidth) < 1.0e-6
           && (std::hypot(p.X() - p19[0], p.Y() - p19[1]) < 1.0e-4 || std::hypot(p.X() - p20[0], p.Y() - p20[1]) < 1.0e-4);
  });
  CHECK(corners.size() == 2);
  return rounded_as_mitcad(cut, corners, 10.0);
}

std::vector<TopoDS_Edge> end_face_edges(const TopoDS_Shape& body, double z) {
  return port::edges_where(body, [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1.0e-6; });
}

TopoDS_Shape timed_rounding(const TopoDS_Shape& body, double z, const char* what) {
  const std::vector<TopoDS_Edge> edges = end_face_edges(body, z);
  CHECK(edges.size() == 119);
  const auto         start   = std::chrono::steady_clock::now();
  const TopoDS_Shape result  = rounded_as_mitcad(body, edges, kRadius);
  const double       seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s rounded in %.2f s\n", what, seconds);
  CHECK(mitcad::test_time::within(seconds, 60.0, what));
  return result;
}

void test_cut_gear_second_end_face_rounding() {
  const TopoDS_Shape body = pinion();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 121);
  const double plain = port::volume_of(body);
  CHECK_NEAR_TOL(plain, 13441.9515, 1.0e-5);

  // The start face, then the other end face of that result.
  const TopoDS_Shape first = timed_rounding(body, 0.0, "the pinion's start face");
  CHECK(!first.IsNull());
  if (first.IsNull()) {
    return;
  }
  CHECK(port::valid(first));
  CHECK(port::count_of(first, TopAbs_FACE) == 240);
  const double after_first = port::volume_of(first);
  CHECK_NEAR_TOL(after_first, 13386.6266, 1.0e-5);
  const TopoDS_Shape second = timed_rounding(first, kWidth, "the other end face after the start face");
  CHECK(!second.IsNull());
  if (!second.IsNull()) {
    CHECK(port::valid(second));
    CHECK(port::count_of(second, TopAbs_FACE) == 359);
    const double after_second = port::volume_of(second);
    CHECK_NEAR_TOL(after_second, 13331.3003, 1.0e-5);
    // (The same volume taken away from each end: the cut runs through the
    // whole width.)
    CHECK_NEAR_TOL(after_first - after_second, plain - after_first, 1.0e-3);
  }

  // The other end face alone: the start face's mirror image.
  const TopoDS_Shape alone = timed_rounding(body, kWidth, "the other end face alone");
  CHECK(!alone.IsNull());
  if (!alone.IsNull()) {
    CHECK(port::valid(alone));
    CHECK(port::count_of(alone, TopAbs_FACE) == 240);
    CHECK_NEAR_TOL(port::volume_of(alone), after_first, 1.0e-5);
  }
}

} // namespace

MITCAD_PORT_TEST("5580", test_cut_gear_second_end_face_rounding);
