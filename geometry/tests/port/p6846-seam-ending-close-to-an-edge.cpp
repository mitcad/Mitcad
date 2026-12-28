// SPDX-License-Identifier: MIT
// Port patch 6846 (mitcad#6846, follow-up of mitcad#6798): the wall of a
// drafted boss beside a rib moved out a little by the offset of the body, as
// Offset Face moves whole faces (Skin, the intersection join, the wall alone
// offset, every other face 0).
//
// The body of port test 6798. The boss's seam (at +x) ends on the rib's side
// before the move and close to an edge of that side after it: on the plate
// just past the side's foot, or on the rib's top just past its upper edge.
// On the top the section of the boss with the rib's side comes in two pieces,
// and its corner was made on the one that runs over the boss to its far side;
// on the plate the seam's end and the corner beside it lie nearer than the
// loops tell points apart, and the boss's wall got no loop.
// Expected: one valid solid, of the volume of the same body built with the
// boss's cone moved by the same distance along its normal.
//
// And a wall whose offset folds over itself: the wavy inner wall of a band,
// its crests 5.852 in radius, moved into the opening. By 6 it turns back at
// each crest by 0.0027, too little for BRepCheck to find the crossing, and
// the body came back as done and valid. There is no such offset; up to the
// crests' radius there is.

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepLib.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

double degrees(double angle) { return angle * kPi / 180.0; }

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

// A solid of six planar faces from four points at its bottom and the four
// above them at its top, in the same order.
TopoDS_Shape hexahedron(const std::vector<gp_Pnt>& bottom, const std::vector<gp_Pnt>& top) {
  std::vector<std::vector<gp_Pnt>> quads{{bottom[0], bottom[1], bottom[2], bottom[3]},
                                         {top[3], top[2], top[1], top[0]}};
  for (std::size_t i = 0; i < 4; ++i) {
    const std::size_t j = (i + 1) % 4;
    quads.push_back({bottom[i], top[i], top[j], bottom[j]});
  }
  BRepBuilderAPI_Sewing sewing(1e-6);
  for (const std::vector<gp_Pnt>& quad : quads) {
    BRepBuilderAPI_MakePolygon polygon(quad[0], quad[1], quad[2], quad[3], true);
    sewing.Add(BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face());
  }
  sewing.Perform();
  TopExp_Explorer shells(sewing.SewedShape(), TopAbs_SHELL);
  if (!shells.More()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shells.Current())).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// A rib along `angle` (degrees) about the origin from 1.5 to 6 out from the
// axis at the plate's top (z = 0), 0.9 thick there, its top 7 above it, its
// four sides drafted 1 degree, from 0.5 below the plate's top.
TopoDS_Shape rib(double angle) {
  const double t  = std::tan(degrees(1.0));
  const double ux = std::cos(degrees(angle));
  const double uy = std::sin(degrees(angle));
  const double s0 = 1.5, s1 = 6.0, hw = 0.45;
  // The bottom grown by the draft, the top narrowed by it.
  const double heights[2] = {-0.5, 7.0};
  const double grows[2]   = {0.5 * t, -7.0 * t};
  std::vector<std::vector<gp_Pnt>> levels;
  for (int k = 0; k < 2; ++k) {
    const double g         = grows[k];
    const double along[4]  = {s0 - g, s1 + g, s1 + g, s0 - g};
    const double across[4] = {-hw - g, -hw - g, hw + g, hw + g};
    std::vector<gp_Pnt> corners;
    for (int i = 0; i < 4; ++i) {
      corners.emplace_back(along[i] * ux - across[i] * uy, along[i] * uy + across[i] * ux, heights[k]);
    }
    levels.push_back(corners);
  }
  return hexahedron(levels[0], levels[1]);
}

// The boss's post on the plate's top, radius 3 there, drafted 2 degrees, 10
// high, from 0.5 below it; its cone grown by `grow` along its normal. Its
// seam at +x.
TopoDS_Shape post(double grow) {
  const double t = std::tan(degrees(2.0));
  const double g = grow / std::cos(degrees(2.0));
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, -0.5), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 3.0 + 0.5 * t + g,
                              3.0 - 10.0 * t + g, 10.5)
    .Shape();
}

// A plate 40 x 40 x 2 (its top at z = 0) with the post and one rib at
// `angle`.
TopoDS_Shape plate_body(double angle, double grow) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -2), 40, 40, 2).Shape();
  body = fused(body, post(grow));
  return unified(fused(body, rib(angle)));
}

// The solid of a compound that holds one, as the booleans and the face merge
// give their results; other shapes as they are.
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  TopoDS_Iterator it(shape);
  if (!it.More() || it.Value().ShapeType() != TopAbs_SOLID) {
    return shape;
  }
  const TopoDS_Shape only = it.Value();
  it.Next();
  return it.More() ? shape : only;
}

// The post's wall: its cone.
TopoDS_Face wall_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
    if (surface.GetType() == GeomAbs_Cone) {
      return TopoDS::Face(faces.Current());
    }
  }
  return TopoDS_Face();
}

