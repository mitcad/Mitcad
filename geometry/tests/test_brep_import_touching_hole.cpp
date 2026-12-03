// SPDX-License-Identifier: MIT
// A stored body whose hole touches its face's boundary (mitcad#2929): a
// plate 20 x 10 x 4 mm with a round hole of 1 mm through it whose circle
// reaches 5e-8 mm past the plate's side, each of the hole's loops starting
// with a short arc at that point (as a model splits its circles there).
// OCCT took such a hole for lying outside its face's boundary (it judges a
// wire by the middle of its first edge that is not tiny); healing then
// reversed the hole, and the face's wires nested the wrong way once the
// solid was oriented. The builder heals such a body again with its wires as
// built, each starting at its longest edge: a valid solid of the plate's
// volume less the hole's, of the 7 faces stored.

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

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
  std::uint32_t circle(double cx, double cy, double z, double r) {
    b.curves.push_back(geometry(1, {cx, cy, z, 0, 0, 1, 1, 0, 0, r, r}));
    return static_cast<std::uint32_t>(b.curves.size() - 1);
  }
  std::uint32_t arc(std::uint32_t curve, std::uint32_t v0, std::uint32_t v1, double t0, double t1) {
    b.edges.push_back({curve, v0, v1, t0, t1, 1e-5});
    return static_cast<std::uint32_t>(b.edges.size() - 1);
  }
  std::uint32_t surface(int kind, const std::vector<double>& reals) {
    b.surfaces.push_back(geometry(kind, reals));
    return static_cast<std::uint32_t>(b.surfaces.size() - 1);
  }
  // A face of the surface, `reversed` against its natural normal; its loops
  // run with the face on their left seen from outside the solid (against
  // the material's normal, as the model stores them: the builder turns the
  // coedges of a reversed face itself).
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

// The plate with the hole; `gap`: how far (mm) the hole's circle reaches
// past the plate's side y = 0.
brep::Body plate_with_touching_hole(double gap) {
  Builder k;
  const double w = 20.0;
  const double d = 10.0;
  const double h = 4.0;
  const double r = 1.0;
  const double cx = 5.0;
  const double cy = r - gap;
  // The circles' split: at their lowest point (t = 3 pi / 2) and a short
  // arc after it.
  const double t0 = 1.5 * kPi;
  const double small = 5e-4;
  const std::uint32_t c[8] = {k.vertex(0, 0, 0), k.vertex(w, 0, 0), k.vertex(w, d, 0), k.vertex(0, d, 0),
                              k.vertex(0, 0, h), k.vertex(w, 0, h), k.vertex(w, d, h), k.vertex(0, d, h)};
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
  // The hole's circles, each an arc [t0, t0 + small] and the rest.
  std::uint32_t lowest[2];
  std::uint32_t tiny[2];
  std::uint32_t rest[2];
  for (int i = 0; i < 2; ++i) {
    const double z = i == 0 ? 0.0 : h;
    lowest[i] = k.vertex(cx, cy - r, z);
    const std::uint32_t after = k.vertex(cx + r * std::cos(t0 + small), cy + r * std::sin(t0 + small), z);
    const std::uint32_t curve = k.circle(cx, cy, z, r);
    tiny[i] = k.arc(curve, lowest[i], after, t0, t0 + small);
    rest[i] = k.arc(curve, after, lowest[i], t0 + small, t0 + 2.0 * kPi);
  }
  const std::uint32_t seam = k.line(lowest[0], lowest[1]);

  const std::uint32_t top = k.surface(0, {0, 0, h, 0, 0, 1, 1, 0, 0});
  const std::uint32_t bottom = k.surface(0, {0, 0, 0, 0, 0, 1, 1, 0, 0});
  const std::uint32_t front = k.surface(0, {0, 0, 0, 0, -1, 0, 1, 0, 0});
  const std::uint32_t right = k.surface(0, {w, 0, 0, 1, 0, 0, 0, 1, 0});
  const std::uint32_t back = k.surface(0, {0, d, 0, 0, 1, 0, -1, 0, 0});
  const std::uint32_t left = k.surface(0, {0, 0, 0, -1, 0, 0, 0, -1, 0});
  const std::uint32_t hole = k.surface(1, {cx, cy, 0, 0, 0, 1, 1, 0, 0, r, 0});

  // The top's hole runs clockwise seen from above, the bottom's clockwise
  // seen from below; both start with the short arc.
  k.face(top, false,
         {{{t45, true}, {t56, true}, {t67, true}, {t74, true}}, {{tiny[1], false}, {rest[1], false}}});
  k.face(bottom, true,
         {{{b30, false}, {b23, false}, {b12, false}, {b01, false}}, {{tiny[0], true}, {rest[0], true}}});
  k.face(front, false, {{{b01, true}, {v15, true}, {t45, false}, {v04, false}}});
  k.face(right, false, {{{b12, true}, {v26, true}, {t56, false}, {v15, false}}});
  k.face(back, false, {{{b23, true}, {v37, true}, {t67, false}, {v26, false}}});
  k.face(left, false, {{{b30, true}, {v04, true}, {t74, false}, {v37, false}}});
  k.face(hole, true,
         {{{rest[0], false}, {tiny[0], false}, {seam, true}, {tiny[1], true}, {rest[1], true}, {seam, false}}});

  k.b.shells.push_back({0, 0, static_cast<std::uint32_t>(k.b.faces.size()), true});
  k.b.lump_count = 1;
  return k.b;
}

void test_a_hole_touching_its_faces_boundary_stays_a_hole() {
  const double gap = 5e-8;
  const brep::BuildResult built = brep::build_body(plate_with_touching_hole(gap));
  for (const std::string& m : built.report.messages) {
    std::printf("  %s\n", m.c_str());
  }
  CHECK(built.report.built);
  CHECK(built.report.solid);
  CHECK(built.report.valid);
  CHECK(BRepCheck_Analyzer(built.shape).IsValid());
  CHECK(built.report.faces == 7);
  // The plate less the hole (the hole's sliver past the side, 5e-8 mm
  // deep, is far below the tolerance).
  CHECK_NEAR_TOL(built.report.volume, 20.0 * 10.0 * 4.0 - kPi * 4.0, 1e-6);
}

} // namespace

MITCAD_BUNDLED_TEST(brep_import_touching_hole) {
  test::guarded("a hole touching its face's boundary stays a hole", test_a_hole_touching_its_faces_boundary_stays_a_hole);
  if (test::failures == 0) {
    std::puts("test_brep_import_touching_hole: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
