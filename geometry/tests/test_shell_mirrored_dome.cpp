// SPDX-License-Identifier: MIT
// Shell of a mirrored, rounded dome with its bottom removed (mitcad#7287,
// the body of a report made here with the facade).
//
// Half a dome about Z: a sphere of radius 64 on a cone of 5 degrees, its
// bottom in z = 0. One side is cut down to a step that leans by 5 degrees
// along a wall that leans by 10; the corner between them is rounded 20, the
// rim between the sphere and the cone 20 and the edge along the wall 5. The
// half is mirrored across y = 0 and joined, so that every edge but the
// bottom's is smooth, and the halves' faces on one surface are joined (the
// sphere one face with its pole inside). The reported body's shell, 2 mm
// inside with the bottom removed, ran into the kernel's time limit of 300 s
// in 0.96.0.
//
// The inside of the wall is the same construction with every face moved 2
// inside (the sphere of 62, the roundings of 22, 18 and 3), so that the
// wall's volume is the difference of two bodies made without an offset.
// Rounded and Sharp: one valid solid of that volume; the opening clear; the
// points of the inside 2 from the body's kept faces.
//
// Two things went wrong. The rounding of the edge along the wall has a crease
// in its surface, where Shell splits it for the kernel's offset. The edge
// between the rounding and the sphere lies farthest off the sphere there,
// between two of the 23 points the kernel's checker looks at, and farther
// than its tolerance: its two pieces, which end there, were not valid, and
// the kernel's sound wall was refused for them (widen_cut_pieces). The time
// then went into the cavity tried next: into the way of the balls a body is
// kept in, taken for the sphere although its edges are all rounded. The
// cavity is therefore also asked on its own: it leaves that way out.
//
// The body is written to shell-mirrored-dome-body.brep in the working folder
// before it is shelled, for the OCCT lab should the shell fail.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <set>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_JoinType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kWall = 2.0;
constexpr double kLean = kPi / 36.0;     // the cone's side and the step
constexpr double kWallLean = kPi / 18.0; // the cut's wall

// A line of the section's plane (y, z): the points y ny + z nz = d, its
// normal out of the material.
struct Line {
  double ny;
  double nz;
  double d;
};

gp_Pnt2d meet(const Line& a, const Line& b) {
  const double det = a.ny * b.nz - a.nz * b.ny;
  return gp_Pnt2d((a.d * b.nz - a.nz * b.d) / det, (a.ny * b.d - a.d * b.ny) / det);
}

// The upper of the points of the line at `radius` from the origin.
gp_Pnt2d at_radius(const Line& a, double radius) {
  const double along = std::sqrt(radius * radius - a.d * a.d);
  return gp_Pnt2d(a.d * a.ny - along * a.nz, a.d * a.nz + along * a.ny);
}

// The section's lines and corners, every one of them `inside` mm inside the
// reported body's.
struct Section {
  double radius;
  Line cone;
  Line wall;
  Line step;
  gp_Pnt2d foot;    // the cone at z = 0
  gp_Pnt2d rim;     // the cone and the sphere
  gp_Pnt2d top;     // the wall and the sphere
  gp_Pnt2d corner;  // the wall and the step
  gp_Pnt2d mouth;   // the step and the cone
};

Section section(double inside) {
  Section s;
  s.radius = 64.0 - inside;
  s.cone = {std::cos(kLean), std::sin(kLean), 57.72324537977629 * std::cos(kLean) - inside};
  s.wall = {std::cos(kWallLean), std::sin(kWallLean),
            8.5 * std::cos(kWallLean) + 63.43303555719213 * std::sin(kWallLean) - inside};
  s.step = {std::sin(kLean), std::cos(kLean),
            55.36105146457635 * std::sin(kLean) + 27.0 * std::cos(kLean) - inside};
  s.foot = meet(s.cone, {0.0, 1.0, 0.0});
  s.rim = at_radius(s.cone, s.radius);
  s.top = at_radius(s.wall, s.radius);
  s.corner = meet(s.wall, s.step);
  s.mouth = meet(s.step, s.cone);
  return s;
}

g::Segment line(const char* name, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = from;
  s.end = to;
  return s;
}

g::Segment arc(const char* name, double radius, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Arc;
  s.center = gp_Pnt2d(0.0, 0.0);
  s.radius = radius;
  s.start_angle = std::atan2(from.Y(), from.X());
  s.end_angle = std::atan2(to.Y(), to.X());
  return s;
}

