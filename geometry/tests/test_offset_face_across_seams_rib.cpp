// SPDX-License-Identifier: MIT
// Offset of faces across seams on a rib between two pockets (mitcad#4826):
// a plate 200 x 120 x 20 (x, y, z from 0) with two pockets 15 deep (floor
// at z = 5), x 60..118 and 138..180, y 43..83, and the rib between them
// (x 118..138). Without the tangent chain, the rib's walls and the faces
// joined to them at sharp edges move alone; the roundings that continue
// them smoothly into the pockets' side walls move with them, and the seams
// to the side walls become steps. Each group of moved faces that share
// edges is thickened by the distance into a cell, and the cells are cut
// from the body. On a reported plate (the rib's walls, their 45 degree
// bevels and the roundings of 3 beside them, by -0.1) the cut took 0.08
// of the cells' 135 mm³ and the result was the body as it was.
//
// Two plates: (1) the pockets' corners rounded with 3, their rims with 0.5
// and their feet with 2, the rib's walls and their four corner roundings
// moved; every edge of the moved faces to a face that stays is smooth, so
// the body loses exactly the cells. (2) Plate (1) with the pockets' corners
// at the rib bevelled at 45 degrees (1 mm legs) and rounded with 3 between
// bevel and side wall (2 at the far corners): the rib's walls, the four
// bevels and the four roundings of 3 moved, as on the reported plate (the
// edges between wall and bevel are the only sharp ones). Each comes out
// changed by the distance times the moved faces' area (a rounding's cell
// is its area times the distance times 1 + d / 2r, as its radius grows),
// within the strips at the steps. The offset's trace is on, so a failure
// shows where the cells lie against the body.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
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
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 20.0;
constexpr double kFloor = 5.0;
constexpr double kCorner = 3.0;
constexpr double kFarCorner = 2.0;
constexpr double kRim = 0.5;
constexpr double kFoot = 2.0;
constexpr double kDistance = -0.1;
// The rib's walls.
constexpr double kRibLeft = 118.0;
constexpr double kRibRight = 138.0;
// The pockets' outlines: x from, x to, y from, y to.
constexpr double kPockets[2][4] = {{60.0, kRibLeft, 43.0, 83.0}, {kRibRight, 180.0, 43.0, 83.0}};

using EdgeMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

bool in_solid(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

void bounds(const TopoDS_Shape& shape, double& x0, double& y0, double& z0, double& x1, double& y1, double& z1) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  box.Get(x0, y0, z0, x1, y1, z1);
}

bool vertical(const TopoDS_Shape& edge) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  bounds(edge, x0, y0, z0, x1, y1, z1);
  return x1 - x0 < 1e-6 && y1 - y0 < 1e-6;
}

// Within a pocket's outline (and its rounding's reach), at the level `z`.
bool pocket_edge_at(const TopoDS_Shape& edge, double z) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  bounds(edge, x0, y0, z0, x1, y1, z1);
  if (std::abs(z0 - z) > 1e-6 || std::abs(z1 - z) > 1e-6) {
    return false;
  }
  for (const auto& p : kPockets) {
    if (x0 > p[0] - 1e-3 && x1 < p[1] + 1e-3 && y0 > p[2] - 1e-3 && y1 < p[3] + 1e-3) {
      return true;
    }
  }
  return false;
}

ShapePtr named_shape(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> named;
  EdgeMap faces;
  TopExp::MapShapes(body, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:face" + std::to_string(i)}});
  }
  return std::make_shared<Shape>(body, named);
}

// The pockets' rims rounded with 0.5 and their feet with 2, by the
// geometry kernel directly.
ShapePtr rims_and_feet(const TopoDS_Shape& body) {
  BRepFilletAPI_MakeFillet rounds(body);
  EdgeMap edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    if (pocket_edge_at(edges(i), kTop)) {
      rounds.Add(kRim, TopoDS::Edge(edges(i)));
    } else if (pocket_edge_at(edges(i), kFloor)) {
      rounds.Add(kFoot, TopoDS::Edge(edges(i)));
    }
  }
  rounds.Build();
  return named_shape(rounds.Shape());
}

// Plate (1): the pockets' corners rounded with 3, rims with 0.5, feet
// with 2.
ShapePtr rounded_plate() {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(200, 120, kTop)).Shape();
  for (const auto& p : kPockets) {
    const TopoDS_Shape tool = BRepPrimAPI_MakeBox(gp_Pnt(p[0], p[2], kFloor), gp_Pnt(p[1], p[3], kTop + 5.0)).Shape();
    BRepFilletAPI_MakeFillet corners(tool);
    EdgeMap edges;
    TopExp::MapShapes(tool, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (vertical(edges(i))) {
        corners.Add(kCorner, TopoDS::Edge(edges(i)));
      }
    }
    corners.Build();
    body = BRepAlgoAPI_Cut(body, corners.Shape()).Shape();
  }
  return rims_and_feet(body);
}

