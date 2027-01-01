// SPDX-License-Identifier: MIT
// The reported link (MitCad Cloud report #1381, mitcad#3776), rebuilt from
// its sketches' values: three hollow bosses (R20 with a R15 hole about the
// origin; R10 with R7.5 holes about (-70, 0) and (22, -36)), 20 high, joined
// by a web 12 high whose three sides are concave arcs of R80 tangent to the
// bosses; two pockets cut 9 deep into the web's top (floor at 3), each
// bounded by arcs of R83 concentric with the web's sides (walls 3 wide, the
// stored offsets 3.0000000000000027, 3.0000000000000084 and
// 3.000000000000022 mm) and by the bosses' outer circles. In (x, y) the
// sketch's coordinates, z the extrusion. Each web top strip ends at a boss
// in a cusp: the web's outer edge runs tangentially into the boss's foot.
//
// The reporter's Fillet (1.5 mm, Tangent Chain, Rolling Ball corners, nine
// picks with a face) was refused as "the fillet is wider than the face
// beside its edge and would take that face away, but cannot meet the face
// beyond it, at its corner with the bevels of 2 more edges (and 6 more such
// faces)": a Fillet that spoke of bevels.
//
// - The corner words follow the command: a Fillet's are roundings, a
//   Chamfer's bevels (overflow_failure on a tray whose 1 mm wall top is
//   narrower than the dressup reaches, three edges picked at its corner).
// - The pockets' rims (the walls' inner top edges, convex) rounded with 1.5:
//   one valid closed solid, less material.
// - Each rim alone (mitcad#7758): one valid closed solid each, and the four
//   take what the rims together do. The lower side's two end at the large
//   boss, whose foot the rounding's contact with the web's top never meets
//   (port patch 7758). One after the other, in either order, they are what the
//   two are in one Fillet: the second ends on the first one's end, whose small
//   flat face goes (mitcad#7813, port patch 7813).
// - The pockets' floors picked as faces (their concave edges) rounded with
//   1.5: one valid closed solid, more material.
// - Rims and floors together: one valid closed solid.
// - The web's right top strip (along its side c17) picked as a face: one valid
//   closed solid at its size, its top gone. The large boss's seam cuts the
//   strip's foot in two beside the cusp, which the kernel leaves open
//   (mitcad#3817, refused until W-536): it is built with the seam moved away.
//   Its ends are like those of the strip along c9, so its volume is that
//   strip's and what the half round takes along the length between them.
//   Tangent Chain adds no edge to the selection, so it is rounded once.
// - The web's top strip along its side c9 picked as a face, and each of the
//   web's outer edges alone (tangent to a boss's foot): one valid closed
//   solid with less material each. That strip is built at its size since port
//   patch 7717 (0.1 % smaller before, with a sliver left and said): its top
//   gone, one rounding of 1.5 in its place, no note.
// - Rounded 0.1 % smaller by hand it leaves that sliver, whose removal is not
//   asked of the kernel (mitcad#7245): the convex
//   roundings beside it lie under its plane and the feet's concave ones over
//   it, so no body closes without it, and the kernel refused it after 108 to
//   661 s. A sliver between two convex roundings and two end walls is.
// - The pockets' rims with the web's outer edges (each strip's both long
//   edges, which take its 3 mm top away exactly): one valid closed solid that
//   has lost what the two take apart (mitcad#7309: the left boss's seam steps
//   along the left pocket's edge to the corner where the upper rim ends, and
//   was lost where the rim's rounding cuts that corner off; port patch 7309).
//   The strips are wider than twice the radius by 3e-15 to 3e-14 mm: the
//   edges of one are rounded as one group all the same, as their roundings
//   touch.
// Each outcome is printed with its seconds. The input is never changed.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "../src/cutouts.hpp"
#include "../src/dressup_strips.hpp"
#include "../src/face_select.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 1.5;
constexpr double kWebTop = 12.0;
constexpr double kFloor = 3.0;
constexpr double kBossTop = 20.0;
// What the rims' and the outer edges' roundings take together: 67.901 by the
// four rims in one, 26.523, 42.965 and 13.734 by each outer edge alone.
constexpr double kRimsAndOuterTake = 151.12;
// What the four rims' take, by the integral over the web's top of the
// rounding's depth 1.5 - sqrt(1.5^2 - s^2), s from the contact line on.
constexpr double kRimsTake = 67.9004;
// The volume with the strip along c9 rounded with 1.5. The same strip rounded
// with 1.490 and 1.495 has 24505.9252 and 24505.6481, which lead to 24505.371;
// 0.1 % smaller it had 24505.520.
constexpr double kStripRounded = 24505.370;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++count;
  }
  return count;
}

bool closed_shells(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    any = true;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return any;
}

// The arc about `c` of radius `r` counter-clockwise from `from` to `to`.
Segment arc(const std::string& name, const gp_Pnt2d& c, double r, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = c;
  s.radius = r;
  s.start_angle = std::atan2(from.Y() - c.Y(), from.X() - c.X());
  s.end_angle = std::atan2(to.Y() - c.Y(), to.X() - c.X());
  while (s.end_angle <= s.start_angle) {
    s.end_angle += 2.0 * kPi;
  }
  s.start = from;
  s.end = to;
  return s;
}

