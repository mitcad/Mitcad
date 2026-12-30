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
// and foot as before: the same face count, the volume of that plate. Faces with no direction in common (the plate's flat top)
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
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "../src/draft_rounds.hpp"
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

// mitcad#4600: a plate 200 x 120 x 17 with a pocket 10 deep (floor at
// z = 7), x 138..153 (grown by `grow` on every side), y 43..83, its corners
// at the rib wall (x = 138) bevelled at 45 degrees (from the rib wall at
// y = 44 to the side wall at x = 139, and at y = 82/83), rounded with 3
// between bevel and side wall and with 2 at the far corners; its rim rounded
// with 0.5 by Fillet (F2) everywhere but along the rib wall, as a reported
// plate's rim was rounded before a later rounding of the rib wall's rim
// (the state the offset takes that later rounding away to).
constexpr double kPlateTop = 17.0;
constexpr double kPocketFloor = 7.0;

ShapePtr bevelled_pocket_plate(double grow) {
  const double g = grow;
  // The bevels' ends move along the walls by grow * (sqrt 2 - 1).
  const double k = std::sqrt(2.0) - 1.0;
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(200, 120, kPlateTop)).Shape();
  BRepBuilderAPI_MakePolygon outline;
  const double corners_xy[6][2] = {{138 - g, 44 - g * k}, {139 - g * k, 43 - g}, {153 + g, 43 - g},
                                   {153 + g, 83 + g},     {139 - g * k, 83 + g}, {138 - g, 82 + g * k}};
  for (const auto& xy : corners_xy) {
    outline.Add(gp_Pnt(xy[0], xy[1], kPocketFloor));
  }
  outline.Close();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape tool = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, 15)).Shape();
  BRepFilletAPI_MakeFillet corners(tool);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(tool, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(edges(i)).Get(x0, y0, z0, x1, y1, z1);
    if (x1 - x0 > 1e-6 || y1 - y0 > 1e-6) {
      continue; // not vertical
    }
    if (std::abs(x0 - (139 - g * k)) < 1e-6) {
      corners.Add(kCorner + g, TopoDS::Edge(edges(i)));
    } else if (std::abs(x0 - (153 + g)) < 1e-6) {
      corners.Add(2.0 + g, TopoDS::Edge(edges(i)));
    }
  }
  corners.Build();
  body = BRepAlgoAPI_Cut(body, corners.Shape()).Shape();
  std::vector<Shape::NamedFace> faces_named;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    faces_named.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  const ShapePtr sharp = std::make_shared<Shape>(body, faces_named);
  // The rim's edges (at the top, within the pocket's outline) but the rib
  // wall's.
  const auto rim = [&](const Shape& on) {
    std::vector<std::string> names;
    for (int i = 0; i < on.edge_count(); ++i) {
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box_of(on.edge(i)).Get(x0, y0, z0, x1, y1, z1);
      if (std::abs(z0 - kPlateTop) > 1e-6 || std::abs(z1 - kPlateTop) > 1e-6 || x0 < 138 - g - 1e-3 ||
          x1 > 153 + g + 1e-3 || y0 < 43 - g - 1e-3 || y1 > 83 + g + 1e-3) {
        continue;
      }
      const bool along_rib = std::abs(x0 - (138 - g)) < 1e-6 && std::abs(x1 - (138 - g)) < 1e-6 && y1 - y0 > 30;
      if (!along_rib) {
        names.push_back(on.edge_name(i));
      }
    }
    return names;
  };
  return fillet("F2", *sharp, rim(*sharp), kRim);
}

// The small planes at the rim (under 0.1 mm2, between z = 16.4 and the
// top): where the rim rounding ends at a bevel, at the rib wall's sharp
// rim, a facet in its section between its end, the top and the rib wall.
int rim_facets(const Shape& body) {
  int count = 0;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(body.face(i)).Get(x0, y0, z0, x1, y1, z1);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(i), props);
    if (s.GetType() == GeomAbs_Plane && props.Mass() < 0.1 && z0 > 16.4 && z1 < kPlateTop + 1e-6) {
      ++count;
    }
  }
  return count;
}