// The body with `walls` moved `distance` out of the material, every other
// face at 0; null when it fails.
TopoDS_Shape moved(const TopoDS_Shape& body, const std::vector<TopoDS_Face>& walls, double distance,
                   const char* what) {
  BRepOffset_MakeOffset maker;
  maker.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
  for (const TopoDS_Face& wall : walls) {
    maker.SetOffsetOnFace(wall, distance);
  }
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone() || maker.Shape().IsNull()) {
    std::fprintf(stderr, "%s: the offset gave no shape (error %d)\n", what, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

void check_moved(double angle, double distance, double volume) {
  char what[80];
  std::snprintf(what, sizeof what, "a rib at %.1f degrees, %+.2f", angle, distance);
  const TopoDS_Shape body     = solid_of(plate_body(angle, 0.0));
  const TopoDS_Shape expected = plate_body(angle, distance);
  CHECK(port::valid(body) && port::valid(expected));
  const TopoDS_Face wall = wall_of(body);
  CHECK(!wall.IsNull());
  if (wall.IsNull()) {
    return;
  }
  const TopoDS_Shape result = moved(body, {wall}, distance, what);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 12);
  const double v    = port::volume_of(result);
  const double want = port::volume_of(expected);
  if (std::abs(v - want) > 1e-6 * want) {
    std::fprintf(stderr, "%s: %.4f mm3, expected %.4f\n", what, v, want);
  }
  CHECK(std::abs(v - want) <= 1e-6 * want);
  CHECK(std::abs(v - volume) <= 0.01);
}

// A band 10 high, 36 in radius outside, its inside twelve Bezier pieces of
// one closed uniform cubic B-spline whose control points alternate 35 and 25
// from the axis: six waves, the crests 5.852 in radius.
TopoDS_Shape wavy_band() {
  constexpr int kPieces = 12;
  const auto control = [](int i) {
    const int    at     = (i + kPieces) % kPieces;
    const double angle  = 2.0 * kPi * at / kPieces;
    const double radius = at % 2 == 0 ? 35.0 : 25.0;
    return gp_XYZ(radius * std::cos(angle), radius * std::sin(angle), 0.0);
  };
  std::array<gp_Pnt, kPieces>        knots;
  std::array<TopoDS_Vertex, kPieces> vertices;
  for (int i = 0; i < kPieces; ++i) {
    const std::size_t at = static_cast<std::size_t>(i);
    knots[at]    = gp_Pnt((control(i - 1) + control(i) * 4.0 + control(i + 1)) / 6.0);
    vertices[at] = BRepBuilderAPI_MakeVertex(knots[at]).Vertex();
  }
  BRepBuilderAPI_MakeWire inside;
  for (int i = 0; i < kPieces; ++i) {
    const std::size_t          at   = static_cast<std::size_t>(i);
    const std::size_t          next = static_cast<std::size_t>((i + 1) % kPieces);
    NCollection_Array1<gp_Pnt> poles(1, 4);
    poles.SetValue(1, knots[at]);
    poles.SetValue(2, gp_Pnt((control(i) * 2.0 + control(i + 1)) / 3.0));
    poles.SetValue(3, gp_Pnt((control(i) + control(i + 1) * 2.0) / 3.0));
    poles.SetValue(4, knots[next]);
    const occ::handle<Geom_BezierCurve> piece = new Geom_BezierCurve(poles);
    inside.Add(BRepBuilderAPI_MakeEdge(piece, vertices[at], vertices[next]).Edge());
  }
  const gp_Circ     circle(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 36.0);
  const TopoDS_Wire outside = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle).Edge()).Wire();
  BRepBuilderAPI_MakeFace face(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), outside, true);
  face.Add(TopoDS::Wire(inside.Wire().Reversed()));
  TopoDS_Solid band = TopoDS::Solid(BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0, 0, 10)).Shape());
  BRepLib::OrientClosedSolid(band);
  return band;
}

// The band's inner wall: its extruded faces.
std::vector<TopoDS_Face> inner_wall(const TopoDS_Shape& band) {
  std::vector<TopoDS_Face> walls;
  for (TopExp_Explorer faces(band, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_SurfaceOfExtrusion) {
      walls.push_back(face);
    }
  }
  return walls;
}

// Refused before: the seam ends on the plate, 0.0008 mm past the foot of the
// rib's side.
void test_seam_from_the_side_to_the_plate() {
  check_moved(351.5, 0.05, 3476.49);
}

// Refused before: the seam ends on the rib's top, 0.005 mm past the upper edge
// of its side.
void test_seam_just_on_the_top() {
  check_moved(353.5, 0.1, 3485.34);
  check_moved(6.5, 0.1, 3485.34);
}

// Refused before: the same, 0.008 mm past the edge.
void test_seam_a_little_farther_on_the_top() {
  check_moved(354.0, 0.3, 3522.29);
  check_moved(6.0, 0.3, 3522.29);
}

// Done before, and valid by BRepCheck, with its wall turned back at the
// crests: the wavy wall moved by more than their radius. Below it the offset
// is whole.
void test_wall_folded_over_itself() {
  const TopoDS_Shape             band  = wavy_band();
  const std::vector<TopoDS_Face> walls = inner_wall(band);
  CHECK(port::valid(band));
  CHECK(walls.size() == 12);
  CHECK(port::count_of(band, TopAbs_FACE) == 15);
  // By the outline of the opening offset by the distance, times the height.
  for (const auto& [distance, change] : {std::make_pair(0.5, 920.094), std::make_pair(5.8, 9707.364)}) {
    const TopoDS_Shape result = moved(band, walls, distance, "the wavy wall");
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_FACE) == 15);
    const double more = port::volume_of(result) - port::volume_of(band);
    if (std::abs(more - change) > 0.1) {
      std::fprintf(stderr, "the wavy wall, %+.2f: %.4f mm3 more, expected %.4f\n", distance, more, change);
    }
    CHECK(std::abs(more - change) <= 0.1);
  }
  CHECK(moved(band, walls, 6.0, "the wavy wall folded").IsNull());
}

} // namespace

MITCAD_PORT_TEST("6846", test_seam_from_the_side_to_the_plate);
MITCAD_PORT_TEST("6846", test_seam_just_on_the_top);
MITCAD_PORT_TEST("6846", test_seam_a_little_farther_on_the_top);
MITCAD_PORT_TEST("6846", test_wall_folded_over_itself);
