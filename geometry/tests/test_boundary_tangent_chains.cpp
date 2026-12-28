// SPDX-License-Identifier: MIT
// Boundary Surface through chains of tangent curves (mitcad#5969, GitHub
// mitcad/Mitcad#1847): the reported network, its curves one way two chains
// of a line, an arc and a line (at x = 0 up 30 mm, an arc of radius 10 and
// on 30 mm; at x = 80 up 25 mm, an arc of radius 20 and on 30 mm), crossed
// by the two lines between the chains' ends. Joined at each curve's own
// parameter speed, a chain was tangent at its joins but only C0 in its
// parameter, the network's face C0 there, and the kernel's offset refuses
// a C0 face: Offset Surface by 0.01 mm and Thicken by 2 mm failed, blaming
// curvature (the smallest radius is 9.9 mm).
//
// Here: the network's face is not C0, runs through the four curves within
// the network's tolerance (1e-3 mm), and offsets by 0.01, 1 and 2 mm, each
// sheet that far from the face's points (1e-4 mm), and thickens by 2 mm
// into one valid solid of the volume between the sheets, which shells with a
// wall of 0.5 mm, its front face removed: the geometry kernel's own wall, as
// the cavity the shell falls back on is refused meanwhile (it built this one,
// far slower, while the kernel's wall failed, mitcad#7360). Chains that meet
// at a corner keep it: the network's face is C0, and Offset Surface and
// Thicken refuse it saying that a face has a crease, not that it is tightly
// curved.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/surface_fills.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kHalfPi = 1.5707963267948966;
// The network's tolerance: the fit refuses a face that leaves a curve by more.
constexpr double kNetworkTolerance = 1.0e-3;

g::PathCurve line(const std::string& name, gp_Pnt a, gp_Pnt b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A quarter arc of radius `r` about `center` in the plane x = center.X(),
// from center - (0, r, 0) to center + (0, 0, r): leaving along +Z, arriving
// along +Y.
g::PathCurve quarter(const std::string& name, gp_Pnt center, double r) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = center;
  piece.curve.normal = gp_Dir(-1, 0, 0);
  piece.curve.x_axis = gp_Dir(0, -1, 0);
  piece.curve.major = r;
  piece.curve.minor = r;
  piece.curve.first = 0.0;
  piece.curve.last = kHalfPi;
  return piece;
}

g::BoundaryCurve boundary(const g::Path& pieces, const gp_Pln& plane) {
  g::BoundaryCurve curve;
  curve.kind = g::BoundaryCurve::Kind::Curves;
  curve.curves = pieces;
  curve.plane = plane;
  return curve;
}

// A reported chain in the plane x: up `rise` from (x, 0, 0), a quarter arc
// of radius `r`, then along +Y to y = `to`; tangent at both joins.
g::BoundaryCurve tangent_chain(double x, double rise, double r, double to) {
  return boundary({line("c1", gp_Pnt(x, 0, 0), gp_Pnt(x, 0, rise)), quarter("c2", gp_Pnt(x, r, rise), r),
                   line("c3", gp_Pnt(x, r, rise + r), gp_Pnt(x, to, rise + r))},
                  gp_Pln(gp_Pnt(x, 0, 0), gp_Dir(1, 0, 0)));
}

// The same without the arc: up `rise`, then along +Y at a right angle.
g::BoundaryCurve cornered_chain(double x, double rise, double to) {
  return boundary({line("c1", gp_Pnt(x, 0, 0), gp_Pnt(x, 0, rise)), line("c2", gp_Pnt(x, 0, rise), gp_Pnt(x, to, rise))},
                  gp_Pln(gp_Pnt(x, 0, 0), gp_Dir(1, 0, 0)));
}

std::vector<g::BoundaryCurve> one_way() { return {tangent_chain(0, 30, 10, 40), tangent_chain(80, 25, 20, 50)}; }

std::vector<g::BoundaryCurve> crossing() {
  return {boundary({line("c4", gp_Pnt(0, 0, 0), gp_Pnt(80, 0, 0))}, gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1))),
          boundary({line("c5", gp_Pnt(0, 40, 40), gp_Pnt(80, 50, 45))}, gp_Pln(gp_Pnt(0, 40, 40), gp_Dir(0, -1, 2)))};
}

