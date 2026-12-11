// SPDX-License-Identifier: MIT
// A stored face round a cylinder without a seam whose rim has a notch with
// one side at the cylinder's angle 0 (mitcad#2929). Healing adds such a
// face's seam through a vertex of its two loops, here the bottom circle's
// and the notch's at angle 0, and cuts the face along that whole line,
// which runs along the notch's side: a sliver of the face became a face of
// its own. The builder builds such a body again with the loops cut at a
// clear angle and its own seam between the cuts, a segment of the line at
// that angle used both ways in one wire: one valid face.

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "check.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "bundled_test.hpp"

namespace {

using test::kPi;
namespace brep = mitcad::brep;

struct Builder {
  brep::Body b;

  brep::Geometry geometry(int kind, const std::vector<double>& reals) {
    brep::Geometry g;
    g.kind = kind;
    g.int_offset = static_cast<std::uint32_t>(b.ints.size());
    g.int_count = 0;
    g.real_offset = static_cast<std::uint32_t>(b.reals.size());
    g.real_count = static_cast<std::uint32_t>(reals.size());
    b.reals.insert(b.reals.end(), reals.begin(), reals.end());
    return g;
  }
  // A vertex on the cylinder of radius r at the angle a and the height z.
  std::uint32_t vertex(double r, double a, double z) {
    b.vertices.insert(b.vertices.end(), {r * std::cos(a), r * std::sin(a), z, 1e-5});
    return static_cast<std::uint32_t>(b.vertices.size() / 4 - 1);
  }
  // An arc of the circle of radius r at the height z from the angle a0 to a1.
  std::uint32_t arc(double r, double z, std::uint32_t v0, std::uint32_t v1, double a0, double a1) {
    b.curves.push_back(geometry(1, {0, 0, z, 0, 0, 1, 1, 0, 0, r, r}));
    b.edges.push_back({static_cast<std::uint32_t>(b.curves.size() - 1), v0, v1, a0, a1, 1e-5});
    return static_cast<std::uint32_t>(b.edges.size() - 1);
  }
  // A line up the cylinder at the angle a from the height z0 to z1.
  std::uint32_t up(double r, double a, std::uint32_t v0, std::uint32_t v1, double z0, double z1) {
    b.curves.push_back(geometry(0, {r * std::cos(a), r * std::sin(a), z0, 0, 0, 1}));
    b.edges.push_back({static_cast<std::uint32_t>(b.curves.size() - 1), v0, v1, 0.0, z1 - z0, 1e-5});
    return static_cast<std::uint32_t>(b.edges.size() - 1);
  }
};

// The face: the cylinder of 10 mm about z from the circle at z = 0 up to a
// rim at z = 15 over the angles [0.3, 3.5], 11 over [3.5, 2 pi] and 14 over
// [0, 0.3]; the notch's side from 11 to 14 at the angle 0.
brep::Body notched_band() {
  Builder k;
  const double r = 10.0;
  const double turn = 2.0 * kPi;
  const std::uint32_t ring_at = k.vertex(r, 0.0, 0.0);
  const std::uint32_t ring = k.arc(r, 0.0, ring_at, ring_at, 0.0, turn);
  const std::uint32_t a15 = k.vertex(r, 0.3, 15.0);
  const std::uint32_t b15 = k.vertex(r, 3.5, 15.0);
  const std::uint32_t a14 = k.vertex(r, 0.3, 14.0);
  const std::uint32_t o14 = k.vertex(r, 0.0, 14.0);
  const std::uint32_t o11 = k.vertex(r, 0.0, 11.0);
  const std::uint32_t b11 = k.vertex(r, 3.5, 11.0);
  const std::uint32_t rim = k.arc(r, 15.0, a15, b15, 0.3, 3.5);
  const std::uint32_t side = k.up(r, 0.3, a14, a15, 14.0, 15.0);
  const std::uint32_t step = k.arc(r, 14.0, o14, a14, 0.0, 0.3);
  const std::uint32_t notch_side = k.up(r, 0.0, o11, o14, 11.0, 14.0);
  const std::uint32_t low = k.arc(r, 11.0, b11, o11, 3.5, turn);
  const std::uint32_t wall = k.up(r, 3.5, b11, b15, 11.0, 15.0);
  k.b.surfaces.push_back(k.geometry(1, {0, 0, 0, 0, 0, 1, 1, 0, 0, r, 0}));
  // Its loops with the face on their left seen from outside: the bottom
  // circle round with the angle, the top against it.
  brep::Face f;
  f.surface = 0;
  f.reversed = false;
  f.first_loop = 0;
  f.loop_count = 2;
  k.b.loops.push_back({0, 1});
  k.b.coedges.push_back({ring, true});
  k.b.loops.push_back({1, 6});
  for (const brep::Coedge c : {brep::Coedge{rim, false}, brep::Coedge{side, false}, brep::Coedge{step, false},
                               brep::Coedge{notch_side, false}, brep::Coedge{low, false},
                               brep::Coedge{wall, true}}) {
    k.b.coedges.push_back(c);
  }
  k.b.faces.push_back(f);
  k.b.shell_faces.push_back(0);
  k.b.shells.push_back({0, 0, 1, false});
  k.b.lump_count = 1;
  return k.b;
}

void test_a_notched_band_keeps_one_face() {
  const brep::BuildResult built = brep::build_body(notched_band());
  for (const std::string& m : built.report.messages) {
    std::printf("  %s\n", m.c_str());
  }
  CHECK(built.report.built);
  CHECK(built.report.valid);
  CHECK(BRepCheck_Analyzer(built.shape).IsValid());
  CHECK(built.report.faces == 1);
  // The band's area: the height under the rim times the radius, by angle.
  const double area = 10.0 * (15.0 * 3.2 + 11.0 * (2.0 * kPi - 3.5) + 14.0 * 0.3);
  CHECK_NEAR_TOL(built.report.area, area, 1e-6);
}

} // namespace

MITCAD_BUNDLED_TEST(brep_import_seam_notch) {
  test::guarded("a notched band keeps one face", test_a_notched_band_keeps_one_face);
  if (test::failures == 0) {
    std::puts("test_brep_import_seam_notch: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