// The rib wall (x = 138), its two bevels and the two roundings of 3 beside
// them: their names. A bevel's plane holds both its ends; the facets where
// the rim rounding ends lie in its section through one end only.
std::vector<std::string> bevelled_rib_faces(const Shape& body) {
  std::vector<std::string> names;
  const auto holds = [](const gp_Pln& plane, const gp_Pnt& a, const gp_Pnt& b) {
    return plane.Distance(a) < 1e-7 && plane.Distance(b) < 1e-7;
  };
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    bool rib = false;
    if (s.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = s.Plane();
      const gp_Dir n = plane.Axis().Direction();
      rib = (std::abs(std::abs(n.X()) - 1.0) < 1e-9 && plane.Distance(gp_Pnt(138, 0, 0)) < 1e-7) ||
            (std::abs(n.Z()) < 1e-9 && (holds(plane, gp_Pnt(138, 44, 10), gp_Pnt(139, 43, 10)) ||
                                        holds(plane, gp_Pnt(138, 82, 10), gp_Pnt(139, 83, 10))));
    } else if (s.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder c = s.Cylinder();
      rib = std::abs(c.Radius() - kCorner) < 1e-9 && std::abs(c.Axis().Direction().Z()) > 1.0 - 1e-9;
    }
    if (rib && !body.face_names(i).empty()) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// The rim rounding that ends at the bevels comes away with the facets where
// it ends (mitcad#4600): before, the geometry kernel was given the rounding
// without them and could not take it away ("unable to remove the
// feature"; with them it gives the sharp plate back). The offset grows the
// pocket by 0.1 on every side and makes the rim rounding again: the pocket
// built grown, rounded the same way.
void test_rim_rounding_ending_at_a_bevel_comes_away_with_its_facets() {
  const ShapePtr body = bevelled_pocket_plate(0.0);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  // The case: a facet at each bevel.
  CHECK(rim_facets(*body) == 2);
  const std::vector<std::string> chosen = bevelled_rib_faces(*body);
  CHECK(chosen.size() == 5);
  const ShapePtr result = offset_faces_carrying_tangent("F4", *body, chosen, kDistance);
  const ShapePtr expected = bevelled_pocket_plate(-kDistance);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  std::printf("bevelled pocket: faces %d (before %d, expected %d), volume change %+.6f (expected %+.6f)\n",
              result->face_count(), body->face_count(), expected->face_count(), volume_of(*result) - volume_of(*body),
              volume_of(*expected) - volume_of(*body));
  CHECK(result->face_count() == expected->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-4);
  // The rim made again: its facets again, the top stays.
  CHECK(rim_facets(*result) == 2);
  CHECK(planes_at(*result, kPlateTop) == planes_at(*body, kPlateTop));
  // The rib wall moved to x = 137.9, the far wall to x = 153.1.
  CHECK(!in_solid(*result, gp_Pnt(137.95, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(137.85, 63.0, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(153.05, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(153.15, 63.0, 12.0)));
  // The rim roundings along the walls keep their radius and their names.
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() != GeomAbs_Cylinder || std::abs(s.Cylinder().Radius() - kRim) > 1e-9 ||
        body->face_names(i).empty()) {
      continue;
    }
    const int made = named(*result, body->face_names(i).front());
    CHECK(made >= 0);
    if (made >= 0 && BRepAdaptor_Surface(result->face(made)).GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(BRepAdaptor_Surface(result->face(made)).Cylinder().Radius() - kRim) < 1e-7);
    }
  }
}

// mitcad#4687: a plate 100 x 80 x 10 with a pad on it, x 30..70, y 20..60
// (grown by `grow` on every side), z 10..14. Rounded where `rounded`: as a
// reported plate's pads were, the pad's top edges first (F2, radius 2),
// then its vertical corner edges (F3, radius 2 + `grow`), so that at each
// top corner the corner's rounding runs into the top's roundings on a
// small patch (a B-spline octant of 2 mm). Without `named` the top edges
// are rounded after the corners (the order the offset makes the top's
// roundings again in), by the geometry kernel directly.
constexpr double kPadTop = 14.0;
constexpr double kPadRound = 2.0;

ShapePtr padded_plate(double grow, bool named) {
  const double g = grow;
  TopoDS_Shape body = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(100, 80, 10)).Shape(),
                                       BRepPrimAPI_MakeBox(gp_Pnt(30 - g, 20 - g, 10), gp_Pnt(70 + g, 60 + g, kPadTop))
                                           .Shape())
                          .Shape();
  // The pad's top edges and its vertical corner edges.
  const auto top_edge = [&](const TopoDS_Shape& edge) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(edge).Get(x0, y0, z0, x1, y1, z1);
    return std::abs(z0 - kPadTop) < 1e-6 && std::abs(z1 - kPadTop) < 1e-6;
  };
  const auto corner_edge = [&](const TopoDS_Shape& edge) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(edge).Get(x0, y0, z0, x1, y1, z1);
    return x1 - x0 < 1e-6 && y1 - y0 < 1e-6 && z0 > 10 - 1e-6 && z1 - z0 > 1.0 && x0 > 29 - g && x0 < 71 + g &&
           y0 > 19 - g && y0 < 61 + g;
  };
  if (!named) {
    BRepFilletAPI_MakeFillet corners(body);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(body, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (corner_edge(edges(i))) {
        corners.Add(kPadRound + g, TopoDS::Edge(edges(i)));
      }
    }
    corners.Build();
    body = corners.Shape();
    BRepFilletAPI_MakeFillet top(body);
    edges.Clear();
    TopExp::MapShapes(body, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (top_edge(edges(i))) {
        top.Add(kPadRound, TopoDS::Edge(edges(i)));
      }
    }
    top.Build();
    body = top.Shape();
  }
  std::vector<Shape::NamedFace> named_faces;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    named_faces.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  const ShapePtr sharp = std::make_shared<Shape>(body, named_faces);
  if (!named) {
    return sharp;
  }
  const auto edges_where = [](const Shape& on, const auto& which) {
    std::vector<std::string> names;
    for (int i = 0; i < on.edge_count(); ++i) {
      if (which(on.edge(i))) {
        names.push_back(on.edge_name(i));
      }
    }
    return names;
  };
  const ShapePtr top = fillet("F2", *sharp, edges_where(*sharp, top_edge), kPadRound);
  return fillet("F3", *top, edges_where(*top, corner_edge), kPadRound + g);
}

