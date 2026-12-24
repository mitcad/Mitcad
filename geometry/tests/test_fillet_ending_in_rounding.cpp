// SPDX-License-Identifier: MIT
// A rounding of an edge that ends in an earlier rounding taking its place
// (mitcad#6050, MitCad Cloud report #2276).
//
// A block 80 deep and 20 high whose side walls close in towards the back
// (x = +-(15 - y / 15)), a slot under z = 12 cut from the back up to
// y = 45 (F1 less F2). The slot's end is rounded with 3 where it meets the
// ceiling and where it meets both walls (F3). Beside each wall the two
// roundings meet in a corner face that narrows to a point on the ceiling's
// edge with the wall, at y = 48: the sharp edge ends there and the corner
// face, tangent to the wall and to the ceiling's bend, takes its place, its
// radius growing from nothing to 3.
// (The kernel lays that face only nearly tangent to the bend, 5.6 degrees
// off it at most: the search for the rounding must take it for one.)
//
// The edge between the wall and the ceiling is then rounded with 2. The
// geometry kernel has no corner for its end at that point. The ball rolls on
// past it along the wall and the bend until the corner face is as wide as
// the ball. Every point of the rounding is therefore touched by a ball of 2
// inside the material that rests on the wall (its centre 2 from it) and on
// the ceiling (its centre at z = 14) or, past y = 48, on the bend (its
// centre 5 from the bend's axis y = 48, z = 9): that is checked point by
// point, on one side and on both sides at once.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 15.0;    // half the block's width at the front
constexpr double kSlope = 15.0;   // the walls close in by 1 in 15
constexpr double kCeiling = 12.0; // the slot's height
constexpr double kEnd = 45.0;     // the slot's end
constexpr double kEarlier = 3.0;  // the earlier rounding
constexpr double kBall = 2.0;     // the rounding under test

double wall_at(double y) { return kWall - y / kSlope; }

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

ShapePtr prism(const std::string& feature, const std::string& name, const std::vector<Segment>& segments,
               double start, double end) {
  Region r;
  r.name = name;
  Loop loop;
  loop.segments = segments;
  r.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {r};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

// The edge of the body whose middle lies nearest to p, by name.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  int best = -1;
  double nearest = 1e100;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(e));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = e;
    }
  }
  return best < 0 ? std::string() : body.edge_name(best);
}

ShapePtr rounded_slot_end() {
  const double back = wall_at(80.0);
  const ShapePtr block =
      prism("F1", "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}",
            {line("c1[c4,c2]", gp_Pnt2d(-kWall, 0), gp_Pnt2d(kWall, 0)),
             line("c2[c1,c3]", gp_Pnt2d(kWall, 0), gp_Pnt2d(back, 80)),
             line("c3[c2,c4]", gp_Pnt2d(back, 80), gp_Pnt2d(-back, 80)),
             line("c4[c3,c1]", gp_Pnt2d(-back, 80), gp_Pnt2d(-kWall, 0))},
            0.0, 20.0);
  const ShapePtr slot = prism("F2", "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}",
                              {line("c5[c8,c6]", gp_Pnt2d(-20, kEnd), gp_Pnt2d(20, kEnd)),
                               line("c6[c5,c7]", gp_Pnt2d(20, kEnd), gp_Pnt2d(20, 90)),
                               line("c7[c6,c8]", gp_Pnt2d(20, 90), gp_Pnt2d(-20, 90)),
                               line("c8[c7,c5]", gp_Pnt2d(-20, 90), gp_Pnt2d(-20, kEnd))},
                              -1.0, kCeiling);
  const BooleanResult cut = boolean(BooleanOp::Cut, {block.get()}, *slot);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  const Shape& body = *cut.pieces.front().shape;
  const double beside = wall_at(kEnd);
  FilletSet set;
  set.edges = {edge_near(body, gp_Pnt(0, kEnd, kCeiling)), edge_near(body, gp_Pnt(beside, kEnd, 0.5 * kCeiling)),
               edge_near(body, gp_Pnt(-beside, kEnd, 0.5 * kCeiling))};
  set.radius = kEarlier;
  return fillet("F3", body, std::vector<FilletSet>{set});
}