// Points along the network's four curves, `steps` + 1 along each piece.
std::vector<gp_Pnt> along_curves(int steps) {
  std::vector<gp_Pnt> points;
  const auto chain = [&](double x, double rise, double r, double to) {
    for (int i = 0; i <= steps; ++i) {
      const double t = static_cast<double>(i) / steps;
      const double a = kHalfPi * t;
      points.emplace_back(x, 0.0, rise * t);
      points.emplace_back(x, r - r * std::cos(a), rise + r * std::sin(a));
      points.emplace_back(x, r + (to - r) * t, rise + r);
    }
  };
  chain(0, 30, 10, 40);
  chain(80, 25, 20, 50);
  for (int i = 0; i <= steps; ++i) {
    const double t = static_cast<double>(i) / steps;
    points.emplace_back(80.0 * t, 0.0, 0.0);
    points.emplace_back(80.0 * t, 40.0 + 10.0 * t, 40.0 + 5.0 * t);
  }
  return points;
}

double distance_to(const gp_Pnt& p, const TopoDS_Shape& shape) {
  BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(p).Vertex(), shape);
  return measure.IsDone() ? measure.Value() : 1.0e9;
}

GeomAbs_Shape continuity_of(const g::Shape& sheet) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(sheet.face(0)));
  return surface.IsNull() ? GeomAbs_C0 : surface->Continuity();
}

int solids_of(const g::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// 5 x 5 points of the sheet's one face, from a tenth of its parameter range
// to nine tenths.
std::vector<gp_Pnt> points_inside(const g::Shape& sheet) {
  const TopoDS_Face& face = sheet.face(0);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  std::vector<gp_Pnt> points;
  for (int i = 0; i < 5; ++i) {
    for (int j = 0; j < 5; ++j) {
      const double u = u0 + (u1 - u0) * (0.1 + 0.2 * i);
      const double v = v0 + (v1 - v0) * (0.1 + 0.2 * j);
      points.push_back(surface->Value(u, v));
    }
  }
  return points;
}

// The shell's cavity recovery refused (MITCAD_TEST_OCCT_REFUSES="shell
// cavity") while this lives: the wall is the geometry kernel's or none.
struct CavityRefused {
  CavityRefused() { set("shell cavity"); }
  ~CavityRefused() { set(nullptr); }
  CavityRefused(const CavityRefused&) = delete;
  CavityRefused& operator=(const CavityRefused&) = delete;

private:
  static void set(const char* what) {
#ifdef _WIN32
    _putenv_s("MITCAD_TEST_OCCT_REFUSES", what != nullptr ? what : "");
#else
    if (what != nullptr) {
      setenv("MITCAD_TEST_OCCT_REFUSES", what, 1);
    } else {
      unsetenv("MITCAD_TEST_OCCT_REFUSES");
    }
#endif
  }
};

// The thickened network `thick` (F10, `thickness` on the side its face's
// normal points to), hollowed with a wall of 0.5 mm inside, its front face
// removed. The floor is the network's face thickened by 0.5 mm and the four
// sides 0.5 mm of what is above it. A face of area A and integral of the
// mean curvature M thickens by t to A t + M t^2 (the third term is far
// smaller), so M is (V - A t) / t^2 of the solid of volume V.
void check_shell_of_the_thickened(const g::Shape& network, const g::Shape& thick, double thickness) {
  constexpr double wall = 0.5;
  g::ShellSpec spec;
  spec.faces = {"F10:front(F2:boundary)"};
  spec.inside = wall;
  g::ShapePtr shell;
  try {
    const CavityRefused refused;
    shell = g::shell("F14", thick, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "shell of the thickened network: %s\n", error.what());
  }
  CHECK(shell != nullptr);
  if (!shell) {
    return;
  }
  CHECK(solids_of(*shell) == 1);
  CHECK(BRepCheck_Analyzer(shell->occt()).IsValid());
  // A part of the body left solid would be a note.
  CHECK(shell->notes().empty());
  const double area = g::mass_properties(network).area;
  const double bend = (g::volume(thick) - area * thickness) / (thickness * thickness);
  // The two chains and the two lines between their ends.
  const double around = (30.0 + 10.0 * kHalfPi + 30.0) + (25.0 + 20.0 * kHalfPi + 30.0) + 80.0 + std::sqrt(6525.0);
  const double expected = area * wall + bend * wall * wall + around * wall * (thickness - wall);
  const double volume = g::volume(*shell);
  std::printf("shelled with a wall of 0.5 mm: volume %.3f mm3 (floor and sides: %.3f)\n", volume, expected);
  // The sides' overlap at the four corners and their bends are under 0.3 %.
  CHECK(std::abs(volume - expected) <= 0.01 * expected);
}

void test_a_network_through_tangent_chains_offsets_and_thickens() {
  const g::ShapePtr network = g::boundary_network("F2", one_way(), crossing());
  CHECK(network->face_count() == 1);
  CHECK(BRepCheck_Analyzer(network->occt()).IsValid());
  const GeomAbs_Shape continuity = continuity_of(*network);
  std::printf("the network's face: continuity %d (0 is C0)\n", static_cast<int>(continuity));
  CHECK(continuity != GeomAbs_C0);
  double worst = 0.0;
  for (const gp_Pnt& p : along_curves(16)) {
    worst = std::max(worst, distance_to(p, network->occt()));
  }
  std::printf("the four curves lie up to %g mm off the face\n", worst);
  CHECK(worst <= kNetworkTolerance);

  // The areas at 0, 1 and 2 mm along the normals, for the wall below.
  std::vector<double> areas = {g::mass_properties(*network).area};
  const std::vector<gp_Pnt> inside = points_inside(*network);
  for (const double distance : {0.01, 1.0, 2.0}) {
    g::ShapePtr offset;
    try {
      offset = g::offset_surface("F3", *network, {}, distance, false);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "offset by %g mm: %s\n", distance, error.what());
    }
    CHECK(offset != nullptr);
    if (offset) {
      CHECK(offset->face_count() == 1);
      CHECK(BRepCheck_Analyzer(offset->occt()).IsValid());
      double off = 0.0;
      for (const gp_Pnt& p : inside) {
        off = std::max(off, std::abs(distance_to(p, offset->occt()) - distance));
      }
      std::printf("offset by %g mm: up to %.3g mm nearer or farther\n", distance, off);
      CHECK(off <= 1.0e-4);
      if (distance >= 1.0) {
        areas.push_back(g::mass_properties(*offset).area);
      }
    }
  }

  g::ShapePtr thick;
  try {
    thick = g::thicken("F10", *network, 2.0, false);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "thicken by 2 mm: %s\n", error.what());
  }
  CHECK(thick != nullptr);
  if (thick) {
    const double volume = g::volume(*thick);
    std::printf("thickened by 2 mm: %d solids, volume %.6f mm3\n", solids_of(*thick), volume);
    CHECK(solids_of(*thick) == 1);
    CHECK(BRepCheck_Analyzer(thick->occt()).IsValid());
    // The wall is what the sheet sweeps along its normals, and a parallel
    // sheet's area is quadratic in its distance: Simpson's rule over the
    // areas at 0, 1 and 2 mm is exact.
    CHECK(areas.size() == 3);
    if (areas.size() == 3) {
      const double swept = (areas[0] + 4.0 * areas[1] + areas[2]) / 3.0;
      std::printf("the volume between the sheets: %.6f mm3 (areas %.6f, %.6f, %.6f)\n", swept,
                  areas[0], areas[1], areas[2]);
      CHECK_NEAR_TOL(volume, swept, 1e-3);
    }
    check_shell_of_the_thickened(*network, *thick, 2.0);
  }
}

