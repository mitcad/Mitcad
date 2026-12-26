// SPDX-License-Identifier: MIT
// The rim of a smooth letter's pocket rounded with Tangent Chain on, where
// the outline closes with a jog a hundredth of a micrometre long
// (mitcad#5169, MitCad Cloud report #1994). The reporter's letters, drawn in
// another program and imported as SVG paths of Bézier pieces, close with
// their last piece ending 1e-5 to 2.3e-5 mm from the start; the `z` made a
// line that short, so each pocket extruded from them had a wall band that
// thin across its rim, with an edge that short on the top and the floor.
// The rim's tangent chain stopped at that edge on both sides, and the
// geometry kernel could not end the rounding against a face that thin:
// "cannot end the rounding at a vertex", at every radius, on every letter
// but the one whose outline closed exactly.
//
// The body here is made the same way, not the reporter's design: a plate
// 40 x 55 x 16 with a U-shaped pocket 15 deep (its floor at z = 1), the U's
// arms 6 wide and 20 long, its outer bottom a half circle of radius 8.5, the
// arms' ends half circles of radius 3, and the tongue of material between
// the arms ending in a half circle of radius 2.5; each half circle is two
// cubic Bézier quarters, joined tangentially to the arms' straight sides.
// The outline's last quarter ends 2e-5 mm across the outline from its start,
// closed by a line that short. One straight rim edge is selected, Tangent
// Chain on:
//
//   - Fillet 0.4 and 1: one valid closed solid, the whole rim rounded (the
//     material taken within 5 % of the rolling ball's section swept along
//     the rim), and no edge as short as the jog left;
//   - Chamfer 0.4: the same, the bevel's section swept along the rim;
//   - Fillet 4: the rounding's contact on the top round the tongue's end
//     (radius 2.5) would cross itself; it fails in words that say so and
//     name the radius that fits there (at most about 2.5 mm), not the
//     corner's "cannot end the rounding at a vertex", with no names in the
//     message and the edge painted;
//   - Fillet 0.4 on a plate with a second pocket beside the U whose outline
//     closes with a jog of its own, in no chain of the rim (as the
//     reporter's other letters): the whole U rim rounded, the second
//     pocket's band kept (taking the U's band out used to leave the body
//     open at the second pocket's short edge on the top);
//   - the same with every face holding its wires reversed (as a STEP
//     import's faces may): no degenerated edge left there either.

#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 16.0;
constexpr double kFloor = 1.0;
// The outline's closing jog (mm).
constexpr double kJog = 2.0e-5;
// A cubic Bézier quarter circle's handle, per unit of radius.
constexpr double kHandle = 0.55228474983079340;

gp_Pnt at(double x, double y) { return gp_Pnt(x, y, kFloor); }

TopoDS_Edge line(double x0, double y0, double x1, double y1) {
  return BRepBuilderAPI_MakeEdge(at(x0, y0), at(x1, y1)).Edge();
}

// A cubic Bézier quarter circle of radius r from (x0, y0) to (x1, y1),
// leaving along (ux0, uy0) and arriving along (ux1, uy1).
TopoDS_Edge quarter(double x0, double y0, double ux0, double uy0, double x1, double y1, double ux1, double uy1,
                    double r) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = at(x0, y0);
  poles(2) = at(x0 + kHandle * r * ux0, y0 + kHandle * r * uy0);
  poles(3) = at(x1 - kHandle * r * ux1, y1 - kHandle * r * uy1);
  poles(4) = at(x1, y1);
  const Handle(Geom_BezierCurve) curve = new Geom_BezierCurve(poles);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// The U's outline at the floor, its last quarter ending kJog across the