Segment circle(const std::string& name, const gp_Pnt2d& c, double r) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Circle;
  s.center = c;
  s.radius = r;
  return s;
}

ShapePtr prism(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

ShapePtr joined(const ShapePtr& target, const ShapePtr& tool) {
  const BooleanResult result = boolean(BooleanOp::Join, {target.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.empty()) {
    throw std::runtime_error("the join gave no piece");
  }
  return result.pieces.at(0).shape;
}

// The sketch's points (as stored in the reported design).
const gp_Pnt2d p1(-7.788266336971255e-14, -8.552613561811367e-13); // the large boss
const gp_Pnt2d p4(-70.00000000000007, -1.7284060277502681e-12);    // the left boss
const gp_Pnt2d p8(21.999999999999922, -36.00000000000085);          // the lower boss
const gp_Pnt2d p10(-67.61904761904782, 9.712418121127415);
const gp_Pnt2d p11(-9.714285714286007, 17.48235261803143);
const gp_Pnt2d p12(-48.57142857142973, 87.41176309016056); // the upper side's centre
const gp_Pnt2d p14(-67.93498286718146, -9.784462388971578);
const gp_Pnt2d p15(13.842794910596314, -41.7844623889708);
const gp_Pnt2d p16(-51.414845804632535, -88.06016150073037); // the lower side's centre
const gp_Pnt2d p18(19.90547000550184, 1.9422316700280884);
const gp_Pnt2d p19(30.614150003056544, -30.92098240554033);
const gp_Pnt2d p20(99.52735002750953, 9.711158350143865); // the right side's centre
// The pockets' corners.
const gp_Pnt2d p38(-61.610700763236096, 5.44239453880482);
const gp_Pnt2d p40(-61.791440546503416, -5.711352878122014);
const gp_Pnt2d p41(-16.902840154600995, 10.69083695077208);
const gp_Pnt2d p43(24.793712927897673, -26.398168504057114);
const gp_Pnt2d p44(12.095188972609328, -34.6235122551655);
const gp_Pnt2d p45(18.40258623340553, -7.832293401174535);
const gp_Pnt2d p46(-4.733552286079011, -19.431764787455393);
const gp_Pnt2d p47(-14.59546754320646, -13.673782475790432);
// The walls' offsets from the web's sides.
constexpr double kLower = 3.0000000000000027; // about p16
constexpr double kUpper = 3.0000000000000084; // about p12
constexpr double kRight = 3.000000000000022;  // about p20

Region ring(const std::string& outer, const std::string& hole, const gp_Pnt2d& c, double r, double inner) {
  Region region;
  region.name = "r{" + outer + "}";
  Loop out;
  out.segments.push_back(circle(outer, c, r));
  Loop in;
  in.segments.push_back(circle(hole, c, inner));
  region.loops = {out, in};
  return region;
}

// Body1 after Extrude3 (the cut). The web comes first: the three rings lie
// apart from each other (a join of solids that do not touch gives no joined
// piece), and each of them stands against the web's sides.
ShapePtr link() {
  Region web;
  web.name = "r{c2[c9,c17],c3[c13,c9],c7[c17,c13],c9[c3,c2],c13[c7,c3],c17[c2,c7]}";
  Loop outline;
  outline.segments.push_back(arc("c9[c3,c2]", p12, 80.0, p10, p11));
  outline.segments.push_back(arc("c2[c9,c17]", p1, 20.0, p11, p18));
  outline.segments.push_back(arc("c17[c2,c7]", p20, 80.0, p18, p19));
  outline.segments.push_back(arc("c7[c17,c13]", p8, 10.0, p19, p15));
  outline.segments.push_back(arc("c13[c7,c3]", p16, 80.0, p15, p14));
  outline.segments.push_back(arc("c3[c13,c9]", p4, 10.0, p14, p10));
  web.loops.push_back(outline);
  ShapePtr body = prism("F3", {web}, 0.0, kWebTop);
  body = joined(body, prism("F2", {ring("c2", "c22", p1, 20.0, 15.0)}, 0.0, kBossTop));
  body = joined(body, prism("F6", {ring("c3", "c21", p4, 10.0, 7.499999999999998)}, 0.0, kBossTop));
  body = joined(body, prism("F7", {ring("c7", "c23", p8, 10.0, 7.5000000000000036)}, 0.0, kBossTop));
  Region left;
  left.name = "r{c1[c19,c48],c8[c48,c19],c19[c8,c1],c48[c1,c8]}";
  Loop a;
  a.segments.push_back(arc("c19[c8,c1]", p12, 80.0 + kUpper, p38, p41));
  a.segments.push_back(arc("c1[c19,c48]", p1, 20.0, p41, p47));
  a.segments.push_back(arc("c48[c1,c8]", p16, 80.0 + kLower, p47, p40));
  a.segments.push_back(arc("c8[c48,c19]", p4, 10.0, p40, p38));
  left.loops.push_back(a);
  Region right;
  right.name = "r{c1[c25,c31],c25[k7,c1],c31[c1,k7],k7[c31,c25]}";
  Loop b;
  b.segments.push_back(arc("c25[k7,c1]", p16, 80.0 + kLower, p44, p46));
  b.segments.push_back(arc("c1[c25,c31]", p1, 20.0, p46, p45));
  b.segments.push_back(arc("c31[c1,k7]", p20, 80.0 + kRight, p45, p43));
  b.segments.push_back(arc("k7[c31,c25]", p8, 10.0, p43, p44));
  right.loops.push_back(b);
  const ShapePtr pockets = prism("F5", {left, right}, kFloor, kWebTop);
  const BooleanResult cut = boolean(BooleanOp::Cut, {body.get()}, *pockets);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.empty()) {
    throw std::runtime_error("the pockets' cut gave no piece");
  }
  return cut.pieces.at(0).shape;
}

// The circular edges of the body lying at height z with a radius in
// `radii` (within 1e-6), by name.
std::vector<std::string> circles_at(const Shape& body, double z, const std::vector<double>& radii) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (std::abs(a.Z() - z) > 1e-6 || std::abs(b.Z() - z) > 1e-6) {
      continue;
    }
    for (const double r : radii) {
      if (std::abs(curve.Circle().Radius() - r) < 1e-6 && !body.edge_name(e).empty()) {
        names.push_back(body.edge_name(e));
        break;
      }
    }
  }
  return names;
}