void test_chains_with_a_corner_keep_it_and_are_refused_for_their_crease() {
  const g::ShapePtr cornered = g::boundary_network("F6", {cornered_chain(0, 30, 40), cornered_chain(80, 25, 50)}, {});
  CHECK(cornered->face_count() == 1);
  // The corner is the curves' own: the face stays C0 there.
  CHECK(continuity_of(*cornered) == GeomAbs_C0);
  const auto crease_not_curvature = [](const char* what, auto&& run) {
    try {
      run();
      std::fprintf(stderr, "%s: no error, expected one about a crease\n", what);
      CHECK(false);
    } catch (const std::exception& error) {
      const std::string message = error.what();
      std::printf("%s: %s\n", what, message.c_str());
      CHECK(message.find("crease") != std::string::npos);
      CHECK(message.find("tightly curved") == std::string::npos);
      CHECK(message.find("F6:boundary") != std::string::npos);
    }
  };
  crease_not_curvature("offset surface", [&] { g::offset_surface("F7", *cornered, {}, 0.01, false); });
  crease_not_curvature("thicken", [&] { g::thicken("F8", *cornered, 2.0, false); });
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(boundary_tangent_chains) {
  test::guarded("test_a_network_through_tangent_chains_offsets_and_thickens",
                test::test_a_network_through_tangent_chains_offsets_and_thickens);
  test::guarded("test_chains_with_a_corner_keep_it_and_are_refused_for_their_crease",
                test::test_chains_with_a_corner_keep_it_and_are_refused_for_their_crease);
  if (test::failures == 0) {
    std::puts("test_boundary_tangent_chains: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