// The pad's side walls (x = 30 and 70, y = 20 and 60): their names.
std::vector<std::string> pad_walls(const Shape& body) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    if (s.GetType() != GeomAbs_Plane || std::abs(s.Plane().Axis().Direction().Z()) > 1e-9) {
      continue;
    }
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(body.face(i)).Get(x0, y0, z0, x1, y1, z1);
    if (z0 > 10 - 1e-6 && z1 < kPadTop + 1e-6) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// The pad's top roundings come away with the patches where its corner
// roundings run into them (mitcad#4687): before, the geometry kernel was
// given the roundings alone and grew each patch as a face beside the gap
// (in DRAW 130 s, the body it gave 25 faces where the pad's 15 were
// wanted); with the patches and the faces beside them extended by 3 radii
// it gives the pad with its corners rounded up to the sharp top at once.
// The offset grows the pad by 0.1 on every side and makes the top's
// roundings again: the pad built grown, its top rounded after its corners.
void test_pad_top_roundings_come_away_with_their_corner_patches() {
  const ShapePtr body = padded_plate(0.0, true);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<std::string> chosen = pad_walls(*body);
  CHECK(chosen.size() == 4);
  const ShapePtr result = offset_faces_carrying_tangent("F4", *body, chosen, -kDistance);
  const ShapePtr expected = padded_plate(-kDistance, false);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  std::printf("padded plate: faces %d (before %d, expected %d), volume change %+.6f (expected %+.6f)\n",
              result->face_count(), body->face_count(), expected->face_count(), volume_of(*result) - volume_of(*body),
              volume_of(*expected) - volume_of(*body));
  CHECK(result->face_count() == expected->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-3);
  // The walls moved out by 0.1, the top stays.
  CHECK(in_solid(*result, gp_Pnt(29.95, 40.0, 11.0)));
  CHECK(!in_solid(*result, gp_Pnt(29.85, 40.0, 11.0)));
  CHECK(in_solid(*result, gp_Pnt(50.0, 60.05, 11.0)));
  CHECK(!in_solid(*result, gp_Pnt(50.0, 60.15, 11.0)));
  CHECK(planes_at(*result, kPadTop) == 1);
  // The top's roundings made again at their radius, with their names.
  int made = 0;
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() != GeomAbs_Cylinder || std::abs(s.Cylinder().Axis().Direction().Z()) > 1e-9 ||
        body->face_names(i).empty()) {
      continue;
    }
    const int again = named(*result, body->face_names(i).front());
    CHECK(again >= 0);
    if (again >= 0 && BRepAdaptor_Surface(result->face(again)).GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(BRepAdaptor_Surface(result->face(again)).Cylinder().Radius() - kPadRound) < 1e-7);
      ++made;
    }
  }
  CHECK(made == 4);
}

