// SPDX-License-Identifier: MIT
// Knurls (mitcad#4614): DIN 82 / ISO 13444 knurled bands built at once on a
// rod's cylindrical side.
// - Straight (RAA) and diagonal left and right (RBL, RBR) knurls of pitch
//   1.0 on a 20 mm rod 30 mm long: one valid solid each, the rod not
//   changed, the volume the developed profile's (every section across the
//   axis is the same profile turned: the material's section is N flats on
//   the cylinder and 2 N flanks whose radius grows linearly about the axis),
//   no slivers (no face under 1e-6 mm2, no edge under 1e-4 mm).
// - Crossed knurls with raised (RGE) and sunken (RGV) points on a band of
//   whole periods of their crossings: the volume the developed profile's,
//   integrated over one period of the crossings, and the two together the
//   right-hand and the left-hand diagonal knurls' (min(a, b)^2 + max(a,
//   b)^2 = a^2 + b^2 under every point of the face); valid, no slivers.
// - The crossed knurl of pitch 1.0 on the whole 20 x 30 mm rod (its time
//   printed, against a modelled M20 thread of the same length): the
//   knurled body built at once (mitcad#4950), the rod's ends with the
//   knurl's rims, keeping their names.
// - A rod on a wider collar: the knurl over its whole side ends on the
//   collar's top (mitcad#4950); valid, the band's volume.
// - A band not the face's full length (10 mm, 5 mm from the high end): the
//   grooves end in walls named knurl_end_low and knurl_end_high, the
//   volume the band's alone.
// - A small (6 mm, pitch 0.5, crossed raised) and a large (40 mm, pitch
//   1.2, straight and crossed sunken) diameter.
// - Refusals in words: a hole's wall, a flat face, grooves too deep for
//   their spacing.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/knurl.hpp"
#include "mitcad/geometry/naming.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kKnurlTestPi = 3.14159265358979323846;
constexpr double kThirty = kKnurlTestPi / 6.0;

// A rod of `diameter` standing on XY, `length` long, its side R:side(c1),
// its ends R:cap0 and R:cap1; with a bore of `bore` diameter along its
// axis (0: none), named R:bore.
g::ShapePtr rod(double diameter, double length, double bore = 0.0) {
  TopoDS_Shape body =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), diameter / 2.0, length).Shape();
  if (bore > 0.0) {
    body = BRepAlgoAPI_Cut(
               body, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), bore / 2.0, length).Shape())
               .Shape();
  }
  std::vector<g::Shape::NamedFace> names;
  int caps = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name;
    if (surface.GetType() == GeomAbs_Cylinder) {
      name = surface.Cylinder().Radius() > diameter / 2.0 - 1e-9 ? "R:side(c1)" : "R:bore";
    } else {
      name = "R:cap" + std::to_string(caps++);
    }
    names.push_back({f.Current(), {name}});
  }
  return std::make_shared<g::Shape>(body, names);
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The teeth and depth the model gives a face of `diameter` at `pitch`
// (core/model/src/features/knurl.rs): the grooves that close round the
// face at the pitch measured across them, 0.45 of that pitch deep.
struct Size {
  int teeth = 0;
  double depth = 0.0;
};

Size size_of(double diameter, double pitch, double angle) {
  const double around = kKnurlTestPi * diameter * std::cos(angle);
  Size size;
  size.teeth = static_cast<int>(std::lround(around / pitch));
  size.depth = 0.45 * around / size.teeth;
  return size;
}

g::KnurlSpec spec_of(g::KnurlForm form, double diameter, double pitch) {
  g::KnurlSpec spec;
  spec.feature = "K";
  spec.form = form;
  spec.angle = form == g::KnurlForm::Straight ? 0.0 : kThirty;
  const Size size = size_of(diameter, pitch, spec.angle);
  spec.faces.push_back({"R:side(c1)", size.teeth, size.depth});
  return spec;
}