// The names of the body's planar faces facing up at height z.
std::vector<std::string> faces_up_at(const Shape& body, double z) {
  std::vector<std::string> names;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) > 1e-9 || std::abs(plane.Location().Z() - z) > 1e-6) {
      continue;
    }
    if (!body.face_names(f).empty()) {
      names.push_back(body.face_names(f).front());
    }
  }
  return names;
}

struct Outcome {
  ShapePtr shape;
  std::string error;
};

Outcome rounded(const Shape& body, const std::vector<std::string>& edges, const std::vector<std::string>& faces,
                bool chain, const char* what, const char* feature = "F8") {
  FilletSet set;
  set.edges = edges;
  set.faces = faces;
  set.radius = kRadius;
  set.tangent_chain = chain;
  Outcome out;
  const auto start = std::chrono::steady_clock::now();
  const auto seconds = [&start] {
    return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  };
  try {
    out.shape = fillet(feature, body, {set}, true);
    std::printf("%.1f s, ", seconds());
    if (out.shape) {
      std::printf("%s: built, volume %.6f (the input %.6f), %d solid(s), valid %d\n", what,
                  volume_of(out.shape->occt()), volume_of(body.occt()), solid_count(out.shape->occt()),
                  BRepCheck_Analyzer(out.shape->occt()).IsValid() ? 1 : 0);
    } else {
      std::printf("%s: no result\n", what);
    }
  } catch (const std::exception& error) {
    out.error = error.what();
    std::printf("%.1f s, %s: refused: %s\n", seconds(), what, out.error.c_str());
  }
  return out;
}

void check_solid(const Outcome& out, const char* what) {
  if (!out.shape) {
    std::fprintf(stderr, "%s: expected one valid closed solid\n", what);
    CHECK(out.shape != nullptr);
    return;
  }
  CHECK(solid_count(out.shape->occt()) == 1);
  CHECK(closed_shells(out.shape->occt()));
  CHECK(BRepCheck_Analyzer(out.shape->occt()).IsValid());
}

// Built as one valid closed solid with less material than the input.
void check_taken(const Outcome& out, double before, const char* what) {
  check_solid(out, what);
  if (out.shape) {
    CHECK(volume_of(out.shape->occt()) < before);
  }
}

// Tangent Chain adds no edge to the selection: rounded with it and without
// it are the same rounding.
void check_chain_adds_nothing(const Shape& body, const std::vector<std::string>& edges,
                              const std::vector<std::string>& faces) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  for (const int e : detail::resolve_edges(body, edges, faces)) {
    owner[static_cast<std::size_t>(e)] = 0;
  }
  CHECK(detail::follow_tangent_chains(body, owner, std::vector<char>{1}) == 0);
}