// The plane x = 0 with the sketch's u along Y and v along Z.
g::Frame section_frame() {
  g::Frame frame;
  frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return frame;
}

// The names of the body's edges whose middle passes `wanted`.
std::vector<std::string> edges_where(const g::Shape& body, const std::function<bool(const gp_Pnt&)>& wanted) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (wanted(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())))) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

double off(const Line& a, const gp_Pnt& p) { return std::abs(a.ny * p.Y() + a.nz * p.Z() - a.d); }

// The body, every face `inside` mm inside the reported body's (0: the
// reported body); null where a step failed.
g::ShapePtr dome(double inside) {
  const Section s = section(inside);
  const gp_Pnt2d origin(0.0, 0.0);
  const gp_Pnt2d pole(0.0, s.radius);
  g::RevolveSpec turn;
  turn.feature = "F1";
  turn.frame = section_frame();
  g::Region profile;
  profile.name = "r{c1,c2,c3,c4}";
  profile.loops.push_back(g::Loop{{line("c1", origin, s.foot), line("c2", s.foot, s.rim),
                                   arc("c3", s.radius, s.rim, pole), line("c4", pole, origin)}});
  turn.regions = {profile};
  turn.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  turn.angle1 = 0.5 * kPi;
  turn.angle2 = 0.5 * kPi;
  g::ShapePtr body = g::revolve(turn);

  g::ExtrudeSpec through;
  through.feature = "F2";
  through.frame = section_frame();
  g::Region taken;
  taken.name = "r{d1,d2,d3,d4}";
  taken.loops.push_back(g::Loop{{line("d1", s.top, s.corner), line("d2", s.corner, s.mouth),
                                 line("d3", s.mouth, s.rim), arc("d4", s.radius, s.rim, s.top)}});
  through.regions = {taken};
  through.direction = gp_Dir(1.0, 0.0, 0.0);
  through.start = -100.0;
  through.end = 100.0;
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {body.get()}, *g::extrude(through));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  body = cut.pieces.front().shape;

  const std::vector<std::string> corner = edges_where(
      *body, [&](const gp_Pnt& p) { return off(s.wall, p) < 1e-5 && off(s.step, p) < 1e-5; });
  CHECK(!corner.empty());
  body = g::fillet("F3", *body, corner, 20.0 + inside);
  const std::vector<std::string> rim = edges_where(*body, [&](const gp_Pnt& p) {
    return std::abs(p.Z() - s.rim.Y()) < 1e-5 && std::abs(std::hypot(p.X(), p.Y()) - s.rim.X()) < 1e-5;
  });
  CHECK(!rim.empty());
  body = g::fillet("F4", *body, rim, 20.0 - inside);
  const std::vector<std::string> top = edges_where(*body, [&](const gp_Pnt& p) {
    return off(s.wall, p) < 1e-5 && std::abs(p.Distance(gp_Pnt(0.0, 0.0, 0.0)) - s.radius) < 1e-5;
  });
  CHECK(!top.empty());
  body = g::fillet("F5", *body, top, 5.0 - inside);

  g::Affine across;
  across.linear[1][1] = -1.0;
  const g::ShapePtr other = g::transform_shape(*body, across, "F6:inst1");
  return g::unite({body.get(), other.get()});
}

// The names of the body's faces in the plane z = 0.
std::vector<std::string> bottom_of(const g::Shape& body) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    if (surface.GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) < 1e-9 && std::abs(plane.Location().Z()) < 1e-7) {
      names.push_back(body.face_names(f).front());
    }
  }
  return names;
}

