// SPDX-License-Identifier: MIT
// A chamfer whose chain runs round a rounded corner smaller than its
// distance (mitcad#4563, MitCad Cloud report #1794). On the flat face
// beside the chamfered edge the bevel's line round a convex arc of radius
// r lies on an arc of radius r - d; past d = r it crosses itself, and the
// geometry kernel's bevel folded over there into spikes and thin faces,
// kept with at most a warning. Now such a chamfer is refused before it is
// built, in words that name the largest distance that fits, the edge and
// the rounded corner's face painted.
//
// The body, as the report's design has it: a cylinder of radius 15, 10
// high, with a slot 6 wide cut into its side from x = 12 outwards, through
// its whole height; the slot's two vertical edges with the cylinder's side
// rounded with 2. The top rim (the cylinder's arc) is chamfered with
// Tangent Chain on, so the chain runs on round both roundings and along the
// slot's walls to its back wall:
//
//   - Equal Distance 1.5: one valid closed solid, no warning, nothing of it
//     past the body, no face under 0.01 mm2;
//   - Equal Distance 2.5: refused, "… would cross itself there; at most 2
//     mm fits", no names in the message, the rim's edge round a rounding
//     and the rounding's face as its places;
//   - Two Distances, 2.5 along the top (the Reference Face) and 1.5 down
//     the side: refused, at most 2 mm as Distance;
//   - Two Distances, 1.5 along the top and 2.5 down the side: the bevel's
//     line down the side runs straight along the roundings' cylinders, so
//     it fits: one valid closed solid, no warning;
//   - Tangent Chain off, the cylinder's arc alone at 2.5: no refusal of
//     this kind (its run-on past the arc's ends is no bevel round the
//     roundings at its width).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 15.0;
constexpr double kHeight = 10.0;
constexpr double kRounding = 2.0;

