// SPDX-License-Identifier: MIT
// A stored body with one face stored the other way round from its
// neighbours (mitcad#5204): a box 20 x 10 x 4 mm whose top is stored facing
// into the material, its loop running the way that facing asks, so the face
// is whole and right in itself but runs along its four edges the same way as
// the sides do. The check finds the shell's faces badly oriented, and the
// box's volume as its faces stand reads a third of its own (266.67 of 800
// mm3). A shelled wall of the `.f3d` import came out so (12 055 mm3 reading
// 15 073), and the replay's valid wall could not be compared with it. The
// builder heals such a body again with ShapeFix orienting the faces of each
// shell alike: a valid solid of the box's volume, of its 6 faces.

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "check.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "bundled_test.hpp"

namespace {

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
  std::uint32_t vertex(double x, double y, double z) {
    b.vertices.insert(b.vertices.end(), {x, y, z, 1e-5});
    return static_cast<std::uint32_t>(b.vertices.size() / 4 - 1);
  }
  // A line edge between two vertices, its parameter the distance along it.
  std::uint32_t line(std::uint32_t v0, std::uint32_t v1) {
    const double* p = &b.vertices[4 * v0];
    const double* q = &b.vertices[4 * v1];
    const double l = std::sqrt((q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]) +
                               (q[2] - p[2]) * (q[2] - p[2]));
    b.curves.push_back(geometry(0, {p[0], p[1], p[2], (q[0] - p[0]) / l, (q[1] - p[1]) / l, (q[2] - p[2]) / l}));
    b.edges.push_back({static_cast<std::uint32_t>(b.curves.size() - 1), v0, v1, 0.0, l, 1e-5});
    return static_cast<std::uint32_t>(b.edges.size() - 1);
  }
  std::uint32_t surface(int kind, const std::vector<double>& reals) {
    b.surfaces.push_back(geometry(kind, reals));
    return static_cast<std::uint32_t>(b.surfaces.size() - 1);
  }
  // A face of the surface, `reversed` against its natural normal; its loops
  // run with the face on their left seen from the side the face faces (the
  // builder turns the coedges of a reversed face itself).
  void face(std::uint32_t surface, bool reversed, const std::vector<std::vector<brep::Coedge>>& loops) {
    brep::Face f;
    f.surface = surface;
    f.reversed = reversed;
    f.first_loop = static_cast<std::uint32_t>(b.loops.size());
    f.loop_count = static_cast<std::uint32_t>(loops.size());
    for (const auto& loop : loops) {
      b.loops.push_back({static_cast<std::uint32_t>(b.coedges.size()), static_cast<std::uint32_t>(loop.size())});
      b.coedges.insert(b.coedges.end(), loop.begin(), loop.end());
    }
    b.shell_faces.push_back(static_cast<std::uint32_t>(b.faces.size()));
    b.faces.push_back(f);
  }
};

constexpr double kW = 20.0;
constexpr double kD = 10.0;
constexpr double kH = 4.0;

