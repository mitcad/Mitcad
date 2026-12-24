// SPDX-License-Identifier: MIT
// Flatten (mitcad#6260): faces laid flat as one net, a surface body in one
// plane.
// - A whole cone to its apex (radius 30, height 40, slant 50), a surface of
//   one face: one sector of radius 50 whose arc is as long as the base
//   circle (60 pi) between two straight sides that meet at its centre,
//   opened at the face's own seam, at the base vertex there and at a point
//   elsewhere on the base circle; in place touching the cone along the line
//   through the seam's point, on XY with its box at the origin.
// - A cylinder's band with two round holes, one across its own seam: a strip
//   40 pi wide with the same area; opened beside the holes both are whole;
//   one with a slanted end keeps its area.
// - A quarter cone and the plane triangles it ends at: two faces are one net
//   with a fold of a right angle, down seen from outside; all three do not
//   lie flat joined until the edge between the triangles is cut.
// - Faces that go on smoothly into each other (line, arc, line extruded)
//   have no fold.
// - Refusals in words with their place: a fan of seven triangles whose
//   angles add up to more than a turn, a sphere, a spline's extrusion, a
//   seam's point off the faces and at the cone's tip, faces that share no
//   edge, a disc on a cylinder's round edge.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/flatten.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

using Named = std::vector<std::pair<TopoDS_Face, std::string>>;

// The faces as one surface body, under their names.
g::ShapePtr sheet(const Named& faces) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<g::Shape::NamedFace> names;
  for (const auto& [face, name] : faces) {
    builder.Add(shell, face);
    names.push_back({face, {name}});
  }
  return std::make_shared<g::Shape>(shell, names);
}

std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back(TopoDS::Face(f.Current()));
  }
  return faces;
}

// The faces of the shape of a kind of surface.
std::vector<TopoDS_Face> faces_on(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  std::vector<TopoDS_Face> faces = faces_of(shape);
  faces.erase(std::remove_if(faces.begin(), faces.end(),
                             [&](const TopoDS_Face& f) { return BRepAdaptor_Surface(f).GetType() != type; }),
              faces.end());
  return faces;
}

double area(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

double length(const TopoDS_Edge& edge) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

std::vector<TopoDS_Edge> edges_of(const TopoDS_Shape& shape) {
  g::ShapeMap map;
  TopExp::MapShapes(shape, TopAbs_EDGE, map);
  std::vector<TopoDS_Edge> edges;
  for (int i = 1; i <= map.Extent(); ++i) {
    edges.push_back(TopoDS::Edge(map(i)));
  }
  return edges;
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  g::ShapeMap map;
  TopExp::MapShapes(shape, kind, map);
  return map.Extent();
}

bool has_vertex(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-6) {
      return true;
    }
  }
  return false;
}

