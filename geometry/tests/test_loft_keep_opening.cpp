// SPDX-License-Identifier: MIT
// Keep Opening (mitcad#5928): a rectangular tube (79 x 82 round a 48 x 52
// opening from (16.5, 16)) split at z = 65 into Body1 (F2, z = 0 to 65) and
// Body2 (F3, z = 65 to 126.5), Body2 turned 28 degrees about the outer edge
// of its bottom face at y = 0 (the line y = 0, z = 65 along x), so that the
// two split faces share that edge and open a wedge between them, as the
// reported design's Move1 leaves them. A loft between the two faces with
// Keep Opening lofts their outer boundaries and their openings and cuts
// the opening out:
// - free ends: every point (x, y) of the first face (y from the shared
//   edge) runs straight to its turned place, the loft is the faces' shape
//   scaled from the edge at every place, its volume sin(28 deg) times the
//   ring's first moment about the edge (W H^2 / 2 - w (y1^2 - y0^2) / 2);
// - a Tangent end at Body2's face: each point leaves along Body2's walls
//   with a takeoff as long as its chord to its corresponding point, so
//   every point runs along the same curve scaled by its distance y from the
//   edge, the volume the moment times the area that curve sweeps about the
//   edge (computed here from the cubic Hermite rule of loft_skin.cpp); the
//   loft's outer and inner walls tangent to Body2's walls along the end;
// - the sections in the reverse order, the Tangent end at Body1's face: the
//   same volume (the case is symmetric about the bisecting plane);
// - Move1 changed to 40 degrees: the volumes for that angle.
// Each is one valid solid of nine faces (three outer walls, none along the
// shared edge, four inner walls, two caps of two wires each), the passage
// open at points along its middle, the walls solid. Without Keep Opening
// the loft is filled as before (the free loft's volume sin(28 deg) W H^2 /
// 2), and the source bodies stay as they are. Faces without an opening,
// a Smooth end, Tangent at both ends and a sketch region are refused in
// words naming what is wrong.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// The bodies and names this test needs, of its own: the shared helpers of
// check.hpp are defined in test_main.cpp, which only test_geometry links,
// not this bundle.

// Line i of a rectangle whose lines are c<first>..c<first + 3>, keyed as
// the sketch keys it: its own curve, then the curves before and after it.
std::string segment_key(int first, int i) {
  const auto curve = [first](int k) { return "c" + std::to_string(first + (k + 4) % 4); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

std::string region_key(int first) {
  std::string key = "r{";
  for (int i = 0; i < 4; ++i) {
    key += (i == 0 ? "" : ",") + segment_key(first, i);
  }
  return key + "}";
}

// A rectangle with lines c<first>..c<first + 3> counter-clockwise from (x, y).
Region keyed_rectangle(int first, double x, double y, double width, double height) {
  Region region = g::rectangle_region(x, y, width, height);
  region.name = region_key(first);
  for (int i = 0; i < 4; ++i) {
    region.loops[0].segments[static_cast<std::size_t>(i)].name = segment_key(first, i);
  }
  return region;
}

// The regions on the XY plane extruded along +Z from z = start to z = end.
ShapePtr extruded(const std::string& feature, std::vector<Region> regions, double start, double end) {
  g::ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return g::extrude(spec);
}

std::string side_face(const std::string& feature, int first, int i) {
  return g::face_name(feature, "side", segment_key(first, i));
}

std::string start_face(const std::string& feature, int first) {
  return g::face_name(feature, "start", region_key(first));
}

std::string end_face(const std::string& feature, int first) {
  return g::face_name(feature, "end", region_key(first));
}

// The number of faces that carry exactly this name.
int faces_with(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      if (held == name) {
        ++count;
        break;
      }
    }
  }
  return count;
}

