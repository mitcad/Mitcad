// SPDX-License-Identifier: MIT
// Sweeps and pipes along paths in no plane that run straight at a point
// (mitcad#3489, GitHub #1178): a Blend Curve between the ends of two skew
// lines, Curvature (or Tangent of degree 5) at its ends, starts and ends
// straight, where the Frenet frame is not defined; the corrected Frenet
// frame jumped beside such an end and a perpendicular Sweep at End Scale 1
// failed with "the profile could not be swept along the path", while 0.99
// (a varied sweep, along frames carried without twisting) built. Here the
// blend's poles are made as Blend Curve makes them (one Bezier span of
// degree 5, its legs a fifth of the gap, the first three and the last three
// poles in line), a square of side 6 turned 45 degrees about the path (a
// diamond) at its start: at End Scale 1 the sweep is a valid solid holding
// the square's area times the path's length within 0.1 %, its end cap the
// whole square square to the path's end; at 0.99 it tapers (the end cap
// 0.99^2 of the square). The same as Pipe (square, hollow square, circle).
// And round bars along a path whose normal turns over within a fraction of a
// mm (mitcad#8094).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kSide = 6.0;     // the square profile's side
constexpr double kVolume = 1e-3;  // relative

// One Bezier span of the poles as a path curve.
ModelCurve bezier(const std::vector<gp_Pnt>& poles) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = static_cast<int>(poles.size()) - 1;
  curve.poles = poles;
  for (std::size_t i = 0; i < 2 * poles.size(); ++i) {
    curve.knots.push_back(i < poles.size() ? 0.0 : 1.0);
  }
  return curve;
}

gp_Pnt along(const gp_Pnt& p, const gp_Vec& d, double s) { return p.Translated(d * s); }

// The ends a blend joins: the end of a line at `a` running along `a_dir`
// (outward from the line's end) and the end of one at `b` (`b_dir` outward
// from it, into the gap).
struct Gap {
  gp_Pnt a;
  gp_Vec a_dir;
  gp_Pnt b;
  gp_Vec b_dir;
};

// Blend Curve's poles: degree 5 for a Curvature end (a line's curvature
// is none, so its second pole lies on the tangent), degree 3 for Tangent at
// both ends.
ModelCurve blend(const Gap& gap, bool curvature) {
  const double length = gap.a.Distance(gap.b);
  if (!curvature) {
    const double s = length / 3.0;
    return bezier({gap.a, along(gap.a, gap.a_dir, s), along(gap.b, gap.b_dir, s), gap.b});
  }
  const double s = length / 5.0;
  return bezier({gap.a, along(gap.a, gap.a_dir, s), along(gap.a, gap.a_dir, 2.0 * s), along(gap.b, gap.b_dir, 2.0 * s),
                 along(gap.b, gap.b_dir, s), gap.b});
}

// Two skew lines: one coming down the Z axis to the origin, one ending at
// (70, 40, -50) whose run continues back along +X and a little down.
Gap skew_gap() {
  return {gp_Pnt(0, 0, 0), gp_Vec(0, 0, -1), gp_Pnt(70, 40, -50), gp_Vec(gp_Dir(-40, 0, 10))};
}

double length_of(const Path& path) {
  return mitcad::geometry::detail::Spine(mitcad::geometry::detail::path_wire(path)).length();
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The planar face whose centre lies nearest to `near`: its area and its
// normal (none without a planar face).
struct Cap {
  double area = 0.0;
  double off = std::numeric_limits<double>::infinity();
  std::optional<gp_Dir> normal;
};

Cap cap_at(const Shape& shape, const gp_Pnt& near) {
  Cap best;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const double off = props.CentreOfMass().Distance(near);
    if (off < best.off) {
      best.off = off;
      best.area = props.Mass();
      best.normal = surface.Plane().Axis().Direction();
    }
  }
  return best;
}

// A square of side `side` about the frame's origin, turned 45 degrees (a
// diamond, as the reported profile), with a square hole of side `hole`
// when that is not 0.
Region diamond(double side, double hole) {
  Region region = rectangle_region(-side / 2.0, -side / 2.0, side, side);
  if (hole > 0.0) {
    region.loops.push_back(rectangle_region(-hole / 2.0, -hole / 2.0, hole, hole).loops.front());
  }
  region.name = "r1";
  int name = 10;
  for (Loop& loop : region.loops) {
    for (Segment& segment : loop.segments) {
      segment.name = "c" + std::to_string(name++);
    }
  }
  return region;
}