// The box; `top_inward`: its top stored facing into the material (down),
// its loop running clockwise seen from above, as that facing asks.
brep::Body box(bool top_inward) {
  Builder k;
  const std::uint32_t c[8] = {k.vertex(0, 0, 0),   k.vertex(kW, 0, 0),  k.vertex(kW, kD, 0),  k.vertex(0, kD, 0),
                              k.vertex(0, 0, kH),  k.vertex(kW, 0, kH), k.vertex(kW, kD, kH), k.vertex(0, kD, kH)};
  const std::uint32_t b01 = k.line(c[0], c[1]);
  const std::uint32_t b12 = k.line(c[1], c[2]);
  const std::uint32_t b23 = k.line(c[2], c[3]);
  const std::uint32_t b30 = k.line(c[3], c[0]);
  const std::uint32_t t45 = k.line(c[4], c[5]);
  const std::uint32_t t56 = k.line(c[5], c[6]);
  const std::uint32_t t67 = k.line(c[6], c[7]);
  const std::uint32_t t74 = k.line(c[7], c[4]);
  const std::uint32_t v04 = k.line(c[0], c[4]);
  const std::uint32_t v15 = k.line(c[1], c[5]);
  const std::uint32_t v26 = k.line(c[2], c[6]);
  const std::uint32_t v37 = k.line(c[3], c[7]);

  const std::uint32_t top = k.surface(0, {0, 0, kH, 0, 0, 1, 1, 0, 0});
  const std::uint32_t bottom = k.surface(0, {0, 0, 0, 0, 0, 1, 1, 0, 0});
  const std::uint32_t front = k.surface(0, {0, 0, 0, 0, -1, 0, 1, 0, 0});
  const std::uint32_t right = k.surface(0, {kW, 0, 0, 1, 0, 0, 0, 1, 0});
  const std::uint32_t back = k.surface(0, {0, kD, 0, 0, 1, 0, -1, 0, 0});
  const std::uint32_t left = k.surface(0, {0, 0, 0, -1, 0, 0, 0, -1, 0});

  if (top_inward) {
    k.face(top, true, {{{t74, false}, {t67, false}, {t56, false}, {t45, false}}});
  } else {
    k.face(top, false, {{{t45, true}, {t56, true}, {t67, true}, {t74, true}}});
  }
  k.face(bottom, true, {{{b30, false}, {b23, false}, {b12, false}, {b01, false}}});
  k.face(front, false, {{{b01, true}, {v15, true}, {t45, false}, {v04, false}}});
  k.face(right, false, {{{b12, true}, {v26, true}, {t56, false}, {v15, false}}});
  k.face(back, false, {{{b23, true}, {v37, true}, {t67, false}, {v26, false}}});
  k.face(left, false, {{{b30, true}, {v04, true}, {t74, false}, {v37, false}}});

  k.b.shells.push_back({0, 0, static_cast<std::uint32_t>(k.b.faces.size()), true});
  k.b.lump_count = 1;
  return k.b;
}

bool noted(const brep::BuildResult& built, const std::string& text) {
  for (const std::string& m : built.report.messages) {
    if (m.find(text) != std::string::npos) {
      return true;
    }
  }
  return false;
}

void test_a_face_stored_the_other_way_round_is_oriented_with_its_shell() {
  const brep::BuildResult built = brep::build_body(box(true));
  for (const std::string& m : built.report.messages) {
    std::printf("  %s\n", m.c_str());
  }
  CHECK(built.report.built);
  CHECK(built.report.solid);
  CHECK(built.report.valid);
  CHECK(BRepCheck_Analyzer(built.shape).IsValid());
  CHECK(built.report.faces == 6);
  CHECK(noted(built, "faces of each shell oriented alike"));
  // The box's own volume, not the third its faces gave as stored.
  CHECK_NEAR_TOL(built.report.volume, kW * kD * kH, 1e-6);
  CHECK_NEAR_TOL(built.report.area, 2.0 * (kW * kD + kW * kH + kD * kH), 1e-6);
}

void test_a_box_stored_right_is_not_healed_again() {
  const brep::BuildResult built = brep::build_body(box(false));
  CHECK(built.report.built);
  CHECK(built.report.valid);
  CHECK(built.report.faces == 6);
  CHECK(!noted(built, "faces of each shell oriented alike"));
  CHECK_NEAR_TOL(built.report.volume, kW * kD * kH, 1e-6);
}

} // namespace

MITCAD_BUNDLED_TEST(brep_import_misoriented_face) {
  test::guarded("a face stored the other way round is oriented with its shell",
                test_a_face_stored_the_other_way_round_is_oriented_with_its_shell);
  test::guarded("a box stored right is not healed again", test_a_box_stored_right_is_not_healed_again);
  if (test::failures == 0) {
    std::puts("test_brep_import_misoriented_face: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
