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
//
// mitcad#6647, the edge's other face of the two other shapes:
// - a cylinder with the material inside it: the leg's outer edge, along the
//   tube's outside (radius 20 here, so that the rounding ends before the
//   tube's top: the ball's centre comes down to the end's plane 14.583 up);
// - a plane: a block instead of the tube, one flat side of it and of its leg.
//   A fillet of the leg's edge alone ends in a run-out there (the next edge
//   runs along a flat face), so the end is built as the fillet's last way
//   builds it: the space filled (fill_tangent_ends), both edges rounded on
//   that body, the space cut out again (cut_out_again).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <optional>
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

#include "../src/cutouts.hpp"
#include "../src/history.hpp"
#include "../src/tangent_ends.hpp"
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
constexpr double kWide = 20.0;   // the tube's outside, the rounding along it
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

// The half circle about the tube's axis over its legs.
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

// `first` joined with `second`, and the edge nearest `at` rounded with 10.
ShapePtr joined_and_rounded(const ShapePtr& first, const ShapePtr& second, const gp_Pnt& at) {
  const BooleanResult both = boolean(BooleanOp::Join, {first.get()}, *second);
  CHECK(both.pieces.size() == 1);
  if (both.pieces.size() != 1) {
    return nullptr;
  }
  const Shape& body = *both.pieces.front().shape;
  FilletSet set;
  set.edges = {edge_near(body, at)};
  set.radius = kEarlier;
  return fillet("F3", body, std::vector<FilletSet>{set});
}

// The tube of the outer radius `outside` on its legs, the rounding of 10
// between the left leg and the tube's end made.
ShapePtr tube_on_legs(double outside) {
  const ShapePtr tube =
      prism("F1", "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}",
            {arc("c1[c8,c2]", outside), line("c2[c1,c3]", gp_Pnt2d(-outside, 0), gp_Pnt2d(-outside, kFoot)),
             line("c3[c2,c4]", gp_Pnt2d(-outside, kFoot), gp_Pnt2d(-kBore, kFoot)),
             line("c4[c3,c5]", gp_Pnt2d(-kBore, kFoot), gp_Pnt2d(-kBore, 0)), arc("c5[c4,c6]", kBore),
             line("c6[c5,c7]", gp_Pnt2d(kBore, 0), gp_Pnt2d(kBore, kFoot)),
             line("c7[c6,c8]", gp_Pnt2d(kBore, kFoot), gp_Pnt2d(outside, kFoot)),
             line("c8[c7,c1]", gp_Pnt2d(outside, kFoot), gp_Pnt2d(outside, 0))},
            kEnd, 0.0);
  const ShapePtr leg = prism("F2", "r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}",
                             {line("c9[c12,c10]", gp_Pnt2d(-outside, kFoot), gp_Pnt2d(-kBore, kFoot)),
                              line("c10[c9,c11]", gp_Pnt2d(-kBore, kFoot), gp_Pnt2d(-kBore, 0)),
                              line("c11[c10,c12]", gp_Pnt2d(-kBore, 0), gp_Pnt2d(-outside, 0)),
                              line("c12[c11,c9]", gp_Pnt2d(-outside, 0), gp_Pnt2d(-outside, kFoot))},
                             kLeg, 0.0);
  return joined_and_rounded(tube, leg, gp_Pnt(-0.5 * (kBore + outside), 0, kEnd));
}

