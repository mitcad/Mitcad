// SPDX-License-Identifier: MIT
// A rounding that ends where the face beside it runs tangentially into
// another (mitcad#6518, GitHub #1886).
//
// Half a tube (bore 10.5, outside 15.5, its axis z) on two legs, 5 wide and
// down to y = -10.5, all of it from z = -45 to 0; the left leg goes on to
// z = -80 (F1 joined with F2). Its top (y = 0) is joined to the tube's end
// (z = -45) by a rounding of 10 (F3), a concave cylinder about the line
// y = 10, z = -55, which runs tangentially into the end's plane.
//
// The left leg's inner edge (x = -10.5, y = 0, z from -80 to -55) is rounded
// with 1, Tangent Chain off. At z = -55 the rounding of 10 rises, so the
// ball turns up along the curve between it and the bore, to where that
// curve reaches the end's plane at y = 10. The geometry kernel has no corner
// there. The ball rolls on between the bore and the cylinder continued,
// which lies outside the body past the plane, and the plane cuts the rounding
// off: it thins out along the bore's circle over the tube's top and ends
// where the ball's contact on the bore comes down to the plane.
//
// (A run-out over the curve, how a rounding ends along a flat face there,
// builds on this body as well, 7.1157 mm3 taken away: tapered, not the ball's
// rounding, so it is not to come first.)
//
// Every point of the rounding is therefore touched by a ball of 1 inside
// the material whose centre lies 1 from the bore (or, at the leg, from its
// inner side) and 11 from the rounding of 10's axis (or 1 under the leg's
// top): that is checked point by point, and with it the volume taken away.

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

constexpr double kPi = 3.14159265358979323846;
constexpr double kBore = 10.5;
constexpr double kOutside = 15.5;
constexpr double kFoot = -10.5;  // the legs' lower ends, y
constexpr double kEnd = -45.0;   // the tube's end, z
constexpr double kLeg = -80.0;   // the left leg's end, z
constexpr double kEarlier = 10.0; // the rounding between the leg and the end
constexpr double kBall = 1.0;     // the rounding under test

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

Segment arc(const std::string& name, double radius) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(0, 0);
  s.radius = radius;
  s.start_angle = 0.0;
  s.end_angle = kPi;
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

// The tube on its legs, the rounding of 10 between the left leg and the
// tube's end made.
ShapePtr tube_on_legs() {
  const ShapePtr tube =
      prism("F1", "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}",
            {arc("c1[c8,c2]", kOutside), line("c2[c1,c3]", gp_Pnt2d(-kOutside, 0), gp_Pnt2d(-kOutside, kFoot)),
             line("c3[c2,c4]", gp_Pnt2d(-kOutside, kFoot), gp_Pnt2d(-kBore, kFoot)),
             line("c4[c3,c5]", gp_Pnt2d(-kBore, kFoot), gp_Pnt2d(-kBore, 0)), arc("c5[c4,c6]", kBore),
             line("c6[c5,c7]", gp_Pnt2d(kBore, 0), gp_Pnt2d(kBore, kFoot)),
             line("c7[c6,c8]", gp_Pnt2d(kBore, kFoot), gp_Pnt2d(kOutside, kFoot)),
             line("c8[c7,c1]", gp_Pnt2d(kOutside, kFoot), gp_Pnt2d(kOutside, 0))},
            kEnd, 0.0);
  const ShapePtr leg = prism("F2", "r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}",
                             {line("c9[c12,c10]", gp_Pnt2d(-kOutside, kFoot), gp_Pnt2d(-kBore, kFoot)),
                              line("c10[c9,c11]", gp_Pnt2d(-kBore, kFoot), gp_Pnt2d(-kBore, 0)),
                              line("c11[c10,c12]", gp_Pnt2d(-kBore, 0), gp_Pnt2d(-kOutside, 0)),
                              line("c12[c11,c9]", gp_Pnt2d(-kOutside, 0), gp_Pnt2d(-kOutside, kFoot))},
                             kLeg, 0.0);
  const BooleanResult both = boolean(BooleanOp::Join, {tube.get()}, *leg);
  CHECK(both.pieces.size() == 1);
  if (both.pieces.size() != 1) {
    return nullptr;
  }
  const Shape& body = *both.pieces.front().shape;
  FilletSet set;
  set.edges = {edge_near(body, gp_Pnt(-0.5 * (kBore + kOutside), 0, kEnd))};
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

// The points of the rounding's faces against the ball that touches them:
// how many were measured, how many past the plane's tangent line (over the
// tube's end), and the farthest a ball's centre lies from where it is to
// be and a point below the end's plane there.
struct Measured {
  int faces = 0;
  int points = 0;
  int past = 0;
  double off = 0.0;
  double below = 0.0;
};

Measured measured_along(const Shape& body, const std::string& edge) {
  Measured out;
  const std::string own = "F4:fillet(" + edge + ")";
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
    constexpr int kSteps = 40;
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
        // From the bore, or the leg's inner side under it; from the rounding
        // of 10, or the leg's top before it.
        const double from_bore =
            centre.Y() > 0.0 ? std::hypot(centre.X(), centre.Y()) - kBore : -centre.X() - kBore;
        const double from_round = centre.Z() > kEnd - kEarlier
                                      ? std::hypot(centre.Y() - kEarlier, centre.Z() - (kEnd - kEarlier)) - kEarlier
                                      : -centre.Y();
        ++out.points;
        out.off = std::max({out.off, std::abs(from_bore - kBall), std::abs(from_round - kBall)});
        // (Past the vertex at y = 10, x = -3.2, where the curve ends.)
        if (props.Value().X() > -3.0) {
          ++out.past;
          out.below = std::max(out.below, kEnd - props.Value().Z());
        }
      }
    }
  }
  return out;
}

