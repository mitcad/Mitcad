// SPDX-License-Identifier: MIT
// The stored body builder gives the edges of a B-spline face their curves on
// it by walking the face's loops (mitcad#4954), before healing, which would
// start each edge's projection with a search of a grid over the whole
// surface. A box 20 x 10 x 4 mm whose top is a bicubic B-spline surface of
// 6 x 4 spans, domed up to 1.5 mm inside its straight sides: its four top
// edges get their curves from the walk, each on its 3D line within the
// build's tolerance, and the body is a valid solid of the volume under the
// dome (exact from the surface's poles).
//
// The same box with its top's knots of the degree's multiplicity, as a
// surface stored as Bezier patches (mitcad#6072): its edges run along knot
// lines of a surface that counts as C0, where every point took a search of
// the whole surface; the walk needs none. A box built again with the walks
// of the first takes them instead of walking.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>

#include "check.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "bundled_test.hpp"

namespace {

using test::kPi;
namespace brep = mitcad::brep;

constexpr double kWidth = 20.0;
constexpr double kDepth = 10.0;
constexpr double kHeight = 4.0;
constexpr double kDome = 1.5;
constexpr int kDegree = 3;

struct Builder {
  brep::Body b;

  brep::Geometry geometry(int kind, const std::vector<std::int32_t>& ints, const std::vector<double>& reals) {
    brep::Geometry g;
    g.kind = kind;
    g.int_offset = static_cast<std::uint32_t>(b.ints.size());
    g.int_count = static_cast<std::uint32_t>(ints.size());
    g.real_offset = static_cast<std::uint32_t>(b.reals.size());
    g.real_count = static_cast<std::uint32_t>(reals.size());
    b.ints.insert(b.ints.end(), ints.begin(), ints.end());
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
    b.curves.push_back(
        geometry(0, {}, {p[0], p[1], p[2], (q[0] - p[0]) / l, (q[1] - p[1]) / l, (q[2] - p[2]) / l}));
    b.edges.push_back({static_cast<std::uint32_t>(b.curves.size() - 1), v0, v1, 0.0, l, 1e-5});
    return static_cast<std::uint32_t>(b.edges.size() - 1);
  }
  std::uint32_t surface(int kind, const std::vector<std::int32_t>& ints, const std::vector<double>& reals) {
    b.surfaces.push_back(geometry(kind, ints, reals));
    return static_cast<std::uint32_t>(b.surfaces.size() - 1);
  }
  void face(std::uint32_t surface, bool reversed, const std::vector<brep::Coedge>& loop) {
    brep::Face f;
    f.surface = surface;
    f.reversed = reversed;
    f.first_loop = static_cast<std::uint32_t>(b.loops.size());
    f.loop_count = 1;
    b.loops.push_back({static_cast<std::uint32_t>(b.coedges.size()), static_cast<std::uint32_t>(loop.size())});
    b.coedges.insert(b.coedges.end(), loop.begin(), loop.end());
    b.shell_faces.push_back(static_cast<std::uint32_t>(b.faces.size()));
    b.faces.push_back(f);
  }
};

// The clamped uniform knots of a cubic of `spans` spans on [0, 1], each
// repeated by its multiplicity (the inner ones `inner`).
std::vector<double> flat_knots(int spans, int inner) {
  std::vector<double> knots(kDegree, 0.0);
  for (int i = 0; i <= spans; ++i) {
    knots.insert(knots.end(), i == 0 || i == spans ? 1 : inner, static_cast<double>(i) / spans);
  }
  knots.insert(knots.end(), kDegree, 1.0);
  return knots;
}

// The poles' Greville abscissae: with poles placed at them, the surface's
// x and y run linearly with its parameters.
std::vector<double> greville(const std::vector<double>& knots, int poles) {
  std::vector<double> at;
  for (int i = 0; i < poles; ++i) {
    at.push_back((knots[i + 1] + knots[i + 2] + knots[i + 3]) / kDegree);
  }
  return at;
}

// The integral over [0, 1] of each basis function.
std::vector<double> basis_integrals(const std::vector<double>& knots, int poles) {
  std::vector<double> integral;
  for (int i = 0; i < poles; ++i) {
    integral.push_back((knots[i + kDegree + 1] - knots[i]) / (kDegree + 1));
  }
  return integral;
}

// The poles of such a cubic.
int pole_count(int spans, int inner) { return inner * (spans - 1) + kDegree + 1; }

double dome_height(int i, int j, int nu, int nv, const std::vector<double>& gu, const std::vector<double>& gv,
                   double dome) {
  if (i == 0 || j == 0 || i == nu - 1 || j == nv - 1) {
    return kHeight;
  }
  return kHeight + dome * std::sin(kPi * gu[i]) * std::sin(kPi * gv[j]);
}

constexpr int kUSpans = 6;
constexpr int kVSpans = 4;

brep::Body domed_box(int inner = 1, double dome = kDome) {
  Builder k;
  const std::uint32_t c[8] = {k.vertex(0, 0, 0),          k.vertex(kWidth, 0, 0),      k.vertex(kWidth, kDepth, 0),
                              k.vertex(0, kDepth, 0),     k.vertex(0, 0, kHeight),     k.vertex(kWidth, 0, kHeight),
                              k.vertex(kWidth, kDepth, kHeight), k.vertex(0, kDepth, kHeight)};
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

  // The dome: x = width u, y = depth v, z the height above the poles.
  const int nu = pole_count(kUSpans, inner);
  const int nv = pole_count(kVSpans, inner);
  const std::vector<double> gu = greville(flat_knots(kUSpans, inner), nu);
  const std::vector<double> gv = greville(flat_knots(kVSpans, inner), nv);
  std::vector<std::int32_t> ints = {kDegree, kDegree, kUSpans + 1, kVSpans + 1, nu, nv, 0, 0, 0};
  std::vector<double> reals;
  for (int i = 0; i <= kUSpans; ++i) {
    ints.push_back(i == 0 || i == kUSpans ? kDegree + 1 : inner);
  }
  for (int j = 0; j <= kVSpans; ++j) {
    ints.push_back(j == 0 || j == kVSpans ? kDegree + 1 : inner);
  }
  for (int i = 0; i <= kUSpans; ++i) {
    reals.push_back(static_cast<double>(i) / kUSpans);
  }
  for (int j = 0; j <= kVSpans; ++j) {
    reals.push_back(static_cast<double>(j) / kVSpans);
  }
  for (int i = 0; i < nu; ++i) {
    for (int j = 0; j < nv; ++j) {
      reals.insert(reals.end(), {kWidth * gu[i], kDepth * gv[j], dome_height(i, j, nu, nv, gu, gv, dome)});
    }
  }
  const std::uint32_t top = k.surface(4, ints, reals);
  const std::uint32_t bottom = k.surface(0, {}, {0, 0, 0, 0, 0, 1, 1, 0, 0});
  const std::uint32_t front = k.surface(0, {}, {0, 0, 0, 0, -1, 0, 1, 0, 0});
  const std::uint32_t right = k.surface(0, {}, {kWidth, 0, 0, 1, 0, 0, 0, 1, 0});
  const std::uint32_t back = k.surface(0, {}, {0, kDepth, 0, 0, 1, 0, -1, 0, 0});
  const std::uint32_t left = k.surface(0, {}, {0, 0, 0, -1, 0, 0, 0, -1, 0});

  k.face(top, false, {{t45, true}, {t56, true}, {t67, true}, {t74, true}});
  k.face(bottom, true, {{b30, false}, {b23, false}, {b12, false}, {b01, false}});
  k.face(front, false, {{b01, true}, {v15, true}, {t45, false}, {v04, false}});
  k.face(right, false, {{b12, true}, {v26, true}, {t56, false}, {v15, false}});
  k.face(back, false, {{b23, true}, {v37, true}, {t67, false}, {v26, false}});
  k.face(left, false, {{b30, true}, {v04, true}, {t74, false}, {v37, false}});

  k.b.shells.push_back({0, 0, static_cast<std::uint32_t>(k.b.faces.size()), true});
  k.b.lump_count = 1;
  return k.b;
}

// The volume under the dome: width x depth times the mean of the surface's
// height, which is each pole's height weighted by its basis functions'
// integrals (x and y run linearly with u and v).
double domed_box_volume(int inner = 1) {
  const int nu = pole_count(kUSpans, inner);
  const int nv = pole_count(kVSpans, inner);
  const std::vector<double> ku = flat_knots(kUSpans, inner);
  const std::vector<double> kv = flat_knots(kVSpans, inner);
  const std::vector<double> gu = greville(ku, nu);
  const std::vector<double> gv = greville(kv, nv);
  const std::vector<double> au = basis_integrals(ku, nu);
  const std::vector<double> av = basis_integrals(kv, nv);
  double mean = 0.0;
  for (int i = 0; i < nu; ++i) {
    for (int j = 0; j < nv; ++j) {
      mean += dome_height(i, j, nu, nv, gu, gv, kDome) * au[i] * av[j];
    }
  }
  return kWidth * kDepth * mean;
}

void test_a_b_spline_faces_edges_get_their_curves_by_the_walk() {
  const brep::BuildResult built = brep::build_body(domed_box());
  for (const std::string& m : built.report.messages) {
    std::printf("  %s\n", m.c_str());
  }
  CHECK(built.report.built);
  CHECK(built.report.solid);
  CHECK(built.report.valid);
  CHECK(BRepCheck_Analyzer(built.shape).IsValid());
  CHECK(built.report.faces == 6);
  // The top's four edges: none left to healing's search.
  CHECK(built.report.walked_curves == 4);
  CHECK_NEAR_TOL(built.report.volume, domed_box_volume(), 1e-6);
  int top_edges = 0;
  for (TopExp_Explorer f(built.shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      ++top_edges;
      double a = 0.0;
      double b = 0.0;
      const Handle(Geom2d_Curve) on_face = BRep_Tool::CurveOnSurface(edge, face, a, b);
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
      CHECK(!on_face.IsNull());
      CHECK(!curve.IsNull());
      if (on_face.IsNull() || curve.IsNull()) {
        continue;
      }
      // Along the edge, its curve on the face within the build's tolerance
      // of its line, and the edge's tolerance not raised for it.
      double off = 0.0;
      for (int i = 0; i <= 64; ++i) {
        const double t = first + (last - first) * i / 64.0;
        const gp_Pnt2d q = on_face->Value(t);
        off = std::max(off, surface->Value(q.X(), q.Y()).Distance(curve->Value(t)));
      }
      CHECK(off <= 1e-4);
      CHECK(BRep_Tool::Tolerance(edge) <= 2e-4);
    }
  }
  CHECK(top_edges == 4);
}

// The report says where the build went (mitcad#4954), whether the import's
// trace is on or not: each step, the build before healing split, and what
// the walk left healing to project (here nothing).
void test_the_report_names_the_builds_steps() {
  const brep::BuildResult built = brep::build_body(domed_box());
  const std::string& steps = built.report.build_steps;
  std::printf("  %s\n", steps.c_str());
  CHECK(built.report.valid);
  // The steps every healed, measured and boxed build runs (a valid body is
  // not checked again, mitcad#5286).
  for (const char* part : {"built ", "healed ", "oriented ", "checked ", "measured ", "boxed ", "curves made in ",
                           "0 rolling-ball blends walked", "faces' loops walked in ",
                           "4 curves on faces walked; no projections"}) {
    if (steps.find(part) == std::string::npos) {
      std::printf("  missing: %s\n", part);
      CHECK(false);
    }
  }
}

// The edges run along the border of a surface that is C0 at each knot, a
// knot line: no point is searched for on the whole surface, the loop's first
// one is found from the poles (mitcad#6072).
void test_a_c0_surface_is_walked_without_whole_searches() {
  const brep::BuildResult built = brep::build_body(domed_box(kDegree));
  const std::string& steps = built.report.build_steps;
  std::printf("  %s\n", steps.c_str());
  CHECK(built.report.valid && built.report.solid);
  CHECK(built.report.faces == 6);
  CHECK(built.report.walked_curves == 4);
  CHECK(built.report.walked_before == 0);
  CHECK_NEAR_TOL(built.report.volume, domed_box_volume(kDegree), 1e-6);
  CHECK(steps.find("after Newton failed); 0 searches of a whole surface (0 from a knot line of a C0 surface, 0 after "
                   "Newton failed, 0 for a loop's start), 1 starts found from the surface's poles") !=
        std::string::npos);
}

// A body with the faces of one built before takes their walks; one whose
// top is another surface walks it (mitcad#6072).
void test_the_same_face_is_not_walked_again() {
  brep::BuildOptions options;
  options.walked = brep::walked_faces();
  const brep::BuildResult first = brep::build_body(domed_box(), options);
  const brep::BuildResult again = brep::build_body(domed_box(), options);
  const brep::BuildResult other = brep::build_body(domed_box(1, 0.5 * kDome), options);
  CHECK(first.report.valid && again.report.valid && other.report.valid);
  CHECK(first.report.walked_curves == 4 && first.report.walked_before == 0);
  CHECK(again.report.walked_curves == 4 && again.report.walked_before == 4);
  CHECK(other.report.walked_curves == 4 && other.report.walked_before == 0);
  CHECK(again.report.build_steps.find("the walk: 0 points from the one before") != std::string::npos);
  CHECK(again.report.volume == first.report.volume);
  CHECK(again.report.faces == first.report.faces && again.report.edges == first.report.edges);
}

} // namespace

MITCAD_BUNDLED_TEST(brep_import_walked_curves) {
  test::guarded("a B-spline face's edges get their curves by the walk",
                test_a_b_spline_faces_edges_get_their_curves_by_the_walk);
  test::guarded("the report names the build's steps", test_the_report_names_the_builds_steps);
  test::guarded("a C0 surface is walked without whole searches", test_a_c0_surface_is_walked_without_whole_searches);
  test::guarded("the same face is not walked again", test_the_same_face_is_not_walked_again);
  if (test::failures == 0) {
    std::puts("test_brep_import_walked_curves: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