// (check.hpp's faces_named and edge belong to another test program.)
int faces_called(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const g::NameList& names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

// One valid surface body in one plane, its faces under the names of a
// Flatten F9 of `sources`.
gp_Pln check_flat(const g::Flattened& flat, const std::vector<std::string>& sources) {
  CHECK(flat.body != nullptr);
  if (!flat.body) {
    return gp_Pln();
  }
  const TopoDS_Shape& shape = flat.body->occt();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(flat.body->face_count() == static_cast<int>(sources.size()));
  for (const std::string& source : sources) {
    CHECK(faces_called(*flat.body, "F9:flat(" + source + ")") == 1);
  }
  gp_Pln plane;
  bool first = true;
  for (const TopoDS_Face& face : faces_of(shape)) {
    const BRepAdaptor_Surface surface(face);
    CHECK(surface.GetType() == GeomAbs_Plane);
    CHECK(face.Orientation() == TopAbs_FORWARD);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    if (first) {
      plane = surface.Plane();
      first = false;
    }
    CHECK(plane.Axis().Direction().IsEqual(surface.Plane().Axis().Direction(), 1e-12));
    CHECK(plane.Distance(surface.Plane().Location()) < 1e-9);
  }
  return plane;
}

// The box in XY, its lower left corner at the origin, of a net in the XY
// plane seen from above.
void check_on_xy(const g::Flattened& flat, const gp_Pln& plane, double width, double height) {
  if (!flat.body) {
    return;
  }
  CHECK(plane.Axis().Direction().IsEqual(gp_Dir(0, 0, 1), 1e-12));
  Bnd_Box box;
  box.SetGap(0.0);
  BRepBndLib::AddOptimal(flat.body->occt(), box, false, false);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  CHECK(std::abs(x0) < 1e-5 && std::abs(y0) < 1e-5 && std::abs(z0) < 1e-5 && std::abs(z1) < 1e-5);
  CHECK_NEAR(x1, width);
  CHECK_NEAR(y1, height);
}

g::Flattened flattened(const g::Shape& body, std::vector<std::string> faces, bool on_xy,
                       std::optional<gp_Pnt> seam = std::nullopt, std::vector<std::string> cuts = {}) {
  g::FlattenInput input;
  input.faces = std::move(faces);
  input.cut_edges = std::move(cuts);
  input.seam = seam;
  input.on_xy = on_xy;
  return g::flatten_faces("F9", body, input);
}

// The round side of a cone from (30, 0, 0) round to its apex (0, 0, 40),
// its own seam at y = 0.
g::ShapePtr whole_cone() {
  const TopoDS_Shape solid = BRepPrimAPI_MakeCone(30.0, 0.0, 40.0).Shape();
  const std::vector<TopoDS_Face> sides = faces_on(solid, GeomAbs_Cone);
  CHECK(sides.size() == 1);
  return sheet({{sides.at(0), "P:side"}});
}

// The sector of radius 50 and 216 degrees, no gap in it.
void check_sector(const g::Flattened& flat) {
  if (!flat.body) {
    return;
  }
  const TopoDS_Shape& shape = flat.body->occt();
  CHECK(flat.folds.empty());
  CHECK(std::abs(area(shape) - kPi * 30.0 * 50.0) < 1e-6 * 50.0);
  const std::vector<TopoDS_Edge> edges = edges_of(shape);
  CHECK(edges.size() == 3);
  CHECK(count_of(shape, TopAbs_VERTEX) == 3);
  int arcs = 0, lines = 0;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle) {
      ++arcs;
      CHECK(std::abs(curve.Circle().Radius() - 50.0) < 1e-6);
      CHECK(std::abs(length(edge) - 60.0 * kPi) < 1e-6);
      // The straight sides meet at its centre.
      CHECK(has_vertex(shape, curve.Circle().Location()));
    } else if (curve.GetType() == GeomAbs_Line) {
      ++lines;
      CHECK(std::abs(length(edge) - 50.0) < 1e-6);
    }
  }
  CHECK(arcs == 1);
  CHECK(lines == 2);
}

void test_cone() {
  const g::ShapePtr cone = whole_cone();
  const gp_Pnt apex(0, 0, 40);
  // The sector's box: its own seam, or the cut, along +x of the net.
  for (const auto& [seam, touches] :
       std::vector<std::pair<std::optional<gp_Pnt>, gp_Pnt>>{{std::nullopt, gp_Pnt(30, 0, 0)},
                                                              {gp_Pnt(30, 0, 0), gp_Pnt(30, 0, 0)},
                                                              {gp_Pnt(0, 30, 0), gp_Pnt(0, 30, 0)},
                                                              {gp_Pnt(-18, -24, 0), gp_Pnt(-18, -24, 0)}}) {
    const g::Flattened flat = flattened(*cone, {}, false, seam);
    const gp_Pln plane = check_flat(flat, {"P:side"});
    check_sector(flat);
    if (flat.body) {
      // Touching the cone along its line through the seam's point.
      CHECK(has_vertex(flat.body->occt(), apex));
      CHECK(has_vertex(flat.body->occt(), touches));
      const gp_Vec outward(touches.X() * 4.0 / 3.0, touches.Y() * 4.0 / 3.0, 30.0);
      CHECK(plane.Axis().Direction().IsEqual(gp_Dir(outward), 1e-9));
    }
    const g::Flattened on_xy = flattened(*cone, {"P:side"}, true, seam);
    const gp_Pln xy = check_flat(on_xy, {"P:side"});
    check_sector(on_xy);
    CHECK(xy.Axis().Direction().IsEqual(gp_Dir(0, 0, 1), 1e-12));
    if (on_xy.body) {
      Bnd_Box box;
      BRepBndLib::AddOptimal(on_xy.body->occt(), box, false, false);
      const gp_Pnt low = box.CornerMin();
      CHECK(std::abs(low.X()) < 1e-5 && std::abs(low.Y()) < 1e-5 && std::abs(low.Z()) < 1e-5);
    }
  }
  // The cone as it was.
  CHECK(cone->face_count() == 1);
  CHECK(BRepAdaptor_Surface(cone->face(0)).GetType() == GeomAbs_Cone);
  CHECK_NEAR(area(cone->occt()), kPi * 1500.0);
  CHECK(throws_with([&] { (void)flattened(*cone, {}, false, apex); }, "the seam point is the tip of the cone"));
  CHECK(throws_with([&] { (void)flattened(*cone, {}, false, gp_Pnt(35, 0, 0)); },
                    "the seam point is on none of the picked"));
}