// mitcad#4843: the pad of padded_plate (grown by `grow`) with its top edges
// and its vertical corner edges rounded with kPadRound by one feature (F2,
// the corners where three roundings meet with it). The corner roundings run
// along the walls' direction (z): in the offset's chain, made by a feature
// whose top roundings lie beside it.
ShapePtr pad_rounded_at_once(double grow) {
  const double g = grow;
  const TopoDS_Shape body =
      BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(100, 80, 10)).Shape(),
                       BRepPrimAPI_MakeBox(gp_Pnt(30 - g, 20 - g, 10), gp_Pnt(70 + g, 60 + g, kPadTop)).Shape())
          .Shape();
  std::vector<Shape::NamedFace> named_faces;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    named_faces.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  const Shape sharp(body, named_faces);
  std::vector<std::string> edges;
  for (int i = 0; i < sharp.edge_count(); ++i) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(sharp.edge(i)).Get(x0, y0, z0, x1, y1, z1);
    const bool top = std::abs(z0 - kPadTop) < 1e-6 && std::abs(z1 - kPadTop) < 1e-6;
    const bool corner = x1 - x0 < 1e-6 && y1 - y0 < 1e-6 && z0 > 10 - 1e-6 && z1 - z0 > 1.0;
    if (top || corner) {
      edges.push_back(sharp.edge_name(i));
    }
  }
  CHECK(edges.size() == 8);
  return fillet("F2", sharp, edges, kPadRound);
}

// The corner roundings of the pad's walls, made by the feature that rounded
// its top in the same run, come away with the top's roundings and are made
// again with them (mitcad#4843): left in the chain, each ended in the air
// below the top, a state the pad never had. The offset grows the pad by 0.1
// on every side; the result is the pad built grown and rounded at once (its
// corners at the feature's radius), the corners' faces named as before.
void test_chain_roundings_of_a_feature_rounding_beside_it_made_again() {
  const ShapePtr body = pad_rounded_at_once(0.0);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<std::string> chosen = pad_walls(*body);
  CHECK(chosen.size() == 4);
  const ShapePtr result = offset_faces_carrying_tangent("F4", *body, chosen, -kDistance);
  const ShapePtr expected = pad_rounded_at_once(-kDistance);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  std::printf("pad rounded at once: faces %d (before %d, expected %d), volume change %+.6f (expected %+.6f)\n",
              result->face_count(), body->face_count(), expected->face_count(), volume_of(*result) - volume_of(*body),
              volume_of(*expected) - volume_of(*body));
  CHECK(result->face_count() == expected->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-3);
  CHECK(in_solid(*result, gp_Pnt(29.95, 40.0, 11.0)));
  CHECK(!in_solid(*result, gp_Pnt(29.85, 40.0, 11.0)));
  // The corner roundings (cylinders along z) made again at the feature's
  // radius, by their names.
  int corners = 0;
  for (int i = 0; i < body->face_count(); ++i) {
    const BRepAdaptor_Surface s(body->face(i));
    if (s.GetType() != GeomAbs_Cylinder || std::abs(std::abs(s.Cylinder().Axis().Direction().Z()) - 1.0) > 1e-9 ||
        body->face_names(i).empty()) {
      continue;
    }
    const int again = named(*result, body->face_names(i).front());
    CHECK(again >= 0);
    if (again >= 0 && BRepAdaptor_Surface(result->face(again)).GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(BRepAdaptor_Surface(result->face(again)).Cylinder().Radius() - kPadRound) < 1e-7);
      ++corners;
    }
  }
  CHECK(corners == 4);
}