// outline from the start, closed by a line that short.
TopoDS_Wire outline() {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(line(-8.5, 20.0, -8.5, 0.0));
  wire.Add(quarter(-8.5, 0.0, 0.0, -1.0, 0.0, -8.5, 1.0, 0.0, 8.5));
  wire.Add(quarter(0.0, -8.5, 1.0, 0.0, 8.5, 0.0, 0.0, 1.0, 8.5));
  wire.Add(line(8.5, 0.0, 8.5, 20.0));
  wire.Add(quarter(8.5, 20.0, 0.0, 1.0, 5.5, 23.0, -1.0, 0.0, 3.0));
  wire.Add(quarter(5.5, 23.0, -1.0, 0.0, 2.5, 20.0, 0.0, -1.0, 3.0));
  wire.Add(line(2.5, 20.0, 2.5, 0.0));
  wire.Add(quarter(2.5, 0.0, 0.0, -1.0, 0.0, -2.5, -1.0, 0.0, 2.5));
  wire.Add(quarter(0.0, -2.5, -1.0, 0.0, -2.5, 0.0, 0.0, 1.0, 2.5));
  wire.Add(line(-2.5, 0.0, -2.5, 20.0));
  wire.Add(quarter(-2.5, 20.0, 0.0, 1.0, -5.5, 23.0, -1.0, 0.0, 3.0));
  wire.Add(quarter(-5.5, 23.0, -1.0, 0.0, -8.5 + kJog, 20.0, 0.0, -1.0, 3.0));
  wire.Add(line(-8.5 + kJog, 20.0, -8.5, 20.0));
  CHECK(wire.IsDone());
  return wire.Wire();
}

double length_of(const TopoDS_Edge& edge) { return GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)); }

// How many edges of the shape are no longer than `limit`.
int short_edges(const TopoDS_Shape& shape, double limit) {
  int count = 0;
  ShapeMap edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (!BRep_Tool::Degenerated(edge) && length_of(edge) <= limit) {
      ++count;
    }
  }
  return count;
}

// A second pocket's outline beside the U, a rectangle 5 x 20 from x = 12 to
// 17, its left side's last line ending kJog across the outline from its
// start, closed by a line that short: a jog of its own, in no chain of the
// U's rim.
TopoDS_Wire other_outline() {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(line(12.0, 0.0, 12.0, -10.0));
  wire.Add(line(12.0, -10.0, 17.0, -10.0));
  wire.Add(line(17.0, -10.0, 17.0, 10.0));
  wire.Add(line(17.0, 10.0, 12.0, 10.0));
  wire.Add(line(12.0, 10.0, 12.0 + kJog, 0.0));
  wire.Add(line(12.0 + kJog, 0.0, 12.0, 0.0));
  CHECK(wire.IsDone());
  return wire.Wire();
}

// The material a pocket of the outline takes, up through the top.
TopoDS_Shape pocket_of(const TopoDS_Wire& wire) {
  BRepBuilderAPI_MakeFace face(wire, true);
  CHECK(face.IsDone());
  return BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0.0, 0.0, kTop)).Shape();
}

// How many degenerated edges the shape has.
int degenerated_edges(const TopoDS_Shape& shape) {
  int count = 0;
  ShapeMap edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(edges(i)))) {
      ++count;
    }
  }
  return count;
}

// The shape with each face's wires held reversed by the face, each edge
// reversed in them, so that every face bounds what it did (as a STEP
// import holds a bound whose sense is false).
TopoDS_Shape with_reversed_wires(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  ShapeMap faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Shape face = faces(i).Oriented(TopAbs_FORWARD);
    TopoDS_Shape made = face.EmptyCopied();
    for (TopoDS_Iterator w(face, false, false); w.More(); w.Next()) {
      TopoDS_Wire again;
      builder.MakeWire(again);
      for (TopoDS_Iterator e(w.Value(), false, false); e.More(); e.Next()) {
        builder.Add(again, e.Value().Reversed());
      }
      again.Closed(w.Value().Closed());
      again.Location(w.Value().Location());
      again.Orientation(TopAbs::Reverse(w.Value().Orientation()));
      builder.Add(made, again);
    }
    reshape->Replace(face, made);
  }
  return reshape->Apply(shape);
}

