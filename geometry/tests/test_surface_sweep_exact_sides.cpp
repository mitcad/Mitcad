// SPDX-License-Identifier: MIT
// Surface Sweep along a path in no plane whose frames are carried along it
// (mitcad#5971, after the solid sweep's mitcad#5958): a line down the Z axis,
// a quarter turn of an arc, a Blend Curve of degree 5 with straight ends
// and a skew line. The sides along the lines and the arc lie on their exact
// surfaces and only the blend's are B-splines, one side per piece of the
// path and curve: a circle about the path sweeps a cylinder along each line
// and a torus along the arc; an open polyline of three lines sweeps planes
// along the lines and a plane, a cylinder and a cone along the arc. The
// sheets are valid, the circle's tube holds the circle's length times the
// path's, and the sides keep their names. Unchanged: the parallel
// orientation and a path in one plane (their sides as the pipe shell built
// them, their names as before).

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kArea = 1e-3; // relative

gp_Pnt along(const gp_Pnt& p, const gp_Vec& d, double s) { return p.Translated(d * s); }

PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A quarter turn of radius 20 about `center` (axis `normal`) from the
// direction `x` on.
PathCurve quarter(const std::string& name, const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = center;
  piece.curve.normal = normal;
  piece.curve.x_axis = x;
  piece.curve.major = 20.0;
  piece.curve.minor = 20.0;
  piece.curve.first = 0.0;
  piece.curve.last = kPi / 2.0;
  return piece;
}

// Blend Curve's poles for Curvature at both ends (degree 5, one Bezier
// span, its legs a fifth of the gap): from `a`, running along `a_dir`, to
// `b`, whose line runs on along `-b_dir`. Its ends run straight.
PathCurve blend(const gp_Pnt& a, const gp_Vec& a_dir, const gp_Pnt& b, const gp_Vec& b_dir) {
  const double s = a.Distance(b) / 5.0;
  PathCurve piece;
  piece.name = "F4:curve1";
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = 5;
  piece.curve.poles = {a, along(a, a_dir, s), along(a, a_dir, 2.0 * s), along(b, b_dir, 2.0 * s), along(b, b_dir, s),
                       b};
  for (std::size_t i = 0; i < 12; ++i) {
    piece.curve.knots.push_back(i < 6 ? 0.0 : 1.0);
  }
  return piece;
}

// The path in no plane: a line down the Z axis from (0, 0, 40) to the
// origin, a quarter turn in the XZ plane to (20, 0, -20) running along +X,
// a Blend Curve from there to the end of a skew line, and that line.
Path line_arc_blend() {
  const gp_Pnt b(70, 40, -50);
  const gp_Vec b_dir(gp_Dir(-40, 0, 10));
  return {line("F3:c1", gp_Pnt(0, 0, 40), gp_Pnt(0, 0, 0)),
          quarter("F3:c2", gp_Pnt(20, 0, 0), gp_Dir(0, -1, 0), gp_Dir(-1, 0, 0)),
          blend(gp_Pnt(20, 0, -20), gp_Vec(1, 0, 0), b, b_dir), line("F3:c3", b, along(b, -b_dir, 30.0))};
}

// A path in no plane that never runs level (along which a level circle
// moved in the parallel orientation sweeps a tube): the line down the Z
// axis, a blend from its end to the end of a skew line running down along
// (1, 0, -4), and that line.
Path steep() {
  const gp_Pnt b(20, 10, -60);
  const gp_Vec b_dir(gp_Dir(-1, 0, 4));
  return {line("F3:c1", gp_Pnt(0, 0, 40), gp_Pnt(0, 0, 0)), blend(gp_Pnt(0, 0, 0), gp_Vec(0, 0, -1), b, b_dir),
          line("F3:c3", b, along(b, -b_dir, 30.0))};
}

// The same turn in one plane: the line, the quarter turn and a line on
// along +X.
Path line_arc_line() {
  return {line("F3:c1", gp_Pnt(0, 0, 40), gp_Pnt(0, 0, 0)),
          quarter("F3:c2", gp_Pnt(20, 0, 0), gp_Dir(0, -1, 0), gp_Dir(-1, 0, 0)),
          line("F3:c3", gp_Pnt(20, 0, -20), gp_Pnt(60, 0, -20))};
}

// The sketch's plane at the path's start, square to it.
const gp_Pln kPlane(gp_Pnt(0, 0, 40), gp_Dir(0, 0, 1));

