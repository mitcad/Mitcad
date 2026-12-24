// SPDX-License-Identifier: MIT
// A rounding or bevel of a concave edge at a wall's foot that runs over a
// row of countersunk holes beside it, and one whose wall goes on only partly
// into a round face (GitHub mitcad/Mitcad#1886, mitcad#6249).
//
// The section in (x, y), extruded along z from -26.25 to 26.25: a flange 5
// thick, its top at y = -5.5, out to x = 30 and -30; on it, at x = 15.5 and
// -15.5, two walls 5.5 high; from their tops at y = 0 a half round of radius
// 15.5 about (0, 0), tangent to both. Through each flange three holes along
// y at x = 22.75 (-22.75) and z = -17.5, 0 and 17.5: a bore of radius 1.75
// and a 45 degree countersink, 4 in radius at the flange's top, 3.25 from
// the wall. Each hole's cone, going on widening above the flange, cuts a
// rounding of 7 or 8 right through to the wall and the half round: the
// rounding is four pieces, and the wall is bare again in each cone.
//
// Each case: one valid closed solid without a note that holds the whole
// input, within its box; the dressup's faces as many pieces as the holes
// leave, named after the edge; the wall bare at each hole; the cones on
// their own surfaces; and the volume added that of the section between the
// wall, the half round and the ball (or the bevel) less the cones, summed up
// here. Before, the geometry kernel rolled the ball on the holes' rims: one
// edge failed, the other was left standing out past the wall.
//
// With the half round only from z = -20 to 20 (a tube shorter than its
// wall) the wall's top is a sharp corner beyond: over the holes the rounding
// keeps to the ball resting on the half round's cylinder all along and is
// cut by the wall's flat top there. So with one leg's half shorter and both
// feet rounded, as the reported design has it. On one edge alone the ways
// past the narrow faces come first (mitcad#6336): where they build it, the
// ball rests on the wall's plane continued, cut by the same cones, and the
// volume is that shape's. Also with the edge between the half round's end
// and the walls' tops rounded in the same fillet: built after the foot, its
// material not cut by the cones. There the foot built past the narrow wall
// leaves a ledge beside the half round, of which the end's rounding leaves a
// small piece: the two are built again with the way over the holes first.
//
// Two roundings that built before without a fault stay as they were, each an
// exact rolling ball's: one of 7 on one edge, whose ball rolls on the holes'
// rims (rolled_on_rims), and one of 8 at the shorter half round without
// holes, whose ball rests on the wall's plane continued (resting_on_wall).
//
// No edge is left in pieces: the cones and the box of the space filled past
// the wall reach over the half round's end edges, and the points where they
// crossed them are gone again. In the reported design such a point stopped
// the next rounding (cli.f3d_reported_symmetric_extent).
//
// A bevel the kernel does not build goes past the narrow faces first, and
// over the holes only where no way there built it (mitcad#6336). The steps
// of a case that fails are printed.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/dressup_words.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 15.5;   // the wall's x and the half round's radius
constexpr double kHeight = 5.5;  // the wall's height over the flange
constexpr double kOut = 30.0;    // the flange's end
constexpr double kPlate = 5.0;   // its thickness
constexpr double kHalf = 26.25;  // half the body's length along z
constexpr double kShort = 20.0;  // half a shorter half round's length
constexpr double kAxis = 22.75;  // the holes' x
constexpr double kPitch = 17.5;  // their distance along z
constexpr double kSink = 4.0;    // the countersink's radius at the flange
constexpr double kBore = 1.75;   // the bore's radius
constexpr int kHoles = 3;        // on each flange

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// The half round's circle between two angles, by default from (kWall, 0)
// over the top to (-kWall, 0).
Segment round_arc(const std::string& name, double from = 0.0, double to = kPi) {
  Segment arc;
  arc.name = name;
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(0.0, 0.0);
  arc.radius = kWall;
  arc.start_angle = from;
  arc.end_angle = to;
  arc.start = gp_Pnt2d(kWall * std::cos(from), kWall * std::sin(from));
  arc.end = gp_Pnt2d(kWall * std::cos(to), kWall * std::sin(to));
  return arc;
}