// The plate with its pocket (and with `other`, the second pocket too; with
// `reversed`, its faces' wires held reversed); its faces named top,
// bottom, floor, side_<n> (the plate's sides) and wall_<n> (the pockets'
// walls, the jogs' bands among them).
ShapePtr plate(bool other = false, bool reversed = false) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, 0.0), gp_Pnt(20.0, 35.0, kTop)).Shape();
  BRepAlgoAPI_Cut cut(block, pocket_of(outline()));
  cut.Build();
  CHECK(cut.IsDone());
  TopoDS_Shape body = cut.Shape();
  if (other) {
    BRepAlgoAPI_Cut second(body, pocket_of(other_outline()));
    second.Build();
    CHECK(second.IsDone());
    body = second.Shape();
  }
  if (reversed) {
    body = with_reversed_wires(body);
  }
  std::vector<Shape::NamedFace> faces;
  int sides = 0;
  int walls = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& one = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(one, false);
    std::string name;
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1.0e-9) {
      const double z = surface.Plane().Location().Z();
      name = std::abs(z - kTop) < 1.0e-6 ? "top" : std::abs(z - kFloor) < 1.0e-6 ? "floor" : "bottom";
    } else {
      Bnd_Box box;
      BRepBndLib::Add(one, box, false);
      double x0, y0, z0, x1, y1, z1;
      box.Get(x0, y0, z0, x1, y1, z1);
      const bool side = std::abs(x0 + 20.0) < 1.0e-3 && std::abs(x1 + 20.0) < 1.0e-3;
      const bool other_side = (std::abs(x0 - 20.0) < 1.0e-3 && std::abs(x1 - 20.0) < 1.0e-3) ||
                         (std::abs(y0 + 20.0) < 1.0e-3 && std::abs(y1 + 20.0) < 1.0e-3) ||
                         (std::abs(y0 - 35.0) < 1.0e-3 && std::abs(y1 - 35.0) < 1.0e-3);
      name = side || other_side ? "side_" + std::to_string(++sides) : "wall_" + std::to_string(++walls);
    }
    faces.push_back({one, {name}});
  }
  CHECK(sides == 4);
  return std::make_shared<Shape>(body, faces);
}

// The rim's edge over the U's right outer side (the plane x = 8.5).
std::string right_rim(const Shape& body) {
  std::string found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    const std::string a = body.face_names(faces[0]).empty() ? "" : body.face_names(faces[0]).front();
    const std::string b = body.face_names(faces[1]).empty() ? "" : body.face_names(faces[1]).front();
    if (!((a == "top" && b.rfind("wall_", 0) == 0) || (b == "top" && a.rfind("wall_", 0) == 0))) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(e));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (curve.GetType() == GeomAbs_Line && std::abs(middle.X() - 8.5) < 1.0e-6 && std::abs(middle.Y() - 10.0) < 1.0e-6) {
      found = body.edge_name(e);
    }
  }
  CHECK(!found.empty());
  return found;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  return solids;
}

// The length of the path the centroid of a dressup's section, `offset` in
// from the wall and the top, runs along the rim: the arms' sides straight,
// the outer bottom and the arms' ends bending away from the material
// (radius plus the offset), the tongue's end towards it (minus).
double centroid_path(double offset) {
  return 80.0 + kPi * (8.5 + offset) + 2.0 * kPi * (3.0 + offset) + kPi * (2.5 - offset);
}

// A dressup of the whole rim: one valid closed solid, the material it takes
// within 5 % of `taken`, and no edge as short as the jog left.
void check_whole_rim(const Shape& body, const ShapePtr& result, double taken, const char* what) {
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  const double removed = volume_of(body.occt()) - volume_of(result->occt());
  std::printf("%s: %.4f mm3 taken, %.4f expected\n", what, removed, taken);
  CHECK_NEAR_TOL(removed, taken, 0.05);
  CHECK(short_edges(result->occt(), 1.0e-4) == 0);
  // Nor a degenerated edge (the plate has no surface with a singular point):
  // the jogs' edges the sewing dropped are gone from their faces' wires.
  CHECK(degenerated_edges(result->occt()) == 0);
}

void test_the_body_has_the_jog() {
  const ShapePtr body = plate();
  // The jog's edges on the top and the floor.
  CHECK(short_edges(body->occt(), 1.0e-4) == 2);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
}

void test_fillet_rounds_the_whole_rim(double radius) {
  const ShapePtr body = plate();
  FilletSet set;
  set.edges = {right_rim(*body)};
  set.radius = radius;
  set.tangent_chain = true;
  // The rolling ball's section: (1 - pi/4) r^2, its centroid
  // r (10 - 3 pi) / (12 - 3 pi) in from the wall and the top.
  const double section = (1.0 - 0.25 * kPi) * radius * radius;
  const double offset = radius * (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);
  const std::string what = "fillet " + std::to_string(radius);
  check_whole_rim(*body, fillet("F", *body, {set}), section * centroid_path(offset), what.c_str());
}