// A circle of radius 3 about the path's start in the sketch's plane.
Path circle_chain() {
  PathCurve piece;
  piece.name = "c20";
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, 40);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = 3.0;
  piece.curve.minor = 3.0;
  piece.curve.closed = true;
  return {piece};
}

// An open polyline in the sketch's plane beside the path's start: a line
// along X, one along Y and one at a slant. At the arc's start (z = 0, the
// plane through the arc's axis, the line along Y through (20, 0, 0)) the
// first is square to the axis (a plane about it), the second along it (a
// cylinder) and the third crosses it (a cone).
Path polyline_chain() {
  return {line("c21", gp_Pnt(-3, 2, 40), gp_Pnt(3, 2, 40)), line("c22", gp_Pnt(3, 2, 40), gp_Pnt(3, -2, 40)),
          line("c23", gp_Pnt(3, -2, 40), gp_Pnt(0, -4, 40))};
}

double length_of(const Path& path) {
  return mitcad::geometry::detail::Spine(mitcad::geometry::detail::path_wire(path)).length();
}

double area_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

int named(const Shape& shape, const std::string& name) { return static_cast<int>(shape.find_faces(name).size()); }

// The faces' surface types by the piece of the path each runs along (where
// its middle lies nearest the path).
std::vector<std::vector<GeomAbs_SurfaceType>> sides_by_piece(const Shape& shape, const Path& path, int& faces) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  std::vector<std::vector<GeomAbs_SurfaceType>> by_piece(static_cast<std::size_t>(spine.edge_count()));
  faces = 0;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    ++faces;
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    const double s = spine.nearest(middle);
    int piece = spine.edge_count() - 1;
    for (int i = 0; i + 1 < spine.edge_count(); ++i) {
      if (s <= spine.edge_start(i) + spine.edge_length(i)) {
        piece = i;
        break;
      }
    }
    by_piece[static_cast<std::size_t>(piece)].push_back(surface.GetType());
  }
  return by_piece;
}

// Whether a piece has `count` sides, each of one of the types `types`.
bool sides_are(const std::vector<GeomAbs_SurfaceType>& sides, std::size_t count,
               const std::vector<GeomAbs_SurfaceType>& types) {
  if (sides.size() != count) {
    return false;
  }
  for (const GeomAbs_SurfaceType type : sides) {
    bool known = false;
    for (const GeomAbs_SurfaceType allowed : types) {
      known = known || type == allowed;
    }
    if (!known) {
      return false;
    }
  }
  return true;
}

void print_types(const char* what, const std::vector<std::vector<GeomAbs_SurfaceType>>& by_piece) {
  for (std::size_t i = 0; i < by_piece.size(); ++i) {
    std::string types;
    for (const GeomAbs_SurfaceType type : by_piece[i]) {
      types += " " + std::to_string(static_cast<int>(type));
    }
    std::fprintf(stderr, "%s: piece %zu, surface types%s\n", what, i, types.c_str());
  }
}

// The exact sides' trace ("sweep-trace:" lines on the standard error: each
// side's surface and distance, and why a side was left as built) on or off.
void trace_sweep(bool on) {
#ifdef _WIN32
  _putenv_s("MITCAD_SWEEP_TRACE", on ? "1" : "");
#else
  if (on) {
    setenv("MITCAD_SWEEP_TRACE", "1", 1);
  } else {
    unsetenv("MITCAD_SWEEP_TRACE");
  }
#endif
}

