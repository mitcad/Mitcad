// SPDX-License-Identifier: MIT
// Shell of a round-to-stadium transition with its ends removed (mitcad#6146,
// OCCT port patch 6146), through the geometry facade.
//
// The body: a tube of radius R about Z from z = 0 to 30, a loft from its
// circle at z = 30 to a stadium at z = 120 (two half circles of radius 15,
// their centres `half` either side of the axis along X; Tangent Edges
// merged, so the side is one face), and the stadium extruded to z = 150,
// joined. The loft's edge with the tube turns from concave to convex at four
// points round it (concave where the loft widens towards the half circles,
// convex where it narrows to the straight sides), and its edge with the
// stadium's sides at four more. At each the offsets of the edge's faces
// touch and cross along two curves. The kernel's walk along them is microns
// beside them there, or leaves a part out, and the offset faces' edges
// beside the stadium's corners did not meet. The kernel's wall was then
// closed over a removed end ("closed over the opening of a removed
// face") or not built at all, depending on the body's proportions.
//
// Each shell, Sharp, is one valid solid without the cavity's help (the
// kernel's own wall), whose faces but the walls' ends each lie on the body
// or the wall from its kept faces; the ends are open (points on the axis
// under each removed end outside the wall), and its volume is that of the
// body less the inside bounded by the offsets of the sides, integrated from
// their equations.
//
// mitcad#7260: with a tube of radius 46.8 the loft's edge with the stadium
// turns 0.026 mm beside the corner between the straight side and the half
// circle. The kernel took the half circle's section from its walk there where
// that said it was within 1e-4, and the 1 mm wall came out closed over its
// ends. And the reported body shelled Rounded, 2 mm: along the inside corners
// the inside of the wall is a tube round the edge, along the outside ones the
// offsets meet, and each of those edges is both. The shell splits them where
// they turn (changing_edges.hpp). Every point of that inside is 2 mm from the
// kept faces, and the volume is the one integrated with the tubes. Rounded
// 1 mm thick the kernel's walk gave no section at all along the split edges
// of the loft's rim, whose offsets touch at both ends, and round the stadium's
// ends it stopped 1.5e-4 mm short of the touch (1.3e-3 with a tube of radius
// 60); the wall was not valid. Both are found along the edge now.
//
// mitcad#7284: with the stadium's half circles 60 from the axis it stopped
// farther short, 2.6e-3 (2 mm) and 3.9e-3 (1 mm), and the piece was not
// computed on: the inside of the stadium's round end had no closed wire, and
// the walls had no tubes at the stadium's rim (port patch 7284).
//
// mitcad#7352: with them 45 from the axis and a tube of radius 45 or 50 the
// walk gave no section round the end that the loft's seam cuts in two, and the
// search along the edge took only an edge with a touch at both ends (port patch
// 7352). Which of the four walls also had a section that stopped 0.04 short of a
// touch, under a vertex widened over the gap, changed with the walk's steps, so
// all four are kept here. Where the edge turns within a micron of the corner
// (radius 46.86) that search must not add a second section to the Sharp join,
// which has cut the offsets to each other already.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <map>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kFoot = 30.0;    // the tube's top, the loft's circle
constexpr double kRim = 120.0;    // the loft's stadium
constexpr double kTop = 150.0;    // the stadium's top
constexpr double kStadium = 15.0; // its half circles' radius

// A body and its wall's volume with both ends removed, `wall` mm inside:
// the closed form of the sides' offsets integrated by the divergence theorem
// between the lines where they meet (converged to 1e-6 mm3).
struct Case {
  const char* what;
  double radius; // the tube's
  double half;   // from the axis to a half circle's centre
  double wall;
  double volume;
};

// The reported body (more proportions and walls in geometry.port.6146).
const Case kReported = {"the reported body, 2 mm", 50.0, 90.0, 2.0, 113788.105441};
const Case kTurnBesideCorner = {"a tube of radius 46.8, 1 mm", 46.8, 90.0, 1.0, 55848.948746};
const Case kTurnAtCorner = {"a tube of radius 46.86, 1 mm", 46.86, 90.0, 1.0, 55877.967427};
const Case kRounded = {"the reported body, 2 mm, Rounded", 50.0, 90.0, 2.0, 113784.942501};
const Case kRoundedThin = {"the reported body, 1 mm, Rounded", 50.0, 90.0, 1.0, 57409.256308};
const Case kRoundedWide = {"a tube of radius 60, 1 mm, Rounded", 60.0, 90.0, 1.0, 62486.097720};
const Case kRoundedShort = {"a stadium 120 between its centres, 2 mm, Rounded", 50.0, 60.0, 2.0, 95192.324855};
const Case kRoundedShortThin = {"a stadium 120 between its centres, 1 mm, Rounded", 50.0, 60.0, 1.0, 48081.816190};
const Case kRoundedNarrow[] = {
    {"a stadium 90 between its centres, a tube of radius 45, 1 mm, Rounded", 45.0, 45.0, 1.0, 41119.414246},
    {"a stadium 90 between its centres, a tube of radius 45, 2 mm, Rounded", 45.0, 45.0, 2.0, 81280.493681},
    {"a stadium 90 between its centres, a tube of radius 50, 1 mm, Rounded", 50.0, 45.0, 1.0, 43654.551706},
    {"a stadium 90 between its centres, a tube of radius 50, 2 mm, Rounded", 50.0, 45.0, 2.0, 86347.907926},
};