// How far the faces beside a removal of roundings may grow (mitcad#4843):
// short of the length that grows a small rounding among them to a whole
// turn round its section, which the geometry kernel turns into the whole
// surface. A quarter of a cylinder of 2 (as a chamfer's foot rounding)
// limits 15 mm to 0.9 of its radius times the turn it lacks (1.5 pi) over
// two (it grows that way at both ends); a quarter of a torus's tube of 1
// the same with the tube's radius; a half cylinder and a plane do not.
void test_extension_short_of_closing_a_small_rounding() {
  const double pi = std::acos(-1.0);
  const gp_Ax3 axis(gp_Pnt(0, 0, 0), gp::DY(), gp::DX());
  const TopoDS_Face quarter = BRepBuilderAPI_MakeFace(gp_Cylinder(axis, 2.0), 0.0, 0.5 * pi, 0.0, 10.0).Face();
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Cylinder(axis, 2.0), 0.0, pi, 0.0, 10.0).Face();
  const TopoDS_Face tube = BRepBuilderAPI_MakeFace(gp_Torus(axis, 10.0, 1.0), 0.0, 1.0, 0.0, 0.5 * pi).Face();
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(axis), 0.0, 10.0, 0.0, 10.0).Face();
  const double quarter_limit = 0.9 * 2.0 * (2.0 * pi - 0.5 * pi) / 2.0;
  const double tube_limit = 0.9 * 1.0 * (2.0 * pi - 0.5 * pi) / 2.0;
  std::printf("extension limits: quarter cylinder %.6f, quarter tube %.6f\n",
              mitcad::geometry::detail::unwrapped_extension({quarter}, 15.0),
              mitcad::geometry::detail::unwrapped_extension({tube}, 15.0));
  CHECK_NEAR_TOL(mitcad::geometry::detail::unwrapped_extension({quarter}, 15.0), quarter_limit, 1e-9);
  CHECK_NEAR_TOL(mitcad::geometry::detail::unwrapped_extension({tube}, 15.0), tube_limit, 1e-9);
  CHECK_NEAR_TOL(mitcad::geometry::detail::unwrapped_extension({quarter, tube, plane}, 15.0), tube_limit, 1e-9);
  CHECK_NEAR_TOL(mitcad::geometry::detail::unwrapped_extension({half, plane}, 15.0), 15.0, 1e-12);
  // Shorter than the limit already: kept.
  CHECK_NEAR_TOL(mitcad::geometry::detail::unwrapped_extension({quarter}, 3.0), 3.0, 1e-12);
}

// mitcad#5411: a plate 100 x 80 x 10 (its front wall at y = `front`) with
// a pocket x `from`..`to`, y 20..60, floor at z = 4, its vertical corner
// edges and the edges along its foot rounded with kPadRound by one feature
// (F2, the balls where three roundings meet at the floor's corners with
// it), as a reported plate's pocket corners were rounded by the feature
// that rounded its foot.
constexpr double kRoundedPocketFloor = 4.0;
constexpr double kPocketTop = 10.0;

ShapePtr pocket_rounded_at_once(double from, double to, double front) {
  const TopoDS_Shape body =
      BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(0, front, 0), gp_Pnt(100, 80, kPocketTop)).Shape(),
                      BRepPrimAPI_MakeBox(gp_Pnt(from, 20, kRoundedPocketFloor), gp_Pnt(to, 60, kPocketTop + 5.0)).Shape())
          .Shape();
  std::vector<Shape::NamedFace> named_faces;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    named_faces.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  const Shape sharp(body, named_faces);
  std::vector<std::string> edges;
  for (int i = 0; i < sharp.edge_count(); ++i) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box_of(sharp.edge(i)).Get(x0, y0, z0, x1, y1, z1);
    const bool in_pocket = x0 > from - 1e-3 && x1 < to + 1e-3 && y0 > 20 - 1e-3 && y1 < 60 + 1e-3;
    const bool foot = std::abs(z0 - kRoundedPocketFloor) < 1e-6 && std::abs(z1 - kRoundedPocketFloor) < 1e-6;
    const bool corner = x1 - x0 < 1e-6 && y1 - y0 < 1e-6 && z1 - z0 > 1.0;
    if (in_pocket && (foot || corner)) {
      edges.push_back(sharp.edge_name(i));
    }
  }
  return fillet("F2", sharp, edges, kPadRound);
}

// The pocket's walls at x = `x` (planes square to x through it): their
// names.
std::vector<std::string> pocket_walls_at(const Shape& body, double x) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    if (s.GetType() == GeomAbs_Plane && std::abs(s.Plane().Axis().Direction().X()) > 1.0 - 1e-9 &&
        s.Plane().Distance(gp_Pnt(x, 40, 7)) < 1e-7 && !body.face_names(i).empty()) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// The plate's front wall (the plane square to y through y = 0): its names.
std::vector<std::string> plate_front_wall(const Shape& body) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    if (s.GetType() == GeomAbs_Plane && std::abs(s.Plane().Axis().Direction().Y()) > 1.0 - 1e-9 &&
        s.Plane().Distance(gp_Pnt(50, 0, 5)) < 1e-7 && !body.face_names(i).empty()) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// A face of the chain reached from the chosen faces only over roundings
