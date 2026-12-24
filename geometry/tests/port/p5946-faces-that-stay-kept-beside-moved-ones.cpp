// SPDX-License-Identifier: MIT
// Port patch 5946 (mitcad#5946): the offset of a solid with some of its
// faces moved and every other face at 0 (BRepOffset_MakeOffset, Skin, sharp
// joins, SetOffsetOnFace) keeps the faces that meet no moved face as they
// are, with their surfaces, edges and vertices.
//
// The reported body carries a thread whose joined faces ran through every
// offset of a cylinder far from it: 2.5 s, and the thread came out loose.
// Here, with OCCT alone:
//
// - a plate 40 x 30 x 10 with two bosses (6 x 6 x 8 and 5 x 4 x 6) and two
//   through holes: a boss's top moved up, its side moved out and in, both
//   bosses' tops together (two groups of faces apart from each other), a hole
//   widened and the other narrowed, a hole and a boss's top together;
// - a stepped shaft (radii 10, 8, a cone 8 to 5, 5): the step of radius 8
//   moved in to 7, up to where the cone is as wide, as built and placed by a
//   location.
//
// Expected: one valid solid of the exact volume and as many faces; every face
// that has no vertex on a moved one still on its own surface (the same
// Geom_Surface; the whole shape's offset gives each of them a new one, so
// this fails without the patch), given by Generated; the given shape as it
// was, its tolerances too.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom_Surface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using Faces = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;
using Moves = std::vector<std::pair<gp_Pnt, double>>;

const double kPi = std::acos(-1.0);

Faces faces_of(const TopoDS_Shape& shape) {
  Faces faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  return faces;
}

TopoDS_Face face_at(const TopoDS_Shape& body, const gp_Pnt& point) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  const Faces faces = faces_of(body);
  for (int i = 1; i <= faces.Extent(); ++i) {
    BRepExtrema_DistShapeShape distance(faces(i), vertex);
    if (distance.IsDone() && distance.Value() < 1e-6) {
      return TopoDS::Face(faces(i));
    }
  }
  return TopoDS_Face();
}

// The surface under the face, without the face's location.
occ::handle<Geom_Surface> surface_of(const TopoDS_Shape& face) {
  TopLoc_Location location;
  return BRep_Tool::Surface(TopoDS::Face(face), location);
}

bool share_a_vertex(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(a, TopAbs_VERTEX, vertices);
  for (TopExp_Explorer v(b, TopAbs_VERTEX); v.More(); v.Next()) {
    if (vertices.Contains(v.Current())) {
      return true;
    }
  }
  return false;
}

// Moves the face at each point by its distance along the outer normal.
void check_moved(const char* what, const TopoDS_Shape& body, const Moves& moves, double volume, int kept) {
  const double tolerance = port::max_tolerance(body);
  BRepOffset_MakeOffset maker;
  maker.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  std::vector<TopoDS_Face> moved;
  for (const auto& [point, distance] : moves) {
    moved.push_back(face_at(body, point));
    CHECK(!moved.back().IsNull());
    if (moved.back().IsNull()) {
      return;
    }
    maker.SetOffsetOnFace(moved.back(), distance);
  }
  maker.MakeOffsetShape();
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape& result = maker.Shape();
  const double made = port::volume_of(result);
  std::printf("%s: volume %.6f, expected %.6f, %d faces\n", what, made, volume, port::count_of(result, TopAbs_FACE));
  CHECK(port::valid(result));
  CHECK(result.ShapeType() == TopAbs_SOLID);
  CHECK(std::abs(made - volume) < 1e-5 * volume);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  CHECK(port::max_tolerance(result) < 1e-5);
  CHECK(port::max_tolerance(body) == tolerance);

  const Faces given = faces_of(body);
  const Faces results = faces_of(result);
  int apart = 0;
  int same = 0;
  for (int i = 1; i <= given.Extent(); ++i) {
    // (each face of the body gives one of the result)
    const NCollection_List<TopoDS_Shape>& images = maker.Generated(given(i));
    CHECK(images.Extent() == 1);
    if (images.Extent() != 1) {
      continue;
    }
    CHECK(results.Contains(images.First()));
    if (std::none_of(moved.begin(), moved.end(),
                     [&](const TopoDS_Face& face) { return share_a_vertex(given(i), face); })) {
      ++apart;
      same += surface_of(images.First()) == surface_of(given(i)) ? 1 : 0;
    }
  }
  std::printf("%s: %d of %d faces apart from the moved ones kept\n", what, same, apart);
  CHECK(apart == kept);
  CHECK(same == apart);
}

