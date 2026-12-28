// SPDX-License-Identifier: MIT
// Offset Face and Press Pull's Offset on the inside of a bracelet
// (mitcad#5729): a closed band whose inner wall is a wavy chain of faces
// joined smoothly, with rounded detail fused round its outside, its inner
// wall moved -0.5 mm (into the material, the opening wider) from one pick
// with Tangent Chain on. The reported design failed with "the faces cannot
// be moved: the body rebuilt around them does not close up …"; the design
// itself was not sent, so the band is built as its picture shows it:
//
// - The band 10 mm high between Z = 0 and Z = 10, its outside a cylinder
//   36 mm in radius, its inside twelve cubic Bezier pieces of one closed
//   uniform cubic B-spline whose control points alternate 35 and 25 mm from
//   the axis every 30 degrees: six waves from 26.8 to 30.6 mm, the pieces
//   meeting with one tangent (and curvature), the tightest bend 5.8 mm in
//   radius at the crests. Twelve faces of the inner wall, each meeting the
//   next along a smooth edge and the flat top and bottom at a sharp one.
// - Round its outside two rings (tori 36 mm round, 2.2 mm thick, at Z = 3.2
//   and 6.8) that cross each other and the cylinder, and six beads (balls
//   2.5 mm in radius, 37.5 mm from the axis at mid-height) that cross both
//   rings: rounded detail intersecting itself, far from the inner wall.
//
// Wanted, for -0.5 mm and a smaller -0.1 mm, and for +0.5 mm (Offset's
// valid positive offsets stay): one valid solid, no free edges, every face
// of the band still there by its name and no face more; each of three by
// two points of each inner face moved by the distance along its normal lies
// on the result and on the moved face of its name, the material on its one
// side and none on the other; the change of volume that of the opening's
// outline offset by the distance (its area A + L d + pi d^2 for a closed
// smooth outline, times the height); the rings, the beads and the outer
// wall where they were. One pick with the chain on and the twelve faces
// listed with it off give the same body (at -0.5 mm). The band given stays
// as it was. An offset of +6 mm into the opening, past the crests' bend,
// would fold the moved wall over itself: it is refused in words, without
// names, and the band stays as it was. (The wall turns back at each crest by
// 0.0027 mm there, which BRepCheck does not find: OCCT port patch 6846
// measures it.)
//
// On a failure the shell trace of that offset is printed (each way the
// offset tried, with its reason), so the check's log tells where it failed.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 10.0;
constexpr double kOuter = 36.0;
constexpr int kPieces = 12;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