ShapePtr swept(const char* what, const Path& chain, const Path& path, SweepOrientation orientation) {
  // (On the standard error, so that the trace and the failed checks below
  // come after the case's name.)
  std::fprintf(stderr, "case: %s\n", what);
  try {
    return sweep_sheet("F7", {chain}, path, kPlane, 1.0, 0.0, orientation);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  return nullptr;
}

// Along the line, arc and blend in no plane (the frames carried along it).
void test_exact_sides() {
  const Path path = line_arc_blend();
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  CHECK(spine.edge_count() == 4);
  CHECK(!spine.plane_normal());
  CHECK(mitcad::geometry::detail::carried_mode(spine).has_value());
  const double length = length_of(path);
  const std::vector<GeomAbs_SurfaceType> cylinders{GeomAbs_Cylinder};
  const std::vector<GeomAbs_SurfaceType> tori{GeomAbs_Torus};
  const std::vector<GeomAbs_SurfaceType> planes{GeomAbs_Plane};
  const std::vector<GeomAbs_SurfaceType> about_axis{GeomAbs_Plane, GeomAbs_Cylinder, GeomAbs_Cone};
  const std::vector<GeomAbs_SurfaceType> splines{GeomAbs_BSplineSurface};
  // (With the trace on, the log says for each side which surface it was
  // checked against and why one stayed a B-spline.)
  trace_sweep(true);

  // A circle: a tube, a cylinder along each line and a torus along the arc.
  {
    const char* what = "circle along a line, an arc and a blend";
    const ShapePtr sheet = swept(what, circle_chain(), path, SweepOrientation::Perpendicular);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
      CHECK_NEAR_TOL(area_of(*sheet), 2.0 * kPi * 3.0 * length, kArea);
      int faces = 0;
      const auto by_piece = sides_by_piece(*sheet, path, faces);
      print_types(what, by_piece);
      CHECK(faces == 4);
      CHECK(sides_are(by_piece[0], 1, cylinders));
      CHECK(sides_are(by_piece[1], 1, tori));
      CHECK(sides_are(by_piece[2], 1, splines));
      CHECK(sides_are(by_piece[3], 1, cylinders));
      // One side per piece of the path, named after the curve.
      CHECK(named(*sheet, "F7:side(c20)") == 4);
    }
  }

  // An open polyline: planes along the lines; a plane, a cylinder and a
  // cone about the arc's axis along the arc.
  {
    const char* what = "polyline along a line, an arc and a blend";
    const ShapePtr sheet = swept(what, polyline_chain(), path, SweepOrientation::Perpendicular);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
      int faces = 0;
      const auto by_piece = sides_by_piece(*sheet, path, faces);
      print_types(what, by_piece);
      CHECK(faces == 12);
      CHECK(sides_are(by_piece[0], 3, planes));
      CHECK(sides_are(by_piece[1], 3, about_axis));
      CHECK(sides_are(by_piece[2], 3, splines));
      CHECK(sides_are(by_piece[3], 3, planes));
      // Along the arc each kind once: the line along X sweeps a plane, the
      // one along Y a cylinder and the slanted one a cone.
      int plane = 0;
      int cylinder = 0;
      int cone = 0;
      for (const GeomAbs_SurfaceType type : by_piece[1]) {
        plane += type == GeomAbs_Plane ? 1 : 0;
        cylinder += type == GeomAbs_Cylinder ? 1 : 0;
        cone += type == GeomAbs_Cone ? 1 : 0;
      }
      CHECK(plane == 1);
      CHECK(cylinder == 1);
      CHECK(cone == 1);
      for (const char* name : {"F7:side(c21)", "F7:side(c22)", "F7:side(c23)"}) {
        CHECK(named(*sheet, name) == 4);
      }
    }
  }
  trace_sweep(false);
}

// Unchanged: in the parallel orientation the sides are the pipe shell's
// (the curves keep their direction: no frames are carried), and along a
// path in one plane the binormal mode's; their names as before.
void test_unchanged() {
  {
    const char* what = "circle along a steep path in no plane, parallel";
    const Path path = steep();
    const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
    CHECK(!spine.plane_normal());
    const ShapePtr sheet = swept(what, circle_chain(), path, SweepOrientation::Parallel);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
      int faces = 0;
      const auto by_piece = sides_by_piece(*sheet, path, faces);
      print_types(what, by_piece);
      CHECK(faces == 3);
      CHECK(named(*sheet, "F7:side(c20)") == 3);
    }
  }
  {
    const char* what = "circle along a line, an arc and a line in one plane";
    const Path path = line_arc_line();
    const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
    CHECK(spine.plane_normal().has_value());
    const ShapePtr sheet = swept(what, circle_chain(), path, SweepOrientation::Perpendicular);
    CHECK(sheet != nullptr);
    if (sheet) {
      CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
      CHECK_NEAR_TOL(area_of(*sheet), 2.0 * kPi * 3.0 * length_of(path), kArea);
      int faces = 0;
      const auto by_piece = sides_by_piece(*sheet, path, faces);
      print_types(what, by_piece);
      CHECK(faces == 3);
      CHECK(named(*sheet, "F7:side(c20)") == 3);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(surface_sweep_exact_sides) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("exact sides", test::test_exact_sides);
  test::guarded("unchanged", test::test_unchanged);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("surface sweep exact sides: all checks passed\n");
  return 0;
}