// The cylinder with its slot, the slot's outer edges rounded; its faces
// named by what they are: top, bottom, side (the cylinder), wall_left and
// wall_right (the slot's walls at y = -3 and 3), back (its wall at x =
// 12), round_left and round_right (the roundings).
ShapePtr slotted() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(kRadius, kHeight).Shape();
  const TopoDS_Shape slot = BRepPrimAPI_MakeBox(gp_Pnt(12.0, -3.0, -1.0), gp_Pnt(20.0, 3.0, kHeight + 1.0)).Shape();
  BRepAlgoAPI_Cut cut(cylinder, slot);
  cut.Build();
  CHECK(cut.IsDone());
  BRepFilletAPI_MakeFillet rounding(cut.Shape());
  int corners = 0;
  // Each edge once (an explorer meets an edge once per face it bounds).
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(cut.Shape(), TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line || std::abs(curve.Line().Direction().Z()) < 1.0 - 1.0e-9) {
      continue;
    }
    const gp_Pnt p = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (p.X() > 13.0) {
      rounding.Add(kRounding, edge);
      ++corners;
    }
  }
  CHECK(corners == 2);
  rounding.Build();
  CHECK(rounding.IsDone());
  const TopoDS_Shape body = rounding.Shape();
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    std::string name;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const gp_Dir n = plane.Axis().Direction();
      if (std::abs(n.Z()) > 1.0 - 1.0e-9) {
        name = plane.Location().Z() > 0.5 * kHeight ? "top" : "bottom";
      } else if (std::abs(n.Y()) > 1.0 - 1.0e-9) {
        name = plane.Location().Y() > 0.0 ? "wall_right" : "wall_left";
      } else {
        name = "back";
      }
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder_of = surface.Cylinder();
      if (cylinder_of.Radius() > kRadius - 1.0) {
        name = "side";
      } else {
        name = cylinder_of.Location().Y() > 0.0 ? "round_right" : "round_left";
      }
    }
    CHECK(!name.empty());
    faces.push_back({face, {name}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The names of the body's edges between a face named `a` and one named
// `b`.
std::vector<std::string> edges_between(const Shape& body, const std::string& a, const std::string& b) {
  std::vector<std::string> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    const std::string first = body.face_names(faces[0]).empty() ? "" : body.face_names(faces[0]).front();
    const std::string second = body.face_names(faces[1]).empty() ? "" : body.face_names(faces[1]).front();
    if ((first == a && second == b) || (first == b && second == a)) {
      found.push_back(body.edge_name(e));
    }
  }
  return found;
}

// The top rim's set: the cylinder's arc, Tangent Chain on.
ChamferSet rim(const Shape& body) {
  ChamferSet set;
  set.edges = edges_between(body, "top", "side");
  CHECK(!set.edges.empty());
  set.tangent_chain = true;
  return set;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double smallest_face_area(const TopoDS_Shape& shape) {
  double smallest = 1.0e300;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    smallest = std::min(smallest, props.Mass());
  }
  return smallest;
}

int solids_of(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  return solids;
}

// A clean bevel: one valid closed solid, no warning, less material than
// the body and nothing of it past the body's box (a spike reaches out of
// it), no face under 0.01 mm2.
void check_clean(const Shape& body, const ShapePtr& result) {
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  CHECK(result->notes().empty());
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  CHECK(volume_of(result->occt()) < volume_of(body.occt()));
  Bnd_Box before;
  Bnd_Box after;
  BRepBndLib::AddOptimal(body.occt(), before, false, false);
  BRepBndLib::AddOptimal(result->occt(), after, false, false);
  double x0, y0, z0, x1, y1, z1;
  double a0, b0, c0, a1, b1, c1;
  before.Get(x0, y0, z0, x1, y1, z1);
  after.Get(a0, b0, c0, a1, b1, c1);
  constexpr double kSlack = 1.0e-5;
  CHECK(a0 >= x0 - kSlack && b0 >= y0 - kSlack && c0 >= z0 - kSlack);
  CHECK(a1 <= x1 + kSlack && b1 <= y1 + kSlack && c1 <= z1 + kSlack);
  CHECK(smallest_face_area(result->occt()) > 0.01);
}

// The error of a chamfer that is to be refused, empty when it builds.
std::string refusal(const Shape& body, const std::vector<ChamferSet>& sets) {
  try {
    static_cast<void>(chamfer("C", body, sets));
    std::fprintf(stderr, "built where it was to be refused\n");
    return {};
  } catch (const std::invalid_argument& error) {
    return error.what();
  }
}

// The refusal's words and places: the message without names, the largest
// distance that fits named, the edge and a rounding painted.
void check_refused(const std::string& error, const std::string& fits) {
  CHECK(!error.empty());
  if (error.empty()) {
    return;
  }
  const std::string message = error_message(error);
  std::fprintf(stderr, "refused: %s\n", message.c_str());
  CHECK(message.find("the chamfer is wider than the rounded corner its edges run round and would cross itself "
                     "there; " +
                     fits) != std::string::npos);
  CHECK(message.find("E{") == std::string::npos);
  CHECK(message.find("round_") == std::string::npos);
  CHECK(message.find("top") == std::string::npos);
  CHECK(error.find("{\"kind\":\"edge\",\"name\":\"E{") != std::string::npos);
  CHECK(error.find("{\"kind\":\"face\",\"name\":\"round_") != std::string::npos);
}

void test_equal_distance_that_fits_builds_clean() {
  const ShapePtr body = slotted();
  ChamferSet set = rim(*body);
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = 1.5;
  check_clean(*body, chamfer("C", *body, {set}));
}

void test_equal_distance_wider_than_the_rounding_is_refused() {
  const ShapePtr body = slotted();
  ChamferSet set = rim(*body);
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = 2.5;
  check_refused(refusal(*body, {set}), "at most 2 mm fits");
}

void test_two_distances_too_wide_along_the_top_is_refused() {
  const ShapePtr body = slotted();
  ChamferSet set = rim(*body);
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = 2.5;  // along the top, the Reference Face
  set.spec.distance2 = 1.5; // down the side
  set.spec.reference_face = "top";
  check_refused(refusal(*body, {set}), "at most 2 mm fits as Distance");
  const std::string error = refusal(*body, {set});
  CHECK(error_message(error).find("Distance 2") == std::string::npos);
}

void test_two_distances_wide_down_the_side_builds_clean() {
  const ShapePtr body = slotted();
  ChamferSet set = rim(*body);
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = 1.5;  // along the top, the Reference Face
  set.spec.distance2 = 2.5; // down the side
  set.spec.reference_face = "top";
  check_clean(*body, chamfer("C", *body, {set}));
}

void test_tangent_chain_off_is_not_refused_so() {
  const ShapePtr body = slotted();
  ChamferSet set = rim(*body);
  set.tangent_chain = false;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = 2.5;
  try {
    const ShapePtr result = chamfer("C", *body, {set});
    CHECK(result != nullptr);
  } catch (const std::exception& error) {
    // (Whatever else it may say, not this refusal.)
    CHECK(std::string(error.what()).find("would cross itself") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_wider_than_rounded_corner) {
  test::guarded("an equal distance that fits builds clean", test::test_equal_distance_that_fits_builds_clean);
  test::guarded("an equal distance wider than the rounding is refused",
                test::test_equal_distance_wider_than_the_rounding_is_refused);
  test::guarded("two distances too wide along the top are refused",
                test::test_two_distances_too_wide_along_the_top_is_refused);
  test::guarded("two distances wide down the side build clean", test::test_two_distances_wide_down_the_side_builds_clean);
  test::guarded("tangent chain off is not refused so", test::test_tangent_chain_off_is_not_refused_so);
  if (test::failures == 0) {
    std::puts("test_chamfer_wider_than_rounded_corner: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