double area_of(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

int solids_in(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Edges that bound only one face (a seam counts twice in its face).
int free_edges_in(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  int count = 0;
  for (int i = 1; i <= map.Extent(); ++i) {
    if (map(i).Extent() == 1 && !BRep_Tool::Degenerated(TopoDS::Edge(map.FindKey(i)))) {
      ++count;
    }
  }
  return count;
}

TopAbs_State state_of(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State();
}

double distance_between(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 1e9;
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr joined(const ShapePtr& body, const ShapePtr& tool) {
  return body && tool ? one_piece(BooleanOp::Join, *body, *tool) : nullptr;
}

// The band's profile: the outer circle c13 and the wavy opening of twelve
// cubic Bezier pieces c1..c12 (the spans of one closed uniform cubic
// B-spline), each piece's ends shared exactly with its neighbours'.
Region band_profile() {
  std::array<gp_Pnt2d, kPieces> controls;
  for (int i = 0; i < kPieces; ++i) {
    const double angle = 2.0 * kPi * i / kPieces;
    const double radius = i % 2 == 0 ? 35.0 : 25.0;
    controls[static_cast<std::size_t>(i)] = gp_Pnt2d(radius * std::cos(angle), radius * std::sin(angle));
  }
  const auto control = [&controls](int i) {
    return controls[static_cast<std::size_t>((i % kPieces + kPieces) % kPieces)].XY();
  };
  // The curve at knot i: (P[i-1] + 4 P[i] + P[i+1]) / 6.
  std::array<gp_Pnt2d, kPieces> knots;
  for (int i = 0; i < kPieces; ++i) {
    knots[static_cast<std::size_t>(i)] = gp_Pnt2d((control(i - 1) + 4.0 * control(i) + control(i + 1)) / 6.0);
  }
  Loop opening;
  for (int i = 0; i < kPieces; ++i) {
    Segment piece;
    piece.name = "c" + std::to_string(i + 1);
    piece.kind = SegmentKind::BSpline;
    piece.degree = 3;
    piece.poles = {knots[static_cast<std::size_t>(i)], gp_Pnt2d((2.0 * control(i) + control(i + 1)) / 3.0),
                   gp_Pnt2d((control(i) + 2.0 * control(i + 1)) / 3.0),
                   knots[static_cast<std::size_t>((i + 1) % kPieces)]};
    piece.knots = {0.0, 1.0};
    piece.multiplicities = {4, 4};
    opening.segments.push_back(piece);
  }
  Region region = circle_region(0.0, 0.0, kOuter);
  region.loops.front().segments.front().name = "c13";
  region.name = "r{c13,c1}";
  region.loops.push_back(opening);
  return region;
}

ShapePtr band() {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {band_profile()};
  spec.start = 0.0;
  spec.end = kHeight;
  ShapePtr body = extrude(spec);
  for (int k = 0; k < 2 && body; ++k) {
    PrimitiveSpec ring;
    ring.feature = "F" + std::to_string(3 + k);
    ring.kind = PrimitiveKind::Torus;
    ring.frame.origin = gp_Pnt(0.0, 0.0, k == 0 ? 3.2 : 6.8);
    ring.a = kOuter;
    ring.b = 2.2;
    body = joined(body, primitive(ring));
  }
  for (int k = 0; k < 6 && body; ++k) {
    const double angle = kPi / 12.0 + kPi / 3.0 * k;
    PrimitiveSpec bead;
    bead.feature = "F" + std::to_string(5 + k);
    bead.kind = PrimitiveKind::Sphere;
    bead.frame.origin = gp_Pnt(37.5 * std::cos(angle), 37.5 * std::sin(angle), 5.0);
    bead.a = 2.5;
    body = joined(body, primitive(bead));
  }
  return body;
}

// The faces of the wavy opening: neither flat nor on a cylinder, ring or
// ball.
std::vector<int> inner_wall(const Shape& body) {
  std::vector<int> faces;
  for (int f = 0; f < body.face_count(); ++f) {
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(body.face(f)).GetType();
    if (type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Torus && type != GeomAbs_Sphere) {
      faces.push_back(f);
    }
  }
  return faces;
}

struct Sample {
  gp_Pnt point;
  gp_Dir normal; // out of the material
};

// Three by two points of a face with its normal out of the material.
std::vector<Sample> samples_of(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  std::vector<Sample> samples;
  for (const double fu : {0.2, 0.5, 0.8}) {
    for (const double fv : {0.25, 0.75}) {
      gp_Pnt point;
      gp_Vec du;
      gp_Vec dv;
      surface.D1(u0 + fu * (u1 - u0), v0 + fv * (v1 - v0), point, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() < 1e-9) {
        continue;
      }
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      samples.push_back({point, gp_Dir(normal)});
    }
  }
  return samples;
}

// The faces of `shape` with the name `name` or its pieces' "<name>#k".
std::vector<int> faces_named_like(const Shape& shape, const std::string& name) {
  std::vector<int> found;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& n : shape.face_names(f)) {
      if (n == name || n.rfind(name + "#", 0) == 0) {
        found.push_back(f);
        break;
      }
    }
  }
  return found;
}

// The text a person reads of a refusal: before its places' last line.
std::string plain_message(const std::string& what) {
  const std::size_t tail = what.find(kPlacedTail);
  return tail == std::string::npos ? what : what.substr(0, tail);
}

// The offset, or null with its reason and its shell trace printed.
ShapePtr offset_traced(const char* what, const Shape& body, const std::vector<std::string>& faces, double distance,
                       bool chain) {
  const mitcad::geometry::detail::ShellTraceCapture trace;
  ShapePtr moved;
  std::string failure;
  try {
    moved = offset_faces("F20", body, faces, distance, chain);
  } catch (const std::exception& error) {
    failure = error.what();
  }
  if (!moved || !BRepCheck_Analyzer(moved->occt()).IsValid() || solids_in(moved->occt()) != 1) {
    std::printf("%s by %g: %s\n", what, distance,
                moved ? "not one valid solid" : ("refused: " + failure).c_str());
    const std::vector<std::string> lines = trace.lines();
    std::printf("%s: its shell trace (%zu lines)\n", what, lines.size());
    for (const std::string& line : lines) {
      std::printf("%s trace: %s\n", what, line.c_str());
    }
    std::fflush(stdout);
  }
  return moved;
}

// The band given, as it was before the offsets.
struct Before {
  double volume = 0.0;
  int faces = 0;
};

void check_unchanged(const Shape& body, const Before& before) {
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(body.face_count() == before.faces);
  CHECK_NEAR(volume_of(body.occt()), before.volume);
}

// The moved band: one valid solid without free edges, every face by its
// name and no face more, the inner wall at the distance from where it was
// with the material on its one side only, the volume of the opening's
// outline offset, the outside where it was.
void check_moved(const Shape& body, const std::vector<int>& wall, const Shape& moved, double distance) {
  CHECK(BRepCheck_Analyzer(moved.occt()).IsValid());
  CHECK(solids_in(moved.occt()) == 1);
  CHECK(free_edges_in(moved.occt()) == 0);
  CHECK(moved.face_count() == body.face_count());
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (faces_named_like(moved, name).empty()) {
        std::printf("  by %g: the face %s is missing\n", distance, name.c_str());
        CHECK(false);
      }
    }
  }
  double wall_area = 0.0;
  double worst = 0.0;
  for (const int f : wall) {
    wall_area += area_of(body.face(f));
    const std::vector<int> images = faces_named_like(moved, body.face_names(f).front());
    CHECK(!images.empty());
    for (const Sample& sample : samples_of(body.face(f))) {
      const gp_Vec along(sample.normal);
      const gp_Pnt there = sample.point.Translated(along * distance);
      double off = 1e9;
      for (const int g : images) {
        off = std::min(off, distance_between(moved.face(g), there));
      }
      worst = std::max(worst, off);
      // The material on the inside of the new wall, none on its outside.
      CHECK(state_of(moved.occt(), sample.point.Translated(along * (distance - 0.2))) == TopAbs_IN);
      CHECK(state_of(moved.occt(), sample.point.Translated(along * (distance + 0.2))) == TopAbs_OUT);
    }
  }
  std::printf("  by %g: the moved points lie at most %.3g mm off the moved wall\n", distance, worst);
  CHECK(worst < 1e-4);
  // A closed smooth outline offset by t encloses A + L t + pi t^2; the
  // opening grows by -distance.
  const double length = wall_area / kHeight;
  const double expected = -kHeight * (length * -distance + kPi * distance * distance);
  const double change = volume_of(moved.occt()) - volume_of(body.occt());
  std::printf("  by %g: the volume changed by %.4f mm3, expected %.4f\n", distance, change, expected);
  CHECK_NEAR_TOL(change, expected, 1e-3);
  // The outside (outer wall, rings, beads) and the flat ends' outer parts
  // stay where they were.
  for (int f = 0; f < body.face_count(); ++f) {
    if (std::find(wall.begin(), wall.end(), f) != wall.end()) {
      continue;
    }
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(body.face(f)).GetType();
    if (type == GeomAbs_Plane) {
      continue;
    }
    const std::optional<SurfacePoint> point = face_inner_point(body.face(f));
    CHECK(point.has_value());
    if (point) {
      CHECK(distance_between(moved.occt(), point->point) < 1e-6);
    }
  }
}

