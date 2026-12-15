// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// the two halves of a full round whose middle line ends where two faces
// that do not lie on one surface meet (mitcad#4762). A strip as wide as
// twice the radius, rounded along both its long edges, is used up: the
// geometry kernel builds two quarter cylinders of one axis meeting along
// the strip's middle line, where the bodies the files store have one half
// cylinder. An imported design's strip of 1 between two sides, rounded with
// 0.5 in four places, ended at an earlier rounding's two tori on either
// side of the middle line; the rule that keeps two pieces of a rounding
// apart where two such faces meet at an end of the edge between them
// (mitcad#4542, for an edge across the rounding, where its contact passes
// from one face of the body onto another) left the halves apart: 87 faces
// against the file's 83. An edge along the rounding (a line along a
// cylinder's axis, a circle round a torus's axis) is no such edge.
//
// A wall 1 thick and 20 long whose top is a half round of 0.5 made of two
// quarter cylinders (the profile's two arcs extruded along x), its end at
// x = 0 cut into a ridge of two planes that meet along the line under the
// middle line's end. The quarters named as two roundings of one fillet:
// joined into one half cylinder holding both names, valid, the volume the
// same. The same wall with its end left square (one end face) joins as
// before. A rounding's pieces split across it still stay apart where the
// contact changes face (test_join_rounding_contact_change.cpp).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kLength = 20.0;
constexpr double kHigh = 10.0;   // the top of the half round
constexpr double kRadius = 0.5;  // half the wall's thickness
constexpr double kRidge = 0.15;  // twice how far the end's corners are cut back

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The wall, its top two quarter cylinders, its end at x = 0 cut into a
// ridge with `ridge`. The quarters are named F9:fillet(E{…a}) and
// F9:fillet(E{…b}), the other faces W:f<k>.
ShapePtr wall(bool ridge) {
  // The wall's section (in the plane x = 0) extruded along x, its top two
  // quarter circles of one centre, each drawn from the wall's side up to
  // the top: extruded as cylinders (canonized), each with its seam where
  // its circle starts, at a side, none on the top line where they meet.
  const double c = kHigh - kRadius;
  const double s = std::sqrt(0.5);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(0, 2.0 * kRadius, 0)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 2.0 * kRadius, 0), gp_Pnt(0, 2.0 * kRadius, c)).Edge());
  for (const double side : {1.0, -1.0}) {
    const gp_Pnt from(0, kRadius + side * kRadius, c);
    const gp_Pnt mid(0, kRadius + side * kRadius * s, c + kRadius * s);
    const gp_Pnt top(0, kRadius, kHigh);
    profile.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(from, mid, top).Value()).Edge());
  }
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, c), gp_Pnt(0, 0, 0)).Edge());
  CHECK(profile.IsDone());
  TopoDS_Shape body = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(),
                                            gp_Vec(kLength, 0, 0), false, true)
                          .Shape();
  if (ridge) {
    // Two triangular prisms along z, each with a side on a plane through
    // the line x = 0, y = 0.5: the end's corners cut back by kRidge / 2.
    for (const double side : {-1.0, 1.0}) {
      const gp_Vec along(2.0 * kRidge, 2.0 * side, 0);
      const gp_Pnt a = gp_Pnt(0, 0.5, -1).Translated(along);
      const gp_Pnt b = gp_Pnt(0, 0.5, -1).Translated(-along);
      const gp_Pnt o(-1, 0.5 + 2.0 * side, -1);
      BRepBuilderAPI_MakePolygon triangle(a, b, o, true);
      const TopoDS_Shape tool =
          BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(triangle.Wire()).Face(), gp_Vec(0, 0, kHigh + 2)).Shape();
      BRepAlgoAPI_Cut cut(body, tool);
      CHECK(cut.IsDone());
      body = cut.Shape();
    }
  }
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "W:f" + std::to_string(k++);
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      name = centre(it.Current()).Y() < 0.5 ? "F9:fillet(E{W:top|W:front})" : "F9:fillet(E{W:top|W:back})";
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(body, names);
}

std::vector<int> cylinders(const Shape& shape) {
  std::vector<int> out;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (BRepAdaptor_Surface(shape.face(f)).GetType() == GeomAbs_Cylinder) {
      out.push_back(f);
    }
  }
  return out;
}

bool holds(const Shape& shape, int face, const std::string& name) {
  const NameList& names = shape.face_names(face);
  return std::find(names.begin(), names.end(), name) != names.end();
}

void check_joined(bool ridge) {
  std::printf("a full round's halves, the wall's end %s\n", ridge ? "a ridge of two planes" : "square");
  const ShapePtr body = wall(ridge);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(cylinders(*body).size() == 2);
  const double before = volume_of(body->occt());
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  const std::vector<int> round = cylinders(*joined);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    return;
  }
  CHECK(holds(*joined, round.front(), "F9:fillet(E{W:top|W:front})"));
  CHECK(holds(*joined, round.front(), "F9:fillet(E{W:top|W:back})"));
  CHECK_NEAR(volume_of(joined->occt()), before);
}

} // namespace

MITCAD_BUNDLED_TEST(join_full_round_middle) {
  check_joined(true);
  check_joined(false);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("test_join_full_round_middle: all checks passed\n");
  return 0;
}
