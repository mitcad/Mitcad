// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// pieces of one surface of revolution (mitcad#4831): a mirror's copy of a
// profile arc swept round a path's arc, beside the arc's own sweep, left two
// halves of one face where the bodies the files store keep one (a design's
// two revolved faces in two halves each, 152 faces against the file's 150).
// Each half's surface is its own surface of revolution whose meridian is
// its own piece of the arc (a trimmed curve), the mirror's the arc's
// mirror image: OCCT's merge takes surfaces of revolution as one only where
// they are one object, and the join took only planes, cylinders, cones,
// spheres and tori.
//
// A quarter turn about the X axis of the profile between the ellipse's arc
// from (0, 12) to (-4, 10) (centre (0, 10), semi-axes 4 along x and 2 along
// y), the line y = 10 and the line x = 0, mirrored across the plane x = 0
// and fused with it without merging faces: the two halves of the arc's
// surface meet along the arc at x = 0, as do the two halves of the
// cylinder of the line y = 10, and each end of the quarter turn is two
// pieces of one plane. Joined, each is one face.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Elips.hxx>
#include <gp_Trsf.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int faces_of_kind(const Shape& shape, GeomAbs_SurfaceType type) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (BRepAdaptor_Surface(shape.face(i), false).GetType() == type) {
      ++count;
    }
  }
  return count;
}

// The half (x <= 0) revolved a quarter turn about the X axis, fused with its
// mirror image across x = 0; each face named B:f<k>.
ShapePtr two_halves() {
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(0, 10, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 4.0, 2.0);
  const double pi = std::acos(-1.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, pi / 2.0, pi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-4, 10, 0), gp_Pnt(0, 10, 0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 10, 0), gp_Pnt(0, 12, 0)).Edge());
  CHECK(wire.IsDone());
  BRepBuilderAPI_MakeFace profile(wire.Wire(), true);
  CHECK(profile.IsDone());
  BRepPrimAPI_MakeRevol revolution(profile.Face(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), pi / 2.0);
  revolution.Build();
  CHECK(revolution.IsDone());
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  BRepBuilderAPI_Transform mirrored(revolution.Shape(), mirror, true);
  BRepAlgoAPI_Fuse fuse(revolution.Shape(), mirrored.Shape());
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {"B:f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

void test_halves_of_one_surface_of_revolution_are_joined() {
  const ShapePtr body = two_halves();
  std::printf("join revolution pieces: %d faces before, %d on surfaces of revolution\n", body->face_count(),
              faces_of_kind(*body, GeomAbs_SurfaceOfRevolution));
  // The arc's two halves, the cylinder's two and each end's two planes.
  CHECK(body->face_count() == 8);
  CHECK(faces_of_kind(*body, GeomAbs_SurfaceOfRevolution) == 2);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join revolution pieces: %d faces joined, %d on surfaces of revolution\n", joined->face_count(),
              faces_of_kind(*joined, GeomAbs_SurfaceOfRevolution));
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK(joined->face_count() == 4);
  CHECK(faces_of_kind(*joined, GeomAbs_SurfaceOfRevolution) == 1);
  CHECK(std::abs(volume_of(joined->occt()) - volume_of(body->occt())) < 1.0e-7 * volume_of(body->occt()));
  // The joined face holds both halves' names.
  for (int i = 0; i < joined->face_count(); ++i) {
    if (BRepAdaptor_Surface(joined->face(i), false).GetType() == GeomAbs_SurfaceOfRevolution) {
      CHECK(joined->face_names(i).size() == 2);
    }
  }
}

// Two pieces on surfaces of revolution about one axis that meet smoothly
// but whose meridians are not on one curve stay apart: the arc's half
// beside the mirror image of a half of another ellipse's arc (semi-axis 5
// along x), both ending at (0, 12) level there.
void test_other_meridians_stay_apart() {
  const double pi = std::acos(-1.0);
  const auto half = [pi](double major) {
    const gp_Elips ellipse(gp_Ax2(gp_Pnt(0, 10, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), major, 2.0);
    BRepBuilderAPI_MakeWire wire;
    wire.Add(BRepBuilderAPI_MakeEdge(ellipse, pi / 2.0, pi).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-major, 10, 0), gp_Pnt(0, 10, 0)).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 10, 0), gp_Pnt(0, 12, 0)).Edge());
    BRepBuilderAPI_MakeFace profile(wire.Wire(), true);
    BRepPrimAPI_MakeRevol revolution(profile.Face(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), pi / 2.0);
    revolution.Build();
    return revolution.Shape();
  };
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  BRepBuilderAPI_Transform mirrored(half(5.0), mirror, true);
  BRepAlgoAPI_Fuse fuse(half(4.0), mirrored.Shape());
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {"B:f" + std::to_string(k++)}});
  }
  const ShapePtr body = std::make_shared<Shape>(fuse.Shape(), names);
  const int before = faces_of_kind(*body, GeomAbs_SurfaceOfRevolution);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join revolution pieces: other meridians: %d and %d faces on surfaces of revolution\n", before,
              faces_of_kind(*joined, GeomAbs_SurfaceOfRevolution));
  CHECK(before == 2);
  CHECK(faces_of_kind(*joined, GeomAbs_SurfaceOfRevolution) == 2);
}

} // namespace

MITCAD_BUNDLED_TEST(join_revolution_pieces) {
  test::guarded("halves_of_one_surface_of_revolution_are_joined",
                test_halves_of_one_surface_of_revolution_are_joined);
  test::guarded("other_meridians_stay_apart", test_other_meridians_stay_apart);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("pieces of one surface of revolution are joined: ok\n");
  return 0;
}