// The profile's frame at arc length `s` along the path: square to it, its
// x axis turned 45 degrees from any normal (a diamond about the path).
Frame frame_at(const Path& path, double s) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  const gp_Dir t = spine.tangent(s);
  const gp_Dir n = mitcad::geometry::detail::any_normal(t);
  const gp_Dir m = t.Crossed(n);
  Frame frame;
  frame.origin = spine.point(s);
  frame.x_axis = gp_Dir(gp_Vec(n) + gp_Vec(m));
  frame.y_axis = t.Crossed(frame.x_axis);
  return frame;
}

SweepSpec sweep_along(const Path& path, double scale, double hole = 0.0, double at = 0.0) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = frame_at(path, at);
  spec.regions = {diamond(kSide, hole)};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  spec.scale = scale;
  return spec;
}

// The path's end point and its tangent there.
std::pair<gp_Pnt, gp_Dir> end_of(const Path& path) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  return {spine.point(spine.length()), spine.tangent(spine.length())};
}

// Swept at End Scale 1: a valid solid of the profile's area times the
// path's length, its end cap the whole profile square to the path.
void check_untapered(const char* what, const Path& path, double hole = 0.0, double at = 0.0) {
  ShapePtr swept;
  try {
    swept = sweep(sweep_along(path, 1.0, hole, at));
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(swept != nullptr);
  if (!swept) {
    return;
  }
  const double area = kSide * kSide - hole * hole;
  const double length = length_of(path);
  CHECK(valid(*swept));
  CHECK_NEAR_TOL(volume_of(*swept), area * length, kVolume);
  const auto [end, tangent] = end_of(path);
  const Cap cap = cap_at(*swept, end);
  CHECK(cap.normal.has_value());
  CHECK(cap.off < 1e-3);
  CHECK_NEAR_TOL(cap.area, area, 1e-6);
  if (cap.normal) {
    CHECK(cap.normal->IsParallel(tangent, 1e-4));
  }
  std::printf("%s: volume %.4f of %.4f, end cap %.6f\n", what, volume_of(*swept), area * length, cap.area);
}

// The reported case: a Blend Curve of degree 5 between skew lines. Its
// Frenet frame is not defined at its ends; at End Scale 1 it builds,
// untapered, and at 0.99 it tapers.
void test_reported_blend() {
  const Path path{{"F3:curve1", blend(skew_gap(), true)}};
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  CHECK(!spine.plane_normal());
  CHECK(mitcad::geometry::detail::frenet_undefined(spine));
  CHECK(mitcad::geometry::detail::carried_mode(spine).has_value());
  check_untapered("blend of degree 5, End Scale 1", path);
  // At 0.99 as before: tapered, the end cap 0.99^2 of the square.
  const ShapePtr tapered = sweep(sweep_along(path, 0.99));
  CHECK(valid(*tapered));
  const Cap cap = cap_at(*tapered, end_of(path).first);
  CHECK_NEAR_TOL(cap.area, kSide * kSide * 0.99 * 0.99, 1e-4);
  CHECK(volume_of(*tapered) < kSide * kSide * length_of(path));
  CHECK(volume_of(*tapered) > kSide * kSide * 0.99 * 0.99 * length_of(path));
}

// Pipe along the reported blend: square, hollow square and circle.
void test_pipes() {
  const Path path{{"F3:curve1", blend(skew_gap(), true)}};
  const double length = length_of(path);
  const struct {
    const char* what;
    PipeSection section;
    double thickness;
    double area;
  } cases[] = {
      {"square pipe", PipeSection::Square, 0.0, kSide * kSide},
      {"hollow square pipe", PipeSection::Square, 1.0, kSide * kSide - (kSide - 2.0) * (kSide - 2.0)},
      {"round pipe", PipeSection::Circular, 0.0, kPi * kSide * kSide / 4.0},
  };
  for (const auto& c : cases) {
    PipeSpec spec;
    spec.feature = "F6";
    spec.path = path;
    spec.section = c.section;
    spec.size = kSide;
    spec.thickness = c.thickness;
    ShapePtr piped;
    try {
      piped = pipe(spec);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s: %s\n", c.what, error.what());
    }
    CHECK(piped != nullptr);
    if (piped) {
      CHECK(valid(*piped));
      CHECK_NEAR_TOL(volume_of(*piped), c.area * length, kVolume);
    }
  }
}

// (mitcad#5958) A path in no plane of a line down the Z axis to the origin,
// a quarter turn of radius 20 in the XZ plane to (20, 0, -20) running along
// +X, a Blend Curve of degree 5 from there to the end of a skew line (its
// ends straight: the frames are carried along the path), and that line.
Path line_arc_blend() {
  ModelCurve down;
  down.kind = ModelCurveKind::Line;
  down.start = gp_Pnt(0, 0, 40);
  down.end = gp_Pnt(0, 0, 0);
  ModelCurve turn;
  turn.kind = ModelCurveKind::Conic;
  turn.center = gp_Pnt(20, 0, 0);
  turn.normal = gp_Dir(0, -1, 0);
  turn.x_axis = gp_Dir(-1, 0, 0);
  turn.major = 20.0;
  turn.minor = 20.0;
  turn.first = 0.0;
  turn.last = kPi / 2.0;
  const Gap gap{gp_Pnt(20, 0, -20), gp_Vec(1, 0, 0), gp_Pnt(70, 40, -50), gp_Vec(gp_Dir(-40, 0, 10))};
  ModelCurve away;
  away.kind = ModelCurveKind::Line;
  away.start = gap.b;
  away.end = along(gap.b, -gap.b_dir, 30.0);
  return {{"F3:c1", down}, {"F3:c2", turn}, {"F4:curve1", blend(gap, true)}, {"F3:c3", away}};
}

// A circle of radius `radius` about the frame's origin.
Region round_profile(double radius) {
  Region region = circle_region(0.0, 0.0, radius);
  region.name = "r1";
  int name = 10;
  for (Loop& loop : region.loops) {
    for (Segment& segment : loop.segments) {
      segment.name = "c" + std::to_string(name++);
    }
  }
  return region;
}

// The side faces' surface types by the piece of the path each runs along
// (where its middle lies nearest the path), the caps (planes at the path's
// ends) apart.
struct Sides {
  int faces = 0;
  int caps = 0;
  std::vector<std::vector<GeomAbs_SurfaceType>> by_piece;
};

Sides sides_of(const Shape& shape, const Path& path) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  Sides out;
  out.by_piece.resize(static_cast<std::size_t>(spine.edge_count()));
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    ++out.faces;
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    if (surface.GetType() == GeomAbs_Plane &&
        std::min(middle.Distance(spine.point(0.0)), middle.Distance(spine.point(spine.length()))) < 1e-6) {
      ++out.caps;
      continue;
    }
    const double s = spine.nearest(middle);
    int piece = spine.edge_count() - 1;
    for (int i = 0; i + 1 < spine.edge_count(); ++i) {
      if (s <= spine.edge_start(i) + spine.edge_length(i)) {
        piece = i;
        break;
      }
    }
    out.by_piece[static_cast<std::size_t>(piece)].push_back(surface.GetType());
  }
  return out;
}