// The tube's outline and opening, the split's height and Body2's top.
constexpr double kWidth = 79.0;
constexpr double kHeight = 82.0;
constexpr double kOpeningX = 16.5;
constexpr double kOpeningY = 16.0;
constexpr double kOpeningWidth = 48.0;
constexpr double kOpeningHeight = 52.0;
constexpr double kSplit = 65.0;
constexpr double kTop = 126.5;

double radians(double degrees) { return degrees * kPi / 180.0; }

// The ring: the outline c1 to c4 (c1 along y = 0, the shared edge) round
// the opening c5 to c8.
Region ring() {
  Region outline = keyed_rectangle(1, 0, 0, kWidth, kHeight);
  outline.loops.push_back(keyed_rectangle(5, kOpeningX, kOpeningY, kOpeningWidth, kOpeningHeight).loops.front());
  return outline;
}

// The ring's first moment about the shared edge (the line y = 0).
double moment() {
  const double y0 = kOpeningY;
  const double y1 = kOpeningY + kOpeningHeight;
  return kWidth * kHeight * kHeight / 2 - kOpeningWidth * (y1 * y1 - y0 * y0) / 2;
}

struct Tube {
  ShapePtr lower; // Body1, F2
  ShapePtr upper; // Body2, F3, turned
  std::string lower_face;
  std::string upper_face;
};

// Body2 turned by `degrees` about the line y = 0, z = kSplit along x.
Tube tube(double degrees) {
  Tube t;
  t.lower = extruded("F2", {ring()}, 0, kSplit);
  const ShapePtr upright = extruded("F3", {ring()}, kSplit, kTop);
  const double c = std::cos(radians(degrees));
  const double s = std::sin(radians(degrees));
  g::Affine turn;
  turn.linear = {{{1, 0, 0}, {0, c, -s}, {0, s, c}}};
  turn.translation = {0, kSplit * s, kSplit - kSplit * c};
  t.upper = g::transform_shape(*upright, turn);
  t.lower_face = end_face("F2", 1);
  t.upper_face = start_face("F3", 1);
  return t;
}

g::LoftSection face_section(const ShapePtr& body, const std::string& face) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Face;
  section.body = body;
  section.face = face;
  return section;
}

g::LoftEnd end_of(g::LoftEnd::Kind kind) {
  g::LoftEnd end;
  end.kind = kind;
  return end;
}

g::LoftSpec spec_of(const Tube& t, bool reversed, g::LoftEnd::Kind start, g::LoftEnd::Kind end, bool keep) {
  g::LoftSpec spec;
  spec.feature = "F7";
  const g::LoftSection lower = face_section(t.lower, t.lower_face);
  const g::LoftSection upper = face_section(t.upper, t.upper_face);
  spec.sections = reversed ? std::vector<g::LoftSection>{upper, lower} : std::vector<g::LoftSection>{lower, upper};
  spec.merge_tangent = true;
  spec.start = end_of(start);
  spec.end = end_of(end);
  spec.keep_opening = keep;
  return spec;
}

// The unit curve every point runs along, as (y, z) from the shared edge for
// a point 1 from it: free, straight to its turned place; with a Tangent end
// at the turned face, the cubic Hermite curve that arrives along Body2's
// walls with a takeoff as long as the chord, and leaves the free end with
// the far end's rule 2 c - (c.d) d (loft_skin.cpp, far_end).
// `mirrored`: the sections in the reverse order, the Tangent end at
// Body1's face: the same curve mirrored about the plane halfway between
// the faces, run the other way (its swept area the same).
struct UnitCurve {
  double p0[2], m0[2], p1[2], m1[2];
  double turn = 0;
  bool mirrored = false;