// A cylinder of radius 20 and height 50 with a round hole of diameter 10
// right through it along x: across its own seam and opposite to it.
void test_band() {
  const TopoDS_Shape bored =
      BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(20.0, 50.0).Shape(),
                      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-30, 0, 25), gp_Dir(1, 0, 0)), 5.0, 60.0).Shape())
          .Shape();
  Named sides;
  for (const TopoDS_Face& face : faces_on(bored, GeomAbs_Cylinder)) {
    if (std::abs(BRepAdaptor_Surface(face).Cylinder().Radius() - 20.0) < 1e-9) {
      sides.emplace_back(face, "P:side");
    }
  }
  CHECK(sides.size() == 1);
  const g::ShapePtr band = sheet(sides);
  // The strip less the two holes, exactly: the hole of radius 5 is
  // 2 sqrt(25 - y^2) high at each y, and a step dy is 20 / sqrt(400 - y^2) dy
  // long round the cylinder of radius 20; y = 5 sin t. (The numeric area of
  // the round face with its holes is off by 1.2e-6 of it, so it is no
  // measure of the flat one.)
  constexpr int kSteps = 400;
  double hole = 0;
  for (int i = 0; i < kSteps; ++i) {
    const double t = kPi * ((i + 0.5) / kSteps - 0.5);
    const double y = 5.0 * std::sin(t), half = 5.0 * std::cos(t);
    hole += 2.0 * half * 20.0 / std::sqrt(400.0 - y * y) * half * kPi / kSteps;
  }
  const double exact = 2000.0 * kPi - 2.0 * hole;
  for (const std::optional<gp_Pnt>& seam : {std::optional<gp_Pnt>(), std::optional<gp_Pnt>(gp_Pnt(0, 20, 0))}) {
    const g::Flattened flat = flattened(*band, {}, true, seam);
    const gp_Pln plane = check_flat(flat, {"P:side"});
    check_on_xy(flat, plane, 40.0 * kPi, 50.0);
    if (flat.body) {
      CHECK_NEAR(area(flat.body->occt()), exact);
      // Across the seam a hole is a notch at each end of the strip.
      CHECK(count_of(flat.body->occt(), TopAbs_WIRE) == (seam ? 3 : 2));
    }
  }
}

// The same cylinder cut off by a slanted plane: its upper edge a spline.
void test_slanted_band() {
  const gp_Pln slanted(gp_Pnt(0, 0, 35), gp_Dir(1, 0, 2));
  const TopoDS_Shape above =
      BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(slanted).Face(), gp_Pnt(0, 0, 100)).Solid();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(20.0, 50.0).Shape(), above).Shape();
  const std::vector<TopoDS_Face> sides = faces_on(cut, GeomAbs_Cylinder);
  CHECK(sides.size() == 1);
  if (sides.size() != 1) {
    return;
  }
  const g::ShapePtr band = sheet({{sides[0], "P:side"}});
  for (const gp_Pnt& seam : {gp_Pnt(20, 0, 0), gp_Pnt(12, -16, 0)}) {
    const g::Flattened flat = flattened(*band, {}, true, seam);
    check_flat(flat, {"P:side"});
    if (flat.body) {
      // The mean height is the plane's on the axis.
      CHECK_NEAR(area(flat.body->occt()), 40.0 * kPi * 35.0);
      CHECK(count_of(flat.body->occt(), TopAbs_WIRE) == 1);
    }
  }
}