// How long the half round is: as the walls, shorter, or shorter over the
// wall at x = -kWall only (its two quarters meet at x = 0; a slot from
// x = -5 to 5 at that end, z > 22, parts the flat top there from the longer
// quarter).
enum class Round { Whole, Shorter, ShorterLeft };

ShapePtr extruded(const std::string& feature, Region region, double half) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = Frame();
  spec.frame.origin = gp_Pnt(0.0, 0.0, -half);
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = 2.0 * half;
  return mitcad::geometry::extrude(spec);
}

ShapePtr only_piece(const BooleanResult& result) {
  CHECK(result.pieces.size() == 1);
  return result.pieces.at(0).shape;
}

// The quarter of the half round on the side of x = kWall (`right`) or of
// x = -kWall.
Region quarter(bool right) {
  Region region;
  region.name = "r{k1[k3,k2],k2[k1,k3],k3[k2,k1]}";
  Loop outline;
  if (right) {
    outline.segments.push_back(round_arc("k1[k3,k2]", 0.0, 0.5 * kPi));
    outline.segments.push_back(line("k2[k1,k3]", 0.0, kWall, 0.0, 0.0));
    outline.segments.push_back(line("k3[k2,k1]", 0.0, 0.0, kWall, 0.0));
  } else {
    outline.segments.push_back(round_arc("k1[k3,k2]", 0.5 * kPi, kPi));
    outline.segments.push_back(line("k2[k1,k3]", -kWall, 0.0, 0.0, 0.0));
    outline.segments.push_back(line("k3[k2,k1]", 0.0, 0.0, 0.0, kWall));
  }
  region.loops.push_back(outline);
  return region;
}

// The body with the half round `round`, with or without the holes.
ShapePtr base(Round round, bool holes) {
  Region section;
  section.name = "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}";
  Loop loop;
  const double top = -kHeight;
  const double bottom = -kHeight - kPlate;
  loop.segments.push_back(line("c1[c8,c2]", -kOut, bottom, kOut, bottom));
  loop.segments.push_back(line("c2[c1,c3]", kOut, bottom, kOut, top));
  loop.segments.push_back(line("c3[c2,c4]", kOut, top, kWall, top));
  loop.segments.push_back(line("c4[c3,c5]", kWall, top, kWall, 0.0));
  loop.segments.push_back(round == Round::Whole ? round_arc("c5[c4,c6]")
                                                       : line("c5[c4,c6]", kWall, 0.0, -kWall, 0.0));
  loop.segments.push_back(line("c6[c5,c7]", -kWall, 0.0, -kWall, top));
  loop.segments.push_back(line("c7[c6,c8]", -kWall, top, -kOut, top));
  loop.segments.push_back(line("c8[c7,c1]", -kOut, top, -kOut, bottom));
  section.loops.push_back(loop);
  ShapePtr body = extruded("F1", section, kHalf);
  if (round == Round::Shorter) {
    Region half;
    half.name = "r{k1[k2,k2],k2[k1,k1]}";
    Loop outline;
    outline.segments.push_back(round_arc("k1[k2,k2]"));
    outline.segments.push_back(line("k2[k1,k1]", -kWall, 0.0, kWall, 0.0));
    half.loops.push_back(outline);
    body = only_piece(boolean(BooleanOp::Join, {body.get()}, *extruded("F2", half, kShort)));
  } else if (round == Round::ShorterLeft) {
    body = only_piece(boolean(BooleanOp::Join, {body.get()}, *extruded("F2", quarter(true), kHalf)));
    body = only_piece(boolean(BooleanOp::Join, {body.get()}, *extruded("F3", quarter(false), kShort)));
    Region slot;
    slot.name = "r{s1[s4,s2],s2[s1,s3],s3[s2,s4],s4[s3,s1]}";
    Loop outline;
    outline.segments.push_back(line("s1[s4,s2]", -5.0, -5.0, 5.0, -5.0));
    outline.segments.push_back(line("s2[s1,s3]", 5.0, -5.0, 5.0, 20.0));
    outline.segments.push_back(line("s3[s2,s4]", 5.0, 20.0, -5.0, 20.0));
    outline.segments.push_back(line("s4[s3,s1]", -5.0, 20.0, -5.0, -5.0));
    slot.loops.push_back(outline);
    ExtrudeSpec spec;
    spec.feature = "F4";
    spec.frame = Frame();
    spec.direction = gp_Dir(0, 0, 1);
    spec.regions = {slot};
    spec.start = 22.0;
    spec.end = kHalf + 1.0;
    body = only_piece(boolean(BooleanOp::Cut, {body.get()}, *mitcad::geometry::extrude(spec)));
  }
  if (!holes) {
    return body;
  }
  int feature = 10;
  for (const double x : {kAxis, -kAxis}) {
    for (int k = 0; k < kHoles; ++k) {
      const double z = kPitch * (k - (kHoles - 1) / 2);
      PrimitiveSpec sink;
      sink.feature = "F" + std::to_string(feature++);
      sink.kind = PrimitiveKind::Cone;
      sink.frame.origin = gp_Pnt(x, top - (kSink - kBore), z);
      sink.frame.x_axis = gp_Dir(0, 0, 1);
      sink.frame.y_axis = gp_Dir(1, 0, 0); // (the normal along y)
      sink.a = kBore;
      sink.b = kSink;
      sink.c = kSink - kBore;
      body = only_piece(boolean(BooleanOp::Cut, {body.get()}, *primitive(sink)));
      PrimitiveSpec bore = sink;
      bore.feature = "F" + std::to_string(feature++);
      bore.kind = PrimitiveKind::Cylinder;
      bore.frame.origin = gp_Pnt(x, bottom - 1.0, z);
      bore.b = 0.0;
      bore.c = kPlate - (kSink - kBore) + 1.0;
      body = only_piece(boolean(BooleanOp::Cut, {body.get()}, *primitive(bore)));
    }
  }
  return body;
}