bool closed_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  for (TopExp_Explorer it(shape.occt(), TopAbs_SHELL); it.More(); it.Next()) {
    if (!BRep_Tool::IsClosed(it.Current())) {
      return false;
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// The points of the rounding's faces named after `edge` against the ball
// they are touched by: how many were measured, how many past the edge's
// end, and the largest distance of a ball's centre from where it is to be.
struct Measured {
  int faces = 0;
  int points = 0;
  int past = 0;
  double off = 0.0;
};

Measured measured_along(const Shape& body, const std::string& edge, double side) {
  Measured out;
  const std::string own = "F4:fillet(" + edge + ")";
  const gp_Dir wall(side * kSlope, 1.0, 0.0); // out of the material
  const gp_Pnt on_wall(side * kWall, 0.0, 0.0);
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (std::none_of(names.begin(), names.end(),
                     [&](const std::string& n) { return n.compare(0, own.size(), own) == 0; })) {
      continue;
    }
    ++out.faces;
    const TopoDS_Face& face = body.face(f);
    const BRepAdaptor_Surface surface(face, false);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    constexpr int kSteps = 24;
    for (int i = 1; i < kSteps; ++i) {
      for (int j = 1; j < kSteps; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * i / kSteps, v0 + (v1 - v0) * j / kSteps);
        if (BRepClass_FaceClassifier(face, uv, 1.0e-9).State() != TopAbs_IN) {
          continue;
        }
        BRepLProp_SLProps props(surface, uv.X(), uv.Y(), 1, 1.0e-9);
        if (!props.IsNormalDefined()) {
          continue;
        }
        gp_Vec inwards(props.Normal());
        if (face.Orientation() != TopAbs_REVERSED) {
          inwards.Reverse();
        }
        const gp_Pnt centre = props.Value().Translated(inwards * kBall);
        const double from_wall = -gp_Vec(on_wall, centre).Dot(gp_Vec(wall));
        const bool past = centre.Y() < kEnd + kEarlier;
        const double from_ceiling =
            past ? std::hypot(centre.Y() - (kEnd + kEarlier), centre.Z() - (kCeiling - kEarlier)) - kEarlier
                 : centre.Z() - kCeiling;
        ++out.points;
        out.past += past ? 1 : 0;
        out.off = std::max({out.off, std::abs(from_wall - kBall), std::abs(from_ceiling - kBall)});
      }
    }
  }
  return out;
}

void check_rounded(const Shape& body, const std::vector<double>& sides, double& taken) {
  taken = 0.0;
  FilletSet set;
  set.radius = kBall;
  for (const double side : sides) {
    set.edges.push_back(edge_near(body, gp_Pnt(side * wall_at(64.0), 64.0, kCeiling)));
  }
  ShapePtr rounded;
  try {
    rounded = fillet("F4", body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::printf("  refused: %s\n", error.what());
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(closed_solid(*rounded));
  // (Measured as the application measures a body, span by span: the kernel's
  // own integral has a fixed number of points for a whole face, and gave
  // these two mirror images volumes 0.03 mm3 apart.)
  taken = volume(body) - volume(*rounded);
  std::printf("  %zu edge(s): %d faces, %.6f mm3 taken away\n", sides.size(), rounded->face_count(), taken);
  for (std::size_t k = 0; k < sides.size(); ++k) {
    const Measured m = measured_along(*rounded, set.edges[k], sides[k]);
    std::printf("  %s: %d face(s), %d points, %d past the edge's end, a ball's centre at most %.3g off\n",
                set.edges[k].c_str(), m.faces, m.points, m.past, m.off);
    CHECK(m.faces >= 1 && m.points > 100);
    // (The rounding goes on past the edge's end, still the same ball's.)
    CHECK(m.past > 10);
    CHECK(m.off < 1.0e-3);
  }
  // Every face of the body before is there still, the earlier roundings
  // under their own names.
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (rounded->find_faces(name).empty()) {
        std::printf("  gone: %s\n", name.c_str());
        CHECK(false);
      }
    }
  }
}

void test_edge_ending_in_an_earlier_rounding() {
  const ShapePtr body = rounded_slot_end();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(closed_solid(*body));
  const double before = volume(*body);
  double one = 0.0;
  double other = 0.0;
  double both = 0.0;
  check_rounded(*body, {1.0}, one);
  check_rounded(*body, {-1.0}, other);
  check_rounded(*body, {1.0, -1.0}, both);
  // Worked out apart from the program: at right angles a rounding of 2 takes
  // (4 - pi) of each mm its ball's centre moves along the edge, from y = 48
  // to the block's back, which cuts it aslant: 27.4410. Past the edge's end,
  // between the ball's path round the bend and the wall, the bend and the
  // earlier rounding's corner face: 2.4008.
  constexpr double kTaken = 29.842;
  constexpr double kNear = 0.01;
  CHECK(std::abs(one - kTaken) < kNear);
  CHECK(std::abs(other - kTaken) < kNear);
  CHECK(std::abs(both - 2.0 * kTaken) < 2.0 * kNear);
  // (The input is as it was.)
  CHECK(std::abs(volume(*body) - before) < 1.0e-9 * before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_ending_in_rounding) {
  test::guarded("test_edge_ending_in_an_earlier_rounding", test::test_edge_ending_in_an_earlier_rounding);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