void test_corner_words_follow_the_command() {
  // A tray 20 x 20 x 10 with walls 1 thick on a floor 2 thick: its top
  // ring 1 wide. Picked: the outer top edges along x and y at the origin's
  // corner and the upright edge there.
  PrimitiveSpec outer;
  outer.feature = "F1";
  outer.a = 20.0;
  outer.b = 20.0;
  outer.c = 10.0;
  PrimitiveSpec inner;
  inner.feature = "F2";
  inner.frame.origin = gp_Pnt(1.0, 1.0, 2.0);
  inner.a = 18.0;
  inner.b = 18.0;
  inner.c = 9.0;
  const ShapePtr box = primitive(outer);
  const BooleanResult cut = boolean(BooleanOp::Cut, {box.get()}, *primitive(inner));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const Shape& tray = *cut.pieces.front().shape;
  std::vector<int> owner(static_cast<std::size_t>(tray.edge_count()), -1);
  int picked = 0;
  for (int e = 0; e < tray.edge_count(); ++e) {
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(tray.edge(e)));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(tray.edge(e)));
    const auto at = [](const gp_Pnt& p, double x, double y, double z) {
      return p.Distance(gp_Pnt(x, y, z)) < 1e-9;
    };
    const auto runs = [&](double x0, double y0, double z0, double x1, double y1, double z1) {
      return (at(a, x0, y0, z0) && at(b, x1, y1, z1)) || (at(a, x1, y1, z1) && at(b, x0, y0, z0));
    };
    if (runs(0, 0, 10, 20, 0, 10) || runs(0, 0, 10, 0, 20, 10) || runs(0, 0, 0, 0, 0, 10)) {
      owner[static_cast<std::size_t>(e)] = 0;
      ++picked;
    }
  }
  CHECK(picked == 3);
  const std::string fillet_text = detail::overflow_failure(tray, owner, 2.0, "fillet");
  const std::string chamfer_text = detail::overflow_failure(tray, owner, 2.0, "chamfer");
  std::printf("fillet: %s\nchamfer: %s\n", fillet_text.c_str(), chamfer_text.c_str());
  const std::string fillet_said = error_message(fillet_text);
  const std::string chamfer_said = error_message(chamfer_text);
  CHECK(fillet_said.find("the fillet is wider than the face beside its edge") != std::string::npos);
  CHECK(fillet_said.find(", at its corner with the roundings of 2 more edges") != std::string::npos);
  CHECK(fillet_said.find("bevel") == std::string::npos);
  CHECK(chamfer_said.find("the chamfer is wider than the face beside its edge") != std::string::npos);
  CHECK(chamfer_said.find(", at its corner with the bevels of 2 more edges") != std::string::npos);
  CHECK(chamfer_said.find("rounding") == std::string::npos);
}

