// SPDX-License-Identifier: MIT
// A stored body with a face on a vertex blend the file stores without its
// surface (mitcad#3992): the builder makes that face last, as a plate
// through its edges, its normal turned the way the faces beside it run. The
// body here is a sphere of radius 1 stored as its eight octants, one of
// them the vertex blend: a valid solid of the sphere's volume but for what
// the plate may take off or add in its octant, of the 8 faces stored, its
// plate through the octant's edges, whichever sense the blend's face has
// against its surface; a blend face one of whose edges cannot be built is
// left out.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "bundled_test.hpp"

namespace {

using test::kPi;
namespace brep = mitcad::brep;

constexpr int kCurveEllipse = 1;
constexpr int kSurfaceSphere = 2;
constexpr int kSurfaceVertexBlend = 12;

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
  // A unit circle about the origin: `normal`, and `ref` its point at t = 0.
  std::uint32_t circle(const std::vector<double>& normal, const std::vector<double>& ref) {
    b.curves.push_back(
        geometry(kCurveEllipse, {0, 0, 0, normal[0], normal[1], normal[2], ref[0], ref[1], ref[2], 1, 1}));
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
  // A face of one loop, running with the face on its left seen from
  // outside the solid.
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

// The unit sphere as its eight octants: the upper one over +x and +y on a
// vertex blend without its surface (its face reversed against that surface
// where `reversed`), the others on the sphere.
brep::Body sphere_with_a_vertex_blend(bool reversed) {
  Builder k;
  // The equator's points at 0, 90, 180 and 270 degrees, the poles.
  const double ex[4][3] = {{1, 0, 0}, {0, 1, 0}, {-1, 0, 0}, {0, -1, 0}};
  std::uint32_t p[4];
  for (int i = 0; i < 4; ++i) {
    p[i] = k.vertex(ex[i][0], ex[i][1], ex[i][2]);
  }
  const std::uint32_t north = k.vertex(0, 0, 1);
  const std::uint32_t south = k.vertex(0, 0, -1);
  // The equator's quarters e[i] from p[i] to p[i + 1].
  const std::uint32_t equator = k.circle({0, 0, 1}, {1, 0, 0});
  std::uint32_t e[4];
  for (int i = 0; i < 4; ++i) {
    e[i] = k.arc(equator, p[i], p[(i + 1) % 4], 0.5 * kPi * i, 0.5 * kPi * (i + 1));
  }
  // The meridians through p[i]: normal p[i] x z, so that t = pi / 2 is the
  // north pole; up[i] from p[i] to the north pole, down[i] from the south
  // pole to p[i].
  std::uint32_t up[4];
  std::uint32_t down[4];
  for (int i = 0; i < 4; ++i) {
    const std::uint32_t meridian = k.circle({ex[i][1], -ex[i][0], 0}, {ex[i][0], ex[i][1], ex[i][2]});
    up[i] = k.arc(meridian, p[i], north, 0.0, 0.5 * kPi);
    down[i] = k.arc(meridian, south, p[i], 1.5 * kPi, 2.0 * kPi);
  }
  const std::uint32_t sphere = k.surface(kSurfaceSphere, {0, 0, 0, 0, 0, 1, 1, 0, 0, 1});
  const std::uint32_t blend = k.surface(kSurfaceVertexBlend, {});
  for (int i = 0; i < 4; ++i) {
    const int j = (i + 1) % 4;
    k.face(i == 0 ? blend : sphere, i == 0 && reversed, {{e[i], true}, {up[j], true}, {up[i], false}});
    k.face(sphere, false, {{down[i], false}, {down[j], true}, {e[i], false}});
  }
  k.b.shells.push_back({0, 0, static_cast<std::uint32_t>(k.b.faces.size()), true});
  k.b.lump_count = 1;
  return k.b;
}

// The largest distance from the surface of the face that is not on a sphere
// (the vertex blend) of points of its edges, the octant's three quarter
// circles; -1 when there is no such face.
double blend_off_its_edges(const TopoDS_Shape& shape) {
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const Handle(Geom_Surface) surface = BRep_Tool::Surface(TopoDS::Face(ex.Current()));
    if (surface.IsNull() || !Handle(Geom_SphericalSurface)::DownCast(surface).IsNull()) {
      continue;
    }
    double worst = 0.0;
    for (int k = 1; k < 8; ++k) {
      const double t = 0.5 * kPi * k / 8.0;
      const double c = std::cos(t);
      const double s = std::sin(t);
      for (const gp_Pnt& on : {gp_Pnt(c, s, 0), gp_Pnt(c, 0, s), gp_Pnt(0, c, s)}) {
        GeomAPI_ProjectPointOnSurf projection(on, surface);
        if (projection.NbPoints() == 0) {
          return 1.0;
        }
        worst = std::max(worst, projection.LowerDistance());
      }
    }
    return worst;
  }
  return -1.0;
}

void test_a_vertex_blend_is_made_from_its_edges() {
  for (const bool reversed : {false, true}) {
    std::printf(" the blend's face %s its surface\n", reversed ? "reversed against" : "along");
    const brep::BuildResult built = brep::build_body(sphere_with_a_vertex_blend(reversed));
    for (const std::string& m : built.report.messages) {
      std::printf("  %s\n", m.c_str());
    }
    CHECK(built.report.built);
    CHECK(built.report.solid);
    CHECK(built.report.valid);
    CHECK(BRepCheck_Analyzer(built.shape).IsValid());
    CHECK(built.report.faces == 8);
    CHECK(built.report.faces_failed == 0);
    // Material inside: the sphere's volume but for the octant's cap, as the
    // plate meets the octant's edges, not its curvature inside them. The cap
    // is the octant less the corner its three outer vertices cut off flat,
    // pi / 6 - 1 / 6; a plate folding in through the middle takes more.
    CHECK(built.report.raw_volume > 0.0);
    const double sphere = 4.0 / 3.0 * kPi;
    const double cap = kPi / 6.0 - 1.0 / 6.0;
    std::printf("  volume %.9f, the sphere's %.9f\n", built.report.volume, sphere);
    CHECK(built.report.volume > sphere - cap);
    CHECK(built.report.volume < sphere + cap);
    const double off = blend_off_its_edges(built.shape);
    std::printf("  the blend's plate is %.2e off its edges\n", off);
    CHECK(off >= 0.0);
    CHECK(off < 1e-3);
    bool said = false;
    for (const std::string& m : built.report.messages) {
      said = said || m.find("its vertex blend made") != std::string::npos;
    }
    CHECK(said);
  }
}

void test_a_vertex_blend_without_edges_is_left_out() {
  // The blend's edges on a curve that cannot be built (an unknown one, as
  // the reader leaves them): the face is left out, counted as failed, and
  // the body is not a solid.
  brep::Body body = sphere_with_a_vertex_blend(false);
  brep::Geometry unknown;
  unknown.kind = 5;
  body.curves.push_back(unknown);
  // The blend's first edge (the equator's first quarter, edge 0).
  body.edges[0].curve = static_cast<std::uint32_t>(body.curves.size() - 1);
  const brep::BuildResult built = brep::build_body(body);
  bool said = false;
  for (const std::string& m : built.report.messages) {
    said = said || m.find("its vertex blend could not be made") != std::string::npos;
  }
  CHECK(said);
  CHECK(built.report.faces_failed >= 1);
  CHECK(!built.report.solid);
}

} // namespace

MITCAD_BUNDLED_TEST(brep_import_vertex_blend) {
  test::guarded("a vertex blend stored without its surface is made from its edges",
                test_a_vertex_blend_is_made_from_its_edges);
  test::guarded("a vertex blend whose edges cannot be built is left out", test_a_vertex_blend_without_edges_is_left_out);
  if (test::failures == 0) {
    std::puts("test_brep_import_vertex_blend: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