// The concave edge at the foot of the wall at `x`.
std::string foot(const Shape& body, double x) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (std::abs(a.X() - x) < 1e-6 && std::abs(b.X() - x) < 1e-6 && std::abs(a.Y() + kHeight) < 1e-6 &&
        std::abs(b.Y() + kHeight) < 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The dressup's outline over the flange: how high it reaches and its x at
// the height h.
struct Outline {
  bool bevel = false;
  double size = 0.0;
  double top = 0.0;
  double centre = 0.0; // the ball's x

  double x(double h) const {
    if (bevel) {
      return kWall + size - h;
    }
    return centre - std::sqrt(std::max(0.0, size * size - (size - h) * (size - h)));
  }
};

// The ball of radius r on the flange and on the half round's cylinder.
Outline rounding(double r) {
  Outline o;
  o.size = r;
  const double y = r - kHeight; // the ball's centre
  o.centre = std::sqrt((kWall + r) * (kWall + r) - y * y);
  o.top = kHeight + y * kWall / (kWall + r);
  return o;
}

// The ball of radius r on the flange and on the wall's plane continued, cut
// at the height of the wall's top.
Outline resting_on_wall(double r) {
  Outline o;
  o.size = r;
  o.centre = kWall + r;
  o.top = kHeight;
  return o;
}

Outline bevelling(double distance) {
  Outline o;
  o.bevel = true;
  o.size = distance;
  o.top = distance;
  return o;
}

// The volume one edge's dressup adds: over the section between the wall
// (the half round above it) and the outline, the length along z less the
// cones' (midpoints, denser towards the section's two tips).
double added_volume(const Outline& o, bool short_round, bool holes) {
  const int n = 1000;
  double sum = 0.0;
  for (int i = 0; i < n; ++i) {
    const double t = (i + 0.5) / n;
    const double h = t * t * (3.0 - 2.0 * t) * o.top;
    const double dh = 6.0 * t * (1.0 - t) * o.top / n;
    const double over = std::max(0.0, h - kHeight);
    const double from = over > 0.0 ? std::sqrt(kWall * kWall - over * over) : kWall;
    const double to = o.x(h);
    if (to <= from) {
      continue;
    }
    const double half = short_round && over > 0.0 ? kShort : kHalf;
    double row = 0.0;
    for (int j = 0; j < n; ++j) {
      const double dx = from + (to - from) * (j + 0.5) / n - kAxis;
      double length = 2.0 * half;
      if (holes) {
        const double cone = kSink + h;
        const double w = std::sqrt(std::max(0.0, cone * cone - dx * dx));
        for (int k = 0; k < kHoles; ++k) {
          const double z = kPitch * (k - (kHoles - 1) / 2);
          length -= std::max(0.0, std::min(z + w, half) - std::max(z - w, -half));
        }
      }
      row += length;
    }
    sum += row / n * (to - from) * dh;
  }
  return sum;
}

// The volume a rounding of radius r adds where its ball rolls on the flange
// and, where its contact there would lie in a hole, on the hole's rim, the
// half round's cylinder on its other side all along: the height over the
// flange summed up under the ball's arcs, less the half round's own.
double rolled_on_rims(double r) {
  constexpr int n = 400;
  const double reach = kWall + r; // the ball's centre from the half round's axis
  const double centre = rounding(r).centre;
  // Under the arc from the contact `foot` to the half round, about `ball`,
  // for one step along z: its points as (x, height, z).
  using Row = std::vector<gp_Pnt>;
  const auto arc = [&](const gp_Pnt& ball, const gp_Pnt& foot) {
    const gp_Pnt touch(ball.X() * kWall / reach, ball.Y() * kWall / reach, ball.Z());
    const gp_Vec from(ball, foot);
    const gp_Vec to(ball, touch);
    const double angle = from.Angle(to);
    Row row;
    for (int j = 0; j <= n; ++j) {
      const double t = static_cast<double>(j) / n;
      const gp_Vec at =
          (from * std::sin((1.0 - t) * angle) + to * std::sin(t * angle)) / std::sin(angle);
      const gp_Pnt p = ball.Translated(at);
      row.emplace_back(p.X(), p.Y() + kHeight, p.Z());
    }
    return row;
  };
  // The half round's section from its contact at x to the wall.
  const auto round_section = [&](double x) {
    double sum = 0.0;
    for (int i = 0; i < n; ++i) {
      const double at = x + (kWall - x) * (i + 0.5) / n;
      sum += std::sqrt(kWall * kWall - at * at) + kHeight;
    }
    return sum * (kWall - x) / n;
  };
  const auto between = [&](const Row& a, const Row& b) {
    const auto under = [](const gp_Pnt& p, const gp_Pnt& q, const gp_Pnt& s) {
      const double area = 0.5 * ((q.X() - p.X()) * (s.Z() - p.Z()) - (s.X() - p.X()) * (q.Z() - p.Z()));
      return area * (p.Y() + q.Y() + s.Y()) / 3.0;
    };
    double sum = 0.0;
    for (std::size_t j = 0; j + 1 < a.size(); ++j) {
      sum += under(a[j], b[j], b[j + 1]) + under(a[j], b[j + 1], a[j + 1]);
    }
    return std::abs(sum) - 0.5 * (round_section(a.back().X()) + round_section(b.back().X())) *
                               (b.back().Z() - a.back().Z());
  };
  // Beside the holes: the same section all along.
  const auto on_flange = [&](double z) {
    return arc(gp_Pnt(centre, r - kHeight, z), gp_Pnt(centre, -kHeight, z));
  };
  const double section = between(on_flange(0.0), on_flange(1.0));
  // Along one rim, by the angle at the hole's axis from the wall's side: the
  // ball's centre square to the rim, at `lean` from upright.
  const double half = std::sqrt(kSink * kSink - (kAxis - centre) * (kAxis - centre));
  const double end = std::atan2(half, kAxis - centre);
  const auto on_rim = [&](double angle) {
    const gp_Pnt foot(kAxis - kSink * std::cos(angle), -kHeight, kSink * std::sin(angle));
    const auto ball = [&](double lean) {
      return foot.Translated(gp_Vec(r * std::sin(lean) * std::cos(angle), r * std::cos(lean),
                                    -r * std::sin(lean) * std::sin(angle)));
    };
    double low = -1e-9;
    double high = 0.5 * kPi;
    for (int k = 0; k < 60; ++k) {
      const double lean = 0.5 * (low + high);
      const gp_Pnt c = ball(lean);
      (std::hypot(c.X(), c.Y()) < reach ? low : high) = lean;
    }
    return arc(ball(0.5 * (low + high)), foot);
  };
  double rim = 0.0;
  Row last = on_rim(-end);
  for (int i = 1; i <= n; ++i) {
    Row next = on_rim(end * (2.0 * i / n - 1.0));
    rim += between(last, next);
    last = std::move(next);
  }
  return section * (2.0 * kHalf - kHoles * 2.0 * half) + kHoles * rim;
}

// The steps of a dressup while it lives (detail::DressupTraceLines),
// printed at its end where a check failed meanwhile.
class Steps {
public:
  explicit Steps(const char* label) : m_label(label), m_failures(failures) {}
  ~Steps() {
    if (failures == m_failures) {
      return;
    }
    for (const std::string& text : m_trace.lines()) {
      if (text.find("walked face") == std::string::npos) {
        std::fprintf(stderr, "%s: step: %s\n", m_label, text.c_str());
      }
    }
  }
  Steps(const Steps&) = delete;
  Steps& operator=(const Steps&) = delete;

  // The number of the first step whose line holds the words; -1: none.
  int find(const std::string& words) const {
    const std::vector<std::string>& lines = m_trace.lines();
    for (std::size_t i = 0; i < lines.size(); ++i) {
      if (lines[i].find(words) != std::string::npos) {
        return static_cast<int>(i);
      }
    }
    return -1;
  }
  // Whether the dressup was built with the holes closed (not "built, but it
  // stands out …").
  bool over_holes() const {
    const std::vector<std::string>& lines = m_trace.lines();
    return std::any_of(lines.begin(), lines.end(), [](const std::string& text) {
      return text.find("over the holes beside the edges: built, ") != std::string::npos &&
             text.find(": built, but ") == std::string::npos;
    });
  }

private:
  const char* m_label;
  int m_failures;
  detail::DressupTraceLines m_trace;
};

bool one_closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

// The faces named `name` or a piece of it (`name`#k).
int pieces_named(const Shape& shape, const std::string& name) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const auto& names = shape.face_names(f);
    n += std::any_of(names.begin(), names.end(), [&](const std::string& held) {
           return held == name || held.compare(0, name.size() + 1, name + "#") == 0;
         })
             ? 1
             : 0;
  }
  return n;
}