void test_inner_wall_offset_from_one_pick() {
  const ShapePtr body = band();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(solids_in(body->occt()) == 1);
  const std::vector<int> wall = inner_wall(*body);
  CHECK(wall.size() == static_cast<std::size_t>(kPieces));
  if (wall.size() != static_cast<std::size_t>(kPieces)) {
    return;
  }
  // The normals point out of the material: into the opening.
  for (const Sample& sample : samples_of(body->face(wall.front()))) {
    const gp_Vec along(sample.normal);
    CHECK(state_of(body->occt(), sample.point.Translated(along * -0.2)) == TopAbs_IN);
    CHECK(state_of(body->occt(), sample.point.Translated(along * 0.2)) == TopAbs_OUT);
  }
  const Before before{volume_of(body->occt()), body->face_count()};
  const std::string pick = body->face_names(wall.front()).front();
  std::vector<std::string> listed;
  for (const int f : wall) {
    listed.push_back(body->face_names(f).front());
  }
  for (const double distance : {-0.5, -0.1, 0.5}) {
    const ShapePtr chained = offset_traced("one pick, the chain on", *body, {pick}, distance, true);
    CHECK(chained != nullptr);
    if (chained) {
      check_moved(*body, wall, *chained, distance);
    }
    // The setting only chooses the faces, the same twelve either way: at the
    // reported distance the listed ones are offset too.
    if (distance == -0.5) {
      const ShapePtr explicit_set = offset_traced("the twelve faces, the chain off", *body, listed, distance, false);
      CHECK(explicit_set != nullptr);
      if (explicit_set) {
        check_moved(*body, wall, *explicit_set, distance);
      }
      if (chained && explicit_set) {
        CHECK(chained->face_count() == explicit_set->face_count());
        CHECK_NEAR_TOL(volume_of(chained->occt()), volume_of(explicit_set->occt()), 1e-7);
      }
    }
    check_unchanged(*body, before);
  }
}

void test_inner_wall_folded_offset_refused() {
  const ShapePtr body = band();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<int> wall = inner_wall(*body);
  CHECK(!wall.empty());
  if (wall.empty()) {
    return;
  }
  const Before before{volume_of(body->occt()), body->face_count()};
  std::string refusal;
  try {
    const ShapePtr moved = offset_faces("F20", *body, {body->face_names(wall.front()).front()}, 6.0, true);
    std::printf("the folded offset was not refused: %d faces, %s\n", moved ? moved->face_count() : 0,
                moved && BRepCheck_Analyzer(moved->occt()).IsValid() ? "valid" : "not valid");
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  CHECK(!refusal.empty());
  const std::string said = plain_message(refusal);
  std::printf("the folded offset refused: %s\n", said.c_str());
  // In words: no face named, no number.
  CHECK(said.find("F2") == std::string::npos);
  CHECK(said.find_first_of("0123456789") == std::string::npos);
  check_unchanged(*body, before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_wavy_band) {
  test::guarded("test_inner_wall_offset_from_one_pick", test::test_inner_wall_offset_from_one_pick);
  test::guarded("test_inner_wall_folded_offset_refused", test::test_inner_wall_folded_offset_refused);
  if (test::failures == 0) {
    std::puts("test_offset_face_wavy_band: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