void test_rims_rounded() {
  const ShapePtr body = link();
  const double before = volume_of(body->occt());
  const std::vector<std::string> rims = circles_at(*body, kWebTop, {80.0 + kLower, 80.0 + kUpper, 80.0 + kRight});
  const Outcome out = rounded(*body, rims, {}, true, "rims");
  check_solid(out, "rims");
  if (out.shape) {
    CHECK(volume_of(out.shape->occt()) < before);
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

// Each rim alone (mitcad#7758): the four together take what they take one by
// one. The two along the lower side end at the large boss, whose foot lies
// nearer to them than 1.5 all the way to the other pocket: each rounding runs
// on beside the boss to the middle of that foot, where it is nearest.
void test_each_rim_rounded_alone() {
  const ShapePtr body = link();
  const double before = volume_of(body->occt());
  const std::vector<std::string> rims = circles_at(*body, kWebTop, {80.0 + kLower, 80.0 + kUpper, 80.0 + kRight});
  CHECK(rims.size() == 4);
  double taken = 0.0;
  // The lower side's two, on both sides of the large boss, and each rounded.
  std::vector<std::string> lower;
  std::vector<ShapePtr> first;
  for (const std::string& rim : rims) {
    const std::string what = "rim " + rim;
    const Outcome out = rounded(*body, {rim}, {}, true, what.c_str());
    check_taken(out, before, what.c_str());
    if (out.shape) {
      taken += before - volume_of(out.shape->occt());
    }
    if (rim.find("side(c48[") != std::string::npos || rim.find("side(c25[") != std::string::npos) {
      lower.push_back(rim);
      first.push_back(out.shape);
    }
  }
  std::printf("the rims one by one take %.6f\n", taken);
  CHECK(std::abs(taken - kRimsTake) < 0.01);
  CHECK(lower.size() == 2);
  if (lower.size() == 2 && first.at(0) && first.at(1)) {
    const Outcome together = rounded(*body, lower, {}, true, "the lower side's rims together");
    check_taken(together, before, "the lower side's rims together");
    for (std::size_t i = 0; i < 2 && together.shape; ++i) {
      const std::string what = "rim " + lower.at(1 - i) + " after the other";
      const Outcome out = rounded(*first.at(i), {lower.at(1 - i)}, {}, true, what.c_str(), "F9");
      check_solid(out, what.c_str());
      if (out.shape) {
        CHECK(std::abs(volume_of(out.shape->occt()) - volume_of(together.shape->occt())) <= 0.02);
        // (The first one's flat end is gone: the second rounding is a face more,
        // or one with the first's.)
        CHECK(out.shape->face_count() <= first.at(i)->face_count());
      }
    }
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

void test_floors_rounded() {
  const ShapePtr body = link();
  const double before = volume_of(body->occt());
  const Outcome out = rounded(*body, {}, faces_up_at(*body, kFloor), true, "floors");
  check_solid(out, "floors");
  if (out.shape) {
    CHECK(volume_of(out.shape->occt()) > before);
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

void test_rims_and_floors_rounded() {
  const ShapePtr body = link();
  const std::vector<std::string> rims = circles_at(*body, kWebTop, {80.0 + kLower, 80.0 + kUpper, 80.0 + kRight});
  const Outcome out = rounded(*body, rims, faces_up_at(*body, kFloor), true, "rims and floors");
  check_solid(out, "rims and floors");
}

// The area of the body's tori of these radii.
double torus_area(const Shape& body, double major, double minor) {
  double area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Torus) {
      continue;
    }
    const gp_Torus torus = surface.Torus();
    if (std::abs(torus.MajorRadius() - major) < 1e-6 && std::abs(torus.MinorRadius() - minor) < 1e-6) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(body.face(f), props);
      area += std::abs(props.Mass());
    }
  }
  return area;
}

// The web's top strip whose outer edge lies on the web's side `side`.
std::string strip_along(const Shape& body, const std::string& side) {
  const std::vector<std::string> outer = circles_at(body, kWebTop, {80.0});
  std::string found;
  for (const std::string& strip : faces_up_at(body, kWebTop)) {
    if (std::any_of(outer.begin(), outer.end(), [&](const std::string& edge) {
          return edge.find(strip + "|") != std::string::npos &&
                 edge.find("F3:side(" + side + "[") != std::string::npos;
        })) {
      CHECK(found.empty());
      found = strip;
    }
  }
  CHECK(!found.empty());
  return found;
}

// A strip rounded at its size: nothing is said of 0.1 % smaller, and its top is
// gone with no sliver left.
void check_strip_gone(const Shape& body, const Shape& made) {
  const auto smaller = [](const std::string& said) { return said.find("0.1 % smaller") != std::string::npos; };
  const std::vector<std::string>& notes = made.notes();
  const std::vector<std::string>& infos = made.infos();
  CHECK(std::none_of(notes.begin(), notes.end(), smaller));
  CHECK(std::none_of(infos.begin(), infos.end(), smaller));
  CHECK(faces_up_at(made, kWebTop).size() + 1 == faces_up_at(body, kWebTop).size());
}

// How much longer the strip along c9 is than the one along c17, on their middle
// line. Their ends are alike, one at a boss of R20 and one at a boss of R10, each
// boss touching the side's R80: they differ in the length between them alone.
double longer_by() {
  const double upper = std::abs(gp_Vec2d(p12, p4).Angle(gp_Vec2d(p12, p1)));
  const double right = std::abs(gp_Vec2d(p20, p1).Angle(gp_Vec2d(p20, p8)));
  return (80.0 + kRadius) * (upper - right);
}

// The height at which with_sharp_foot cuts: 0.05 over the web's top, as the
// half round touches the top's plane itself.
constexpr double kFootCut = kWebTop + 0.05;

// The space of a foot: a box round the boss of radius `boss` about `c`, from
// kFootCut to 14, over the foot's end at 13.5.
TopoDS_Shape foot_space(const gp_Pnt2d& c, double boss) {
  const double half = boss + 2.0;
  return BRepPrimAPI_MakeBox(gp_Pnt(c.X() - half, c.Y() - half, kFootCut), gp_Pnt(c.X() + half, c.Y() + half, 14.0))
      .Shape();
}

// Whether the surface is a rounding's. The input has only planes and upright
// cylinders, and so has a body with a sharp foot beside its roundings.
bool is_blend(const BRepAdaptor_Surface& surface) {
  if (surface.GetType() == GeomAbs_Plane) {
    return false;
  }
  return surface.GetType() != GeomAbs_Cylinder ||
         std::abs(std::abs(surface.Cylinder().Axis().Direction().Z()) - 1.0) > 1e-9;
}

// Whether the surface is the outer wall of the boss of radius `boss` about `c`.
bool is_boss_wall(const BRepAdaptor_Surface& surface, const gp_Pnt2d& c, double boss) {
  if (surface.GetType() != GeomAbs_Cylinder || is_blend(surface)) {
    return false;
  }
  const gp_Pnt axis = surface.Cylinder().Axis().Location();
  return std::abs(surface.Cylinder().Radius() - boss) < 1e-6 && gp_Pnt2d(axis.X(), axis.Y()).Distance(c) < 1e-6;
}

// The rounding of a foot, measured by its faces. By volume, as what the body
// has over the web's top in foot_space, one and the same body gave 1.464 to
// 1.524, depending on where the boss's seam lies (small differences of two
// booleans' volumes of 1072).
struct FootBlend {
  // The highest point of the edges that a blend face shares with the boss's
  // wall; 0 where there is none. A blend on another wall does not count.
  double reach = 0.0;
  // The area of all blend faces at the boss: those whose centre of mass lies
  // within 2 of its wall (the feet's lie within 0.7, the long roundings' 8 and
  // more away). Of any number and kind of surface.
  double area = 0.0;
};

FootBlend foot_blend(const TopoDS_Shape& made, const gp_Pnt2d& c, double boss) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> wall;
  for (TopExp_Explorer ex(made, TopAbs_FACE); ex.More(); ex.Next()) {
    if (is_boss_wall(BRepAdaptor_Surface(TopoDS::Face(ex.Current())), c, boss)) {
      TopExp::MapShapes(ex.Current(), TopAbs_EDGE, wall);
    }
  }
  FootBlend found;
  for (TopExp_Explorer ex(made, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face face = TopoDS::Face(ex.Current());
    if (!is_blend(BRepAdaptor_Surface(face))) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props, 1e-10);
    const gp_Pnt middle = props.CentreOfMass();
    if (std::abs(gp_Pnt2d(middle.X(), middle.Y()).Distance(c) - boss) < 2.0) {
      found.area += std::abs(props.Mass());
    }
    for (TopExp_Explorer of_face(face, TopAbs_EDGE); of_face.More(); of_face.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(of_face.Current());
      if (BRep_Tool::Degenerated(edge) || !wall.Contains(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      constexpr int kSteps = 200; // (Less than 0.1 apart.)
      for (int i = 0; i <= kSteps; ++i) {
        found.reach = std::max(found.reach, curve.Value(first + (last - first) * i / kSteps).Z());
      }
    }
  }
  return found;
}

// What the test asks of a foot: a ball of the radius rolled in the corner of
// the web's top and the boss's wall touches that wall a radius over the top.
bool foot_is_round(const FootBlend& foot) { return std::abs(foot.reach - (kWebTop + kRadius)) <= 0.01; }

// What the test asks of the same foot on the two strips: blend faces of the
// same area.
bool feet_alike(const FootBlend& foot, const FootBlend& other) { return std::abs(foot.area - other.area) <= 0.01; }

// `made` with the foot at that boss left sharp: all of it in foot_space is cut
// away and the input's boss put back there. The rest of `made` stays, its half
// round too: the whole input would touch that along its crest. So its blend
// faces still reach kFootCut on the boss's wall, 12.05 and not 12.
TopoDS_Shape with_sharp_foot(const TopoDS_Shape& made, const TopoDS_Shape& body, const gp_Pnt2d& c, double boss) {
  const TopoDS_Shape space = foot_space(c, boss);
  const TopoDS_Shape rest = BRepAlgoAPI_Cut(BRepBuilderAPI_Copy(made).Shape(), space).Shape();
  const TopoDS_Shape whole = BRepAlgoAPI_Common(BRepBuilderAPI_Copy(body).Shape(), space).Shape();
  return BRepAlgoAPI_Fuse(rest, whole).Shape();
}

// foot_blend of `made` with that foot left sharp. The booleans can be wrong
// without an error, and a "no" to a wrong body proves nothing: it is one valid
// closed solid and has lost what a foot holds over kFootCut, 1 to 2 mm3.
FootBlend sharp_foot_blend(const Shape& made, const Shape& body, const gp_Pnt2d& c, double boss) {
  const TopoDS_Shape sharp = with_sharp_foot(made.occt(), body.occt(), c, boss);
  if (sharp.IsNull()) {
    throw std::runtime_error("the body with a sharp foot was not made");
  }
  CHECK(solid_count(sharp) == 1);
  CHECK(closed_shells(sharp));
  CHECK(BRepCheck_Analyzer(sharp).IsValid());
  const double lost = volume_of(made.occt()) - volume_of(sharp);
  std::printf("the foot at R%.0f left sharp: %.6f mm3 less\n", boss, lost);
  CHECK(lost > 1.0);
  CHECK(lost < 2.0);
  const FootBlend foot = foot_blend(sharp, c, boss);
  // (Its blend is still found on the wall, under the cut.)
  CHECK(foot.reach > kWebTop);
  return foot;
}

// The blend faces of the body, for the log: tori with their radii, others by
// the number of their kind of surface.
void print_blends(const Shape& body, const char* what) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    const gp_Pnt middle = props.CentreOfMass();
    const bool torus = surface.GetType() == GeomAbs_Torus;
    std::printf("%s: blend face %d, kind %d, R%.4f r%.4f, area %.4f about (%.2f, %.2f, %.2f)\n", what, f,
                static_cast<int>(surface.GetType()), torus ? surface.Torus().MajorRadius() : 0.0,
                torus ? surface.Torus().MinorRadius() : 0.0, std::abs(props.Mass()), middle.X(), middle.Y(),
                middle.Z());
  }
}

// The strip picked as a face, rounded 0.1 % smaller as the retry does: its
// sliver, between roundings under and over its plane, is left and not given to
// the kernel's removal (mitcad#7245).
void check_sliver_stays(const Shape& body, const std::string& strip) {
  FilletSet set;
  set.faces = {strip};
  set.radius = kRadius * 0.999;
  const ShapePtr smaller = fillet("F8", body, {set}, true);
  CHECK(smaller != nullptr);
  if (!smaller) {
    return;
  }
  const detail::Strips found = detail::strips_to_remove(*smaller, body, kRadius);
  std::printf("sliver of %s: %zu to remove, %zu left\n", strip.c_str(), found.faces.size(), found.left.size());
  CHECK(found.faces.empty());
  CHECK(found.left.size() == 1);
  CHECK(detail::without_strips(*smaller, body, kRadius) == nullptr);
}

// The top of a bar 3 wide rounded along both sides 0.1 % smaller than half its
// width: both roundings lie under the sliver's plane and end walls close it, so
// its removal is asked of the kernel as before.
void test_sliver_between_convex_roundings_is_removed() {
  PrimitiveSpec bar;
  bar.feature = "F1";
  bar.a = 20.0;
  bar.b = 3.0;
  bar.c = 10.0;
  const ShapePtr body = primitive(bar);
  const std::vector<std::string> tops = faces_up_at(*body, 10.0);
  CHECK(tops.size() == 1);
  FilletSet set;
  set.radius = kRadius * 0.999;
  for (int e = 0; e < body->edge_count(); ++e) {
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(body->edge(e)));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(body->edge(e)));
    if (std::abs(a.Z() - 10.0) < 1e-9 && std::abs(b.Z() - 10.0) < 1e-9 && std::abs(a.X() - b.X()) > 1.0) {
      set.edges.push_back(body->edge_name(e));
    }
  }
  CHECK(set.edges.size() == 2);
  if (tops.size() != 1 || set.edges.size() != 2) {
    return;
  }
  const ShapePtr smaller = fillet("F8", *body, {set}, true);
  CHECK(smaller != nullptr);
  if (!smaller) {
    return;
  }
  const detail::Strips found = detail::strips_to_remove(*smaller, *body, kRadius);
  std::printf("sliver of the bar: %zu to remove, %zu left\n", found.faces.size(), found.left.size());
  CHECK(found.faces == smaller->find_faces(tops.front()));
  CHECK(found.faces.size() == 1);
  CHECK(found.left.empty());
}