// taken away stays where it is (mitcad#5411): the pocket's two end walls
// (x = 30 and 70) offset by -0.1, its side walls (y = 20 and 60) joined to
// them only over the corner roundings, which the feature that rounded the
// foot made and which are therefore taken away and made again. Before, the
// side walls stayed in the chain and moved too, and the pocket grew all
// round (on a reported plate a far wall and a recess's walls, 90.6 mm3
// too much). The plate's front wall (y = 0, no rounding beside it) is
// chosen too: with the end walls alone, all planes and parallel, the faces
// share no one direction they run along (any in their plane would do) and
// move alone, without their chain (common_direction); with the front wall
// they run along z, as the reported plate's chosen walls and narrow
// bevels do. The result is the plate built 0.1 shorter at the front and
// the pocket 0.1 longer at both ends, rounded at once, its side walls
// where they were.
void test_faces_reached_only_over_roundings_taken_away_stay() {
  const ShapePtr body = pocket_rounded_at_once(30.0, 70.0, 0.0);
  std::vector<std::string> chosen = pocket_walls_at(*body, 30.0);
  const std::vector<std::string> far_end = pocket_walls_at(*body, 70.0);
  chosen.insert(chosen.end(), far_end.begin(), far_end.end());
  const std::vector<std::string> front = plate_front_wall(*body);
  chosen.insert(chosen.end(), front.begin(), front.end());
  CHECK(chosen.size() == 3);
  const ShapePtr result = offset_faces_carrying_tangent("F4", *body, chosen, kDistance);
  const ShapePtr expected = pocket_rounded_at_once(30.0 + kDistance, 70.0 - kDistance, -kDistance);
  std::printf("pocket rounded at once, its end walls and the front offset: faces %d (before %d, expected %d), "
              "volume change %+.6f (expected %+.6f)\n",
              result->face_count(), body->face_count(), expected->face_count(), volume_of(*result) - volume_of(*body),
              volume_of(*expected) - volume_of(*body));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == expected->face_count());
  CHECK_NEAR_TOL(volume_of(*result) - volume_of(*body), volume_of(*expected) - volume_of(*body), 1e-3);
  // The end walls moved out by 0.1, the side walls stayed.
  CHECK(!in_solid(*result, gp_Pnt(29.95, 40.0, 7.0)));
  CHECK(!in_solid(*result, gp_Pnt(70.05, 40.0, 7.0)));
  CHECK(in_solid(*result, gp_Pnt(50.0, 19.95, 7.0)));
  CHECK(in_solid(*result, gp_Pnt(50.0, 60.05, 7.0)));
  // The front wall moved in by 0.1.
  CHECK(!in_solid(*result, gp_Pnt(50.0, 0.05, 5.0)));
  CHECK(in_solid(*result, gp_Pnt(50.0, 0.15, 5.0)));
  CHECK(planes_at(*result, kPocketTop) == 1);
  CHECK(planes_at(*result, kRoundedPocketFloor) == 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_carried_chain) {
  test::guarded("test_pockets_grow_with_their_rims_kept", test::test_pockets_grow_with_their_rims_kept);
  test::guarded("test_pockets_grow_with_named_rims_kept", test::test_pockets_grow_with_named_rims_kept);
  test::guarded("test_faces_without_a_direction_move_alone", test::test_faces_without_a_direction_move_alone);
  test::guarded("test_rim_rounding_ending_at_a_bevel_comes_away_with_its_facets",
                test::test_rim_rounding_ending_at_a_bevel_comes_away_with_its_facets);
  test::guarded("test_pad_top_roundings_come_away_with_their_corner_patches",
                test::test_pad_top_roundings_come_away_with_their_corner_patches);
  test::guarded("test_chain_roundings_of_a_feature_rounding_beside_it_made_again",
                test::test_chain_roundings_of_a_feature_rounding_beside_it_made_again);
  test::guarded("test_extension_short_of_closing_a_small_rounding",
                test::test_extension_short_of_closing_a_small_rounding);
  test::guarded("test_faces_reached_only_over_roundings_taken_away_stay",
                test::test_faces_reached_only_over_roundings_taken_away_stay);
  if (test::failures == 0) {
    std::puts("test_offset_face_carried_chain: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