// The material's section across the axis under a straight or diagonal
// knurl (mm2): per groove spacing (2 alpha about the axis) a flat of
// 2 (alpha - a) on the cylinder and two flanks from the root R - h to R
// over a each, the radius linear about the axis.
double profile_area(double radius, const Size& size, double angle) {
  const double alpha = kKnurlTestPi / size.teeth;
  const double h = size.depth;
  const double a = h / (radius * std::cos(angle));
  const double flanks = (a / (3.0 * h)) * (std::pow(radius, 3) - std::pow(radius - h, 3));
  return size.teeth * (radius * radius * (alpha - a) + flanks);
}

// The mean section of a crossed knurl over one period of its crossings
// along the axis (mm2), integrated over the developed face: the depth under
// each point the larger (raised points) or the smaller (sunken points) of
// the two sets' V's.
double crossed_area(double radius, const Size& size, bool raised) {
  const double alpha = kKnurlTestPi / size.teeth;
  const double h = size.depth;
  const double a = h / (radius * std::cos(kThirty));
  const double tau = std::tan(kThirty) / radius;
  const double period = alpha / tau;
  const auto depth = [&](double psi) {
    const double off = std::abs(psi - 2.0 * alpha * std::round(psi / (2.0 * alpha)));
    return off < a ? h * (1.0 - off / a) : 0.0;
  };
  constexpr int kSteps = 2000;
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double theta = 2.0 * alpha * (i + 0.5) / kSteps;
    for (int j = 0; j < kSteps; ++j) {
      const double z = period * (j + 0.5) / kSteps;
      const double da = depth(theta - tau * z);
      const double db = depth(theta + tau * z);
      const double f = radius - (raised ? std::max(da, db) : std::min(da, db));
      sum += f * f / 2.0;
    }
  }
  // Per spacing and period, times the spacings round the axis.
  return size.teeth * sum * (2.0 * alpha / kSteps) * (1.0 / kSteps);
}

// One valid solid, no face under 1e-6 mm2 and no edge under 1e-4 mm.
void check_result(const g::Shape& shape, const char* what) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  if (solids != 1 || !BRepCheck_Analyzer(shape.occt()).IsValid()) {
    std::fprintf(stderr, "%s: %d solids, valid %d\n", what, solids,
                 static_cast<int>(BRepCheck_Analyzer(shape.occt()).IsValid()));
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(shape.occt()).IsValid());
  int small_faces = 0;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    if (props.Mass() < 1.0e-6) {
      ++small_faces;
    }
  }
  int short_edges = 0;
  for (TopExp_Explorer e(shape.occt(), TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    if (GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)) < 1.0e-4) {
      ++short_edges;
    }
  }
  if (small_faces != 0 || short_edges != 0) {
    std::fprintf(stderr, "%s: %d slivers, %d short edges\n", what, small_faces, short_edges);
  }
  CHECK(small_faces == 0);
  CHECK(short_edges == 0);
}

bool has_name_starting(const g::Shape& shape, const std::string& start) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (name.compare(0, start.size(), start) == 0) {
        return true;
      }
    }
  }
  return false;
}

void test_straight_and_diagonal() {
  const double d = 20.0;
  const double length = 30.0;
  const g::ShapePtr body = rod(d, length);
  const double before = volume(body->occt());
  const int faces = body->face_count();
  double diagonal = 0.0;
  for (const g::KnurlForm form : {g::KnurlForm::Straight, g::KnurlForm::DiagonalLeft, g::KnurlForm::DiagonalRight}) {
    const g::KnurlSpec spec = spec_of(form, d, 1.0);
    const g::Knurled knurled = g::knurl(*body, spec);
    check_result(*knurled.body, "straight or diagonal");
    const Size size{spec.faces.front().teeth, spec.faces.front().depth};
    const double expected = before - length * (kKnurlTestPi * 100.0 - profile_area(d / 2.0, size, spec.angle));
    CHECK_NEAR_TOL(volume(knurled.body->occt()), expected, 1e-6);
    CHECK(has_name_starting(*knurled.body, g::face_name("K", "knurl", "R:side(c1)") + "#"));
    // The band alone: the ring between its core and the knurl.
    CHECK(volume(knurled.band->occt()) > 0.0);
    if (form != g::KnurlForm::Straight) {
      // Both hands remove the same.
      if (diagonal == 0.0) {
        diagonal = volume(knurled.body->occt());
      } else {
        CHECK_NEAR_TOL(volume(knurled.body->occt()), diagonal, 1e-7);
      }
    }
  }
  // The rod as it was.
  CHECK_NEAR(volume(body->occt()), before);
  CHECK(body->face_count() == faces);
}