  static UnitCurve of(double degrees, bool tangent, bool mirrored = false) {
    const double th = radians(degrees);
    UnitCurve curve{{1, 0}, {0, 0}, {std::cos(th), std::sin(th)}, {0, 0}, th, mirrored};
    const double chord[2] = {curve.p1[0] - curve.p0[0], curve.p1[1] - curve.p0[1]};
    if (!tangent) {
      for (int i = 0; i < 2; ++i) {
        curve.m0[i] = chord[i];
        curve.m1[i] = chord[i];
      }
      return curve;
    }
    // Into the loft from the turned face: out of Body2's walls across the
    // face's edges, -(0, -sin, cos).
    const double into[2] = {std::sin(th), -std::cos(th)};
    // From the conditioned end to the free one.
    const double c[2] = {-chord[0], -chord[1]};
    const double length = std::hypot(c[0], c[1]);
    const double on = c[0] * into[0] + c[1] * into[1];
    for (int i = 0; i < 2; ++i) {
      curve.m1[i] = -length * into[i];
      curve.m0[i] = -(2 * (c[i] - into[i] * on) + into[i] * on);
    }
    return curve;
  }

  void at(double t, double point[2], double tangent[2]) const {
    const double h00 = 2 * t * t * t - 3 * t * t + 1;
    const double h10 = t * t * t - 2 * t * t + t;
    const double h01 = -2 * t * t * t + 3 * t * t;
    const double h11 = t * t * t - t * t;
    const double d00 = 6 * t * t - 6 * t;
    const double d10 = 3 * t * t - 4 * t + 1;
    const double d01 = -6 * t * t + 6 * t;
    const double d11 = 3 * t * t - 2 * t;
    for (int i = 0; i < 2; ++i) {
      point[i] = h00 * p0[i] + h10 * m0[i] + h01 * p1[i] + h11 * m1[i];
      tangent[i] = d00 * p0[i] + d10 * m0[i] + d01 * p1[i] + d11 * m1[i];
    }
  }

  // Twice the area the curve sweeps about the edge: the integral of
  // y z' - z y' over the curve (a quintic; Simpson's rule over 200 steps,
  // within 1e-9 of it).
  double swept() const {
    const int n = 200;
    double sum = 0;
    for (int k = 0; k <= n; ++k) {
      double p[2];
      double d[2];
      at(static_cast<double>(k) / n, p, d);
      const double f = p[0] * d[1] - p[1] * d[0];
      sum += (k == 0 || k == n ? 1 : (k % 2 == 1 ? 4 : 2)) * f;
    }
    return sum / (3.0 * n);
  }

  // The point of the loft at x along the edge, y from it, t along the loft.
  gp_Pnt place(double x, double y, double t) const {
    double p[2];
    double d[2];
    at(mirrored ? 1 - t : t, p, d);
    if (mirrored) {
      // About the line at half the turn.
      const double c = std::cos(turn);
      const double s = std::sin(turn);
      const double q[2] = {c * p[0] + s * p[1], s * p[0] - c * p[1]};
      p[0] = q[0];
      p[1] = q[1];
    }
    return gp_Pnt(x, y * p[0], kSplit + y * p[1]);
  }
};

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

std::string side_of(const std::string& section_face, const std::string& wall) {
  return g::face_name("F7", "side", g::make_edge_name(wall, section_face));
}

TopAbs_State state_at(const g::Shape& body, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(body.occt(), p, 1e-7);
  return classifier.State();
}

// The unit normal of the named face's surface where `p` projects onto it;
// a null vector when the face is not there once or `p` lies off it.
gp_Vec normal_at(const g::Shape& body, const std::string& name, const gp_Pnt& p) {
  const std::vector<int> found = body.find_faces(name);
  if (found.size() != 1) {
    std::printf("face %s: %zu found\n", name.c_str(), found.size());
    return gp_Vec(0, 0, 0);
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(found.front()));
  GeomAPI_ProjectPointOnSurf projection(p, surface);
  if (projection.NbPoints() == 0 || projection.LowerDistance() > 1e-6) {
    std::printf("face %s: the point lies off it\n", name.c_str());
    return gp_Vec(0, 0, 0);
  }
  double u = 0;
  double v = 0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt q;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, q, du, dv);
  const gp_Vec n = du.Crossed(dv);
  return n.Magnitude() > 1e-12 ? n.Normalized() : gp_Vec(0, 0, 0);
}