// A block (x from 0 to 20, y from -12 to 30, z from -45 to 0) on a leg as
// wide (y up to 0, on to z = -80), the rounding of 10 between them made.
ShapePtr block_on_leg() {
  const auto box = [](const std::string& feature, int first, double top, double start) {
    const auto side = [&](int k) { return "c" + std::to_string(first + k % 4); };
    const std::array<gp_Pnt2d, 4> corners = {gp_Pnt2d(0, -12), gp_Pnt2d(20, -12), gp_Pnt2d(20, top), gp_Pnt2d(0, top)};
    std::vector<Segment> segments;
    std::string region = "r{";
    for (int k = 0; k < 4; ++k) {
      const std::string name = side(k) + "[" + side(k + 3) + "," + side(k + 1) + "]";
      segments.push_back(line(name, corners[static_cast<std::size_t>(k)], corners[static_cast<std::size_t>((k + 1) % 4)]));
      region += (k == 0 ? "" : ",") + name;
    }
    return prism(feature, region + "}", segments, start, 0.0);
  };
  return joined_and_rounded(box("F1", 1, 30.0, kEnd), box("F2", 5, 0.0, kLeg), gp_Pnt(10, 0, kEnd));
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

// One shape of the edge's other face, and what the rounding is to be there.
struct Side {
  // How far a point in the material lies from the face.
  std::function<double(const gp_Pnt&)> depth;
  // Whether a point of the rounding lies past the vertex where the curve
  // ends, over the end's plane.
  std::function<bool(const gp_Pnt&)> past;
  gp_Pnt last;        // where the rounding ends
  double taken = 0.0; // the volume it takes away
};

// How far across the ball's centre is from the vertex's height, y = 10, where
// it has come down to the end's plane: 11 from the axis of the rounding of
// 10, 10 above it.
double centre_across() {
  return std::sqrt((kEarlier + kBall) * (kEarlier + kBall) - kEarlier * kEarlier);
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

Measured measured_along(const Shape& body, const std::vector<std::string>& edges, const Side& side) {
  Measured out;
  const auto own = [&](const std::string& name) {
    return std::any_of(edges.begin(), edges.end(), [&](const std::string& edge) {
      const std::string made = "F4:fillet(" + edge + ")";
      return name.compare(0, made.size(), made) == 0;
    });
  };
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (std::none_of(names.begin(), names.end(), own)) {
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
        // From the edge's other face; from the rounding of 10, or the leg's
        // top before it.
        const double from_side = side.depth(centre);
        const double from_round = centre.Z() > kEnd - kEarlier
                                      ? std::hypot(centre.Y() - kEarlier, centre.Z() - (kEnd - kEarlier)) - kEarlier
                                      : -centre.Y();
        ++out.points;
        out.off = std::max({out.off, std::abs(from_side - kBall), std::abs(from_round - kBall)});
        if (side.past(props.Value())) {
          ++out.past;
          out.below = std::max(out.below, kEnd - props.Value().Z());
        }
      }
    }
  }
  return out;
}

// `rounded`, `body` with its edges `edges` rounded, against what `side` says.
void check_rounding(const Shape& body, const Shape& rounded, const std::vector<std::string>& edges, const Side& side) {
  CHECK(closed_solid(rounded));
  for (int f = 0; f < rounded.face_count(); ++f) {
    for (const std::string& name : rounded.face_names(f)) {
      CHECK(name.compare(0, 10, "F4:runout(") != 0);
    }
  }
  const Measured m = measured_along(rounded, edges, side);
  std::printf("  %d face(s), %d points, %d past the curve's end, a ball's centre at most %.3g off, %.3g below\n",
              m.faces, m.points, m.past, m.off, m.below);
  CHECK(m.faces >= 1 && m.points > 200);
  CHECK(m.past > 20);
  CHECK(m.off < 1.0e-3);
  CHECK(m.below < 1.0e-5);
  double nearest = 1e100;
  for (TopExp_Explorer vx(rounded.occt(), TopAbs_VERTEX); vx.More(); vx.Next()) {
    nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())).Distance(side.last));
  }
  std::printf("  the rounding's end (%.4f, %.4f): a vertex %.3g from it\n", side.last.X(), side.last.Y(), nearest);
  CHECK(nearest < 1.0e-3);
  const double taken = volume(body) - volume(rounded);
  std::printf("  %d faces, %.6f mm3 taken away (%.4f)\n", rounded.face_count(), taken, side.taken);
  CHECK(std::abs(taken - side.taken) < 0.01);
}