// Plate (2): plate (1) with the pockets' corners at the rib bevelled (1 mm
// legs) and rounded with 3 between bevel and side wall, 2 at the far
// corners; rims 0.5 and feet 2 as on plate (1). Plate (3), `sharp`: the
// same without the rims and feet (mitcad#4913).
ShapePtr bevelled_plate(bool sharp = false) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(200, 120, kTop)).Shape();
  // Each pocket's outline, from the rib's side round; its corners between
  // bevel and side wall (rounded with 3) and its far corners (2).
  struct Pocket {
    std::vector<gp_Pnt> outline;
    std::vector<gp_Pnt> bevel_corners;
    std::vector<gp_Pnt> far_corners;
  };
  const Pocket pockets[2] = {
      {{gp_Pnt(kRibLeft, 44, kFloor), gp_Pnt(kRibLeft - 1, 43, kFloor), gp_Pnt(60, 43, kFloor), gp_Pnt(60, 83, kFloor),
        gp_Pnt(kRibLeft - 1, 83, kFloor), gp_Pnt(kRibLeft, 82, kFloor)},
       {gp_Pnt(kRibLeft - 1, 43, 0), gp_Pnt(kRibLeft - 1, 83, 0)},
       {gp_Pnt(60, 43, 0), gp_Pnt(60, 83, 0)}},
      {{gp_Pnt(kRibRight, 44, kFloor), gp_Pnt(kRibRight + 1, 43, kFloor), gp_Pnt(180, 43, kFloor),
        gp_Pnt(180, 83, kFloor), gp_Pnt(kRibRight + 1, 83, kFloor), gp_Pnt(kRibRight, 82, kFloor)},
       {gp_Pnt(kRibRight + 1, 43, 0), gp_Pnt(kRibRight + 1, 83, 0)},
       {gp_Pnt(180, 43, 0), gp_Pnt(180, 83, 0)}}};
  const auto at = [](const TopoDS_Shape& edge, const std::vector<gp_Pnt>& corners) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    bounds(edge, x0, y0, z0, x1, y1, z1);
    for (const gp_Pnt& c : corners) {
      if (std::abs(x0 - c.X()) < 1e-6 && std::abs(y0 - c.Y()) < 1e-6) {
        return true;
      }
    }
    return false;
  };
  for (const Pocket& pocket : pockets) {
    BRepBuilderAPI_MakePolygon outline;
    for (const gp_Pnt& p : pocket.outline) {
      outline.Add(p);
    }
    outline.Close();
    const TopoDS_Face base = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
    const TopoDS_Shape tool = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, kTop + 5.0 - kFloor)).Shape();
    BRepFilletAPI_MakeFillet corners(tool);
    EdgeMap edges;
    TopExp::MapShapes(tool, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (!vertical(edges(i))) {
        continue;
      }
      if (at(edges(i), pocket.bevel_corners)) {
        corners.Add(kCorner, TopoDS::Edge(edges(i)));
      } else if (at(edges(i), pocket.far_corners)) {
        corners.Add(kFarCorner, TopoDS::Edge(edges(i)));
      }
    }
    corners.Build();
    body = BRepAlgoAPI_Cut(body, corners.Shape()).Shape();
  }
  return sharp ? named_shape(body) : rims_and_feet(body);
}

// The faces to move: the rib's walls (planes x = 118 and 138), the planes
// through a bevel's two ends, and the vertical cylinders of radius 3.
struct Chosen {
  std::vector<std::string> names;
  // The volume the cells take: each face's area times the distance, a
  // rounding's times 1 + |d| / 2r (its radius grows by |d|).
  double cells = 0.0;
  int walls = 0;
  int bevels = 0;
  int roundings = 0;
};

Chosen rib_faces(const Shape& body) {
  Chosen chosen;
  const auto holds = [](const gp_Pln& plane, const gp_Pnt& a, const gp_Pnt& b) {
    return plane.Distance(a) < 1e-7 && plane.Distance(b) < 1e-7;
  };
  const double t = std::abs(kDistance);
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface s(body.face(i));
    double cell = 0.0;
    if (s.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = s.Plane();
      const gp_Dir n = plane.Axis().Direction();
      if (std::abs(n.Z()) > 1e-9) {
        continue;
      }
      if (std::abs(std::abs(n.X()) - 1.0) < 1e-9 &&
          (plane.Distance(gp_Pnt(kRibLeft, 0, 0)) < 1e-7 || plane.Distance(gp_Pnt(kRibRight, 0, 0)) < 1e-7)) {
        ++chosen.walls;
      } else if (holds(plane, gp_Pnt(kRibLeft, 44, 10), gp_Pnt(kRibLeft - 1, 43, 10)) ||
                 holds(plane, gp_Pnt(kRibLeft, 82, 10), gp_Pnt(kRibLeft - 1, 83, 10)) ||
                 holds(plane, gp_Pnt(kRibRight, 44, 10), gp_Pnt(kRibRight + 1, 43, 10)) ||
                 holds(plane, gp_Pnt(kRibRight, 82, 10), gp_Pnt(kRibRight + 1, 83, 10))) {
        ++chosen.bevels;
      } else {
        continue;
      }
      cell = area_of(body.face(i)) * t;
    } else if (s.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder c = s.Cylinder();
      if (std::abs(c.Radius() - kCorner) > 1e-9 || std::abs(c.Axis().Direction().Z()) < 1.0 - 1e-9) {
        continue;
      }
      // The rib's corners: axes within 3 + 1 of the rib's walls.
      const double x = c.Location().X();
      if (std::abs(x - kRibLeft) > kCorner + 1.0 && std::abs(x - kRibRight) > kCorner + 1.0) {
        continue;
      }
      ++chosen.roundings;
      cell = area_of(body.face(i)) * t * (1.0 + t / (2.0 * c.Radius()));
    } else {
      continue;
    }
    if (body.face_names(i).empty()) {
      continue;
    }
    chosen.names.push_back(body.face_names(i).front());
    chosen.cells += cell;
  }
  return chosen;
}