// The faces on the wall's plane at `x`.
int wall_faces(const Shape& shape, double x) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f), false);
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      n += std::abs(std::abs(plane.Axis().Direction().X()) - 1.0) < 1e-9 &&
                   std::abs(plane.Location().X() - x) < 1e-6
               ? 1
               : 0;
    }
  }
  return n;
}

// `result` of dressing the feet of the walls at `walls` of `body`, as the
// header says: `role` "fillet" or "chamfer", `pieces` its faces per edge,
// `bare` the faces left of each wall (-1: not counted), the volume `added`
// within the part `within`.
void check_result(const char* label, const Shape& body, const ShapePtr& result, const char* role,
                  const std::vector<double>& walls, double added, int pieces, int bare,
                  double within = 1e-4) {
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(one_closed_solid(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", label, note.c_str());
  }
  CHECK(result->notes().empty());
  const double before = volume_of(body.occt());
  const double after = volume_of(shape);
  std::printf("%s: added %.6f, expected %.6f, %d faces\n", label, after - before, added, result->face_count());
  CHECK_NEAR_TOL(after - before, added, within);
  // (The input wholly within the result: only material added, the walls
  // not cut by the holes' cones going on into them.)
  BRepAlgoAPI_Cut left(body.occt(), shape);
  CHECK(left.IsDone());
  if (left.IsDone()) {
    CHECK(volume_of(left.Shape()) < 1e-6 * before);
  }
  Bnd_Box in;
  Bnd_Box out;
  BRepBndLib::AddOptimal(body.occt(), in, false, false);
  BRepBndLib::AddOptimal(shape, out, false, false);
  in.Enlarge(1e-6);
  CHECK(!in.IsOut(out.CornerMin()) && !in.IsOut(out.CornerMax()));
  for (const double x : walls) {
    const int made = pieces_named(*result, std::string("F90:") + role + "(" + foot(body, x) + ")");
    const int wall = wall_faces(*result, x);
    std::printf("%s: at x = %g: %d faces of the %s, %d of the wall\n", label, x, made, role, wall);
    CHECK(made == pieces);
    CHECK(bare < 0 || wall == bare);
  }
}

// The points left on edges: vertices where only two edges meet, both
// between the same two faces and going on in each other (a hole's seam, an
// edge of one face, does not count: its cone goes on over its old rim there).
// Each is printed; those on lines and circles are counted.
int points_left_on_edges(const char* label, const Shape& shape) {
  using Around = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  Around edges_at;
  Around faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(shape.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  // (The curve's direction at the vertex, along the edge away from it.)
  const auto leaving = [](const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
    const BRepAdaptor_Curve curve(edge);
    const double t = BRep_Tool::Parameter(vertex, edge);
    gp_Pnt at;
    gp_Vec along;
    curve.D1(t, at, along);
    return std::abs(t - curve.FirstParameter()) < std::abs(t - curve.LastParameter()) ? along : -along;
  };
  int n = 0;
  for (int v = 1; v <= edges_at.Extent(); ++v) {
    if (edges_at(v).Extent() != 2) {
      continue;
    }
    const TopoDS_Vertex vertex = TopoDS::Vertex(edges_at.FindKey(v));
    const TopoDS_Edge a = TopoDS::Edge(edges_at(v).First());
    const TopoDS_Edge b = TopoDS::Edge(edges_at(v).Last());
    const NCollection_List<TopoDS_Shape>& one = faces_of.FindFromKey(a);
    const NCollection_List<TopoDS_Shape>& two = faces_of.FindFromKey(b);
    if (one.Extent() != 2 || two.Extent() != 2 || BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b) ||
        !((one.First().IsSame(two.First()) && one.Last().IsSame(two.Last())) ||
          (one.First().IsSame(two.Last()) && one.Last().IsSame(two.First())))) {
      continue;
    }
    const gp_Vec along_a = leaving(a, vertex);
    const gp_Vec along_b = leaving(b, vertex);
    if (along_a.Magnitude() < 1e-9 || along_b.Magnitude() < 1e-9 || along_a.Angle(along_b) < kPi - 1e-3) {
      continue;
    }
    const GeomAbs_CurveType kind = BRepAdaptor_Curve(a).GetType();
    const bool simple = kind == BRepAdaptor_Curve(b).GetType() && (kind == GeomAbs_Line || kind == GeomAbs_Circle);
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    std::printf("%s: a point left on %s at (%.4f, %.4f, %.4f)\n", label,
                simple ? "a line or circle" : "another curve", at.X(), at.Y(), at.Z());
    n += simple ? 1 : 0;
  }
  return n;
}

// The feet at `walls` rounded with `radius` as F90, adding `added` in all;
// where the way over the holes did not build it, `added_before` if given.
ShapePtr round_and_check(const char* label, Round round, bool holes, const std::vector<double>& walls, double radius,
                         double added, int pieces, int bare, double added_before = 0.0) {
  const ShapePtr body = base(round, holes);
  const Steps steps(label);
  FilletSet set;
  set.radius = radius;
  for (const double x : walls) {
    set.edges.push_back(foot(*body, x));
    CHECK(!set.edges.back().empty());
  }
  ShapePtr result;
  try {
    result = fillet("F90", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the fillet failed: %s\n", label, error.what());
  }
  const bool before = added_before > 0.0 && !steps.over_holes();
  check_result(label, *body, result, "fillet", walls, before ? added_before : added, pieces, bare);
  if (result && steps.over_holes()) {
    // (The holes' cones and the space filled past the wall reach over the
    // half round's end edges, which stay one edge each.)
    CHECK(points_left_on_edges(label, *result) <= points_left_on_edges("the body", *body));
  }
  return result;
}

void test_rounding_over_countersinks() {
  // (528.708 mm3 added.)
  round_and_check("8 over countersinks", Round::Whole, true, {kWall}, 8.0, added_volume(rounding(8.0), false, true),
                  kHoles + 1, kHoles);
}

void test_smaller_rounding_over_countersinks() {
  // (Built without a fault before, so left as it was: 470.179 mm3, a face
  // along the flange beside and between the holes and one along each rim,
  // the wall gone.)
  round_and_check("7 over countersinks", Round::Whole, true, {kWall}, 7.0, rolled_on_rims(7.0), 2 * kHoles + 1, 0);
}

void test_both_edges_over_countersinks() {
  round_and_check("both edges", Round::Whole, true, {kWall, -kWall}, 8.0,
                  2.0 * added_volume(rounding(8.0), false, true), kHoles + 1, kHoles);
}

void test_both_edges_one_past_a_shorter_round() {
  // (The reported design's arrangement: the ball on the half round all along
  // on both sides, cut by the flat top at one.)
  round_and_check("both edges, one half shorter", Round::ShorterLeft, true, {kWall, -kWall}, 8.0,
                  added_volume(rounding(8.0), false, true) + added_volume(rounding(8.0), true, true), kHoles + 1,
                  kHoles);
}

void test_rounding_past_a_shorter_round() {
  // (No hole beside it: left as it was, 703.713 mm3, one face, the wall gone
  // all along.)
  round_and_check("a shorter half round", Round::Shorter, false, {kWall}, 8.0,
                  added_volume(resting_on_wall(8.0), true, false), 1, 0);
}

void test_rounding_past_a_shorter_round_over_countersinks() {
  round_and_check("a shorter half round over countersinks", Round::Shorter, true, {kWall}, 8.0,
                  added_volume(rounding(8.0), true, true), kHoles + 1, kHoles,
                  added_volume(resting_on_wall(8.0), true, true));
}

void test_end_rounded_after() {
  // The next rounding of the reported design: 1 mm round the body's end at
  // z = kHalf over the first one's section there. The flat top's edge (one
  // edge, up to the 8 mm rounding, 0.27 past the wall that is gone) and the
  // rounding's arc meet at a corner whose third edge, the flat top's along
  // the rounding, stays sharp: a mitre. The arc runs on into the flange's
  // edge, rounded with it. The volume taken away: the section's r^2 (1 - pi
  // / 4) along each, the arc's at its centroid, less the two wedges at the
  // mitre.
  const char* const label = "the end rounded after";
  const ShapePtr body = round_and_check("both edges, one half shorter, for its end", Round::ShorterLeft, true,
                                        {kWall, -kWall}, 8.0,
                                        added_volume(rounding(8.0), false, true) +
                                            added_volume(rounding(8.0), true, true),
                                        kHoles + 1, kHoles);
  if (!body) {
    return;
  }
  const Steps steps(label);
  const Outline o = rounding(8.0);
  FilletSet set;
  set.radius = 1.0;
  double top = 0.0; // the flat top's edge
  int tops = 0;
  int arcs = 0;
  for (int e = 0; e < body->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body->edge(e));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (std::abs(a.Z() - kHalf) > 1e-6 || std::abs(b.Z() - kHalf) > 1e-6 || std::min(a.X(), b.X()) > -kWall) {
      continue;
    }
    if (curve.GetType() == GeomAbs_Line && std::abs(a.Y()) < 1e-6 && std::abs(b.Y()) < 1e-6) {
      set.edges.push_back(body->edge_name(e));
      top += a.Distance(b);
      ++tops;
    } else if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 8.0) < 1e-6) {
      set.edges.push_back(body->edge_name(e));
      ++arcs;
    }
  }
  CHECK(tops == 1);
  CHECK(arcs == 1);
  ShapePtr result;
  try {
    result = fillet("F91", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the fillet failed: %s\n", label, error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(one_closed_solid(result->occt()));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->notes().empty());
  const double area = fillet_loss(1.0);
  const double centroid = (0.5 - 0.25 * kPi * (1.0 - 4.0 / (3.0 * kPi))) / area; // from the edge
  const double arc = std::acos((8.0 - kHeight) / 8.0);
  const double half_angle = 0.25 * kPi + 0.5 * std::asin((8.0 - kHeight) / 8.0);
  const double taken =
      area * (top + (8.0 + centroid) * arc + kOut - o.centre) - 2.0 * area * centroid / std::tan(half_angle);
  const double removed = volume_of(body->occt()) - volume_of(result->occt());
  std::printf("%s: removed %.6f, expected %.6f, %d faces\n", label, removed, taken, result->face_count());
  CHECK_NEAR_TOL(removed, taken, 0.01);
}

void test_rounding_with_the_shorter_rounds_end() {
  // The half round's end at z = 20 meets the walls' flat tops at y = 0 in an
  // edge across the body; rounded with 5 in the same fillet as the foot. Its
  // section adds r^2 (1 - pi / 4) along a length between the half round's
  // width at y = 5 and the foot's rounding's at y = 0 (how it ends on the
  // round faces is the kernel's), and none of it is taken by the cones,
  // which reach over the wall's top there.
  const char* const label = "with the shorter round's end";
  const ShapePtr body = base(Round::Shorter, true);
  const Steps steps(label);
  std::string across;
  for (int e = 0; e < body->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body->edge(e));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (curve.GetType() == GeomAbs_Line && std::abs(a.Y()) < 1e-6 && std::abs(b.Y()) < 1e-6 &&
        std::abs(a.Z() - kShort) < 1e-6 && std::abs(b.Z() - kShort) < 1e-6) {
      across = body->edge_name(e);
    }
  }
  CHECK(!across.empty());
  constexpr double radius = 5.0;
  FilletSet at_foot;
  at_foot.radius = 8.0;
  at_foot.edges = {foot(*body, kWall)};
  FilletSet at_end;
  at_end.radius = radius;
  at_end.edges = {across};
  ShapePtr result;
  try {
    result = fillet("F90", *body, {at_foot, at_end});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the fillet failed: %s\n", label, error.what());
  }
  const Outline at_foot_made = steps.over_holes() ? rounding(8.0) : resting_on_wall(8.0);
  const double foot_added = added_volume(at_foot_made, true, true);
  const double shortest = 2.0 * std::sqrt(kWall * kWall - radius * radius) * fillet_loss(radius);
  const double longest = 2.0 * at_foot_made.x(kHeight) * fillet_loss(radius);
  const double expected = foot_added + 0.5 * (shortest + longest);
  check_result(label, *body, result, "fillet", {kWall}, expected, kHoles + 1, -1,
               0.5 * (longest - shortest) / expected);
  CHECK(result && pieces_named(*result, "F90:fillet(" + across + ")") == 1);
  // (Where the foot was built past the narrow wall first, the second round
  // of the groups is the one taken.)
  if (steps.find("small pieces of a face left; again") >= 0) {
    CHECK(steps.find("over the holes first: taken") >= 0);
  }
}

