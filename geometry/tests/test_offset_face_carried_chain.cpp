// SPDX-License-Identifier: MIT
// Offset of faces carrying its tangent chain (mitcad#4531): a plate 200 x
// 120 x 20 (x, y, z from 0) with two pockets 15 deep (floor at z = 5),
// x 60..118 and 138..180, y 43..83, their corners rounded with 3, a rib
// between them (x 118..138). The pockets' rims are rounded with 0.5 and
// their feet with 2. The rib's two walls and their four corner roundings
// are offset by -0.1 (into the rib). The walls joined smoothly to them
// round each pocket (the walls at y = 43 and 83, the far walls, the far
// corner roundings) run along the same direction (z) and move with them;
// the rim and foot roundings run across it and are made again at their own
// radius; the top and the floors stay. So the result is the plate with
// both pockets grown by 0.1 on every side (corners 3.1), rounded at rim
// and foot as before: the same face count, the volume of that plate. A
// pocket without rim and foot roundings grows the same way with nothing
// made again; faces with no direction in common (the plate's flat top)
// move alone, as Offset Face moves them. The roundings are made once by
// the geometry kernel directly (measured by the faces they meet) and once
// by Fillet (read by their names, F2:fillet(E{...}) and F3:fillet(E{...})).

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 20.0;
constexpr double kFloor = 5.0;
constexpr double kCorner = 3.0;
constexpr double kRim = 0.5;
constexpr double kFoot = 2.0;
constexpr double kDistance = -0.1;
// The pockets' outlines: x from, x to, y from, y to.
constexpr double kPockets[2][4] = {{60.0, 118.0, 43.0, 83.0}, {138.0, 180.0, 43.0, 83.0}};

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

bool in_solid(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

// The plate with its pockets grown by `grow` on every side (corners
// kCorner + grow), rounded at the rims and feet where `rounded`; its faces
// named F1:face<i>.
ShapePtr plate(double grow, bool rounded) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(200, 120, kTop)).Shape();
  for (const auto& p : kPockets) {
    TopoDS_Shape tool =
        BRepPrimAPI_MakeBox(gp_Pnt(p[0] - grow, p[2] - grow, kFloor), gp_Pnt(p[1] + grow, p[3] + grow, kTop + 5.0))
            .Shape();
    BRepFilletAPI_MakeFillet corners(tool);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(tool, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box_of(edges(i)).Get(x0, y0, z0, x1, y1, z1);
      if (x1 - x0 < 1e-6 && y1 - y0 < 1e-6) {
        corners.Add(kCorner + grow, TopoDS::Edge(edges(i)));
      }
    }
    corners.Build();
    body = BRepAlgoAPI_Cut(body, corners.Shape()).Shape();
  }
  if (rounded) {
    BRepFilletAPI_MakeFillet rounds(body);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(body, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box_of(edges(i)).Get(x0, y0, z0, x1, y1, z1);
      // Edges of the pockets: within their outlines.
      bool in_pocket = false;
      for (const auto& p : kPockets) {
        in_pocket = in_pocket || (x0 > p[0] - grow - 1e-3 && x1 < p[1] + grow + 1e-3 && y0 > p[2] - grow - 1e-3 &&
                                  y1 < p[3] + grow + 1e-3);
      }
      if (!in_pocket || z1 - z0 > 1e-6) {
        continue;
      }
      if (std::abs(z0 - kTop) < 1e-6) {
        rounds.Add(kRim, TopoDS::Edge(edges(i)));
      } else if (std::abs(z0 - kFloor) < 1e-6) {
        rounds.Add(kFoot, TopoDS::Edge(edges(i)));
      }
    }
    rounds.Build();
    body = rounds.Shape();
  }
  std::vector<Shape::NamedFace> named;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  return std::make_shared<Shape>(body, named);
}