g::Region circle(double radius) {
  g::Segment s;
  s.name = "c1";
  s.kind = g::SegmentKind::Circle;
  s.center = gp_Pnt2d(0, 0);
  s.radius = radius;
  g::Region region;
  region.name = "r{c1}";
  region.loops.push_back(g::Loop{{s}});
  return region;
}

// Counter-clockwise from its upper straight side, as the report's sketch
// has it.
g::Region stadium(double half) {
  const auto line = [](const char* name, double x0, double y0, double x1, double y1) {
    g::Segment s;
    s.name = name;
    s.kind = g::SegmentKind::Line;
    s.start = gp_Pnt2d(x0, y0);
    s.end = gp_Pnt2d(x1, y1);
    return s;
  };
  const auto arc = [](const char* name, double cx, double from) {
    g::Segment s;
    s.name = name;
    s.kind = g::SegmentKind::Arc;
    s.center = gp_Pnt2d(cx, 0);
    s.radius = kStadium;
    s.start_angle = from;
    s.end_angle = from + kPi;
    return s;
  };
  g::Region region;
  region.name = "r{c1,c2,c3,c4}";
  region.loops.push_back(g::Loop{{line("c1", half, kStadium, -half, kStadium), arc("c4", -half, kPi / 2),
                                  line("c3", -half, -kStadium, half, -kStadium), arc("c2", half, -kPi / 2)}});
  return region;
}

g::Frame at_height(double z) {
  g::Frame frame;
  frame.origin = gp_Pnt(0, 0, z);
  return frame;
}

g::ShapePtr extruded(const char* feature, const g::Region& region, double from, double length) {
  g::ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = at_height(from);
  spec.regions = {region};
  spec.end = length;
  return g::extrude(spec);
}

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  return fuse.Shape();
}

// The body, its faces named N1, N2, ...
g::ShapePtr transition(const Case& c) {
  const g::ShapePtr tube = extruded("F1", circle(c.radius), 0.0, kFoot);
  const g::ShapePtr top = extruded("F2", stadium(c.half), kRim, kTop - kRim);
  g::LoftSpec spec;
  spec.feature = "F3";
  spec.merge_tangent = true;
  spec.sections.resize(2);
  spec.sections[0].frame = at_height(kFoot);
  spec.sections[0].region = circle(c.radius);
  spec.sections[1].frame = at_height(kRim);
  spec.sections[1].region = stadium(c.half);
  const g::ShapePtr side = g::loft(spec);
  ShapeUpgrade_UnifySameDomain unify(joined(joined(side->occt(), top->occt()), tube->occt()), true, true, false);
  unify.Build();
  std::vector<g::Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer it(unify.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back({it.Current(), {"N" + std::to_string(++i)}});
  }
  // The two ends, the tube, the loft's side and the stadium's four.
  CHECK(faces.size() == 8);
  return std::make_shared<g::Shape>(unify.Shape(), faces);
}

// The index of the body's face lying at height z, -1 without one.
int face_at(const g::Shape& body, double z) {
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(i), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > z - 1e-3 && z1 < z + 1e-3) {
      return i;
    }
  }
  return -1;
}

TopAbs_State state_of(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

// The least and the greatest distance from the body's kept faces of points
// inside the inside faces of the wall (its faces named offset(...); with
// `rounded` also the tubes round the body's inside corners, named after the
// edges there).
void check_distances(const Case& c, const g::Shape& body, const std::vector<int>& removed, const g::Shape& wall,
                     bool rounded) {
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (int i = 0; i < body.face_count(); ++i) {
    if (std::find(removed.begin(), removed.end(), i) == removed.end()) {
      builder.Add(kept, body.face(i));
    }
  }
  int inside = 0;
  int tubes = 0;
  double least = 1.0e9;
  double most = 0.0;
  for (int i = 0; i < wall.face_count(); ++i) {
    const std::string name = wall.face_names(i).empty() ? std::string() : wall.face_names(i).front();
    if (name.rfind("F9:offset(", 0) != 0) {
      continue;
    }
    ++(name.rfind("F9:offset(E{", 0) == 0 ? tubes : inside);
    const TopoDS_Face face = TopoDS::Face(wall.face(i));
    const BRepAdaptor_Surface surface(face);
    double u0, u1, v0, v1;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int a = 0; a < 12; ++a) {
      for (int b = 0; b < 3; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / 12, v0 + (v1 - v0) * (b + 0.5) / 3);
        if (BRepClass_FaceClassifier(face, uv, 1.0e-7).State() != TopAbs_IN) {
          continue;
        }
        const gp_Pnt p = surface.Value(uv.X(), uv.Y());
        BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), kept);
        CHECK(distance.IsDone());
        least = std::min(least, distance.Value());
        most = std::max(most, distance.Value());
      }
    }
  }
  std::printf("%s: %d inside faces and %d tubes, %.6f to %.6f from the kept faces\n", c.what, inside, tubes, least,
              most);
  // The tube's, the loft's and the stadium's four.
  CHECK(inside == 6);
  CHECK(std::abs(least - c.wall) < 1.0e-4);
  CHECK(rounded || tubes == 0);
  if (rounded) {
    // (One at least at each end of the loft, by its long sides and its round
    // ends.)
    CHECK(tubes >= 4);
    CHECK(most - c.wall < 1.0e-4);
    return;
  }
  // (Beside a concave edge the sharp inside runs past the edge's reach, by
  // no more than the wall over the cosine of half the turn, under 25
  // degrees here.)
  CHECK(most < 1.025 * c.wall);
}