// A quarter of the cone as a solid: its round side, and the plane triangles
// 30 x 40 x 50 at y = 0 and at x = 0 that share the axis.
void test_cone_and_triangles() {
  const TopoDS_Shape solid = BRepPrimAPI_MakeCone(30.0, 0.0, 40.0, kPi / 2.0).Shape();
  Named faces;
  for (const TopoDS_Face& face : faces_of(solid)) {
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Cone) {
      faces.emplace_back(face, "P:side");
    } else if (surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 1, 0), 1e-9)) {
      faces.emplace_back(face, "P:start");
    } else if (surface.Plane().Axis().Direction().IsParallel(gp_Dir(1, 0, 0), 1e-9)) {
      faces.emplace_back(face, "P:end");
    }
  }
  CHECK(faces.size() == 3);
  const g::ShapePtr body = sheet(faces);
  const double round = kPi * 30.0 * 50.0 / 4.0, triangle = 600.0;

  // The triangle first: it stays where it is.
  const g::Flattened two = flattened(*body, {"P:start", "P:side"}, false);
  check_flat(two, {"P:start", "P:side"});
  if (two.body) {
    const TopoDS_Shape& shape = two.body->occt();
    CHECK_NEAR(area(shape), round + triangle);
    CHECK(count_of(shape, TopAbs_EDGE) == 5);
    CHECK(count_of(shape, TopAbs_VERTEX) == 4);
    CHECK(has_vertex(shape, gp_Pnt(0, 0, 0)));
    CHECK(has_vertex(shape, gp_Pnt(30, 0, 0)));
    CHECK(has_vertex(shape, gp_Pnt(0, 0, 40)));
  }
  CHECK(two.folds.size() == 1);
  if (two.folds.size() == 1) {
    CHECK(two.folds[0].edge == g::make_edge_name("F9:flat(P:side)", "F9:flat(P:start)"));
    // The faces fall away from the side seen from outside.
    CHECK_NEAR(two.folds[0].angle, -kPi / 2.0);
  }

  // All three meet round the apex, so they stay joined only once the edge
  // between the triangles is cut.
  const std::string axis = g::make_edge_name("P:start", "P:end");
  CHECK(throws_with([&] { (void)flattened(*body, {}, false); }, "cannot all stay joined"));
  const g::Flattened net = flattened(*body, {}, true, std::nullopt, {axis});
  const gp_Pln plane = check_flat(net, {"P:start", "P:side", "P:end"});
  CHECK(plane.Axis().Direction().IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(net.folds.size() == 2);
  if (net.body) {
    CHECK_NEAR(area(net.body->occt()), round + 2.0 * triangle);
    CHECK(count_of(net.body->occt(), TopAbs_EDGE) == 7);
  }
  // The edge of the cone is cut too: the triangles hang together no more.
  CHECK(throws_with([&] { (void)flattened(*body, {}, true, std::nullopt, {axis, g::make_edge_name("P:side", "P:end")}); },
                    "the faces are not joined"));
}