TopAbs_State state_of(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

// The least and the greatest distance from the body's faces other than its
// bottom to points of the wall's inside (its faces named F9:offset(...)).
void check_distances(const char* what, const g::Shape& body, const g::Shape& wall) {
  const std::vector<std::string> bottom = bottom_of(body);
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (int f = 0; f < body.face_count(); ++f) {
    const g::NameList& names = body.face_names(f);
    if (names.empty() || std::find(bottom.begin(), bottom.end(), names.front()) == bottom.end()) {
      builder.Add(kept, body.face(f));
    }
  }
  int faces = 0;
  int points = 0;
  double least = 1.0e9;
  double most = 0.0;
  for (int f = 0; f < wall.face_count(); ++f) {
    if (wall.face_names(f).empty() || wall.face_names(f).front().rfind("F9:offset(", 0) != 0) {
      continue;
    }
    ++faces;
    const TopoDS_Face face = TopoDS::Face(wall.face(f));
    const BRepAdaptor_Surface surface(face);
    double u0, u1, v0, v1;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int a = 0; a < 5; ++a) {
      for (int b = 0; b < 5; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / 5, v0 + (v1 - v0) * (b + 0.5) / 5);
        if (BRepClass_FaceClassifier(face, uv, 1.0e-7).State() != TopAbs_IN) {
          continue;
        }
        const gp_Pnt p = surface.Value(uv.X(), uv.Y());
        BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), kept);
        CHECK(distance.IsDone());
        least = std::min(least, distance.Value());
        most = std::max(most, distance.Value());
        ++points;
      }
    }
  }
  std::printf("%s: %d points of %d inside faces, %.6f to %.6f from the kept faces\n", what, points, faces, least,
              most);
  CHECK(faces > 0 && points >= faces);
  // (The roundings along the walls are B-splines within 1e-4 or so of the
  // rolling ball's.)
  CHECK(std::abs(least - kWall) < 1.0e-3);
  // (Beside the opening the nearest point of the slanted cone's plane lies
  // below z = 0, past the body's face: a little farther than the wall.)
  CHECK(most < 1.005 * kWall);
}

void check_shell(const char* what, const g::Shape& body, double expected, bool rounded) {
  g::ShellSpec spec;
  spec.faces = bottom_of(body);
  spec.inside = kWall;
  spec.rounded = rounded;
  CHECK(!spec.faces.empty());
  g::ShapePtr wall;
  std::printf("%s: the shell begins\n", what);
  std::fflush(stdout);
  try {
    wall = g::shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(state_of(wall->occt(), 0.0, 0.0, 0.25 * kWall) == TopAbs_OUT);
  CHECK(state_of(wall->occt(), 0.0, 0.0, 30.0) == TopAbs_OUT);
  CHECK(state_of(wall->occt(), 0.0, 0.0, 63.0) == TopAbs_IN);
  const double volume = g::volume(*wall);
  std::printf("%s: volume %.6f, expected %.6f\n", what, volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-5 * expected);
  check_distances(what, body, *wall);
}

// The cavity asked on its own ends: with a wall, valid and of the volume, or
// with none, the sphere's ball left out as its edges are rounded.
void check_cavity(const g::Shape& body, double expected) {
  std::set<int> removed;
  for (const std::string& name : bottom_of(body)) {
    for (int f = 0; f < body.face_count(); ++f) {
      const g::NameList& names = body.face_names(f);
      if (std::find(names.begin(), names.end(), name) != names.end()) {
        removed.insert(f);
      }
    }
  }
  CHECK(!removed.empty());
  std::puts("the cavity begins");
  std::fflush(stdout);
  bool left_out = false;
  g::ShapePtr wall;
  {
    const g::detail::ShellTraceCapture trace;
    wall = g::detail::shell_by_cavity("F9", body, removed, kWall, GeomAbs_Arc, body);
    for (const std::string& said : trace.lines()) {
      left_out = left_out || said.find("the body is not one kept in that ball") != std::string::npos;
    }
  }
  const bool built = wall && BRepCheck_Analyzer(wall->occt()).IsValid() &&
                     std::abs(g::volume(*wall) - expected) < 1.0e-5 * expected;
  std::printf("the cavity: %s, the sphere's ball %s\n", built ? "a wall" : "no wall",
              left_out ? "left out" : "not looked at");
  CHECK(built || left_out);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_mirrored_dome) {
  test::guarded("the bodies", [] {
    const test::g::ShapePtr body = test::dome(0.0);
    const test::g::ShapePtr inside = test::dome(test::kWall);
    CHECK(body != nullptr && inside != nullptr);
    if (!body || !inside) {
      return;
    }
    const double expected = test::g::volume(*body) - test::g::volume(*inside);
    std::printf("the body %.6f mm3, its inside %.6f; %d faces, %d edges\n", test::g::volume(*body),
                test::g::volume(*inside), body->face_count(), body->edge_count());
    CHECK(BRepTools::Write(body->occt(), "shell-mirrored-dome-body.brep"));
    std::fflush(stdout);
    test::guarded("Rounded", [&] { test::check_shell("Rounded", *body, expected, true); });
    test::guarded("Sharp", [&] { test::check_shell("Sharp", *body, expected, false); });
    test::guarded("the cavity", [&] { test::check_cavity(*body, expected); });
  });
  if (test::failures == 0) {
    std::puts("test_shell_mirrored_dome: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