// The hollow loft's checks: one valid solid of nine faces, the volume, no
// face along the shared edge, every other wall and both caps named (after
// the first section's face `first`, Body1's walls F2 or Body2's F3), each
// cap a ring, the passage open along its middle and the walls solid.
void check_hollow(const g::Shape& body, const UnitCurve& curve, const std::string& first,
                  const std::string& first_body, const std::string& last, const char* what) {
  const double expected = moment() * curve.swept();
  std::printf("%s: %d faces, volume %.9g (expected %.9g)\n", what, body.face_count(), g::volume(body), expected);
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(count_of(body.occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(g::volume(body), expected, 1e-6);
  CHECK(body.face_count() == 9);
  CHECK(faces_with(body, side_of(first, side_face(first_body, 1, 0))) == 0);
  for (int i = 1; i < 4; ++i) {
    CHECK(faces_with(body, side_of(first, side_face(first_body, 1, i))) == 1);
  }
  for (int i = 0; i < 4; ++i) {
    CHECK(faces_with(body, side_of(first, side_face(first_body, 5, i))) == 1);
  }
  for (const auto& [role, face] : {std::pair<const char*, std::string>{"start", first}, {"end", last}}) {
    const std::vector<int> caps = body.find_faces(g::face_name("F7", role, face));
    CHECK(caps.size() == 1);
    if (caps.size() == 1) {
      CHECK(count_of(body.face(caps.front()), TopAbs_WIRE) == 2);
    }
  }
  // The passage's middle, open all the way; the walls beside it solid:
  // below the opening, above it and to its side.
  const double middle_x = kOpeningX + kOpeningWidth / 2;
  const double middle_y = kOpeningY + kOpeningHeight / 2;
  for (const double t : {0.01, 0.25, 0.5, 0.75, 0.99}) {
    CHECK(state_at(body, curve.place(middle_x, middle_y, t)) == TopAbs_OUT);
    CHECK(state_at(body, curve.place(middle_x, kOpeningY / 2, t)) == TopAbs_IN);
    CHECK(state_at(body, curve.place(middle_x, (kOpeningY + kOpeningHeight + kHeight) / 2, t)) == TopAbs_IN);
    CHECK(state_at(body, curve.place(kOpeningX / 2, middle_y, t)) == TopAbs_IN);
  }
}

void test_free() {
  const Tube t = tube(28);
  const double lower_volume = g::volume(*t.lower);
  const double upper_volume = g::volume(*t.upper);
  const UnitCurve straight = UnitCurve::of(28, false);
  check_hollow(*g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, true)), straight,
               t.lower_face, "F2", t.upper_face, "free ends");
  check_hollow(*g::loft(spec_of(t, true, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, true)), straight,
               t.upper_face, "F3", t.lower_face, "free ends, reversed");
  // Without Keep Opening: filled as before, the outer wedge.
  const ShapePtr filled = g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, false));
  const double wedge = std::sin(radians(28)) * kWidth * kHeight * kHeight / 2;
  std::printf("filled: volume %.9g (expected %.9g)\n", g::volume(*filled), wedge);
  CHECK_NEAR_TOL(g::volume(*filled), wedge, 1e-6);
  CHECK(state_at(*filled, straight.place(kOpeningX + kOpeningWidth / 2, kOpeningY + kOpeningHeight / 2, 0.5)) ==
        TopAbs_IN);
  // The source bodies as they were, their faces still rings.
  CHECK_NEAR_TOL(g::volume(*t.lower), lower_volume, 1e-12);
  CHECK_NEAR_TOL(g::volume(*t.upper), upper_volume, 1e-12);
  for (const auto& [body, face] : {std::pair{t.lower, t.lower_face}, {t.upper, t.upper_face}}) {
    const std::vector<int> found = body->find_faces(face);
    CHECK(found.size() == 1 && count_of(body->face(found.front()), TopAbs_WIRE) == 2);
  }
}