void test_bevel_over_countersinks() {
  const char* const label = "bevel over countersinks";
  const ShapePtr body = base(Round::Whole, true);
  const Steps steps(label);
  ChamferSpec spec;
  spec.distance = 5.0;
  ShapePtr result;
  try {
    result = chamfer("F90", *body, {foot(*body, kWall)}, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the chamfer failed: %s\n", label, error.what());
  }
  // (The wall above the bevel is one face, bare down into each cone.)
  check_result(label, *body, result, "chamfer", {kWall}, added_volume(bevelling(spec.distance), false, true),
               kHoles + 1, 1);
  // (Where the kernel did not build it, the ways past the narrow faces come
  // first, and the way over the holes only where they built nothing.)
  if (steps.find("; on past the narrow faces") >= 0 && steps.over_holes()) {
    const int none = std::max(steps.find("past the narrow faces: none built"),
                              steps.find("past the narrow faces: built, but not sound"));
    CHECK(none >= 0 && none < steps.find("over the holes beside the edges"));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_over_countersinks) {
  test::guarded("test_rounding_over_countersinks", test::test_rounding_over_countersinks);
  test::guarded("test_smaller_rounding_over_countersinks", test::test_smaller_rounding_over_countersinks);
  test::guarded("test_both_edges_over_countersinks", test::test_both_edges_over_countersinks);
  test::guarded("test_both_edges_one_past_a_shorter_round", test::test_both_edges_one_past_a_shorter_round);
  test::guarded("test_rounding_past_a_shorter_round", test::test_rounding_past_a_shorter_round);
  test::guarded("test_rounding_past_a_shorter_round_over_countersinks",
                test::test_rounding_past_a_shorter_round_over_countersinks);
  test::guarded("test_end_rounded_after", test::test_end_rounded_after);
  test::guarded("test_rounding_with_the_shorter_rounds_end", test::test_rounding_with_the_shorter_rounds_end);
  test::guarded("test_bevel_over_countersinks", test::test_bevel_over_countersinks);
  if (test::failures == 0) {
    std::puts("test_fillet_over_countersinks: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