// The sides' types by piece in words, as "cylinder | torus | bspline |
// cylinder", for the log.
std::string sides_text(const Sides& sides) {
  std::string text;
  for (std::size_t piece = 0; piece < sides.by_piece.size(); ++piece) {
    if (piece > 0) {
      text += " | ";
    }
    for (std::size_t i = 0; i < sides.by_piece[piece].size(); ++i) {
      if (i > 0) {
        text += ", ";
      }
      switch (sides.by_piece[piece][i]) {
      case GeomAbs_Plane:
        text += "plane";
        break;
      case GeomAbs_Cylinder:
        text += "cylinder";
        break;
      case GeomAbs_Cone:
        text += "cone";
        break;
      case GeomAbs_Torus:
        text += "torus";
        break;
      case GeomAbs_BSplineSurface:
        text += "bspline";
        break;
      default:
        text += "other";
        break;
      }
    }
  }
  return text;
}

// (mitcad#5958) The exact sides' trace ("sweep-trace:" lines on the
// standard error: each side's surface and distance, and why a side was left
// as built) on or off.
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

// A cylinder of radius 1 cut across the swept body through the first line
// (along X at z = 20): a valid solid, smaller by the cylinder's part inside
// the body, `expected`.
void check_cut_across_line(const char* what, const Shape& swept, double expected) {
  const TopoDS_Shape tool =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-10, 0, 20), gp_Dir(1, 0, 0)), 1.0, 20.0).Shape();
  BRepAlgoAPI_Cut cut(swept.occt(), tool);
  CHECK(cut.IsDone());
  if (!cut.IsDone()) {
    return;
  }
  CHECK(BRepCheck_Analyzer(cut.Shape()).IsValid());
  GProp_GProps before;
  BRepGProp::VolumeProperties(swept.occt(), before);
  GProp_GProps after;
  BRepGProp::VolumeProperties(cut.Shape(), after);
  const double taken = before.Mass() - after.Mass();
  CHECK_NEAR_TOL(taken, expected, 1e-3);
  std::printf("%s: the cut takes %.4f mm3 of %.4f\n", what, taken, expected);
}