void test_rounding_past_a_tangent_end() {
  const ShapePtr body = tube_on_legs();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(closed_solid(*body));
  const double before = volume(*body);
  FilletSet set;
  set.edges = {edge_near(*body, gp_Pnt(-kBore, 0, 0.5 * (kLeg + kEnd - kEarlier)))};
  set.radius = kBall;
  set.tangent_chain = false;
  ShapePtr rounded;
  try {
    rounded = fillet("F4", *body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::printf("  refused: %s\n", error.what());
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(closed_solid(*rounded));
  for (int f = 0; f < rounded->face_count(); ++f) {
    for (const std::string& name : rounded->face_names(f)) {
      CHECK(name.compare(0, 10, "F4:runout(") != 0);
    }
  }
  const Measured m = measured_along(*rounded, set.edges.front());
  std::printf("  %d face(s), %d points, %d past the curve's end, a ball's centre at most %.3g off, %.3g below\n",
              m.faces, m.points, m.past, m.off, m.below);
  CHECK(m.faces >= 1 && m.points > 200);
  CHECK(m.past > 20);
  CHECK(m.off < 1.0e-3);
  CHECK(m.below < 1.0e-5);
  // It ends on the bore's circle where the ball's centre is as high as the
  // end's plane: 11 from the axis of the rounding of 10, 10 above it.
  const double across = std::sqrt((kEarlier + kBall) * (kEarlier + kBall) - kEarlier * kEarlier);
  const double centre_y = kEarlier - across;
  const double to_wall = kBore / (kBore + kBall);
  const double centre_x = std::sqrt((kBore + kBall) * (kBore + kBall) - centre_y * centre_y);
  const gp_Pnt last(centre_x * to_wall, centre_y * to_wall, kEnd);
  double nearest = 1e100;
  for (TopExp_Explorer vx(rounded->occt(), TopAbs_VERTEX); vx.More(); vx.Next()) {
    nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())).Distance(last));
  }
  std::printf("  the rounding's end (%.4f, %.4f): a vertex %.3g from it\n", last.X(), last.Y(), nearest);
  CHECK(nearest < 1.0e-3);
  // Worked out apart from the program, in columns along z from the leg's end,
  // the rounding of 10 or the end's plane up to the lowest ball over them:
  // 5.7812 under the leg's top, 4.7240 on the rounding of 10 and 2.2112 past
  // it, over the end's plane.
  const double taken = before - volume(*rounded);
  constexpr double kTaken = 12.7164;
  std::printf("  %d faces, %.6f mm3 taken away (%.4f)\n", rounded->face_count(), taken, kTaken);
  CHECK(std::abs(taken - kTaken) < 0.01);
  // Every face of the body before is there still under its name.
  for (int f = 0; f < body->face_count(); ++f) {
    for (const std::string& name : body->face_names(f)) {
      if (rounded->find_faces(name).empty()) {
        std::printf("  gone: %s\n", name.c_str());
        CHECK(false);
      }
    }
  }
  // (The input is as it was.)
  CHECK(std::abs(volume(*body) - before) < 1.0e-9 * before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_past_tangent_end) {
  test::guarded("test_rounding_past_a_tangent_end", test::test_rounding_past_a_tangent_end);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