// The rib's walls (x = 118 and 138) and their corner roundings (axes at
// x = 115 and 141): their names.
std::vector<std::string> rib_faces(const Shape& body) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    bool rib = false;
    if (s.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = s.Plane();
      rib = std::abs(plane.Axis().Direction().X()) > 1.0 - 1e-9 &&
            (plane.Distance(gp_Pnt(118, 0, 0)) < 1e-7 || plane.Distance(gp_Pnt(138, 0, 0)) < 1e-7);
    } else if (s.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder c = s.Cylinder();
      const double x = c.Location().X();
      rib = std::abs(c.Radius() - kCorner) < 1e-9 && std::abs(c.Axis().Direction().Z()) > 1.0 - 1e-9 &&
            (std::abs(x - 115.0) < 1e-7 || std::abs(x - 141.0) < 1e-7);
    }
    if (rib) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// The face named `name` in the body (none: -1).
int named(const Shape& body, const std::string& name) {
  for (int i = 0; i < body.face_count(); ++i) {
    for (const std::string& n : body.face_names(i)) {
      if (n == name) {
        return i;
      }
    }
  }
  return -1;
}

// The planes of the body at z = `level` facing up (the top, the floors).
int planes_at(const Shape& body, double level) {
  int count = 0;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    if (s.GetType() == GeomAbs_Plane && std::abs(s.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        s.Plane().Distance(gp_Pnt(0, 0, level)) < 1e-7) {
      ++count;
    }
  }
  return count;
}

// The plate with its pockets rounded at the rims (F2) and the feet (F3) by
// Fillet, its roundings named `F2:fillet(E{...})` and `F3:fillet(E{...})`:
// the offset takes their sides and order from their names.
ShapePtr plate_rounded_by_features() {
  const ShapePtr sharp = plate(0.0, false);
  const auto edges_at = [](const Shape& body, double level) {
    std::vector<std::string> names;
    for (int i = 0; i < body.edge_count(); ++i) {
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box_of(body.edge(i)).Get(x0, y0, z0, x1, y1, z1);
      bool in_pocket = false;
      for (const auto& p : kPockets) {
        in_pocket = in_pocket || (x0 > p[0] - 1e-3 && x1 < p[1] + 1e-3 && y0 > p[2] - 1e-3 && y1 < p[3] + 1e-3);
      }
      if (in_pocket && z1 - z0 < 1e-6 && std::abs(z0 - level) < 1e-6) {
        names.push_back(body.edge_name(i));
      }
    }
    return names;
  };
  const ShapePtr rims = fillet("F2", *sharp, edges_at(*sharp, kTop), kRim);
  return fillet("F3", *rims, edges_at(*rims, kFloor), kFoot);
}