// (mitcad#5958) Swept along a line, an arc and a blend in no plane (the
// frames carried along it), the sides along the lines and the arc lie on
// their exact surfaces and the blend's are B-splines, one side per piece of
// the path and profile edge: a circle about the path sweeps a cylinder along
// each line and a torus along the arc, a square planes along the lines and
// planes, cylinders or cones along the arc. The bodies are valid and hold
// the profile's area times the path's length, and a cylinder cut across the
// first line leaves a valid body, less what the cylinder has in the bar: for
// the circle the integral over -1..1 of 4 sqrt(9 - y^2) sqrt(1 - y^2) dy =
// 18.5840, for the square, whose diagonal lies along the cylinder, that of
// 4 (3 sqrt(2) - |y|) sqrt(1 - y^2) dy = 2 (3 sqrt(2) pi - 4 / 3).
void test_exact_sides() {
  const Path path = line_arc_blend();
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  CHECK(spine.edge_count() == 4);
  CHECK(!spine.plane_normal());
  CHECK(mitcad::geometry::detail::carried_mode(spine).has_value());
  const double length = length_of(path);
  const struct {
    const char* what;
    Region region;
    double area;
    double taken; // by a cylinder cut across the first line
    std::size_t edges;
    std::vector<GeomAbs_SurfaceType> straight;
    std::vector<GeomAbs_SurfaceType> round;
  } cases[] = {
      {"circle along a line, an arc and a blend", round_profile(3.0), kPi * 9.0, 18.5840, 1,
       {GeomAbs_Cylinder},
       {GeomAbs_Torus}},
      {"square along a line, an arc and a blend", diamond(kSide, 0.0), kSide * kSide,
       2.0 * (3.0 * std::sqrt(2.0) * kPi - 4.0 / 3.0), 4, {GeomAbs_Plane},
       {GeomAbs_Plane, GeomAbs_Cylinder, GeomAbs_Cone}},
  };
  // (With the trace on, the log says for each side which surface it was
  // checked against and why one stayed a B-spline.)
  trace_sweep(true);
  for (const auto& c : cases) {
    // (On the standard error too, so that the trace and the failed checks
    // below come after the case's name.)
    std::fprintf(stderr, "exact sides: %s\n", c.what);
    SweepSpec spec;
    spec.feature = "F5";
    spec.frame = frame_at(path, 0.0);
    spec.regions = {c.region};
    spec.path = path;
    spec.extent1 = 1.0;
    spec.extent2 = 1.0;
    spec.orientation = SweepOrientation::Perpendicular;
    ShapePtr swept;
    try {
      swept = sweep(spec);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s: %s\n", c.what, error.what());
    }
    CHECK(swept != nullptr);
    if (!swept) {
      continue;
    }
    CHECK(valid(*swept));
    CHECK_NEAR_TOL(volume_of(*swept), c.area * length, kVolume);
    const Sides sides = sides_of(*swept, path);
    CHECK(sides.faces == static_cast<int>(2 + 4 * c.edges));
    CHECK(sides.caps == 2);
    const std::vector<GeomAbs_SurfaceType> splines{GeomAbs_BSplineSurface};
    CHECK(sides_are(sides.by_piece[0], c.edges, c.straight));
    CHECK(sides_are(sides.by_piece[1], c.edges, c.round));
    CHECK(sides_are(sides.by_piece[2], c.edges, splines));
    CHECK(sides_are(sides.by_piece[3], c.edges, c.straight));
    std::fprintf(stderr, "exact sides: %s: %s\n", c.what, sides_text(sides).c_str());
    std::printf("%s: %d faces, volume %.4f of %.4f\n", c.what, sides.faces, volume_of(*swept), c.area * length);
    check_cut_across_line(c.what, *swept, c.taken);
  }
  // Pipe along the same path: a cylinder along each line, a torus along the
  // arc.
  std::fprintf(stderr, "exact sides: round pipe along a line, an arc and a blend\n");
  PipeSpec spec;
  spec.feature = "F6";
  spec.path = path;
  spec.section = PipeSection::Circular;
  spec.size = kSide;
  ShapePtr piped;
  try {
    piped = pipe(spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "round pipe along a line, an arc and a blend: %s\n", error.what());
  }
  CHECK(piped != nullptr);
  if (piped) {
    CHECK(valid(*piped));
    CHECK_NEAR_TOL(volume_of(*piped), kPi * kSide * kSide / 4.0 * length, kVolume);
    const Sides sides = sides_of(*piped, path);
    CHECK(sides.faces == 6);
    const std::vector<GeomAbs_SurfaceType> cylinders{GeomAbs_Cylinder};
    const std::vector<GeomAbs_SurfaceType> tori{GeomAbs_Torus};
    const std::vector<GeomAbs_SurfaceType> splines{GeomAbs_BSplineSurface};
    CHECK(sides_are(sides.by_piece[0], 1, cylinders));
    CHECK(sides_are(sides.by_piece[1], 1, tori));
    CHECK(sides_are(sides.by_piece[2], 1, splines));
    CHECK(sides_are(sides.by_piece[3], 1, cylinders));
    std::fprintf(stderr, "exact sides: round pipe: %s\n", sides_text(sides).c_str());
  }
  trace_sweep(false);
}