void test_crossed() {
  const double d = 20.0;
  const Size size = size_of(d, 1.0, kThirty);
  const double tau = std::tan(kThirty) / (d / 2.0);
  // Ten whole periods of the crossings along the axis.
  const double length = 10.0 * (kKnurlTestPi / size.teeth) / tau;
  const g::ShapePtr body = rod(d, length);
  const double before = volume(body->occt());
  double sum = 0.0;
  for (const bool raised : {true, false}) {
    const g::KnurlSpec spec =
        spec_of(raised ? g::KnurlForm::CrossedRaised : g::KnurlForm::CrossedSunken, d, 1.0);
    const g::Knurled knurled = g::knurl(*body, spec);
    check_result(*knurled.body, raised ? "crossed raised" : "crossed sunken");
    const double removed = before - volume(knurled.body->occt());
    const double expected = length * (kKnurlTestPi * 100.0 - crossed_area(d / 2.0, size, raised));
    CHECK_NEAR_TOL(removed, expected, 2e-4);
    sum += volume(knurled.body->occt());
  }
  double hands = 0.0;
  for (const g::KnurlForm form : {g::KnurlForm::DiagonalLeft, g::KnurlForm::DiagonalRight}) {
    hands += volume(g::knurl(*body, spec_of(form, d, 1.0)).body->occt());
  }
  CHECK_NEAR_TOL(sum, hands, 1e-7);
}

void test_crossed_whole_rod() {
  const g::ShapePtr body = rod(20.0, 30.0);
  const auto start = std::chrono::steady_clock::now();
  const g::Knurled knurled = g::knurl(*body, spec_of(g::KnurlForm::CrossedRaised, 20.0, 1.0));
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("crossed knurl of pitch 1.0 on a 20 x 30 mm rod: %.2f s, %d faces\n", seconds,
              knurled.body->face_count());
  check_result(*knurled.body, "crossed raised, whole rod");
  // The knurled body built at once (mitcad#4950): the knurled faces and the
  // rod's two ends, which take the knurl's rims and keep their names; the
  // band alone has its core besides.
  CHECK(knurled.body->face_count() + 1 == knurled.band->face_count());
  CHECK(has_name_starting(*knurled.body, "R:cap0"));
  CHECK(has_name_starting(*knurled.body, "R:cap1"));
}

// A rod 20 across standing on a collar 30 across and 5 high (mitcad#4950):
// the knurl over the rod's whole side ends on the collar's top, which keeps
// the knurl's rim as a hole; one valid solid, the volume the band's alone.
void test_collar() {
  const gp_Dir up(0, 0, 1);
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -5), up), 15.0, 5.0).Shape(),
                                              BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), up), 10.0, 30.0).Shape())
                                 .Shape();
  std::vector<g::Shape::NamedFace> names;
  int planes = 0;
  for (TopExp_Explorer f(fused, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name;
    if (surface.GetType() == GeomAbs_Cylinder) {
      name = surface.Cylinder().Radius() < 12.0 ? "R:side(c1)" : "R:collar";
    } else {
      name = "R:cap" + std::to_string(planes++);
    }
    names.push_back({f.Current(), {name}});
  }
  const g::ShapePtr body = std::make_shared<g::Shape>(fused, names);
  const double before = volume(body->occt());
  const g::KnurlSpec spec = spec_of(g::KnurlForm::Straight, 20.0, 1.0);
  const g::Knurled knurled = g::knurl(*body, spec);
  check_result(*knurled.body, "rod on a collar");
  const Size size{spec.faces.front().teeth, spec.faces.front().depth};
  CHECK_NEAR_TOL(volume(knurled.body->occt()),
                 before - 30.0 * (kKnurlTestPi * 100.0 - profile_area(10.0, size, 0.0)), 1e-6);
  CHECK(has_name_starting(*knurled.body, g::face_name("K", "knurl", "R:side(c1)") + "#"));
  CHECK(has_name_starting(*knurled.body, "R:collar"));
}