// The offset of the chosen faces without the tangent chain: the volume
// changes by the cells (within `slack` of them, the strips at the steps),
// the rib is thinner by 0.1 on each side, the pockets' side walls stay.
void check_rib_offset(const char* what, const ShapePtr& body, const Chosen& chosen, double slack) {
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const ShapePtr result = offset_faces("F4", *body, chosen.names, kDistance, false);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double change = volume_of(*result) - volume_of(*body);
  std::printf("%s: %zu faces moved, faces %d (before %d), volume change %+.6f (the cells %+.6f)\n", what,
              chosen.names.size(), result->face_count(), body->face_count(), change, -chosen.cells);
  CHECK_NEAR_TOL(change, -chosen.cells, slack);
  // The rib's walls moved into the rib.
  CHECK(!in_solid(*result, gp_Pnt(kRibLeft + 0.05, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(kRibLeft + 0.15, 63.0, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(kRibRight - 0.05, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(kRibRight - 0.15, 63.0, 12.0)));
  // The pockets' side walls and far walls stay.
  CHECK(in_solid(*result, gp_Pnt(90.0, 42.95, 12.0)));
  CHECK(!in_solid(*result, gp_Pnt(90.0, 43.05, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(160.0, 83.05, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(59.95, 63.0, 12.0)));
  CHECK(in_solid(*result, gp_Pnt(180.05, 63.0, 12.0)));
}

void test_rib_walls_and_corner_roundings() {
  const ShapePtr body = rounded_plate();
  const Chosen chosen = rib_faces(*body);
  CHECK(chosen.walls == 2);
  CHECK(chosen.bevels == 0);
  CHECK(chosen.roundings == 4);
  // Every edge to a face that stays is smooth: the body loses the cells.
  check_rib_offset("rounded rib", body, chosen, 1e-3);
}

void test_rib_walls_bevels_and_roundings() {
  const ShapePtr body = bevelled_plate();
  const Chosen chosen = rib_faces(*body);
  CHECK(chosen.walls == 2);
  CHECK(chosen.bevels == 4);
  CHECK(chosen.roundings == 4);
  // The strips: at the four concave edges between wall and bevel, d²·L·
  // tan(22.5°) each (about 0.05 mm³ for L = 13), and where the rims and
  // feet meet at those edges; 2 % of the cells covers them.
  check_rib_offset("bevelled rib", body, chosen, 0.02);
}

// (mitcad#4913) Plate (3): the bevelled rib with sharp tops and no feet.
// The moved faces meet the top and the floor at right angles, so their
// sides there are walls of the cells that are removed again; the strips
// are those at the concave edges between wall and bevel only.
void test_sharp_bevelled_rib() {
  const ShapePtr body = bevelled_plate(true);
  const Chosen chosen = rib_faces(*body);
  CHECK(chosen.walls == 2);
  CHECK(chosen.bevels == 4);
  CHECK(chosen.roundings == 4);
  check_rib_offset("sharp bevelled rib", body, chosen, 0.02);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_across_seams_rib) {
  // The offset's trace (stderr): each cell's volume, where it lies against
  // the body, the body less the cells, the walls removed.
#ifdef _WIN32
  _putenv_s("MITCAD_IMPORT_TRACE", "1");
#else
  setenv("MITCAD_IMPORT_TRACE", "1", 1);
#endif
  test::guarded("test_rib_walls_and_corner_roundings", test::test_rib_walls_and_corner_roundings);
  test::guarded("test_rib_walls_bevels_and_roundings", test::test_rib_walls_bevels_and_roundings);
  test::guarded("test_sharp_bevelled_rib", test::test_sharp_bevelled_rib);
  if (test::failures == 0) {
    std::puts("test_offset_face_across_seams_rib: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