// (mitcad#8094, GitHub mitcad/Mitcad#2141) One Bezier span of degree 3 along X from
// -50 to 50 whose curvature runs evenly through a least one, `least` along Y,
// in the middle: (x, least x^2 / 2, 1e-4 x^3 / 6). Its normal turns a quarter
// turn within 2 least / 1e-4 of x.
Path over_through(double least) {
  const double y = least / 2.0;
  const double z = 1.0e-4 / 6.0;
  return {{"F3:curve1", bezier({gp_Pnt(-50.0, 2500.0 * y, -125000.0 * z),
                                gp_Pnt(-50.0 / 3.0, -2500.0 / 3.0 * y, 125000.0 * z),
                                gp_Pnt(50.0 / 3.0, -2500.0 / 3.0 * y, -125000.0 * z),
                                gp_Pnt(50.0, 2500.0 * y, 125000.0 * z)})}};
}

// (mitcad#8094) A path like the reported one, whose direction is given at the
// third point (core.join_overlap): a spline through four points beside a
// cylinder of radius 60, its direction given at the last, moved onto the
// cylinder's side through `count` + 1 points of it. It bends the other way
// near z = 120, where it runs nearly along the axis: its curvature falls to
// next to nothing and its Frenet normal turns over within a fraction of a mm.
Path beside_a_cylinder(int count) {
  const double places[4][2] = {{25.0, 8.0}, {-5.0, 60.0}, {-10.0, 120.0}, {-45.0, 190.0}};
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 4);
  for (int i = 0; i < 4; ++i) {
    points->SetValue(i + 1, gp_Pnt(places[i][0], 70.0, places[i][1]));
  }
  GeomAPI_Interpolate loose(points, false, 1.0e-9);
  loose.Perform();
  gp_Pnt start;
  gp_Vec first;
  loose.Curve()->D1(loose.Curve()->FirstParameter(), start, first);
  const gp_Vec last = gp_Vec(-1.3589, 0.0, 0.6004) * (1.0 / (std::hypot(1.3589, 0.6004) * 30.0));
  GeomAPI_Interpolate held(points, false, 1.0e-9);
  held.Load(first, last, true);
  held.Perform();
  const occ::handle<Geom_BSplineCurve> spline = held.Curve();
  NCollection_Array1<gp_Pnt> on(1, count + 1);
  for (int i = 0; i <= count; ++i) {
    const gp_Pnt point = spline->Value(spline->FirstParameter() +
                                       (spline->LastParameter() - spline->FirstParameter()) * i / count);
    const double out = 60.0 / std::hypot(point.X(), point.Y());
    on.SetValue(i + 1, gp_Pnt(point.X() * out, point.Y() * out, point.Z()));
  }
  const occ::handle<Geom_BSplineCurve> fitted = GeomAPI_PointsToBSpline(on, 3, 8, GeomAbs_C2, 1.0e-5).Curve();
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = fitted->Degree();
  for (int i = 1; i <= fitted->NbPoles(); ++i) {
    curve.poles.push_back(fitted->Pole(i));
  }
  for (int i = 1; i <= fitted->NbKnots(); ++i) {
    curve.knots.insert(curve.knots.end(), static_cast<std::size_t>(fitted->Multiplicity(i)), fitted->Knot(i));
  }
  return {{"F4:curve1", curve}};
}