void test_tangent() {
  const Tube t = tube(28);
  const UnitCurve bent = UnitCurve::of(28, true);
  const ShapePtr body = g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Tangent, true));
  check_hollow(*body, bent, t.lower_face, "F2", t.upper_face, "tangent end");
  // Tangent to Body2's walls along the end: the outer wall at y = H and
  // the opening's wall at y = 68, whose normals there are Body2's, (0, cos,
  // sin) turned.
  const double c = std::cos(radians(28));
  const double s = std::sin(radians(28));
  const gp_Vec wall(0, c, s);
  for (const auto& [name, y] :
       {std::pair<std::string, double>{side_of(t.lower_face, side_face("F2", 1, 2)), kHeight},
        {side_of(t.lower_face, side_face("F2", 5, 2)), kOpeningY + kOpeningHeight}}) {
    for (const double x : {kOpeningX + 1, kWidth / 2, kOpeningX + kOpeningWidth - 1}) {
      const gp_Vec n = normal_at(*body, name, gp_Pnt(x, y * c, kSplit + y * s));
      std::printf("%s at x = %g: normal (%.9f, %.9f, %.9f)\n", name.c_str(), x, n.X(), n.Y(), n.Z());
      CHECK(n.Magnitude() > 0.5 && n.Crossed(wall).Magnitude() < 1e-6);
    }
  }
  // The sections in the reverse order, Tangent at Body1's face: the same
  // shape by symmetry.
  check_hollow(*g::loft(spec_of(t, true, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Tangent, true)),
               UnitCurve::of(28, true, true), t.upper_face, "F3", t.lower_face, "tangent end, reversed");
  // Without Keep Opening: filled, as before.
  const ShapePtr filled = g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Tangent, false));
  CHECK(state_at(*filled, bent.place(kOpeningX + kOpeningWidth / 2, kOpeningY + kOpeningHeight / 2, 0.5)) ==
        TopAbs_IN);
}

// Move1 turned to 40 degrees: the same lofts for that angle.
void test_turned_further() {
  const Tube t = tube(40);
  check_hollow(*g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, true)),
               UnitCurve::of(40, false), t.lower_face, "F2", t.upper_face, "free ends at 40 degrees");
  check_hollow(*g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Tangent, true)),
               UnitCurve::of(40, true), t.lower_face, "F2", t.upper_face, "tangent end at 40 degrees");
}

void test_refusals() {
  const Tube t = tube(28);
  // A face without an opening as the second section.
  const ShapePtr block = extruded("F4", {keyed_rectangle(1, 0, 0, kWidth, kHeight)}, 200, 220);
  g::LoftSpec plain = spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, true);
  plain.sections[1] = face_section(block, start_face("F4", 1));
  CHECK(throws_with([&] { g::loft(plain); }, "section 2: the face has no opening to keep"));
  // A Smooth end, and Tangent at both ends.
  CHECK(throws_with([&] { g::loft(spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Smooth, true)); },
                    "keeping the opening takes free ends or a tangent end at one of them"));
  CHECK(throws_with([&] { g::loft(spec_of(t, false, g::LoftEnd::Kind::Tangent, g::LoftEnd::Kind::Tangent, true)); },
                    "keeping the opening takes free ends or a tangent end at one of them"));
  // A sketch region as a section.
  g::LoftSpec region = spec_of(t, false, g::LoftEnd::Kind::Free, g::LoftEnd::Kind::Free, true);
  region.sections[0] = g::LoftSection();
  region.sections[0].frame.origin = gp_Pnt(0, 0, 0);
  region.sections[0].region = ring();
  CHECK(throws_with([&] { g::loft(region); }, "section 1: keeping the opening needs a face of a body"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_keep_opening) {
  test::guarded("free ends", test::test_free);
  test::guarded("tangent end", test::test_tangent);
  test::guarded("turned further", test::test_turned_further);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_loft_keep_opening: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