// What builds of the web's top: the strip along its side c9, whose rounding
// runs into a boss's foot in a cusp, and each outer edge alone.
void test_strip_and_outer_edges_that_build() {
  const ShapePtr body = link();
  const double before = volume_of(body->occt());
  const std::vector<std::string> outer = circles_at(*body, kWebTop, {80.0});
  CHECK(outer.size() == 3);
  const std::string strip = strip_along(*body, "c9");
  if (!strip.empty()) {
    const std::string what = "strip " + strip;
    const Outcome out = rounded(*body, {}, {strip}, true, what.c_str());
    check_taken(out, before, what.c_str());
    // (The roundings of its two long edges are one torus.)
    if (out.shape) {
      check_strip_gone(*body, *out.shape);
      CHECK(std::abs(volume_of(out.shape->occt()) - kStripRounded) <= 0.02);
      CHECK(std::abs(torus_area(*out.shape, 80.0 + kRadius, kRadius) - 207.06) <= 0.1);
    }
    check_sliver_stays(*body, strip);
  }
  for (const std::string& edge : outer) {
    const std::string what = "outer edge " + edge;
    check_taken(rounded(*body, {edge}, {}, true, what.c_str()), before, what.c_str());
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

void test_rims_and_outer_edges_rounded() {
  const ShapePtr body = link();
  const double before = volume_of(body->occt());
  std::vector<std::string> edges = circles_at(*body, kWebTop, {80.0 + kLower, 80.0 + kUpper, 80.0 + kRight});
  CHECK(edges.size() == 4);
  const std::vector<std::string> outer = circles_at(*body, kWebTop, {80.0});
  CHECK(outer.size() == 3);
  edges.insert(edges.end(), outer.begin(), outer.end());
  const Outcome out = rounded(*body, edges, {}, true, "rims and outer edges");
  check_solid(out, "rims and outer edges");
  if (out.shape) {
    CHECK(std::abs(before - volume_of(out.shape->occt()) - kRimsAndOuterTake) <= 0.4);
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

// The right strip (along the side about the third centre, F3's side c17)
// picked as a face. The large boss's cylinder has its seam at its circle's
// angle 0, the point (20, 0), which lies on the strip's foot about 2 mm from
// the cusp where the outer edge runs into it, so that the foot is two edges
// there. The kernel's rounding of that foot is open beside the cusp
// (mitcad#3817); with the seam turned onto the boss's free side the foot is one
// edge, as the upper strip's are, and it builds (W-536, over_near_seams). The
// test pins that layout, and measures the result by the upper strip's, whose
// ends are alike.
void test_right_strip_foot_cut_by_the_seam() {
  const ShapePtr body = link();
  const std::string strip = strip_along(*body, "c17");
  int feet = 0;
  bool at_seam = false;
  for (int f = 0; f < body->face_count(); ++f) {
    if (strip.empty() || body->face_names(f).empty() || body->face_names(f).front() != strip) {
      continue;
    }
    for (TopExp_Explorer ex(body->face(f), TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = body->edge_index(ex.Current());
      if (e < 0) {
        continue;
      }
      const BRepAdaptor_Curve curve(body->edge(e));
      if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 20.0) < 1e-6) {
        ++feet;
        for (const TopoDS_Vertex& v : {TopExp::FirstVertex(body->edge(e)), TopExp::LastVertex(body->edge(e))}) {
          at_seam = at_seam || BRep_Tool::Pnt(v).Distance(gp_Pnt(20.0, 0.0, kWebTop)) < 1e-6;
        }
      }
    }
  }
  std::printf("right strip %s: %d foot edges at the large boss, at the seam %d\n", strip.c_str(), feet,
              at_seam ? 1 : 0);
  CHECK(feet == 2);
  CHECK(at_seam);
  const std::string upper_strip = strip_along(*body, "c9");
  if (strip.empty() || upper_strip.empty()) {
    return;
  }
  const double before = volume_of(body->occt());
  check_chain_adds_nothing(*body, {}, {strip});
  const Outcome out = rounded(*body, {}, {strip}, true, "the right strip");
  check_taken(out, before, "the right strip");
  const Outcome upper = rounded(*body, {}, {upper_strip}, true, "the upper strip");
  check_taken(upper, before, "the upper strip");
  if (out.shape && upper.shape) {
    // (The upper strip has its own anchor: the two could be wrong alike.)
    CHECK(std::abs(volume_of(upper.shape->occt()) - kStripRounded) <= 0.02);
    check_strip_gone(*body, *out.shape);
    // What the half round takes of a rectangle 3 wide and 1.5 high, along
    // the length that the upper strip has more.
    const double section = (2.0 - kPi / 2.0) * kRadius * kRadius;
    const double reckoned = volume_of(upper.shape->occt()) + section * longer_by();
    const double top = torus_area(*out.shape, 80.0 + kRadius, kRadius);
    const double upper_top = torus_area(*upper.shape, 80.0 + kRadius, kRadius);
    std::printf("reckoned %.6f; the top's rounding %.4f, the upper strip's %.4f; faces %d, %d\n", reckoned, top,
                upper_top, out.shape->face_count(), upper.shape->face_count());
    CHECK(std::abs(volume_of(out.shape->occt()) - reckoned) <= 0.001);
    CHECK(std::abs(top - (upper_top - kPi * kRadius * longer_by())) <= 0.1);
    print_blends(*out.shape, "the right strip");
    print_blends(*upper.shape, "the upper strip");
    // The feet's roundings, at the large boss and at the small one, measured by
    // their faces: how high they reach on the boss's wall, and their areas,
    // which are the same on both strips.
    struct Foot {
      double boss;
      gp_Pnt2d right;
      gp_Pnt2d upper;
    };
    for (const Foot& at : {Foot{20.0, p1, p1}, Foot{10.0, p8, p4}}) {
      const FootBlend foot = foot_blend(out.shape->occt(), at.right, at.boss);
      const FootBlend upper_foot = foot_blend(upper.shape->occt(), at.upper, at.boss);
      std::printf("foot at R%.0f: up to %.6f, area %.8f; the upper strip's up to %.6f, area %.8f\n", at.boss,
                  foot.reach, foot.area, upper_foot.reach, upper_foot.area);
      CHECK(foot_is_round(foot));
      CHECK(foot_is_round(upper_foot));
      CHECK(feet_alike(foot, upper_foot));
      // The same checks say no to a foot left sharp, and when one of the two is.
      const FootBlend sharp = sharp_foot_blend(*out.shape, *body, at.right, at.boss);
      const FootBlend upper_sharp = sharp_foot_blend(*upper.shape, *body, at.upper, at.boss);
      std::printf("left sharp at R%.0f: up to %.6f, area %.8f; the upper strip's up to %.6f, area %.8f\n", at.boss,
                  sharp.reach, sharp.area, upper_sharp.reach, upper_sharp.area);
      CHECK(!foot_is_round(sharp));
      CHECK(!foot_is_round(upper_sharp));
      CHECK(!feet_alike(sharp, upper_foot));
      CHECK(!feet_alike(foot, upper_sharp));
    }
    CHECK(out.shape->face_count() <= upper.shape->face_count());
  }
  CHECK_NEAR(volume_of(body->occt()), before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_web_pocket_cusps) {
  test::guarded("test_corner_words_follow_the_command", test::test_corner_words_follow_the_command);
  test::guarded("test_rims_rounded", test::test_rims_rounded);
  test::guarded("test_each_rim_rounded_alone", test::test_each_rim_rounded_alone);
  test::guarded("test_floors_rounded", test::test_floors_rounded);
  test::guarded("test_rims_and_floors_rounded", test::test_rims_and_floors_rounded);
  test::guarded("test_strip_and_outer_edges_that_build", test::test_strip_and_outer_edges_that_build);
  test::guarded("test_sliver_between_convex_roundings_is_removed",
                test::test_sliver_between_convex_roundings_is_removed);
  test::guarded("test_rims_and_outer_edges_rounded", test::test_rims_and_outer_edges_rounded);
  test::guarded("test_right_strip_foot_cut_by_the_seam", test::test_right_strip_foot_cut_by_the_seam);
  if (test::failures == 0) {
    std::puts("test_fillet_web_pocket_cusps: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
