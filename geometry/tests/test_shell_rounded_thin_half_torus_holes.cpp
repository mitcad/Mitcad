// SPDX-License-Identifier: MIT
// The Rounded closed shell of a thin half torus with a hole breaking out
// at its rim and a pattern of holes narrower than the wall whose walls
// cross (mitcad#4644, follow-up of mitcad#4518 and mitcad#4517; the
// geometry rebuilt here from the stress corpus item's description, not its
// file).
//
// A torus 1000 across with a tube 1 across, the part above z = 0; a hole
// 0.12 across and 0.25 deep whose side comes within 0.1 um of the outer
// rim (it breaks out through the torus above it); a hole 0.1 across, 0.2
// deep, 0.15 from the point of the centre circle on the x axis, patterned
// 6 times round that point; hollowed 0.06 inside with rounded joins.
//
// The geometry kernel's offset of the body (rounded joins, each face's
// offset met with its neighbours') crashed through a null pointer or raised
// NCollection_DataMap::Find, with the six holes alone and with the hole at
// the rim: its check of the solid it made of its 7 shells stopped making
// the shells' classifiers at the second outer shell and then read a later
// one's, and its correction of that solid loaded its classifier with the
// solid it then added the inner shells to (OCCT port patch 4644). Which of
// the two depended on the shells' order. Now it gives one solid of the 7
// shells (the cavity's and one per hole's grown wall, crossing each other),
// which its check finds invalid, every run, with no crash or exception,
// here and on the two half-torus bodies of mitcad#4517
// (test_shell_rounded_half_torus_holes.cpp); Shell refuses that offset and
// builds the wall by its cavity. The same with the patterned holes made at
// their places (their seams on +x, as in mitcad#4517's test) and as copies
// turned round the point (as the Circular Pattern makes them).
//
// The wall is one valid solid whose cavity is the set of points 0.06 or
// more inside the body (Shell's cavity with the cuts along cylinders
// filled, mitcad#4517). Its volume was measured on the geometry kernel's
// own offset of the body with every offset face intersected with every
// other (OCCT lab, as for mitcad#4517): 789.979553 mm3, valid; the cavity
// of the half torus alone is 790.017136, the six holes' walls take about
// 0.0346 of it and the hole at the rim about 0.0030. Shell's cavity:
// 789.979527 (in place and turned alike). The body: 1233.688720 (the
// lab's Gauss-Kronrod measure gave 1233.688449 on the same body, 0.00027
// off, its rim hole's face 0.1 um from the rim; see kBody).

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// Progress on stderr, unbuffered, with the seconds since the start: a run
// cut by its time limit still shows how far it came.
const std::chrono::steady_clock::time_point kStart = std::chrono::steady_clock::now();