// A line of 10, a quarter of a circle of radius 5 and a line of 10, tangent
// to each other, extruded 20.
void test_smooth() {
  const gp_Pnt a(-10, 0, 0), b(0, 0, 0), c(5, 5, 0), d(5, 15, 0);
  const gp_Pnt middle(5.0 * std::sin(kPi / 4.0), 5.0 - 5.0 * std::cos(kPi / 4.0), 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(b, middle, c).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  const TopoDS_Shape strip = BRepPrimAPI_MakePrism(wire.Wire(), gp_Vec(0, 0, 20)).Shape();
  Named faces;
  int flats = 0;
  for (const TopoDS_Face& face : faces_of(strip)) {
    const bool round = BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder;
    faces.emplace_back(face, round ? std::string("P:round") : "P:flat" + std::to_string(flats++));
  }
  CHECK(faces.size() == 3 && flats == 2);
  const g::ShapePtr body = sheet(faces);
  const g::Flattened flat = flattened(*body, {}, true);
  check_flat(flat, {"P:flat0", "P:round", "P:flat1"});
  CHECK(flat.folds.empty());
  if (flat.body) {
    CHECK_NEAR(area(flat.body->occt()), 20.0 * (20.0 + 2.5 * kPi));
    CHECK(count_of(flat.body->occt(), TopAbs_EDGE) == 10);
  }
}

// Seven equilateral triangles of side 10 round a point, 60 degrees each,
// their outer corners up and down in turn: open in space, but over each
// other laid flat (420 degrees).
void test_overlap() {
  const double across = std::sqrt(1.5 / (1.0 + std::cos(40.0 * kPi / 180.0)));
  const double up = std::sqrt(1.0 - across * across);
  std::vector<gp_Pnt> corners;
  for (int k = 0; k < 8; ++k) {
    const double turn = 40.0 * k * kPi / 180.0;
    corners.emplace_back(10.0 * across * std::cos(turn), 10.0 * across * std::sin(turn), k % 2 == 0 ? 10.0 * up : -10.0 * up);
  }
  BRepBuilderAPI_Sewing sewing(1e-7);
  for (int k = 0; k < 7; ++k) {
    BRepBuilderAPI_MakePolygon triangle(gp_Pnt(0, 0, 0), corners[static_cast<std::size_t>(k)],
                                        corners[static_cast<std::size_t>(k) + 1], true);
    sewing.Add(BRepBuilderAPI_MakeFace(triangle.Wire(), true).Face());
  }
  sewing.Perform();
  Named faces;
  for (const TopoDS_Face& face : faces_of(sewing.SewedShape())) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    double turn = std::atan2(props.CentreOfMass().Y(), props.CentreOfMass().X()) * 180.0 / kPi;
    turn += turn < 0.0 ? 360.0 : 0.0;
    faces.emplace_back(face, "P:t" + std::to_string(static_cast<int>(turn / 40.0)));
  }
  CHECK(faces.size() == 7);
  const g::ShapePtr fan = sheet(faces);
  CHECK(throws_with([&] { (void)flattened(*fan, {}, false); }, "two of the faces would lie over each other"));
  // Five of them have room.
  const g::Flattened five = flattened(*fan, {"P:t0", "P:t1", "P:t2", "P:t3", "P:t4"}, false);
  check_flat(five, {"P:t0", "P:t1", "P:t2", "P:t3", "P:t4"});
  CHECK(five.folds.size() == 4);
}

void test_refusals() {
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(20.0).Shape();
  const g::ShapePtr sphere = sheet({{faces_on(ball, GeomAbs_Sphere).at(0), "P:ball"}});
  CHECK(throws_with([&] { (void)flattened(*sphere, {"P:ball"}, false); },
                    "this face is curved two ways and cannot be laid flat"));
  CHECK(throws_with([&] { (void)flattened(*sphere, {"P:ball"}, false); }, "P:ball"));

  NCollection_Array1<gp_Pnt> through(1, 5);
  through.SetValue(1, gp_Pnt(0, 0, 0));
  through.SetValue(2, gp_Pnt(10, 6, 0));
  through.SetValue(3, gp_Pnt(20, 1, 0));
  through.SetValue(4, gp_Pnt(30, -9, 0));
  through.SetValue(5, gp_Pnt(40, 3, 0));
  const TopoDS_Edge wave = BRepBuilderAPI_MakeEdge(GeomAPI_PointsToBSpline(through).Curve()).Edge();
  const TopoDS_Face wavy = TopoDS::Face(BRepPrimAPI_MakePrism(wave, gp_Vec(0, 0, 20)).Shape());
  CHECK(throws_with([&] { (void)flattened(*sheet({{wavy, "P:wave"}}), {}, false); },
                    "curved, but not as a cylinder or a cone is"));

  // A cylinder's side and its discs: a sheet does not fold along a circle.
  const TopoDS_Shape solid = BRepPrimAPI_MakeCylinder(20.0, 50.0).Shape();
  Named faces;
  for (const TopoDS_Face& face : faces_of(solid)) {
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Cylinder) {
      faces.emplace_back(face, "P:side");
    } else {
      faces.emplace_back(face, surface.Plane().Location().Z() > 25.0 ? "P:top" : "P:bottom");
    }
  }
  CHECK(faces.size() == 3);
  const g::ShapePtr can = sheet(faces);
  CHECK(throws_with([&] { (void)flattened(*can, {"P:side", "P:top"}, false); }, "cannot all stay joined"));
  CHECK(throws_with([&] { (void)flattened(*can, {"P:top", "P:bottom"}, false); }, "the faces are not joined"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(flatten) {
  test::guarded("cone", test::test_cone);
  test::guarded("band", test::test_band);
  test::guarded("slanted band", test::test_slanted_band);
  test::guarded("cone and triangles", test::test_cone_and_triangles);
  test::guarded("smooth", test::test_smooth);
  test::guarded("overlap", test::test_overlap);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_flatten: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