// The body of a tube and a stadium, made once for all its walls: a shell leaves
// its body as it is.
const g::ShapePtr& body_of(const Case& c) {
  static std::map<std::pair<double, double>, g::ShapePtr> bodies;
  g::ShapePtr& body = bodies[{c.radius, c.half}];
  if (!body) {
    body = transition(c);
  }
  return body;
}

void check_shell(const Case& c, bool foot_open, bool top_open, bool rounded = false) {
  const g::ShapePtr body = body_of(c);
  std::vector<int> removed;
  for (const auto& [open, z] : {std::pair{foot_open, 0.0}, std::pair{top_open, kTop}}) {
    if (open) {
      removed.push_back(face_at(*body, z));
      CHECK(removed.back() >= 0);
      if (removed.back() < 0) {
        return;
      }
    }
  }
  g::ShellSpec spec;
  for (const int f : removed) {
    spec.faces.push_back(body->face_names(f).front());
  }
  spec.inside = c.wall;
  spec.rounded = rounded;
  spec.tangent_chain = true;
  g::ShapePtr wall;
  bool by_cavity = false;
  bool by_split = false;
  const g::detail::ShellTraceCapture trace;
  try {
    wall = g::shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", c.what, error.what());
  }
  for (const std::string& line : trace.lines()) {
    by_cavity = by_cavity || line.rfind("the kernel's offset failed", 0) == 0;
    by_split = by_split || line == "the kernel's wall with those edges split built";
  }
  CHECK(wall != nullptr);
  // (Rounded, the kernel's own wall too, of the body with its edges split
  // where they turn.)
  CHECK(!by_cavity || (rounded && by_split));
  if (!wall || (by_cavity && !by_split)) {
    for (const std::string& line : trace.lines()) {
      std::fprintf(stderr, "%s, trace: %s\n", c.what, line.c_str());
    }
  }
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  // The inside, and under each end: open where it was removed.
  CHECK(state_of(wall->occt(), 0, 0, 75.0) == TopAbs_OUT);
  CHECK(state_of(wall->occt(), 0, 0, 0.25 * c.wall) == (foot_open ? TopAbs_OUT : TopAbs_IN));
  CHECK(state_of(wall->occt(), 0, 0, kTop - 0.25 * c.wall) == (top_open ? TopAbs_OUT : TopAbs_IN));
  // An end left closed keeps the inside's area there times the wall.
  const double end_foot = kPi * (c.radius - c.wall) * (c.radius - c.wall);
  const double r = kStadium - c.wall;
  const double end_top = 4 * c.half * r + kPi * r * r;
  const double expected =
      c.volume + (foot_open ? 0.0 : end_foot * c.wall) + (top_open ? 0.0 : end_top * c.wall);
  // (Span by span between the surfaces' knots; the kernel's integration over
  // the whole loft's offset is far off, -6051 for the reported body.)
  const double volume = g::volume(*wall);
  std::printf("%s: volume %.6f, expected %.6f\n", c.what, volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-5 * expected);
  if (foot_open && top_open) {
    check_distances(c, *body, removed, *wall, rounded);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_round_to_stadium) {
  test::guarded("both ends open", [] { test::check_shell(test::kReported, true, true); });
  test::guarded("the top open", [] { test::check_shell(test::kReported, false, true); });
  test::guarded("a turn beside the corner", [] { test::check_shell(test::kTurnBesideCorner, true, true); });
  test::guarded("a turn at the corner", [] { test::check_shell(test::kTurnAtCorner, true, true); });
  test::guarded("rounded", [] { test::check_shell(test::kRounded, true, true, true); });
  test::guarded("rounded, a thin wall", [] { test::check_shell(test::kRoundedThin, true, true, true); });
  test::guarded("rounded, a wide tube", [] { test::check_shell(test::kRoundedWide, true, true, true); });
  test::guarded("rounded, a short stadium", [] { test::check_shell(test::kRoundedShort, true, true, true); });
  test::guarded("rounded, a short stadium, a thin wall",
                [] { test::check_shell(test::kRoundedShortThin, true, true, true); });
  for (const test::Case& narrow : test::kRoundedNarrow) {
    test::guarded(narrow.what, [&narrow] { test::check_shell(narrow, true, true, true); });
  }
  if (test::failures == 0) {
    std::puts("test_shell_round_to_stadium: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