void progress(const std::string& line) {
  const double seconds =
      std::chrono::duration<double>(std::chrono::steady_clock::now() - kStart).count();
  std::fprintf(stderr, "[%7.1f s] %s\n", seconds, line.c_str());
  std::fflush(stderr);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr made(const std::string& feature, PrimitiveKind kind, const gp_Pnt& origin, double a, double b, double c,
             double turn = 0.0) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame.origin = origin;
  spec.frame.x_axis = gp_Dir(std::cos(turn), std::sin(turn), 0.0);
  spec.frame.y_axis = gp_Dir(-std::sin(turn), std::cos(turn), 0.0);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The one piece of a cut, or null.
ShapePtr cut(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

struct Item {
  const char* name;
  double ring;    // the torus's centre circle radius
  double tube;    // its tube radius
  double rim_x;   // the hole at the rim: its axis on the x axis (0: none)
  double rim_r;   // its radius
  double rim_h;   // its depth
  double spread;  // the patterned hole's axis from the pattern's centre
  double hole_r;  // its radius
  double hole_h;  // its depth
  double wall;
};

// The half torus with its holes, cut one by one as the features do: each
// patterned hole made at its place (its seam on +x), or with `turned` a
// copy turned round the pattern's axis (its seam turned with it), as the
// Circular Pattern makes its copies.
ShapePtr body_of(const Item& item, bool turned = false) {
  const double kPi = std::acos(-1.0);
  const double e = item.ring + item.tube + 1.0;
  ShapePtr body = cut(made("F1", PrimitiveKind::Torus, gp_Pnt(0, 0, 0), item.ring, item.tube, 0),
                      made("F2", PrimitiveKind::Box, gp_Pnt(-e, -e, -item.tube - 1.0), 2.0 * e, 2.0 * e,
                           item.tube + 1.0));
  if (item.rim_x > 0.0) {
    body = cut(body, made("F3", PrimitiveKind::Cylinder, gp_Pnt(item.rim_x, 0, 0), item.rim_r, 0, item.rim_h));
  }
  for (int i = 0; i < 6 && body; ++i) {
    const double angle = i * kPi / 3.0;
    const gp_Pnt at(item.ring + item.spread * std::cos(angle), item.spread * std::sin(angle), 0.0);
    body = cut(body, made("F" + std::to_string(4 + i), PrimitiveKind::Cylinder, at, item.hole_r, 0, item.hole_h,
                          turned ? angle : 0.0));
  }
  return body;
}

// The body's exact volume: the half torus (pi^2 * 500 * 0.25) less the six
// holes and the part of the rim hole inside the tube, that part integrated
// over the hole's disk (0.0024048666); the kernel measures 2e-9 from it.
constexpr double kBody = 1233.6887204917;
constexpr double kCavity = 789.9795531319;
// A tenth of what the six holes' walls take, a little more than the rim
// hole's share: the cavity with the rim hole's floor, thinner than the
// wall, left solid (as the cavity leaves such parts) passes too, one that
// left out the holes' walls or kept the pattern's centre solid does not.
constexpr double kWithin = 3.5e-3;

const Item kThin{"half torus 1000 / 1", 500.0, 0.5, 500.4399, 0.06, 0.25, 0.15, 0.05, 0.2, 0.06};
const Item kThinSix{"half torus 1000 / 1, the six holes alone", 500.0, 0.5, 0.0, 0.0, 0.0, 0.15, 0.05, 0.2, 0.06};
const Item kWide{"half torus 60 / 16", 30.0, 8.0, 37.0499, 0.95, 4.0, 2.4, 0.8, 3.2, 0.96};
const Item kSmall{"half torus 3.6 / 1.2", 1.8, 0.6, 2.3299, 0.07, 0.3, 0.18, 0.06, 0.24, 0.072};

// The geometry kernel's own offset of the body, as Shell first asks it
// (rounded joins, Skin, no complete intersection), three times: never a
// crash or an exception (the crash handlers turn a crash into an error).
void check_kernel_offset(const Item& item) {
  const ShapePtr body = body_of(item);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // The body's solid (a body may come as a compound holding it).
  TopExp_Explorer solids(body->occt(), TopAbs_SOLID);
  CHECK(solids.More());
  if (!solids.More()) {
    return;
  }
  const TopoDS_Shape solid = solids.Current();
  for (int run = 0; run < 3; ++run) {
    // (The kernel widens its input's tolerances: a copy of it.)
    const TopoDS_Shape input = BRepBuilderAPI_Copy(solid).Shape();
    BRepOffset_MakeOffset maker;
    std::string raised;
    try {
      run_operation("the offset", [&] {
        maker.Initialize(input, -item.wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false, false);
        maker.MakeOffsetShape();
      });
    } catch (const std::exception& error) {
      raised = error.what();
    }
    std::string outcome = !raised.empty()          ? raised
                          : !maker.IsDone()        ? std::string("not done")
                          : maker.Shape().IsNull() ? std::string("no shape")
                                                   : std::string("a shape");
    if (raised.empty() && maker.IsDone() && !maker.Shape().IsNull()) {
      outcome += ", " + std::to_string(count_of(maker.Shape(), TopAbs_SOLID)) + " solids, " +
                 std::to_string(count_of(maker.Shape(), TopAbs_SHELL)) + " shells";
    }
    progress(std::string(item.name) + ": the kernel's offset, run " + std::to_string(run + 1) + ": " + outcome);
    CHECK(raised.empty());
  }
}

void test_kernel_offset_of_half_tori_with_crossing_hole_walls() {
  check_kernel_offset(kThin);
  check_kernel_offset(kThinSix);
  check_kernel_offset(kWide);
  check_kernel_offset(kSmall);
}

void check_rounded_shell(bool turned) {
  const Item& item = kThin;
  const char* how = turned ? "the copies turned" : "the holes made in place";
  const ShapePtr body = body_of(item, turned);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const double body_volume = volume_of(body->occt());
  char line[200];
  std::snprintf(line, sizeof line, "%s, %s: body %.10f mm3 (%d faces), expected %.10f", item.name, how, body_volume,
                count_of(body->occt(), TopAbs_FACE), kBody);
  progress(line);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(std::abs(body_volume - kBody) <= 1e-7 * kBody);
  ShellSpec spec;
  spec.inside = item.wall;
  spec.rounded = true;
  ShapePtr result;
  progress(std::string(item.name) + ", " + how + ": the rounded shell");
  try {
    result = shell("F10", *body, spec);
  } catch (const std::exception& error) {
    progress(std::string(item.name) + ", " + how + ": the rounded shell failed: " + error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shelled = result->occt();
  CHECK(BRepCheck_Analyzer(shelled).IsValid());
  CHECK(count_of(shelled, TopAbs_SOLID) == 1);
  CHECK(count_of(shelled, TopAbs_SHELL) == 2);
  const double measured = body_volume - volume_of(shelled);
  std::snprintf(line, sizeof line, "%s, %s: shelled, %d solids, %d shells, cavity %.10f mm3, expected %.10f",
                item.name, how, count_of(shelled, TopAbs_SOLID), count_of(shelled, TopAbs_SHELL), measured, kCavity);
  progress(line);
  CHECK(std::abs(measured - kCavity) <= kWithin);
  // Hollow at the pattern's centre, in the tube away from the holes and
  // above a hole's floor past the wall; the wall between two neighbouring
  // holes, beside a hole, over its floor and along the flat face.
  const double x = item.ring;
  const double s = item.spread;
  const double z = 0.5 * item.hole_h;
  CHECK(!in_solid(shelled, gp_Pnt(x, 0, z)));
  CHECK(!in_solid(shelled, gp_Pnt(-x, 0, 0.5 * item.tube)));
  CHECK(!in_solid(shelled, gp_Pnt(x + s, 0, item.hole_h + 1.4 * item.wall)));
  CHECK(in_solid(shelled, gp_Pnt(x + 0.75 * s, 0.433 * s, z)));
  CHECK(in_solid(shelled, gp_Pnt(x + s + item.hole_r + 0.5 * item.wall, 0, z)));
  CHECK(in_solid(shelled, gp_Pnt(x + s, 0, item.hole_h + 0.6 * item.wall)));
  CHECK(in_solid(shelled, gp_Pnt(-x, 0, 0.5 * item.wall)));
  // Between the pattern and the hole at the rim hollow, the wall beside
  // that hole on the centre's side.
  CHECK(!in_solid(shelled, gp_Pnt(x + 0.30, 0, 0.15)));
  CHECK(in_solid(shelled, gp_Pnt(item.rim_x - item.rim_r - 0.5 * item.wall, 0, z)));
}

void test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_in_place() {
  check_rounded_shell(false);
}

void test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_turned() {
  check_rounded_shell(true);
}

} // namespace
} // namespace test

// One part per ctest (each Rounded shell of the thin half torus takes two
// to three minutes): `offset`, `in-place` or `turned`; none runs them all.
MITCAD_BUNDLED_TEST_ARGS(shell_rounded_thin_half_torus_holes) {
  // OCCT's handlers, as the application installs them at its start: before
  // OCCT port patch 4644 the kernel's offset of these bodies read through a
  // null pointer in about one run of three.
  mitcad::geometry::catch_occt_crashes();
  const std::string part = argc > 1 ? argv[1] : "";
  if (part.empty() || part == "offset") {
    test::guarded("test_kernel_offset_of_half_tori_with_crossing_hole_walls",
                  test::test_kernel_offset_of_half_tori_with_crossing_hole_walls);
  }
  if (part.empty() || part == "in-place") {
    test::guarded("test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_in_place",
                  test::test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_in_place);
  }
  if (part.empty() || part == "turned") {
    test::guarded("test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_turned",
                  test::test_rounded_shell_of_a_thin_half_torus_with_crossing_hole_walls_turned);
  }
  if (!part.empty() && part != "offset" && part != "in-place" && part != "turned") {
    std::fprintf(stderr, "unknown part %s (offset, in-place or turned)\n", part.c_str());
    return 2;
  }
  if (test::failures == 0) {
    std::puts("test_shell_rounded_thin_half_torus_holes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