// The leg's edge nearest `at` rounded by a fillet, Tangent Chain off.
void check_fillet(const ShapePtr& body, const gp_Pnt& at, const Side& side) {
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(closed_solid(*body));
  const double before = volume(*body);
  FilletSet set;
  set.edges = {edge_near(*body, at)};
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
  check_rounding(*body, *rounded, set.edges, side);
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

void test_rounding_past_a_tangent_end() {
  Side bore;
  // From the bore, or the leg's inner side under it.
  bore.depth = [](const gp_Pnt& p) { return p.Y() > 0.0 ? std::hypot(p.X(), p.Y()) - kBore : -p.X() - kBore; };
  // (Past the vertex at y = 10, x = -3.2, where the curve ends.)
  bore.past = [](const gp_Pnt& p) { return p.X() > -3.0; };
  // It ends on the bore's circle where the ball's centre is as high as the
  // end's plane, over the tube's top on the other side.
  const double y = kEarlier - centre_across();
  const double x = std::sqrt((kBore + kBall) * (kBore + kBall) - y * y);
  const double to_wall = kBore / (kBore + kBall);
  bore.last = gp_Pnt(x * to_wall, y * to_wall, kEnd);
  // Worked out apart from the program, in columns along z from the leg's end,
  // the rounding of 10 or the end's plane up to the lowest ball over them:
  // 5.7812 under the leg's top, 4.7240 on the rounding of 10 and 2.2112 past
  // it, over the end's plane.
  bore.taken = 12.7164;
  check_fillet(tube_on_legs(kOutside), gp_Pnt(-kBore, 0, 0.5 * (kLeg + kEnd - kEarlier)), bore);
}

void test_rounding_along_a_cylinder_from_inside() {
  Side wall;
  // From the tube's outside, or the leg's outer side under it.
  wall.depth = [](const gp_Pnt& p) { return p.Y() > 0.0 ? kWide - std::hypot(p.X(), p.Y()) : p.X() + kWide; };
  // (Past the vertex at y = 10, x = -17.3, going up.)
  wall.past = [](const gp_Pnt& p) { return p.Y() > kEarlier + 0.1; };
  const double y = kEarlier + centre_across();
  const double x = -std::sqrt((kWide - kBall) * (kWide - kBall) - y * y);
  const double to_wall = kWide / (kWide - kBall);
  wall.last = gp_Pnt(x * to_wall, y * to_wall, kEnd);
  // In columns along z as above: 5.7818 under the leg's top and 3.321 past
  // it.
  wall.taken = 9.103;
  check_fillet(tube_on_legs(kWide), gp_Pnt(-kWide, 0, 0.5 * (kLeg + kEnd - kEarlier)), wall);
}

void test_rounding_along_a_plane() {
  const ShapePtr given = block_on_leg();
  CHECK(given != nullptr);
  if (!given) {
    return;
  }
  CHECK(closed_solid(*given));
  const double before = volume(*given);
  const ShapePtr body = detail::working_copy(*given);
  // The leg's edge along the side x = 0, and the quarter circle it goes on
  // into along the rounding of 10.
  const double middle = kEarlier * std::sqrt(0.5);
  const std::vector<std::string> edges = {
      edge_near(*body, gp_Pnt(0, 0, 0.5 * (kLeg + kEnd - kEarlier))),
      edge_near(*body, gp_Pnt(0, kEarlier - middle, kEnd - kEarlier + middle))};
  CHECK(edges[0] != edges[1]);
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  for (const std::string& edge : edges) {
    const std::vector<int> found = body->find_edges(edge);
    CHECK(found.size() == 1);
    if (found.size() != 1) {
      return;
    }
    owner[static_cast<std::size_t>(found.front())] = 0;
  }
  std::string why;
  const std::optional<detail::TangentEnds> filled = detail::fill_tangent_ends(*body, owner, {kBall}, false, why);
  if (!filled) {
    std::printf("  not filled: %s\n", why.c_str());
  }
  CHECK(filled.has_value());
  if (!filled) {
    return;
  }
  const Shape& whole = *filled->cutouts.body;
  FilletSet set;
  for (int e = 0; e < whole.edge_count(); ++e) {
    if (filled->cutouts.owner[static_cast<std::size_t>(e)] >= 0) {
      set.edges.push_back(whole.edge_name(e));
    }
  }
  set.radius = kBall;
  set.tangent_chain = false;
  ShapePtr rounded;
  try {
    rounded = detail::cut_out_again(fillet("F4", whole, std::vector<FilletSet>{set}), filled->cutouts, *body);
  } catch (const std::exception& error) {
    std::printf("  refused: %s\n", error.what());
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  Side side;
  side.depth = [](const gp_Pnt& p) { return p.X(); };
  side.past = [](const gp_Pnt& p) { return p.Y() > kEarlier + 0.1; };
  side.last = gp_Pnt(0, kEarlier + centre_across(), kEnd);
  // The corner a ball of 1 leaves, (1 - pi / 4) mm2: along the leg's 25 mm
  // 5.3650, turned a quarter round the axis of the rounding of 10, its
  // centroid 10.2234 from it, 3.4463, and past that, as far as it lies over
  // the end's plane, 0.4166 (its width at each distance from the axis times
  // the arc there).
  side.taken = 9.2279;
  check_rounding(*body, *rounded, set.edges, side);
  CHECK(std::abs(volume(*given) - before) < 1.0e-9 * before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_past_tangent_end) {
  test::guarded("test_rounding_past_a_tangent_end", test::test_rounding_past_a_tangent_end);
  test::guarded("test_rounding_along_a_cylinder_from_inside", test::test_rounding_along_a_cylinder_from_inside);
  test::guarded("test_rounding_along_a_plane", test::test_rounding_along_a_plane);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