void test_partial_band() {
  const double d = 20.0;
  const g::ShapePtr body = rod(d, 30.0);
  const double before = volume(body->occt());
  g::KnurlSpec spec = spec_of(g::KnurlForm::Straight, d, 1.0);
  spec.full_length = false;
  spec.length = 10.0;
  spec.offset = 5.0;
  spec.high_end = true;
  const g::Knurled knurled = g::knurl(*body, spec);
  check_result(*knurled.body, "partial band");
  const Size size{spec.faces.front().teeth, spec.faces.front().depth};
  const double expected = before - 10.0 * (kKnurlTestPi * 100.0 - profile_area(d / 2.0, size, 0.0));
  CHECK_NEAR_TOL(volume(knurled.body->occt()), expected, 1e-6);
  CHECK(has_name_starting(*knurled.body, g::face_name("K", "knurl_end_low", "R:side(c1)")));
  CHECK(has_name_starting(*knurled.body, g::face_name("K", "knurl_end_high", "R:side(c1)")));
  // A band past the face's end is refused.
  spec.offset = 25.0;
  bool refused = false;
  try {
    (void)g::knurl(*body, spec);
  } catch (const std::exception& e) {
    refused = std::strstr(e.what(), "runs past the end of the face") != nullptr;
  }
  CHECK(refused);
}

void test_small_and_large() {
  {
    const g::ShapePtr body = rod(6.0, 8.0);
    const g::Knurled knurled = g::knurl(*body, spec_of(g::KnurlForm::CrossedRaised, 6.0, 0.5));
    check_result(*knurled.body, "small crossed raised");
    CHECK(volume(knurled.body->occt()) < volume(body->occt()));
  }
  {
    const double d = 40.0;
    const g::ShapePtr body = rod(d, 6.0);
    const double before = volume(body->occt());
    const g::KnurlSpec spec = spec_of(g::KnurlForm::Straight, d, 1.2);
    const g::Knurled knurled = g::knurl(*body, spec);
    check_result(*knurled.body, "large straight");
    const Size size{spec.faces.front().teeth, spec.faces.front().depth};
    CHECK_NEAR_TOL(volume(knurled.body->occt()),
                   before - 6.0 * (kKnurlTestPi * 400.0 - profile_area(d / 2.0, size, 0.0)), 1e-6);
    const g::Knurled sunken = g::knurl(*body, spec_of(g::KnurlForm::CrossedSunken, d, 1.2));
    check_result(*sunken.body, "large crossed sunken");
    CHECK(volume(sunken.body->occt()) < before);
  }
}

// The text of the error a knurl of `spec` on `body` gives; empty when it
// works.
std::string refusal(const g::Shape& body, const g::KnurlSpec& spec) {
  try {
    (void)g::knurl(body, spec);
  } catch (const std::exception& e) {
    return e.what();
  }
  return {};
}

void test_refusals() {
  const g::ShapePtr tube = rod(20.0, 10.0, 8.0);
  g::KnurlSpec spec = spec_of(g::KnurlForm::Straight, 8.0, 0.5);
  spec.faces.front().face = "R:bore";
  CHECK(refusal(*tube, spec).find("hole's wall") != std::string::npos);
  spec.faces.front().face = "R:cap0";
  CHECK(refusal(*tube, spec).find("not cylindrical") != std::string::npos);
  g::KnurlSpec deep = spec_of(g::KnurlForm::Straight, 20.0, 1.0);
  deep.faces.front().depth *= 1.5;
  CHECK(refusal(*tube, deep).find("too deep") != std::string::npos);
  // A wall thinner than the knurl is deep: the bore reaches into the ring.
  const g::ShapePtr thin = rod(20.0, 10.0, 19.0);
  CHECK(refusal(*thin, spec_of(g::KnurlForm::Straight, 20.0, 1.0)).find("thin") != std::string::npos);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(knurl) {
  test::guarded("straight and diagonal", test::test_straight_and_diagonal);
  test::guarded("crossed", test::test_crossed);
  test::guarded("crossed whole rod", test::test_crossed_whole_rod);
  test::guarded("partial band", test::test_partial_band);
  test::guarded("collar", test::test_collar);
  test::guarded("small and large", test::test_small_and_large);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_knurl: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