// A round bar of radius 1.5 along the path: valid, one side and two caps, the
// circle's area times the path's length.
void check_bar(const char* what, const ShapePtr& bar, double length) {
  CHECK(bar != nullptr);
  if (!bar) {
    return;
  }
  const double expected = kPi * 1.5 * 1.5 * length;
  std::fprintf(stderr, "%s: %d faces, volume %.4f of %.4f\n", what, bar->face_count(), volume_of(*bar), expected);
  CHECK(valid(*bar));
  CHECK(bar->face_count() == 3);
  CHECK_NEAR_TOL(volume_of(*bar), expected, 1e-4);
}

// Two spans of degree 3 along X from -50 to 50, each bending by 2e-3 per mm
// all along, whose bend turns by `turn` (radians) at once where they meet, as
// at a fit point with a tangent of its own: (x, 1e-3 x^2) turned about X.
Path bend_jumping_by(double turn) {
  const auto at = [](double x, double off, double angle) {
    return gp_Pnt(x, off * std::cos(angle), off * std::sin(angle));
  };
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {at(-50.0, 2.5, 0.0),       at(-100.0 / 3.0, 2.5 / 3.0, 0.0), at(-50.0 / 3.0, 0.0, 0.0),
                 at(50.0 / 3.0, 0.0, turn), at(100.0 / 3.0, 2.5 / 3.0, turn), at(50.0, 2.5, turn)};
  curve.knots = {0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0};
  return {{"F3:curve1", curve}};
}

// (mitcad#8094) Along a path whose normal turns over between two stations of
// the corrected Frenet frame's law that frame ripples or turns there: the
// pipe through 40 points held 1697 mm3 of its 1390.6, and others were cut
// into spans of some 0.004 mm, where the union with the cylinder they lie in
// lost their crossing and left two solids.
void test_normal_turned_over() {
  using mitcad::geometry::detail::normal_turns_over;
  using mitcad::geometry::detail::path_wire;
  using mitcad::geometry::detail::Spine;
  // The stations are a tenth of the path apart: 10 mm, so the least curvature
  // that counts is 5e-4 per mm.
  CHECK(normal_turns_over(Spine(path_wire(over_through(4.5e-4)))));
  CHECK(!normal_turns_over(Spine(path_wire(over_through(5.5e-4)))));
  // A jump counts from a quarter turn (1.571) on, though the bend stays as
  // strong all along.
  CHECK(normal_turns_over(Spine(path_wire(bend_jumping_by(1.7)))));
  CHECK(!normal_turns_over(Spine(path_wire(bend_jumping_by(1.4)))));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(60.0, 220.0).Shape();
  for (const int count : {40, 80, 200}) {
    const Path path = beside_a_cylinder(count);
    CHECK(normal_turns_over(Spine(path_wire(path))));
    const std::string what = "round pipe through " + std::to_string(count) + " points";
    PipeSpec spec;
    spec.feature = "F5";
    spec.path = path;
    spec.section = PipeSection::Circular;
    spec.size = 3.0;
    const ShapePtr piped = pipe(spec);
    check_bar(what.c_str(), piped, length_of(path));
    if (!piped) {
      continue;
    }
    BRepAlgoAPI_Fuse fuse(cylinder, piped->occt());
    int solids = 0;
    for (TopExp_Explorer s(fuse.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
      ++solids;
    }
    std::fprintf(stderr, "%s, united with the cylinder: %d solids\n", what.c_str(), solids);
    CHECK(fuse.IsDone() && !fuse.HasErrors());
    CHECK(solids == 1);
  }
  // The same bar as a sweep of a circle about the path.
  const Path path = beside_a_cylinder(40);
  SweepSpec spec = sweep_along(path, 1.0);
  spec.regions = {round_profile(1.5)};
  check_bar("circle swept through 40 points", sweep(spec), length_of(path));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_straight_ends) {
  test::guarded("reported blend", test::test_reported_blend);
  test::guarded("pipes", test::test_pipes);
  test::guarded("exact sides", test::test_exact_sides);
  test::guarded("normal turned over", test::test_normal_turned_over);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep straight ends: all checks passed\n");
  return 0;
}