void test_chamfer_bevels_the_whole_rim() {
  const ShapePtr body = plate();
  ChamferSet set;
  set.edges = {right_rim(*body)};
  set.tangent_chain = true;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = 0.4;
  // The bevel's section: d^2 / 2, its centroid d / 3 in.
  check_whole_rim(*body, chamfer("C", *body, {set}), 0.5 * 0.4 * 0.4 * centroid_path(0.4 / 3.0), "chamfer 0.4");
}

// How many faces of the shape are smaller than `limit` (mm2).
int small_faces(const TopoDS_Shape& shape, double limit) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    if (props.Mass() < limit) {
      ++count;
    }
  }
  return count;
}

// The U's rim rounded on a plate with a second pocket whose outline closes
// with a jog of its own, in no chain of the rim (as the reporter's other
// letters): taking the U's band out sews the top face, whose edge as short
// as the jog at the second pocket's band is shared with that band; that
// band is sewn too, so the edge goes from both and the body closes again
// (before, it stayed open: "the body does not close again without its
// faces narrower than the tolerance", and the rounding failed at the U's
// jog). The whole U rim is rounded; the second pocket's band stays. With
// `reversed`, every face holds its wires reversed (as a STEP import's
// faces may): the edges the sewing left degenerated in them are taken out
// too (before, those stayed, edges of no length in the result).
void test_fillet_beside_a_jog_in_no_chain(bool reversed) {
  const ShapePtr body = plate(true, reversed);
  CHECK(short_edges(body->occt(), 1.0e-4) == 4);
  CHECK(small_faces(body->occt(), 1.0e-2) == 2);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  FilletSet set;
  set.edges = {right_rim(*body)};
  set.radius = 0.4;
  set.tangent_chain = true;
  const double section = (1.0 - 0.25 * kPi) * 0.4 * 0.4;
  const double offset = 0.4 * (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);
  ShapePtr result;
  try {
    result = fillet("F", *body, {set});
  } catch (const std::exception& failure) {
    std::fprintf(stderr, "fillet 0.4 beside a jog in no chain: %s\n", failure.what());
  }
  check_whole_rim(*body, result, section * centroid_path(offset), "fillet 0.4 beside a jog in no chain");
  if (result) {
    CHECK(small_faces(result->occt(), 1.0e-2) == 1);
  }
}

void test_a_rounding_past_the_tongue_says_what_fits() {
  const ShapePtr body = plate();
  FilletSet set;
  set.edges = {right_rim(*body)};
  set.radius = 4.0;
  set.tangent_chain = true;
  std::string error;
  try {
    static_cast<void>(fillet("F", *body, {set}));
    std::fprintf(stderr, "a rounding of 4 built\n");
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  CHECK(!error.empty());
  if (error.empty()) {
    return;
  }
  const std::string message = error_message(error);
  std::printf("fillet 4: %s\n", message.c_str());
  const std::string said = "the rounding is larger than the edge's tightest bend: at most ";
  const std::size_t found = message.find(said);
  CHECK(found != std::string::npos);
  CHECK(message.find("cannot end the rounding") == std::string::npos);
  CHECK(message.find("E{") == std::string::npos);
  CHECK(message.find("wall_") == std::string::npos);
  CHECK(error.find("{\"kind\":\"edge\",\"name\":\"E{") != std::string::npos);
  if (found != std::string::npos) {
    const double fits = std::atof(message.c_str() + found + said.size());
    std::printf("at most %.3f mm fits\n", fits);
    CHECK(fits > 2.3 && fits <= 2.5 + 1.0e-9);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_pocket_rim_jog) {
  test::guarded("the body has the jog", test::test_the_body_has_the_jog);
  test::guarded("fillet 0.4 rounds the whole rim", [] { test::test_fillet_rounds_the_whole_rim(0.4); });
  test::guarded("fillet 1 rounds the whole rim", [] { test::test_fillet_rounds_the_whole_rim(1.0); });
  test::guarded("chamfer 0.4 bevels the whole rim", test::test_chamfer_bevels_the_whole_rim);
  test::guarded("a rounding past the tongue says what fits", test::test_a_rounding_past_the_tongue_says_what_fits);
  test::guarded("fillet 0.4 beside a jog in no chain", [] { test::test_fillet_beside_a_jog_in_no_chain(false); });
  test::guarded("fillet 0.4 beside a jog in no chain, wires held reversed",
                [] { test::test_fillet_beside_a_jog_in_no_chain(true); });
  if (test::failures == 0) {
    std::puts("test_fillet_pocket_rim_jog: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