void check_pockets_grown(const ShapePtr& body) {
  const std::vector<std::string> chosen = rib_faces(*body);
  CHECK(chosen.size() == 6);
  const ShapePtr result = offset_faces_carrying_tangent("F4", *body, chosen, kDistance);
  const ShapePtr expected = plate(-kDistance, true);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  std::printf("faces %d (before %d, expected %d), volume change %+.6f (expected %+.6f)\n", result->face_count(),
              body->face_count(), expected->face_count(), volume_of(*result) - volume_of(*body),
              volume_of(*expected) - volume_of(*body));
  CHECK(result->face_count() == body->face_count());
  CHECK(result->face_count() == expected->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-4);
  // The top and the floors stay.
  CHECK(planes_at(*result, kTop) == planes_at(*body, kTop));
  CHECK(planes_at(*result, kFloor) == planes_at(*body, kFloor));
  // The chosen faces and the walls beside them moved: the rib's walls at
  // x = 118.1 and 137.9, the side walls at y = 42.9 and 83.1, the far walls
  // at x = 59.9 and 180.1; each keeps its name.
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() != GeomAbs_Plane || std::abs(s.Plane().Axis().Direction().Z()) > 1e-9) {
      continue;
    }
    const Bnd_Box box = box_of(body->face(i));
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 < 1e-6 || x1 > 200 - 1e-6 || y0 < 1e-6 || y1 > 120 - 1e-6) {
      continue; // the plate's outer sides
    }
    const int moved = named(*result, body->face_names(i).front());
    CHECK(moved >= 0);
    if (moved < 0) {
      continue;
    }
    const gp_Pln before = s.Plane();
    const gp_Pln after = BRepAdaptor_Surface(result->face(moved)).Plane();
    // Moved by 0.1 along its normal, away from the pocket (into the plate).
    const gp_Pnt on = before.Location();
    CHECK(std::abs(after.Distance(on) - 0.1) < 1e-7);
  }
  // The rim and foot roundings along the walls keep their radius and their
  // names.
  int rims = 0;
  int feet = 0;
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() != GeomAbs_Cylinder || std::abs(s.Cylinder().Axis().Direction().Z()) > 1e-9) {
      continue;
    }
    const double radius = s.Cylinder().Radius();
    const int made = named(*result, body->face_names(i).front());
    CHECK(made >= 0);
    if (made < 0) {
      continue;
    }
    const BRepAdaptor_Surface again(result->face(made));
    CHECK(again.GetType() == GeomAbs_Cylinder);
    if (again.GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(again.Cylinder().Radius() - radius) < 1e-7);
    }
    rims += std::abs(radius - kRim) < 1e-9 ? 1 : 0;
    feet += std::abs(radius - kFoot) < 1e-9 ? 1 : 0;
  }
  CHECK(rims == 8);
  CHECK(feet == 8);
  // The rib thinner by 0.1 on each side, the pockets wider.
  CHECK(!in_solid(*result, gp_Pnt(118.05, 63.0, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(137.95, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(118.15, 63.0, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(90.0, 42.95, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(59.95, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(90.0, 63.0, 4.0)));
}

// Roundings measured by the faces they meet.
void test_pockets_grow_with_their_rims_kept() { check_pockets_grown(plate(0.0, true)); }

// Roundings read by their names (a rounding feature's).
void test_pockets_grow_with_named_rims_kept() { check_pockets_grown(plate_rounded_by_features()); }

void test_pockets_without_rounds_grow_whole() {
  const ShapePtr body = plate(0.0, false);
  const std::vector<std::string> chosen = rib_faces(*body);
  CHECK(chosen.size() == 6);
  const ShapePtr result = offset_faces_carrying_tangent("F2", *body, chosen, kDistance);
  const ShapePtr expected = plate(-kDistance, false);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == body->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-6);
}

void test_faces_without_a_direction_move_alone() {
  // The plate's flat top alone: no direction in common, as Offset Face.
  const ShapePtr body = plate(0.0, false);
  std::vector<std::string> top;
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() == GeomAbs_Plane && s.Plane().Distance(gp_Pnt(0, 0, kTop)) < 1e-7 &&
        std::abs(s.Plane().Axis().Direction().Z()) > 1.0 - 1e-9) {
      top.push_back(body->face_names(i).front());
    }
  }
  CHECK(top.size() == 1);
  const ShapePtr carried = offset_faces_carrying_tangent("F2", *body, top, 1.0);
  const ShapePtr alone = offset_faces("F2", *body, top, 1.0);
  CHECK(carried->face_count() == alone->face_count());
  CHECK_NEAR(volume_of(*carried), volume_of(*alone));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_carried_chain) {
  test::guarded("test_pockets_grow_with_their_rims_kept", test::test_pockets_grow_with_their_rims_kept);
  test::guarded("test_pockets_grow_with_named_rims_kept", test::test_pockets_grow_with_named_rims_kept);
  test::guarded("test_pockets_without_rounds_grow_whole", test::test_pockets_without_rounds_grow_whole);
  test::guarded("test_faces_without_a_direction_move_alone", test::test_faces_without_a_direction_move_alone);
  if (test::failures == 0) {
    std::puts("test_offset_face_carried_chain: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