TopoDS_Shape cylinder(double x, double y, double z, double r, double h) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp::DZ()), r, h).Shape();
}

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

TopoDS_Shape single_solid(const TopoDS_Shape& shape) {
  TopExp_Explorer solid(shape, TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

void faces_apart_from_the_moved_ones_are_kept_on_a_plate() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(40.0, 30.0, 10.0).Shape();
  const TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(5.0, 5.0, 10.0), 6.0, 6.0, 8.0).Shape();
  const TopoDS_Shape low = BRepPrimAPI_MakeBox(gp_Pnt(30.0, 22.0, 10.0), 5.0, 4.0, 6.0).Shape();
  const TopoDS_Shape bosses = joined(joined(plate, boss), low);
  const TopoDS_Shape one = BRepAlgoAPI_Cut(bosses, cylinder(10.0, 22.0, 0.0, 3.0, 10.0)).Shape();
  const TopoDS_Shape body = single_solid(BRepAlgoAPI_Cut(one, cylinder(28.0, 12.0, 0.0, 4.0, 10.0)).Shape());
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double volume = 12000.0 + 288.0 + 120.0 - 90.0 * kPi - 160.0 * kPi;
  const gp_Pnt top(8.0, 8.0, 18.0);
  const gp_Pnt low_top(32.0, 24.0, 16.0);
  const gp_Pnt side(5.0, 8.0, 14.0);
  const gp_Pnt small(13.0, 22.0, 5.0);
  const gp_Pnt large(32.0, 12.0, 5.0);
  // (the plate's six faces, the two holes, the other boss's five faces)
  check_moved("the boss's top up", body, {{top, 2.0}}, volume + 72.0, 13);
  // (the boss's far side, the plate's bottom and sides, the holes, the other boss)
  check_moved("the boss's side out", body, {{side, 1.5}}, volume + 72.0, 13);
  check_moved("the boss's side in", body, {{side, -1.5}}, volume - 72.0, 13);
  // (the plate's six faces and the two holes)
  check_moved("both bosses' tops up", body, {{top, 2.0}, {low_top, 1.0}}, volume + 72.0 + 20.0, 8);
  // (the bosses' ten faces, the plate's sides, the other hole)
  check_moved("a hole wider", body, {{small, -1.0}}, volume - 70.0 * kPi, 15);
  check_moved("a hole narrower", body, {{large, 1.0}}, volume + 70.0 * kPi, 15);
  // (the plate's sides, the other hole, the other boss)
  check_moved("a hole wider and the boss's top up", body, {{small, -1.0}, {top, 2.0}}, volume - 70.0 * kPi + 72.0, 10);
}
MITCAD_PORT_TEST("5946", faces_apart_from_the_moved_ones_are_kept_on_a_plate);

void faces_apart_from_the_moved_ones_are_kept_on_a_shaft() {
  const TopoDS_Shape cone =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 22.0), gp::DZ()), 8.0, 5.0, 6.0).Shape();
  const TopoDS_Shape steps = joined(joined(joined(cylinder(0.0, 0.0, 0.0, 10.0, 10.0),
                                                  cylinder(0.0, 0.0, 10.0, 8.0, 12.0)),
                                           cone),
                                    cylinder(0.0, 0.0, 28.0, 5.0, 20.0));
  ShapeUpgrade_UnifySameDomain unify(steps);
  unify.Build();
  const TopoDS_Shape shaft = single_solid(unify.Shape());
  CHECK(!shaft.IsNull());
  if (shaft.IsNull()) {
    return;
  }
  // The step of radius 7 runs on up to z = 24, where the cone has it.
  const double volume = kPi * (1000.0 + 49.0 * 14.0 + 500.0 + 4.0 * (49.0 + 35.0 + 25.0) / 3.0);
  const gp_Pnt step(-8.0, 0.0, 16.0);
  // (the wide end's cylinder and bottom, the thin end's cylinder and top)
  check_moved("the shaft's step in", shaft, {{step, -1.0}}, volume, 4);

  gp_Trsf turn;
  turn.SetRotation(gp::OY(), kPi / 6.0);
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(7.0, -3.0, 11.0));
  const gp_Trsf place = turn * shift;
  check_moved("the shaft's step in, placed", shaft.Moved(TopLoc_Location(place)), {{step.Transformed(place), -1.0}},
              volume, 4);
}
MITCAD_PORT_TEST("5946", faces_apart_from_the_moved_ones_are_kept_on_a_shaft);

} // namespace
